import assert from 'node:assert/strict'
import test from 'node:test'
import { runtimePage } from '../src/runtime-page.ts'
import type { AppState } from '../src/types.ts'

test('runtime screen exposes catalog-specific verification, unsupported status and reversible backup controls', () => {
  const html = runtimePage({
    config: { paths: { larpExe: 'C:/runtime/argenlarp.exe' } },
    packages: [
      {
        id: 'dlss',
        title: 'DLSS',
        detail: 'Upscaler',
        folder: 'dlss',
        status: 'Installed',
        missing: [],
        mismatched: ['nvngx_dlss.dll'],
        compatible: true,
        compatibility: 'Hardware dependent.',
      },
      {
        id: 'dlss-rr',
        title: 'Ray Reconstruction',
        detail: 'Not integrated',
        folder: 'dlss',
        status: 'Missing',
        missing: ['nvngx_dlssd.dll'],
        mismatched: [],
        compatible: false,
        compatibility: 'BLOCKED: No RR hook.',
      },
    ],
    backups: [{ id: 'txn-test', files: ['dlss/nvngx_dlss.dll'] }],
    busy: null,
    process: { active: false },
  } as unknown as AppState)
  assert.match(html, /Different installed version: nvngx_dlss\.dll/)
  assert.match(html, /BLOCKED: No RR hook/)
  assert.match(html, /data-restore-runtime="txn-test"/)
  assert.match(html, /dlss\/nvngx_dlss\.dll/)
  assert.match(html, /Other packages stay optional/)
})
