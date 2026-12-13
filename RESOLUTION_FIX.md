# Output resolution repair

IMPLEMENTED: the launcher previously constructed the child process environment
before saving that launch's edits. `LARP_RESOLUTION` could therefore contain the
previous selection while disk contained the new one. Settings written by F10
also had only a blind next-mode action, with no displayed saved selection or
actual presentation acknowledgement. Legacy launch overrides can intentionally
supersede the sidecar and are now reported as a conflict.

The output path is F10 selection → validation against Windows display modes →
atomic `argenlarp-launch-settings.json` save → restart notice → launcher
validation → `LARP_RESOLUTION` → title settings/device initialization →
title output-sized buffers → host swapchain → successful Present acknowledgement.
Launch edits now commit before argv/environment construction. Invalid sidecar
values fail validation without rewriting the source file.

F10 enumerates the foreground game window's monitor using MonitorFromWindow,
GetMonitorInfoW and EnumDisplaySettingsW. It intersects actual modes with sizes
the title/runtime can implement and shows available integer refresh rates.
1600×900 uses the existing hosted any-resolution path. No unsupported 1440p,
4K or ultrawide mode is fabricated for a 1080p monitor.

Output changes are RESTART REQUIRED. The title creates output heaps, UI planes,
depth targets and render pools once at startup. A host-only ResizeBuffers call
would resize presentation without rebuilding those title resources. The existing
renderer resize path still waits for outstanding submissions, invalidates target
views and releases FG/Frame Warp resize dependencies when title output changes.

The launcher records the last output acknowledged by a successful DXGI Present,
not by window creation or configuration writes. Failed startup restores that
size, or title default when no working size is known. A newer F10 selection is
preserved instead of overwritten by rollback. Saved named profiles include the
requested output and reject unavailable modes on load.

Borderless uses desktop refresh and aspect fitting; windowed uses a framed
window. Exclusive fullscreen, monitor selection and refresh switching are
UNSUPPORTED. Refresh enumeration is diagnostic, not a claim that a mode was set.
F10 separately reports successfully presented output and upscaler dispatch size.

Available display in this session: 1280×720, 1600×900 and 1920×1080 at
50/59/60/75 Hz. Windows did not enumerate 2560×1440. Actual gameplay transitions,
Alt-Tab and return-to-previous-size results belong in `BUILD_VALIDATION.md`.
