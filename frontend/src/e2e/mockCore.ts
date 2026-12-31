import { invokeMock } from './mockBackend'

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

export async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return invokeMock<T>(cmd, args ?? {})
}

export function isTauri(): boolean {
  return false
}

export function convertFileSrc(filePath: string): string {
  return filePath
}
