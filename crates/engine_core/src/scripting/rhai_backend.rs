//! Rhai scripting engine backend and execution lifecycle.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use rhai::{Engine, Scope, AST};

use ecs::script::ScriptValue;
use ecs::sprite_components::Name;
use ecs::World;

use crate::script_data::ScriptValueData;

use super::commands::ScriptCommandsHandle;
use super::param_header::parse_param_header;
use super::rhai_bindings::create_rhai_engine;
use super::runner::{ScriptError, ScriptErrorKind};
use super::view::{ScriptView, SelfView};

/// Compiled Rhai script unit cached across frames.
#[derive(Clone)]
pub struct RhaiCompiledScript {
    pub ast: AST,
    /// Hash of the source the unit was compiled from; a byte-identical source is not recompiled.
    pub source_hash: u64,
    pub header_defaults: BTreeMap<String, ScriptValueData>,
    pub has_early_update: bool,
    pub has_update: bool,
}

/// Arguments passed into Rhai hook invocations.
pub struct RhaiCallArgs<'a> {
    pub me: &'a Rc<SelfView>,
    pub view: &'a Rc<ScriptView>,
    pub params: &'a rhai::Map,
    pub commands: &'a ScriptCommandsHandle,
    pub delta_time: f32,
}

/// Rhai execution backend managing engine instance and AST cache.
pub struct RhaiBackend {
    engine: Engine,
    cache: BTreeMap<String, RhaiCompiledScript>,
}

impl Default for RhaiBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl RhaiBackend {
    /// Create a new Rhai backend with configured engine.
    pub fn new() -> Self {
        Self {
            engine: create_rhai_engine(),
            cache: BTreeMap::new(),
        }
    }

    /// The compiled unit for a path, if any resolve has compiled it.
    pub fn get(&self, source_path: &str) -> Option<&RhaiCompiledScript> {
        self.cache.get(source_path)
    }

    /// Compile a script source, reusing the cached unit when the source is byte-identical.
    pub fn compile(
        &mut self,
        source_path: &str,
        source: &str,
    ) -> Result<&RhaiCompiledScript, ScriptError> {
        let mut hasher = DefaultHasher::new();
        source.hash(&mut hasher);
        let source_hash = hasher.finish();
        let unchanged = self
            .cache
            .get(source_path)
            .is_some_and(|cached| cached.source_hash == source_hash);
        if !unchanged {
            let compiled = Self::compile_fresh(&self.engine, source_path, source, source_hash)?;
            self.cache.insert(source_path.to_string(), compiled);
        }
        self.cache.get(source_path).ok_or_else(|| ScriptError {
            file: source_path.to_string(),
            line: 0,
            kind: ScriptErrorKind::Syntax,
            message: "compiled unit vanished from the cache".to_string(),
        })
    }

    fn compile_fresh(
        engine: &Engine,
        source_path: &str,
        source: &str,
        source_hash: u64,
    ) -> Result<RhaiCompiledScript, ScriptError> {
        // The header parser is public and knows no path; the error names its script here,
        // as a syntax error does, so the console can link it at its line.
        let header_defaults = parse_param_header(source)
            .map_err(|error| ScriptError { file: source_path.to_string(), ..error })?;
        let ast = engine.compile(source).map_err(|e| {
            let line = e.position().line().unwrap_or(0);
            ScriptError {
                file: source_path.to_string(),
                line,
                kind: ScriptErrorKind::Syntax,
                message: e.to_string(),
            }
        })?;

        let mut has_early_update = false;
        let mut has_update = false;
        for fn_def in ast.iter_functions() {
            if fn_def.name == "early_update" {
                has_early_update = true;
            } else if fn_def.name == "update" {
                has_update = true;
            }
        }

        Ok(RhaiCompiledScript {
            ast,
            source_hash,
            header_defaults,
            has_early_update,
            has_update,
        })
    }

    /// Call `early_update` hook if defined in the script.
    pub fn call_early_update(
        &self,
        source_path: &str,
        compiled: &RhaiCompiledScript,
        args: &RhaiCallArgs<'_>,
    ) -> Result<(), ScriptError> {
        if !compiled.has_early_update {
            return Ok(());
        }

        let mut scope = Scope::new();
        self.engine
            .call_fn::<()>(
                &mut scope,
                &compiled.ast,
                "early_update",
                (
                    args.me.clone(),
                    args.view.clone(),
                    args.params.clone(),
                    args.commands.clone(),
                    args.delta_time,
                ),
            )
            .map_err(|e| {
                let line = e.position().line().unwrap_or(0);
                let kind = classify_runtime_error(&e);
                ScriptError {
                    file: source_path.to_string(),
                    line,
                    kind,
                    message: e.to_string(),
                }
            })
    }

