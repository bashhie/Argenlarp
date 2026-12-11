// Uses an existing local ArgenLARP core to verify --version and config through
// the production launcher. Reads no game archives and never executes gameplay.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { access, cp, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const exe = process.env.ARGENLARP_TEST_EXE
const source = process.env.ARGENLARP_REAL_RUNTIME
const home = process.env.ARGENLARP_TEST_HOME
assert.ok(exe && source && home && [exe, source, home].every(path.isAbsolute))
await assert.rejects(access(home), 'Use a fresh isolated contract-test directory')
const runtime = path.join(home, 'runtime')
const game = path.join(home, 'manifest-only-game')
for (const directory of [runtime, game, path.join(home, 'data'), path.join(home, 'cache')])
  await mkdir(directory, { recursive: true })
assert.equal(path.basename(source), 'argenlarp.exe')
const core = path.join(runtime, 'argenlarp.exe')
await cp(path.dirname(source), runtime, { recursive: true })
await writeFile(path.join(game, 'MicrosoftGame.config'), '<Game><TitleId>A1B2C3D4</TitleId></Game>')
process.env.ARGENLARP_RUNTIME_EXE = core
process.env.LARP_GAME_DIR = game
process.env.LARP_DATA_DIR = path.join(home, 'data')
process.env.LARP_CACHE_DIR = path.join(home, 'cache')
const native = await launchWebview(exe, home)
const { page } = native
const invoke = (command, args = {}) =>
  page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
try {
  const boot = await invoke('bootstrap')
  const version = await invoke('runtime_version', { config: boot.config })
  assert.match(version, /^ArgenLARP F10 · VODKA v0\.5\.4 /)
  await page.locator('nav [data-page="Diagnostics"]').click()
  await page.waitForFunction(() => document.querySelector('#app').getAttribute('aria-busy') === 'false')
  await page.locator('[data-action="inspect"]').click()
  const deadline = Date.now() + 15000
  while (Date.now() < deadline) {
    const state = await invoke('process_status')
    const journal = await invoke('launch_history')
    if (state.kind === 'inspect' && !state.active && state.exitCode != null && journal[0]?.ended != null)
      break
    await new Promise((resolve) => setTimeout(resolve, 50))
  }
  const status = await invoke('process_status')
  assert.equal(status.exitCode, 0)
  const history = await invoke('launch_history')
  assert.equal(history[0].exitCode, 0)
  const preview = await invoke('preview_launch', { config: boot.config, kind: 'inspect' })
  assert.deepEqual(preview.arguments, ['config'])
  assert.equal(preview.workingDirectory, runtime)
  const logs = await readFile(path.join(home, 'logs/launcher.log'), 'utf8')
  assert.ok(logs.includes('stdout'))
  const evidence = {
    status: 'VERIFIED',
    launcher: exe,
    sourceRuntime: source,
    copiedRuntime: core,
    version,
    runtimeSha256: createHash('sha256')
      .update(await readFile(core))
      .digest('hex'),
    processStatus: status,
    preview,
    history,
    gameplayVerified: false,
    gameArchivesRead: false,
  }
  await writeFile(path.join(home, 'real-contract.json'), JSON.stringify(evidence, null, 2))
  console.log(
    `PASS Production launcher starts actual ${version}; config exits 0 with isolated data/cache and saved history. No gameplay.`,
  )
} finally {
  await native.close()
}
