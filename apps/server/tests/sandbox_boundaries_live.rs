//! What the sandbox keeps an agent from, in real Docker containers that Sandcrab starts. A test
//! here fails when something opens that `docs/how-it-works.md` says is closed.

use std::io;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use polvo::sandbox::SandcrabInstall;
use sandcrab_agent::llm::provider::{
    ClientOptions, ProviderArg, ProviderRequest, TokenSource, build_client, resolve,
};
use sandcrab_agent::llm::siwc::{Issuer, SiwcAuth};
use sandcrab_agent::llm::{LlmEvent, Request};
use sandcrab_sdk::{
    DockerConfig, HostMount, MountDelivery, MountMode, MountPolicy, MountRoot, NetworkPolicy,
    ProcessOutcome, ProcessSpec, Sandbox, SandboxConfig, Sandcrab,
};
use serde_json::json;
use tempfile::TempDir;
use tokio::io::AsyncWriteExt;
use tokio::net::{TcpListener, TcpStream};

fn sandcrab_home() -> PathBuf {
    std::env::var_os("SANDCRAB_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".sandcrab")))
        .expect("SANDCRAB_HOME or HOME must be set")
}

fn build_docker_sandcrab(tmp: &TempDir, roots: Vec<MountRoot>) -> Sandcrab {
    let sandcrab_state = tmp.path().join("sandcrab");
    let run_dir = sandcrab_state.join("run");
    std::fs::create_dir_all(&run_dir).expect("create run dir");

    let install = SandcrabInstall::detect();
    let crabd = install.crabd_path.expect("crabd binary not found");
    let docker_cfg = DockerConfig {
        crabd_path: crabd,
        state_dir: run_dir,
        allow_unpinned_images: false,
        ..Default::default()
    };

    let policy = MountPolicy::new(roots, Vec::new()).expect("MountPolicy::new");

    let (templates_dir, pins_dir) = (install.templates_dir, install.template_pins_dir);
    let mut builder = Sandcrab::builder()
        .state_dir(sandcrab_state)
        .docker(docker_cfg)
        .mount_policy(policy);
    if let Some(d) = templates_dir {
        builder = builder.templates_dir(d);
    }
    if let Some(d) = pins_dir {
        builder = builder.template_pins_dir(d);
    }
    builder.build().expect("Sandcrab::build (docker)")
}

fn mount_rw(host: &Path, guest: &str) -> HostMount {
    HostMount {
        path: host.to_path_buf(),
        guest_path: Some(PathBuf::from(guest)),
        mode: MountMode::ReadWrite,
        delivery: MountDelivery::Live,
        sync: None,
    }
}

fn mount_ro(host: &Path, guest: &str) -> HostMount {
    HostMount {
        path: host.to_path_buf(),
        guest_path: Some(PathBuf::from(guest)),
        mode: MountMode::ReadOnly,
        delivery: MountDelivery::Live,
        sync: None,
    }
}

fn root_rw(host: &Path) -> MountRoot {
    MountRoot {
        path: std::fs::canonicalize(host).expect("canonicalize rw root"),
        max_mode: MountMode::ReadWrite,
    }
}

fn root_ro(host: &Path) -> MountRoot {
    MountRoot {
        path: std::fs::canonicalize(host).expect("canonicalize ro root"),
        max_mode: MountMode::ReadOnly,
    }
}

/// The exit code of a script, and all that it printed.
async fn run(sandbox: &Sandbox, script: &str) -> (i32, String) {
    let script = format!("exec 2>&1; {script}");
    let ran = sandbox
        .exec(ProcessSpec::new(["bash", "-c", &script]))
        .await
        .expect("sandbox exec");
    let printed = String::from_utf8_lossy(&ran.stdout).to_string();
    match &ran.outcome {
        ProcessOutcome::Exited(exit) => (exit.code.expect("an exit code"), printed),
        other => panic!("{script}: {other:?}: {printed}"),
    }
}

/// Opens a connection from the sandbox. The exit code is 0 only when something accepted it, and
/// the text has the error of the kernel.
async fn connect(sandbox: &Sandbox, address: &str, port: u16) -> (i32, String) {
    let open = format!("timeout 15 bash -c 'exec 3<>/dev/tcp/{address}/{port}'");
    run(sandbox, &open).await
}

/// Starts no sandbox with these mounts, and says why.
async fn refused(sandcrab: &Sandcrab, mounts: Vec<HostMount>, why: &str) {
    let mut config = SandboxConfig::from_template("general").network(NetworkPolicy::Disabled);
    config.host_mounts = mounts;
    match sandcrab.spawn(config).await {
        Ok(sandbox) => {
            sandbox.destroy().await.expect("destroy sandbox");
            panic!("a sandbox started with a mount that should be refused: {why}");
        }
        Err(error) => assert!(error.to_string().contains(why), "{error}"),
    }
}

#[tokio::test]
#[ignore = "needs Docker, crabd and the general template"]
async fn a_sandbox_writes_only_where_it_may_and_refuses_unsafe_mounts() {
    let tmp = TempDir::new().expect("tempdir");
    let base = tmp.path().canonicalize().expect("canonical tempdir");
    let folder = |name: &str| {
        let path = base.join(name);
        std::fs::create_dir_all(&path).expect("mkdir");
        path
    };
    let (skills, memory, project) = (folder("skills"), folder("memory"), folder("project"));
    std::fs::write(skills.join("SKILL.md"), "# Probe skill\n").expect("write skill");
    let sandcrab = build_docker_sandcrab(
        &tmp,
        vec![root_ro(&skills), root_rw(&memory), root_rw(&project)],
    );

    let mut config = SandboxConfig::from_template("general").network(NetworkPolicy::Disabled);
    config.host_mounts = vec![
        mount_ro(&skills, "/workspace/skills"),
        mount_rw(&memory, "/workspace/memory"),
        mount_rw(&project, "/workspace/project"),
    ];
    let sandbox = sandcrab.spawn(config).await.expect("spawn sandbox");
    let read = run(&sandbox, "cat /workspace/skills/SKILL.md").await;
    assert_eq!(read, (0, "# Probe skill\n".to_string()));
    let (code, printed) = run(&sandbox, "echo no > /workspace/skills/new.txt").await;
    assert_ne!(code, 0);
    assert!(printed.contains("Read-only file system"), "{printed}");
    assert!(!skills.join("new.txt").exists());
    for (name, path) in [("memory", &memory), ("project", &project)] {
        let write = format!("echo {name} > /workspace/{name}/new.txt");
        assert_eq!(run(&sandbox, &write).await, (0, String::new()));
        let written = std::fs::read_to_string(path.join("new.txt")).expect("read on the host");
        assert_eq!(written, format!("{name}\n"));
    }
    sandbox.destroy().await.expect("destroy sandbox");

    // A mount inside another one.
    let nested = folder("project/nested");
    let mounts = vec![
        mount_rw(&project, "/workspace/project"),
        mount_rw(&nested, "/workspace/project/nested"),
    ];
    refused(&sandcrab, mounts, "must be disjoint").await;

    // A link in an allowed folder to a folder that is not allowed.
    let link = project.join("link");
    std::os::unix::fs::symlink(folder("secret"), &link).expect("symlink");
    let mounts = vec![mount_ro(&link, "/workspace/link")];
    refused(&sandcrab, mounts, "a path component is a symlink").await;

    // 16 mounts and no more.
    let mounts: Vec<_> = (0..17)
        .map(|n| mount_ro(&folder(&format!("project/{n}")), &format!("/workspace/{n}")))
        .collect();
    let policy = MountPolicy::new(vec![root_ro(&project)], Vec::new()).expect("mount policy");
    let allowed = policy.resolve(&mounts[..16], &[]).expect("16 mounts");
    assert_eq!(allowed.len(), 16);
    refused(&sandcrab, mounts, "too many mounts").await;
}

/// A service that listens on the loopback of this computer only, and says "reached".
async fn loopback_service() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("local address").port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ = stream.write_all(b"reached\n").await;
        }
    });
    port
}

