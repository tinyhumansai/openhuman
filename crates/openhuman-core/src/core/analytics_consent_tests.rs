use super::*;

#[test]
fn granted_follows_the_last_published_setting() {
    let _guard = crate::config::TEST_ENV_LOCK.blocking_lock();
    publish(true);
    assert!(granted());
    publish(false);
    assert!(!granted());
}

#[test]
fn a_load_that_started_before_a_save_does_not_replace_it() {
    let _guard = crate::config::TEST_ENV_LOCK.blocking_lock();
    publish(true);
    let stale = revision();
    publish(false);
    publish_loaded(true, stale);
    assert!(!granted());

    let current = revision();
    publish_loaded(true, current);
    assert!(granted());
}
