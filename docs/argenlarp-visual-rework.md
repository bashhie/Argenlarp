# ArgenLARP native visual rework

The product visual sources are in `argenlarp-integration/f10-integration/`.
`tools/prepare-vodka-f10.py` installs these exact files into a separate checkout
of the pinned runtime, records their hashes, and emits the reproducible patch.

`dashboard.rs` paints the new F9 compact and diagnostic layouts, and the compact
pipeline compiler surface. `panels.rs` maps the existing native sampler's rows
to those layouts without replacing the sampler. Native/displayed frame rates,
frame history/lows, CPU/GPU readings, every memory pool, cache counters and
pipeline failures keep their existing sources. Absent readings remain absent.
The F9 key retains Compact → Diagnostics → Hidden navigation.

`settings_surface.rs` paints F10's framed workspace, persistent side navigation,
page strip, setting cards, contextual inspector, draft indicators and footer
actions. `layout.rs` supplies matching hit regions. The existing bridge still
owns settings transactions: Apply persists before updating runtime; Cancel
discards the draft. Numeric controls support pointer dragging and native key
adjustment. Toggles stage their new value directly.

`window.rs` retains the message-aware worker and focus/capture handoff.
`compositor.rs` animates cached pixels and switch/slider geometry; it does not
rasterize glyphs or allocate new image storage on each animation tick. Settled
and closed windows sleep. `motion.rs` retargets from the current value with a
shared cubic-bezier(0.23, 1, 0.32, 1) easing curve. Entrances use 250 ms, exits
180 ms, controls 160 ms, and sections/dropdowns 200 ms. Windows reduced-motion
preferences settle ongoing transitions and suppress continuous progress sweeps.

The compiler's current-batch progress comes from the retained atomic telemetry.
Unknown totals have an indeterminate sweep. `progress_motion.rs` supplies copy
geometry to the actual D3D12 present path: a small moving highlight is copied
from the retained accent strip, so it moves between telemetry samples without
new GPU resources or a background render loop. Completion fills over 250 ms;
failed attempts get a separate error row. The overlay remains read only;
additional counters are available in F9 Diagnostics.

ReactBits references inspected for this implementation:

- [Animated Content](https://reactbits.dev/animations/animated-content): bounded entrance and section reveal.
- [Animated List](https://reactbits.dev/components/animated-list): moving selection rail.
- [Spotlight Card](https://reactbits.dev/components/spotlight-card): restrained selected/hovered card edge.
- [Glare Hover](https://reactbits.dev/animations/glare-hover): short hover sweep and press feedback.
- [Star Border](https://reactbits.dev/animations/star-border): the compiler's traveling accent.

These are native adaptations. No React, JavaScript, WebView or copied component
implementation is introduced into the runtime.

`tools/native-ui-preview.rs` executes the product painter and compositor directly.
Its numbers are labelled fixtures. `tools/export-native-ui-evidence.py` converts
the native DIB frames to PNG and GIF; it does not construct another interface.
`tools/capture-native-ui.ps1` captures the actual owned runtime window and records
the executable hash, frame times and dimensions. Harness results and gameplay
verification must be reported separately.
