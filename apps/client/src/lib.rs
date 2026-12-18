use pouchly_sync::OfflineOutbox;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClientSessionState {
    pub active_workspace_id: Option<String>,
    pub active_conversation_id: Option<String>,
    pub active_provider_id: String,
    pub active_model_id: String,
    pub dark_mode: bool,
    pub online: bool,
}

impl Default for ClientSessionState {
    fn default() -> Self {
        Self {
            active_workspace_id: None,
            active_conversation_id: None,
            active_provider_id: "gemini".to_string(),
            active_model_id: "gemini-2.5-flash".to_string(),
            dark_mode: true,
            online: true,
        }
    }
}

pub struct ClientController {
    pub state: ClientSessionState,
    pub outbox: OfflineOutbox,
}

impl Default for ClientController {
    fn default() -> Self {
        Self {
            state: ClientSessionState::default(),
            outbox: OfflineOutbox::default(),
        }
    }
}

impl ClientController {
    pub fn toggle_theme(&mut self) -> bool {
        self.state.dark_mode = !self.state.dark_mode;
        self.state.dark_mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_theme_state() {
        let mut ctrl = ClientController::default();
        assert!(ctrl.state.dark_mode);
        assert!(!ctrl.toggle_theme());
    }
}
