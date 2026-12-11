// Production WebView2/IPC and real-runtime checks. The lifecycle cases below
// use a separately identified fixture and cannot establish gameplay readiness.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const home = process.env.ARGENLARP_TEST_HOME
const exe = process.env.ARGENLARP_TEST_EXE
const runtime = process.env.ARGENLARP_REAL_RUNTIME
assert.ok([home, exe, runtime].every((value) => value && path.isAbsolute(value)))
await mkdir(home, { recursive: false })
const checks = []
const check = (name, evidence) => {
  checks.push({ name, status: 'TESTED', evidence })
  console.log(`PASS ${name}`)
}
const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
let native
let config
const invoke = (command, args = {}) =>
  native.page.evaluate(
    async ({ command, args }) => {
      try {
        return await window.__TAURI_INTERNALS__.invoke(command, args)
      } catch (error) {
        throw new Error(error?.message ?? JSON.stringify(error))
      }
    },
    { command, args },
  )
async function statusUntil(predicate, seconds = 20) {
  const deadline = Date.now() + seconds * 1000
  while (Date.now() < deadline) {
    const status = await invoke('process_status')
    if (predicate(status)) return status
    await delay(100)
  }
  throw new Error(`Process state did not settle: ${JSON.stringify(await invoke('process_status'))}`)
}
async function failure(candidate, kind, phase) {
  await assert.rejects(invoke('start_process', { config: candidate, kind }))
  const status = await invoke('process_status')
  assert.equal(status.phase, phase)
  assert.equal(status.active, false)
  assert.equal(status.failed, true)
  check(phase, status)
}
try {
  native = await launchWebview(exe, path.join(home, 'launcher'))
  const boot = await invoke('bootstrap')
  assert.equal(boot.appVersion, '2.0.0-rc.1')
  config = structuredClone(boot.config)
  config.paths.larpExe = runtime
  config.paths.dataDir = path.join(home, 'data')
  config.paths.cacheDir = path.join(home, 'cache')
  config.paths.gameDir = path.join(home, 'game fixture')
  config.paths.gameExe = ''
  const game = config.paths.gameDir
  await mkdir(game)
  // An intact header for launcher PE validation, with no executable sections.
  // The real runtime must reject it before executing any title code.
  const pe = Buffer.alloc(256)
  pe.write('MZ')
  pe.writeUInt32LE(64, 60)
  pe.write('PE\0\0', 64, 'binary')
  pe.writeUInt16LE(0x8664, 68)
  await writeFile(path.join(game, 'game_scarlett_master.exe'), pe)
  for (const name of ['common.rpf', 'data.rpf', 'shaders.rpf', 'textures.rpf', 'levels.rpf', 'script.rpf'])
    await writeFile(path.join(game, name), 'synthetic metadata fixture; no game content')
  await writeFile(path.join(game, 'MicrosoftGame.config'), '<Game><TitleId>A1B2C3D4</TitleId></Game>')
  check('Production launcher initialization and version', { pid: native.child.pid, version: boot.appVersion })
  const missing = structuredClone(config)
  missing.paths.larpExe = path.join(home, 'absent/argenlarp.exe')
  await failure(missing, 'inspect', 'RUNTIME_NOT_FOUND')
  const invalid = structuredClone(config)
  invalid.paths.larpExe = path.join(home, 'invalid/argenlarp.exe')
  await mkdir(path.dirname(invalid.paths.larpExe))
  await writeFile(invalid.paths.larpExe, 'invalid executable')
  await failure(invalid, 'inspect', 'RUNTIME_INVALID')
  const profile = structuredClone(config)
  profile.launch.profile = 'invalid-profile'
  await failure(profile, 'inspect', 'PROFILE_FAILED')
  const paths = structuredClone(config)
  paths.paths.cacheDir = paths.paths.dataDir
  await failure(paths, 'inspect', 'CONFIGURATION_INVALID')
  const absent = structuredClone(config)
  absent.paths.larpExe = path.join(home, 'without Agility/argenlarp.exe')
  await mkdir(path.dirname(absent.paths.larpExe))
  await copyFile(runtime, absent.paths.larpExe)
  await failure(absent, 'play', 'DEPENDENCY_UNAVAILABLE')
  const unsupported = structuredClone(config)
  unsupported.compatibility = { rt: 'off' }
  await failure(unsupported, 'play', 'UNSUPPORTED_STARTUP_OPTION')
  assert.equal(await invoke('runtime_version', { config }), 'larp 2.0.0-rc.1')
  for (let count = 0; count < 2; count++) {
    await invoke('start_process', { config, kind: 'inspect' })
    const status = await statusUntil((status) => !status.active && status.exitCode === 0)
    assert.equal(status.failed, false)
  }
  check(
    'Real runtime config command, captured output, exit zero and relaunch',
    await invoke('launch_history'),
  )
  await invoke('start_process', { config, kind: 'play' })
  const rejected = await statusUntil((status) => !status.active && status.failed)
  assert.notEqual(rejected.exitCode, 0)
  const log = await readFile(path.join(home, 'launcher/logs/launcher.log'), 'utf8')
  assert.match(log, /ARGENLARP_STATUS 1 INITIALIZATION_STARTED/)
  assert.match(log, /ARGENLARP_STATUS 1 INITIALIZATION_FAILED/)
  assert.doesNotMatch(log, /ARGENLARP_STATUS 1 RUNTIME_INITIALIZED/)
  check('Real runtime rejects invalid title; no false readiness; child is reaped', rejected)
  const fixtureDir = path.join(home, 'lifecycle fixture')
  await mkdir(path.join(fixtureDir, 'D3D12'), { recursive: true })
  const fixture = path.join(fixtureDir, 'argenlarp.exe')
  const compiled = spawnSync(
    'rustc',
    ['--edition', '2024', 'tests/release-runtime-fixture.rs', '-C', 'debuginfo=0', '-o', fixture],
    { encoding: 'utf8' },
  )
  assert.equal(compiled.status, 0, compiled.stderr)
  await writeFile(
    path.join(fixtureDir, 'D3D12/D3D12Core.dll'),
    'synthetic presence marker; fixture never loads D3D12',
  )
  config.paths.larpExe = fixture
  for (const [argument, code, signal] of [
    ['fixture-adapter-fail', 8, 'ADAPTER_FAILED'],
    ['fixture-crash', 7, null],
  ]) {
    config.launch.titleArgs = [argument]
    await invoke('start_process', { config, kind: 'play' })
    const result = await statusUntil((status) => !status.active)
    assert.equal(result.exitCode, code)
    assert.equal(result.failed, true)
    if (signal)
      assert.match(
        await readFile(path.join(home, 'launcher/logs/launcher.log'), 'utf8'),
        new RegExp(`ARGENLARP_STATUS 1 ${signal}`),
      )
    check(`Controlled ${argument} exit classification`, result)
  }
  config.launch.titleArgs = ['fixture-timeout']
  await invoke('start_process', { config, kind: 'play' })
  await assert.rejects(invoke('start_process', { config, kind: 'play' }))
  const timeout = await statusUntil((status) => status.phase === 'STARTUP_TIMEOUT', 195)
  assert.equal(timeout.active, true)
  assert.match(timeout.message, /remains tracked/)
  check('Actual 180-second startup deadline and duplicate-launch protection', timeout)
  await invoke('stop_process')
  const stopped = await statusUntil((status) => !status.active)
  assert.equal(stopped.exitCode, 0)
  check('Graceful cancellation after startup timeout and child cleanup', stopped)
  config.launch.titleArgs = []
  await invoke('start_process', { config, kind: 'play' })
  await statusUntil((status) => status.phase === 'RUNTIME_INITIALIZED')
  const launcher = native.child
  const closeStarted = Date.now()
  await invoke('confirm_close', { stop: true })
  await delay(6500)
  assert.equal(launcher.exitCode, null, 'Launcher must remain alive while its child saves/shuts down')
  await native.page.waitForEvent('close', { timeout: 15000 })
  while (launcher.exitCode === null && Date.now() - closeStarted < 20000) await delay(100)
  assert.equal(launcher.exitCode, 0)
  check('Stop-and-close retains child ownership beyond six seconds and exits normally', {
    elapsedMs: Date.now() - closeStarted,
    exitCode: launcher.exitCode,
  })
  await native.browser.close().catch(() => {})
  native = null
  await writeFile(
    path.join(home, 'result.json'),
    JSON.stringify({ status: 'TESTED', gameplayVerified: false, checks }, null, 2),
  )
} catch (error) {
  await writeFile(
    path.join(home, 'result.json'),
    JSON.stringify({ status: 'BLOCKED', error: String(error), checks }, null, 2),
  )
  throw error
} finally {
  if (native) {
    const active = await invoke('process_status').catch(() => null)
    if (active?.active) {
      await invoke('stop_process').catch(() => {})
      await statusUntil((status) => !status.active, 30).catch(() => {})
    }
    await native.close()
  }
}
