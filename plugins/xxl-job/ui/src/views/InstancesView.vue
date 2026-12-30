<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import AppIcon from '../components/AppIcon.vue'
import AppSelect from '../components/AppSelect.vue'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import PageHeader from '../components/PageHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import {
  activeInstance,
  deleteInstance,
  dismissInstanceNotice,
  duplicateInstance,
  errorText,
  instanceBusy,
  instanceNotice,
  instances,
  instancesError,
  instancesLoading,
  loadInstances,
  loginInstance,
  logoutInstance,
  refreshStatus,
  saveInstance,
  selectInstance,
  setDefaultInstance,
  stateLabel,
  testConnection,
  testConnectionError,
  versionLabel,
} from '../stores/instances'
import type {
  AdminInstanceView,
  AdminSaveParams,
  AdminTestParams,
  InstanceEnvironment,
} from '../types'

interface InstanceForm {
  instance_id: string
  name: string
  base_url: string
  username: string
  password: string
  xxl_job_version: string
  timeout_ms: number
  verify_tls: boolean
  ca_cert: string
  is_default: boolean
  environment: InstanceEnvironment
}

type FieldKey = 'name' | 'base_url' | 'username' | 'password' | 'timeout_ms'

interface TestResult {
  tone: 'success' | 'error'
  text: string
}

const emptyForm = (): InstanceForm => ({
  instance_id: '',
  name: '',
  base_url: 'http://127.0.0.1:8080/xxl-job-admin',
  username: '',
  password: '',
  xxl_job_version: 'auto',
  timeout_ms: 5000,
  verify_tls: true,
  ca_cert: '',
  is_default: false,
  environment: '',
})

const form = reactive<InstanceForm>(emptyForm())
const editorMode = ref<'closed' | 'create' | 'edit'>('closed')
const initialSnapshot = ref('')
const showAllErrors = ref(false)
const touched = reactive<Record<FieldKey, boolean>>({
  name: false,
  base_url: false,
  username: false,
  password: false,
  timeout_ms: false,
})
const formError = ref('')
const testResult = ref<TestResult | null>(null)
const deleteTarget = ref<AdminInstanceView | null>(null)
const showDeleteConfirm = ref(false)
const showDiscardConfirm = ref(false)
const moreOpen = ref(false)
const moreMenuRef = ref<HTMLElement | null>(null)
const selectingId = ref<string | null>(null)
const statusRefreshing = ref(false)
const searchQuery = ref('')
const testFeedback = ref<{ tone: 'success' | 'error'; text: string } | null>(null)
let testFeedbackTimer: ReturnType<typeof setTimeout> | null = null
let instanceNoticeTimer: ReturnType<typeof setTimeout> | null = null
const dismissedInlineError = ref('')

const versionOptions = [
  { value: 'auto', label: '自动识别' },
  { value: '2.3', label: '2.3.x（旧版登录）' },
  { value: '2.4', label: '2.4.x（旧版登录）' },
  { value: '2.5', label: '2.5.x（旧版登录）' },
  { value: '3.0', label: '3.0.x（旧版登录）' },
  { value: '3.1', label: '3.1.x（旧版登录）' },
  { value: '3.2', label: '3.2（xxl-sso）' },
  { value: '3.3', label: '3.3（xxl-sso）' },
  { value: '3.4', label: '3.4（xxl-sso）' },
  { value: '3.5', label: '3.5+（xxl-sso）' },
]

function environmentTone(value: string): 'development' | 'testing' | 'staging' | 'production' | 'custom' {
  const text = value.trim().toLowerCase()
  if (!text) return 'custom'
  if (/生产|prod|live/.test(text)) return 'production'
  if (/预发|灰度|stag|gray|grey|pre|canary/.test(text)) return 'staging'
  if (/测试|test|uat|qa/.test(text)) return 'testing'
  if (/开发|dev|local/.test(text)) return 'development'
  return 'custom'
}

const busy = computed(() => Boolean(instanceBusy.value))
const testing = computed(() => instanceBusy.value === 'test')

const instanceNoticeClass = computed(() => {
  const message = instanceNotice.value
  if (/失败|错误|异常|不存在|未找到|请先|必须|无法|超时|过期/.test(message)) return 'notice--danger'
  if (/成功|已|有效/.test(message)) return 'notice--success'
  return 'notice--info'
})

const instanceNoticeTone = computed(() => {
  if (instanceNoticeClass.value === 'notice--danger') return 'danger'
  if (instanceNoticeClass.value === 'notice--success') return 'success'
  return 'info'
})

const inlineErrorKey = computed(() =>
  activeInstance.value?.last_error
    ? `${activeInstance.value.instance_id}:${activeInstance.value.last_error}`
    : '',
)

const showInlineError = computed(
  () =>
    Boolean(inlineErrorKey.value) &&
    !activeInstance.value?.session_expired &&
    inlineErrorKey.value !== dismissedInlineError.value,
)

function dismissInlineError(): void {
  dismissedInlineError.value = inlineErrorKey.value
}

