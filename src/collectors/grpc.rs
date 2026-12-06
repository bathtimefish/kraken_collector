//! gRPC collector: takes over gRPC what the other collectors take over HTTP,
//! MQTT or TCP.
//!
//! It serves the same `kraken.KrakenService` the broker does. A sender calls
//! `ProcessKrakenRequest` here exactly as it would call the broker; the
//! request goes on to the broker unchanged, and the broker's answer goes back
//! to the sender as the response. So a program that already talks to a broker
//! can be pointed at a collector instead, and a new one needs nothing but the
//! proto in `proto/kraken.proto`.
//!
//! Unlike the webhook collector, the sender chooses `collector_name`,
//! `content_type` and `metadata` itself -- they are fields of the request.
//! Brokers route on `collector_name`, so it is passed on as given; only an
//! empty one is replaced, with `grpc`.

use std::net::Ipv6Addr;

use tokio::net::TcpListener;
use tonic::transport::server::TcpIncoming;
use tonic::transport::Server;
use tonic::{Request, Response, Status};

use super::{Collector, CollectorFactory};
use crate::broker_client;
use crate::broker_client::kraken::kraken_service_server::{KrakenService, KrakenServiceServer};
use crate::broker_client::kraken::{KrakenRequest, KrakenResponse};
use crate::config::{CollectorCfg, GrpcCfg};

/// The `collector_name` a request is sent under when it names none.
const NAME: &str = "grpc";

/// Passes each request on to the broker and its answer back.
struct Relay {
    broker: GrpcCfg,
}

