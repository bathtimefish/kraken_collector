//! The connection to the broker: every collector sends what it collects here.
//!
//! Each collector turns what arrives from its source into a `KrakenRequest`
//! and calls [`send`]; the broker's answer comes back as the response. This is
//! the collector's own outgoing side, not an input, which is why it lives
//! beside `collectors/` rather than among them.
//!
//! Besides the broker (`KRKNC_BROKER_HOST`), more brokers can be given
//! (`KRKNC_BROKER_EXTRA_HOSTS`), for example one that keeps a history beside
//! one that raises alerts. [`send`] answers with the main broker's response,
//! as before, and once the main broker has taken a request it is queued for
//! each extra broker (see [`Extra`]): their answers are not used, and one that
//! is down or slow neither delays nor fails the send. A copy that fails is
//! logged and not sent again; a collector that keeps its own record of what it
//! has sent can deliver to each broker itself with [`send_to`] instead.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use http::Uri;
use kraken::kraken_service_client::KrakenServiceClient;
use kraken::{KrakenRequest, KrakenResponse};
use tokio::sync::mpsc;
use tonic::transport::{Channel, Endpoint};
use tonic::Response;

use crate::config::GrpcCfg;

// The generated code is tonic's; clippy's opinion of it is not ours to act on.
#[allow(clippy::double_must_use, clippy::result_large_err)]
pub mod kraken {
    tonic::include_proto!("kraken");
}

type SendError = Box<dyn std::error::Error + Send + Sync>;

/// Send to the main broker and answer with its response; once it has taken
/// the request, queue a copy for each extra broker.
///
/// Copies follow the main broker's answer rather than go out beside it: a
/// sender told the send failed may send again (a gRPC client retries on
/// `UNAVAILABLE`), and an extra broker would then keep the same thing twice.
/// While the main broker is down, the extra brokers are sent nothing either.
pub async fn send(
    config: &GrpcCfg,
    collector_name: &str,
    content_type: &str,
    metadata: &str,
    payload: &[u8],
) -> Result<Response<KrakenResponse>, SendError> {
    let request = KrakenRequest {
        collector_name: collector_name.to_string(),
        content_type: content_type.to_string(),
        metadata: metadata.to_string(),
        payload: payload.to_vec(),
    };
    if config.extra_hosts.is_empty() {
        return send_request(&config.host, request).await;
    }
    let response = send_request(&config.host, request.clone()).await?;
    for host in &config.extra_hosts {
        Extra::of(host).queue(request.clone());
    }
    Ok(response)
}

/// How many copies may wait for one extra broker. More are dropped (and
/// counted): a broker that is down must not fill the collector's memory.
const EXTRA_QUEUE: usize = 1024;
/// How many bytes of copies may wait for one extra broker, the one being
/// sent included. The count alone does not bound memory: a camera frame or a
/// direct4b batch is thousands of times a sensor reading.
const EXTRA_QUEUE_BYTES: usize = 64 * 1024 * 1024;
/// How long connecting to an extra broker may take.
const EXTRA_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// How long an extra broker may take to answer one copy.
const EXTRA_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// At most one warning per extra broker in this long, while it fails.
const EXTRA_REPORT_EVERY: Duration = Duration::from_secs(60);

/// The copies on their way to one extra broker.
///
/// One queue and one sender per broker, on a thread of its own: the copies
/// arrive in the order they were sent, a broker that is down or slow costs at
/// most [`EXTRA_QUEUE`] waiting copies or [`EXTRA_QUEUE_BYTES`] of them, whichever
/// comes first, and one connection, and the sender does
/// not depend on the caller's runtime (the text-file collector sends from a
/// runtime that ends with each send).
struct Extra {
    queue: mpsc::Sender<KrakenRequest>,
    /// Copies dropped because the queue was full; the sender reports them.
    dropped: Arc<AtomicU64>,
    /// Bytes of the copies queued and not yet sent
    waiting: Arc<AtomicUsize>,
    max_bytes: usize,
}

impl Extra {
    /// The queue of this broker, started on first use.
    fn of(host: &str) -> Arc<Extra> {
        static EXTRAS: OnceLock<Mutex<HashMap<String, Arc<Extra>>>> = OnceLock::new();
        let mut extras = EXTRAS
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        extras
            .entry(host.to_string())
            .or_insert_with(|| {
                Arc::new(Extra::start(
                    host.to_string(),
                    EXTRA_QUEUE,
                    EXTRA_QUEUE_BYTES,
                ))
            })
            .clone()
    }

