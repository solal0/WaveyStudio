//! wavey: the `Wavey` service (spec §11.7, D-05, A-4), served through
//! `Hooks::service` as `game:GetService("Wavey")`.
//!
//! - `Wavey.Data`: any project file, byte for byte (data and text always;
//!   typed assets only when their source is exposed).
//! - `Wavey.Assets`: typed assets by project path: their `wavey://` content
//!   string, their facts, models as instances.
//! - `Wavey.Save`: the game's save slots (`save.rs`).
//!
//! Both read the game's own [`Content`] (`Services::project`), never the
//! host's files. Errors start with a stable code (`[WAVEY_E_NOT_FOUND]`…).
//! Project files are local, so the `…Async` reads finish before they
//! return; the names keep the contract free to yield later.

use std::cell::Cell;
use std::fmt::Display;
use std::rc::Rc;
use std::sync::Arc;

use mlua::{
    AnyUserData, Function, IntoLua, Lua, MetaMethod, Result, Table, UserData, UserDataFields,
    UserDataMethods, Value,
};
use wavey_assets::project::{uri, Content, Entry, Kind};

use super::services::Runtime;
use crate::instance::LuaInstance;

const REGISTRY_KEY: &str = "wavey.service";
/// Most bytes one read hands back.
const MAX_READ: usize = 256 * 1024 * 1024;

type Source = Rc<dyn Fn() -> Option<Arc<dyn Content>>>;

fn error(code: &str, message: impl Display) -> mlua::Error {
    mlua::Error::runtime(format!("[WAVEY_E_{code}] {message}"))
}

fn path_arg(value: Value, what: &str) -> Result<String> {
    match value {
        Value::String(s) => Ok(s.to_str()?.to_string()),
        other => Err(error(
            "INVALID_ARGUMENT",
            format!("{what} must be a string, got {}", other.type_name()),
        )),
    }
}

fn count_arg(value: f64, what: &str) -> Result<usize> {
    if !(value >= 0.0 && value.fract() == 0.0) {
        return Err(error(
            "INVALID_ARGUMENT",
            format!("{what} must be a whole number ≥ 0"),
        ));
    }
    let n = value as u64;
    if n > MAX_READ as u64 {
        return Err(error("LIMIT", format!("{what} is above {MAX_READ} bytes")));
    }
    Ok(n as usize)
}

/// `game:GetService("Wavey")`: one per VM.
pub(super) fn service(lua: &Lua, runtime: &Rc<Runtime>) -> Result<Value> {
    if let Value::UserData(existing) = lua.named_registry_value::<Value>(REGISTRY_KEY)? {
        return Ok(Value::UserData(existing));
    }
    let project = runtime.clone();
    let source: Source = Rc::new(move || project.config.borrow().project.clone());
    let saves = runtime.clone();
    let root: save::Root = Rc::new(move || saves.config.borrow().saves.clone());
    let service = lua.create_userdata(Wavey {
        data: lua.create_userdata(Data(source.clone()))?,
        assets: lua.create_userdata(Assets(source))?,
        save: lua.create_userdata(save::Save(root))?,
    })?;
    lua.set_named_registry_value(REGISTRY_KEY, &service)?;
    Ok(Value::UserData(service))
}

struct Wavey {
    data: AnyUserData,
    assets: AnyUserData,
    save: AnyUserData,
}

impl UserData for Wavey {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("Data", |_, this| Ok(this.data.clone()));
        fields.add_field_method_get("Assets", |_, this| Ok(this.assets.clone()));
        fields.add_field_method_get("Save", |_, this| Ok(this.save.clone()));
        fields.add_field("Name", "Wavey");
        fields.add_field("ClassName", "Wavey");
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("Wavey"));
    }
}

/// The game's content, or none (a run with no project).
fn content(source: &Source) -> Option<Arc<dyn Content>> {
    source()
}

fn find(source: &Source, path: &str) -> Option<(Arc<dyn Content>, Entry)> {
    let content = content(source)?;
    let entry = content.find(path)?;
    Some((content, entry))
}

fn found(source: &Source, path: &str) -> Result<(Arc<dyn Content>, Entry)> {
    find(source, path).ok_or_else(|| error("NOT_FOUND", format!("no project file {path:?}")))
}

