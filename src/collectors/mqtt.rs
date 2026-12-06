use super::Collector;
use super::CollectorFactory;
use crate::broker_client;
use crate::config::CollectorCfg;
use rumqttd::{Broker, Config, Notification, Transport};

/// The sections of a rumqttd configuration that ask for TLS.
///
/// rumqttd is built without TLS (see Cargo.toml). Built that way, it accepts
/// plaintext connections on a listener whose settings ask for TLS, and panics
/// on a bridge over TLS, so the collector refuses such a configuration rather
/// than run it.
fn tls_settings(config: &Config) -> Vec<String> {
    let mut found = Vec::new();
    for (kind, servers) in [("v4", &config.v4), ("v5", &config.v5), ("ws", &config.ws)] {
        let mut names: Vec<String> = servers
            .iter()
            .flatten()
            .filter(|(_, server)| server.tls.is_some())
            .map(|(id, _)| format!("[{kind}.{id}]"))
            .collect();
        names.sort();
        found.extend(names);
    }
    if let Some(bridge) = &config.bridge {
        if matches!(bridge.transport, Transport::Tls { .. }) {
            found.push("[bridge]".to_string());
        }
    }
    found
}

pub struct Mqtt {
    config: CollectorCfg,
}

pub struct MqttFactory {
    config: CollectorCfg,
}

impl MqttFactory {
    pub fn new(config: CollectorCfg) -> Self {
        Self { config }
    }
}

impl CollectorFactory for MqttFactory {
    fn create(&self) -> Box<dyn Collector> {
        Box::new(Mqtt {
            config: self.config.clone(),
        })
    }
}

impl Collector for Mqtt {
    fn name(&self) -> &'static str {
        "mqtt"
    }

    fn is_enable(&self) -> bool {
        self.config.mqtt.enable
    }

    #[tokio::main(flavor = "current_thread")]
    async fn start(&self) -> Result<(), anyhow::Error> {
        let config = config::Config::builder()
            .add_source(config::File::with_name(
                &self.config.mqtt.config_path.to_owned(),
            ))
            .build()
            .unwrap();
        let config: Config = config.try_deserialize().unwrap();
        let tls = tls_settings(&config);
        if !tls.is_empty() {
            return Err(anyhow::anyhow!(
                "TLS is not supported by the MQTT collector, but {} asks for it in {}; remove the TLS settings",
                self.config.mqtt.config_path,
                tls.join(", ")
            ));
        }
        let config_for_info = config.clone();
        let mut broker = Broker::new(config);

        let (mut tx, mut rx) = broker.link("kraken").unwrap();

        std::thread::spawn(move || {
            if let Err(e) = broker.start() {
                error!("Failed to start MQTT Broker: {}", e);
            } else {
                debug!("MQTT Broker was started.");
            }
        });

        tx.subscribe(&self.config.mqtt.topic).unwrap();

        // Log TCP MQTT v4 endpoint
        if let Some(server) = config_for_info.v4.as_ref().and_then(|v4| v4.get("1")) {
            debug!(
                "MQTT Broker was started that is listening on {} (TCP v4)",
                server.listen
            );
        }

        // Log TCP MQTT v5 endpoint
        if let Some(server) = config_for_info.v5.as_ref().and_then(|v5| v5.get("1")) {
            debug!(
                "MQTT Broker was started that is listening on {} (TCP v5)",
                server.listen
            );
        }

        // Log WebSocket endpoint
        if let Some(ws_server) = config_for_info.ws.as_ref().and_then(|ws| ws.get("1")) {
            debug!(
                "MQTT Broker was started that is listening on {} (WebSocket)",
                ws_server.listen
            );
        }

        loop {
            if let Some(notification) = rx.recv().unwrap() {
                match notification {
                    Notification::Forward(forward) => {
                        debug!("Forward: {:?}", forward);
                        let message = String::from_utf8_lossy(&forward.publish.payload);
                        let sent = broker_client::send(
                            &self.config.grpc,
                            "mqtt",
                            "application/json",
                            "{}",
                            message.as_bytes(),
                        )
                        .await;
                        if let Err(e) = sent {
                            error!("Failed to send to grpc: {:?}", e);
                        } else {
                            debug!("Sent message to grpc server: {:?}", sent);
                        }
                    }
                    v => {
                        trace!("{:?}", v);
                    }
                }
            } else {
                error!("MQTT Broker disconnected");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(toml: &str) -> Config {
        config::Config::builder()
            .add_source(config::File::from_str(toml, config::FileFormat::Toml))
            .build()
            .unwrap()
            .try_deserialize()
            .unwrap()
    }

    const BASE: &str = include_str!("../../config/rumqttd.toml");

    #[test]
    fn the_shipped_configuration_asks_for_no_tls() {
        assert!(tls_settings(&parse(BASE)).is_empty());
    }

    #[test]
    fn a_listener_or_a_bridge_over_tls_is_found() {
        let tls = r##"
[v4.2]
name = "v4-2"
listen = "0.0.0.0:8883"
next_connection_delay_ms = 10
    [v4.2.tls]
    capath = "/etc/tls/ca.cert.pem"
    certpath = "/etc/tls/server.cert.pem"
    keypath = "/etc/tls/server.key.pem"
    [v4.2.connections]
    connection_timeout_ms = 60000
    max_payload_size = 20480
    max_inflight_count = 100

[ws.2]
name = "ws-2"
listen = "0.0.0.0:8081"
next_connection_delay_ms = 1
    [ws.2.tls]
    certpath = "/etc/tls/server.cert.pem"
    keypath = "/etc/tls/server.key.pem"
    [ws.2.connections]
    connection_timeout_ms = 60000
    max_payload_size = 20480
    max_inflight_count = 500

[bridge]
name = "bridge-1"
addr = "localhost:8883"
qos = 0
sub_path = "#"
reconnection_delay = 5
ping_delay = 5
timeout_delay = 5
    [bridge.connections]
    connection_timeout_ms = 60000
    max_payload_size = 20480
    max_inflight_count = 500
    dynamic_filters = true
    [bridge.transport.tls]
    ca = "ca.cert.pem"
"##;
        assert_eq!(
            tls_settings(&parse(&format!("{BASE}\n{tls}"))),
            ["[v4.2]", "[ws.2]", "[bridge]"]
        );
    }
}
