use std::env;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .expect("cyclonedds-sys must live under the workspace root");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    let prebuilt = manifest_dir.join("src/prebuilt_bindings.rs");

    // Find or build the CycloneDDS C library. It is always built from the
    // source tree the crate resolves, next to the headers the ABI probe reads:
    // a system library is not an option. On a native build the probe would
    // refuse it right after (no versioned headers to measure), and in a cross
    // build it would be the host's library.
    let cyclonedds_src = try_resolve_cyclonedds_source(workspace_root).unwrap_or_else(|err| {
        panic!(
            "{err}. The crate builds CycloneDDS itself, from the source it ships \
             with; clearing a CYCLONEDDS_SRC that points nowhere restores that."
        )
    });
    report_cyclonedds_source(&cyclonedds_src, workspace_root);
    let cyclonedds_build = resolve_cyclonedds_build_dir(&cyclonedds_src, &out_dir);

    let (lib_dir, link_kind) = match find_ddsc_library(&cyclonedds_build) {
        Some(found) => {
            println!(
                "cargo:warning=Using pre-built CycloneDDS from {}",
                found.0.display()
            );
            found
        }
        None if env::var_os("CYCLONEDDS_BUILD").is_some() => panic!(
            "CYCLONEDDS_BUILD points at {} but it holds no CycloneDDS library; build it \
             first (cmake -S {} -B {} --target ddsc)",
            cyclonedds_build.display(),
            cyclonedds_src.display(),
            cyclonedds_build.display()
        ),
        None => {
            if which_cmake().is_none() {
                let native = env::var("HOST").expect("HOST") == env::var("TARGET").expect("TARGET");
                panic!(
                    "cmake not found. It is needed to build the bundled CycloneDDS{}; install \
                     it, or point CYCLONEDDS_BUILD at a build of {} that already exists",
                    if native {
                        " and to run the ABI probe"
                    } else {
                        ""
                    },
                    cyclonedds_src.display()
                );
            }
            ensure_cyclonedds_build_ready(&cyclonedds_src, &cyclonedds_build);
            find_ddsc_library(&cyclonedds_build).unwrap_or_else(|| {
                panic!(
                    "CycloneDDS build finished but no ddsc library was found under {}",
                    cyclonedds_build.display()
                )
            })
        }
    };
    emit_link_info(&lib_dir, link_kind);
    // With `security` the static `ddsc` carries OpenSSL's calls, on every
    // platform (CMake links `ddsc` PUBLIC onto `security_openssl`). MSVC does
    // not find the libraries under the names that work elsewhere.
    #[cfg(target_os = "windows")]
    if link_kind == "static" && env::var_os("CARGO_FEATURE_SECURITY").is_some() {
        emit_openssl_link_info(&cyclonedds_build);
    }

    println!("cargo:rerun-if-env-changed=CYCLONEDDS_SRC");
    println!("cargo:rerun-if-env-changed=CYCLONEDDS_BUILD");
    println!("cargo:rerun-if-env-changed=CYCLONEDDS_STATIC");
    println!("cargo:rerun-if-changed=wrapper.h");
    println!("cargo:rerun-if-changed=src/prebuilt_bindings.rs");
    println!("cargo:rerun-if-changed=build.rs");

    // Use prebuilt bindings (generated on macOS/Linux where bindgen works correctly
    // with the CycloneDDS headers). We skip bindgen entirely because clang on
    // Windows/MSVC fails to resolve many types that are correctly resolved on
    // other platforms.
    let bindings_path = out_dir.join("bindings.rs");

    if prebuilt.exists() {
        // FFI-ABI-008: os asserts de layout EMBUTIDOS no prebuilt foram gerados
        // para os tipos de libc do macOS/Linux (ex.: __darwin_pthread_*) e não
        // compilam em outros targets — por isso o strip abaixo permanece. A
        // verificação de ABI que importa (tipos da API pública do CycloneDDS
        // que o crate toca por valor) é feita pelo ABI probe em
        // `run_abi_probe`, executado por target, que FALHA o build em mismatch.
        let content = std::fs::read_to_string(&prebuilt).expect("couldn't read prebuilt bindings");
        let stripped = strip_static_assertions_from_str(&content);
        std::fs::write(&bindings_path, stripped).expect("couldn't write bindings");
    } else {
        panic!(
            "No prebuilt bindings found at {}. Run bindgen on macOS/Linux first.",
            prebuilt.display()
        );
    }

    // FFI-ABI-008: verifica size/align/offset dos tipos DDS críticos contra o
    // header/biblioteca nativos DESTE target. Falha o build em mismatch.
    run_abi_probe(&cyclonedds_src, &cyclonedds_build, &out_dir);
}

fn emit_link_info(lib_dir: &Path, link_kind: &'static str) {
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib={link_kind}=ddsc");
    if link_kind == "dylib" {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
    }
    // Libs de sistema exigidas pelo CycloneDDS ao linkar ESTATICO (o .so ja as traz).
    if link_kind == "static" {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let security = env::var_os("CARGO_FEATURE_SECURITY").is_some();
        #[cfg(target_os = "linux")]
        {
            println!("cargo:rustc-link-lib=pthread");
            println!("cargo:rustc-link-lib=dl");
            println!("cargo:rustc-link-lib=rt");
            println!("cargo:rustc-link-lib=m");
            if security {
                println!("cargo:rustc-link-lib=ssl");
                println!("cargo:rustc-link-lib=crypto");
            }
        }
        #[cfg(target_os = "macos")]
        {
            println!("cargo:rustc-link-lib=pthread");
            if security {
                println!("cargo:rustc-link-lib=ssl");
                println!("cargo:rustc-link-lib=crypto");
            }
        }
    }
    // Windows system libraries required by CycloneDDS
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rustc-link-lib=bcrypt");
        println!("cargo:rustc-link-lib=iphlpapi");
        println!("cargo:rustc-link-lib=ws2_32");
    }
}