/// A file `Wavey.Data` may read, or why not.
fn readable(source: &Source, path: &str) -> Result<(Arc<dyn Content>, Entry)> {
    let (content, entry) = found(source, path)?;
    if !entry.readable {
        return Err(error(
            "PERMISSION",
            format!(
                "{path:?} is a {} asset whose source isn't exposed",
                entry.kind.name()
            ),
        ));
    }
    Ok((content, entry))
}

fn io_error(path: &str, err: std::io::Error) -> mlua::Error {
    match err.kind() {
        std::io::ErrorKind::NotFound => error("NOT_FOUND", format!("{path:?} is gone")),
        _ => error("IO", format!("{path:?}: {err}")),
    }
}

struct Data(Source);

impl UserData for Data {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("Wavey.Data"));
        methods.add_method("Exists", |_, this, path: Value| {
            let path = path_arg(path, "path")?;
            Ok(find(&this.0, &path).is_some())
        });
        methods.add_method("GetSize", |_, this, path: Value| {
            let path = path_arg(path, "path")?;
            Ok(found(&this.0, &path)?.1.size as f64)
        });
        methods.add_method("GetHash", |_, this, path: Value| {
            let path = path_arg(path, "path")?;
            Ok(found(&this.0, &path)?.1.sha256)
        });
        methods.add_method("List", |lua, this, prefix: Option<Value>| {
            let prefix = prefix
                .filter(|v| !v.is_nil())
                .map(|v| path_arg(v, "prefix"))
                .transpose()?;
            let list = lua.create_table()?;
            for entry in content(&this.0).map(|c| c.entries()).unwrap_or_default() {
                if !entry.readable
                    || !prefix
                        .as_ref()
                        .is_none_or(|p| entry.path.starts_with(p.as_str()))
                {
                    continue;
                }
                let item = lua.create_table()?;
                item.set("Path", entry.path.as_str())?;
                item.set("Size", entry.size as f64)?;
                item.set("Kind", entry.kind.name())?;
                list.push(item)?;
            }
            Ok(list)
        });
        methods.add_method("ReadBytesAsync", |lua, this, path: Value| {
            let path = path_arg(path, "path")?;
            let (content, entry) = readable(&this.0, &path)?;
            check_size(&path, entry.size)?;
            let bytes = content
                .read(&entry.guid, None)
                .map_err(|e| io_error(&path, e))?;
            lua.create_buffer(bytes)
        });
        methods.add_method("ReadStringAsync", |lua, this, path: Value| {
            let path = path_arg(path, "path")?;
            let (content, entry) = readable(&this.0, &path)?;
            check_size(&path, entry.size)?;
            let bytes = content
                .read(&entry.guid, None)
                .map_err(|e| io_error(&path, e))?;
            lua.create_string(bytes)
        });
        methods.add_method("OpenAsync", |_, this, path: Value| {
            let path = path_arg(path, "path")?;
            let (content, entry) = readable(&this.0, &path)?;
            Ok(Stream {
                content,
                path,
                guid: entry.guid,
                size: entry.size,
                position: Cell::new(0),
                closed: Cell::new(false),
            })
        });
    }
}

fn check_size(path: &str, size: u64) -> Result<()> {
    if size > MAX_READ as u64 {
        return Err(error(
            "LIMIT",
            format!("{path:?} is {size} bytes; read it with OpenAsync"),
        ));
    }
    Ok(())
}

/// `Wavey.Data:OpenAsync`'s handle: ranged reads of a large file.
struct Stream {
    content: Arc<dyn Content>,
    path: String,
    guid: String,
    size: u64,
    position: Cell<u64>,
    closed: Cell<bool>,
}

impl Stream {
    fn read(&self, lua: &Lua, offset: u64, count: usize) -> Result<Value> {
        if self.closed.get() {
            return Err(error("INVALID_ARGUMENT", "the stream is closed"));
        }
        let bytes = self
            .content
            .read_at(&self.guid, offset, count)
            .map_err(|e| io_error(&self.path, e))?;
        lua.create_buffer(bytes)?.into_lua(lua)
    }
}

