use alvio_core::{AlvioConfig, AlvioResult};
use alvio_egress::RecordingManager;
use alvio_hooks::WebhookDispatcher;
use alvio_observe::init_telemetry;
use alvio_protocol::PeerRole;
use alvio_relay::{build_relay_app, SfuMediaEngine};
use alvio_signal::{AlvioJwtClaims, AuthVerifier, RoomRegistry};
use alvio_storage::LocalStorage;
use clap::{Parser, Subcommand};
use std::net::{IpAddr, TcpListener as StdTcpListener, UdpSocket as StdUdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use tracing::{info, warn};

#[derive(Parser, Debug)]
#[command(
    name = "alvio-relay",
    about = "AlvioRelay: Rust-Native Self-Hosted Real-Time Media Infrastructure",
    version = env!("CARGO_PKG_VERSION")
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Path to configuration file (defaults to ./alvio-relay.toml)
    #[arg(short, long, global = true)]
    config: Option<PathBuf>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Start the AlvioRelay core media & signaling server
    Start {
        /// Override HTTP/WS port
        #[arg(short, long)]
        port: Option<u16>,
    },
    /// Validate configuration and network setup without running the server
    Check,
    /// Run a full environment diagnostic (ports, FFmpeg, CPU, quickstart URLs)
    Doctor,
    /// Display resolved configuration
    Config,
    /// Mint a signed HS256 JWT access token for a room
    Token {
        /// Allowed room identifier
        #[arg(long)]
        room: String,
        /// Subject / user identifier
        #[arg(long)]
        sub: String,
        /// Optional display name claim
        #[arg(long)]
        name: Option<String>,
        /// Role: host, moderator, participant, or viewer
        #[arg(long, default_value = "participant")]
        role: String,
        /// Token lifetime in seconds
        #[arg(long, default_value_t = 3600)]
        ttl_secs: u64,
        /// Override signing secret (defaults to config auth.secret_key)
        #[arg(long)]
        secret: Option<String>,
    },
    /// Display version and build information
    Version,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let config_path = cli
        .config
        .unwrap_or_else(|| PathBuf::from("alvio-relay.toml"));

    match cli.command.unwrap_or(Commands::Start { port: None }) {
        Commands::Version => {
            println!("AlvioRelay Media Server v{}", env!("CARGO_PKG_VERSION"));
            println!(
                "Architecture: {}-{}",
                std::env::consts::OS,
                std::env::consts::ARCH
            );
            println!("License: MIT OR Apache-2.0");
        }
        Commands::Check => match AlvioConfig::load_from_file_or_default(&config_path) {
            Ok(config) => {
                println!("Configuration '{}' is VALID.", config_path.display());
                println!("Node ID    : {}", config.server.node_id);
                println!(
                    "Bind Addr  : {}:{}",
                    config.server.bind_address, config.server.http_port
                );
                println!("RTC UDP    : {}", config.rtc.udp_port);
                println!("Auth       : {}", config.auth.provider);
                println!("Ingress    : {}", config.ingress.enabled);
                println!("Egress     : {}", config.egress.enabled);
            }
            Err(e) => {
                eprintln!("Configuration check FAILED: {e}");
                std::process::exit(1);
            }
        },
        Commands::Doctor => {
            run_doctor(&config_path);
        }
        Commands::Config => {
            let config = AlvioConfig::load_from_file_or_default(&config_path)?;
            let json = serde_json::to_string_pretty(&config.redacted())?;
            println!("{json}");
        }
        Commands::Token {
            room,
            sub,
            name,
            role,
            ttl_secs,
            secret,
        } => {
            let config = AlvioConfig::load_from_file_or_default(&config_path)?;
            let signing_secret = secret
                .or(config.auth.secret_key)
                .filter(|s| !s.trim().is_empty())
                .ok_or("Missing signing secret: pass --secret or set auth.secret_key / ALVIO_AUTH_SECRET_KEY")?;
            let parsed_role = match role.to_ascii_lowercase().as_str() {
                "host" => PeerRole::Host,
                "moderator" => PeerRole::Moderator,
                "participant" => PeerRole::Participant,
                "viewer" => PeerRole::Viewer,
                other => {
                    return Err(format!(
                        "Unsupported role '{other}': expected host, moderator, participant, or viewer"
                    )
                    .into());
                }
            };
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let claims = AlvioJwtClaims {
                sub,
                name,
                room: Some(room),
                role: parsed_role,
                exp: now.saturating_add(ttl_secs),
                nbf: Some(now.saturating_sub(5)),
                iss: Some(config.server.node_id),
            };
            println!("{}", AuthVerifier::sign_hs256(&signing_secret, &claims)?);
        }
        Commands::Start { port } => {
            let mut config = AlvioConfig::load_from_file_or_default(&config_path)?;
            if let Some(p) = port {
                config.server.http_port = p;
                config.server.ws_port = p;
            }

            init_telemetry(&config.server.log_level)?;
            print_banner(&config);

            info!(
                node_id = %config.server.node_id,
                http_port = config.server.http_port,
                rtc_udp_port = config.rtc.udp_port,
                auth_provider = %config.auth.provider,
                "AlvioRelay server initialized in-memory"
            );

            run_server_lifecycle(&config).await?;
        }
    }

    Ok(())
}

