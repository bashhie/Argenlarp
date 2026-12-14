# Comparison with the actual ArgenLARP V2 tag

Reference: `Argenlarp-V2`, commit
`ea4650395b471528b5674fb7929a863f2606a100`, product 2.0.0-rc.1,
VODKA 0.5.4 `901ec6ca149c3440dbd732abfc98f64d00438ffe`.
Its release notes explicitly marked gameplay BLOCKED and claimed no measured
FPS improvement. Those historical automated counts do not certify this build.

| Feature | V2 reference | Current 2.0.0-rc.2 candidate |
|---|---|---|
| Engine pin | VODKA 0.5.4 | Verified VODKA 0.7.0 plus separate hashed patches |
| Native F9 | Branded Runtime Monitor | Recovered painter on 0.7 sampler; Compact/Details/Hidden retained |
| F10 | Native interface with Apply/Cancel | Native Graphics Center with autosave and application policies |
| Output selection | Startup configuration | Actual monitor-mode selector, launch ordering repair, successful-present confirmation and rollback |
| DLSS | Optional publisher components | Existing provider retained; missing dependency diagnosis, initialized/evaluated state separated |
| VSync/tearing | Startup environment controls | Host presentation controls in F10 |
| Informational visibility | Existing overlay toggles | Independently persisted pipeline/FG overrides and notification master |
| Reflection quality | Earlier schema | VODKA 0.7 field, explicitly restart required |
| GPU/CPU speed | No comparative evidence | No comparative improvement claimed without accepted target A/B |
| Cache safety | V2 notes did not certify native blob-scoping parity | Additional adapter/driver/PIX scope and memory-only incomplete-identity regression |

IMPLEMENTED is distinct from TESTED and VERIFIED IN GAME. See the final build
record for actual coverage. Windows AMD/Linux soak and a stable release remain
separate gates; this candidate does not imply those platforms were tested.
