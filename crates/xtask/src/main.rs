//! Pure-Rust build tool for bundling the WASM client into `client/dist/`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{exit, Command};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("build-client") {
        eprintln!("Usage: cargo run -p xtask -- build-client [--release]");
        exit(1);
    }
    let release = args.iter().any(|a| a == "--release");

    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("xtask sits inside crates/xtask")
        .to_path_buf();

    let mut cargo_cmd = Command::new("cargo");
    cargo_cmd
        .current_dir(&workspace_root)
        .args(["build", "-p", "red-tetris-client", "--target", "wasm32-unknown-unknown"]);
    if release {
        cargo_cmd.arg("--release");
    }
    run(&mut cargo_cmd, "cargo build wasm32");

    let profile = if release { "release" } else { "debug" };
    let wasm_path = workspace_root
        .join("target")
        .join("wasm32-unknown-unknown")
        .join(profile)
        .join("red_tetris_client.wasm");
    let dist_dir = workspace_root.join("client").join("dist");
    if dist_dir.exists() {
        fs::remove_dir_all(&dist_dir).expect("clean client/dist");
    }
    fs::create_dir_all(&dist_dir).expect("create client/dist");

    let mut wb_cmd = Command::new("wasm-bindgen");
    wb_cmd
        .args(["--target", "web", "--no-typescript", "--out-dir"])
        .arg(&dist_dir)
        .arg(&wasm_path);
    run(&mut wb_cmd, "wasm-bindgen");

    let static_dir = workspace_root.join("client").join("static");
    for file in ["index.html", "style.css"] {
        fs::copy(static_dir.join(file), dist_dir.join(file))
            .unwrap_or_else(|err| panic!("failed to copy {file}: {err}"));
    }

    println!("Built WASM client into {}:", dist_dir.display());
    let mut entries: Vec<_> = fs::read_dir(&dist_dir)
        .expect("read dist dir")
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
        println!("  {:<32} {:>8} bytes", entry.file_name().to_string_lossy(), len);
    }
}

fn run(cmd: &mut Command, label: &str) {
    let status = cmd
        .status()
        .unwrap_or_else(|err| panic!("failed to launch {label}: {err}"));
    if !status.success() {
        eprintln!("{label} failed with status {status}");
        exit(status.code().unwrap_or(1));
    }
}
