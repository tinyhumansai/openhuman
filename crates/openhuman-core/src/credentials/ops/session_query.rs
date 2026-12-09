//! Read-only session state lookups.

use serde_json::json;

use crate::config::Config;
use crate::core::Outcome;
use crate::credentials::session_state::{
    build_session_state, load_app_session_profile, session_state_from_profile,
    session_token_for_config,
};

pub async fn auth_get_state(
    config: &Config,
) -> Result<Outcome<super::super::responses::AuthStateResponse>, String> {
    let state = build_session_state(config).await?;
    Ok(Outcome::single_log(state, "session state fetched"))
}

pub async fn auth_get_session_token_json(
    config: &Config,
) -> Result<Outcome<serde_json::Value>, String> {
    // One profile read, so the issuer always belongs to the token released with it.
    let profile = load_app_session_profile(config).await?;
    let token = session_token_for_config(config, profile.as_ref())?;
    let issuing_backend = session_state_from_profile(profile.as_ref()).issuing_backend;
    Ok(Outcome::single_log(
        json!({ "token": token, "issuingBackend": issuing_backend }),
        "session token fetched",
    ))
}
