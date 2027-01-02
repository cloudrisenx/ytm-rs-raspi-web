//! The dashboard's Sources menu: the user's own audio sources (src/sources.rs), listed,
//! added, tried, switched on and off, and removed. An address may hold a token, so only
//! its host is ever sent to the page.

use serde_json::{Value, json};

use crate::sources::{self, AddError, UserSource};

pub fn list() -> Value {
    let rows: Vec<Value> = sources::current().iter().map(|s| json!({ "id": s.id, "name": s.name, "host": if s.id == "tidal" { "Your Tidal account".to_owned() } else if s.id == "local-flac" { crate::player::local_source::folder_label().map_or_else(|| s.host(), |f| format!("Folder on this Raspberry Pi: {f}")) } else { s.host() }, "enabled": s.enabled, "downloads": s.allow_downloads })).collect();
    json!({ "sources": rows })
}

fn why(e: AddError) -> &'static str {
    match e {
        AddError::BadAddress => "That is not an address a source can have.",
        AddError::Insecure => "Use https, or an address on this network.",
        AddError::Unreachable => "Nothing answered there.",
        AddError::NotAddOn => "That address is not a source.",
        AddError::NoSearch => "That source cannot look songs up.",
        AddError::Declined => "The source turned the request away.",
    }
}

fn save(list: &[UserSource]) -> Result<(), String> {
    sources::save(&crate::data_dir(), list).map_err(|e| format!("{e:#}"))
}

/// Add a source whose address answers, switched on.
pub async fn add(pasted: &str) -> Result<(), String> {
    let found = sources::check(pasted).await.map_err(|e| why(e).to_owned())?;
    let mut all = sources::current().to_vec();
    if all.iter().any(|s| s.url == found.url || s.id == found.id) {
        return Err("That source is in the list already.".into());
    }
    all.push(found);
    save(&all)
}

/// Try the source `id` at its address.
pub async fn test(id: &str) -> Result<(), String> {
    let url = sources::current().iter().find(|s| s.id == id).map(|s| s.url.clone()).ok_or("No such source.")?;
    sources::test(&url).await.map_err(|e| why(e).to_owned())
}

/// Remove (`on` is `None`) or switch on or off the source `id`.
pub fn change(id: &str, on: Option<bool>) -> Result<(), String> {
    let mut all = sources::current().to_vec();
    let at = all.iter().position(|s| s.id == id).ok_or("No such source.")?;
    match on {
        None => drop(all.remove(at)),
        Some(on) => all[at].enabled = on,
    }
    save(&all)
}
