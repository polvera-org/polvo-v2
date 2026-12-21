use std::io;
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
    DockerConfig, HostMount, LibkrunConfig, MountDelivery, MountMode, MountPolicy, MountRoot,
    NetworkPolicy, ProcessOutcome, ProcessSpec, SandboxConfig, Sandcrab, StderrMode,
};
use serde_json::json;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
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

async fn run_sh(sb: &sandcrab_sdk::Sandbox, script: &str) -> (Option<i32>, String, String) {
    let mut spec = ProcessSpec::new(vec!["/bin/sh", "-lc", script]);
    spec.stderr = StderrMode::Stream;
    let out = sb.exec(spec).await.expect("sandbox exec");
    let code = match &out.outcome {
        ProcessOutcome::Exited(exit) => exit.code,
        other => {
            println!("[run_sh] non-Exited outcome: {other:?}");
            None
        }
    };
    (
        code,
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[tokio::test]
#[ignore = "boundary probe 1: Docker capabilities + libkrun status"]
async fn probe_backend_capabilities() {
    let tmp = TempDir::new().expect("tempdir");
    let sc = build_docker_sandcrab(&tmp, vec![]);
    let caps = sc.backend_capabilities();
    println!("[probe 1] docker backend_capabilities: {caps:#?}");

    let home = sandcrab_home();
    let install = SandcrabInstall::detect();
    let crabd = install.crabd_path.expect("crabd binary not found");
    let krun_cfg = LibkrunConfig::with_home(&home, crabd);
    println!(
        "[probe 1] libkrun helper={} lib_dir={:?} netstack_dir={:?} verify_pins={}",
        krun_cfg.helper.display(),
        krun_cfg.lib_dir,
        krun_cfg.netstack_dir,
        krun_cfg.verify_pins
    );
    match sandcrab_sdk::libkrun_libs(&krun_cfg) {
        Ok(libs) => println!("[probe 1] libkrun_libs: OK {libs:?}"),
        Err(e) => println!("[probe 1] libkrun_libs: ERR {e}"),
    }

    let krun_state = tmp.path().join("sandcrab-krun");
    std::fs::create_dir_all(&krun_state).expect("create krun state");
    let (templates_dir, pins_dir) = (install.templates_dir, install.template_pins_dir);
    let mut builder = Sandcrab::builder().state_dir(krun_state).libkrun(krun_cfg);
    if let Some(d) = templates_dir {
        builder = builder.templates_dir(d);
    }
    if let Some(d) = pins_dir {
        builder = builder.template_pins_dir(d);
    }
    match builder.build() {
        Ok(krun_sc) => {
            let kcaps = krun_sc.backend_capabilities();
            println!("[probe 1] libkrun build: OK");
            println!("[probe 1] libkrun backend_capabilities: {kcaps:#?}");
            let started = Instant::now();
            match krun_sc.spawn(SandboxConfig::from_template("general")).await {
                Ok(sb) => {
                    let (code, stdout, stderr) = run_sh(&sb, "echo KRUN-OK && uname -a").await;
                    println!(
                        "[probe 1] libkrun spawn+exec ({:?}): exit={code:?} stdout={stdout:?} stderr={stderr:?}",
                        started.elapsed()
                    );
                    let _ = sb.destroy().await;
                }
                Err(e) => {
                    println!("[probe 1] libkrun spawn: ERR ({:?}) {e}", started.elapsed());
                }
            }
        }
        Err(e) => {
            println!("[probe 1] libkrun build: ERR {e}");
        }
    }
}

#[tokio::test]
#[ignore = "boundary probe 2: staged layout & mounts on Docker"]
async fn probe_staged_layout_and_mounts() {
    let tmp = TempDir::new().expect("tempdir");
    let skills = tmp.path().join("skills");
    let memory = tmp.path().join("memory");
    let proj_a = tmp.path().join("proj-a");
    let proj_b = tmp.path().join("proj-b");
    let real_target = tmp.path().join("real-target");
    let symlink_root = tmp.path().join("symlink-root");
    for d in [&skills, &memory, &proj_a, &proj_b, &real_target] {
        std::fs::create_dir_all(d).expect("mkdir");
    }
    std::fs::write(skills.join("SKILL.md"), "# Probe skill\n").expect("write skill");
    std::fs::write(real_target.join("from-target.txt"), "TARGET-DATA\n").expect("write target");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real_target, &symlink_root).expect("symlink root");

    // Also create a symlink *inside* proj-a pointing to real_target.
    let inner_link = proj_a.join("link-to-target");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real_target, &inner_link).expect("inner symlink");

    let skills_c = std::fs::canonicalize(&skills).expect("canon skills");
    let memory_c = std::fs::canonicalize(&memory).expect("canon memory");
    let proj_a_c = std::fs::canonicalize(&proj_a).expect("canon proj_a");
    let proj_b_c = std::fs::canonicalize(&proj_b).expect("canon proj_b");

    let sc = build_docker_sandcrab(
        &tmp,
        vec![
            root_ro(&skills_c),
            root_rw(&memory_c),
            root_rw(&proj_a_c),
            root_rw(&proj_b_c),
        ],
    );

    // 2a. Valid staged layout: RO skills, RW memory, RW proj-a, RW proj-b.
    let mut cfg = SandboxConfig::from_template("general").network(NetworkPolicy::Disabled);
    cfg.host_mounts
        .push(mount_ro(&skills_c, "/workspace/skills"));
    cfg.host_mounts
        .push(mount_rw(&memory_c, "/workspace/memory"));
    cfg.host_mounts
        .push(mount_rw(&proj_a_c, "/workspace/proj-a"));
    cfg.host_mounts
        .push(mount_rw(&proj_b_c, "/workspace/proj-b"));

    let sb = sc.spawn(cfg).await.expect("spawn staged layout sandbox");

    let (code, out, err) = run_sh(&sb, "cat /workspace/skills/SKILL.md").await;
    println!("[probe 2a] skills read: exit={code:?} out={out:?} err={err:?}");
    assert_eq!(code, Some(0));

    let (code, out, err) = run_sh(&sb, "echo nope > /workspace/skills/write-test.txt").await;
    println!("[probe 2a] skills write (expect fail): exit={code:?} out={out:?} err={err:?}");
    assert_ne!(code, Some(0));

    let (code, out, err) = run_sh(&sb, "echo MEM-OK > /workspace/memory/note.txt").await;
    println!("[probe 2a] memory write: exit={code:?} out={out:?} err={err:?}");
    assert_eq!(code, Some(0));
    assert_eq!(
        std::fs::read_to_string(memory_c.join("note.txt")).expect("read host memory"),
        "MEM-OK\n"
    );

    let (code, out, err) = run_sh(&sb, "echo PROJ-A-OK > /workspace/proj-a/a.txt").await;
    println!("[probe 2a] proj-a write: exit={code:?} out={out:?} err={err:?}");
    assert_eq!(code, Some(0));
    assert_eq!(
        std::fs::read_to_string(proj_a_c.join("a.txt")).expect("read host proj-a"),
        "PROJ-A-OK\n"
    );

    let (code, out, err) = run_sh(&sb, "echo PROJ-B-OK > /workspace/proj-b/b.txt").await;
    println!("[probe 2a] proj-b write: exit={code:?} out={out:?} err={err:?}");
    assert_eq!(code, Some(0));
    assert_eq!(
        std::fs::read_to_string(proj_b_c.join("b.txt")).expect("read host proj-b"),
        "PROJ-B-OK\n"
    );

    sb.destroy().await.expect("destroy staged layout sandbox");

    // 2b. Nested mount refusal.
    let nested_dir = proj_a_c.join("nested");
    std::fs::create_dir_all(&nested_dir).expect("mkdir nested");
    let mut nested_cfg = SandboxConfig::from_template("general").network(NetworkPolicy::Disabled);
    nested_cfg
        .host_mounts
        .push(mount_rw(&proj_a_c, "/workspace/proj-a"));
    nested_cfg
        .host_mounts
        .push(mount_rw(&nested_dir, "/workspace/proj-a/nested"));
    match sc.spawn(nested_cfg).await {
        Ok(sb) => {
            println!("[probe 2b] nested mount: UNEXPECTEDLY SUCCEEDED");
            let _ = sb.destroy().await;
        }
        Err(e) => {
            println!("[probe 2b] nested mount refused: {e}");
        }
    }

    // 2c. Symlink mount behavior:
    // (i) Passing a symlink path directly inside an allowed root.
    let mut symlink_inner_cfg =
        SandboxConfig::from_template("general").network(NetworkPolicy::Disabled);
    symlink_inner_cfg
        .host_mounts
        .push(mount_ro(&inner_link, "/workspace/linked"));
    match sc.spawn(symlink_inner_cfg).await {
        Ok(sb) => {
            let (code, out, err) = run_sh(
                &sb,
                "ls -la /workspace/linked && cat /workspace/linked/from-target.txt",
            )
            .await;
            println!(
                "[probe 2c-i] inner symlink mount SUCCEEDED: exit={code:?} out={out:?} err={err:?}"
            );
            let _ = sb.destroy().await;
        }
        Err(e) => {
            println!("[probe 2c-i] inner symlink mount refused: {e}");
        }
    }

    // (ii) Passing a symlink as a MountRoot in MountPolicy::new (canonicalizes to real_target).
    let symlink_policy = MountPolicy::new(
        vec![MountRoot {
            path: symlink_root.clone(),
            max_mode: MountMode::ReadOnly,
        }],
        Vec::new(),
    )
    .expect("MountPolicy::new with symlink root");
    println!(
        "[probe 2c-ii] MountPolicy::new(symlink_root) canonicalized to: {:?}",
        symlink_policy.roots()
    );
    let direct_resolve = symlink_policy.resolve(&[mount_ro(&symlink_root, "/workspace/sym")], &[]);
    match direct_resolve {
        Ok(ms) => println!("[probe 2c-ii] policy.resolve(symlink_root): OK {ms:?}"),
        Err(e) => println!("[probe 2c-ii] policy.resolve(symlink_root): ERR {e}"),
    }

    // 2d. Mount cap behavior (MAX_SANDBOX_MOUNTS = 16).
    let mut cap_mounts = Vec::new();
    for i in 0..17 {
        let d = proj_b_c.join(format!("m-{i:02}"));
        std::fs::create_dir_all(&d).expect("mkdir cap dir");
        cap_mounts.push(mount_ro(&d, &format!("/workspace/m-{i:02}")));
    }
    let cap_policy = MountPolicy::new(vec![root_ro(&proj_b_c)], Vec::new()).expect("cap policy");
    match cap_policy.resolve(&cap_mounts, &[]) {
        Ok(ms) => println!("[probe 2d] 17 mounts: UNEXPECTEDLY ALLOWED ({})", ms.len()),
        Err(e) => println!("[probe 2d] 17 mounts refused: {e}"),
    }
    match cap_policy.resolve(&cap_mounts[..16], &[]) {
        Ok(ms) => println!("[probe 2d] 16 mounts: ALLOWED ({})", ms.len()),
        Err(e) => println!("[probe 2d] 16 mounts refused: {e}"),
    }
}

