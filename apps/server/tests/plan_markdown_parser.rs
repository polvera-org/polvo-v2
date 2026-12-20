use polvo::plans::{MAX_PLAN_BYTES, parse_plan};
use polvo::types::NodeId;

const ATLAS_PLAN: &str = r#"# Atlas product launch

## Executive summary
Build the page and signup flow in parallel, then verify the combined result.

## Execution flow
```polvo:flow
version: 1
steps:
  - { id: scope, phase: plan, agent: polvo, title: Define scope, depends_on: [] }
  - { id: design, phase: build, agent: milo, title: Design page, depends_on: [scope] }
  - { id: signup, phase: build, agent: ada, title: Connect signup, depends_on: [scope] }
  - { id: verify, phase: review, agent: polvo, title: Verify launch, depends_on: [design, signup] }
  - { id: handoff, phase: document, agent: polvo, title: Record handoff, depends_on: [verify] }
```

## Acceptance criteria
The same signup works on desktop and mobile.
"#;

const LAUNCH_PLAN: &str = r#"# Atlas product launch

## Executive summary

Give small teams a clear reason to try Atlas and a quick way to sign up. Milo and Ada can build the visuals and signup flow in parallel. Polvo will review the combined page before handoff.

## Execution flow

```polvo:flow
version: 1
steps:
  - id: scope
    phase: plan
    agent: polvo
    title: Launch scope
    detail: Agree on the audience, success criteria and handoffs for both workstreams.
    depends_on: []
  - id: story
    phase: build
    agent: nova
    title: Positioning
    detail: Choose the primary promise and proof points for small teams.
    artifact: projects/Atlas/Launch brief.md
    depends_on: [scope]
  - id: shell
    phase: build
    agent: ada
    title: Page shell
    detail: Set up a responsive shell with a single call to action.
    artifact: projects/Atlas/src/index.ts
    depends_on: [scope]
  - id: design
    phase: build
    agent: milo
    title: Visual design
    detail: Pair the headline with a product screenshot and check contrast against the brand palette.
    artifact: projects/Atlas/design/Brand.md
    depends_on: [story]
  - id: signup
    phase: build
    agent: ada
    title: Signup flow
    detail: Connect the form, handle duplicate signups and verify the confirmation state.
    artifact: projects/Atlas/src/index.ts
    depends_on: [shell]
  - id: review
    phase: review
    agent: polvo
    title: Launch review
    detail: Combine the visual design and signup flow. Check the full experience on desktop and mobile.
    depends_on: [design, signup]
  - id: checklist
    phase: document
    agent: polvo
    title: Launch checklist
    detail: Record publishing owners, rollout timing and rollback steps in the launch plan.
    depends_on: [review]
```

## Implementation details

### Story and design

Nova defines the audience and promise. Milo pairs the headline with a product screenshot, keeping the primary action visible on a phone.

### Page and signup

Ada can build the page shell and form before the artwork lands. Review starts once **both** branches are ready.

## Technical specification

Submit the email address to `POST /signup`. Return the same confirmation for new and existing subscribers. On timeout, retain the address and offer a retry.

```mermaid
flowchart LR
  Page[Launch page] --> Form[Signup form]
  Form --> API[Signup API]
  API --> Success[Confirmation]
```

## Acceptance criteria

- Verify the primary action on desktop and mobile.
- Confirm that submitting twice creates only one signup.
- Record the publishing owner, launch time and rollback steps.
"#;

fn atlas_with_flow(flow: &str) -> String {
    format!(
        "# Atlas product launch\n\n## Executive summary\nSummary.\n\n## Execution flow\n```polvo:flow\n{flow}\n```\n"
    )
}

#[test]
fn valid_atlas_fixture_parses() {
    let parsed = parse_plan(ATLAS_PLAN);
    assert!(parsed.ok(), "{:?}", parsed.diagnostics);
    assert_eq!(parsed.title.as_deref(), Some("Atlas product launch"));
    assert_eq!(
        parsed.summary.as_deref(),
        Some("Build the page and signup flow in parallel, then verify the combined result.")
    );
    assert_eq!(parsed.version, Some(1));
    assert_eq!(parsed.steps.len(), 5);
    assert_eq!(parsed.steps[0].id, "scope".into());
    assert_eq!(
        parsed.steps[3].depends_on,
        ["design", "signup"].map(NodeId::from)
    );
    assert_eq!(parsed.steps[4].agent, "polvo".into());
}

#[test]
fn valid_launch_fixture_parses() {
    let parsed = parse_plan(LAUNCH_PLAN);
    assert!(parsed.ok(), "{:?}", parsed.diagnostics);
    assert_eq!(parsed.title.as_deref(), Some("Atlas product launch"));
    assert!(
        parsed
            .summary
            .as_deref()
            .unwrap()
            .contains("Give small teams a clear reason to try Atlas")
    );
    assert_eq!(parsed.steps.len(), 7);
    let ids: Vec<_> = parsed.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        vec![
            "scope",
            "story",
            "shell",
            "design",
            "signup",
            "review",
            "checklist"
        ]
    );
}

