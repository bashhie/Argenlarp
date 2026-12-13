# Whiskey v0.1.1 source audit

Status: **PARTIALLY IMPLEMENTED**. The complete archive has an identity inventory;
semantic review and runtime integration are incomplete. This title does not
certify every subsystem as reviewed or integrated.

The authoritative runtime base is VODKA v0.7.0,
`ad61e45734ef790fe2de3f16e425eb566e48fc2d`. Whiskey's public tag points to
`814c0472b786223fdacd41ffaddbdab2fd2eec8c`, a documentation repository, **not**
the released engine's source commit. The source ZIP does not supply recoverable
engine Git history. Its immutable identity is SHA-256
`80a87ff5ef1868e1f154db9069e0e837df700b088ac5d5aa3314fd1fdd717dcf`, 11,601,591
bytes, 997 files (1,106 ZIP entries including directories). The v0.1.0 source
archive remains preserved at
`b6fec15c313c453eece73f2adfadd0b46b4855fbc8f6db2281a3ec3177c4a261`.

`WHISKEY_FEATURE_INVENTORY.csv` lists every file, raw SHA-256, normalized VODKA
comparison, target runtime path and disposition. 840 files match VODKA and 157
differ or are added. Line-ending normalization is only used for text comparison;
the inventory hashes identify exact source bytes. No release executable, DLL or
DXIL is in the source archive. Binary/data members are the inherited BC texture
table and Whiskey's updater public key. Neither is imported by this continuation.

Reviewed engine areas include cache publication, disk reserve, root-signature
promotion, host binding plans, queue submission cuts, scratch lifetime, alias
pool restrictions, fog bounds, shadow flags and per-hash compiler profiles.
Detailed conclusions are in the implementation matrix and subsystem reports.
The 28,817 added / 4,883 removed lines across Whiskey's crate delta include
experimental replay/work graphs and extensive compiler changes. They are not
accepted wholesale.

The 108 replacement HLSL files and sidecar identities are listed in
`WHISKEY_SHADER_INVENTORY.csv`. All compiled with DXC 1.9.2602.17, SM 6.6,
`main`, HLSL 2021, `-O3 -Qstrip_reflect`, validation enabled. Compiler executable
SHA-256: `073a5d88b2643622905677ef463d1ca3d4dcc7ae4a8295431d36377a57e599d8`.
The compiler report and disassembly are external evidence. Compilation is not
root-signature compatibility, successful execution, visual parity or performance.

104 HLSL files match VODKA v0.7.0. Four changed compute programs
(`2dc364df5d3278b8`, `34fb51b8a0312e82`, `940c2635dc1312f4`,
`f0c91b4d2578f5bf`) require `.cbvs`, `.srvs`, `.tsrvs`, `.tuavs` metadata and
the corresponding host ABI. The fifth changed shader input is the shared
`volumetric_froxel_march.hlsli`. None of these five inputs is activated by this
candidate. The actual active runtime count can differ from 108 because retired
replacements, stage/interface refusals and fallback apply.

License evidence: each project's LICENSE has SHA-256
`230184f60bae2feaf244f10a8bac053c8ff33a183bcc365b4d8b876d2b7f4809`.
Cargo declares GPL-3.0-or-later; retain original contributors and vendored notices.
Whiskey attribution belongs to nerofrizzy and its inherited VODKA/LarpCity
contributors. An engine-author list cannot be reconstructed from the source ZIP;
the documentation tag's author is not evidence of authorship of every file.

The public 34.3 median FPS / RTX 4080 native-4K prologue result remains a
publisher claim, not an ArgenLARP measurement. The separate 40 FPS / RTX 5070 Ti /
4K city claim is **UNVERIFIED**: no matching test record was found in the
preserved source/release material.