impl UserData for Stream {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("Size", |_, this| Ok(this.size as f64));
        fields.add_field_method_get("Position", |_, this| Ok(this.position.get() as f64));
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("DataStream"));
        methods.add_method("ReadAsync", |lua, this, count: f64| {
            let count = count_arg(count, "count")?;
            let at = this.position.get();
            let out = this.read(lua, at, count)?;
            let read = match &out {
                Value::Buffer(b) => b.len() as u64,
                _ => 0,
            };
            this.position.set(at + read);
            Ok(out)
        });
        methods.add_method("ReadAtAsync", |lua, this, (offset, count): (f64, f64)| {
            if !(offset >= 0.0 && offset.fract() == 0.0) {
                return Err(error(
                    "INVALID_ARGUMENT",
                    "offset must be a whole number ≥ 0",
                ));
            }
            let count = count_arg(count, "count")?;
            this.read(lua, offset as u64, count)
        });
        methods.add_method("Seek", |_, this, offset: f64| {
            if !(offset >= 0.0 && offset.fract() == 0.0) {
                return Err(error(
                    "INVALID_ARGUMENT",
                    "offset must be a whole number ≥ 0",
                ));
            }
            this.position.set((offset as u64).min(this.size));
            Ok(())
        });
        methods.add_method("Close", |_, this, ()| {
            this.closed.set(true);
            Ok(())
        });
    }
}

struct Assets(Source);

/// `path` or `path#key`.
fn split_key(path: &str) -> (&str, Option<&str>) {
    match path.split_once('#') {
        Some((path, key)) if !key.is_empty() => (path, Some(key)),
        Some((path, _)) => (path, None),
        None => (path, None),
    }
}

fn info(lua: &Lua, entry: &Entry) -> Result<Table> {
    let info = lua.create_table()?;
    info.set("Guid", entry.guid.as_str())?;
    info.set("Path", entry.path.as_str())?;
    info.set("Kind", entry.kind.name())?;
    info.set("Size", entry.size as f64)?;
    info.set("Hash", entry.sha256.as_str())?;
    info.set("ExposesSource", entry.readable)?;
    Ok(info)
}

/// `AssetService:<method>(Content.fromUri(uri))`, for the editable loaders.
fn editable(lua: &Lua, method: &str, uri: String) -> Result<Value> {
    let call: Function = lua
        .load(
            r#"local method, uri = ...
            return game:GetService("AssetService")[method](
                game:GetService("AssetService"), Content.fromUri(uri))"#,
        )
        .set_name("=Wavey.Assets")
        .into_function()?;
    call.call((method, uri))
}

