import assert from 'node:assert/strict'
import test from 'node:test'
import { presetValues, quickSettings } from '../src/quick-settings.ts'
import type { AppState } from '../src/types.ts'

test('RTX and FSR presets retain the original complete mapped option sets', () => {
  assert.deepEqual(presetValues(true), {
    upscaler: 'dlss',
    upscaler_mode: 'quality',
    frame_generation: '2x',
    frame_generator: 'dlss',
    reflex: 'on',
  })
  assert.deepEqual(presetValues(false), {
    upscaler: 'fsr',
    upscaler_mode: 'quality',
    frame_generation: '2x',
    frame_generator: 'fsr',
  })
})
test('quick settings keep all current choices, share saved state and lock during runtime', () => {
  const s = {
    boot: {
      definitions: [
        { key: 'resolution', choices: ['1280x720'] },
        { key: 'upscaler_mode', choices: ['native', 'quality', 'performance'] },
        { key: 'texture_detail', choices: ['full', '1 level down', '2 levels down'] },
      ],
    },
    config: { launch: { console: 'series-x' }, compatibility: { useMfgUnlocker: '1' } },
    process: { active: false },
    snapshot: {
      values: { frame_rate: '40', upscaler: 'xess', frame_generator: 'xess', frame_generation: '4x' },
    },
    changes: {},
    busy: null,
  } as unknown as AppState
  const html = quickSettings(s)
  assert.match(html, /data-quick="console" data-value="series-x"[^>]*aria-pressed="true"/)
  for (const [key, value] of [
    ['frame_rate', '40'],
    ['upscaler', 'xess'],
    ['frame_generator', 'xess'],
    ['frame_generation', '4x'],
  ]) {
    assert.ok(
      html.includes(`data-quick="${key}" data-value="${value}" data-store="graphics" aria-pressed="true"`),
    )
  }
  assert.match(html, /data-quick-compat="useMfgUnlocker"/)
  assert.match(html, /value="1" selected>On/)
  s.process.active = true
  assert.match(quickSettings(s), /data-quick="console"[^>]* disabled/)
})
test('unset frame generation and MFG remain Auto instead of implying an explicit Off', () => {
  const s = {
    boot: {
      definitions: ['resolution', 'texture_detail', 'upscaler_mode'].map((key) => ({ key, choices: [] })),
    },
    config: { launch: { console: 'default' }, compatibility: {} },
    process: { active: false },
    snapshot: { values: {} },
    changes: {},
    busy: null,
  } as unknown as AppState
  const html = quickSettings(s)
  assert.match(html, /data-quick="frame_generation" data-value="default"[^>]*aria-pressed="true"/)
  assert.match(html, /value="default" selected>Auto \(runtime\)/)
})
