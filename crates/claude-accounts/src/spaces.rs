use crate::desktop::{create_private_dir_all, write_file_atomic};
use crate::sessions::account_org_dirs;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const ORG_BOUND_SPACE_KEYS: [&str; 2] = ["projects", "migration"];

type Space = serde_json::Map<String, serde_json::Value>;
type SpaceFile = serde_json::Map<String, serde_json::Value>;

/// Copies projects (`spaces.json`) from every other `<account>/<org>` folder into the
/// target account's `spaces.json`, stripping `projects` and `migration` on new copies
/// and tracking deleted projects in `seen_path` (`spaces-seen.json`). Files that cannot be
/// read or written are never replaced and are listed in `failed`; a corrupt target or
/// deletion record stops the merge.
pub fn sync_spaces(
    root: &Path,
    account: &str,
    org: &str,
    seen_path: &Path,
    failed: &mut Vec<PathBuf>,
) -> io::Result<usize> {
    let target_dir = root.join(account).join(org);
    let target_path = target_dir.join("spaces.json");

    let mut newest: HashMap<String, Space> = HashMap::new();
    let mut order: Vec<String> = Vec::new();

    for dir in account_org_dirs(root) {
        if dir == target_dir {
            continue;
        }
        let path = dir.join("spaces.json");
        let spaces = match read_spaces(&path) {
            Ok((_, spaces)) => spaces,
            Err(err) => {
                if err.kind() != io::ErrorKind::NotFound {
                    failed.push(path);
                }
                continue;
            }
        };
        for sp in spaces {
            let id = space_id(&sp);
            match newest.get(&id) {
                None => {
                    order.push(id.clone());
                    newest.insert(id, sp);
                }
                Some(cur) if updated_at(&sp) > updated_at(cur) => {
                    newest.insert(id, sp);
                }
                Some(_) => {}
            }
        }
    }

    let (mut file, mut spaces) = match read_spaces(&target_path) {
        Ok(res) => res,
        Err(err) if err.kind() == io::ErrorKind::NotFound => (SpaceFile::new(), Vec::new()),
        Err(_) => {
            failed.push(target_path);
            return Ok(0);
        }
    };

    let key = format!("{account}/{org}");
    // Without the deletion record a deleted project would come back.
    let Ok(mut seen) = read_seen(seen_path) else {
        failed.push(seen_path.to_path_buf());
        return Ok(0);
    };
    let had: BTreeSet<String> = seen.get(&key).into_iter().flatten().cloned().collect();
    let mut index: HashMap<String, usize> = spaces
        .iter()
        .enumerate()
        .map(|(i, sp)| (space_id(sp), i))
        .collect();

    let mut written = 0usize;
    for id in order {
        let Some(src) = newest.get(&id) else {
            continue;
        };
        match index.get(&id).copied() {
            Some(i) if updated_at(src) > updated_at(&spaces[i]) => {
                spaces[i] = refresh_space(&spaces[i], src);
                written += 1;
            }
            None if !had.contains(&id) => {
                spaces.push(copy_space(src));
                index.insert(id, spaces.len() - 1);
                written += 1;
            }
            _ => {}
        }
    }

    if written > 0 {
        let list = serde_json::Value::Array(
            spaces
                .iter()
                .cloned()
                .map(serde_json::Value::Object)
                .collect(),
        );
        file.insert("spaces".to_owned(), list);
        let data = serde_json::to_vec_pretty(&file)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        if create_private_dir_all(&target_dir)
            .and_then(|()| write_file_atomic(&target_path, &data))
            .is_err()
        {
            failed.push(target_path);
            return Ok(0);
        }
    }

    // Keep every id ever synced so a deleted space is not re-created later.
    let mut ids = had;
    ids.extend(spaces.iter().map(space_id));
    seen.insert(key, ids.into_iter().collect());
    if write_seen(seen_path, &seen).is_err() {
        failed.push(seen_path.to_path_buf());
    }
    Ok(written)
}

fn read_spaces(path: &Path) -> io::Result<(SpaceFile, Vec<Space>)> {
    let data = fs::read(path)?;
    let file: SpaceFile =
        serde_json::from_slice(&data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let mut spaces = Vec::new();
    if let Some(raw) = file.get("spaces") {
        let all: Vec<Space> = serde_json::from_value(raw.clone())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        for sp in all {
            if !space_id(&sp).is_empty() {
                spaces.push(sp);
            }
        }
    }
    Ok((file, spaces))
}

fn space_id(sp: &Space) -> String {
    sp.get("id")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_owned()
}

fn updated_at(sp: &Space) -> f64 {
    sp.get("updatedAt").and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn copy_space(src: &Space) -> Space {
    let mut out = src.clone();
    for key in ORG_BOUND_SPACE_KEYS {
        out.remove(key);
    }
    out
}

fn refresh_space(dst: &Space, src: &Space) -> Space {
    let mut out = copy_space(src);
    for key in ORG_BOUND_SPACE_KEYS {
        if let Some(val) = dst.get(key) {
            out.insert(key.to_owned(), val.clone());
        }
    }
    out
}

fn read_seen(path: &Path) -> io::Result<BTreeMap<String, Vec<String>>> {
    match fs::read(path) {
        Ok(data) => {
            serde_json::from_slice(&data).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(err) => Err(err),
    }
}

fn write_seen(path: &Path, seen: &BTreeMap<String, Vec<String>>) -> io::Result<()> {
    let data = serde_json::to_vec_pretty(seen)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    if fs::read(path).is_ok_and(|old| old == data) {
        return Ok(());
    }
    write_file_atomic(path, &data)
}

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::sync_spaces;
    use std::fs;

    #[test]
    fn seen_record_is_written_in_a_stable_order_and_only_when_it_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("sessions");
        let source = root.join("acc-a/org-a");
        fs::create_dir_all(&source).unwrap();
        let ids: Vec<String> = (0..32).map(|i| format!("space-{i:02}")).collect();
        let spaces: Vec<_> = ids.iter().map(|id| serde_json::json!({"id": id})).collect();
        fs::write(
            source.join("spaces.json"),
            serde_json::to_vec(&serde_json::json!({ "spaces": spaces })).unwrap(),
        )
        .unwrap();
        let seen = tmp.path().join("spaces-seen.json");
        let sync = || sync_spaces(&root, "acc-b", "org-b", &seen, &mut Vec::new()).unwrap();

        sync();
        let written = fs::metadata(&seen).unwrap();
        sync();

        let record: serde_json::Value = serde_json::from_slice(&fs::read(&seen).unwrap()).unwrap();
        assert_eq!(record["acc-b/org-b"], serde_json::json!(ids));
        // An atomic rewrite would have replaced the file.
        use std::os::unix::fs::MetadataExt;
        assert_eq!(fs::metadata(&seen).unwrap().ino(), written.ino());
    }
}
