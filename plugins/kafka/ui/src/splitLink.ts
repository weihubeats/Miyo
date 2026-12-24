/**
 * 生产 / 消费分屏联调信号。
 *
 * ProduceSection 发送成功后写入最近一条成功消息的元信息；ConsumeSection
 * 订阅该信号，在消息流中匹配并高亮最新到达的对应消息。
 */
import { reactive } from 'vue'

export interface ProducedSignal {
  token: number
  topic: string
  partition: number | null
  offset: number | null
  key: string
  timestampMs: number
}

export const splitLink = reactive<{
  lastProduced: ProducedSignal | null
}>({
  lastProduced: null,
})

let signalSeq = 0

export function publishProducedMessage(input: {
  topic: string
  partition?: number | null
  offset?: number | null
  key?: string
  timestampMs?: number | null
}): void {
  if (!input.topic) return
  signalSeq += 1
  splitLink.lastProduced = {
    token: signalSeq,
    topic: input.topic,
    partition: input.partition ?? null,
    offset: input.offset ?? null,
    key: input.key ?? '',
    timestampMs: input.timestampMs ?? Date.now(),
  }
}
