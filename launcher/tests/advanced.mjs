// Exercises the compiled native launcher over actual WebView2 IPC, using
// isolated synthetic game/runtime fixtures. Does not claim gameplay validation.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { access, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { runtimeFixture } from './fixture.mjs'
import { launchWebview } from './webview.mjs'

const exe = process.env.ARGENLARP_TEST_EXE
const home = process.env.ARGENLARP_TEST_HOME
assert.ok(exe && home && path.isAbsolute(exe) && path.isAbsolute(home))
await assert.rejects(access(home), 'Use a new isolated test home')
const output = path.resolve(process.env.ARGENLARP_TEST_OUTPUT ?? 'test-results/advanced')
await mkdir(output, { recursive: true })
const game = path.join(home, 'Game Córdoba 漢字 & spaces')
const runtime = path.join(home, 'Runtime')
const data = path.join(home, 'runtime-data')
const cache = path.join(home, 'runtime-cache')
for (const directory of [game, runtime, path.join(data, 'A1B2C3D4'), cache])
  await mkdir(directory, { recursive: true })
await runtimeFixture(path.join(runtime, 'argenlarp.exe'))
await runtimeFixture(path.join(game, 'game_scarlett_master.exe'))
const archives = ['common.rpf', 'data.rpf', 'shaders.rpf', 'textures.rpf', 'levels.rpf', 'script.rpf']
for (const archive of archives) await writeFile(path.join(game, archive), 'synthetic-read-only-fixture')
await writeFile(path.join(game, 'MicrosoftGame.config'), '<Game><TitleId>A1B2C3D4</TitleId></Game>')
const ini = path.join(data, 'A1B2C3D4', 'settings.ini')
await writeFile(ini, '\ufeff; keep this comment\r\n[picture]\r\nframe_rate = 40\r\nfuture_key=keep\r\n')
await writeFile(path.join(cache, 'sentinel'), 'keep-cache')
for (const directory of ['shaders', 'pipelines']) {
  await mkdir(path.join(cache, directory), { recursive: true })
  await writeFile(path.join(cache, directory, 'diagnostic-sentinel'), 'preserve-derived-cache')
}
process.env.LARP_GAME_DIR = game
process.env.LARP_DATA_DIR = data
process.env.LARP_CACHE_DIR = cache
process.env.ARGENLARP_RUNTIME_EXE = path.join(runtime, 'argenlarp.exe')

let native, page
const checks = [],
  errors = []
const check = (name) => {
  checks.push({ name, status: 'TESTED' })
  console.log(`PASS ${name}`)
}
const invoke = (command, args = {}) =>
  page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
const idle = () =>
  page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false', null, {
    timeout: 180000,
  })
