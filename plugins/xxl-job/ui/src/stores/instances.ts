import { computed, reactive, ref } from 'vue'
import { adminApi } from '../services/admin'
import { recordAudit } from './audit'
import type {
  AdminInstanceView,
  AdminSaveParams,
  AdminTestData,
  AdminTestParams,
  SessionStatusData,
} from '../types'

export const instances = ref<AdminInstanceView[]>([])
export const defaultInstanceId = ref<string | null>(null)
export const activeInstanceId = ref<string | null>(null)
export const instancesLoading = ref(false)
export const instancesError = ref('')
export const instanceNotice = ref('')
export const testConnectionError = ref('')

export function dismissInstanceNotice(): void {
  instanceNotice.value = ''
}
export const instanceBusy = reactive<{ value: string }>({ value: '' })

export const activeInstance = computed(
  () => instances.value.find((i) => i.instance_id === activeInstanceId.value) ?? null,
)

export function errorText(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? '操作失败'}`
  }
  return err instanceof Error ? err.message : String(err)
}

export async function loadInstances(): Promise<void> {
  instancesLoading.value = true
  try {
    const data = await adminApi.list()
    instances.value = data.instances
    defaultInstanceId.value = data.default_instance_id ?? null
    instancesError.value = ''
    if (!activeInstanceId.value || !data.instances.some((i) => i.instance_id === activeInstanceId.value)) {
      activeInstanceId.value =
        data.default_instance_id ?? data.instances[0]?.instance_id ?? null
    }
  } catch (err) {
    instancesError.value = errorText(err)
  } finally {
    instancesLoading.value = false
  }
}

export async function selectInstance(instanceId: string): Promise<void> {
  activeInstanceId.value = instanceId
  instanceNotice.value = ''
  try {
    await refreshStatus(instanceId)
  } catch {
    // 状态刷新失败已在 notices 中展示；切换本身不阻塞。
  }
}

export async function saveInstance(params: AdminSaveParams): Promise<AdminInstanceView | null> {
  instanceBusy.value = 'save'
  instanceNotice.value = ''
  const action = params.instance_id ? 'instance.update' : 'instance.create'
  const fallback = {
    instance_id: params.instance_id ?? '',
    name: params.name,
    base_url: params.base_url,
    is_production: params.is_production ?? false,
  }
  try {
    const data = await adminApi.save(params)
    instanceNotice.value = params.instance_id ? '实例已更新' : '实例已创建'
    void recordAudit({
      instance: data.instance,
      action,
      targetId: data.instance.instance_id,
      targetName: data.instance.name,
      result: 'success',
    })
    await loadInstances()
    activeInstanceId.value = data.instance.instance_id
    return data.instance
  } catch (err) {
    void recordAudit({
      instance: fallback,
      action,
      targetId: params.instance_id ?? '',
      targetName: params.name,
      result: 'failed',
      errorMessage: errorText(err),
    })
    instanceNotice.value = errorText(err)
    throw err
  } finally {
    instanceBusy.value = ''
  }
}

export async function duplicateInstance(instanceId: string): Promise<void> {
  instanceBusy.value = 'duplicate'
  instanceNotice.value = ''
  const source = instances.value.find((item) => item.instance_id === instanceId)
  try {
    const data = await adminApi.duplicate(instanceId)
    instanceNotice.value = `已复制为「${data.instance.name}」`
    void recordAudit({
      instance: data.instance,
      action: 'instance.create',
      targetId: data.instance.instance_id,
      targetName: data.instance.name,
      result: 'success',
    })
    await loadInstances()
    activeInstanceId.value = data.instance.instance_id
  } catch (err) {
    if (source) {
      void recordAudit({
        instance: source,
        action: 'instance.create',
        targetId: '',
        targetName: source.name,
        result: 'failed',
        errorMessage: errorText(err),
      })
    }
    instanceNotice.value = errorText(err)
  } finally {
    instanceBusy.value = ''
  }
}

export async function deleteInstance(instanceId: string): Promise<boolean> {
  instanceBusy.value = 'delete'
  instanceNotice.value = ''
  const existing = instances.value.find((item) => item.instance_id === instanceId) ?? {
    instance_id: instanceId,
    name: instanceId,
    base_url: '',
    is_production: false,
  }
  try {
    const data = await adminApi.remove(instanceId)
    instanceNotice.value = data.session_released
      ? '实例已删除，内存会话已清理'
      : '实例已删除'
    void recordAudit({
      instance: existing,
      action: 'instance.delete',
      targetId: instanceId,
      targetName: existing.name,
      result: 'success',
    })
    if (activeInstanceId.value === instanceId) activeInstanceId.value = null
    await loadInstances()
    return true
  } catch (err) {
    void recordAudit({
      instance: existing,
      action: 'instance.delete',
      targetId: instanceId,
      targetName: existing.name,
      result: 'failed',
      errorMessage: errorText(err),
    })
    instanceNotice.value = errorText(err)
    return false
  } finally {
    instanceBusy.value = ''
  }
}

export async function setDefaultInstance(instanceId: string): Promise<void> {
  instanceBusy.value = 'default'
  instanceNotice.value = ''
  try {
    await adminApi.setDefault(instanceId)
    instanceNotice.value = '已设为默认实例'
    await loadInstances()
  } catch (err) {
    instanceNotice.value = errorText(err)
  } finally {
    instanceBusy.value = ''
  }
}

export async function testConnection(params: AdminTestParams): Promise<AdminTestData | null> {
  instanceBusy.value = 'test'
  testConnectionError.value = ''
  try {
    return await adminApi.test(params)
  } catch (err) {
    testConnectionError.value = errorText(err)
    return null
  } finally {
    instanceBusy.value = ''
  }
}

export async function loginInstance(instanceId: string): Promise<void> {
  instanceBusy.value = 'login'
  instanceNotice.value = ''
  try {
    const data = await adminApi.login(instanceId)
    instanceNotice.value = `登录成功（${data.auth_type === 'sso' ? 'xxl-sso' : '旧版登录'}）`
    await loadInstances()
  } catch (err) {
    instanceNotice.value = errorText(err)
    await loadInstances()
  } finally {
    instanceBusy.value = ''
  }
}

export async function logoutInstance(instanceId: string): Promise<void> {
  instanceBusy.value = 'logout'
  instanceNotice.value = ''
  try {
    await adminApi.logout(instanceId)
    instanceNotice.value = '已登出并清理本地会话'
    await loadInstances()
  } catch (err) {
    instanceNotice.value = errorText(err)
  } finally {
    instanceBusy.value = ''
  }
}

let statusRequestSeq = 0

export async function refreshStatus(instanceId: string): Promise<SessionStatusData | null> {
  const seq = ++statusRequestSeq
  try {
    const data = await adminApi.status(instanceId)
    if (seq !== statusRequestSeq || activeInstanceId.value !== instanceId) return data
    instanceNotice.value = data.session_expired
      ? data.last_error ?? '会话已过期，请重新登录'
      : data.authenticated
        ? ''
        : data.state === 'error'
          ? data.last_error ?? '查询会话状态失败'
          : ''
    await loadInstances()
    if (seq === statusRequestSeq && activeInstanceId.value === instanceId) {
      instancesError.value = ''
    }
    return data
  } catch (err) {
    if (seq !== statusRequestSeq || activeInstanceId.value !== instanceId) return null
    instancesError.value = errorText(err)
    return null
  }
}

export function stateLabel(instance: AdminInstanceView): string {
  switch (instance.state) {
    case 'authenticated':
      return '已登录'
    case 'session_expired':
      return '会话已过期'
    case 'error':
      return '连接异常'
    default:
      return '未登录'
  }
}

export function versionLabel(version: string): string {
  switch (version) {
    case 'auto':
      return '自动识别'
    case '2.3':
    case '2.4':
    case '2.5':
      return `${version}.x（旧版登录）`
    case '3.0':
    case '3.1':
      return `${version}.x（旧版登录）`
    case '3.2':
      return '3.2（xxl-sso）'
    case '3.3':
    case '3.4':
    case '3.5':
      return `${version}（xxl-sso）`
    default:
      return version
  }
}
