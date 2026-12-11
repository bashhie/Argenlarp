// Focused actual-WebView2 regression for live graphics state and Enter feedback.
// Uses a synthetic game manifest and isolated launcher/data directories only.
import assert from 'node:assert/strict'
import { access, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const exe = process.env.ARGENLARP_TEST_EXE
const home = process.env.ARGENLARP_TEST_HOME
assert.ok(exe && home, 'Set ARGENLARP_TEST_EXE and ARGENLARP_TEST_HOME to absolute paths.')
assert.ok(path.isAbsolute(exe) && path.isAbsolute(home))
await assert.rejects(access(home), 'Use a new isolated WebView test home.')
await mkdir(home, { recursive: true })

const game = path.join(home, 'synthetic-game')
const data = path.join(home, 'runtime-data')
const cache = path.join(home, 'runtime-cache')
const evidence = path.join(home, 'evidence')
await Promise.all([game, data, cache, evidence].map((directory) => mkdir(directory, { recursive: true })))
await writeFile(path.join(game, 'MicrosoftGame.config'), '<Game><TitleId>A1B2C3D4</TitleId></Game>')
process.env.LARP_GAME_DIR = game
process.env.LARP_DATA_DIR = data
process.env.LARP_CACHE_DIR = cache

const checks = []
const check = (description) => {
  checks.push({ description, status: 'VERIFIED' })
  console.log(`PASS ${description}`)
}
const native = await launchWebview(exe, home)
const { page, browser } = native
const consoleErrors = []
page.on('pageerror', (error) => consoleErrors.push(error.message))
const invoke = (command, args = {}) =>
  page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })

