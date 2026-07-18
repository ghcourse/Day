//! Local file indexing. Only folders the user explicitly set to "allow" are
//! ever walked; denied folders are never read, indexed, or mentioned by the
//! assistant. Only metadata (name, extension, size, mtime) is stored — file
//! contents are read lazily and only on direct user request.

use crate::db::Store;
use crate::error::Result;
use crate::models::FolderRule;
use chrono::{DateTime, Utc};
use std::path::Path;
use walkdir::WalkDir;

const MAX_FILES_PER_FOLDER: usize = 20_000;
const SKIP_DIRS: &[&str] = &["node_modules", ".git", "target", ".cache", "Library"];

fn should_skip(entry: &walkdir::DirEntry) -> bool {
    // The allowed root itself is exempt — the user chose it, dot-named or not.
    if entry.depth() == 0 {
        return false;
    }
    entry
        .file_name()
        .to_str()
        .map(|n| n.starts_with('.') || SKIP_DIRS.contains(&n))
        .unwrap_or(false)
}

/// (Re)index one allowed folder. Returns the number of files indexed.
pub fn index_folder(store: &Store, folder: &FolderRule) -> Result<i64> {
    if folder.mode != "allow" {
        store.clear_folder_index(&folder.id)?;
        return Ok(0);
    }
    let root = Path::new(&folder.path);
    store.clear_folder_index(&folder.id)?;
    if !root.exists() {
        store.set_folder_indexed(&folder.id, 0, Utc::now())?;
        return Ok(0);
    }

    let mut count: i64 = 0;
    let walker = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !should_skip(e));
    for entry in walker {
        let entry = match entry {
            Ok(e) => e,
            Err(_) => continue, // unreadable entries are skipped, not fatal
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let path = entry.path().to_string_lossy().to_string();
        let name = entry.file_name().to_string_lossy().to_string();
        let ext = entry
            .path()
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let modified: Option<DateTime<Utc>> = meta.modified().ok().map(DateTime::<Utc>::from);
        store.insert_indexed_file(&folder.id, &path, &name, &ext, meta.len() as i64, modified)?;
        count += 1;
        if count as usize >= MAX_FILES_PER_FOLDER {
            break;
        }
    }
    store.set_folder_indexed(&folder.id, count, Utc::now())?;
    store.log("file.index", &folder.path, &format!("Indexed {count} files"))?;
    Ok(count)
}

/// Re-index every allowed folder and purge indexes of denied ones.
pub fn reindex_all(store: &Store) -> Result<()> {
    for folder in store.folders()? {
        index_folder(store, &folder)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::FolderRule;
    use uuid::Uuid;

    #[test]
    fn indexes_allowed_and_purges_denied() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), "hello").unwrap();
        std::fs::write(dir.path().join("b.md"), "world").unwrap();
        std::fs::create_dir(dir.path().join(".hidden")).unwrap();
        std::fs::write(dir.path().join(".hidden/c.txt"), "secret").unwrap();

        let store = Store::open_in_memory().unwrap();
        let mut rule = FolderRule {
            id: Uuid::new_v4().to_string(),
            path: dir.path().to_string_lossy().to_string(),
            mode: "allow".into(),
            file_count: 0,
            indexed_at: None,
        };
        store.upsert_folder(&rule).unwrap();

        let n = index_folder(&store, &rule).unwrap();
        assert_eq!(n, 2, "hidden dirs must not be indexed");

        // Flipping to deny wipes the index.
        rule.mode = "deny".into();
        store.set_folder_mode(&rule.id, "deny").unwrap();
        let n = index_folder(&store, &rule).unwrap();
        assert_eq!(n, 0);
        let folders = store.folders().unwrap();
        assert_eq!(folders[0].file_count, 0);
    }
}
