// Production ArgenLARP launcher + source-built VODKA-derived argenlarp.exe/F10.
// Interactive observations are recorded separately; this driver cannot certify gameplay.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cp, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const base = process.env.ARGENLARP_VODKA_EVIDENCE
const runtime = process.env.ARGENLARP_VODKA_RUNTIME
const launcher = process.env.ARGENLARP_TEST_EXE
const game = process.env.ARGENLARP_REAL_GAME_DIR
assert.ok([base, runtime, launcher, game].every((p) => p && path.isAbsolute(p)))
await mkdir(base)
const data = path.join(base, 'isolated data')
const cache = path.join(base, 'isolated cache')
const home = path.join(base, 'launcher home')
await mkdir(path.join(data, '7952987A'), { recursive: true })
if (process.env.ARGENLARP_VODKA_CACHE_SEED)
  await cp(process.env.ARGENLARP_VODKA_CACHE_SEED, cache, { recursive: true })
if (process.env.ARGENLARP_VODKA_SAVE_SEED)
  await cp(process.env.ARGENLARP_VODKA_SAVE_SEED, path.join(data, '7952987A/saves'), { recursive: true })
const settings = path.join(data, '7952987A/settings.ini')
await writeFile(
  settings,
  '[picture]\nupscaler = fsr\nupscaler_mode = quality\nframe_generator = fsr\nframe_generation = off\ntexture_detail = 1 level down\nframe_rate = 60\n',
)
const sha = async (file) =>
  createHash('sha256')
    .update(await readFile(file))
    .digest('hex')