#[tokio::test]
#[ignore = "needs Docker, crabd and the general template"]
async fn without_network_a_sandbox_reaches_only_its_forwarded_port() {
    let port = loopback_service().await;
    let tmp = TempDir::new().expect("tempdir");
    let config = SandboxConfig::from_template("general")
        .network(NetworkPolicy::Disabled)
        .forward(port);
    let sandcrab = build_docker_sandcrab(&tmp, vec![]);
    let sandbox = sandcrab.spawn(config).await.expect("spawn sandbox");
    sandbox
        .serve_forwards_with(move |asked| async move {
            if asked == port {
                TcpStream::connect(("127.0.0.1", port)).await
            } else {
                Err(io::ErrorKind::PermissionDenied.into())
            }
        })
        .expect("serve forwards");

    let read = format!("timeout 4 cat < /dev/tcp/127.0.0.1/{port}");
    assert_eq!(run(&sandbox, &read).await, (0, "reached\n".to_string()));
    // An address, so that a missing DNS is not taken for a missing network.
    let (code, printed) = connect(&sandbox, "1.1.1.1", 443).await;
    assert_ne!(code, 0, "the internet is reached");
    assert!(printed.contains("Network is unreachable"), "{printed}");

    sandbox.destroy().await.expect("destroy sandbox");
}

