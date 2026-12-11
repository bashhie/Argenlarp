// Runs a separately named bundle so an existing production registration is never
// upgraded/uninstalled. The main executable and uninstall hook are unchanged.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { access, mkdir, readdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { runtimeFixture } from './fixture.mjs'
import { launchWebview } from './webview.mjs'

const installer = process.env.ARGENLARP_INSTALLER
const testProductName = path.basename(installer ?? '').replace(/_\d+\.\d+\.\d+_x64-setup\.exe$/, '')
const base = process.env.ARGENLARP_INSTALLER_HOME
const testIdentity = process.env.ARGENLARP_INSTALLER_ID ?? 'com.argenlarp.desktop.smoke20261209'
assert.ok(installer && base && path.isAbsolute(base))
assert.match(path.basename(installer), /Smoke 20261209/)
assert.match(testIdentity, /^com\.argenlarp\.desktop\.smoke[\da-z-]+$/)
await assert.rejects(access(base), 'Use a new isolated test directory')
await mkdir(base, { recursive: true })
const registration = () =>
  spawnSync(
    'reg.exe',
    ['query', 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\ARGENLARP Desktop'],
    { encoding: 'utf8' },
  ).stdout
const primaryBefore = registration()
const installed = path.join(base, 'installed')
const appHome = path.join(base, 'application-data')
const standardData = [process.env.APPDATA, process.env.LOCALAPPDATA].map((p) => path.join(p, testIdentity))
for (const dir of standardData) {
  await assert.rejects(access(dir), 'Test-only app-data identity must be unused')
  await mkdir(dir, { recursive: true })
  await writeFile(path.join(dir, 'keep-settings.ini'), 'keep application data')
}
const sentinels = [
  'keep-user-config.ini',
  'data/save.sav',
  'cache/shaders.bin',
  'cache/pipelines.bin',
  'game/assets.rpf',
]
for (const name of sentinels) {
  await mkdir(path.dirname(path.join(installed, name)), { recursive: true })
  await writeFile(path.join(installed, name), `preserve ${name}`)
}
const checks = []
const commands = []
const check = (message) => {
  checks.push(message)
  console.log(`PASS ${message}`)
}
const bytes = await readFile(installer)
assert.equal(bytes.subarray(0, 2).toString(), 'MZ')
function execute(program, args) {
  const start = Date.now()
  const result = spawnSync(program, args, { encoding: 'utf8', timeout: 60000, windowsHide: true })
  commands.push({ program, args, exitCode: result.status, durationMs: Date.now() - start })
  assert.equal(
    result.status,
    0,
    JSON.stringify({ status: result.status, error: result.error?.message, stderr: result.stderr }),
  )
}
async function preserve() {
  for (const name of sentinels)
    assert.equal(await readFile(path.join(installed, name), 'utf8'), `preserve ${name}`)
  assert.equal(registration(), primaryBefore, 'Production registration must stay unchanged')
  for (const dir of standardData)
    assert.equal(await readFile(path.join(dir, 'keep-settings.ini'), 'utf8'), 'keep application data')
}
execute(installer, ['/S', `/D=${installed}`])
const appExe = path.join(installed, 'argenlarp-launcher.exe')
for (const file of [
  appExe,
  path.join(installed, 'uninstall.exe'),
  ...['GPL-3.0.txt', 'ATTRIBUTION.md', 'Archivo-OFL.txt'].map((f) => path.join(installed, 'licenses', f)),
])
  await access(file)
await preserve()
const testRegistry = () =>
  spawnSync(
    'reg.exe',
    [
      'query',
      `HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\${testProductName}`,
      '/v',
      'DisplayVersion',
    ],
    { encoding: 'utf8' },
  )
const registered = testRegistry()
assert.equal(registered.status, 0, 'Isolated application registration exists')
assert.match(registered.stdout, /1\.0\.0/)
const shortcutRoot = path.join(process.env.APPDATA, 'Microsoft/Windows/Start Menu/Programs')
const shortcut = path.join(shortcutRoot, `${testProductName}.lnk`)
await access(shortcut)
assert.ok(
  process.env.ARGENLARP_PRODUCTION_EXE,
  'Provide the production executable to compare installed bytes',
)
assert.equal(
  createHash('sha256')
    .update(await readFile(appExe))
    .digest('hex'),
  createHash('sha256')
    .update(await readFile(process.env.ARGENLARP_PRODUCTION_EXE))
    .digest('hex'),
  'Isolated installer must contain the exact production executable',
)
const expectedInstalledFiles = new Set([
  'argenlarp-launcher.exe',
  'uninstall.exe',
  'licenses/GPL-3.0.txt',
  'licenses/ATTRIBUTION.md',
  'licenses/Archivo-OFL.txt',
  ...sentinels,
])
async function inventory(directory, prefix = '') {
  const files = []
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    const relative = `${prefix}${entry.name}`
    if (entry.isDirectory())
      files.push(...(await inventory(path.join(directory, entry.name), `${relative}/`)))
    else files.push(relative)
  }
  return files
}
assert.deepEqual(
  new Set(await inventory(installed)),
  expectedInstalledFiles,
  'Only production executable, uninstaller, licenses and preexisting user files are installed',
)
check(
  'Isolated per-user installation exits 0, required executable/license resources present, primary registration and sentinels preserved',
)
let child, browser, native
let page
const invoke = (name, args = {}) =>
  page.evaluate(({ name, args }) => window.__TAURI_INTERNALS__.invoke(name, args), { name, args })