/// Link directives for the OpenSSL libraries the static `ddsc` was built
/// against. MSVC would not find them as `ssl` and `crypto`: the import or
/// static libraries are `libssl.lib` and `libcrypto.lib`, and where they live
/// depends on how OpenSSL was installed. CMake recorded the two it linked.
#[cfg(target_os = "windows")]
fn emit_openssl_link_info(cyclonedds_build: &Path) {
    for directive in openssl_link_directives(cyclonedds_build) {
        println!("{directive}");
    }
}

/// The `cargo:` link directives for OpenSSL, SSL first, then what OpenSSL
/// itself takes from the system on Windows. Compiled where it is emitted, and
/// under test, where `tests/build_script.rs` checks the directives on any
/// platform.
#[cfg(any(target_os = "windows", test))]
fn openssl_link_directives(cyclonedds_build: &Path) -> Vec<String> {
    let libraries = openssl_libraries(cyclonedds_build);
    let mut directives = Vec::new();
    if libraries.is_empty() {
        println!(
            "cargo:warning=security is on but {} does not name the OpenSSL libraries; \
             linking `ssl` and `crypto` by name",
            cyclonedds_build.join("CMakeCache.txt").display()
        );
        directives.push("cargo:rustc-link-lib=ssl".to_string());
        directives.push("cargo:rustc-link-lib=crypto".to_string());
    }
    for lib in &libraries {
        let (Some(dir), Some(name)) = (lib.parent(), lib.file_stem().and_then(OsStr::to_str))
        else {
            continue;
        };
        directives.push(format!("cargo:rustc-link-search=native={}", dir.display()));
        // The name as the file carries it, `libssl` for `libssl.lib`: MSVC looks
        // for `NAME.lib`, so `ssl` would have it look for a file there is not.
        directives.push(format!("cargo:rustc-link-lib=static={name}"));
    }
    directives.push("cargo:rustc-link-lib=crypt32".to_string());
    directives.push("cargo:rustc-link-lib=advapi32".to_string());
    directives
}

/// The OpenSSL libraries named in a CMake cache (`FindOpenSSL` leaves
/// `OPENSSL_SSL_LIBRARY` and `OPENSSL_CRYPTO_LIBRARY` behind), SSL first.
#[cfg(any(target_os = "windows", test))]
fn openssl_libraries(cyclonedds_build: &Path) -> Vec<PathBuf> {
    let Ok(cache) = std::fs::read_to_string(cyclonedds_build.join("CMakeCache.txt")) else {
        return Vec::new();
    };
    ["OPENSSL_SSL_LIBRARY", "OPENSSL_CRYPTO_LIBRARY"]
        .into_iter()
        .filter_map(|key| {
            let line = cache
                .lines()
                .find(|l| l.starts_with(key) && l[key.len()..].starts_with(':'))?;
            Some(PathBuf::from(line.split_once('=')?.1.trim()))
        })
        .filter(|lib| !lib.as_os_str().is_empty())
        .collect()
}

/// How CycloneDDS is linked: shared by default, static on Windows (it avoids
/// MSVC's symbol-export issues), when the `static` Cargo feature is enabled,
/// or wherever `CYCLONEDDS_STATIC` asks for it (the versioned `.so` symlinks
/// need a file system that has symlinks, CIFS and SMB among those that do not).
fn build_shared() -> bool {
    !(cfg!(target_os = "windows")
        || env::var_os("CYCLONEDDS_STATIC").is_some()
        || env::var_os("CARGO_FEATURE_STATIC").is_some())
}

const SECURITY_PLUGINS: [&str; 3] = [
    "dds_security_auth",
    "dds_security_crypto",
    "dds_security_ac",
];

/// What this script decides about a CycloneDDS build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Settings {
    security: bool,
    shared: bool,
}

impl Settings {
    fn current() -> Self {
        Self {
            security: env::var_os("CARGO_FEATURE_SECURITY").is_some(),
            shared: build_shared(),
        }
    }

    /// Left in the build directory once the build is done, to be recognised next time.
    fn stamp(self) -> String {
        format!("security={}\nshared={}\n", self.security, self.shared)
    }

    /// Is the CycloneDDS build in `build_dir` this one: is the library there,
    /// was it configured with these settings, and are its plugins?
    ///
    /// The security plugins are separate files only when the libraries are
    /// shared; a static build folds them into `ddsc` as object libraries
    /// (`add_library(dds_security_auth OBJECT ...)` under
    /// `if(NOT BUILD_SHARED_LIBS)`), so a static build has no plugin file to
    /// look for. Looking for one there made every build with `security` rebuild.
    fn satisfied_by(self, build_dir: &Path) -> bool {
        let stamp_matches = std::fs::read_to_string(build_dir.join(".cargo_features_stamp"))
            .is_ok_and(|text| text == self.stamp());
        stamp_matches && find_ddsc_library(build_dir).is_some() && self.plugins_are_there(build_dir)
    }

    fn plugins_are_there(self, build_dir: &Path) -> bool {
        !self.security
            || !self.shared
            || SECURITY_PLUGINS
                .iter()
                .all(|name| find_security_library(build_dir, name).is_some())
    }
}

/// One of the four names a shared security plugin takes: `libNAME.so`,
/// `NAME.so`, `libNAME.dylib`, `NAME.dll`.
fn is_security_plugin(file_name: &str, name: &str) -> bool {
    [
        format!("lib{name}.so"),
        format!("{name}.so"),
        format!("lib{name}.dylib"),
        format!("{name}.dll"),
    ]
    .iter()
    .any(|candidate| candidate == file_name)
}

