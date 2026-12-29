<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import ConfirmDialog from '../components/ConfirmDialog.vue'
import ExecutorEditorDrawer from '../components/ExecutorEditorDrawer.vue'
import StatePanel from '../components/StatePanel.vue'
import { t } from '../i18n'
import { navigate } from '../router'
import { activeInstance, activeInstanceId } from '../stores/instances'
import { executorApi, jobApi } from '../services/api'
import { formatDateTime, jobName } from '../services/display'
import type { ExecutorDetail, ExecutorMeta, ExecutorRecord, JobRecord } from '../types'

type EditorMode = 'create' | 'edit' | 'copy'
type DialogKind = 'blocked' | 'confirm'

interface SelectionStatus {
  key: 'executors.statusOnline' | 'executors.statusOffline' | 'executors.statusManual' | 'executors.statusUnconfigured'
  cls: string
}

const pageSizeOptions = [10, 20, 50, 100]

const rows = ref<ExecutorRecord[]>([])
const total = ref(0)
const page = ref(1)
const pageSize = ref(20)
const searchAppname = ref('')
const searchTitle = ref('')
const appliedAppname = ref('')
const appliedTitle = ref('')
const listLoading = ref(false)
const listError = ref('')
const meta = ref<ExecutorMeta | null>(null)

const selectedId = ref<number | null>(null)
const detail = ref<ExecutorDetail | null>(null)
const detailLoading = ref(false)
const detailError = ref('')
const jobs = ref<JobRecord[]>([])
const jobsTotal = ref(0)
const jobsLoading = ref(false)
const jobsError = ref('')

const detailOpen = ref(false)
const isNarrow = ref(false)
let wasNarrow = false
let mediaQuery: MediaQueryList | null = null

const editorOpen = ref(false)
const editorMode = ref<EditorMode>('create')
const editorRecord = ref<ExecutorRecord | null>(null)

const deleteDialog = ref<DialogKind | null>(null)
const deleteCount = ref(0)
const checkingDelete = ref(false)
const deleting = ref(false)

const notice = ref('')
const noticeKind = ref<'success' | 'warn'>('success')
let noticeTimer: ReturnType<typeof setTimeout> | null = null

let listController: AbortController | null = null
let detailController: AbortController | null = null
let jobsController: AbortController | null = null
let metaController: AbortController | null = null
let listSeq = 0
let detailSeq = 0
let jobsSeq = 0
let metaSeq = 0

const canLoad = computed(() => !!activeInstance.value?.authenticated)
const pages = computed(() => Math.max(1, Math.ceil(total.value / pageSize.value)))
const selected = computed(() => rows.value.find((item) => item.id === selectedId.value) ?? null)
const selectedTitle = computed(
  () =>
    detail.value?.title ||
    detail.value?.name ||
    selected.value?.title ||
    selected.value?.name ||
    selected.value?.appname ||
    '',
)
const selectedAppname = computed(
  () => detail.value?.appname || selected.value?.appname || '',
)
const detailIsManual = computed(() => detail.value?.address_type === 1)
const detailNodes = computed(() =>
  detail.value
    ? detailIsManual.value
      ? (detail.value.configured_addresses ?? [])
      : (detail.value.registry_nodes ?? [])
    : [],
)
const selectedStatus = computed(() => {
  if (detail.value) {
    return statusFor(
      detail.value.address_type === 1,
      (detail.value.registry_nodes ?? []).length,
      (detail.value.configured_addresses ?? []).length,
    )
  }
  if (selected.value) return recordStatus(selected.value)
  return statusFor(false, 0, 0)
})
const deleteDialogTitle = computed(() =>
  deleteDialog.value === 'blocked' ? t('executors.deleteBlockedTitle') : t('executors.deleteConfirmTitle'),
)
const deleteDialogMessage = computed(() =>
  deleteDialog.value === 'blocked'
    ? t('executors.deleteBlockedMessage', { count: deleteCount.value })
    : t('executors.deleteConfirmMessage', { name: selectedTitle.value }),
)

