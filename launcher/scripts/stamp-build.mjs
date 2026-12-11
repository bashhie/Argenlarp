// Run only after a successful release build. Bind binary hashes to source identity.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { digest, sourceInventory } from './source-inventory.mjs'

const root = fileURLToPath(new URL('../../', import.meta.url))
const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim()
const target = process.env.CARGO_TARGET_DIR
  ? path.resolve(process.env.CARGO_TARGET_DIR)
  : path.join(root, 'launcher/src-tauri/target')
const manifest = JSON.parse(await readFile(path.join(root, 'launcher/src-tauri/tauri.conf.json'), 'utf8'))
const files = [
  'argenlarp-launcher.exe',
  `bundle/nsis/${manifest.productName}_${manifest.version}_x64-setup.exe`,
]
const outputs = Object.fromEntries(
  await Promise.all(
    files.map(async (file) => [
      file,
      createHash('sha256')
        .update(await readFile(path.join(target, 'release', file)))
        .digest('hex'),
    ]),
  ),
)
await writeFile(
  path.join(target, 'release/argenlarp-build.json'),
  JSON.stringify(
    {
      sourceCommit: git('rev-parse', 'HEAD'),
      sourceDirty: Boolean(git('status', '--porcelain', '--untracked-files=normal')),
      sourceDigest: digest(JSON.stringify(await sourceInventory(root))),
      builtUtc: new Date().toISOString(),
      outputs,
    },
    null,
    2,
  ),
)
console.log('Recorded source commit and artifact SHA-256 in argenlarp-build.json.')
