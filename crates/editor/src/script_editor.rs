//! Editable inspector for the `Scripts` component (Stage 1).
//!
//! Widgets are inferred from the [`ScriptValue`] variant — no per-script
//! Rust anywhere in this crate, which is the entire point of the seam.
//! Everything returns a full-value [`ComponentEdit`] so undo/redo rides the
//! ordinary `SetScriptsCommand`; structural clicks (add/remove script or
//! param) merge by `field_hint` like behavior variant cycling — the
//! accepted Stage-1 precedent.
//!
//! Stage-1 limits (documented): `Entity` params display read-only (an
//! entity picker is a later stage), and a param's TYPE change resets its
//! value to that variant's default.

use std::collections::BTreeMap;

use ecs::script::{ScriptRef, ScriptValue, Scripts};

use crate::component_editors::ComponentEdit;
use crate::editable_inspector::EditableInspector;
use crate::external_tools::{Location, OpenRequest};
use crate::field_style::EditResult;

/// Range for numeric script params: unconstrained scrub, soft by design —
/// the engine cannot know a game parameter's meaningful bounds.
const PARAM_RANGE: std::ops::RangeInclusive<f32> = -1_000_000.0..=1_000_000.0;

/// Available script entry shown in the "+ Add Script" picker catalog.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptCatalogEntry {
    pub id: String,
    pub display_name: String,
    pub category: String,
    pub params: BTreeMap<String, ScriptValue>,
    /// Header-declared `entity` parameter defaults keyed by param name -> target entity `Name`.
    pub entity_param_defaults: BTreeMap<String, String>,
    pub source_path: Option<String>,
}

/// Outcome of looking up a scene entity by `Name` for script default resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedEntityLookup {
    /// Exactly one entity in the scene carries this `Name`.
    Unique(ecs::EntityId),
    /// Two or more entities share this `Name`, so attaching cannot pick one unambiguously.
    Ambiguous(usize),
}

/// Build a `name -> NamedEntityLookup` table from the open scene's named entities.
pub fn named_entities_by_name(world: &ecs::World) -> BTreeMap<String, NamedEntityLookup> {
    let mut counts: BTreeMap<String, (ecs::EntityId, usize)> = BTreeMap::new();
    for entity_id in world.query_entities::<ecs::Single<ecs::sprite_components::Name>>() {
        if let Some(name) = world.get::<ecs::sprite_components::Name>(entity_id) {
            counts
                .entry(name.as_str().to_string())
                .and_modify(|(_, count)| *count += 1)
                .or_insert((entity_id, 1));
        }
    }
    counts
        .into_iter()
        .map(|(name, (entity_id, count))| {
            let entry = if count == 1 {
                NamedEntityLookup::Unique(entity_id)
            } else {
                NamedEntityLookup::Ambiguous(count)
            };
            (name, entry)
        })
        .collect()
}

/// Build a [`ScriptRef`] from a catalog entry, resolving any by-name entity defaults
/// against `named_entities` and falling back to [`ScriptValue::unset_entity`] with a
/// warning when a named target is missing or ambiguous in the scene.
pub fn instantiate_script_ref(
    entry: &ScriptCatalogEntry,
    named_entities: &BTreeMap<String, NamedEntityLookup>,
) -> (ScriptRef, Vec<String>) {
    let mut script_ref = ScriptRef::new(&entry.id);
    if let Some(source_path) = &entry.source_path {
        script_ref.source_path = source_path.clone();
    }
    script_ref.params = entry.params.clone();

    let mut warnings = Vec::new();
    for (param_name, target_name) in &entry.entity_param_defaults {
        let resolved = if target_name.is_empty() {
            ScriptValue::unset_entity()
        } else {
            match named_entities.get(target_name) {
                Some(NamedEntityLookup::Unique(target_id)) => *target_id,
                Some(NamedEntityLookup::Ambiguous(count)) => {
                    warnings.push(format!(
                        "script '{}' param '{}' default entity '{}' is ambiguous ({count} entities share that name) — left unset",
                        entry.id, param_name, target_name
                    ));
                    ScriptValue::unset_entity()
                }
                None => {
                    warnings.push(format!(
                        "script '{}' param '{}' default entity '{}' not found — left unset",
                        entry.id, param_name, target_name
                    ));
                    ScriptValue::unset_entity()
                }
            }
        };
        script_ref
            .params
            .insert(param_name.clone(), ScriptValue::Entity(resolved));
    }

    (script_ref, warnings)
}