try {
  await page.evaluate(() => {
    window.__ARGENLARP_TEST_HOOKS__ = { calls: [], events: [] }
  })
  const config = (await invoke('bootstrap')).config
  assert.equal(config.paths.gameDir, game)
  assert.equal(config.paths.dataDir, data)
  assert.equal(config.paths.cacheDir, cache)

  await page.locator('nav [data-page="Graphics"]').click()
  const scale = page.locator('[data-setting="scaling_mode"]')
  await page.waitForFunction(() => {
    const control = document.querySelector('[data-setting="scaling_mode"]')
    return control instanceof HTMLSelectElement && !control.disabled
  })
  await scale.evaluate((control) => {
    window.__scaleControl = control
    control.focus()
  })

  await scale.selectOption('2/3')
  await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
  assert.equal(await scale.inputValue(), '2/3')
  assert.match(await page.locator('[data-persisted="scaling_mode"]').textContent(), /Persisted: 2\/3/)
  assert.equal(await scale.evaluate((control) => control === window.__scaleControl), true)
  assert.equal(await scale.evaluate((control) => document.activeElement === control), true)
  const settingsPath = path.join(data, 'A1B2C3D4', 'settings.ini')
  assert.match(await readFile(settingsPath, 'utf8'), /scaling_mode = 2\/3/)
  await page.screenshot({ path: path.join(evidence, 'scaling-two-thirds.png') })
  check('2/3 saves and updates its displayed value immediately while the same control remains focused')

  await scale.selectOption('1/2')
  await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
  assert.equal(await scale.inputValue(), '1/2')
  assert.match(await page.locator('[data-persisted="scaling_mode"]').textContent(), /Persisted: 1\/2/)
  await scale.selectOption('2/3')
  await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
  assert.equal(await scale.inputValue(), '2/3')
  assert.equal(await scale.evaluate((control) => control === window.__scaleControl), true)
  check('Repeated changes in both directions remain synchronized without navigation')

  const snapshot = await invoke('load_settings', { config })
  await invoke('save_settings', {
    config,
    changes: { scaling_mode: '3/4' },
    revision: snapshot.revision,
    path: snapshot.path,
  })
  await page.waitForFunction(() => document.querySelector('[data-setting="scaling_mode"]')?.value === '3/4')
  assert.match(await page.locator('[data-persisted="scaling_mode"]').textContent(), /Persisted: 3\/4/)
  assert.equal(await scale.evaluate((control) => document.activeElement === control), true)
  check('Backend-originated settings-changed event refreshes the selected UI control')

  await scale.selectOption('1/2')
  await scale.selectOption('2/3')
  await page.waitForFunction(
    () =>
      document.querySelector('#app')?.getAttribute('aria-busy') === 'false' &&
      document.querySelector('[data-setting="scaling_mode"]')?.value === '2/3',
  )
  assert.match(await page.locator('[data-persisted="scaling_mode"]').textContent(), /Persisted: 2\/3/)
  assert.match(await readFile(settingsPath, 'utf8'), /scaling_mode = 2\/3/)
  check('Rapid consecutive changes commit the latest value instead of leaving stale state')

  await page.emulateMedia({ reducedMotion: 'no-preference' })
  const inspector = await browser.contexts()[0].newCDPSession(page)
  await inspector.send('Animation.enable')
  await inspector.send('Animation.setPlaybackRate', { playbackRate: 0.1 })
  const row = page.locator('[data-setting-row="scaling_mode"]')
  for (let repeat = 0; repeat < 2; repeat++) {
    const priorWrites = await page.evaluate(
      () => window.__ARGENLARP_TEST_HOOKS__.calls.filter((call) => call.command === 'save_settings').length,
    )
    await scale.press('Enter')
    await page.waitForFunction(
      () => document.querySelector('[data-setting-row="scaling_mode"]')?.dataset.animation === 'running',
    )
    const animations = await row.evaluate((element) =>
      element
        .getAnimations({ subtree: true })
        .map((animation) => ({ state: animation.playState, frames: animation.effect.getKeyframes() })),
    )
    assert.ok(
      animations.some(
        (animation) =>
          animation.state === 'running' && animation.frames.some((frame) => frame.opacity === '0'),
      ),
      'The selected setting must expose a running visible Web Animations API animation.',
    )
    assert.equal(
      await page.evaluate(
        () => window.__ARGENLARP_TEST_HOOKS__.calls.filter((call) => call.command === 'save_settings').length,
      ),
      priorWrites + 1,
      'Enter confirms exactly once.',
    )
    assert.equal(await scale.evaluate((control) => document.activeElement === control), true)
    if (repeat === 0) await page.screenshot({ path: path.join(evidence, 'enter-confirmation-animation.png') })
    await page.waitForFunction(
      () => document.querySelector('[data-setting-row="scaling_mode"]')?.dataset.animation === 'idle',
    )
  }
  await inspector.send('Animation.setPlaybackRate', { playbackRate: 1 })
  await inspector.detach()
  check('Enter triggers an observable animation twice; both complete and focus is retained')

  const beforeFailure = await invoke('load_settings', { config })
  await writeFile(
    settingsPath,
    (await readFile(settingsPath, 'utf8')).replace('scaling_mode = 2/3', 'scaling_mode = 1/2'),
  )
  await scale.press('Enter')
  await page.waitForFunction(
    () => document.querySelector('[data-setting-row="scaling_mode"]')?.dataset.saveState === 'failed',
  )
  assert.equal(await scale.inputValue(), '1/2')
  assert.equal(await page.locator('[data-setting-row="scaling_mode"]').getAttribute('data-animation'), 'idle')
  assert.notEqual((await invoke('load_settings', { config })).revision, beforeFailure.revision)
  assert.ok(consoleErrors.length === 0, consoleErrors.join('\n'))
  check('A stale failed write restores authoritative state and never shows success animation')

  await writeFile(
    path.join(evidence, 'interaction-results.json'),
    JSON.stringify(
      {
        status: 'ACTUAL UI VERIFIED',
        application: exe,
        launcherHome: home,
        syntheticGameManifest: path.join(game, 'MicrosoftGame.config'),
        settingsPath,
        checks,
        consoleErrors,
        launchedRuntime: false,
      },
      null,
      2,
    ),
  )
} finally {
  await native.close()
}
