// Package the exact built launcher with corresponding source and integrity data.
import { execFileSync, spawnSync } from 'node:child_process'
import { copyFile, mkdir, readdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { digest, sourceInventory } from './source-inventory.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const release = JSON.parse(await readFile(path.join(root, 'launcher/src-tauri/tauri.conf.json'), 'utf8'))
const source = await sourceInventory(root)
const sourceDigest = digest(JSON.stringify(source))
const target = process.env.CARGO_TARGET_DIR
  ? path.resolve(process.env.CARGO_TARGET_DIR)
  : path.join(root, 'launcher/src-tauri/target')
const stamp = JSON.parse(await readFile(path.join(target, 'release/argenlarp-build.json'), 'utf8'))
if (stamp.sourceDigest !== sourceDigest)
  throw new Error('Source changed after the release build. Rebuild before packaging.')
const output = path.join(
  root,
  'launcher/artifacts',
  `ArgenLARP-Advanced-${release.version}-${sourceDigest.slice(0, 12)}`,
)
const copies = [
  ['argenlarp-launcher.exe', 'portable/argenlarp-launcher.exe'],
  [
    `bundle/nsis/${release.productName}_${release.version}_x64-setup.exe`,
    `installer/${release.productName}_${release.version}_x64-setup.exe`,
  ],
]
const inventory = {}
const validation = await readFile(path.join(root, 'launcher/ADVANCED-VALIDATION.md'))
await mkdir(output, { recursive: true })
await writeFile(path.join(output, 'VALIDATION.md'), validation)
inventory['VALIDATION.md'] = digest(validation)
for (const [name, relative] of copies) {
  const bytes = await readFile(path.join(target, 'release', name))
  if (digest(bytes) !== stamp.outputs[name] || bytes.subarray(0, 2).toString() !== 'MZ')
    throw new Error(`Release hash/PE mismatch: ${name}`)
  const pe = bytes.readUInt32LE(60)
  const machine = bytes.readUInt16LE(pe + 4)
  // NSIS uses an x86 bootstrapper to install the x64 application. The launcher
  // itself must be AMD64; accepting that bootstrapper does not relax its target.
  const expectedMachine = name === 'argenlarp-launcher.exe' ? [0x8664] : [0x14c, 0x8664]
  if (bytes.subarray(pe, pe + 4).toString() !== 'PE\0\0' || !expectedMachine.includes(machine))
    throw new Error(`Unexpected Windows PE architecture: ${name}`)
  const destination = path.join(output, relative)
  await mkdir(path.dirname(destination), { recursive: true })
  await copyFile(path.join(target, 'release', name), destination)
  inventory[relative] = digest(bytes)
}
for (const [file, hash] of Object.entries(source)) {
  const destination = path.join(output, 'source', file)
  await mkdir(path.dirname(destination), { recursive: true })
  await copyFile(path.join(root, file), destination)
  if (digest(await readFile(destination)) !== hash) throw new Error(`Source changed while packaging: ${file}`)
  inventory[`source/${file}`] = hash
}
const notes = `ArgenLARP advanced desktop launcher (local development build)\r\n\r\nRun portable\\argenlarp-launcher.exe, or use the per-user installer.\r\nRequires Windows x64 and WebView2. The launcher installer can fetch WebView2 when missing.\r\nSelect your verified runtime/argenlarp.exe (VODKA v0.5.4 + ArgenLARP F10) and game folder on Play; this package does not bundle the core runtime or game content.\r\nPreferences stay in the existing com.argenlarp.desktop launcher home. Saves and caches are not moved or deleted.\r\nCorresponding launcher source, included runtime schema files, GPL text and attribution are in source\\.\r\nBuild instructions: source\\docs\\advanced-launcher.md. React Bits behavior references are documented in source\\launcher\\ATTRIBUTION.md.\r\nNo gameplay validation is implied. This local package is unsigned.\r\n`
await writeFile(path.join(output, 'README.txt'), notes)
inventory['README.txt'] = digest(notes)
const manifest = {
  product: 'ArgenLARP advanced desktop launcher',
  version: release.version,
  configuration: 'release',
  architecture: 'x86_64-pc-windows-msvc',
  installerBootstrapper: 'NSIS x86 bootstrapper installing the Windows x64 launcher',
  sourceRepository: 'https://github.com/bashhie/Argenlarp',
  sourceCommit: execFileSync('git', ['rev-parse', 'HEAD'], { cwd: root, encoding: 'utf8' }).trim(),
  sourceDirty: stamp.sourceDirty,
  sourceDigest,
  builtUtc: stamp.builtUtc,
  signed: false,
  gameplayVerified: false,
  files: inventory,
}
await writeFile(path.join(output, 'manifest.json'), `${JSON.stringify(manifest, null, 2)}\n`)
inventory['manifest.json'] = digest(await readFile(path.join(output, 'manifest.json')))
await writeFile(
  path.join(output, 'SHA256SUMS.txt'),
  `${Object.entries(inventory)
    .map(([name, hash]) => `${hash}  ${name}`)
    .join('\n')}\n`,
)
async function walk(directory, prefix = '') {
  const result = []
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    if (entry.isSymbolicLink()) throw new Error('Package cannot contain links')
    const name = `${prefix}${entry.name}`
    if (entry.isDirectory()) result.push(...(await walk(path.join(directory, entry.name), `${name}/`)))
    else result.push(name)
  }
  return result
}
for (const file of await walk(output))
  if (!(file in inventory) && file !== 'SHA256SUMS.txt') throw new Error(`Unexpected package member: ${file}`)
const zip = `${output}.zip`
const compressed = spawnSync(
  'powershell.exe',
  [
    '-NoProfile',
    '-Command',
    'Compress-Archive -LiteralPath $env:ARGENLARP_PACKAGE_DIR -DestinationPath $env:ARGENLARP_PACKAGE_ZIP -Force',
  ],
  {
    env: { ...process.env, ARGENLARP_PACKAGE_DIR: output, ARGENLARP_PACKAGE_ZIP: zip },
    encoding: 'utf8',
  },
)
if (compressed.status !== 0) throw new Error(compressed.stderr || 'Package compression failed')
await writeFile(`${zip}.sha256`, `${digest(await readFile(zip))}  ${path.basename(zip)}\n`)
console.log(
  JSON.stringify(
    {
      directory: output,
      executable: path.join(output, copies[0][1]),
      installer: path.join(output, copies[1][1]),
      zip,
      sourceDigest,
      files: Object.keys(inventory).length,
    },
    null,
    2,
  ),
)
