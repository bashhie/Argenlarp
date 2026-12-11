// Real launcher -> explicitly identified real runtime -> protected game input.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const base = process.env.ARGENLARP_SMOKE_HOME
assert.ok(
  base &&
    process.env.ARGENLARP_TEST_EXE &&
    process.env.ARGENLARP_REAL_RUNTIME &&
    process.env.ARGENLARP_REAL_GAME_DIR,
)
let child, browser, page, native
let launched = false
let lastStatus
let captured = ''
const invoke = async (name, args = {}) => {
  const response = await page.evaluate(
    async ({ name, args }) => {
      try {
        return { value: await window.__TAURI_INTERNALS__.invoke(name, args) }
      } catch (error) {
        return { error: error?.message ?? String(error) }
      }
    },
    { name, args },
  )
  if (response.error) throw new Error(response.error)
  return response.value
}
async function waitProcess(predicate, timeout = 30000) {
  const deadline = Date.now() + timeout
  while (Date.now() < deadline) {
    const status = await invoke('process_status')
    if (predicate(status)) return status
    await new Promise((resolve) => setTimeout(resolve, 100))
  }
  throw new Error(`Runtime completion timed out: ${JSON.stringify(await invoke('process_status'))}`)
}
try {
  native = await launchWebview(process.env.ARGENLARP_TEST_EXE, path.join(base, 'launcher'))
  ;({ child, browser, page } = native)
  const boot = await invoke('bootstrap')
  assert.equal(
    boot.configPath,
    path.join(base, 'launcher/launcher-config.json'),
    'CDP must target this isolated launcher',
  )
  const config = structuredClone(boot.config)
  config.paths = {
    ...config.paths,
    larpExe: process.env.ARGENLARP_REAL_RUNTIME,
    gameDir: process.env.ARGENLARP_REAL_GAME_DIR,
    gameExe: '',
    dataDir: path.join(base, 'data'),
    cacheDir: process.env.ARGENLARP_REAL_CACHE_DIR ?? path.join(base, 'cache'),
    shaderReplace: process.env.ARGENLARP_REAL_SHADERS ?? '',
  }
  config.launch = {
    ...config.launch,
    console: 'series-s',
    skipIntro: true,
    dred: true,
    noMods: true,
    displayMode: 'windowed',
    perfOverlay: 'mini',
    dlssPreset: 'M',
    streamBudget: 2500,
    cardBudget: 6144,
  }
  config.compatibility = { subrenderWorkers: '5', dstorageCacheGb: '0', controls: 'mnk', prompts: 'keys' }
  const installation = await invoke('validate_installation', { config })
  assert.ok(installation.ready, installation.message)
  await invoke('save_config', { config })
  assert.deepEqual((await invoke('bootstrap')).config, config)
  const before = await invoke('load_settings', { config })
  const settings = {
    resolution: '1280x720',
    frame_rate: '40',
    upscaler: 'dlss',
    upscaler_mode: 'quality',
    frame_generation: 'off',
    texture_detail: '1 level down',
    motion_blur: 'off',
    gamma: '15',
  }
  await invoke('save_settings', { config, changes: settings, revision: before.revision, path: before.path })
  // Direct backend writes do not mutate the frontend's in-memory selection.
  // Reload the actual frontend and verify its persisted state before navigating
  // or launching. This is also a real WebView navigation/event re-registration.
  await page.reload()
  await page.waitForSelector('nav', { state: 'attached' })
  await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
  await page.evaluate(() => document.querySelector('nav [data-page="Play"]').click())
  assert.equal(await page.locator('[data-path="larpExe"]').inputValue(), config.paths.larpExe)
  await page.waitForFunction(
    () => document.querySelector('[data-quick-select="resolution"]')?.value === '1280x720',
  )
  await page.evaluate(() => document.querySelector('nav [data-page="Diagnostics"]').click())
  await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
  await page.waitForSelector('#log-output')
  const version = await invoke('runtime_version', { config })
  assert.match(version, /^larp /)
  assert.doesNotMatch(version, /fixture|synthetic/i)
  const preview = await invoke('preview_launch', { config, kind: 'play' })
  assert.equal(preview.executable, process.env.ARGENLARP_REAL_RUNTIME)
  assert.equal(preview.workingDirectory, path.dirname(process.env.ARGENLARP_REAL_RUNTIME))
  assert.equal(preview.arguments[0], 'run')
  assert.equal(
    preview.arguments[1],
    path.join(process.env.ARGENLARP_REAL_GAME_DIR, 'game_scarlett_master.exe'),
  )
  for (const [key, expected] of [
    ['LARP_DATA_DIR', path.join(base, 'data')],
    ['LARP_CACHE_DIR', config.paths.cacheDir],
    ['LARP_GAME_DIR', process.env.ARGENLARP_REAL_GAME_DIR],
  ])
    assert.equal(preview.environment.find(([k]) => k === key)?.[1], expected)
  const runtimeHash = createHash('sha256')
    .update(await readFile(process.env.ARGENLARP_REAL_RUNTIME))
    .digest('hex')
  await writeFile(
    path.join(base, 'launcher-contract.json'),
    JSON.stringify(
      {
        version,
        runtimeHash,
        preview,
        definitions: boot.definitions,
        inherited: boot.inheritedDefinitions,
      },
      null,
      2,
    ),
  )
  await invoke('start_process', { config, kind: 'inspect' })
  await waitProcess((status) => !status.active && status.exitCode === 0)
  await page.evaluate(() => document.querySelector('nav [data-page="Play"]').click())
  await page.waitForFunction(
    () => document.querySelector('nav [data-page="Play"]')?.getAttribute('aria-current') === 'page',
  )
  await page.evaluate(() => document.querySelector('[data-action="launch"]').click())
  await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
  launched = true
  lastStatus = await invoke('process_status')
  assert.ok(lastStatus.pid && lastStatus.active)
  const observed = spawnSync(
    'powershell',
    [
      '-NoProfile',
      '-Command',
      `Get-CimInstance Win32_Process -Filter 'ProcessId = ${Number(lastStatus.pid)}' | Select-Object ProcessId,ExecutablePath,CommandLine | ConvertTo-Json`,
    ],
    { encoding: 'utf8', timeout: 10000 },
  )
  assert.equal(observed.status, 0)
  const observedProcess = JSON.parse(observed.stdout.replace(/^\ufeff/, ''))
  assert.equal(observedProcess.ExecutablePath.toLowerCase(), process.env.ARGENLARP_REAL_RUNTIME.toLowerCase())
  await writeFile(path.join(base, 'observed-process.json'), JSON.stringify(observedProcess, null, 2))
  await page.evaluate(() => document.querySelector('nav [data-page="Diagnostics"]').click())
  await page.waitForSelector('#log-output')
  // Bound observation. Process creation and a loading window do not prove gameplay.
  const observationSeconds = Number(process.env.ARGENLARP_OBSERVATION_SECONDS ?? 60)
  assert.ok(Number.isFinite(observationSeconds) && observationSeconds > 0 && observationSeconds <= 180)
  const finish = Date.now() + observationSeconds * 1000
  const samples = []
  while (Date.now() < finish) {
    const status = await invoke('process_status')
    lastStatus = status
    samples.push({ at: new Date().toISOString(), ...status })
    if (!status.active) break
    await new Promise((resolve) => setTimeout(resolve, 1000))
  }
  captured = await page.locator('#log-output').textContent()
  await writeFile(path.join(base, 'captured-output.txt'), captured)
  await writeFile(path.join(base, 'process-samples.json'), JSON.stringify(samples, null, 2))
  await mkdir(path.join(base, 'screenshots'), { recursive: true })
  await page.screenshot({ path: path.join(base, 'screenshots/launcher-runtime.png') })
  const fullLog = await readFile(path.join(base, 'launcher/logs/launcher.log'), 'utf8')
  assert.doesNotMatch(fullLog, /Synthetic runtime process started/)
  const status = await invoke('process_status')
  await writeFile(
    path.join(base, 'result.json'),
    JSON.stringify(
      {
        status: 'TESTED',
        launcherStarted: true,
        launcherInitialized: true,
        gameProcessStarted: true,
        settingsRequested: settings,
        settingsObserved: ['resolution=1280x720', 'frame_rate=40', 'upscaler=dlss'].filter((text) =>
          fullLog.includes(text),
        ),
        exactStage: fullLog.split('\n').filter(Boolean).slice(-25),
        observationSeconds,
        runtimeVersion: version,
        runtimeHash,
        process: status,
        stages: {
          executableDiscovered: true,
          commandConstructionVerified: true,
          processCreated: true,
          runtimeInitialized: fullLog.includes('swap chain: presenting to a window'),
          gameInitialized: fullLog.includes("the title's first settings apply:"),
          activeGameplayVerified: false,
        },
        gameplayVerified: false,
        graphicsVerifiedInGame: false,
      },
      null,
      2,
    ),
  )
  console.log(
    'PASS Actual argenlarp.exe process, executable identity, arguments, runtime working directory, isolated configuration and captured output verified. Gameplay remains unverified; see result.json for exact stage.',
  )
  if (status.active) {
    await invoke('stop_process')
    await waitProcess((status) => !status.active, 15000)
  }
  await native.close()
} catch (error) {
  if (page && !page.isClosed()) {
    lastStatus = await invoke('process_status').catch(() => lastStatus)
    captured = await page
      .locator('#log-output')
      .textContent()
      .catch(() => captured)
  }
  await writeFile(
    path.join(base, 'result.json'),
    JSON.stringify(
      {
        status: 'BLOCKED',
        gameProcessStarted: launched,
        error: String(error),
        process: lastStatus,
        capturedTail: captured?.slice(-12000),
        gameplayVerified: false,
      },
      null,
      2,
    ),
  )
  throw error
} finally {
  if (page) {
    try {
      if ((await invoke('process_status')).active) {
        await invoke('stop_process')
        await page.waitForFunction(
          async () => !(await window.__TAURI_INTERNALS__.invoke('process_status')).active,
          null,
          { timeout: 15000 },
        )
      }
    } catch {}
  }
  await browser?.close().catch(() => {})
  if (child?.exitCode == null) child?.kill()
}