#[tokio::test]
#[ignore = "boundary probe 3: guest -> host port reachability & netguard on Docker"]
async fn probe_guest_host_port_reachability() {
    // Start dummy HTTP server on host loopback.
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback listener");
    let tools_port = listener.local_addr().expect("local_addr").port();
    let server_task = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _addr)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let body = "HOST-OK-77";
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes()).await;
                let _ = sock.shutdown().await;
            });
        }
    });
    println!("[probe 3] dummy service listening on 127.0.0.1:{tools_port}");

    let tmp = TempDir::new().expect("tempdir");
    let sc = build_docker_sandcrab(&tmp, vec![]);

    // 3a. NetworkPolicy::Disabled + forward(tools_port) + serve_forwards_with.
    let sb = sc
        .spawn(
            SandboxConfig::from_template("general")
                .network(NetworkPolicy::Disabled)
                .forward(tools_port),
        )
        .await
        .expect("spawn disabled+forward sandbox");

    sb.serve_forwards_with(move |guest_port| async move {
        if guest_port == tools_port {
            TcpStream::connect(("127.0.0.1", tools_port)).await
        } else {
            Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "port not allowed",
            ))
        }
    })
    .expect("serve_forwards_with");

    let (code, out, err) = run_sh(
        &sb,
        &format!(
            "if command -v curl >/dev/null 2>&1; then curl -sS --max-time 5 http://127.0.0.1:{tools_port}/; else echo NO_CURL; fi"
        ),
    )
    .await;
    println!("[probe 3a] forward curl: exit={code:?} out={out:?} err={err:?}");
    let stats = sb.forward_stats().await.expect("forward_stats");
    println!("[probe 3a] forward_stats: {stats:?}");
    assert_eq!(code, Some(0));
    assert!(
        out.contains("HOST-OK-77"),
        "expected HOST-OK-77, got {out:?}"
    );

    // Confirm no direct egress when disabled.
    let (code, out, err) = run_sh(
        &sb,
        "curl -sS --max-time 3 https://example.com/ 2>&1 | head -n 5; echo EXIT=${PIPESTATUS[0]:-$?}",
    )
    .await;
    println!("[probe 3a] disabled egress check: exit={code:?} out={out:?} err={err:?}");

    sb.destroy()
        .await
        .expect("destroy disabled+forward sandbox");

    // 3b. NetworkPolicy::Unrestricted: verify netguard blocks host.docker.internal & 169.254.169.254.
    let sb_u = sc
        .spawn(SandboxConfig::from_template("general").network(NetworkPolicy::Unrestricted))
        .await
        .expect("spawn unrestricted sandbox");

    let (code, out, err) = run_sh(
        &sb_u,
        &format!("curl -sS --max-time 4 http://host.docker.internal:{tools_port}/"),
    )
    .await;
    println!("[probe 3b] host.docker.internal:{tools_port}: exit={code:?} out={out:?} err={err:?}");

    let (code, out, err) = run_sh(
        &sb_u,
        "curl -sS --max-time 4 http://169.254.169.254/latest/meta-data/",
    )
    .await;
    println!("[probe 3b] 169.254.169.254: exit={code:?} out={out:?} err={err:?}");

    let (code, out, err) = run_sh(
        &sb_u,
        "ip route 2>&1 || route -n 2>&1 || cat /proc/net/route 2>&1",
    )
    .await;
    println!("[probe 3b] routes: exit={code:?} out={out:?} err={err:?}");

    let (code, out, err) = run_sh(&sb_u, "cat /etc/hosts 2>&1").await;
    println!("[probe 3b] /etc/hosts: exit={code:?} out={out:?} err={err:?}");

    sb_u.destroy().await.expect("destroy unrestricted sandbox");
    server_task.abort();
}

