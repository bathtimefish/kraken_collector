use std::env;

#[derive(Clone, Debug)]
pub struct WebhookCfg {
    pub enable: bool,
    pub path: String,
    pub port: u16,
}

#[derive(Clone, Debug)]
pub struct MqttCfg {
    pub enable: bool,
    //pub host: String,
    pub topic: String,
    pub config_path: String,
}

#[derive(Clone, Debug)]
pub struct WebsocketCfg {
    pub enable: bool,
    pub host: String,
}

#[derive(Clone, Debug)]
pub struct IbeaconCfg {
    pub enable: bool,
    pub filter_duration: u64,
    pub allowed_uuid_filter_path: String,
}

#[derive(Clone, Debug)]
pub struct SerialCfg {
    pub enable: bool,
    pub device_name: String,
    pub port: String,
    pub baudrate: u32,
    pub timeout: u64,
}

#[derive(Clone, Debug)]
pub struct TextFileCfg {
    pub enable: bool,
    pub target_file_path: String,
    pub monitor_dir_path: String,
    pub interval_sec: u64,
    pub monitoring_mode: String,
    pub allow_create: bool,
    pub allow_modify: bool,
    pub remove_created: bool,
    pub remove_except_modified: bool,
    pub remove_all_files: bool,
    pub remove_all_folder: bool,
}

#[derive(Clone, Debug)]
pub struct CameraCfg {
    pub enable: bool,
    pub capture_interval_sec: u64,
    /// Name sent as `camera_name` (KRKNC_CAMERA_NAME). The camera's own name when not set.
    pub name: Option<String>,
    /// JPEG quality of the frames, 1-100 (KRKNC_CAMERA_JPEG_QUALITY, default 85)
    pub jpeg_quality: u8,
    /// Index of the camera to use (KRKNC_CAMERA_INDEX; on Linux the N of /dev/videoN).
    /// When not set, the cameras are tried in index order and the first that opens is used.
    pub index: Option<u32>,
}

/// Where the broker is: the gRPC server every collector sends to (KRKNC_BROKER_HOST)
#[derive(Clone, Debug)]
pub struct GrpcCfg {
    pub host: String,
    /// More brokers that get a copy of everything (KRKNC_BROKER_EXTRA_HOSTS).
    /// Their answers are not used and their failures do not hold up `host`.
    pub extra_hosts: Vec<String>,
}

/// The extra brokers in a `KRKNC_BROKER_EXTRA_HOSTS` value: comma-separated
/// URLs, blanks ignored, and the main broker and repeats left out so that no
/// broker is sent the same thing twice -- also when it is written another way
/// (see [`broker_key`]). A URL that cannot be used is reported once, here,
/// and left out.
pub fn parse_extra_hosts(value: &str, main_host: &str) -> Vec<String> {
    let main = broker_key(main_host);
    let mut seen = Vec::new();
    let mut hosts = Vec::new();
    for host in value.split(',').map(str::trim).filter(|h| !h.is_empty()) {
        let Some(key) = broker_key(host) else {
            error!(
                "KRKNC_BROKER_EXTRA_HOSTS: `{}` is not a broker URL such as http://127.0.0.1:50061; it is left out",
                host
            );
            continue;
        };
        if main.as_ref() != Some(&key) && !seen.contains(&key) {
            seen.push(key);
            hosts.push(host.to_string());
        }
    }
    hosts
}

/// What tells two broker URLs apart: the scheme, the host and the port. The
/// case, a default port, a path and which name the loopback goes by
/// (`localhost`, `127.0.0.1`, `[::1]`) are not counted. `None` when the URL
/// has no scheme, no host, or a port that is not a number.
pub fn broker_key(url: &str) -> Option<(String, String, u16)> {
    let uri = url.parse::<http::Uri>().ok()?;
    let scheme = uri.scheme_str()?.to_ascii_lowercase();
    let host = uri.host().filter(|h| !h.is_empty())?.to_ascii_lowercase();
    // a port that is written must be a number (`http://h:5006x` is no port 80:
    // `Uri` reads it as no port at all)
    let authority = uri.authority()?.as_str();
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, hp)| hp);
    if let Some((_, port)) = host_port
        .rsplit_once(':')
        .filter(|_| !host_port.ends_with(']'))
    {
        if !port.is_empty() && port.parse::<u16>().is_err() {
            return None;
        }
    }
    let port = uri.port_u16().or(match scheme.as_str() {
        "http" => Some(80),
        "https" => Some(443),
        _ => None,
    })?;
    let host = match host.as_str() {
        "localhost" | "127.0.0.1" | "[::1]" | "::1" => "loopback".to_string(),
        _ => host,
    };
    Some((scheme, host, port))
}

