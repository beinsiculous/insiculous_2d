//! A separate tool session with a local, single-use approval surface.
mod transport;

use super::{panel::Layout, Chat, Harness, KeyCode, PhysicalKey, TextEditState};
use crate::{Game, SceneEdit};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, TryRecvError},
};

const UNAVAILABLE: &str = "Select one entity in a saved scene in Edit mode.";
const STALE: &str = "Scene or selection changed. Inspect again.";

struct Turn {
    before: Option<Value>,
    answer: Receiver<Option<transport::Answer>>,
}

struct Proposal {
    before: Value,
    edit: SceneEdit,
    #[cfg(unix)]
    remote: Option<transport::external::Request>,
}

impl Proposal {
    fn current<G: Game>(&self, game: &G, world: &ecs::World) -> bool {
        let current = if self.before.get("entities").is_some() {
            game.tool_scene(world)
        } else {
            game.tool_selection(world)
        };
        current.as_ref() == Some(&self.before)
    }

    fn connected(&self) -> bool {
        #[cfg(unix)]
        if let Some(remote) = &self.remote {
            return remote.connected.load(std::sync::atomic::Ordering::Acquire);
        }
        true
    }

    fn source(&self) -> &'static str {
        #[cfg(unix)]
        if self.remote.is_some() {
            return "External client";
        }
        "Local adapter"
    }

    fn preview(&self) -> String {
        let entity = &self.before["entity"];
        let change = self.edit.preview(&self.before).unwrap_or_default();
        let label = |value: &Value| {
            value
                .as_str()
                .map(|text| text.escape_default().to_string())
                .unwrap_or_else(|| "(unnamed)".into())
        };
        if entity.is_null() {
            return format!(
                "{} proposal\nScene {}\n{} entities\n{change}\n\nF3 apply once    Esc reject",
                self.source(),
                label(&self.before["scene"]),
                self.before["entity_count"]
            );
        }
        format!("{} proposal\nScene {}\nSelection {} / generation {}\nName {}\n{change}\n\nF3 apply once    Esc reject",
            self.source(),label(&self.before["scene"]),entity["id"],entity["generation"],label(&entity["name"]))
    }
}

#[derive(Default)]
pub(super) struct Tools {
    initialized: bool,
    pub active: bool,
    adapter: Option<PathBuf>,
    #[cfg(unix)]
    listener: Option<transport::external::Listener>,
    parked: Chat,
    draft: TextEditState,
    turn: Option<Turn>,
    proposal: Option<Proposal>,
    decision: Option<bool>,
    submit: Option<KeyCode>,
    pub(super) last_result: Option<Value>,
    pub visible: bool,
}

impl Tools {
    fn initialize(&mut self) {
        self.initialized = true;
        self.adapter = std::env::var_os("INSICULOUS_SCENE_ADAPTER")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_file());
        #[cfg(unix)]
        if let Some(directory) = std::env::var_os("INSICULOUS_SCENE_DIR") {
            match transport::external::Listener::start(directory.into()) {
                Ok(listener) => self.listener = Some(listener),
                Err(error) => log::error!("Scene tools disabled: {error}"),
            }
        }
    }

    pub fn enabled(&self) -> bool {
        #[cfg(unix)]
        if self.listener.is_some() {
            return true;
        }
        self.adapter.is_some()
    }

    pub fn reviewing(&self) -> bool {
        self.proposal.is_some()
    }

    pub fn text(&self) -> Option<String> {
        self.proposal.as_ref().map(Proposal::preview)
    }

    pub fn status(&self) -> &'static str {
        if self.reviewing() {
            if self.visible {
                "F3 apply    Esc reject"
            } else {
                "Enlarge window to review"
            }
        } else if self.turn.is_some() {
            "Waiting for adapter..."
        } else if self.adapter.is_some() {
            "Enter sends selection    F7 sends scene"
        } else {
            "Waiting for external proposals"
        }
    }
}

impl Harness {
    pub(super) fn switch_tools(&mut self) {
        self.leave_reader();
        std::mem::swap(&mut self.chat, &mut self.tools.parked);
        std::mem::swap(&mut self.draft, &mut self.tools.draft);
        self.tools.active = !self.tools.active;
        self.tools.visible = false;
        self.layout = Layout::default();
        self.scroll = 0;
    }

