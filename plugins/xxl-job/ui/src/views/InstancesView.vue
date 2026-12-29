<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import StatePanel from '../components/StatePanel.vue'
import {
  activeInstance,
  deleteInstance,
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
  versionLabel,
} from '../stores/instances'
import type { AdminInstanceView, AdminSaveParams } from '../types'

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
  is_production: boolean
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
  is_production: false,
})

const form = reactive<InstanceForm>(emptyForm())
const editorMode = ref<'closed' | 'create' | 'edit'>('closed')
const formError = ref('')
const deleteTarget = ref<AdminInstanceView | null>(null)
const showDeleteConfirm = ref(false)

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

const busy = computed(() => Boolean(instanceBusy.value))
const testing = computed(() => instanceBusy.value === 'test')

function openCreate(): void {
  Object.assign(form, emptyForm())
  if (instances.value.length === 0) form.is_default = true
  formError.value = ''
  editorMode.value = 'create'
  instanceNotice.value = ''
}

function openEdit(instance: AdminInstanceView): void {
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
    is_production: instance.is_production ?? false,
  })
  formError.value = ''
  editorMode.value = 'edit'
  instanceNotice.value = ''
}

function closeEditor(): void {
  editorMode.value = 'closed'
  formError.value = ''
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
    is_production: form.is_production,
  }
  if (form.instance_id) params.instance_id = form.instance_id
  if (form.password) params.password = form.password
  return params
}

async function onSave(): Promise<void> {
  formError.value = ''
  if (!form.name.trim()) {
    formError.value = '请填写实例名称'
    return
  }
  if (!form.base_url.trim()) {
    formError.value = '请填写 Admin 地址'
    return
  }
  if (!form.username.trim()) {
    formError.value = '请填写用户名'
    return
  }
  if (editorMode.value === 'create' && !form.password) {
    formError.value = '新增实例请填写密码'
    return
  }
  try {
    await saveInstance(buildSaveParams())
    closeEditor()
  } catch (err) {
    formError.value = errorText(err)
  }
}

