# ArgenLARP V2 native UI architecture

The product source is the pinned VODKA v0.5.4 tree plus the reproducible
ArgenLARP integration patch. `upstream/vodka` is read-only. The historical
root renderer/runtime remains preserved and is not the product build.

| Area | Producer / input | Consumer / ownership |
| --- | --- | --- |
| F9 | `gameinput::perf_key`, edge-triggered F9 removed from title input | `overlay::perf`: Off → Simple → Full; frame sampler and existing raster worker; cached upload retained by submitted command lists |
| Pipelines | Queue admission and attempt guards publish submitted/pending/active/completed/failed; HOLD/AT_PHASES; blob MADE/LOADED and shader-cache hits/misses | Existing progress owner updates at 250 ms during work/completion, parks while idle; overlay top slot; no UI access to queue containers |
| F10 | `gameinput::menu_input` → `settings::menu::input_with_keys`; native key release swallowing and control rebind owner | ArgenLARP `bridge.rs` draft/settings transaction; `appearance.rs` GDI painter; `window.rs` runtime-owned no-activate window |
| GPU overlay | Panel → CPU raster → upload buffer → CopyTextureRegion after game output | Caller retains COM resource clones until command-list retirement; no UI descriptors or game pipeline-state mutation |
| F10 transport | Owned View snapshots cross a mailbox; native title-window geometry/focus events post a wake message | HWND, DC, DIB and fonts belong to painter thread; message-aware wait services owner messages and sleeps indefinitely when settled; focus remains on game |

ArgenLARP's native visual source uses obsidian/slate, warm off-white, mint,
lime action states, Segoe UI body and Bahnschrift headings. The launcher uses
Archivo and a related dark card system; it is a separate Tauri application.
The native runtime does not embed a browser or JavaScript engine.

The redesign shares native tokens, canvas primitives and interruptible motion
between the GPU overlays and F10. GPU copy resources remain under the existing
submission lifetime. Compilation job snapshots use multi-writer atomic publication:
a racing reader skips a sample instead of publishing mixed counts. Cumulative
cache statistics are independent counters, outside the batch total. Completed
exits clear both slot and global visibility flags and release cached uploads;
submitted command lists retain their existing COM clones. F9 remains a read-only
HUD; F10 owns settings interaction.
Unknown totals remain indeterminate and dynamic batch counts are labelled as
queued work, not a fixed percentage of the entire game's compilation.

ReactBits inspiration: AnimatedContent's short fade/translation and AnimatedList's
active-row indication, adapted to bounded native transitions. No React, GSAP,
WebView or third-party component source is introduced into the runtime.
