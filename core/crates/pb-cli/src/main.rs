// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-cli` — Command-line interface and performance benchmark harness for Peerbolt.
//!
//! Normative implementation of `docs/ARCHITECTURE.md`:
//! - `send`: Send files/directories to target peer with interactive/automated SAS confirmation and 10 Hz progress.
//! - `recv`: Receive files with optional QR pairing URI, mDNS/UDP discovery, and SAS/Offer gate.
//! - `discover`: Scan local network interfaces and run discovery tier listeners.
//! - `inspect`: Decode raw hex packets (Hello, Beacon, FrameHeader) into human-readable field layouts.
//! - `bench`: End-to-end localhost benchmark measuring micro-crypto, large file goodput, and small file pack goodput.

use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use clap::{Parser, Subcommand};
use pb_core::{CollisionPolicy, EngineConfig, EngineEvent, PeerboltEngine, SessionState};
use pb_crypto::identity::IdentityKeyPair;
use pb_crypto::noise::{
    control_prologue, ControlDialerHandshake, ControlListenerHandshake, HandshakeMsg2Payload,
    HandshakeMsg3Payload,
};
use pb_crypto::qr::QrPairingPayload;
use pb_crypto::sas::sas_commit;
use pb_net::interfaces::InterfaceFilterPolicy;
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;
use pb_proto::hello::CipherSuite;
use pb_testkit::corpus::{generate_large_file, generate_small_file_tree, verify_directories_match};

#[derive(Parser, Debug)]
#[command(
    name = "peerbolt",
    about = "PeerBolt CLI — Secure, high-speed device-to-device file transfer",
    version
)]
struct Cli {
    /// Override Tokio async worker thread count (0 = all logical CPU cores)
    #[arg(long, global = true, default_value_t = 0)]
    worker_threads: usize,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Send files to a target device (IP:PORT or peerbolt:// QR URI)
    Send {
        /// Target address (e.g. 192.168.1.50:41330 or peerbolt://...)
        #[arg(short, long)]
        target: String,

        /// Paths to send (files and/or directories)
        #[arg(required = true)]
        paths: Vec<PathBuf>,

        /// Automatically confirm SAS code without interactive prompt
        #[arg(short, long)]
        yes: bool,
    },

    /// Receive files from a sender
    Recv {
        /// TCP port to listen on (default 41330)
        #[arg(short, long, default_value_t = 41330)]
        port: u16,

        /// Destination directory for received files (defaults to current dir)
        #[arg(short, long)]
        dest: Option<PathBuf>,

        /// Automatically accept SAS pairing and incoming transfer offer
        #[arg(short, long)]
        yes: bool,

        /// Print a pairing peerbolt:// QR URI
        #[arg(short, long)]
        qr: bool,
    },

    /// Scan local interfaces and discover nearby peers
    Discover {
        /// Time in seconds to listen for mDNS and UDP beacons (default 5s)
        #[arg(short, long, default_value_t = 5)]
        wait_secs: u64,
    },

    /// Inspect raw hex packets (Hello, Beacon, FrameHeader)
    Inspect {
        /// Hex-encoded packet string
        hex: String,
    },

    /// Prepare reusable on-disk corpora and run clean localhost benchmarks
    Bench {
        /// Optional subcommand: `prepare`, `run`, or `clean` (omit for legacy quick inline run)
        #[command(subcommand)]
        action: Option<BenchAction>,

        /// Legacy inline run: size of large file in MiB (default 128)
        #[arg(short, long, default_value_t = 128)]
        large_mb: u64,

        /// Legacy inline run: number of small files for pack lane (default 500)
        #[arg(short, long, default_value_t = 500)]
        small_count: usize,

        /// Legacy inline run: number of parallel data connections (default 4)
        #[arg(short, long, default_value_t = 4)]
        connections: usize,
    },

    /// Offline Ed25519 keygen, signing, and verification for updates.json manifests
    Manifest {
        #[command(subcommand)]
        action: ManifestAction,
    },
}

#[derive(Subcommand, Debug)]
enum BenchAction {
    /// Generate deterministic benchmark files on disk if not already created
    Prepare {
        /// Corpus directory on disk (default: ~/.cache/peerbolt-bench)
        #[arg(long)]
        dir: Option<PathBuf>,

        /// Preset profile: "quick" (128 MiB / 500 files) or "full" (5 GiB / 10,000 files)
        #[arg(long, default_value = "full")]
        profile: String,

        /// Override large file size in MiB (default: 128 quick, 5120 full)
        #[arg(short, long)]
        large_mb: Option<u64>,

        /// Override small-file count (default: 500 quick, 10000 full)
        #[arg(short, long)]
        small_count: Option<usize>,

        /// Force regeneration even if valid corpus files already exist on disk
        #[arg(long, default_value_t = false)]
        force: bool,
    },

    /// Run clean benchmarks against the prepared on-disk corpus (evicts source file cache per stage)
    Run {
        /// Prepared corpus directory on disk (default: ~/.cache/peerbolt-bench)
        #[arg(long)]
        dir: Option<PathBuf>,

        /// Preset profile expected in corpus: "quick" or "full"
        #[arg(long, default_value = "full")]
        profile: String,

        /// Optional comma-separated stage filter (e.g. b2,b3,b4,b5,b6)
        #[arg(long)]
        stages: Option<String>,

        /// Parallel data connections: 0 = dynamic adaptive scaling, 1..=16 = fixed (default: 0)
        #[arg(short, long, default_value_t = 0)]
        connections: usize,

        /// Durability mode for disk transfers: "safe", "fast", or "both" (default: both)
        #[arg(long, default_value = "both")]
        durability: String,

        /// Skip per-stage POSIX_FADV_DONTNEED cache eviction
        #[arg(long, default_value_t = false)]
        no_evict: bool,

        /// Also drop Linux page/dentry/inode caches (/proc/sys/vm/drop_caches) before & after each pass (requires root/sudo)
        #[arg(long, default_value_t = false)]
        drop_caches: bool,
    },