/// The gRPC collector: where this collector itself listens for gRPC requests
#[derive(Clone, Debug)]
pub struct GrpcCollectorCfg {
    pub enable: bool,
    /// Address to listen on (KRKNC_GRPC_HOST). Setting it enables the collector.
    pub host: String,
    /// Port to listen on (KRKNC_GRPC_PORT, default 50052)
    pub port: u16,
}

#[derive(Clone, Debug)]
pub struct EmailCfg {
    pub enable: bool,
    pub host_addr: String,
    pub smtp_port: u16,
    pub max_message_size: usize,
    pub max_attachment_size: usize,
    #[allow(dead_code)]
    pub domain: String,
    #[allow(dead_code)]
    pub auth_required: bool,
    pub allowed_senders: Vec<String>,
    // TLS settings (reserved for future implementation)
    #[allow(dead_code)]
    pub tls_enabled: bool,
    #[allow(dead_code)]
    pub tls_cert_path: Option<String>,
    #[allow(dead_code)]
    pub tls_key_path: Option<String>,
    #[allow(dead_code)]
    pub tls_require: bool,
}

#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct BjigCfg {
    pub enable: bool,
    pub device_path: String,
    pub cli_bin_path: String,
    pub data_timeout_sec: u64,
    pub action_cooldown_sec: u64,
}

#[derive(Clone, Debug)]
pub struct TcpCfg {
    pub enable: bool,
    pub host: String,
    pub port: u16,
    pub buffer_size: usize,
}

#[derive(Clone)]
#[allow(dead_code)]
pub struct Direct4bCfg {
    pub enable: bool,
    pub talk_id: String,
    pub access_token: String,
    pub api_base_url: String,
    pub cron: String,
    pub timezone: String,
    pub period: String,
    pub page_size: usize,
    pub max_pages: usize,
    pub max_batch_size: usize,
    pub request_interval_ms: u64,
    pub request_timeout_sec: u64,
    pub max_retries: u32,
    pub run_on_start: bool,
}

// Debug is implemented by hand so that the access token never reaches the logs.
impl std::fmt::Debug for Direct4bCfg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Direct4bCfg")
            .field("enable", &self.enable)
            .field("talk_id", &self.talk_id)
            .field("access_token", &"***")
            .field("api_base_url", &self.api_base_url)
            .field("cron", &self.cron)
            .field("timezone", &self.timezone)
            .field("period", &self.period)
            .field("page_size", &self.page_size)
            .field("max_pages", &self.max_pages)
            .field("max_batch_size", &self.max_batch_size)
            .field("request_interval_ms", &self.request_interval_ms)
            .field("request_timeout_sec", &self.request_timeout_sec)
            .field("max_retries", &self.max_retries)
            .field("run_on_start", &self.run_on_start)
            .finish()
    }
}

impl Default for Direct4bCfg {
    fn default() -> Self {
        // Setting the target talk id is what enables the direct4b collector.
        let direct4b_enable = env::var("KRKNC_DIRECT4B_TALK_ID").is_ok();

        Direct4bCfg {
            enable: direct4b_enable,
            talk_id: env::var("KRKNC_DIRECT4B_TALK_ID").unwrap_or_default(),
            access_token: env::var("KRKNC_DIRECT4B_ACCESS_TOKEN").unwrap_or_default(),
            api_base_url: env::var("KRKNC_DIRECT4B_API_BASE_URL")
                .unwrap_or("https://restapi.direct4b.com".to_string()),
            cron: env::var("KRKNC_DIRECT4B_CRON").unwrap_or("0 0 * * * *".to_string()),
            timezone: env::var("KRKNC_DIRECT4B_TIMEZONE").unwrap_or("Asia/Tokyo".to_string()),
            period: env::var("KRKNC_DIRECT4B_PERIOD").unwrap_or("1hour".to_string()),
            // The message list API caps a single request at 100 messages.
            page_size: env::var("KRKNC_DIRECT4B_PAGE_SIZE")
                .unwrap_or("100".to_string())
                .parse::<usize>()
                .unwrap_or(100)
                .clamp(1, 100),
            max_pages: env::var("KRKNC_DIRECT4B_MAX_PAGES")
                .unwrap_or("50".to_string())
                .parse::<usize>()
                .unwrap_or(50),
            max_batch_size: env::var("KRKNC_DIRECT4B_MAX_BATCH_SIZE")
                .unwrap_or("500".to_string())
                .parse::<usize>()
                .unwrap_or(500),
            // The message list API is rate limited to 12 requests per minute.
            request_interval_ms: env::var("KRKNC_DIRECT4B_REQUEST_INTERVAL_MS")
                .unwrap_or("5000".to_string())
                .parse::<u64>()
                .unwrap_or(5000),
            request_timeout_sec: env::var("KRKNC_DIRECT4B_REQUEST_TIMEOUT_SEC")
                .unwrap_or("30".to_string())
                .parse::<u64>()
                .unwrap_or(30),
            max_retries: env::var("KRKNC_DIRECT4B_MAX_RETRIES")
                .unwrap_or("3".to_string())
                .parse::<u32>()
                .unwrap_or(3),
            run_on_start: env::var("KRKNC_DIRECT4B_RUN_ON_START")
                .unwrap_or("false".to_string())
                .parse::<bool>()
                .unwrap_or(false),
        }
    }
}

