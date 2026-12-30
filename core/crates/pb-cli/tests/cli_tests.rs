// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for `peerbolt` CLI binary.
//!
//! - Test 1: `inspect` decoding on Appendix D.3 golden hex vector.
//! - Test 2: End-to-end `bench --large-mb 16 --small-count 50 --connections 2` regression test.

use std::process::Command;

#[test]
fn test_inspect_golden_hex_vector() {
    let bin = env!("CARGO_BIN_EXE_peerbolt");
    let output = Command::new(bin)
        .args(["inspect", "100000000000002A000000000080000000400000"])
        .output()
        .expect("Failed to execute peerbolt inspect");

    assert!(output.status.success(), "inspect command must succeed");
    let stdout = String::from_utf8(output.stdout).expect("Valid UTF-8 output");

    // Appendix D.3 expectations:
    // Type: FileChunk (0x10)
    // Unit ID: 42
    // Offset: 8 MiB (8388608 bytes)
    // Length: 4 MiB (4194304 bytes)
    assert!(
        stdout.contains("0x10") || stdout.contains("FileChunk"),
        "Missing FileChunk type in: {}",
        stdout
    );
    assert!(stdout.contains("42"), "Missing Unit ID 42 in: {}", stdout);
    assert!(
        stdout.contains("8388608"),
        "Missing Offset 8388608 in: {}",
        stdout
    );
    assert!(
        stdout.contains("4194304"),
        "Missing Length 4194304 in: {}",
        stdout
    );
}

#[test]
fn test_bench_cli_invocation() {
    let bin = env!("CARGO_BIN_EXE_peerbolt");
    let output = Command::new(bin)
        .args([
            "bench",
            "--large-mb",
            "16",
            "--small-count",
            "50",
            "--connections",
            "2",
        ])
        .output()
        .expect("Failed to execute peerbolt bench");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    if !output.status.success() {
        panic!(
            "peerbolt bench failed with status {:?}\nSTDOUT:\n{}\nSTDERR:\n{}",
            output.status, stdout, stderr
        );
    }

    assert!(
        stdout.contains("BLAKE3 Subtree Hashing Speed"),
        "Output missing BLAKE3 speed: {}",
        stdout
    );
    assert!(
        stdout.contains("Noise RecordSession Crypto Speed"),
        "Output missing Noise speed: {}",
        stdout
    );
    assert!(
        stdout.contains("End-to-End Large File Goodput"),
        "Output missing large file goodput: {}",
        stdout
    );
    assert!(
        stdout.contains("End-to-End Small File Pack Goodput"),
        "Output missing small file goodput: {}",
        stdout
    );
}

