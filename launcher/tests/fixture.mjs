import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFile, link, mkdir, readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'

const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')
export async function runtimeFixture(destination) {
  const compiler = spawnSync('rustc', ['--version'], { encoding: 'utf8' })
  assert.equal(compiler.status, 0)
  const key = digest(
    Buffer.concat([
      await readFile('tests/runtime-fixture.rs'),
      Buffer.from(`${compiler.stdout}:debuginfo=0`),
    ]),
  )
  const cached = path.resolve('test-results/fixtures', `${key}.exe`)
  let valid = false
  try {
    valid = digest(await readFile(cached)) === (await readFile(`${cached}.sha256`, 'utf8'))
  } catch {}
  if (!valid) {
    await mkdir(path.dirname(cached), { recursive: true })
    const compiled = spawnSync('rustc', ['tests/runtime-fixture.rs', '-C', 'debuginfo=0', '-o', cached], {
      encoding: 'utf8',
    })
    assert.equal(compiled.status, 0, compiled.stderr)
    await writeFile(`${cached}.sha256`, digest(await readFile(cached)))
  }
  try {
    await link(cached, destination)
  } catch (error) {
    if (!['EXDEV', 'EPERM', 'ENOTSUP'].includes(error.code)) throw error
    await copyFile(cached, destination)
  }
  console.log(`${valid ? 'Reused' : 'Generated'} verified synthetic fixture ${key.slice(0, 12)}`)
}
