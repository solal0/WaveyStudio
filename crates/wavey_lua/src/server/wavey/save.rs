//! wavey: `Wavey.Save` (spec §20.2), the Wavey-native save slots, on
//! [`wavey_save::Saves`] at `Services::saves`.
//!
//! Values are JSON-compatible only, checked strictly: unlike `JSONEncode`,
//! a function, Instance or `Vector3` is an error, not a silent `null`, so a
//! save never loses data without saying so. Saves are local files, so the
//! `…Async` calls finish before they return; `WriteFailed` fires for every
//! failed write as well as the call raising.

use std::rc::Rc;

use mlua::{Lua, MetaMethod, Result, Table, UserData, UserDataFields, UserDataMethods, Value};
use wavey_save::{ContentType, Error, Info, Saves};

use super::{error, path_arg};
use crate::engine::signal::{self, LuaSignal, Owner, SignalKey};
use crate::plugin::api::Arg;

/// How deep a saved table may nest.
const MAX_DEPTH: usize = 200;

pub(super) type Root = Rc<dyn Fn() -> Option<std::path::PathBuf>>;

fn write_failed() -> SignalKey {
    SignalKey::new(Owner::Service("Wavey"), "Save.WriteFailed")
}

fn saves(root: &Root) -> Result<Saves> {
    root().map(Saves::new).ok_or_else(|| {
        error(
            "UNAVAILABLE",
            "this run has no save folder (Wavey.Save needs a game run by Wavey)",
        )
    })
}

fn code(err: &Error) -> &'static str {
    match err {
        Error::InvalidName(_) => "INVALID_ARGUMENT",
        Error::TooLarge(_) => "LIMIT",
        Error::Corrupt(_) => "CORRUPT",
        Error::NotFound(_) => "NOT_FOUND",
        Error::Io(_) => "IO",
    }
}

fn failed(err: Error) -> mlua::Error {
    error(code(&err), err)
}

fn info_table(lua: &Lua, info: &Info) -> Result<Table> {
    let t = lua.create_table()?;
    t.set("Name", info.name.as_str())?;
    t.set("Modified", info.modified)?;
    t.set("Size", info.size as f64)?;
    t.set("SchemaVersion", info.schema_version)?;
    Ok(t)
}

fn schema_arg(value: Option<f64>) -> Result<u32> {
    match value {
        None => Ok(0),
        Some(n) if n >= 0.0 && n.fract() == 0.0 && n <= u32::MAX as f64 => Ok(n as u32),
        Some(_) => Err(error(
            "INVALID_ARGUMENT",
            "schemaVersion must be a whole number ≥ 0",
        )),
    }
}

pub(super) struct Save(pub(super) Root);

impl UserData for Save {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_function_get("WriteFailed", |lua, _| {
            lua.create_userdata(LuaSignal(write_failed()))
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("Save"));
        methods.add_method("GetSlot", |_, this, name: Value| {
            let name = path_arg(name, "slot name")?;
            // Checked now, so a bad name fails where it is written.
            wavey_save::check_name(&name).map_err(failed)?;
            Ok(Slot {
                root: this.0.clone(),
                name,
            })
        });
        methods.add_method("ListSlots", |lua, this, ()| {
            let list = lua.create_table()?;
            for info in saves(&this.0)?.list() {
                list.push(info_table(lua, &info)?)?;
            }
            Ok(list)
        });
        methods.add_method("DeleteSlot", |_, this, name: Value| {
            let name = path_arg(name, "slot name")?;
            saves(&this.0)?.delete(&name).map_err(failed)
        });
    }
}

struct Slot {
    root: Root,
    name: String,
}

impl Slot {
    fn write(&self, lua: &Lua, kind: ContentType, body: &[u8], schema: u32) -> Result<()> {
        let result = saves(&self.root)?.write(&self.name, kind, body, schema);
        if let Err(err) = result {
            let code = code(&err);
            signal::fire_deferred(
                lua,
                &write_failed(),
                &[Arg::String(self.name.clone()), Arg::String(code.into())],
            )?;
            return Err(failed(err));
        }
        Ok(())
    }

