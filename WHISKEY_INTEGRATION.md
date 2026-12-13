# Whiskey, VODKA and Aexis disposition

IMPLEMENTED: pinned VODKA 0.7.0 at
`ad61e45734ef790fe2de3f16e425eb566e48fc2d`, unchanged foundation patch followed
by the reviewed additional candidate patch. GPL attribution is retained.
`SOURCE_INVENTORY.json`, `WHISKEY_FEATURE_INVENTORY.csv`,
`WHISKEY_SHADER_INVENTORY.csv` and `AEXIS_PROVENANCE.csv` retain source evidence.
`WHISKEY_IMPLEMENTATION_MATRIX.md` is the complete disposition matrix.

Retained earlier candidate work: upload/compute dependency boundary with final
lifetime fences intact; fog tile bounds; narrowed unsigned scale guard removal;
budget-aware pressure classification; idle scratch trimming; nonfatal shader
cache publication failures; per-volume cache free-space reserve; Windows adapter,
driver and PIX blob scoping; preservation of user texture detail under pressure.
These are implementation/correctness statements, not measured FPS claims.

Already present in VODKA: direct heap/root resource bindings, actual graphics
and compute queues, GPU_UPLOAD support/fallback, DXGI budgets, alias pools,
pipeline fallback and worker memory admission, Reflection Quality, NGX SR/DLAA,
Streamline FG and its nonfatal 8 GB warning handling.

DEFERRED: Whiskey static descriptor promotion/compact tables (different ABI),
four changed shader replacement interfaces, WaveAnyTrue/profile rewrites,
unproven barrier coalescing, residency-priority changes, larger alias pools and
narrower cross-queue waits. Compilation alone does not establish ABI or visual
equivalence. CPU EcoQoS changes have no demonstrated benefit on the Windows 10
Ryzen 7 5700G target. No entire fork is imported.

EXCLUDED BY DESIGN: alternative launchers/themes, MFG unlockers and work-graph
experiments. ArgenLARP remains the normal entry point. Performance retention
decisions require a controlled native-FPS/visual comparison; see
`NVIDIA_PERFORMANCE_REPORT.md` and `BUILD_VALIDATION.md`.