fn which_cmake() -> Option<PathBuf> {
    // Try `which cmake` first (Unix), fall back to `where cmake` (Windows)
    let output = Command::new("which")
        .arg("cmake")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .or_else(|| {
            Command::new("where")
                .arg("cmake")
                .output()
                .ok()
                .filter(|o| o.status.success())
        })?;
    let path = String::from_utf8_lossy(&output.stdout);
    Some(PathBuf::from(path.lines().next().unwrap_or("").trim()))
}

/// Remove bindgen's layout assertions from the prebuilt bindings.
///
/// bindgen writes each one as a `const _: () = { ... };` block made of lines
/// like
///
/// ```text
///     ["Size of dds_entity_t"][::std::mem::size_of::<dds_entity_t>() - 8usize];
///     ["Offset of field: dds_sample_info_t::sample_state"]
///         [::std::mem::offset_of!(dds_sample_info_t, sample_state) - 0usize];
/// ```
///
/// measured on the platform the bindings were generated on, so they do not
/// compile everywhere. They are dropped here, and `run_abi_probe` checks, per
/// target, the types the crate touches by value.
///
/// A block is dropped only when every line in it is one of those assertion
/// shapes. The stripper used to count braces from the line that opened a
/// `const _: () = {` to the line that closed them, which would have taken
/// every declaration after a block it lost count in. Now anything else inside
/// such a block, or any `const _` that is not one, fails the build naming the
/// line. A bindgen that changes the shape has to be taught here, not
/// discovered by what goes missing from the bindings.
fn strip_static_assertions_from_str(content: &str) -> String {
    let mut result = String::with_capacity(content.len());
    // Line the block opened on, and the block's text since.
    let mut block: Option<(usize, String)> = None;

    for (index, line) in content.lines().enumerate() {
        match &mut block {
            None if line.trim_start().starts_with("const _:") => {
                assert!(
                    line.trim() == "const _: () = {",
                    "line {}: `const _` item is not a bindgen layout assertion: {line}",
                    index + 1
                );
                block = Some((index + 1, String::new()));
            }
            None => {
                result.push_str(line);
                result.push('\n');
            }
            Some((opened_at, text)) => {
                if line.trim() == "};" {
                    assert!(
                        is_layout_assertion(text),
                        "line {}: `const _: () = {{` block is not made of layout assertions \
                         alone; refusing to drop it. Is it new code the bindings need?\n{text}",
                        opened_at
                    );
                    block = None;
                } else {
                    text.push_str(line);
                    text.push(' ');
                }
            }
        }
    }
    assert!(
        block.is_none(),
        "layout assertion block opened on line {} never closes with `}};`",
        block.map(|(opened_at, _)| opened_at).unwrap_or(0)
    );
    result
}

/// Is `block` nothing but `["label"][check];` pairs, the shape bindgen 0.71
/// writes? A label indexes the check: the index is `0` when the layout is
/// what was measured and out of range when it is not, so a mismatch fails to
/// compile. Checks are a size, an alignment or a field offset, each minus
/// the number that was measured.
fn is_layout_assertion(block: &str) -> bool {
    let mut rest = block.trim();
    while !rest.is_empty() {
        let Some(after_label) = rest.strip_prefix("[\"") else {
            return false;
        };
        let Some(label_end) = after_label.find("\"]") else {
            return false;
        };
        let Some(after_bracket) = after_label[label_end + 2..].trim_start().strip_prefix('[')
        else {
            return false;
        };
        let Some(check_end) = after_bracket.find("];") else {
            return false;
        };
        if !is_layout_check(after_bracket[..check_end].trim()) {
            return false;
        }
        rest = after_bracket[check_end + 2..].trim_start();
    }
    true
}

/// `::std::mem::size_of::<T>() - Nusize`, `::std::mem::align_of::<T>() - Nusize`
/// or `::std::mem::offset_of!(T, field) - Nusize`.
fn is_layout_check(check: &str) -> bool {
    let Some((expression, measured)) = check.rsplit_once(" - ") else {
        return false;
    };
    if measured
        .strip_suffix("usize")
        .is_none_or(|digits| digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let Some(expression) = expression.trim().strip_prefix("::std::mem::") else {
        return false;
    };
    match expression.split_once("::<") {
        Some((name, rest)) => matches!(name, "size_of" | "align_of") && rest.ends_with(">()"),
        None => {
            expression.starts_with("offset_of!(")
                && expression.ends_with(')')
                && expression.contains(", ")
        }
    }
}

/// `project(CycloneDDS VERSION x.y.z ...)` out of a source tree's CMakeLists.
fn cyclonedds_version(source_dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(source_dir.join("CMakeLists.txt")).ok()?;
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("project(CycloneDDS"))?;
    let rest = line.split("VERSION").nth(1)?;
    Some(rest.split_whitespace().next()?.to_string())
}

