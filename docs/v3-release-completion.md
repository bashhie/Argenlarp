# V3 release completion

The release remains `3.0.0-rc.1`, with `argenlarp-launcher.exe` as the normal
entry point and `runtime/argenlarp.exe` as its managed child. This continuation
changes release documentation, build path mapping, launcher drive validation,
packaging and verification. Runtime source, renderer patches, shaders, cache keys,
formats, F10 behavior and profiles retain their sealed source identity.

Historical evidence locations use `<validation-root>` and `<build-root>`.
The F9/F10 report retains `argenlarp-ui-validation-20261211-r1/before` and its
parent evidence directory, together with all existing results and limitations.
Private workstation prefixes are omitted. Public system paths and synthetic
privacy-test fixtures remain intentional. Packaging copies source bytes without
rewriting documentation to conceal leaks.

Use the existing build helpers with `-PublicPaths` for distributable binaries:

```powershell
./tools/build-argenlarp-runtime.ps1 -Worktree <derived-runtime> -TargetDir <runtime-target> -ReferenceDirectory <official-reference> -Candidate -PublicPaths
./tools/perf100/build-matched-launcher.ps1 -RuntimeDirectory <staged-runtime> -TargetDirectory <launcher-target> -OutputRecord <launcher-build-record> -PublicPaths
```

These switches remap Rust/C++ compiler paths and the embedded PDB reference.
They introduce no runtime environment variables. Preserve existing binaries,
symbols and build records before reusing compiler output directories. Existing
shader replacement outputs and user shader/pipeline caches remain intact.

Run `tools/functional-release.py package` with the matched runtime, launcher,
build record, candidate validation and public reports. A clean committed product
tree is required. Both archives record that product commit/tree independently of
the unchanged derived runtime source tree. Then run:

```powershell
python tools/verify-v3.py <archives> <new-extraction-directory> --expected-commit <product-commit> --product-source . --runtime-source <derived-runtime> --private-root <private-build-root>
python -m unittest discover -s tools/tests -v
```

The independent verifier reads both ZIP central directories, decompresses every
entry, verifies CRC, canonical Windows paths, entry types, required product and
developer inputs, internal manifests, extracted bytes and external SHA-256 sums.
It compares all extracted product/runtime sources to their Git trees and all common
Release/Developer files to each other. Privacy checks include PE images, symbols,
UTF-8, UTF-16 and escaped paths; compiler files have no exemption. Reports include
every entry's size, CRC and SHA-256. CLI checks use isolated cache/data folders.

The final command records and independent archive report accompany the archives;
historical measurements remain explicitly historical. Offline BALANCED/FULL warm
preparation medians were 9.60%/5.86% lower in the sampled workload; FAST was within
variation. Cold-cache speedup and full-game startup improvement are not
established. Native FPS, 1%/0.1% lows, gameplay frame times, VRAM, image quality,
interactive F9/F10, DLSS/FG gameplay and platform soak remain NOT VERIFIED.
The frequency-weighted usage manifest remains NOT IMPLEMENTED.

The earlier completion rerun executed 1,358 runtime passing results (including one
nested fixture), zero failures and 32 ignored, using the explicit Agility test
serializer. Launcher: 98 passed. Frontend: 16 passed. Packaging/integration:
33 passed. Additional integration tools: 114 passed. Performance tools: 35
passed and one skipped. TypeScript, lint, production frontend build and frontend
format checks passed. These are automated results, not gameplay measurements.
The first runtime build/test attempts hit the command runner's two-minute
timeout; their logs remain preserved and are not counted as successful runs.
The unchanged launcher Rust sources have pre-existing `cargo fmt --check`
differences; that optional broad style check remains failed, without rewriting
unrelated Rust source for this packaging correction.

Windows development, builds, runtime configuration, packaging and validation use
physical C: and D: paths. Resolve relative build arguments from the product root;
pass explicit output directories outside the source tree. The shared
`tools/windows-paths.ps1` resolver rejects other drive roots and alias-based build
environments before starting a compiler. Launcher configuration likewise rejects
unsupported drive roots without rewriting existing settings.

For public builds, use a neutral directory such as `D:/ArgenLARP Build/source`
and the `-PublicPaths` compiler mappings. An earlier local build used drive
aliases to hide workstation prefixes; this historical method is superseded.
The final delivery removed the two confirmed obsolete SUBST registrations after
verifying their targets and recording directory identities and sentinel hashes.
The physical directories and original files remain intact. Current launcher and
archive checks run with those mappings absent. Full private build records remain
local; public records use documented placeholders and retain their original hashes.

Full PDBs contain linker/toolchain metadata even after compiler path remapping.
They remain preserved locally and are excluded from public distribution. The
Developer reports include exact LLVM exports of public symbol names/addresses,
with their PDB GUID/age checked against each executable. These inventories are
diagnostic evidence, not full source-level PDBs. Reproduce them using
`tools/export-public-symbols.py`; no binary, symbol address or ZIP is patched.
