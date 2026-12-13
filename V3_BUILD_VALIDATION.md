# V3 build and package validation

Product: **ArgenLARP V3 3.0.0-rc.1**. Runtime:
`argenlarp 3.0.0-rc.1+vodka.0.7.0`, VODKA pin
`ad61e45734ef790fe2de3f16e425eb566e48fc2d`. The original foundation patch stays
`bb89fb4f89028b412ab6e6dbfc8f057f2d5681c99309663b32f6ce3cfd5897ed`.
The additional patch and all authorized source hashes are recorded in
`argenlarp-integration/whiskey/provenance.json` and verified against the clean
official reference. No historical runtime Git metadata is substituted for this
source identity.

TESTED: launcher Rust suite 98 passed, zero failures; frontend suite 16 passed;
TypeScript, lint and production build passed. Integration/packaging Python
suite: 24 passed. Additional integration tools: 114 passed. Performance tools:
36 executed, one skipped. Tests use isolated output and disposable scratch
paths. Existing hardware/interactive ignored tests remain ignored.

TESTED: independent Agility 1.620.2 serializer check retains root flags `0xd1e`
and emits 160 bytes. A runtime suite invocation without the documented
`ARGENLARP_TEST_AGILITY` failed that fixture on the old system serializer; the
failure log is preserved. A new invalid-input preparation test exposed an early
replacement-state lookup; rejection was moved before the lookup. The final
full-suite result is **1,358 passed results including one nested fixture, zero
failures, 32 ignored**. GPU: 580 passed / 19 ignored. HLE: 296 passed / 3 ignored.
Shader: 172 passed / 7 ignored. CLI: 51 passed / 1 ignored. The protected native
Windows blob-scoping test, malformed compute input rejection, F10 click/save/
reload independence and both root-identity tests passed. Exact artifact
identities are appended below.

The incremental compute-cache regression checks valid retained entries, damaged
and missing entries, unchanged gameplay creation, and cleanup after panic across
threads. The first measured compute implementation restored disposable PSOs and
regressed warm preparation; it was replaced before packaging. Initial launcher
build output was preserved without attribution after the clean-source guard
detected concurrent report edits; the matched launcher uses a later clean build.

The original live runtime/launcher and caches were read-only inputs. Baseline
PID 30220 exited after its log recorded window closed, exit code 0; no stop,
restart, synthetic input, binary replacement or active cache edit was issued.
Launcher PID 29960 remained running at that prior observation; completion CIM
inspection found no game or launcher process. Candidate gameplay is **NOT VERIFIED**.

Archive verification requires both ZIPs to pass CRC, canonical Windows paths,
exact file manifests, SHA256SUMS, clean extraction, PE dependency resolution on
the validation host, matching runtime/launcher identity and extracted CLI
commands. Developer source, diagnostics, reports and symbols accompany the
same pair. Optional NVIDIA libraries are explicit publisher prerequisites;
their absence from the archive is documented in `INSTALL-V3.md`.