    pub(super) fn tool_key(&mut self, key: PhysicalKey, repeat: bool) -> bool {
        use KeyCode::*;
        if !self.open || !self.tools.enabled() {
            return false;
        }
        if self.sessions.menu.is_some() {
            return false;
        }
        if self.tools.active && self.tools.reviewing() {
            if !repeat && self.tools.decision.is_none() {
                match key {
                    PhysicalKey::Code(F3) if self.tools.visible => self.tools.decision = Some(true),
                    PhysicalKey::Code(Escape | F8 | F4) => self.tools.decision = Some(false),
                    _ => {}
                }
            }
            return true;
        }
        if key == PhysicalKey::Code(F4) && self.sessions.menu.is_none() {
            if !repeat
                && !self.chat.pending
                && self.chat.attachment.is_none()
                && !self.preview.busy()
            {
                self.switch_tools();
            }
            return true;
        }
        if !self.tools.active {
            return false;
        }
        match key {
            PhysicalKey::Code(Escape | F8) if !repeat => {
                self.switch_tools();
                self.open = false;
            }
            PhysicalKey::Code(Enter | NumpadEnter) if self.modifiers.shift_key() => {
                return self.tools.turn.is_some();
            }
            PhysicalKey::Code(key @ (Enter | NumpadEnter | F7))
                if !repeat
                    && self.tools.turn.is_none()
                    && self.tools.adapter.is_some()
                    && !self.draft.text.trim().is_empty() =>
            {
                self.tools.submit = Some(key)
            }
            PhysicalKey::Code(F9) if !repeat && self.tools.turn.is_none() => {
                return self.session_key(key, repeat);
            }
            PhysicalKey::Code(
                F1 | F2 | F3 | F5 | F6 | F7 | F8 | F9 | F10 | F11 | F12 | Enter | NumpadEnter
                | Escape,
            ) => {}
            _ => return self.tools.turn.is_some(),
        }
        true
    }

    fn tool_message(&mut self, text: String) {
        let chat = if self.tools.active {
            &mut self.chat
        } else {
            &mut self.tools.parked
        };
        if chat.transcript.len() >= 4 {
            chat.transcript.pop_front();
        }
        chat.transcript.push_back(text);
        self.layout = Layout::default();
        self.scroll = 0;
    }