    /// The slot's body and facts; a damaged slot with no sound backup is
    /// empty with `Corrupt = true`, never partial data.
    fn read(&self, lua: &Lua) -> Result<Option<(Vec<u8>, ContentType, Table)>> {
        match saves(&self.root)?.read(&self.name) {
            Ok(None) => Ok(None),
            Ok(Some(loaded)) => {
                if let Some((id, why)) = &loaded.recovered {
                    crate::engine::engine(lua).host.output(
                        crate::LineKind::Warn,
                        format!(
                            "Wavey.Save: slot {:?} was damaged ({why}); read its {id} instead",
                            self.name
                        ),
                    );
                }
                let info = info_table(lua, &loaded.info)?;
                Ok(Some((loaded.body, loaded.info.content_type, info)))
            }
            Err(Error::Corrupt(why)) => {
                crate::engine::engine(lua).host.output(
                    crate::LineKind::Warn,
                    format!("Wavey.Save: slot {:?} is damaged: {why}", self.name),
                );
                let info = lua.create_table()?;
                info.set("Name", self.name.as_str())?;
                info.set("Corrupt", true)?;
                Err(mlua::Error::external(CorruptSlot(info)))
            }
            Err(err) => Err(failed(err)),
        }
    }
}

/// Carries a damaged slot's info out of [`Slot::read`] to the reads,
/// which hand it back with no value.
#[derive(Debug)]
struct CorruptSlot(Table);

impl std::fmt::Display for CorruptSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("corrupt slot")
    }
}

impl std::error::Error for CorruptSlot {}

/// `(nil, info)` for a damaged slot, else the error itself.
fn corrupt_or(err: mlua::Error) -> Result<(Value, Value)> {
    if let mlua::Error::ExternalError(inner) = &err {
        if let Some(CorruptSlot(info)) = inner.downcast_ref::<CorruptSlot>() {
            return Ok((Value::Nil, Value::Table(info.clone())));
        }
    }
    Err(err)
}

impl UserData for Slot {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("Name", |_, this| Ok(this.name.clone()));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::ToString, |_, this, ()| {
            Ok(format!("SaveSlot {}", this.name))
        });
        methods.add_method("ReadAsync", |lua, this, ()| {
            let (body, kind, info) = match this.read(lua) {
                Ok(Some(read)) => read,
                Ok(None) => return Ok((Value::Nil, Value::Nil)),
                Err(err) => return corrupt_or(err),
            };
            if kind != ContentType::Json {
                return Err(error(
                    "INVALID_ARGUMENT",
                    format!(
                        "slot {:?} holds bytes: read it with ReadBytesAsync",
                        this.name
                    ),
                ));
            }
            let json: serde_json::Value = serde_json::from_slice(&body)
                .map_err(|err| error("CORRUPT", format!("slot {:?}: {err}", this.name)))?;
            let value = crate::engine::json::from_json(lua, &json)?;
            Ok((value, Value::Table(info)))
        });
        methods.add_method("ReadBytesAsync", |lua, this, ()| match this.read(lua) {
            Ok(Some((body, _, info))) => {
                Ok((Value::Buffer(lua.create_buffer(body)?), Value::Table(info)))
            }
            Ok(None) => Ok((Value::Nil, Value::Nil)),
            Err(err) => corrupt_or(err),
        });
        methods.add_method(
            "WriteAsync",
            |lua, this, (value, schema): (Value, Option<f64>)| {
                let schema = schema_arg(schema)?;
                let json = to_json(&value, &mut Vec::new())?;
                let body = serde_json::to_vec(&json).map_err(mlua::Error::external)?;
                this.write(lua, ContentType::Json, &body, schema)
            },
        );
        methods.add_method(
            "WriteBytesAsync",
            |lua, this, (data, schema): (Value, Option<f64>)| {
                let schema = schema_arg(schema)?;
                let Value::Buffer(data) = data else {
                    return Err(error(
                        "INVALID_ARGUMENT",
                        format!("data must be a buffer, got {}", data.type_name()),
                    ));
                };
                this.write(lua, ContentType::Bytes, &data.to_vec(), schema)
            },
        );
        methods.add_method("GetInfo", |lua, this, ()| {
            match saves(&this.root)?.info(&this.name) {
                Ok(Some(info)) => Ok(Some(info_table(lua, &info)?)),
                Ok(None) | Err(Error::Corrupt(_)) => Ok(None),
                Err(err) => Err(failed(err)),
            }
        });
        methods.add_method("Exists", |_, this, ()| {
            Ok(matches!(saves(&this.root)?.info(&this.name), Ok(Some(_))))
        });
        methods.add_method("Delete", |_, this, ()| {
            saves(&this.root)?.delete(&this.name).map_err(failed)
        });
        methods.add_method("ListBackups", |lua, this, ()| {
            let list = lua.create_table()?;
            for backup in saves(&this.root)?.backups(&this.name).map_err(failed)? {
                let t = lua.create_table()?;
                t.set("Id", backup.id)?;
                t.set("Modified", backup.modified)?;
                t.set("Size", backup.size as f64)?;
                list.push(t)?;
            }
            Ok(list)
        });
        methods.add_method("RestoreBackupAsync", |_, this, id: Value| {
            let id = path_arg(id, "backup id")?;
            saves(&this.root)?
                .restore(&this.name, &id)
                .map(|_| ())
                .map_err(failed)
        });
    }
}