/// Edit a `Scripts` component. One change per frame wins (full-value edit).
pub fn edit_scripts(
    inspector: &mut EditableInspector<'_>,
    scripts: &Scripts,
    extras: &mut crate::InspectorExtras<'_>,
) -> Option<ComponentEdit<Scripts>> {
    inspector.header("Scripts");

    let mut edit: Option<ComponentEdit<Scripts>> = None;

    for (script_index, script) in scripts.0.iter().enumerate() {
        if let Some(e) = edit_one_script(inspector, scripts, script_index, script, extras) {
            edit = edit.or(Some(e));
        }
    }

    if inspector.action_button("+ Add Script") && edit.is_none() {
        extras.script_picker_open = !extras.script_picker_open;
    }

    // The picker is a mutation path of its own: it stays shut while the
    // inspector is read-only, whatever the host last left it at.
    if extras.script_picker_open && !inspector.is_read_only() && edit.is_none() {
        let mut categories: BTreeMap<&str, Vec<&ScriptCatalogEntry>> = BTreeMap::new();
        for entry in extras.script_catalog {
            categories.entry(&entry.category).or_default().push(entry);
        }

        for (category, entries) in categories {
            inspector.string(category, "");
            for entry in entries {
                if inspector.action_button(&entry.display_name) {
                    let mut new = scripts.clone();
                    let (script_ref, warnings) =
                        instantiate_script_ref(entry, &extras.named_entities);
                    new.0.push(script_ref);
                    extras.warnings.extend(warnings);
                    extras.script_picker_open = false;
                    edit = Some(ComponentEdit {
                        new_value: new,
                        field_hint: "scripts_structure",
                    });
                    break;
                }
            }
            if edit.is_some() {
                break;
            }
        }

        if edit.is_none() && inspector.action_button("custom id…") {
            let mut new = scripts.clone();
            new.0.push(ScriptRef::new("new_script"));
            extras.script_picker_open = false;
            edit = Some(ComponentEdit {
                new_value: new,
                field_hint: "scripts_structure",
            });
        }
    }

    edit
}

/// Rows for one script: id, source, params (name/type/value per param),
/// param add/remove, script remove.
fn edit_one_script(
    inspector: &mut EditableInspector<'_>,
    scripts: &Scripts,
    script_index: usize,
    script: &ScriptRef,
    extras: &mut crate::InspectorExtras<'_>,
) -> Option<ComponentEdit<Scripts>> {
    let is_known = script.source_path.ends_with(".rhai")
        || extras
            .script_catalog
            .iter()
            .any(|entry| entry.id == script.script_id);
    let id_color = if is_known {
        None
    } else {
        Some(inspector.style().error_color)
    };

    if let EditResult::Changed(v) =
        inspector.string_edit_colored("Script id", &script.script_id, id_color)
    {
        if v != script.script_id {
            let mut new = scripts.clone();
            new.0[script_index].script_id = v;
            return Some(ComponentEdit { new_value: new, field_hint: "scripts_id" });
        }
    }
    if let EditResult::Changed(v) = inspector.string_edit("Source", &script.source_path) {
        if v != script.source_path {
            let mut new = scripts.clone();
            new.0[script_index].source_path = v;
            return Some(ComponentEdit { new_value: new, field_hint: "scripts_source" });
        }
    }

    if extras.can_open_source
        && !script.source_path.trim().is_empty()
        && inspector.action_button("Open source")
    {
        extras.open_source = Some(OpenRequest {
            path: script.source_path.clone().into(),
            location: Location::None,
        });
    }

    let keys: Vec<String> = script.params.keys().cloned().collect();
    for key in &keys {
        if let Some(e) = edit_one_param(inspector, scripts, script_index, script, key) {
            return Some(e);
        }
    }

    if inspector.action_button("+ Add param") {
        let mut new = scripts.clone();
        let name = unique_param_name(&new.0[script_index]);
        new.0[script_index]
            .params
            .insert(name, ScriptValue::F32(0.0));
        return Some(ComponentEdit { new_value: new, field_hint: "scripts_structure" });
    }
    if inspector.action_button(&format!("− Remove script '{}'", script.script_id)) {
        let mut new = scripts.clone();
        new.0.remove(script_index);
        return Some(ComponentEdit { new_value: new, field_hint: "scripts_structure" });
    }

    None
}

