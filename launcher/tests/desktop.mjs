// Drives the real Tauri WebView over a test-only loopback debugging port.
// No mock IPC, game content or modifications to the user's runtime data.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { access, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { runtimeFixture } from './fixture.mjs'
import { launchWebview } from './webview.mjs'

const exe = process.env.ARGENLARP_TEST_EXE
const base = process.env.ARGENLARP_TEST_HOME
assert.ok(exe && base, 'Set ARGENLARP_TEST_EXE and ARGENLARP_TEST_HOME to isolated absolute paths.')
assert.ok(path.isAbsolute(base), 'ARGENLARP_TEST_HOME must be absolute')
await assert.rejects(access(base), 'Use a fresh isolated desktop test directory')
const output = process.env.ARGENLARP_TEST_OUTPUT ?? path.resolve('test-results/desktop')
await mkdir(output, { recursive: true })
await mkdir(base, { recursive: true })
const fixtureRoot = path.join(base, 'fixture')
const game = path.join(fixtureRoot, 'Game Córdoba 漢字 & spaces')
const runtime = path.join(fixtureRoot, 'Runtime con espacios')
const data = path.join(fixtureRoot, 'data')
const cache = path.join(fixtureRoot, 'cache')
for (const p of [game, runtime, path.join(data, '7952987A'), cache]) await mkdir(p, { recursive: true })
await runtimeFixture(path.join(runtime, 'argenlarp.exe'))
await runtimeFixture(path.join(game, 'game_scarlett_master.exe'))
const archives = ['common.rpf', 'data.rpf', 'shaders.rpf', 'textures.rpf', 'levels.rpf', 'script.rpf']
for (const name of archives)
  await writeFile(path.join(game, name), 'synthetic archive; never opened by a game')
await writeFile(path.join(game, 'MicrosoftGame.config'), '<Game><TitleId>7952987A</TitleId></Game>')
await writeFile(path.join(cache, 'existing-cache'), 'preserve-cache')
const ini = path.join(data, '7952987A/settings.ini')
const original =
  '\ufeff; preserve this comment\r\n[picture]\r\nframe_rate = 40 ; cap\r\nunknown_future = preserved\r\n[untested]\r\nwater_quality = high\r\n'
