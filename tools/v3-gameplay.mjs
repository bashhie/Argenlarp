// Real production launcher only; disposable, independently verified data/cache.
// Process creation and native screenshots never certify rendering automatically.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { createRequire } from 'node:module'
import { mkdir, readFile, stat, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from '../launcher/tests/webview.mjs'

const require = createRequire(new URL('../launcher/package.json', import.meta.url))
const { chromium } = require('playwright')
const [action, inputFile, session] = process.argv.slice(2)
assert.ok([inputFile, session].every(path.isAbsolute))
const input = JSON.parse(await readFile(inputFile, 'utf8'))
const sha = async file => createHash('sha256').update(await readFile(file)).digest('hex')
const save = (name, value) => writeFile(path.join(session, name), JSON.stringify(value, null, 2), { flag: 'wx' })
const normalized = file => path.resolve(file.replace(/^\\\\\?\\/, '')).toLowerCase()
const manifestFile = path.join(input.runtime, 'runtime-manifest.json')
const runtime = path.join(input.runtime, 'argenlarp.exe')
const manifest = JSON.parse(await readFile(manifestFile, 'utf8'))
const build = JSON.parse((await readFile(input.launcherRecord, 'utf8')).replace(/^\uFEFF/, ''))
assert.equal(path.basename(input.launcher), 'argenlarp-launcher.exe')
assert.equal(await sha(runtime), manifest.runtime_sha256)
assert.equal(await sha(input.launcher), build.launcher_sha256)
assert.equal(await sha(manifestFile), build.runtime_manifest_sha256)
for (const file of manifest.dependency_manifest) {
  assert.equal(await sha(path.join(input.runtime, file.path)), file.sha256)
}

if (action === 'open') {
  await mkdir(session)
  const cache = JSON.parse(await readFile(input.cacheRecord, 'utf8'))
  const data = JSON.parse(await readFile(input.dataRecord, 'utf8'))
  for (const [record, destination] of [[cache, input.cache], [data, input.data]]) {
    assert.equal(record.status, 'TESTED')
    assert.equal(normalized(record.arm), normalized(destination))
    assert.notEqual(normalized(record.source), normalized(destination))
    // clone-data-arm.py already independently hashes every source and copied
    // byte. Check freshness and current lengths before launch without another
    // full shader-cache read; retain the acceptance-record hash as evidence.
    const accepted = await stat(destination === input.cache ? input.cacheRecord : input.dataRecord)
    for (const file of record.files_manifest) {
      const current = await stat(path.join(destination, file.path))
      assert.equal(current.size, file.bytes, file.path)
      assert.ok(current.mtimeMs <= accepted.mtimeMs, 'Copy changed after acceptance: ' + file.path)
    }
  }
  const native = await launchWebview(input.launcher, path.join(session, 'launcher home Córdoba'))
  const invoke = (command, args = {}) => native.page.evaluate(({ command, args }) =>
    window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
  try {
    const template = JSON.parse(await readFile(input.template, 'utf8'))
    const config = Object.assign((await invoke('bootstrap')).config, template)
    config.paths = { ...config.paths, larpExe: runtime, dataDir: input.data, cacheDir: input.cache,
      pipelineCache: '', shaderReplace: path.join(input.runtime, 'shader-replace'), fsrDir: path.join(input.runtime, 'fsr') }
    config.launch.collectTelemetry = true
    config.launch.noMods = true
    config.launch.autoMinimize = false
    const validation = await invoke('validate_installation', { config })
    assert.equal(validation.ready, true, validation.message)
    await invoke('save_config', { config })
    const preview = await invoke('preview_launch', { config, kind: 'play' })
    assert.ok(!preview.notices.some(notice => notice.blocking))
    assert.ok(!JSON.stringify(preview).match(/\b[RS]:[\\/]/i))
    await save('connection.json', { endpoint: native.endpoint, launcherPid: native.child.pid })
    await save('preview.private.json', preview)
    await save('config.private.json', config)
    await save('preflight.json', { validation, launcher_sha256: build.launcher_sha256,
      runtime_sha256: manifest.runtime_sha256, cache_files: cache.files, data_files: data.files,
      data_copy_verified: true, cache_copy_verified: true, cache_record_sha256: await sha(input.cacheRecord),
      data_record_sha256: await sha(input.dataRecord), gameplay: 'NOT VERIFIED' })
    await native.page.screenshot({ path: path.join(session, 'launcher-ready.private.png') })
    console.log(JSON.stringify({ launcherPid: native.child.pid, status: 'TESTED' }))
  } catch (error) {
    await native.close().catch(() => {})
    throw error
  } finally {
    await native.browser.close().catch(() => {})
  }
  // Retain the orchestration job while its actual launcher owns the session.
  await new Promise(resolve => native.child.once('exit', resolve))
  process.exit(0)
}

const connection = JSON.parse(await readFile(path.join(session, 'connection.json'), 'utf8'))
const browser = await chromium.connectOverCDP(connection.endpoint)
const page = browser.contexts()[0].pages()[0]
const invoke = (command, args = {}) => page.evaluate(({ command, args }) =>
  window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
try {
  if (action === 'play') {
    assert.equal((await invoke('process_status')).active, false)
    await page.locator('[data-action="launch"]').first().click()
    await page.waitForFunction(async () => (await window.__TAURI_INTERNALS__.invoke('process_status')).active,
      undefined, { timeout: 60000 })
    const process = await invoke('process_status')
    assert.equal(process.parentPid, connection.launcherPid)
    assert.equal(normalized(process.imagePath), normalized(runtime))
    await save('launch.json', { status: 'TESTED', process, runtime_sha256: manifest.runtime_sha256,
      launcher_sha256: build.launcher_sha256, launch_mode: 'Normal launcher Launch button', gameplay: 'NOT VERIFIED' })
    console.log(JSON.stringify(process))
  } else if (action === 'stop') {
    await invoke('stop_process')
    await page.waitForFunction(async () => !(await window.__TAURI_INTERNALS__.invoke('process_status')).active,
      undefined, { timeout: 30000 })
    const process = await invoke('process_status')
    await save(`shutdown-${Date.now()}.json`, process)
    console.log(JSON.stringify(process))
  } else if (action === 'close') {
    assert.equal((await invoke('process_status')).active, false)
    await invoke('confirm_close', { stop: false })
  } else if (action === 'status') {
    const result = { process: await invoke('process_status'), history: await invoke('launch_history') }
    await save(`observation-${Date.now()}.json`, result)
    console.log(JSON.stringify(result))
  } else {
    throw new Error('Use open, play, status, stop or close')
  }
} finally {
  await browser.close().catch(() => {})
}
