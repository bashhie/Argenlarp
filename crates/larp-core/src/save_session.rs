//! Cross-process save ownership, shared by the runtime and launcher.
use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

/// Keep the returned file alive for the complete game/import/export operation.
/// The lock lives beside `saves`, so directory swaps cannot replace the lock.
pub fn acquire(title_data: &Path) -> io::Result<File> {
    std::fs::create_dir_all(title_data)?;
    let path = title_data.join(".argenlarp-save-session.lock");
    for entry in path.ancestors() {
        if let Ok(meta) = std::fs::symlink_metadata(entry) {
            let mut link = meta.file_type().is_symlink();
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                link |= meta.file_attributes() & 0x400 != 0;
            }
            if link {
                return Err(io::Error::other(
                    "Save paths cannot contain links or reparse points",
                ));
            }
        }
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.try_lock().map_err(|error| {
        io::Error::other(format!(
            "Save data is in use by another game or save operation: {error}"
        ))
    })?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    #[test]
    fn save_lock_excludes_another_handle_and_releases_on_drop() {
        let root = std::env::temp_dir().join(format!(
            "larp-save-lock-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let first = super::acquire(&root).unwrap();
        assert!(super::acquire(&root).is_err());
        drop(first);
        assert!(super::acquire(&root).is_ok());
        std::fs::remove_file(root.join(".argenlarp-save-session.lock")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