async function startApp() {
  native = await launchWebview(appExe, appHome)
  ;({ child, browser, page } = native)
  assert.equal(await page.title(), 'ArgenLARP')
  const titles = spawnSync(
    'powershell.exe',
    ['-NoProfile', '-File', 'scripts/read-window-title.ps1', '-ProcessId', String(child.pid)],
    { encoding: 'utf8', timeout: 15000 },
  )
  assert.equal(titles.status, 0, titles.stderr)
  assert.ok(JSON.parse(titles.stdout).includes('ArgenLARP'), titles.stdout)
  // Read loaded code through CDP; the production CSP intentionally disallows
  // fetching assets with connect-src. Do not relax it for this assertion.
  const inspector = await browser.contexts()[0].newCDPSession(page)
  const scripts = []
  inspector.on('Debugger.scriptParsed', (script) => scripts.push(script))
  await inspector.send('Debugger.enable')
  const entry = scripts.find((script) => /\/assets\/index-[^/]+\.js$/.test(script.url))
  assert.ok(entry, 'Find the installed production frontend script')
  const productionScript = await inspector.send('Debugger.getScriptSource', { scriptId: entry.scriptId })
  assert.doesNotMatch(productionScript.scriptSource, /__ARGENLARP_TEST_HOOKS__/)
  await inspector.detach()
  return invoke('bootstrap')
}
async function closeApp() {
  await native.close()
  browser = undefined
}
try {
  const boot = await startApp()
  assert.equal(boot.appVersion, '1.0.0')
  assert.equal(boot.configPath, path.join(appHome, 'launcher-config.json'))
  const config = boot.config
  config.launch.console = 'series-s'
  config.paths.dataDir = path.join(base, 'user-data')
  config.paths.cacheDir = path.join(base, 'user-cache')
  const userRuntime = path.join(base, 'imported-runtime')
  await mkdir(path.join(userRuntime, 'dlss'), { recursive: true })
  await runtimeFixture(path.join(userRuntime, 'argenlarp.exe'))
  config.paths.larpExe = path.join(userRuntime, 'argenlarp.exe')
  config.paths.gameDir = path.join(base, 'isolated-game')
  await mkdir(config.paths.gameDir, { recursive: true })
  await writeFile(
    path.join(config.paths.gameDir, 'MicrosoftGame.config'),
    '<Game><TitleId>1234ABCD</TitleId></Game>',
  )
  await invoke('save_config', { config })
  const beforeSettings = await invoke('load_settings', { config })
  assert.equal(beforeSettings.path, path.join(config.paths.dataDir, '1234ABCD/settings.ini'))
  await invoke('save_settings', {
    config,
    changes: { frame_rate: '40', motion_blur: 'off' },
    revision: beforeSettings.revision,
    path: beforeSettings.path,
  })
  assert.match(await invoke('runtime_version', { config }), /test-fixture/)
  const previousLibrary = path.join(userRuntime, 'dlss/nvngx_dlss.dll')
  await writeFile(previousLibrary, 'user-owned previous runtime')
  assert.ok(process.env.ARGENLARP_VERIFIED_DLSS, 'Provide the publisher DLL verified by the desktop suite')
  await invoke('import_runtime', { config, id: 'dlss', files: [process.env.ARGENLARP_VERIFIED_DLSS] })
  assert.equal((await invoke('runtime_packages', { config })).find((p) => p.id === 'dlss').status, 'Verified')
  const backups = await invoke('runtime_backups', { config })
  assert.equal(backups.length, 1)
  await invoke('restore_runtime', { config, id: backups[0].id })
  assert.equal(await readFile(previousLibrary, 'utf8'), 'user-owned previous runtime')
  assert.equal((await invoke('runtime_backups', { config })).length, 2)
  assert.equal((await invoke('process_status')).pid, null)
  const saved = await readFile(path.join(appHome, 'launcher-config.json'))
  const savedSettings = await readFile(beforeSettings.path)
  await closeApp()
  const restarted = await startApp()
  assert.deepEqual(restarted.config, config)
  assert.equal((await invoke('load_settings', { config })).values.frame_rate, '40')
  assert.equal(await readFile(previousLibrary, 'utf8'), 'user-owned previous runtime')
  await closeApp()
  check(
    'Installed launcher starts and restarts; manifest-scoped graphics, runtime discovery/import/restore and preferences persist through real IPC',
  )
  execute(installer, ['/S', '/NS', `/D=${installed}`])
  assert.deepEqual(await readFile(path.join(appHome, 'launcher-config.json')), saved)
  await preserve()
  assert.deepEqual((await startApp()).config, config)
  assert.deepEqual(await readFile(beforeSettings.path), savedSettings)
  assert.equal((await invoke('runtime_backups', { config })).length, 2)
  await closeApp()
  check(
    'Reinstall exits 0 and retains saved preferences, unrelated files, saves, game inputs and both cache sentinels',
  )
  await writeFile(appExe, 'MZ incomplete application-file replacement fixture')
  execute(installer, ['/S', '/NS', `/D=${installed}`])
  assert.deepEqual(await readFile(appExe), await readFile(process.env.ARGENLARP_PRODUCTION_EXE))
  assert.deepEqual((await startApp()).config, config)
  await closeApp()
  await preserve()
  check(
    'Rerunning the installer repairs a simulated interrupted application-file replacement and preserves user configuration',
  )
  // Normal NSIS self-copy removes its original uninstaller too. The initiating
  // process can exit first; verify completion from all application-owned files.
  execute(path.join(installed, 'uninstall.exe'), ['/S', '/DELETEAPPDATA'])
  const deletionDeadline = Date.now() + 30000
  while (Date.now() < deletionDeadline) {
    const remaining = await Promise.all(
      [appExe, path.join(installed, 'uninstall.exe'), path.join(installed, 'licenses/GPL-3.0.txt')].map(
        (file) =>
          access(file).then(
            () => true,
            () => false,
          ),
      ),
    )
    const registered = testRegistry().status === 0
    const shortcutPresent = await access(shortcut).then(
      () => true,
      () => false,
    )
    if (remaining.every((exists) => !exists) && !registered && !shortcutPresent) break
    await new Promise((resolve) => setTimeout(resolve, 150))
  }
  await assert.rejects(access(appExe))
  await assert.rejects(access(path.join(installed, 'uninstall.exe')))
  await assert.rejects(access(path.join(installed, 'licenses/GPL-3.0.txt')))
  await assert.rejects(access(path.join(installed, 'licenses/ATTRIBUTION.md')))
  await assert.rejects(access(path.join(installed, 'licenses/Archivo-OFL.txt')))
  await preserve()
  assert.notEqual(testRegistry().status, 0, 'Isolated uninstall registration is removed')
  await assert.rejects(access(shortcut), 'Installer-owned Start Menu shortcut is removed')
  assert.deepEqual(await readFile(path.join(appHome, 'launcher-config.json')), saved)
  assert.deepEqual(await readFile(beforeSettings.path), savedSettings)
  assert.equal(await readFile(previousLibrary, 'utf8'), 'user-owned previous runtime')
  await access(path.join(userRuntime, 'argenlarp.exe'))
  assert.equal((await readdir(path.join(userRuntime, '.argenlarp-runtime-backups'))).length, 2)
  check(
    'Uninstall exits 0, removes application executable, and preserves application data and all unrelated sentinels even with DELETEAPPDATA',
  )
  await writeFile(
    path.join(base, 'result.json'),
    JSON.stringify(
      {
        status: 'TESTED',
        checks,
        installer,
        sha256: createHash('sha256').update(bytes).digest('hex'),
        packagingIdentity: 'test-only name/identifier; production executable and hook',
        primaryRegistrationUnchanged: true,
        commands,
        installedFilesAfterUninstall: await readdir(installed),
        gameplayVerified: false,
      },
      null,
      2,
    ),
  )
} finally {
  await browser?.close().catch(() => {})
  if (child?.exitCode == null) child?.kill()
}
