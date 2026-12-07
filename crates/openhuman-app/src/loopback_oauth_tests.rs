use super::*;

#[test]
fn parses_get_request_target() {
    let head = "GET /auth?token=abc&state=xyz HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    assert_eq!(
        parse_request_target(head),
        Some("/auth?token=abc&state=xyz")
    );
}

#[test]
fn rejects_non_get_methods() {
    let head = "POST /auth HTTP/1.1\r\n\r\n";
    assert_eq!(parse_request_target(head), None);
}

#[test]
fn extracts_state_value() {
    assert_eq!(extract_state("token=abc&state=xyz"), Some("xyz"));
    assert_eq!(extract_state("state=only"), Some("only"));
    assert_eq!(extract_state("token=abc"), None);
    assert_eq!(extract_state(""), None);
}

#[tokio::test]
async fn random_state_is_32_hex_chars() {
    let s = random_state_nonce();
    assert_eq!(s.len(), 32);
    assert!(s.chars().all(|c| c.is_ascii_hexdigit()));
}

// ── classify_request ────────────────────────────────────────────────────

fn auth_head(query: &str) -> String {
    format!("GET /auth{query} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
}

#[test]
fn classify_valid_auth_request_returns_callback_url() {
    let head = auth_head("?token=jwt&state=deadbeef");
    let outcome = classify_request(&head, Some("deadbeef"), 53824);
    assert_eq!(
        outcome,
        RequestOutcome::AuthCallback {
            callback_url: "http://127.0.0.1:53824/auth?token=jwt&state=deadbeef".to_string()
        }
    );
}

#[test]
fn classify_wrong_state_returns_state_mismatch() {
    let head = auth_head("?token=jwt&state=wrong");
    assert_eq!(
        classify_request(&head, Some("correct"), 53824),
        RequestOutcome::StateMismatch
    );
}

#[test]
fn classify_missing_state_returns_state_mismatch() {
    let head = auth_head("?token=jwt");
    assert_eq!(
        classify_request(&head, Some("expected"), 53824),
        RequestOutcome::StateMismatch
    );
}

#[test]
fn classify_no_query_string_on_auth_path_returns_state_mismatch() {
    let head = "GET /auth HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    assert_eq!(
        classify_request(head, Some("nonce"), 53824),
        RequestOutcome::StateMismatch
    );
}

#[test]
fn classify_favicon_returns_not_found() {
    let head = "GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    assert_eq!(
        classify_request(head, Some("state"), 53824),
        RequestOutcome::NotFound
    );
}

#[test]
fn classify_root_path_returns_not_found() {
    let head = "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    assert_eq!(
        classify_request(head, Some("state"), 53824),
        RequestOutcome::NotFound
    );
}

#[test]
fn classify_post_method_returns_method_not_allowed() {
    let head = "POST /auth?state=abc HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    assert_eq!(
        classify_request(head, Some("abc"), 53824),
        RequestOutcome::MethodNotAllowed
    );
}

#[test]
fn classify_callback_url_uses_bound_port() {
    let head = auth_head("?state=s&token=t");
    let outcome = classify_request(&head, Some("s"), 12345);
    assert_eq!(
        outcome,
        RequestOutcome::AuthCallback {
            callback_url: "http://127.0.0.1:12345/auth?state=s&token=t".to_string()
        }
    );
}

#[test]
fn classify_state_only_query_returns_callback() {
    // Minimal valid request: only state param, no other query params.
    let head = auth_head("?state=abc123");
    assert_eq!(
        classify_request(&head, Some("abc123"), 53824),
        RequestOutcome::AuthCallback {
            callback_url: "http://127.0.0.1:53824/auth?state=abc123".to_string()
        }
    );
}

#[test]
fn classify_auth_without_a_live_attempt_returns_state_mismatch() {
    let head = auth_head("?state=&token=jwt");
    assert_eq!(
        classify_request(&head, None, 53824),
        RequestOutcome::StateMismatch
    );
}

// ── sockets (integration: real OS sockets) ──────────────────────────────

#[cfg(windows)]
#[tokio::test]
async fn second_bind_of_a_bound_port_fails() {
    let sockets = LoopbackSockets::bind(0).expect("first bind");
    assert!(LoopbackSockets::bind(sockets.port()).is_err());
}

