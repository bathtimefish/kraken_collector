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
//! as before, and hands each extra broker a copy on the side: their answers
//! are not used, and one that is down or slow neither delays nor fails the
//! send. A copy that fails is logged and not sent again; a collector that
//! keeps its own record of what it has sent can deliver to each broker itself
//! with [`send_to`] instead.

use http::Uri;
use kraken::kraken_service_client::KrakenServiceClient;
use kraken::{KrakenRequest, KrakenResponse};
use tonic::Response;

use crate::config::GrpcCfg;

pub mod kraken {
    tonic::include_proto!("kraken");
}

type SendError = Box<dyn std::error::Error + Send + Sync>;

/// Send to the main broker and answer with its response; copy to the extra
/// brokers on the side.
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
    for host in &config.extra_hosts {
        let host = host.clone();
        let request = request.clone();
        tokio::spawn(async move {
            if let Err(e) = send_request(&host, request).await {
                warn!("Failed to send a copy to the extra broker {}: {}", host, e);
            }
        });
    }
    send_request(&config.host, request).await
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

    /// A URL nothing listens on.
    async fn nobody() -> String {
        let unused = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let host = format!("http://{}", unused.local_addr().unwrap());
        drop(unused);
        host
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

    #[tokio::test]
    async fn a_main_broker_that_is_down_fails_the_send_and_the_extra_still_gets_a_copy() {
        let (history, history_received) = broker("history").await;
        let config = GrpcCfg {
            host: nobody().await,
            extra_hosts: vec![history],
        };

        assert!(send(&config, "tcp", "text/plain", "{}", b"x")
            .await
            .is_err());
        wait_for(&history_received, 1).await;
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
