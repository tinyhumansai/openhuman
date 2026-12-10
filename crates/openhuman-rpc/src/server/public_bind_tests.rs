use super::is_public_bind;

#[test]
fn localhost_variants_are_not_public_binds() {
    for host in ["127.0.0.1", "localhost", "::1", "[::1]", "0:0:0:0:0:0:0:1"] {
        assert!(!is_public_bind(host), "{host}");
    }
}

#[test]
fn non_loopback_hosts_are_public_binds() {
    for host in ["0.0.0.0", "192.168.1.100", "10.0.0.1"] {
        assert!(is_public_bind(host), "{host}");
    }
}

#[test]
fn deploy_specs_do_not_commit_a_core_token() {
    let repo_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for spec in [".do/app.yaml", ".do/deploy.template.yaml"] {
        let text = std::fs::read_to_string(repo_root.join(spec)).expect(spec);
        let entry: Vec<&str> = text
            .lines()
            .skip_while(|line| !line.contains("key: OPENHUMAN_CORE_TOKEN"))
            .skip(1)
            .take_while(|line| !line.trim_start().starts_with("- "))
            .collect();
        assert!(
            entry.iter().any(|line| line.trim() == "type: SECRET"),
            "{spec} declares the token as a secret"
        );
        assert!(
            !entry
                .iter()
                .any(|line| line.trim_start().starts_with("value:")),
            "{spec} must leave the token unset"
        );
    }
}
