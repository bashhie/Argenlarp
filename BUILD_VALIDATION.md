# Functional continuation validation — 2026-12-13

This is an engineering candidate, version 2.0.0-rc.2, based on VODKA 0.7.0.
The final execution appendix below is authoritative for run counts and artifacts.
Historical reports are retained as history and do not certify this revision.

Preservation: initial game PID 21544, launcher PID 2160; runtime SHA-256
`c70d654fdeb7ff2457ac571ab9517f7c5a3729f627a97d9b799c267ebad666a7`.
Current directory and mapped runtime: `staged-baseline`; active data/cache are
separate benchmark directories. Source diffs, untracked inputs, settings and log
prefix were copied to a new preservation directory before runtime edits.

Completed during this continuation: 98 native launcher tests, 16 frontend tests,
TypeScript check, frontend lint, production frontend verification,
16 Python integration/packaging tests, and
Agility 1.620.2 root serialization with unchanged `0xd1e` flags (160 bytes).
These are TESTED, not gameplay evidence. The first launcher run found the
1600×900 regression fixture's old allowed-aspect assertion; the correction
passed on the second complete launcher execution.
The initial workspace check failed because the required renderer identity
environment was absent, not because that omission was bypassed. Failed logs
remain preserved and subsequent runs use both patch identities.

Complete source verification passed for 51 authorized source inputs and 970
unchanged upstream files, bound to both patch hashes. Performance-tool tests:
36 executed, one skipped. The immutable VODKA 0.7 reference remains clean.

The complete runtime workspace executed 1,347 passing test results (including
a nested input fixture), one failure and 32 ignored tests. The sole failure was
the original sampler test assuming row zero was the numeric headline after the
restored title row was added. Its timing assertions are retained and now locate
the `Band::Head` row. The complete GPU rerun passed 576 tests with zero failures
and 19 ignored. HLE passed 292 tests with three ignored; shader crate passed 172
with seven ignored, plus interface/source/fog/shadow integration tests. Agility
serialization and the protected Windows blob-scoping regression passed within
the GPU run. Ignored hardware/interactive tests are not counted as passing.

Gameplay, F9/F10 input, output changes, DLSS modes, FG, sustained memory,
visual quality and performance comparison require the final candidate. The
original session stays running until that replacement is built and ready.
No current source change is called VERIFIED IN GAME on baseline screenshots.

The original game and launcher were subsequently observed absent before the
candidate build completed. This session issued no stop, kill, WM_CLOSE or exit
input to those processes. The final log ends at 19:44:53 UTC without an exit
record; its cause is unconfirmed. Final baseline logs, settings and launch
history were preserved separately. Candidate validation uses the isolated copy.
