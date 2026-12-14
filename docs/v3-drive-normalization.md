# Physical Windows drive paths

The V3 Windows workflow supports C: and D: as drive-letter roots. Build helpers
resolve relative arguments from the repository containing the helper, independent
of the caller's working directory. Packaging and the independent V3 verifier do
the same. Outputs and validation evidence must be explicitly selected outside the
source and game installations.

`tools/windows-paths.ps1` validates build inputs and Cargo/Rustup/output/temp
environment paths before invoking a compiler. It never creates drive mappings.
`tools/drive-paths.py` validates Python workflow paths and scans every distributed
payload, including PE images, for obsolete drive paths. It handles escaped
separators and UTF-16. Only explicit negative regression fixtures are classified
as examples. No executable, report or documentation exemption exists.

The launcher's existing configuration remains authoritative. Nonempty Windows
paths must select C: or D:; unsupported configurations fail without saving over
the original. Optional component folders may be blank. Selecting a missing
optional folder produces a validation error without creating it or redirecting
output to the game installation. Runtime discovery remains relative to the
portable package, selected directory or explicit configuration. The managed
child's working directory is the runtime directory, with explicit arguments and
the validated environment supplied by the launcher.

During this completion the previous build-root alias was confirmed to reference
the existing D: build directory, and the previous profile alias referenced the
existing C: profile directory. File IDs and hashes identified the same files;
there was no drive-wide copy or migration. The precise private mapping and
original generated records remain in local preservation evidence. Final delivery
removed both confirmed SUBST registrations after checking their physical targets.
The target directory file IDs, top-level entries and sentinel hashes were unchanged
after removal, and both physical drives remained accessible. Physical-path compiler
invocations, archive extraction, manifest validation and launcher sessions are
recorded independently of the removed mappings.

Public builds use a neutral physical directory, for example
`D:/ArgenLARP V3 Build/runtime-source`, and compiler `-PublicPaths` mappings.
Cargo and Rustup homes can reference their existing C: locations through a
neutral C: directory junction when required to keep compiler strings private.
Such a junction must point only to the existing physical C: directory; it does
not introduce another drive root or copy caches. Original caches and compiler
artifacts are preserved. Full PDBs remain local; GUID/age-matched public symbol
inventories are distributed for diagnostics.

Run the regression and package checks with:

```powershell
python -m unittest discover -s tools/tests -v
cargo test --manifest-path launcher/src-tauri/Cargo.toml --locked -- --test-threads=1
python tools/verify-v3.py <archive-directory> <fresh-extraction-directory> --expected-commit <candidate> --product-source . --runtime-source <derived-source>
```

For an extracted Developer source snapshot, initialize its product source index
before running source-inventory tests (`git init` and `git add --all` from
`source/product`). The archive intentionally excludes Git internals; indexing
the extracted source does not change its bytes. Run `cargo metadata --no-deps
--locked --offline` for the product launcher and runtime manifests to validate
their dependency/workspace structure without rebuilding unrelated components.

The independent archive report enumerates all members and classifies any retained
negative fixture. Original records and previous archives are historical evidence;
the regenerated final archives and command records supersede their alias paths.
The final delivery explicitly authorized removal of the two verified obsolete
SUBST mappings. Only their registrations were removed; their physical targets,
original files, caches and historical evidence were preserved. Subsequent launcher
and archive checks run with those mappings absent. Other drive objects must be
investigated before changing them; a matching letter alone never proves an alias.
