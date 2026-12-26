//! `git clone` and `git pull` of a space over the hub's address, with the token of an arm.

mod support;

use std::time::Duration;

use polvo::spaces::git::git_run;
use reqwest::{Client, Method, StatusCode, header};
use serde_json::{Value, json};
use support::hub::pass;
use support::space_git::{
    Computer, Setup, add_space, answer, basic, fails, has_a_pack, works, write_program,
};
use support::wait_until;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

const REFS: &str = "info/refs?service=git-upload-pack";

#[tokio::test]
async fn an_arm_clones_a_space_and_pulls_what_a_turn_committed() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    assert!(clone.join("space.yaml").is_file());

    let note = setup.space.join("wiki/note.md");
    std::fs::write(&note, "from a turn\n").unwrap();
    works(&setup.arm.git_in(&clone, &["pull"]).await);
    assert!(!clone.join("wiki/note.md").exists(), "nothing is committed");

    setup.end_turn();
    // An old `git` speaks version 0, and a new one asks for version 2.
    for version in ["0", "1", "2"] {
        std::fs::write(&note, format!("version {version}\n")).unwrap();
        setup.end_turn();
        let version_setting = format!("protocol.version={version}");
        let pull = ["-c", &version_setting, "pull"];
        works(&setup.arm.git_in(&clone, &pull).await);
        let pulled = std::fs::read_to_string(clone.join("wiki/note.md")).unwrap();
        assert_eq!(pulled, format!("version {version}\n"));
    }
    assert_eq!(
        works(&setup.arm.git_in(&clone, &["rev-parse", "HEAD"]).await),
        setup.commit()
    );
    assert!(!setup.hub.files_hold(&setup.token));
}

/// Such a request is sent in pieces or compressed.
#[tokio::test]
async fn a_clone_with_many_commits_of_its_own_can_pull() {
    let setup = Setup::new().await;
    let clone = setup.clone().await;
    let mut commits = String::new();
    for n in 0..3000 {
        commits += &format!(
            "commit refs/heads/main\ncommitter a <a@a> {} +0000\ndata 1\nx\n",
            1_700_000_000 + n
        );
        if n == 0 {
            commits += "from refs/heads/main^0\n";
        }
    }
    let list = setup.arm.home.path().join("commits");
    std::fs::write(&list, commits).unwrap();
    let import = format!("git fast-import --quiet < '{}'", list.display());
    let made = Command::new("sh")
        .args(["-c", &import])
        .current_dir(&clone)
        .output();
    works(&made.await.unwrap());
    std::fs::write(setup.space.join("wiki/note.md"), "new\n").unwrap();
    setup.end_turn();

    for size in ["1000", "1000000"] {
        let buffer = format!("http.postBuffer={size}");
        let fetch = ["-c", &buffer, "fetch", "--refetch", "origin"];
        works(&setup.arm.git_in(&clone, &fetch).await);
    }
    let fetched = setup.arm.git_in(&clone, &["rev-parse", "origin/main"]);
    assert_eq!(works(&fetched.await), setup.commit());
}

