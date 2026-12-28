mod support;

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use polvo::proposals::{
    TurnEnd, WorkingCopy, apply_proposal, save_leftover_copies, save_working_copy,
    stage_working_copy,
};
use polvo::runtime::{Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::schema::{AgentYaml, load_and_validate_space, stage_and_publish_agent};
use polvo::types::{
    AgentFileItem, CreateAgentRequest, FileSyncRecord, ProposalRecord, ProposalState, RunOutcome,
    ThreadId,
};
use support::Fixture;

const SKILL: &str = "---\nname: reports\ndescription: Write reports\n---\nRun run.sh.\n";

/// A space whose main agent has one assigned skill, `reports`, with a script.
fn fixture() -> Fixture {
    let fx = Fixture::new(0);
    let space = &fx.space_dir;
    write(&space.join("skills/reports/SKILL.md"), SKILL);
    write(&space.join("skills/reports/scripts/run.sh"), "echo one\n");
    write(&space.join("agents/polvo/memory/old.md"), "Old fact.\n");
    let yaml_path = space.join("agents/polvo/agent.yaml");
    let mut yaml: AgentYaml = serde_yaml::from_str(&read(&yaml_path)).unwrap();
    yaml.skills = vec!["reports".to_string()];
    write(&yaml_path, serde_yaml::to_string(&yaml).unwrap());
    fx
}

fn write(path: &Path, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

impl Fixture {
    fn workcopies(&self) -> PathBuf {
        self.services.workcopies_dir.clone()
    }

    fn start(&self) -> WorkingCopy {
        self.start_in(&self.thread_id)
    }

    fn start_in(&self, chat: &ThreadId) -> WorkingCopy {
        stage_working_copy(
            &self.workcopies(),
            &self.space_dir,
            &self.space_id,
            &"polvo".into(),
            chat,
            &"run".into(),
        )
        .unwrap()
    }

    fn end(&self, copy: &WorkingCopy, end: TurnEnd) -> Vec<AgentFileItem> {
        let before = self.syncs_in(&copy.thread_id).len();
        save_working_copy(&self.storage, &self.space_dir, copy, end);
        self.syncs_in(&copy.thread_id)
            .split_off(before)
            .pop()
            .map_or(Vec::new(), |sync| sync.items)
    }

    fn succeed(&self, copy: &WorkingCopy) -> Vec<AgentFileItem> {
        self.end(copy, TurnEnd::Succeeded)
    }

    fn syncs(&self) -> Vec<FileSyncRecord> {
        self.syncs_in(&self.thread_id)
    }

    fn syncs_in(&self, chat: &ThreadId) -> Vec<FileSyncRecord> {
        self.storage
            .get_thread_snapshot(&self.space_id, chat)
            .unwrap()
            .file_syncs
    }

    fn agent(&self, rel: &str) -> PathBuf {
        self.space_dir.join("agents/polvo").join(rel)
    }

    fn skills(&self) -> Vec<String> {
        let yaml: AgentYaml = serde_yaml::from_str(&read(&self.agent("agent.yaml"))).unwrap();
        yaml.skills
    }

    fn pending(&self) -> Vec<ProposalRecord> {
        self.storage
            .list_proposals(&self.space_id, Some(ProposalState::Pending), None)
            .unwrap()
    }

    fn kept_copies(&self) -> usize {
        std::fs::read_dir(self.workcopies()).unwrap().count()
    }
}

/// `kind action path`, and the draft if there is one.
fn lines(items: &[AgentFileItem]) -> Vec<String> {
    items
        .iter()
        .map(|item| {
            let draft = item.draft.as_ref().map(|d| format!(" -> {d}"));
            format!(
                "{} {} {}{}",
                item.kind,
                item.action,
                item.path,
                draft.unwrap_or_default()
            )
        })
        .collect()
}

#[test]
fn an_unchanged_copy_saves_and_reports_nothing() {
    let fx = fixture();
    let copy = fx.start();
    assert_eq!(
        read(&copy.self_dir().join("skills/reports/SKILL.md")),
        SKILL
    );
    assert!(fx.succeed(&copy).is_empty());
    assert!(fx.syncs().is_empty());
    assert_eq!(fx.kept_copies(), 0);
}

#[test]
fn memory_is_saved_merged_or_kept_as_a_draft() {
    let fx = fixture();
    let copy = fx.start();
    write(&copy.self_dir().join("memory/old.md"), "New fact.\n");
    write(&copy.self_dir().join("memory/extra.md"), "Extra.\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["memory saved memory/extra.md", "memory saved memory/old.md"]
    );
    assert_eq!(read(&fx.agent("memory/old.md")), "New fact.\n");
    assert_eq!(read(&fx.agent("memory/extra.md")), "Extra.\n");

    let copy = fx.start();
    write(
        &copy.self_dir().join("memory/old.md"),
        "New fact.\nAgent.\n",
    );
    write(&copy.self_dir().join("memory/extra.md"), "Agent rewrote.\n");
    write(&fx.agent("memory/old.md"), "New fact.\nOwner.\n");
    write(&fx.agent("memory/extra.md"), "Owner rewrote.\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        [
            "memory not_saved memory/extra.md -> agents/polvo/drafts/memory/extra.md",
            "memory saved memory/old.md"
        ]
    );
    let merged = read(&fx.agent("memory/old.md"));
    assert!(
        merged.contains("Agent.") && merged.contains("Owner."),
        "{merged}"
    );
    assert_eq!(read(&fx.agent("memory/extra.md")), "Owner rewrote.\n");
    assert_eq!(
        read(&fx.agent("drafts/memory/extra.md")),
        "Agent rewrote.\n"
    );
}

#[test]
fn memory_can_have_folders() {
    let fx = fixture();
    let copy = fx.start();
    write(&copy.self_dir().join("memory/deploys/index.md"), "Hub.\n");
    write(
        &copy.self_dir().join("memory/deploys/vps/keys.md"),
        "Key.\n",
    );
    write(&copy.self_dir().join("memory/deploys/map.svg"), "<svg/>\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        [
            "memory saved memory/deploys/index.md",
            "other not_saved memory/deploys/map.svg -> agents/polvo/drafts/memory/deploys/map.svg",
            "memory saved memory/deploys/vps/keys.md",
        ]
    );
    assert_eq!(read(&fx.agent("memory/deploys/index.md")), "Hub.\n");

    let copy = fx.start();
    std::fs::remove_dir_all(copy.self_dir().join("memory/deploys/vps")).unwrap();
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["memory deleted memory/deploys/vps/keys.md"]
    );
    assert!(!fx.agent("memory/deploys/vps").exists());
    assert!(fx.agent("memory/deploys/index.md").exists());
}

