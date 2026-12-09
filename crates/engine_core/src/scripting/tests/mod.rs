//! Headless contract verification tests for the scripting subsystem.

mod clips;
mod collider;
mod contacts;
mod contracts;
mod lifecycle;
mod reload;
mod rhai;
mod timing;

use ecs::World;
use input::{InputHandler, InputSettings};

pub(crate) fn test_inputs() -> (InputHandler, InputSettings) {
    (InputHandler::new(), InputSettings::default())
}

pub(crate) fn test_world() -> World {
    World::new()
}
