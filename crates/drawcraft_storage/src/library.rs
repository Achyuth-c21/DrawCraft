//! Versioned local Library catalog; all items contain complete editable scene fragments.
use super::{MAX_BYTES, VERSION, write_atomic};
use drawcraft_scene::Scene;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::BufReader,
    path::{Path, PathBuf},
};

/// Named reusable objects, independent from the document currently open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryItem {
    pub name: String,
    pub scene: Scene,
}

#[derive(Serialize, Deserialize)]
struct Catalog {
    format: String,
    version: u32,
    items: Vec<LibraryItem>,
}

/// The fixed local Library location, distinct from the user's drawing files.
pub fn default_path() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|home| {
            PathBuf::from(home)
                .join(".drawcraft")
                .join("library.drawcraft")
        })
        .ok_or_else(|| "Cannot locate the home directory".into())
}

/// Load and validate every entry; only a missing file is treated as a new empty Library.
pub fn load(path: &Path) -> Result<Vec<LibraryItem>, String> {
    // The uncommitted prototype used .json. Only migrate that exact legacy catalog
    // when no native catalog exists; validate its contents before changing its name.
    let (file, legacy) = match fs::File::open(path) {
        Ok(file) => (file, None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if path.file_name().is_none_or(|n| n != "library.drawcraft") {
                return Ok(Vec::new());
            }
            let legacy = path.with_file_name("library.json");
            match fs::File::open(&legacy) {
                Ok(file) => (file, Some(legacy)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
                Err(e) => return Err(e.to_string()),
            }
        }
        Err(e) => return Err(e.to_string()),
    };
    let info = file.metadata().map_err(|e| e.to_string())?;
    if !info.is_file() || info.len() > MAX_BYTES {
        return Err("Invalid Library file size".into());
    }
    let catalog: Catalog =
        serde_json::from_reader(BufReader::new(file)).map_err(|e| e.to_string())?;
    if catalog.format != "drawcraft-library" || catalog.version != VERSION {
        return Err("Unsupported Library format or version".into());
    }
    validate(&catalog.items)?;
    if let Some(legacy) = legacy {
        // Create the new name without overwriting an existing native file, then remove
        // the old name. Both paths are on the same local filesystem.
        fs::hard_link(&legacy, path).map_err(|e| e.to_string())?;
        fs::remove_file(legacy).map_err(|e| e.to_string())?;
    }
    Ok(catalog.items)
}

/// Validate before atomic replacement; corrupt input is never silently overwritten.
pub fn save(path: &Path, items: &[LibraryItem]) -> Result<(), String> {
    // DrawCraft owns the native extension even though the versioned payload is serialized JSON.
    if path.extension().is_none_or(|e| e != "drawcraft") {
        return Err("Choose a Library filename ending in .drawcraft".into());
    }
    validate(items)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    write_atomic(
        path,
        &Catalog {
            format: "drawcraft-library".into(),
            version: VERSION,
            items: items.to_vec(),
        },
    )
}

fn validate(items: &[LibraryItem]) -> Result<(), String> {
    for item in items {
        if item.name.trim().is_empty() || item.scene.shapes().is_empty() {
            return Err("Library entries require a name and at least one object".into());
        }
        item.scene.validate()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::{Rect, ShapeKind};
    #[test]
    fn round_trip_add_delete_and_reject_corrupt_file() {
        let dir =
            std::env::temp_dir().join(format!("drawcraft-library-test-{}", std::process::id()));
        let path = dir.join("library.drawcraft");
        let _ = fs::remove_file(&path);
        assert!(load(&path).unwrap().is_empty());
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Circle, Rect::new(0., 0., 40., 40.))
            .unwrap();
        let items = vec![LibraryItem {
            name: "Circle".into(),
            scene,
        }];
        save(&path, &items).unwrap();
        assert_eq!(load(&path).unwrap(), items);
        // The pre-release JSON file is safely migrated, not discarded or overwritten.
        let legacy = dir.join("library.json");
        fs::rename(&path, &legacy).unwrap();
        assert_eq!(load(&path).unwrap(), items);
        assert!(path.exists() && !legacy.exists());
        assert!(save(&legacy, &items).is_err());
        save(&path, &[]).unwrap();
        assert!(load(&path).unwrap().is_empty());
        fs::write(&path, "invalid").unwrap();
        assert!(load(&path).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}
