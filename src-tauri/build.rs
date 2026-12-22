use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    // Embed exact CI Build Number (GITHUB_RUN_NUMBER), commit SHA & compile timestamp
    // so PrimeStation detects newer builds deterministically even while version stays v1.0.0!
    let build_num: u64 = std::env::var("GITHUB_RUN_NUMBER")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);

    let sha = std::env::var("GITHUB_SHA")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            Command::new("git")
                .args(["rev-parse", "--short=7", "HEAD"])
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        })
        .unwrap_or_else(|| "dev".to_string());
    let short_sha: String = sha.chars().take(7).collect();

    let epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    println!("cargo:rustc-env=PRIMESTATION_BUILD_NUMBER={}", build_num);
    println!("cargo:rustc-env=PRIMESTATION_BUILD_SHA={}", short_sha);
    println!("cargo:rustc-env=PRIMESTATION_BUILD_EPOCH={}", epoch);
    println!("cargo:rerun-if-env-changed=GITHUB_RUN_NUMBER");
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");

    tauri_build::build()
}
