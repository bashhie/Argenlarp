# Actual V2 versus V3

TESTED: V2 tag `Argenlarp-V2`, commit
`ea4650395b471528b5674fb7929a863f2606a100`, source product `2.0.0-rc.1`.
The actual published 77,658,301-byte ZIP was downloaded and CRC/SHA-256 checked:
`ae9ff74b935619637d764e576d5abea072f1c46b22864614fb1e2f1ce67a2739`.
It has 222 members. Its runtime is 26,937,856 bytes, SHA-256
`73a2f2721af8b463f776ff16c6d0458cdc016d1b6f52a4629dc5b0fa5d6c03b7`;
launcher SHA-256
`0ef1c33d36118a0c3d0b879066179d95f2b3ec926556fd825d953321dcb243c8`.
No V2 binary was launched during this task.

| Category | ArgenLARP V2 | ArgenLARP V3 | Evidence |
|---|---|---|---|
| Runtime | CLI `0.5.4+argenlarp.f10` | CLI `3.0.0-rc.1+vodka.0.7.0` | Archive manifest; V3 extracted CLI |
| VODKA integration | 0.5.4, `901ec6ca149c3440dbd732abfc98f64d00438ffe` | 0.7.0, `ad61e45734ef790fe2de3f16e425eb566e48fc2d` | Hash-bound source patches |
| Whiskey | Published V2 notes do not establish complete Whiskey parity | Existing selective ports and 108-source validation retained | `WHISKEY_INTEGRATION.md`; shader inventory |
| GPU optimization | No measured FPS gain in release description | Existing upload dependency repair retained; new GPU execution gain NOT VERIFIED | Source patch; performance report |
| CPU optimization | No controlled comparative timings published | Bounded offline root reuse; gameplay CPU gain NOT VERIFIED | V3 pipeline measurements |
| Pipeline preparation | No comparable target timing published | Warm 128-input engineering-baseline sample: BALANCED 125 → 113 ms; FULL 256 → 241 ms; not V2 gameplay A/B | CSV; pipeline report |
| Pipeline cache | Earlier manifest and blob implementation | Adapter/driver/PIX scoping, atomic publication; compatible compute reuse | Protected regression; scoped blobs |
| DLSS | Optional publisher components; gameplay pending | Existing NGX/initialization diagnostics retained; candidate gameplay pending | V2 release notes; V3 source/tests |
| Frame Generation | Gameplay pending | Streamline path retained; status visibility independent | Visibility and F10 tests |
| F9 | Native branded diagnostic painter | Recovered painter on 0.7 sampler, Compact → Details → Hidden | Runtime tests; no candidate gameplay claim |
| F10 | Apply/Cancel interface | Autosave, repaired pointer transform, effective `X Oculto` labels | HLE regression tests |
| Resolution | Earlier startup path | Save-before-launch environment, supported monitor modes, successful-present confirmation | Launcher/HLE tests; `RESOLUTION_FIX.md` |
| Memory | No comparable sustained measurement | Memory admission and texture quality protection retained; delta NOT VERIFIED | Source; passive baseline |
| Visual quality | Release stated gameplay pending | Settings and shaders preserved by new preparation work; image comparison NOT VERIFIED | No matched candidate captures |
| Stability | 73 launcher, 14 frontend, 16 native UI, 13 integration and 3 telemetry tests reported; full suite/root serializer pending | Current automated results in V3 build validation | Actual release description versus current logs |

V2's release description explicitly stated gameplay and the full runtime suite
were pending, root-signature serialization was unresolved and no measured
performance improvement was claimed. V3 does not convert those historical
claims into verified gameplay. Cross-platform stable-release soak remains open.