impl UserData for Assets {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(MetaMethod::ToString, |_, _, ()| Ok("Wavey.Assets"));
        methods.add_method("ResolveContent", |_, this, path: Value| {
            let path = path_arg(path, "path")?;
            let (file, key) = split_key(&path);
            let (_, entry) = found(&this.0, file)?;
            Ok(uri(&entry.guid, key))
        });
        methods.add_method("Exists", |_, this, path: Value| {
            let path = path_arg(path, "path")?;
            Ok(find(&this.0, split_key(&path).0).is_some())
        });
        methods.add_method("GetInfo", |lua, this, path: Value| {
            let path = path_arg(path, "path")?;
            match find(&this.0, split_key(&path).0) {
                Some((_, entry)) => Ok(Value::Table(info(lua, &entry)?)),
                None => Ok(Value::Nil),
            }
        });
        methods.add_method(
            "List",
            |lua, this, (prefix, kind): (Option<Value>, Option<Value>)| {
                let prefix = prefix
                    .filter(|v| !v.is_nil())
                    .map(|v| path_arg(v, "prefix"))
                    .transpose()?;
                let kind = match kind.filter(|v| !v.is_nil()) {
                    Some(v) => {
                        let name = path_arg(v, "kind")?;
                        Some(Kind::from_name(&name).ok_or_else(|| {
                            error("INVALID_ARGUMENT", format!("{name:?} is not an AssetKind"))
                        })?)
                    }
                    None => None,
                };
                let list = lua.create_table()?;
                for entry in content(&this.0).map(|c| c.entries()).unwrap_or_default() {
                    let prefixed = prefix
                        .as_ref()
                        .is_none_or(|p| entry.path.starts_with(p.as_str()));
                    if prefixed && kind.is_none_or(|k| k == entry.kind) {
                        list.push(info(lua, &entry)?)?;
                    }
                }
                Ok(list)
            },
        );
        methods.add_method(
            "PreloadAsync",
            |lua, this, (paths, progress): (Table, Option<Function>)| {
                let paths: Vec<Value> = paths.sequence_values().collect::<Result<_>>()?;
                let failed = lua.create_table()?;
                let total = paths.len();
                for (i, path) in paths.into_iter().enumerate() {
                    let path = path_arg(path, "path")?;
                    if find(&this.0, split_key(&path).0).is_none() {
                        failed.push(path)?;
                    }
                    if let Some(progress) = &progress {
                        progress.call::<()>((i + 1, total))?;
                    }
                }
                let result = lua.create_table()?;
                result.set("Failed", failed)?;
                Ok(result)
            },
        );
        methods.add_method("LoadModelAsync", |lua, this, path: Value| {
            let path = path_arg(path, "path")?;
            let (content, entry) = found(&this.0, &path)?;
            if entry.kind != Kind::Model {
                return Err(error(
                    "UNSUPPORTED",
                    format!("{path:?} is a {} asset, not a Model", entry.kind.name()),
                ));
            }
            // An imported 3D model is its generated prefab (`wavey_project`'s
            // `model::PREFAB`); a `.rbxm`/`.wavey` model is the file itself.
            let bytes = content
                .read(&entry.guid, Some("prefab"))
                .or_else(|_| content.read(&entry.guid, None))
                .map_err(|e| io_error(&path, e))?;
            load_model(lua, &path, &bytes)
        });
        methods.add_method("LoadEditableImageAsync", |lua, this, path: Value| {
            let path = path_arg(path, "path")?;
            let (_, entry) = found(&this.0, &path)?;
            if entry.kind != Kind::Texture {
                return Err(error("UNSUPPORTED", format!("{path:?} is not a Texture")));
            }
            editable(lua, "CreateEditableImageAsync", uri(&entry.guid, None))
        });
        methods.add_method("LoadEditableMeshAsync", |lua, this, path: Value| {
            let path = path_arg(path, "path")?;
            let (file, key) = split_key(&path);
            let (_, entry) = found(&this.0, file)?;
            if entry.kind != Kind::Mesh && key.is_none() {
                return Err(error("UNSUPPORTED", format!("{path:?} is not a Mesh")));
            }
            editable(lua, "CreateEditableMeshAsync", uri(&entry.guid, key))
        });
    }
}

/// A fresh copy of a model file's root (or a `Model` holding its roots
/// when it has several), not yet parented.
fn load_model(lua: &Lua, path: &str, bytes: &[u8]) -> Result<Value> {
    let model = if wavey_xml::is_xml(bytes) {
        std::str::from_utf8(bytes)
            .map_err(|e| e.to_string())
            .and_then(|text| wavey_xml::deserialize(text).map_err(|e| e.to_string()))
    } else {
        wavey_binary::deserialize(bytes).map_err(|e| e.to_string())
    }
    .map_err(|e| error("FORMAT", format!("{path:?}: {e}")))?;
    let ctx = crate::engine::engine(lua).ctx.clone();
    let root = {
        let mut dom = ctx.dom_mut();
        match model.root_refs() {
            [only] => {
                let copy = crate::plugin::loader::copy_tree(&model, *only, &mut dom, None);
                dom.unparent(copy);
                copy
            }
            roots => {
                let name = path.rsplit('/').next().unwrap_or(path);
                let name = name.split('.').next().unwrap_or(name);
                let holder = dom.new_instance("Model", name, None);
                dom.unparent(holder);
                for &child in roots {
                    crate::plugin::loader::copy_tree(&model, child, &mut dom, Some(holder));
                }
                holder
            }
        }
    };
    LuaInstance::new(root, ctx).into_lua(lua)
}

mod save;

#[cfg(test)]
mod tests;