async function onTest(): Promise<void> {
  formError.value = ''
  const params: {
    instance_id?: string
    base_url: string
    username: string
    password?: string
    xxl_job_version: string
    timeout_ms: number
    https: { verify_tls: boolean; ca_cert?: string }
  } = {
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
  if (!params.base_url || !params.username) {
    formError.value = '请填写 Admin 地址与用户名'
    return
  }
  if (!form.password && !form.instance_id) {
    formError.value = '请填写密码'
    return
  }
  await testConnection(params)
}

function askDelete(instance: AdminInstanceView): void {
  deleteTarget.value = instance
  showDeleteConfirm.value = true
}

async function confirmDelete(): Promise<void> {
  if (!deleteTarget.value) return
  const targetId = deleteTarget.value.instance_id
  const ok = await deleteInstance(targetId)
  if (ok) {
    showDeleteConfirm.value = false
    deleteTarget.value = null
    if (editorMode.value !== 'closed' && form.instance_id === targetId) {
      closeEditor()
    }
  }
}

function onSelect(instance: AdminInstanceView): void {
  void selectInstance(instance.instance_id)
}

async function onLogin(): Promise<void> {
  if (!activeInstance.value) return
  await loginInstance(activeInstance.value.instance_id)
}

async function onLogout(): Promise<void> {
  if (!activeInstance.value) return
  await logoutInstance(activeInstance.value.instance_id)
}

async function onRefreshStatus(): Promise<void> {
  if (!activeInstance.value) return
  await refreshStatus(activeInstance.value.instance_id)
}

async function onDuplicate(instance: AdminInstanceView): Promise<void> {
  await duplicateInstance(instance.instance_id)
}

async function onSetDefault(instance: AdminInstanceView): Promise<void> {
  await setDefaultInstance(instance.instance_id)
}

onMounted(() => {
  void loadInstances().then(async () => {
    if (activeInstance.value && activeInstance.value.authenticated) {
      await refreshStatus(activeInstance.value.instance_id)
    }
  })
})
</script>

<template>
  <div class="view-stack instances-view">
    <div class="section-head">
      <div>
        <h2>Admin 实例</h2>
        <p class="muted">每个实例拥有独立认证状态与 Cookie 会话；Cookie 仅保存在 Sidecar 内存中。</p>
      </div>
      <div class="actions">
        <button class="btn" :disabled="busy || instancesLoading" @click="loadInstances">刷新列表</button>
        <button class="btn btn--primary" :disabled="busy" @click="openCreate">新增实例</button>
      </div>
    </div>

    <p v-if="instanceNotice && editorMode === 'closed'" class="notice" role="status">{{ instanceNotice }}</p>
    <p v-if="instancesError" class="notice notice--warn">{{ instancesError }}</p>

    <div v-if="editorMode !== 'closed'" class="panel instance-editor">
      <div class="panel__head">
        <div>
          <h2>{{ editorMode === 'create' ? '新增 Admin 实例' : '编辑 Admin 实例' }}</h2>
          <p class="muted">
            密码由 miyo-secret 加密保存；编辑时留空表示保留旧密码。
          </p>
        </div>
        <button class="btn btn--small" @click="closeEditor">关闭</button>
      </div>

      <div class="form-grid">
        <label class="field">
          <span>实例名称</span>
          <input v-model="form.name" class="input" maxlength="64" placeholder="例如：生产环境" />
        </label>
        <label class="field">
          <span>Admin 地址</span>
          <input v-model="form.base_url" class="input" placeholder="http://127.0.0.1:8080/xxl-job-admin" />
        </label>
        <label class="field">
          <span>用户名</span>
          <input v-model="form.username" class="input" autocomplete="off" placeholder="admin" />
        </label>
        <label class="field">
          <span>密码</span>
          <input
            v-model="form.password"
            class="input"
            type="password"
            autocomplete="new-password"
            :placeholder="editorMode === 'edit' ? '留空保留旧密码' : '请输入密码'"
          />
        </label>
        <label class="field">
          <span>XXL-JOB 版本</span>
          <select v-model="form.xxl_job_version" class="input">
            <option v-for="opt in versionOptions" :key="opt.value" :value="opt.value">
              {{ opt.label }}
            </option>
          </select>
        </label>
        <label class="field">
          <span>请求超时（ms，1000-15000）</span>
          <input v-model.number="form.timeout_ms" class="input" type="number" min="1000" max="15000" step="500" />
        </label>
        <label class="field field--checkbox">
          <input v-model="form.verify_tls" type="checkbox" />
          <span>校验 HTTPS 证书（推荐开启）</span>
        </label>
        <label class="field field--checkbox">
          <input v-model="form.is_default" type="checkbox" />
          <span>设为默认实例</span>
        </label>
        <label class="field field--checkbox">
          <input v-model="form.is_production" type="checkbox" />
          <span>生产实例（启用高风险操作警示）</span>
        </label>
      </div>
      <p class="muted">
        生产实例只是风险提示标记；保存、触发、启停、删除、GLUE 回滚与日志终止等操作会显示额外警示。
      </p>
      <label class="field">
        <span>自定义 CA 证书（可选，PEM 格式）</span>
        <textarea
          v-model="form.ca_cert"
          class="textarea"
          rows="4"
          spellcheck="false"
          placeholder="-----BEGIN CERTIFICATE-----"
        />
      </label>
      <p class="muted">
        地址仅支持 http / https，可包含自定义 Context Path（如 /xxl-job-admin 或 /custom/xxl-job）。
      </p>
      <p v-if="formError" class="notice notice--warn">{{ formError }}</p>
      <p v-if="instanceNotice" class="notice" role="status">{{ instanceNotice }}</p>
      <div class="actions">
        <button class="btn btn--primary" :disabled="busy" @click="onSave">
          {{ editorMode === 'create' ? '创建实例' : '保存修改' }}
        </button>
        <button class="btn" :disabled="busy" @click="onTest">
          {{ testing ? '测试中…' : '测试连接' }}
        </button>
        <button class="btn" :disabled="busy" @click="closeEditor">取消</button>
      </div>
    </div>

    <div class="instances-layout">
      <div class="instance-list">
        <StatePanel v-if="instancesLoading && instances.length === 0" kind="loading" message="正在加载实例…" />
        <StatePanel
          v-else-if="instances.length === 0"
          kind="empty"
          title="暂无 Admin 实例"
          message="点击右上角「新增实例」创建一个 XXL-JOB Admin 连接。"
        />
        <button
          v-for="instance in instances"
          :key="instance.instance_id"
          class="instance-card"
          :class="{
            'instance-card--active': activeInstance?.instance_id === instance.instance_id,
          }"
          @click="onSelect(instance)"
        >
          <div class="instance-card__top">
            <strong>{{ instance.name }}</strong>
            <span v-if="instance.is_production" class="badge badge--production">生产</span>
            <span v-if="instance.is_default" class="badge">默认</span>
            <span class="badge" :class="`badge--${instance.state}`">{{ stateLabel(instance) }}</span>
          </div>
          <div class="instance-card__url">{{ instance.base_url }}</div>
          <div class="instance-card__meta">
            {{ instance.username }} · {{ versionLabel(instance.xxl_job_version) }}
            <template v-if="instance.auth_type">
              · {{ instance.auth_type === 'sso' ? 'xxl-sso' : 'legacy' }}
            </template>
          </div>
        </button>
      </div>

      <div class="panel instance-detail">
        <StatePanel
          v-if="!activeInstance"
          kind="empty"
          title="未选择实例"
          message="从左侧选择一个实例，或在右上角新增实例。"
        />
        <template v-else>
          <div class="panel__head">
            <div>
              <h2>{{ activeInstance.name }}</h2>
              <p class="mono">{{ activeInstance.base_url }}</p>
            </div>
            <span class="badge" :class="`badge--${activeInstance.state}`">
              {{ stateLabel(activeInstance) }}
            </span>
          </div>

          <StatePanel
            v-if="activeInstance.session_expired"
            kind="error"
            title="会话已过期"
            :message="activeInstance.last_error || '请重新登录该实例'"
          />
          <p v-else-if="activeInstance.last_error" class="notice notice--warn">
            {{ activeInstance.last_error }}
          </p>

          <dl class="meta-grid">
            <div>
              <dt>用户名</dt>
              <dd>{{ activeInstance.username }}</dd>
            </div>
            <div>
              <dt>XXL-JOB 版本</dt>
              <dd>{{ versionLabel(activeInstance.xxl_job_version) }}</dd>
            </div>
            <div>
              <dt>请求超时</dt>
              <dd>{{ activeInstance.timeout_ms }} ms</dd>
            </div>
            <div>
              <dt>HTTPS 证书校验</dt>
              <dd>{{ activeInstance.https?.verify_tls ? '开启' : '关闭（不推荐）' }}</dd>
            </div>
            <div>
              <dt>已保存密码</dt>
              <dd>{{ activeInstance.has_password ? '是（加密存储）' : '否' }}</dd>
            </div>
            <div>
              <dt>认证方式</dt>
              <dd>
                {{ activeInstance.auth_type ? (activeInstance.auth_type === 'sso' ? 'xxl-sso' : 'legacy') : '未识别' }}
              </dd>
            </div>
            <div>
              <dt>会话状态</dt>
              <dd>{{ stateLabel(activeInstance) }}</dd>
            </div>
            <div>
              <dt>默认实例</dt>
              <dd>{{ activeInstance.is_default ? '是' : '否' }}</dd>
            </div>
            <div>
              <dt>实例环境</dt>
              <dd>{{ activeInstance.is_production ? '生产（高风险操作警示已启用）' : '非生产' }}</dd>
            </div>
          </dl>

          <div class="actions">
            <button
              v-if="!activeInstance.authenticated"
              class="btn btn--primary"
              :disabled="busy"
              @click="onLogin"
            >
              登录
            </button>
            <button v-else class="btn" :disabled="busy" @click="onLogout">登出</button>
            <button class="btn" :disabled="busy" @click="onRefreshStatus">刷新状态</button>
            <button class="btn" :disabled="busy" @click="openEdit(activeInstance)">编辑</button>
            <button class="btn" :disabled="busy" @click="onDuplicate(activeInstance)">复制配置</button>
            <button
              class="btn"
              :disabled="busy || activeInstance.is_default"
              @click="onSetDefault(activeInstance)"
            >
              设为默认
            </button>
            <button class="btn btn--danger" :disabled="busy" @click="askDelete(activeInstance)">
              删除
            </button>
          </div>
        </template>
      </div>
    </div>

    <ConfirmDialog
      :open="showDeleteConfirm"
      title="删除 Admin 实例"
      :message="`确定删除「${deleteTarget?.name ?? ''}」？将同时清理该实例在 Sidecar 内存中的 Cookie 会话，已加密保存的密码会随配置删除。`"
      confirm-text="确认删除"
      danger
      :busy="instanceBusy.value === 'delete'"
      @confirm="confirmDelete"
      @cancel="showDeleteConfirm = false"
    />
  </div>
</template>
