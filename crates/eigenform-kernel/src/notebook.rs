//! Notebook files (`.eigen.json`): validation, migration, atomic save, examples.
//!
//! Format v1 (see docs/ipc-contract.md). Numeric values inside cached outputs are tagged
//! strings, never JSON floats, so saving and reopening cannot lose digits.
//! v0 (pre-release) stored `cells[].input` and had no cell ids; it is migrated on load.

use serde_json::{json, Value as Json};
use std::fs;
use std::io::Write;
use std::path::Path;

pub const FORMAT: &str = "eigenform-notebook";
pub const CURRENT_VERSION: u64 = 1;

#[derive(Debug, thiserror::Error)]
pub enum NotebookError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a valid notebook: {0}")]
    Invalid(String),
    #[error("notebook version {0} is newer than this app supports ({CURRENT_VERSION}); please update Eigenform")]
    TooNew(u64),
}

fn new_id(prefix: &str, n: usize) -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{prefix}-{t:x}-{n}")
}

/// Validate and migrate to the current version.
pub fn migrate(mut nb: Json) -> Result<Json, NotebookError> {
    let obj = nb.as_object_mut().ok_or_else(|| NotebookError::Invalid("top level must be an object".into()))?;
    let version = obj.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
    if version > CURRENT_VERSION {
        return Err(NotebookError::TooNew(version));
    }
    if version == 0 {
        let cells = obj.get_mut("cells").and_then(|c| c.as_array_mut()).ok_or_else(|| NotebookError::Invalid("missing cells".into()))?;
        for (i, c) in cells.iter_mut().enumerate() {
            let co = c.as_object_mut().ok_or_else(|| NotebookError::Invalid("cell must be an object".into()))?;
            if let Some(src) = co.remove("input") {
                co.insert("source".into(), src);
            }
            co.entry("id").or_insert_with(|| json!(new_id("cell", i)));
            co.entry("kind").or_insert_with(|| json!("code"));
        }
        obj.insert("format".into(), json!(FORMAT));
        obj.insert("version".into(), json!(CURRENT_VERSION));
        obj.entry("id").or_insert_with(|| json!(new_id("nb", 0)));
        obj.entry("title").or_insert_with(|| json!("Untitled"));
        obj.entry("settings").or_insert_with(|| json!({"mode": "arbitrary", "precision": 80, "displayDigits": 20}));
    }
    if obj.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(NotebookError::Invalid(format!("format must be \"{FORMAT}\"")));
    }
    let cells = obj.get("cells").and_then(|c| c.as_array()).ok_or_else(|| NotebookError::Invalid("missing cells array".into()))?;
    let mut seen = std::collections::HashSet::new();
    for c in cells {
        let id = c.get("id").and_then(|i| i.as_str()).ok_or_else(|| NotebookError::Invalid("every cell needs a string id".into()))?;
        if !seen.insert(id.to_string()) {
            return Err(NotebookError::Invalid(format!("duplicate cell id {id}")));
        }
        if c.get("source").and_then(|s| s.as_str()).is_none() {
            return Err(NotebookError::Invalid(format!("cell {id} has no source")));
        }
    }
    Ok(nb)
}

pub fn load(path: &Path) -> Result<Json, NotebookError> {
    let text = fs::read_to_string(path)?;
    let nb: Json = serde_json::from_str(&text).map_err(|e| NotebookError::Invalid(e.to_string()))?;
    migrate(nb)
}

/// Atomic save: write a sibling temp file, fsync, then rename over the target.
pub fn save(path: &Path, nb: &Json) -> Result<(), NotebookError> {
    let mut nb = migrate(nb.clone())?;
    nb["engine"] = json!({"name": crate::ENGINE_NAME, "version": crate::ENGINE_VERSION});
    let text = serde_json::to_string_pretty(&nb).map_err(|e| NotebookError::Invalid(e.to_string()))?;
    write_atomic(path, text.as_bytes())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), NotebookError> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("notebook");
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

pub const EXAMPLES: &[&str] = &[
    include_str!("../../../examples/nearly-degenerate-levels.eigen.json"),
    include_str!("../../../examples/qubit-toolkit.eigen.json"),
    include_str!("../../../examples/exact-and-precision.eigen.json"),
];

pub fn examples() -> Vec<Json> {
    EXAMPLES.iter().map(|s| serde_json::from_str(s).expect("bundled example is valid JSON")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn examples_valid() {
        for e in examples() {
            migrate(e).unwrap();
        }
    }

    #[test]
    fn migrate_v0() {
        let v0 = json!({"cells": [{"input": "1 + 1"}, {"input": "2"}]});
        let nb = migrate(v0).unwrap();
        assert_eq!(nb["version"], 1);
        assert_eq!(nb["cells"][0]["source"], "1 + 1");
        assert!(nb["cells"][1]["id"].is_string());
    }

    #[test]
    fn rejects_newer_and_duplicates() {
        assert!(matches!(migrate(json!({"format": FORMAT, "version": 99, "cells": []})), Err(NotebookError::TooNew(99))));
        let dup = json!({"format": FORMAT, "version": 1, "cells": [{"id": "a", "source": ""}, {"id": "a", "source": ""}]});
        assert!(migrate(dup).is_err());
    }

    #[test]
    fn atomic_roundtrip_preserves_digits() {
        let dir = std::env::temp_dir().join(format!("eigenform-test-{}", std::process::id()));
        let p = dir.join("t.eigen.json");
        let big = "1.0000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001e10000";
        let nb = json!({"format": FORMAT, "version": 1, "id": "n", "title": "t", "settings": {"mode": "arbitrary", "precision": 100, "displayDigits": 20},
            "cells": [{"id": "c1", "kind": "code", "source": "bigfloat(\"1e10000\")", "outputs": {"ok": true, "outputs": [{"kind": "value", "value": {"t": "bigfloat", "v": big, "prec": 100}}]}}]});
        save(&p, &nb).unwrap();
        let back = load(&p).unwrap();
        assert_eq!(back["cells"][0]["outputs"]["outputs"][0]["value"]["v"], big);
        assert_eq!(back["engine"]["name"], crate::ENGINE_NAME);
        let _ = fs::remove_dir_all(dir);
    }
}