function clearInstanceNoticeTimer(): void {
  if (instanceNoticeTimer) {
    clearTimeout(instanceNoticeTimer)
    instanceNoticeTimer = null
  }
}

watch(instanceNotice, (message) => {
  clearInstanceNoticeTimer()
  if (!message) return
  const delay = instanceNoticeTone.value === 'danger' ? 9000 : 4500
  instanceNoticeTimer = setTimeout(() => {
    dismissInstanceNotice()
    instanceNoticeTimer = null
  }, delay)
})

watch(
  () => activeInstance.value?.instance_id,
  () => {
    testFeedback.value = null
    if (testFeedbackTimer) {
      clearTimeout(testFeedbackTimer)
      testFeedbackTimer = null
    }
  },
)

const authenticatedCount = computed(() => instances.value.filter((item) => item.authenticated).length)
const unauthenticatedCount = computed(() => instances.value.length - authenticatedCount.value)

const filteredInstances = computed(() => {
  const keyword = searchQuery.value.trim().toLowerCase()
  if (!keyword) return instances.value
  return instances.value.filter((instance) => {
    const env = environmentInfo(instance)
    return [
      instance.name,
      instance.base_url,
      instance.username,
      versionLabel(instance.xxl_job_version),
      stateLabel(instance),
      env.label,
    ]
      .join(' ')
      .toLowerCase()
      .includes(keyword)
  })
})

const fieldErrors = computed<Partial<Record<FieldKey, string>>>(() => {
  const errors: Partial<Record<FieldKey, string>> = {}
  const name = form.name.trim()
  if (!name) errors.name = '请填写实例名称'
  else if (name.length > 64) errors.name = '实例名称不能超过 64 个字符'

  const baseUrl = form.base_url.trim()
  if (!baseUrl) {
    errors.base_url = '请填写 Admin 地址'
  } else {
    try {
      const parsed = new URL(baseUrl)
      if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
        errors.base_url = '地址仅支持 http / https'
      }
    } catch {
      errors.base_url = '请输入有效的 http / https 地址'
    }
  }

  if (!form.username.trim()) errors.username = '请填写用户名'
  if (editorMode.value === 'create' && !form.password) errors.password = '新增实例请填写密码'

  const timeout = Number(form.timeout_ms)
  if (!Number.isFinite(timeout) || timeout < 1000 || timeout > 15000) {
    errors.timeout_ms = '请输入 1000-15000 之间的超时时间'
  }
  return errors
})

const isDirty = computed(
  () => editorMode.value !== 'closed' && JSON.stringify(form) !== initialSnapshot.value,
)

function environmentInfo(instance: AdminInstanceView): {
  key: 'development' | 'testing' | 'staging' | 'production' | 'custom'
  label: string
} {
  const label = instance.environment?.trim()
  if (label) return { key: environmentTone(label), label }
  if (instance.is_production) return { key: 'production', label: '生产' }
  return { key: 'custom', label: '未设置' }
}

function authLabel(instance: AdminInstanceView): string {
  if (instance.auth_type === 'sso') return 'xxl-sso'
  if (instance.auth_type === 'legacy') return '旧版登录'
  return '未识别'
}

function fieldError(key: FieldKey): string {
  if (!showAllErrors.value && !touched[key]) return ''
  return fieldErrors.value[key] ?? ''
}

function markTouched(key: FieldKey): void {
  touched[key] = true
}

function resetTouched(): void {
  touched.name = false
  touched.base_url = false
  touched.username = false
  touched.password = false
  touched.timeout_ms = false
}

function forceCloseEditor(): void {
  editorMode.value = 'closed'
  formError.value = ''
  testResult.value = null
  showAllErrors.value = false
  showDiscardConfirm.value = false
  resetTouched()
}

function openCreate(): void {
  if (busy.value) return
  Object.assign(form, emptyForm())
  if (instances.value.length === 0) form.is_default = true
  showAllErrors.value = false
  resetTouched()
  formError.value = ''
  testResult.value = null
  instanceNotice.value = ''
  editorMode.value = 'create'
  initialSnapshot.value = JSON.stringify(form)
}

function openEdit(instance: AdminInstanceView): void {
  if (busy.value) return
  Object.assign(form, {
    instance_id: instance.instance_id,
    name: instance.name,
    base_url: instance.base_url,
    username: instance.username,
    password: '',
    xxl_job_version: instance.xxl_job_version,
    timeout_ms: instance.timeout_ms,
    verify_tls: instance.https?.verify_tls ?? true,
    ca_cert: instance.https?.ca_cert ?? '',
    is_default: instance.is_default,
    environment: instance.environment ?? (instance.is_production ? '生产' : ''),
  })
  showAllErrors.value = false
  resetTouched()
  formError.value = ''
  testResult.value = null
  instanceNotice.value = ''
  moreOpen.value = false
  editorMode.value = 'edit'
  initialSnapshot.value = JSON.stringify(form)
}

