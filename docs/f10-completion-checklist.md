# F10 completion checklist

Resumed from `73bf4ab2060b9b1b0f05a7a65ff1d315be9ab6a0` on
`feat/argenlarp-runtime-center`, preserving its unstaged and untracked work.
The previous continuation also prepared an isolated delivery worktree on
`feat/argenlarp-f10-complete-20261210`, based on `00843c8`.

- [x] Inspect HEAD, branch, staged/unstaged changes, untracked files and processes.
- [x] Recover previous Cargo output: `delivery-check.log` finished successfully;
  `runtime-build.log` has no completion line and no corresponding live builder.
- [x] Confirm `object_detail_distance` at both LOD application boundaries; keep
  `lod_scale` as a legacy file alias. The handover regression covers no-op sets.
- [x] Confirm the world registry test distinguishes renderer-owned
  `texture_detail` from title fields; retain exact target and page assertions.
- [ ] Re-run current registry, title-write and menu lifecycle tests.
- [ ] Fix the metadata tests' module-relative imports for launcher embedding.
- [ ] Audit every row's setter, range, support and application policy; correct
  whole-configuration validation and retain persistence-before-publication.
- [ ] Review rendering, input focus, close cleanup and closed-menu allocations.
- [ ] Build the actual runtime and launcher with existing target directories.
- [ ] Launch the candidate through ARGENLARP Launcher with isolated settings,
  the existing compatible cache, and the actual installation.
- [ ] Verify repeated F10 toggles, every section, Apply/Cancel/Reset, reload,
  restart persistence, window rollback and restored gameplay input in the title.
- [ ] Reach a playable scene and run a sustained gameplay session. Startup
  presentation and pipeline compilation do not satisfy this requirement.
- [ ] Collect comparable closed/open/change samples, frame-time tails, CPU/GPU
  utilization, RAM/VRAM, cache sizes and disk/build impact; state missing data.
- [ ] Run focused formatting, lint, regression and integration checks; inspect
  every failure and preserve the native Windows blob-scoping invariant.
- [ ] Review the complete focused diff and create local focused commits.
- [ ] Publish a PR only after implementation and gameplay validation complete;
  verify its exact repository, branches, status, commits, diff and URL on GitHub.

Evidence is retained outside the repository under
`%LOCALAPPDATA%\Temp\opencode\argenlarp-f10-continuation-20261210`.