/// Say which CycloneDDS is being compiled, and complain if the vendored
/// submodule is a different release from it.
///
/// `cyclonedds-src` wins over `vendor/cyclonedds` (see the resolution order
/// below) because it is the copy that ships to crates.io and is present in every
/// clone, submodule or not. That is the right precedence, but it means the tree
/// a developer reads when they "go to the C source" is not necessarily the tree
/// that gets linked — and the two were 11.0.0 and 11.0.1, differing in ways that
/// are visible in the API (`dds_stream_normalize` returns `bool` in one and an
/// enum in the other).
///
/// Rather than pin them together here — aligning them means either republishing
/// `cyclonedds-src` or moving the submodule backwards, both of which are the
/// maintainer's call — the mismatch is reported on every build so it cannot be
/// discovered the hard way a second time.
fn report_cyclonedds_source(source_dir: &Path, workspace_root: &Path) {
    let used = cyclonedds_version(source_dir);
    println!(
        "cargo:warning=CycloneDDS source: {} (version {})",
        source_dir.display(),
        used.as_deref().unwrap_or("unknown")
    );

    let vendor = workspace_root.join("vendor/cyclonedds");
    if vendor.exists() && vendor != source_dir {
        if let (Some(used), Some(vendored)) = (used, cyclonedds_version(&vendor)) {
            if used != vendored {
                println!(
                    "cargo:warning=vendor/cyclonedds is {vendored} but the build uses {used} from cyclonedds-src; line numbers read out of vendor/ may not describe the linked library (see F3 in docs/soundness-backlog.md)"
                );
            }
        }
    }
}

fn try_resolve_cyclonedds_source(workspace_root: &Path) -> Result<PathBuf, String> {
    // 1. Environment override (highest priority)
    if let Some(source) = env::var_os("CYCLONEDDS_SRC") {
        let source = PathBuf::from(source);
        if !source.exists() {
            return Err(format!(
                "CYCLONEDDS_SRC does not exist: {}",
                source.display()
            ));
        }
        return Ok(source);
    }

    // 2. cyclonedds-src crate (bundled source — works when published on crates.io)
    let bundled = cyclonedds_src::source_dir();
    if bundled.exists() {
        return Ok(bundled);
    }

    // 3. Workspace vendor directory (local development)
    let vendor = workspace_root.join("vendor/cyclonedds");
    if vendor.exists() {
        Ok(vendor)
    } else {
        Err(
            "CycloneDDS source not found. Set CYCLONEDDS_SRC or ensure vendor/cyclonedds exists."
                .to_string(),
        )
    }
}

fn resolve_cyclonedds_build_dir(source_dir: &Path, out_dir: &Path) -> PathBuf {
    env::var_os("CYCLONEDDS_BUILD")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            out_dir.join("cyclonedds-build").join(
                source_dir
                    .file_name()
                    .unwrap_or_else(|| OsStr::new("cyclonedds")),
            )
        })
}

fn ensure_cyclonedds_build_ready(source_dir: &Path, build_dir: &Path) {
    let settings = Settings::current();
    let stamp = build_dir.join(".cargo_features_stamp");

    // Rebuild unless the library is there and was configured with these
    // settings. The settings are part of that because `security` changes
    // `ddsc` itself (CMake links OpenSSL into it): turning it off has to
    // rebuild as much as turning it on. An older stamp, from before the
    // settings were recorded, mismatches once and costs one no-op build.
    if settings.satisfied_by(build_dir) {
        return;
    }
    if settings.security {
        println!("cargo:warning=DDS Security enabled — ensure OpenSSL is installed");
    }

    std::fs::create_dir_all(build_dir)
        .unwrap_or_else(|err| panic!("failed to create {}: {err}", build_dir.display()));

    // Necessario para linkar a .a estatica em executaveis PIE do Rust.
    let mut cmake = Command::new("cmake");
    cmake
        .arg("-S")
        .arg(source_dir)
        .arg("-B")
        .arg(build_dir)
        .arg(format!(
            "-DBUILD_SHARED_LIBS={}",
            if settings.shared { "ON" } else { "OFF" }
        ))
        .arg("-DCMAKE_POSITION_INDEPENDENT_CODE=ON")
        .arg("-DBUILD_TESTING=OFF")
        .arg("-DBUILD_IDLC=OFF")
        .arg("-DBUILD_DDSPERF=OFF")
        .arg("-DBUILD_EXAMPLES=OFF")
        .arg("-DENABLE_LTO=OFF")
        .arg(format!(
            "-DENABLE_SECURITY={}",
            if settings.security { "ON" } else { "OFF" }
        ))
        .arg(format!(
            "-DENABLE_SSL={}",
            if settings.security { "ON" } else { "OFF" }
        ));

    run(&mut cmake, "configure bundled CycloneDDS");
    run(
        Command::new("cmake")
            .arg("--build")
            .arg(build_dir)
            .arg("--target")
            .arg("ddsc")
            .arg("--config")
            .arg("Release"),
        "build bundled CycloneDDS",
    );

    if settings.security {
        // With shared libraries CycloneDDS loads the security plugins at run
        // time and they have to exist as files. With static ones they are
        // object libraries: building the targets adds them to `ddsc`.
        for target in SECURITY_PLUGINS {
            run(
                Command::new("cmake")
                    .arg("--build")
                    .arg(build_dir)
                    .arg("--target")
                    .arg(target)
                    .arg("--config")
                    .arg("Release"),
                &format!("build CycloneDDS security plugin {target}"),
            );
        }
    }

    assert!(
        find_ddsc_library(build_dir).is_some(),
        "CycloneDDS build finished but no ddsc library was found under {}",
        build_dir.display()
    );

    // Write feature stamp so we can detect feature changes on subsequent builds.
    std::fs::write(&stamp, settings.stamp())
        .unwrap_or_else(|err| panic!("failed to write feature stamp: {err}"));
}

fn find_ddsc_library(build_dir: &Path) -> Option<(PathBuf, &'static str)> {
    let mut stack = vec![build_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let name = path.file_name()?;
            match name.to_str()? {
                "libddsc.dylib" | "libddsc.so" | "ddsc.dll" => {
                    return Some((path.parent()?.to_path_buf(), "dylib"));
                }
                "ddsc.lib" => {
                    // On Windows, ddsc.lib may be an import library (paired with ddsc.dll)
                    // or a static library. If no corresponding dll exists in the same
                    // directory, treat it as static.
                    let dll = path.with_file_name("ddsc.dll");
                    let kind = if dll.exists() { "dylib" } else { "static" };
                    return Some((path.parent()?.to_path_buf(), kind));
                }
                "libddsc.a" => {
                    return Some((path.parent()?.to_path_buf(), "static"));
                }
                _ => {}
            }
        }
    }
    None
}

