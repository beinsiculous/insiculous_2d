//! Game scripting subsystem providing native and Rhai runtime environments.

pub mod builtin;
pub mod collider_commands;
pub mod commands;
pub(crate) mod contact_bindings;
pub mod param_header;
pub mod registry;
pub mod rhai_backend;
pub mod rhai_bindings;
pub mod runner;
pub mod target;
pub mod triggers;
pub mod view;

#[cfg(test)]
mod tests;

pub use builtin::rotate::ROTATE_DESCRIPTOR;
pub use collider_commands::ScriptCapsule;
pub use commands::{ScriptCommand, ScriptCommands, ScriptCommandsHandle, Target};
pub use param_header::{check_source, parse_param_header};
pub use registry::{ParamSpec, ScriptBehavior, ScriptDescriptor, ScriptRegistry};
pub use rhai_backend::{RhaiBackend, RhaiCompiledScript};
pub use rhai_bindings::create_rhai_engine;
pub use runner::{ScriptError, ScriptErrorKind, ScriptErrors, ScriptRunner};
pub use triggers::{QueuedSound, TriggerQueue};
pub use view::{EntityState, ScriptCollision, ScriptContact, ScriptView, SelfView};
