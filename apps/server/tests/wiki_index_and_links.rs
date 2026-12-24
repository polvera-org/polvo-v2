use std::collections::HashMap;

use polvo::wiki::{
    WikiIndexManager, apply_wiki_rename, compact_wiki_map, parse_markdown_note, preview_rename,
    resolve_links,
};
use tempfile::TempDir;

#[test]
fn wiki_space_isolation_and_rebuild_from_markdown_only() {
    let tmp = TempDir::new().unwrap();
    let idx_root = tmp.path().join("indexes");
    let mgr = WikiIndexManager::new(idx_root.clone());

    let wiki_a = tmp.path().join("space_a/wiki");
    let wiki_b = tmp.path().join("space_b/wiki");
    std::fs::create_dir_all(&wiki_a).unwrap();
    std::fs::create_dir_all(&wiki_b).unwrap();

    std::fs::write(
        wiki_a.join("alpha.md"),
        "# Alpha Architecture\n\n## Runtime\n\nSentinel phrase: quantum-platypus-delta.\n",
    )
    .unwrap();
    std::fs::write(
        wiki_b.join("beta.md"),
        "# Beta Decisions\n\n## Security\n\nSentinel phrase: obsidian-narwhal-omega.\n",
    )
    .unwrap();

    let sum_a = mgr.reindex_space(&"space_a".into(), &wiki_a).unwrap();
    let sum_b = mgr.reindex_space(&"space_b".into(), &wiki_b).unwrap();
    assert_eq!(sum_a.note_count, 1);
    assert_eq!(sum_b.note_count, 1);

    // Search phrase NOT in title returns ranked snippet with path and heading anchor
    let res_a = mgr
        .search(&"space_a".into(), &wiki_a, "quantum-platypus-delta", 5)
        .unwrap();
    assert_eq!(res_a.hits.len(), 1);
    assert_eq!(res_a.hits[0].path, "wiki/alpha.md");
    assert_eq!(res_a.hits[0].heading.as_deref(), Some("Runtime"));

    // Strict space isolation: space_a never sees space_b's sentinel
    let cross = mgr
        .search(&"space_a".into(), &wiki_a, "obsidian-narwhal-omega", 5)
        .unwrap();
    assert!(cross.hits.is_empty());

    // Erase index completely -> rebuilds cleanly from canonical Markdown alone
    std::fs::remove_dir_all(&idx_root).unwrap();
    let res_b = mgr
        .search(&"space_b".into(), &wiki_b, "obsidian-narwhal-omega", 5)
        .unwrap();
    assert_eq!(res_b.hits.len(), 1);
    assert_eq!(res_b.hits[0].path, "wiki/beta.md");
    assert_eq!(res_b.hits[0].heading.as_deref(), Some("Security"));
}

