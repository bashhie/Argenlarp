// Starts the real core through the actual launcher with copied save/settings.
// Keep this process alive to retain CDP access; commands are structured JSON.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { access, cp, mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const home = process.env.ARGENLARP_TEST_HOME
const exe = process.env.ARGENLARP_TEST_EXE
const runtime = process.env.ARGENLARP_REAL_RUNTIME
const game = process.env.ARGENLARP_REAL_GAME
const seed = process.env.ARGENLARP_REAL_SEED
const cache = process.env.ARGENLARP_REAL_CACHE
assert.ok([home, exe, runtime, game, seed, cache].every((v) => v && path.isAbsolute(v)))
await assert.rejects(access(home), 'Use a new isolated gameplay directory')
await mkdir(home, { recursive: true })
const data = path.join(home, 'data')
await cp(seed, data, { recursive: true })
process.env.ARGENLARP_RUNTIME_EXE = runtime
process.env.LARP_GAME_DIR = game
process.env.LARP_DATA_DIR = data
process.env.LARP_CACHE_DIR = cache
process.env.LARP_DLSS_PATH = path.join(path.dirname(runtime), 'dlss')
process.env.LARP_FSR_PATH = path.join(path.dirname(runtime), 'fsr')
process.env.LARP_CONTROLS_INI = path.join(path.dirname(runtime), 'controls.ini')
const native = await launchWebview(exe, home)
const { page } = native
const invoke = (command, args = {}) =>
  page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
const { config } = await invoke('bootstrap')
config.launch.console = 'series-s'
config.launch.recordingMode = process.env.ARGENLARP_RECORDING ?? 'immediate'
config.launch.skipIntro = true
config.launch.noMods = true
config.launch.logLevel = 'info'
config.launch.collectTelemetry = true
// Equal settings for both recording modes; only this isolated data copy changes.
const settingsPath = path.join(data, '7952987A/settings.ini')
const settingsText =
  '[picture]\nlanguage = es\nframe_generation = 2x\nupscaler = dlss\nresolution = 1920x1080\ntexture_detail = 1 level down\nupscaler_mode = quality\nframe_rate = 60\nfirst_person = off\nupscaler_sharpening = 0.3\n'
await writeFile(settingsPath, settingsText)
await invoke('save_config', { config })
await invoke('start_process', { config, kind: 'play' })
const status = await invoke('process_status')
await writeFile(
  path.join(home, 'launch.json'),
  JSON.stringify(
    {
      status,
      config,
      runtimeSha256: createHash('sha256')
        .update(await readFile(runtime))
        .digest('hex'),
      launcher: exe,
      launchedAt: new Date().toISOString(),
    },
    null,
    2,
  ),
)
console.log(`Started real gameplay PID ${status.pid}; launcher PID ${native.child.pid}; ${home}`)
const readline = await import('node:readline')
const input = readline.createInterface({ input: process.stdin, terminal: false })
// File-based command API for the independent shell session. A finite observation
// timeout is intentional; no force-kill is used on game shutdown.
let last = ''
const timer = setInterval(async () => {
  try {
    const command = await readFile(path.join(home, 'command.json'), 'utf8').catch(() => '')
    if (!command || command === last) return
    last = command
    const request = JSON.parse(command)
    let result
    if (request.action === 'status') result = await invoke('process_status')
    else if (request.action === 'stop') result = await invoke('stop_process')
    else if (request.action === 'start') {
      assert.ok(!(await invoke('process_status')).active, 'Close the previous game first')
      assert.ok(['immediate', 'deferred'].includes(request.mode))
      // Preserve this test run's writes; restore the same copied seed at the
      // same selected data path for an equivalent next-mode comparison.
      await rename(data, path.join(home, `data-after-${Date.now()}`))
      await cp(seed, data, { recursive: true })
      await writeFile(settingsPath, settingsText)
      config.launch.recordingMode = request.mode
      await invoke('save_config', { config })
      await invoke('start_process', { config, kind: 'play' })
      result = await invoke('process_status')
      await writeFile(
        path.join(home, `launch-${request.mode}-${Date.now()}.json`),
        JSON.stringify({ config, result }, null, 2),
      )
    } else if (request.action === 'close-launcher') {
      const status = await invoke('process_status')
      assert.ok(!status.active, 'Close game first')
      clearInterval(timer)
      clearTimeout(deadline)
      await native.close()
      input.close()
      result = { closed: true }
    } else throw new Error('Unknown gameplay controller command')
    await writeFile(path.join(home, 'response.json'), JSON.stringify({ request, result }, null, 2))
  } catch (error) {
    await writeFile(path.join(home, 'response.json'), JSON.stringify({ error: String(error) }))
  }
}, 500)
const deadline = setTimeout(() => {
  clearInterval(timer)
  input.close()
  native.browser.close().catch(() => {})
}, 3600000)