#[tonic::async_trait]
impl KrakenService for Relay {
    async fn process_kraken_request(
        &self,
        request: Request<KrakenRequest>,
    ) -> Result<Response<KrakenResponse>, Status> {
        let peer = request
            .remote_addr()
            .map(|addr| addr.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        let request = request.into_inner();
        let collector_name = if request.collector_name.is_empty() {
            NAME
        } else {
            request.collector_name.as_str()
        };
        debug!(
            "Received {} bytes from {} (collector_name={}, content_type={})",
            request.payload.len(),
            peer,
            collector_name,
            request.content_type
        );

        match broker_client::send(
            &self.broker,
            collector_name,
            &request.content_type,
            &request.metadata,
            &request.payload,
        )
        .await
        {
            Ok(response) => {
                debug!("Sent message from {} to grpc server", peer);
                Ok(Response::new(response.into_inner()))
            }
            Err(e) => {
                error!("Failed to send to grpc: {:?}", e);
                Err(broker_failure(e.as_ref()))
            }
        }
    }
}

/// What to tell the sender when the broker did not take its request.
///
/// A broker that answered with an error has said something the sender can act
/// on, so its status goes back as it is. Anything else means the broker could
/// not be reached, which is not the sender's doing and may pass.
fn broker_failure(error: &(dyn std::error::Error + Send + Sync + 'static)) -> Status {
    match error.downcast_ref::<Status>() {
        Some(status) => Status::new(status.code(), status.message()),
        None => Status::unavailable(format!("The broker could not be reached: {}", error)),
    }
}

/// The address to listen on, as `TcpListener::bind` takes it.
///
/// An IPv6 address needs brackets before a port can follow it; one given
/// without them (`::1`) gets them here.
fn listen_address(host: &str, port: u16) -> String {
    let host = host.trim();
    if host.parse::<Ipv6Addr>().is_ok() {
        format!("[{}]:{}", host, port)
    } else {
        format!("{}:{}", host, port)
    }
}

/// Serve on `listener` until the server fails.
async fn serve(listener: TcpListener, broker: GrpcCfg) -> Result<(), anyhow::Error> {
    let incoming = TcpIncoming::from_listener(listener, true, None)
        .map_err(|e| anyhow::anyhow!("Failed to accept gRPC connections: {}", e))?;
    Server::builder()
        .add_service(KrakenServiceServer::new(Relay { broker }))
        .serve_with_incoming(incoming)
        .await?;
    Ok(())
}

pub struct Grpc {
    config: CollectorCfg,
}

pub struct GrpcFactory {
    config: CollectorCfg,
}

impl GrpcFactory {
    pub fn new(config: CollectorCfg) -> Self {
        Self { config }
    }
}

impl CollectorFactory for GrpcFactory {
    fn create(&self) -> Box<dyn Collector> {
        Box::new(Grpc {
            config: self.config.clone(),
        })
    }
}

impl Collector for Grpc {
    fn name(&self) -> &'static str {
        NAME
    }

    fn is_enable(&self) -> bool {
        self.config.grpc_collector.enable
    }

    #[tokio::main(flavor = "current_thread")]
    async fn start(&self) -> Result<(), anyhow::Error> {
        let config = &self.config.grpc_collector;
        let addr = listen_address(&config.host, config.port);
        let listener = TcpListener::bind(&addr)
            .await
            .map_err(|e| anyhow::anyhow!("Failed to listen on {}: {}", addr, e))?;
        info!("gRPC collector listening on {}", addr);
        serve(listener, self.config.grpc.clone()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker_client::kraken::kraken_service_client::KrakenServiceClient;
    use std::sync::{Arc, Mutex};
    use tonic::Code;

    /// A broker that keeps what it is sent and answers with the payload
    /// reversed -- or refuses, when the content type says to.
    #[derive(Default)]
    struct FakeBroker {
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
            if request.content_type == "refuse/me" {
                return Err(Status::invalid_argument("the broker does not take this"));
            }
            Ok(Response::new(KrakenResponse {
                collector_name: request.collector_name,
                content_type: "application/json".to_string(),
                metadata: r#"{"response_type":"test"}"#.to_string(),
                payload: request.payload.into_iter().rev().collect(),
            }))
        }
    }

    /// Start a fake broker and a collector in front of it. Returns what the
    /// broker receives and a client connected to the collector.
    async fn collector_in_front_of_a_broker() -> (
        Arc<Mutex<Vec<KrakenRequest>>>,
        KrakenServiceClient<tonic::transport::Channel>,
    ) {
        let broker = FakeBroker::default();
        let received = broker.received.clone();
        let broker_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let broker_addr = broker_listener.local_addr().unwrap();
        tokio::spawn(async move {
            Server::builder()
                .add_service(KrakenServiceServer::new(broker))
                .serve_with_incoming(
                    TcpIncoming::from_listener(broker_listener, true, None).unwrap(),
                )
                .await
                .unwrap();
        });

        let client = collector_for(format!("http://{}", broker_addr)).await;
        (received, client)
    }

    /// Start a collector that sends to `broker_host`, and connect to it.
    async fn collector_for(broker_host: String) -> KrakenServiceClient<tonic::transport::Channel> {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(serve(
            listener,
            GrpcCfg {
                host: broker_host,
                extra_hosts: Vec::new(),
            },
        ));
        KrakenServiceClient::connect(format!("http://{}", addr))
            .await
            .unwrap()
    }

    fn request(collector_name: &str, content_type: &str) -> KrakenRequest {
        KrakenRequest {
            collector_name: collector_name.to_string(),
            content_type: content_type.to_string(),
            metadata: r#"{"site":"plant-1"}"#.to_string(),
            payload: vec![1, 2, 3],
        }
    }

    /// The whole point: a sender talks to the collector as it would to the
    /// broker, and nothing in between rewrites what it said or what it hears.
    #[tokio::test]
    async fn a_request_reaches_the_broker_as_sent_and_the_answer_comes_back() {
        let (received, mut client) = collector_in_front_of_a_broker().await;
        let sent = request("my-sensor", "application/octet-stream");

        let response = client
            .process_kraken_request(sent.clone())
            .await
            .unwrap()
            .into_inner();

        assert_eq!(*received.lock().unwrap(), [sent]);
        assert_eq!(response.collector_name, "my-sensor");
        assert_eq!(response.content_type, "application/json");
        assert_eq!(response.metadata, r#"{"response_type":"test"}"#);
        assert_eq!(response.payload, [3, 2, 1]);
    }

    /// Brokers route on the name, and drop a request that has none.
    #[tokio::test]
    async fn a_request_that_names_no_collector_is_sent_as_grpc() {
        let (received, mut client) = collector_in_front_of_a_broker().await;

        client
            .process_kraken_request(request("", "text/plain"))
            .await
            .unwrap();

        assert_eq!(received.lock().unwrap()[0].collector_name, "grpc");
    }

    #[tokio::test]
    async fn what_the_broker_refuses_is_refused_to_the_sender_in_the_brokers_words() {
        let (_received, mut client) = collector_in_front_of_a_broker().await;

        let status = client
            .process_kraken_request(request("my-sensor", "refuse/me"))
            .await
            .unwrap_err();

        assert_eq!(status.code(), Code::InvalidArgument);
        assert_eq!(status.message(), "the broker does not take this");
    }

    /// The sender is told, rather than answered as if all were well: it is
    /// the only one who can send again.
    #[tokio::test]
    async fn a_broker_that_cannot_be_reached_is_reported_as_unavailable() {
        // A port nothing listens on
        let unused = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let broker_host = format!("http://{}", unused.local_addr().unwrap());
        drop(unused);
        let mut client = collector_for(broker_host).await;

        let status = client
            .process_kraken_request(request("my-sensor", "text/plain"))
            .await
            .unwrap_err();

        assert_eq!(status.code(), Code::Unavailable);
        assert!(status.message().contains("broker"), "{}", status.message());
    }

    #[test]
    fn an_ipv6_address_is_bracketed_before_its_port() {
        assert_eq!(listen_address("0.0.0.0", 50052), "0.0.0.0:50052");
        assert_eq!(listen_address("::1", 50052), "[::1]:50052");
        assert_eq!(listen_address("[::1]", 50052), "[::1]:50052");
        assert_eq!(listen_address(" localhost ", 50052), "localhost:50052");
    }
}