function requestCloseEditor(): void {
  if (editorMode.value === 'closed' || busy.value) return
  if (isDirty.value) {
    showDiscardConfirm.value = true
    return
  }
  forceCloseEditor()
}

function buildSaveParams(): AdminSaveParams {
  const params: AdminSaveParams = {
    name: form.name.trim(),
    base_url: form.base_url.trim(),
    username: form.username.trim(),
    xxl_job_version: form.xxl_job_version,
    timeout_ms: Number(form.timeout_ms),
    https: {
      verify_tls: form.verify_tls,
      ...(form.ca_cert.trim() ? { ca_cert: form.ca_cert.trim() } : {}),
    },
    is_default: form.is_default,
    environment: form.environment.trim(),
    is_production: environmentTone(form.environment) === 'production',
  }
  if (form.instance_id) params.instance_id = form.instance_id
  if (form.password) params.password = form.password
  return params
}

function buildTestParams(): AdminTestParams {
  const params: AdminTestParams = {
    base_url: form.base_url.trim(),
    username: form.username.trim(),
    xxl_job_version: form.xxl_job_version,
    timeout_ms: Number(form.timeout_ms),
    https: {
      verify_tls: form.verify_tls,
      ...(form.ca_cert.trim() ? { ca_cert: form.ca_cert.trim() } : {}),
    },
  }
  if (form.instance_id) params.instance_id = form.instance_id
  if (form.password) params.password = form.password
  return params
}

async function onSave(): Promise<void> {
  if (busy.value) return
  formError.value = ''
  showAllErrors.value = true
  if (Object.keys(fieldErrors.value).length > 0) {
    formError.value = '请先修正表单中的错误'
    return
  }
  try {
    await saveInstance(buildSaveParams())
    forceCloseEditor()
  } catch (err) {
    formError.value = errorText(err)
  }
}

async function onTest(): Promise<void> {
  if (busy.value) return
  testResult.value = null
  formError.value = ''
  const errors = fieldErrors.value
  if (errors.base_url || errors.username || errors.password || errors.timeout_ms) {
    touched.base_url = true
    touched.username = true
    touched.password = true
    touched.timeout_ms = true
    testResult.value = { tone: 'error', text: errors.base_url ?? errors.username ?? errors.password ?? errors.timeout_ms ?? '请检查连接参数' }
    return
  }
  const data = await testConnection(buildTestParams())
  if (data) {
    testResult.value = {
      tone: 'success',
      text: `测试连接成功（认证方式：${data.auth_type === 'sso' ? 'xxl-sso' : '旧版登录'}）`,
    }
  } else {
    testResult.value = { tone: 'error', text: testConnectionError.value || '测试连接失败' }
  }
}

function askDelete(instance: AdminInstanceView): void {
  moreOpen.value = false
  deleteTarget.value = instance
  showDeleteConfirm.value = true
}

async function confirmDelete(): Promise<void> {
  if (!deleteTarget.value || busy.value) return
  const targetId = deleteTarget.value.instance_id
  const ok = await deleteInstance(targetId)
  if (ok) {
    showDeleteConfirm.value = false
    deleteTarget.value = null
    if (editorMode.value !== 'closed' && form.instance_id === targetId) {
      forceCloseEditor()
    }
  }
}

async function onSelect(instance: AdminInstanceView): Promise<void> {
  if (instance.instance_id === activeInstance.value?.instance_id) return
  moreOpen.value = false
  selectingId.value = instance.instance_id
  try {
    await selectInstance(instance.instance_id)
  } finally {
    if (selectingId.value === instance.instance_id) selectingId.value = null
  }
}

async function onLogin(): Promise<void> {
  if (!activeInstance.value || busy.value) return
  await loginInstance(activeInstance.value.instance_id)
}

async function onLogout(): Promise<void> {
  if (!activeInstance.value || busy.value) return
  moreOpen.value = false
  await logoutInstance(activeInstance.value.instance_id)
}

async function onRefreshStatus(): Promise<void> {
  if (!activeInstance.value || busy.value || statusRefreshing.value) return
  statusRefreshing.value = true
  try {
    await refreshStatus(activeInstance.value.instance_id)
  } finally {
    statusRefreshing.value = false
  }
}

async function onTestActive(): Promise<void> {
  const instance = activeInstance.value
  if (!instance || busy.value) return
  const data = await testConnection({
    instance_id: instance.instance_id,
    base_url: instance.base_url,
    username: instance.username,
    xxl_job_version: instance.xxl_job_version,
    timeout_ms: instance.timeout_ms,
    https: {
      verify_tls: instance.https?.verify_tls ?? true,
      ...(instance.https?.ca_cert ? { ca_cert: instance.https.ca_cert } : {}),
    },
  })
  testFeedback.value = data
    ? { tone: 'success', text: `测试连接成功（认证方式：${data.auth_type === 'sso' ? 'xxl-sso' : '旧版登录'}）` }
    : { tone: 'error', text: testConnectionError.value || '测试连接失败' }
  if (testFeedbackTimer) clearTimeout(testFeedbackTimer)
  testFeedbackTimer = setTimeout(() => {
    testFeedback.value = null
    testFeedbackTimer = null
  }, 6000)
}

