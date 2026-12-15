use super::tests::{host_with, model, prelude, prelude_of, request, resumed, snapshot};
use super::*;
use crate::agent::prompts::SystemPromptBuilder;
use crate::storage::sessions::splice_fixture_tests::memory_locator;

fn dynamic_prelude(root: &std::path::Path, prompt: &str) -> OpenHumanTurnPrelude {
    let locator = memory_locator();
    prelude_of(host_with(
        &locator,
        &model(vec!["ok"]),
        root,
        SystemPromptBuilder::verbatim(prompt.to_string()),
        |definition| {
            definition.system_prompt = PromptSource::Dynamic(());
            definition.extensions.refresh_prompt_on_resume = false;
        },
    ))
}

#[test]
fn extract_recorded_installed_skills_parses_section_and_stops_at_next_heading() {
    let prefix = PrefixSnapshot::new(vec![Message::system(
        "Intro\n\n## Installed Skills\n\nRun one with `run_workflow`.\n\n- **alpha-skill**: First skill\n- **beta-skill**: Second skill\n\n## Connected MCP Servers\n\n- **not-a-skill**: Ignored\n",
    )]);
    assert_eq!(
        extract_recorded_installed_skills(&prefix),
        vec!["alpha-skill".to_string(), "beta-skill".to_string()]
    );

    let without_section = PrefixSnapshot::new(vec![Message::system("Plain prompt")]);
    assert!(extract_recorded_installed_skills(&without_section).is_empty());
}

#[tokio::test]
async fn resumed_frozen_prefix_reconstructs_skill_retractions_and_additions_after_restart() {
    let root = tempfile::tempdir().expect("tempdir");
    let prelude = dynamic_prelude(root.path(), "current");
    {
        let mut mutable = prelude
            .mutable
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        mutable.workflows = vec![
            tinyskills::Skill {
                name: "kept-skill".into(),
                dir_name: "kept-skill".into(),
                description: "Still installed".into(),
                ..Default::default()
            },
            tinyskills::Skill {
                name: "added-skill".into(),
                dir_name: "added-skill".into(),
                description: "Installed while offline".into(),
                ..Default::default()
            },
        ];
    }

    let recorded = PrefixSnapshot::new(vec![Message::system(
        "System\n\n## Installed Skills\n\n- **kept-skill**: Still installed\n- **removed-skill**: Uninstalled before restart\n",
    )]);
    let history = [Message::user("earlier"), Message::assistant("hello")];
    let mut req = request();
    prelude
        .prepare_turn(false, &resumed(&recorded, &history), &snapshot(3), &mut req)
        .await
        .expect("prepared turn");

    let notes = prelude.current_availability_notes();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("removed-skill") && n.contains("uninstalled")),
        "expected reconstructed retraction note for removed-skill, got {notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("added-skill") && n.contains("installed")),
        "expected reconstructed announcement note for added-skill, got {notes:?}"
    );
    assert!(
        !notes.iter().any(|n| n.contains("kept-skill")),
        "kept-skill should not appear in delta notes: {notes:?}"
    );
}

#[tokio::test]
async fn resumed_frozen_prefix_reconstructs_additions_from_empty_skill_baseline() {
    let root = tempfile::tempdir().expect("tempdir");
    let prelude = dynamic_prelude(root.path(), "current");
    {
        let mut mutable = prelude
            .mutable
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        mutable.workflows = vec![tinyskills::Skill {
            name: "newly-installed".into(),
            dir_name: "newly-installed".into(),
            description: "Added after initial empty prompt".into(),
            ..Default::default()
        }];
    }

    let recorded = PrefixSnapshot::new(vec![Message::system("System without skills section")]);
    let history = [Message::user("earlier"), Message::assistant("hello")];
    let mut req = request();
    prelude
        .prepare_turn(false, &resumed(&recorded, &history), &snapshot(3), &mut req)
        .await
        .expect("prepared turn");

    let notes = prelude.current_availability_notes();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("newly-installed") && n.contains("installed")),
        "expected reconstructed announcement note for newly-installed, got {notes:?}"
    );
}

#[tokio::test]
async fn resumed_verbatim_prompt_does_not_falsely_announce_existing_skills() {
    let root = tempfile::tempdir().expect("tempdir");
    let prelude = prelude(root.path(), "You are blocky.", false);
    {
        let mut mutable = prelude
            .mutable
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        mutable.workflows = vec![tinyskills::Skill {
            name: "preexisting-skill".into(),
            dir_name: "preexisting-skill".into(),
            description: "Already in workspace".into(),
            ..Default::default()
        }];
    }

    let recorded = PrefixSnapshot::new(vec![Message::system("You are blocky.")]);
    let history = [Message::user("earlier"), Message::assistant("hello")];
    let mut req = request();
    prelude
        .prepare_turn(false, &resumed(&recorded, &history), &snapshot(3), &mut req)
        .await
        .expect("prepared turn");

    assert!(
        prelude.current_availability_notes().is_empty(),
        "verbatim prompt should not announce skills that were never rendered in the prefix"
    );
}