    /// Call `update` hook if defined in the script.
    pub fn call_update(
        &self,
        source_path: &str,
        compiled: &RhaiCompiledScript,
        args: &RhaiCallArgs<'_>,
    ) -> Result<(), ScriptError> {
        if !compiled.has_update {
            return Ok(());
        }

        let mut scope = Scope::new();
        self.engine
            .call_fn::<()>(
                &mut scope,
                &compiled.ast,
                "update",
                (
                    args.me.clone(),
                    args.view.clone(),
                    args.params.clone(),
                    args.commands.clone(),
                    args.delta_time,
                ),
            )
            .map_err(|e| {
                let line = e.position().line().unwrap_or(0);
                let kind = classify_runtime_error(&e);
                ScriptError {
                    file: source_path.to_string(),
                    line,
                    kind,
                    message: e.to_string(),
                }
            })
    }
}

/// What kind of failure a hook's runtime error is. A blown operation budget and
/// a blown size or depth limit both recur every frame, so the runner quarantines
/// them; anything else is reported and the script runs again next frame.
fn classify_runtime_error(error: &rhai::EvalAltResult) -> ScriptErrorKind {
    match error {
        rhai::EvalAltResult::ErrorTooManyOperations(_) => ScriptErrorKind::RunawayLoop,
        rhai::EvalAltResult::ErrorDataTooLarge(..) | rhai::EvalAltResult::ErrorStackOverflow(_) => {
            ScriptErrorKind::ResourceLimit
        }
        _ => ScriptErrorKind::Runtime,
    }
}

/// Convert a runtime [`ScriptValue`] into a Rhai `Dynamic` and insert it into `map`.
pub(super) fn insert_rhai_value(
    map: &mut rhai::Map,
    key: &str,
    value: &ScriptValue,
    world: &World,
) {
    let dynamic = match value {
        ScriptValue::F32(v) => rhai::Dynamic::from_float(*v),
        ScriptValue::I32(v) => rhai::Dynamic::from_int(*v as i64),
        ScriptValue::Bool(v) => rhai::Dynamic::from_bool(*v),
        ScriptValue::Str(v) => rhai::Dynamic::from(v.clone()),
        ScriptValue::Vec2(v) => rhai::Dynamic::from(*v),
        ScriptValue::Entity(id) => {
            let target_name = world
                .get::<Name>(*id)
                .map(|name| name.as_str().to_string())
                .unwrap_or_default();
            rhai::Dynamic::from(target_name)
        }
        ScriptValue::Color(c) => {
            let arr = vec![
                rhai::Dynamic::from_float(c[0]),
                rhai::Dynamic::from_float(c[1]),
                rhai::Dynamic::from_float(c[2]),
                rhai::Dynamic::from_float(c[3]),
            ];
            rhai::Dynamic::from_array(arr)
        }
    };
    map.insert(key.into(), dynamic);
}

/// Convert a header default [`ScriptValueData`] into a Rhai `Dynamic` and insert it into `map`.
pub(super) fn insert_rhai_default(
    map: &mut rhai::Map,
    key: &str,
    value: &ScriptValueData,
) {
    let dynamic = match value {
        ScriptValueData::F32(v) => rhai::Dynamic::from_float(*v),
        ScriptValueData::I32(v) => rhai::Dynamic::from_int(*v as i64),
        ScriptValueData::Bool(v) => rhai::Dynamic::from_bool(*v),
        ScriptValueData::Str(v) | ScriptValueData::Entity(v) => rhai::Dynamic::from(v.clone()),
        ScriptValueData::Vec2((x, y)) => rhai::Dynamic::from(glam::Vec2::new(*x, *y)),
        ScriptValueData::Color((r, g, b, a)) => rhai::Dynamic::from_array(vec![
            rhai::Dynamic::from_float(*r),
            rhai::Dynamic::from_float(*g),
            rhai::Dynamic::from_float(*b),
            rhai::Dynamic::from_float(*a),
        ]),
    };
    map.insert(key.into(), dynamic);
}
