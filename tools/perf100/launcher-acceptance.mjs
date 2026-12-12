// Exercise the real production launcher against one exact successor manifest.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { copyFile, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { launchWebview } from '../../launcher/tests/webview.mjs'

const [configuration, output] = process.argv.slice(2)
assert.ok([configuration, output].every(file => file && path.isAbsolute(file)))
const inputs = JSON.parse(await readFile(configuration, 'utf8'))
const normalized = value => path.resolve(value.replace(/^\\\\\?\\/, '')).toLowerCase()
const sha = async file => createHash('sha256').update(await readFile(file)).digest('hex')
const manifestPath = path.join(inputs.runtime, 'runtime-manifest.json')
const manifest = JSON.parse(await readFile(manifestPath, 'utf8'))
const build = JSON.parse((await readFile(inputs.launcherRecord, 'utf8')).replace(/^\uFEFF/, ''))
const runtime = path.join(inputs.runtime, 'argenlarp.exe')
assert.equal(await sha(runtime), manifest.runtime_sha256)
assert.equal(await sha(inputs.launcher), build.launcher_sha256)
assert.equal(await sha(manifestPath), build.runtime_manifest_sha256)
assert.equal(manifest.source_commit, build.runtime_source_commit)
await mkdir(output)
const report = { status: 'BLOCKED', gameplay: 'BLOCKED', scope: 'Production launcher preflight and config-process lifecycle; interactive gameplay is a separate gate',
  build, manifest_sha256: await sha(manifestPath), runtime_sha256: await sha(runtime), checks: [] }
const check = (name, evidence) => report.checks.push({ name, status: 'TESTED', evidence })
for (const key of Object.keys(process.env)) {
  if (/^(LARP_|ARGENLARP_)/i.test(key)) delete process.env[key]
}

const home = path.join(output, 'launcher-home')
let native
try {
  for (let generation = 0; generation < 2; generation++) {
    native = await launchWebview(inputs.launcher, home)
    const invoke = (command, args = {}) => native.page.evaluate(async ({ command, args }) => {
      try { return await window.__TAURI_INTERNALS__.invoke(command, args) }
      catch (error) { throw new Error(`${command}: ${typeof error === 'string' ? error : JSON.stringify(error)}`) }
    }, { command, args })
    const config = (await invoke('bootstrap')).config
    const template = JSON.parse(await readFile(inputs.profileTemplate, 'utf8'))
    Object.assign(config, template)
    config.paths = { ...config.paths, larpExe: runtime, dataDir: inputs.data,
      cacheDir: inputs.cache, shaderReplace: path.join(inputs.runtime, 'shader-replace'),
      fsrDir: path.join(inputs.runtime, 'fsr'), pipelineCache: '', gameExe: '' }
    config.launch.noMods = true
    config.launch.autoMinimize = false
    const preview = await invoke('preview_launch', { config, kind: 'play' })
    assert.equal(normalized(preview.executable), normalized(runtime))
    assert.equal(normalized(preview.workingDirectory), normalized(inputs.runtime))
    const environment = Object.fromEntries(preview.environment)
    assert.equal(normalized(environment.LARP_DATA_DIR), normalized(inputs.data))
    assert.equal(normalized(environment.LARP_CACHE_DIR), normalized(inputs.cache))
    assert.equal(environment.LARP_NO_MODS, '1')
    assert.equal(preview.arguments[0], 'run')
    assert.ok(preview.arguments.includes('--execute'))
    assert.ok(!preview.notices.some(item => item.blocking))
    check(`exact selection, working directory, arguments and disposable paths generation ${generation}`, preview)
    const selected = await invoke('select_vodka_runtime', { path: runtime })
    assert.equal(normalized(selected), normalized(runtime))
    check('manifest parsing and runtime hash verification', { selected, manifest_sha256: await sha(manifestPath) })
    const version = await invoke('runtime_version', { config })
    assert.match(version, /^ArgenLARP F10 /)
    check('runtime CLI version', version)

    if (generation === 0) {
      const reject = async (name, candidate, kind = 'play') => {
        let failure
        try { await invoke('preview_launch', { config: candidate, kind }) }
        catch (error) { failure = String(error.message ?? error) }
        assert.ok(failure, `${name} must be rejected`)
        assert.equal((await invoke('process_status')).active, false)
        check(name, { error: failure, processCreated: false })
      }
      let candidate = structuredClone(config)
      candidate.paths.larpExe = path.join(output, 'missing/argenlarp.exe')
      await reject('missing runtime rejection without fallback', candidate)
      candidate = structuredClone(config)
      candidate.launch.profile = 'invalid-profile-for-acceptance'
      await reject('invalid configuration rejection', candidate)
      candidate = structuredClone(config)
      candidate.paths.dataDir = config.paths.gameDir
      await reject('invalid writable path rejection', candidate)

      for (const variant of ['corrupt', 'wrong-version', 'malformed-manifest']) {
        const directory = path.join(output, variant)
        await mkdir(directory)
        const changedRuntime = path.join(directory, 'argenlarp.exe')
        await copyFile(runtime, changedRuntime)
        let manifestBytes = await readFile(manifestPath)
        if (variant === 'corrupt') {
          const binary = await readFile(changedRuntime)
          binary[binary.length - 1] ^= 1
          await writeFile(changedRuntime, binary)
        } else if (variant === 'wrong-version') {
          manifestBytes = Buffer.from(JSON.stringify({ ...manifest, runtime_version: '0.0.0' }))
        } else manifestBytes = Buffer.from('{invalid')
        await writeFile(path.join(directory, 'runtime-manifest.json'), manifestBytes)
        candidate = structuredClone(config)
        candidate.paths.larpExe = changedRuntime
        await reject(`${variant} rejection without fallback`, candidate, 'inspect')
      }
    }

    await invoke('save_config', { config })
    const inspection = await invoke('preview_launch', { config, kind: 'inspect' })
    assert.deepEqual(inspection.arguments, ['config'])
    await invoke('start_process', { config, kind: 'inspect' })
    await native.page.waitForFunction(async () => {
      const status = await window.__TAURI_INTERNALS__.invoke('process_status')
      return !status.active && status.exitCode !== null
    }, undefined, { timeout: 30000 })
    const status = await invoke('process_status')
    assert.equal(status.exitCode, 0)
    assert.equal(status.failed, false)
    assert.equal(normalized(status.imagePath), normalized(runtime))
    assert.equal(status.parentPid, native.child.pid)
    check(`exact child creation, clean exit and recovery generation ${generation}`, { launcherPid: native.child.pid, status,
      history: await invoke('launch_history') })
    await native.page.screenshot({ path: path.join(output, `launcher-${generation}.png`) })
    await native.close()
    native = undefined
  }
  report.status = 'TESTED'
} catch (error) {
  report.error = String(error.stack ?? error)
  throw error
} finally {
  if (native) await native.close().catch(() => {})
  report.completedUtc = new Date().toISOString()
  await writeFile(path.join(output, 'acceptance.json'), JSON.stringify(report, null, 2), { flag: 'wx' })
}
console.log(JSON.stringify({ status: report.status, checks: report.checks.length, gameplay: report.gameplay, output }))
