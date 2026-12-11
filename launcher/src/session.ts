// Own event subscriptions across failed/retried frontend initialization.
export function frontendSession() {
  const listeners: (() => void)[] = []
  let pending: Promise<void> | undefined
  const dispose = () => {
    for (const unlisten of listeners.splice(0)) unlisten()
  }
  return {
    dispose,
    start(initialize: (own: (unlisten: () => void) => void) => Promise<void>): Promise<void> {
      if (pending) return pending
      dispose()
      pending = initialize((unlisten) => listeners.push(unlisten))
        .catch((error) => {
          dispose()
          throw error
        })
        .finally(() => {
          pending = undefined
        })
      return pending
    },
  }
}
