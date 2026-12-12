// Launch and observe the production application with exact candidate provenance.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { createRequire } from 'node:module'
import { execFileSync } from 'node:child_process'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { launchWebview } from '../../launcher/tests/webview.mjs'

const require = createRequire(new URL('../../launcher/package.json', import.meta.url))
const { chromium } = require('playwright')

const [action, configPath, sessionPath] = process.argv.slice(2)
assert.ok(path.isAbsolute(configPath) && path.isAbsolute(sessionPath))
const inputs = JSON.parse(await readFile(configPath, 'utf8'))
const session = path.resolve(sessionPath)
const sha = async file => createHash('sha256').update(await readFile(file)).digest('hex')
const normalized = file => path.resolve(file.replace(/^\\\\\?\\/, '')).toLowerCase()
const save = (name, data) => writeFile(path.join(session, name), JSON.stringify(data, null, 2), { flag: 'wx' })
const manifestPath = path.join(inputs.runtime, 'runtime-manifest.json')
const runtime = path.join(inputs.runtime, 'argenlarp.exe')
const launcher = inputs.launcher
const manifest = JSON.parse(await readFile(manifestPath, 'utf8'))
const build = JSON.parse((await readFile(inputs.launcherRecord, 'utf8')).replace(/^\uFEFF/, ''))
assert.equal(manifest.runtime_executable, 'argenlarp.exe')
assert.equal(path.basename(launcher), 'argenlarp-launcher.exe')
assert.equal(await sha(runtime), manifest.runtime_sha256)
assert.equal(await sha(launcher), build.launcher_sha256)
assert.equal(await sha(manifestPath), build.runtime_manifest_sha256)
assert.equal(manifest.source_commit, build.runtime_source_commit)
for (const file of manifest.dependency_manifest) {
  assert.equal(await sha(path.join(inputs.runtime, file.path)), file.sha256, file.path)
}

