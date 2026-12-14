import assert from 'node:assert/strict'
import test from 'node:test'
import { getLanguage, LAUNCHER_LANGUAGES, setLanguage, t } from '../src/i18n.ts'

test('all launcher languages select safely and preserve unknown product text', () => {
  for (const [code] of LAUNCHER_LANGUAGES) {
    assert.equal(setLanguage(code), code)
    assert.equal(getLanguage(), code)
    assert.equal(t('ArgenLARP'), 'ArgenLARP')
    assert.equal(t('Unknown {0}', 'Córdoba & input'), 'Unknown Córdoba & input')
  }
  assert.equal(setLanguage('unsupported'), 'en')
  assert.equal(t('Settings'), 'Settings')
  setLanguage('zh-CN')
  assert.notEqual(t('Settings'), 'Settings')
  setLanguage('en')
})