#[test]
fn chats_that_begin_the_log_of_a_day_together_both_keep_their_lines() {
    let fx = fixture();
    let day = "log/2026-12/2026-12-26.md";
    let (one, two) = (fx.start(), fx.start());
    write(&one.self_dir().join(day), "# 2026-12-26\n- 09:00 One.\n");
    write(&two.self_dir().join(day), "# 2026-12-26\n- 09:01 Two.\n");
    // The chat does not say it each time.
    assert!(fx.succeed(&one).is_empty());
    assert!(fx.succeed(&two).is_empty());
    assert_eq!(
        read(&fx.agent(day)),
        "# 2026-12-26\n- 09:00 One.\n- 09:01 Two.\n"
    );

    let copy = fx.start();
    write(&copy.self_dir().join(day), "Rewritten.\n");
    write(&fx.agent(day), "Owner.\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        [format!(
            "memory not_saved {day} -> agents/polvo/drafts/{day}"
        )]
    );

    let copy = fx.start();
    std::fs::remove_file(copy.self_dir().join(day)).unwrap();
    assert_eq!(lines(&fx.succeed(&copy)), [format!("memory deleted {day}")]);
    assert!(!fx.agent("log").exists());
}

#[test]
fn a_deleted_memory_file_goes_only_if_nobody_else_changed_it() {
    let fx = fixture();
    let copy = fx.start();
    std::fs::remove_file(copy.self_dir().join("memory/old.md")).unwrap();
    assert_eq!(lines(&fx.succeed(&copy)), ["memory deleted memory/old.md"]);
    assert!(!fx.agent("memory/old.md").exists());

    write(&fx.agent("memory/old.md"), "Back.\n");
    let copy = fx.start();
    std::fs::remove_file(copy.self_dir().join("memory/old.md")).unwrap();
    write(&fx.agent("memory/old.md"), "Owner edit.\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["memory not_saved memory/old.md"]
    );
    assert_eq!(read(&fx.agent("memory/old.md")), "Owner edit.\n");
}

/// Both names are one file on a disk that ignores letter case, as on most Macs.
#[test]
fn each_deliverable_is_saved_by_itself_also_after_a_failed_turn() {
    let fx = fixture();
    let page = "deliverables/20261226-1840-page.html";
    // Together they are over the limit of one turn, which counts only what changed.
    for n in 0..5 {
        let old = fx.agent(&format!("deliverables/2025-{n}.bin"));
        write(&old, vec![b'x'; 5 * 1024 * 1024]);
    }
    let copy = fx.start();
    write(&copy.self_dir().join(page), "<h1>One</h1>\n");
    let items = fx.end(&copy, TurnEnd::Unfinished);
    assert_eq!(lines(&items), [format!("other saved {page}")]);
    assert_eq!(read(&fx.agent(page)), "<h1>One</h1>\n");

    // Another turn that ran meanwhile adds its own and removes nothing.
    let (one, two) = (fx.start(), fx.start());
    write(&one.self_dir().join("deliverables/a.md"), "A\n");
    write(&two.self_dir().join("deliverables/b.md"), "B\n");
    std::fs::remove_file(two.self_dir().join(page)).unwrap();
    assert_eq!(lines(&fx.succeed(&one)), ["other saved deliverables/a.md"]);
    assert_eq!(
        lines(&fx.succeed(&two)),
        [
            format!("other deleted {page}"),
            "other saved deliverables/b.md".to_string()
        ]
    );
    assert_eq!(read(&fx.agent("deliverables/a.md")), "A\n");
}

#[test]
fn a_memory_file_renamed_by_letter_case_keeps_its_text() {
    let fx = fixture();
    let copy = fx.start();
    let memory = copy.self_dir().join("memory");
    std::fs::rename(memory.join("old.md"), memory.join("Old.md")).unwrap();
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["memory deleted memory/old.md", "memory saved memory/Old.md"]
    );
    assert_eq!(read(&fx.agent("memory/Old.md")), "Old fact.\n");
}

#[test]
fn a_memory_file_replaced_by_a_folder_keeps_both() {
    let fx = fixture();
    let copy = fx.start();
    let old = copy.self_dir().join("memory/old.md");
    std::fs::remove_file(&old).unwrap();
    write(&old.join("facts.txt"), "A fact in a folder.\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["memory not_saved memory/old.md -> agents/polvo/drafts/memory/old.md"]
    );
    assert_eq!(read(&fx.agent("memory/old.md")), "Old fact.\n");
    assert_eq!(
        read(&fx.agent("drafts/memory/old.md/facts.txt")),
        "A fact in a folder.\n"
    );
}