    /// Delete prepared benchmark files and scratch directories from disk
    Clean {
        /// Corpus directory to remove (default: ~/.cache/peerbolt-bench)
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
enum ManifestAction {
    /// Generate a new Ed25519 manifest signing seed (keep offline!) and public key
    Keygen,
    /// Sign a JSON payload file into a signed updates.json envelope
    Sign {
        /// Path to a file containing the 64-char hex Ed25519 seed
        #[arg(long)]
        seed_file: PathBuf,
        /// Input JSON payload file
        #[arg(short, long)]
        input: PathBuf,
        /// Output signed updates.json path
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Verify a signed updates.json envelope against a 64-char hex public key
    Verify {
        /// 64-char lowercase hex Ed25519 public key
        #[arg(long)]
        pubkey: String,
        /// Path to the signed updates.json file
        #[arg(short, long)]
        input: PathBuf,
    },
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let mut builder = tokio::runtime::Builder::new_multi_thread();
    builder.enable_all();
    if cli.worker_threads > 0 {
        builder.worker_threads(cli.worker_threads);
    }
    let rt = builder.build()?;
    rt.block_on(async_main(cli))
}

async fn async_main(cli: Cli) -> Result<(), Box<dyn std::error::Error>> {

    match cli.command {
        Commands::Send { target, paths, yes } => {
            cmd_send(target, paths, yes).await?;
        }
        Commands::Recv {
            port,
            dest,
            yes,
            qr,
        } => {
            cmd_recv(port, dest, yes, qr).await?;
        }
        Commands::Discover { wait_secs } => {
            cmd_discover(wait_secs).await?;
        }
        Commands::Inspect { hex } => {
            cmd_inspect(&hex)?;
        }
        Commands::Bench {
            action,
            large_mb,
            small_count,
            connections,
        } => match action {
            Some(BenchAction::Prepare {
                dir,
                profile,
                large_mb: prep_large,
                small_count: prep_small,
                force,
            }) => {
                cmd_bench_prepare(BenchPrepareOpts {
                    dir: resolve_bench_dir(dir),
                    profile,
                    large_mb: prep_large,
                    small_count: prep_small,
                    force,
                })?;
            }
            Some(BenchAction::Run {
                dir,
                profile,
                stages,
                connections: run_conns,
                durability,
                no_evict,
                drop_caches,
            }) => {
                cmd_bench_run(BenchRunOpts {
                    dir: resolve_bench_dir(dir),
                    profile,
                    stages,
                    connections: run_conns,
                    durability,
                    evict_cache: !no_evict,
                    drop_caches,
                })
                .await?;
            }
            Some(BenchAction::Clean { dir }) => {
                cmd_bench_clean(&resolve_bench_dir(dir))?;
            }
            None => {
                cmd_bench_legacy(large_mb, small_count, connections).await?;
            }
        },
        Commands::Manifest { action } => {
            cmd_manifest(action)?;
        }
    }

    Ok(())
}

async fn cmd_send(
    target: String,
    paths: Vec<PathBuf>,
    yes: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    for p in &paths {
        if !p.exists() {
            return Err(format!("Specified path does not exist: {:?}", p).into());
        }
    }

    let mut qr_payload = None;
    let candidates = if target.starts_with("peerbolt://") {
        let qr =
            QrPairingPayload::parse_uri(&target).map_err(|e| format!("Invalid QR URI: {}", e))?;
        let ip: std::net::IpAddr = qr
            .ip
            .parse()
            .map_err(|e| format!("Invalid IP address in QR URI '{}': {}", qr.ip, e))?;
        let mut list = vec![CandidateAddr {
            local_if_index: None,
            local_if_name: None,
            local_addr: None,
            remote_addr: SocketAddr::new(ip, qr.port),
            link_class: LinkClass::WiredEthernet1G,
            est_bps: 1_000_000_000,
        }];

        // If the QR IP is a local interface IP on this same machine, add 127.0.0.1:<port> as a fallback
        let is_local = if ip.is_loopback() {
            true
        } else {
            pb_net::interfaces::scan_interfaces(&InterfaceFilterPolicy::default())
                .into_iter()
                .any(|iface| {
                    iface
                        .ipv4
                        .iter()
                        .any(|v4| std::net::IpAddr::V4(v4.addr) == ip)
                        || iface
                            .ipv6
                            .iter()
                            .any(|v6| std::net::IpAddr::V6(v6.addr) == ip)
                })
        };
        if is_local && !ip.is_loopback() {
            list.push(CandidateAddr {
                local_if_index: None,
                local_if_name: None,
                local_addr: None,
                remote_addr: SocketAddr::new(
                    std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                    qr.port,
                ),
                link_class: LinkClass::WiredEthernet1G,
                est_bps: 1_000_000_000,
            });
        }

        qr_payload = Some(qr);
        list
    } else {
        let addr: SocketAddr = target
            .parse()
            .map_err(|e| format!("Invalid target socket address '{}': {}", target, e))?;
        vec![CandidateAddr {
            local_if_index: None,
            local_if_name: None,
            local_addr: None,
            remote_addr: addr,
            link_class: LinkClass::WiredEthernet1G,
            est_bps: 1_000_000_000,
        }]
    };

    let config = EngineConfig {
        display_name: "PeerBolt CLI Sender".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
        default_dest_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 0,
        durability: pb_core::DurabilityMode::Safe,
    };

    println!("Starting Peerbolt Engine...");
    let _ = std::io::stdout().flush();
    let engine = PeerboltEngine::start(config).await?;
    let mut events = engine.subscribe_events();
    let mut progress = engine.subscribe_progress();

    let awaiting_prompt = Arc::new(AtomicBool::new(false));
    let awaiting_progress = Arc::clone(&awaiting_prompt);

    // Spawn 10 Hz progress display task
    tokio::spawn(async move {
        while progress.changed().await.is_ok() {
            if let Some(tick) = progress.borrow().clone() {
                if awaiting_progress.load(Ordering::SeqCst) {
                    continue;
                }
                match tick.state {
                    SessionState::Manifest | SessionState::Streaming | SessionState::Verifying => {
                        let pct = if tick.bytes_total > 0 {
                            (tick.bytes_done as f64 / tick.bytes_total as f64) * 100.0
                        } else {
                            0.0
                        };
                        let mb_s = tick.speed_bps as f64 / 8_000_000.0;
                        let eta = tick
                            .eta_seconds
                            .map_or("-".to_string(), |e| format!("{}s", e));
                        eprint!(
                            "\r[{:?}] {:>5.1}% | {:>6.1} MB/s | Files: {}/{} | ETA: {:>4}   ",
                            tick.state, pct, mb_s, tick.files_done, tick.files_total, eta
                        );
                        let _ = std::io::stderr().flush();
                    }
                    _ => {}
                }
            }
        }
    });

    println!("Connecting to target peer...");
    let _ = std::io::stdout().flush();
    let session_handle = engine.send_files(candidates, paths, qr_payload).await?;

    let start_time = Instant::now();
    loop {
        match events.recv().await {
            Ok(EngineEvent::SasReady {
                session,
                digits,
                words,
                ..
            }) => {
                if session == session_handle {
                    if yes {
                        println!("\n==========================================");
                        println!("  SAS Verification Code: {}", digits);
                        println!("  SAS Word Code:         {}", words);
                        println!("==========================================");
                        println!("Auto-confirming SAS code (--yes enabled)...");
                        engine.confirm_sas(session, true)?;
                    } else {
                        awaiting_prompt.store(true, Ordering::SeqCst);
                        println!();
                        println!("==========================================");
                        println!("  SAS Verification Code: {}", digits);
                        println!("  SAS Word Code:         {}", words);
                        println!("==========================================");
                        print!("Verify SAS code matches peer? [y/N]: ");
                        let _ = std::io::stdout().flush();
                        let approved = tokio::task::spawn_blocking(|| {
                            let mut line = String::new();
                            let _ = std::io::stdin().read_line(&mut line);
                            line.trim().eq_ignore_ascii_case("y")
                                || line.trim().eq_ignore_ascii_case("yes")
                        })
                        .await
                        .unwrap_or(false);
                        engine.confirm_sas(session, approved)?;
                        awaiting_prompt.store(false, Ordering::SeqCst);
                    }
                }
            }
            Ok(EngineEvent::SessionCompleted {
                session,
                files,
                bytes,
            }) => {
                if session == session_handle {
                    let elapsed = start_time.elapsed().as_secs_f64();
                    let mb = bytes as f64 / 1_000_000.0;
                    let speed = if elapsed > 0.0 { mb / elapsed } else { 0.0 };
                    println!(
                        "\n\nTransfer completed successfully: {} files, {:.2} MB in {:.2}s (avg {:.2} MB/s)",
                        files, mb, elapsed, speed
                    );
                    let _ = std::io::stdout().flush();
                    break;
                }
            }
            Ok(EngineEvent::SessionStateChanged {
                session,
                state: SessionState::Failed,
                detail,
            }) if session == session_handle => {
                eprintln!("\nTransfer failed: {:?}", detail);
                std::process::exit(1);
            }
            Ok(EngineEvent::SessionStateChanged {
                session,
                state: SessionState::Cancelled,
                detail,
            }) if session == session_handle => {
                eprintln!("\nTransfer cancelled: {:?}", detail);
                std::process::exit(1);
            }
            _ => {}
        }
    }

    engine.shutdown();
    Ok(())
}

async fn cmd_recv(
    port: u16,
    dest: Option<PathBuf>,
    yes: bool,
    show_qr: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let dest_dir =
        dest.unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    std::fs::create_dir_all(&dest_dir)?;

    let config = EngineConfig {
        display_name: "PeerBolt CLI Receiver".to_string(),
        listen_port: port,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
        default_dest_dir: dest_dir.clone(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 0,
        durability: pb_core::DurabilityMode::Safe,
    };

    let engine = PeerboltEngine::start(config).await?;
    let local_port = engine.local_port();
    println!("PeerBolt Receiver listening on port {}", local_port);
    println!("Saving incoming files to: {:?}", dest_dir);
    let _ = std::io::stdout().flush();

    if show_qr {
        let mut bind_ip = std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST);
        for iface in pb_net::interfaces::scan_interfaces(&InterfaceFilterPolicy::default()) {
            for ip in iface.ipv4 {
                if !ip.addr.is_loopback() {
                    bind_ip = std::net::IpAddr::V4(ip.addr);
                    break;
                }
            }
        }

        let qr_payload = engine.generate_pairing_qr(
            "Peerbolt",
            "pairing_psk",
            pb_crypto::qr::WifiSecurity::Wpa2,
            bind_ip,
            300,
        );
        println!("\nPairing QR URI:\n{}\n", qr_payload.to_uri());
        let _ = std::io::stdout().flush();
    }

    // Start discovery engine in background
    let disc_config = pb_net::discovery::DiscoveryConfig {
        display_name: "PeerBolt CLI".to_string(),
        tcp_port: local_port,
        token: engine.peer_id().0,
        ..Default::default()
    };
    let mut discovery = pb_net::discovery::DiscoveryEngine::start(disc_config)
        .await
        .ok();

    let mut events = engine.subscribe_events();
    let mut progress = engine.subscribe_progress();

    let awaiting_prompt = Arc::new(AtomicBool::new(false));
    let awaiting_progress = Arc::clone(&awaiting_prompt);

    tokio::spawn(async move {
        while progress.changed().await.is_ok() {
            if let Some(tick) = progress.borrow().clone() {
                if awaiting_progress.load(Ordering::SeqCst) {
                    continue;
                }
                match tick.state {
                    SessionState::Manifest | SessionState::Streaming | SessionState::Verifying => {
                        let pct = if tick.bytes_total > 0 {
                            (tick.bytes_done as f64 / tick.bytes_total as f64) * 100.0
                        } else {
                            0.0
                        };
                        let mb_s = tick.speed_bps as f64 / 8_000_000.0;
                        let eta = tick
                            .eta_seconds
                            .map_or("-".to_string(), |e| format!("{}s", e));
                        eprint!(
                            "\r[{:?}] {:>5.1}% | {:>6.1} MB/s | Files: {}/{} | ETA: {:>4}   ",
                            tick.state, pct, mb_s, tick.files_done, tick.files_total, eta
                        );
                        let _ = std::io::stderr().flush();
                    }
                    _ => {}
                }
            }
        }
    });

    println!("Waiting for incoming connections...");
    let _ = std::io::stdout().flush();
    let start_time = Instant::now();
    loop {
        match events.recv().await {
            Ok(EngineEvent::SasReady {
                session,
                digits,
                words,
                ..
            }) => {
                if yes {
                    println!("\n==========================================");
                    println!("  SAS Verification Code: {}", digits);
                    println!("  SAS Word Code:         {}", words);
                    println!("==========================================");
                    println!("Auto-confirming SAS code (--yes enabled)...");
                    engine.confirm_sas(session, true)?;
                } else {
                    awaiting_prompt.store(true, Ordering::SeqCst);
                    println!();
                    println!("==========================================");
                    println!("  SAS Verification Code: {}", digits);
                    println!("  SAS Word Code:         {}", words);
                    println!("==========================================");
                    print!("Verify SAS code matches peer? [y/N]: ");
                    let _ = std::io::stdout().flush();
                    let approved = tokio::task::spawn_blocking(|| {
                        let mut line = String::new();
                        let _ = std::io::stdin().read_line(&mut line);
                        line.trim().eq_ignore_ascii_case("y")
                            || line.trim().eq_ignore_ascii_case("yes")
                    })
                    .await
                    .unwrap_or(false);
                    engine.confirm_sas(session, approved)?;
                    awaiting_prompt.store(false, Ordering::SeqCst);
                }
            }
            Ok(EngineEvent::IncomingOffer {
                session,
                peer_name,
                summary,
                ..
            }) => {
                let mb = summary.bytes_est as f64 / 1_048_576.0;
                if yes {
                    println!(
                        "\nIncoming offer from '{}': {} files ({:.2} MB)",
                        peer_name, summary.files_est, mb
                    );
                    println!("Auto-accepting incoming transfer (--yes enabled)...");
                    engine.respond_to_offer(
                        session,
                        true,
                        Some(dest_dir.clone()),
                        CollisionPolicy::AutoRename,
                    )?;
                } else {
                    awaiting_prompt.store(true, Ordering::SeqCst);
                    println!();
                    println!(
                        "Incoming transfer offer from '{}':\n  Roots: {}\n  Files: {}\n  Total Size: {:.2} MB",
                        peer_name,
                        summary.root_names.join(", "),
                        summary.files_est,
                        mb
                    );
                    print!(
                        "Accept incoming transfer to {}? [y/N]: ",
                        dest_dir.display()
                    );
                    let _ = std::io::stdout().flush();
                    let accepted = tokio::task::spawn_blocking(|| {
                        let mut line = String::new();
                        let _ = std::io::stdin().read_line(&mut line);
                        line.trim().eq_ignore_ascii_case("y")
                            || line.trim().eq_ignore_ascii_case("yes")
                    })
                    .await
                    .unwrap_or(false);
                    engine.respond_to_offer(
                        session,
                        accepted,
                        Some(dest_dir.clone()),
                        CollisionPolicy::AutoRename,
                    )?;
                    awaiting_prompt.store(false, Ordering::SeqCst);
                }
            }
            Ok(EngineEvent::SessionCompleted { files, bytes, .. }) => {
                let elapsed = start_time.elapsed().as_secs_f64();
                let mb = bytes as f64 / 1_000_000.0;
                let speed = if elapsed > 0.0 { mb / elapsed } else { 0.0 };
                println!(
                    "\n\nTransfer received successfully: {} files, {:.2} MB in {:.2}s (avg {:.2} MB/s)",
                    files, mb, elapsed, speed
                );
                let _ = std::io::stdout().flush();
                break;
            }
            Ok(EngineEvent::SessionStateChanged {
                state: SessionState::Failed,
                detail,
                ..
            }) => {
                eprintln!("\nTransfer failed: {:?}", detail);
                break;
            }
            _ => {}
        }
    }

    if let Some(mut disc) = discovery.take() {
        disc.shutdown();
    }
    engine.shutdown();
    Ok(())
}

async fn cmd_discover(wait_secs: u64) -> Result<(), Box<dyn std::error::Error>> {
    println!("=== Local Network Interfaces ===");
    let ifaces = pb_net::interfaces::scan_interfaces(&InterfaceFilterPolicy::default());
    for iface in &ifaces {
        let link_class = pb_net::scoring::classify_link(
            &iface.name,
            iface.description.as_deref(),
            &iface.if_type,
            iface.transmit_speed_bps,
            None,
        );
        println!("Interface #{} [{}]:", iface.index, iface.name);
        if let Some(ref friendly) = iface.friendly_name {
            println!("  Friendly Name: {}", friendly);
        }
        println!("  Link Class:    {:?}", link_class);
        println!("  Link UP:       {}", iface.is_up);
        if let Some(spd) = iface.transmit_speed_bps {
            println!("  Max Speed:     {} Mbps", spd / 1_000_000);
        }
        for ip in &iface.ipv4 {
            println!(
                "  IPv4:          {} (Broadcast: {:?})",
                ip.addr, ip.broadcast
            );
        }
        for ip in &iface.ipv6 {
            println!("  IPv6:          {} (Scope: {:?})", ip.addr, ip.scope_id);
        }
    }

    println!("\n=== Running Discovery Engine for {}s ===", wait_secs);
    let disc_config = pb_net::discovery::DiscoveryConfig {
        display_name: "PeerBolt CLI".to_string(),
        tcp_port: 41330,
        ..Default::default()
    };

    if let Ok(mut engine) = pb_net::discovery::DiscoveryEngine::start(disc_config).await {
        tokio::time::sleep(std::time::Duration::from_secs(wait_secs)).await;
        let peers = engine.get_peers().await;
        println!("\n=== Discovered Peers ({}) ===", peers.len());
        for peer in peers {
            println!(
                "Peer: {} | Display: \"{}\" | Port: {} | Addrs: {:?} | Source: {:?}",
                data_encoding::BASE32_NOPAD.encode(&peer.token),
                peer.display_name.as_deref().unwrap_or("<unknown>"),
                peer.tcp_port,
                peer.addresses,
                peer.source
            );
        }
        engine.shutdown();
    }

    Ok(())
}

fn cmd_inspect(hex_str: &str) -> Result<(), Box<dyn std::error::Error>> {
    let clean_hex = hex_str
        .trim()
        .trim_start_matches("0x")
        .replace([' ', '\n', '\r', '\t', '|', ':', '-'], "");

    let bytes = data_encoding::HEXLOWER
        .decode(clean_hex.to_ascii_lowercase().as_bytes())
        .map_err(|e| format!("Invalid hex input: {}", e))?;

    match bytes.len() {
        20 => decode_frame_header(&bytes)?,
        64 => decode_hello(&bytes)?,
        128 => decode_beacon(&bytes)?,
        n if n > 20 => {
            println!(
                "=== Frame Header (20 bytes) with {} bytes payload ===",
                n - 20
            );
            decode_frame_header(&bytes[..20])?;
            println!("  Payload: {} bytes", n - 20);
        }
        _ => {
            return Err(format!(
                "Unrecognized packet length ({} bytes). Expected 20 bytes (FrameHeader), 64 bytes (Hello), or 128 bytes (Beacon).",
                bytes.len()
            ).into());
        }
    }

    Ok(())
}

fn decode_frame_header(bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let arr: &[u8; 20] = bytes[..20].try_into()?;
    let hdr = pb_proto::frame::FrameHeader::decode(arr)
        .map_err(|e| format!("FrameHeader decode error: {}", e))?;
    println!("=== Frame Header (20 bytes) ===");
    println!("  Type:      0x{:02X} ({:?})", bytes[0], hdr.ty);
    println!("  Flags:     0x{:02X}", hdr.flags.bits());
    println!(
        "  Reserved:  0x{:04X}",
        u16::from_be_bytes([bytes[2], bytes[3]])
    );
    println!("  Unit ID:   {} (0x{:08X})", hdr.unit_id, hdr.unit_id);
    println!("  Offset:    {} bytes (0x{:016X})", hdr.offset, hdr.offset);
    println!("  Length:    {} bytes (0x{:08X})", hdr.len, hdr.len);
    Ok(())
}

fn decode_hello(bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let arr: &[u8; 64] = bytes[..64].try_into()?;
    let hello =
        pb_proto::hello::Hello::decode(arr).map_err(|e| format!("Hello decode error: {}", e))?;
    println!("=== Hello Packet (64 bytes) ===");
    println!("  Proto Min:    {}", hello.proto_min);
    println!("  Proto Max:    {}", hello.proto_max);
    println!("  Role:         {:?}", hello.role);
    println!("  Cipher Caps:  0x{:02X}", hello.cipher_caps);
    println!("  Feature Bits: 0x{:04X}", hello.feature_bits);
    println!("  Intent:       {:?}", hello.intent);
    println!(
        "  SAS Commit:   {}",
        data_encoding::HEXLOWER.encode(&hello.sas_commit)
    );
    println!(
        "  Hint:         {}",
        data_encoding::HEXLOWER.encode(&hello.hint)
    );
    Ok(())
}

fn decode_beacon(bytes: &[u8]) -> Result<(), Box<dyn std::error::Error>> {
    let arr: &[u8; 128] = bytes[..128].try_into()?;
    let beacon =
        pb_proto::beacon::Beacon::decode(arr).map_err(|e| format!("Beacon decode error: {}", e))?;
    println!("=== Beacon Packet (128 bytes) ===");
    println!("  Version:      {}", beacon.version);
    println!("  Port:         {}", beacon.tcp_port);
    println!("  Flags:        0x{:02X}", beacon.flags.0);
    println!("  Epoch:        {}", beacon.epoch);
    println!(
        "  Token:        {}",
        data_encoding::HEXLOWER.encode(&beacon.token)
    );
    println!("  Display Name: {}", beacon.display_name);
    Ok(())
}

struct BenchPrepareOpts {
    dir: PathBuf,
    profile: String,
    large_mb: Option<u64>,
    small_count: Option<usize>,
    force: bool,
}

struct BenchRunOpts {
    dir: PathBuf,
    profile: String,
    stages: Option<String>,
    connections: usize,
    durability: String,
    evict_cache: bool,
    drop_caches: bool,
}

struct CorpusSpec {
    profile: String,
    large_mib: u64,
    small_count: usize,
    mix_small: usize,
    mix_med_count: usize,
    mix_large_mib: u64,
    zstd_mib: u64,
}

impl CorpusSpec {
    fn from_profile(profile: &str, large_mb: Option<u64>, small_count: Option<usize>) -> Self {
        let is_full = profile.eq_ignore_ascii_case("full");
        Self {
            profile: if is_full {
                "full".into()
            } else {
                "quick".into()
            },
            large_mib: large_mb.unwrap_or(if is_full { 5120 } else { 128 }),
            small_count: small_count.unwrap_or(if is_full { 10_000 } else { 500 }),
            mix_small: if is_full { 2_000 } else { 100 },
            mix_med_count: if is_full { 20 } else { 4 },
            mix_large_mib: if is_full { 256 } else { 16 },
            zstd_mib: if is_full { 256 } else { 16 },
        }
    }
}

fn resolve_bench_dir(dir: Option<PathBuf>) -> PathBuf {
    if let Some(d) = dir {
        return d;
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".cache").join("peerbolt-bench");
    }
    std::env::temp_dir().join("peerbolt-bench")
}

#[cfg(target_os = "linux")]
fn evict_file_cache(path: &std::path::Path) {
    use std::os::unix::io::AsRawFd;
    if let Ok(file) = std::fs::File::open(path) {
        // SAFETY: Valid open file descriptor; offset=0 and len=0 advise the kernel
        // to evict clean page-cache pages for the entire file.
        unsafe {
            let _ = libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn evict_file_cache(_path: &std::path::Path) {}

fn evict_tree_cache(path: &std::path::Path) {
    if path.is_file() {
        evict_file_cache(path);
        return;
    }
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                evict_tree_cache(&p);
            } else if p.is_file() {
                evict_file_cache(&p);
            }
        }
    }
}

fn sync_file_and_evict(path: &std::path::Path) -> std::io::Result<()> {
    if let Ok(f) = std::fs::OpenOptions::new().read(true).open(path) {
        let _ = f.sync_all();
    }
    evict_file_cache(path);
    Ok(())
}

async fn settle_and_clear_caches(
    evict_cache: bool,
    drop_caches: bool,
    source_path: Option<&std::path::Path>,
) {
    if !evict_cache && !drop_caches {
        return;
    }
    if let Some(src) = source_path {
        evict_tree_cache(src);
    }
    #[cfg(target_os = "linux")]
    {
        // SAFETY: libc::sync() flushes dirty kernel buffers to disk with no pointer arguments.
        unsafe {
            libc::sync();
        }
        if drop_caches {
            if let Err(e) = std::fs::write("/proc/sys/vm/drop_caches", b"3\n") {
                eprintln!(
                    "  [warn] --drop-caches could not write /proc/sys/vm/drop_caches ({e}); run with sudo for full OS cache drop"
                );
            }
        }
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
}

fn stage_enabled(stages: Option<&str>, tag: &str) -> bool {
    match stages {
        None => true,
        Some(raw) => raw.split(',').any(|s| s.trim().eq_ignore_ascii_case(tag)),
    }
}

fn generate_varied_json_block(target_len: usize, seed: u64) -> Vec<u8> {
    use std::fmt::Write as _;
    let mut text = String::with_capacity(target_len + 160);
    let mut seq: u64 = 0;
    let mut rng = seed ^ 0x9e37_79b9_7f4a_7c15;
    while text.len() + 140 < target_len {
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let transport = match rng & 3 {
            0 => "wifi_5_6ghz",
            1 => "wired_1g",
            2 => "wifi_2_4ghz",
            _ => "hotspot",
        };
        let os = match (rng >> 2) & 3 {
            0 => "linux",
            1 => "android",
            2 => "windows",
            _ => "macos",
        };
        let bytes_val = 4096 + ((rng >> 16) % 10_000_000);
        let rtt_us = 250 + ((rng >> 40) % 15_000);
        let _ = writeln!(
            text,
            "{{\"seq\":{seq},\"id\":\"{rng:016x}\",\"os\":\"{os}\",\"transport\":\"{transport}\",\"bytes\":{bytes_val},\"rtt_us\":{rtt_us},\"ok\":true}}"
        );
        seq += 1;
    }
    text.into_bytes()
}

fn generate_zstd_file(path: &std::path::Path, size_bytes: u64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let block = generate_varied_json_block(1024 * 1024, 0xBEEF_1234);
    let mut written = 0u64;
    while written < size_bytes {
        let take = std::cmp::min(block.len() as u64, size_bytes - written) as usize;
        f.write_all(&block[..take])?;
        written += take as u64;
    }
    f.flush()?;
    f.into_inner()?.sync_all()?;
    evict_file_cache(path);
    Ok(())
}

fn fmt_rate_pair(bytes: u64, elapsed_secs: f64) -> String {
    if elapsed_secs <= 0.0 {
        return "0.00 MB/s (0.00 MiB/s)".to_string();
    }
    let mb_s = (bytes as f64 / 1_000_000.0) / elapsed_secs;
    let mib_s = (bytes as f64 / 1_048_576.0) / elapsed_secs;
    format!("{mb_s:.2} MB/s ({mib_s:.2} MiB/s)")
}

fn corpus_dir_for(base: &std::path::Path, profile: &str) -> PathBuf {
    let tag = if profile.eq_ignore_ascii_case("full") {
        "full"
    } else {
        "quick"
    };
    base.join("corpus").join(tag)
}

fn count_files_and_bytes(root: &std::path::Path) -> (usize, u64) {
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    stack.push(p);
                } else if let Ok(meta) = entry.metadata() {
                    files += 1;
                    bytes += meta.len();
                }
            }
        }
    }
    (files, bytes)
}