function errorMessage(err: unknown): string {
  if (err && typeof err === 'object') {
    const e = err as { code?: string; message?: string }
    if (e.code || e.message) return `${e.code ? `[${e.code}] ` : ''}${e.message ?? ''}`
  }
  return err instanceof Error ? err.message : String(err)
}

function isCancelled(err: unknown): boolean {
  if (!err || typeof err !== 'object') return false
  const e = err as { code?: string; name?: string }
  return e.name === 'AbortError' || (typeof e.code === 'string' && e.code.includes('CANCELLED'))
}

function showNotice(message: string, kind: 'success' | 'warn' = 'success'): void {
  notice.value = message
  noticeKind.value = kind
  if (noticeTimer) clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => {
    notice.value = ''
  }, 4200)
}

function addressTypeOf(value: unknown): 'auto' | 'manual' {
  return Number(value ?? 0) === 1 ? 'manual' : 'auto'
}

function splitAddresses(value: unknown): string[] {
  if (typeof value !== 'string') return []
  return value
    .split(',')
    .map((item) => item.trim())
    .filter((item) => item.length > 0)
}

function nodesOf(row: ExecutorRecord): string[] {
  return Array.isArray(row.registryList)
    ? row.registryList.filter((item): item is string => typeof item === 'string' && item.length > 0)
    : []
}

function recordNodes(row: ExecutorRecord): number {
  return addressTypeOf(row.addressType) === 'manual' ? splitAddresses(row.addressList).length : nodesOf(row).length
}

function recordStatus(row: ExecutorRecord): SelectionStatus {
  return statusFor(
    addressTypeOf(row.addressType) === 'manual',
    nodesOf(row).length,
    splitAddresses(row.addressList).length,
  )
}

function statusFor(manual: boolean, nodeCount: number, addressCount: number): SelectionStatus {
  if (manual) {
    return addressCount > 0
      ? { key: 'executors.statusManual', cls: 'status status--muted' }
      : { key: 'executors.statusUnconfigured', cls: 'status status--failed' }
  }
  return nodeCount > 0
    ? { key: 'executors.statusOnline', cls: 'status status--success' }
    : { key: 'executors.statusOffline', cls: 'status status--failed' }
}

function rowTitle(row: ExecutorRecord): string {
  return row.title || row.name || row.appname
}

function rowOnlineText(row: ExecutorRecord): string {
  if (addressTypeOf(row.addressType) === 'manual') return '—'
  return t('executors.nodeCount', { count: nodesOf(row).length })
}

function rowAddressText(row: ExecutorRecord): string {
  return t('executors.addressCount', { count: recordNodes(row) })
}

function applySearch(): void {
  appliedAppname.value = searchAppname.value.trim()
  appliedTitle.value = searchTitle.value.trim()
  page.value = 1
  void loadList()
}

function clearSearch(): void {
  searchAppname.value = ''
  searchTitle.value = ''
  appliedAppname.value = ''
  appliedTitle.value = ''
  page.value = 1
  void loadList()
}

function onPageSizeChange(): void {
  page.value = 1
  void loadList()
}

function goPage(target: number): void {
  const next = Math.min(pages.value, Math.max(1, target))
  if (next === page.value) return
  page.value = next
  void loadList()
}

async function loadMeta(): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) {
    meta.value = null
    return
  }
  metaController?.abort()
  const seq = ++metaSeq
  metaController = new AbortController()
  try {
    const result = await executorApi.meta(instanceId, metaController.signal)
    if (seq === metaSeq) meta.value = result
  } catch (err) {
    if (seq === metaSeq && !isCancelled(err)) meta.value = null
  }
}

