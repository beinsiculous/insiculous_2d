//! An entity written as an instance of its prefab: the differences alone.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::scene_data::{ComponentData, PrefabData};
use crate::scene_loader::SceneLoader;
use crate::scene_override::OverrideData;

/// What an instance writes beside its prefab's name.
pub(super) struct InstanceLayers {
    pub overrides: Vec<OverrideData>,
    pub components: Vec<ComponentData>,
}

/// The layers that turn `prefab` into `current` through [`SceneLoader::effective_components`].
///
/// `Err` gives `current` back when no layer can: a component the prefab has is gone from the
/// entity, and a scene file has no way to take one away.
pub(super) fn layers_over(
    prefab: &PrefabData,
    current: Vec<ComponentData>,
) -> Result<InstanceLayers, Vec<ComponentData>> {
    let has = |components: &[ComponentData], name: &str| {
        components.iter().any(|component| SceneLoader::component_type_name(component) == name)
    };
    if prefab.components.iter().any(|base| !has(&current, SceneLoader::component_type_name(base))) {
        return Err(current);
    }
    let mut layers = InstanceLayers { overrides: Vec::new(), components: Vec::new() };
    for component in current {
        let name = SceneLoader::component_type_name(&component);
        let base = prefab.components.iter().find(|base| SceneLoader::component_type_name(base) == name);
        match base.map(|base| difference(base, &component)) {
            Some(Difference::Nothing) => {}
            Some(Difference::Fields(layer)) => layers.overrides.push(layer),
            Some(Difference::Whole) | None => layers.components.push(component),
        }
    }
    Ok(layers)
}

enum Difference {
    Nothing,
    Fields(OverrideData),
    /// Only the whole component says it.
    Whole,
}

fn difference(base: &ComponentData, current: &ComponentData) -> Difference {
    let (Ok(base_value), Ok(current_value)) = (serde_json::to_value(base), serde_json::to_value(current)) else {
        return Difference::Whole;
    };
    if base_value == current_value {
        return Difference::Nothing;
    }
    match (base, current) {
        (
            ComponentData::Dynamic { data: base_data, .. },
            ComponentData::Dynamic { component_type, data },
        ) => match changed_fields(base_data, data) {
            Some(changed) => {
                let data = data.as_object().into_iter().flatten();
                let data = data.filter(|(key, _)| changed.contains(*key));
                Difference::Fields(OverrideData::from(ComponentData::Dynamic {
                    component_type: component_type.clone(),
                    data: data.map(|(key, value)| (key.clone(), value.clone())).collect(),
                }))
            }
            None => Difference::Whole,
        },
        (ComponentData::Dynamic { .. }, _) | (_, ComponentData::Dynamic { .. }) => Difference::Whole,
        // A field no number describes, NaN or an infinity, reads back as null, and a merge by
        // field would then refuse the file. The component written whole holds it.
        _ if serde_json::from_value::<ComponentData>(current_value.clone()).is_err() => Difference::Whole,
        _ => {
            let name = SceneLoader::component_type_name(current);
            match changed_fields(&base_value[name], &current_value[name]) {
                Some(changed) => {
                    let changed: Vec<&str> = changed.iter().map(String::as_str).collect();
                    Difference::Fields(OverrideData::fields(current.clone(), &changed))
                }
                None => Difference::Whole,
            }
        }
    }
}

/// The keys of `current` that `base` holds another value for, or `None` when the two are not
/// objects of the same keys, which a merge by field cannot turn into one another.
fn changed_fields(base: &Value, current: &Value) -> Option<BTreeSet<String>> {
    let (base, current) = (base.as_object()?, current.as_object()?);
    if !base.keys().eq(current.keys()) {
        return None;
    }
    Some(current.iter().filter(|(key, value)| base[*key] != **value).map(|(key, _)| key.clone()).collect())
}
