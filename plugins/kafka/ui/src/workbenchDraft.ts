/**
 * 消息生产表单草稿 Store。
 *
 * 插件未引入 Pinia，沿用现有 reactive store 模式；将表单草稿独立于组件实例，
 * 分屏切换、Tab 切换或组件重建后仍可恢复。
 */
import { reactive, ref } from 'vue'
import type { MessageFormat, ProduceHeader } from './produce'

export interface ProduceDraft {
  topic: string
  format: MessageFormat
  key: string
  value: string
  headers: ProduceHeader[]
  partition: string
  timeout_ms: number
}

export const produceDraft = reactive<ProduceDraft>({
  topic: '',
  format: 'json',
  key: '',
  value: '',
  headers: [],
  partition: '',
  timeout_ms: 10_000,
})

/** 外部（如消息回放/复制）写入草稿时递增，供已挂载的 Producer 重新加载表单。 */
export const produceDraftSeq = ref(0)

export function applyProduceDraft(next: Partial<ProduceDraft>): void {
  Object.assign(produceDraft, next)
  produceDraftSeq.value += 1
}
