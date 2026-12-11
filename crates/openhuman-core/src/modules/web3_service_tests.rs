use super::*;
use crate::core::runtime::turn_origin::{AgentTurnOrigin, TrustedAutomationSource};
use crate::web3::wallet::policy::POLICY_REFUSED_PREFIX;

#[tokio::test]
async fn a_refused_origin_is_turned_away_before_the_wallet_is_touched() {
    for origin in [
        AgentTurnOrigin::TrustedAutomation {
            job_id: "job".into(),
            source: TrustedAutomationSource::Background,
        },
        AgentTurnOrigin::ExternalChannel {
            channel: "telegram".into(),
            sender: Some("u".into()),
            sender_name: None,
            reply_target: "r".into(),
            message_id: "m".into(),
            history_key: None,
            channel_session: None,
        },
    ] {
        let error = execute(
            &DispatchCtx::ambient_turn(),
            &Config::default(),
            None,
            "w3_1".into(),
            true,
            ExecutionOrigin::for_turn(Some(&origin)),
        )
        .await
        .expect_err("this origin never executes a Web3 quote");
        assert!(
            matches!(&error, wallet::WalletCallError::InvalidInput(message)
                if message.starts_with(POLICY_REFUSED_PREFIX)),
            "{origin:?}: {error}"
        );
    }
}
