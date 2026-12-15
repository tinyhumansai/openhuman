use super::*;

/// Every `ComingSoon` entry and the issue that tracks it.
///
/// The model-facing capability search tells users a `ComingSoon` feature is
/// unavailable, so an entry that outlives its feature (or was never planned)
/// misleads them. senamakel/openhuman#328 found five such entries. Adding a
/// `ComingSoon` entry means adding its tracking issue here; shipping the
/// feature means removing the row in the same change.
const COMING_SOON_TRACKING: &[(&str, &str)] = &[
    (
        "composio.direct_mode_triggers_gap",
        "tinyhumansai/openhuman#6128",
    ),
    (
        "conversation.suggested_questions",
        "tinyhumansai/openhuman#6464",
    ),
];

#[test]
fn every_coming_soon_capability_has_a_tracking_issue() {
    let coming_soon: BTreeSet<&str> = all_capabilities()
        .iter()
        .filter(|c| c.status == CapabilityStatus::ComingSoon)
        .map(|c| c.id)
        .collect();
    let tracked: BTreeSet<&str> = COMING_SOON_TRACKING.iter().map(|(id, _)| *id).collect();

    let untracked: Vec<_> = coming_soon.difference(&tracked).collect();
    assert!(
        untracked.is_empty(),
        "ComingSoon capabilities with no tracking issue: {untracked:?}. Add a row to \
         COMING_SOON_TRACKING, or fix the status if the feature has shipped"
    );
    let stale: Vec<_> = tracked.difference(&coming_soon).collect();
    assert!(
        stale.is_empty(),
        "COMING_SOON_TRACKING lists ids that are no longer ComingSoon: {stale:?}"
    );
    for (id, issue) in COMING_SOON_TRACKING {
        assert!(
            issue.contains('/') && issue.contains('#'),
            "`{id}` must name its issue as owner/repo#N, got `{issue}`"
        );
    }
}

#[test]
fn shipped_or_unplanned_features_are_not_advertised_as_coming_soon() {
    // senamakel/openhuman#328: these entries told the model that shipped or
    // unplanned features were "coming soon". Clearing app data is
    // `settings.clear_app_data`; Google and Notion connect through Composio
    // OAuth (`workflows.connect_apps`); no crypto-exchange connector is planned.
    for removed in [
        "settings.delete_all_data",
        "workflows.connect_crypto_exchange",
    ] {
        assert!(
            lookup(removed).is_none(),
            "`{removed}` must stay out of the catalog"
        );
    }

    // The Google and Notion ids were folded into `workflows.connect_apps`.
    // `lookup` promises stable ids, so they still resolve, but no read that
    // enumerates the catalog may return them as their own rows.
    for folded in ["workflows.connect_google", "workflows.connect_notion"] {
        let resolved = lookup(folded).unwrap_or_else(|| panic!("`{folded}` must still resolve"));
        assert_eq!(resolved.id, "workflows.connect_apps");
        assert_eq!(
            lookup(&format!("  {folded} ")).map(|c| c.id),
            Some(resolved.id)
        );
        assert!(
            all_capabilities().iter().all(|c| c.id != folded),
            "`{folded}` must not be listed as its own row"
        );
        assert!(search("connect google").iter().all(|c| c.id != folded));
    }
    assert!(lookup("workflows.connect_unknown").is_none());

    let apps = lookup("workflows.connect_apps").expect("connect_apps entry exists");
    assert_eq!(apps.status, CapabilityStatus::Beta);
    assert_eq!(apps.how_to, "Connections > OAuth");
    let privacy = apps
        .privacy
        .expect("connect_apps discloses where data goes");
    assert!(
        privacy.leaves_device,
        "the OAuth grant lives with Composio, not on the device"
    );
    assert!(privacy.destinations.contains(&"Composio"));
    // Direct mode never touches the OpenHuman backend, so the backend may
    // only be named for backend mode.
    for destination in privacy.destinations {
        if destination.contains("OpenHuman backend") {
            assert!(
                destination.contains("backend mode"),
                "`{destination}` must say it applies only in backend mode"
            );
        }
    }
    assert!(
        !apps.description.contains("Google Calendar") && !apps.description.contains("Google Drive"),
        "only agent-ready toolkits may be named as examples"
    );

    let clear = lookup("settings.clear_app_data").expect("clear_app_data entry exists");
    assert_eq!(clear.status, CapabilityStatus::Stable);
}