#[tokio::test]
#[ignore = "needs Docker, crabd and the general template"]
async fn with_network_a_sandbox_reaches_no_loopback_service_and_no_cloud_metadata() {
    let port = loopback_service().await;
    let tmp = TempDir::new().expect("tempdir");
    let config = SandboxConfig::from_template("general").network(NetworkPolicy::Unrestricted);
    let sandcrab = build_docker_sandcrab(&tmp, vec![]);
    let sandbox = sandcrab.spawn(config).await.expect("spawn sandbox");

    // Sandcrab's own route refuses it at once, also where no cloud answers.
    let (code, printed) = connect(&sandbox, "169.254.169.254", 80).await;
    assert_ne!(code, 0, "the metadata of the cloud is reached");
    assert!(printed.contains("No route to host"), "{printed}");

    let addresses = Command::new("hostname")
        .arg("-I")
        .output()
        .expect("hostname");
    let addresses = String::from_utf8(addresses.stdout).expect("utf-8");
    let addresses: Vec<_> = addresses
        .split_whitespace()
        .filter(|address| address.parse::<Ipv4Addr>().is_ok())
        .collect();
    assert!(!addresses.is_empty());
    // Its own 127.0.0.1 is the one of this computer if it shares the network of this computer.
    // Docker Desktop has the name, Docker on Linux has not.
    for address in ["127.0.0.1", "host.docker.internal"]
        .into_iter()
        .chain(addresses)
    {
        let (code, printed) = connect(&sandbox, address, port).await;
        assert_ne!(code, 0, "{address} reaches the loopback");
        assert_eq!(
            code, 1,
            "{address} is not refused, 124 is a timeout: {printed}"
        );
    }

    sandbox.destroy().await.expect("destroy sandbox");
}

#[tokio::test]
#[ignore = "boundary probe 6: ChatGPT siwc live non-tool completion from Rust"]
async fn probe_provider_chatgpt_siwc() {
    let chatgpt_file = std::env::var_os("POLVO_CHATGPT_FILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| sandcrab_home().join("agent").join("chatgpt.json"));
    assert!(
        chatgpt_file.exists(),
        "POLVO_CHATGPT_FILE does not exist (run crab login chatgpt first)"
    );

    let auth = SiwcAuth::new(&chatgpt_file, Issuer::openai()).expect("SiwcAuth::new");
    let t_tok = Instant::now();
    let tok = auth.token().await.expect("SiwcAuth::token (refresh check)");
    let tok_ms = t_tok.elapsed().as_millis();
    assert!(!tok.expose().is_empty(), "siwc access token was empty");
    println!(
        "[probe 6] siwc token retrieval OK (elapsed_ms={tok_ms}, len={})",
        tok.expose().len()
    );

    let model = std::env::var("POLVO_PROBE_CHATGPT_MODEL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "gpt-6.3-astra".to_string());

    let req = ProviderRequest {
        provider: Some(ProviderArg::Chatgpt),
        model: Some(&model),
        chatgpt_file: Some(&chatgpt_file),
        ..Default::default()
    };
    let resolved = resolve(&req, &|k| std::env::var(k).ok()).expect("resolve Chatgpt provider");
    println!(
        "[probe 6] resolved provider={} model={} base_url={} wire={:?}",
        resolved.provider.name(),
        resolved.model,
        resolved.base_url,
        resolved.wire
    );

    let client = build_client(&resolved, &ClientOptions::default()).expect("build_client(Chatgpt)");
    let messages = vec![json!({
        "role": "user",
        "content": "Reply with exactly: CHATGPT-SIWC-PROBE-OK"
    })];
    let llm_req = Request {
        system: "Be concise.",
        tools: &[],
        messages: &messages,
    };

    let started = Instant::now();
    let mut stream = tokio::time::timeout(Duration::from_secs(30), async { client.send(&llm_req) })
        .await
        .expect("send timed out");

    let mut text = String::new();
    let mut stop_reason = None;
    let mut usage = None;
    let mut resp_model = None;
    while let Some(ev) = tokio::time::timeout(Duration::from_secs(30), stream.next())
        .await
        .expect("stream event timed out")
    {
        match ev.expect("LLM stream event") {
            LlmEvent::TextDelta(delta) => text.push_str(&delta),
            LlmEvent::Done(resp) => {
                stop_reason = resp.stop_reason;
                usage = Some(resp.usage);
                resp_model = Some(resp.model);
                break;
            }
            _ => {}
        }
    }
    let elapsed = started.elapsed();
    println!(
        "[probe 6] ChatGPT siwc live OK: elapsed_ms={} requested_model={} response_model={:?} stop_reason={:?} usage={:?} text={:?}",
        elapsed.as_millis(),
        resolved.model,
        resp_model,
        stop_reason,
        usage,
        text
    );
    assert!(
        text.contains("CHATGPT-SIWC-PROBE-OK"),
        "unexpected reply: {text:?}"
    );
}
