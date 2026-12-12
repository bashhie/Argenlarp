import { bytes, escapeHtml as e } from './state.ts'
import type { AppState } from './types'

const heading = (title: string, detail: string) =>
  `<div class="page-heading"><span class="eyebrow">YOUR WORKSPACE, YOUR WAY</span><h1>${title}</h1><p>${detail}</p></div>`
const time = (value: number) => new Date(value * 1000).toLocaleString()
const statusClass = (value: string) =>
  value === 'OK' ? 'ok' : ['MISSING', 'UNSUPPORTED'].includes(value) ? 'bad' : 'warn'

export function setupPage(s: AppState): string {
  const report = s.setup
  const checks = report?.checks.filter((c) => !s.setupFilter || s.setupFilter === 'all' || c.status !== 'OK')
  return `${heading('A clearer picture of your PC.', 'Real Windows and DirectX checks, with practical recommendations.')}<div class="stack"><section class="card"><div class="section-heading"><div><h2>Compatibility advisor</h2><p>${report ? `Last checked ${e(time(report.capturedAt))}` : 'Run an on-demand scan of this PC and the selected installation.'}</p></div><button class="primary" data-action="scan-pc"${s.busy ? ' disabled' : ''}>${s.busy === 'Scanning PC…' ? 'Scanning…' : 'Run PC Setup'}</button></div><div class="row"><span class="pill">Read-only system diagnostics</span><small>Temporary write probes check data/cache permissions and remove themselves. Windows settings stay under your control.</small></div></section>${report ? `<div class="grid three"><section class="card stat-card"><span class="label">PROCESSOR</span><h3>${e(report.hardware.cpu)}</h3><small>${report.physicalCores ?? 'Unknown'} physical cores · ${report.hardware.logicalCores} threads</small><small>${e(report.instructions.join(' · '))}</small></section><section class="card stat-card"><span class="label">MEMORY</span><div class="metric">${bytes(report.hardware.memoryBytes)}</div><small>${bytes(report.commitAvailable)} available commit / ${bytes(report.commitLimit)} limit</small></section><section class="card stat-card"><span class="label">WINDOWS</span><h3>${e(report.hardware.os)}</h3><small>HAGS: ${report.hags === 2 ? 'Enabled in registry' : report.hags === 1 ? 'Disabled in registry' : 'Windows default / unknown'}</small></section></div><div class="grid">${report.hardware.adapters.map((a) => `<section class="card"><span class="eyebrow">GRAPHICS ADAPTER</span><h2>${e(a.name)}</h2><dl class="detail-list"><div><dt>Driver</dt><dd>${e(a.driver ?? 'Not reported')}</dd></div><div><dt>Memory</dt><dd>${bytes(a.dedicatedBytes)} dedicated · ${bytes(a.sharedBytes)} shared capacity</dd></div><div><dt>Direct3D 12</dt><dd>${a.d3d12 ? 'Feature level 12.0 device created' : 'Device creation failed'}</dd></div><div><dt>Shader Model</dt><dd>${e(a.shaderModel ?? 'Not reported')} · Windows D3D12 probe</dd></div><div><dt>Resource Binding</dt><dd>${a.bindingTier == null ? 'Not reported' : `Tier ${a.bindingTier}`}</dd></div><div><dt>DXR</dt><dd>${e(a.raytracingTier ?? 'Not reported')}</dd></div></dl><small>The game selects its own adapter and Agility runtime; capabilities can differ from this probe.</small></section>`).join('')}</div><section class="card"><div class="section-heading"><h2>Checks & recommendations</h2><div class="segments" aria-label="PC Setup filter"><button data-setup-filter="all" aria-pressed="${s.setupFilter !== 'attention'}">All checks</button><button data-setup-filter="attention" aria-pressed="${s.setupFilter === 'attention'}">Needs attention</button></div></div><div class="setup-checks">${checks?.map((c) => `<article class="setup-check"><span class="pill ${statusClass(c.status)}">${e(c.status)}</span><div><h3>${e(c.title)}</h3><p>${e(c.detail)}</p></div></article>`).join('') || '<p class="empty">All reported checks are OK.</p>'}</div></section><section class="card"><h2>Storage & writable locations</h2><p class="muted">Volume capacity is reported for each selected location. Paths on the same volume share that free space.</p>${report.storage.map((d) => `<div class="storage-row"><div><strong>${d.label}</strong><code>${e(d.path)}</code><small>${d.writable == null ? 'Read-only inspection' : d.writable ? 'Write probe passed' : 'Write probe failed'}</small></div><div><strong>${bytes(d.freeBytes)} free</strong><small>${bytes(d.totalBytes)} total</small>${d.totalBytes && d.freeBytes != null ? `<progress class="progress" value="${d.totalBytes - d.freeBytes}" max="${d.totalBytes}" aria-label="${d.label} volume space used"></progress>` : ''}</div></div>`).join('')}</section>` : s.busy === 'Scanning PC…' ? '<section class="card skeleton" role="status" aria-label="Reading Windows capabilities"><div></div><div></div><div></div></section>' : '<section class="card empty-state"><span class="empty-symbol" aria-hidden="true">◎</span><h2>Know before you play.</h2><p>PC Setup checks your GPU, memory, drivers, runtime files and storage. Choose your installation on Play for the most useful results.</p></section>'}</div>`
}