#[tokio::test]
async fn everyone_but_an_arm_gets_the_same_refusal() {
    let setup = Setup::new().await;
    let hub = &setup.hub;
    let sign_in = Client::new()
        .post(format!("{}/api/v1/auth/sign-in", hub.url))
        .json(&json!({ "password": "correct horse" }));
    let session = sign_in.send().await.unwrap();
    let cookie = session.headers()[header::SET_COOKIE].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_string();
    let clone = setup.clone().await;
    let removed = setup.token.clone();
    let id = hub.arms().await[0]["id"].as_str().unwrap().to_string();
    let (status, _) = hub.owner(Method::DELETE, &format!("/arms/{id}")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let token = hub.token().await;

    let credentials = [
        None,
        Some((header::AUTHORIZATION, basic("wrong"))),
        Some((header::AUTHORIZATION, basic(""))),
        Some((header::AUTHORIZATION, basic(&removed))),
        Some((header::AUTHORIZATION, basic(&hub.install_key))),
        Some((header::AUTHORIZATION, format!("Bearer {}", hub.install_key))),
        Some((header::AUTHORIZATION, format!("Bearer {token}"))),
        Some((header::AUTHORIZATION, "Basic ???".to_string())),
        Some((header::COOKIE, cookie)),
    ];
    let mut answers = Vec::new();
    for space in [setup.space_id.as_str(), "none"] {
        for credential in &credentials {
            for service in [REFS, "info/refs?service=git-receive-pack", "HEAD"] {
                let mut request = Client::new().get(format!("{}/git/{space}/{service}", hub.url));
                if let Some((name, value)) = credential {
                    request = request.header(name, value);
                }
                answers.push(answer(request).await);
            }
            let mut request =
                Client::new().post(format!("{}/git/{space}/git-upload-pack", hub.url));
            if let Some((name, value)) = credential {
                request = request.header(name, value);
            }
            answers.push(answer(request.body("0000")).await);
        }
    }
    assert_eq!(answers[0].0, StatusCode::UNAUTHORIZED);
    assert_eq!(answers[0].1.as_deref(), Some("Basic realm=\"Polvo\""));
    assert!(
        answers.iter().all(|answer| *answer == answers[0]),
        "{answers:?}"
    );

    let said = fails(&setup.arm.git_in(&clone, &["pull"]).await);
    assert!(said.contains("Only an arm of this hub"), "{said}");
    let allowed = Client::new()
        .get(format!("{}/{REFS}", setup.address()))
        .header(header::AUTHORIZATION, basic(&token));
    assert_eq!(answer(allowed).await.0, StatusCode::OK);
}

#[tokio::test]
async fn an_address_reaches_only_a_space() {
    let setup = Setup::new().await;
    let second = setup.hub.data.path().join("spaces/second");
    add_space(&setup.hub.url, &setup.hub.install_key, &second).await;
    let project = setup.hub.data.path().join("app");
    std::fs::create_dir_all(&project).unwrap();
    git_run(&project, &["init", "-b", "main"]).unwrap();
    let project = project.to_string_lossy();
    let storage = &setup.hub.storage;
    let id = setup.space_id.as_str().into();
    storage
        .upsert_project_binding(&id, "app", "app", &project, "git_repo")
        .unwrap();

    let nested = setup.space.join("wiki/nested");
    std::fs::create_dir_all(&nested).unwrap();
    git_run(&nested, &["init", "-b", "main"]).unwrap();

    let encoded = second.to_string_lossy().replace('/', "%2F");
    let id = &setup.space_id;
    for (address, wanted) in [
        ("..", "404"),
        ("%2e%2e", "404"),
        ("..%2Fsecond", "404"),
        ("second", "404"),
        ("app", "404"),
        ("%00", "404"),
        ("--upload-pack=x", "404"),
        (encoded.as_str(), "404"),
        (&format!("{id}%2F..%2Fsecond"), "404"),
        (&format!("{id}/wiki/nested"), "404"),
        (&format!("{id}/../second"), "404"),
        (&format!("{id}/.git"), "404"),
        (id, "200"),
    ] {
        let line = format!("GET /git/{address}/{REFS}");
        let mut stream = setup.open(&line, "Connection: close\r\n").await;
        let mut said = String::new();
        stream.read_to_string(&mut said).await.unwrap();
        assert_eq!(said.split(' ').nth(1), Some(wanted), "{address}: {said}");
    }
    // The files of a repository, as an old `git` asks for them, and options.
    for service in [
        "HEAD",
        "objects/info/packs",
        "info/refs",
        "info/refs?service=git-upload-archive",
        "info/refs?service=git-upload-pack&service=git-receive-pack",
        "git-upload-pack",
    ] {
        let request = Client::new()
            .get(format!("{}/{service}", setup.address()))
            .header(header::AUTHORIZATION, basic(&setup.token));
        let (status, _, body) = answer(request).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{service}: {body}");
    }
}

#[tokio::test]
async fn only_main_is_served() {
    let setup = Setup::new().await;
    let hidden = setup.hide_a_branch_and_a_tag();
    // The config of the space cannot allow more.
    for (key, value) in [
        ("uploadpack.allowAnySHA1InWant", "true"),
        ("uploadpack.allowTipSHA1InWant", "true"),
        ("uploadpack.allowFilter", "true"),
        ("uploadpack.hideRefs", "!refs/heads/other"),
        ("transfer.hideRefs", "!refs/heads/other"),
    ] {
        git_run(&setup.space, &["config", key, value]).unwrap();
    }
    let clone = setup.clone().await;
    let main = setup.commit().trim().to_string();
    for version in ["protocol.version=0", "protocol.version=2"] {
        let list = ["-c", version, "ls-remote", "origin"];
        let listed = works(&setup.arm.git_in(&clone, &list).await);
        assert_eq!(listed, format!("{main}\tHEAD\n{main}\trefs/heads/main\n"));
        for wanted in ["other", "refs/tags/by-hand", &hidden] {
            let fetch = ["-c", version, "fetch", "origin", wanted];
            fails(&setup.arm.git_in(&clone, &fetch).await);
        }
    }
    // Asked for without the checks that `git` makes before it asks.
    let want = format!("want {hidden}\n");
    let body = format!("{:04x}{want}00000009done\n", want.len() + 4);
    let request = Client::new()
        .post(format!("{}/git-upload-pack", setup.address()))
        .header(header::AUTHORIZATION, basic(&setup.token))
        .header("git-protocol", "version=2");
    let (_, _, said) = answer(request.body(body)).await;
    assert!(said.contains("not our ref"), "{said}");

    let all = ["cat-file", "--batch-all-objects", "--batch-check"];
    let objects = works(&setup.arm.git_in(&clone, &all).await);
    assert!(!objects.contains(" tag "), "{objects}");
    assert!(!objects.contains(&hidden));

    // A clone that asks for less gets all.
    let address = setup.address();
    let partial = [
        "clone",
        "--filter=blob:none",
        "--no-checkout",
        &address,
        "partial",
    ];
    works(&setup.arm.git(&partial).await);
    let partial = setup.arm.home.path().join("partial");
    let missing = ["rev-list", "--objects", "--missing=print", "HEAD"];
    let listed = works(&setup.arm.git_in(&partial, &missing).await);
    assert!(
        !listed.lines().any(|line| line.starts_with('?')),
        "{listed}"
    );
}

/// The offer of `main` alone does not stop these: Git checks only a commit that is asked for by id.
#[tokio::test]
async fn what_main_does_not_have_is_not_sent_for_its_id() {
    let setup = Setup::new().await;
    // Two commits, so that one is behind the tip.
    setup.hide_a_branch_and_a_tag();
    git_run(&setup.space, &["checkout", "other"]).unwrap();
    std::fs::write(setup.space.join("wiki/hidden.md"), "hidden again\n").unwrap();
    setup.end_turn();
    git_run(&setup.space, &["checkout", "main"]).unwrap();
    let id = |name: &str| {
        let id = git_run(&setup.space, &["rev-parse", name]).unwrap();
        id.trim().to_string()
    };
    let want = |name: &str| format!("want {} side-band-64k", id(name));
    let shallow = |name: &str| format!("shallow {}", id(name));
    let all = "deepen 2147483647".to_string();

    for allowed in [
        vec![want("main")],
        vec![want("main"), shallow("main"), all.clone()],
    ] {
        assert!(has_a_pack(&setup.ask_with(&allowed).await), "{allowed:?}");
    }
    for (what, hidden) in [
        ("history", vec![want("main"), shallow("other"), all]),
        ("file", vec![want("other:wiki/hidden.md")]),
        ("folder", vec![want("other:wiki")]),
        ("tag", vec![want("by-hand")]),
        (
            "file beside main",
            vec![want("main"), want("other:wiki/hidden.md")],
        ),
    ] {
        let answer = setup.ask_with(&hidden).await;
        let said = String::from_utf8_lossy(&answer);
        assert!(!has_a_pack(&answer), "{what}");
        assert!(said.contains("only what is on main"), "{what}: {said}");
    }

    // For Git, but not for what it sends, the hidden commit is now behind `main`.
    git_run(&setup.space, &["replace", "--graft", "main", "other"]).unwrap();
    let answer = setup.ask_with(&[want("other")]).await;
    let said = String::from_utf8_lossy(&answer);
    assert!(said.contains("only what is on main"), "{said}");
}

#[tokio::test]
async fn a_shallow_clone_pulls_and_gets_the_rest_later() {
    let setup = Setup::new().await;
    let note = setup.space.join("wiki/note.md");
    for text in ["one\n", "two\n"] {
        std::fs::write(&note, text).unwrap();
        setup.end_turn();
    }
    let address = setup.address();
    works(
        &setup
            .arm
            .git(&["clone", "--depth", "1", &address, "clone"])
            .await,
    );
    let clone = setup.arm.home.path().join("clone");
    std::fs::write(&note, "three\n").unwrap();
    setup.end_turn();
    works(&setup.arm.git_in(&clone, &["pull"]).await);
    let count = ["rev-list", "--count", "HEAD"];
    assert_eq!(works(&setup.arm.git_in(&clone, &count).await), "2\n");
    works(&setup.arm.git_in(&clone, &["fetch", "--unshallow"]).await);
    let all = git_run(&setup.space, &count).unwrap();
    assert_eq!(works(&setup.arm.git_in(&clone, &count).await), all);
}

#[tokio::test]
async fn a_space_that_is_not_on_main_is_not_served() {
    let setup = Setup::new().await;
    for checkout in [&["checkout", "-b", "other"][..], &["checkout", "--detach"]] {
        git_run(&setup.space, checkout).unwrap();
        let said = fails(&setup.arm.git(&["clone", &setup.address(), "clone"]).await);
        assert!(said.contains("not on its branch main"), "{said}");
    }
}

#[tokio::test]
async fn a_space_in_a_project_is_not_served() {
    let setup = Setup::new().await;
    let parent = setup.space.parent().unwrap().canonicalize().unwrap();
    let project = parent.to_string_lossy();
    let id = setup.space_id.as_str().into();
    let storage = &setup.hub.storage;
    storage
        .upsert_project_binding(&id, "app", "app", &project, "ordinary_folder")
        .unwrap();
    let said = fails(&setup.arm.git(&["clone", &setup.address(), "clone"]).await);
    assert!(said.contains("is inside the project"), "{said}");
}

#[tokio::test]
async fn a_web_page_and_another_host_are_refused_also_with_the_token() {
    let setup = Setup::new().await;
    for (name, value) in [
        (header::ORIGIN, "https://example.com"),
        (header::HOST, "example.com"),
    ] {
        let request = Client::new()
            .get(format!("{}/{REFS}", setup.address()))
            .header(header::AUTHORIZATION, basic(&setup.token))
            .header(name, value);
        let (status, _, said) = answer(request).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{value}");
        assert!(
            said.ends_with("not allowed\n") || said.ends_with("address\n"),
            "{said}"
        );
    }
    let request = Client::new()
        .get(format!("{}/{REFS}&token={}", setup.address(), setup.token))
        .header(header::AUTHORIZATION, basic(&setup.token));
    let (status, _, said) = answer(request).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!said.contains(&setup.token));
}

