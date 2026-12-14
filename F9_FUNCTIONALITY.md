# Native ArgenLARP F9

IMPLEMENTED: recovered the existing `dashboard.rs` / `panels.rs` ArgenLARP
Runtime Monitor, rather than designing another menu. The older V2 integration
generator, `tools/prepare-vodka-f10.py::apply_ui`, records its original wiring.
The VODKA 0.7 foundation omitted that GPU painter and displayed the upstream
text HUD instead. The additional candidate patch restores the painter adapter.

F9 cycles Hidden → Compact → Details → Hidden. Compact shows native FPS,
frame time and the 1% low. Details retains frame history, 1%/0.1% lows, CPU and
busiest-thread samples, RAM, actual DXGI memory budget/use, allocation pools,
shader-cache counts and pipeline activity. Generated/display FPS is separate
and appears only when the provider reports it and its visibility policy allows.

The original native GDI surface feeds the existing D3D12 upload renderer.
The upstream sampler, upload ownership, fence retirement and key owner remain.
There is one F9 instance; the key is consumed on a rising edge and unrelated
keys continue to gameplay. F10 owns settings and retains its separate input
capture. Closing F9 clears its sampler; hidden drawing uses the existing atomic
visibility fast path. No additional gameplay polling thread was introduced.

TESTED and VERIFIED IN GAME results must refer to the final build in
`BUILD_VALIDATION.md`; a recovered painter or passing raster test alone does
not establish gameplay input behavior or zero overhead.
