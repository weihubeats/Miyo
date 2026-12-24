import { nextTick, onBeforeUnmount, watch, type Ref } from 'vue'

const dialogStack: symbol[] = []

/**
 * 统一弹窗的 Esc 关闭与焦点管理：
 * - 仅最上层弹窗响应 Esc，避免嵌套弹窗同时关闭；
 * - 打开时把焦点移到弹窗内首个可编辑控件，关闭后归还触发元素；
 * - 弹窗关闭或组件卸载时移除监听，避免残留全局事件。
 */
export function useDialog(
  open: Ref<boolean>,
  close: () => void,
  container?: Ref<HTMLElement | null>,
): void {
  if (typeof window === 'undefined') return
  const token = Symbol('dialog')
  let previousFocus: HTMLElement | null = null

  function onKeydown(event: KeyboardEvent): void {
    if (event.key !== 'Escape') return
    if (dialogStack[dialogStack.length - 1] !== token) return
    event.preventDefault()
    event.stopPropagation()
    close()
  }

  function detach(): void {
    const index = dialogStack.indexOf(token)
    if (index >= 0) dialogStack.splice(index, 1)
    window.removeEventListener('keydown', onKeydown)
  }

  watch(
    open,
    async (value) => {
      if (value) {
        previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null
        if (!dialogStack.includes(token)) dialogStack.push(token)
        window.addEventListener('keydown', onKeydown)
        await nextTick()
        const root = container?.value
        if (!root) return
        const target =
          root.querySelector<HTMLElement>(
            'input:not([disabled]), select:not([disabled]), textarea:not([disabled])',
          ) ??
          root.querySelector<HTMLElement>('button:not([disabled])') ??
          root
        target.focus()
      } else {
        detach()
        previousFocus?.focus()
        previousFocus = null
      }
    },
    { immediate: true },
  )

  onBeforeUnmount(detach)
}
