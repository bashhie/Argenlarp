# Build ArgenLARP V3 (3.0.0-rc.1 / VODKA 0.7)

Use a new checkout and separate output directories. The historical root runtime
is not the candidate runtime. Rust 1.98.1 MSVC, Windows SDK/C++ tools, DXC,
Python, Node, pnpm and WebView2 are needed on Windows.

Windows workflows use physical C: and D: paths. Build helpers resolve relative
arguments from this product root, and reject ambiguous drive-relative paths.
Use `-PublicPaths` when producing distributable binaries; see
[the path procedure](docs/v3-drive-normalization.md) for compiler mappings and
preserving existing Cargo/Rustup caches without drive-letter aliases.

1. Clone `https://github.com/skuza-oss/vodka.git` into a reference directory and
   check out `ad61e45734ef790fe2de3f16e425eb566e48fc2d` detached. Keep it clean.
2. Add a new detached worktree at the same commit. Apply
   `argenlarp-integration/vodka07/runtime.patch`, followed by
   `argenlarp-integration/whiskey/candidate.patch`. The foundation patch hash is
   `bb89fb4f89028b412ab6e6dbfc8f057f2d5681c99309663b32f6ce3cfd5897ed`.
3. Verify the additional patch against
   `argenlarp-integration/whiskey/provenance.json` and every final source hash.
   Never regenerate provenance to approve unexplained changes.
4. Set `ARGENLARP_PATCH_SHA256` to the foundation digest and
   `ARGENLARP_RENDERER_PATCH_SHA256` to the additional-patch digest. Set
   `VODKA_BUILD_ID` to a unique `ad61e45734ef-...` identifier.
5. Set `CARGO_TARGET_DIR` outside source; release flags are
   `RUSTFLAGS=-C target-cpu=x86-64-v3`, `CARGO_PROFILE_RELEASE_LTO=fat`,
   `CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1`. Run:

   ```powershell
   cargo build --release --locked -p larp --bin argenlarp --target x86_64-pc-windows-msvc
   cargo test --locked -p larp-hle -p larp-gpu -p larp-shader -p larp-pipeline -- --test-threads=1
   ```

6. Agility root-signature tests require
   `ARGENLARP_TEST_AGILITY=<absolute directory containing D3D12Core.dll>\`.
   Hardware/interactive ignored tests must be invoked explicitly and recorded
   separately. Do not count ignored tests as passing.
7. Stage the built executable, matching source-built `target/shader-replace`
   files and pinned dependencies from VODKA's `scripts/get-runtimes.ps1`, with
   publisher licenses. Use a new directory; do not overwrite installed packs.
8. Build the existing launcher with `pnpm install --frozen-lockfile`, `pnpm test`,
   `pnpm typecheck`, `pnpm lint`, `pnpm build`; then Cargo/Tauri with an embedded
   exact runtime hash, manifest hash, runtime source commit and source-tree hash
    (`ARGENLARP_VODKA_SHA256`, `ARGENLARP_VODKA_MANIFEST_SHA256`,
     `ARGENLARP_RUNTIME_SOURCE_COMMIT`, `ARGENLARP_RUNTIME_SOURCE_TREE`).

The Developer archive also includes the exact derived runtime under
`source/runtime` and product inputs under `source/product`. Build the runtime
from that derived directory, using the two recorded patch digests; it already
contains both patches. `tools/v3-runtime.py` is an incremental helper for the
previous continuation, not a replacement for applying the sealed patches to
pristine VODKA. Offline benchmarking uses disposable caches only:
`tools/v3-benchmark.py --before <baseline-exe> --after <candidate-exe>
--corpus <private-extracted-shaders> --output <new-directory> --count 128`.
The benchmark interleaves both implementations with five warm runs per profile;
`--repeats` can increase that count. Driver-global caches are never cleared, so
the first run is cold only for the disposable application cache.
Never distribute the private benchmark corpus. The new code does not change
shader translation output; wave32/wave64 settings remain part of their existing
cache identities.

The current helpers are `tools/build-argenlarp-runtime.ps1 -Candidate`,
`tools/verify-functional-source.py`, `tools/functional-release.py stage`, and
`tools/perf100/build-matched-launcher.ps1`. The latter verifies the 0.7 runtime
manifest before binding the Release launcher. `functional-release.py package`
creates Release/Developer ZIPs from that same pair and verifies clean extraction.
Historical V2 packagers retain their original pins and are not substituted for
the current source contract. The separate candidate patch restores F9 and adds
the output/presentation repairs; the original foundation remains immutable.

Start gameplay through `argenlarp-launcher.exe`. Use copied saves/settings and
a separate compatible cache copy. A successful build does not establish
gameplay, image equivalence or performance. The updater deliberately refuses
automatic downloads until an explicitly trusted ArgenLARP Ed25519 public key is
provisioned at build time; no signing private key belongs in source or packages.
