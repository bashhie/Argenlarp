import assert from 'node:assert/strict'
import test from 'node:test'
import { feedbackKeyframes } from '../src/setting-feedback.ts'

test('successful setting feedback uses a repeatable confirmation animation', () => {
  assert.deepEqual(feedbackKeyframes(false), [
    { opacity: 0, transform: 'scale(0.97)' },
    { opacity: 1, transform: 'scale(1)' },
  ])
  assert.deepEqual(feedbackKeyframes(true), [{ opacity: 0.6 }, { opacity: 1 }])
})