fn cmd_bench_prepare(opts: BenchPrepareOpts) -> Result<(), Box<dyn std::error::Error>> {
    let spec = CorpusSpec::from_profile(&opts.profile, opts.large_mb, opts.small_count);
    let corpus_root = corpus_dir_for(&opts.dir, &spec.profile);
    std::fs::create_dir_all(&corpus_root)?;

    println!("============================================================");
    println!(
        "  PeerBolt Benchmark Corpus Prepare (profile: {})",
        spec.profile.to_uppercase()
    );
    println!("  Corpus Dir: {}", corpus_root.display());
    println!("============================================================");

    // B3 large file
    let b3_path = corpus_root.join("b3_large").join("large_bench.dat");
    let expected_b3 = spec.large_mib * 1024 * 1024;
    let b3_ok = !opts.force
        && std::fs::metadata(&b3_path)
            .map(|m| m.len() == expected_b3)
            .unwrap_or(false);
    if b3_ok {
        println!(
            "  [SKIP] B3 large file already exists ({} MiB / {:.2} GB)",
            spec.large_mib,
            expected_b3 as f64 / 1e9
        );
    } else {
        print!(
            "  [GEN ] Creating B3 large file ({} MiB / {:.2} GB)... ",
            spec.large_mib,
            expected_b3 as f64 / 1e9
        );
        std::io::stdout().flush()?;
        let t0 = Instant::now();
        generate_large_file(&b3_path, expected_b3, 0x12345678)?;
        sync_file_and_evict(&b3_path)?;
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    // B4 small-file tree
    let b4_dir = corpus_root.join("b4_small");
    let (existing_b4_files, _) = count_files_and_bytes(&b4_dir);
    if !opts.force && existing_b4_files == spec.small_count {
        println!(
            "  [SKIP] B4 small-file tree already exists ({} files)",
            spec.small_count
        );
    } else {
        print!(
            "  [GEN ] Creating B4 small-file tree ({} files)... ",
            spec.small_count
        );
        std::io::stdout().flush()?;
        if b4_dir.exists() {
            std::fs::remove_dir_all(&b4_dir)?;
        }
        let t0 = Instant::now();
        generate_small_file_tree(&b4_dir, spec.small_count, 5, 16_384)?;
        evict_tree_cache(&b4_dir);
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    // B5 mixed dual-lane corpus
    let b5_dir = corpus_root.join("b5_mixed");
    let expected_b5_files = spec.mix_small + spec.mix_med_count + 1;
    let (existing_b5_files, _) = count_files_and_bytes(&b5_dir);
    if !opts.force && existing_b5_files == expected_b5_files {
        println!(
            "  [SKIP] B5 mixed corpus already exists ({} files)",
            expected_b5_files
        );
    } else {
        print!(
            "  [GEN ] Creating B5 mixed corpus ({} small + {}x4 MiB + 1x{} MiB)... ",
            spec.mix_small, spec.mix_med_count, spec.mix_large_mib
        );
        std::io::stdout().flush()?;
        if b5_dir.exists() {
            std::fs::remove_dir_all(&b5_dir)?;
        }
        let t0 = Instant::now();
        generate_small_file_tree(&b5_dir.join("small"), spec.mix_small, 4, 8_192)?;
        let med_dir = b5_dir.join("medium");
        std::fs::create_dir_all(&med_dir)?;
        for i in 0..spec.mix_med_count {
            let p = med_dir.join(format!("med_{i:03}.bin"));
            generate_large_file(&p, 4 * 1024 * 1024, 0x5500 + i as u64)?;
            sync_file_and_evict(&p)?;
        }
        let large_mix = b5_dir.join("large_video.bin");
        generate_large_file(&large_mix, spec.mix_large_mib * 1024 * 1024, 0x9999)?;
        sync_file_and_evict(&large_mix)?;
        evict_tree_cache(&b5_dir);
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    // B6 Zstd varied JSON file
    let b6_path = corpus_root.join("b6_zstd").join("telemetry_dump.json");
    let expected_b6 = spec.zstd_mib * 1024 * 1024;
    let b6_ok = !opts.force
        && std::fs::metadata(&b6_path)
            .map(|m| m.len() == expected_b6)
            .unwrap_or(false);
    if b6_ok {
        println!(
            "  [SKIP] B6 Zstd JSON file already exists ({} MiB)",
            spec.zstd_mib
        );
    } else {
        print!(
            "  [GEN ] Creating B6 Zstd JSON file ({} MiB)... ",
            spec.zstd_mib
        );
        std::io::stdout().flush()?;
        let t0 = Instant::now();
        generate_zstd_file(&b6_path, expected_b6)?;
        println!("done ({:.2}s)", t0.elapsed().as_secs_f64());
    }

    let manifest = serde_json::json!({
        "profile": spec.profile,
        "large_mib": spec.large_mib,
        "small_count": spec.small_count,
        "mix_small": spec.mix_small,
        "mix_med_count": spec.mix_med_count,
        "mix_large_mib": spec.mix_large_mib,
        "zstd_mib": spec.zstd_mib,
    });
    std::fs::write(
        corpus_root.join("corpus_manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;

    println!();
    println!("Corpus ready on disk (source pages evicted via posix_fadvise where supported).");
    println!("Optional full OS cache drop (also clears dentry/inode caches on Linux):");
    println!("  sync && echo 3 | sudo tee /proc/sys/vm/drop_caches");
    println!("Then run:");
    println!(
        "  peerbolt bench run --profile {} --dir {}",
        spec.profile,
        opts.dir.display()
    );
    Ok(())
}

fn cmd_bench_clean(dir: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    if dir.exists() {
        std::fs::remove_dir_all(dir)?;
        println!("Removed benchmark directory: {}", dir.display());
    } else {
        println!(
            "Nothing to clean (directory does not exist): {}",
            dir.display()
        );
    }
    Ok(())
}

async fn run_local_transfer_bench(
    send_paths: Vec<PathBuf>,
    dst_dir: PathBuf,
    connections: usize,
    durability: pb_core::DurabilityMode,
    est_bps: u64,
    scratch_base: &std::path::Path,
) -> Result<(f64, Option<u64>), Box<dyn std::error::Error>> {
    std::fs::create_dir_all(&dst_dir)?;
    std::fs::create_dir_all(scratch_base)?;
    let sender_scratch = tempfile::tempdir_in(scratch_base)?;

    let config_b = EngineConfig {
        display_name: "Bench Receiver".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_dir,
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: if connections == 0 {
            0
        } else {
            connections.clamp(1, 16)
        },
        durability,
    };
    let engine_b = PeerboltEngine::start(config_b).await?;

    let config_a = EngineConfig {
        display_name: "Bench Sender".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: sender_scratch.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: if connections == 0 {
            0
        } else {
            connections.clamp(1, 16)
        },
        durability,
    };
    let engine_a = PeerboltEngine::start(config_a).await?;

    let mut events_a = engine_a.subscribe_events();
    let mut events_b = engine_b.subscribe_events();

    let candidate = CandidateAddr {
        local_if_index: None,
        local_if_name: None,
        local_addr: None,
        remote_addr: SocketAddr::new(
            std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
            engine_b.local_port(),
        ),
        link_class: LinkClass::WiredEthernet1G,
        est_bps,
    };

    let start_time = Instant::now();
    let session_a = engine_a
        .send_files(vec![candidate], send_paths, None)
        .await?;

    let mut done_a = false;
    let mut done_b = false;
    let mut session_b = None;

    loop {
        tokio::select! {
            ev = events_a.recv() => {
                match ev {
                    Ok(EngineEvent::SasReady { session, .. }) => {
                        let _ = engine_a.confirm_sas(session, true);
                    }
                    Ok(EngineEvent::SessionCompleted { session, .. }) if session == session_a => {
                        done_a = true;
                        if done_b { break; }
                    }
                    Ok(EngineEvent::SessionStateChanged {
                        session,
                        state: state @ (SessionState::Failed | SessionState::Cancelled),
                        detail,
                    }) if session == session_a => {
                        engine_a.shutdown();
                        engine_b.shutdown();
                        return Err(format!(
                            "Bench sender session {session} ended in {state:?}: {detail:?}"
                        )
                        .into());
                    }
                    Ok(EngineEvent::Error { session: Some(s), code, .. }) if s == session_a => {
                        engine_a.shutdown();
                        engine_b.shutdown();
                        return Err(format!("Bench sender error on session {s}: {code:?}").into());
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        engine_a.shutdown();
                        engine_b.shutdown();
                        return Err("Bench sender event stream closed unexpectedly".into());
                    }
                    _ => {}
                }
            }
            ev = events_b.recv() => {
                match ev {
                    Ok(EngineEvent::SasReady { session, .. }) => {
                        session_b = Some(session);
                        let _ = engine_b.confirm_sas(session, true);
                    }
                    Ok(EngineEvent::IncomingOffer { session, .. }) => {
                        let _ = engine_b.respond_to_offer(session, true, None, CollisionPolicy::AutoRename);
                    }
                    Ok(EngineEvent::SessionCompleted { session, .. }) if Some(session) == session_b => {
                        done_b = true;
                        if done_a { break; }
                    }
                    Ok(EngineEvent::SessionStateChanged {
                        session,
                        state: state @ (SessionState::Failed | SessionState::Cancelled),
                        detail,
                    }) if Some(session) == session_b => {
                        engine_a.shutdown();
                        engine_b.shutdown();
                        return Err(format!(
                            "Bench receiver session {session} ended in {state:?}: {detail:?}"
                        )
                        .into());
                    }
                    Ok(EngineEvent::Error { session: Some(s), code, .. }) if Some(s) == session_b => {
                        engine_a.shutdown();
                        engine_b.shutdown();
                        return Err(format!("Bench receiver error on session {s}: {code:?}").into());
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        engine_a.shutdown();
                        engine_b.shutdown();
                        return Err("Bench receiver event stream closed unexpectedly".into());
                    }
                    _ => {}
                }
            }
        }
    }

    let elapsed = start_time.elapsed().as_secs_f64();
    let wire_bytes = session_b
        .and_then(|sb| engine_b.session_telemetry_meta(sb))
        .and_then(|m| m.wire_bytes);

    engine_a.shutdown();
    engine_b.shutdown();
    Ok((elapsed, wire_bytes))
}

fn parse_durability_modes(
    raw: &str,
) -> Result<Vec<pb_core::DurabilityMode>, Box<dyn std::error::Error>> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "safe" => Ok(vec![pb_core::DurabilityMode::Safe]),
        "fast" => Ok(vec![pb_core::DurabilityMode::Fast]),
        "both" => Ok(vec![
            pb_core::DurabilityMode::Fast,
            pb_core::DurabilityMode::Safe,
        ]),
        other => Err(format!(
            "Invalid --durability value '{other}' (expected safe, fast, or both)"
        )
        .into()),
    }
}

async fn cmd_bench_run(opts: BenchRunOpts) -> Result<(), Box<dyn std::error::Error>> {
    let corpus_root = corpus_dir_for(&opts.dir, &opts.profile);
    let manifest_path = corpus_root.join("corpus_manifest.json");
    if !manifest_path.exists() {
        return Err(format!(
            "Benchmark corpus not found at {}. Run `peerbolt bench prepare --profile {} --dir {}` first.",
            corpus_root.display(),
            opts.profile,
            opts.dir.display()
        )
        .into());
    }

    let modes = parse_durability_modes(&opts.durability)?;
    let run_scratch = opts.dir.join("run_tmp");
    if run_scratch.exists() {
        let _ = std::fs::remove_dir_all(&run_scratch);
    }
    std::fs::create_dir_all(&run_scratch)?;

    let stages = opts.stages.as_deref();
    println!("============================================================");
    let conn_label = if opts.connections == 0 {
        "dynamic (0 / AdaptiveParallelism)".to_string()
    } else {
        format!("fixed ({})", opts.connections.clamp(1, 16))
    };
    println!(
        "  PeerBolt Clean Disk Benchmark (profile: {}, durability: {}, streams: {})",
        opts.profile.to_uppercase(),
        opts.durability,
        conn_label
    );
    println!("  Corpus Dir: {}", corpus_root.display());
    println!(
        "  Cache Eviction: {}",
        if opts.evict_cache {
            "enabled (POSIX_FADV_DONTNEED before each stage)"
        } else {
            "disabled"
        }
    );
    println!("============================================================");

    // B2: Micro-benchmark (CPU/memory)
    if stage_enabled(stages, "b2") {
        println!();
        println!("[B2] Micro-benchmark (BLAKE3 + Noise AEAD + Adaptive Zstd)...");
        let (blake3_gb_s, default_gb_s, ring_gb_s, zstd_comp_mb_s, zstd_ratio) = bench_micro()?;
        println!(
            "  BLAKE3 Subtree Hashing Speed: {:.2} GB/s ({:.2} GiB/s)",
            blake3_gb_s,
            blake3_gb_s * (1e9 / 1_073_741_824.0)
        );
        println!(
            "  Noise RecordSession Crypto Speed (DefaultResolver vs RingResolver): {:.2} GB/s -> {:.2} GB/s",
            default_gb_s, ring_gb_s
        );
        println!(
            "  Adaptive Zstd (32 MiB varied JSON logs): {:.2} MB/s ({:.1}% wire size)",
            zstd_comp_mb_s,
            zstd_ratio * 100.0
        );
    }

    // B3: Large file from prepared corpus
    if stage_enabled(stages, "b3") {
        let b3_path = corpus_root.join("b3_large").join("large_bench.dat");
        let large_bytes = std::fs::metadata(&b3_path)?.len();
        println!();
        println!(
            "[B3] Large-File Transfer ({:.0} MiB / {:.2} GB, {} connections)...",
            large_bytes as f64 / 1_048_576.0,
            large_bytes as f64 / 1e9,
            opts.connections
        );
        for &mode in &modes {
            settle_and_clear_caches(opts.evict_cache, opts.drop_caches, Some(&b3_path)).await;
            let dst = tempfile::tempdir_in(&run_scratch)?;
            let (elapsed, _) = run_local_transfer_bench(
                vec![b3_path.clone()],
                dst.path().to_path_buf(),
                opts.connections,
                mode,
                10_000_000_000,
                &run_scratch,
            )
            .await?;
            let recv = dst.path().join("large_bench.dat");
            assert_eq!(std::fs::metadata(&recv)?.len(), large_bytes);
            if opts.evict_cache {
                evict_file_cache(&recv);
            }
            drop(dst);
            settle_and_clear_caches(opts.evict_cache, opts.drop_caches, Some(&b3_path)).await;
            let mode_label = match mode {
                pb_core::DurabilityMode::Fast => "Fast / OS-Buffered",
                pb_core::DurabilityMode::Safe => "Safe 64MiB Group-Commit",
                pb_core::DurabilityMode::Paranoid => "Paranoid",
            };
            println!(
                "  End-to-End Large File Goodput ({mode_label}): {} (elapsed: {:.2}s)",
                fmt_rate_pair(large_bytes, elapsed),
                elapsed
            );
        }
    }

    // B4: Small-file pack tree from prepared corpus
    if stage_enabled(stages, "b4") {
        let b4_dir = corpus_root.join("b4_small");
        let (file_count, total_bytes) = count_files_and_bytes(&b4_dir);
        println!();
        println!(
            "[B4] Small-File Pack Transfer ({} files, {:.2} MB / {:.2} MiB)...",
            file_count,
            total_bytes as f64 / 1e6,
            total_bytes as f64 / 1_048_576.0
        );
        for &mode in &modes {
            settle_and_clear_caches(opts.evict_cache, opts.drop_caches, Some(&b4_dir)).await;
            let dst = tempfile::tempdir_in(&run_scratch)?;
            let (elapsed, _) = run_local_transfer_bench(
                vec![b4_dir.clone()],
                dst.path().to_path_buf(),
                opts.connections,
                mode,
                10_000_000_000,
                &run_scratch,
            )
            .await?;
            let recv_root = dst.path().join("b4_small");
            let stats = verify_directories_match(&b4_dir, &recv_root)?;
            if opts.evict_cache {
                evict_tree_cache(&recv_root);
            }
            drop(dst);
            settle_and_clear_caches(opts.evict_cache, opts.drop_caches, Some(&b4_dir)).await;
            let files_sec = if elapsed > 0.0 {
                stats.file_count as f64 / elapsed
            } else {
                0.0
            };
            let mode_label = match mode {
                pb_core::DurabilityMode::Fast => "Fast",
                pb_core::DurabilityMode::Safe => "Safe",
                pb_core::DurabilityMode::Paranoid => "Paranoid",
            };
            println!(
                "  End-to-End Small File Pack Goodput ({} files, {mode_label}): {}, {:.1} files/sec (elapsed: {:.2}s)",
                stats.file_count,
                fmt_rate_pair(stats.total_bytes, elapsed),
                files_sec,
                elapsed
            );
        }
    }

    // B5: Mixed dual-lane corpus from prepared corpus
    if stage_enabled(stages, "b5") {
        let b5_dir = corpus_root.join("b5_mixed");
        let (file_count, total_bytes) = count_files_and_bytes(&b5_dir);
        println!();
        println!(
            "[B5] Mixed Dual-Lane Corpus ({} files, {:.2} MB / {:.2} MiB)...",
            file_count,
            total_bytes as f64 / 1e6,
            total_bytes as f64 / 1_048_576.0
        );
        for &mode in &modes {
            settle_and_clear_caches(opts.evict_cache, opts.drop_caches, Some(&b5_dir)).await;
            let dst = tempfile::tempdir_in(&run_scratch)?;
            let (elapsed, _) = run_local_transfer_bench(
                vec![b5_dir.clone()],
                dst.path().to_path_buf(),
                opts.connections,
                mode,
                10_000_000_000,
                &run_scratch,
            )
            .await?;
            let recv_root = dst.path().join("b5_mixed");
            let stats = verify_directories_match(&b5_dir, &recv_root)?;
            if opts.evict_cache {
                evict_tree_cache(&recv_root);
            }
            drop(dst);
            settle_and_clear_caches(opts.evict_cache, opts.drop_caches, Some(&b5_dir)).await;
            let mode_label = match mode {
                pb_core::DurabilityMode::Fast => "Fast",
                pb_core::DurabilityMode::Safe => "Safe",
                pb_core::DurabilityMode::Paranoid => "Paranoid",
            };
            println!(
                "  Mixed Dual-Lane Goodput ({} files, {mode_label}): {}, {:.1} files/sec (elapsed: {:.2}s)",
                stats.file_count,
                fmt_rate_pair(stats.total_bytes, elapsed),
                if elapsed > 0.0 { stats.file_count as f64 / elapsed } else { 0.0 },
                elapsed
            );
        }
    }

    // B6: Zstd JSON file from prepared corpus (verifies fast-loopback auto-bypass vs slow-link compression)
    if stage_enabled(stages, "b6") {
        let b6_path = corpus_root.join("b6_zstd").join("telemetry_dump.json");
        let target_bytes = std::fs::metadata(&b6_path)?.len();
        println!();
        println!(
            "[B6] Structured JSON E2E Transfer ({:.0} MiB / {:.2} MB)...",
            target_bytes as f64 / 1_048_576.0,
            target_bytes as f64 / 1e6
        );
        settle_and_clear_caches(opts.evict_cache, opts.drop_caches, Some(&b6_path)).await;
        let dst = tempfile::tempdir_in(&run_scratch)?;
        let mode = *modes.last().unwrap_or(&pb_core::DurabilityMode::Safe);
        let (elapsed, wire_opt) = run_local_transfer_bench(
            vec![b6_path.clone()],
            dst.path().to_path_buf(),
            opts.connections,
            mode,
            100_000_000,
            &run_scratch,
        )
        .await?;
        let recv_file = dst.path().join("telemetry_dump.json");
        assert_eq!(std::fs::metadata(&recv_file)?.len(), target_bytes);
        if opts.evict_cache {
            evict_file_cache(&recv_file);
        }
        drop(dst);
        settle_and_clear_caches(opts.evict_cache, opts.drop_caches, Some(&b6_path)).await;
        let wire_bytes = wire_opt.unwrap_or(target_bytes);
        let ratio_pct = (wire_bytes as f64 / target_bytes.max(1) as f64) * 100.0;
        let note = if wire_bytes >= target_bytes {
            "auto-bypassed on >300 MB/s loopback"
        } else {
            "Zstd compressed on wire"
        };
        println!(
            "  Structured JSON E2E Goodput: {} | Wire: {:.2} MB ({:.1}%, {note}, elapsed: {:.2}s)",
            fmt_rate_pair(target_bytes, elapsed),
            wire_bytes as f64 / 1e6,
            ratio_pct,
            elapsed
        );
    }

    let _ = std::fs::remove_dir_all(&run_scratch);
    println!();
    println!("============================================================");
    println!("Benchmark completed successfully.");
    println!("============================================================");
    Ok(())
}

async fn cmd_bench_legacy(
    large_mb: u64,
    small_count: usize,
    connections: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir()?;
    cmd_bench_prepare(BenchPrepareOpts {
        dir: temp.path().to_path_buf(),
        profile: "quick".to_string(),
        large_mb: Some(large_mb),
        small_count: Some(small_count),
        force: true,
    })?;
    cmd_bench_run(BenchRunOpts {
        dir: temp.path().to_path_buf(),
        profile: "quick".to_string(),
        stages: Some("b2,b3,b4".to_string()),
        connections,
        durability: "both".to_string(),
        evict_cache: true,
        drop_caches: false,
    })
    .await
}

fn measure_noise_resolver_speed(
    resolver_fn: impl Fn() -> Box<dyn pb_crypto::noise::CryptoResolver + Send>,
    buf: &[u8],
) -> Result<f64, Box<dyn std::error::Error>> {
    let dialer_id = IdentityKeyPair::generate()?;
    let listener_id = IdentityKeyPair::generate()?;
    let hello_d = [1u8; 64];
    let hello_l = [2u8; 64];
    let prologue = control_prologue(&hello_d, &hello_l);

    let nonce_i = [10u8; 16];
    let dialer_commit = sas_commit(dialer_id.public_key(), &nonce_i);

    let mut dialer = ControlDialerHandshake::new_with_resolver(
        dialer_id.secret_key(),
        CipherSuite::Aes256Gcm,
        &prologue,
        resolver_fn(),
    )?;
    let mut listener = ControlListenerHandshake::new_with_resolver(
        listener_id.secret_key(),
        CipherSuite::Aes256Gcm,
        &prologue,
        dialer_commit,
        resolver_fn(),
    )?;

    let mut msg1_buf = [0u8; 2048];
    let len1 = dialer.write_msg1(&mut msg1_buf)?;
    listener.read_msg1(&msg1_buf[..len1])?;

    let msg2_payload = HandshakeMsg2Payload {
        nonce_r: [0xbb; 16],
        session_id: [0xcc; 16],
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        os: None,
        os_version: None,
        display_name: None,
    };
    let mut msg2_buf = [0u8; 2048];
    let len2 = listener.write_msg2(&msg2_payload, &mut msg2_buf)?;

    let (_msg2, _) = dialer.read_msg2(&msg2_buf[..len2])?;

    let msg3_payload = HandshakeMsg3Payload {
        nonce_i,
        pair_nonce: None,
        app_ver: "1.0.0".into(),
        device_class: "desktop".into(),
        display_name: "CLI".into(),
        os: None,
        os_version: None,
    };
    let mut msg3_buf = [0u8; 2048];
    let (len3, dialer_outcome) = dialer.write_msg3(&msg3_payload, &mut msg3_buf)?;
    let listener_outcome = listener.read_msg3(&msg3_buf[..len3])?;

    let mut dialer_session = dialer_outcome.record_session;
    let mut listener_session = listener_outcome.record_session;

    let chunk_size = 64_000;
    let chunks: Vec<&[u8]> = buf.chunks(chunk_size).collect();
    let crypto_iterations = 2;

    let start_crypto = Instant::now();
    for _ in 0..crypto_iterations {
        let mut cipher_records = Vec::with_capacity(chunks.len());
        for chunk in &chunks {
            let mut ct = Vec::new();
            dialer_session.seal_record(chunk, &mut ct)?;
            cipher_records.push(ct);
        }
        for ct in &cipher_records {
            let mut pt = Vec::new();
            listener_session.open_record(&ct[2..], &mut pt)?;
        }
    }
    let elapsed = start_crypto.elapsed().as_secs_f64();
    let speed = (crypto_iterations as f64 * buf.len() as f64) / elapsed / 1e9;
    Ok(speed)
}

type MicroBenchResult = (f64, f64, f64, f64, f64);

fn bench_micro() -> Result<MicroBenchResult, Box<dyn std::error::Error>> {
    let buf_size = 32 * 1024 * 1024; // 32 MiB
    let buf = vec![0x3Au8; buf_size];
    let segment_size = 8 * 1024 * 1024; // 8 MiB
    let iterations = 4;

    let start_blake = Instant::now();
    for _ in 0..iterations {
        let mut cvs = Vec::with_capacity(8);
        for (i, chunk) in buf.chunks(segment_size).enumerate() {
            let cv = pb_crypto::hash::segment_cv(i as u64, chunk);
            cvs.push(cv);
        }
        let _root = pb_crypto::hash::fold_root(&cvs)?;
    }
    let elapsed_blake = start_blake.elapsed().as_secs_f64();
    let blake3_speed = (iterations as f64 * buf_size as f64) / elapsed_blake / 1e9;

    let default_speed =
        measure_noise_resolver_speed(pb_crypto::noise::pure_default_noise_resolver, &buf)?;
    let ring_speed = measure_noise_resolver_speed(pb_crypto::noise::default_noise_resolver, &buf)?;

    let text_buf = generate_varied_json_block(buf_size, 0xCAFE_BABE);
    let mut comp = pb_transfer::compress::ReusableZstdCompressor::new(3)?;
    let start_zstd = Instant::now();
    let mut total_out = 0usize;
    for chunk in text_buf.chunks(512 * 1024) {
        let (out, _used) = comp.maybe_compress_unit(chunk, false, 100_000_000, 3);
        total_out += out.len();
    }
    let elapsed_zstd = start_zstd.elapsed().as_secs_f64();
    let zstd_mb_s = (text_buf.len() as f64 / 1_000_000.0) / elapsed_zstd.max(1e-6);
    let zstd_ratio = total_out as f64 / text_buf.len() as f64;

    Ok((
        blake3_speed,
        default_speed,
        ring_speed,
        zstd_mb_s,
        zstd_ratio,
    ))
}

fn cmd_manifest(action: ManifestAction) -> Result<(), Box<dyn std::error::Error>> {
    match action {
        ManifestAction::Keygen => {
            let seed =
                pb_crypto::generate_manifest_signing_seed().map_err(std::io::Error::other)?;
            let pubkey =
                pb_crypto::manifest_public_key_from_seed(&seed).map_err(std::io::Error::other)?;
            println!("PRIVATE_SEED_HEX={}", pb_crypto::encode_key_hex(&seed));
            println!("PUBLIC_KEY_HEX={}", pb_crypto::encode_key_hex(&pubkey));
        }
        ManifestAction::Sign {
            seed_file,
            input,
            output,
        } => {
            let seed_raw = std::fs::read_to_string(&seed_file)?;
            let seed = pb_crypto::decode_key_hex(&seed_raw)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
            let payload_raw = std::fs::read_to_string(&input)?;
            // Validate JSON and minify cleanly for deterministic payload_json storage
            let parsed: serde_json::Value = serde_json::from_str(&payload_raw)?;
            let payload_json = serde_json::to_string(&parsed)?;
            let sig = pb_crypto::sign_manifest_payload(&seed, payload_json.as_bytes())
                .map_err(std::io::Error::other)?;
            let envelope = serde_json::json!({
                "schema_version": 1,
                "payload_json": payload_json,
                "signature_b64": pb_crypto::encode_signature_b64(&sig),
            });
            std::fs::write(&output, serde_json::to_string_pretty(&envelope)? + "\n")?;
            println!("Signed manifest written to {}", output.display());
        }
        ManifestAction::Verify { pubkey, input } => {
            let raw = std::fs::read_to_string(&input)?;
            let env: serde_json::Value = serde_json::from_str(&raw)?;
            let payload_json = env
                .get("payload_json")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, "missing payload_json")
                })?;
            let sig_b64 = env
                .get("signature_b64")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    std::io::Error::new(std::io::ErrorKind::InvalidData, "missing signature_b64")
                })?;
            if !pb_crypto::verify_manifest_signature_encoded(&pubkey, payload_json, sig_b64) {
                return Err("manifest Ed25519 signature verification FAILED".into());
            }
            println!("PASS: manifest Ed25519 signature verified.");
        }
    }
    Ok(())
}
