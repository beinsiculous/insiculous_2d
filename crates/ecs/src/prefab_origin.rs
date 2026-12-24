//! Which prefab a scene entity came from.

use serde::{Deserialize, Serialize};

/// The name of the prefab a loaded entity is an instance of, so that a save writes the instance
/// again and not a flat copy.
///
/// It holds no field set. A save compares the entity with the prefab as it is then, so an edit
/// made since the load needs no bookkeeping, and a name the scene no longer defines is harmless.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrefabOrigin {
    /// The prefab's key in the scene's `prefabs` table.
    pub prefab: String,
}

impl crate::component_registry::ComponentMeta for PrefabOrigin {
    fn type_name() -> &'static str {
        "PrefabOrigin"
    }

    fn field_names() -> &'static [&'static str] {
        &["prefab"]
    }
}
