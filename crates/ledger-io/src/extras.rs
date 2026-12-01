//! What a newer minor version of Ledger wrote that this version does not know:
//! extra JSON fields and extra files in the zip. They are kept when the file is
//! opened and written back when it is saved, so a save never strips them.
//!
//! The extra fields are found by comparing the file's JSON with what this version
//! makes of it after reading it. Only the difference is kept, as a tree of the same
//! shape. Array elements that have an identity (an `id`, or `row` and `col`) are
//! matched by it, so the fields follow their block, column, cell or merge when
//! others are added, moved or deleted; fields of other array elements are dropped.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::Manifest;

/// Everything kept from a file for writing it back.
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// The manifest as read, and the fields in it this version does not know.
    pub(crate) manifest: Option<(Manifest, Value)>,
    /// Per json file in the zip: the unknown fields.
    pub(crate) fields: BTreeMap<String, Value>,
    /// Files this version does not know, byte for byte.
    pub(crate) files: BTreeMap<String, Vec<u8>>,
}

impl Extras {
    /// True when there is nothing to write back.
    pub fn is_empty(&self) -> bool {
        self.manifest.is_none() && self.fields.is_empty() && self.files.is_empty()
    }

    /// Names of the files in the zip this version does not know.
    pub fn file_names(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// The format version of the file these extras came from.
    pub fn format_version(&self) -> Option<u32> {
        self.manifest.as_ref().map(|(m, _)| m.format_version)
    }
}

/// The identity of an array element: its `id`, or its `row` and `col`.
fn ident(v: &Value) -> Option<String> {
    let o = v.as_object()?;
    if let Some(id) = o.get("id") {
        return Some(format!("id:{id}"));
    }
    Some(format!("rc:{},{}", o.get("row")?, o.get("col")?))
}

/// The parts of `original` that `known` (what this version made of it) lacks.
pub(crate) fn unknown(original: &Value, known: &Value) -> Option<Value> {
    match (original, known) {
        (Value::Object(o), Value::Object(k)) => {
            let mut out = Map::new();
            for (key, ov) in o {
                match k.get(key) {
                    None => _ = out.insert(key.clone(), ov.clone()),
                    Some(kv) => {
                        if let Some(u) = unknown(ov, kv) {
                            out.insert(key.clone(), u);
                        }
                    }
                }
            }
            (!out.is_empty()).then_some(Value::Object(out))
        }
        (Value::Array(o), Value::Array(k)) => {
            let mut out = Map::new();
            for oe in o {
                let Some(id) = ident(oe) else { continue };
                let Some(ke) = k.iter().find(|ke| ident(ke).as_deref() == Some(&id)) else { continue };
                if let Some(u) = unknown(oe, ke) {
                    out.insert(format!("#{id}"), u);
                }
            }
            (!out.is_empty()).then_some(Value::Object(out))
        }
        _ => None,
    }
}

/// Put the unknown fields `extra` back into `target`, without overwriting
/// anything this version wrote.
pub(crate) fn merge(target: &mut Value, extra: &Value) {
    match (target, extra) {
        (Value::Array(items), Value::Object(by_id)) => {
            for (key, u) in by_id {
                let Some(id) = key.strip_prefix('#') else { continue };
                if let Some(item) = items.iter_mut().find(|i| ident(i).as_deref() == Some(id)) {
                    merge(item, u);
                }
            }
        }
        (Value::Object(t), Value::Object(u)) => {
            for (key, uv) in u {
                match t.get_mut(key) {
                    Some(tv) => merge(tv, uv),
                    None => _ = t.insert(key.clone(), uv.clone()),
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn unknown_fields_are_found_and_put_back() {
        let original = json!({
            "title": "t", "future": 1,
            "blocks": [{"id": 1, "text": "a", "glow": true}, {"id": 2, "text": "b"}],
            "cells": [{"row": 1, "col": 2, "input": 5, "note": "hi"}],
        });
        let known = json!({
            "title": "t",
            "blocks": [{"id": 1, "text": "a"}, {"id": 2, "text": "b"}],
            "cells": [{"row": 1, "col": 2, "input": 5}],
        });
        let extra = unknown(&original, &known).unwrap();
        assert_eq!(extra["future"], 1);
        // The user edits: block 1 moves after a new block 3, block 2 is deleted, a field is renamed.
        let mut saved = json!({
            "title": "new",
            "blocks": [{"id": 3, "text": "c"}, {"id": 1, "text": "A"}],
            "cells": [{"row": 1, "col": 2, "input": 6}],
        });
        merge(&mut saved, &extra);
        assert_eq!(saved["future"], 1);
        assert_eq!(saved["title"], "new");
        assert_eq!(saved["blocks"][1]["glow"], true);
        assert_eq!(saved["blocks"][0].get("glow"), None);
        assert_eq!(saved["cells"][0]["note"], "hi");
        assert_eq!(saved["cells"][0]["input"], 6);
    }

    #[test]
    fn nothing_unknown_means_nothing_kept() {
        let v = json!({"a": [1, 2], "b": {"c": 1}});
        assert_eq!(unknown(&v, &v), None);
    }
}
