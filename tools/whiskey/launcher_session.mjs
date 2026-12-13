// Exercise the existing production launcher with isolated benchmark inputs.
import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from '../../launcher/tests/webview.mjs'

const [launcher, runtime, data, cache, template, session] = process.argv.slice(2)
for (const p of [launcher, runtime, data, cache, template, session]) assert.ok(path.isAbsolute(p))
await mkdir(session)
const native = await launchWebview(launcher, path.join(session, 'launcher-home'))
const invoke = (command, args = {}) => native.page.evaluate(({ command, args }) =>
  window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
try {
  const original = JSON.parse(await readFile(template, 'utf8'))
  const config = (await invoke('bootstrap')).config
  Object.assign(config, original)
  config.integration = { configuration_schema: 1, runtime_provider: 'vodka', runtime_version: '0.7.0', runtime_commit: 'ad61e45734ef790fe2de3f16e425eb566e48fc2d' }
  config.paths = { ...config.paths, larpExe: runtime, dataDir: data, cacheDir: cache,
    shaderReplace: path.join(path.dirname(runtime), 'shader-replace'), fsrDir: path.join(path.dirname(runtime), 'fsr'),
    pipelineCache: '', dlssDir: '', streamlineDir: '', sdlDir: '' }
  config.launch.collectTelemetry = true
  config.launch.noMods = true
  config.launch.autoMinimize = false
  config.launch.titleArgs = []
  const settings = await invoke('load_settings', { config })
  assert.match(await readFile(settings.path, 'utf8'), /^frame_generation\s*=\s*off\s*$/m)
  const validation = await invoke('validate_installation', { config })
  await writeFile(path.join(session, 'validation.json'), JSON.stringify(validation, null, 2), { flag: 'wx' })
  assert.equal(validation.ready, true, validation.message)
  await invoke('save_config', { config })
  const preview = await invoke('preview_launch', { config, kind: 'play' })
  await writeFile(path.join(session, 'preview.json'), JSON.stringify(preview, null, 2), { flag: 'wx' })
  assert.ok(!preview.notices.some(n => n.blocking), JSON.stringify(preview.notices))
  await invoke('start_process', { config, kind: 'play' })
  const deadline = Date.now() + 60000
  let observed
  do {
    observed = await invoke('process_status')
    if (observed.active && observed.pid) break
    if (observed.failed) throw new Error(observed.message)
    await new Promise(resolve => setTimeout(resolve, 200))
  } while (Date.now() < deadline)
  assert.ok(observed.active && observed.pid, JSON.stringify(observed))
  const status = await invoke('process_status')
  assert.ok(status.active && status.pid, JSON.stringify(status))
  await writeFile(path.join(session, 'process.json'), JSON.stringify(status, null, 2), { flag: 'wx' })
  await writeFile(path.join(session, 'connection.json'), JSON.stringify({ endpoint: native.endpoint, launcherPid: native.child.pid }, null, 2), { flag: 'wx' })
  console.log(JSON.stringify({ status: 'TESTED', process: status, gameplay: 'NOT TESTED' }))
} catch (error) {
  await writeFile(path.join(session, 'error.json'), JSON.stringify({ status: 'BLOCKED', error: String(error.stack ?? error) }, null, 2), { flag: 'wx' })
  await native.close().catch(() => {})
  throw error
}
// Keep the harness-owned process tree alive until explicitly closed. Ending
// this orchestration command can terminate descendants in a Windows job.
await new Promise(resolve => native.child.once('exit', resolve))
await native.browser.close().catch(() => {})
process.exit(0)
