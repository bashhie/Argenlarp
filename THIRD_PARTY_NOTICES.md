# ArgenLARP third-party notices

ArgenLARP is distributed under **GPL-3.0-or-later**. The complete license is
in [`LICENSE`](LICENSE). This file records source provenance and does not grant
permission to redistribute proprietary game files, SDK binaries, or driver
components.

## Upstream engineering reference

The VODKA repository was cloned with Git at:

- Repository: <https://github.com/skuza-oss/vodka>
- Reference checkout: `upstream/vodka`
- Current runtime revision: `ad61e45734ef790fe2de3f16e425eb566e48fc2d`
- Tag: `v0.7.0`
- Continuation integration date: `2026-12-13`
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

Whiskey v0.1.1 (nerofrizzy and inherited contributors) is reviewed through its
released source archive, SHA-256
`80a87ff5ef1868e1f154db9069e0e837df700b088ac5d5aa3314fd1fdd717dcf`.
Its documentation tag does not identify an engine-source Git commit. Aexis
reference: `3f886ef1a119fc8a43355193062f97bbbef96618`,
<https://git.gtahub.st/Aexis/vodka-aexis>. Both declare GPL-3.0-or-later.
Adaptations retain source notices in the separate renderer patch and are
identified in `WHISKEY_IMPLEMENTATION_MATRIX.md`. Fog bounds originate in
LarpCity PR #2998. No foreign launcher, trademark, signing key or release binary
is imported. Existing dependency authors and their notices remain applicable.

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
the binary distribution as `ArgenLARP-V3-Developer.zip`, including the exact
derived GPL VODKA source and both hash-bound patches. Preserve both archives
together when distributing this release candidate.

No game executable, game archive, save, dump, proprietary SDK, or driver DLL
is part of the source repository or release packaging workflow.
