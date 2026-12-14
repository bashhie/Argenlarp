# Cache and historical preservation

## Functional continuation

The running baseline cache was left active and unmodified by engineering tools.
The replacement uses a new byte copy of the previously preserved immutable seed;
no hardlinks or cache deletion are used. Configuration rollback touches only
launch-output sidecars. Source/compiler identity changes produce new cache keys;
old entries remain available for rollback. The full candidate source verification
checks both patches against the clean 0.7 reference rather than changing the
original foundation's approval record.

Status: **TESTED** for the retained pre-run cache's complete SHA-256 rehash.

All **272,814 files / 16,545,481,379 bytes** matched their pre-run hashes:
94,911 shader, 177,892 pipeline, six DirectStorage and five image entries.
Manifest SHA-256:
`344db643c9d4a90d6751201bd317a10f6677b53073d659188cacfc209aaf50b3`.
The rehash report records zero changed/missing entries. Benchmark work uses a
separate writable byte copy; the preserved source cache is not a runtime target.
No cache deletion, reset or manufactured cold-cache claim is authorized by this
implementation. Cold tests require new disposable directories.

The original VODKA/F10 patch remains at
`bb89fb4f89028b412ab6e6dbfc8f057f2d5681c99309663b32f6ce3cfd5897ed`:
979 untouched upstream files, 34 authorized inputs. The continuation adds a
separate patch instead of expanding that historical authorization record.

Publication recovery retains VSH1 and converter version 2, with the same build,
wave, diagnostics and program-rule key inputs. Failed publication cannot poison
a valid translation, and replacement staging never deletes the previous entry.
Native PSO adapter/driver/PIX scoping and incomplete-identity memory-only fallback
remain intact. Unscoped historical blobs are retained but not reused natively.

Fog data rules invalidate only their matching classifier. The candidate's
unsigned-scale optimizer change is registered through the already included
`emit/bitcode/opt.rs` in `larp_shader::sources()`, so its translator identity
changes and translations may be rebuilt under new keys. Old entries remain.
Whiskey's VSH5 ABI is not imported; no misleading cache-compatible claim is made
for the changed compiler source identity.

Historical recovery remains **PARTIALLY IMPLEMENTED**: 330/343 previously
missing files recovered, 13 unresolved. Original runtime Git metadata is still
**BLOCKED**. No replacement evidence is represented as the missing originals.