async function onDuplicate(instance: AdminInstanceView): Promise<void> {
  if (busy.value) return
  moreOpen.value = false
  await duplicateInstance(instance.instance_id)
}

async function onSetDefault(instance: AdminInstanceView): Promise<void> {
  if (busy.value) return
  moreOpen.value = false
  await setDefaultInstance(instance.instance_id)
}

async function refreshList(): Promise<void> {
  if (busy.value || instancesLoading.value) return
  await loadInstances()
}

function onDocumentClick(event: MouseEvent): void {
  if (!moreOpen.value) return
  if (moreMenuRef.value && !moreMenuRef.value.contains(event.target as Node)) {
    moreOpen.value = false
  }
}

function onDocumentKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape') return
  if (showDiscardConfirm.value) {
    showDiscardConfirm.value = false
    return
  }
  if (showDeleteConfirm.value) {
    showDeleteConfirm.value = false
    return
  }
  if (moreOpen.value) {
    moreOpen.value = false
    return
  }
  if (editorMode.value !== 'closed') requestCloseEditor()
}

onMounted(() => {
  document.addEventListener('click', onDocumentClick)
  document.addEventListener('keydown', onDocumentKeydown)
  void loadInstances().then(async () => {
    if (activeInstance.value && activeInstance.value.authenticated) {
      await refreshStatus(activeInstance.value.instance_id)
    }
  })
})

onBeforeUnmount(() => {
  document.removeEventListener('click', onDocumentClick)
  document.removeEventListener('keydown', onDocumentKeydown)
  if (testFeedbackTimer) clearTimeout(testFeedbackTimer)
  clearInstanceNoticeTimer()
})
</script>