#[test]
fn test_cli_send_recv_with_simulated_interactive_prompts() {
    let bin = env!("CARGO_BIN_EXE_peerbolt");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let dest_temp = tempfile::tempdir().unwrap();
    let docs_dir = std::fs::canonicalize(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docs"),
    )
    .expect("docs dir must exist");

    let mut recv_proc = Command::new(bin)
        .args([
            "recv",
            "--port",
            &port.to_string(),
            "--dest",
            dest_temp.path().to_str().unwrap(),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to start peerbolt recv");

    let recv_stdout = recv_proc.stdout.take().unwrap();
    let mut recv_reader = std::io::BufReader::new(recv_stdout);
    use std::io::BufRead;
    use std::io::Write;

    let mut initial_recv_lines = Vec::new();
    let mut actual_port = port;
    for line in (&mut recv_reader).lines() {
        let line = line.expect("Failed to read line from receiver");
        if let Some(pos) = line.find("PeerBolt Receiver listening on port ") {
            let port_str = &line[pos + "PeerBolt Receiver listening on port ".len()..];
            if let Ok(p) = port_str.trim().parse::<u16>() {
                actual_port = p;
            }
        }
        let done = line.contains("Waiting for incoming connections");
        initial_recv_lines.push(line);
        if done {
            break;
        }
    }

    let mut send_proc = Command::new(bin)
        .args([
            "send",
            "--target",
            &format!("127.0.0.1:{}", actual_port),
            docs_dir.to_str().unwrap(),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to start peerbolt send");

    let mut send_stdin = send_proc.stdin.take().unwrap();
    let send_stdout = send_proc.stdout.take().unwrap();
    let send_stderr = send_proc.stderr.take().unwrap();

    let send_thread = std::thread::spawn(move || {
        let reader = std::io::BufReader::new(send_stdout);
        let mut output = String::new();
        let mut sas_answered = false;
        for line in reader.lines().map_while(Result::ok) {
            if !sas_answered && line.contains("SAS Verification Code:") {
                sas_answered = true;
                let _ = send_stdin.write_all(b"y\n");
                let _ = send_stdin.flush();
            }
            output.push_str(&line);
            output.push('\n');
        }
        output
    });

    let send_err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut reader = send_stderr;
        use std::io::Read;
        let _ = reader.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).to_string()
    });

    let mut recv_stdin = recv_proc.stdin.take().unwrap();
    let recv_stderr = recv_proc.stderr.take().unwrap();

    let recv_thread = std::thread::spawn(move || {
        let mut output = initial_recv_lines.join("\n");
        output.push('\n');
        let mut sas_answered = false;
        let mut offer_answered = false;
        for line in recv_reader.lines().map_while(Result::ok) {
            if !sas_answered && line.contains("SAS Verification Code:") {
                sas_answered = true;
                let _ = recv_stdin.write_all(b"y\n");
                let _ = recv_stdin.flush();
            }
            if !offer_answered && line.contains("Incoming transfer offer from") {
                offer_answered = true;
                let _ = recv_stdin.write_all(b"y\n");
                let _ = recv_stdin.flush();
            }
            output.push_str(&line);
            output.push('\n');
        }
        output
    });

    let recv_err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut reader = recv_stderr;
        use std::io::Read;
        let _ = reader.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).to_string()
    });

    let send_status = send_proc.wait().expect("Failed to wait on send");
    let recv_status = recv_proc.wait().expect("Failed to wait on recv");

    let send_output = send_thread.join().expect("Send thread panicked");
    let recv_output = recv_thread.join().expect("Recv thread panicked");
    let _send_err = send_err_thread.join().expect("Send err thread panicked");
    let _recv_err = recv_err_thread.join().expect("Recv err thread panicked");

    assert!(
        send_status.success(),
        "Sender failed with output:\n{}",
        send_output
    );
    assert!(
        recv_status.success(),
        "Receiver failed with output:\n{}",
        recv_output
    );

    assert!(
        send_output.contains("Transfer completed successfully"),
        "Sender missing completion message:\n{}",
        send_output
    );
    assert!(
        recv_output.contains("Transfer received successfully"),
        "Receiver missing completion message:\n{}",
        recv_output
    );

    // Verify all files in docs arrived in destination
    let dest_docs = dest_temp.path().join("docs");
    assert!(dest_docs.exists(), "Destination docs directory must exist");
    for entry in std::fs::read_dir(&docs_dir).unwrap() {
        let entry = entry.unwrap();
        let file_name = entry.file_name();
        let dest_file = dest_docs.join(&file_name);
        assert!(
            dest_file.exists(),
            "File {:?} was not transferred",
            file_name
        );
    }
}

#[test]
fn test_cli_send_recv_with_qr_uri_even_on_same_host() {
    let bin = env!("CARGO_BIN_EXE_peerbolt");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let dest_temp = tempfile::tempdir().unwrap();
    let docs_dir = std::fs::canonicalize(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../docs"),
    )
    .expect("docs dir must exist");

    let mut recv_proc = Command::new(bin)
        .args([
            "recv",
            "--port",
            &port.to_string(),
            "--dest",
            dest_temp.path().to_str().unwrap(),
            "--qr",
            "--yes",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to start peerbolt recv with --qr");

    let recv_stdout = recv_proc.stdout.take().unwrap();
    let mut recv_reader = std::io::BufReader::new(recv_stdout);
    use std::io::BufRead;

    let mut qr_uri = String::new();
    let mut initial_lines = Vec::new();
    for line in (&mut recv_reader).lines() {
        let line = line.expect("Failed to read line from receiver");
        if line.starts_with("peerbolt://") {
            qr_uri = line.trim().to_string();
            initial_lines.push(line);
            break;
        }
        initial_lines.push(line);
    }
    assert!(
        !qr_uri.is_empty(),
        "Failed to extract QR URI from receiver output"
    );

    let recv_stderr = recv_proc.stderr.take().unwrap();
    let recv_err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let mut reader = recv_stderr;
        use std::io::Read;
        let _ = reader.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).to_string()
    });

    let recv_thread = std::thread::spawn(move || {
        let mut output = initial_lines.join("\n");
        output.push('\n');
        for line in recv_reader.lines().map_while(Result::ok) {
            output.push_str(&line);
            output.push('\n');
        }
        output
    });

    // Brief settle so macOS listener loop is ready after printing QR URI
    std::thread::sleep(std::time::Duration::from_millis(150));

    // Start sender targeting the QR URI (no --yes flag, zero-prompt QR transfer)
    let send_proc = Command::new(bin)
        .args(["send", "--target", &qr_uri, docs_dir.to_str().unwrap()])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("Failed to start peerbolt send with QR target");

    let send_output = send_proc
        .wait_with_output()
        .expect("Failed to wait on send");
    let recv_status = recv_proc.wait().expect("Failed to wait on recv");
    let recv_output = recv_thread.join().expect("Recv thread panicked");
    let recv_err = recv_err_thread.join().expect("Recv err thread panicked");

    let send_stdout = String::from_utf8_lossy(&send_output.stdout);
    let send_stderr = String::from_utf8_lossy(&send_output.stderr);

    assert!(
        send_output.status.success(),
        "Sender failed:\nSTDOUT:\n{}\nSTDERR:\n{}\nRECV STATUS: {:?}\nRECV STDOUT:\n{}\nRECV STDERR:\n{}",
        send_stdout,
        send_stderr,
        recv_status,
        recv_output,
        recv_err
    );
    assert!(recv_status.success(), "Receiver failed:\n{}", recv_output);

    // Verify neither side asked for manual SAS verification
    assert!(
        !send_stdout.contains("Verify SAS code matches peer?"),
        "Sender must skip manual SAS prompt in QR Mode 1:\n{}",
        send_stdout
    );
    assert!(
        !recv_output.contains("Verify SAS code matches peer?"),
        "Receiver must skip manual SAS prompt in QR Mode 1:\n{}",
        recv_output
    );

    assert!(
        send_stdout.contains("Transfer completed successfully"),
        "Sender output missing completion message:\n{}",
        send_stdout
    );
    assert!(
        recv_output.contains("Transfer received successfully"),
        "Receiver output missing completion message:\n{}",
        recv_output
    );

    // Verify all files in docs transferred cleanly
    let dest_docs = dest_temp.path().join("docs");
    assert!(dest_docs.exists(), "Destination docs directory must exist");
    for entry in std::fs::read_dir(&docs_dir).unwrap() {
        let entry = entry.unwrap();
        let file_name = entry.file_name();
        let dest_file = dest_docs.join(&file_name);
        assert!(
            dest_file.exists(),
            "File {:?} was not transferred via QR pairing",
            file_name
        );
    }
}