fn run_doctor(config_path: &PathBuf) {
    println!("AlvioRelay Doctor v{}", env!("CARGO_PKG_VERSION"));
    println!("----------------------------------------------");

    let config = match AlvioConfig::load_from_file_or_default(config_path) {
        Ok(cfg) => {
            println!("[OK] Config valid ({})", config_path.display());
            cfg
        }
        Err(e) => {
            println!("[ERR] Config invalid: {e}");
            return;
        }
    };

    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    println!("[OK] CPU logical cores: {cores}");

    let tcp_addr = format!("{}:{}", config.server.bind_address, config.server.http_port);
    match StdTcpListener::bind(&tcp_addr) {
        Ok(_) => println!("[OK] TCP HTTP/WS port available: {tcp_addr}"),
        Err(e) => println!("[WARN] TCP HTTP/WS port unavailable ({tcp_addr}): {e}"),
    }

    let udp_addr = format!("{}:{}", config.server.bind_address, config.rtc.udp_port);
    match StdUdpSocket::bind(&udp_addr) {
        Ok(_) => println!("[OK] UDP RTC media port available: {udp_addr}"),
        Err(e) => println!("[WARN] UDP RTC media port unavailable ({udp_addr}): {e}"),
    }

    for tool in ["ffmpeg", "ffprobe"] {
        match std::process::Command::new(tool).arg("-version").output() {
            Ok(out) if out.status.success() => {
                let first = String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .next()
                    .unwrap_or("installed")
                    .to_string();
                println!("[OK] {tool}: {first}");
            }
            _ => println!(
                "[INFO] {tool} not found (Pure-Rust NativeWebM recording still works without FFmpeg)"
            ),
        }
    }

    let host = if config.server.bind_address == "0.0.0.0" {
        "127.0.0.1"
    } else {
        config.server.bind_address.as_str()
    };
    let port = config.server.http_port;
    println!("\nQuickstart Endpoints:");
    println!("  Signaling WS : ws://{host}:{port}/ws");
    println!("  Health / Rdy : http://{host}:{port}/health  |  /ready");
    println!("  Prometheus   : http://{host}:{port}/metrics");
    println!("  Rooms API    : http://{host}:{port}/api/rooms");
    println!("  Tokens API   : http://{host}:{port}/api/tokens");
    println!("  Egress API   : http://{host}:{port}/api/egress");
    println!(
        "  WHIP Ingest  : http://{host}:{port}/whip/{{room_id}} (enabled={})",
        config.ingress.enabled
    );
    println!(
        "  WHEP Egress  : http://{host}:{port}/whep/{{room_id}} (enabled={})",
        config.ingress.enabled
    );
}

fn print_banner(config: &AlvioConfig) {
    println!(
        r#"
       ___    __      _       ____      __           
      /   |  / /_  __(_)___  / __ \___ / /___ ___  __
     / /| | / / / / / / __ \/ /_/ / _ \/ / __ `/ / / /
    / ___ |/ / /_/ / / /_/ / _, _/  __/ / /_/ / /_/ / 
   /_/  |_/_/\__,_/_/\____/_/ |_|\___/_/\__,_/\__, /  
                                             /____/   
   Rust-Native Self-Hosted Real-Time Media Infrastructure
   Version: {} | Node: {}
"#,
        env!("CARGO_PKG_VERSION"),
        config.server.node_id
    );
}

async fn run_server_lifecycle(config: &AlvioConfig) -> AlvioResult<()> {
    let registry = RoomRegistry::new(config.room.max_peers_per_room);

    let rtc_addr = config.rtc_udp_socket_addr()?;
    let external_ip: Option<IpAddr> = if config.rtc.use_external_ip {
        config
            .rtc
            .external_ip
            .as_deref()
            .and_then(|s| s.parse().ok())
    } else {
        None
    };

    let media_engine = SfuMediaEngine::bind(rtc_addr, external_ip).await?;
    let media_addr = media_engine.local_addr();
    let media_handle = media_engine.spawn_media_loop();

    let webhook_dispatcher = WebhookDispatcher::new(&config.webhooks);
    if webhook_dispatcher.is_enabled() {
        info!(
            endpoint = ?config.webhooks.endpoint_url,
            "Webhook dispatcher enabled"
        );
    }

    media_engine.set_webhooks(webhook_dispatcher.clone());
    media_engine.set_signaling_registry(registry.clone());

    let storage = Arc::new(LocalStorage::new(&config.egress.local_storage_dir));
    let recording_manager = Arc::new(RecordingManager::new(storage));
    let auth_verifier = Arc::new(AuthVerifier::from_config(&config.auth)?);

    alvio_observe::init_server_start_time();

    let (app, egress_state) = build_relay_app(
        config,
        registry,
        media_engine,
        recording_manager,
        webhook_dispatcher,
        auth_verifier,
    );

    let addr = format!("{}:{}", config.server.bind_address, config.server.http_port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .map_err(|e| alvio_core::AlvioError::Internal(format!("Failed to bind to {addr}: {e}")))?;

    info!(
        bind = %addr,
        udp_media = %media_addr,
        ingress_enabled = config.ingress.enabled,
        egress_enabled = config.egress.enabled,
        egress_dir = %config.egress.local_storage_dir,
        "AlvioRelay ready at http://{addr}/ (WS /ws, /whip, /whep, /api/rooms, /api/tokens, /api/egress, /api/sfu/stats, /metrics, /health, /ready)"
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            alvio_observe::set_draining(true);
            warn!("Received shutdown signal. Entering graceful drain mode...");
        })
        .await
        .map_err(|e| alvio_core::AlvioError::Internal(format!("Server error: {e}")))?;

    egress_state.flush_all().await;
    media_handle.abort();
    info!("AlvioRelay shutdown completed cleanly.");

    Ok(())
}
