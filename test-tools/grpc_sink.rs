// A broker stand-in for checking what a collector delivers.
//
// `test-grpc` echoes the payload back, which a collector reads as an action,
// and prints every byte of it. This one prints a summary of each request and
// answers with nothing: enough to see whether a camera's picture made it
// through the collector whole.
use kraken::kraken_service_server::{KrakenService, KrakenServiceServer};
use kraken::{KrakenRequest, KrakenResponse};
use tonic::{transport::Server, Request, Response, Status};

pub mod kraken {
    tonic::include_proto!("kraken");
}

#[derive(Debug, Default)]
pub struct Sink {}

/// CRC-32 (IEEE), the checksum a camera puts after its picture.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0;
    for c in text.bytes() {
        if c == b'=' {
            break;
        }
        let value = TABLE.iter().position(|t| *t == c)? as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

#[tonic::async_trait]
impl KrakenService for Sink {
    async fn process_kraken_request(
        &self,
        request: Request<KrakenRequest>,
    ) -> Result<Response<KrakenResponse>, Status> {
        let req = request.get_ref();
        let mut summary = format!(
            "collector={} metadata={} payload_bytes={}",
            req.collector_name,
            req.metadata,
            req.payload.len()
        );
        if let Ok(json) = serde_json::from_slice::<serde_json::Value>(&req.payload) {
            for key in ["sensor_id", "module_device_id", "image_status", "image_size", "image_crc", "uplink_trigger", "command_id", "type", "status", "message", "tick", "picture_in", "image_dropped", "image_path"] {
                if let Some(value) = json.get(key) {
                    summary.push_str(&format!(" {}={}", key, value));
                }
            }
            if let Some(encoded) = json.get("image_base64").and_then(|v| v.as_str()) {
                match decode_base64(encoded) {
                    Some(image) => {
                        let jpeg = image.starts_with(&[0xFF, 0xD8]) && image.ends_with(&[0xFF, 0xD9]);
                        summary.push_str(&format!(
                            " picture_bytes={} picture_crc={:08X} jpeg={}",
                            image.len(),
                            crc32(&image),
                            jpeg
                        ));
                    }
                    None => summary.push_str(" picture=undecodable"),
                }
            }
        }
        // An action waiting in SINK_ACTION_FILE goes out with the next answer,
        // whatever the request was, and the file is removed: the way a broker
        // hands an action to a collector.
        let action = std::env::var("SINK_ACTION_FILE")
            .ok()
            .and_then(|path| {
                let body = std::fs::read(&path).ok()?;
                std::fs::remove_file(&path).ok()?;
                Some(body)
            })
            .unwrap_or_default();
        let is_poll = req.metadata.contains("\"poll\"");
        if !action.is_empty() {
            println!("{} unix_ms={} -> action handed over ({} bytes)", summary, unix_ms(), action.len());
        } else if !is_poll {
            // A collector asking for actions does so every few seconds; only
            // the ones that carry something are worth a line.
            println!("{}", summary);
        }
        Ok(Response::new(KrakenResponse {
            collector_name: req.collector_name.clone(),
            content_type: String::new(),
            metadata: String::new(),
            payload: action,
        }))
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr = std::env::var("SINK_ADDR").unwrap_or("[::1]:50061".to_string()).parse()?;
    println!("sink listening on {}", addr);
    Server::builder()
        .add_service(KrakenServiceServer::new(Sink::default()))
        .serve(addr)
        .await?;
    Ok(())
}