/// Rows for one param: rename (name row), type cycle, value widget by
/// variant, remove.
fn edit_one_param(
    inspector: &mut EditableInspector<'_>,
    scripts: &Scripts,
    script_index: usize,
    script: &ScriptRef,
    key: &str,
) -> Option<ComponentEdit<Scripts>> {
    let value = &script.params[key];

    // Rename: editing the KEY moves the value under the new name
    // (collisions with an existing param are ignored — no silent clobber).
    if let EditResult::Changed(new_key) = inspector.string_edit("Param", key) {
        let new_key = new_key.trim().to_string();
        if !new_key.is_empty() && new_key != key && !script.params.contains_key(&new_key) {
            let mut new = scripts.clone();
            let moved = new.0[script_index].params.remove(key);
            if let Some(moved) = moved {
                new.0[script_index].params.insert(new_key, moved);
            }
            return Some(ComponentEdit { new_value: new, field_hint: "scripts_structure" });
        }
    }

    // Type: cycling resets the value to the new variant's default.
    let index = value.variant_index();
    let count = ScriptValue::VARIANT_NAMES.len();
    if let EditResult::Changed(new_index) =
        inspector.cycle("  type", ScriptValue::VARIANT_NAMES[index], index, count)
    {
        if new_index != index {
            let mut new = scripts.clone();
            new.0[script_index]
                .params
                .insert(key.to_string(), ScriptValue::default_for_variant(new_index));
            return Some(ComponentEdit { new_value: new, field_hint: "scripts_structure" });
        }
    }

    // Value widget by variant.
    let changed: Option<ScriptValue> = match value {
        ScriptValue::F32(v) => match inspector.f32("  value", *v, PARAM_RANGE) {
            EditResult::Changed(nv) => Some(ScriptValue::F32(nv)),
            _ => None,
        },
        ScriptValue::I32(v) => match inspector.f32("  value", *v as f32, PARAM_RANGE) {
            // Local integer wrapper: round on commit (Stage 1 — no int field).
            EditResult::Changed(nv) => Some(ScriptValue::I32(nv.round() as i32)),
            _ => None,
        },
        ScriptValue::Bool(v) => match inspector.bool("  value", *v) {
            EditResult::Changed(nv) => Some(ScriptValue::Bool(nv)),
            _ => None,
        },
        ScriptValue::Str(v) => match inspector.string_edit("  value", v) {
            EditResult::Changed(nv) => Some(ScriptValue::Str(nv)),
            _ => None,
        },
        ScriptValue::Vec2(v) => match inspector.vec2("  value", *v, PARAM_RANGE) {
            EditResult::Changed(nv) => Some(ScriptValue::Vec2(nv)),
            _ => None,
        },
        ScriptValue::Color(c) => {
            let v4 = glam::Vec4::new(c[0], c[1], c[2], c[3]);
            match inspector.color("  value", v4) {
                EditResult::Changed(nv) => Some(ScriptValue::Color([nv.x, nv.y, nv.z, nv.w])),
                _ => None,
            }
        }
        ScriptValue::Entity(id) => {
            // Read-only in Stage 1 (no entity picker yet). The unset
            // sentinel never aliases a real entity.
            if value.is_unset_entity() {
                inspector.string("  value", "Entity (unset)");
            } else {
                inspector.string("  value", &format!("Entity #{}", id.value()));
            }
            None
        }
    };
    if let Some(new_value) = changed {
        if new_value != *value {
            let mut new = scripts.clone();
            new.0[script_index].params.insert(key.to_string(), new_value);
            return Some(ComponentEdit { new_value: new, field_hint: "scripts_param" });
        }
    }

    if inspector.action_button(&format!("− Remove param '{key}'")) {
        let mut new = scripts.clone();
        new.0[script_index].params.remove(key);
        return Some(ComponentEdit { new_value: new, field_hint: "scripts_structure" });
    }

    None
}

