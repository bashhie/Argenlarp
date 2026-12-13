import logo from '../../docs/argenlarp-logo.png'
import { launchSelects, launchToggles, pathFields } from './controls'
import { LAUNCHER_LANGUAGES } from './i18n'
import { quickSettings } from './quick-settings'
import { runtimePage } from './runtime-page'
import { bytes, escapeHtml as e } from './state'
import type { AppState, Definition, Page } from './types'
import {
  historyPanel,
  keybindsPage,
  profilesPage,
  savesPage,
  setupPage,
  storagePanel,
  updatesPage,
} from './workspace-pages'

const paths = {
  Dashboard:
    '<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/>',
  Play: '<path d="m8 4 12 8-12 8z"/>',
  Graphics: '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8m-4-4v4"/>',
  'PC Setup': '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="m8 11 3 3 5-6M8 21h8"/>',
  Profiles: '<path d="M5 3h11l3 3v15H5zM8 3v6h8M8 21v-7h8v7"/>',
  'Save Games': '<path d="M4 4h16v16H4zM7 4v6h10V4M7 20v-6h10v6"/>',
  Mods: '<path d="M5 3h14v18H5zM8 8h8M8 12h8M8 16h5"/>',
  Runtimes: '<path d="m12 3 9 5-9 5-9-5 9-5Zm-9 9 9 5 9-5M3 16l9 5 9-5"/>',
  Diagnostics: '<path d="M3 12h4l3-8 4 16 3-8h4"/>',
  Settings: '<path d="M4 7h16M4 17h16"/><circle cx="9" cy="7" r="3"/><circle cx="15" cy="17" r="3"/>',
  Keybinds:
    '<rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h1m3 0h1m3 0h1m3 0h1M6 14h1m3 0h7"/>',
  Updates: '<path d="M12 3v12m-4-4 4 4 4-4M4 17v4h16v-4"/>',
}
function icon(page: Page): string {
  return `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">${paths[page]}</svg>`
}
function action(name: string, text: string, cls = '', disabled = false): string {
  return `<button type="button" class="${cls}" data-action="${name}"${disabled ? ' disabled' : ''}>${text}</button>`
}
export function status(s: AppState): string {
  return (
    s.busy ??
    (s.process.active ? s.process.message : s.installation?.ready ? 'Ready to launch' : 'Setup required')
  )
}
function selection(options: [string, string][], current: string): string {
  return options
    .map(([v, l]) => `<option value="${e(v)}"${current === v ? ' selected' : ''}>${e(l)}</option>`)
    .join('')
}
function heading(title: string, description: string): string {
  return `<div class="page-heading"><span class="eyebrow">ARGENLARP WORKSPACE</span><h1>${title}</h1><p>${description}</p></div>`
}
function footer(s: AppState): string {
  return `<footer class="app-footer"><span>ArgenLARP · <span class="version-label">${e(s.boot.appVersion)}</span> · GPL-3.0-or-later</span><span>Hecho con identidad argentina.</span></footer>`
}
export function runButton(s: AppState): string {
  return s.process.active
    ? action('stop', 'Stop operation', 'danger', !!s.busy)
    : action('launch', '▶ &nbsp; Launch ArgenLARP', 'primary play-button', !!s.busy || !s.installation?.ready)
}

