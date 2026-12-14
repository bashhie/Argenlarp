// ARGENLARP interface, 2026. IPC/event architecture adapted from VODKA (GPL-3.0-or-later).
import { getCurrentWindow } from '@tauri-apps/api/window'
import { open } from '@tauri-apps/plugin-dialog'
import logo from '../../docs/argenlarp-logo.png'
import { api, listen } from './api'
import { pathFields } from './controls'
import { dialogMotion, enterPage } from './motion'
import { applyAppearance } from './palette'
import { presetValues } from './quick-settings'
import { runtimeProgress } from './runtime-page'
import { frontendSession } from './session'
import { settingFeedback } from './setting-feedback'
import { setLanguage, translateTree } from './i18n'
import { appendLogs, escapeHtml as e } from './state'
import type {
  AppState,
  Bootstrap,
  Config,
  Diagnostics,
  Hardware,
  Installation,
  LogLine,
  Page,
  Preview,
  ProcessKind,
  ProcessStatus,
  RuntimeBackup,
  RuntimePackage,
  RuntimeProgress,
  SettingsSnapshot,
  Values,
} from './types'
import { logs, notice, renderPage, runButton, shell, status } from './views'
import { workspaceController } from './workspace-controller'
import './theme.css'
import './style.css'
import './shell.css'
import './workspace.css'

const root = document.querySelector<HTMLDivElement>('#app')!
let s: AppState
let validationId = 0
let logFrame = 0
let dialogResolve: ((value: string) => void) | undefined
let previousFocus: HTMLElement | null = null
let configQueue: Promise<unknown> = Promise.resolve()
let settingsId = 0
let snapshotDataDir = ''
let snapshotGameExe = ''
type PendingGraphicsSave = {
  key: string
  latestValue: string
  promise: Promise<void>
}
const pendingGraphicsSaves = new WeakMap<HTMLSelectElement, PendingGraphicsSave>()
const session = frontendSession()
window.addEventListener('pagehide', () => session.dispose())
const workspace = workspaceController({
  state: () => s,
  task,
  notify,
  render,
  confirm,
  prompt: promptName,
  persist: persistConfig,
  graphics: autoGraphics,
  loadSettings,
  navigate,
  launch: () => start('play'),
  diagnostics: refreshDiagnostics,
})
let previousPage: Page | undefined
let previousMarkup = ''

