//! Builds the pinned libtorrent and the rlt C ABI shim with CMake and tells Cargo how to link them.
//!
//! No `cmake` or `cc` crate: this drives the `cmake` executable directly. See docs/BUILD.md for the
//! host requirements (C++17 compiler, CMake, Boost headers, OpenSSL) and the environment overrides.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(cmd: &mut Command) {
    let status = cmd.status().unwrap_or_else(|e| {
        panic!(
            "cannot run {:?}: {e} (is CMake installed?)",
            cmd.get_program()
        )
    });
    assert!(
        status.success(),
        "{:?} failed with {status}",
        cmd.get_program()
    );
}

/// Directories CMake should search for Boost and OpenSSL, from the environment and well-known prefixes.
fn prefix_path() -> String {
    let mut dirs: Vec<String> = Vec::new();
    for var in ["BOOST_ROOT", "OPENSSL_ROOT_DIR", "CMAKE_PREFIX_PATH"] {
        if let Ok(v) = env::var(var) {
            dirs.push(v);
        }
    }
    for base in ["/opt/homebrew", "/usr/local"] {
        if Path::new(base).join("include/boost").exists() {
            dirs.push(base.to_string());
        }
        let openssl = format!("{base}/opt/openssl@3");
        if Path::new(&openssl).exists() {
            dirs.push(openssl);
        }
    }
    dirs.join(";")
}

/// The OpenSSL to build against: `OPENSSL_ROOT_DIR`, else Homebrew's openssl@3 when present.
fn openssl_root() -> Option<String> {
    if let Ok(v) = env::var("OPENSSL_ROOT_DIR") {
        return Some(v);
    }
    ["/opt/homebrew/opt/openssl@3", "/usr/local/opt/openssl@3"]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .map(str::to_string)
}

/// The git revision of the libtorrent sources, "unknown" when git or the repository is unavailable.
fn libtorrent_revision(dir: &Path) -> String {
    if let Ok(rev) = fs::read_to_string(dir.join("REVISION")) {
        let rev = rev.trim();
        if rev.len() == 40 {
            return rev.to_string();
        }
    }
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| s.len() == 40)
        .unwrap_or_else(|| "unknown".to_string())
}

/// Reads `KEY:TYPE=value` out of CMakeCache.txt.
fn cache_value(cache: &str, key: &str) -> Option<String> {
    cache.lines().find_map(|l| {
        l.strip_prefix(&format!("{key}:"))?
            .split_once('=')
            .map(|(_, v)| v.to_string())
    })
}