export function profilesPage(s: AppState): string {
  const locked = Boolean(s.busy || s.process.active)
  const profiles = s.config.graphicsProfiles ?? []
  return `${heading('Keep your perfect setup.', 'Named graphics profiles and recoverable configuration backups.')}<div class="stack"><section class="card"><div class="section-heading"><div><h2>Graphics profiles</h2><p>Capture supported graphics settings from the active title. Applying a profile preserves unrelated INI keys and comments.</p></div><div class="row"><button data-action="capture-profile" class="primary"${locked || !s.snapshot ? ' disabled' : ''}>Save current profile</button><button data-action="import-profile"${locked ? ' disabled' : ''}>Import JSON…</button></div></div>${
    profiles.length
      ? `<div class="profile-grid">${profiles
          .map(
            (p) =>
              `<article class="profile-card"><span class="eyebrow">SAVED GRAPHICS PROFILE</span><h3>${e(p.name)}</h3><p>${Object.keys(p.values).length} overrides · ${e(p.values.resolution ?? 'Automatic resolution')} · ${e(p.values.upscaler ?? 'Automatic upscaler')}</p><div class="row">${[
                ['apply', 'Apply…'],
                ['rename', 'Rename'],
                ['duplicate', 'Duplicate'],
                ['export', 'Export JSON'],
                ['delete', 'Delete…'],
              ]
                .map(
                  ([action, label]) =>
                    `<button data-profile="${e(p.id)}" data-profile-action="${action}" class="${action === 'apply' ? 'primary' : 'quiet'}"${locked || (action === 'apply' && !s.snapshot) ? ' disabled' : ''}>${label}</button>`,
                )
                .join('')}</div></article>`,
          )
          .join('')}</div>`
      : '<p class="empty">Save a profile after tuning Graphics. You can keep up to 32 profiles.</p>'
  }<small>Profiles live inside launcher-config.json; runtime settings.ini remains the active configuration. JSON exports are written to the launcher’s exports folder.</small></section><section class="card"><div class="section-heading"><div><h2>Configuration backups</h2><p>Back up launcher preferences and supported graphics values. Saves, game files and cache data are excluded.</p></div><div class="row"><button data-action="backup-config"${locked ? ' disabled' : ''}>Create backup</button><button data-action="refresh-backups"${s.busy ? ' disabled' : ''}>Refresh backups</button></div></div>${s.configBackups?.length ? s.configBackups.map((b) => `<div class="field"><div><strong>${e(time(b.created))}</strong><small>${e(b.settingsPath)}</small></div><button data-restore-config="${e(b.id)}"${locked || !s.snapshot ? ' disabled' : ''}>Restore…</button></div>`).join('') : '<p class="empty">No configuration backups found. Restore always asks for confirmation and creates a recovery backup first.</p>'}<button data-location="config" class="quiet">Open configuration folder ↗</button></section></div>`
}

