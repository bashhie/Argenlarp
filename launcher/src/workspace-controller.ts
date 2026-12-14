import { open, save } from '@tauri-apps/plugin-dialog'
import { api } from './api'
import { applyAppearance } from './palette'
import { isEditing, shortcutChord, shortcutConflict } from './shortcuts'
import { escapeHtml as e } from './state'
import type {
  AppState,
  Config,
  ConfigBackup,
  GraphicsProfile,
  HistoryEntry,
  Page,
  Release,
  SettingsSnapshot,
  Setup,
  Values,
} from './types'
import { updateProgress } from './workspace-pages'

interface Context {
  state: () => AppState
  task: (label: string, work: () => Promise<void>) => Promise<void>
  notify: (message: unknown, error?: boolean) => void
  render: () => void
  confirm: (title: string, detail: string, action: string) => Promise<boolean>
  prompt: (title: string, value: string) => Promise<string | null>
  persist: () => Promise<void>
  graphics: (values: Values) => Promise<void>
  loadSettings: () => Promise<void>
  navigate: (page: Page, keyboard?: boolean) => Promise<void>
  launch: () => Promise<void>
  diagnostics: () => Promise<void>
}
export function workspaceController(ctx: Context) {
  const actions = new Set([
    'scan-pc',
    'refresh-history',
    'refresh-backups',
    'backup-config',
    'capture-profile',
    'import-profile',
    'reset-shortcuts',
    'reset-accent',
    'check-updates',
    'import-saves',
    'import-save-folder',
    'refresh-saves',
    'export-saves',
    'recover-saves',
    'inspect-mods',
  ])
  const refreshBackups = async () => {
    ctx.state().configBackups = await api<ConfigBackup[]>('configuration_backups')
  }
  const refreshHistory = async () => {
    ctx.state().history = await api<HistoryEntry[]>('launch_history')
  }
  const refreshSaves = async () => {
    const s = ctx.state()
    s.saves = undefined
    s.saves = await api('list_saves', { config: s.config })
  }
  const changeConfig = async (change: (config: Config) => void) => {
    const s = ctx.state(),
      before = structuredClone(s.config),
      dirty = s.dirtyConfig
    change(s.config)
    try {
      await ctx.persist()
    } catch (error) {
      s.config = before
      s.dirtyConfig = dirty
      throw error
    }
  }
  const profileAction = async (id: string, action: string) => {
    const s = ctx.state(),
      profile = s.config.graphicsProfiles.find((p) => p.id === id)
    if (!profile) throw new Error('This profile is no longer available.')
    if (s.process.active) throw new Error('Stop the runtime before changing profiles.')
    if (action === 'apply') {
      if (
        !(await ctx.confirm(
          'Apply graphics profile?',
          `Replace the supported graphics overrides for this title with “${profile.name}”? Unrelated settings, game saves and caches are preserved.`,
          'Apply profile',
        ))
      )
        return
      await ctx.task('Applying graphics profile…', async () => {
        const unsupported = Object.keys(profile.values).filter(
          (key) => !s.boot.definitions.some((definition) => definition.key === key),
        )
        if (unsupported.length)
          throw new Error(
            `Profile contains settings unavailable in VODKA v0.7.0: ${unsupported.join(', ')}. The profile is preserved; edit or export it for recovery.`,
          )
        await ctx.graphics(
          Object.fromEntries(s.boot.definitions.map((d) => [d.key, profile.values[d.key] ?? 'default'])),
        )
        ctx.notify(`“${profile.name}” applied to runtime settings. It takes effect on the next launch.`)
      })
    } else if (action === 'export') {
      await ctx.task('Exporting graphics profile…', async () => {
        const path = await api<string>('export_graphics_profile', {
          profile: { format: 'argenlarp-graphics-v1', name: profile.name, values: profile.values },
        })
        ctx.notify(`Graphics profile exported to ${path}`)
      })
    } else if (action === 'delete') {
      if (
        await ctx.confirm(
          'Delete saved profile?',
          `Remove “${profile.name}” from the launcher? The active runtime settings stay as they are.`,
          'Delete profile',
        )
      )
        await ctx.task('Deleting saved profile…', () =>
          changeConfig((c) => {
            c.graphicsProfiles = c.graphicsProfiles.filter((p) => p.id !== id)
          }),
        )
    } else {
      const name = await ctx.prompt(
        action === 'rename' ? 'Rename graphics profile' : 'Duplicate graphics profile',
        action === 'rename' ? profile.name : `${profile.name} copy`,
      )
      if (!name) return
      await ctx.task('Saving graphics profile…', () =>
        changeConfig((c) => {
          if (action === 'rename') c.graphicsProfiles.find((p) => p.id === id)!.name = name
          else c.graphicsProfiles.push({ ...structuredClone(profile), id: crypto.randomUUID(), name })
        }),
      )
    }
  }
  return {
    ownsAction: (name: string) => actions.has(name),
    ownsButton: (target: HTMLButtonElement) =>
      Boolean(
        target.dataset.location ||
          target.dataset.setupFilter ||
          target.dataset.recordShortcut ||
          target.dataset.profile ||
          target.dataset.restoreConfig ||
          target.dataset.downloadUpdate,
      ),
    refreshHistory,
    refreshBackups,
    refreshSaves,
    async click(target: HTMLButtonElement): Promise<boolean> {
      const s = ctx.state()
      if (target.dataset.location) {
        await api('open_location', { config: s.config, location: target.dataset.location })
        return true
      }
      if (target.dataset.setupFilter) {
        s.setupFilter = target.dataset.setupFilter
        ctx.render()
        return true
      }
      if (target.dataset.recordShortcut) {
        s.recordingShortcut =
          s.recordingShortcut === target.dataset.recordShortcut ? undefined : target.dataset.recordShortcut
        ctx.render()
        return true
      }
      if (target.dataset.profile) {
        await profileAction(target.dataset.profile, target.dataset.profileAction!)
        return true
      }
      if (target.dataset.restoreConfig) {
        if (
          !(await ctx.confirm(
            'Restore configuration backup?',
            'Restore launcher preferences and supported graphics settings for this title? Current preferences are backed up first. Installation paths, game saves and cache data are preserved.',
            'Restore configuration',
          ))
        )
          return true
        await ctx.task('Restoring configuration…', async () => {
          if (s.dirtyConfig) await ctx.persist()
          if (!s.snapshot) throw new Error('Load the selected title’s graphics before restoring.')
          s.snapshot = await api<SettingsSnapshot>('restore_configuration', {
            config: s.config,
            id: target.dataset.restoreConfig,
            revision: s.snapshot.revision,
            confirmed: true,
          })
          s.config = (await api<{ config: Config }>('bootstrap')).config
          applyAppearance(s.config.preferences.theme, s.config.preferences.scale, s.config.preferences)
          await ctx.loadSettings()
          await refreshBackups()
          ctx.notify('Configuration restored. A recovery backup of the previous values was saved.')
        })
        return true
      }
      if (target.dataset.downloadUpdate) {
        const asset = s.releases
          ?.flatMap((r) => r.assets)
          .find((a) => a.id === Number(target.dataset.downloadUpdate))
        if (!asset?.sha256) throw new Error('Check official releases again before downloading.')
        await ctx.task('Downloading verified update…', async () => {
          s.updatePath = undefined
          s.updateProgress = undefined
          s.updatePath = await api<string>('download_update', { assetId: asset.id, expected: asset.sha256 })
          ctx.notify(
            'Official release package SHA-256 verified. Open the download folder to upgrade manually.',
          )
        })
        return true
      }
      return false
    },
    async action(name: string): Promise<boolean> {
      const s = ctx.state()
      switch (name) {
        case 'inspect-mods': {
          await ctx.task('Inspecting installed components…', async () => {
            const result = await api<{
              components: { name: string; kind: string; enabled: boolean; conflict: boolean }[]
              warnings: string[]
            }>('mod_inventory', { config: s.config })
            const view = document.querySelector('#mods-inventory')
            if (view)
              view.innerHTML =
                result.components
                  .map(
                    (c) =>
                      `<p><strong>${e(c.name)}</strong> · ${e(c.kind)} · ${c.enabled ? 'Enabled' : 'Disabled'}${c.conflict ? ' · CONFLICT: duplicate name' : ''}</p>`,
                  )
                  .join('') + result.warnings.map((w) => `<p>${e(w)}</p>`).join('')
          })
          return true
        }
        case 'refresh-saves':
          await ctx.task('Reading installed saves…', refreshSaves)
          return true
        case 'import-save-folder':
        case 'import-saves': {
          if (s.process.active) throw new Error('Close the game before importing saves.')
          const folder = name === 'import-save-folder'
          const path = await open({
            title: folder ? 'Select an XGameSave saves folder' : 'Import Save (.ZIP)',
            multiple: false,
            directory: folder,
            ...(folder ? {} : { filters: [{ name: 'Save backup', extensions: ['zip'] }] }),
          })
          if (!path || Array.isArray(path)) return true
          let preview:
            | {
                supported: boolean
                reason: string | null
                titleId: string
                destination: string
                archiveSha256: string
                targetRevision: string
                existingFiles: number
                files: { path: string; bytes: number }[]
                bytes: number
                profiles: string[]
                sourceFormat: string
              }
            | undefined
          await ctx.task('Validating save backup…', async () => {
            preview = await api('preview_save_zip', { config: s.config, path })
          })
          if (!preview) return true
          if (!preview.supported) {
            await ctx.confirm(
              'Save archive preview',
              `${preview.reason}\n\n${preview.files.map((f) => `${f.path} (${f.bytes} bytes)`).join('\n')}`,
              'Close preview',
            )
            return true
          }
          const verified = preview
          const detail = `Source: ${verified.sourceFormat}\nGame: ${verified.titleId}\nDestination: ${verified.destination}\nProfiles / containers: ${verified.profiles.join(', ')}\nArchive: ${verified.files.length} files, ${verified.bytes} bytes\nExisting destination: ${verified.existingFiles} files. The entire save directory will be replaced; the previous directory is retained in .argenlarp-save-backups.\n\n${verified.files.map((f) => `${f.path} (${f.bytes} bytes)`).join('\n')}`
          if (
            !(await ctx.confirm('Replace saves with this verified backup?', detail, 'Back up & import saves'))
          )
            return true
          await ctx.task('Importing verified saves…', async () => {
            const result = await api<{ destination: string; backup: string; files: number }>(
              'import_save_zip',
              {
                config: s.config,
                path,
                archiveSha256: verified.archiveSha256,
                targetRevision: verified.targetRevision,
                confirmed: true,
              },
            )
            ctx.notify(
              `Imported ${result.files} save files into ${result.destination}. Recovery backup: ${result.backup}`,
            )
            await refreshSaves()
          })
          return true
        }
        case 'export-saves': {
          if (s.process.active) throw new Error('Close the game before exporting saves.')
          const path = await save({
            title: 'Export Save (.ZIP)',
            defaultPath: `ArgenLARP-Saves-${Date.now()}.zip`,
            filters: [{ name: 'Save backup', extensions: ['zip'] }],
          })
          if (path)
            await ctx.task('Exporting verified saves…', async () => {
              const result = await api<string>('export_save_zip', { config: s.config, path })
              ctx.notify(`Save ZIP exported and verified: ${result}`)
            })
          return true
        }
        case 'recover-saves':
          if (
            await ctx.confirm(
              'Recover previous saves?',
              'With the game closed, restore saves from the pending import journal. Staged content and recovery records will be retained.',
              'Recover saves',
            )
          ) {
            await ctx.task('Recovering previous saves…', async () => {
              const result = await api<string>('recover_save_import', { config: s.config, confirmed: true })
              await refreshSaves()
              ctx.notify(`Save recovery complete: ${result}`)
            })
          }
          return true
        case 'scan-pc':
          await ctx.task('Scanning PC…', async () => {
            s.setup = await api<Setup>('pc_setup', { config: s.config })
            s.hardware = s.setup.hardware
            ctx.notify(
              `PC Setup completed: ${s.setup.checks.filter((c) => c.status === 'OK').length} checks OK.`,
            )
          })
          return true
        case 'refresh-history':
          await ctx.task('Reading launch history…', refreshHistory)
          return true
        case 'refresh-backups':
          await ctx.task('Reading configuration backups…', refreshBackups)
          return true
        case 'backup-config':
          await ctx.task('Backing up configuration…', async () => {
            if (s.dirtyConfig) await ctx.persist()
            s.configBackups = await api<ConfigBackup[]>('backup_configuration', { config: s.config })
            ctx.notify('Configuration backup created. Game saves and cache data are untouched.')
          })
          return true
        case 'capture-profile': {
          const name = await ctx.prompt(
            'Save current graphics profile',
            `My graphics ${s.config.graphicsProfiles.length + 1}`,
          )
          if (!name || !s.snapshot) return true
          await ctx.task('Saving graphics profile…', () =>
            changeConfig((c) =>
              c.graphicsProfiles.push({
                id: crypto.randomUUID(),
                name,
                values: structuredClone(s.snapshot!.values),
              }),
            ),
          )
          ctx.notify(`Graphics profile “${name}” saved.`)
          return true
        }
        case 'import-profile': {
          const path = await open({
            title: 'Import ArgenLARP graphics profile',
            multiple: false,
            filters: [{ name: 'ArgenLARP graphics JSON', extensions: ['json'] }],
          })
          if (typeof path !== 'string') return true
          const profile = await api<Omit<GraphicsProfile, 'id'>>('import_graphics_profile', { path })
          if (
            !(await ctx.confirm(
              'Import graphics profile?',
              `Save “${profile.name}” with ${Object.keys(profile.values).length} supported overrides? Active graphics settings change only when you apply it.`,
              'Import profile',
            ))
          )
            return true
          await ctx.task('Importing graphics profile…', () =>
            changeConfig((c) =>
              c.graphicsProfiles.push({
                id: crypto.randomUUID(),
                name: profile.name,
                values: profile.values,
              }),
            ),
          )
          return true
        }
        case 'reset-shortcuts':
          if (
            await ctx.confirm(
              'Restore launcher shortcuts?',
              'Replace your launcher shortcuts with the defaults? In-game controls are preserved.',
              'Restore shortcuts',
            )
          )
            await ctx.task('Saving default shortcuts…', () =>
              changeConfig((c) => {
                c.shortcuts = structuredClone(s.boot.defaultShortcuts)
              }),
            )
          return true
        case 'reset-accent':
          s.config.preferences.accent = ''
          s.dirtyConfig = true
          applyAppearance(s.config.preferences.theme, s.config.preferences.scale, s.config.preferences)
          ctx.render()
          return true
        case 'check-updates':
          await ctx.task('Checking official releases…', async () => {
            s.releases = await api<Release[]>('check_updates', { preview: Boolean(s.includePrereleases) })
            s.checkedUpdatesAt = new Date().toLocaleTimeString()
            ctx.notify(`Official release check completed. ${s.releases.length} release(s) in this channel.`)
          })
          return true
        default:
          return false
      }
    },
    async keydown(event: KeyboardEvent): Promise<void> {
      const s = ctx.state()
      if (event.repeat || event.isComposing || document.querySelector('dialog[open]')) return
      if (s.recordingShortcut) {
        if (s.busy) return
        event.preventDefault()
        if (event.key === 'Escape') {
          s.recordingShortcut = undefined
          ctx.render()
          return
        }
        const chord = event.key === 'Backspace' ? '' : shortcutChord(event)
        if (chord == null) return
        const conflict = shortcutConflict(s.config.shortcuts, s.recordingShortcut, chord)
        if (conflict) {
          ctx.notify(`That shortcut is already assigned to ${conflict}. Choose another combination.`, true)
          return
        }
        const action = s.recordingShortcut
        await ctx.task('Saving launcher shortcut…', async () => {
          await changeConfig((c) => {
            c.shortcuts[action] = chord
          })
          s.recordingShortcut = undefined
          ctx.notify('Launcher shortcut saved.')
        })
        return
      }
      if (s.busy || isEditing(event.target)) return
      const chord = shortcutChord(event)
      const action = Object.entries(s.config.shortcuts).find(([, value]) => value && value === chord)?.[0]
      if (!action) return
      event.preventDefault()
      if (action === 'launch') {
        if (s.installation?.ready && !s.process.active) await ctx.launch()
      } else if (action === 'refresh-diagnostics') await ctx.task('Reading diagnostics…', ctx.diagnostics)
      else await ctx.navigate(action as Page, true)
    },
    updateProgress() {
      const host = document.getElementById('update-progress')
      if (host) host.innerHTML = updateProgress(ctx.state())
    },
  }
}