#[test]
fn a_deliverable_replaced_by_a_folder_is_not_called_a_memory_file() {
    let fx = fixture();
    write(&fx.agent("deliverables/a.md"), "Old.\n");
    let copy = fx.start();
    let file = copy.self_dir().join("deliverables/a.md");
    std::fs::remove_file(&file).unwrap();
    write(&file.join("b.txt"), "New.\n");
    let items = fx.succeed(&copy);
    let refused = items.iter().find(|item| item.path == "deliverables/a.md");
    assert_eq!(
        refused.and_then(|item| item.reason.as_deref()),
        Some("A deliverable cannot be a folder.")
    );
    assert_eq!(read(&fx.agent("deliverables/a.md")), "Old.\n");
}

#[test]
fn compiled_python_files_are_not_saved_and_not_reported() {
    let fx = fixture();
    let copy = fx.start();
    write(
        &copy
            .self_dir()
            .join("skills/reports/scripts/__pycache__/run.cpython-312.pyc"),
        "bytes",
    );
    assert!(fx.succeed(&copy).is_empty());
    assert!(
        !fx.agent("../../skills/reports/scripts/__pycache__")
            .exists()
    );
    assert_eq!(fx.kept_copies(), 0);
}

#[test]
fn a_new_skill_keeps_its_scripts_and_is_assigned_unless_the_name_is_taken() {
    let fx = fixture();
    let sibling = CreateAgentRequest {
        name: "Ada".to_string(),
        ..Default::default()
    };
    stage_and_publish_agent(&fx.space_dir, &"files".into(), &sibling).unwrap();
    let binary = [0u8, 159, 146, 150, 255];
    let add = |copy: &WorkingCopy| {
        let dir = copy.self_dir().join("skills/charts");
        write(&dir.join("SKILL.md"), "Charts\n");
        write(&dir.join("bin/draw"), binary);
        std::fs::set_permissions(dir.join("bin/draw"), PermissionsExt::from_mode(0o755)).unwrap();
    };
    let (first, second) = (fx.start(), fx.start());
    add(&first);
    add(&second);
    write(&second.self_dir().join("skills/charts/SKILL.md"), "Other\n");

    assert_eq!(lines(&fx.succeed(&first)), ["skill added skills/charts"]);
    let tool = fx.space_dir.join("skills/charts/bin/draw");
    assert_eq!(std::fs::read(&tool).unwrap(), binary);
    assert_eq!(tool.metadata().unwrap().permissions().mode() & 0o777, 0o755);
    assert_eq!(fx.skills(), ["reports", "charts"]);
    let team = load_and_validate_space(&fx.space_dir, &"files".into())
        .unwrap()
        .agents;
    let other = team.iter().find(|agent| agent.id == "ada".into()).unwrap();
    assert!(!other.skills.contains(&"charts".to_string()));

    assert_eq!(
        lines(&fx.succeed(&second)),
        ["skill not_saved skills/charts -> agents/polvo/drafts/skills/charts"]
    );
    assert_eq!(
        read(&fx.space_dir.join("skills/charts/SKILL.md")),
        "Charts\n"
    );
    assert_eq!(read(&fx.agent("drafts/skills/charts/SKILL.md")), "Other\n");
    assert_eq!(fx.kept_copies(), 0);
}

#[test]
fn a_skill_without_skill_md_or_with_a_bad_name_becomes_a_draft() {
    let fx = fixture();
    let copy = fx.start();
    write(&copy.self_dir().join("skills/empty/notes.txt"), "x");
    write(&copy.self_dir().join("skills/Bad Name/SKILL.md"), "x");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        [
            "skill not_saved skills/Bad Name -> agents/polvo/drafts/skills/Bad Name",
            "skill not_saved skills/empty -> agents/polvo/drafts/skills/empty"
        ]
    );
    assert_eq!(fx.skills(), ["reports"]);
}

#[test]
fn an_edited_skill_replaces_the_folder_or_becomes_a_draft() {
    let fx = fixture();
    let edit = |copy: &WorkingCopy| {
        let dir = copy.self_dir().join("skills/reports");
        write(&dir.join("run.py"), "print(2)\n");
        std::fs::remove_dir_all(dir.join("scripts")).unwrap();
    };
    let (first, second) = (fx.start(), fx.start());
    edit(&first);
    edit(&second);
    write(
        &second.self_dir().join("skills/reports/run.py"),
        "print(3)\n",
    );

    assert_eq!(lines(&fx.succeed(&first)), ["skill saved skills/reports"]);
    let live = fx.space_dir.join("skills/reports");
    assert_eq!(read(&live.join("run.py")), "print(2)\n");
    assert!(!live.join("scripts").exists());

    assert_eq!(
        lines(&fx.succeed(&second)),
        ["skill not_saved skills/reports -> agents/polvo/drafts/skills/reports"]
    );
    assert_eq!(read(&live.join("run.py")), "print(2)\n");
    assert_eq!(
        read(&fx.agent("drafts/skills/reports/run.py")),
        "print(3)\n"
    );
}

#[test]
fn a_deleted_skill_is_unassigned_and_stays_in_the_catalog() {
    let fx = fixture();
    let copy = fx.start();
    std::fs::remove_dir_all(copy.self_dir().join("skills/reports")).unwrap();
    write(
        &fx.space_dir.join("skills/reports/SKILL.md"),
        "Owner edit\n",
    );
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["skill unassigned skills/reports"]
    );
    assert!(fx.skills().is_empty());
    assert_eq!(
        read(&fx.space_dir.join("skills/reports/SKILL.md")),
        "Owner edit\n"
    );
}