if (action === 'open') {
  await mkdir(session)
  const native = await launchWebview(launcher, path.join(session, 'launcher-home'))
  const invoke = (command, args = {}) => native.page.evaluate(({ command, args }) =>
    window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
  try {
    const template = JSON.parse(await readFile(inputs.profileTemplate, 'utf8'))
    const config = (await invoke('bootstrap')).config
    Object.assign(config, template)
    config.paths = { ...config.paths, larpExe: runtime, dataDir: inputs.data,
      cacheDir: inputs.cache, shaderReplace: path.join(inputs.runtime, 'shader-replace'),
      fsrDir: path.join(inputs.runtime, 'fsr'), pipelineCache: '', gameExe: '' }
    config.launch.collectTelemetry = true
    config.launch.noMods = true
    config.launch.autoMinimize = false
    config.compatibility.lazyPipelines = '1'
    const settings = await invoke('load_settings', { config })
    assert.match(await readFile(settings.path, 'utf8'), /^frame_generation\s*=\s*off\s*$/m)
    assert.equal((await invoke('runtime_version', { config })).trim(),
      `ArgenLARP F10 · VODKA v${manifest.runtime_version} · ${manifest.runtime_commit.slice(0, 12)} · ${manifest.cli_version}`)
    const installation = await invoke('validate_installation', { config })
    assert.equal(installation.ready, true, installation.message)
    await invoke('save_config', { config })
    const preview = await invoke('preview_launch', { config, kind: 'play' })
    assert.ok(!preview.notices.some(notice => notice.blocking), JSON.stringify(preview.notices))
    assert.equal(normalized(preview.executable), normalized(runtime))
    const environment = Object.fromEntries(preview.environment)
    assert.equal(normalized(environment.LARP_DATA_DIR), normalized(inputs.data))
    assert.equal(normalized(environment.LARP_CACHE_DIR), normalized(inputs.cache))
    await save('connection.json', { endpoint: native.endpoint, launcherPid: native.child.pid, runtime, launcher })
    await save('preview.json', preview)
    await save('config.json', config)
    await save('candidate.json', { manifest, build, runtime_sha256: await sha(runtime),
      launcher_sha256: await sha(launcher), manifest_sha256: await sha(manifestPath),
      settings_sha256: await sha(settings.path), settings_path: settings.path, installation,
      status: 'TESTED', gameplay: 'BLOCKED', reason: 'Runtime has not been started' })
    await native.page.screenshot({ path: path.join(session, 'launcher-ready.png') })
    console.log(JSON.stringify({ status: 'TESTED', launcherPid: native.child.pid, session }))
  } catch (error) {
    await save('open-error.json', { status: 'BLOCKED', error: String(error.stack ?? error) })
    await native.close().catch(() => {})
    throw error
  } finally {
    await native.browser.close().catch(() => {})
  }
  process.exit(0)
}

const connection = JSON.parse(await readFile(path.join(session, 'connection.json'), 'utf8'))
const browser = await chromium.connectOverCDP(connection.endpoint)
const page = browser.contexts()[0].pages()[0]
const invoke = (command, args = {}) => page.evaluate(({ command, args }) =>
  window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
try {
  if (action === 'play') {
    const cache = JSON.parse(await readFile(inputs.cacheVerification, 'utf8'))
    assert.equal(cache.status, 'TESTED')
    assert.equal(normalized(cache.arm), normalized(inputs.cache))
    assert.ok(inputs.cacheSeed, 'The authoritative immutable seed must be explicitly selected')
    const gateDirectory = path.join(session, `cache-launch-gate-${Date.now()}`)
    const gateArgs = inputs.cacheJournalDirectory ? ['--journal-directory',
      path.join(inputs.cacheJournalDirectory, `launch-gate-${Date.now()}`)] : []
    execFileSync('python', [fileURLToPath(new URL('./cache-launch-gate.py', import.meta.url)),
      '--result', inputs.cacheVerification, '--seed', inputs.cacheSeed, '--arm', inputs.cache,
      '--evidence', gateDirectory, ...gateArgs], { encoding: 'utf8', stdio: ['ignore', 'inherit', 'inherit'] })
    const config = (await invoke('bootstrap')).config
    const preview = await invoke('preview_launch', { config, kind: 'play' })
    assert.ok(!preview.notices.some(notice => notice.blocking))
    assert.equal(normalized(preview.executable), normalized(runtime))
    const environment = Object.fromEntries(preview.environment)
    assert.equal(normalized(environment.LARP_CACHE_DIR), normalized(inputs.cache))
    assert.equal(normalized(environment.LARP_DATA_DIR), normalized(inputs.data))
    // Exercise the normal product button and its validation/settings workflow.
    await page.locator('[data-action="launch"]').first().click()
    await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke('process_status')).active,
      undefined, { timeout: 60000 })
    const status = await invoke('process_status')
    assert.ok(status.active && status.pid)
    assert.equal(status.parentPid, connection.launcherPid)
    assert.equal(normalized(status.imagePath), normalized(runtime))
    const observed = JSON.parse(execFileSync('powershell.exe', ['-NoProfile', '-Command',
      `Get-CimInstance Win32_Process -Filter 'ProcessId=${Number(status.pid)}' | Select-Object ProcessId,ParentProcessId,ExecutablePath,CommandLine | ConvertTo-Json`],
      { encoding: 'utf8' }).replace(/^\uFEFF/, ''))
    assert.equal(observed.ParentProcessId, connection.launcherPid)
    await save(`launch-${Date.now()}.json`, { status: 'TESTED', gameplay: 'BLOCKED', process: status, observed,
      launcher_pid: connection.launcherPid, runtime_pid: status.pid, runtime_parent_pid: observed.ParentProcessId,
      observed_runtime_image: observed.ExecutablePath,
      launch_preview_sha256: createHash('sha256').update(JSON.stringify(preview)).digest('hex'),
      runtime_sha256: await sha(runtime), launcher_sha256: await sha(launcher), cache_verification: cache,
      cache_launch_gate: gateDirectory,
      launch_mode: 'argenlarp-launcher.exe normal Launch ArgenLARP button' })
    console.log(JSON.stringify(status))
  } else if (action === 'stop') {
    await invoke('stop_process')
    console.log(JSON.stringify(await invoke('process_status')))
  } else if (action === 'close') {
    assert.equal((await invoke('process_status')).active, false)
    await invoke('confirm_close', { stop: false })
  } else if (action === 'status') {
    const status = await invoke('process_status')
    const history = await invoke('launch_history')
    await save(`status-${Date.now()}.json`, { status, history })
    console.log(JSON.stringify({ status, history }))
  } else {
    throw new Error('Use open, play, status, stop or close')
  }
} finally {
  await browser.close().catch(() => {})
}
