//! Tests of the build script's helpers (rlibtorrent-sys/build_support.rs), on every platform.

#[path = "../build_support.rs"]
mod build_support;

use build_support::{
    cache_value, canonicalize, first_cache_value, link_dir_and_name, strip_verbatim,
};
use std::path::{Path, PathBuf};

#[test]
fn verbatim_drive_path_loses_its_prefix() {
    assert_eq!(
        strip_verbatim(PathBuf::from(r"\\?\C:\Users\me\.cargo\libtorrent")),
        PathBuf::from(r"C:\Users\me\.cargo\libtorrent")
    );
    assert_eq!(
        strip_verbatim(PathBuf::from(r"\\?\d:")),
        PathBuf::from("d:")
    );
}

#[test]
fn verbatim_unc_path_becomes_a_plain_unc_path() {
    assert_eq!(
        strip_verbatim(PathBuf::from(r"\\?\UNC\server\share\lt")),
        PathBuf::from(r"\\server\share\lt")
    );
}

#[test]
fn other_paths_are_left_alone() {
    for p in [
        "/home/me/libtorrent",
        r"C:\plain\path",
        r"\\server\share",
        r"\\?\Volume{1234}\lt",
        r"\\?\GLOBALROOT\Device\x",
        r"\\?\C",
        "",
    ] {
        assert_eq!(strip_verbatim(PathBuf::from(p)), PathBuf::from(p), "{p}");
    }
}

/// The regression itself: on Windows, `fs::canonicalize` alone returns `\\?\C:\...` and MSBuild fails with C1083.
#[test]
fn canonicalize_returns_a_path_cmake_and_msbuild_can_open() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("libtorrent");
    let canon = canonicalize(&dir).expect("bundled libtorrent exists");
    assert!(canon.is_absolute());
    assert!(canon.join("CMakeLists.txt").is_file(), "{canon:?}");
    assert!(
        !canon.to_string_lossy().starts_with(r"\\?\"),
        "verbatim path reaches CMake: {canon:?}"
    );
    if cfg!(windows) {
        let raw = std::fs::canonicalize(&dir).unwrap();
        assert!(raw.to_string_lossy().starts_with(r"\\?\"), "{raw:?}");
        assert_eq!(strip_verbatim(raw), canon);
    }
}

#[test]
fn missing_directory_is_an_error() {
    assert!(canonicalize(Path::new("definitely/not/here/libtorrent")).is_err());
}

#[test]
fn cache_lookup_falls_back_to_the_msvc_names() {
    let unix = "OPENSSL_SSL_LIBRARY:FILEPATH=/usr/lib/libssl.so\nOPENSSL_CRYPTO_LIBRARY:FILEPATH=/usr/lib/libcrypto.so\n";
    assert_eq!(
        cache_value(unix, "OPENSSL_SSL_LIBRARY").as_deref(),
        Some("/usr/lib/libssl.so")
    );
    assert_eq!(cache_value(unix, "SSL_EAY_RELEASE"), None);
    assert_eq!(
        first_cache_value(unix, &["OPENSSL_SSL_LIBRARY", "SSL_EAY_RELEASE"]).as_deref(),
        Some("/usr/lib/libssl.so")
    );

    let msvc = "SSL_EAY_DEBUG:FILEPATH=SSL_EAY_DEBUG-NOTFOUND\nSSL_EAY_RELEASE:FILEPATH=C:/vcpkg/installed/x64-windows-static-md/lib/libssl.lib\nLIB_EAY_RELEASE:FILEPATH=\n";
    assert_eq!(
        first_cache_value(msvc, &["OPENSSL_SSL_LIBRARY", "SSL_EAY_RELEASE"]).as_deref(),
        Some("C:/vcpkg/installed/x64-windows-static-md/lib/libssl.lib")
    );
    assert_eq!(first_cache_value(msvc, &["SSL_EAY_DEBUG"]), None);
    assert_eq!(
        first_cache_value(msvc, &["OPENSSL_CRYPTO_LIBRARY", "LIB_EAY_RELEASE"]),
        None
    );
}

#[test]
fn link_names_drop_lib_for_unix_linkers_only() {
    assert_eq!(
        link_dir_and_name("/usr/lib/x86_64-linux-gnu/libssl.so"),
        Some((PathBuf::from("/usr/lib/x86_64-linux-gnu"), "ssl".into()))
    );
    assert_eq!(
        link_dir_and_name("/opt/homebrew/opt/openssl@3/lib/libcrypto.dylib"),
        Some((
            PathBuf::from("/opt/homebrew/opt/openssl@3/lib"),
            "crypto".into()
        ))
    );
    assert_eq!(
        link_dir_and_name("C:/vcpkg/installed/x64-windows-static-md/lib/libssl.lib"),
        Some((
            PathBuf::from("C:/vcpkg/installed/x64-windows-static-md/lib"),
            "libssl".into()
        ))
    );
    assert_eq!(
        link_dir_and_name("C:/OpenSSL/lib/libcrypto.LIB").map(|(_, n)| n),
        Some("libcrypto".into())
    );
    assert_eq!(link_dir_and_name(""), None);
}