<template>
  <div class="view-stack instances-workbench">
    <PageHeader
      title="Admin 实例管理"
      description="管理多个 XXL-JOB Admin 环境。每个实例拥有独立认证状态与 Cookie 会话，Cookie 仅保存在 Sidecar 内存中。"
    >
      <template #actions>
        <div class="instance-stats" aria-label="实例概览">
          <div class="instance-stat">
            <span>实例总数</span>
            <strong>{{ instances.length }}</strong>
          </div>
          <div class="instance-stat instance-stat--ok">
            <span>已认证实例</span>
            <strong>{{ authenticatedCount }}</strong>
          </div>
          <div class="instance-stat instance-stat--muted">
            <span>未登录实例</span>
            <strong>{{ unauthenticatedCount }}</strong>
          </div>
        </div>
        <button class="btn" :disabled="busy || instancesLoading" @click="refreshList">
          <AppIcon name="refresh" :size="15" />
          {{ instancesLoading ? '刷新中…' : '刷新列表' }}
        </button>
        <button class="btn btn--primary" :disabled="busy" @click="openCreate">
          <AppIcon name="plus" :size="15" />
          新增实例
        </button>
      </template>
    </PageHeader>

    <Transition name="instance-toast">
      <div
        v-if="instanceNotice && editorMode === 'closed'"
        class="instance-toast"
        :class="`instance-toast--${instanceNoticeTone}`"
        :role="instanceNoticeTone === 'danger' ? 'alert' : 'status'"
      >
        <span class="instance-toast__icon" aria-hidden="true">
          <AppIcon :name="instanceNoticeTone === 'success' ? 'check' : 'activity'" :size="16" />
        </span>
        <div class="instance-toast__body">
          <strong>{{ instanceNoticeTone === 'danger' ? '操作未完成' : instanceNoticeTone === 'success' ? '操作成功' : '提示' }}</strong>
          <p>{{ instanceNotice }}</p>
        </div>
        <button
          type="button"
          class="instance-toast__close"
          aria-label="关闭提示"
          @click="dismissInstanceNotice"
        >
          <AppIcon name="x" :size="14" />
        </button>
      </div>
    </Transition>
    <Transition name="instance-toast">
      <div
        v-if="testFeedback"
        class="instance-toast"
        :class="testFeedback.tone === 'success' ? 'instance-toast--success' : 'instance-toast--danger'"
        :role="testFeedback.tone === 'success' ? 'status' : 'alert'"
      >
        <span class="instance-toast__icon" aria-hidden="true">
          <AppIcon :name="testFeedback.tone === 'success' ? 'check' : 'activity'" :size="16" />
        </span>
        <div class="instance-toast__body">
          <strong>{{ testFeedback.tone === 'success' ? '连接成功' : '连接失败' }}</strong>
          <p>{{ testFeedback.text }}</p>
        </div>
        <button
          type="button"
          class="instance-toast__close"
          aria-label="关闭提示"
          @click="testFeedback = null"
        >
          <AppIcon name="x" :size="14" />
        </button>
      </div>
    </Transition>

    <p v-if="instancesError && instances.length > 0" class="notice notice--warn">{{ instancesError }}</p>

    <div class="instances-layout">
      <section class="panel instance-list-pane" aria-label="实例列表">
        <div class="instance-list-pane__head">
          <label class="instance-search">
            <AppIcon name="search" :size="15" />
            <input
              v-model="searchQuery"
              class="input instance-search__input"
              type="search"
              placeholder="搜索名称、地址或环境"
              autocomplete="off"
            />
            <button
              v-if="searchQuery"
              class="instance-search__clear"
              type="button"
              aria-label="清空搜索"
              @click="searchQuery = ''"
            >
              <AppIcon name="x" :size="14" />
            </button>
          </label>
          <div class="instance-list-pane__meta">
            <span>显示 {{ filteredInstances.length }} / {{ instances.length }} 个实例</span>
            <span v-if="instancesLoading && instances.length > 0" class="instance-list-pane__syncing">
              同步中…
            </span>
          </div>
        </div>

        <div class="instance-list-scroll">
          <StatePanel
            v-if="instancesLoading && instances.length === 0"
            kind="loading"
            message="正在加载实例…"
          />
          <StatePanel
            v-else-if="instancesError && instances.length === 0"
            kind="error"
            title="实例列表读取失败"
            :message="instancesError"
          >
            <button class="btn btn--small" @click="refreshList">重试</button>
          </StatePanel>
          <StatePanel
            v-else-if="instances.length === 0"
            kind="empty"
            title="暂无 Admin 实例"
            message="点击右上角「新增实例」，创建第一个 XXL-JOB Admin 连接。"
          >
            <button class="btn btn--small btn--primary" :disabled="busy" @click="openCreate">
              新增实例
            </button>
          </StatePanel>
          <StatePanel
            v-else-if="filteredInstances.length === 0"
            kind="empty"
            title="未找到匹配实例"
            :message="`没有与「${searchQuery}」匹配的实例。`"
          >
            <button class="btn btn--small" @click="searchQuery = ''">清空搜索</button>
          </StatePanel>

          <template v-else>
            <button
              v-for="instance in filteredInstances"
              :key="instance.instance_id"
              class="instance-row"
              :class="{
                'instance-row--active': activeInstance?.instance_id === instance.instance_id,
                'instance-row--selecting': selectingId === instance.instance_id,
              }"
              :aria-current="activeInstance?.instance_id === instance.instance_id ? 'true' : undefined"
              @click="onSelect(instance)"
            >
              <span class="instance-row__head">
                <span class="instance-row__icon">
                  <AppIcon name="server" :size="16" />
                </span>
                <span class="instance-row__name">{{ instance.name }}</span>
                <span class="instance-state" :class="`instance-state--${instance.state}`">
                  <i class="status-dot" />{{ stateLabel(instance) }}
                </span>
              </span>
              <span class="instance-row__tags">
                <span class="env-pill" :class="`env-pill--${environmentInfo(instance).key}`">
                  {{ environmentInfo(instance).label }}
                </span>
                <span v-if="instance.is_default" class="tag-soft">默认实例</span>
                <span v-if="instance.is_production" class="tag-soft tag-soft--danger">高风险操作</span>
              </span>
              <span class="instance-row__url" :title="instance.base_url">{{ instance.base_url }}</span>
              <span class="instance-row__foot">
                <span>{{ versionLabel(instance.xxl_job_version) }}</span>
                <span>{{ instance.username }}</span>
              </span>
            </button>
          </template>
        </div>
      </section>

      <section class="panel instance-detail-pane" aria-label="实例详情">
        <StatePanel
          v-if="!activeInstance"
          kind="empty"
          title="未选择实例"
          message="从左侧选择一个实例查看连接信息与认证状态，或者新增一个 Admin 实例。"
        >
          <button class="btn btn--small btn--primary" :disabled="busy" @click="openCreate">
            新增实例
          </button>
        </StatePanel>

        <template v-else>
          <header class="instance-detail__head">
            <div class="instance-detail__identity">
              <span class="instance-detail__avatar">
                <AppIcon name="server" :size="22" />
              </span>
              <div class="instance-detail__identity-copy">
                <div class="instance-detail__title-row">
                  <h2>{{ activeInstance.name }}</h2>
                  <span
                    class="env-pill"
                    :class="`env-pill--${environmentInfo(activeInstance).key}`"
                  >
                    {{ environmentInfo(activeInstance).label }}
                  </span>
                  <span v-if="activeInstance.is_default" class="tag-soft">默认实例</span>
                  <span v-if="activeInstance.is_production" class="badge badge--production">
                    生产实例
                  </span>
                </div>
                <p class="instance-detail__url">
                  <AppIcon name="link" :size="14" />
                  <span class="mono">{{ activeInstance.base_url }}</span>
                </p>
              </div>
            </div>
            <span class="instance-state instance-state--lg" :class="`instance-state--${activeInstance.state}`">
              <i class="status-dot" />{{ stateLabel(activeInstance) }}
            </span>
          </header>

          <div class="instance-detail__actions">
            <button class="btn btn--primary" :disabled="busy" @click="onLogin">
              <AppIcon name="key" :size="15" />
              {{ instanceBusy.value === 'login' ? '登录中…' : activeInstance.authenticated ? '重新登录' : '登录' }}
            </button>
            <button class="btn" :disabled="busy" @click="onTestActive">
              <AppIcon name="activity" :size="15" />
              {{ testing ? '测试中…' : '测试连接' }}
            </button>
            <button class="btn" :disabled="busy || statusRefreshing" @click="onRefreshStatus">
              <AppIcon name="refresh" :size="15" />
              {{ statusRefreshing ? '刷新中…' : '刷新状态' }}
            </button>
            <button class="btn" :disabled="busy" @click="openEdit(activeInstance)">
              编辑
            </button>

            <div ref="moreMenuRef" class="instance-more">
              <button
                class="btn instance-more__trigger"
                type="button"
                :disabled="busy"
                :aria-expanded="moreOpen"
                aria-haspopup="menu"
                @click.stop="moreOpen = !moreOpen"
              >
                更多
                <AppIcon name="chevron-down" :size="14" />
              </button>
              <div v-if="moreOpen" class="instance-more__menu" role="menu">
                <button
                  v-if="activeInstance.authenticated"
                  class="instance-more__item"
                  :disabled="busy"
                  role="menuitem"
                  @click="onLogout"
                >
                  <AppIcon name="x" :size="15" />退出登录
                </button>
                <button
                  class="instance-more__item"
                  :disabled="busy"
                  role="menuitem"
                  @click="onDuplicate(activeInstance)"
                >
                  <AppIcon name="copy" :size="15" />复制配置
                </button>
                <button
                  v-if="!activeInstance.is_default"
                  class="instance-more__item"
                  :disabled="busy"
                  role="menuitem"
                  @click="onSetDefault(activeInstance)"
                >
                  <AppIcon name="check" :size="15" />设为默认
                </button>
                <div class="instance-more__divider" />
                <button
                  class="instance-more__item instance-more__item--danger"
                  :disabled="busy"
                  role="menuitem"
                  @click="askDelete(activeInstance)"
                >
                  <AppIcon name="trash" :size="15" />删除实例
                </button>
              </div>
            </div>
          </div>

          <div class="instance-detail__alerts">
            <div v-if="activeInstance.is_production" class="notice notice--danger instance-risk">
              <AppIcon name="shield" :size="16" />
              <div>
                <strong>生产环境实例</strong>
                <span>任务启停、保存、触发、删除、GLUE 回滚与日志终止等操作会显示额外警示，请谨慎确认。</span>
              </div>
            </div>
            <StatePanel
              v-if="activeInstance.session_expired"
              kind="error"
              title="会话已过期"
              :message="activeInstance.last_error || '请重新登录该实例'"
            />
            <div v-else-if="showInlineError && activeInstance.last_error" class="instance-conn-alert" role="alert">
              <span class="instance-conn-alert__icon" aria-hidden="true">
                <AppIcon name="activity" :size="16" />
              </span>
              <div class="instance-conn-alert__body">
                <strong>最近一次连接失败</strong>
                <p>{{ activeInstance.last_error }}</p>
              </div>
              <button
                type="button"
                class="instance-conn-alert__close"
                aria-label="关闭连接异常提示"
                @click="dismissInlineError"
              >
                <AppIcon name="x" :size="14" />
              </button>
            </div>
          </div>

          <div class="instance-sections">
            <section class="instance-section">
              <div class="instance-section__head">
                <h3>连接信息</h3>
                <p>Admin 地址、登录凭据与协议兼容设置</p>
              </div>
              <dl class="instance-desc-grid">
                <div class="instance-desc-grid__wide">
                  <dt>Admin URL</dt>
                  <dd class="mono">{{ activeInstance.base_url }}</dd>
                </div>
                <div>
                  <dt>用户名</dt>
                  <dd>{{ activeInstance.username }}</dd>
                </div>
                <div>
                  <dt>请求超时</dt>
                  <dd>{{ activeInstance.timeout_ms }} ms</dd>
                </div>
                <div>
                  <dt>XXL-JOB 版本</dt>
                  <dd>{{ versionLabel(activeInstance.xxl_job_version) }}</dd>
                </div>
                <div>
                  <dt>认证方式</dt>
                  <dd>{{ authLabel(activeInstance) }}</dd>
                </div>
                <div>
                  <dt>HTTPS 证书校验</dt>
                  <dd>
                    <span
                      class="instance-value"
                      :class="activeInstance.https?.verify_tls ? 'instance-value--ok' : 'instance-value--warn'"
                    >
                      {{ activeInstance.https?.verify_tls ? '已开启' : '已关闭（不推荐）' }}
                    </span>
                  </dd>
                </div>
                <div>
                  <dt>密码保存状态</dt>
                  <dd>
                    {{ activeInstance.has_password ? '已保存（AES-256-GCM 加密）' : '未保存' }}
                  </dd>
                </div>
              </dl>
            </section>

            <section class="instance-section">
              <div class="instance-section__head">
                <h3>环境与策略</h3>
                <p>默认实例、生产风险标记与当前会话状态</p>
              </div>
              <dl class="instance-desc-grid">
                <div>
                  <dt>环境标签</dt>
                  <dd>
                    <span class="env-pill" :class="`env-pill--${environmentInfo(activeInstance).key}`">
                      {{ environmentInfo(activeInstance).label }}
                    </span>
                  </dd>
                </div>
                <div>
                  <dt>默认实例</dt>
                  <dd>{{ activeInstance.is_default ? '是' : '否' }}</dd>
                </div>
                <div>
                  <dt>生产实例</dt>
                  <dd>{{ activeInstance.is_production ? '是（已启用风险提醒）' : '否' }}</dd>
                </div>
                <div>
                  <dt>会话状态</dt>
                  <dd>{{ stateLabel(activeInstance) }}</dd>
                </div>
                <div>
                  <dt>Cookie 存储</dt>
                  <dd>仅保存在 Sidecar 内存中</dd>
                </div>
                <div>
                  <dt>状态更新</dt>
                  <dd>登录、退出、刷新与编辑后自动同步</dd>
                </div>
              </dl>
            </section>
          </div>
        </template>
      </section>
    </div>

    <div
      v-if="editorMode !== 'closed'"
      class="drawer-overlay instance-drawer-overlay"
      @click.self="requestCloseEditor"
    >
      <aside
        class="instance-editor instance-drawer"
        role="dialog"
        aria-modal="true"
        :aria-label="editorMode === 'create' ? '新增 Admin 实例' : '编辑 Admin 实例'"
      >
        <header class="instance-drawer__head">
          <div>
            <h2>{{ editorMode === 'create' ? '新增 Admin 实例' : '编辑 Admin 实例' }}</h2>
            <p>{{ editorMode === 'create' ? '配置一个新的 XXL-JOB Admin 连接。' : '修改连接配置；密码留空将保留已保存的密码。' }}</p>
          </div>
          <button
            class="icon-button"
            type="button"
            aria-label="关闭"
            :disabled="busy"
            @click="requestCloseEditor"
          >
            <AppIcon name="x" :size="18" />
          </button>
        </header>

        <form class="instance-form" novalidate>
          <div class="instance-drawer__body">
            <section class="form-section instance-form-section">
              <h3><span class="instance-form-step">1</span>基础信息</h3>
              <div class="form-grid">
                <label class="field instance-form-grid__full">
                  <span>实例名称</span>
                  <input
                    v-model="form.name"
                    class="input"
                    :class="{ 'input--invalid': fieldError('name') }"
                    maxlength="64"
                    placeholder="例如：生产环境"
                    autocomplete="off"
                    @blur="markTouched('name')"
                  />
                  <small v-if="fieldError('name')" class="field__error">{{ fieldError('name') }}</small>
                </label>
              </div>
            </section>

            <section class="form-section instance-form-section">
              <h3><span class="instance-form-step">2</span>Admin 连接配置</h3>
              <div class="form-grid">
                <label class="field instance-form-grid__full">
                  <span>Admin 地址</span>
                  <input
                    v-model="form.base_url"
                    class="input"
                    :class="{ 'input--invalid': fieldError('base_url') }"
                    placeholder="http://127.0.0.1:8080/xxl-job-admin"
                    autocomplete="off"
                    @blur="markTouched('base_url')"
                  />
                  <small v-if="fieldError('base_url')" class="field__error">{{ fieldError('base_url') }}</small>
                  <small v-else class="field__hint">
                    支持 http / https 与自定义 Context Path（如 /xxl-job-admin、/custom/xxl-job）。
                  </small>
                </label>
                <label class="field">
                  <span>请求超时（ms，1000-15000）</span>
                  <input
                    v-model.number="form.timeout_ms"
                    class="input"
                    :class="{ 'input--invalid': fieldError('timeout_ms') }"
                    type="number"
                    min="1000"
                    max="15000"
                    step="500"
                    @blur="markTouched('timeout_ms')"
                  />
                  <small v-if="fieldError('timeout_ms')" class="field__error">{{ fieldError('timeout_ms') }}</small>
                </label>
                <label class="field">
                  <span>XXL-JOB 版本</span>
                  <AppSelect
                    v-model="form.xxl_job_version"
                    :options="versionOptions"
                    aria-label="XXL-JOB 版本"
                  />
                  <small class="field__hint">自动识别会按兼容顺序尝试旧版登录与 xxl-sso。</small>
                </label>
              </div>
            </section>

            <section class="form-section instance-form-section">
              <h3><span class="instance-form-step">3</span>账号认证</h3>
              <div class="form-grid">
                <label class="field">
                  <span>用户名</span>
                  <input
                    v-model="form.username"
                    class="input"
                    :class="{ 'input--invalid': fieldError('username') }"
                    autocomplete="off"
                    placeholder="admin"
                    @blur="markTouched('username')"
                  />
                  <small v-if="fieldError('username')" class="field__error">{{ fieldError('username') }}</small>
                </label>
                <label class="field">
                  <span>密码</span>
                  <input
                    v-model="form.password"
                    class="input"
                    :class="{ 'input--invalid': fieldError('password') }"
                    type="password"
                    autocomplete="new-password"
                    :placeholder="editorMode === 'edit' ? '留空保留旧密码' : '请输入密码'"
                    @blur="markTouched('password')"
                  />
                  <small v-if="fieldError('password')" class="field__error">{{ fieldError('password') }}</small>
                  <small v-else class="field__hint">
                    {{ editorMode === 'edit' ? '留空将保留已加密保存的旧密码。' : '密码将由 miyo-secret 使用 AES-256-GCM 加密保存。' }}
                  </small>
                </label>
              </div>
              <p class="instance-form-note">
                <AppIcon name="shield" :size="14" />
                登录成功后的 Cookie 仅保存在 Sidecar 内存中，不写入磁盘，并按实例隔离。
              </p>
            </section>

            <section class="form-section instance-form-section">
              <h3><span class="instance-form-step">4</span>HTTPS 配置</h3>
              <label class="instance-check">
                <input v-model="form.verify_tls" type="checkbox" />
                <span>
                  <strong>校验 HTTPS 证书</strong>
                  <small>推荐开启；仅在自签名证书环境下关闭或配置自定义 CA。</small>
                </span>
              </label>
              <label class="field instance-form-grid__full">
                <span>自定义 CA 证书（可选，PEM 格式）</span>
                <textarea
                  v-model="form.ca_cert"
                  class="textarea"
                  rows="4"
                  spellcheck="false"
                  placeholder="-----BEGIN CERTIFICATE-----"
                />
              </label>
            </section>

            <section class="form-section instance-form-section">
              <h3><span class="instance-form-step">5</span>环境配置</h3>
              <label class="instance-check">
                <input v-model="form.is_default" type="checkbox" />
                <span>
                  <strong>设为默认实例</strong>
                  <small>打开插件时优先连接该实例。</small>
                </span>
              </label>
              <label class="field">
                <span>环境标签</span>
                <input
                  v-model="form.environment"
                  class="input"
                  maxlength="32"
                  placeholder="自定义，例如：灰度、dev、测试、生产"
                />
              </label>
              <p v-if="environmentTone(form.environment) === 'production'" class="notice notice--danger instance-form-risk" role="alert">
                <AppIcon name="shield" :size="15" />
                当前配置将标记为生产环境，保存后相关高风险操作都会展示额外警示。
              </p>
              <p class="field__hint instance-env-hint">
                当前环境标签：
                <span
                  class="env-pill"
                  :class="`env-pill--${environmentTone(form.environment)}`"
                >
                  {{ form.environment.trim() || '未设置' }}
                </span>
                （可自由填写，留空显示「未设置」）
              </p>
            </section>

          </div>

          <div v-if="formError || testResult" class="instance-drawer__feedback">
            <p v-if="formError" class="notice notice--danger" role="alert">{{ formError }}</p>
            <p
              v-if="testResult"
              class="notice"
              :class="testResult.tone === 'success' ? 'notice--success' : 'notice--danger'"
              role="status"
            >
              {{ testResult.text }}
            </p>
          </div>

          <footer class="instance-drawer__foot">
            <button class="btn btn--primary" type="button" :disabled="busy" @click="onSave">
              {{ instanceBusy.value === 'save' ? '保存中…' : editorMode === 'create' ? '创建实例' : '保存修改' }}
            </button>
            <button class="btn" type="button" :disabled="busy" @click="onTest">
              <span v-if="testing" class="btn-spinner" aria-hidden="true" />
              {{ testing ? '测试中…' : '测试连接' }}
            </button>
            <button class="btn" type="button" :disabled="busy" @click="requestCloseEditor">取消</button>
          </footer>
        </form>
      </aside>
    </div>

    <ConfirmDialog
      :open="showDeleteConfirm"
      title="删除 Admin 实例"
      :message="`确定删除「${deleteTarget?.name ?? ''}」？将同时清理该实例在 Sidecar 内存中的 Cookie 会话，已加密保存的密码会随配置删除。`"
      confirm-text="确认删除"
      danger
      :production="!!deleteTarget?.is_production"
      :busy="instanceBusy.value === 'delete'"
      @confirm="confirmDelete"
      @cancel="showDeleteConfirm = false"
    />

    <ConfirmDialog
      :open="showDiscardConfirm"
      title="放弃未保存的修改？"
      message="当前表单有尚未保存的修改，关闭后这些修改将丢失。"
      confirm-text="放弃修改"
      cancel-text="继续编辑"
      danger
      @confirm="forceCloseEditor"
      @cancel="showDiscardConfirm = false"
    />
  </div>
</template>
