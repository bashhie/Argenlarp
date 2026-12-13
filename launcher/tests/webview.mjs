// Actual WebView2/CDP transport; no mocked IPC or synthetic success paths.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { createServer } from 'node:net'
import path from 'node:path'
import { chromium } from 'playwright'

const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
async function unusedPort() {
  const server = createServer()
  await new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(0, '127.0.0.1', resolve)
  })
  const port = server.address().port
  await new Promise((resolve) => server.close(resolve))
  return port
}
async function bounded(promise, milliseconds, description) {
  let timer
  try {
    return await Promise.race([
      promise,
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error(description)), milliseconds)
      }),
    ])
  } finally {
    clearTimeout(timer)
  }
}
export async function launchWebview(exe, home, extraEnv = {}) {
  assert.ok(path.isAbsolute(exe) && path.isAbsolute(home))
  const port = await unusedPort()
  const child = spawn(exe, [], {
    env: {
      ...process.env,
      ARGENLARP_LAUNCHER_HOME: home,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${port} --remote-debugging-address=127.0.0.1`,
      ...extraEnv,
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  })
  let stderr = '',
    spawnError,
    browser
  child.stderr.on('data', (data) => {
    stderr = (stderr + data).slice(-8192)
  })
  child.on('error', (error) => {
    spawnError = error
  })
  const exited = new Promise((resolve) => child.once('exit', (code) => resolve(code)))
  try {
    let endpoint
    const deadline = Date.now() + 60000
    while (Date.now() < deadline) {
      if (spawnError) throw spawnError
      if (child.exitCode !== null) {
        const error = new Error(`Launcher initialization exited ${child.exitCode}: ${stderr}`)
        error.exitCode = child.exitCode
        throw error
      }
      try {
        const response = await fetch(`http://127.0.0.1:${port}/json/version`, {
          signal: AbortSignal.timeout(1000),
        })
        if (response.ok) {
          endpoint = await response.json()
          break
        }
      } catch {}
      await delay(100)
    }
    assert.ok(endpoint, `WebView2 endpoint did not initialize: ${stderr}`)
    browser = await chromium.connectOverCDP(endpoint.webSocketDebuggerUrl)
    const context = browser.contexts()[0]
    const page = context.pages()[0] ?? (await context.waitForEvent('page'))
    await page.waitForSelector('nav', { state: 'attached', timeout: 60000 })
    await page.waitForFunction(() => document.querySelector('#app')?.getAttribute('aria-busy') === 'false')
    assert.equal(
      path.resolve(
        await page.evaluate(async () => (await window.__TAURI_INTERNALS__.invoke('bootstrap')).configPath),
      ),
      path.join(home, 'launcher-config.json'),
    )
    const inspector = await browser.newBrowserCDPSession()
    const { processInfo } = await inspector.send('SystemInfo.getProcessInfo')
    await inspector.detach()
    const ownedPids = processInfo.map((process) => process.id)
    return {
      child,
      browser,
      page,
      ownedPids,
      endpoint: endpoint.webSocketDebuggerUrl,
      async close() {
        await page
          .evaluate(() => window.__TAURI_INTERNALS__.invoke('confirm_close', { stop: false }))
          .catch(() => {})
        assert.equal(await bounded(exited, 15000, 'Launcher shutdown timed out'), 0)
        await browser.close().catch(() => {})
        const deadline = Date.now() + 15000
        let remaining
        do {
          remaining = ownedPids.filter((pid) => {
            try {
              process.kill(pid, 0)
              return true
            } catch {
              return false
            }
          })
          if (remaining.length) await delay(100)
        } while (remaining.length && Date.now() < deadline)
        assert.deepEqual(remaining, [], 'WebView2 processes must release the profile before restarting')
      },
    }
  } catch (error) {
    await browser?.close().catch(() => {})
    if (child.exitCode === null) child.kill()
    throw error
  }
}
