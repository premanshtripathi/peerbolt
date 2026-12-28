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
mod bench;

use pb_crypto::qr::QrPairingPayload;
use pb_net::interfaces::InterfaceFilterPolicy;
use pb_net::race::CandidateAddr;
use pb_net::LinkClass;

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
        /// Corpus directory on disk (default: ~/.cache/peerbolt-bench or %LOCALAPPDATA%\peerbolt-bench)
        #[arg(long)]
        dir: Option<PathBuf>,

        /// Preset profile: "quick" (128 MiB / 500 files) or "full" (2 GiB / 5,000 files)
        #[arg(long, default_value = "full")]
        profile: String,

        /// Override large file size in MiB (default: 128 quick, 2048 full)
        #[arg(short, long)]
        large_mb: Option<u64>,

        /// Override small-file count (default: 500 quick, 5000 full)
        #[arg(short, long)]
        small_count: Option<usize>,

        /// Override B7 resume benchmark file size in MiB (default: 64 quick, 512 full)
        #[arg(long)]
        resume_mb: Option<u64>,

        /// Force regeneration even if valid corpus files already exist on disk
        #[arg(long, default_value_t = false)]
        force: bool,
    },

    /// Run strictly isolated cross-OS benchmarks (B1-B7) with cache flush & cooldown barriers
    Run {
        /// Prepared corpus directory on disk
        #[arg(long)]
        dir: Option<PathBuf>,

        /// Preset profile expected in corpus: "quick" or "full"
        #[arg(long, default_value = "full")]
        profile: String,

        /// Optional comma-separated stage filter (e.g. b1,b2,b3,b4,b5,b6,b7)
        #[arg(long)]
        stages: Option<String>,

        /// Parallel data connections: 0 = peak (4) + adaptive (0) & B1 1..8 sweep, 1..=16 = fixed
        #[arg(short, long, default_value_t = 0)]
        connections: usize,

        /// Durability mode for disk transfers: "safe", "fast", or "both" (default: both)
        #[arg(long, default_value = "both")]
        durability: String,

        /// Skip per-stage source cache eviction
        #[arg(long, default_value_t = false)]
        no_evict: bool,

        /// Also drop Linux page/dentry/inode caches (/proc/sys/vm/drop_caches) before each disk pass (requires root/sudo)
        #[arg(long, default_value_t = false)]
        drop_caches: bool,

        /// Cooldown seconds between isolated disk passes (default: 5 full, 2 quick)
        #[arg(long)]
        cooldown_secs: Option<u64>,

        /// Write structured JSON benchmark report to this file path
        #[arg(long)]
        json: Option<PathBuf>,

        /// Label for this machine/OS in JSON reports and comparison tables (e.g. Ubuntu-NVMe)
        #[arg(long)]
        label: Option<String>,
    },

    /// Compare one or more JSON benchmark reports side by side as a Markdown table
    Compare {
        /// Paths to JSON reports produced by `peerbolt bench run --json`
        #[arg(required = true)]
        files: Vec<PathBuf>,

        /// Optional file path to save the generated Markdown table
        #[arg(short, long)]
        markdown: Option<PathBuf>,
    },

    /// Delete prepared benchmark files and scratch directories from disk
    Clean {
        /// Corpus directory to remove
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
                resume_mb,
                force,
            }) => {
                bench::cmd_bench_prepare(bench::BenchPrepareOpts {
                    dir: bench::resolve_bench_dir(dir),
                    profile,
                    large_mb: prep_large,
                    small_count: prep_small,
                    resume_mb,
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
                cooldown_secs,
                json,
                label,
            }) => {
                bench::cmd_bench_run(bench::BenchRunOpts {
                    dir: bench::resolve_bench_dir(dir),
                    profile,
                    stages,
                    connections: run_conns,
                    durability,
                    evict_cache: !no_evict,
                    drop_caches,
                    cooldown_secs,
                    json_out: json,
                    label,
                })
                .await?;
            }
            Some(BenchAction::Compare { files, markdown }) => {
                bench::cmd_bench_compare(files, markdown)?;
            }
            Some(BenchAction::Clean { dir }) => {
                bench::cmd_bench_clean(&bench::resolve_bench_dir(dir))?;
            }
            None => {
                bench::cmd_bench_legacy(large_mb, small_count, connections).await?;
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
