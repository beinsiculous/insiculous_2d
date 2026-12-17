//! A separate tool session with a local, single-use approval surface.
mod transport;

use super::{panel::Layout, Chat, Harness, KeyCode, PhysicalKey, TextEditState};
use crate::Game;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::mpsc::{Receiver, TryRecvError},
};

const UNAVAILABLE: &str = "Select one entity in a saved scene in Edit mode.";
const STALE: &str = "Selection changed. Inspect again.";

struct Turn {
    before: Option<Value>,
    answer: Receiver<Option<transport::Answer>>,
}

struct Proposal {
    before: Value,
    position: [f32; 2],
    #[cfg(unix)]
    remote: Option<transport::external::Request>,
}

impl Proposal {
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
        format!("{} proposes a local move\nScene {}\nEntity {} / generation {}\nName {}\nFrom {}\nTo {}\n\nF3 apply once    Esc reject",
            self.source(), self.before["scene"].to_string().escape_default(), entity["id"], entity["generation"],entity["name"].to_string().escape_default(),
            entity["components"]["Transform2D"]["position"],json!(self.position))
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
    submit: bool,
    last_result: Option<Value>,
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
            "Enter sends text and selected components"
        } else {
            "Waiting for external proposals"
        }
    }
}

impl Harness {
    fn switch_tools(&mut self) {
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
            PhysicalKey::Code(Enter | NumpadEnter)
                if !repeat
                    && self.tools.turn.is_none()
                    && self.tools.adapter.is_some()
                    && !self.draft.text.trim().is_empty() =>
            {
                self.tools.submit = true
            }
            PhysicalKey::Code(F9) if !repeat && self.tools.turn.is_none() => {
                self.tools.last_result = None;
                self.chat = Chat::default();
                self.draft = TextEditState::default();
                self.layout = Layout::default();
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
            } else if game.tool_selection(world).as_ref() != Some(&proposal.before) {
                json!({"error":STALE})
            } else if decision == Some(true) {
                if game.tool_move(world, &proposal.before, proposal.position) {
                    json!({"applied":true,"selection":game.tool_selection(world)})
                } else {
                    json!({"error":"Move refused"})
                }
            } else {
                self.tools.proposal = Some(proposal);
                return;
            };
            self.tools.visible = false;
            let message = outcome["error"]
                .as_str()
                .unwrap_or("Moved. Ctrl+Z undoes after closing chat.");
            self.tool_message(format!("{}: {message}", proposal.source()));
            #[cfg(unix)]
            if let Some(remote) = proposal.remote {
                let _ = remote.channel.send(outcome);
                return;
            }
            self.tools.last_result = Some(outcome);
            return;
        }
        if std::mem::take(&mut self.tools.submit) && self.tools.active {
            if let Some(adapter) = self.tools.adapter.clone() {
                let before = game.tool_selection(world);
                let request = json!({"version":1,"message":self.draft.text,"selection":before,"last_result":self.tools.last_result});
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
                    if let (Some(before), Some(position)) = (turn.before, answer.position) {
                        self.offer(
                            game,
                            world,
                            Proposal {
                                before,
                                position,
                                #[cfg(unix)]
                                remote: None,
                            },
                        );
                    } else if answer.position.is_some() {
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
            if let Some((before, position)) = remote.proposal.take() {
                self.offer(
                    game,
                    world,
                    Proposal {
                        before,
                        position,
                        remote: Some(remote),
                    },
                );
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
        let previous = &proposal.before["entity"]["components"]["Transform2D"]["position"];
        if !proposal.connected()
            || game.tool_selection(world).as_ref() != Some(&proposal.before)
            || !previous.is_array()
            || *previous == json!(proposal.position)
            || !proposal.position.iter().all(|number| number.is_finite())
        {
            let error = "Stale or invalid move. Inspect again.";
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