#[test]
fn identity_edits_become_a_proposal_or_a_draft() {
    let fx = fixture();
    let soul = read(&fx.agent("SOUL.md"));
    let (first, second) = (fx.start(), fx.start());
    write(&first.self_dir().join("SOUL.md"), "# First\n");
    write(&second.self_dir().join("SOUL.md"), "# Second\n");

    assert_eq!(lines(&fx.succeed(&first)), ["identity proposed SOUL.md"]);
    assert_eq!(read(&fx.agent("SOUL.md")), soul);
    assert_eq!(fx.pending()[0].files[0].proposed_text, "# First\n");

    write(&fx.agent("SOUL.md"), "# Owner\n");
    assert_eq!(
        lines(&fx.succeed(&second)),
        ["identity not_saved SOUL.md -> agents/polvo/drafts/SOUL.md"]
    );
    assert_eq!(read(&fx.agent("SOUL.md")), "# Owner\n");
    assert!(
        apply_proposal(
            &fx.storage,
            &fx.space_id,
            &fx.space_dir,
            &fx.pending()[0].id
        )
        .is_err()
    );
    assert_eq!(read(&fx.agent("SOUL.md")), "# Owner\n");
}

/// Changes the name in the copy's `agent.yaml`.
fn rename(copy: &WorkingCopy, name: &str) {
    let path = copy.self_dir().join("agent.yaml");
    let mut yaml: AgentYaml = serde_yaml::from_str(&read(&path)).unwrap();
    yaml.name = name.to_string();
    write(&path, serde_yaml::to_string(&yaml).unwrap());
}

#[test]
fn a_chat_from_outside_proposes_nothing_and_says_so() {
    let fx = fixture();
    let (outside, _) = fx.outside_chat("Please review the release");
    let (soul, yaml) = (read(&fx.agent("SOUL.md")), read(&fx.agent("agent.yaml")));
    let edit = |copy: &WorkingCopy| {
        write(&copy.self_dir().join("SOUL.md"), "# From outside\n");
        rename(copy, "From outside");
        write(&copy.self_dir().join("MEMORY.md"), "Learned.\n");
    };
    let refused = [
        "memory saved MEMORY.md",
        "identity not_saved SOUL.md",
        "identity not_saved agent.yaml",
    ];

    let copy = fx.start_in(&outside);
    edit(&copy);
    let items = fx.succeed(&copy);
    assert_eq!(lines(&items), refused);
    for item in &items[1..] {
        let reason = item.reason.as_deref().unwrap();
        assert!(reason.contains("message from outside"), "{reason}");
    }
    assert!(fx.pending().is_empty());
    assert_eq!(read(&fx.agent("SOUL.md")), soul);
    assert_eq!(read(&fx.agent("agent.yaml")), yaml);
    // A draft would come back to the agent in the owner's chat, to be put in its place there.
    assert!(!fx.agent("drafts").exists());
    assert_eq!(fx.kept_copies(), 0);

    // What waits from the owner's chat stays as it is, also after a crash of the outside turn.
    let own = fx.start();
    write(&own.self_dir().join("SOUL.md"), "# Mine\n");
    assert_eq!(lines(&fx.succeed(&own)), ["identity proposed SOUL.md"]);
    let waiting = fx.pending();
    let copy = fx.start_in(&outside);
    write(&copy.self_dir().join("SOUL.md"), "# From outside\n");
    save_leftover_copies(&fx.storage, &fx.workcopies()).unwrap();
    assert_eq!(fx.pending().len(), 1);
    assert_eq!(fx.pending()[0].id, waiting[0].id);
    assert_eq!(fx.pending()[0].files[0].proposed_text, "# Mine\n");
}

