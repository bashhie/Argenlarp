import { readFile, writeFile } from 'node:fs/promises'
import path from 'node:path'
import { createRequire } from 'node:module'
const require = createRequire(new URL('../../launcher/package.json', import.meta.url))
const { chromium } = require('playwright')
const [session, action = 'status'] = process.argv.slice(2)
const connection = JSON.parse(await readFile(path.join(session, 'connection.json'), 'utf8'))
const browser = await chromium.connectOverCDP(connection.endpoint)
const page = browser.contexts()[0].pages()[0]
const invoke = (command, args = {}) => page.evaluate(({ command, args }) => window.__TAURI_INTERNALS__.invoke(command, args), { command, args })
try {
  if (action === 'stop') await invoke('stop_process')
  const status = await invoke('process_status')
  await writeFile(path.join(session, `${action}-${Date.now()}.json`), JSON.stringify(status, null, 2), { flag: 'wx' })
  console.log(JSON.stringify(status))
  if (action === 'close') {
    if (status.active) throw new Error('Stop the owned runtime before closing')
    await invoke('confirm_close', { stop: false })
  }
} finally { await browser.close().catch(() => {}) }
