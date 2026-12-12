use super::*;
use crate::core::runtime::turn_origin::{AgentTurnOrigin, TrustedAutomationSource};

fn workflow(require_approval: bool) -> AgentTurnOrigin {
    AgentTurnOrigin::TrustedAutomation {
        job_id: "flow".into(),
        source: TrustedAutomationSource::Workflow { require_approval },
    }
}

#[test]
fn a_strict_ambient_origin_wins_over_a_lenient_bound_one() {
    let resolved = stricter_turn_origin(Some(workflow(false)), Some(workflow(true)));
    assert!(resolved.is_some_and(|origin| origin.requires_approval()));
}

#[test]
fn the_bound_origin_stands_otherwise() {
    assert!(
        stricter_turn_origin(Some(workflow(true)), Some(workflow(false)))
            .is_some_and(|origin| origin.requires_approval())
    );
    assert!(
        stricter_turn_origin(Some(workflow(false)), Some(workflow(false)))
            .is_some_and(|origin| !origin.requires_approval())
    );
    assert!(stricter_turn_origin(None, Some(AgentTurnOrigin::Cli)).is_some());
    assert!(stricter_turn_origin(None, None).is_none());
}