export function shell(s: AppState): string {
  return `<header class="titlebar"><span class="caption" data-tauri-drag-region>ArgenLARP</span><button class="window-button" data-action="minimize" aria-label="Minimize">−</button><button class="window-button" data-action="maximize" aria-label="Maximize or restore">□</button><button class="window-button" data-action="close" aria-label="Close">×</button></header>
  <div class="shell"><aside class="sidebar"><div class="brand"><img src="${logo}" alt="ArgenLARP"><small>Desktop launcher</small></div><nav aria-label="Main navigation"><span id="nav-marker" aria-hidden="true"></span>${(Object.keys(paths) as Page[]).map((p) => `<button type="button" data-page="${p}" title="${e(s.config.shortcuts?.[p] || p)}" aria-current="${s.page === p ? 'page' : 'false'}">${icon(p)}<span>${p === 'Settings' ? 'Game & Paths' : p}</span></button>`).join('')}</nav><div class="sidebar-bottom"><div class="status" id="rail-status"><span class="dot ${s.process.failed ? 'bad' : s.installation?.ready ? 'ok' : 'warn'}"></span> ${e(status(s))}</div><div class="argentina"><span class="flag" aria-hidden="true">●</span> ARGENTINA · v${e(s.boot.appVersion)}</div></div></aside>
  <div class="workspace"><div class="topbar"><span class="breadcrumb">WORKSPACE <strong>${s.page}</strong></span><div class="row"><span class="pill">${s.process.active ? 'Runtime active' : 'Local runtime'}</span>${runButton(s)}</div></div><main id="main" tabindex="-1"><div id="notice"></div><div id="page">${renderPage(s)}</div>${footer(s)}</main></div></div><dialog id="dialog" aria-labelledby="dialog-title"></dialog>`
}
export function notice(s: AppState): string {
  return s.notice
    ? `<div class="notice ${s.notice.error ? 'error' : ''}" role="${s.notice.error ? 'alert' : 'status'}"><span>${e(s.notice.text)}</span>${s.notice.error ? action('error-details', 'Details', 'quiet') : ''}${action('dismiss', '×', 'quiet')}</div>`
    : ''
}
export function renderPage(s: AppState): string {
  switch (s.page) {
    case 'Dashboard':
      return dashboard(s)
    case 'Play':
      return play(s)
    case 'Graphics':
      return graphics(s)
    case 'PC Setup':
      return setupPage(s)
    case 'Profiles':
      return profilesPage(s)
    case 'Save Games':
      return savesPage(s)
    case 'Mods':
      return `${heading('Installed components.', 'Inspect native plugins and VISE scripts without loading them.')}<section class="card"><p>Native mods are ${s.config.launch.noMods ? 'disabled' : 'enabled'} for the next launch. Change “Disable mods” in Launch options to control the native loader.</p><button data-action="inspect-mods">Inspect installed mods</button><div id="mods-inventory" aria-live="polite"></div><p class="muted">Compatibility is unverified until the plugin author and runtime ABI agree. No executable downloads or automatic file removal.</p></section>`
    case 'Keybinds':
      return keybindsPage(s)
    case 'Updates':
      return updatesPage(s)
    case 'Runtimes':
      return runtimePage(s)
    case 'Diagnostics':
      return `${diagnostics(s)}${storagePanel(s)}`
    case 'Settings':
      return `${settings(s)}${inheritedFields(s)}`
  }
}
function dashboard(s: AppState): string {
  const gpu = s.hardware?.adapters[0]
  return `<div class="stack"><section class="hero"><div><span class="eyebrow">Tu próxima partida, desde acá.</span><h1>Make it yours.<br><span>Play with ArgenLARP.</span></h1><p>Your runtime, graphics and diagnostics, together in one place.</p><div class="row">${runButton(s)}<button data-page="Play" class="quiet">${s.installation?.ready ? 'Launch details' : 'Set up installation'} ↗</button></div><span class="pill"><span class="dot ${s.installation?.ready ? 'ok' : 'warn'}"></span>${s.installation?.ready ? 'Installation validated' : 'Connect your local installation'}</span></div><img class="hero-logo" src="${logo}" alt="ArgenLARP, Argentine flag identity"></section>
   <section class="grid three" aria-label="Runtime overview"><div class="card stat-card"><div class="label">GRAPHICS ADAPTER · STATIC</div><div class="value">${e(gpu?.name ?? (s.hardware ? 'Unavailable' : 'Detecting…'))}</div><small>${gpu ? `${bytes(gpu.dedicatedBytes)} dedicated memory` : 'Windows DXGI discovery'}</small></div><div class="card stat-card"><div class="label">ARGENLARP RUNTIME</div><div class="value">${e(s.runtimeVersion ?? (s.config.paths.larpExe ? 'Identity not checked' : 'Not selected'))}</div><small>${s.installation?.ready ? 'Verified installation · argenlarp.exe' : 'Choose the ArgenLARP installation on Play'}</small></div><div class="card stat-card"><div class="label">SELECTED CONFIGURATION</div><div class="value">${e(s.config.launch.console === 'default' ? 'Runtime profile default' : s.config.launch.console.toUpperCase())}</div><small>${e(s.snapshot?.values.resolution ?? 'Resolution: runtime default')} · ${e(s.snapshot?.values.upscaler ?? 'Auto upscaler')}</small></div></section>
  <div class="grid"><section class="card"><div class="section-heading"><h2>Ready when you are</h2><button class="quiet" data-page="Play">Manage →</button></div><ul class="check-list"><li><span class="dot ${s.installation?.ready ? 'ok' : 'warn'}"></span><div><strong>${s.installation?.ready ? 'Local installation is ready' : 'Finish installation setup'}</strong><small>${e(s.installation?.message ?? 'Checking selected paths…')}</small></div></li><li><span class="dot"></span><div><strong>Your PC, understood.</strong><small>Read capabilities, check dependencies and see practical recommendations.</small></div></li></ul><div class="row"><button class="quiet" data-page="PC Setup">PC Setup →</button><button class="quiet" data-page="Updates">Official releases →</button></div></section><section class="card"><div class="section-heading"><h2>Recent activity</h2><span class="muted">This session</span></div>${activity(s)}</section></div>${historyPanel(s)}</div>`
}
function activity(s: AppState): string {
  return s.activity.length
    ? `<ul class="activity">${s.activity
        .slice(-5)
        .reverse()
        .map(
          (a) => `<li><time>${e(a.at)}</time><span class="${a.error ? 'bad' : ''}">${e(a.text)}</span></li>`,
        )
        .join('')}</ul>`
    : '<p class="empty">Activity will appear as you configure and use the launcher.</p>'
}
function pathField(s: AppState, field: (typeof pathFields)[number]): string {
  const st = s.installation?.paths.find((p) => p.key === field.key)
  const cache = s.config.paths.cacheDir.replace(/[\\/]+$/, '')
  const derived =
    field.key === 'cacheDir' && cache
      ? `<small class="derived-path">Shader cache: ${e(cache)}\\shaders<br>Default pipeline cache: ${e(cache)}\\pipelines · an explicit override or runtime menu setting takes precedence.</small>`
      : ''
  return `<div class="path-field"><label for="path-${field.key}">${field.label}${field.optional ? ' <small>Optional</small>' : ''}</label><small>${field.help}</small><div class="row"><input id="path-${field.key}" data-path="${field.key}" value="${e(s.config.paths[field.key])}" spellcheck="false" placeholder="${field.optional ? 'Runtime default' : 'Select a location'}"${s.process.active ? ' disabled' : ''}><button data-pick="${field.key}"${s.process.active ? ' disabled' : ''}>Browse…</button></div>${derived}${st ? `<div class="path-note ${st.valid ? 'ok' : 'bad'}">${e(st.message)}</div>` : ''}</div>`
}
function configBar(s: AppState): string {
  return `<div class="savebar" data-unsaved="${s.dirtyConfig}"><span>${s.dirtyConfig ? 'Unsaved launcher changes' : 'Launcher preferences saved'} · apply on next launch</span><div class="row">${action('revalidate', 'Revalidate', '', !!s.busy)}${action('save-config', 'Save preferences', 'primary', !s.dirtyConfig || !!s.busy)}</div></div>`
}
function play(s: AppState): string {
  return `${heading('Your next session starts here.', 'A local runtime. Your settings. Everything ready in one place.')}<div class="stack">${playHero(s)}<div class="launch-layout">${quickSettings(s)}${launchReadiness(s)}</div><div class="grid"><section class="card"><div class="section-heading"><div><h2>Installation</h2><p>Validation reads file headers and checks required archives.</p></div><span class="pill ${s.installation?.ready ? 'ok' : 'warn'}">${s.installation?.ready ? 'Validated' : 'Setup required'}</span></div>${pathFields
    .slice(0, 3)
    .map((f) => pathField(s, f))
    .join(
      '',
    )}${s.installation?.missingFiles.length ? `<small class="bad">Missing archives: ${e(s.installation.missingFiles.join(', '))}</small>` : ''}</section><section class="card"><div class="section-heading"><div><h2>Launch options</h2><p>VODKA v0.7.0; unsupported legacy controls are reported before launch.</p></div></div>${launchSelects
    .slice(0, 2)
    .map((f) => launchField(s, f))
    .join('')}${launchToggles
    .slice(0, 2)
    .map((f) => toggleField(s, f))
    .join(
      '',
    )}<div class="field"><div><label>Runtime version</label><small>${e(s.runtimeVersion ?? s.versionError ?? 'Read --version from the selected executable on request.')}</small></div>${action('version', 'Check version', '', !!s.busy || !s.config.paths.larpExe)}</div></section></div>${processPanel(s)}${configBar(s)}</div>`
}
function playHero(s: AppState): string {
  const values = s.snapshot?.values ?? {}
  const gpu = s.hardware?.adapters[0]
  const previous = s.history?.find((entry) => entry.kind === 'play')
  return `<section class="launch-hero"><div class="launch-art" aria-hidden="true"><span class="orbit orbit-one"></span><span class="orbit orbit-two"></span><span class="orbit orbit-three"></span><img src="${logo}" alt=""></div><div class="launch-copy"><span class="pill ${s.installation?.ready ? 'ok' : 'warn'}"><span class="dot"></span>${s.process.active ? e(s.process.message) : s.installation?.ready ? 'INSTALLATION READY' : 'CONNECT YOUR INSTALLATION'}</span><h2>Your world.<br><span class="gradient-heading">At your command.</span></h2><p>${e(gpu?.name ?? 'Hardware detection in progress')}<br>${e(s.runtimeVersion ?? 'Select a runtime and check its version below.')}</p><div class="row launch-primary">${runButton(s)}<button class="quiet" data-action="preview"${s.busy ? ' disabled' : ''}>Review launch ↗</button></div><small>${previous ? `Last game launch: ${e(new Date(previous.started * 1000).toLocaleString())} · ${previous.failed ? 'Exited with an error' : previous.ended ? 'Session ended' : 'No completion recorded'}` : 'Your launch history will appear here after your first session.'}</small></div><div class="launch-strip"><div><span>CONSOLE</span><strong>${e(s.config.launch.profile !== 'default' ? s.config.launch.profile : s.config.launch.console === 'default' ? 'Runtime default' : s.config.launch.console.toUpperCase())}</strong></div><div><span>RESOLUTION</span><strong>${e(values.resolution ?? 'Automatic')}</strong></div><div><span>UPSCALER</span><strong>${e(values.upscaler?.toUpperCase() ?? 'Automatic')} · ${e(values.upscaler_mode ?? 'Auto')}</strong></div><div><span>FRAME GENERATION</span><strong>${e(values.frame_generation ?? 'Runtime default')}</strong></div></div></section><div class="quick-actions"><button data-location="game">Open game folder ↗</button><button data-location="cache">Open cache ↗</button><button data-action="validate-installation"${s.busy ? ' disabled' : ''}>Validate installation</button><button data-page="PC Setup">Check this PC →</button></div>`
}
function launchReadiness(s: AppState): string {
  const gpu = s.hardware?.adapters[0]
  return `<aside class="stack launch-sidebar"><section class="card"><span class="eyebrow">BEFORE YOU PLAY</span><h2>Launch readiness</h2><ul class="check-list"><li><span class="dot ${s.installation?.ready ? 'ok' : 'warn'}"></span><div><strong>Game installation</strong><small>${e(s.installation?.message ?? 'Reading selected paths…')}</small></div></li><li><span class="dot ${s.snapshot ? 'ok' : 'warn'}"></span><div><strong>Graphics configuration</strong><small>${s.snapshot ? 'Manifest-scoped settings loaded' : 'Choose your installation and data folder'}</small></div></li><li><span class="dot ${gpu?.d3d12 ? 'ok' : 'warn'}"></span><div><strong>Direct3D 12</strong><small>${gpu?.d3d12 ? 'Windows device probe passed' : 'Run PC Setup to inspect capabilities'}</small></div></li></ul><button class="quiet" data-page="Runtimes">Check runtime libraries →</button></section><section class="card"><span class="eyebrow">YOUR GRAPHICS CARD</span><h3>${e(gpu?.name ?? 'Detecting…')}</h3><div class="metric">${bytes(gpu?.dedicatedBytes)}</div><small>Dedicated VRAM · capacity</small><p class="muted">${e(gpu?.driver ? `Driver ${gpu.driver}` : 'Driver not reported')}</p><button class="quiet" data-page="Profiles">Saved graphics profiles →</button></section></aside>`
}
function launchField(s: AppState, f: (typeof launchSelects)[number]): string {
  return `<div class="field"><div><label for="launch-${f.key}">${f.label}</label><small>${f.help}</small></div><select id="launch-${f.key}" data-launch="${f.key}"${s.process.active ? ' disabled' : ''}>${selection(f.options, String(s.config.launch[f.key]))}</select></div>`
}
function toggleField(s: AppState, f: (typeof launchToggles)[number]): string {
  return `<div class="field"><div><label for="launch-${f.key}">${f.label}</label><small>${f.help}</small></div><input id="launch-${f.key}" type="checkbox" data-launch="${f.key}"${s.config.launch[f.key] ? ' checked' : ''}${s.process.active ? ' disabled' : ''}></div>`
}
function processPanel(s: AppState): string {
  const p = s.process
  return `<section class="card"><div class="section-heading"><div><h2>Runtime status</h2><p>${e(p.message || 'No process started in this session.')}</p></div><span class="pill ${p.failed ? 'bad' : p.active ? 'ok' : ''}">${p.active ? `PID ${p.pid}` : p.exitCode != null ? `Exit ${p.exitCode}` : 'Idle'}</span></div>${p.total != null && p.done != null ? `<progress class="progress" value="${p.done}" max="${p.total}" aria-label="Shader translation progress"></progress>` : p.active ? '<progress class="progress" aria-label="Runtime operation in progress"></progress>' : ''}<div class="row">${p.active ? action('stop', 'Stop operation', 'danger', !!s.busy) : action('inspect', 'Inspect runtime configuration', '', !!s.busy || !s.config.paths.larpExe)}<button data-page="Diagnostics" class="quiet">View diagnostic output →</button></div></section>`
}
function definitionRow(s: AppState, d: Definition): string {
  const v = s.snapshot?.values[d.key] ?? 'default'
  return `<div class="field" data-setting-row="${d.key}"><div><label for="setting-${d.key}">${e(d.label)}</label><small>${e(d.description)}</small><code>${e(d.key)}</code><small>${d.launchOnly ? `Restart required: ${e(d.restartReason)}` : `Runtime menu: ${d.runtimeEffect === 'frameReset' ? 'frame reset' : 'immediate'}. Launcher: next launch.`}</small><output data-persisted="${d.key}" aria-live="polite">Persisted: ${e(v)} · next launch</output><span class="setting-feedback" aria-live="polite"></span></div><select id="setting-${d.key}" data-setting="${d.key}"${!s.snapshot || s.process.active || s.busy ? ' disabled' : ''}>${selection([['default', `Default${d.defaultDetail ? ` · ${d.defaultDetail}` : ' · title value'}`], ...d.choices.map((c) => [c, c] as [string, string])], v)}</select></div>`
}
function graphics(s: AppState): string {
  const definitions = s.boot.definitions.filter((d) =>
    `${d.label} ${d.key} ${d.description}`.toLowerCase().includes(s.search.toLowerCase()),
  )
  return `${heading('Tune the picture.', 'Settings save automatically and apply on the next launch.')}<div class="stack"><div class="notice"><span>Settings are locked while a runtime operation is active. Use the runtime’s F10 menu for supported live changes. The launcher preserves unrelated keys and comments.</span></div><div class="row spread"><input class="search" id="graphics-search" type="search" value="${e(s.search)}" placeholder="Search graphics settings…" aria-label="Search graphics settings"><div class="row">${action('reload-graphics', 'Reload from disk', '', !!s.busy)}${action('reset-graphics', 'Reset supported overrides…', 'quiet', !s.snapshot || s.process.active || !!s.busy)}</div></div><section class="card" id="graphics-fields">${
    definitions
      .filter((d) => !d.advanced)
      .map((d) => definitionRow(s, d))
      .join('') || '<p class="empty">No standard settings match your search.</p>'
  }</section><details class="card"${s.search ? ' open' : ''}><summary>Advanced · experimental runtime settings (${definitions.filter((d) => d.advanced).length})</summary><p class="warn">Values reach existing runtime consumers. Effects on this host and game build need visual verification.</p>${definitions
    .filter((d) => d.advanced)
    .map((d) => definitionRow(s, d))
    .join(
      '',
    )}</details><section class="card"><h2>Rendering compatibility</h2><p class="muted">Ray tracing and adapter selection follow the runtime and driver. Inherited controls and specific compatibility limits are available on Settings. Advanced quality fields are offered with the runtime’s experimental status.</p></section><div class="savebar"><span>${s.snapshot ? `Saved settings · ${e(s.snapshot.path)}` : 'Settings file unavailable'}</span></div></div>`
}
function diagnostics(s: AppState): string {
  const h = s.hardware,
    d = s.diagnostics
  return `${heading('Know what’s running.', 'Hardware inventory, runtime output and cache information from this machine.')}<div class="stack">${runtimeIdentity(s)}<div class="row spread"><span class="pill">Hardware · static inventory</span>${action('refresh-diagnostics', 'Refresh diagnostics', '', !!s.busy)}</div><div class="grid"><section class="card"><h2>System</h2><dl class="detail-list"><div><dt>Processor</dt><dd>${e(h?.cpu ?? 'Detecting…')}</dd></div><div><dt>Logical cores</dt><dd>${h?.logicalCores ?? '—'}</dd></div><div><dt>Installed RAM</dt><dd>${bytes(h?.memoryBytes)}</dd></div><div><dt>Operating system</dt><dd>${e(h?.os ?? 'Detecting…')}</dd></div></dl></section><section class="card"><h2>Graphics adapters</h2>${h?.adapters.length ? h.adapters.map((a, i) => `<div class="path-field"><h3>${e(a.name)}</h3><small>${i === 0 ? 'First in DXGI high-performance order; runtime choice is automatic.' : 'Additional physical adapter.'}</small><dl class="detail-list"><div><dt>Dedicated</dt><dd>${bytes(a.dedicatedBytes)}</dd></div><div><dt>Shared capacity</dt><dd>${bytes(a.sharedBytes)}</dd></div></dl></div>`).join('') : '<p class="empty">No physical adapter information available.</p>'}</section></div>${processPanel(s)}<div class="grid"><section class="card"><h2>Runtime libraries · presence only</h2><ul class="check-list">${d ? d.components.map((c) => `<li><span class="dot ${c.present ? 'ok' : c.required ? 'warn' : ''}"></span><div>${e(c.name)}<small>${c.present ? 'Found · version/compatibility unverified' : c.required ? 'Required library not found' : 'Optional · not found'}</small></div></li>`).join('') : '<li>Refresh diagnostics to inspect the selected runtime folder.</li>'}</ul></section><section class="card"><h2>Cache & last-reported information</h2><dl class="detail-list"><div><dt>Cache</dt><dd>${d ? `${d.cache.exists ? bytes(d.cache.sampledBytes) : 'Not created'} · ${d.cache.sampledFiles} files${d.cache.truncated ? ' (partial sample)' : ''}` : 'Not inspected'}</dd></div><div><dt>Live FPS</dt><dd>Unavailable · no telemetry API connected</dd></div><div><dt>Pipeline status</dt><dd>Only available when reported in captured runtime output</dd></div><div><dt>Last log metric</dt><dd>${s.lastMetric ? `${e(s.lastMetric.at)} · ${e(s.lastMetric.text)}` : 'No metric reported in this session'}</dd></div></dl><small>Shared memory is capacity, not current usage. Cache scanning is bounded and runs only on request.</small></section></div><section class="card"><div class="section-heading"><div><h2>Diagnostic output</h2><p>Current session · bounded to 1,000 lines / 1 MiB</p></div><div class="row"><select id="log-filter" aria-label="Filter output">${selection(
    [
      ['all', 'All output'],
      ['stdout', 'Standard output'],
      ['stderr', 'Standard error'],
    ],
    s.logFilter,
  )}</select>${action('open-logs', 'Open log folder')}${action('clear-output', 'Clear view', 'quiet')}</div></div><div class="log" id="log-output" role="log" aria-label="Captured runtime output">${logs(s)}</div><small>Disk logging: ${s.config.preferences.diskLogging ? 'enabled · two rotating files, about 8 MiB each' : 'disabled'}. Output can include local paths; review before sharing.</small></section><section class="card"><div class="section-heading"><div><h2>Shader validation</h2><p>Runs translate --validate --jobs 4. This can take time and write derived cache files.</p></div>${action('shaders', 'Validate shaders…', '', !!s.busy || s.process.active || !s.installation?.ready)}</div><small>Game archives are read-only. Pipeline preparation is reported only by the runtime; this operation does not promise gameplay readiness.</small></section></div>`
}
function runtimeIdentity(s: AppState): string {
  const identity = s.diagnostics?.runtimeIdentity
  return `<section class="card"><h2>VODKA runtime identity</h2>${identity ? `<dl class="detail-list"><div><dt>Release</dt><dd>VODKA ${e(identity.manifest.runtime_version)} · ${e(identity.manifest.origin)}</dd></div><div><dt>Upstream commit</dt><dd>${e(identity.manifest.runtime_commit)}</dd></div><div><dt>Executable</dt><dd>${e(identity.executable)}</dd></div><div><dt>SHA-256</dt><dd>${e(identity.manifest.runtime_sha256)}</dd></div><div><dt>Build ID</dt><dd>${e(identity.manifest.build_id)}</dd></div></dl>` : `<p class="warn">${e(s.diagnostics?.runtimeIdentityError ?? 'Refresh diagnostics to verify the selected runtime.')}</p>`}${s.process.imagePath ? `<p>OS child image: ${e(s.process.imagePath)} · PID ${s.process.pid} · parent ${s.process.parentPid}</p>` : ''}<p class="muted">VODKA owns native F10 settings and F9 performance HUD. Device and presentation setup do not establish gameplay or the first visible frame.</p></section>`
}
export function logs(s: AppState): string {
  const lines = s.logs.filter((l) => s.logFilter === 'all' || l.source === s.logFilter)
  return lines.length
    ? lines
        .map(
          (l) =>
            `<div class="log-line ${l.source === 'stderr' ? 'stderr' : ''}"><time>${e(l.at)}</time> [${e(l.source)}] ${e(l.text)}</div>`,
        )
        .join('')
    : '<span class="muted">Start a runtime inspection or launch to capture output.</span>'
}
function settings(s: AppState): string {
  const p = s.config.preferences
  const content = `${heading('A space that fits you.', 'Launcher preferences, existing runtime locations and application information.')}<div class="stack">${appearanceControls(s)}<section class="card"><div class="section-heading"><h2>Runtime storage & optional paths</h2></div>${pathFields
    .slice(3)
    .map((f) => pathField(s, f))
    .join(
      '',
    )}</section><section class="card"><h2>Appearance & behavior</h2><div class="field"><div><label for="pref-theme">Color theme</label><small>ArgenLARP’s celeste identity, with light and midnight options.</small></div><select id="pref-theme" data-pref="theme">${selection(
    [
      ['celeste', 'Celeste'],
      ['midnight', 'Midnight'],
      ['light', 'Light'],
    ],
    p.theme,
  )}</select></div><div class="field"><div><label for="pref-scale">Interface size</label><small>Scale the launcher text and controls.</small></div><select id="pref-scale" data-pref="scale">${selection(
    [90, 100, 110, 125].map((n) => [String(n), `${n}%`]),
    String(p.scale),
  )}</select></div><div class="field"><div><label for="pref-close">Closing during a runtime operation</label><small>Stopping first requests the runtime window to close, then terminates it after three seconds if needed.</small></div><select id="pref-close" data-pref="closeBehavior">${selection(
    [
      ['ask', 'Ask each time'],
      ['detach', 'Keep runtime running'],
      ['stop', 'Stop runtime and close'],
    ],
    p.closeBehavior,
  )}</select></div><div class="field"><div><label for="pref-logging">Write diagnostic logs to disk</label><small>Runtime output only. Credentials matching common secret patterns are redacted.</small></div><input id="pref-logging" type="checkbox" data-pref="diskLogging"${p.diskLogging ? ' checked' : ''}></div></section><section class="card"><h2>Advanced launch & diagnostics</h2>${launchSelects
    .slice(2)
    .map((f) => launchField(s, f))
    .join('')}${launchToggles
    .slice(2)
    .map((f) => toggleField(s, f))
    .join(
      '',
    )}${(['streamBudget', 'cardBudget'] as const).map((k) => `<div class="field"><div><label for="launch-${k}">${k === 'streamBudget' ? 'Streamed memory budget' : 'Card memory budget'}</label><small>MiB · 1–1048576, or blank for runtime default. Caps memory; does not add capacity.</small></div><input type="number" id="launch-${k}" data-launch="${k}" min="1" max="1048576" step="1" value="${s.config.launch[k] ?? ''}"${s.process.active ? ' disabled' : ''}></div>`).join('')}<div class="field"><div><label for="title-args">Title arguments</label><small>JSON array of strings, passed separately after --. Example: ["argument with spaces"].</small></div><textarea id="title-args" rows="3"${s.process.active ? ' disabled' : ''}>${e(JSON.stringify(s.config.launch.titleArgs))}</textarea></div></section>${configBar(s)}<section class="card"><div class="section-heading"><div><h2>ArgenLARP V2 · ${e(s.boot.appVersion)}</h2><p>Standalone Windows launcher · Tauri 2 · GPL-3.0-or-later</p></div><img src="${logo}" width="150" alt="ArgenLARP"></div><p class="muted">ArgenLARP uses its own runtime CLI, configuration schema and visual identity. Source attribution and third-party notices are included with the product. Includes Archivo by Omnibus-Type under the SIL Open Font License.</p><p class="muted">Automatic update distribution is not configured. Launcher and runtime versions are separate; ${e(s.runtimeVersion ?? 'runtime version has not been checked')}.</p><div class="row" style="margin-top:1rem">${action('source', 'Official repository ↗')}${action('releases', 'Official releases ↗')}${action('reset-preferences', 'Reset launcher preferences…', 'danger', s.process.active || !!s.busy)}</div><small>Preference reset keeps installation paths. Graphics reset is a separate action on the Graphics page.</small></section></div>`
  const languages = `<div class="field"><div><label for="pref-language">Launcher Language</label><small>Labels without a translation use English.</small></div><select id="pref-language" data-pref="language">${selection(
    LAUNCHER_LANGUAGES.map(([code, label]) => [code, label]),
    p.language,
  )}</select></div>`
  const retention = `<div class="field"><div><label for="launch-keptMipsMb">Texture Retention Cache Budget (MiB)</label><small>Blank uses the runtime budget. Zero disables retaining unused textures.</small></div><input type="number" id="launch-keptMipsMb" data-launch="keptMipsMb" min="0" max="1048576" step="1" value="${s.config.launch.keptMipsMb ?? ''}"${s.process.active ? ' disabled' : ''}></div>`
  return content
    .replace('<h2>Appearance & behavior</h2>', `<h2>Appearance & behavior</h2>${languages}`)
    .replace(
      '<div class="field"><div><label for="title-args">',
      `${retention}<div class="field"><div><label for="title-args">`,
    )
    .replace(
      'Automatic update distribution is not configured.',
      'Official release checks and verified package downloads are available on Updates.',
    )
}

