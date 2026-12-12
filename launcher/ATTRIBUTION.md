# Licensing and attribution

ARGENLARP Desktop is distributed under **GPL-3.0-or-later**, matching the ARGENLARP workspace and VODKA workspace declarations. The full GPL text is in [../LICENSE](../LICENSE). Distributing a launcher binary requires providing its corresponding source, including build scripts and this notice. Bundled dependencies retain their own licenses.

The launcher continues the local VODKA adaptation recovered on 2026-12-09. The
reproducible reference for this product release is
[skuza-oss/vodka](https://github.com/skuza-oss/vodka), tag `v0.5.4`, commit
`901ec6ca149c3440dbd732abfc98f64d00438ffe`. Its launcher source has no
additional per-file copyright headers; existing notices in adapted ARGENLARP
files have been retained. Credit remains with VODKA's contributors for the
original launcher implementation and with ARGENLARP's contributors for the
adaptations.

The 2026-12-11 engineering continuation also adapts VODKA v0.6.0,
`88d765f726927340520885a15d95ec960cc3e2ce`: locale tables, launcher localization,
16:10 settings schema, retention/banner controls and INI-only Frame Warp handling.
`argenlarp-integration/runtime-extreme/vendor-provenance.json` records the exact
upstream inputs. ArgenLARP's existing appearance, profiles, controls and executable
names remain its own. The new launcher binds the reviewed derived source revision
and its runtime hash; this notice does not certify gameplay or a release.

Significant adaptations:

| Component | Source and changes |
| --- | --- |
| Tauri bootstrap and IPC | VODKA `launcher/src-tauri/src/main.rs`: ARGENLARP commands, isolated preferences, asynchronous file/hardware operations, close handling. |
| Runtime process management | VODKA `process.rs`: separate executable/argv/env, reader threads and status events retained; ARGENLARP CLI substituted, unsupported flags removed, Windows rotation corrected, redaction and bounded logging added. |
| Launcher preferences | VODKA `config.rs`: ARGENLARP identity, runtime defaults, path validation, x64 PE checks, storage protections and launcher-only reset. |
| Graphics persistence | VODKA `settings.rs`: ARGENLARP's source definitions used directly; patch-only atomic INI writes, comment/BOM preservation and stale-revision detection. |
| Hardware detection | VODKA `hardware.rs`: Windows DXGI architecture extended to enumerate physical adapters, shared capacity, CPU brand and RAM. |
| Frontend | VODKA's typed invoke/event pattern retained. ARGENLARP pages, design tokens, automatic graphics persistence, quick controls and runtime management use the native runtime contract. Unsupported inherited selections are retained with explicit blocking messages. |
| Runtime packages | VODKA `packages.rs` at `8c515cb` and `4cfce85`: publisher URLs and SHA-256 pins adapted to ARGENLARP library paths; HTTPS/redirect restrictions, bounded staging, cancellation, transaction rollback and backup restoration added. |

The standalone launcher embeds its frontend assets. The combined portable release also includes the pinned Agility, SDL3 and AMD FidelityFX components identified in its release metadata, with publisher notices. On-demand downloads/imports must match source-pinned SHA-256 digests. Verified bytes are distinguished from alternate installed versions; hash verification does not certify hardware support or a digital signature. Publisher runtime licenses apply separately. SDL and Agility package imports retain their pinned license notices; other packages retain their publishers' distribution terms and source links in the catalog. No VODKA self-updater or runtime release distribution is assumed.

The ARGENLARP logo is the existing project asset from `docs/argenlarp-logo.png` (introduced by project PR #7). It is used without distortion; icon generation fits it inside a square. No original game artwork, logos or assets are distributed.

Archivo is Copyright 2020 The Archivo Project Authors (https://github.com/Omnibus-Type/Archivo), under the SIL Open Font License 1.1. The original notice and full license are retained in `src/fonts/OFL.txt`. Fonts were already present in the recovered launcher adaptation. Tauri and its official API/plugins are MIT/Apache-2.0; Vite and TypeScript retain their upstream licenses. The package and Cargo lockfiles record exact dependency versions. Review dependency licenses when redistributing compiled artifacts.

## Advanced launcher continuation — 2026-12-10

VODKA's actual desktop frontend, `pcsetup.rs`, `hardware.rs`, `bindings.rs`,
`config.rs`, `runtimes.rs` and `updater.rs` were inspected at
[`9ce1d887eb00ee79cb7f100540f69634b7e74a04`](https://github.com/skuza-oss/vodka/tree/9ce1d887eb00ee79cb7f100540f69634b7e74a04/launcher).
Existing GPL adaptation notices above remain applicable. The new PC advisor,
desktop shortcut editor, profile/backup tools and staged release downloader are
independent implementations for ArgenLARP's runtime contract. VODKA's in-game
`bindings.ini` editor is not mapped to ArgenLARP's different input system. Its
privileged PC fixes and mirror/self-replacement updater are not imported.
VODKA's `process.rs` synchronizes its theme by serializing a preset and color
tokens into `LARP_OVERLAY_THEME`; its `palette.ts` resolves the same saved token
map into CSS variables. This ArgenLARP runtime has no consumer for that variable,
so the launcher does not emit it or claim runtime theme synchronization.

React Bits by **David Haz** was inspected at
[`c58b18c20c0ef0e22a22b01fec3ae2ff59f5d5e3`](https://github.com/DavidHDev/react-bits/tree/c58b18c20c0ef0e22a22b01fec3ae2ff59f5d5e3).
The applicable upstream notice is **MIT + Commons Clause License Condition v1.0**,
Copyright (c) 2026 David Haz. Its restriction includes selling, sublicensing or
redistributing components themselves, including ported versions. It is not
treated as plain MIT or silently combined with GPL source.

`motion.ts` and `workspace.css` contain independently written, application-specific
WAAPI/CSS behaviors informed by **AnimatedContent**, **FadeContent**,
**GlareHover**, **GradientText** and **ShinyText**. They reproduce interaction
ideas, not upstream component source or APIs. Credit identifies the reference,
not an incorporated React dependency. No React Bits source is bundled or
relicensed. No Commons Clause restriction is added to ArgenLARP's GPL code.

Also evaluated: SplitText (GSAP/SplitText), BlurText and CountUp (Motion),
TextType (GSAP), Magnet, ClickSpark, Aurora, DarkVeil, Particles and GridMotion.
Character-by-character headings and rolling hardware counters were rejected
because they delay reading functional information. Magnet would move a launch
target, and ClickSpark would add visual noise. The current Aurora, DarkVeil and
Particles use WebGL shader renderers; these were rejected for launcher idle
cost. An original static orbital/grid material and finite content entrances
provide depth without a background render loop. No React, GSAP, Motion,
WebGL dependency or additional browser process was introduced.