/// First `param_N` not already taken on this script.
fn unique_param_name(script: &ScriptRef) -> String {
    let mut candidate_index = 1usize;
    loop {
        let candidate = format!("param_{candidate_index}");
        if !script.params.contains_key(&candidate) {
            return candidate;
        }
        candidate_index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{click_through, extras};
    use crate::EditableFieldStyle;
    use glam::Vec2;

    const ORIGIN: Vec2 = Vec2::new(10.0, 10.0);
    const WIDTH: f32 = 300.0;

    /// Center of the action button on row `row_index` (0 = first row under
    /// the header), mirroring EditableInspector's layout math.
    fn action_button_center(row_index: usize) -> Vec2 {
        let style = crate::EditableFieldStyle::default();
        let row_y = ORIGIN.y + style.row_height + 4.0 + row_index as f32 * style.row_height;
        let pos_x = ORIGIN.x + style.indent;
        let control_x = pos_x + style.label_width;
        let right = ORIGIN.x + WIDTH;
        Vec2::new(
            control_x + (right - control_x).max(60.0) / 2.0,
            row_y + 2.0 + style.field_height() / 2.0,
        )
    }

    /// Click (press frame + release frame) `point` with `edit_scripts`
    /// rendering `scripts`; returns the release frame's edit.
    fn click_scripts(scripts: &Scripts, point: Vec2) -> Option<ComponentEdit<Scripts>> {
        let mut ui = ui::UIContext::new();
        let mut input = input::InputHandler::new();
        let mut drag_drop = crate::DragDropState::new();
        let mut inspector_state = crate::InspectorState::default();
        let style = EditableFieldStyle::default();
        let (_, release) = click_through(&mut ui, &mut input, point, |ui| {
            let mut inspector = EditableInspector::new(ui, &style, ORIGIN.x, ORIGIN.y);
            edit_scripts(&mut inspector, scripts, &mut extras(&mut drag_drop, &mut inspector_state))
        });
        release
    }

    #[test]
    fn test_structure_buttons_add_and_remove_scripts_and_params_without_name_collisions() {
        let mut ui = ui::UIContext::new();
        let mut input = input::InputHandler::new();
        let mut drag_drop = crate::DragDropState::new();
        let mut inspector_state = crate::InspectorState::default();
        let mut inspector_extras = extras(&mut drag_drop, &mut inspector_state);
        let style = EditableFieldStyle::default();

        // Empty component: "+ Add Script" is row 0. Clicking it toggles picker open.
        click_through(&mut ui, &mut input, action_button_center(0), |ui| {
            let mut inspector = EditableInspector::new(ui, &style, ORIGIN.x, ORIGIN.y);
            edit_scripts(&mut inspector, &Scripts::default(), &mut inspector_extras)
        });
        assert!(inspector_extras.script_picker_open, "clicking + Add Script toggles picker open");

        // When picker is open, row 1 is "custom id…". Clicking it emits an edit appending new_script.
        let (_, release) = click_through(&mut ui, &mut input, action_button_center(1), |ui| {
            let mut inspector = EditableInspector::new(ui, &style, ORIGIN.x, ORIGIN.y);
            edit_scripts(&mut inspector, &Scripts::default(), &mut inspector_extras)
        });
        let edit = release.expect("custom id… emits an edit");
        assert_eq!(edit.field_hint, "scripts_structure", "structure edits never merge into value edits");
        let ids: Vec<&str> = edit.new_value.0.iter().map(|script| script.script_id.as_str()).collect();
        assert_eq!(ids, ["new_script"]);
        assert!(!inspector_extras.script_picker_open, "picker closed after picking");

        // One script whose param_1 is taken: rows are Id(0), Source(1),
        // param name(2), type(3), value(4), remove-param(5), + Add param(6).
        let mut scripts = Scripts(vec![ScriptRef::new("patrol")]);
        scripts.0[0].params.insert("param_1".to_string(), ScriptValue::Bool(true));
        let edit = click_scripts(&scripts, action_button_center(6)).expect("+ Add param emits an edit");
        let params = &edit.new_value.0[0].params;
        assert_eq!(params.len(), 2);
        assert_eq!(params.get("param_2"), Some(&ScriptValue::F32(0.0)), "the taken name is skipped; a new param is an f32");

        // One script without params: rows are Id(0), Source(1),
        // + Add param(2), − Remove script(3).
        let scripts = Scripts(vec![ScriptRef::new("patrol")]);
        let edit = click_scripts(&scripts, action_button_center(3)).expect("− Remove script emits an edit");
        assert!(edit.new_value.0.is_empty(), "the script is gone");
    }

    #[test]
    fn test_picker_pick_appends_prefilled_ref_and_custom_row_appends_empty_ref() {
        let mut ui = ui::UIContext::new();
        let mut input = input::InputHandler::new();
        let mut drag_drop = crate::DragDropState::new();
        let mut inspector_state = crate::InspectorState::default();
        let mut inspector_extras = extras(&mut drag_drop, &mut inspector_state);
        let style = EditableFieldStyle::default();

        let mut catalog_params = BTreeMap::new();
        catalog_params.insert("degrees_per_second".to_string(), ScriptValue::F32(90.0));
        let catalog = vec![ScriptCatalogEntry {
            id: "engine::rotate".to_string(),
            display_name: "Rotate".to_string(),
            source_path: None,
            category: "Built-in".to_string(),
            params: catalog_params,
            entity_param_defaults: BTreeMap::new(),
        }];
        inspector_extras.script_catalog = &catalog;
        inspector_extras.script_picker_open = true;

        // Rows when picker is open:
        // Row 0: "+ Add Script"
        // Row 1: "Built-in" category header (string)
        // Row 2: the entry's display name as a button
        // Row 3: "custom id…" button
        let (_, release) = click_through(&mut ui, &mut input, action_button_center(2), |ui| {
            let mut inspector = EditableInspector::new(ui, &style, ORIGIN.x, ORIGIN.y);
            edit_scripts(&mut inspector, &Scripts::default(), &mut inspector_extras)
        });
        let edit = release.expect("picking catalog item emits an edit");
        assert_eq!(edit.new_value.0.len(), 1);
        assert_eq!(edit.new_value.0[0].script_id, "engine::rotate");
        assert_eq!(
            edit.new_value.0[0].params.get("degrees_per_second"),
            Some(&ScriptValue::F32(90.0))
        );
        assert!(!inspector_extras.script_picker_open, "picker closed after catalog pick");

        // Re-open picker and click "custom id…" (row 3)
        inspector_extras.script_picker_open = true;
        let (_, release) = click_through(&mut ui, &mut input, action_button_center(3), |ui| {
            let mut inspector = EditableInspector::new(ui, &style, ORIGIN.x, ORIGIN.y);
            edit_scripts(&mut inspector, &Scripts::default(), &mut inspector_extras)
        });
        let edit = release.expect("picking custom id emits an edit");
        assert_eq!(edit.new_value.0.len(), 1);
        assert_eq!(edit.new_value.0[0].script_id, "new_script");
        assert!(edit.new_value.0[0].params.is_empty());
        assert!(!inspector_extras.script_picker_open, "picker closed after custom id");
    }

    #[test]
    fn test_open_source_button_requests_the_script_file_at_no_particular_location() {
        let mut scripts = Scripts(vec![ScriptRef::new("paddle")]);
        scripts.0[0].source_path = "scripts/paddle.rhai".to_string();

        let mut ui = ui::UIContext::new();
        let mut input = input::InputHandler::new();
        let mut drag_drop = crate::DragDropState::new();
        let mut inspector_state = crate::InspectorState::default();
        let mut inspector_extras = extras(&mut drag_drop, &mut inspector_state);
        inspector_extras.can_open_source = true;

        let style = EditableFieldStyle::default();
        // Row 0: Id, Row 1: Source, Row 2: Open source action button
        let button_point = action_button_center(2);

        click_through(&mut ui, &mut input, button_point, |ui| {
            let mut inspector = EditableInspector::new(ui, &style, ORIGIN.x, ORIGIN.y);
            edit_scripts(&mut inspector, &scripts, &mut inspector_extras)
        });

        assert_eq!(
            inspector_extras.open_source,
            Some(OpenRequest { path: "scripts/paddle.rhai".into(), location: Location::None }),
            "clicking Open source asks for the script's file in its external tool"
        );
    }

    #[test]
    fn test_picker_resolves_entity_header_default_and_warns_when_missing() {
        let mut ui = ui::UIContext::new();
        let mut input = input::InputHandler::new();
        let mut drag_drop = crate::DragDropState::new();
        let mut inspector_state = crate::InspectorState::default();
        let style = EditableFieldStyle::default();

        let mut world = ecs::World::new();
        let ball = world.create_entity();
        world
            .add_component(&ball, ecs::sprite_components::Name::new("Ball"))
            .unwrap();
        let dup_first = world.create_entity();
        world
            .add_component(&dup_first, ecs::sprite_components::Name::new("Dup"))
            .unwrap();
        let dup_second = world.create_entity();
        world
            .add_component(&dup_second, ecs::sprite_components::Name::new("Dup"))
            .unwrap();

        let mut entity_defaults = BTreeMap::new();
        entity_defaults.insert("target".to_string(), "Ball".to_string());
        entity_defaults.insert("missing".to_string(), "Ghost".to_string());
        entity_defaults.insert("ambiguous".to_string(), "Dup".to_string());
        let catalog = vec![ScriptCatalogEntry {
            id: "paddle".to_string(),
            display_name: "paddle".to_string(),
            source_path: Some("scripts/paddle.rhai".to_string()),
            category: "Project".to_string(),
            params: BTreeMap::new(),
            entity_param_defaults: entity_defaults,
        }];

        let mut inspector_extras = extras(&mut drag_drop, &mut inspector_state);
        inspector_extras.script_catalog = &catalog;
        inspector_extras.script_picker_open = true;
        inspector_extras.named_entities = named_entities_by_name(&world);

        let (_, release) = click_through(&mut ui, &mut input, action_button_center(2), |ui| {
            let mut inspector = EditableInspector::new(ui, &style, ORIGIN.x, ORIGIN.y);
            edit_scripts(&mut inspector, &Scripts::default(), &mut inspector_extras)
        });
        let edit = release.expect("picking catalog item emits an edit");
        let attached = &edit.new_value.0[0];
        assert_eq!(attached.params.get("target"), Some(&ScriptValue::Entity(ball)));
        assert_eq!(
            attached.params.get("missing"),
            Some(&ScriptValue::Entity(ScriptValue::unset_entity()))
        );
        assert_eq!(
            attached.params.get("ambiguous"),
            Some(&ScriptValue::Entity(ScriptValue::unset_entity()))
        );
        assert_eq!(inspector_extras.warnings.len(), 2);
        assert!(inspector_extras.warnings.iter().any(|w| w.contains("Ghost")));
        assert!(inspector_extras.warnings.iter().any(|w| w.contains("Dup") && w.contains("ambiguous")));
    }
}