#[test]
fn wiki_backlinks_code_block_exclusion_ambiguity_and_rename_preview() {
    let tmp = TempDir::new().unwrap();
    let wiki_dir = tmp.path().join("wiki");
    std::fs::create_dir_all(wiki_dir.join("sub1")).unwrap();
    std::fs::create_dir_all(wiki_dir.join("sub2")).unwrap();

    let b_content = "# Design B\n\nTarget note content.\n";
    std::fs::write(wiki_dir.join("b.md"), b_content).unwrap();
    std::fs::write(
        wiki_dir.join("a.md"),
        "# Note A\n\nLinks to [[b|Note B]] and [design](b.md#overview).\n\n\
Also links to [[missing-note]] and [[dup]].\n\n\
Inline code `[[fake-inline]]` should be ignored.\n\n\
```markdown\n[[fake-fenced]] and [nope](b.md)\n```\n",
    )
    .unwrap();
    std::fs::write(wiki_dir.join("sub1/dup.md"), "# Dup One\n").unwrap();
    std::fs::write(wiki_dir.join("sub2/dup.md"), "# Dup Two\n").unwrap();

    let note_a = parse_markdown_note(
        "a.md",
        &std::fs::read_to_string(wiki_dir.join("a.md")).unwrap(),
    );
    // Code block & inline code links must NOT be parsed
    assert!(!note_a.links.iter().any(|l| l.raw_target.contains("fake")));

    let mgr = WikiIndexManager::new(tmp.path().join("idx"));
    let links_b = mgr.get_links(&"s1".into(), &wiki_dir, "b.md").unwrap();
    assert!(
        links_b
            .backlinks
            .iter()
            .any(|l| l.source_path == "wiki/a.md")
    );
    // B's file bytes must remain completely untouched
    assert_eq!(
        std::fs::read_to_string(wiki_dir.join("b.md")).unwrap(),
        b_content
    );

    // Check unresolved and ambiguous links on A
    let links_a = mgr.get_links(&"s1".into(), &wiki_dir, "a.md").unwrap();
    assert!(
        links_a
            .unresolved
            .iter()
            .any(|l| l.raw_target == "missing-note" && l.status == "unresolved")
    );
    assert!(
        links_a
            .unresolved
            .iter()
            .any(|l| l.raw_target == "dup" && l.status == "ambiguous" && l.resolved_path.is_none())
    );

    // Rename preview updates references cleanly
    let patches = preview_rename(&wiki_dir, "b.md", "b-renamed.md").unwrap();
    assert_eq!(patches.len(), 1);
    assert_eq!(patches[0].path, "a.md");
    assert!(patches[0].updated_text.contains("[[b-renamed|Note B]]"));
    assert!(patches[0].updated_text.contains("(b-renamed.md#overview)"));

    // Compact map works and stays a map, not a dump of note bodies
    let map = compact_wiki_map(&wiki_dir, 10).unwrap();
    assert!(map.contains("wiki/a.md"));
    assert!(map.contains("wiki/b.md"));
    assert!(!map.contains("Links to [[b|Note B]]"));

    // Direct resolve_links check
    let all = resolve_links(&[note_a]);
    assert!(!all.is_empty());
}

#[test]
fn wiki_rename_rewrites_references_and_moves_the_note() {
    let tmp = TempDir::new().unwrap();
    let space = tmp.path().join("space");
    let wiki = space.join("wiki");
    std::fs::create_dir_all(&wiki).unwrap();
    std::fs::write(wiki.join("a.md"), "See [[b|Note B]] and [B](b.md).\n").unwrap();
    std::fs::write(wiki.join("b.md"), "# Note B\n").unwrap();

    let updated = apply_wiki_rename(
        &"s1".into(),
        &space,
        &HashMap::new(),
        "b.md",
        "b-renamed.md",
    )
    .unwrap();
    assert!(updated.iter().any(|p| p == "wiki/b-renamed.md"));
    assert!(!wiki.join("b.md").exists());
    assert!(wiki.join("b-renamed.md").is_file());
    let a = std::fs::read_to_string(wiki.join("a.md")).unwrap();
    assert!(a.contains("[[b-renamed|Note B]]"));
    assert!(a.contains("(b-renamed.md)"));
}

#[test]
fn markdown_link_addresses_are_read_as_paths() {
    let source = parse_markdown_note(
        "a.md",
        "[1](My%20Note.md) [2](<My Note.md>) [3](b.md \"Title\") [4](/wiki/b.md#Top%20part) \
         [5](product/) [6](tel:123) [7](mailto:a@b.c) [8](https://x.y)",
    );
    let notes = [
        source,
        parse_markdown_note("My Note.md", "x"),
        parse_markdown_note("b.md", "x"),
    ];
    let found: Vec<_> = resolve_links(&notes)
        .into_iter()
        .map(|link| link.resolved_path.unwrap_or_default())
        .collect();
    assert_eq!(
        found,
        [
            "wiki/My Note.md",
            "wiki/My Note.md",
            "wiki/b.md",
            "wiki/b.md"
        ]
    );
}

