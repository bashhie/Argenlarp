import assert from 'node:assert/strict'
import test from 'node:test'
import { accentInk } from '../src/palette.ts'
import { shortcutChord, shortcutConflict } from '../src/shortcuts.ts'
import type { AppState } from '../src/types.ts'
import { profilesPage, savesPage, setupPage, storagePanel, updatesPage } from '../src/workspace-pages.ts'

test('shortcut capture ignores unmodified typing and normalizes physical keys', () => {
  const event = { code: 'KeyP', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false }
  assert.equal(shortcutChord(event), null)
  assert.equal(shortcutChord({ ...event, ctrlKey: true }), 'Ctrl+P')
  assert.equal(shortcutChord({ ...event, code: 'Comma', ctrlKey: true, shiftKey: true }), 'Ctrl+Shift+Comma')
  assert.equal(shortcutChord({ ...event, code: 'Digit7', altKey: true }), 'Alt+7')
  assert.equal(shortcutChord({ ...event, ctrlKey: true, metaKey: true }), null)
  assert.equal(shortcutConflict({ Play: 'Ctrl+P', Graphics: 'Alt+3' }, 'Graphics', 'Ctrl+P'), 'Play')
  assert.equal(shortcutConflict({ Play: 'Ctrl+P' }, 'Play', 'Ctrl+P'), undefined)
})
test('custom accents choose readable text for both luminance extremes', () => {
  assert.equal(accentInk('#ffffff'), '#000000')
  assert.equal(accentInk('#000000'), '#ffffff')
  assert.equal(accentInk('#8dcff1'), '#000000')
})
test('release notes and profile labels are escaped and packages without hashes cannot download', () => {
  const state = {
    boot: { appVersion: '1.0.0' },
    config: { graphicsProfiles: [{ id: 'test', name: '<script>bad</script>', values: {} }] },
    process: { active: false },
    busy: null,
    releases: [
      {
        id: 1,
        tag: 'v1',
        name: 'Release',
        notes: '<img onerror="bad">',
        published: '',
        prerelease: false,
        assets: [{ id: 2, name: 'ArgenLARP.zip', bytes: 42, sha256: null }],
      },
    ],
  } as unknown as AppState
  assert.ok(profilesPage(state).includes('&lt;script&gt;bad&lt;/script&gt;'))
  const html = updatesPage(state)
  assert.ok(!html.includes('<img onerror='))
  assert.match(html, /data-download-update="2" disabled/)
  assert.match(setupPage(state), /Run PC Setup/)
  assert.ok(!setupPage(state).includes('All reported checks are OK'))
})

test('storage view distinguishes an empty cache from a missing one and escapes selected library paths', () => {
  const state = {
    diagnostics: {
      caches: [
        {
          label: 'Shaders',
          path: 'D:/<cache>',
          source: 'Runtime default',
          sample: { exists: true, sampledBytes: 0, sampledFiles: 0, truncated: false },
        },
        {
          label: 'Pipeline cache',
          path: 'D:/pso',
          source: 'Runtime settings.ini',
          sample: { exists: false, sampledBytes: 0, sampledFiles: 0, truncated: false },
        },
      ],
      components: [
        { name: 'SDL3', path: 'D:/<external>/SDL3.dll', present: true, overridden: true, version: '3.4.2' },
      ],
    },
  } as unknown as AppState
  const html = storagePanel(state)
  assert.match(html, /0 B/)
  assert.match(html, /Not created/)
  assert.match(html, /Runtime settings.ini/)
  assert.match(html, /Selected folder override/)
  assert.match(html, /3\.4\.2/)
  assert.ok(html.includes('&lt;external&gt;'))
  assert.ok(!html.includes('D:/<cache>'))
})

test('save inventory shows installed containers, destination and pending recovery safely', () => {
  const state = {
    process: { active: false },
    busy: null,
    saves: {
      titleId: '7952987A',
      destination: 'D:/José/<saves>',
      files: [{ path: 'manifest', bytes: 42 }],
      containers: ['slot<script>'],
      recoveryRequired: true,
    },
  } as unknown as AppState
  const html = savesPage(state)
  assert.ok(html.includes('1 files · 1 containers'))
  assert.ok(html.includes('D:/José/&lt;saves&gt;'))
  assert.ok(html.includes('slot&lt;script&gt;'))
  assert.ok(html.includes('interrupted import needs recovery'))
  assert.ok(html.includes('data-action="import-save-folder"'))
  state.process.active = true
  assert.match(savesPage(state), /data-action="import-saves" disabled/)
})