function appearanceControls(s: AppState): string {
  const p = s.config.preferences
  return `<section class="card"><div class="section-heading"><div><h2>Make it feel like yours.</h2><p>Accent, motion and materials share the existing launcher preferences.</p></div><span class="pill">Launcher appearance</span></div><div class="field"><div><label for="pref-accent">Custom accent color</label><small>Button text adjusts automatically for contrast. Clear to use your selected theme’s accent.</small></div><div class="row"><input id="pref-accent" type="color" data-pref="accent" value="${e(p.accent || (p.theme === 'light' ? '#166b99' : '#8dcff1'))}"><button data-action="reset-accent" class="quiet">Use theme accent</button></div></div><div class="field"><div><label for="pref-motion">Animation preference</label><small>System follows Windows reduced-motion preferences. Reduced keeps gentle fades; Off removes motion.</small></div><select id="pref-motion" data-pref="motion">${selection(
    [
      ['system', 'Follow system'],
      ['reduced', 'Reduced motion'],
      ['off', 'Off'],
    ],
    p.motion ?? 'system',
  )}</select></div><div class="field"><div><label for="pref-background">Background</label><small>Ambient light, a subtle grid, or solid surfaces. No WebGL or continuous animation loop.</small></div><select id="pref-background" data-pref="background">${selection(
    [
      ['ambient', 'Ambient celeste'],
      ['grid', 'Architectural grid'],
      ['solid', 'Solid'],
    ],
    p.background ?? 'ambient',
  )}</select></div><div class="field"><div><label for="pref-opacity">Panel material opacity</label><small>Surface depth inside the launcher. The desktop window remains opaque.</small></div><select id="pref-opacity" data-pref="panelOpacity">${selection(
    [80, 90, 100].map((n) => [String(n), `${n}%`]),
    String(p.panelOpacity ?? 100),
  )}</select></div><p class="muted">This runtime does not expose shared overlay theme tokens. Launcher appearance stays in launcher-config.json; game input and F10 appearance are preserved.</p></section>`
}