    fn start(host: String, capacity: usize, max_bytes: usize) -> Extra {
        let (queue, received) = mpsc::channel(capacity);
        let dropped = Arc::new(AtomicU64::new(0));
        let counted = dropped.clone();
        let waiting = Arc::new(AtomicUsize::new(0));
        let sent = waiting.clone();
        let name = format!("extra-broker {}", host);
        let started = std::thread::Builder::new().name(name).spawn(move || {
            match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime.block_on(deliver_copies(host, received, counted, sent)),
                Err(e) => error!("Cannot run the sender for the extra broker {}: {}", host, e),
            }
        });
        if let Err(e) = started {
            error!("Cannot start the sender for an extra broker: {}", e);
        }
        Extra {
            queue,
            dropped,
            waiting,
            max_bytes,
        }
    }

    /// Queue a copy. False when it was dropped (the queue holds as many
    /// copies or bytes as it may, or the sender is gone).
    fn queue(&self, request: KrakenRequest) -> bool {
        let size = copy_size(&request);
        let before = self.waiting.fetch_add(size, Ordering::Relaxed);
        let queued = before + size <= self.max_bytes && self.queue.try_send(request).is_ok();
        if !queued {
            self.waiting.fetch_sub(size, Ordering::Relaxed);
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
        queued
    }
}

/// What a copy holds in memory, near enough
fn copy_size(request: &KrakenRequest) -> usize {
    request.collector_name.len()
        + request.content_type.len()
        + request.metadata.len()
        + request.payload.len()
}

/// Send the queued copies to one extra broker, in order, over one connection
/// that is made again when it fails.
async fn deliver_copies(
    host: String,
    mut received: mpsc::Receiver<KrakenRequest>,
    dropped: Arc<AtomicU64>,
    waiting: Arc<AtomicUsize>,
) {
    let mut client: Option<KrakenServiceClient<Channel>> = None;
    let mut failed: u64 = 0;
    let mut lost: u64 = 0;
    let mut last_report: Option<Instant> = None;
    while let Some(request) = received.recv().await {
        // Counted as waiting until the send is over: it is in memory until then
        let size = copy_size(&request);
        let result = match client.as_mut() {
            Some(c) => c
                .process_kraken_request(tonic::Request::new(request))
                .await
                .map_err(SendError::from),
            None => match connect_extra(&host).await {
                Ok(mut c) => {
                    let result = c
                        .process_kraken_request(tonic::Request::new(request))
                        .await
                        .map_err(SendError::from);
                    client = Some(c);
                    result
                }
                Err(e) => Err(e),
            },
        };
        waiting.fetch_sub(size, Ordering::Relaxed);
        lost += dropped.swap(0, Ordering::Relaxed);
        let report_due = last_report.is_none_or(|at| at.elapsed() >= EXTRA_REPORT_EVERY);
        match result {
            Ok(_) if failed > 0 => {
                info!(
                    "The extra broker {} takes copies again ({} failed and {} dropped meanwhile)",
                    host, failed, lost
                );
                (failed, lost, last_report) = (0, 0, None);
            }
            Ok(_) if lost > 0 && report_due => {
                warn!(
                    "{} copies for the extra broker {} were dropped: the queue was full ({} copies or {} MiB)",
                    lost,
                    host,
                    EXTRA_QUEUE,
                    EXTRA_QUEUE_BYTES / (1024 * 1024)
                );
                lost = 0;
                last_report = Some(Instant::now());
            }
            Ok(_) => {}
            Err(e) => {
                client = None;
                failed += 1;
                if report_due {
                    warn!(
                        "Failed to send a copy to the extra broker {}: {} ({} failed and {} dropped so far; \
                         copies are not sent again)",
                        host, e, failed, lost
                    );
                    last_report = Some(Instant::now());
                }
            }
        }
    }
}

async fn connect_extra(host: &str) -> Result<KrakenServiceClient<Channel>, SendError> {
    let channel = Endpoint::from_shared(host.to_string())?
        .connect_timeout(EXTRA_CONNECT_TIMEOUT)
        .timeout(EXTRA_REQUEST_TIMEOUT)
        .connect()
        .await?;
    Ok(KrakenServiceClient::new(channel))
}

/// Send to one broker only, and answer with its response.
// Used by collector supports that are built in (the BraveJIG one keeps a
// spool and delivers to each broker from it), so unused in a plain build.
#[allow(dead_code)]
pub async fn send_to(
    host: &str,
    collector_name: &str,
    content_type: &str,
    metadata: &str,
    payload: &[u8],
) -> Result<Response<KrakenResponse>, SendError> {
    send_request(
        host,
        KrakenRequest {
            collector_name: collector_name.to_string(),
            content_type: content_type.to_string(),
            metadata: metadata.to_string(),
            payload: payload.to_vec(),
        },
    )
    .await
}

