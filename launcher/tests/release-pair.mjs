// Executes the packaged production launcher and its real config subprocess.
// Uses isolated preferences/data only; this does not certify gameplay.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const [folder, evidence] = process.argv.slice(2).map((p) => path.resolve(p))
assert.ok(folder && evidence)
const launcher = path.join(folder, 'argenlarp-launcher.exe')
const runtime = path.join(folder, 'runtime/argenlarp.exe')
const cleanPath = (p) => path.resolve(p.replace(/^\\\\\?\\/, '')).toLowerCase()
const sha = async (file) =>
  createHash('sha256')
    .update(await readFile(file))
    .digest('hex')
const manifest = JSON.parse(await readFile(path.join(folder, 'runtime/runtime-manifest.json'), 'utf8'))
assert.equal(await sha(runtime), manifest.runtime_sha256)
assert.equal(manifest.runtime_executable, 'argenlarp.exe')
assert.equal(manifest.target_architecture, 'x86_64-pc-windows-msvc')
await mkdir(evidence)
const emptyGame = path.join(evidence, 'empty game directory')
await mkdir(emptyGame)
for (const key of Object.keys(process.env)) {
  if (key.startsWith('LARP_') || key.startsWith('ARGENLARP_')) delete process.env[key]
}
const home = path.join(evidence, 'isolated launcher preferences')
const report = {
  scope:
    'Production launcher discovery, dependency verification, real runtime config child and relaunch; no gameplay',
  launcherSha256: await sha(launcher),
  runtimeSha256: await sha(runtime),
  generations: [],
}
for (let generation = 0; generation < 2; generation++) {
  const native = await launchWebview(launcher, home)
  try {
    const invoke = (command, args = {}) =>
      native.page.evaluate(
        async ({ command, args }) => {
          try {
            return await window.__TAURI_INTERNALS__.invoke(command, args)
          } catch (error) {
            throw new Error(`${command}: ${error?.message ?? JSON.stringify(error)}`)
          }
        },
        { command, args },
      )
    const bootstrap = await invoke('bootstrap')
    assert.equal(bootstrap.appVersion, '2.0.0-rc.1')
    const config = bootstrap.config
    assert.equal(
      cleanPath(config.paths.larpExe),
      cleanPath(runtime),
      'Portable discovery must find the adjacent runtime',
    )
    config.paths.dataDir = path.join(evidence, 'isolated runtime data')
    config.paths.cacheDir = path.join(evidence, 'isolated runtime cache')
    config.paths.gameDir = emptyGame
    config.paths.gameExe = ''
    const selected = await invoke('select_vodka_runtime', { path: folder })
    assert.equal(cleanPath(selected), cleanPath(runtime))
    const version = await invoke('runtime_version', { config })
    assert.equal(version.trim(), manifest.cli_version)
    await invoke('save_config', { config })
    const preview = await invoke('preview_launch', { config, kind: 'inspect' })
    assert.equal(cleanPath(preview.executable), cleanPath(runtime))
    assert.equal(
      cleanPath(preview.working_directory ?? preview.workingDirectory),
      cleanPath(path.dirname(runtime)),
    )
    assert.deepEqual(preview.arguments, ['config'])
    await invoke('start_process', { config, kind: 'inspect' })
    let status
    const deadline = Date.now() + 30000
    do {
      status = await invoke('process_status')
      if (!status.active && status.exitCode !== null) break
      await new Promise((resolve) => setTimeout(resolve, 100))
    } while (Date.now() < deadline)
    assert.equal(status.active, false)
    assert.equal(status.exitCode, 0)
    assert.equal(status.failed, false)
    assert.equal(cleanPath(status.imagePath), cleanPath(runtime))
    assert.equal(status.parentPid, native.child.pid)
    report.generations.push({ generation, launcherPid: native.child.pid, version, preview, status })
    await native.page.screenshot({ path: path.join(evidence, `launcher-${generation}.png`) })
  } finally {
    await native.close()
  }
}
report.status = 'TESTED'
report.completedUtc = new Date().toISOString()
await writeFile(path.join(evidence, 'release-pair.json'), JSON.stringify(report, null, 2))
console.log(JSON.stringify(report, null, 2))
