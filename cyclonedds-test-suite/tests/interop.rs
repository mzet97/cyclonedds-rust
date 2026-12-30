use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Test cross-process pub/sub using example binaries.
#[test]
fn cross_process_pub_sub_reliable() {
    let domain_id = 99; // Use high domain to avoid conflicts
    let topic_name = format!("interop_test_{}", std::process::id());
    let count = 5;

    // Build examples first.
    //
    // `interop-static` links the children against libddsc statically. This
    // nested build does not inherit the feature set of the outer run, and the
    // outer `cargo test` only puts its own native search paths on the library
    // path of the children: a child linked against the shared libddsc starts
    // only because the outer run happens to be shared as well. Static children
    // carry their own library, so the test behaves the same whatever features
    // the outer run uses.
    let build_status = Command::new("cargo")
        .args([
            "build",
            "--example",
            "interop_pub",
            "--example",
            "interop_sub",
            "--features",
            "interop-static",
        ])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("failed to build examples");
    assert!(build_status.success(), "example build failed");

    let workspace_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("must be in workspace");
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| workspace_root.join("target"));
    let pub_bin = target_dir
        .join(format!(
            "debug/examples/interop_pub{}",
            std::env::consts::EXE_SUFFIX
        ))
        .to_string_lossy()
        .to_string();
    let sub_bin = target_dir
        .join(format!(
            "debug/examples/interop_sub{}",
            std::env::consts::EXE_SUFFIX
        ))
        .to_string_lossy()
        .to_string();

    let env_vars = [
        ("DDS_DOMAIN_ID", domain_id.to_string()),
        ("DDS_TOPIC_NAME", topic_name.clone()),
        ("DDS_PUB_COUNT", count.to_string()),
    ];

    // Start subscriber first. The output of the children is inherited rather
    // than piped and dropped: when one of them exits with an error, its own
    // stdout and stderr are the only thing that says why.
    let mut sub = Command::new(&sub_bin)
        .envs(env_vars.iter().map(|(k, v)| (*k, v.as_str())))
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("failed to start subscriber");

    // Give subscriber time to start
    std::thread::sleep(Duration::from_millis(300));

    // Start publisher
    let mut pub_ = Command::new(&pub_bin)
        .envs(env_vars.iter().map(|(k, v)| (*k, v.as_str())))
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("failed to start publisher");

    // Wait for both with timeout
    let timeout = Duration::from_secs(30);
    let start = Instant::now();

    let pub_result = loop {
        if start.elapsed() > timeout {
            let _ = pub_.kill();
            let _ = sub.kill();
            panic!("publisher timed out");
        }
        match pub_.try_wait().expect("failed to check publisher") {
            Some(status) => break status,
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };

    assert!(pub_result.success(), "publisher exited with error");

    let sub_result = loop {
        if start.elapsed() > timeout {
            let _ = sub.kill();
            panic!("subscriber timed out");
        }
        match sub.try_wait().expect("failed to check subscriber") {
            Some(status) => break status,
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };

    assert!(sub_result.success(), "subscriber exited with error");
}
