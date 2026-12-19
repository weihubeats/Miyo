import { reactive } from 'vue'

export interface ConsumeRuntimeStatus {
  taskId: string
  state: string
  topic: string
  offsetMode: string
  groupId: string
  consumed: number
  batches: number
  elapsedMs: number
  error: string
  active: boolean
  paused: boolean
}

export const consumeStatus = reactive<ConsumeRuntimeStatus>({
  taskId: '',
  state: 'idle',
  topic: '',
  offsetMode: '',
  groupId: '',
  consumed: 0,
  batches: 0,
  elapsedMs: 0,
  error: '',
  active: false,
  paused: false,
})

export function resetConsumeStatus(): void {
  Object.assign(consumeStatus, {
    taskId: '',
    state: 'idle',
    topic: '',
    offsetMode: '',
    groupId: '',
    consumed: 0,
    batches: 0,
    elapsedMs: 0,
    error: '',
    active: false,
    paused: false,
  })
}
