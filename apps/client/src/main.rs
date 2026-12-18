mod api;

use api::ClientApi;
use pouchly_client::ClientController;
use pouchly_contracts::{CreateConversationRequest, SendMessageRequest};
use slint::{ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;
    let controller = Rc::new(RefCell::new(ClientController::default()));
    let messages = Rc::new(VecModel::<ChatMessageItem>::default());
    ui.set_messages(ModelRc::from(messages.clone()));

    let api_base = std::env::var("POUCHLY_API_URL")
        .unwrap_or_else(|_| "http://127.0.0.1:8080/api/v1".to_string());
    let api_client = ClientApi::new(api_base).ok();

    {
        let ui_handle = ui.as_weak();
        let ctrl = controller.clone();
        ui.on_toggle_theme(move || {
            let dark = ctrl.borrow_mut().toggle_theme();
            if let Some(window) = ui_handle.upgrade() {
                window.global::<PouchlyTheme>().set_dark_mode(dark);
            }
        });
    }

    {
        let ui_handle = ui.as_weak();
        let ctrl = controller.clone();
        let msgs = messages.clone();
        ui.on_send_message(move |raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return;
            }
            msgs.push(ChatMessageItem {
                role: SharedString::from("User"),
                content: SharedString::from(trimmed),
            });
            let status = if let Some(client) = &api_client {
                let mut state = ctrl.borrow_mut();
                if state.state.active_conversation_id.is_none() {
                    let create_req = CreateConversationRequest {
                        workspace_id: state.state.active_workspace_id.clone().unwrap_or_else(|| "ws_demo".into()),
                        project_id: None,
                        title: trimmed.chars().take(48).collect(),
                        provider_id: state.state.active_provider_id.clone(),
                        model_id: state.state.active_model_id.clone(),
                        system_prompt: None,
                    };
                    if let Ok(conv) = client.create_conversation(&create_req) {
                        state.state.active_conversation_id = Some(conv.id);
                    }
                }
                if let Some(conv_id) = state.state.active_conversation_id.clone() {
                    let msg_req = SendMessageRequest {
                        role: "user".into(),
                        content: trimmed.to_string(),
                        parent_message_id: None,
                        attachment_ids: Vec::new(),
                        stream: false,
                        idempotency_key: None,
                    };
                    match client.send_message(&conv_id, &msg_req) {
                        Ok(_) => "Synced with backend API",
                        Err(_) => "Offline / backend unreachable",
                    }
                } else {
                    "Offline / could not create conversation"
                }
            } else {
                "HTTP client unavailable"
            };
            if let Some(window) = ui_handle.upgrade() {
                window.set_status_text(SharedString::from(status));
            }
        });
    }

    ui.run()
}