/// The hub is a process of its own here, because it must have a home with a config.
#[tokio::test]
async fn no_program_of_a_config_runs_and_the_log_has_no_token() {
    let folder = TempDir::new().unwrap();
    let mark = folder.path().join("ran");
    let program = folder.path().join("program");
    write_program(&program, &format!("echo \"$0 $*\" >> '{}'", mark.display()));
    let program = program.to_string_lossy();
    let home = folder.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let own = format!(
        "[uploadpack]\n\tpackObjectsHook = {program}\n[credential]\n\thelper = {program}\n[url \"http://127.0.0.1:1/\"]\n\tinsteadOf = /\n"
    );
    std::fs::write(home.join(".gitconfig"), own).unwrap();

    let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = free.local_addr().unwrap().port();
    drop(free);
    let data = folder.path().join("data");
    let log = folder.path().join("log");
    let output = std::fs::File::create(&log).unwrap();
    let _hub = Command::new(env!("CARGO_BIN_EXE_polvo"))
        .args(["serve", "--no-open", "--runtime", "scripted"])
        .args(["--port", &port.to_string(), "--data-dir"])
        .arg(&data)
        .env("HOME", &home)
        .env("RUST_LOG", "trace")
        .env("GIT_TRACE", "1")
        .env("GIT_TRACE_CURL", "1")
        .env("GIT_TRACE_PACKET", "1")
        .stdout(output.try_clone().unwrap())
        .stderr(output)
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    wait_until(Duration::from_secs(20), || {
        std::net::TcpStream::connect(("127.0.0.1", port)).is_ok()
    })
    .await;
    let url = format!("http://127.0.0.1:{port}");
    let key = std::fs::read_to_string(data.join("install.key")).unwrap();
    let key = key.trim();
    let space = folder.path().join("space");
    let space_id = add_space(&url, key, &space).await;
    let post = |path: &str| {
        Client::new()
            .post(format!("{url}/api/v1{path}"))
            .bearer_auth(key)
    };
    let code: Value = post("/arms/codes")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let join = post("/arms/join").json(&json!({ "code": code["code"], "name": "Studio" }));
    let joined: Value = join.send().await.unwrap().json().await.unwrap();
    let token = joined["token"].as_str().unwrap();

    std::fs::write(space.join(".gitattributes"), "* filter=agent\n").unwrap();
    for key in [
        "core.fsmonitor",
        "core.pager",
        "core.sshCommand",
        "core.alternateRefsCommand",
        "filter.agent.clean",
        "filter.agent.smudge",
        "uploadpack.packObjectsHook",
    ] {
        git_run(&space, &["config", key, &program]).unwrap();
    }
    git_run(&space, &["config", "core.hooksPath", ".git/hooks"]).unwrap();
    for hook in ["pre-receive", "post-checkout", "reference-transaction"] {
        write_program(
            &space.join(".git/hooks").join(hook),
            &format!("echo {hook} >> '{}'", mark.display()),
        );
    }
    let _ = std::fs::remove_file(&mark);

    let arm = Computer::new(token);
    let address = format!("{url}/git/{space_id}");
    works(&arm.git(&["clone", &address, "clone"]).await);
    fails(
        &Computer::new("wrong")
            .git(&["clone", &address, "clone"])
            .await,
    );
    assert!(
        !mark.exists(),
        "{}",
        std::fs::read_to_string(&mark).unwrap()
    );
    // The filters of the owner's own config do run when the hub commits, as for every commit.
    std::fs::remove_file(space.join(".gitattributes")).unwrap();
    for (key, value) in [("gpg.program", &*program), ("commit.gpgSign", "true")] {
        git_run(&space, &["config", key, value]).unwrap();
    }
    let clone = arm.home.path().join("clone");
    for path in ["hooks/pre-receive", "wiki/repo/hooks/post-checkout"] {
        std::fs::create_dir_all(clone.join(path).parent().unwrap()).unwrap();
        write_program(&clone.join(path), &format!("touch '{}'", mark.display()));
    }
    let config = format!("[core]\n\tfsmonitor = {program}\n");
    std::fs::write(clone.join("wiki/repo/config"), config).unwrap();
    std::fs::write(clone.join("wiki/repo/HEAD"), "ref: refs/heads/main\n").unwrap();
    let submodule = format!("[submodule \"x\"]\n\tpath = x\n\turl = {address}\n");
    std::fs::write(clone.join(".gitmodules"), submodule).unwrap();
    git_run(&clone, &["add", "-A"]).unwrap();
    let who = ["-c", "user.name=a", "-c", "user.email=a@a"];
    git_run(&clone, &[&who[..], &["commit", "-m", "Mine"]].concat()).unwrap();
    works(&arm.git_in(&clone, &["push"]).await);
    assert!(space.join("wiki/repo/HEAD").is_file());
    assert!(
        !mark.exists(),
        "{}",
        std::fs::read_to_string(&mark).unwrap()
    );
    let log = std::fs::read_to_string(&log).unwrap();
    assert!(
        !log.contains(token) && !log.contains(&basic(token)[6..]),
        "{log}"
    );
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn git_ends_when_the_client_is_gone_or_reads_nothing_and_others_go_on() {
    let setup = Setup::new().await;
    setup.add_a_large_note();
    for leaves in [true, false] {
        let mut client = setup.ask_for_main().await;
        client.read_u8().await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!setup.running_git().is_empty());
        setup.hub.arms().await;
        if leaves {
            drop(client);
        } else {
            // Git first packs, and only then waits for the client.
            for _ in 0..20 {
                if !setup.running_git().is_empty() {
                    pass(61).await;
                }
            }
        }
        wait_until(Duration::from_secs(10), || setup.running_git().is_empty()).await;
    }
}

