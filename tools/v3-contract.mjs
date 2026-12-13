// Verify the extracted production pair with isolated launcher/data/cache paths.
// Uses read-only CLI/config commands. Does not launch gameplay or send OS input.
import assert from 'node:assert/strict'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from '../launcher/tests/webview.mjs'

const [launcher, runtime, home] = process.argv.slice(2)
assert.ok([launcher, runtime, home].every(path.isAbsolute))
await mkdir(home)
const native = await launchWebview(launcher, home)
const invoke = (command, args = {}) => native.page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
try {
  const boot = await invoke('bootstrap')
  const config = boot.config
  config.paths.larpExe = runtime
  config.paths.dataDir = path.join(home, 'data')
  config.paths.cacheDir = path.join(home, 'cache')
  const version = await invoke('runtime_version', { config })
  assert.equal(version.trim(), 'ArgenLARP F10 · VODKA v0.7.0 · ad61e45734ef · argenlarp 3.0.0-rc.1+vodka.0.7.0')
  const preview = await invoke('preview_launch', { config, kind: 'inspect' })
  assert.deepEqual(preview.arguments, ['config'])
  await invoke('save_config', { config })
  await invoke('start_process', { config, kind: 'inspect' })
  let status
  for (let attempt = 0; attempt < 150; attempt++) {
    status = await invoke('process_status')
    if (!status.active && status.exitCode != null) break
    await new Promise(resolve => setTimeout(resolve, 100))
  }
  assert.equal(status.exitCode, 0)
  const manifest = JSON.parse(await readFile(path.join(path.dirname(runtime), 'runtime-manifest.json'), 'utf8'))
  const report = { status: 'TESTED', appVersion: boot.appVersion, runtimeVersion: version,
    runtimeSha256: manifest.runtime_sha256, process: status, gameplay: 'NOT VERIFIED', commands: ['runtime_version', 'preview_launch inspect', 'start_process inspect'] }
  await writeFile(path.join(home, 'v3-contract.json'), JSON.stringify(report, null, 2))
  console.log(JSON.stringify(report))
} finally {
  await native.close()
}