#[test]
fn test_bench_isolated_b1_b7_json_and_compare() {
    let bin = env!("CARGO_BIN_EXE_peerbolt");
    let tmp = tempfile::tempdir().unwrap();
    let bench_dir = tmp.path().join("corpus_root");
    let report_json = tmp.path().join("report_a.json");
    let compare_md = tmp.path().join("compare.md");

    let prep = Command::new(bin)
        .args([
            "bench",
            "prepare",
            "--dir",
            bench_dir.to_str().unwrap(),
            "--profile",
            "quick",
            "--large-mb",
            "16",
            "--small-count",
            "40",
            "--resume-mb",
            "16",
        ])
        .output()
        .expect("Failed to execute peerbolt bench prepare");
    assert!(
        prep.status.success(),
        "bench prepare failed:\nSTDOUT:\n{}\nSTDERR:\n{}",
        String::from_utf8_lossy(&prep.stdout),
        String::from_utf8_lossy(&prep.stderr)
    );

    let run = Command::new(bin)
        .args([
            "bench",
            "run",
            "--dir",
            bench_dir.to_str().unwrap(),
            "--profile",
            "quick",
            "--stages",
            "b1,b2,b3,b4,b5,b6,b7",
            "--connections",
            "2",
            "--durability",
            "safe",
            "--cooldown-secs",
            "0",
            "--label",
            "TestHost",
            "--json",
            report_json.to_str().unwrap(),
        ])
        .output()
        .expect("Failed to execute peerbolt bench run");
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "bench run B1-B7 failed:\nSTDOUT:\n{stdout}\nSTDERR:\n{stderr}"
    );
    for expected in [
        "[B1] RAM / Memory-Only Engine Ceiling",
        "[B2] Micro-benchmark",
        "[B3] Large-File Transfer",
        "[B4] Small-File Pack Transfer",
        "[B5] Mixed Dual-Lane Corpus",
        "[B6] Structured JSON E2E Transfer",
        "[B7] Preallocated 50% Resume Handoff",
        "Saved JSON benchmark report:",
    ] {
        assert!(
            stdout.contains(expected),
            "Missing '{expected}' in:\n{stdout}"
        );
    }
    assert!(
        report_json.exists(),
        "Expected JSON report file to be created"
    );

    let cmp = Command::new(bin)
        .args([
            "bench",
            "compare",
            report_json.to_str().unwrap(),
            "--markdown",
            compare_md.to_str().unwrap(),
        ])
        .output()
        .expect("Failed to execute peerbolt bench compare");
    let cmp_out = String::from_utf8_lossy(&cmp.stdout);
    assert!(
        cmp.status.success(),
        "bench compare failed:\nSTDOUT:\n{cmp_out}\nSTDERR:\n{}",
        String::from_utf8_lossy(&cmp.stderr)
    );
    assert!(cmp_out.contains("TestHost"));
    assert!(cmp_out.contains("B1b Full Pipeline RAM Ceiling"));
    assert!(cmp_out.contains("B7 Resume 50% (Effective)"));
    assert!(compare_md.exists());
}