#[test]
fn a_link_to_a_web_page_is_never_a_note() {
    let targets = |text: &str| -> Vec<(String, Option<String>)> {
        parse_markdown_note("a.md", text)
            .links
            .into_iter()
            .map(|link| (link.raw_target, link.heading))
            .collect()
    };
    for web in [
        // A source as `similar-products.md` writes it: a link where the address should be.
        "[S]([Willison](https://simonwillison.net/2025/Sep/19/notion-lethal-trifecta/))",
        "[P]([Vibe Kanban](https://a.example/x), [Conductor](https://b.example/y))",
        "[S](see [Willison](https://simonwillison.net/))",
        "[S]([mail](mailto:someone@example.com))",
        "[Willison](https://simonwillison.net/)",
        "<https://example.com> [a](<https://example.com/a b>)",
        "[a](https://en.wikipedia.org/wiki/Rust_(programming_language))",
        // As the editor writes an address with parentheses, and a nested link after an edit.
        "[Rust](<https://en.wikipedia.org/wiki/Rust_(programming_language)>)",
        "[S](<[Willison](https://simonwillison.net/)>)",
        // As the editor writes `https://api.example.com/users/<id>`, and other addresses with `<` or `>`.
        r"[w](<https://api.example.com/users/\<id\>>)",
        r"[w](<https://example.com/a\>b>)",
        r"[w](<https://example.com/\<id\>?q=[0](1)>)",
        r"[w](<//example.com/\<id\>>) [w](<mailto:\<name\>@example.com>)",
        "[w](<https://example.com/<id>>)",
        "[S]([The \"Big\" one](https://simonwillison.net/))",
        "[a](https://x.example/?q=[0](1))",
        "[![logo](logo.png)](https://example.com)",
        "[a](https://example.com/?q[0]=[x]#part) [b](https://example.com/(x)[y])",
        "[mail](mailto:someone@example.com)",
        "[a](//example.com/page)",
        "[[https://example.com/page]]",
        "[[mailto:someone@example.com]]",
        "[[//example.com/page]]",
        "[[TEL:123]] [[ftp://example.com|files]]",
    ] {
        assert_eq!(targets(web), [], "{web}");
    }
    let note = |name: &str, part: Option<&str>| (name.to_string(), part.map(str::to_string));
    assert_eq!(targets("[Team](team.md)"), [note("team.md", None)]);
    assert_eq!(
        targets("[Limits](delegation.md#limits)"),
        [note("delegation.md", Some("limits"))]
    );
    // The inner link may lead to a note too.
    assert_eq!(
        targets("[P]([Delegation](delegation.md#limits), [web](https://x.example))"),
        [note("delegation.md", Some("limits"))]
    );
    for (text, name) in [
        ("[a](<Plan (old).md>)", "Plan (old).md"),
        ("[a](plan_(old).md)", "plan_(old).md"),
        ("[a](team.md \"see [x](y.md)\")", "team.md"),
        ("[a](team.md \"1) first\")", "team.md"),
        ("[a](team.md 'one (two')", "team.md"),
        ("[![logo](logo.png)](team.md)", "team.md"),
        ("![logo](logo.png) [a](team.md)", "team.md"),
        ("[[Decision: use SQLite]]", "Decision: use SQLite"),
        ("[[ADR:12]]", "ADR:12"),
        ("[[10:30 sync]]", "10:30 sync"),
        ("[[Tel: numbers]]", "Tel: numbers"),
        ("[a](x.md 'unclosed)", "x.md"),
        ("![a](x.md and [b](c.md)", "c.md"),
    ] {
        assert_eq!(targets(text), [note(name, None)], "{text}");
    }
    assert_eq!(
        targets("[a](team.md \") first and [b](y.md \"t\")"),
        [note("team.md", None), note("y.md", None)]
    );
}

/// A stranger's text in a note must not hold up the index of the wiki.
#[test]
fn a_line_with_many_open_brackets_is_read_quickly() {
    for part in [
        "[a](",
        "![a](",
        "[[a",
        "[a ",
        "![",
        "[a](<",
        "[a](https:",
        "[a](https:()",
        "[a](x \"",
        "[a](z\" '[a](z' \"",
    ] {
        for end in ["", ")"] {
            let line = part.repeat(40_000) + end;
            let start = std::time::Instant::now();
            parse_markdown_note("a.md", &line);
            let took = start.elapsed();
            assert!(took.as_millis() < 900, "{part} … {end}: {took:?}");
        }
    }
}

