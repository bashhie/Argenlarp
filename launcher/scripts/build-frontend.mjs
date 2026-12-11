// Reuse frontend output only when sources, tool versions, mode and every output
// hash match. Test instrumentation has its own output, sharing dependencies.

import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { build, version as viteVersion } from 'vite'

const testBuild = process.argv.includes('--test')
const output = testBuild ? 'test-results/dist' : 'dist'
const manifestFile = path.join(output, '.build-manifest.json')
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')
async function files(directory) {
  const result = []
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    const file = path.join(directory, entry.name)
    if (entry.isDirectory()) result.push(...(await files(file)))
    else if (entry.name !== '.build-manifest.json') result.push(file)
  }
  return result.sort()
}
async function inventory(paths) {
  return Object.fromEntries(
    await Promise.all(paths.map(async (file) => [file, digest(await readFile(file))])),
  )
}
const inputs = await inventory([
  ...(await files('src')),
  ...(await files('scripts')),
  'index.html',
  'tsconfig.json',
  'package.json',
  'pnpm-lock.yaml',
  'pnpm-workspace.yaml',
  '../docs/argenlarp-logo.png',
])
const key = digest(
  JSON.stringify({
    inputs,
    node: process.version,
    vite: viteVersion,
    output,
    testHooks: process.env.VITE_ARGENLARP_TEST_HOOKS === '1',
  }),
)
try {
  const previous = JSON.parse(await readFile(manifestFile, 'utf8'))
  if (
    previous.key === key &&
    JSON.stringify(await inventory(await files(output))) === JSON.stringify(previous.outputs)
  ) {
    console.log(
      `Reusing verified ${testBuild ? 'test' : 'production'} frontend output (${key.slice(0, 12)}).`,
    )
    process.exit(0)
  }
} catch {
  /* Missing, invalid or stale artifacts must be generated. */
}
const checked = spawnSync(process.execPath, ['node_modules/typescript/bin/tsc', '--noEmit'], {
  stdio: 'inherit',
})
if (checked.status !== 0) process.exit(checked.status ?? 1)
await build({ build: { outDir: output } })
await writeFile(manifestFile, JSON.stringify({ key, outputs: await inventory(await files(output)) }, null, 2))
