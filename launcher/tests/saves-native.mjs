// Native save management over the production WebView2 IPC and real ZIP bytes.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { access, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from './webview.mjs'

const exe = process.env.ARGENLARP_TEST_EXE
const home = process.env.ARGENLARP_TEST_HOME
assert.ok(exe && home && path.isAbsolute(home))
await assert.rejects(access(home), 'Use a fresh isolated test home')
const game = path.join(home, 'game manifest')
const data = path.join(home, 'save data')
const cache = path.join(home, 'cache')
const container = path.join(data, '7952987A/saves/0009000000000001/service/slot~0123456789abcdef/v1')
for (const dir of [game, container, cache]) await mkdir(dir, { recursive: true })
await writeFile(path.join(game, 'MicrosoftGame.config'), '<Game><TitleId>7952987A</TitleId></Game>')
const strings = ['slot', 'Native save fixture', 'blob'].map((s) => {
  const text = Buffer.from(s),
    size = Buffer.alloc(4)
  size.writeUInt32LE(text.length)
  return Buffer.concat([size, text])
})
await writeFile(path.join(container, 'manifest'), Buffer.concat(strings))
await writeFile(path.join(container, '0'), 'native save original')
await writeFile(path.join(cache, 'preserve-sentinel'), 'cache untouched')
const native = await launchWebview(exe, home, {
  LARP_GAME_DIR: game,
  LARP_DATA_DIR: data,
  LARP_CACHE_DIR: cache,
})
const { page } = native
const invoke = (command, args = {}) =>
  page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
const checks = []
try {
  const { config, appVersion } = await invoke('bootstrap')
  assert.equal(appVersion, '2.0.0-rc.1')
  const archive = path.join(home, 'saved game.zip')
  await invoke('export_save_zip', { config, path: archive })
  const preview = await invoke('preview_save_zip', { config, path: archive })
  assert.equal(preview.files.length, 2)
  assert.ok(preview.supported)
  checks.push('Production export and checksum-verified preview')
  await writeFile(path.join(container, '0'), 'modified save to back up')
  await page.locator('nav [data-page="Save Games"]').click()
  await page.locator('[data-action="import-saves"]').click()
  const select = spawnSync(
    'powershell.exe',
    [
      '-NoProfile',
      '-File',
      'scripts/select-native-file.ps1',
      '-ProcessId',
      String(native.child.pid),
      '-FilePath',
      archive,
    ],
    { encoding: 'utf8', timeout: 15000 },
  )
  assert.equal(select.status, 0, select.stderr)
  await page.waitForSelector('dialog[open]')
  const text = await page.locator('dialog').textContent()
  assert.ok(text.includes('7952987A') && text.includes('manifest') && text.includes('2 files'))
  await page.screenshot({ path: path.join(home, 'save-preview.png'), animations: 'disabled' })
  await page.locator('[data-dialog="cancel"]').click()
  assert.equal(await readFile(path.join(container, '0'), 'utf8'), 'modified save to back up')
  checks.push('Native ZIP picker, full conflict preview and cancellation preserve saves')
  const fresh = await invoke('preview_save_zip', { config, path: archive })
  const result = await invoke('import_save_zip', {
    config,
    path: archive,
    archiveSha256: fresh.archiveSha256,
    targetRevision: fresh.targetRevision,
    confirmed: true,
  })
  assert.equal(await readFile(path.join(container, '0'), 'utf8'), 'native save original')
  const previous = path.join(result.backup, 'original/0009000000000001/service/slot~0123456789abcdef/v1/0')
  assert.equal(await readFile(previous, 'utf8'), 'modified save to back up')
  assert.equal(await readFile(path.join(cache, 'preserve-sentinel'), 'utf8'), 'cache untouched')
  checks.push('Confirmed transactional import retains original backup and cache sentinel')
  await writeFile(
    path.join(home, 'saves-native.json'),
    JSON.stringify({ status: 'TESTED', checks, appVersion, preview, result }, null, 2),
  )
  console.log(checks.map((c) => `PASS ${c}`).join('\n'))
} finally {
  await native.close()
}
