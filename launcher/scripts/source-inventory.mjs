import { createHash } from 'node:crypto'
import { readdir, readFile } from 'node:fs/promises'
import path from 'node:path'
export const digest = (data) => createHash('sha256').update(data).digest('hex')
async function walk(root, directory) {
  const files = []
  for (const entry of await readdir(path.join(root, directory), { withFileTypes: true })) {
    if (entry.isSymbolicLink()) throw new Error(`Source inventory cannot follow links: ${entry.name}`)
    const relative = `${directory}/${entry.name}`
    if (entry.isDirectory()) files.push(...(await walk(root, relative)))
    else files.push(relative)
  }
  return files
}
export async function sourceInventory(root) {
  const directories = [
    'launcher/src',
    'launcher/src-tauri/src',
    'launcher/src-tauri/capabilities',
    'launcher/scripts',
    'launcher/tests',
  ]
  const files = [
    ...(await Promise.all(directories.map((directory) => walk(root, directory)))).flat(),
    'launcher/src-tauri/build.rs',
    'launcher/src-tauri/Cargo.toml',
    'launcher/src-tauri/Cargo.lock',
    'launcher/src-tauri/tauri.conf.json',
    'launcher/src-tauri/installer-hooks.nsh',
    'launcher/package.json',
    'launcher/pnpm-lock.yaml',
    'launcher/pnpm-workspace.yaml',
    'launcher/tsconfig.json',
    'launcher/biome.json',
    'launcher/index.html',
    'launcher/README.md',
    'launcher/ATTRIBUTION.md',
    'argenlarp-integration/runtime-extreme/settings.rs',
    'argenlarp-integration/runtime-extreme/runtime.rs',
    'argenlarp-integration/runtime-extreme/vendor-provenance.json',
    'crates/larp-core/src/save_session.rs',
    'rust-toolchain.toml',
    'rustfmt.toml',
    'LICENSE',
    'docs/argenlarp-logo.png',
  ]
    .filter((file) => !/\.(exe|dll|pdb|zip)$/.test(file))
    .sort()
  return Object.fromEntries(
    await Promise.all(files.map(async (file) => [file, digest(await readFile(path.join(root, file)))])),
  )
}
