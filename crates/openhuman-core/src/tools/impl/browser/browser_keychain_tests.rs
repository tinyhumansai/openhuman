use super::*;
use serde_json::json;
use std::sync::Arc;
use tinycomputer_bus::browser::{ElementRef, Snapshot, Target};

fn client(command: Option<&str>) -> BrowserClient {
    let mut config = crate::config::Config::default();
    config.browser.keychain_command = command.map(str::to_owned);
    BrowserClient::new(Arc::new(config))
}

fn fill(value: &str) -> Action {
    Action::Fill {
        target: Target::Ref { value: "e1".into() },
        value: value.into(),
    }
}

#[test]
fn a_placeholder_is_the_whole_value_and_names_a_site() {
    assert_eq!(
        placeholder_site("{{keychain:example.com}}").as_deref(),
        Some("example.com")
    );
    assert_eq!(
        placeholder_site(" {{keychain:Sub.Example.COM.}} ").as_deref(),
        Some("sub.example.com")
    );
    for value in [
        "hunter2",
        "{{keychain:}}",
        "{{keychain:localhost}}",
        "x{{keychain:example.com}}",
        "{{keychain:example.com}}x",
        "{{keychain:exa mple.com}}",
        "{{keychain:example.com/login}}",
    ] {
        assert_eq!(placeholder_site(value), None, "{value}");
    }
}

#[test]
fn only_an_https_page_on_the_site_or_under_it_matches() {
    assert_eq!(
        host_on_site("https://example.com/login", "example.com").as_deref(),
        Some("example.com")
    );
    assert_eq!(
        host_on_site("https://accounts.example.com/", "example.com").as_deref(),
        Some("accounts.example.com")
    );
    for url in [
        "http://example.com/",
        "https://example.com.evil.io/",
        "https://notexample.com/",
        "https://evil.io/?next=example.com",
        "about:blank",
        "not a url",
    ] {
        assert_eq!(host_on_site(url, "example.com"), None, "{url}");
    }
}

#[test]
fn the_password_is_masked_everywhere_in_a_reply() {
    let reply = json!({"value": "pw-123", "nested": ["a pw-123 b", {"pw-123": 1}], "n": 3});
    let masked = redact_value(reply, "pw-123");
    let text = masked.to_string();
    assert!(!text.contains("pw-123"), "{text}");
    assert_eq!(masked["value"], json!(MASK));
    assert_eq!(masked["n"], json!(3));
    assert_eq!(redact("anything", ""), "anything");
}