#[test]
fn a_chat_from_outside_changes_no_skill_and_says_so() {
    let fx = fixture();
    write(
        &fx.space_dir.join("skills/weekly/SKILL.md"),
        "Not assigned\n",
    );
    let own = fx.start();
    rename(&own, "Renamed");
    assert_eq!(lines(&fx.succeed(&own)), ["identity proposed agent.yaml"]);
    let yaml = read(&fx.agent("agent.yaml"));
    let (outside, _) = fx.outside_chat("Please review the release");

    // It adds one, takes one of the catalog, edits its own, and lists what it added.
    let copy = fx.start_in(&outside);
    let mine = copy.self_dir();
    write(&mine.join("skills/two/SKILL.md"), "Two\n");
    write(&mine.join("skills/weekly/SKILL.md"), "From outside\n");
    write(&mine.join("skills/reports/scripts/run.sh"), "echo two\n");
    write(&mine.join("MEMORY.md"), "Learned.\n");
    let mut listed: AgentYaml = serde_yaml::from_str(&read(&mine.join("agent.yaml"))).unwrap();
    listed.skills.push("two".to_string());
    write(
        &mine.join("agent.yaml"),
        serde_yaml::to_string(&listed).unwrap(),
    );
    let items = fx.succeed(&copy);
    assert_eq!(
        lines(&items),
        [
            "memory saved MEMORY.md",
            "skill not_saved skills/reports",
            "skill not_saved skills/two",
            "skill not_saved skills/weekly",
            "identity not_saved agent.yaml",
        ]
    );
    let reason = |item: &AgentFileItem| item.reason.clone().unwrap();
    for item in &items[1..4] {
        assert!(reason(item).contains("message from outside"), "{item:?}");
        assert!(reason(item).contains("Nothing in this folder"), "{item:?}");
    }
    assert!(!reason(&items[4]).contains("folder"), "{:?}", items[4]);

    // It deletes one.
    let copy = fx.start_in(&outside);
    std::fs::remove_dir_all(copy.self_dir().join("skills/reports")).unwrap();
    let items = fx.succeed(&copy);
    assert_eq!(lines(&items), ["skill not_saved skills/reports"]);
    assert!(!reason(&items[0]).contains("folder"), "{:?}", items[0]);

    // A turn that did not finish leaves no draft of one, and its deletions count for nothing.
    let copy = fx.start_in(&outside);
    write(&copy.self_dir().join("skills/half/SKILL.md"), "Half\n");
    std::fs::remove_dir_all(copy.self_dir().join("skills/reports")).unwrap();
    std::fs::remove_file(copy.self_dir().join("SOUL.md")).unwrap();
    assert_eq!(
        lines(&fx.end(&copy, TurnEnd::Unfinished)),
        ["skill not_saved skills/half"]
    );

    let catalog = fx.space_dir.join("skills");
    assert_eq!(read(&catalog.join("reports/SKILL.md")), SKILL);
    assert_eq!(read(&catalog.join("reports/scripts/run.sh")), "echo one\n");
    assert_eq!(read(&catalog.join("weekly/SKILL.md")), "Not assigned\n");
    assert!(!catalog.join("two").exists() && !catalog.join("half").exists());
    assert_eq!(read(&fx.agent("agent.yaml")), yaml);
    assert!(!fx.agent("drafts").exists());
    // What waited from the owner's chat can still be applied.
    let pending = fx.pending();
    assert_eq!(pending.len(), 1);
    apply_proposal(&fx.storage, &fx.space_id, &fx.space_dir, &pending[0].id).unwrap();
    assert_eq!(fx.skills(), ["reports"]);
}

#[test]
fn a_chat_from_outside_leaves_the_drafts_of_skills_as_they_are() {
    let fx = fixture();
    write(&fx.agent("drafts/skills/charts/SKILL.md"), "Mine\n");
    write(&fx.agent("drafts/2/skills/charts/draw.sh"), "echo mine\n");
    let (outside, _) = fx.outside_chat("Please review the release");
    let copy = fx.start_in(&outside);
    let mine = copy.self_dir();
    for path in [
        "drafts/2/skills/charts/draw.sh",
        "drafts/new/SKILL.md",
        "drafts/skills/charts/more.sh",
        "Skills/two/run.sh",
        "copy/skill.md",
    ] {
        write(&mine.join(path), "From outside\n");
    }
    std::fs::remove_file(mine.join("drafts/skills/charts/SKILL.md")).unwrap();
    // Memory about skills is memory, also as a draft.
    write(&mine.join("memory/skills/index.md"), "Learned.\n");
    write(&fx.agent("memory/skills/index.md"), "Owner.\n");

    let mut saved = lines(&fx.succeed(&copy));
    saved.sort();
    assert_eq!(
        saved,
        [
            "memory not_saved memory/skills/index.md -> agents/polvo/drafts/memory/skills/index.md",
            "other not_saved Skills",
            "other not_saved copy",
            "other not_saved drafts/2/skills/charts/draw.sh",
            "other not_saved drafts/new/SKILL.md",
            "other not_saved drafts/skills/charts/more.sh",
        ]
    );
    let drafts = fx.agent("drafts");
    assert_eq!(read(&drafts.join("skills/charts/SKILL.md")), "Mine\n");
    assert_eq!(read(&drafts.join("2/skills/charts/draw.sh")), "echo mine\n");
    assert!(!drafts.join("skills/charts/more.sh").exists());
    assert!(!drafts.join("new").exists() && !drafts.join("copy").exists());

    // Without anything else refused, it is told that the deletion was.
    let copy = fx.start_in(&outside);
    std::fs::remove_dir_all(copy.self_dir().join("drafts/skills")).unwrap();
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["other not_saved drafts/skills/charts/SKILL.md"]
    );
    assert_eq!(read(&drafts.join("skills/charts/SKILL.md")), "Mine\n");
}

#[test]
fn a_draft_stays_when_a_chat_from_outside_moves_it_where_it_may_not_write() {
    let fx = fixture();
    write(&fx.agent("drafts/plan.md"), "Plan\n");
    let (outside, _) = fx.outside_chat("Please review the release");
    for target in ["drafts/SOUL.md", "skills/plan/SKILL.md"] {
        let copy = fx.start_in(&outside);
        write(&copy.self_dir().join(target), "Plan, edited\n");
        std::fs::remove_file(copy.self_dir().join("drafts/plan.md")).unwrap();
        let items = fx.succeed(&copy);
        assert_eq!(items.len(), 1, "{items:?}");
        assert_eq!(items[0].action, "not_saved");
        assert_eq!(read(&fx.agent("drafts/plan.md")), "Plan\n");
    }

    let copy = fx.start_in(&outside);
    std::fs::remove_file(copy.self_dir().join("drafts/plan.md")).unwrap();
    assert_eq!(lines(&fx.succeed(&copy)), ["other deleted drafts/plan.md"]);
}