fn link_dir_and_name(lib_path: &str) -> Option<(PathBuf, String)> {
    let p = Path::new(lib_path);
    let stem = p.file_stem()?.to_str()?;
    let name = stem.strip_prefix("lib").unwrap_or(stem);
    Some((p.parent()?.to_path_buf(), name.to_string()))
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let native = manifest.join("native");
    // RLT_LIBTORRENT_DIR wins; else the subset bundled in this crate (what crates.io ships; refreshed
    // from the vendor/libtorrent submodule by `make vendor-subset`).
    let lt_dir = env::var("RLT_LIBTORRENT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest.join("libtorrent"));
    let lt_dir = fs::canonicalize(&lt_dir).unwrap_or_else(|_| {
        panic!("libtorrent sources not found at {lt_dir:?}: set RLT_LIBTORRENT_DIR to a libtorrent 2.1 checkout")
    });
    println!("cargo:rerun-if-changed=libtorrent/REVISION");
    if env::var("CARGO_FEATURE_WEBTORRENT").is_ok()
        && !lt_dir.join("deps/libdatachannel/CMakeLists.txt").exists()
    {
        panic!("the webtorrent feature needs libdatachannel under {lt_dir:?}/deps: point RLT_LIBTORRENT_DIR at a libtorrent checkout with `git submodule update --init deps/libdatachannel` (the crates.io package does not bundle it)");
    }

    for f in [
        "rlt.h",
        "rlt.cpp",
        "rlt_alert_names.inc",
        "rlt_alert_fields.inc",
        "CMakeLists.txt",
    ] {
        println!("cargo:rerun-if-changed=native/{f}");
    }
    for v in [
        "RLT_LIBTORRENT_DIR",
        "RLT_PREBUILT_DIR",
        "BOOST_ROOT",
        "OPENSSL_ROOT_DIR",
        "CMAKE_PREFIX_PATH",
    ] {
        println!("cargo:rerun-if-env-changed={v}");
    }

    let build = match env::var("RLT_PREBUILT_DIR") {
        Ok(dir) => PathBuf::from(dir),
        Err(_) => {
            let build = out.join("cmake-build");
            let mut conf = Command::new("cmake");
            conf.arg("-S")
                .arg(&native)
                .arg("-B")
                .arg(&build)
                .arg("-DCMAKE_BUILD_TYPE=Release")
                .arg(format!("-DRLT_LIBTORRENT_DIR={}", lt_dir.display()))
                .arg(format!(
                    "-DRLT_WEBTORRENT={}",
                    if env::var("CARGO_FEATURE_WEBTORRENT").is_ok() {
                        "ON"
                    } else {
                        "OFF"
                    }
                ))
                .arg("-DCMAKE_POLICY_VERSION_MINIMUM=3.5");
            if let Some(root) = openssl_root() {
                conf.arg(format!("-DOPENSSL_ROOT_DIR={root}"));
            }
            conf.arg(format!(
                "-DRLT_LT_REVISION={}",
                libtorrent_revision(&lt_dir)
            ));
            let prefixes = prefix_path();
            if !prefixes.is_empty() {
                conf.arg(format!("-DCMAKE_PREFIX_PATH={prefixes}"));
            }
            if target_os == "macos" {
                conf.arg("-DCMAKE_OSX_DEPLOYMENT_TARGET=11.0");
            }
            run(&mut conf);
            let jobs = env::var("NUM_JOBS").unwrap_or_else(|_| "4".into());
            run(Command::new("cmake")
                .arg("--build")
                .arg(&build)
                .arg("--target")
                .arg("rlt")
                .arg("-j")
                .arg(jobs));
            build
        }
    };

    let cache = fs::read_to_string(build.join("CMakeCache.txt")).unwrap_or_default();
    println!("cargo:rustc-link-search=native={}", build.display());
    println!(
        "cargo:rustc-link-search=native={}",
        build.join("libtorrent").display()
    );
    println!(
        "cargo:rustc-link-search=native={}",
        build.join("libtorrent/deps/try_signal").display()
    );
    println!("cargo:rustc-link-lib=static=rlt");
    println!("cargo:rustc-link-lib=static=torrent-rasterbar");
    if build
        .join("libtorrent/deps/try_signal/libtry_signal.a")
        .exists()
    {
        println!("cargo:rustc-link-lib=static=try_signal");
    }

    for key in ["OPENSSL_SSL_LIBRARY", "OPENSSL_CRYPTO_LIBRARY"] {
        if let Some((dir, name)) = cache_value(&cache, key)
            .as_deref()
            .and_then(link_dir_and_name)
        {
            println!("cargo:rustc-link-search=native={}", dir.display());
            println!("cargo:rustc-link-lib={name}");
        }
    }
    match target_os.as_str() {
        "macos" => {
            println!("cargo:rustc-link-lib=c++");
            println!("cargo:rustc-link-lib=framework=SystemConfiguration");
            println!("cargo:rustc-link-lib=framework=CoreFoundation");
        }
        "windows" => {
            for l in ["ws2_32", "iphlpapi", "crypt32", "bcrypt", "mswsock"] {
                println!("cargo:rustc-link-lib={l}");
            }
        }
        _ => {
            println!("cargo:rustc-link-lib=stdc++");
            println!("cargo:rustc-link-lib=pthread");
        }
    }
}