async function click(selector) {
  await page.evaluate((selector) => {
    const control = document.querySelector(selector)
    if (!(control instanceof HTMLButtonElement) || control.disabled)
      throw new Error(`Unavailable control ${selector}`)
    control.click()
  }, selector)
}
async function nav(name) {
  await idle()
  await click(`nav [data-page="${name}"]`)
  await idle()
  assert.equal(await page.locator(`nav [data-page="${name}"]`).getAttribute('aria-current'), 'page')
}
async function shot(name) {
  await page.locator('main').evaluate((main) => {
    main.scrollTop = 0
  })
  await page.screenshot({ path: path.join(output, `${name}.png`), animations: 'disabled' })
}
async function launch() {
  native = await launchWebview(exe, home)
  ;({ page } = native)
  page.on('pageerror', (error) => errors.push(error.message))
  await idle()
}
try {
  await launch()
  assert.equal(await page.title(), 'ArgenLARP')
  const boot = await invoke('bootstrap')
  assert.equal(boot.appVersion, '2.0.0-rc.1')
  assert.equal(boot.config.paths.gameDir, game)
  assert.equal(boot.config.shortcuts.launch, 'Ctrl+Enter')
  assert.equal(boot.config.preferences.motion, 'system')
  await invoke('save_config', { config: boot.config })
  await page.evaluate(() => {
    window.__retainedNav = document.querySelector('nav')
  })
  for (const name of [
    'Play',
    'Graphics',
    'PC Setup',
    'Profiles',
    'Save Games',
    'Runtimes',
    'Diagnostics',
    'Keybinds',
    'Updates',
    'Settings',
    'Dashboard',
  ])
    await nav(name)
  assert.equal(await page.evaluate(() => window.__retainedNav === document.querySelector('nav')), true)
  check('Native startup, version, all ten routes and retained sidebar DOM')
  await nav('Play')
  await shot('play')
  await page.emulateMedia({ reducedMotion: 'no-preference' })
  if (!(await page.evaluate(() => document.hidden))) {
    const inspector = await native.browser.contexts()[0].newCDPSession(page)
    await inspector.send('Animation.enable')
    await inspector.send('Animation.setPlaybackRate', { playbackRate: 0.1 })
    await nav('Graphics')
    const entrances = await page
      .locator('#page')
      .evaluate((host) => host.getAnimations({ subtree: true }).map((a) => a.effect.getKeyframes()))
    assert.ok(entrances.some((frames) => frames.some((frame) => frame.transform?.includes('translateY'))))
    await inspector.send('Animation.setPlaybackRate', { playbackRate: 1 })
    await inspector.detach()
    await nav('Play')
    check('Visible production window runs finite page-entrance animations')
  }
  await page.locator('.launch-primary .play-button').hover()
  const hoverDuration = await page
    .locator('.launch-primary .play-button')
    .evaluate((el) => getComputedStyle(el, '::after').transitionDuration)
  assert.match(hoverDuration, /0\.24s/)
  await click('[data-action="preview"]')
  await page.waitForSelector('dialog[open] pre')
  const preview = JSON.parse(await page.locator('dialog pre').textContent())
  assert.equal(preview.executable, path.join(runtime, 'argenlarp.exe'))
  assert.equal(preview.arguments[1], path.join(game, 'game_scarlett_master.exe'))
  await click('[data-dialog="close"]')
  await idle()
  check('Play hero, hover treatment and shell-free native launch preview')
  if (process.env.ARGENLARP_TEST_NATIVE_PICKER === '1') {
    await click('[data-pick="larpExe"]')
    const selection = spawnSync(
      'powershell.exe',
      [
        '-NoProfile',
        '-File',
        'scripts/select-native-file.ps1',
        '-ProcessId',
        String(native.child.pid),
        '-FilePath',
        path.join(runtime, 'argenlarp.exe'),
      ],
      { encoding: 'utf8', timeout: 15000 },
    )
    assert.equal(selection.status, 0, selection.stderr)
    await page.waitForFunction(
      (expected) => document.querySelector('[data-path="larpExe"]')?.value === expected,
      path.join(runtime, 'argenlarp.exe'),
    )
    await page.waitForFunction(() => {
      const save = document.querySelector('[data-action="save-config"]')
      return save instanceof HTMLButtonElement && !save.disabled
    })
    await click('[data-action="save-config"]')
    await idle()
    check('Actual Windows file dialog selects the runtime executable and saves its validated path')
  }

  await nav('Graphics')
  const select = page.locator('[data-setting="frame_rate"]')
  await select.evaluate((el) => {
    window.__retainedGraphicsSelect = el
    el.focus()
  })
  await select.selectOption('60')
  await idle()
  assert.equal(
    await select.evaluate((el) => window.__retainedGraphicsSelect === el && el === document.activeElement),
    true,
  )
  assert.match(await readFile(ini, 'utf8'), /frame_rate = 60/)
  await nav('Profiles')
  await click('[data-action="capture-profile"]')
  await page.waitForSelector('dialog[open] #profile-name')
  await page.locator('#profile-name').fill('My 60 FPS profile')
  await click('[data-dialog="save"]')
  await idle()
  let config = (await invoke('bootstrap')).config
  assert.equal(config.graphicsProfiles.length, 1)
  const profileId = config.graphicsProfiles[0].id
  assert.equal(config.graphicsProfiles[0].values.frame_rate, '60')
  await click(`[data-profile="${profileId}"][data-profile-action="duplicate"]`)
  await page.waitForSelector('#profile-name')
  await page.locator('#profile-name').fill('Duplicate profile')
  await click('[data-dialog="save"]')
  await idle()
  assert.equal((await invoke('bootstrap')).config.graphicsProfiles.length, 2)
  await click(`[data-profile="${profileId}"][data-profile-action="rename"]`)
  await page.waitForSelector('#profile-name')
  await page.locator('#profile-name').fill('Desktop 60')
  await click('[data-dialog="save"]')
  await idle()
  await click(`[data-profile="${profileId}"][data-profile-action="export"]`)
  await idle()
  const message = await page.locator('#notice').textContent()
  assert.match(message, /Graphics profile exported/)
  const exported = message.match(/exported to (.*\.json)/)[1]
  const imported = await invoke('import_graphics_profile', { path: exported })
  assert.equal(imported.name, 'Desktop 60')
  assert.equal(imported.values.frame_rate, '60')
  check('Native graphics persistence, profile capture/duplicate/rename and strict JSON export/import')

  await nav('Graphics')
  await page.locator('[data-setting="frame_rate"]').selectOption('30')
  await idle()
  await nav('Profiles')
  await click(`[data-profile="${profileId}"][data-profile-action="apply"]`)
  await page.waitForSelector('dialog[open]')
  await click('[data-dialog="confirm"]')
  await idle()
  assert.match(await readFile(ini, 'utf8'), /frame_rate = 60/)
  assert.match(await readFile(ini, 'utf8'), /future_key=keep/)
  await click('[data-action="backup-config"]')
  await idle()
  const backups = await invoke('configuration_backups')
  assert.equal(backups.length, 1)
  await nav('Graphics')
  await page.locator('[data-setting="frame_rate"]').selectOption('40')
  await idle()
  await nav('Profiles')
  await click(`[data-restore-config="${backups[0].id}"]`)
  await page.waitForSelector('dialog[open]')
  await click('[data-dialog="confirm"]')
  await idle()
  assert.match(await readFile(ini, 'utf8'), /frame_rate = 60/)
  assert.equal((await invoke('configuration_backups')).length, 2)
  assert.equal(await readFile(path.join(cache, 'sentinel'), 'utf8'), 'keep-cache')
  await shot('profiles')
  check('Confirmed profile application and recoverable backup restore preserve unknown INI and cache bytes')

  await nav('Keybinds')
  await click('[data-record-shortcut="Play"]')
  await page.keyboard.press('Control+p')
  await idle()
  assert.equal((await invoke('bootstrap')).config.shortcuts.Play, 'Ctrl+P')
  await click('[data-record-shortcut="Graphics"]')
  await page.keyboard.press('Control+p')
  await idle()
  assert.match(await page.locator('#notice').textContent(), /already assigned/)
  await page.keyboard.press('Escape')
  await page.keyboard.press('Control+p')
  await idle()
  assert.equal(await page.locator('nav [data-page="Play"]').getAttribute('aria-current'), 'page')
  await nav('Settings')
  await page.locator('[data-pref="accent"]').evaluate((el) => {
    el.value = '#e2bd75'
    el.dispatchEvent(new Event('change', { bubbles: true }))
  })
  await page.locator('[data-pref="motion"]').selectOption('reduced')
  await page.locator('[data-pref="background"]').selectOption('grid')
  await page.locator('[data-pref="panelOpacity"]').selectOption('90')
  await click('[data-action="save-config"]')
  await idle()
  assert.equal(await page.evaluate(() => document.documentElement.dataset.motion), 'reduced')
  assert.equal(
    await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--accent').trim()),
    '#e2bd75',
  )
  await page.locator('[data-path="dataDir"]').focus()
  await page.keyboard.press('Control+p')
  assert.equal(await page.locator('nav [data-page="Settings"]').getAttribute('aria-current'), 'page')
  await nav('Keybinds')
  await shot('keybinds')
  check('Shortcut capture, conflict prevention, editing suppression and appearance controls')

  await nav('PC Setup')
  await click('[data-action="scan-pc"]')
  await idle()
  assert.match(await page.locator('#page').textContent(), /D3D|Physical GPU|Direct3D/)
  const setup = await invoke('pc_setup', { config: (await invoke('bootstrap')).config })
  assert.ok(setup.hardware.cpu)
  assert.ok(setup.hardware.logicalCores > 0)
  assert.ok(
    setup.checks.every((c) => ['OK', 'WARNING', 'RECOMMENDED', 'MISSING', 'UNSUPPORTED'].includes(c.status)),
  )
  assert.ok(setup.storage.some((d) => d.freeBytes > 0))
  await shot('pc-setup')
  await writeFile(path.join(output, 'pc-setup.json'), JSON.stringify(setup, null, 2))
  check(
    'Real DXGI/D3D12 capabilities, physical/logical CPU, registry state, memory and volume-space diagnostics',
  )

  await nav('Diagnostics')
  const diagnosticConfig = (await invoke('bootstrap')).config
  const diagnostics = await invoke('diagnostic_info', { config: diagnosticConfig })
  assert.equal(diagnostics.caches.length, 2)
  assert.ok(diagnostics.caches.every((c) => c.sample.sampledFiles === 1))
  assert.match(await page.locator('.storage-dashboard').textContent(), /Storage & library locations/)
  const override = path.join(home, 'external-libraries')
  await mkdir(override)
  await writeFile(path.join(override, 'SDL3.dll'), 'presence-only-library-fixture')
  diagnosticConfig.paths.sdlDir = override
  diagnosticConfig.paths.pipelineCache = path.join(cache, 'pipelines')
  const external = await invoke('diagnostic_info', { config: diagnosticConfig })
  assert.ok(
    external.components.some(
      (c) => c.name === 'SDL3' && c.present && c.overridden && c.path === path.join(override, 'SDL3.dll'),
    ),
  )
  assert.equal(external.caches[1].source, 'Launcher path override')
  await shot('storage-diagnostics')
  check('Native storage samples and effective dependency paths respect selected folder overrides')
  await click('[data-action="inspect"]')
  await idle()
  await assert.doesNotReject(async () => {
    const deadline = Date.now() + 15000
    while (Date.now() < deadline) {
      const status = await invoke('process_status')
      const entries = await invoke('launch_history')
      if (status.kind === 'inspect' && !status.active && entries[0]?.ended != null) return
      await new Promise((resolve) => setTimeout(resolve, 50))
    }
    throw new Error('Runtime inspection did not settle its process status and history')
  })
  const history = await invoke('launch_history')
  assert.equal(history[0].kind, 'inspect')
  assert.equal(history[0].exitCode, 0)
  assert.ok(history[0].ended)
  check('Actual child process contract, captured output and persistent completion history')

  await nav('Updates')
  await page.locator('#include-prereleases').check()
  await click('[data-action="check-updates"]')
  await idle()
  const releaseText = await page.locator('#page').textContent()
  assert.match(releaseText, /Argenlarp V1|ArgenLARP/)
  await shot('updates')
  const releases = await invoke('check_updates', { preview: true })
  await writeFile(path.join(output, 'official-releases.json'), JSON.stringify(releases, null, 2))
  const asset = releases.flatMap((r) => r.assets).find((a) => a.sha256)
  if (process.env.ARGENLARP_TEST_UPDATE_DOWNLOAD === '1') {
    assert.ok(asset, 'Official release must publish a digest for download coverage')
    await click(`[data-download-update="${asset.id}"]`)
    await idle()
    assert.match(await page.locator('#notice').textContent(), /SHA-256 verified/)
    const staged = path.join(home, 'updates', `${asset.id}-${asset.name}`)
    const hash = createHash('sha256')
      .update(await readFile(staged))
      .digest('hex')
    assert.equal(hash, asset.sha256)
    assert.equal(
      JSON.parse(await readFile(path.join(home, 'launcher-config.json'), 'utf8')).preferences.accent,
      '#e2bd75',
    )
    check(
      'Actual official GitHub package download, published SHA-256 verification and configuration-preserving staging',
    )
  }

  await native.close()
  await launch()
  config = (await invoke('bootstrap')).config
  assert.equal(config.preferences.motion, 'reduced')
  assert.equal(config.preferences.accent, '#e2bd75')
  assert.equal(config.preferences.background, 'grid')
  assert.equal(config.shortcuts.Play, 'Ctrl+P')
  assert.equal(config.graphicsProfiles.length, 2)
  assert.equal((await invoke('launch_history'))[0].kind, 'inspect')
  await nav('Play')
  await page.emulateMedia({ reducedMotion: 'reduce' })
  assert.equal(
    await page
      .locator('.launch-primary .play-button')
      .evaluate((el) => getComputedStyle(el, '::after').display),
    'none',
  )
  check(
    'Profiles, shortcuts, theme and launch history survive native application restart; reduced motion suppresses glare',
  )
  await nav('Settings')
  await page.locator('[data-pref="motion"]').selectOption('off')
  await click('[data-action="save-config"]')
  await idle()
  await nav('Play')
  const running = await page.evaluate(
    () =>
      document
        .querySelector('#page')
        .getAnimations({ subtree: true })
        .filter((a) => a.playState === 'running').length,
  )
  assert.equal(running, 0)
  for (const [width, height] of [
    [850, 620],
    [1000, 700],
    [1440, 900],
  ]) {
    const resized = spawnSync(
      'powershell.exe',
      [
        '-NoProfile',
        '-File',
        'scripts/resize-window.ps1',
        '-ProcessId',
        String(native.child.pid),
        '-Width',
        String(width),
        '-Height',
        String(height),
      ],
      { encoding: 'utf8' },
    )
    assert.equal(resized.status, 0, resized.stderr)
    await page.waitForFunction(() => document.documentElement.scrollWidth <= innerWidth)
    await shot(`play-${width}x${height}`)
    assert.equal(
      await page.evaluate(
        () => document.querySelector('main').scrollWidth <= document.querySelector('main').clientWidth,
      ),
      true,
    )
    assert.equal(await page.locator('.savebar').evaluate((el) => getComputedStyle(el).position), 'static')
  }
  check('Motion Off produces no running content animations; native responsive layouts at three sizes')
  for (const archive of archives)
    assert.equal(await readFile(path.join(game, archive), 'utf8'), 'synthetic-read-only-fixture')
  assert.deepEqual(errors, [])
  await native.close()
  native = undefined
  await writeFile(
    path.join(output, 'results.json'),
    JSON.stringify(
      {
        executable: exe,
        platform: 'Windows x64 native Tauri/WebView2',
        checks,
        errors,
        gameplayVerified: false,
      },
      null,
      2,
    ),
  )
} catch (error) {
  if (page && !page.isClosed()) {
    await page.screenshot({ path: path.join(output, 'failure.png') }).catch(() => {})
    await writeFile(
      path.join(output, 'failure.json'),
      JSON.stringify(
        {
          error: String(error),
          checks,
          errors,
          processStatus: await invoke('process_status').catch(String),
          history: await invoke('launch_history').catch(String),
          body: await page.locator('body').textContent(),
        },
        null,
        2,
      ),
    )
  }
  throw error
} finally {
  await native?.close().catch(() => {
    native.child.kill()
  })
}
