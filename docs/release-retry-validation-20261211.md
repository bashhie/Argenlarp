# Release retry — 2026-12-11

The launcher build is now implemented. Both requested ZIP archives are produced
by `tools/vodka-native.py package` and independently checked by
`tools/verify-release.py`. The archive manifests, rather than an earlier base
commit alone, identify the delivered source snapshot and executable pair.

The exact previous failure was reproduced:

```text
tauri "build" "--no-bundle" "--locked"
error: unexpected argument '--locked' found
tip: to pass '--locked' as a value, use '-- --locked'
```

This was a Tauri CLI parse error, before the Rust compiler or linker ran.
Both pnpm's script path and its PowerShell exec shim consumed the separator.
The minimal fix calls the installed `@tauri-apps/cli/tauri.js` through Node
directly from the launcher directory, preserving `-- --locked`. The real
release frontend and native launcher then compiled successfully.

Preserved runtime:

- CLI: `argenlarp 0.5.4+argenlarp.f10`
- SHA-256: `73a2f2721af8b463f776ff16c6d0458cdc016d1b6f52a4629dc5b0fa5d6c03b7`
- Integration patch: `181ada1b6893b5457e3820b719612a6767b2fd78470e5437c73d964ccc5160f6`
- Build ID: `901ec6ca149c-20261211165527`
- Release build record: exit code 0, Windows MSVC x64, x86-64-v3, fat LTO,
  one codegen unit. The executable and its full dependency tree were reverified.

Rebuilt launcher:

- Version: `2.0.0-rc.1`
- SHA-256: `0ef1c33d36118a0c3d0b879066179d95f2b3ec926556fd825d953321dcb243c8`
- Approved runtime-manifest digest:
  `b6a2b4aaa949c17ac88a6ba961af8e01203e00fda898b6c136b5601495828a20`

Passed checks and explicit limitations are in the root
[RELEASE_NOTES.md](../RELEASE_NOTES.md). The native renderer fixtures and
automated tests exercise the final unchanged integration sources. The
launcher integration test uses the actual production executable, clears
inherited runtime overrides and confines all writes to new temporary folders.

The packaging option `--allow-unverified-gameplay` is used for this explicitly
uncertified candidate at the user's request. It requires BLOCKED status with
a reason bound to the actual runtime/launcher hashes. All source, binary,
dependency and manifest checks remain mandatory, and incomplete gameplay
records cannot be promoted to VERIFIED IN GAME. Its regressions passed.

No original user settings, saves, runtime data or caches were removed. The
official VODKA checkout, integration patch, corrected vertical capsule painter,
five-size long-list regression and previous evidence were retained.
