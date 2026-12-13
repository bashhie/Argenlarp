# F10 Graphics Center

IMPLEMENTED: the existing native ArgenLARP painter and VODKA settings/input owner
provide Graphics, Engineering, Controls, Profiles, Interface and Compatibility.
Graphics has Display, Upscaling, Frame Generation, Quality, Performance, Picture
and Advanced pages. Valid choices autosave before publishing runtime values.

| Area | Actual implementation | Application policy |
|---|---|---|
| Output resolution | Active monitor modes, saved selection and successful-present acknowledgement | RESTART REQUIRED |
| Window mode | Borderless fullscreen / framed window | LIVE SAFE unless fixed by launcher environment |
| VSync | Host DXGI Present interval, including provider fallback | LIVE SAFE |
| Tearing | Present flag only when enabled at swapchain creation; suppressed by VSync | LIVE SAFE |
| HDR | Existing capability/fallback path | RESTART REQUIRED |
| DLSS / FSR / XeSS | Existing providers, gated by initialization readiness | TRANSACTIONAL through title frame reset |
| Upscaler scale | Native/DLAA, ultra quality, quality, balanced, performance, ultra performance; capability restrictions apply | TRANSACTIONAL |
| FG / multiplier / Reflex | Existing provider and multiplier capability checks | LIVE SAFE; XeSS FG needs startup |
| Frame cap | Title's supported 20/30/40/60 targets | Existing live settings hook |
| Texture detail | User-selected full/coarser levels | Existing runtime control; never reduced automatically by this candidate |
| Reflection quality | VODKA 0.7 field | RESTART REQUIRED because upstream reports live-change crashes |
| Other quality fields | Actual title block writers, including shadows, lighting, water, geometry/LOD, particles and RT fields | Explicit existing live/reset/restart rules; experimental host effects remain unverified |
| Diagnostics | GPU/driver, local/shared DXGI budgets, memory pressure, queues, pipeline/cache counts, native frame statistics | Read-only observations |
| Named profiles | Three existing slots, atomic persistence and validated load | Per-setting policy; partial save errors are reported |

Fields with no known runtime reader (`texture_quality`, `desired_fps`,
`graphics_quality_preset`, `sharpen_intensity`) are excluded. Exclusive
fullscreen, monitor/refresh switching and dynamic resolution are UNSUPPORTED.
CPU worker changes and arbitrary memory-budget changes are not invented controls.

The Interface page saves master notification visibility and independent pipeline
and generated-frame overrides. Hiding compilation changes only banner drawing;
compiler workers, priority, synchronization and cache publication continue.
Hiding generated-frame information changes only drawing; it does not touch FG,
multiplier, Reflex or scheduling. Explicit individual overrides can override the
master. Presentation preferences share the sidecar but use distinct fields.

V3 displays `✓ Visible` for effective visibility and uppercase `X Oculto` when
hidden. Inherited settings include `(heredado)` and follow the master. The
click/save/reload regression checks both controls independently through the
native layout hit test and activation path. These are automated interaction
checks; final-candidate gameplay mouse interaction remains NOT VERIFIED.

Every title option retains its description and saved/running values. Additional
host controls explain their real effect. Backend initialization is distinguished
from successful NGX evaluation and from actual presentation.

See `BUILD_VALIDATION.md` for final TESTED / VERIFIED IN GAME coverage. Reachable
title fields do not imply that every visual effect has been verified on this GPU.
# Pointer repair — 2026-12-13

IMPLEMENTED and targeted TESTED: the active `settings_surface.rs` painter used
sidebar domains at x=148–436 and y=254+68*i, tabs at y=202–244 and cards at
x=482–1318. The old hit tester still used horizontal domains at y=20–63,
tabs at y=77–112 and rows at x=33–970. This was stale layout geometry, not an
unexplained DPI offset. `layout::Transform` now supplies the centered 1920×1080
mapping to painting, hover and clicks; control rectangles come from `layout`.
Dropdowns own input until closed and include a mouse Back target. Obsolete
Apply/Cancel controls were removed from the autosave surface. The footer states
when a saved change needs restart. Gameplay evidence is recorded separately.