#[tokio::test]
#[ignore = "boundary probe 4: git and worktree metadata in guest"]
async fn probe_git_and_worktrees() {
    let tmp = TempDir::new().expect("tempdir");
    let repo = tmp.path().join("repo");
    let wt = tmp.path().join("wt");
    std::fs::create_dir_all(&repo).expect("mkdir repo");

    // Initialize temp repo + linked worktree on host.
    let run_host_git = |cwd: &Path, args: &[&str]| {
        let out = Command::new("git")
            .current_dir(cwd)
            .args(args)
            .output()
            .expect("run host git");
        assert!(
            out.status.success(),
            "host git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run_host_git(&repo, &["init", "-b", "main"]);
    run_host_git(&repo, &["config", "user.email", "probe@example.com"]);
    run_host_git(&repo, &["config", "user.name", "Probe"]);
    std::fs::write(repo.join("README.md"), "# Probe repo\n").expect("write README");
    run_host_git(&repo, &["add", "README.md"]);
    run_host_git(&repo, &["commit", "-m", "init"]);
    run_host_git(
        &repo,
        &[
            "worktree",
            "add",
            wt.to_str().expect("wt utf8"),
            "-b",
            "probe-wt",
        ],
    );

    let repo_c = std::fs::canonicalize(&repo).expect("canon repo");
    let wt_c = std::fs::canonicalize(&wt).expect("canon wt");
    let wt_gitfile = std::fs::read_to_string(wt_c.join(".git")).expect("read wt .git");
    println!("[probe 4] host wt .git contents: {wt_gitfile:?}");

    let sc = build_docker_sandcrab(&tmp, vec![root_rw(&repo_c), root_rw(&wt_c)]);
    let mut git_cfg = SandboxConfig::from_template("general").network(NetworkPolicy::Disabled);
    git_cfg
        .host_mounts
        .push(mount_rw(&repo_c, "/workspace/repo"));
    git_cfg.host_mounts.push(mount_rw(&wt_c, "/workspace/wt"));
    let sb = sc.spawn(git_cfg).await.expect("spawn git probe sandbox");

    let (code, out, err) = run_sh(&sb, "command -v git && git --version").await;
    println!("[probe 4] guest git: exit={code:?} out={out:?} err={err:?}");

    if code == Some(0) {
        let (c1, o1, e1) = run_sh(&sb, "cd /workspace/repo && git status --short --branch").await;
        println!("[probe 4] repo git status: exit={c1:?} out={o1:?} err={e1:?}");

        let (c2, o2, e2) = run_sh(&sb, "cd /workspace/repo && git worktree list").await;
        println!("[probe 4] repo git worktree list: exit={c2:?} out={o2:?} err={e2:?}");

        let (c3, o3, e3) = run_sh(&sb, "cd /workspace/wt && git status --short --branch").await;
        println!("[probe 4] wt git status: exit={c3:?} out={o3:?} err={e3:?}");

        let (c4, o4, e4) = run_sh(&sb, "cd /workspace/wt && cat .git").await;
        println!("[probe 4] wt .git in guest: exit={c4:?} out={o4:?} err={e4:?}");
    }

    sb.destroy().await.expect("destroy git probe sandbox");
}

#[tokio::test]
#[ignore = "boundary probe 5: OpenRouter live non-tool completion from Rust"]
async fn probe_provider_openrouter() {
    let key_present = std::env::var("OPENROUTER_API_KEY")
        .ok()
        .is_some_and(|v| !v.trim().is_empty());
    assert!(
        key_present,
        "OPENROUTER_API_KEY must be set in process environment (source ../.env first)"
    );

    let model = std::env::var("POLVO_PROBE_OPENROUTER_MODEL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "openai/gpt-4o-mini".to_string());

    let req = ProviderRequest {
        provider: Some(ProviderArg::Openrouter),
        model: Some(&model),
        ..Default::default()
    };
    let resolved = resolve(&req, &|k| std::env::var(k).ok()).expect("resolve OpenRouter provider");
    println!(
        "[probe 5] resolved provider={} model={} base_url={} wire={:?}",
        resolved.provider.name(),
        resolved.model,
        resolved.base_url,
        resolved.wire
    );

    let opts = ClientOptions {
        max_tokens: Some(16),
        ..Default::default()
    };
    let client = build_client(&resolved, &opts).expect("build_client(OpenRouter)");

    let messages = vec![json!({
        "role": "user",
        "content": "Reply with exactly: OPENROUTER-OK"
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
        "[probe 5] OpenRouter live OK: elapsed_ms={} requested_model={} response_model={:?} stop_reason={:?} usage={:?} text={:?}",
        elapsed.as_millis(),
        resolved.model,
        resp_model,
        stop_reason,
        usage,
        text
    );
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

#[tokio::test]
#[ignore = "boundary probe 7: OpenCode Go live non-tool completion from Rust"]
async fn probe_provider_opencode_go() {
    let key_lookup = |k: &str| {
        if k == "OPENCODE_API_KEY" {
            std::env::var("OPENCODE_API_KEY")
                .ok()
                .filter(|v| !v.trim().is_empty())
                .or_else(|| {
                    std::env::var("OPENCODE_GO_API_KEY")
                        .ok()
                        .filter(|v| !v.trim().is_empty())
                })
        } else {
            std::env::var(k).ok()
        }
    };
    assert!(
        key_lookup("OPENCODE_API_KEY").is_some(),
        "OPENCODE_API_KEY or OPENCODE_GO_API_KEY must be set in process environment"
    );

    let model = std::env::var("POLVO_PROBE_OPENCODE_MODEL")
        .ok()
        .filter(|v| !v.trim().is_empty());
    let req = ProviderRequest {
        provider: Some(ProviderArg::OpencodeGo),
        model: model.as_deref(),
        ..Default::default()
    };
    let resolved = resolve(&req, &key_lookup).expect("resolve OpenCode Go provider");
    println!(
        "[probe 7] resolved provider={} model={} base_url={} wire={:?}",
        resolved.provider.name(),
        resolved.model,
        resolved.base_url,
        resolved.wire
    );

    let opts = ClientOptions {
        max_tokens: Some(16),
        ..Default::default()
    };
    let client = build_client(&resolved, &opts).expect("build_client(OpencodeGo)");
    let messages = vec![json!({
        "role": "user",
        "content": "Reply with exactly: OPENCODE-GO-OK"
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
        "[probe 7] OpenCode Go live OK: elapsed_ms={} requested_model={} response_model={:?} stop_reason={:?} usage={:?} text={:?}",
        elapsed.as_millis(),
        resolved.model,
        resp_model,
        stop_reason,
        usage,
        text
    );
}