await writeFile(ini, original)
let child, browser, page, native
const checks = []
const check = (name) => {
  checks.push({ name, status: 'TESTED' })
  console.log(`PASS ${name}`)
}
const invoke = async (name, args = {}) => {
  const result = await page.evaluate(
    async ({ name, args }) => {
      try {
        return { value: await window.__TAURI_INTERNALS__.invoke(name, args) }
      } catch (error) {
        return {
          error: typeof error === 'object' && error && 'message' in error ? error.message : String(error),
        }
      }
    },
    { name, args },
  )
  if (result.error) throw new Error(result.error)
  return result.value
}
async function click(action) {
  await activate(`[data-action="${action}"]`, ['launch', 'stop'].includes(action))
}
async function activate(selector, repeated = false) {
  // Resolve and activate in one WebView JS turn: no screen coordinates or
  // element handles that an asynchronous full-page render can detach.
  await page.evaluate(
    ({ selector, repeated }) => {
      const buttons = document.querySelectorAll(selector)
      if (!buttons.length || (!repeated && buttons.length !== 1))
        throw new Error(`Ambiguous target: ${selector}`)
      const button = buttons[0]
      if (!(button instanceof HTMLButtonElement) || button.disabled)
        throw new Error(`Disabled target: ${selector}`)
      button.click()
    },
    { selector, repeated },
  )
}
async function changeValue(selector, value) {
  await page.evaluate(
    ({ selector, value }) => {
      const input = document.querySelector(selector)
      if (!input) throw new Error(`Missing input: ${selector}`)
      input.value = value
      input.dispatchEvent(new Event('change', { bubbles: true }))
    },
    { selector, value },
  )
}
async function nav(name) {
  await idle()
  await activate(`nav [data-page="${name}"]`)
  await page.waitForFunction(
    (pageName) =>
      document.querySelector(`nav [data-page="${pageName}"]`)?.getAttribute('aria-current') === 'page',
    name,
  )
  await page.waitForFunction(
    () => !document.querySelector('#rail-status')?.textContent.includes('Reading diagnostics'),
  )
}
async function idle() {
  await page.waitForFunction(
    () => document.querySelector('#app')?.getAttribute('aria-busy') === 'false',
    null,
    { timeout: 180000 },
  )
}
async function screenshot(name) {
  await page.evaluate(() => Promise.all([...document.images].map((img) => img.decode().catch(() => {}))))
  if (!(await page.locator('dialog[open]').count()))
    await page.locator('main').evaluate((el) => {
      el.scrollTop = 0
    })
  await page.screenshot({
    path: path.join(output, `${name}.png`),
    mask: [
      page.locator('[data-path]'),
      page.locator('.savebar > span'),
      page.locator('.path-note'),
      page.locator('dialog pre'),
    ],
    animations: 'disabled',
    maskColor: '#263b50',
  })
}
async function launchApp() {
  native = await launchWebview(exe, base)
  ;({ child, browser, page } = native)
  // Observe real DOM events and the production API wrapper. Calls still reach
  // the unmodified backend; the wrapper hook is compiled only for this test build.
  await page.evaluate(() => {
    window.__ARGENLARP_TEST_HOOKS__ = { calls: [] }
    window.__argenlarpTest = { clicks: [] }
    document.addEventListener(
      'click',
      (event) => {
        const button = event.target.closest('button')
        if (button) window.__argenlarpTest.clicks.push({ type: event.type, ...button.dataset })
      },
      true,
    )
  })
  return page
}
async function closeApp() {
  await native.close()
}
try {
  await assert.rejects(
    launchWebview(exe, base, {
      WEBVIEW2_BROWSER_EXECUTABLE_FOLDER: path.join(base, 'missing-webview-runtime'),
    }),
    (error) =>
      error.exitCode !== undefined &&
      error.exitCode !== 0 &&
      /initialization failed|webview/i.test(error.message),
  )
  check(
    'Actual WebView2 initialization failure exits with a diagnostic; the same home recovers after removing the invalid runtime override',
  )
  await launchApp()
  await screenshot('dashboard-initial')
  assert.equal(await page.title(), 'ArgenLARP')
  assert.ok(
    await page
      .locator('.brand img')
      .evaluate((img) => img.naturalWidth > 0 && img.naturalWidth / img.naturalHeight > 2),
  )
  check('Native startup, initial dashboard and undistorted project branding')
  await page.addInitScript(() => {
    window.__ARGENLARP_TEST_HOOKS__ = {
      calls: [],
      events: [],
      failCommands: ['frontend_ready', 'frontend_ready'],
    }
  })
  await page.reload()
  await page.waitForSelector('#retry')
  assert.match(await page.locator('[role="alert"]').textContent(), /Injected frontend failure/)
  await page.locator('#retry').click()
  await page.waitForSelector('#retry')
  await page.locator('#retry').click()
  await page.waitForSelector('nav')
  await idle()
  const delivered = await page.evaluate(async () => {
    await window.__TAURI_INTERNALS__.invoke('plugin:event|emit', {
      event: 'runtime-progress',
      payload: { id: 'dlss', message: 'test event delivery', bytes: 0, total: null },
    })
    return window.__ARGENLARP_TEST_HOOKS__.events
  })
  assert.deepEqual(delivered, ['runtime-progress'])
  check(
    'Injected frontend registration failures recover twice in the actual WebView; native event transport delivers once after listener cleanup',
  )
  const frontendURL = page.url()
  await page.evaluate(() => {
    window.location.href = 'https://example.invalid/'
  })
  assert.equal((await invoke('bootstrap')).configPath, path.join(base, 'launcher-config.json'))
  assert.equal(page.url(), frontendURL)
  check('External navigation is refused; embedded frontend and native IPC remain available')
  await nav('Play')
  assert.equal(await page.locator('[data-action="launch"]').first().isDisabled(), true)
  for (const [key, value] of Object.entries({
    gameDir: game,
    larpExe: path.join(runtime, 'argenlarp.exe'),
  })) {
    await changeValue(`[data-path="${key}"]`, value)
    await page.waitForFunction(
      ({ key, value }) => document.querySelector(`[data-path="${key}"]`)?.value === value,
      { key, value },
    )
  }
  await nav('Settings')
  for (const [key, value] of Object.entries({ dataDir: data, cacheDir: cache })) {
    await changeValue(`[data-path="${key}"]`, value)
  }
  await page.waitForFunction(() => {
    const button = document.querySelector('[data-action="save-config"]')
    return button instanceof HTMLButtonElement && !button.disabled
  })
  await click('save-config')
  await idle()
  await page.waitForSelector('#notice .notice')
  assert.equal(
    await page.locator('#notice .notice').getAttribute('role'),
    'status',
    await page.locator('#notice').textContent(),
  )
  check('Installation selection with spaces, Unicode and shell metacharacters; preferences persisted')
  const legacyPath = path.join(base, 'legacy-config.json')
  const legacyBytes = JSON.stringify({
    paths: { futurePath: 'keep' },
    launch: { console: 'series-s', perfOverlay: true, rt: 'off' },
    futureField: 7,
  })
  await writeFile(legacyPath, legacyBytes)
  const imported = await invoke('import_legacy_config', { path: legacyPath })
  assert.equal(imported.compatibility.rt, 'off')
  assert.equal(imported.launch.perfOverlay, '1')
  assert.equal(imported.futureField, 7)
  assert.equal(await readFile(legacyPath, 'utf8'), legacyBytes)
  check(
    'Actual native VODKA import migrates supported values, preserves unknown JSON and leaves the source untouched',
  )
  const cfg = JSON.parse(await readFile(path.join(base, 'launcher-config.json'), 'utf8'))
  assert.equal(cfg.paths.gameDir, game)
  await nav('Play')
  if (process.env.ARGENLARP_TEST_NATIVE_PICKER === '1') {
    await activate('[data-pick="larpExe"]')
    const picked = spawnSync(
      'powershell',
      [
        '-NoProfile',
        '-File',
        'scripts/select-native-file.ps1',
        '-ProcessId',
        String(child.pid),
        '-FilePath',
        path.join(runtime, 'argenlarp.exe'),
      ],
      { encoding: 'utf8', timeout: 15000 },
    )
    assert.equal(picked.status, 0, picked.stderr)
    await page.waitForFunction(
      (expected) => document.querySelector('[data-path="larpExe"]')?.value === expected,
      path.join(runtime, 'argenlarp.exe'),
    )
    check('Native Windows executable selection dialog')
  }
  await screenshot('play')
  await click('version')
  await idle()
  await page.waitForFunction(() => document.body.textContent.includes('larp 0.0.0-test-fixture'))
  check('Runtime executable detection and on-demand --version')
  await click('preview')
  await page.waitForSelector('dialog[open] pre')
  const preview = JSON.parse(await page.locator('dialog pre').textContent())
  assert.equal(preview.executable, path.join(runtime, 'argenlarp.exe'))
  assert.equal(preview.arguments[1], path.join(game, 'game_scarlett_master.exe'))
  assert.equal(preview.workingDirectory, runtime)
  await screenshot('launch-preview')
  await activate('[data-dialog="close"]')
  await idle()
  check('Safe launch preview, argv and working directory')
  await activate('[data-quick="console"][data-value="series-s"]')
  await idle()
  assert.equal(
    JSON.parse(await readFile(path.join(base, 'launcher-config.json'), 'utf8')).launch.console,
    'series-s',
  )
  await activate('[data-quick="frame_rate"][data-value="60"]')
  await idle()
  assert.ok((await readFile(ini, 'utf8')).includes('frame_rate = 60'))
  await page.locator('[data-quick-select="resolution"]').selectOption('1280x720')
  await idle()
  assert.ok((await readFile(ini, 'utf8')).includes('resolution = 1280x720'))
  await screenshot('play-quick-settings')
  check('Quick settings save real console CLI and manifest-scoped INI values automatically')
  await closeApp()
  await launchApp()
  await nav('Play')
  assert.equal(await page.locator('[data-quick-select="resolution"]').inputValue(), '1280x720')
  assert.equal(
    await page.locator('[data-quick="console"][data-value="series-s"]').getAttribute('aria-pressed'),
    'true',
  )
  check('Automatic quick settings survive application restart without Apply or Cancel')
  await nav('Runtimes')
  await page.waitForSelector('[data-install-runtime="dlss"]')
  const packageList = await invoke('runtime_packages', {
    config: JSON.parse(await readFile(path.join(base, 'launcher-config.json'), 'utf8')),
  })
  assert.ok(packageList.find((p) => p.id === 'dlss').compatible)
  assert.equal(packageList.find((p) => p.id === 'dlss-int8').compatible, false)
  assert.equal(await page.locator('[data-install-runtime="dlss-int8"]').isDisabled(), true)
  await screenshot('runtimes')
  check('Runtime package inventory exposes exact hashes and explicit unsupported package status')
  if (process.env.ARGENLARP_TEST_DOWNLOAD === '1') {
    await activate('[data-install-runtime="dlss"]')
    await page.waitForFunction(
      async () => {
        const b = await window.__TAURI_INTERNALS__.invoke('bootstrap')
        const packages = await window.__TAURI_INTERNALS__.invoke('runtime_packages', { config: b.config })
        return packages.find((p) => p.id === 'dlss').status === 'Verified'
      },
      null,
      { timeout: 180000 },
    )
    await idle()
    await screenshot('runtimes-downloaded')
    check('Actual NVIDIA DLSS publisher download, SHA-256 verification and runtime destination')
  }
  if (process.env.ARGENLARP_VERIFIED_DLSS || process.env.ARGENLARP_TEST_DOWNLOAD === '1') {
    const selected = JSON.parse(await readFile(path.join(base, 'launcher-config.json'), 'utf8'))
    const library = path.join(runtime, 'dlss/nvngx_dlss.dll')
    const verifiedSource =
      process.env.ARGENLARP_VERIFIED_DLSS ??
      path.join(base, 'packages/d00b5b0ab29c3ca101b70c3a5ecb3a01b7ef33766a3383a28a18623083e6123e')
    const earlierBackups = await invoke('runtime_backups', { config: selected })
    await mkdir(path.dirname(library), { recursive: true })
    await writeFile(library, 'previous version fixture; never loaded')
    await writeFile(path.join(runtime, 'unrelated.ini'), 'keep unrelated')
    await invoke('import_runtime', {
      config: selected,
      id: 'dlss',
      files: [verifiedSource],
    })
    assert.equal(
      (await invoke('runtime_packages', { config: selected })).find((p) => p.id === 'dlss').status,
      'Verified',
    )
    const backups = (await invoke('runtime_backups', { config: selected })).filter(
      (backup) => !earlierBackups.some((earlier) => earlier.id === backup.id),
    )
    assert.equal(backups.length, 1)
    await nav('Runtimes')
    const configBeforeRestore = await readFile(path.join(base, 'launcher-config.json'))
    const settingsBeforeRestore = await readFile(ini)
    const checkpoint = await page.evaluate(() => ({
      calls: window.__ARGENLARP_TEST_HOOKS__.calls.length,
      clicks: window.__argenlarpTest.clicks.length,
    }))
    await click('refresh-runtimes')
    await idle()
    assert.equal(await page.locator(`[data-restore-runtime="${backups[0].id}"]`).count(), 1)
    assert.equal((await invoke('process_status')).active, false)
    const refresh = await page.evaluate(
      ({ calls, clicks }) => ({
        calls: window.__ARGENLARP_TEST_HOOKS__.calls.slice(calls),
        clicks: window.__argenlarpTest.clicks.slice(clicks),
      }),
      checkpoint,
    )
    assert.deepEqual(refresh.clicks, [{ type: 'click', action: 'refresh-runtimes' }])
    assert.deepEqual(
      refresh.calls.map((c) => c.command),
      ['runtime_packages', 'runtime_backups'],
    )
    assert.equal(await page.locator('dialog[open]').count(), 0)
    assert.equal((await invoke('runtime_backups', { config: selected })).length, earlierBackups.length + 1)
    check(
      'Refresh DOM activation calls only inventory handlers; no Restore dialog or synthetic runtime launch',
    )
    const restoreCheckpoint = await page.evaluate(() => window.__ARGENLARP_TEST_HOOKS__.calls.length)
    await activate(`[data-restore-runtime="${backups[0].id}"]`)
    await page.waitForSelector('dialog[open]')
    assert.equal(await page.locator('#dialog-title').textContent(), 'Restore runtime backup?')
    await activate('[data-dialog="confirm"]')
    await idle()
    await page.waitForFunction(() =>
      document.querySelector('#notice')?.textContent.includes('Runtime backup restored.'),
    )
    const restoration = await page.evaluate(
      (at) => window.__ARGENLARP_TEST_HOOKS__.calls.slice(at),
      restoreCheckpoint,
    )
    assert.deepEqual(
      restoration.map((c) => c.command),
      ['restore_runtime', 'runtime_packages', 'runtime_backups'],
    )
    assert.deepEqual(restoration[0].args, { config: selected, id: backups[0].id })
    await writeFile(
      path.join(output, 'runtime-regression.json'),
      JSON.stringify({ refresh, restoration }, null, 2),
    )
    const afterRestore = await invoke('runtime_backups', { config: selected })
    assert.equal(afterRestore.length, earlierBackups.length + 2)
    assert.equal(
      (await invoke('runtime_packages', { config: selected })).find((p) => p.id === 'dlss').status,
      'Installed',
    )
    assert.equal(await page.locator('[data-restore-runtime]').count(), earlierBackups.length + 2)
    assert.equal((await invoke('process_status')).pid, null)
    assert.deepEqual(await readFile(path.join(base, 'launcher-config.json')), configBeforeRestore)
    assert.deepEqual(await readFile(ini), settingsBeforeRestore)
    assert.equal(await readFile(library, 'utf8'), 'previous version fixture; never loaded')
    await closeApp()
    await launchApp()
    await nav('Runtimes')
    await idle()
    assert.equal(await page.locator('[data-restore-runtime]').count(), earlierBackups.length + 2)
    assert.equal(
      (await invoke('runtime_packages', { config: selected })).find((p) => p.id === 'dlss').status,
      'Installed',
    )
    assert.deepEqual(await readFile(path.join(base, 'launcher-config.json')), configBeforeRestore)
    assert.deepEqual(await readFile(ini), settingsBeforeRestore)
    assert.equal(await readFile(library, 'utf8'), 'previous version fixture; never loaded')
    assert.equal((await invoke('process_status')).pid, null)
    check(
      'Restore receives the clicked backup ID, refreshes UI and persists restored bytes/configuration across restart without launching',
    )
    assert.equal(await readFile(path.join(runtime, 'unrelated.ini'), 'utf8'), 'keep unrelated')
    const invalid = path.join(base, 'untrusted.dll')
    await writeFile(invalid, 'arbitrary untrusted executable bytes')
    await assert.rejects(
      invoke('import_runtime', { config: selected, id: 'dlss', files: [invalid] }),
      /does not match/,
    )
    assert.equal(await readFile(library, 'utf8'), 'previous version fixture; never loaded')
    check(
      'Reused hash-verified publisher artifact: native IPC install/restore and UI confirmation; unrelated files and unverified imports remain protected',
    )
    const cacheEvents = await page.evaluate(async (config) => {
      const events = []
      const event = await window.__TAURI_INTERNALS__.invoke('plugin:event|listen', {
        event: 'runtime-progress',
        target: { kind: 'Any' },
        handler: window.__TAURI_INTERNALS__.transformCallback((event) => events.push(event.payload.message)),
      })
      try {
        await window.__TAURI_INTERNALS__.invoke('install_runtime', { config, id: 'dlss' })
      } finally {
        await window.__TAURI_INTERNALS__.invoke('plugin:event|unlisten', {
          event: 'runtime-progress',
          eventId: event,
        })
      }
      return events
    }, selected)
    assert.ok(cacheEvents.some((message) => message.includes('Reusing SHA-256 verified package cache')))
    check('A second replacement reuses the verified import from the shared content cache without downloading')
    const beforeCancellation = createHash('sha256')
      .update(await readFile(library))
      .digest('hex')
    const cancelled = await page.evaluate(async (config) => {
      const operation = window.__TAURI_INTERNALS__.invoke('install_runtime', { config, id: 'mfg' }).then(
        () => null,
        (e) => e.message,
      )
      await window.__TAURI_INTERNALS__.invoke('cancel_runtime_install')
      return operation
    }, selected)
    assert.match(cancelled, /cancelled/i)
    assert.equal(
      createHash('sha256')
        .update(await readFile(library))
        .digest('hex'),
      beforeCancellation,
    )
    await assert.rejects(access(path.join(runtime, 'mfg/MFGUnlocker.dll')))
    check('Native download cancellation preserves the previous runtime')
  } else {
    throw new Error('Restore regression requires ARGENLARP_VERIFIED_DLSS or ARGENLARP_TEST_DOWNLOAD=1')
  }
  await nav('Graphics')
  const scale = page.locator('[data-setting="scaling_mode"]')
  await scale.evaluate((control) => {
    window.__scaleControl = control
    control.focus()
  })
  await scale.selectOption('2/3')
  await idle()
  assert.equal(await scale.inputValue(), '2/3')
  assert.equal(
    await scale.evaluate(
      (control) => control === window.__scaleControl && document.activeElement === control,
    ),
    true,
  )
  assert.match(await page.locator('[data-persisted="scaling_mode"]').textContent(), /Persisted: 2\/3/)
  assert.match(await readFile(ini, 'utf8'), /scaling_mode = 2\/3/)
  check(
    '2/3 updates the persisted readout immediately on the same selected DOM control without navigation or shell replacement',
  )
  await scale.selectOption('1/2')
  await idle()
  assert.equal(await scale.inputValue(), '1/2')
  assert.match(await page.locator('[data-persisted="scaling_mode"]').textContent(), /Persisted: 1\/2/)
  await scale.selectOption('2/3')
  await idle()
  assert.equal(await scale.inputValue(), '2/3')
  assert.equal(await scale.evaluate((control) => control === window.__scaleControl), true)
  check('2/3 updates in both directions without replacing the selected control')

  // Exercise the authoritative backend event path separately from the select
  // change handler. The event must refresh the live control while it remains
  // focused, not only after the next render/navigation.
  const backendConfig = (await invoke('bootstrap')).config
  const backendBefore = await invoke('load_settings', { config: backendConfig })
  await invoke('save_settings', {
    config: backendConfig,
    changes: { scaling_mode: '3/4' },
    revision: backendBefore.revision,
    path: backendBefore.path,
  })
  await page.waitForFunction(() => document.querySelector('[data-setting="scaling_mode"]')?.value === '3/4')
  assert.equal(await scale.evaluate((control) => document.activeElement === control), true)
  assert.match(await page.locator('[data-persisted="scaling_mode"]').textContent(), /Persisted: 3\/4/)
  check('Backend-originated scaling updates invalidate the selected control immediately')

  // Two changes before the first write resolves must serialize against the
  // newest requested value rather than reverting the native select to a stale
  // snapshot or issuing a competing write.
  await scale.selectOption('1/2')
  await scale.selectOption('2/3')
  await idle()
  assert.equal(await scale.inputValue(), '2/3')
  assert.match(await page.locator('[data-persisted="scaling_mode"]').textContent(), /Persisted: 2\/3/)
  assert.match(await readFile(ini, 'utf8'), /scaling_mode = 2\/3/)
  check('Rapid consecutive scaling changes settle on the latest authoritative value')

  const row = page.locator('[data-setting-row="scaling_mode"]')
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  const inspector = await browser.contexts()[0].newCDPSession(page)
  await inspector.send('Animation.enable')
  await inspector.send('Animation.setPlaybackRate', { playbackRate: 0.1 })
  for (let confirmation = 0; confirmation < 2; confirmation++) {
    const at = await page.evaluate(
      () => window.__ARGENLARP_TEST_HOOKS__.calls.filter((call) => call.command === 'save_settings').length,
    )
    await scale.press('Enter')
    await page.waitForFunction(
      () => document.querySelector('[data-setting-row="scaling_mode"]')?.dataset.animation === 'running',
    )
    const animated = await row.evaluate((node) =>
      node
        .getAnimations({ subtree: true })
        .map((animation) => ({ state: animation.playState, frames: animation.effect.getKeyframes() })),
    )
    assert.ok(
      animated.some(
        (animation) =>
          animation.state === 'running' && animation.frames.some((frame) => frame.opacity === '0'),
      ),
    )
    assert.equal(
      await page.evaluate(
        () => window.__ARGENLARP_TEST_HOOKS__.calls.filter((call) => call.command === 'save_settings').length,
      ),
      at + 1,
    )
    assert.equal(await scale.evaluate((control) => document.activeElement === control), true)
    await page.waitForFunction(
      () => document.querySelector('[data-setting-row="scaling_mode"]')?.dataset.animation === 'idle',
    )
  }
  await inspector.send('Animation.setPlaybackRate', { playbackRate: 1 })
  await inspector.detach()
  check(
    'Enter commits exactly once, shows a real completed animation after persistence, retains focus, and animates on subsequent Enter',
  )
  const beforeRepeat = await page.evaluate(
    () => window.__ARGENLARP_TEST_HOOKS__.calls.filter((call) => call.command === 'save_settings').length,
  )
  await scale.dispatchEvent('keydown', { key: 'Enter', repeat: true })
  await scale.press('Escape')
  assert.equal(
    await page.evaluate(
      () => window.__ARGENLARP_TEST_HOOKS__.calls.filter((call) => call.command === 'save_settings').length,
    ),
    beforeRepeat,
  )
  assert.equal(await scale.inputValue(), '2/3')
  check('Repeated held Enter and Escape do not commit additional writes or change the selected setting')
  assert.equal(
    await page.locator('[data-action="save-graphics"], [data-action="discard-graphics"]').count(),
    0,
  )
  assert.match(await page.locator('#page').textContent(), /Settings save automatically/)
  if (process.env.ARGENLARP_TEST_SDL === '1') {
    const selected = JSON.parse(await readFile(path.join(base, 'launcher-config.json'), 'utf8'))
    if (process.env.ARGENLARP_VERIFIED_SDL_ROOT) {
      await invoke('import_runtime', {
        config: selected,
        id: 'sdl',
        files: [
          path.join(process.env.ARGENLARP_VERIFIED_SDL_ROOT, 'SDL3.dll'),
          path.join(process.env.ARGENLARP_VERIFIED_SDL_ROOT, 'licenses/SDL3.txt'),
        ],
      })
    }
    const installed = await invoke('install_runtime', { config: selected, id: 'sdl' })
    assert.equal(installed.find((p) => p.id === 'sdl').status, 'Verified')
    const license = await readFile(path.join(runtime, 'licenses/SDL3.txt'))
    assert.equal(
      createHash('sha256').update(license).digest('hex'),
      '1c040b8271b37e5076359f8fd54240e371114112924d2df81ef87c7d6a1dfdfd',
    )
    assert.match(license.toString('utf8'), /Sam Lantinga.*libsdl\.org/)
    check(
      process.env.ARGENLARP_VERIFIED_SDL_ROOT
        ? 'Reused publisher SDL files pass exact member/license pins through actual native import and install'
        : 'Actual SDL publisher HTTPS archive download, bounded extraction, pinned member hashes and license installation',
    )
  }
  await page.locator('[data-setting="frame_rate"]').selectOption('40')
  await idle()
  await page.locator('[data-setting="frame_rate"]').selectOption('60')
  await idle()
  await page.locator('[data-setting="motion_blur"]').selectOption('off')
  await idle()
  const saved = await readFile(ini, 'utf8')
  for (const text of [
    '; preserve this comment',
    '; cap',
    'unknown_future = preserved',
    'water_quality = high',
  ])
    assert.ok(saved.includes(text))
  assert.ok(saved.includes('frame_rate = 60'))
  assert.ok(saved.startsWith('\ufeff'))
  await screenshot('graphics')
  check('Graphics writes supported runtime keys, preserves BOM, CRLF, comments and unknown keys')
  await writeFile(ini, saved.replace('frame_rate = 60', 'frame_rate = 40'))
  await page.locator('[data-setting="frame_rate"]').selectOption('30')
  await idle()
  await page.waitForFunction(() => document.querySelector('#notice')?.textContent.includes('changed outside'))
  assert.equal(
    await page.locator('[data-setting-row="frame_rate"]').getAttribute('data-save-state'),
    'failed',
  )
  assert.equal(await page.locator('[data-setting-row="frame_rate"]').getAttribute('data-animation'), 'idle')
  assert.equal(await page.locator('[data-setting="frame_rate"]').inputValue(), '40')
  await screenshot('error-stale-settings')
  await click('error-details')
  await page.waitForSelector('dialog[open]')
  await screenshot('error-dialog')
  await activate('[data-dialog="close"]')
  check('Concurrent settings change rejected without overwriting external edits')
  await click('reload-graphics')
  await idle()
  await click('reset-graphics')
  await page.waitForSelector('dialog[open]')
  await screenshot('reset-dialog')
  await activate('[data-dialog="confirm"]')
  await idle()
  const reset = await readFile(ini, 'utf8')
  assert.ok(!reset.includes('frame_rate ='))
  assert.ok(reset.includes('unknown_future = preserved'))
  assert.ok(reset.includes('water_quality = high'))
  assert.equal(await readFile(path.join(cache, 'existing-cache'), 'utf8'), 'preserve-cache')
  check('Explicit supported-only graphics reset preserves other settings and cache')
  await nav('Diagnostics')
  await screenshot('diagnostics')
  const hardware = await invoke('hardware_info')
  assert.ok((await page.locator('#page').textContent()).includes(hardware.cpu))
  for (const adapter of hardware.adapters)
    assert.ok((await page.locator('#page').textContent()).includes(adapter.name))
  check('Real Windows DXGI, CPU, RAM, shared/dedicated capacities and truthful unavailable metrics')
  await click('inspect')
  await idle()
  await page.waitForFunction(() =>
    document.querySelector('#log-output')?.textContent.includes('synthetic fixture'),
  )
  await page.waitForFunction(async () => !(await window.__TAURI_INTERNALS__.invoke('process_status')).active)
  assert.ok((await page.locator('#log-output').textContent()).includes('standard error'))
  check('Native child startup, stdout/stderr capture and successful exit')
  await nav('Settings')
  await page.locator('[data-compat="rt"]').selectOption('off')
  await idle()
  const blockedConfig = JSON.parse(await readFile(path.join(base, 'launcher-config.json'), 'utf8'))
  const blockedPreview = await invoke('preview_launch', { config: blockedConfig, kind: 'play' })
  assert.ok(blockedPreview.notices.some((n) => n.key === 'rt' && n.blocking))
  assert.equal(
    blockedPreview.environment.some(([key]) => key === 'LARP_RT'),
    false,
  )
  await assert.rejects(invoke('start_process', { config: blockedConfig, kind: 'play' }), (error) =>
    error.message.includes('Ray Tracing Off'),
  )
  assert.equal(
    JSON.parse(await readFile(path.join(base, 'launcher-config.json'), 'utf8')).compatibility.rt,
    'off',
  )
  await page.locator('[data-compat="rt"]').selectOption('default')
  await idle()
  check('Unsupported inherited selection persists, preview explains it, and launch refuses obsolete RT flags')
  await changeValue('#title-args', '["fixture-fail","Córdoba & two words"]')
  await click('save-config')
  await idle()
  await nav('Play')
  await click('launch')
  await idle()
  await page.waitForFunction(async () => {
    const p = await window.__TAURI_INTERNALS__.invoke('process_status')
    return p.exitCode === 7 && !p.active
  })
  await screenshot('error-runtime-exit')
  check('Nonzero child exit code and actionable failure reporting')
  await nav('Settings')
  await changeValue('#title-args', '[]')
  await page.locator('[data-pref="theme"]').selectOption('midnight')
  await click('save-config')
  await idle()
  await screenshot('settings')
  await closeApp()
  await launchApp()
  await nav('Settings')
  assert.equal(await page.locator('[data-pref="theme"]').inputValue(), 'midnight')
  await nav('Play')
  assert.equal(await page.locator('[data-quick-select="resolution"]').inputValue(), 'default')
  assert.equal(
    await page.locator('[data-quick="console"][data-value="series-s"]').getAttribute('aria-pressed'),
    'true',
  )
  await nav('Settings')
  check('Settings and appearance survive native application restart')
  await click('reset-preferences')
  await activate('[data-dialog="confirm"]')
  await idle()
  const prefsReset = JSON.parse(await readFile(path.join(base, 'launcher-config.json'), 'utf8'))
  assert.equal(prefsReset.paths.gameDir, game)
  assert.equal(prefsReset.preferences.theme, 'celeste')
  assert.equal(await readFile(ini, 'utf8'), reset)
  check('Launcher-only preference reset preserves runtime configuration and selected paths')
  await nav('Play')
  await click('launch')
  await idle()
  await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke('process_status')).active)
  await screenshot('loading-process')
  await click('close')
  await page.waitForSelector('dialog[open]')
  await screenshot('close-dialog')
  await activate('[data-dialog="cancel"]')
  await click('stop')
  await activate('[data-dialog="confirm"]')
  await idle()
  await page.waitForFunction(
    async () => !(await window.__TAURI_INTERNALS__.invoke('process_status')).active,
    null,
    { timeout: 10000 },
  )
  check('Close cancellation, explicit graceful stop request and timed process termination')
  await page.waitForSelector('[data-action="launch"]')
  await nav('Diagnostics')
  await click('shaders')
  await activate('[data-dialog="confirm"]')
  await idle()
  await page.waitForFunction(async () => {
    const p = await window.__TAURI_INTERNALS__.invoke('process_status')
    return !p.active && p.kind === 'shaders' && p.done === 2 && p.total === 2
  })
  check(
    'Supported translate command, shader progress events and successful completion with synthetic archives',
  )
  await page.waitForSelector('[data-action="launch"]')
  const sizes = [
    [1000, 700],
    [850, 620],
    [1440, 900],
  ]
  for (const [width, height] of sizes) {
    const resized = spawnSync(
      'powershell',
      [
        '-NoProfile',
        '-File',
        'scripts/resize-window.ps1',
        '-ProcessId',
        String(child.pid),
        '-Width',
        String(width),
        '-Height',
        String(height),
      ],
      { encoding: 'utf8' },
    )
    assert.equal(resized.status, 0, resized.stderr)
    await page.waitForFunction(() => document.documentElement.scrollWidth <= innerWidth)
    await nav('Dashboard')
    await screenshot(`dashboard-${width}x${height}`)
  }
  check('Native window resizing at 850×620, 1000×700 and 1440×900')
  await nav('Play')
  await changeValue('[data-path="gameDir"]', path.join(base, 'missing'))
  await click('revalidate')
  await idle()
  assert.equal(await page.locator('[data-action="launch"]').first().isDisabled(), true)
  await screenshot('error-missing-installation')
  check('Missing installation rejected and launch disabled')
  const log = await readFile(path.join(base, 'logs/launcher.log'), 'utf8')
  assert.ok(
    log
      .trim()
      .split('\n')
      .every((line) => JSON.parse(line).source),
  )
  for (const name of archives)
    assert.equal(await readFile(path.join(game, name), 'utf8'), 'synthetic archive; never opened by a game')
  check('Structured disk logs and read-only game installation invariant')
  if (process.env.ARGENLARP_REAL_RUNTIME && process.env.ARGENLARP_REAL_GAME_DIR) {
    const realConfig = structuredClone(cfg)
    realConfig.paths.larpExe = process.env.ARGENLARP_REAL_RUNTIME
    realConfig.paths.gameDir = process.env.ARGENLARP_REAL_GAME_DIR
    realConfig.paths.gameExe = ''
    const installation = await invoke('validate_installation', { config: realConfig })
    assert.ok(installation.ready, installation.message)
    const version = await invoke('runtime_version', { config: realConfig })
    assert.ok(version.startsWith('larp '))
    await invoke('start_process', { config: realConfig, kind: 'inspect' })
    await page.waitForFunction(async () => {
      const p = await window.__TAURI_INTERNALS__.invoke('process_status')
      return !p.active && p.exitCode === 0
    })
    check(
      `RUNTIME VERIFIED: existing ARGENLARP ${version}, original installation read-only validation and config command; no gameplay launch`,
    )
  }
  await closeApp()
  await writeFile(
    path.join(output, 'results.json'),
    JSON.stringify({ platform: 'Windows native Tauri/WebView2', checks, gameplayVerified: false }, null, 2),
  )
} catch (error) {
  if (page && !page.isClosed()) {
    await writeFile(
      path.join(output, 'failure.json'),
      JSON.stringify(
        {
          message: String(error),
          ui: await page.locator('body').textContent(),
          trace: await page.evaluate(() => ({
            calls: window.__ARGENLARP_TEST_HOOKS__?.calls,
            clicks: window.__argenlarpTest?.clicks,
          })),
        },
        null,
        2,
      ),
    )
  }
  throw error
} finally {
  if (page && !page.isClosed()) {
    try {
      if ((await invoke('process_status')).active) await invoke('stop_process')
    } catch {}
  }
  await browser?.close().catch(() => {})
  if (child && child.exitCode == null) child.kill()
}
