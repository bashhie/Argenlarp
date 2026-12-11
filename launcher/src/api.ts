import { invoke } from '@tauri-apps/api/core'
import { type EventCallback, type EventName, listen as nativeListen } from '@tauri-apps/api/event'

export async function listen<T>(event: EventName, callback: EventCallback<T>) {
  return nativeListen<T>(event, (payload) => {
    if (import.meta.env.VITE_ARGENLARP_TEST_HOOKS === '1') {
      window.__ARGENLARP_TEST_HOOKS__?.events?.push(event)
    }
    callback(payload)
  })
}
export async function api<T = unknown>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    if (import.meta.env.VITE_ARGENLARP_TEST_HOOKS === '1') {
      window.__ARGENLARP_TEST_HOOKS__?.calls.push({ command, args: structuredClone(args ?? {}) })
      if (window.__ARGENLARP_TEST_HOOKS__?.failCommands?.[0] === command) {
        window.__ARGENLARP_TEST_HOOKS__.failCommands.shift()
        throw new Error(`Injected frontend failure: ${command}`)
      }
    }
    return await invoke<T>(command, args)
  } catch (error) {
    const message =
      typeof error === 'object' && error && 'message' in error ? String(error.message) : String(error)
    throw new Error(message)
  }
}