async function loadList(options: { reloadDetail?: boolean } = {}): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) {
    rows.value = []
    total.value = 0
    clearSelection()
    return
  }
  listController?.abort()
  const seq = ++listSeq
  listController = new AbortController()
  listLoading.value = true
  listError.value = ''
  try {
    const result = await executorApi.list(
      {
        instanceId,
        appname: appliedAppname.value,
        title: appliedTitle.value,
        offset: (page.value - 1) * pageSize.value,
        pagesize: pageSize.value,
      },
      listController.signal,
    )
    if (seq !== listSeq) return
    rows.value = result.items
    total.value = result.total
    if (rows.value.length === 0 && total.value > 0 && page.value > 1) {
      page.value = Math.max(1, Math.ceil(total.value / pageSize.value))
      void loadList(options)
      return
    }
    if (rows.value.length === 0) {
      clearSelection()
      return
    }
    if (!rows.value.some((item) => item.id === selectedId.value)) {
      selectExecutor(rows.value[0].id)
    } else if (options.reloadDetail && selectedId.value !== null) {
      void loadDetail(selectedId.value)
      void loadJobs(selectedId.value)
    }
  } catch (err) {
    if (seq === listSeq && !isCancelled(err)) {
      listError.value = errorMessage(err)
    }
  } finally {
    if (seq === listSeq) listLoading.value = false
  }
}

function clearSelection(): void {
  detailController?.abort()
  jobsController?.abort()
  detailSeq += 1
  jobsSeq += 1
  selectedId.value = null
  detail.value = null
  jobs.value = []
  jobsTotal.value = 0
  detailError.value = ''
  jobsError.value = ''
  detailLoading.value = false
  jobsLoading.value = false
  detailOpen.value = false
}

function selectExecutor(id: number): void {
  if (selectedId.value === id && detail.value) {
    detailOpen.value = true
    return
  }
  selectedId.value = id
  detailOpen.value = true
  detail.value = null
  jobs.value = []
  jobsTotal.value = 0
  detailError.value = ''
  jobsError.value = ''
  void loadDetail(id)
  void loadJobs(id)
}

async function loadDetail(id: number): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) return
  detailController?.abort()
  const seq = ++detailSeq
  detailController = new AbortController()
  detailLoading.value = true
  detailError.value = ''
  try {
    const result = await executorApi.registry(instanceId, id, detailController.signal)
    if (seq !== detailSeq) return
    detail.value = result
  } catch (err) {
    if (seq === detailSeq && !isCancelled(err)) {
      detailError.value = `${t('executors.loadFailed')}: ${errorMessage(err)}`
    }
  } finally {
    if (seq === detailSeq) detailLoading.value = false
  }
}

async function loadJobs(id: number): Promise<void> {
  const instanceId = activeInstanceId.value
  if (!instanceId || !canLoad.value) return
  jobsController?.abort()
  const seq = ++jobsSeq
  jobsController = new AbortController()
  jobsLoading.value = true
  jobsError.value = ''
  try {
    const result = await jobApi.list(
      { instanceId, jobGroup: id, offset: 0, pagesize: 20 },
      jobsController.signal,
    )
    if (seq !== jobsSeq) return
    jobs.value = result.items
    jobsTotal.value = result.total
  } catch (err) {
    if (seq === jobsSeq && !isCancelled(err)) {
      jobsError.value = errorMessage(err)
    }
  } finally {
    if (seq === jobsSeq) jobsLoading.value = false
  }
}

async function refreshAll(): Promise<void> {
  void loadMeta()
  await loadList({ reloadDetail: true })
}

function editorSource(): ExecutorRecord | null {
  if (detail.value) {
    return {
      id: detail.value.id,
      appname: detail.value.appname,
      title: detail.value.title || detail.value.name || '',
      addressType: detail.value.address_type,
      addressList: detail.value.address_list || '',
    }
  }
  return selected.value
}

function openCreate(): void {
  editorMode.value = 'create'
  editorRecord.value = null
  editorOpen.value = true
}

