// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! `pb-cli` — Command-line interface and performance benchmark harness for Peerbolt.
//!
//! Normative implementation of `docs/PLAN_V2.md` (§3.2, §11.1, §11.2, §12.1):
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

    /// Run automated performance benchmarks (micro, large file, small file pack)
    Bench {
        /// Size of large file in MiB (default 128)
        #[arg(short, long, default_value_t = 128)]
        large_mb: u64,

        /// Number of small files for pack lane (default 500)
        #[arg(short, long, default_value_t = 500)]
        small_count: usize,

        /// Number of parallel data connections (default 4)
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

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
            large_mb,
            small_count,
            connections,
        } => {
            cmd_bench(large_mb, small_count, connections).await?;
        }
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

async fn cmd_bench(
    large_mb: u64,
    small_count: usize,
    connections: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    println!("============================================================");
    println!("       Peerbolt Automated Localhost Benchmark          ");
    println!("============================================================");

    // 1. Micro-benchmark (B2)
    println!("\n[1/3] Running Micro-benchmark (B2)...");
    let (blake3_speed, default_speed, ring_speed) = bench_micro()?;
    println!("  BLAKE3 Subtree Hashing Speed: {:.2} GB/s", blake3_speed);
    println!(
        "  Noise RecordSession Crypto Speed (DefaultResolver vs RingResolver): {:.2} GB/s -> {:.2} GB/s",
        default_speed, ring_speed
    );

    // 2. Large-File Benchmark (B3)
    println!(
        "\n[2/3] Running Large-File Benchmark (B3: {} MiB, {} connections)...",
        large_mb, connections
    );
    let (goodput_fast, _) =
        bench_large_file_mode(large_mb, connections, pb_core::DurabilityMode::Fast).await?;
    let (goodput_safe, elapsed_safe) =
        bench_large_file_mode(large_mb, connections, pb_core::DurabilityMode::Safe).await?;
    println!(
        "  End-to-End Large File Goodput (Fast / Memory-Cached vs Safe 64MiB Group-Commit): {:.2} MB/s / {:.2} MB/s (elapsed: {:.2}s)",
        goodput_fast, goodput_safe, elapsed_safe
    );

    // 3. Small-File Pack Benchmark (B4)
    println!(
        "\n[3/3] Running Small-File Pack Benchmark (B4: {} files)...",
        small_count
    );
    let (small_goodput, files_sec, small_elapsed) = bench_small_files(small_count).await?;
    println!(
        "  End-to-End Small File Pack Goodput ({} files): {:.2} MB/s, {:.1} files/sec (elapsed: {:.2}s)",
        small_count, small_goodput, files_sec, small_elapsed
    );

    println!("\n============================================================");
    println!("Benchmark completed successfully.");
    println!("============================================================");
    Ok(())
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

fn bench_micro() -> Result<(f64, f64, f64), Box<dyn std::error::Error>> {
    let buf_size = 32 * 1024 * 1024; // 32 MiB
    let buf = vec![0x3Au8; buf_size];
    let segment_size = 8 * 1024 * 1024; // 8 MiB
    let iterations = 4;

    // BLAKE3 segment CV + fold root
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

    Ok((blake3_speed, default_speed, ring_speed))
}

async fn bench_large_file_mode(
    large_mb: u64,
    connections: usize,
    durability: pb_core::DurabilityMode,
) -> Result<(f64, f64), Box<dyn std::error::Error>> {
    let src_temp = tempfile::tempdir()?;
    let dst_temp = tempfile::tempdir()?;
    let file_path = src_temp.path().join("large_bench.dat");
    generate_large_file(&file_path, large_mb * 1024 * 1024, 0x12345678)?;

    let config_b = EngineConfig {
        display_name: "Bench Receiver".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: connections.clamp(1, 8),
        durability,
    };
    let engine_b = PeerboltEngine::start(config_b).await?;

    let config_a = EngineConfig {
        display_name: "Bench Sender".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: tempfile::tempdir()?.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: connections.clamp(1, 8),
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
        est_bps: 10_000_000_000,
    };

    let start_time = Instant::now();
    let session_a = engine_a
        .send_files(vec![candidate], vec![file_path.clone()], None)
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
                    _ => {}
                }
            }
        }
    }

    let elapsed = start_time.elapsed().as_secs_f64();
    // Payload file is `large_mb` MiB; report exact decimal MB/s (1e6 bytes/s, #41b).
    let total_bytes = (large_mb * 1024 * 1024) as f64;
    let goodput = if elapsed > 0.0 {
        (total_bytes / 1_000_000.0) / elapsed
    } else {
        0.0
    };

    engine_a.shutdown();
    engine_b.shutdown();

    // Verify received file
    let recv_file = dst_temp.path().join("large_bench.dat");
    assert!(recv_file.exists(), "Received file must exist");
    let meta = std::fs::metadata(&recv_file)?;
    assert_eq!(meta.len(), large_mb * 1024 * 1024);

    Ok((goodput, elapsed))
}

async fn bench_small_files(
    small_count: usize,
) -> Result<(f64, f64, f64), Box<dyn std::error::Error>> {
    let src_temp = tempfile::tempdir()?;
    let dst_temp = tempfile::tempdir()?;
    generate_small_file_tree(src_temp.path(), small_count, 4, 16_384)?;

    let config_b = EngineConfig {
        display_name: "Pack Bench Receiver".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: dst_temp.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 4,
        durability: pb_core::DurabilityMode::Safe,
    };
    let engine_b = PeerboltEngine::start(config_b).await?;

    let config_a = EngineConfig {
        display_name: "Pack Bench Sender".to_string(),
        listen_port: 0,
        bind_addr: std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        default_dest_dir: tempfile::tempdir()?.path().to_path_buf(),
        default_collision_policy: CollisionPolicy::AutoRename,
        num_data_connections: 4,
        durability: pb_core::DurabilityMode::Safe,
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
        est_bps: 10_000_000_000,
    };

    let start_time = Instant::now();
    let session_a = engine_a
        .send_files(vec![candidate], vec![src_temp.path().to_path_buf()], None)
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
                    _ => {}
                }
            }
        }
    }

    let elapsed = start_time.elapsed().as_secs_f64();

    engine_a.shutdown();
    engine_b.shutdown();

    let root_name = src_temp.path().file_name().unwrap();
    let recv_root = dst_temp.path().join(root_name);
    let stats = verify_directories_match(src_temp.path(), &recv_root)?;
    let total_mb = stats.total_bytes as f64 / 1_000_000.0;
    let goodput = if elapsed > 0.0 {
        total_mb / elapsed
    } else {
        0.0
    };
    let files_sec = if elapsed > 0.0 {
        (stats.file_count as f64) / elapsed
    } else {
        0.0
    };

    Ok((goodput, files_sec, elapsed))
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
