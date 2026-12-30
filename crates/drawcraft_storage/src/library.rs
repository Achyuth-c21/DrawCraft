//! Versioned local Library catalog; all items contain complete editable scene fragments.
use super::{VERSION, read_native, write_atomic};
use drawcraft_scene::Scene;
use serde::{Deserialize, Serialize};
use std::{
    fs,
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
    // Only a genuinely absent catalog is empty; binary decoding failures remain errors.
    if !path.try_exists().map_err(|e| e.to_string())? {
        return Ok(Vec::new());
    }
    let catalog: Catalog = read_native(path)?;
    if catalog.format != "drawcraft-library" || catalog.version != VERSION {
        return Err("Unsupported Library format or version".into());
    }
    validate(&catalog.items)?;
    Ok(catalog.items)
}

/// Validate before atomic replacement; corrupt input is never silently overwritten.
pub fn save(path: &Path, items: &[LibraryItem]) -> Result<(), String> {
    // Use the same native binary envelope as drawing files with the catalog-specific type.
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
        true, // Library retains its existing atomic replacement behavior.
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
        // The retired JSON extension cannot silently replace the native catalog.
        let legacy = dir.join("library.json");
        assert!(save(&legacy, &items).is_err());
        save(&path, &[]).unwrap();
        assert!(load(&path).unwrap().is_empty());
        fs::write(&path, "invalid").unwrap();
        assert!(load(&path).is_err());
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}