function openEdit(): void {
  const source = editorSource()
  if (!source) return
  editorMode.value = 'edit'
  editorRecord.value = source
  editorOpen.value = true
}

function openCopy(): void {
  const source = editorSource()
  if (!source) return
  editorMode.value = 'copy'
  editorRecord.value = source
  editorOpen.value = true
}

async function handleSaved(payload: { mode: EditorMode }): Promise<void> {
  editorOpen.value = false
  if (payload.mode === 'create') showNotice(t('executors.savedCreate'))
  else if (payload.mode === 'copy') showNotice(t('executors.savedCopy'))
  else showNotice(t('executors.savedUpdate'))
  await loadList({ reloadDetail: true })
}

async function requestDelete(): Promise<void> {
  const id = selectedId.value
  const instanceId = activeInstanceId.value
  if (id === null || !instanceId || checkingDelete.value) return
  checkingDelete.value = true
  try {
    const result = await jobApi.list({ instanceId, jobGroup: id, offset: 0, pagesize: 1 })
    deleteCount.value = result.total
    deleteDialog.value = result.total > 0 ? 'blocked' : 'confirm'
  } catch (err) {
    showNotice(t('executors.deleteFailed', { message: errorMessage(err) }), 'warn')
  } finally {
    checkingDelete.value = false
  }
}

async function confirmDeletion(): Promise<void> {
  const id = selectedId.value
  const instanceId = activeInstanceId.value
  if (id === null || !instanceId) return
  if (deleteDialog.value === 'blocked') {
    deleteDialog.value = null
    navigate('tasks', { jobGroup: id })
    return
  }
  if (deleting.value) return
  deleting.value = true
  try {
    await executorApi.remove(instanceId, id)
    deleteDialog.value = null
    showNotice(t('executors.deleteSuccess'))
    clearSelection()
    await loadList()
  } catch (err) {
    deleteDialog.value = null
    showNotice(t('executors.deleteFailed', { message: errorMessage(err) }), 'warn')
  } finally {
    deleting.value = false
  }
}

function viewAssociatedJobs(): void {
  if (selectedId.value !== null) navigate('tasks', { jobGroup: selectedId.value })
}

function syncNarrow(): void {
  const next = mediaQuery?.matches ?? false
  if (next && !wasNarrow) detailOpen.value = false
  if (!next) detailOpen.value = true
  isNarrow.value = next
  wasNarrow = next
}

async function resetForInstance(): Promise<void> {
  searchAppname.value = ''
  searchTitle.value = ''
  appliedAppname.value = ''
  appliedTitle.value = ''
  page.value = 1
  clearSelection()
  await Promise.all([loadMeta(), loadList()])
}

watch(activeInstanceId, () => void resetForInstance())
watch(
  () => activeInstance.value?.authenticated,
  (authenticated) => {
    if (authenticated) void refreshAll()
    else {
      clearSelection()
      rows.value = []
      total.value = 0
      meta.value = null
    }
  },
)

onMounted(() => {
  mediaQuery = window.matchMedia('(max-width: 960px)')
  syncNarrow()
  mediaQuery.addEventListener('change', syncNarrow)
  void resetForInstance()
})

onBeforeUnmount(() => {
  listSeq += 1
  detailSeq += 1
  jobsSeq += 1
  metaSeq += 1
  listController?.abort()
  detailController?.abort()
  jobsController?.abort()
  metaController?.abort()
  if (noticeTimer) clearTimeout(noticeTimer)
  mediaQuery?.removeEventListener('change', syncNarrow)
})
</script>

