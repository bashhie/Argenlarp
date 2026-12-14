// Exercise production launcher IPC with isolated, explicitly selected inputs.
import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { createRequire } from 'node:module'
import { launchWebview } from '../launcher/tests/webview.mjs'
const require = createRequire(new URL('../launcher/package.json', import.meta.url))
const { chromium } = require('playwright')

const [action, session, ...args] = process.argv.slice(2)
if (action === 'launch') {
  const [launcher, runtime, data, cache, template, nvidia] = args
  for (const p of [session, launcher, runtime, data, cache, template]) assert.ok(path.isAbsolute(p))
  await mkdir(session)
  const native = await launchWebview(launcher, path.join(session, 'launcher-home'))
  const invoke = (command, args = {}) => native.page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
  try {
    const config = (await invoke('bootstrap')).config
    Object.assign(config, JSON.parse(await readFile(template, 'utf8')))
    config.paths = { ...config.paths, larpExe: runtime, dataDir: data, cacheDir: cache,
      shaderReplace: path.join(path.dirname(runtime), 'shader-replace'), fsrDir: path.join(path.dirname(runtime), 'fsr'),
      dlssDir: nvidia ? path.join(nvidia, 'dlss') : '', streamlineDir: nvidia ? path.join(nvidia, 'streamline') : '', pipelineCache: '', sdlDir: '' }
    config.launch.collectTelemetry = true
    config.launch.noMods = true
    config.launch.autoMinimize = false
    // F10 is authoritative: do not pin its live window mode through launch env.
    config.launch.displayMode = 'default'
    config.launch.titleArgs = []
    const validation = await invoke('validate_installation', { config })
    await writeFile(path.join(session, 'validation.json'), JSON.stringify(validation, null, 2), { flag: 'wx' })
    assert.equal(validation.ready, true, validation.message)
    await invoke('save_config', { config })
    const preview = await invoke('preview_launch', { config, kind: 'play' })
    assert.ok(!preview.notices.some(n => n.blocking), JSON.stringify(preview.notices))
    await writeFile(path.join(session, 'preview.json'), JSON.stringify(preview, null, 2), { flag: 'wx' })
    await writeFile(path.join(session, 'connection.json'), JSON.stringify({ endpoint: native.endpoint, launcherPid: native.child.pid }, null, 2), { flag: 'wx' })
    await invoke('start_process', { config, kind: 'play' })
    const status = await invoke('process_status')
    assert.ok(status.active && status.pid, JSON.stringify(status))
    await writeFile(path.join(session, 'initial-process.json'), JSON.stringify(status, null, 2), { flag: 'wx' })
    console.log(JSON.stringify(status))
  } catch (error) {
    await writeFile(path.join(session, 'error.json'), JSON.stringify({ error: String(error.stack ?? error) }, null, 2), { flag: 'wx' })
    await native.close().catch(() => {})
    throw error
  }
  // Keep the job alive while launcher/runtime own the gameplay session.
  await new Promise(resolve => native.child.once('exit', resolve))
  await native.browser.close().catch(() => {})
} else {
  const connection = JSON.parse(await readFile(path.join(session, 'connection.json'), 'utf8'))
  const browser = await chromium.connectOverCDP(connection.endpoint)
  try {
    const page = browser.contexts()[0].pages()[0]
    const invoke = (command, args = {}) => page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
    const status = await invoke('process_status')
    if (action === 'configure') {
      assert.equal(status.active, false, 'Close the owned game normally before configuring')
      const config = (await invoke('bootstrap')).config
      const before = await invoke('load_settings', { config })
      const changes = JSON.parse(await readFile(args[0], 'utf8'))
      const after = await invoke('save_settings', { config, changes, revision: before.revision, path: before.path })
      console.log(JSON.stringify(after))
    } else if (action === 'start') {
      assert.equal(status.active, false)
      const config = (await invoke('bootstrap')).config
      await invoke('start_process', { config, kind: 'play' })
      console.log(JSON.stringify(await invoke('process_status')))
    } else if (action === 'close') {
      assert.equal(status.active, false)
      await invoke('confirm_close', { stop: false })
    } else if (action === 'status') {
      await writeFile(path.join(session, `status-${Date.now()}.json`), JSON.stringify(status, null, 2), { flag: 'wx' })
      console.log(JSON.stringify(status))
    } else throw new Error('Unknown action')
  } finally { await browser.close().catch(() => {}) }
}
