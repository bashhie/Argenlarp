import { bytes, escapeHtml as e } from './state.ts'
import type { AppState, RuntimePackage } from './types'

function packageCard(s: AppState, p: RuntimePackage): string {
  const locked = s.busy || s.process.active || !p.compatible
  return `<section class="card">
    <div class="section-heading"><div><h2>${e(p.title)}</h2><p>${e(p.detail)}</p></div><span class="pill ${p.status === 'Verified' ? 'ok' : 'warn'}">${e(p.status)}</span></div>
    <p class="${p.compatible ? 'muted' : 'warn'}">${e(p.compatibility)}</p>
    ${p.versions?.length ? `<small>Installed file versions: ${p.versions.map(([name, version]) => `${e(name)} ${e(version)}`).join(' · ')}</small>` : ''}
    ${p.missing.length ? `<small>Missing: ${e(p.missing.join(', '))}</small>` : ''}
    ${p.mismatched.length ? `<small>Different installed version: ${e(p.mismatched.join(', '))}</small>` : ''}
    <div class="row" style="margin-top:1rem">
      <button data-install-runtime="${e(p.id)}"${locked || p.status === 'Verified' ? ' disabled' : ''}>${p.status === 'Installed' ? 'Install pinned version' : 'Download'}</button>
      <button data-import-runtime="${e(p.id)}"${locked ? ' disabled' : ''}>Import verified files…</button>
      <small>${e(p.folder || 'Runtime folder')}</small>
    </div>
    <details class="package-details"><summary>Source, license & pinned files</summary>
      <p>${e(p.license ?? 'Publisher license terms apply.')}</p><code class="hash">${e(p.source ?? 'Source is pinned in the package catalog.')}</code>
      ${p.members?.map(([name, hash]) => `<div><strong>${e(name)}</strong><code class="hash">SHA-256 ${e(hash)}</code></div>`).join('') ?? ''}
    </details>
  </section>`
}
export function runtimePage(s: AppState): string {
  const packages = s.packages
  const verified = packages?.filter((p) => p.status === 'Verified').length ?? 0
  const overrides = ['dlssDir', 'fsrDir', 'streamlineDir', 'sdlDir'].filter(
    (key) => s.config.paths[key as keyof typeof s.config.paths],
  )
  return `<div class="page-heading"><span class="eyebrow">VERIFIED DEPENDENCIES</span><h1>Power behind the picture.</h1><p>Install the libraries your selected ArgenLARP runtime can use.</p></div>
    <div class="stack"><section class="card">
      <div class="section-heading"><div><h2>${packages ? `${verified}/${packages.length} packages verified` : 'Check installed libraries'}</h2><p>Verified means SHA-256 matches the pinned package. GPU and runtime support are checked when the game starts.</p></div><button data-action="refresh-runtimes"${s.busy ? ' disabled' : ''}>Refresh runtimes</button></div>
      <div class="row"><button class="primary" data-action="install-missing"${s.busy || s.process.active || !s.config.paths.larpExe ? ' disabled' : ''}>Download selected dependencies</button>
        ${s.busy === 'Downloading runtime libraries…' ? '<button data-action="cancel-runtime-install">Cancel download</button>' : ''}
        <small>Agility, SDL3 and libraries needed by your explicitly selected upscaler/frame generator. Other packages stay optional.</small>
      </div>
      ${overrides.length ? `<p class="warn">Custom library directories are active (${e(overrides.join(', '))}). This manager inspects and installs into the selected runtime folder. Reset an override on Game & Paths to use these managed copies.</p>` : ''}
      <div id="runtime-progress">${runtimeProgress(s)}</div>
    </section>
    <div class="runtime-grid">${packages?.map((p) => packageCard(s, p)).join('') ?? '<p class="empty">Choose the VODKA runtime on Play, then refresh runtimes.</p>'}</div>
    <section class="card"><h2>Runtime backups</h2><p>Restoration changes catalog libraries only and keeps a backup of the current versions.</p>
      ${s.backups?.length ? s.backups.map((b) => `<div class="field"><div><strong>${e(b.id)}</strong><small>${e(b.files.join(', '))}</small></div><button data-restore-runtime="${e(b.id)}"${s.busy || s.process.active ? ' disabled' : ''}>Restore backup…</button></div>`).join('') : '<p class="empty">No runtime replacements have been backed up here.</p>'}
    </section></div>`
}
export function runtimeProgress(s: AppState): string {
  const p = s.runtimeProgress
  return p
    ? `<p role="status">${e(p.message)} · ${bytes(p.bytes)}${p.total != null ? ` / ${bytes(p.total)}` : ''}</p><progress class="progress"${p.total ? ` value="${p.bytes}" max="${p.total}"` : ''} aria-label="Runtime download progress"></progress>`
    : ''
}
