import assert from 'node:assert/strict'
import test from 'node:test'
import { frontendSession } from '../src/session.ts'

test('failed initialization releases partial listeners, repeated failures remain catchable, and recovery delivers one event', async () => {
  const session = frontendSession()
  const events = new Set<() => void>()
  let delivered = 0
  const initialize = async (own: (unlisten: () => void) => void) => {
    const callback = () => delivered++
    events.add(callback)
    own(() => events.delete(callback))
  }
  for (let attempt = 0; attempt < 2; attempt++) {
    await assert.rejects(
      session.start(async (own) => {
        await initialize(own)
        throw new Error('IPC registration failed')
      }),
      /IPC registration failed/,
    )
    assert.equal(events.size, 0)
  }
  await session.start(initialize)
  await session.start(initialize)
  assert.equal(events.size, 1)
  for (const event of events) event()
  assert.equal(delivered, 1)
  session.dispose()
  assert.equal(events.size, 0)
})

test('concurrent retries share initialization and retain one subscription', async () => {
  const session = frontendSession()
  let count = 0
  let finish!: () => void
  const waiting = new Promise<void>((resolve) => {
    finish = resolve
  })
  const first = session.start(async () => {
    count++
    await waiting
  })
  const second = session.start(async () => {
    count++
  })
  assert.equal(first, second)
  finish()
  await first
  assert.equal(count, 1)
})
