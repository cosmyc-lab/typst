//! Validates every example's emitted CND against the pinned cnd-sdk.
//!
//! Needs a checkout of cnd-sdk at the SHA in `CND_SDK_REF`, named by
//! `CND_SDK_DIR`, with its environment synced (`uv sync`).
//!
//! - `CND_SDK_DIR` unset: the test cannot run. It prints a banner on stderr
//!   and passes, so a plain `cargo test` stays self-contained. A passing run
//!   without the variable has checked nothing: read the banner.
//! - `CND_SDK_GATE_REQUIRED=1`: an unset `CND_SDK_DIR` fails the test
//!   instead. Set it wherever the gate must not be skipped silently (CI, a
//!   release check).
//!
//! ```text
//! CND_SDK_DIR=/path/to/cnd-sdk CND_SDK_GATE_REQUIRED=1 \
//!     cargo test -p typst-cnd --test sdk_gate -- --nocapture
//! ```

mod common;

use std::path::PathBuf;
use std::process::Command;

use common::{all_example_files, cnd_for_example};
use typst_cnd::cnd_to_json;

/// Whether the gate must run: `CND_SDK_GATE_REQUIRED` set to anything but
/// empty or `0`.
fn gate_required() -> bool {
    std::env::var("CND_SDK_GATE_REQUIRED")
        .is_ok_and(|value| !value.is_empty() && value != "0")
}

#[test]
fn every_example_validates_against_the_pinned_sdk() {
    let Some(sdk) = std::env::var_os("CND_SDK_DIR") else {
        eprintln!(
            "\n##########################################################\n\
             # sdk_gate SKIPPED: CND_SDK_DIR is not set.\n\
             # No example was validated against the pinned cnd-sdk.\n\
             # Set CND_SDK_DIR to a checkout at the SHA in CND_SDK_REF to\n\
             # run it, and CND_SDK_GATE_REQUIRED=1 to fail instead of skip.\n\
             ##########################################################\n"
        );
        assert!(
            !gate_required(),
            "CND_SDK_GATE_REQUIRED is set but CND_SDK_DIR is not: the SDK gate \
             cannot be skipped"
        );
        return;
    };
    let sdk = PathBuf::from(sdk);
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));

    let pinned = std::fs::read_to_string(crate_dir.join("CND_SDK_REF"))
        .expect("read CND_SDK_REF")
        .trim()
        .to_string();
    let out = Command::new("git")
        .arg("-C")
        .arg(&sdk)
        .args(["rev-parse", "HEAD"])
        .output()
        .expect("run git");
    assert!(out.status.success(), "git rev-parse failed in {}", sdk.display());
    let actual = String::from_utf8_lossy(&out.stdout).trim().to_string();
    assert_eq!(actual, pinned, "CND_SDK_DIR is at {actual}, CND_SDK_REF pins {pinned}");

    let tmp = tempfile::tempdir().expect("tempdir");
    let mut count = 0;
    for path in all_example_files() {
        let name = path.file_name().and_then(|n| n.to_str()).expect("name");
        let stem = path.file_stem().and_then(|n| n.to_str()).expect("stem");
        let cnd = cnd_for_example(name);
        let json = cnd_to_json(&cnd).expect("serialize");
        std::fs::write(tmp.path().join(format!("{stem}.cnd")), json).expect("write");
        count += 1;
    }
    assert!(count > 0, "no examples found");

    let output = Command::new("uv")
        .arg("run")
        .arg("--project")
        .arg(&sdk)
        .args(["--frozen", "python", "-I"])
        .arg(crate_dir.join("tests").join("sdk_gate.py"))
        .arg(tmp.path())
        .env("CND_SDK_DIR", &sdk)
        .output()
        .expect("run uv");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    println!("{stdout}");
    assert!(
        output.status.success(),
        "sdk gate failed ({:?})\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
        output.status.code()
    );
    println!("sdk_gate: {count} examples PASS");
}
