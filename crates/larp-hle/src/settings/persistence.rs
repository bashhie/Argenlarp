//! Cooperates with the launcher's settings.write-lock. Merge disjoint edits
//! against the latest file; reject concurrent changes to the same key.
use super::{Pick, State, file, parse};
use std::path::Path;

pub(super) fn read(path: &Path) -> std::io::Result<file::File> {
    match super::read_text(path) {
        Ok(text) => Ok(file::File::parse(&text)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(file::File::parse("")),
        Err(error) => Err(error),
    }
}

pub(super) fn picked(file: &file::File, index: usize) -> Pick {
    let def = &super::SETTINGS[index];
    file.entries()
        .filter(|e| e.key == def.key)
        .filter_map(|e| parse(def, e.value))
        .last()
        .flatten()
}

pub(super) fn commit(
    path: &Path,
    before: &file::File,
    changes: &[(usize, Pick)],
) -> Result<file::File, String> {
    let lock_path = path.with_extension("write-lock");
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(lock_path)
        .map_err(|e| format!("Cannot open configuration lock: {e}"))?;
    lock.lock()
        .map_err(|e| format!("Cannot lock configuration: {e}"))?;
    let mut latest = if path.exists() {
        read(path).map_err(|e| format!("Cannot read current configuration: {e}"))?
    } else {
        file::File::parse(&before.text())
    };
    for &(index, pick) in changes {
        let def = &super::SETTINGS[index];
        if picked(&latest, index) != picked(before, index) && picked(&latest, index) != pick {
            return Err(format!(
                "{} changed outside F10. Reload configuration before applying; pending edits were retained.",
                def.label
            ));
        }
        latest.set(
            def.key,
            pick.map_or("default", |p| def.choices[p].text),
            def.page,
        );
    }
    validate(&latest)?;
    super::save(path, &latest.text()).map_err(|e| format!("Configuration was not saved: {e}"))?;
    Ok(latest)
}

pub(super) fn validate(file: &file::File) -> Result<(), String> {
    for entry in file.entries() {
        if let Some(def) = super::SETTINGS.iter().find(|d| d.key == entry.key)
            && parse(def, entry.value).is_none()
        {
            return Err(format!(
                "Invalid stored value of {}: {}",
                def.key, entry.value
            ));
        }
    }
    larp_game::settings::validate_combination(|key| {
        let i = super::SETTINGS.iter().position(|d| d.key == key)?;
        picked(file, i).map(|p| super::SETTINGS[i].choices[p].value)
    })
    .map_err(str::to_owned)
}

/// Explicit/open-time reload only; no per-frame filesystem poll.
pub(super) fn publish_reload(s: &mut State, file: file::File) {
    let picks: Vec<_> = (0..s.opts.len()).map(|i| (i, picked(&file, i))).collect();
    s.file = file;
    for (i, pick) in picks {
        if s.opts[i].wanted != pick {
            if s.opts[i].env.is_some() {
                s.opts[i].wanted = pick;
            } else {
                super::menu::publish(s, i, pick);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disjoint_external_dependency_changes_are_checked_before_replacing_disk() {
        let root =
            std::env::temp_dir().join(format!("argenlarp-dependency-merge-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("settings.ini");
        let before = file::File::parse("upscaler=dlss\nframe_generation=off\n");
        let outside = "upscaler=dlss\nframe_generation=2x\n";
        std::fs::write(&path, outside).unwrap();
        let upscaler = super::super::SETTINGS
            .iter()
            .position(|s| s.key == "upscaler")
            .unwrap();
        let off = parse(&super::super::SETTINGS[upscaler], "off").unwrap();
        assert!(
            commit(&path, &before, &[(upscaler, off)])
                .err()
                .unwrap()
                .contains("requires a layer upscaler")
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), outside);
        assert!(validate(&file::File::parse("frame_rate=NaN")).is_err());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(root.join("settings.write-lock")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn concurrent_disjoint_edits_merge_and_same_key_conflicts_preserve_disk() {
        let root = std::env::temp_dir().join(format!("argenlarp-merge-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("settings.ini");
        let before = file::File::parse("; keep\n[picture]\ngamma=15\nframe_rate=30\nfuture=keep\n");
        std::fs::write(
            &path,
            before.text().replace("frame_rate=30", "frame_rate=40"),
        )
        .unwrap();
        let gamma = super::super::SETTINGS
            .iter()
            .position(|s| s.key == "gamma")
            .unwrap();
        let merged = commit(&path, &before, &[(gamma, Some(16))]).unwrap();
        assert!(merged.text().contains("frame_rate=40") && merged.text().contains("future=keep"));
        let bytes = std::fs::read(&path).unwrap();
        assert!(
            commit(&path, &before, &[(gamma, Some(17))])
                .err()
                .unwrap()
                .contains("changed outside")
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_file(root.join("settings.write-lock")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