#[tokio::test]
async fn port_held_on_ipv6_loopback_elsewhere_is_not_used() {
    let Ok(other) = std::net::TcpListener::bind("[::1]:0") else {
        eprintln!("skipped: no IPv6 loopback");
        return;
    };
    let port = other.local_addr().unwrap().port();
    assert!(LoopbackSockets::bind(port).is_err());

    let held = Mutex::new(None);
    let (bound, _, sockets) = hold_sign_in(&held, port).expect("ephemeral fallback");
    assert!(sockets.is_some());
    assert_ne!(bound, port);
}

// ── serve (integration: real OS sockets) ────────────────────────────────

struct Served {
    port: u16,
    attempt: AttemptSlot,
    emitted: Arc<Mutex<Vec<String>>>,
    peer_allowed: Arc<std::sync::atomic::AtomicBool>,
}

fn held() -> Served {
    let sockets = LoopbackSockets::bind(0).expect("bind");
    serve(sockets, AttemptSlot::default())
}

fn serve(sockets: LoopbackSockets, attempt: AttemptSlot) -> Served {
    let port = sockets.port();
    let emitted = Arc::new(Mutex::new(Vec::new()));
    let peer_allowed = Arc::new(std::sync::atomic::AtomicBool::new(true));
    tokio::spawn(serve_held(
        sockets,
        attempt.clone(),
        {
            let peer_allowed = peer_allowed.clone();
            move |_, _| peer_allowed.load(Ordering::SeqCst)
        },
        {
            let emitted = emitted.clone();
            move |url| emitted.lock().unwrap().push(url)
        },
    ));
    Served {
        port,
        attempt,
        emitted,
        peer_allowed,
    }
}

async fn exchange(addr: SocketAddr, request: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
    stream.write_all(request.as_bytes()).await.expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("read");
    response
}

