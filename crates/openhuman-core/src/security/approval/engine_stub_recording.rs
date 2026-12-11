use std::sync::{Mutex, PoisonError};

use async_trait::async_trait;

use super::super::engine::{Delivery, PromptSurface};

/// A prompt surface that records what it was shown, for the tests of an engine.
#[derive(Default)]
pub(crate) struct Recording {
    pub(crate) shown: Mutex<Vec<Delivery>>,
}

#[async_trait]
impl PromptSurface for Recording {
    async fn deliver(&self, delivery: Delivery) -> Result<(), String> {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(delivery);
        Ok(())
    }
}