    pub(super) fn tool_frame<G: Game>(&mut self, game: &mut G, world: &mut ecs::World) {
        if !self.tools.initialized && game.editor_inspection().is_some() {
            self.tools.initialize();
        }
        if !self.tools.enabled() {
            return;
        }
        if let Some(proposal) = self.tools.proposal.take() {
            let decision = self.tools.decision.take();
            let outcome = if !proposal.connected() {
                json!({"error":"Client disconnected"})
            } else if decision == Some(false) {
                json!({"error":"Declined"})
            } else if !proposal.current(game, world) {
                json!({"error":STALE})
            } else if decision == Some(true) {
                if game.tool_edit(world, &proposal.before, &proposal.edit) {
                    let mut applied =
                        json!({"applied":true,"selection":game.tool_selection(world)});
                    if matches!(
                        proposal.edit,
                        SceneEdit::Rename { .. } | SceneEdit::CreateSprite { .. }
                    ) && applied["selection"]["name_warning"].is_string()
                    {
                        applied["warning"] = applied["selection"]["name_warning"].clone();
                    }
                    applied
                } else {
                    json!({"error":"Edit refused"})
                }
            } else {
                self.tools.proposal = Some(proposal);
                return;
            };
            self.tools.visible = false;
            let message = outcome["error"]
                .as_str()
                .unwrap_or("Applied. Ctrl+Z undoes after closing chat.");
            let warning = outcome["warning"]
                .as_str()
                .map(|text| format!("\nWarning: {text}"))
                .unwrap_or_default();
            self.tool_message(format!("{}: {message}{warning}", proposal.source()));
            #[cfg(unix)]
            if let Some(remote) = proposal.remote {
                let _ = remote.channel.send(outcome);
                return;
            }
            self.tools.last_result = Some(outcome);
            return;
        }
        if let Some(key) = self.tools.submit.take().filter(|_| self.tools.active) {
            if let Some(adapter) = self.tools.adapter.clone() {
                let scene = key == KeyCode::F7;
                let before = if scene {
                    game.tool_scene(world)
                } else {
                    game.tool_selection(world)
                };
                let mut request = json!({"version":1,"message":self.draft.text,"selection":null,"last_result":self.tools.last_result});
                request[if scene { "scene" } else { "selection" }] = json!(before);
                self.tool_message(format!("You\n{}", self.draft.text));
                self.draft = TextEditState::default();
                self.tools.turn = Some(Turn {
                    before,
                    answer: transport::ask(adapter, request),
                });
            }
        }
        if let Some(turn) = self.tools.turn.take() {
            match turn.answer.try_recv() {
                Err(TryRecvError::Empty) => self.tools.turn = Some(turn),
                Ok(Some(answer)) if answer.version == 1 => {
                    self.tool_message(format!("Adapter\n{}", answer.reply));
                    let edit = match (answer.position, answer.edit) {
                        (Some(position), None) => SceneEdit::Move { position },
                        (None, Some(edit)) => edit,
                        (None, None) => return,
                        _ => {
                            self.tool_message("Expected only one edit.".into());
                            return;
                        }
                    };
                    if let Some(before) = turn.before {
                        self.offer(
                            game,
                            world,
                            Proposal {
                                before,
                                edit,
                                #[cfg(unix)]
                                remote: None,
                            },
                        );
                    } else {
                        self.tool_message(UNAVAILABLE.into());
                    }
                }
                _ => self.tool_message("Adapter failed. Check the executable and response.".into()),
            }
            return;
        }
        #[cfg(unix)]
        if let Some(mut remote) = self
            .tools
            .listener
            .as_ref()
            .and_then(|listener| listener.incoming.try_recv().ok())
        {
            if let Some((before, edit)) = remote.proposal.take() {
                self.offer(
                    game,
                    world,
                    Proposal {
                        before,
                        edit,
                        remote: Some(remote),
                    },
                );
            } else if remote.inspect_scene {
                let value = game.tool_scene(world).map_or_else(
                    || json!({"error":"Open a saved scene in Edit mode."}),
                    |scene| json!({"scene":scene}),
                );
                let _ = remote.channel.send(value);
            } else {
                let value = game.tool_selection(world).map_or_else(
                    || json!({"error":UNAVAILABLE}),
                    |selection| json!({"selection":selection}),
                );
                let _ = remote.channel.send(value);
            }
        }
    }

    fn offer<G: Game>(&mut self, game: &G, world: &ecs::World, proposal: Proposal) {
        if !proposal.connected()
            || !proposal.current(game, world)
            || proposal.edit.preview(&proposal.before).is_none()
        {
            let error = "Stale or invalid edit. Inspect again.";
            #[cfg(unix)]
            if let Some(remote) = proposal.remote {
                let _ = remote.channel.send(json!({"error":error}));
                return;
            }
            self.tools.last_result = Some(json!({"error":error}));
            self.tool_message(error.into());
            return;
        }
        self.tools.visible = false;
        self.tools.proposal = Some(proposal);
        self.layout = Layout::default();
        self.scroll = 0;
    }
}

#[cfg(test)]
mod isolation_tests {
    use super::*;

    #[test]
    fn scene_reset_requires_a_visible_confirmation_and_keeps_the_parked_chat() {
        let mut panel = Harness {
            open: true,
            ..Default::default()
        };
        panel.tools.adapter = Some("fixture".into());
        panel.chat.transcript.push_back("private".into());
        panel.switch_tools();
        panel.draft.insert_char('x');
        let press = |panel: &mut Harness, key| panel.press(PhysicalKey::Code(key), None, false);
        press(&mut panel, KeyCode::F9);
        press(&mut panel, KeyCode::F6);
        assert_eq!(panel.draft.text, "x");
        panel.sessions.reviewed = true;
        press(&mut panel, KeyCode::F6);
        assert!(panel.draft.text.is_empty());
        panel.switch_tools();
        assert_eq!(panel.chat.transcript, ["private"]);
    }
    #[test]
    fn late_adapter_replies_stay_with_scene_tools_after_switching_back() {
        let mut panel = Harness::default();
        panel.chat.transcript.push_back("chat".into());
        panel.switch_tools();
        panel.tool_message("selection".into());
        panel.switch_tools();
        panel.tool_message("adapter".into());
        assert_eq!(panel.chat.transcript, ["chat"]);
        assert_eq!(panel.tools.parked.transcript, ["selection", "adapter"]);
    }
}