async fn get(port: u16, target: &str) -> String {
    let request = format!("GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    exchange(([127, 0, 0, 1], port).into(), &request).await
}

const LONG: Duration = Duration::from_secs(60);

#[tokio::test]
async fn sign_in_port_stays_bound_after_a_completed_callback() {
    let served = held();
    arm(&served.attempt, "s1".into(), LONG);

    let response = get(served.port, "/auth?state=s1&token=jwt").await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert_eq!(
        *served.emitted.lock().unwrap(),
        [format!(
            "http://127.0.0.1:{}/auth?state=s1&token=jwt",
            served.port
        )]
    );

    let replay = get(served.port, "/auth?state=s1&token=jwt").await;
    assert!(replay.starts_with("HTTP/1.1 400"), "{replay}");
    assert!(replay.contains("Sign-in was not completed."));
    assert_eq!(served.emitted.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn new_attempt_reuses_the_bound_port_and_old_state_is_refused() {
    let held = Mutex::new(None);
    let (port, attempt, sockets) = hold_sign_in(&held, 0).expect("first bind");
    let served = serve(sockets.expect("new sockets"), attempt);
    arm(&served.attempt, "old".into(), LONG);

    let (again, attempt, sockets) = hold_sign_in(&held, 0).expect("second start");
    assert_eq!(again, port);
    assert!(sockets.is_none());
    assert!(Arc::ptr_eq(&attempt, &served.attempt));
    arm(&attempt, "new".into(), LONG);

    let stale = get(port, "/auth?state=old&token=jwt").await;
    assert!(stale.starts_with("HTTP/1.1 400"), "{stale}");
    assert!(stale.contains("Sign-in was not completed."));
    assert!(served.emitted.lock().unwrap().is_empty());

    let current = get(port, "/auth?state=new&token=jwt").await;
    assert!(current.starts_with("HTTP/1.1 200"), "{current}");
    assert_eq!(served.emitted.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn expired_attempt_is_refused_and_port_stays_bound() {
    let served = held();
    arm(&served.attempt, "s1".into(), Duration::ZERO);

    let expired = get(served.port, "/auth?state=s1&token=jwt").await;
    assert!(expired.starts_with("HTTP/1.1 400"), "{expired}");
    assert!(served.emitted.lock().unwrap().is_empty());

    arm(&served.attempt, "s2".into(), LONG);
    let current = get(served.port, "/auth?state=s2&token=jwt").await;
    assert!(current.starts_with("HTTP/1.1 200"), "{current}");
}

#[tokio::test]
async fn callback_from_another_users_process_is_refused_and_attempt_stays_armed() {
    let served = held();
    arm(&served.attempt, "s1".into(), LONG);

    served.peer_allowed.store(false, Ordering::SeqCst);
    let refused = exchange(([127, 0, 0, 1], served.port).into(), "").await;
    assert!(refused.starts_with("HTTP/1.1 403"), "{refused}");
    assert!(served.emitted.lock().unwrap().is_empty());

    served.peer_allowed.store(true, Ordering::SeqCst);
    let allowed = get(served.port, "/auth?state=s1&token=jwt").await;
    assert!(allowed.starts_with("HTTP/1.1 200"), "{allowed}");
    assert_eq!(served.emitted.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn listener_answers_on_ipv6_loopback() {
    if std::net::TcpListener::bind("[::1]:0").is_err() {
        eprintln!("skipped: no IPv6 loopback");
        return;
    }
    let served = held();
    arm(&served.attempt, "s1".into(), LONG);

    let request = format!(
        "GET /auth?state=s1&code=abc HTTP/1.1\r\nHost: localhost:{}\r\n\r\n",
        served.port
    );
    let response = exchange(
        (std::net::Ipv6Addr::LOCALHOST, served.port).into(),
        &request,
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert_eq!(
        *served.emitted.lock().unwrap(),
        [format!(
            "http://127.0.0.1:{}/auth?state=s1&code=abc",
            served.port
        )]
    );
}

#[tokio::test]
async fn caller_port_is_released_after_its_callback() {
    let sockets = LoopbackSockets::bind(0).expect("bind");
    let port = sockets.port();
    let attempt = AttemptSlot::default();
    arm(&attempt, "s1".into(), LONG);
    let emitted = Arc::new(Mutex::new(Vec::new()));
    let task = tokio::spawn({
        let emitted = emitted.clone();
        async move {
            let emit = |url| emitted.lock().unwrap().push(url);
            serve_callback(&sockets, &attempt, &|_, _| true, &emit).await;
        }
    });

    let response = get(port, "/auth?state=s1&code=abc").await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    task.await.expect("serve returns");
    assert_eq!(emitted.lock().unwrap().len(), 1);
    assert!(tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_err());
}

// ── callback_carries_credential ─────────────────────────────────────────

#[test]
fn deny_or_error_callback_carries_no_credential() {
    // OpenRouter Deny: only the echoed state (observed 2026-09-15).
    assert!(!callback_carries_credential("state=abc"), "state-only");
    assert!(
        !callback_carries_credential("state=abc&error=access_denied"),
        "error param"
    );
    assert!(
        !callback_carries_credential("state=abc&code="),
        "empty code"
    );
    assert!(
        !callback_carries_credential("state=abc&scope=openid"),
        "non-credential param"
    );
}

#[test]
fn code_or_token_callback_carries_credential() {
    assert!(callback_carries_credential("state=abc&code=xyz"), "code");
    assert!(callback_carries_credential("token=jwt&state=abc"), "token");
}

#[test]
fn deny_callback_serves_failure_page_not_signed_in() {
    assert!(callback_body("state=abc").contains("Sign-in was not completed."));
    assert!(!callback_body("state=abc").contains("signed in."));
    assert!(callback_body("state=abc&code=xyz").contains("You're signed in."));
}

#[tokio::test]
async fn an_explicit_start_leaves_no_held_attempt_armed_by_a_start_during_its_wait() {
    let attempt = AttemptSlot::default();
    let held = Mutex::new(Some(SignIn {
        port: 1,
        attempt: attempt.clone(),
    }));
    arm(&attempt, "held-state".to_owned(), Duration::from_secs(60));
    let (release, released) = oneshot::channel::<()>();
    let previous = tauri::async_runtime::spawn(async move {
        let _ = released.await;
    });

    tokio::join!(supersede_for_explicit_start(&held, Some(previous)), async {
        arm(
            &attempt,
            "default-start".to_owned(),
            Duration::from_secs(60),
        );
        let _ = release.send(());
    });

    assert!(attempt.lock().unwrap().is_none());
}
