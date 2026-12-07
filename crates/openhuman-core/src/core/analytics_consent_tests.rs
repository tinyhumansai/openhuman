use super::*;

#[test]
fn granted_follows_the_last_published_setting() {
    let _guard = crate::config::TEST_ENV_LOCK.blocking_lock();
    publish(true);
    assert!(granted());
    publish(false);
    assert!(!granted());
}
