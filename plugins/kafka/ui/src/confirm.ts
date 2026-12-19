import { ref } from 'vue'

export interface ConfirmRequest {
  title: string
  message: string
  detail?: string
  confirmLabel?: string
  cancelLabel?: string
  danger?: boolean
  requireText?: string
  inputPlaceholder?: string
  action: () => Promise<void> | void
}

/** 全局唯一确认请求；由 App 中的 ConfirmDialog 统一渲染。 */
export const confirmRequest = ref<ConfirmRequest | null>(null)

export function askConfirm(request: ConfirmRequest): void {
  confirmRequest.value = request
}

export function closeConfirm(): void {
  confirmRequest.value = null
}
