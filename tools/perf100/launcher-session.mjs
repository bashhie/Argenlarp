// Launcher-owned production execution with independent data and cache arms.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { createRequire } from 'node:module'
import { readFile, writeFile, mkdir } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const launcherPackage = new URL('../../launcher/package.json', import.meta.url)

const [action, directory, runtimeOverride, cacheOverride, launcherOverride, dataOverride] = process.argv.slice(2)
assert.ok(directory && path.isAbsolute(directory), 'Pass an absolute session directory')
const hash = async file => createHash('sha256').update(await readFile(file)).digest('hex')
const session = path.resolve(directory)
if (action === 'open') {
  const baseline = path.resolve(session, '../baseline-sealed')
  const inputs = JSON.parse(await readFile(path.join(baseline, 'inputs.json'), 'utf8'))
  assert.equal(inputs.status, 'TESTED')
  const runtime = runtimeOverride ?? path.join(baseline, 'runtime/argenlarp.exe')
  const cache = cacheOverride ?? inputs.writable_cache
  const launcher = launcherOverride ?? path.join(baseline, 'argenlarp-launcher.exe')
  if (!launcherOverride) assert.equal(await hash(launcher), inputs.launcher_sha256)
  if (!runtimeOverride) assert.equal(await hash(runtime), inputs.runtime_sha256)
  const support = process.env.ARGENLARP_WEBVIEW_SUPPORT
    ? path.resolve(process.env.ARGENLARP_WEBVIEW_SUPPORT)
    : fileURLToPath(new URL('../../launcher/tests/webview.mjs', import.meta.url))
  const { launchWebview } = await import(pathToFileURL(support))
  await mkdir(session)
  const home = path.join(session, 'launcher-home')
  const native = await launchWebview(launcher, home)
  const invoke = (command, args = {}) => native.page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
  const baselineConfig = process.env.ARGENLARP_BASELINE_CONFIG
  assert.ok(baselineConfig && path.isAbsolute(baselineConfig), 'Set ARGENLARP_BASELINE_CONFIG to the preserved launch profile')
  const previous = JSON.parse(await readFile(baselineConfig, 'utf8'))
  const config = (await invoke('bootstrap')).config
  Object.assign(config, previous)
  config.paths = { ...config.paths, larpExe: runtime, dataDir: dataOverride ?? path.join(baseline, 'data-arm-A'), cacheDir: cache,
    shaderReplace: path.join(path.dirname(runtime), 'shader-replace'), fsrDir: path.join(path.dirname(runtime), 'fsr'), pipelineCache: '' }
  config.launch.collectTelemetry = true
  config.compatibility.lazyPipelines = '1'
  const settings = await invoke('load_settings', { config })
  assert.match(await readFile(settings.path, 'utf8'), /^frame_generation\s*=\s*off\s*$/m)
  const validation = await invoke('validate_installation', { config })
  assert.equal(validation.ready, true, validation.message)
  await invoke('save_config', { config })
  const preview = await invoke('preview_launch', { config, kind: 'play' })
  assert.ok(!preview.notices.some(notice => notice.blocking), JSON.stringify(preview.notices))
  const env = Object.fromEntries(preview.environment)
  assert.equal(path.resolve(env.LARP_DATA_DIR), path.resolve(config.paths.dataDir))
  assert.equal(path.resolve(env.LARP_CACHE_DIR), path.resolve(cache))
  assert.equal(path.resolve(preview.executable.replace(/^\\\\\?\\/, '')), path.resolve(runtime))
  await writeFile(path.join(session, 'connection.json'), JSON.stringify({ endpoint: native.endpoint, launcherPid: native.child.pid, home, runtime }, null, 2))
  await writeFile(path.join(session, 'config.json'), JSON.stringify(config, null, 2))
  await writeFile(path.join(session, 'preview.json'), JSON.stringify(preview, null, 2))
  await writeFile(path.join(session, 'inputs.json'), JSON.stringify({ launcherSha256: await hash(launcher), runtimeSha256: await hash(runtime), settingsSha256: await hash(settings.path), validation, originalDataWrites: false }, null, 2))
  await native.page.screenshot({ path: path.join(session, 'launcher.png') })
  console.log(JSON.stringify({ status: 'TESTED', launcherPid: native.child.pid, session, runtime }))
  await native.browser.close()
  process.exit(0)
}

const require = createRequire(launcherPackage)
const { chromium } = require('playwright')
const connection = JSON.parse(await readFile(path.join(session, 'connection.json'), 'utf8'))
const browser = await chromium.connectOverCDP(connection.endpoint)
const page = browser.contexts()[0].pages()[0]
const invoke = (command, args = {}) => page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
let result
if (action === 'play') {
  const config = (await invoke('bootstrap')).config
  const preview = await invoke('preview_launch', { config, kind: 'play' })
  await writeFile(path.join(session, `launch-${Date.now()}.json`), JSON.stringify(preview, null, 2))
  result = await invoke('start_process', { config, kind: 'play' })
  await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke('process_status')).active, { timeout: 120000 })
  const status = await invoke('process_status')
  assert.ok(status.pid, 'Launcher must own an initialized runtime process')
  const runtime = path.resolve(config.paths.larpExe)
  const environment = preview.environment
    .filter(([name]) => /^(LARP_|VKD3D_|ARGENLARP_)/i.test(name))
    .map(([name, value]) => ({ name: name.toUpperCase(), value:
      name.toUpperCase() === 'LARP_DATA_DIR' ? '<isolated-data>' :
      name.toUpperCase() === 'LARP_MNK_BINDINGS' ? '<isolated-bindings>' : value }))
    .sort((left, right) => left.name.localeCompare(right.name))
  const settingsPath = preview.settingsPath
  const launchRecord = { pid: status.pid, runtime, runtime_sha256: await hash(runtime),
    settings_path: settingsPath, settings_sha256_before: await hash(settingsPath),
    runtime_environment_sha256: createHash('sha256').update(JSON.stringify(environment)).digest('hex'),
    runtime_environment_identity: environment, launcher_preview_sha256:
      createHash('sha256').update(JSON.stringify(preview)).digest('hex'), launch_mode: 'ArgenLARP launcher process API' }
  await writeFile(path.join(session, 'launch-record.json'), JSON.stringify(launchRecord, null, 2))
  result = { ...result, process: status, launchRecord }
} else if (action === 'stop') {
  result = await invoke('stop_process')
} else if (action === 'close') {
  assert.equal((await invoke('process_status')).active, false)
  result = await invoke('confirm_close', { stop: false })
} else {
  result = { status: await invoke('process_status'), history: await invoke('launch_history') }
}
await writeFile(path.join(session, `${action}-${Date.now()}.json`), JSON.stringify(result, null, 2))
console.log(JSON.stringify(result))
await browser.close()