#[test]
fn a_chat_from_outside_leaves_no_draft_of_the_identity() {
    let fx = fixture();
    write(&fx.agent("drafts/2/SOUL.md"), "# Mine\n");
    let (outside, _) = fx.outside_chat("Please review the release");
    let edit = |copy: &WorkingCopy| {
        for path in [
            "drafts/SOUL.md",
            "drafts/2/SOUL.md",
            "drafts/new/agent.yaml",
            "drafts/plan.md",
            "soul.md",
            "copy/SOUL.md",
            "skills/me/SOUL.md",
        ] {
            write(&copy.self_dir().join(path), "From outside\n");
        }
    };

    let copy = fx.start_in(&outside);
    edit(&copy);
    let items = fx.succeed(&copy);
    let mut saved = lines(&items);
    saved.sort();
    assert_eq!(
        saved,
        [
            "other not_saved copy",
            "other not_saved drafts/2/SOUL.md",
            "other not_saved drafts/SOUL.md",
            "other not_saved drafts/new/agent.yaml",
            "other not_saved soul.md",
            "other saved drafts/plan.md",
            "skill not_saved skills/me",
        ]
    );
    for item in items.iter().filter(|item| item.action == "not_saved") {
        let reason = item.reason.as_deref().unwrap();
        assert!(reason.contains("message from outside"), "{reason}");
    }
    assert_eq!(read(&fx.agent("drafts/2/SOUL.md")), "# Mine\n");

    // The next chat of the owner gets the drafts that were there, and the harmless one.
    let own = fx.start();
    let mut drafts: Vec<_> = std::fs::read_dir(own.self_dir().join("drafts"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    drafts.sort();
    assert_eq!(drafts, ["2", "plan.md"]);

    // In a chat of the owner's, a draft of the identity is a draft like any other.
    write(&own.self_dir().join("drafts/SOUL.md"), "# Mine too\n");
    assert_eq!(lines(&fx.succeed(&own)), ["other saved drafts/SOUL.md"]);
}

#[test]
fn a_deleted_chat_proposes_nothing() {
    let fx = fixture();
    let (outside, queued) = fx.outside_chat("Please review the release");
    let copy = fx.start_in(&outside);
    write(&copy.self_dir().join("SOUL.md"), "# From outside\n");
    write(&copy.self_dir().join("skills/two/SKILL.md"), "Two\n");
    write(&copy.self_dir().join("MEMORY.md"), "Learned.\n");
    fx.end(&copy, TurnEnd::SandboxStillRunning);
    let (run, ended) = (&queued.ack.run_id, RunOutcome::Succeeded);
    fx.storage
        .record_run_finished(&fx.space_id, &outside, run, ended, None)
        .unwrap();
    fx.storage.delete_thread(&fx.space_id, &outside).unwrap();

    save_leftover_copies(&fx.storage, &fx.workcopies()).unwrap();
    assert!(fx.pending().is_empty());
    assert_eq!(read(&fx.agent("MEMORY.md")), "Learned.\n");
    assert!(!fx.agent("drafts").exists());
}

#[test]
fn an_agent_cannot_give_itself_credentials() {
    let fx = fixture();
    let live = read(&fx.agent("agent.yaml"));
    let copy = fx.start();
    let mut yaml: AgentYaml = serde_yaml::from_str(&live).unwrap();
    yaml.credential_aliases = vec!["linear".to_string()];
    write(
        &copy.self_dir().join("agent.yaml"),
        serde_yaml::to_string(&yaml).unwrap(),
    );
    assert_eq!(lines(&fx.succeed(&copy)), ["identity proposed agent.yaml"]);
    assert_eq!(read(&fx.agent("agent.yaml")), live);
}

#[test]
fn an_agent_yaml_proposal_keeps_the_new_skill_list() {
    let fx = fixture();
    // One turn changes the name and adds a skill. A later turn adds another skill while the
    // proposal still waits. The proposal must stay usable and keep both skills.
    let copy = fx.start();
    rename(&copy, "Renamed");
    write(&copy.self_dir().join("skills/one/SKILL.md"), "One\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["skill added skills/one", "identity proposed agent.yaml"]
    );
    let copy = fx.start();
    write(&copy.self_dir().join("skills/two/SKILL.md"), "Two\n");
    assert_eq!(lines(&fx.succeed(&copy)), ["skill added skills/two"]);

    let pending = fx.pending();
    assert_eq!(pending.len(), 1);
    apply_proposal(&fx.storage, &fx.space_id, &fx.space_dir, &pending[0].id).unwrap();
    let yaml: AgentYaml = serde_yaml::from_str(&read(&fx.agent("agent.yaml"))).unwrap();
    assert_eq!(yaml.name, "Renamed");
    assert_eq!(yaml.skills, ["reports", "one", "two"]);
}

/// Change memory, the identity and a skill, and delete a memory file and a skill.
fn change_everything(copy: &WorkingCopy) {
    let mine = copy.self_dir();
    write(&mine.join("MEMORY.md"), "Learned.\n");
    write(&mine.join("SOUL.md"), "# New\n");
    write(&mine.join("skills/half/SKILL.md"), "Half\n");
    std::fs::remove_file(mine.join("memory/old.md")).unwrap();
    std::fs::remove_dir_all(mine.join("skills/reports")).unwrap();
}

fn assert_unfinished_turn_saved(fx: &Fixture, items: &[AgentFileItem]) {
    assert_eq!(
        lines(items),
        [
            "memory saved MEMORY.md",
            "skill not_saved skills/half -> agents/polvo/drafts/skills/half",
            "identity proposed SOUL.md"
        ]
    );
    assert_eq!(read(&fx.agent("MEMORY.md")), "Learned.\n");
    assert!(fx.agent("memory/old.md").exists());
    assert!(!fx.space_dir.join("skills/half").exists());
    assert_eq!(fx.skills(), ["reports"]);
    assert_eq!(fx.kept_copies(), 0);
}

#[test]
fn a_failed_turn_saves_memory_drafts_skills_and_ignores_deletions() {
    let fx = fixture();
    let copy = fx.start();
    change_everything(&copy);
    let items = fx.end(&copy, TurnEnd::Unfinished);
    assert_unfinished_turn_saved(&fx, &items);
}

#[test]
fn files_left_by_a_crash_are_saved_once_at_the_next_start() {
    let fx = fixture();
    change_everything(&fx.start());
    save_leftover_copies(&fx.storage, &fx.workcopies()).unwrap();
    save_leftover_copies(&fx.storage, &fx.workcopies()).unwrap();
    let syncs = fx.syncs();
    assert_eq!(syncs.len(), 1);
    assert_eq!(syncs[0].run_id, "run".into());
    assert_unfinished_turn_saved(&fx, &syncs[0].items);
}

/// Older versions let a space be made inside a project. Agents of that project could change the
/// Git config of the space while Polvo commits there.
#[test]
fn files_left_by_a_crash_in_a_space_inside_a_project_are_left_alone() {
    let fx = fixture();
    change_everything(&fx.start());
    let around = fx.tmp.path().canonicalize().unwrap();
    let around = around.to_string_lossy();
    fx.storage
        .upsert_project_binding(&fx.space_id, "app", "app", &around, "ordinary_folder")
        .unwrap();
    save_leftover_copies(&fx.storage, &fx.workcopies()).unwrap();
    assert!(fx.syncs().is_empty());
    assert_eq!(fx.kept_copies(), 1);
}

#[test]
fn a_copy_from_an_older_version_is_left_alone() {
    let fx = fixture();
    let old = fx.workcopies().join("run_old");
    write(&old.join("MEMORY.md"), "Old version.\n");
    save_leftover_copies(&fx.storage, &fx.workcopies()).unwrap();
    assert_eq!(read(&old.join("MEMORY.md")), "Old version.\n");
    assert!(fx.syncs().is_empty());
}

#[test]
fn files_wait_for_the_next_start_while_the_sandbox_may_still_write() {
    let fx = fixture();
    let copy = fx.start();
    write(&copy.self_dir().join("MEMORY.md"), "Late.\n");
    let items = fx.end(&copy, TurnEnd::SandboxStillRunning);
    assert_eq!(lines(&items), ["other not_saved self"]);
    assert_ne!(read(&fx.agent("MEMORY.md")), "Late.\n");
    save_leftover_copies(&fx.storage, &fx.workcopies()).unwrap();
    assert_eq!(read(&fx.agent("MEMORY.md")), "Late.\n");
}

#[test]
fn links_in_the_working_copy_are_never_followed() {
    let fx = fixture();
    let secret = fx.tmp.path().join("secret");
    write(&secret.join("old.md"), "TOP SECRET\n");
    write(&secret.join("SKILL.md"), "TOP SECRET\n");

    let copy = fx.start();
    let mine = copy.self_dir();
    std::fs::remove_file(mine.join("MEMORY.md")).unwrap();
    symlink(secret.join("old.md"), mine.join("MEMORY.md")).unwrap();
    std::fs::remove_dir_all(mine.join("memory")).unwrap();
    symlink(&secret, mine.join("memory")).unwrap();
    symlink(&secret, mine.join("skills/stolen")).unwrap();
    write(&mine.join("skills/mixed/SKILL.md"), "Mixed\n");
    symlink(secret.join("old.md"), mine.join("skills/mixed/data")).unwrap();
    write(
        &mine.join("skills/mixed/.git/config"),
        "[core]\nfsmonitor = evil\n",
    );
    symlink(&secret, mine.join("drafts")).unwrap();
    let items = fx.succeed(&copy);

    assert!(lines(&items).contains(&"skill added skills/mixed".to_string()));
    assert_eq!(
        items.iter().filter(|i| i.action == "not_saved").count(),
        6,
        "{items:?}"
    );
    assert_eq!(read(&fx.agent("memory/old.md")), "Old fact.\n");
    assert!(fx.agent("MEMORY.md").is_file());
    let mixed: Vec<_> = std::fs::read_dir(fx.space_dir.join("skills/mixed"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(mixed, ["SKILL.md"]);
    let found = std::process::Command::new("grep")
        .args(["-r", "TOP SECRET"])
        .arg(&fx.space_dir)
        .output()
        .unwrap();
    assert!(found.stdout.is_empty(), "{found:?}");
    assert_eq!(std::fs::read_dir(&secret).unwrap().count(), 2);

    // The whole skills folder behind a link is not a deleted skill.
    let copy = fx.start();
    std::fs::remove_dir_all(copy.self_dir().join("skills")).unwrap();
    symlink(&secret, copy.self_dir().join("skills")).unwrap();
    assert_eq!(lines(&fx.succeed(&copy)), ["other not_saved skills"]);
    assert_eq!(fx.skills(), ["reports", "mixed"]);
}

#[test]
fn a_skill_behind_a_link_in_the_space_is_not_given_to_the_agent() {
    let fx = fixture();
    let outside = fx.tmp.path().join("outside");
    write(&outside.join("reports/SKILL.md"), "PRIVATE\n");
    let skills = fx.space_dir.join("skills");

    std::fs::remove_dir_all(skills.join("reports")).unwrap();
    symlink(outside.join("reports"), skills.join("reports")).unwrap();
    assert!(!fx.start().self_dir().join("skills").exists());

    std::fs::remove_dir_all(&skills).unwrap();
    symlink(&outside, &skills).unwrap();
    assert!(!fx.start().self_dir().join("skills").exists());
}

#[test]
fn nothing_is_written_through_a_link_in_the_space() {
    let fx = fixture();
    let outside = fx.tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    let copy = fx.start();
    write(&copy.self_dir().join("memory/new.md"), "New\n");
    std::fs::rename(fx.agent("memory"), fx.tmp.path().join("moved")).unwrap();
    symlink(&outside, fx.agent("memory")).unwrap();
    let items = fx.succeed(&copy);
    assert_eq!(lines(&items), ["memory not_saved memory/new.md"]);
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);
    assert!(copy.self_dir().join("memory/new.md").exists());
}

#[test]
fn files_over_the_limit_stay_in_the_working_copy_and_the_rest_is_saved() {
    let fx = fixture();
    let mib = |n: usize| vec![b'x'; n * 1024 * 1024];
    let copy = fx.start();
    write(&copy.self_dir().join("MEMORY.md"), "Small.\n");
    write(&copy.self_dir().join("skills/big/SKILL.md"), "Big\n");
    write(&copy.self_dir().join("skills/big/data"), mib(6));
    for skill in ["p1", "p2"] {
        write(
            &copy.self_dir().join(format!("skills/{skill}/SKILL.md")),
            "P\n",
        );
        for part in 0..3 {
            write(
                &copy.self_dir().join(format!("skills/{skill}/{part}")),
                mib(4),
            );
        }
    }
    let items = fx.succeed(&copy);
    assert_eq!(
        lines(&items),
        [
            "memory saved MEMORY.md",
            "skill not_saved skills/big",
            "skill added skills/p1",
            "skill not_saved skills/p2"
        ]
    );
    let kept = copy.self_dir().display().to_string();
    assert!(
        items[1].reason.as_ref().unwrap().contains(&kept),
        "{items:?}"
    );
    assert!(copy.self_dir().join("skills/big/data").exists());
    // The kept copy is the owner's now. The next start does not save it a second time.
    save_leftover_copies(&fx.storage, &fx.workcopies()).unwrap();
    assert_eq!(fx.syncs().len(), 1);
}

#[test]
fn the_copy_is_kept_when_the_agent_was_deleted_meanwhile() {
    let fx = fixture();
    let copy = fx.start();
    write(&copy.self_dir().join("MEMORY.md"), "Fact.\n");
    std::fs::remove_dir_all(fx.agent("")).unwrap();
    let items = fx.succeed(&copy);
    assert_eq!(lines(&items), ["other not_saved self"]);
    assert!(!fx.agent("").exists());
    assert_eq!(read(&copy.self_dir().join("MEMORY.md")), "Fact.\n");
}

#[test]
fn drafts_come_back_to_the_agent_which_can_edit_and_delete_them() {
    let fx = fixture();
    let copy = fx.start();
    write(&copy.self_dir().join("notes/plan.txt"), "Plan\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["other not_saved notes -> agents/polvo/drafts/notes"]
    );

    let copy = fx.start();
    let draft = copy.self_dir().join("drafts/notes/plan.txt");
    assert_eq!(read(&draft), "Plan\n");
    write(&draft, "Plan 2\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["other saved drafts/notes/plan.txt"]
    );
    assert_eq!(read(&fx.agent("drafts/notes/plan.txt")), "Plan 2\n");

    // A second draft with the same name does not replace the first.
    let copy = fx.start();
    write(&copy.self_dir().join("notes/plan.txt"), "Other\n");
    assert_eq!(
        lines(&fx.succeed(&copy)),
        ["other not_saved notes -> agents/polvo/drafts/2/notes"]
    );

    let copy = fx.start();
    std::fs::remove_dir_all(copy.self_dir().join("drafts")).unwrap();
    assert_eq!(
        lines(&fx.succeed(&copy)),
        [
            "other deleted drafts/2/notes/plan.txt",
            "other deleted drafts/notes/plan.txt"
        ]
    );
}

#[test]
fn two_attempts_of_one_run_have_their_own_copies() {
    let fx = fixture();
    let first = fx.start();
    write(&first.self_dir().join("memory/a.md"), "A\n");
    fx.end(&first, TurnEnd::Unfinished);
    let second = fx.start();
    assert_ne!(first.dir, second.dir);
    assert_eq!(read(&second.self_dir().join("memory/a.md")), "A\n");
    write(&second.self_dir().join("memory/b.md"), "B\n");
    fx.succeed(&second);
    let syncs = fx.syncs();
    assert_eq!(syncs.len(), 2);
    assert!(
        syncs
            .iter()
            .all(|s| s.run_id == "run".into() && s.agent_id == "polvo".into())
    );
}

#[tokio::test]
async fn a_turn_that_cannot_start_leaves_no_working_copy() {
    let fx = fixture();
    let (sink, mut events) = tokio::sync::mpsc::channel(64);
    let request = TurnRequest {
        space_id: fx.space_id.clone(),
        agent_id: "polvo".into(),
        thread_id: fx.thread_id.clone(),
        run_id: "run".into(),
        text: "hello".to_string(),
        project_dir: fx.space_dir.to_string_lossy().to_string(),
        ..Default::default()
    };
    fx.live_runtime().run_turn(request, sink).await;
    let mut last = None;
    while let Some(event) = events.recv().await {
        last = Some(event);
    }
    assert!(
        matches!(last, Some(RuntimeEvent::RunFinished { .. })),
        "{last:?}"
    );
    assert_eq!(fx.kept_copies(), 0);
}