fn invalid(what: impl std::fmt::Display) -> mlua::Error {
    error("INVALID_ARGUMENT", format!("can't save {what}"))
}

/// A Luau value as JSON, refusing what JSON can't hold (spec §20.2).
fn to_json(value: &Value, seen: &mut Vec<Table>) -> Result<serde_json::Value> {
    use serde_json::Value as J;
    Ok(match value {
        Value::Nil => J::Null,
        Value::Boolean(b) => J::Bool(*b),
        Value::Integer(i) => J::from(*i),
        Value::Number(n) => {
            let n = serde_json::Number::from_f64(*n)
                .ok_or_else(|| invalid(format!("the number {n} (only finite numbers)")))?;
            J::Number(n)
        }
        Value::String(s) => J::String(
            s.to_str()
                .map_err(|_| invalid("a string that is not valid UTF-8"))?
                .to_string(),
        ),
        Value::Table(table) => {
            if seen.iter().any(|t| t == table) {
                return Err(invalid("a table that contains itself"));
            }
            if seen.len() >= MAX_DEPTH {
                return Err(invalid(format!("tables nested over {MAX_DEPTH} deep")));
            }
            seen.push(table.clone());
            let out = table_json(table, seen)?;
            seen.pop();
            out
        }
        other => return Err(invalid(format!("a {}", other.type_name()))),
    })
}

/// An array when the keys are exactly 1..n, an object when they are all
/// strings; anything else (mixed, holes, fractional keys) is refused.
fn table_json(table: &Table, seen: &mut Vec<Table>) -> Result<serde_json::Value> {
    let mut items: Vec<(Value, Value)> = Vec::new();
    for pair in table.pairs::<Value, Value>() {
        items.push(pair?);
    }
    if items.iter().all(|(k, _)| matches!(k, Value::String(_))) && !items.is_empty() {
        let mut map = serde_json::Map::new();
        for (k, v) in &items {
            let Value::String(k) = k else { unreachable!() };
            let key = k
                .to_str()
                .map_err(|_| invalid("a key that is not valid UTF-8"))?
                .to_string();
            map.insert(key, to_json(v, seen)?);
        }
        return Ok(serde_json::Value::Object(map));
    }
    let len = items.len();
    let mut array = vec![serde_json::Value::Null; len];
    let mut filled = vec![false; len];
    for (k, v) in &items {
        let index = match k {
            Value::Integer(i) => Some(*i as f64),
            Value::Number(n) => Some(*n),
            _ => None,
        }
        .filter(|i| i.fract() == 0.0 && *i >= 1.0 && *i <= len as f64)
        .map(|i| i as usize - 1);
        let Some(index) = index.filter(|i| !filled[*i]) else {
            return Err(invalid(
                "a table mixing array and named keys, or with holes",
            ));
        };
        filled[index] = true;
        array[index] = to_json(v, seen)?;
    }
    Ok(serde_json::Value::Array(array))
}
