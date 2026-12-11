// Real release launcher and runtime, read-only original game, independent save
// and cache copies. Captures are evidence for a separate visual review.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cp, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const home = process.env.ARGENLARP_TEST_HOME
const exe = process.env.ARGENLARP_TEST_EXE
const runtime = process.env.ARGENLARP_REAL_RUNTIME
const game = process.env.ARGENLARP_REAL_GAME
const seed = process.env.ARGENLARP_REAL_SEED
const cache = process.env.ARGENLARP_REAL_CACHE
assert.ok([home, exe, runtime, game, seed, cache].every((value) => value && path.isAbsolute(value)))
await mkdir(home)
await cp(seed, path.join(home, 'data'), { recursive: true })
const hash = async (file) =>
  createHash('sha256')
    .update(await readFile(file))
    .digest('hex')
const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
const samples = []
const captures = []
let native
let config
let started = false
let exit
let failure
const invoke = (command, args = {}) =>
  native.page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), {
    command,
    args,
  })
function windowAction(pid, name, additional = []) {
  const output = path.join(home, `${name}.png`)
  const result = spawnSync(
    'powershell.exe',
    [
      '-NoProfile',
      '-File',
      '../tools/v2-game-window.ps1',
      '-GameProcess',
      String(pid),
      '-ExpectedExe',
      runtime,
      '-Action',
      additional.length ? 'keys' : 'capture',
      '-Output',
      output,
      ...additional,
    ],
    { encoding: 'utf8', timeout: 15000 },
  )
  captures.push({ name, exitCode: result.status, stdout: result.stdout, stderr: result.stderr, output })
  return result.status === 0
}
try {
  native = await launchWebview(exe, path.join(home, 'launcher'))
  config = (await invoke('bootstrap')).config
  config.paths = {
    ...config.paths,
    gameDir: game,
    gameExe: '',
    larpExe: runtime,
    dataDir: path.join(home, 'data'),
    cacheDir: cache,
    controls: path.join(path.dirname(runtime), 'controls.ini'),
    shaderReplace: path.join(path.dirname(runtime), 'shader-replace'),
    dlssDir: path.join(path.dirname(runtime), 'dlss'),
    fsrDir: path.join(path.dirname(runtime), 'fsr'),
    pipelineCache: '',
  }
  config.launch = {
    ...config.launch,
    profile: 'series-s-kbm',
    console: 'series-s',
    skipIntro: true,
    noMods: true,
    dred: true,
    displayMode: 'windowed',
    recordingMode: 'immediate',
    collectTelemetry: true,
  }
  config.compatibility = {}
  const settingsPath = path.join(home, 'data/7952987A/settings.ini')
  await writeFile(
    settingsPath,
    '[picture]\nlanguage = es\nframe_generation = off\nupscaler = dlss\nresolution = 1280x720\ntexture_detail = 1 level down\nupscaler_mode = quality\nframe_rate = 30\nfirst_person = off\n',
  )
  assert.equal(await invoke('runtime_version', { config }), 'larp 2.0.0-rc.1')
  const installation = await invoke('validate_installation', { config })
  assert.equal(installation.ready, true, installation.message)
  await invoke('save_config', { config })
  const preview = await invoke('preview_launch', { config, kind: 'play' })
  await writeFile(
    path.join(home, 'launch-contract.json'),
    JSON.stringify(
      {
        preview,
        runtimeSha256: await hash(runtime),
        launcherSha256: await hash(exe),
        originalDataWrites: false,
        originalCacheWrites: false,
        cache: 'independent byte copy',
      },
      null,
      2,
    ),
  )
  await invoke('start_process', { config, kind: 'play' })
  started = true
  let presentedAt
  let observedPid
  const deadline = Date.now() + 150000
  while (Date.now() < deadline) {
    const status = await invoke('process_status')
    samples.push({ at: new Date().toISOString(), ...status })
    if (!status.active) break
    if (status.pid && !observedPid) {
      observedPid = status.pid
      const result = spawnSync(
        'powershell.exe',
        [
          '-NoProfile',
          '-Command',
          `Get-CimInstance Win32_Process -Filter 'ProcessId = ${Number(status.pid)}' | Select-Object ProcessId,ParentProcessId,ExecutablePath,CommandLine | ConvertTo-Json`,
        ],
        { encoding: 'utf8', timeout: 10000 },
      )
      assert.equal(result.status, 0)
      const process = JSON.parse(result.stdout.replace(/^\ufeff/, ''))
      assert.equal(process.ExecutablePath.toLowerCase(), runtime.toLowerCase())
      await writeFile(path.join(home, 'observed-runtime-process.json'), JSON.stringify(process, null, 2))
    }
    if (!presentedAt && ['RUNTIME_INITIALIZED', 'GAME_INITIALIZED'].includes(status.phase)) {
      presentedAt = Date.now()
      windowAction(status.pid, 'first-presentation')
    }
    if (presentedAt && Date.now() - presentedAt >= 80000) break
    await delay(500)
  }
  let status = await invoke('process_status')
  if (status.active) {
    windowAction(status.pid, 'before-f10')
    windowAction(status.pid, 'f10-open', ['-Keys', 'F10'])
    windowAction(status.pid, 'f10-close', ['-Keys', 'F10'])
    windowAction(status.pid, 'mouse-motion', ['-MouseX', '120', '-MouseY', '-40'])
    await invoke('stop_process')
    const stopDeadline = Date.now() + 120000
    while (Date.now() < stopDeadline) {
      status = await invoke('process_status')
      samples.push({ at: new Date().toISOString(), ...status })
      if (!status.active) break
      await delay(250)
    }
  }
  exit = await invoke('process_status')
  assert.equal(
    exit.active,
    false,
    'Normal runtime stop did not complete; runtime remains owned and is not force-killed',
  )
  assert.equal(
    exit.exitCode,
    0,
    'Runtime shutdown must exit zero; a completed stage is not proof of normal process exit',
  )
  await native.page.screenshot({ path: path.join(home, 'launcher-final.png') })
} catch (error) {
  failure = String(error)
  throw error
} finally {
  const log = await readFile(path.join(home, 'launcher/logs/launcher.log'), 'utf8').catch(() => '')
  const stages = [...new Set([...log.matchAll(/ARGENLARP_STATUS 1 ([A-Z_]+)/g)].map((match) => match[1]))]
  exit ??= native ? await invoke('process_status').catch(() => null) : null
  await writeFile(
    path.join(home, 'result.json'),
    JSON.stringify(
      {
        status: failure ? 'BLOCKED' : 'TESTED',
        launcherStarted: Boolean(native),
        runtimeProcessCreated: started,
        observedStages: stages,
        firstPresentationCapture: captures.some(
          (capture) => capture.name === 'first-presentation' && capture.exitCode === 0,
        ),
        gameplayVerified: false,
        visualReviewRequired: true,
        f10VisualReviewRequired: true,
        samples,
        captures,
        finalProcess: exit,
        error: failure,
      },
      null,
      2,
    ),
  )
  if (native && !exit?.active) await native.close()
}