export function savesPage(s: AppState): string {
  const disabled = s.busy || s.process.active ? ' disabled' : ''
  return `${heading('Your saves, safely kept.', 'Import committed XGameSave saves from a ZIP or folder, or export a verified backup.')}<div class="stack"><section class="card"><h2>Game save backups</h2><p>Uses the selected game’s TitleId and its XGameSave directory under your data folder. Close the game before continuing.</p><div class="row"><button class="primary" data-action="import-saves"${disabled}>Import Save (.ZIP)</button><button data-action="import-save-folder"${disabled}>Import save folder…</button><button data-action="export-saves"${disabled}>Export Save (.ZIP)</button></div><p class="muted">Imports show every file, profile/container and destination before confirmation. Current saves are retained in a recovery backup; cache files and settings are excluded.</p><small>ArgenLARP backup ZIP or native XGameSave tree · 4,096 files / 512 MiB limit. Raw game saves, WGS, RAR and 7z require conversion.</small></section><section class="card"><div class="section-heading"><h2>Installed saves</h2><button data-action="refresh-saves"${disabled}>Refresh saves</button></div>${s.saves ? `<p>Game: ${e(s.saves.titleId)} · ${s.saves.files.length} files · ${s.saves.containers.length} containers</p><code>${e(s.saves.destination)}</code>${s.saves.recoveryRequired ? '<p role="alert">An interrupted import needs recovery before launching.</p>' : ''}${s.saves.containers.map((container) => `<p class="save-container">${e(container)}</p>`).join('') || '<p>No committed saves found for this title.</p>'}` : '<p>Refresh to read the selected title’s save directory.</p>'}</section><section class="card"><h2>Recover an interrupted import</h2><p>A pending import blocks launching until its previous saves are restored. Recovery retains staged files and diagnostic records.</p><button data-action="recover-saves"${disabled}>Recover previous saves…</button></section></div>`
}

export function keybindsPage(s: AppState): string {
  const labels: Record<string, string> = {
    launch: 'Launch runtime',
    'refresh-diagnostics': 'Refresh diagnostics',
    Settings: 'Game & Paths',
  }
  return `${heading('Your shortcuts. Your flow.', 'Keyboard shortcuts for this focused launcher window.')}<div class="stack"><section class="card"><div class="section-heading"><div><h2>Launcher shortcuts</h2><p>Choose Record, then press Ctrl or Alt plus a key. Escape cancels; Backspace clears the selected shortcut.</p></div><button data-action="reset-shortcuts"${s.busy ? ' disabled' : ''}>Restore defaults…</button></div>${Object.entries(
    s.boot.defaultShortcuts ?? {},
  )
    .map(
      ([action]) =>
        `<div class="field shortcut-row"><div><label>${e(labels[action] ?? `Open ${action}`)}</label><small>${s.recordingShortcut === action ? 'Listening for a keyboard combination…' : 'Saved automatically · launcher window only'}</small></div><div class="row"><kbd>${e(s.config.shortcuts?.[action] || 'Unassigned')}</kbd><button data-record-shortcut="${e(action)}"${s.busy ? ' disabled' : ''}>${s.recordingShortcut === action ? 'Cancel' : 'Record'}</button></div></div>`,
    )
    .join(
      '',
    )}</section><section class="card"><h2>VODKA owns game controls.</h2><p class="muted">F10 opens VODKA Settings and Controls; F9 toggles its performance HUD. Launcher shortcuts register no global hotkeys. Native controls persist in bindings.ini; select a separate file in Game & Paths or leave it blank for isolated native defaults. Close the game and reload Graphics to read native F10 edits.</p></section></div>`
}

