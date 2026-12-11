# ArgenLARP third-party notices

ArgenLARP is distributed under **GPL-3.0-or-later**. The complete license is
in [`LICENSE`](LICENSE). This file records source provenance and does not grant
permission to redistribute proprietary game files, SDK binaries, or driver
components.

## Upstream engineering reference

The VODKA repository was cloned with Git at:

- Repository: <https://github.com/skuza-oss/vodka>
- Reference checkout: `upstream/vodka`
- Recorded revision: `901ec6ca149c3440dbd732abfc98f64d00438ffe`
- Tag: `v0.5.4`
- Integration date: `2026-12-10`
- An additional workstation reference clone is retained outside the product tree.

The official checkout remains pristine. The product runtime,
`runtime/argenlarp.exe`, is built directly from that VODKA pin plus the original
ArgenLARP F10 and executable identity patch in a separate derived worktree.
`argenlarp-launcher.exe` is the ArgenLARP desktop application. The exact patch
and source hashes are recorded in `argenlarp-integration/f10-integration/`.

VODKA source contributions remain attributed to their original contributors
and retain the upstream GPL-3.0-or-later terms. Adapted or independently
implemented ArgenLARP code is identified in its source comments and in
[`docs/upstream-provenance.md`](docs/upstream-provenance.md).

## Bundled and optional dependencies

- D3D12 Agility SDK components retain Microsoft's accompanying license and
  notice files when packaged.
- D3D12 Memory Allocator retains its upstream license and notices under
  `crates/larp-gpu/d3d12ma/`.
- NIS retains its MIT license under `crates/larp-gpu/src/nis/LICENSE.txt`.
- Archivo retains the SIL Open Font License notice at
  `launcher/src/fonts/OFL.txt`.
- SDL3, FidelityFX, DLSS, Streamline, XeSS, WebView2, and other optional
  runtimes are publisher-controlled dependencies. ArgenLARP does not bundle a
  proprietary runtime without a verified redistribution basis; installed or
  downloaded copies retain their publisher notices.

The portable release includes only the pinned D3D12 Agility, SDL3 and AMD
FidelityFX runtime components listed in `runtime/runtime-manifest.json`, with their
publisher licenses. Agility's distributable file list accompanies D3D12Core;
Microsoft's Windows-only redistribution terms apply to that separate component.
The statically incorporated D3D12 Memory Allocator notices are included. NIS
source and its MIT notice are retained in the historical parent source tree;
NIS is not incorporated into this pinned runtime.
DLSS, Streamline, XeSS, Visual C++ and WebView2 are obtained separately from their
publishers. Corresponding ArgenLARP/launcher source and build scripts accompany
the binary distribution as `ArgenLARP-Source.zip`, including the clean GPL VODKA
reference source. Preserve both archives together when distributing this release.

No game executable, game archive, save, dump, proprietary SDK, or driver DLL
is part of the source repository or release packaging workflow.