export function inheritedFields(s: AppState): string {
  return `<section class="card"><div class="section-heading"><h2>Inherited launch & graphics options</h2>${action('import-legacy', 'Import legacy configuration…', '', s.process.active || !!s.busy)}</div><p class="muted">Older launcher choices are preserved. Runtime default keeps your existing ArgenLARP behavior. Review command explains any selection this build cannot apply.</p>${s.boot.legacyConfigs?.length ? `<p>Existing configurations: ${s.boot.legacyConfigs.map(e).join(', ')}</p>` : ''}${s.boot.inheritedDefinitions
    .map((d) => {
      const value = s.config.compatibility[d.key] ?? 'default'
      const disabled = s.process.active ? ' disabled' : ''
      const control =
        d.control === 'select'
          ? `<select id="compat-${d.key}" data-compat="${d.key}"${disabled}>${selection([['default', 'Runtime default'], ...d.choices.map((v) => [v, d.choices.length === 2 && d.choices.includes('0') && d.choices.includes('1') ? (v === '0' ? 'Off' : 'On') : v] as [string, string])], value)}</select>`
          : `<input id="compat-${d.key}" data-compat="${d.key}" type="${d.control === 'path' ? 'text' : 'number'}"${d.control === 'integer' ? ' min="0" step="1"' : d.control === 'decimal' ? ' step="any"' : ''} value="${value === 'default' ? '' : e(value)}" placeholder="Runtime default"${disabled}>`
      return `<div class="field"><div><label for="compat-${d.key}">${e(d.label)}</label><small>${e(d.explanation)}</small><small>Original legacy default: ${e(d.originalDefault)}</small></div>${control}</div>`
    })
    .join('')}</section>`
}