fn find_security_library(build_dir: &Path, name: &str) -> Option<PathBuf> {
    let mut stack = vec![build_dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if is_security_plugin(path.file_name()?.to_str()?, name) {
                return Some(path);
            }
        }
    }
    None
}

fn run(command: &mut Command, description: &str) {
    let status = command
        .status()
        .unwrap_or_else(|err| panic!("failed to {description}: {err}"));
    assert!(status.success(), "failed to {description}: {status}");
}

// ── FFI-ABI-008: ABI probe por target ────────────────────────────────────────
//
// Os bindings pré-gerados (macOS/Linux) têm seus asserts de layout de libc
// removidos no build (tipos inexistentes no MSVC). Em troca, este probe
// compila e executa um programa C mínimo contra os MESMOS headers usados no
// link, emitindo os sizeof/offsetof reais do target para um arquivo Rust
// incluído pelo crate — os asserts em `lib.rs` comparam com os tipos dos
// bindings e FALHAM o build em mismatch (corrupção silenciosa vira erro de
// compilação). Em cross-compile (HOST != TARGET) o probe não pode rodar:
// exige-se um snapshot pré-computado em `abi/<target-triple>.rs`.

/// Fonte C do probe. Emite `pub const` Rust com os layouts medidos.
const ABI_PROBE_C: &str = r#"
#include <dds/dds.h>
#include <dds/ddsi/ddsi_serdata.h>
#include <stddef.h>
#include <stdio.h>
int main(void) {
    printf("pub const PROBE_DDS_SAMPLE_INFO_SIZE: usize = %zu;\n", sizeof(dds_sample_info_t));
    printf("pub const PROBE_OFF_SAMPLE_STATE: usize = %zu;\n", offsetof(dds_sample_info_t, sample_state));
    printf("pub const PROBE_OFF_VIEW_STATE: usize = %zu;\n", offsetof(dds_sample_info_t, view_state));
    printf("pub const PROBE_OFF_INSTANCE_STATE: usize = %zu;\n", offsetof(dds_sample_info_t, instance_state));
    printf("pub const PROBE_OFF_VALID_DATA: usize = %zu;\n", offsetof(dds_sample_info_t, valid_data));
    printf("pub const PROBE_OFF_SOURCE_TIMESTAMP: usize = %zu;\n", offsetof(dds_sample_info_t, source_timestamp));
    printf("pub const PROBE_OFF_INSTANCE_HANDLE: usize = %zu;\n", offsetof(dds_sample_info_t, instance_handle));
    printf("pub const PROBE_DDS_TIME_T_SIZE: usize = %zu;\n", sizeof(dds_time_t));
    printf("pub const PROBE_DDS_DURATION_T_SIZE: usize = %zu;\n", sizeof(dds_duration_t));
    printf("pub const PROBE_DDS_ENTITY_T_SIZE: usize = %zu;\n", sizeof(dds_entity_t));
    printf("pub const PROBE_DDS_RETURN_T_SIZE: usize = %zu;\n", sizeof(dds_return_t));
    printf("pub const PROBE_DDS_INSTANCE_HANDLE_T_SIZE: usize = %zu;\n", sizeof(dds_instance_handle_t));
    printf("pub const PROBE_DDS_ATTACH_T_SIZE: usize = %zu;\n", sizeof(dds_attach_t));
    printf("pub const PROBE_DDS_GUID_T_SIZE: usize = %zu;\n", sizeof(dds_guid_t));

    /* `struct ddsi_serdata` and its vtable are hand-declared in src/lib.rs
       (SerdataHeader / SerdataOps) because they live in an internal ddsi header
       bindgen is not pointed at. They are exactly what the 2.0.4 vtable fix
       depended on: the version before it hand-computed byte offsets into the
       vtable, read one as a `u8`, transmuted that 0..=255 value into a function
       pointer and called it. Measuring them makes an upstream layout change a
       build failure instead of a jump into an unmapped page. */
    printf("pub const PROBE_SERDATA_OFF_OPS: usize = %zu;\n", offsetof(struct ddsi_serdata, ops));
    printf("pub const PROBE_SERDATA_OFF_HASH: usize = %zu;\n", offsetof(struct ddsi_serdata, hash));
    printf("pub const PROBE_SERDATA_OFF_REFC: usize = %zu;\n", offsetof(struct ddsi_serdata, refc));
    printf("pub const PROBE_SERDATA_OPS_OFF_GET_SIZE: usize = %zu;\n", offsetof(struct ddsi_serdata_ops, get_size));
    printf("pub const PROBE_SERDATA_OPS_OFF_TO_SER: usize = %zu;\n", offsetof(struct ddsi_serdata_ops, to_ser));
    printf("pub const PROBE_SERDATA_OPS_OFF_FREE: usize = %zu;\n", offsetof(struct ddsi_serdata_ops, free));

    /* Status structs read by value in cyclonedds/src/entity.rs::status(): each is
       zero-initialised on the Rust side and filled in by dds_get_*_status, so a
       size mismatch is a silent stack overwrite. */
    printf("pub const PROBE_INCONSISTENT_TOPIC_SIZE: usize = %zu;\n", sizeof(dds_inconsistent_topic_status_t));
    printf("pub const PROBE_LIVELINESS_LOST_SIZE: usize = %zu;\n", sizeof(dds_liveliness_lost_status_t));
    printf("pub const PROBE_LIVELINESS_CHANGED_SIZE: usize = %zu;\n", sizeof(dds_liveliness_changed_status_t));
    printf("pub const PROBE_OFFERED_DEADLINE_MISSED_SIZE: usize = %zu;\n", sizeof(dds_offered_deadline_missed_status_t));
    printf("pub const PROBE_OFFERED_INCOMPATIBLE_QOS_SIZE: usize = %zu;\n", sizeof(dds_offered_incompatible_qos_status_t));
    printf("pub const PROBE_REQUESTED_DEADLINE_MISSED_SIZE: usize = %zu;\n", sizeof(dds_requested_deadline_missed_status_t));
    printf("pub const PROBE_REQUESTED_INCOMPATIBLE_QOS_SIZE: usize = %zu;\n", sizeof(dds_requested_incompatible_qos_status_t));
    printf("pub const PROBE_SAMPLE_LOST_SIZE: usize = %zu;\n", sizeof(dds_sample_lost_status_t));
    printf("pub const PROBE_SAMPLE_REJECTED_SIZE: usize = %zu;\n", sizeof(dds_sample_rejected_status_t));
    printf("pub const PROBE_PUBLICATION_MATCHED_SIZE: usize = %zu;\n", sizeof(dds_publication_matched_status_t));
    printf("pub const PROBE_SUBSCRIPTION_MATCHED_SIZE: usize = %zu;\n", sizeof(dds_subscription_matched_status_t));

    /* Built-in topic samples. cyclonedds/src/builtin.rs mirrors these three by
       hand and reads the samples CycloneDDS hands out through the mirrors. */
    printf("pub const PROBE_BUILTINTOPIC_PARTICIPANT_SIZE: usize = %zu;\n", sizeof(dds_builtintopic_participant_t));
    printf("pub const PROBE_OFF_BUILTIN_PARTICIPANT_KEY: usize = %zu;\n", offsetof(dds_builtintopic_participant_t, key));
    printf("pub const PROBE_OFF_BUILTIN_PARTICIPANT_QOS: usize = %zu;\n", offsetof(dds_builtintopic_participant_t, qos));
    printf("pub const PROBE_BUILTINTOPIC_TOPIC_SIZE: usize = %zu;\n", sizeof(dds_builtintopic_topic_t));
    printf("pub const PROBE_OFF_BUILTIN_TOPIC_KEY: usize = %zu;\n", offsetof(dds_builtintopic_topic_t, key));
    printf("pub const PROBE_OFF_BUILTIN_TOPIC_TOPIC_NAME: usize = %zu;\n", offsetof(dds_builtintopic_topic_t, topic_name));
    printf("pub const PROBE_OFF_BUILTIN_TOPIC_TYPE_NAME: usize = %zu;\n", offsetof(dds_builtintopic_topic_t, type_name));
    printf("pub const PROBE_OFF_BUILTIN_TOPIC_QOS: usize = %zu;\n", offsetof(dds_builtintopic_topic_t, qos));
    printf("pub const PROBE_BUILTINTOPIC_ENDPOINT_SIZE: usize = %zu;\n", sizeof(dds_builtintopic_endpoint_t));
    printf("pub const PROBE_OFF_BUILTIN_ENDPOINT_KEY: usize = %zu;\n", offsetof(dds_builtintopic_endpoint_t, key));
    printf("pub const PROBE_OFF_BUILTIN_ENDPOINT_PARTICIPANT_KEY: usize = %zu;\n", offsetof(dds_builtintopic_endpoint_t, participant_key));
    printf("pub const PROBE_OFF_BUILTIN_ENDPOINT_PARTICIPANT_INSTANCE_HANDLE: usize = %zu;\n", offsetof(dds_builtintopic_endpoint_t, participant_instance_handle));
    printf("pub const PROBE_OFF_BUILTIN_ENDPOINT_TOPIC_NAME: usize = %zu;\n", offsetof(dds_builtintopic_endpoint_t, topic_name));
    printf("pub const PROBE_OFF_BUILTIN_ENDPOINT_TYPE_NAME: usize = %zu;\n", offsetof(dds_builtintopic_endpoint_t, type_name));
    printf("pub const PROBE_OFF_BUILTIN_ENDPOINT_QOS: usize = %zu;\n", offsetof(dds_builtintopic_endpoint_t, qos));

    return 0;
}
"#;