function render(animate = false, keyboard = false): void {
  setLanguage(s.config.preferences.language)
  const scroll = document.querySelector('main')?.scrollTop ?? 0
  const active = document.activeElement as HTMLElement | null
  const selector = active?.id
    ? `#${CSS.escape(active.id)}`
    : active?.dataset.page
      ? `nav [data-page="${active.dataset.page}"]`
      : active?.dataset.action
        ? `[data-action="${active.dataset.action}"]`
        : ''
  const markup = renderPage(s)
  if (!root.querySelector('nav')) {
    root.innerHTML = shell(s)
  } else {
    const samePage = previousPage === s.page
    const details = [...root.querySelectorAll<HTMLDetailsElement>('#page details')].map((d) => d.open)
    if (markup !== previousMarkup) {
      root.querySelector('#page')!.innerHTML = markup
      if (samePage)
        root.querySelectorAll<HTMLDetailsElement>('#page details').forEach((d, i) => {
          if (details[i] != null) d.open = details[i]!
        })
    }
    root.querySelector('.topbar')!.innerHTML =
      `<span class="breadcrumb">WORKSPACE <strong>${e(s.page)}</strong></span><div class="row"><span class="pill">${s.process.active ? 'Runtime active' : 'Local runtime'}</span>${runButton(s)}</div>`
    root.querySelector('#rail-status')!.innerHTML =
      `<span class="dot ${s.process.failed ? 'bad' : s.installation?.ready ? 'ok' : 'warn'}"></span> ${e(status(s))}`
    root.querySelectorAll<HTMLButtonElement>('nav [data-page]').forEach((button) => {
      button.setAttribute('aria-current', button.dataset.page === s.page ? 'page' : 'false')
      button.title = s.config.shortcuts[button.dataset.page!] || button.dataset.page!
    })
  }
  previousPage = s.page
  previousMarkup = markup
  const nav = root.querySelector<HTMLElement>('nav')!
  const selected = nav.querySelector<HTMLElement>('[aria-current="page"]')!
  nav.dataset.instant = String(keyboard || !animate)
  const marker = root.querySelector<HTMLElement>('#nav-marker')!
  marker.style.transform = `translateY(${selected.offsetTop}px)`
  root.setAttribute('aria-busy', String(Boolean(s.busy)))
  document.querySelector('main')!.scrollTop = scroll
  drawNotice()
  translateTree(root)
  if (selector) document.querySelector<HTMLElement>(selector)?.focus({ preventScroll: true })
  if (animate) enterPage(root.querySelector<HTMLElement>('#page')!, keyboard)
}
function drawNotice(): void {
  const host = document.getElementById('notice')
  if (host) host.innerHTML = notice(s)
}
function addActivity(text: string, error = false): void {
  s.activity.push({ text, error, at: new Date().toLocaleTimeString() })
  if (s.activity.length > 40) s.activity.shift()
}
function notify(text: unknown, error = false): void {
  const message = text instanceof Error ? text.message : String(text)
  s.notice = { text: message, error }
  addActivity(message, error)
  drawNotice()
  if (error) document.querySelector('main')?.scrollTo({ top: 0 })
}
async function task(label: string, work: () => Promise<void>): Promise<void> {
  if (s.busy) return
  s.busy = label
  render()
  try {
    await work()
  } catch (error) {
    notify(error, true)
  } finally {
    s.busy = null
    render()
  }
}
async function validate(): Promise<void> {
  const id = ++validationId
  const config = structuredClone(s.config)
  const result = await api<Installation>('validate_installation', { config })
  if (id === validationId) s.installation = result
}
async function loadSettings(): Promise<void> {
  const id = ++settingsId
  const config = structuredClone(s.config)
  const result = await api<SettingsSnapshot>('load_settings', { config })
  if (id !== settingsId || config.paths.dataDir !== s.config.paths.dataDir) return
  snapshotDataDir = config.paths.dataDir
  snapshotGameExe = `${config.paths.gameDir}\n${config.paths.gameExe}`
  synchronizeGraphics(result)
  if (result.warnings.length) notify(result.warnings.join('\n'), true)
}
async function refreshDiagnostics(): Promise<void> {
  const [hardware, diagnostics] = await Promise.allSettled([
    api<Hardware>('hardware_info'),
    api<Diagnostics>('diagnostic_info', { config: s.config }),
  ])
  if (hardware.status === 'fulfilled') s.hardware = hardware.value
  else notify(hardware.reason, true)
  if (diagnostics.status === 'fulfilled') s.diagnostics = diagnostics.value
  else notify(diagnostics.reason, true)
}
async function persistConfig(): Promise<void> {
  const snapshot = structuredClone(s.config)
  const write = configQueue.then(() => api<void>('save_config', { config: snapshot }))
  configQueue = write.catch(() => undefined)
  await write
  s.dirtyConfig = false
  addActivity('Launcher preferences saved.')
}
async function persistGraphics(changes: Values): Promise<void> {
  if (!s.snapshot) throw new Error('Reload graphics settings before saving.')
  if (snapshotDataDir !== s.config.paths.dataDir)
    throw new Error('Reload the settings for the selected data folder before saving.')
  if (snapshotGameExe !== `${s.config.paths.gameDir}\n${s.config.paths.gameExe}`)
    throw new Error('Reload the settings for the selected title before saving.')
  synchronizeGraphics(
    await api<SettingsSnapshot>('save_settings', {
      config: s.config,
      changes,
      revision: s.snapshot.revision,
      path: s.snapshot.path,
    }),
  )
  notify('Graphics settings saved. They will apply on the next launch.')
}
function synchronizeGraphics(snapshot: SettingsSnapshot): void {
  s.snapshot = snapshot
  for (const control of root.querySelectorAll<HTMLSelectElement>(
    'select[data-setting], select[data-quick-select]',
  )) {
    const key = control.dataset.setting ?? control.dataset.quickSelect!
    control.value = snapshot.values[key] ?? 'default'
    const row = control.closest<HTMLElement>('[data-setting-row]')
    const output = row?.querySelector<HTMLOutputElement>(`[data-persisted="${CSS.escape(key)}"]`)
    if (output) output.textContent = `Persisted: ${control.value} · next launch`
  }
  for (const button of root.querySelectorAll<HTMLButtonElement>('[data-quick][data-store="graphics"]')) {
    button.setAttribute(
      'aria-pressed',
      String(button.dataset.value === (snapshot.values[button.dataset.quick!] ?? 'default')),
    )
  }
}
async function autoGraphics(changes: Values): Promise<void> {
  try {
    await persistGraphics(changes)
  } catch (error) {
    // On a stale revision, reload the actual disk state so the selector cannot
    // pretend an unsuccessful write was saved.
    await loadSettings().catch(() => {
      s.snapshot = undefined
    })
    throw error
  }
}
async function saveGraphicsControl(input: HTMLSelectElement): Promise<void> {
  const key = input.dataset.setting!

  // A native select can dispatch change immediately before the Enter keydown
  // reaches this delegated handler. Join that in-flight commit instead of
  // dropping Enter's confirmation feedback or issuing a duplicate write.
  const pending = pendingGraphicsSaves.get(input)
  if (pending) {
    pending.latestValue = input.value
    await pending.promise
    return
  }

  if (s.busy || s.process.active || dialogResolve) {
    input.value = s.snapshot?.values[key] ?? 'default'
    return
  }

  const operation: PendingGraphicsSave = {
    key,
    latestValue: input.value,
    promise: Promise.resolve(),
  }
  operation.promise = (async () => {
    const row = input.closest<HTMLElement>('[data-setting-row]')!
    try {
      while (true) {
        const requested = operation.latestValue
        s.busy = 'Saving graphics…'
        root.setAttribute('aria-busy', 'true')
        row.setAttribute('aria-busy', 'true')
        settingFeedback(row, 'Saving…')
        try {
          await autoGraphics({ [operation.key]: requested })
        } catch (error) {
          settingFeedback(row, 'Could not save')
          row.dataset.saveState = 'failed'
          notify(error, true)
          // The authoritative snapshot was reloaded by autoGraphics. Do not
          // retry a failed write or present an unconfirmed selection as saved.
          operation.latestValue = s.snapshot?.values[operation.key] ?? 'default'
          break
        } finally {
          // Keep this same DOM node, native selection, focus and expanded
          // details. Only replace the native selection when no newer change is
          // waiting behind the current write.
          const authoritative = s.snapshot?.values[operation.key] ?? 'default'
          input.value =
            operation.latestValue === requested || operation.latestValue === authoritative
              ? authoritative
              : operation.latestValue
          const output = row.querySelector<HTMLOutputElement>(
            `[data-persisted="${CSS.escape(operation.key)}"]`,
          )
          if (output) output.textContent = `Persisted: ${authoritative} · next launch`
          const settled = operation.latestValue === authoritative
          row.setAttribute('aria-busy', String(!settled))
          s.busy = settled ? null : 'Saving graphics…'
          root.setAttribute('aria-busy', String(!settled))
        }

        if (operation.latestValue === (s.snapshot?.values[operation.key] ?? 'default')) {
          settingFeedback(row, 'Saved · applies next launch', true)
          break
        }
      }
    } finally {
      if (pendingGraphicsSaves.get(input) === operation) pendingGraphicsSaves.delete(input)
    }
  })()
  pendingGraphicsSaves.set(input, operation)
  await operation.promise
}
function modal(
  title: string,
  body: string,
  buttons: { value: string; text: string; primary?: boolean; danger?: boolean }[],
): Promise<string> {
  const dialog = document.getElementById('dialog') as HTMLDialogElement
  previousFocus = document.activeElement as HTMLElement
  dialog.innerHTML = `<h2 id="dialog-title">${e(title)}</h2>${body}<div class="row" style="justify-content:flex-end">${buttons.map((b) => `<button data-dialog="${b.value}" class="${b.primary ? 'primary' : b.danger ? 'danger' : ''}">${e(b.text)}</button>`).join('')}</div>`
  dialog.showModal()
  dialogMotion(dialog)
  return new Promise((resolve) => {
    dialogResolve = resolve
  })
}
async function promptName(title: string, value: string): Promise<string | null> {
  const result = await modal(
    title,
    `<label for="profile-name">Profile name</label><input id="profile-name" maxlength="80" value="${e(value)}" style="width:100%;margin:1rem 0" autocomplete="off">`,
    [
      { value: 'cancel', text: 'Cancel' },
      { value: 'save', text: 'Save', primary: true },
    ],
  )
  if (result !== 'save') return null
  const name = document.querySelector<HTMLInputElement>('#profile-name')!.value.trim()
  if (!name || name.length > 80) throw new Error('Choose a name with 1–80 characters.')
  return name
}
function resolveDialog(value: string): void {
  ;(document.getElementById('dialog') as HTMLDialogElement)?.close()
  const resolve = dialogResolve
  dialogResolve = undefined
  previousFocus?.focus()
  resolve?.(value)
}
async function confirm(title: string, text: string, action: string): Promise<boolean> {
  return (
    (await modal(title, `<p>${e(text)}</p>`, [
      { value: 'cancel', text: 'Cancel' },
      { value: 'confirm', text: action, primary: true },
    ])) === 'confirm'
  )
}
async function start(kind: ProcessKind): Promise<void> {
  if (s.process.active) return
  if (
    kind === 'shaders' &&
    !(await confirm(
      'Validate shader archives?',
      'The runtime will read game archives and may write derived shader caches. This operation uses four workers. You can stop it from the launcher.',
      'Validate shaders',
    ))
  )
    return
  await task('Starting runtime…', async () => {
    if (s.dirtyConfig) await persistConfig()
    await validate()
    if (kind === 'play' && !s.installation?.ready)
      throw new Error(s.installation?.message ?? 'Installation is not ready.')
    await api('start_process', { config: s.config, kind })
    s.process = await api<ProcessStatus>('process_status')
    s.startedAt = Date.now()
    s.lastMetric = undefined
    addActivity(
      `${kind === 'play' ? 'Runtime launch' : kind === 'shaders' ? 'Shader validation' : 'Configuration inspection'} started.`,
    )
  })
}
async function saveConfig(): Promise<void> {
  await task('Saving preferences…', async () => {
    const dataChanged =
      snapshotDataDir !== s.config.paths.dataDir ||
      snapshotGameExe !== `${s.config.paths.gameDir}\n${s.config.paths.gameExe}`
    await persistConfig()
    await validate()
    if (dataChanged || !s.snapshot) {
      try {
        await loadSettings()
      } catch (error) {
        s.snapshot = undefined
        notify(error, true)
        return
      }
    }
    notify('Launcher preferences saved and selected paths revalidated.')
  })
}
async function navigate(page: Page, keyboard = false): Promise<void> {
  if (s.busy || dialogResolve) return
  s.page = page
  s.recordingShortcut = undefined
  render(true, keyboard)
  document.querySelector('main')!.scrollTop = 0
  if (page === 'Diagnostics' && !s.diagnostics) {
    await task('Reading diagnostics…', refreshDiagnostics)
  }
  if (page === 'Runtimes' && !s.packages && s.config.paths.larpExe) {
    await task('Reading runtime packages…', refreshRuntimes)
  }
  if (page === 'Profiles' && !s.configBackups)
    await task('Reading configuration backups…', workspace.refreshBackups)
  if (page === 'Save Games' && !s.process.active)
    await task('Reading installed saves…', workspace.refreshSaves)
}
async function refreshRuntimes(): Promise<void> {
  s.packages = await api<RuntimePackage[]>('runtime_packages', { config: s.config })
  s.backups = await api<RuntimeBackup[]>('runtime_backups', { config: s.config })
}
async function installRuntime(id: string | null): Promise<void> {
  const existing = s.packages?.filter((p) => p.status === 'Installed' && (!id || p.id === id)) ?? []
  if (
    existing.length &&
    !(await confirm(
      'Replace installed runtime libraries?',
      `The selected package may replace a different installed version (${existing.map((p) => p.title).join(', ')}). Existing bytes are backed up for restoration.`,
      'Install verified version',
    ))
  )
    return
  await task('Downloading runtime libraries…', async () => {
    s.runtimeProgress = undefined
    try {
      s.packages = await api<RuntimePackage[]>('install_runtime', { config: s.config, id })
      s.diagnostics = undefined
      notify('Runtime libraries installed and SHA-256 verified. Backups can be restored below.')
    } finally {
      await refreshRuntimes()
    }
  })
}
async function quickChange(key: string, value: string, store: string): Promise<void> {
  if (s.process.active) return
  await task('Saving quick settings…', async () => {
    if (store === 'launch') {
      const before = structuredClone(s.config.launch)
      Object.assign(s.config.launch, { [key]: value })
      if (key === 'console') s.config.launch.profile = 'default'
      s.dirtyConfig = true
      try {
        await persistConfig()
      } catch (error) {
        s.config.launch = before
        throw error
      }
    } else if (store === 'compatibility') {
      const before = structuredClone(s.config.compatibility)
      s.config.compatibility[key] = value
      s.dirtyConfig = true
      try {
        await persistConfig()
      } catch (error) {
        s.config.compatibility = before
        throw error
      }
    } else {
      await autoGraphics({ [key]: value })
    }
    notify('Quick setting saved. Applies on next launch.')
  })
}
async function handleAction(name: string): Promise<void> {
  if (workspace.ownsAction(name)) {
    await workspace.action(name)
    return
  }
  switch (name) {
    case 'import-legacy': {
      const path = await open({
        title: 'Import existing legacy launcher configuration',
        defaultPath: s.boot.legacyConfigs?.[0],
        multiple: false,
        filters: [{ name: 'Launcher configuration', extensions: ['json'] }],
      })
      if (typeof path !== 'string') return
      const imported = await api<Config>('import_legacy_config', { path })
      if (
        !(await confirm(
          'Import launcher preferences?',
          'This replaces this desktop launcher’s preferences. The source file stays untouched. Unsupported runtime options remain preserved and block Play until reviewed. Select the verified VODKA installation and separate data/cache folders before playing.',
          'Import preferences',
        ))
      )
        return
      await task('Importing launcher preferences…', async () => {
        const previous = s.config
        s.config = imported
        try {
          await persistConfig()
        } catch (error) {
          s.config = previous
          throw error
        }
        s.snapshot = undefined
        s.packages = undefined
        s.backups = undefined
        s.diagnostics = undefined
        s.runtimeVersion = undefined
        await validate()
        applyAppearance(s.config.preferences.theme, s.config.preferences.scale, s.config.preferences)
        notify('Preferences imported. Review selected paths and unsupported options before playing.')
      })
      return
    }
    case 'refresh-runtimes':
      await task('Reading runtime packages…', refreshRuntimes)
      break
    case 'install-missing':
      await installRuntime(null)
      break
    case 'preset-rtx':
    case 'preset-fsr':
      await task('Saving quick settings…', async () => {
        const nvidia = name === 'preset-rtx'
        await autoGraphics(presetValues(nvidia))
        if (nvidia) {
          s.config.compatibility.useMfgUnlocker = '1'
          s.dirtyConfig = true
          await persistConfig()
        }
        notify(
          nvidia
            ? 'DLSS Quality + DLSS FG 2× + Reflex saved. Install missing runtimes on Runtimes.'
            : 'FSR Quality + FSR FG 2× saved. Install missing runtimes on Runtimes.',
        )
      })
      break
    case 'dismiss':
      s.notice = undefined
      drawNotice()
      break
    case 'error-details':
      await modal(
        'Operation could not complete',
        `<p>${e(s.notice?.text ?? 'No error details available.')}</p>`,
        [{ value: 'close', text: 'Close', primary: true }],
      )
      break
    case 'minimize':
      await getCurrentWindow().minimize()
      break
    case 'maximize':
      await getCurrentWindow().toggleMaximize()
      break
    case 'close':
      await requestClose()
      break
    case 'launch':
      await start('play')
      break
    case 'inspect':
      await start('inspect')
      break
    case 'shaders':
      await start('shaders')
      break
    case 'stop':
      if (
        await confirm(
          'Stop the runtime operation?',
          'The launcher first requests a window close. If the runtime does not exit within three seconds, the launcher terminates its process. Unsaved runtime progress may be lost.',
          'Stop operation',
        )
      )
        await task('Stopping…', async () => {
          await api('stop_process')
        })
      break
    case 'save-config':
      await saveConfig()
      break
    case 'validate-installation':
    case 'revalidate':
      await task('Validating installation…', async () => {
        await validate()
        notify(s.installation!.message, !s.installation!.ready)
      })
      break
    case 'version':
      await task('Reading runtime version…', async () => {
        try {
          s.runtimeVersion = await api<string>('runtime_version', { config: s.config })
          s.versionError = undefined
          addActivity(`Runtime reported ${s.runtimeVersion}.`)
        } catch (error) {
          s.versionError = String(error)
          s.runtimeVersion = undefined
          throw error
        }
      })
      break
    case 'preview':
      await task('Preparing launch preview…', async () => {
        const preview = await api<Preview>('preview_launch', { config: s.config, kind: 'play' })
        s.busy = null
        render()
        await modal(
          'Launch preview',
          `<p>Values below are passed as separate process fields. No shell command is created.</p><pre>${e(JSON.stringify(preview, null, 2))}</pre>`,
          [{ value: 'close', text: 'Close', primary: true }],
        )
      })
      break
    case 'reload-graphics':
      await task('Reading graphics settings…', loadSettings)
      break
    case 'reset-graphics':
      if (
        await confirm(
          'Reset supported graphics overrides?',
          `Only ${s.boot.definitions.filter((d) => !d.advanced).length} standard settings will return to runtime defaults in ${s.snapshot?.path}. Advanced and unrelated INI keys, comments, saves and caches are preserved.`,
          'Reset supported settings',
        )
      )
        await task('Resetting graphics overrides…', async () => {
          await persistGraphics(
            Object.fromEntries(s.boot.definitions.filter((d) => !d.advanced).map((d) => [d.key, 'default'])),
          )
        })
      break
    case 'refresh-diagnostics':
      await task('Reading diagnostics…', refreshDiagnostics)
      break
    case 'clear-output':
      s.logs = []
      render()
      break
    case 'open-logs':
      await api('open_logs')
      break
    case 'source':
    case 'releases':
      await api('open_project', { page: name })
      break
    case 'reset-preferences':
      if (
        await confirm(
          'Reset launcher preferences?',
          'Appearance, logging and launch options will return to defaults. Installation paths, runtime settings.ini, game data, saves and caches remain in place. This saves launcher preferences immediately.',
          'Reset preferences',
        )
      )
        await task('Resetting launcher preferences…', async () => {
          s.config.launch = {
            ...s.config.launch,
            profile: 'default',
            console: 'default',
            skipIntro: false,
            autoMinimize: true,
            hidePipelineBanner: false,
            gameLanguage: 'auto',
            keptMipsMb: null,
            streamBudget: null,
            cardBudget: null,
            perfOverlay: 'default',
            dred: false,
            noMods: false,
            displayMode: 'default',
            fgBackend: 'default',
            dlssPreset: 'default',
            logLevel: 'info',
            recordingMode: 'default',
            collectTelemetry: false,
            titleArgs: [],
          }
          s.config.preferences = {
            ...s.config.preferences,
            theme: 'celeste',
            language: 'en',
            scale: 100,
            closeBehavior: 'ask',
            diskLogging: true,
            accent: '',
            motion: 'system',
            background: 'ambient',
            panelOpacity: 100,
          }
          s.config.compatibility = {}
          applyAppearance('celeste', 100, s.config.preferences)
          await persistConfig()
          notify('Launcher preferences reset. Runtime and game data preserved.')
        })
      break
  }
}
async function requestClose(): Promise<void> {
  if (dialogResolve || s.busy) return
  if (s.process.active) {
    await runtimeClose(s.config.preferences.closeBehavior)
    return
  }
  if (
    s.dirtyConfig &&
    !(await confirm(
      'Close with unsaved changes?',
      'Pending launcher preferences will be discarded. Saved graphics settings remain in place.',
      'Discard and close',
    ))
  )
    return
  await api('confirm_close', { stop: false })
}
async function runtimeClose(behavior: string): Promise<void> {
  if (dialogResolve) return
  if (behavior === 'detach') {
    await api('confirm_close', { stop: false })
    return
  }
  if (behavior === 'stop') {
    await api('confirm_close', { stop: true })
    return
  }
  const choice = await modal(
    'A runtime operation is active',
    '<p>Keep the runtime running after the launcher closes, or stop it before closing. Stopping can discard unsaved runtime progress.</p>',
    [
      { value: 'cancel', text: 'Cancel' },
      { value: 'detach', text: 'Keep running & close' },
      { value: 'stop', text: 'Stop & close', danger: true },
    ],
  )
  if (choice !== 'cancel') await api('confirm_close', { stop: choice === 'stop' })
}
root.addEventListener('click', (event) => {
  const target = (event.target as HTMLElement).closest<HTMLButtonElement>('button')
  if (!target || target.disabled) return
  if (target.dataset.dialog) {
    resolveDialog(target.dataset.dialog)
    return
  }
  if (target.dataset.action === 'cancel-runtime-install') {
    void api('cancel_runtime_install').catch((error) => notify(error, true))
    target.disabled = true
    target.textContent = 'Cancelling…'
    return
  }
  if (target.dataset.action === 'cancel-update') {
    void api('cancel_update_download').catch((error) => notify(error, true))
    target.disabled = true
    target.textContent = 'Cancelling…'
    return
  }
  if (dialogResolve || s.busy) return
  const run = async (): Promise<void> => {
    if (workspace.ownsButton(target)) {
      await workspace.click(target)
      return
    }
    if (target.dataset.quick) {
      await quickChange(target.dataset.quick, target.dataset.value!, target.dataset.store!)
      return
    }
    if (target.dataset.installRuntime) {
      await installRuntime(target.dataset.installRuntime)
      return
    }
    if (target.dataset.restoreRuntime) {
      if (
        await confirm(
          'Restore runtime backup?',
          'Only the listed runtime libraries will be restored. Current versions will also be backed up. An unverified previous version remains marked Installed.',
          'Restore backup',
        )
      )
        await task('Restoring runtime libraries…', async () => {
          await api('restore_runtime', { config: s.config, id: target.dataset.restoreRuntime })
          await refreshRuntimes()
          notify('Runtime backup restored. Current versions were backed up.')
        })
      return
    }
    if (target.dataset.importRuntime) {
      const files = await open({
        multiple: true,
        title: 'Import verified runtime files',
        filters: [{ name: 'Runtime libraries or archive', extensions: ['dll', 'zip', 'nupkg'] }],
      })
      if (Array.isArray(files))
        await task('Importing runtime libraries…', async () => {
          s.packages = await api<RuntimePackage[]>('import_runtime', {
            config: s.config,
            id: target.dataset.importRuntime,
            files,
          })
          await refreshRuntimes()
          notify('Verified runtime files imported.')
        })
      return
    }
    if (target.dataset.page) {
      await navigate(target.dataset.page as Page)
      return
    }
    if (target.dataset.pick) {
      const field = pathFields.find((f) => f.key === target.dataset.pick)!
      const selected = await open({
        title: field.label,
        directory: !!field.directory,
        multiple: false,
        filters: field.ext ? [{ name: field.ext.toUpperCase(), extensions: [field.ext] }] : undefined,
      })
      if (typeof selected === 'string') {
        s.config.paths[field.key] =
          field.key === 'larpExe' ? await api<string>('select_vodka_runtime', { path: selected }) : selected
        s.dirtyConfig = true
        if (field.key === 'dataDir' || field.key === 'gameDir' || field.key === 'gameExe') {
          s.snapshot = undefined
          settingsId++
        }
        if (field.key === 'larpExe') {
          s.runtimeVersion = undefined
          s.diagnostics = undefined
          s.packages = undefined
          s.backups = undefined
        }
        await validate()
        render()
      }
      return
    }
    if (target.dataset.action) await handleAction(target.dataset.action)
  }
  void run().catch((error) => notify(error, true))
})
root.addEventListener(
  'cancel',
  (event) => {
    if ((event.target as HTMLElement).id === 'dialog') {
      event.preventDefault()
      resolveDialog('cancel')
    }
  },
  true,
)
root.addEventListener('change', (event) => {
  const input = event.target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement
  const run = async (): Promise<void> => {
    if (input instanceof HTMLSelectElement && input.dataset.setting) {
      await saveGraphicsControl(input)
      return
    }
    if (s.busy || dialogResolve) return
    if (input.dataset.quickSelect) {
      await quickChange(input.dataset.quickSelect, input.value, 'graphics')
      return
    }
    if (input.dataset.quickCompat) {
      await quickChange(input.dataset.quickCompat, input.value, 'compatibility')
      return
    }
    if (input.dataset.compat) {
      await quickChange(input.dataset.compat, input.value === '' ? 'default' : input.value, 'compatibility')
      return
    }
    if (input.dataset.path) {
      s.config.paths[input.dataset.path as keyof Config['paths']] = input.value
      s.dirtyConfig = true
      if (['dataDir', 'gameDir', 'gameExe'].includes(input.dataset.path)) {
        s.snapshot = undefined
        settingsId++
      }
      if (input.dataset.path === 'larpExe') {
        s.runtimeVersion = undefined
        s.diagnostics = undefined
        s.packages = undefined
        s.backups = undefined
      }
      await validate()
      render()
    } else if (input.dataset.launch) {
      const key = input.dataset.launch as keyof Config['launch']
      const value =
        input instanceof HTMLInputElement && input.type === 'checkbox'
          ? input.checked
          : input instanceof HTMLInputElement && input.type === 'number'
            ? input.value === ''
              ? null
              : Number(input.value)
            : input.value
      Object.assign(s.config.launch, { [key]: value })
      s.dirtyConfig = true
      render()
    } else if (input.dataset.pref) {
      const value =
        input instanceof HTMLInputElement && input.type === 'checkbox'
          ? input.checked
          : ['scale', 'panelOpacity'].includes(input.dataset.pref)
            ? Number(input.value)
            : input.value
      Object.assign(s.config.preferences, { [input.dataset.pref]: value })
      s.dirtyConfig = true
      applyAppearance(s.config.preferences.theme, s.config.preferences.scale, s.config.preferences)
      render()
    } else if (input.id === 'include-prereleases' && input instanceof HTMLInputElement) {
      s.includePrereleases = input.checked
    } else if (input.id === 'title-args') {
      const args: unknown = JSON.parse(input.value)
      if (!Array.isArray(args) || !args.every((a) => typeof a === 'string'))
        throw new Error('Title arguments must be a JSON array of strings.')
      s.config.launch.titleArgs = args
      s.dirtyConfig = true
      render()
    } else if (input.id === 'log-filter') {
      s.logFilter = input.value
      document.getElementById('log-output')!.innerHTML = logs(s)
    }
  }
  void run().catch((error) => notify(error, true))
})
root.addEventListener('keydown', (event) => {
  const input = event.target
  if (event.key === 'Enter' && input instanceof HTMLSelectElement && input.dataset.setting) {
    event.preventDefault()
    if (!event.repeat) void saveGraphicsControl(input)
  }
})
document.addEventListener('keydown', (event) => {
  if (s) void workspace.keydown(event).catch((error) => notify(error, true))
})
root.addEventListener('input', (event) => {
  const input = event.target as HTMLInputElement
  if (input.id === 'graphics-search') {
    s.search = input.value
    const pos = input.selectionStart
    document.getElementById('page')!.innerHTML = renderPage(s)
    const next = document.getElementById('graphics-search') as HTMLInputElement
    next.focus()
    next.setSelectionRange(pos, pos)
  }
})
async function boot(own: (unlisten: () => void) => void): Promise<void> {
  root.innerHTML = `<div class="loading" role="status"><img src="${logo}" alt="ArgenLARP"><span>Preparing your workspace…</span><progress class="progress" aria-label="Loading launcher"></progress></div>`
  const b = await api<Bootstrap>('bootstrap')
  s = {
    boot: b,
    config: structuredClone(b.config),
    page: 'Dashboard',
    process: b.process,
    busy: 'Preparing launcher…',
    dirtyConfig: b.wrapperRequest,
    activity: [],
    logs: [],
    logFilter: 'all',
    search: '',
  }
  applyAppearance(s.config.preferences.theme, s.config.preferences.scale, s.config.preferences)
  if (b.notice) notify(b.notice, true)
  addActivity('ARGENLARP Desktop started.')
  own(
    await listen<SettingsSnapshot>('settings-changed', ({ payload }) => {
      if (payload.path === s.snapshot?.path) synchronizeGraphics(payload)
    }),
  )
  own(
    await listen<Config>('config-changed', ({ payload }) => {
      if (JSON.stringify(payload) === JSON.stringify(s.config)) return
      if (s.dirtyConfig) {
        notify(
          'Launcher preferences changed in the backend. Save your pending edits or restart to reload.',
          true,
        )
        return
      }
      s.config = structuredClone(payload)
      s.packages = undefined
      s.backups = undefined
      s.diagnostics = undefined
      s.runtimeVersion = undefined
      applyAppearance(payload.preferences.theme, payload.preferences.scale, payload.preferences)
      void Promise.allSettled([validate(), loadSettings()]).then(() => {
        if (!dialogResolve) render()
      })
    }),
  )
  own(
    await listen<ProcessStatus>('process-status', ({ payload }) => {
      const wasActive = s.process.active
      s.process = payload
      if (wasActive && !payload.active) {
        void workspace
          .refreshHistory()
          .then(() => {
            if (!dialogResolve) render()
          })
          .catch((error) => notify(error, true))
        notify(
          `${payload.message}${payload.exitCode != null ? ` (exit ${payload.exitCode})` : ''}`,
          payload.failed,
        )
        if (s.snapshot)
          void loadSettings()
            .then(() => {
              if (!dialogResolve) render()
            })
            .catch((error) => notify(error, true))
      }
      if (!dialogResolve) render()
    }),
  )
  own(
    await listen<LogLine[]>('process-log', ({ payload }) => {
      appendLogs(s, payload)
      if (!logFrame)
        logFrame = window.setTimeout(() => {
          logFrame = 0
          const host = document.getElementById('log-output')
          if (host) {
            const bottom = host.scrollHeight - host.scrollTop - host.clientHeight < 50
            host.innerHTML = logs(s)
            if (bottom) host.scrollTop = host.scrollHeight
          }
        }, 250)
    }),
  )
  own(
    await listen<string>('close-requested', ({ payload }) => {
      void (payload === 'idle' ? requestClose() : runtimeClose(payload)).catch((error) => notify(error, true))
    }),
  )
  own(
    await listen<RuntimeProgress>('runtime-progress', ({ payload }) => {
      s.runtimeProgress = payload
      const host = document.getElementById('runtime-progress')
      if (host) host.innerHTML = runtimeProgress(s)
    }),
  )
  own(
    await listen<RuntimeProgress>('update-progress', ({ payload }) => {
      s.updateProgress = payload
      workspace.updateProgress()
    }),
  )
  await api('frontend_ready')
  render()
  const results = await Promise.allSettled([
    validate(),
    loadSettings(),
    api<Hardware>('hardware_info').then((h) => {
      s.hardware = h
    }),
    workspace.refreshHistory(),
  ])
  for (const result of results) if (result.status === 'rejected') notify(result.reason, true)
  if (s.config.paths.larpExe && s.installation?.paths.find((p) => p.key === 'larpExe')?.valid) {
    try {
      s.runtimeVersion = await api<string>('runtime_version', { config: s.config })
    } catch (error) {
      s.versionError = String(error)
    }
  }
  s.busy = null
  render(true)
}
async function startFrontend(): Promise<void> {
  try {
    await session.start(boot)
  } catch (error) {
    if (logFrame) window.clearTimeout(logFrame)
    logFrame = 0
    root.setAttribute('aria-busy', 'false')
    root.innerHTML = `<div class="loading"><img src="${logo}" alt="ArgenLARP"><h1>Workspace unavailable</h1><p role="alert">${e(error)}</p><button id="retry">Try again</button></div>`
    document.getElementById('retry')!.onclick = () => {
      void startFrontend()
    }
  }
}
void startFrontend()
