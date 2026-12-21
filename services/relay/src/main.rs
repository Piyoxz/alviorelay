use alvio_core::{AlvioConfig, AlvioResult};
use alvio_egress::RecordingManager;
use alvio_hooks::WebhookDispatcher;
use alvio_observe::init_telemetry;
use alvio_protocol::PeerRole;
use alvio_relay::{create_egress_router, EgressApiState, SfuMediaEngine};
use alvio_signal::{
    create_signaling_router_with_config, AlvioJwtClaims, AuthVerifier, RoomRegistry,
};
use alvio_storage::LocalStorage;
use axum::Json;
use clap::{Parser, Subcommand};
use std::net::IpAddr;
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
            }
            Err(e) => {
                eprintln!("Configuration check FAILED: {e}");
                std::process::exit(1);
            }
        },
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
    let egress_state = EgressApiState::new(
        config.egress.enabled,
        recording_manager,
        media_engine.clone(),
        webhook_dispatcher.clone(),
    );
    let egress_router = create_egress_router(egress_state);

    let auth_verifier = Arc::new(AuthVerifier::from_config(&config.auth)?);
    let signaling_app = create_signaling_router_with_config(
        registry.clone(),
        config.server.node_id.clone(),
        Some(Arc::new(media_engine.clone())),
        auth_verifier,
    );

    alvio_observe::init_server_start_time();

    let whip_state = alvio_ingress::WhipState::new(
        alvio_ingress::WhipRegistry::new(),
        registry,
        media_addr,
        None,
    );
    let whip_router = alvio_ingress::create_whip_router(whip_state);
    let stats_engine = media_engine.clone();
    let app = signaling_app
        .nest("/whip", whip_router)
        .nest("/api/egress", egress_router)
        .route(
            "/api/sfu/stats",
            axum::routing::get(move || {
                let engine = stats_engine.clone();
                async move { Json(engine.stats()) }
            }),
        )
        .route(
            "/metrics",
            axum::routing::get(alvio_observe::metrics_handler),
        )
        .route("/health", axum::routing::get(alvio_observe::health_handler))
        .route("/ready", axum::routing::get(alvio_observe::ready_handler));

    let addr = format!("{}:{}", config.server.bind_address, config.server.http_port);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .map_err(|e| alvio_core::AlvioError::Internal(format!("Failed to bind to {addr}: {e}")))?;

    info!(
        bind = %addr,
        udp_media = %media_addr,
        egress_enabled = config.egress.enabled,
        egress_dir = %config.egress.local_storage_dir,
        "Signaling, SFU UDP Media Engine, WHIP Ingress, Egress API ({}), Health, and Observability ready at http://{addr}/, ws://{addr}/ws, http://{addr}/whip/{{room_id}}, http://{addr}/api/egress, http://{addr}/api/sfu/stats, http://{addr}/metrics, http://{addr}/health, and http://{addr}/ready",
        if config.egress.enabled { "enabled" } else { "standby" }
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
            alvio_observe::set_draining(true);
            warn!("Received shutdown signal. Entering graceful drain mode...");
        })
        .await
        .map_err(|e| alvio_core::AlvioError::Internal(format!("Server error: {e}")))?;

    media_handle.abort();
    info!("Disconnecting peers and flushing remaining telemetry...");
    info!("AlvioRelay shutdown completed cleanly.");

    Ok(())
}
