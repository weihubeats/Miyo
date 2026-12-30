import { ref, watch } from 'vue'

const STORAGE_KEY = 'miyo.export.redactSensitive'

function loadExportRedactSensitive(): boolean {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    return raw === null ? true : raw !== 'false'
  } catch {
    return true
  }
}

/** 导出时是否脱敏敏感字段（默认开启，关闭后直接导出明文）。 */
export const exportRedactSensitive = ref(loadExportRedactSensitive())

watch(exportRedactSensitive, (value) => {
  try {
    localStorage.setItem(STORAGE_KEY, String(value))
  } catch {
    // localStorage 不可用时保持内存态
  }
})

export function setExportRedactSensitive(value: boolean): void {
  exportRedactSensitive.value = value
}