async fn send_request(
    host: &str,
    request: KrakenRequest,
) -> Result<Response<KrakenResponse>, SendError> {
    let dst = host.parse::<Uri>()?;
    let mut client = KrakenServiceClient::connect(dst).await?;
    let response = client
        .process_kraken_request(tonic::Request::new(request))
        .await?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_extra_hosts;
    use kraken::kraken_service_server::{KrakenService, KrakenServiceServer};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;
    use tokio::net::TcpListener;
    use tonic::transport::server::TcpIncoming;
    use tonic::transport::Server;
    use tonic::{Request, Status};

    /// A broker that keeps what it is sent and answers with its own name.
    struct FakeBroker {
        name: &'static str,
        received: Arc<Mutex<Vec<KrakenRequest>>>,
    }

    #[tonic::async_trait]
    impl KrakenService for FakeBroker {
        async fn process_kraken_request(
            &self,
            request: Request<KrakenRequest>,
        ) -> Result<Response<KrakenResponse>, Status> {
            let request = request.into_inner();
            self.received.lock().unwrap().push(request.clone());
            Ok(Response::new(KrakenResponse {
                collector_name: request.collector_name,
                content_type: "text/plain".to_string(),
                metadata: "{}".to_string(),
                payload: self.name.as_bytes().to_vec(),
            }))
        }
    }

    /// Start a fake broker; returns its URL and what it receives.
    async fn broker(name: &'static str) -> (String, Arc<Mutex<Vec<KrakenRequest>>>) {
        let received = Arc::new(Mutex::new(Vec::new()));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let service = FakeBroker {
            name,
            received: received.clone(),
        };
        tokio::spawn(async move {
            Server::builder()
                .add_service(KrakenServiceServer::new(service))
                .serve_with_incoming(TcpIncoming::from_listener(listener, true, None).unwrap())
                .await
                .unwrap();
        });
        (format!("http://{}", addr), received)
    }

    /// A URL nothing can listen on: port 0 is never a listening port, so a
    /// connection is always refused (a port freed by another test could be
    /// taken again while the tests run side by side).
    async fn nobody() -> String {
        "http://127.0.0.1:0".to_string()
    }

    async fn wait_for(received: &Arc<Mutex<Vec<KrakenRequest>>>, count: usize) {
        for _ in 0..100 {
            if received.lock().unwrap().len() >= count {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!(
            "the broker received {} of {}",
            received.lock().unwrap().len(),
            count
        );
    }

    #[tokio::test]
    async fn every_broker_gets_the_data_and_the_main_one_answers() {
        let (main, main_received) = broker("main").await;
        let (history, history_received) = broker("history").await;
        let config = GrpcCfg {
            host: main,
            extra_hosts: vec![history],
        };

        let response = send(&config, "webhook", "application/json", "{}", b"{\"t\":1}")
            .await
            .unwrap()
            .into_inner();

        assert_eq!(response.payload, b"main");
        assert_eq!(main_received.lock().unwrap().len(), 1);
        wait_for(&history_received, 1).await;
        let copy = history_received.lock().unwrap()[0].clone();
        assert_eq!(copy, main_received.lock().unwrap()[0]);
        assert_eq!(copy.collector_name, "webhook");
        assert_eq!(copy.payload, b"{\"t\":1}");
    }

    #[tokio::test]
    async fn an_extra_broker_that_is_down_does_not_fail_the_send() {
        let (main, main_received) = broker("main").await;
        let config = GrpcCfg {
            host: main,
            extra_hosts: vec![nobody().await],
        };

        let response = send(&config, "tcp", "text/plain", "{}", b"x")
            .await
            .unwrap();

        assert_eq!(response.into_inner().payload, b"main");
        assert_eq!(main_received.lock().unwrap().len(), 1);
    }

    /// A sender told the send failed may send again: had the extra broker
    /// been given a copy, it would keep the same thing twice.
    #[tokio::test]
    async fn a_main_broker_that_is_down_fails_the_send_and_no_copy_goes_out() {
        let (history, history_received) = broker("history").await;
        let config = GrpcCfg {
            host: nobody().await,
            extra_hosts: vec![history],
        };

        assert!(send(&config, "tcp", "text/plain", "{}", b"x")
            .await
            .is_err());
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(history_received.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn copies_arrive_in_the_order_they_were_sent() {
        let (main, _) = broker("main").await;
        let (history, history_received) = broker("history").await;
        let config = GrpcCfg {
            host: main,
            extra_hosts: vec![history],
        };
        for i in 0..50u8 {
            send(&config, "serial", "text/plain", "{}", &[i])
                .await
                .unwrap();
        }
        wait_for(&history_received, 50).await;
        let order: Vec<u8> = history_received
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.payload[0])
            .collect();
        assert_eq!(order, (0..50).collect::<Vec<u8>>());
    }

    /// The text-file collector sends from a runtime that is dropped as soon
    /// as the send returns: the copy must still go out.
    #[test]
    fn a_copy_outlives_the_runtime_it_was_sent_from() {
        let setup = tokio::runtime::Runtime::new().unwrap();
        let ((main, _), (history, history_received)) =
            setup.block_on(async { (broker("main").await, broker("history").await) });
        let config = GrpcCfg {
            host: main,
            extra_hosts: vec![history],
        };
        std::thread::spawn(move || {
            let short = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            short
                .block_on(send(&config, "textfile", "text/plain", "{}", b"file"))
                .unwrap();
        })
        .join()
        .unwrap();
        setup.block_on(wait_for(&history_received, 1));
    }

    /// A broker that never answers holds up its own queue only, and the queue
    /// does not grow past its size.
    #[tokio::test]
    async fn a_broker_that_never_answers_costs_a_full_queue_and_no_more() {
        let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = format!("http://{}", silent.local_addr().unwrap());
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = silent.accept().await {
                held.push(socket);
            }
        });
        let extra = Extra::start(host, 2, usize::MAX);
        let request = KrakenRequest {
            collector_name: "camera".into(),
            content_type: "image/jpeg".into(),
            metadata: "{}".into(),
            payload: vec![0; 1024],
        };
        let queued = (0..10).filter(|_| extra.queue(request.clone())).count();
        assert!(queued <= 3, "queued {queued}");
        assert!(extra.dropped.load(Ordering::Relaxed) >= 7);
    }

    /// Large copies stop at the byte limit, before the count does, and one
    /// copy larger than the whole limit is dropped rather than queued.
    #[tokio::test]
    async fn large_copies_stop_at_the_byte_limit() {
        let silent = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = format!("http://{}", silent.local_addr().unwrap());
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((socket, _)) = silent.accept().await {
                held.push(socket);
            }
        });
        let extra = Extra::start(host, 1024, 3000);
        let frame = KrakenRequest {
            collector_name: "camera".into(),
            content_type: "image/jpeg".into(),
            metadata: "{}".into(),
            payload: vec![0; 1000],
        };
        let queued = (0..10).filter(|_| extra.queue(frame.clone())).count();
        assert_eq!(queued, 2, "two copies of about 1 KB fit in 3000 bytes");
        assert_eq!(extra.dropped.load(Ordering::Relaxed), 8);
        assert!(extra.waiting.load(Ordering::Relaxed) <= 3000);

        let huge = KrakenRequest {
            payload: vec![0; 4000],
            ..frame
        };
        assert!(!extra.queue(huge));
        assert!(extra.waiting.load(Ordering::Relaxed) <= 3000);
    }

    #[tokio::test]
    async fn send_to_reaches_only_the_broker_it_names() {
        let (main, main_received) = broker("main").await;
        let (history, history_received) = broker("history").await;

        let response = send_to(&history, "bjig", "application/json", "{}", b"{}")
            .await
            .unwrap();

        assert_eq!(response.into_inner().payload, b"history");
        assert_eq!(history_received.lock().unwrap().len(), 1);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(main_received.lock().unwrap().is_empty());
        drop(main);
    }

    #[tokio::test]
    async fn a_url_that_does_not_parse_is_an_error_not_a_panic() {
        let config = GrpcCfg {
            host: "not a url".to_string(),
            extra_hosts: Vec::new(),
        };
        assert!(send(&config, "tcp", "text/plain", "{}", b"x")
            .await
            .is_err());
    }

    #[test]
    fn the_same_broker_written_another_way_is_left_out_too() {
        let main = "http://[::1]:50051";
        assert_eq!(
            parse_extra_hosts(
                "http://localhost:50051/, HTTP://127.0.0.1:50051, http://LOCALHOST:50061, http://localhost:50061/",
                main
            ),
            ["http://LOCALHOST:50061"]
        );
        assert_eq!(
            parse_extra_hosts(
                "http://history.local:80, http://history.local",
                "http://a:1"
            ),
            ["http://history.local:80"]
        );
    }

    #[test]
    fn urls_that_cannot_be_used_are_left_out_when_read() {
        assert_eq!(
            parse_extra_hosts(
                "127.0.0.1:50061, not a url, http://:50061, http://hist:5006x, http://10.0.0.2:50061",
                "http://[::1]:50051"
            ),
            ["http://10.0.0.2:50061"]
        );
    }

    #[test]
    fn extra_hosts_are_split_and_the_main_broker_and_repeats_are_left_out() {
        let main = "http://[::1]:50051";
        assert_eq!(
            parse_extra_hosts(
                " http://127.0.0.1:50061 ,,http://[::1]:50051, http://127.0.0.1:50061,http://10.0.0.2:50051 ",
                main
            ),
            ["http://127.0.0.1:50061", "http://10.0.0.2:50051"]
        );
        assert!(parse_extra_hosts("", main).is_empty());
    }
}
