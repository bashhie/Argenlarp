# V3 build and package validation

Release-completion follow-up: see [the portable packaging procedure](https://github.com/bashhie/Argenlarp/blob/integration/vodka-0.7-f10-complete/docs/v3-release-completion.md).
The results and binary identities below describe the preserved engineering pair.
The public-path rebuild is identified by the regenerated `VERSION-MANIFEST.json`,
build records and independent archive report accompanying the current ZIPs.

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
commands. Developer source, diagnostics, reports and public symbol inventories accompany the
same pair. Optional NVIDIA libraries are explicit publisher prerequisites;
their absence from the archive is documented in `INSTALL-V3.md`.

Preserved engineering runtime SHA-256:
`b7452eb69073fe11f52983382602bfdd4d1023f0abc69d6d4e3718592e10f1d4`.
Preserved engineering matched launcher SHA-256:
`1309a28dd9045e7f2f12325f2396b40408e17ff33651b54f44853552c77f9c22`.
Runtime source tree: `fca888cee80698939c9e2988e4292b30e570f1bf`.
Renderer patch: `57f2bd64141aae78ed262f67e1e6639e0a7c56ea35f815b4d17ca5099745b98f`.
Launcher build commit: `e87dae6871a34c074a345455c194a639b4254bc5`.
Release settings: x86-64-v3, fat LTO, one codegen unit. Both ZIPs use these same
bytes and include the dependency manifest. Later report/tool-only commits do
not alter the pair.

TESTED: production launcher WebView2 IPC checks exact runtime version/manifest,
previews `config` and runs that read-only command with separate preferences and
cache/data paths, exit 0. The initial fixture expected the bare CLI version;
the actual launcher intentionally returns its branded identity prefix. The
fixture was corrected and rerun; no product behavior was changed to satisfy it.

TESTED: an isolated copy with the hash-verified Agility 1.620.2 debug layer
processed the 128-shader FULL sample, 127 valid translations/checks, 13 compute
PSOs created and 13 entries published. No layer-unavailable warning or driver
PSO/root rejection was logged. It runs no game or draw workload and does not
certify resource barriers, queue execution, GPU-based validation or image quality.
