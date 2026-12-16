use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/vt_shim.c");
    println!("cargo:rerun-if-changed=src/vt_shim.h");
    println!("cargo:rerun-if-env-changed=LIBGHOSTTY_VT_DEV");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");

    let dev = find_dev();
    let include = dev.join("include");
    let lib = dev.join("lib");

    println!("cargo:rustc-link-search=native={}", lib.display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");

    let mut build = cc::Build::new();
    build.file("src/vt_shim.c");
    build.include(src_dir());
    build.include(&include);
    build.define("GHOSTTY_STATIC", None);
    build.warnings(true);
    build.compile("headless_ghostty_shim");
}

fn src_dir() -> PathBuf {
    PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_else(|_| ".".to_string()))
        .join("src")
}

fn find_dev() -> PathBuf {
    if let Ok(value) = std::env::var("LIBGHOSTTY_VT_DEV") {
        let path = PathBuf::from(value);
        if path.join("include/ghostty/vt.h").exists() {
            return path;
        }
    }
    // Fallback for non-Nix builds with pkg-config available.
    for package in ["libghostty-vt-static", "libghostty-vt"] {
        if let Ok(output) = std::process::Command::new("pkg-config")
            .args(["--variable=prefix", package])
            .output()
            && output.status.success()
        {
            let prefix = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !prefix.is_empty() {
                let path = PathBuf::from(&prefix);
                let include_ok = path.join("include/ghostty/vt.h").exists();
                let lib_ok = path.join("lib/libghostty-vt.a").exists();
                if include_ok && lib_ok {
                    return path;
                }
            }
        }
    }
    panic!(
        "libghostty-vt development files not found. Set LIBGHOSTTY_VT_DEV to the \
         libghostty-vt dev output (for Nix: nix develop) or install libghostty-vt \
         with pkg-config files."
    );
}