/// The editor finds out where a link would lead before it writes one: `noteChoices.test.ts` in the web app has the
/// same lines. Change them together.
#[test]
fn the_links_that_the_editor_writes_lead_to_their_notes() {
    let paths = [
        "Costs.md",
        "Plan.md",
        "Vision v1.2.md",
        "product/Costs.md",
        "product/Plan B.md",
        "product/Rivals.md",
        "team/Costs.md",
        "team/People.md",
        "team/product/Costs.md",
        "team/product/Rivals.md",
        "archive/vision V1.2.md",
        "wiki/Inner.md",
        "wiki/Plan.md",
    ];
    let written = [
        ("Plan.md", "Costs", "Costs.md"),
        ("Plan.md", "product/Costs", "product/Costs.md"),
        ("Plan.md", "Plan B", "product/Plan B.md"),
        ("Plan.md", "Vision v1.2", "Vision v1.2.md"),
        ("Plan.md", "archive/vision V1.2", "archive/vision V1.2.md"),
        ("product/Rivals.md", "Costs", "product/Costs.md"),
        ("product/Rivals.md", "team/Costs", "team/Costs.md"),
        (
            "product/Rivals.md",
            "team/product/Rivals",
            "team/product/Rivals.md",
        ),
        ("team/People.md", "Plan B", "product/Plan B.md"),
        (
            "team/People.md",
            "team/product/Costs",
            "team/product/Costs.md",
        ),
        ("Plan.md", "Inner", "wiki/Inner.md"),
    ];
    for (from, inner, to) in written {
        let notes = paths.map(|path| {
            let text = if path == from {
                format!("[[{inner}]]")
            } else {
                String::new()
            };
            parse_markdown_note(path, &text)
        });
        let found: Vec<_> = resolve_links(&notes)
            .into_iter()
            .map(|link| link.resolved_path)
            .collect();
        assert_eq!(found, [Some(format!("wiki/{to}"))], "[[{inner}]] in {from}");
    }
}

#[cfg(unix)]
#[test]
fn a_link_that_leads_in_a_circle_does_not_stop_the_wiki() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "# A").unwrap();
    std::os::unix::fs::symlink(".", dir.path().join("loop")).unwrap();
    let map = compact_wiki_map(dir.path(), 10).unwrap();
    assert_eq!(map.matches("wiki/a.md").count(), 1, "{map}");
}

#[test]
fn a_search_knows_the_notes_that_changed_without_polvo() {
    let dir = TempDir::new().unwrap();
    let wiki = dir.path().join("wiki");
    std::fs::create_dir_all(&wiki).unwrap();
    let write = |name: &str, text: &str| std::fs::write(wiki.join(name), text).unwrap();
    write("old.md", "# Deploy\n\nDeploy with the zebra script.\n");
    write("keep.md", "# Keep\n\nThe zebra stays here.\n");
    let manager = WikiIndexManager::new(dir.path().join("data"));
    let space = "s1".into();
    let found = |query: &str| {
        let answer = manager.search(&space, &wiki, query, 10).unwrap();
        let mut hits: Vec<_> = answer.hits.into_iter().map(|hit| hit.path).collect();
        hits.sort();
        hits
    };
    assert_eq!(found("zebra"), ["wiki/keep.md", "wiki/old.md"]);

    // What a pull, an editor or the shell of an agent does.
    std::fs::remove_file(wiki.join("old.md")).unwrap();
    write(
        "new.md",
        "# New deploy\n\nDeploy with the zebra pipeline.\n",
    );
    write("keep.md", "# Keep\n\nThe giraffe is here now.\n");
    assert_eq!(found("zebra"), ["wiki/new.md"]);
    assert_eq!(found("giraffe"), ["wiki/keep.md"]);
}
