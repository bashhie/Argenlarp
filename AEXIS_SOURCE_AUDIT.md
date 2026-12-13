# Aexis source audit

Status: **TESTED** for source identities and classification;
**PARTIALLY IMPLEMENTED** for semantic review and adaptations.

Reference repository: <https://git.gtahub.st/Aexis/vodka-aexis>.
Pinned initial commit: `3f886ef1a119fc8a43355193062f97bbbef96618`.
The later repository HEAD observed was
`fae69437b675873b99accf2e0e3c3a26c929baa3`; no later changes are used here.
The initial commit is a root import of **1,033 files and 1,136,149 inserted
lines**, not a diff against VODKA. Large HLSL files account for much of that
count: the largest alone has 40,324 lines. Shader/interface assets occupy
45,534,728 bytes in this snapshot.

After explicitly mapping `apps/victory` to `apps/larp` and
`crates/victory-formats` to `crates/larp-formats`, 881 files match VODKA 0.7.0,
99 additional files match Whiskey v0.1.1, and 53 remain Aexis deltas. The
unmapped comparison gave 857/92/84, demonstrating why renames must be accounted
for. The full raw-byte provenance map is `AEXIS_PROVENANCE.csv`.

The 53 deltas include product branding, localization, runner integration,
launcher save import/update changes, plus small GPU/memory/compiler adaptations.
Vendored D3D12 Memory Allocator and other inherited notices remain separate.
Generated-looking HLSL is source, not proof of a handwritten optimization.
No Aexis executable, icon, theme, runner, signing key or vendored binary is copied.

Reviewed independent deltas:

| Source | Finding | Candidate disposition |
|---|---|---|
| `cardmem.rs`, `host.rs` | Trim idle LIFO scratch chunks below 10 GiB under pressure; retain spike capacity | Adapted against fence-returned pool; automated lifetime/accounting regression |
| `residency.rs`, `resource.rs` | HIGH priority only for committed frame surfaces | DEFERRED pending paging/texture-starvation A/B; not applied to placed mip resources |
| `heaps.rs` | Add explicit emptiness guard; begin trim before target is exhausted | Reviewed; existing allocator clears idle age on reuse, so no proven live-heap bug claimed |
| `emit/bitcode/opt.rs` | Remove zero guards only for unsigned-to-float times positive normal scale | Adapted with explicit <=32-bit input bound and edge-value regression |
| `placement.rs` | EcoQoS and hybrid CPU handling | Whiskey-derived; Windows 10 / homogeneous Zen 3 does not justify adopting hybrid scheduling defaults |
| `updater` | Uses VODKA repository/mirror and runtime-specific rollback | EXCLUDED BY DESIGN as product integration; ArgenLARP retains its own publisher and install catalog |

License: GPL-3.0-or-later per project declaration and Cargo; full GPLv3 LICENSE
hash `230184f60bae2feaf244f10a8bac053c8ff33a183bcc365b4d8b876d2b7f4809`.
Retain Aexis, nerofrizzy, skuza-oss and inherited contributors' notices.
Performance and visual claims are **NOT TESTED** by this source comparison.