#[test]
fn missing_flow_block_is_rejected() {
    let parsed = parse_plan("# Title\n\n## Executive summary\nNo flow here.\n");
    assert!(!parsed.ok());
    assert!(parsed.has_code("missing_flow"));
    assert!(parsed.steps.is_empty());
}

#[test]
fn two_flow_blocks_are_rejected() {
    let source = format!(
        "{ATLAS_PLAN}\n```polvo:flow\nversion: 1\nsteps:\n  - {{ id: extra, phase: plan, agent: polvo, title: Extra, depends_on: [] }}\n```\n"
    );
    let parsed = parse_plan(&source);
    assert!(!parsed.ok());
    assert!(parsed.has_code("multiple_flows"));
}

#[test]
fn malformed_yaml_is_rejected() {
    let parsed = parse_plan(&atlas_with_flow("version: 1\nsteps: [\n  - id: scope"));
    assert!(!parsed.ok());
    assert!(parsed.has_code("malformed_yaml"));
}

#[test]
fn unknown_version_is_rejected() {
    let parsed = parse_plan(&atlas_with_flow(
        "version: 2\nsteps:\n  - { id: scope, phase: plan, agent: polvo, title: Define scope, depends_on: [] }\n",
    ));
    assert!(!parsed.ok());
    assert!(parsed.has_code("unknown_version"));
}

#[test]
fn duplicate_step_ids_are_rejected() {
    let parsed = parse_plan(&atlas_with_flow(
        "version: 1\nsteps:\n  - { id: scope, phase: plan, agent: polvo, title: One, depends_on: [] }\n  - { id: scope, phase: build, agent: ada, title: Two, depends_on: [] }\n",
    ));
    assert!(!parsed.ok());
    assert!(parsed.has_code("duplicate_step_id"));
}

#[test]
fn invalid_phase_is_rejected() {
    let parsed = parse_plan(&atlas_with_flow(
        "version: 1\nsteps:\n  - { id: scope, phase: ship, agent: polvo, title: Define scope, depends_on: [] }\n",
    ));
    assert!(!parsed.ok());
    assert!(parsed.has_code("invalid_phase"));
}

#[test]
fn missing_dependency_reference_is_rejected() {
    let parsed = parse_plan(&atlas_with_flow(
        "version: 1\nsteps:\n  - { id: scope, phase: plan, agent: polvo, title: Define scope, depends_on: [missing] }\n",
    ));
    assert!(!parsed.ok());
    assert!(parsed.has_code("missing_reference"));
}

#[test]
fn cycle_is_rejected() {
    let parsed = parse_plan(&atlas_with_flow(
        "version: 1\nsteps:\n  - { id: a, phase: plan, agent: polvo, title: A, depends_on: [b] }\n  - { id: b, phase: build, agent: ada, title: B, depends_on: [a] }\n",
    ));
    assert!(!parsed.ok());
    assert!(parsed.has_code("cycle"));
}

#[test]
fn oversized_input_is_rejected() {
    let mut source = ATLAS_PLAN.to_string();
    source.push_str(&"x".repeat(MAX_PLAN_BYTES));
    let parsed = parse_plan(&source);
    assert!(!parsed.ok());
    assert!(parsed.has_code("oversized_input"));
    assert!(parsed.steps.is_empty());
}

#[test]
fn optional_detail_and_artifact_are_preserved() {
    let parsed = parse_plan(LAUNCH_PLAN);
    assert!(parsed.ok(), "{:?}", parsed.diagnostics);
    let story = parsed
        .steps
        .iter()
        .find(|s| s.id == "story".into())
        .unwrap();
    assert_eq!(
        story.detail.as_deref(),
        Some("Choose the primary promise and proof points for small teams.")
    );
    assert_eq!(
        story.artifact.as_deref(),
        Some("projects/Atlas/Launch brief.md")
    );
    let scope = parsed
        .steps
        .iter()
        .find(|s| s.id == "scope".into())
        .unwrap();
    assert!(scope.detail.is_some());
    assert!(scope.artifact.is_none());
    let atlas = parse_plan(ATLAS_PLAN);
    assert!(
        atlas
            .steps
            .iter()
            .all(|s| s.detail.is_none() && s.artifact.is_none())
    );
}

#[test]
fn duplicate_yaml_keys_are_rejected() {
    let parsed = parse_plan(&atlas_with_flow(
        "version: 1\nversion: 1\nsteps:\n  - { id: scope, phase: plan, agent: polvo, title: Define scope, depends_on: [] }\n",
    ));
    assert!(!parsed.ok());
    assert!(parsed.has_code("duplicate_key") || parsed.has_code("malformed_yaml"));
}

#[test]
fn nested_flow_inside_another_fence_does_not_count() {
    let source = r#"# Title

```markdown
```polvo:flow
version: 1
steps:
  - { id: scope, phase: plan, agent: polvo, title: Define scope, depends_on: [] }
```
```
"#;
    let parsed = parse_plan(source);
    assert!(parsed.has_code("missing_flow"));
}

#[test]
fn parse_does_not_require_runtime_state() {
    let parsed = parse_plan(ATLAS_PLAN);
    assert!(parsed.ok());
    assert!(parsed.diagnostics.is_empty());
}