fn run_abi_probe(cyclonedds_src: &Path, cyclonedds_build: &Path, out_dir: &Path) {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let probe_out = out_dir.join("abi_probe.rs");
    let host = env::var("HOST").expect("HOST");
    let target = env::var("TARGET").expect("TARGET");

    // Cross-compile: probe não executa — exige snapshot verificado do target.
    if host != target {
        let snapshot = manifest_dir.join("abi").join(format!("{target}.rs"));
        assert!(
            snapshot.exists(),
            "FFI-ABI-008: cross-compile para {target} sem snapshot ABI em {}. \
             Gere com `cargo build` num host nativo desse target e copie o \
             abi_probe.rs resultante para abi/{target}.rs",
            snapshot.display()
        );
        std::fs::copy(&snapshot, &probe_out).expect("copy ABI snapshot");
        return;
    }

    // Cache: re-roda só se o probe.c mudou ou a saída não existe.
    let stamp_path = out_dir.join("abi_probe.stamp");
    let stamp_new = format!("{target}|{:x}", {
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut h = DefaultHasher::new();
        ABI_PROBE_C.hash(&mut h);
        h.finish()
    });
    if probe_out.exists() && std::fs::read_to_string(&stamp_path).is_ok_and(|s| s == stamp_new) {
        return;
    }
    assert!(
        which_cmake().is_some(),
        "FFI-ABI-008: cmake not found; the ABI probe is a C program, compiled and run on \
         this machine at build time"
    );

    // Include dirs: fonte + headers gerados pelo build nativo.
    let candidates = [
        cyclonedds_src.join("src/core/ddsc/include"),
        cyclonedds_src.join("src/ddsrt/include"),
        // ddsi_serdata.h plus the sertype/keyhash/cdr headers it pulls in.
        // Without these the serdata layout could only be pinned by reading the
        // header, which is how it was pinned until now.
        cyclonedds_src.join("src/core/ddsi/include"),
        cyclonedds_src.join("src/core/cdr/include"),
        cyclonedds_build.join("src/core/include"),
        cyclonedds_build.join("src/ddsrt/include"),
        cyclonedds_build.join("src/core/ddsc/include"),
    ];
    let includes: Vec<PathBuf> = candidates.into_iter().filter(|p| p.exists()).collect();
    assert!(
        includes.len() >= 3,
        "FFI-ABI-008: include dirs do CycloneDDS incompletos para o probe ({includes:?})"
    );
    let includes_cmake = includes
        .iter()
        .map(|p| p.display().to_string().replace('\\', "/"))
        .collect::<Vec<_>>()
        .join(";");

    let proj = out_dir.join("abi_probe_proj");
    std::fs::create_dir_all(&proj).expect("mkdir abi_probe_proj");
    std::fs::write(proj.join("probe.c"), ABI_PROBE_C).expect("write probe.c");
    std::fs::write(
        proj.join("CMakeLists.txt"),
        format!(
            "cmake_minimum_required(VERSION 3.16)\nproject(abi_probe C)\n\
             add_executable(abi_probe probe.c)\n\
             target_include_directories(abi_probe PRIVATE {includes_cmake})\n"
        ),
    )
    .expect("write probe CMakeLists");

    let probe_build = proj.join("build");
    run(
        Command::new("cmake")
            .arg("-S")
            .arg(&proj)
            .arg("-B")
            .arg(&probe_build),
        "configure ABI probe",
    );
    run(
        Command::new("cmake")
            .arg("--build")
            .arg(&probe_build)
            .arg("--config")
            .arg("Release"),
        "build ABI probe",
    );

    // Multi-config (MSVC) grava em Release/; single-config na raiz do build.
    let exe_candidates = [
        probe_build.join("Release").join("abi_probe.exe"),
        probe_build.join("Release").join("abi_probe"),
        probe_build.join("abi_probe.exe"),
        probe_build.join("abi_probe"),
    ];
    let exe = exe_candidates
        .iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| {
            panic!("FFI-ABI-008: binário do probe não encontrado em {probe_build:?}")
        });
    let output = Command::new(exe)
        .output()
        .unwrap_or_else(|e| panic!("FFI-ABI-008: falha ao executar probe: {e}"));
    assert!(
        output.status.success(),
        "FFI-ABI-008: probe retornou {}",
        output.status
    );
    let stdout = String::from_utf8(output.stdout).expect("probe output utf8");
    assert!(
        stdout.contains("PROBE_DDS_SAMPLE_INFO_SIZE"),
        "FFI-ABI-008: saída do probe inesperada: {stdout}"
    );
    std::fs::write(&probe_out, &stdout).expect("write abi_probe.rs");
    std::fs::write(&stamp_path, stamp_new).expect("write probe stamp");
    println!(
        "cargo:warning=ABI probe OK para {target} ({} bytes de checks)",
        stdout.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of the test's own under the temp dir, gone when it ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "cyclonedds-rust-sys-build-{}-{name}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("create scratch directory");
            Scratch(dir)
        }

        fn file(&self, relative: &str) -> PathBuf {
            let path = self.0.join(relative);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("create directory");
            std::fs::write(&path, b"").expect("write file");
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn prebuilt() -> String {
        std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/prebuilt_bindings.rs"),
        )
        .expect("read the prebuilt bindings")
    }

    #[test]
    fn the_prebuilt_bindings_lose_their_layout_assertions_and_nothing_else() {
        let content = prebuilt();
        let stripped = strip_static_assertions_from_str(&content);

        let assertions = content
            .lines()
            .filter(|line| line.trim() == "const _: () = {")
            .count();
        assert!(
            assertions > 0,
            "the prebuilt bindings carry no layout assertions any more; this test is out of date"
        );
        assert!(
            !stripped.contains("const _:"),
            "a layout assertion survived"
        );
        assert!(
            stripped.lines().count() < content.lines().count(),
            "nothing was stripped"
        );

        // Every surviving line is a line of the original, in order: the strip
        // only ever skipped lines, and what it skipped came in whole blocks.
        let mut original = content.lines();
        for line in stripped.lines() {
            assert!(
                original.any(|candidate| candidate == line),
                "a line that is not in the prebuilt bindings: {line}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "is not made of layout assertions alone")]
    fn a_declaration_inside_an_assertion_block_is_not_dropped() {
        // What a brace count that lost its place used to do silently.
        strip_static_assertions_from_str(
            "const _: () = {\n\
             \x20   [\"Size of A\"][::std::mem::size_of::<A>() - 4usize];\n\
             \x20   pub fn hidden() {}\n\
             };\n",
        );
    }

    #[test]
    #[should_panic(expected = "line 3: `const _` item is not a bindgen layout assertion")]
    fn any_other_const_item_is_refused_by_its_line() {
        strip_static_assertions_from_str("pub struct A;\n\nconst _: () = assert!(1 == 1);\n");
    }

    #[test]
    #[should_panic(expected = "never closes")]
    fn a_block_that_never_closes_is_refused() {
        strip_static_assertions_from_str(
            "const _: () = {\n    [\"Size of A\"][::std::mem::size_of::<A>() - 4usize];\n",
        );
    }

    #[test]
    #[should_panic(expected = "is not made of layout assertions alone")]
    fn the_assert_style_of_older_bindgens_is_refused_rather_than_guessed() {
        strip_static_assertions_from_str(
            "const _: () = {\n    assert!(::std::mem::size_of::<A>() == 4usize);\n};\n",
        );
    }

    #[test]
    fn a_brace_in_a_label_does_not_carry_the_strip_past_the_block() {
        let bindings = "const _: () = {\n\
                        \x20   [\"Size of {A\"][::std::mem::size_of::<A>() - 4usize];\n\
                        };\n\
                        pub struct A {\n    pub x: u32,\n}\n";
        assert_eq!(
            strip_static_assertions_from_str(bindings),
            "pub struct A {\n    pub x: u32,\n}\n"
        );
    }

    #[test]
    fn a_static_build_does_not_look_for_plugin_files() {
        // The plugins are object libraries inside `ddsc`: there is no file.
        let scratch = Scratch::new("static-security");
        scratch.file("lib/libddsc.a");
        let settings = Settings {
            security: true,
            shared: false,
        };
        std::fs::write(scratch.0.join(".cargo_features_stamp"), settings.stamp()).expect("stamp");

        assert!(
            settings.satisfied_by(&scratch.0),
            "a static build with security was rebuilt every time"
        );
    }

    #[test]
    fn a_shared_build_needs_its_plugin_files() {
        let scratch = Scratch::new("shared-security");
        scratch.file("lib/libddsc.so");
        let settings = Settings {
            security: true,
            shared: true,
        };
        std::fs::write(scratch.0.join(".cargo_features_stamp"), settings.stamp()).expect("stamp");
        assert!(
            !settings.satisfied_by(&scratch.0),
            "the plugins are missing"
        );

        scratch.file("bin/dds_security_auth.dll");
        scratch.file("bin/libdds_security_crypto.dylib");
        scratch.file("bin/libdds_security_ac.so");
        assert!(settings.satisfied_by(&scratch.0));
    }

    #[test]
    fn a_build_made_with_other_settings_is_not_this_one() {
        let scratch = Scratch::new("stamp");
        scratch.file("ddsc.lib");
        let without_security = Settings {
            security: false,
            shared: false,
        };
        let with_security = Settings {
            security: true,
            shared: false,
        };

        let stamp = scratch.0.join(".cargo_features_stamp");
        std::fs::write(&stamp, with_security.stamp()).expect("stamp");
        assert!(
            !without_security.satisfied_by(&scratch.0),
            "security turned off after it was on: ddsc still carries OpenSSL"
        );
        std::fs::write(&stamp, "security=false\nsecurity_libs_present=false\n").expect("stamp");
        assert!(
            !without_security.satisfied_by(&scratch.0),
            "a stamp from before the settings were recorded"
        );
        std::fs::write(&stamp, without_security.stamp()).expect("stamp");
        assert!(without_security.satisfied_by(&scratch.0));
        std::fs::remove_file(scratch.0.join("ddsc.lib")).expect("remove library");
        assert!(
            !without_security.satisfied_by(&scratch.0),
            "no library at all"
        );
    }

    #[test]
    fn the_plugins_go_by_every_name_they_take() {
        for name in [
            "libdds_security_auth.so",
            "dds_security_auth.so",
            "libdds_security_auth.dylib",
            "dds_security_auth.dll",
        ] {
            assert!(is_security_plugin(name, "dds_security_auth"), "{name}");
        }
        assert!(!is_security_plugin(
            "dds_security_auth.lib",
            "dds_security_auth"
        ));
        assert!(!is_security_plugin(
            "libdds_security_ac.so",
            "dds_security_auth"
        ));
    }

    #[test]
    fn the_openssl_libraries_are_read_out_of_the_cmake_cache() {
        let scratch = Scratch::new("openssl");
        assert!(openssl_libraries(&scratch.0).is_empty(), "no cache yet");

        std::fs::write(
            scratch.0.join("CMakeCache.txt"),
            "// generated by CMake\n\
             OPENSSL_SSL_LIBRARY:FILEPATH=C:/OpenSSL/lib/VC/x64/MT/libssl.lib\n\
             OPENSSL_CRYPTO_LIBRARY:STRING=C:/OpenSSL/lib/VC/x64/MT/libcrypto.lib\n\
             OPENSSL_INCLUDE_DIR:PATH=C:/OpenSSL/include\n",
        )
        .expect("cache");

        assert_eq!(
            openssl_libraries(&scratch.0),
            [
                PathBuf::from("C:/OpenSSL/lib/VC/x64/MT/libssl.lib"),
                PathBuf::from("C:/OpenSSL/lib/VC/x64/MT/libcrypto.lib")
            ]
        );
        assert_eq!(
            openssl_link_directives(&scratch.0),
            [
                "cargo:rustc-link-search=native=C:/OpenSSL/lib/VC/x64/MT",
                "cargo:rustc-link-lib=static=libssl",
                "cargo:rustc-link-search=native=C:/OpenSSL/lib/VC/x64/MT",
                "cargo:rustc-link-lib=static=libcrypto",
                "cargo:rustc-link-lib=crypt32",
                "cargo:rustc-link-lib=advapi32",
            ]
        );
    }

    #[test]
    fn without_a_cache_openssl_is_linked_by_the_names_used_elsewhere() {
        let scratch = Scratch::new("openssl-fallback");
        let directives = openssl_link_directives(&scratch.0);
        assert_eq!(directives.len(), 4, "{directives:?}");
        assert_eq!(
            &directives[..2],
            ["cargo:rustc-link-lib=ssl", "cargo:rustc-link-lib=crypto"]
        );
    }
}
