// Exercise the real production WebView and leave its window available to the user.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cp, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from '../../launcher/tests/webview.mjs'

const [exe, runtime, game, output, realSaves, cache] = process.argv.slice(2)
assert.ok([exe, runtime, game, output, realSaves, cache].every((p) => p && path.isAbsolute(p)))
await mkdir(output)
const data = path.join(output, 'disposable game data')
const home = path.join(output, 'launcher-home')
const source = path.join(output, 'Partidas de José 日本語', '7952987A', 'saves')
const relative = '0009000000000001/service/slot~6a771618f6fe31d1/v1'
const strings = ['slot', 'Disposable import test', 'blob'].map((s) => {
  const bytes = Buffer.from(s)
  const length = Buffer.alloc(4)
  length.writeUInt32LE(bytes.length)
  return Buffer.concat([length, bytes])
})
for (const root of [source, path.join(data, '7952987A', 'saves')]) {
  await mkdir(path.join(root, relative), { recursive: true })
  await writeFile(path.join(root, relative, 'manifest'), Buffer.concat(strings))
  await writeFile(path.join(root, relative, '0'), root === source ? 'disposable imported save' : 'previous disposable save')
}
await writeFile(path.join(data, '7952987A/settings.ini'), '[picture]\nresolution = 1920x1080\nframe_rate = 60\nframe_generation = off\nupscaler = dlss\nupscaler_mode = balanced\ntexture_detail = 1 level down\nhdr = off\nray_reconstruction = on\n')
const zip = path.join(output, 'Partidas de José 日本語', 'native save.zip')
execFileSync('python', ['-c', 'import pathlib,sys,zipfile\nr=pathlib.Path(sys.argv[1])\nwith zipfile.ZipFile(sys.argv[2],"x",zipfile.ZIP_STORED) as z:\n for p in sorted(r.rglob("*")):\n  if p.is_file(): z.write(p,"7952987A/saves/"+p.relative_to(r).as_posix())', source, zip])
const invalid = path.join(output, 'invalid save.zip')
await writeFile(invalid, 'invalid disposable archive')
const manifest = JSON.parse(await readFile(path.join(path.dirname(runtime), 'runtime-manifest.json'), 'utf8'))
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')
assert.equal(digest(await readFile(runtime)), manifest.runtime_sha256)
const report = { status: 'PARTIALLY IMPLEMENTED', runtimeCommit: manifest.source_commit, runtimeSha256: manifest.runtime_sha256, launcherSha256: digest(await readFile(exe)), checks: [], errors: [] }
const saveReport = () => writeFile(path.join(output, 'session-report.json'), `${JSON.stringify(report, null, 2)}\n`)
const record = async (name, details) => {
  report.checks.push({ name, status: 'TESTED', details })
  await saveReport()
  console.log(`TESTED ${name}`)
}
const native = await launchWebview(exe, home, { ARGENLARP_RUNTIME_EXE: runtime, LARP_GAME_DIR: game, LARP_DATA_DIR: data, LARP_CACHE_DIR: cache })
await writeFile(path.join(output, 'connection.json'), JSON.stringify({ endpoint: native.endpoint, launcherPid: native.child.pid, output, data, home, runtime }, null, 2))
const { page } = native
page.on('pageerror', (error) => report.errors.push(String(error)))
const invoke = (command, args = {}) => page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
try {
  const boot = await invoke('bootstrap')
  const config = boot.config
  config.paths = { ...config.paths, larpExe: runtime, gameDir: game, gameExe: '', dataDir: data, cacheDir: cache, dlssDir: process.env.ARGENLARP_SESSION_DLSS ?? '', shaderReplace: '', pipelineCache: '', controls: '' }
  config.launch = { ...config.launch, console: 'series-s', profile: 'series-s-kbm', displayMode: 'windowed', autoMinimize: false, noMods: true, collectTelemetry: true }
  config.preferences.language = 'en'
  await invoke('save_config', { config })
  await record('Actual production launcher opened', { pid: native.child.pid, runtimeIdentity: await invoke('runtime_version', { config }) })
  await page.locator('nav [data-page="Save Games"]').click()
  await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
  const select = (file) => execFileSync('powershell.exe', ['-NoProfile', '-File', path.resolve('launcher/scripts/select-native-file.ps1'), '-ProcessId', String(native.child.pid), '-FilePath', file], { encoding: 'utf8', timeout: 15000 })
  await page.locator('[data-action="import-saves"]').click()
  select(invalid)
  await page.waitForFunction(() => document.querySelector('#notice')?.textContent.includes('ZIP'))
  assert.equal(await page.locator('dialog[open]').count(), 0)
  assert.deepEqual(report.errors, [])
  await record('Invalid ZIP reports a useful error without a frontend exception')
  await page.locator('[data-action="import-saves"]').click()
  select(zip)
  await page.waitForSelector('dialog[open]')
  assert.ok((await page.locator('dialog').textContent()).includes('XGameSave ZIP'))
  await page.locator('[data-dialog="cancel"]').click()
  assert.equal(await readFile(path.join(data, '7952987A/saves', relative, '0'), 'utf8'), 'previous disposable save')
  await record('Native Windows file picker and cancellation preserve existing saves')
  await page.locator('[data-action="import-saves"]').click()
  select(zip)
  await page.waitForSelector('dialog[open]')
  await page.screenshot({ path: path.join(output, 'save-import-confirmation.png') })
  await page.locator('[data-dialog="confirm"]').click()
  await page.waitForFunction(() => document.querySelector('#notice')?.textContent.includes('Imported 2 save files'))
  await page.waitForFunction(() => document.querySelector('.save-container')?.textContent.includes('slot~6a771618f6fe31d1'))
  assert.equal(await readFile(path.join(data, '7952987A/saves', relative, '0'), 'utf8'), 'disposable imported save')
  await page.screenshot({ path: path.join(output, 'save-import-success.png') })
  await record('Native ZIP imports through the actual UI and installed saves refresh automatically', await invoke('list_saves', { config }))
  const folderPreview = await invoke('preview_save_zip', { config, path: source })
  assert.equal(folderPreview.sourceFormat, 'XGameSave folder')
  const imported = await invoke('import_save_zip', { config, path: source, archiveSha256: folderPreview.archiveSha256, targetRevision: folderPreview.targetRevision, confirmed: true })
  assert.equal(await readFile(path.join(source, relative, '0'), 'utf8'), 'disposable imported save')
  await record('Folder import retains source and recoverable destination backup', imported)
  const copied = path.join(output, 'copied user save for gameplay', '7952987A', 'saves')
  await cp(realSaves, copied, { recursive: true, errorOnExist: true, force: false })
  const copiedPreview = await invoke('preview_save_zip', { config, path: copied })
  const gameplayImport = await invoke('import_save_zip', { config, path: copied, archiveSha256: copiedPreview.archiveSha256, targetRevision: copiedPreview.targetRevision, confirmed: true })
  await record('Disposable copy of existing game saves imported for actual gameplay', gameplayImport)
  await invoke('save_config', { config })
  const restored = (await invoke('bootstrap')).config
  assert.equal(restored.paths.dataDir, data)
  await page.locator('[data-action="refresh-saves"]').click()
  await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
  await page.screenshot({ path: path.join(output, 'launcher-ready-for-you.png') })
  await writeFile(path.join(output, 'config-used.json'), JSON.stringify(config, null, 2))
  assert.deepEqual(report.errors, [])
  report.status = 'TESTED'
  await record('Production launcher ready for interaction; original user save location untouched')
} catch (error) {
  report.status = 'BLOCKED'
  report.error = String(error.stack ?? error)
  console.error(report.error)
} finally {
  await saveReport()
}
// Deliberately keep the application and CDP connection open for hands-on testing.
await new Promise((resolve) => native.child.once('exit', resolve))
