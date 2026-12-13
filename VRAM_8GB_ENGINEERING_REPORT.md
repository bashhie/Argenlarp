# RTX 8 GB memory engineering

Status: **PARTIALLY IMPLEMENTED**; sustained gameplay memory result **NOT TESTED**.

Observed target: RTX 5060 Ti, 8,151 MiB, NVIDIA 621.47; Ryzen 7 5700G,
32 GiB DDR4, Windows 10 build 19045. DXGI process budget/use is distinct from
adapter capacity or the global memory number reported by nvidia-smi.

VODKA 0.7 already queries local and non-local DXGI groups, accounts host memory
pools, gates GPU_UPLOAD heaps on OPTIONS16, retains conventional upload fallback,
uses an alias pool and defers GPU-resource destruction. These are inherited.

The candidate adds NORMAL/CONSTRAINED/CRITICAL classifications from current
budget, usage and VODKA's target margin. F10 reports actual local usage/budget,
remaining headroom, shared usage/budget and status. Unknown metrics stay unknown.
No nominal-8-GB allocation policy is substituted for the DXGI budget.

Aexis-derived scratch trimming only visits free chunks already returned after
submission completion. A low-water sampling window protects recently borrowed
LIFO chunks; the first window is grace. It retains eight small/two large chunks
and retires at most eight 256-KiB plus one 4-MiB chunks per sample. Drops occur
outside the pool lock. The regression establishes **6 MiB** reclaimed in a
synthetic pressure window, not 6 MiB of gameplay VRAM reduction. Upload-backed
chunks can reside in system memory; no physical residency claim follows.

The inherited VODKA `band_drop` can silently lower streamed texture detail under
pressure. ArgenLARP's quality-equivalent candidate honors only the user's chosen
texture drop. Optional caches/copies remain eligible for reclamation. This
choice increases the importance of real pressure/stability validation; it is not
a performance win. No lower texture profile is selected in user configuration.

Aexis HIGH priority for committed frame surfaces is **DEFERRED**. Applying it to
every resource could starve streaming; placed resources must be prioritized via
their heap, not passed as independent committed pageables. No invalid
SetResidencyPriority call is introduced.

Long-session memory growth, FG/DLSS/RR, resolution resets, Alt-Tab, loading,
driver paging and duplication require recorded last-use/fence evidence. A high
number alone is not a leak. No monotonic-growth or leak conclusion is available.
