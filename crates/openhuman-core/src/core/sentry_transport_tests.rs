use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;

fn event_envelope(message: &str) -> Envelope {
    let mut envelope = Envelope::new();
    envelope.add_item(sentry::protocol::Event {
        message: Some(message.to_owned()),
        ..Default::default()
    });
    envelope
}

#[test]
fn sends_authenticated_envelope_and_applies_category_rate_limit() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let request = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut bytes = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let read = stream.read(&mut buffer).unwrap();
            bytes.extend_from_slice(&buffer[..read]);
            if read < buffer.len() {
                break;
            }
        }
        stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nX-Sentry-Rate-Limits: 60:error:project\r\nContent-Length: 0\r\n\r\n",
                )
                .unwrap();
        String::from_utf8(bytes).unwrap()
    });
    let options = ClientOptions {
        dsn: Some(format!("http://public@{address}/1").parse().unwrap()),
        ..Default::default()
    };
    let transport = SharedReqwestTransport::with_consent(&options, || true);
    transport.send_envelope(event_envelope("first"));
    assert!(transport.flush(Duration::from_secs(3)));
    transport.send_envelope(event_envelope("rate-limited"));
    assert!(transport.flush(Duration::from_secs(3)));

    let request = request.join().unwrap();
    assert!(request.contains("POST /api/1/envelope/ HTTP/1.1"));
    assert!(request.contains("x-sentry-auth: Sentry"));
    assert!(request.contains("\"message\":\"first\""));
    assert!(!request.contains("rate-limited"));
}

#[test]
fn send_failure_does_not_prevent_flush() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    drop(listener);
    let options = ClientOptions {
        dsn: Some(format!("http://public@{address}/1").parse().unwrap()),
        ..Default::default()
    };
    let transport = SharedReqwestTransport::with_consent(&options, || true);
    transport.send_envelope(event_envelope("unreachable"));
    assert!(transport.flush(Duration::from_secs(3)));
    assert!(transport.shutdown(Duration::from_secs(3)));
}

#[test]
fn an_invalid_proxy_is_ignored_rather_than_failing_the_transport() {
    let options = ClientOptions {
        dsn: Some("http://public@127.0.0.1:9/1".parse().unwrap()),
        http_proxy: Some("http://[not a proxy".into()),
        https_proxy: Some("http://[not a proxy".into()),
        debug: true,
        ..Default::default()
    };
    let transport = SharedReqwestTransport::with_consent(&options, || true);
    transport.shutdown(Duration::from_secs(1));
}

fn transaction_envelope(name: &str) -> Envelope {
    let mut envelope = Envelope::new();
    envelope.add_item(sentry::protocol::Transaction {
        name: Some(name.to_owned()),
        ..Default::default()
    });
    envelope
}

#[test]
fn nothing_is_sent_while_analytics_is_off() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let options = ClientOptions {
        dsn: Some(format!("http://public@{address}/1").parse().unwrap()),
        ..Default::default()
    };
    let transport = SharedReqwestTransport::with_consent(&options, || false);
    transport.send_envelope(event_envelope("event"));
    transport.send_envelope(transaction_envelope("transaction"));
    assert!(transport.flush(Duration::from_secs(3)));
    assert!(transport.shutdown(Duration::from_secs(3)));

    assert_eq!(
        listener.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}

static QUEUED_CONSENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn queued_consent() -> bool {
    QUEUED_CONSENT.load(std::sync::atomic::Ordering::SeqCst)
}

#[test]
fn an_envelope_queued_before_analytics_is_turned_off_is_not_sent() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (accepted_tx, accepted) = std::sync::mpsc::channel();
    let (respond, respond_rx) = std::sync::mpsc::channel::<()>();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        accepted_tx.send(()).unwrap();
        respond_rx.recv().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let mut bytes = Vec::new();
        let mut buffer = [0; 4096];
        loop {
            let read = stream.read(&mut buffer).unwrap();
            bytes.extend_from_slice(&buffer[..read]);
            if read < buffer.len() {
                break;
            }
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
            .unwrap();
        // A queued envelope would follow on this connection or a new one.
        while let Ok(read) = stream.read(&mut buffer) {
            if read == 0 {
                break;
            }
            bytes.extend_from_slice(&buffer[..read]);
        }
        listener.set_nonblocking(true).unwrap();
        let reconnected = listener.accept().is_ok();
        (String::from_utf8_lossy(&bytes).into_owned(), reconnected)
    });
    let options = ClientOptions {
        dsn: Some(format!("http://public@{address}/1").parse().unwrap()),
        ..Default::default()
    };
    QUEUED_CONSENT.store(true, std::sync::atomic::Ordering::SeqCst);
    let transport = SharedReqwestTransport::with_consent(&options, queued_consent);

    transport.send_envelope(event_envelope("in flight"));
    accepted.recv_timeout(Duration::from_secs(3)).unwrap();
    transport.send_envelope(event_envelope("queued"));
    QUEUED_CONSENT.store(false, std::sync::atomic::Ordering::SeqCst);
    respond.send(()).unwrap();
    assert!(transport.flush(Duration::from_secs(3)));
    assert!(transport.shutdown(Duration::from_secs(3)));

    let (received, reconnected) = server.join().unwrap();
    assert!(received.contains("in flight"), "{received}");
    assert!(!received.contains("queued"), "{received}");
    assert!(!reconnected);
}