<template>
  <div class="view-stack view-wide">
    <header class="panel toolbar">
      <div>
        <h2>{{ t('executors.title') }}</h2>
        <p class="muted">{{ t('executors.subtitle') }}</p>
      </div>
      <div class="toolbar__actions">
        <button class="btn btn--small btn--primary" :disabled="!canLoad" @click="openCreate">
          {{ t('executors.new') }}
        </button>
        <button class="btn btn--small" :disabled="listLoading || !canLoad" @click="refreshAll">
          {{ listLoading ? t('common.refreshing') : t('executors.refresh') }}
        </button>
      </div>
    </header>

    <section v-if="!activeInstance" class="panel">
      <StatePanel kind="empty" :title="t('dashboard.noInstanceTitle')" :message="t('dashboard.noInstanceMessage')" />
      <div class="actions">
        <button class="btn btn--primary" @click="navigate('instances')">
          {{ t('dashboard.goInstances') }}
        </button>
      </div>
    </section>

    <section v-else-if="!activeInstance.authenticated" class="panel">
      <StatePanel
        kind="error"
        :title="t('dashboard.loginRequiredTitle')"
        :message="t('dashboard.loginRequiredMessage')"
      />
      <div class="actions">
        <button class="btn btn--primary" @click="navigate('instances')">
          {{ t('dashboard.goInstances') }}
        </button>
      </div>
    </section>

    <template v-else>
      <p v-if="notice" class="notice" :class="noticeKind === 'warn' ? 'notice--warn' : 'notice--success'">
        {{ notice }}
      </p>

      <div class="exec-workbench">
        <section class="panel exec-list">
          <div class="exec-filters">
            <label class="field">
              <span>{{ t('executors.filterAppname') }}</span>
              <input
                v-model="searchAppname"
                class="input"
                :placeholder="t('executors.searchAppnamePlaceholder')"
                autocomplete="off"
                @keyup.enter="applySearch"
              />
            </label>
            <label class="field">
              <span>{{ t('executors.filterTitle') }}</span>
              <input
                v-model="searchTitle"
                class="input"
                :placeholder="t('executors.searchTitlePlaceholder')"
                autocomplete="off"
                @keyup.enter="applySearch"
              />
            </label>
            <div class="exec-filters__actions">
              <button class="btn btn--small btn--primary" :disabled="listLoading" @click="applySearch">
                {{ t('executors.search') }}
              </button>
              <button class="btn btn--small" :disabled="listLoading" @click="clearSearch">
                {{ t('executors.clearSearch') }}
              </button>
            </div>
          </div>

          <div class="exec-list__meta">
            <span class="muted">{{ t('executors.totalCount', { count: total }) }}</span>
            <select v-model.number="pageSize" class="select select--compact" @change="onPageSizeChange">
              <option v-for="size in pageSizeOptions" :key="size" :value="size">{{ size }}</option>
            </select>
          </div>

          <div v-if="listError" class="exec-list__state">
            <StatePanel kind="error" :title="t('executors.loadFailed')" :message="listError" />
            <button class="btn btn--small" @click="loadList()">{{ t('common.retry') }}</button>
          </div>
          <div v-else-if="listLoading && rows.length === 0" class="exec-list__state">
            <StatePanel kind="loading" :message="t('common.loading')" />
          </div>
          <div v-else-if="rows.length === 0" class="exec-list__state">
            <StatePanel kind="empty" :title="t('executors.empty')" />
          </div>
          <div v-else class="exec-items" :class="{ 'exec-items--loading': listLoading }">
            <button
              v-for="row in rows"
              :key="row.id"
              type="button"
              class="exec-item"
              :class="{ 'exec-item--active': row.id === selectedId }"
              @click="selectExecutor(row.id)"
            >
              <div class="exec-item__top">
                <span class="exec-item__name">{{ rowTitle(row) }}</span>
                <span :class="recordStatus(row).cls">{{ t(recordStatus(row).key) }}</span>
              </div>
              <div class="exec-item__app mono">{{ row.appname }}</div>
              <div class="exec-item__meta">
                <span class="exec-tag">
                  {{ addressTypeOf(row.addressType) === 'manual' ? t('executors.addressTypeManual') : t('executors.addressTypeAuto') }}
                </span>
                <span>{{ rowAddressText(row) }}</span>
                <span :title="addressTypeOf(row.addressType) === 'manual' ? t('executors.noOnlineVerification') : undefined">
                  {{ t('executors.onlineNodes') }}: {{ rowOnlineText(row) }}
                </span>
                <span class="exec-time">{{ formatDateTime(row.updateTime) }}</span>
              </div>
            </button>
          </div>

          <div v-if="total > 0" class="exec-pagination">
            <button class="btn btn--small" :disabled="page <= 1 || listLoading" @click="goPage(page - 1)">
              {{ t('pagination.prev') }}
            </button>
            <span class="muted">{{ t('pagination.page', { page, pages }) }}</span>
            <button class="btn btn--small" :disabled="page >= pages || listLoading" @click="goPage(page + 1)">
              {{ t('pagination.next') }}
            </button>
          </div>
        </section>

        <div v-if="isNarrow && detailOpen" class="exec-detail-backdrop" @click="detailOpen = false" />

        <section
          class="panel exec-detail"
          :class="{ 'exec-detail--open': detailOpen, 'exec-detail--narrow': isNarrow }"
        >
          <div v-if="selectedId === null" class="exec-detail__empty">
            <StatePanel
              kind="empty"
              :title="t('executors.selectHint')"
              :message="t('executors.selectHintMessage')"
            />
          </div>

          <template v-else>
            <header class="exec-detail__head">
              <div class="exec-detail__heading">
                <div class="exec-detail__title-row">
                  <h2>{{ selectedTitle }}</h2>
                  <span :class="selectedStatus.cls">{{ t(selectedStatus.key) }}</span>
                </div>
                <p class="mono muted">{{ selectedAppname }} · #{{ selectedId }}</p>
              </div>
              <div class="exec-detail__actions">
                <button class="btn btn--small" :disabled="!selectedAppname" @click="openCopy">
                  {{ t('executors.copy') }}
                </button>
                <button class="btn btn--small" :disabled="!selectedAppname" @click="openEdit">
                  {{ t('executors.edit') }}
                </button>
                <button
                  class="btn btn--small btn--danger"
                  :disabled="checkingDelete || deleting"
                  @click="requestDelete"
                >
                  {{ checkingDelete ? t('executors.deleteChecking') : t('executors.delete') }}
                </button>
                <button v-if="isNarrow" class="btn btn--small" @click="detailOpen = false">
                  {{ t('executors.detail.close') }}
                </button>
              </div>
            </header>

            <div class="exec-detail__body">
              <p v-if="detailError" class="notice notice--warn">
                {{ detailError }}
                <button class="link-button notice__action" @click="selectedId !== null && loadDetail(selectedId)">
                  {{ t('common.retry') }}
                </button>
              </p>

              <StatePanel
                v-if="detailLoading && !detail"
                kind="loading"
                :message="t('common.loading')"
              />

              <template v-else-if="detail">
                <section class="exec-card">
                  <h3>{{ t('executors.detail.configured') }}</h3>
                  <p class="notice" :class="detailIsManual ? 'notice--warn' : 'notice--info'">
                    {{ detailIsManual ? t('executors.detail.manualHint') : t('executors.detail.autoConfigHint') }}
                  </p>
                  <dl class="exec-kv">
                    <div>
                      <dt>{{ t('executors.name') }}</dt>
                      <dd>{{ detail.title || detail.name || '—' }}</dd>
                    </div>
                    <div>
                      <dt>{{ t('executors.appname') }}</dt>
                      <dd class="mono">{{ detail.appname }}</dd>
                    </div>
                    <div>
                      <dt>{{ t('executors.detail.registration') }}</dt>
                      <dd>
                        <span :class="detailIsManual ? 'status status--muted' : 'status status--success'">
                          {{ detailIsManual ? t('executors.addressTypeManual') : t('executors.addressTypeAuto') }}
                        </span>
                      </dd>
                    </div>
                    <div>
                      <dt>{{ t('executors.detail.configured') }}</dt>
                      <dd>
                        {{ detailIsManual ? t('executors.addressCount', { count: (detail.configured_addresses ?? []).length }) : t('executors.detail.autoConfig') }}
                      </dd>
                    </div>
                    <div>
                      <dt>{{ t('executors.addressList') }}</dt>
                      <dd class="mono">{{ detail.address_list || '—' }}</dd>
                    </div>
                    <div>
                      <dt>{{ t('executors.detail.lastUpdated') }}</dt>
                      <dd>{{ formatDateTime(detail.update_time) }}</dd>
                    </div>
                  </dl>
                </section>

                <section class="exec-card">
                  <header class="exec-card__head">
                    <h3>{{ detailIsManual ? t('executors.detail.nodeAddresses') : t('executors.detail.onlineMachines') }}</h3>
                    <span class="badge">{{ detailNodes.length }}</span>
                  </header>
                  <ul v-if="detailNodes.length > 0" class="exec-node-list">
                    <li v-for="node in detailNodes" :key="node">
                      <span class="status-dot" :class="detailIsManual ? '' : 'status-dot--ok'" />
                      <span class="mono exec-node-list__address">{{ node }}</span>
                      <span v-if="detailIsManual" class="status status--muted">{{ t('executors.noOnlineVerification') }}</span>
                      <span v-else class="status status--success">{{ t('executors.statusOnline') }}</span>
                    </li>
                  </ul>
                  <p v-else class="muted">{{ t('executors.detail.noNodes') }}</p>
                </section>

                <section class="exec-card">
                  <header class="exec-card__head">
                    <h3>{{ t('executors.detail.associatedJobs') }}</h3>
                    <span class="muted">{{ t('executors.detail.jobsCount', { count: jobsTotal }) }}</span>
                  </header>
                  <p v-if="jobsError" class="notice notice--warn">
                    {{ jobsError }}
                    <button class="link-button notice__action" @click="selectedId !== null && loadJobs(selectedId)">
                      {{ t('common.retry') }}
                    </button>
                  </p>
                  <div v-else-if="jobsLoading && jobs.length === 0" class="muted">{{ t('common.loading') }}</div>
                  <p v-else-if="jobs.length === 0" class="muted">{{ t('executors.detail.noJobs') }}</p>
                  <ul v-else class="exec-job-list">
                    <li v-for="job in jobs" :key="job.id">
                      <span class="mono muted">#{{ job.id }}</span>
                      <span class="exec-job-list__name">{{ jobName(job) }}</span>
                      <span class="mono exec-job-list__handler">{{ job.executorHandler || '—' }}</span>
                      <span :class="job.triggerStatus === 1 ? 'status status--success' : 'status status--muted'">
                        {{ job.triggerStatus === 1 ? t('tasks.running') : t('tasks.stopped') }}
                      </span>
                    </li>
                  </ul>
                  <button class="btn btn--small" @click="viewAssociatedJobs">
                    {{ t('executors.detail.viewAllJobs') }}
                  </button>
                </section>
              </template>
            </div>
          </template>
        </section>
      </div>
    </template>

    <ExecutorEditorDrawer
      :open="editorOpen"
      :instance-id="activeInstanceId ?? ''"
      :mode="editorMode"
      :executor="editorRecord"
      :meta="meta"
      @close="editorOpen = false"
      @saved="handleSaved"
    />

    <ConfirmDialog
      :open="deleteDialog !== null"
      :title="deleteDialogTitle"
      :message="deleteDialogMessage"
      :confirm-text="deleteDialog === 'blocked' ? t('executors.detail.viewAllJobs') : t('executors.deleteConfirm')"
      :cancel-text="t('executors.detail.close')"
      :danger="deleteDialog === 'confirm'"
      :production="deleteDialog === 'confirm' && !!activeInstance?.is_production"
      :busy="deleting"
      @confirm="confirmDeletion"
      @cancel="deleteDialog = null"
    />
  </div>
</template>