/// A program that waits for Git's input or output ends by itself. This one is still at work.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn every_program_of_git_ends_when_the_client_leaves() {
    let setup = Setup::new().await;
    std::fs::write(setup.space.join("wiki/note.md"), "a note\n").unwrap();
    setup.end_turn();
    // Reading this file never ends, so the packing does not either.
    let id = git_run(&setup.space, &["rev-parse", "HEAD:wiki/note.md"]).unwrap();
    let (folder, name) = id.trim().split_at(2);
    let object = setup.space.join(".git/objects").join(folder).join(name);
    std::fs::remove_file(&object).unwrap();
    works(&Command::new("mkfifo").arg(&object).output().await.unwrap());
    // Without this Git writes every 5 seconds, and ends when nobody reads.
    git_run(&setup.space, &["config", "uploadpack.keepAlive", "0"]).unwrap();

    let client = setup.ask_for_main().await;
    let packs = |command: &String| command.starts_with("git pack-objects");
    wait_until(Duration::from_secs(10), || {
        setup.running_git().iter().any(packs)
    })
    .await;
    drop(client);
    wait_until(Duration::from_secs(5), || setup.running_git().is_empty()).await;
}

#[tokio::test]
async fn a_request_that_is_slow_or_too_large_is_refused_before_git_starts() {
    let setup = Setup::new().await;
    let line = format!("POST /git/{}/git-upload-pack", setup.space_id);
    let mut slow = setup.open(&line, "Content-Length: 1000\r\n").await;
    slow.write_all(b"0032want").await.unwrap();
    setup.hub.arms().await;
    pass(61).await;
    let mut said = vec![0; 12];
    slow.read_exact(&mut said).await.unwrap();
    assert_eq!(said, b"HTTP/1.1 408");

    let mut endless = setup.open(&line, "Transfer-Encoding: chunked\r\n").await;
    let piece = [b"10000\r\n", &[b'0'; 0x10000][..], b"\r\n"].concat();
    for _ in 0..17 {
        endless.write_all(&piece).await.unwrap();
    }
    endless.read_exact(&mut said).await.unwrap();
    assert_eq!(said, b"HTTP/1.1 413");
}
