import { invokeMock } from './mockBackend'
import { isPerfEnabled, recordPerf } from '@/utils/perfMetrics'

export class Resource {
  rid: number
  constructor(rid: number) {
    this.rid = rid
  }
  async close(): Promise<void> {}
}

export class Channel<T = unknown> {
  onmessage: ((message: T) => void) | null = null
  close(): void {}
}

function byteSize(value: unknown): number {
  try {
    return new TextEncoder().encode(JSON.stringify(value) ?? '').length
  } catch {
    return 0
  }
}

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const payload = args ?? {}
  const requestBytes = isPerfEnabled() ? byteSize(payload) : 0
  const result = await invokeMock<T>(cmd, payload)
  if (isPerfEnabled()) {
    const total = requestBytes + byteSize(result)
    recordPerf(
      'ipc.payload_bytes',
      total,
      { count: 1, bytes: total, ipcBytes: total },
      'bytes',
    )
  }
  return result
}

export function isTauri(): boolean {
  return false
}

export function convertFileSrc(filePath: string): string {
  return filePath
}