export function updateProgress(s: AppState): string {
  const p = s.updateProgress
  return p
    ? `<div role="status"><p>${e(p.message)} · ${bytes(p.bytes)}${p.total ? ` / ${bytes(p.total)}` : ''}</p><progress class="progress"${p.total ? ` value="${p.bytes}" max="${p.total}"` : ''} aria-label="Update download progress"></progress></div>`
    : ''
}
export function updatesPage(s: AppState): string {
  return `${heading('Stay in the loop.', 'Official ArgenLARP releases, checked only when you ask.')}<div class="stack"><section class="card"><div class="section-heading"><div><span class="eyebrow">INSTALLED LAUNCHER</span><h2>ArgenLARP ${e(s.boot.appVersion)}</h2><p>${s.checkedUpdatesAt ? `Last checked ${e(s.checkedUpdatesAt)}` : 'Release tags and launcher versions are shown separately; no update is assumed from a tag name.'}</p></div><button data-action="check-updates" class="primary"${s.busy ? ' disabled' : ''}>Check official releases</button></div><label class="row"><input id="include-prereleases" type="checkbox"${s.includePrereleases ? ' checked' : ''}${s.busy ? ' disabled' : ''}> Include prereleases</label><div id="update-progress">${updateProgress(s)}</div>${s.busy === 'Downloading verified update…' ? '<button data-action="cancel-update">Cancel download</button>' : ''}${s.updatePath ? `<div class="notice"><span><strong>Package verified.</strong> ${e(s.updatePath)}<br>Close the launcher and extract the ZIP into a new folder, or run its verified installer. Keep your existing launcher configuration folder and select your existing runtime data/cache paths after upgrading.</span><button data-location="updates">Open download folder ↗</button></div>` : ''}</section>${s.releases?.length ? s.releases.map((r) => `<section class="card"><div class="section-heading"><div><h2>${e(r.name)}</h2><p>${e(r.tag)} · ${e(r.published ? new Date(r.published).toLocaleDateString() : 'Publication date unavailable')}</p></div><span class="pill ${r.prerelease ? 'warn' : 'ok'}">${r.prerelease ? 'PRERELEASE' : 'RELEASE'}</span></div><details><summary>Release notes</summary><pre class="release-notes">${e(r.notes || 'No release notes published.')}</pre></details>${r.assets.map((a) => `<div class="field"><div><strong>${e(a.name)}</strong><small>${bytes(a.bytes)} · ${a.sha256 ? 'GitHub SHA-256 digest published' : 'No published digest · download unavailable'}</small>${a.sha256 ? `<code class="hash">${e(a.sha256)}</code>` : ''}</div><button data-download-update="${a.id}"${s.busy || !a.sha256 ? ' disabled' : ''}>Download & verify</button></div>`).join('') || '<p class="empty">No compatible Windows package is attached to this release.</p>'}</section>`).join('') : s.releases ? '<section class="card empty-state"><h2>No releases in this channel.</h2><p>Enable prereleases to include preview packages, then check again.</p></section>' : '<section class="card empty-state"><span class="empty-symbol" aria-hidden="true">↓</span><h2>Updates on your terms.</h2><p>Downloads come from bashhie/Argenlarp. A published SHA-256 digest is required before a package is staged for manual installation.</p></section>'}<section class="card"><h2>Configuration stays in place.</h2><p class="muted">Verified downloads are staged outside the installation. The launcher does not run downloaded files, replace itself, move saves, or rewrite runtime paths. A SHA-256 receipt is saved beside every verified package.</p><div class="row"><button data-action="releases">Official release page ↗</button><button data-page="Profiles" class="quiet">Back up configuration →</button></div></section></div>`
}

export function historyPanel(s: AppState): string {
  return `<section class="card"><div class="section-heading"><div><h2>Launch history</h2><p>Last 30 local operations, saved between sessions.</p></div><button data-action="refresh-history" class="quiet"${s.busy ? ' disabled' : ''}>Refresh history</button></div>${s.history?.length ? `<div class="history-list">${s.history.map((entry) => `<article class="history-row"><span class="dot ${entry.failed ? 'bad' : entry.ended ? 'ok' : 'warn'}"></span><div><strong>${entry.kind === 'play' ? 'Game launch' : entry.kind === 'inspect' ? 'Runtime inspection' : 'Shader validation'}</strong><small>${e(time(entry.started))} · ${entry.ended ? `${Math.max(0, entry.ended - entry.started)}s · exit ${entry.exitCode ?? 'unknown'}` : 'No completion recorded · active, detached or interrupted'}</small></div><span class="pill">${e(entry.console)}</span></article>`).join('')}</div>` : '<p class="empty">Launches, configuration inspections and shader validations will appear here.</p>'}</section>`
}

export function storagePanel(s: AppState): string {
  const report = s.diagnostics
  if (!report) return ''
  return `<section class="card storage-dashboard"><div class="section-heading"><div><h2>Storage & library locations</h2><p>Paths used by this launch configuration. Samples run only when you refresh diagnostics.</p></div><button data-location="cache" class="quiet">Open cache root ↗</button></div>${(
    report.caches ?? []
  )
    .map(
      (cache) =>
        `<div class="storage-row"><div><strong>${e(cache.label)}</strong><code>${e(cache.path)}</code><small>${e(cache.source)} · existing files stay in place</small></div><div><strong>${cache.sample.exists ? bytes(cache.sample.sampledBytes) : 'Not created'}</strong><small>${cache.sample.sampledFiles} files${cache.sample.truncated ? ' · partial sample' : ''}</small></div></div>`,
    )
    .join(
      '',
    )}<details class="package-details"><summary>Effective library paths and file versions</summary>${report.components
    .map(
      (component) =>
        `<div><strong>${e(component.name)} · ${component.present ? 'Found' : 'Not found'}</strong><code class="derived-path">${e(component.path ?? 'No library found in the runtime search locations')}</code><small>${component.overridden ? 'Selected folder override' : 'Runtime folder'} · version ${e(component.version ?? 'not reported')} · integrity checked separately on Runtimes</small></div>`,
    )
    .join(
      '',
    )}</details><small>Each sample is limited to 4,096 entries and 200 ms. Shared folders can overlap; samples are not added together. No files are moved or deleted.</small></section>`
}
