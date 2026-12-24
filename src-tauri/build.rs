use std::{env, path::Path, process::Command};

fn main() {
    tauri_build::build();
    build_island();
}

/// Compiles the Swift panel in `macos-overlay/` into this program.
fn build_island() {
    println!("cargo:rerun-if-changed=macos-overlay");
    let variable = |name: &str| env::var(name).unwrap_or_else(|_| panic!("Cargo sets {name}"));
    let architecture = match variable("CARGO_CFG_TARGET_ARCH").as_str() {
        "aarch64" => "arm64".to_owned(),
        other => other.to_owned(),
    };
    let output = variable("OUT_DIR");
    let sources = ["Bridge", "Celebration", "Figures", "Island", "Logo", "Mascot", "Model", "Notices", "Pictures", "Views"]
        .map(|name| format!("macos-overlay/{name}.swift"));

    let mut compiler = Command::new("xcrun");
    compiler
        .args(["swiftc", "-parse-as-library", "-module-name", "Island", "-swift-version", "6"])
        .args(["-target", &format!("{architecture}-apple-macosx13.0"), "-emit-library", "-static", "-o"])
        .arg(Path::new(&output).join("libisland.a"))
        .args(sources);
    if variable("PROFILE") == "release" {
        compiler.arg("-O");
    }
    let status = compiler.status().expect("the Xcode command line tools are installed");
    assert!(status.success(), "the island in macos-overlay/ did not compile");

    println!("cargo:rustc-link-search=native={output}");
    println!("cargo:rustc-link-search=native=/usr/lib/swift");
    println!("cargo:rustc-link-lib=static=island");

    // The runtime check behind `if #available`, which clang and swiftc would add by themselves.
    println!("cargo:rustc-link-search=native={}/lib/darwin", clang_resources());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}

fn clang_resources() -> String {
    let output = Command::new("xcrun").args(["clang", "-print-resource-dir"]).output().expect("clang runs");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}