impl Default for EmailCfg {
    fn default() -> Self {
        let mut email_enable = false;
        // Enable if any email-specific env var is set
        if env::var("KRKNC_EMAIL_HOST_ADDR").is_ok() || env::var("KRKNC_EMAIL_SMTP_PORT").is_ok() {
            email_enable = true;
        }

        let allowed_senders = env::var("KRKNC_EMAIL_ALLOWED_SENDERS")
            .unwrap_or_default()
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.trim().to_string())
            .collect();

        let tls_cert_path = env::var("KRKNC_EMAIL_TLS_CERT_PATH")
            .ok()
            .filter(|s| !s.is_empty());

        let tls_key_path = env::var("KRKNC_EMAIL_TLS_KEY_PATH")
            .ok()
            .filter(|s| !s.is_empty());

        EmailCfg {
            enable: email_enable,
            host_addr: env::var("KRKNC_EMAIL_HOST_ADDR").unwrap_or("0.0.0.0".to_string()),
            smtp_port: env::var("KRKNC_EMAIL_SMTP_PORT")
                .unwrap_or("587".to_string())
                .parse::<u16>()
                .unwrap_or(587),
            max_message_size: env::var("KRKNC_EMAIL_MAX_MESSAGE_SIZE")
                .unwrap_or("10485760".to_string())
                .parse::<usize>()
                .unwrap_or(10485760), // 10MB
            max_attachment_size: env::var("KRKNC_EMAIL_MAX_ATTACHMENT_SIZE")
                .unwrap_or("5242880".to_string())
                .parse::<usize>()
                .unwrap_or(5242880), // 5MB
            domain: env::var("KRKNC_EMAIL_DOMAIN").unwrap_or("localhost".to_string()),
            auth_required: env::var("KRKNC_EMAIL_AUTH_REQUIRED")
                .unwrap_or("false".to_string())
                .parse::<bool>()
                .unwrap_or(false),
            allowed_senders,
            tls_enabled: env::var("KRKNC_EMAIL_TLS_ENABLED")
                .unwrap_or("false".to_string())
                .parse::<bool>()
                .unwrap_or(false),
            tls_cert_path,
            tls_key_path,
            tls_require: env::var("KRKNC_EMAIL_TLS_REQUIRE")
                .unwrap_or("false".to_string())
                .parse::<bool>()
                .unwrap_or(false),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CollectorCfg {
    pub webhook: WebhookCfg,
    pub mqtt: MqttCfg,
    pub websocket: WebsocketCfg,
    pub grpc: GrpcCfg,
    pub ibeacon: IbeaconCfg,
    pub serial: SerialCfg,
    pub text_file: TextFileCfg,
    pub camera: CameraCfg,
    pub email: EmailCfg,
    #[allow(dead_code)]
    pub bjig: BjigCfg,
    pub tcp: TcpCfg,
    pub grpc_collector: GrpcCollectorCfg,
    #[allow(dead_code)]
    pub direct4b: Direct4bCfg,
}

/// The webhook URL path from KRKNC_WEBHOOK_PATH: a leading "/" is added when it is missing
/// (the README's example is `KRKNC_WEBHOOK_PATH=webhook`, which serves `/webhook`)
fn webhook_path(path: String) -> String {
    let trimmed = path.trim();
    if trimmed.starts_with('/') {
        trimmed.to_string()
    } else {
        format!("/{}", trimmed)
    }
}

impl Default for CollectorCfg {
    fn default() -> Self {
        let mut webhook_enable = false;
        let mut mqtt_enable = false;
        let mut websocket_enable = false;
        let mut ibeacon_enable = false;
        let mut serial_enable = false;
        let mut textfile_enable = false;
        let mut camera_enable = false;
        let mut bjig_enable = false;
        let mut tcp_enable = false;
        if env::var("KRKNC_WEBHOOK_PATH").is_ok() {
            webhook_enable = true;
        }
        if env::var("KRKNC_MQTT_CONFIG_PATH").is_ok() {
            mqtt_enable = true;
        }
        if env::var("KRKNC_WEBSOCKET_HOST").is_ok() {
            websocket_enable = true;
        }
        if env::var("KRKNC_IBEACON_ALLOWED_UUID_FILTER_PATH").is_ok() {
            ibeacon_enable = true;
        }
        if env::var("KRKNC_SERIAL_DEVICE_NAME").is_ok() {
            serial_enable = true;
        }
        if env::var("KRKNC_TEXTFILE_MONITOR_DIR_PATH").is_ok() {
            textfile_enable = true;
        }
        if env::var("KRKNC_CAMERA_CAPTURE_INTERVAL_SEC").is_ok() {
            camera_enable = true;
        }
        if env::var("KRKNC_BJIG_DEVICE_PATH").is_ok() {
            bjig_enable = true;
        }
        if env::var("KRKNC_TCP_HOST").is_ok() {
            tcp_enable = true;
        }
        CollectorCfg {
            grpc: {
                let host =
                    env::var("KRKNC_BROKER_HOST").unwrap_or("http://[::1]:50051".to_string());
                if broker_key(&host).is_none() {
                    error!(
                        "KRKNC_BROKER_HOST: `{}` is not a broker URL such as http://127.0.0.1:50051; \
                         nothing can be sent",
                        host
                    );
                }
                let extra_hosts = parse_extra_hosts(
                    &env::var("KRKNC_BROKER_EXTRA_HOSTS").unwrap_or_default(),
                    &host,
                );
                GrpcCfg { host, extra_hosts }
            },
            webhook: WebhookCfg {
                enable: webhook_enable,
                path: webhook_path(
                    env::var("KRKNC_WEBHOOK_PATH").unwrap_or("/webhook".to_string()),
                ),
                port: env::var("KRKNC_WEBHOOK_PORT")
                    .unwrap_or("2792".to_string())
                    .parse::<u16>()
                    .unwrap(),
            },
            mqtt: MqttCfg {
                enable: mqtt_enable,
                //host: env::var("KRKNC_MQTT_HOST").unwrap_or("127.0.0.1:1883".to_string()),
                topic: env::var("KRKNC_MQTT_TOPIC").unwrap_or("kraken".to_string()),
                config_path: env::var("KRKNC_MQTT_CONFIG_PATH")
                    .unwrap_or("config/mqttd.conf".to_string()),
            },
            websocket: WebsocketCfg {
                enable: websocket_enable,
                host: env::var("KRKNC_WEBSOCKET_HOST").unwrap_or("127.0.0.1:2794".to_string()),
            },
            ibeacon: IbeaconCfg {
                enable: ibeacon_enable,
                filter_duration: env::var("KRKNC_IBEACON_FILTER_DURATION_SEC")
                    .unwrap_or("1".to_string())
                    .parse::<u64>()
                    .unwrap(),
                allowed_uuid_filter_path: env::var("KRKNC_IBEACON_ALLOWED_UUID_FILTER_PATH")
                    .unwrap_or("config/allowed_uuids.yml".to_string()),
            },
            serial: SerialCfg {
                enable: serial_enable,
                device_name: env::var("KRKNC_SERIAL_DEVICE_NAME").unwrap_or("unknown".to_string()),
                port: env::var("KRKNC_SERIAL_PORT").unwrap_or("/dev/ttyACM0".to_string()),
                baudrate: env::var("KRKNC_SERIAL_BAUDRATE")
                    .unwrap_or("9600".to_string())
                    .parse::<u32>()
                    .unwrap(),
                timeout: env::var("KRKNC_SERIAL_TIMEOUT_SEC")
                    .unwrap_or("10".to_string())
                    .parse::<u64>()
                    .unwrap(),
            },
            text_file: TextFileCfg {
                enable: textfile_enable,
                target_file_path: env::var("KRKNC_TEXTFILE_TARGET_FILE_PATH")
                    .unwrap_or("data/data.txt".to_string()),
                monitor_dir_path: env::var("KRKNC_TEXTFILE_MONITOR_DIR_PATH")
                    .unwrap_or("data/".to_string()),
                interval_sec: env::var("KRKNC_TEXTFILE_GET_INTERVAL_SEC")
                    .unwrap_or("10".to_string())
                    .parse::<u64>()
                    .unwrap(),
                monitoring_mode: env::var("KRKNC_TEXTFILE_MONITORING_MODE")
                    .unwrap_or("time_interval".to_string()),
                allow_create: env::var("KRKNC_TEXTFILE_ALLOW_CREATE")
                    .unwrap_or("true".to_string())
                    .parse::<bool>()
                    .unwrap(),
                allow_modify: env::var("KRKNC_TEXTFILE_ALLOW_MODIFY")
                    .unwrap_or("true".to_string())
                    .parse::<bool>()
                    .unwrap(),
                remove_created: env::var("KRKNC_TEXTFILE_REMOVE_CREATED_FILE_AFTER_READ")
                    .unwrap_or("false".to_string())
                    .parse::<bool>()
                    .unwrap(),
                remove_except_modified: env::var(
                    "KRKNC_TEXTFILE_REMOVE_FILES_EXCEPT_MODIFIED_AFTER_READ",
                )
                .unwrap_or("false".to_string())
                .parse::<bool>()
                .unwrap(),
                remove_all_files: env::var("KRKNC_TEXTFILE_REMOVE_ALL_FILES_AFTER_READ")
                    .unwrap_or("false".to_string())
                    .parse::<bool>()
                    .unwrap(),
                remove_all_folder: env::var("KRKNC_TEXTFILE_REMOVE_ALL_FOLDER_AFTER_READ")
                    .unwrap_or("false".to_string())
                    .parse::<bool>()
                    .unwrap(),
            },
            camera: CameraCfg {
                enable: camera_enable,
                capture_interval_sec: env::var("KRKNC_CAMERA_CAPTURE_INTERVAL_SEC")
                    .unwrap_or("5".to_string())
                    .parse::<u64>()
                    .unwrap(),
                name: env::var("KRKNC_CAMERA_NAME")
                    .ok()
                    .filter(|n| !n.trim().is_empty()),
                jpeg_quality: env::var("KRKNC_CAMERA_JPEG_QUALITY")
                    .unwrap_or("85".to_string())
                    .parse::<u8>()
                    .unwrap()
                    .clamp(1, 100),
                index: env::var("KRKNC_CAMERA_INDEX")
                    .ok()
                    .filter(|i| !i.trim().is_empty())
                    .map(|i| i.trim().parse::<u32>().unwrap()),
            },
            email: EmailCfg::default(),
            bjig: BjigCfg {
                enable: bjig_enable,
                device_path: env::var("KRKNC_BJIG_DEVICE_PATH")
                    .unwrap_or("/dev/ttyACM0".to_string()),
                cli_bin_path: env::var("KRKNC_BJIG_CLI_BIN_PATH")
                    .unwrap_or("./bin/bjig".to_string()),
                data_timeout_sec: env::var("KRKNC_BJIG_DATA_TIMEOUT_SEC")
                    .unwrap_or("300".to_string())
                    .parse::<u64>()
                    .unwrap(),
                action_cooldown_sec: env::var("KRKNC_BJIG_ACTION_COOLDOWN_SEC")
                    .unwrap_or("30".to_string())
                    .parse::<u64>()
                    .unwrap(),
            },
            tcp: TcpCfg {
                enable: tcp_enable,
                host: env::var("KRKNC_TCP_HOST").unwrap_or("0.0.0.0".to_string()),
                port: env::var("KRKNC_TCP_PORT")
                    .unwrap_or("9000".to_string())
                    .parse::<u16>()
                    .unwrap_or(9000),
                buffer_size: env::var("KRKNC_TCP_BUFFER_SIZE")
                    .unwrap_or("4096".to_string())
                    .parse::<usize>()
                    .unwrap_or(4096),
            },
            grpc_collector: GrpcCollectorCfg {
                enable: env::var("KRKNC_GRPC_HOST").is_ok(),
                host: env::var("KRKNC_GRPC_HOST").unwrap_or("0.0.0.0".to_string()),
                port: env::var("KRKNC_GRPC_PORT")
                    .unwrap_or("50052".to_string())
                    .parse::<u16>()
                    .unwrap_or(50052),
            },
            direct4b: Direct4bCfg::default(),
        }
    }
}