#[tokio::test]
async fn an_action_without_a_placeholder_is_left_alone() {
    let mut action = fill("Teeny");
    let got = substitute(&client(None), &SessionId::new("s-1"), None, &mut action)
        .await
        .unwrap();
    assert!(got.is_none());
    assert!(matches!(action, Action::Fill { value, .. } if value == "Teeny"));
    let mut click = Action::Click {
        target: Target::Ref { value: "e1".into() },
        new_tab: false,
    };
    assert!(
        substitute(&client(None), &SessionId::new("s-1"), None, &mut click)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn a_placeholder_without_a_keychain_or_in_part_of_a_value_is_refused() {
    let mut action = fill("{{keychain:example.com}}");
    let error = substitute(&client(None), &SessionId::new("s-1"), None, &mut action)
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("no keychain is configured"),
        "{error}"
    );
    let mut partial = fill("pre{{keychain:example.com}}");
    let error = substitute(
        &client(Some("/bin/true")),
        &SessionId::new("s-1"),
        None,
        &mut partial,
    )
    .await
    .unwrap_err();
    assert!(error.to_string().contains("whole value"), "{error}");
}

#[cfg(unix)]
fn script(dir: &std::path::Path, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("keychain");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    path.display().to_string()
}

#[cfg(unix)]
#[tokio::test]
async fn the_command_is_asked_for_the_page_host_and_answers_one_password() {
    let dir = tempfile::tempdir().unwrap();
    let command = script(
        dir.path(),
        r#"[ "$1" = "accounts.example.com" ] && printf 'pw-%s\n' 123"#,
    );
    assert_eq!(
        run_command(&command, "accounts.example.com")
            .await
            .unwrap()
            .as_str(),
        "pw-123"
    );
    let error = run_command(&command, "evil.io").await.unwrap_err();
    assert!(
        error.to_string().contains("no password for evil.io"),
        "{error}"
    );
    let two = script(dir.path(), "printf 'a\\nb\\n'");
    assert!(run_command(&two, "example.com").await.is_err());
    assert!(run_command("relative/keychain", "example.com")
        .await
        .is_err());
}

#[test]
fn a_filled_password_stays_masked_in_later_replies() {
    let secret = Zeroizing::new("later-pw-789".to_owned());
    assert_eq!(redact_filled("value: later-pw-789"), "value: later-pw-789");
    remember(&secret);
    let snapshot = r#"textbox "Name" value="later-pw-789""#;
    assert_eq!(
        redact_filled(snapshot),
        format!(r#"textbox "Name" value="{MASK}""#)
    );
    assert_eq!(redact_filled("nothing here"), "nothing here");
}

fn page(url: &str, roles: &[&str]) -> Snapshot {
    Snapshot {
        url: url.into(),
        title: String::new(),
        sequence: 1,
        tree: String::new(),
        refs: roles
            .iter()
            .enumerate()
            .map(|(n, role)| ElementRef {
                id: format!("e{}", n + 1),
                role: (*role).into(),
                name: String::new(),
            })
            .collect(),
        truncated: false,
    }
}

#[test]
fn a_password_is_filled_only_on_a_page_of_the_site_without_frames() {
    let url = "https://accounts.example.com/login";
    let plain = SeenPage::of(&page(url, &["textbox", "button"]));
    assert_eq!(
        fill_host(url, Some(&plain), "example.com").unwrap(),
        "accounts.example.com"
    );
    let framed_url = "https://example.com/login";
    let framed = SeenPage::of(&page(framed_url, &["textbox", "Iframe", "textbox"]));
    let error = fill_host(framed_url, Some(&framed), "example.com").unwrap_err();
    assert!(error.to_string().contains("frame"), "{error}");
    assert!(fill_host("https://evil.io/", Some(&plain), "example.com").is_err());
}

#[test]
fn a_password_needs_a_snapshot_of_the_current_page() {
    let url = "https://example.com/login";
    let error = fill_host(url, None, "example.com").unwrap_err();
    assert!(error.to_string().contains("snapshot"), "{error}");
    let stale = SeenPage::of(&page("https://example.com/other", &["textbox"]));
    assert!(fill_host(url, Some(&stale), "example.com").is_err());
}

#[test]
fn an_escaped_or_quoted_password_is_masked() {
    let secret = r#"p"w\1"#;
    let forms = [secret, r#"p\"w\\1"#, r#"p\\\"w\\\\1"#];
    let in_tree = format!("textbox \"Password\" value={secret:?}");
    let reply = json!({"tree": in_tree, "error": format!("typed {secret}")});
    let pretty = serde_json::to_string_pretty(&reply).unwrap();
    let twice = serde_json::to_string(&pretty).unwrap();
    let from_value = redact_value(reply, secret).to_string();
    for masked in [
        redact(&in_tree, secret),
        redact(&pretty, secret),
        redact(&twice, secret),
        from_value,
    ] {
        assert!(masked.contains(MASK), "{masked}");
        for form in forms {
            assert!(!masked.contains(form), "{form} in {masked}");
        }
    }
}

#[test]
fn a_percent_encoded_or_html_escaped_password_is_masked() {
    let secret = "p&w <1>\"x'y z";
    let forms = [
        "p%26w%20%3C1%3E%22x%27y%20z",
        "p%26w%20%3c1%3e%22x%27y%20z",
        "p%26w+%3C1%3E%22x%27y+z",
        "p&amp;w &lt;1&gt;&quot;x&#39;y z",
        "p&amp;w &lt;1&gt;&quot;x&#x27;y z",
        "p&amp;w &lt;1&gt;&quot;x&apos;y z",
    ];
    for form in forms {
        let masked = redact(&format!("href=?pw={form}&next=1"), secret);
        assert!(masked.contains(MASK), "{masked}");
        assert!(!masked.contains(form), "{form} in {masked}");
    }
    let nested = serde_json::to_string(&forms[0]).unwrap();
    assert!(!redact(&nested, secret).contains("%26"));
    assert_eq!(redact("plain text", "pw"), "plain text");
}

#[test]
fn lowercase_percent_escapes_keep_literal_letter_case() {
    let secret = "Ab<Cd e";
    for form in ["Ab%3CCd%20e", "Ab%3cCd%20e", "Ab%3cCd+e"] {
        let masked = redact(&format!("pw={form}"), secret);
        assert!(masked.contains(MASK), "{form} in {masked}");
        assert!(!masked.contains(form), "{form} in {masked}");
    }
}