const exe = path.join(runtime, 'argenlarp.exe')
const manifest = JSON.parse(await readFile(path.join(runtime, 'runtime-manifest.json'), 'utf8'))
assert.equal(await sha(exe), manifest.runtime_sha256)
assert.equal(manifest.runtime_commit, '901ec6ca149c3440dbd732abfc98f64d00438ffe')
assert.equal(manifest.runtime_executable, 'argenlarp.exe')
assert.equal(manifest.origin, 'derived-source-build')
assert.equal(manifest.f10_integration, true)
assert.equal(path.basename(launcher), 'argenlarp-launcher.exe')
const native = await launchWebview(launcher, home)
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
const report = {
  startedUtc: new Date().toISOString(),
  launcher,
  launcherPid: native.child.pid,
  launcherSha256: await sha(launcher),
  runtime: exe,
  runtimeSha256: await sha(exe),
  cacheSeed: process.env.ARGENLARP_VODKA_CACHE_SEED ?? null,
  checks: [],
  gameplay: 'BLOCKED pending independent visual/input verification',
}
const record = async (name, value) => {
  report.checks.push({ name, at: new Date().toISOString(), value, status: 'TESTED' })
  await writeFile(path.join(base, 'process-report.json'), JSON.stringify(report, null, 2))
}
async function waitStatus(predicate, timeout = 30000) {
  const deadline = Date.now() + timeout
  while (Date.now() < deadline) {
    const state = await invoke('process_status')
    if (predicate(state)) return state
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
  throw new Error(`Runtime state deadline: ${JSON.stringify(await invoke('process_status'))}`)
}
const config = (await invoke('bootstrap')).config
config.paths = {
  ...config.paths,
  gameDir: game,
  gameExe: '',
  larpExe: exe,
  dataDir: data,
  cacheDir: cache,
  controls: '',
  shaderReplace: '',
  pipelineCache: '',
  dlssDir: process.env.ARGENLARP_VODKA_DLSS ?? '',
  fsrDir: '',
  streamlineDir: '',
  sdlDir: '',
}
config.launch = {
  ...config.launch,
  console: 'series-s',
  profile: 'series-s-kbm',
  skipIntro: true,
  noMods: true,
  displayMode: 'windowed',
  recordingMode: 'immediate',
  collectTelemetry: false,
}
config.compatibility = process.env.ARGENLARP_VODKA_LAZY === '1' ? { lazyPipelines: '1' } : {}
let snapshot = await invoke('load_settings', { config })
snapshot = await invoke('save_settings', {
  config,
  path: snapshot.path,
  revision: snapshot.revision,
  changes: { resolution: '1280x720' },
})
assert.ok(!(await readFile(settings, 'utf8')).includes('resolution'))
await record('Resolution uses the launcher sidecar and supported environment interface', snapshot)
await record(
  'Native directory selection resolves and verifies the real runtime',
  await invoke('select_vodka_runtime', { path: runtime }),
)
await record(
  'Version reports release, commit and genuine upstream CLI version',
  await invoke('runtime_version', { config }),
)
const installation = await invoke('validate_installation', { config })
assert.equal(installation.ready, true, installation.message)
await record('Game and runtime installation validation', installation)
await invoke('save_config', { config })
const preview = await invoke('preview_launch', { config, kind: 'play' })
assert.equal(path.basename(preview.executable).toLowerCase(), 'argenlarp.exe')
assert.ok(!preview.notices.some((notice) => notice.blocking))
assert.ok(
  !preview.environment.some(([key]) =>
    ['LARP_CONTROLS_INI', 'LARP_FG_BACKEND', 'LARP_PROFILE_CSV', 'LARP_DEFER_LISTS'].includes(key),
  ),
)
await record('Actual command, environment, working directory and settings paths', preview)

// Execute the real config command through the same launcher-owned process runner.
await invoke('start_process', { config, kind: 'inspect' })
let status = await waitStatus((state) => !state.active && state.exitCode !== null)
await record('Observed config completion status', status)
assert.equal(status.exitCode, 0)
assert.equal(path.basename(status.imagePath).toLowerCase(), 'argenlarp.exe')
await record('Genuine runtime config process exited and released ownership', status)

// Negative cases use missing paths or malformed input; no replacement runtime.
for (const [name, modify] of [
  [
    'Reject missing executable',
    (c) => {
      c.paths.larpExe = path.join(runtime, 'missing/argenlarp.exe')
    },
  ],
  [
    'Reject upstream vodka.exe as product runtime',
    (c) => {
      c.paths.larpExe = path.join(runtime, 'vodka.exe')
    },
  ],
  [
    'Reject legacy larp.exe',
    (c) => {
      c.paths.larpExe = path.join(runtime, 'larp.exe')
    },
  ],
  [
    'Reject unsupported ArgenLARP deferred recording',
    (c) => {
      c.launch.recordingMode = 'deferred'
    },
  ],
  [
    'Reject unsupported ArgenLARP telemetry',
    (c) => {
      c.launch.collectTelemetry = true
    },
  ],
]) {
  const invalid = structuredClone(config)
  modify(invalid)
  await assert.rejects(invoke('start_process', { config: invalid, kind: 'play' }))
  assert.equal((await invoke('process_status')).active, false)
  await record(name, true)
}

await native.page.evaluate(() => document.querySelector('nav [data-page="Play"]').click())
await native.page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
// Real Play button calls the actual production start_process command.
await native.page.evaluate(() => {
  const button = document.querySelector('[data-action="launch"]')
  if (!button || button.disabled) throw new Error('Play button is disabled')
  button.click()
})
status = await waitStatus((state) => state.active)
const osProcess = JSON.parse(
  execFileSync(
    'powershell',
    [
      '-NoProfile',
      '-Command',
      `[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false); Get-CimInstance Win32_Process -Filter 'ProcessId=${status.pid}' | Select-Object ProcessId,ParentProcessId,ExecutablePath,CommandLine,CreationDate | ConvertTo-Json -Compress`,
    ],
    { encoding: 'utf8' },
  ),
)
assert.equal(osProcess.ParentProcessId, native.child.pid)
assert.equal(path.resolve(osProcess.ExecutablePath).toLowerCase(), path.resolve(exe).toLowerCase())
assert.equal(path.basename(osProcess.ExecutablePath).toLowerCase(), 'argenlarp.exe')
await record('Windows independently verifies the genuine VODKA child image and parent PID', osProcess)
await assert.rejects(invoke('start_process', { config, kind: 'play' }))
await record('Duplicate runtime start is rejected', true)
await writeFile(path.join(base, 'config-used.json'), JSON.stringify(config, null, 2))

// A local command file permits bounded observations while preserving ownership.
// This is test driver control, never an IPC endpoint in the product or VODKA.
let last = '',
  closed = false,
  working = false,
  sequence = 1
const samples = []
const tick = async () => {
  if (closed || working) return
  working = true
  try {
    const status = await invoke('process_status')
    samples.push({ at: new Date().toISOString(), ...status })
    await writeFile(path.join(base, 'current.json'), JSON.stringify(status, null, 2))
    const text = await readFile(path.join(base, 'command.json'), 'utf8').catch(() => '')
    if (text && text !== last) {
      last = text
      const request = JSON.parse(text)
      let result
      if (request.action === 'stop') {
        await invoke('stop_process')
        result = await invoke('process_status')
      } else if (request.action === 'settings') result = await invoke('load_settings', { config })
      else if (request.action === 'start') {
        assert.equal(status.active, false)
        if (request.upscaler) {
          const current = await invoke('load_settings', { config })
          await invoke('save_settings', {
            config,
            path: current.path,
            revision: current.revision,
            changes: { upscaler: request.upscaler },
          })
        }
        await invoke('start_process', { config, kind: 'play' })
        sequence++
        result = await invoke('process_status')
      } else if (request.action === 'capture-launcher') {
        await native.page.screenshot({ path: path.join(base, `launcher-${sequence}.png`) })
        result = true
      } else if (request.action === 'close') {
        assert.equal(status.active, false, 'Keep ownership while the game is still running')
        closed = true
        clearInterval(timer)
        clearTimeout(deadline)
        await native.close()
        result = { launcherExitCode: native.child.exitCode }
      } else throw new Error('Unknown command')
      await writeFile(path.join(base, 'response.json'), JSON.stringify({ request, result }, null, 2))
    }
    await writeFile(path.join(base, 'samples.json'), JSON.stringify(samples, null, 2))
  } catch (error) {
    await writeFile(
      path.join(base, 'driver-error.json'),
      JSON.stringify({ at: new Date().toISOString(), error: String(error) }, null, 2),
    )
  } finally {
    working = false
  }
}
const timer = setInterval(tick, 1000)
const deadline = setTimeout(
  async () => {
    clearInterval(timer)
    const status = await invoke('process_status')
    await writeFile(
      path.join(base, 'observation-deadline.json'),
      JSON.stringify(
        { status, gameplay: 'BLOCKED: interactive certification not completed within 25 minutes' },
        null,
        2,
      ),
    )
    if (status.active) {
      await invoke('stop_process')
      await waitStatus((state) => !state.active, 60000)
    }
    closed = true
    await native.close()
  },
  25 * 60 * 1000,
)
console.log(
  `VODKA-derived argenlarp.exe running: PID ${status.pid}; launcher PID ${native.child.pid}; evidence ${base}`,
)
