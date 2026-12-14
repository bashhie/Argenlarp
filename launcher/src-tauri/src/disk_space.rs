//! Check the actual destination quota before staging a complete package.
use anyhow::{Context, Result, ensure};
use std::path::Path;

const RESERVE: u64 = 512 << 20;

pub fn preflight(directory: &Path, staged_bytes: u64) -> Result<()> {
    #[cfg(windows)]
    {
        use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};
        let mut free = 0;
        // SAFETY: valid directory and a live caller-quota output.
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(directory.as_os_str()), Some(&mut free), None, None) }
            .context("Cannot query destination free space; previous installation preserved")?;
        check(free, staged_bytes)?;
    }
    Ok(())
}

fn check(free: u64, staged_bytes: u64) -> Result<()> {
    let required = staged_bytes.checked_add(RESERVE).context("Package size exceeds supported storage")?;
    ensure!(free >= required, "Insufficient destination space: {} MiB available; {} MiB needed including staging reserve. Free space and retry; caches and the installed runtime are preserved.", free >> 20, required >> 20);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staging_space_includes_reserve_and_never_wraps() {
        assert!(check(RESERVE + 123, 123).is_ok());
        assert!(check(RESERVE + 122, 123).is_err());
        assert!(check(u64::MAX, u64::MAX).is_err());
    }
}
