type Handler = (event: { event: string; payload: unknown; id: number }) => void

const listeners = new Map<string, Map<number, Handler>>()
let nextId = 1

export async function listen<T>(
  event: string,
  handler: (payload: { event: string; payload: T; id: number }) => void,
): Promise<() => void> {
  const id = nextId++
  const map = listeners.get(event) ?? new Map()
  map.set(id, handler as Handler)
  listeners.set(event, map)
  return () => {
    map.delete(id)
    if (map.size === 0) listeners.delete(event)
  }
}

export async function once<T>(
  event: string,
  handler: (payload: { event: string; payload: T; id: number }) => void,
): Promise<() => void> {
  let unlisten: (() => void) | null = null
  unlisten = await listen<T>(event, (e) => {
    unlisten?.()
    handler(e)
  })
  return unlisten
}

export async function emit(event: string, payload?: unknown): Promise<void> {
  emitSync(event, payload)
}

export async function emitTo(_target: unknown, event: string, payload?: unknown): Promise<void> {
  emitSync(event, payload)
}

export function emitSync(event: string, payload?: unknown): void {
  const map = listeners.get(event)
  if (!map) return
  for (const handler of [...map.values()]) {
    handler({ event, payload, id: 0 })
  }
}

export function listenerCount(event: string): number {
  return listeners.get(event)?.size ?? 0
}

export function resetMockEvents(): void {
  listeners.clear()
}

if (typeof window !== 'undefined') {
  ;(window as unknown as { __MIYO_E2E_EVENTS__?: unknown }).__MIYO_E2E_EVENTS__ = {
    emit: emitSync,
    listenerCount,
    reset: resetMockEvents,
  }
}
