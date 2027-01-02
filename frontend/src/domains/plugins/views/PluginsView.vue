<script setup lang="ts">
/**
 * PluginsView：插件管理中心（/plugins，核心路由）。
 *
 * - 「已安装」：卡片列表（状态徽章 / 启停开关 / 更新 / 卸载），点卡片开详情抽屉；
 * - 「市场」：内置目录（编译期嵌入清单）+ 本地 .miyo 包安装（检视确认 → 安装）；
 * - 详情抽屉：元信息 / 权限管理（收权）/ 配置表单（configSchema）/ 运行指标 /
 *   日志（audit 默认置顶）/ 激活失败恢复。
 *
 * UI 与 Miyo 设计体系同源：CSS 变量 + miyo-* 通用类；文案全部走 i18n。
 */
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { open } from '@tauri-apps/plugin-dialog'
import { invoke } from '@tauri-apps/api/core'
import PageHeader from '@/components/navigation/PageHeader.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import Modal from '@/components/ui/Modal.vue'
import StatusBadge, { type StatusTone } from '@/components/ui/StatusBadge.vue'
import SegmentedControl from '@/components/ui/SegmentedControl.vue'
import Switch from '@/components/ui/Switch.vue'
import EmptyState from '@/components/ui/EmptyState.vue'
import Spinner from '@/components/ui/Spinner.vue'
import { useLocaleStore } from '@/stores/locale'
import { useToast } from '@/composables/useToast'
import { usePluginManager } from '@/plugins/manager'
import { highRiskPermissions, lookupPermission } from '@/plugins/permissions'
import { isCompatible, isSdkSupported } from '@/plugins/compatibility'
import { isMarketPlatformSupported, resolveMarketDownloadUrl } from '@/plugins/market'
import { errorText } from '@/utils/errorText'
import type { MarketEntryView } from '@/types/generated/MarketEntryView'
import type { MarketIndexView } from '@/types/generated/MarketIndexView'
import type { PluginCatalogView } from '@/types/generated/PluginCatalogView'
import type { PluginManifest } from '@/types/generated/PluginManifest'
import type { PluginView } from '@/types/generated/PluginView'
import PluginDetailDrawer from '@/domains/plugins/components/PluginDetailDrawer.vue'
import PluginMarketCard from '@/domains/plugins/components/PluginMarketCard.vue'
import PluginMarketFilters from '@/domains/plugins/components/PluginMarketFilters.vue'
import PluginMarketDetailDrawer from '@/domains/plugins/components/PluginMarketDetailDrawer.vue'
import type { MarketCardItem } from '@/domains/plugins/components/marketTypes'

const router = useRouter()
const route = useRoute()
const t = useLocaleStore().t
const toast = useToast()
const manager = usePluginManager()

const IPC_PREFIX = 'plugin:miyo|'

// ---------- 页签 ----------
type CenterTab = 'installed' | 'market'
/** 页签持久化：刷新后回到上次视图（非法值回已安装）。 */
const tab = ref<CenterTab>((() => {
  if (route.query.tab === 'market') return 'market'
  try {
    return localStorage.getItem('miyo.plugins-tab') === 'market' ? 'market' : 'installed'
  } catch {
    return 'installed'
  }
})())
watch(tab, (v) => {
  try {
    localStorage.setItem('miyo.plugins-tab', v)
  } catch {
    // 写失败静默
  }
})

/** 支持 /plugins?tab=market 深链（工作台切换器「浏览插件市场」入口）。 */
function applyTabQuery(): void {
  if (route.query.tab !== 'market') return
  tab.value = 'market'
  void router.replace({ path: route.path, query: { ...route.query, tab: undefined } })
}
watch(() => route.query.tab, applyTabQuery)
const tabItems = computed(() => [
  { value: 'installed', label: t('plugins.tabInstalled') },
  { value: 'market', label: t('plugins.tabMarket') },
])

/** 守卫重定向（停用插件路由访问被拦到这里）：提示 + 清参数。 */
onMounted(() => {
  applyTabQuery()
  void manager.refreshInstalled()
  void loadCatalog()
  void loadMarketIndex()
  if (typeof route.query.blocked === 'string') {
    toast.toast({ type: 'warning', title: t('plugins.routeBlocked', { id: route.query.blocked }) })
    void router.replace({ path: '/plugins' })
  }
})

// ---------- 市场目录 ----------
const catalog = ref<PluginCatalogView[]>([])
const catalogLoading = ref(false)

async function loadCatalog(): Promise<void> {
  catalogLoading.value = true
  try {
    catalog.value = await manager.loadCatalog()
  } finally {
    catalogLoading.value = false
  }
}

// ---------- 官方市场索引（静态；与内置目录合并展示） ----------

const marketEntries = ref<MarketEntryView[]>([])
/** 市场索引信任级：official（官方签名）/ unsigned（随应用静态分发）。 */
const marketTrust = ref<'official' | 'unsigned'>('unsigned')
/** 宿主平台键（后端下发，与 manifest.platforms 同口径）。 */
const hostPlatform = ref('')
const marketQuery = ref('')
const marketCategory = ref('all')
const categories = computed(() => {
  const set = new Set<string>()
  for (const e of marketEntries.value) set.add(e.category)
  return ['all', ...[...set].sort()]
})

async function loadMarketIndex(): Promise<void> {
  try {
    const view = await invoke<MarketIndexView>(`${IPC_PREFIX}plugin_market_index`)
    marketEntries.value = view.plugins
    marketTrust.value = view.trust === 'official' ? 'official' : 'unsigned'
    hostPlatform.value = view.platform ?? ''
  } catch {
    marketEntries.value = [] // 索引缺失不阻塞市场页（内置目录仍可用）
    marketTrust.value = 'unsigned'
    hostPlatform.value = ''
  }
}

/** 市场渲染模型：索引条目优先，命中内置目录时用目录卡片（可安装/更新）。 */
const marketItems = computed(() => {
  const q = marketQuery.value.trim().toLowerCase()
  const installedList = manager.installedList
  return marketEntries.value
    .filter((e) => marketCategory.value === 'all' || e.category === marketCategory.value)
    .filter((e) => {
      if (!q) return true
      return (
        e.name.toLowerCase().includes(q) ||
        e.id.toLowerCase().includes(q) ||
        e.description.toLowerCase().includes(q) ||
        e.authors.some((author) => author.toLowerCase().includes(q))
      )
    })
    .map<MarketCardItem>((entry) => {
      const catalogEntry = catalog.value.find((c) => c.manifest.id === entry.id) ?? null
      const installedView = installedList.find((e) => e.view.id === entry.id) ?? null
      const compatible =
        catalogEntry?.compatible ??
        (isCompatible(entry.min_app_version, manager.appVersionCached()) &&
          isSdkSupported(entry.sdk_version))
      return {
        entry,
        catalogEntry,
        installed: Boolean(installedView) || Boolean(catalogEntry?.installed),
        compatible,
        platformSupported: isMarketPlatformSupported(entry, hostPlatform.value),
        downloadUrl: resolveMarketDownloadUrl(entry, hostPlatform.value),
        builtin: Boolean(catalogEntry),
      }
    })
})

function clearMarketFilters(): void {
  marketQuery.value = ''
  marketCategory.value = 'all'
}
async function copyDownloadUrl(url: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(url)
    toast.success(t('plugins.copiedToast'))
  } catch {
    toast.error(t('plugins.copyDownloadUrl'))
  }
}

// ---------- 安装 / 更新 / 卸载 ----------

const installing = ref(false)
async function onInstall(entry: PluginCatalogView): Promise<void> {
  installing.value = true
  try {
    await manager.installBuiltin(entry.manifest.id)
    // 安装成功即启用（内置插件可信；权限已在卡片下方列明）。
    await manager.enable(entry.manifest.id)
    toast.success(t('plugins.installedToast', { name: displayNameOf(entry.manifest) }))
    await loadCatalog()
  } catch (e) {
    toast.error(t('plugins.installFailed'), { message: errorText(e) })
  } finally {
    installing.value = false
  }
}

async function onUpdate(entry: PluginCatalogView): Promise<void> {
  installing.value = true
  try {
    await manager.updateBuiltin(entry.manifest.id)
    toast.success(t('plugins.updatedToast', { name: displayNameOf(entry.manifest) }))
    await loadCatalog()
  } catch (e) {
    toast.error(t('plugins.updateFailed'), { message: errorText(e) })
  } finally {
    installing.value = false
  }
}

/** 待卸载插件（确认弹窗）。 */
const uninstallTarget = ref<PluginView | null>(null)
/** 「保留插件数据」勾选（默认保留：沿用既有口径；取消勾选 = 深度清理）。 */
const uninstallKeepData = ref(true)
function askUninstall(view: PluginView): void {
  uninstallKeepData.value = true
  uninstallTarget.value = view
}
async function confirmUninstall(): Promise<void> {
  const target = uninstallTarget.value
  if (!target) return
  try {
    await manager.uninstall(target.id, uninstallKeepData.value)
    toast.success(t('plugins.uninstalledToast', { name: displayNameOf(target.manifest) }))
    await loadCatalog()
  } catch (e) {
    toast.error(t('plugins.uninstallFailed'), { message: errorText(e) })
  } finally {
    uninstallTarget.value = null
  }
}

// ---------- 启停 ----------

const toggling = ref<string | null>(null)
async function onToggle(view: PluginView, enabled: boolean): Promise<void> {
  toggling.value = view.id
  try {
    if (enabled) await manager.enable(view.id)
    else await manager.disable(view.id)
    await manager.refreshInstalled()
    await loadCatalog()
  } catch (e) {
    toast.error(t(enabled ? 'plugins.enableFailed' : 'plugins.disableFailed'), {
      message: errorText(e),
    })
    await manager.refreshInstalled()
  } finally {
    toggling.value = null
  }
}

/** 激活失败恢复（error 态卡片按钮）。 */
async function onRecover(view: PluginView): Promise<void> {
  try {
    await manager.retryActivate(view.id)
    await manager.refreshInstalled()
    toast.success(t('plugins.recoveredToast'))
  } catch (e) {
    toast.error(t('plugins.recoverFailed'), { message: errorText(e) })
  }
}

// ---------- 本地包安装（检视确认流） ----------

const inspection = ref<{
  manifest: PluginManifest
  integrity: string
  signed: boolean
  origin: string
  path: string
} | null>(null)
const trustUnsigned = ref(false)
/** 本地 / 远程包安装后是否立即启用（默认开启；与「安装并启用」口径一致）。 */
const enableAfterInstall = ref(true)
const inspecting = ref(false)
/** 检视用途：install（本地新装）/ update（本地包更新）/ remote（市场远程）。 */
const inspectMode = ref<'install' | 'update' | 'remote'>('install')
const remoteInspecting = ref<string | null>(null)
/** High 风险权限单独确认（用户勾选后安装 / 更新按钮才可用；每次检视重置）。 */
const highRiskConfirmed = ref(false)
/** 当前检视包声明的 High 风险权限（空 = 无需单独确认）。 */
const inspectionHighRisk = computed(() =>
  inspection.value ? highRiskPermissions(inspection.value.manifest.permissions) : [],
)

/** 市场远程安装：下载 → 检视缓存（后端）→ 复用确认弹窗 → 确认后从缓存安装。 */
async function onRemoteInstall(entry: MarketEntryView, url: string): Promise<void> {
  if (!url) return
  remoteInspecting.value = entry.id
  try {
    const info = await invoke<{
      manifest: PluginManifest
      integrity: string
      signed: boolean
      origin: string
    }>(`${IPC_PREFIX}plugin_inspect_from_url`, { url })
    inspectMode.value = 'remote'
    inspection.value = { ...info, path: url }
    trustUnsigned.value = false
    enableAfterInstall.value = true
    highRiskConfirmed.value = false
  } catch (e) {
    toast.error(t('plugins.downloadFailed'), { message: errorText(e) })
  } finally {
    remoteInspecting.value = null
  }
}

async function pickAndInspect(mode: 'install' | 'update' = 'install'): Promise<void> {
  inspectMode.value = mode
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [{ name: 'Miyo Plugin', extensions: ['miyo', 'json'] }],
  })
  if (typeof picked !== 'string') return
  inspecting.value = true
  try {
    const info = await invoke<{
      manifest: PluginManifest
      integrity: string
      signed: boolean
      origin: string
    }>(`${IPC_PREFIX}plugin_inspect_package`, { path: picked })
    inspection.value = { ...info, path: picked }
    trustUnsigned.value = false
    enableAfterInstall.value = true
    highRiskConfirmed.value = false
  } catch (e) {
    toast.error(t('plugins.inspectFailed'), { message: errorText(e) })
  } finally {
    inspecting.value = false
  }
}

const installFileBusy = ref(false)
async function confirmInstallFile(): Promise<void> {
  const pkg = inspection.value
  if (!pkg) return
  if (!pkg.signed && !trustUnsigned.value) return
  // High 风险权限单独确认（PERMISSIONS.md 口径：确认页明示 + High 单独勾选）
  if (inspectionHighRisk.value.length > 0 && !highRiskConfirmed.value) return
  installFileBusy.value = true
  const mode = inspectMode.value
  const name = displayNameOf(pkg.manifest)
  try {
    let view: PluginView
    if (mode === 'remote') {
      view = await invoke<PluginView>(`${IPC_PREFIX}plugin_install_from_cached`, {
        url: pkg.path,
        trustUnsigned: !pkg.signed,
      })
    } else if (mode === 'update') {
      view = await invoke<PluginView>(`${IPC_PREFIX}plugin_update_from_path`, {
        path: pkg.path,
        trustUnsigned: !pkg.signed,
      })
    } else {
      view = await invoke<PluginView>(`${IPC_PREFIX}plugin_install_from_path`, {
        path: pkg.path,
        trustUnsigned: !pkg.signed,
      })
    }
    inspection.value = null
    await manager.refreshInstalled()
    tab.value = 'installed'
    if (mode === 'update') {
      toast.success(t('plugins.updatedToast', { name }))
      return
    }
    // 后端安装命令只落 installed 态（启用需过兼容性 / 完整性 / 依赖复核并激活）；
    // 默认勾选「安装后立即启用」时在此补齐启用，保证 Toast 与真实状态一致。
    if (!enableAfterInstall.value) {
      toast.success(t('plugins.installedOnlyToast', { name }))
      return
    }
    try {
      await manager.enable(view.id)
      await manager.refreshInstalled()
      toast.success(t('plugins.installedToast', { name }))
    } catch (e) {
      toast.warning(t('plugins.installEnableFailedToast', { name }), {
        message: errorText(e),
        duration: 6000,
        action: { label: t('plugins.enableAction'), run: () => void retryEnable(view.id, name) },
      })
    }
  } catch (e) {
    toast.error(t(mode === 'update' ? 'plugins.updateFailed' : 'plugins.installFailed'), {
      message: errorText(e),
    })
  } finally {
    installFileBusy.value = false
  }
}

/** 安装成功但启用失败后的一键重试（Toast 动作按钮）。 */
async function retryEnable(id: string, name: string): Promise<void> {
  try {
    await manager.enable(id)
    await manager.refreshInstalled()
    toast.success(t('plugins.installedToast', { name }))
  } catch (e) {
    toast.error(t('plugins.enableFailed'), { message: errorText(e) })
  }
}

// ---------- 本地包回滚（确认流） ----------

const rollbackTarget = ref<PluginView | null>(null)
async function confirmRollback(): Promise<void> {
  const target = rollbackTarget.value
  if (!target) return
  try {
    const done = await invoke<{ version: string }>(`${IPC_PREFIX}plugin_rollback`, { id: target.id })
    toast.success(t('plugins.rollbackDoneToast', { version: done.version }))
    await manager.refreshInstalled()
    await loadCatalog()
  } catch (e) {
    toast.error(t('plugins.rollbackFailed'), { message: errorText(e) })
  } finally {
    rollbackTarget.value = null
  }
}

// ---------- 展示辅助 ----------

function displayNameOf(manifest: PluginManifest): string {
  return manifest.name_key ? t(manifest.name_key) : manifest.name
}
function descriptionOf(manifest: PluginManifest): string {
  return manifest.description_key ? t(manifest.description_key) : manifest.description
}
function stateTone(view: PluginView): StatusTone {
  if (view.state === 'error') return 'fail'
  return view.enabled ? 'ok' : 'wait'
}
function stateLabel(view: PluginView): string {
  if (view.state === 'error') return t('plugins.stateError')
  return view.enabled ? t('plugins.stateActive') : t('plugins.stateInstalled')
}
function kindLabel(view: PluginView): string {
  return view.kind === 'ui' ? t('plugins.kindUi') : t('plugins.kindSidecar')
}
function sourceLabel(view: PluginView): string {
  return view.source === 'builtin' ? t('plugins.sourceBuiltin') : t('plugins.sourceLocal')
}
function iconOf(manifest: PluginManifest): string | null {
  if (!manifest.icon) return null
  return manifest.icon
}
// ---------- 详情抽屉 ----------
const detailOpen = ref(false)
const detailId = ref<string | null>(null)
function openDetail(view: PluginView): void {
  detailId.value = view.id
  detailOpen.value = true
}
function closeDetail(): void {
  detailOpen.value = false
  detailId.value = null
}

// ---------- 市场插件详情抽屉 ----------
const marketDetailOpen = ref(false)
const marketDetail = ref<MarketCardItem | null>(null)
function openMarketDetail(item: MarketCardItem): void {
  marketDetail.value = item
  marketDetailOpen.value = true
}
function closeMarketDetail(): void {
  marketDetailOpen.value = false
  marketDetail.value = null
}
async function installMarketEntry(entry: PluginCatalogView): Promise<void> {
  closeMarketDetail()
  await onInstall(entry)
}
async function updateMarketEntry(entry: PluginCatalogView): Promise<void> {
  closeMarketDetail()
  await onUpdate(entry)
}
async function remoteInstallMarketEntry(entry: MarketEntryView, url: string): Promise<void> {
  closeMarketDetail()
  await onRemoteInstall(entry, url)
}
function viewInstalledFromMarket(pluginId: string): void {
  closeMarketDetail()
  tab.value = 'installed'
  detailId.value = pluginId
  detailOpen.value = true
}
</script>

<template>
  <div class="pg-root">
    <PageHeader :title="t('plugins.title')">
      <SegmentedControl v-model="tab" :options="tabItems" size="sm" />
      <template #actions>
        <button
          class="miyo-btn miyo-btn-sm pg-import-btn"
          type="button"
          :title="t('plugins.installFromFile')"
          :aria-label="t('plugins.installFromFile')"
          @click="pickAndInspect('install')"
        >
          <Icon name="file-plus" :size="14" />
          <span>{{ t('plugins.importPackage') }}</span>
        </button>
      </template>
    </PageHeader>

    <main class="pg-body">
      <!-- 已安装 -->
      <section v-if="tab === 'installed'" class="pg-list" aria-label="installed">
        <EmptyState
          v-if="manager.installedList.length === 0"
          icon="package"
          :title="t('plugins.emptyInstalled')"
          :description="t('plugins.emptyInstalledHint')"
        >
          <button class="miyo-btn miyo-btn-sm" type="button" @click="tab = 'market'">
            {{ t('plugins.browseMarket') }}
          </button>
        </EmptyState>
        <article
          v-for="e in manager.installedList"
          :key="e.view.id"
          class="pg-card"
          :class="{ 'pg-card-error': e.view.state === 'error' }"
        >
          <button class="pg-card-main" type="button" @click="openDetail(e.view)">
            <img v-if="iconOf(e.view.manifest)?.startsWith('data:image/')" class="pg-icon" :src="iconOf(e.view.manifest)!" alt="" />
            <Icon v-else-if="iconOf(e.view.manifest)" :name="(iconOf(e.view.manifest) as never)" :size="18" />
            <div class="pg-card-text">
              <div class="pg-card-title">
                <span class="pg-name">{{ displayNameOf(e.view.manifest) }}</span>
                <span class="pg-ver">v{{ e.view.version }}</span>
                <span class="pg-src">{{ sourceLabel(e.view) }}</span>
                <StatusBadge :tone="stateTone(e.view)" :label="stateLabel(e.view)" />
              </div>
              <p class="pg-desc">{{ descriptionOf(e.view.manifest) }}</p>
              <div class="pg-meta">
                <span>{{ kindLabel(e.view) }}</span>
                <span>·</span>
                <span>{{ e.view.manifest.authors.join(', ') || '—' }}</span>
                <span>·</span>
                <span>{{ e.view.granted_permissions.length }} {{ t('plugins.permCount') }}</span>
                <template v-if="e.lastActivateMs !== null">
                  <span>·</span>
                  <span>{{ t('plugins.activateMs', { ms: e.lastActivateMs }) }}</span>
                </template>
              </div>
              <p v-if="e.view.state === 'error' && e.view.error" class="pg-err" role="alert">
                {{ e.view.error.message }}
              </p>
            </div>
          </button>
          <div class="pg-card-actions" @click.stop>
            <button
              v-if="e.view.state === 'error'"
              class="miyo-btn miyo-btn-sm"
              type="button"
              @click="onRecover(e.view)"
            >
              {{ t('plugins.recover') }}
            </button>
            <button
              v-if="e.view.source !== 'builtin'"
              class="miyo-btn miyo-btn-sm"
              type="button"
              :title="t('plugins.updateFromPath')"
              @click="pickAndInspect('update')"
            >
              {{ t('plugins.updateFromPath') }}
            </button>
            <Switch
              :model-value="e.view.enabled"
              size="sm"
              :disabled="toggling === e.view.id"
              :label="t(e.view.enabled ? 'plugins.disableAction' : 'plugins.enableAction')"
              @change="onToggle(e.view, $event)"
            />
            <IconButton
              v-if="e.view.source !== 'builtin'"
              name="history"
              :size="15"
              :title="t('plugins.rollback')"
              @click="rollbackTarget = e.view"
            />
            <IconButton name="trash" :size="15" tone="danger" :title="t('plugins.uninstallAction')" @click="askUninstall(e.view)" />
          </div>
        </article>
      </section>

      <!-- 市场 -->
      <section v-else class="pg-list pg-market-list" aria-label="market">
        <PluginMarketFilters
          v-model:query="marketQuery"
          v-model:category="marketCategory"
          :categories="categories"
          :total-count="marketEntries.length"
          :result-count="marketItems.length"
          :trust="marketTrust"
          @clear="clearMarketFilters"
        />
        <div v-if="catalogLoading" class="pg-loading" role="status" aria-live="polite">
          <Spinner />
          <span>{{ t('plugins.loadingMarket') }}</span>
        </div>
        <EmptyState
          v-else-if="marketEntries.length === 0"
          icon="package"
          :title="t('plugins.emptyMarket')"
          :description="t('plugins.emptyMarketHint')"
        />
        <EmptyState
          v-else-if="marketItems.length === 0"
          icon="search"
          :title="t('plugins.marketNoResultsTitle')"
          :description="t('plugins.marketNoResultsHint')"
        >
          <button class="miyo-btn miyo-btn-sm" type="button" @click="clearMarketFilters">
            {{ t('plugins.marketClearFilters') }}
          </button>
        </EmptyState>
        <template v-else>
          <PluginMarketCard
            v-for="item in marketItems"
            :key="item.entry.id"
            :item="item"
            :app-version="manager.appVersionCached()"
            :installing="installing"
            :remote-busy="remoteInspecting === item.entry.id"
            @install="onInstall"
            @update="onUpdate"
            @remote-install="onRemoteInstall"
            @copy="copyDownloadUrl"
            @details="openMarketDetail"
          />
        </template>
        <p class="pg-market-guide">{{ t('plugins.marketSourceGuide') }}</p>
      </section>
    </main>

    <!-- 详情抽屉 -->
    <PluginDetailDrawer
      :open="detailOpen"
      :plugin-id="detailId"
      @close="closeDetail"
      @changed="() => { void manager.refreshInstalled(); void loadCatalog() }"
    />

    <!-- 市场插件详情抽屉 -->
    <PluginMarketDetailDrawer
      :open="marketDetailOpen"
      :item="marketDetail"
      :app-version="manager.appVersionCached()"
      :host-platform="hostPlatform"
      :installing="installing"
      :remote-busy="remoteInspecting !== null && remoteInspecting === marketDetail?.entry.id"
      @close="closeMarketDetail"
      @install="installMarketEntry"
      @update="updateMarketEntry"
      @remote-install="remoteInstallMarketEntry"
      @copy="copyDownloadUrl"
      @view-installed="viewInstalledFromMarket"
    />

    <!-- 卸载确认 -->
    <Modal :open="!!uninstallTarget" :title="t('plugins.uninstallTitle')" width="440px" @update:open="(v: boolean) => { if (!v) uninstallTarget = null }">
      <p class="pg-confirm-text">
        {{ t('plugins.uninstallConfirm', { name: uninstallTarget ? displayNameOf(uninstallTarget.manifest) : '' }) }}
      </p>
      <p class="pg-confirm-hint">{{ t('plugins.uninstallHint') }}</p>
      <label class="pg-keep-data">
        <Switch v-model="uninstallKeepData" size="sm" :label="t('plugins.keepData')" />
        <span class="pg-keep-data-text">
          {{ t('plugins.keepData') }}
          <span class="pg-keep-data-hint">{{ t('plugins.keepDataHint') }}</span>
        </span>
      </label>
      <template #footer>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="uninstallTarget = null">
          {{ t('common.cancel') }}
        </button>
        <button class="miyo-btn miyo-btn-sm miyo-btn-danger" type="button" @click="confirmUninstall">
          {{ t('plugins.uninstallAction') }}
        </button>
      </template>
    </Modal>

    <!-- 回滚确认 -->
    <Modal
      :open="!!rollbackTarget"
      :title="t('plugins.rollbackConfirmTitle')"
      width="440px"
      @update:open="(v: boolean) => { if (!v) rollbackTarget = null }"
    >
      <p class="pg-confirm-text">
        {{
          t('plugins.rollbackConfirmBody', {
            version: rollbackTarget ? `v${rollbackTarget.version}` : '',
            at: rollbackTarget ? rollbackTarget.updated_at : '',
          })
        }}
      </p>
      <template #footer>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="rollbackTarget = null">
          {{ t('common.cancel') }}
        </button>
        <button class="miyo-btn miyo-btn-sm miyo-btn-danger" type="button" @click="confirmRollback">
          {{ t('plugins.rollback') }}
        </button>
      </template>
    </Modal>

    <!-- 本地包安装确认 -->
    <Modal
      :open="!!inspection"
      :title="inspectMode === 'update' ? t('plugins.updateFromPath') : t('plugins.inspectTitle')"
      width="520px"
      @update:open="(v: boolean) => { if (!v) inspection = null }"
    >
      <template v-if="inspection">
        <div class="pg-inspect-head">
          <strong>{{ displayNameOf(inspection.manifest) }}</strong>
          <span class="pg-ver">v{{ inspection.manifest.version }}</span>
          <span class="pg-src">{{
            inspection.origin === 'package'
              ? t('plugins.originPackage')
              : inspection.origin === 'remote'
                ? t('plugins.originRemote')
                : t('plugins.originDirectory')
          }}</span>
          <StatusBadge :tone="inspection.signed ? 'ok' : 'warn'" :label="inspection.signed ? t('plugins.signed') : t('plugins.unsigned')" />
        </div>
        <p class="pg-desc">{{ descriptionOf(inspection.manifest) }}</p>
        <div class="pg-inspect-section">{{ t('plugins.permSection') }}</div>
        <ul class="pg-perm-list">
          <li v-for="p in inspection.manifest.permissions" :key="p" class="pg-perm-item">
            <span class="pg-perm-chip" :class="`risk-${lookupPermission(p)?.risk ?? 'low'}`">
              {{ t(lookupPermission(p)?.labelKey ?? 'plugins.permUnknown') }}
            </span>
            <span class="pg-perm-id">{{ p }}</span>
          </li>
        </ul>
        <!-- High 风险权限单独确认（文档承诺项）：存在 High 声明时必须显式勾选，
             安装 / 更新按钮才可用——与未签名信任勾选相互独立。 -->
        <label v-if="inspectionHighRisk.length > 0" class="pg-trust pg-trust-high">
          <input v-model="highRiskConfirmed" type="checkbox" />
          <span>{{ t('plugins.confirmHighRisk', { count: inspectionHighRisk.length }) }}</span>
        </label>
        <label v-if="!inspection.signed" class="pg-trust">
          <input v-model="trustUnsigned" type="checkbox" />
          <span>{{ t('plugins.trustUnsigned') }}</span>
        </label>
        <label v-if="inspectMode !== 'update'" class="pg-trust">
          <input v-model="enableAfterInstall" type="checkbox" />
          <span>{{ t('plugins.enableAfterInstall') }}</span>
        </label>
        <p class="pg-integrity" :title="inspection.integrity">
          {{ t('plugins.integrityLabel') }}: {{ inspection.integrity.slice(0, 16) }}…
        </p>
      </template>
      <template #footer>
        <button class="miyo-btn miyo-btn-sm" type="button" @click="inspection = null">
          {{ t('common.cancel') }}
        </button>
        <button
          class="miyo-btn miyo-btn-sm miyo-btn-primary"
          type="button"
          :disabled="
            installFileBusy ||
            (!inspection?.signed && !trustUnsigned) ||
            (inspectionHighRisk.length > 0 && !highRiskConfirmed)
          "
          @click="confirmInstallFile"
        >
          {{
            t(
              inspectMode === 'update'
                ? 'plugins.updateFromPath'
                : enableAfterInstall
                  ? 'plugins.installConfirm'
                  : 'plugins.installOnlyConfirm',
            )
          }}
        </button>
      </template>
    </Modal>
  </div>
</template>

<style scoped>
.pg-root {
  display: flex;
  flex-direction: column;
  height: 100vh;
  min-height: 0;
  background: var(--bg-app);
  color: var(--text-1);
}

.pg-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 20px 24px 40px;
}

.pg-list {
  display: flex;
  flex-direction: column;
  gap: 12px;
  max-width: 1040px;
  margin: 0 auto;
}

.pg-market-list {
  gap: 14px;
}
.pg-market-guide {
  font-size: var(--fs-xs);
  color: var(--text-3);
  text-align: center;
  padding: 8px 0 16px;
}
.pg-loading {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 40px 0;
  color: var(--text-3);
  font-size: var(--fs-xs);
}

/* 卡片：与项目卡同族视觉（elevated 面板 + 悬停提升） */
.pg-card {
  display: flex;
  align-items: stretch;
  gap: 4px;
  padding: 14px 16px;
  background: var(--bg-elevated);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  transition: border-color var(--dur) var(--ease), box-shadow var(--dur) var(--ease);
}
.pg-card:hover {
  border-color: var(--border-strong);
  box-shadow: var(--shadow);
}
.pg-card-error {
  border-color: color-mix(in srgb, var(--danger) 45%, var(--border));
}

.pg-card-main {
  flex: 1;
  min-width: 0;
  display: flex;
  gap: 12px;
  padding: 0;
  border: none;
  background: none;
  font-family: inherit;
  color: inherit;
  text-align: left;
  cursor: pointer;
}
.pg-card-static {
  cursor: default;
}

.pg-icon {
  width: 34px;
  height: 34px;
  flex: none;
  border-radius: var(--radius-md);
  object-fit: contain;
  background: var(--bg-hover);
}
.pg-icon--fallback {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--border);
  color: var(--text-3);
}

.pg-card-text {
  flex: 1;
  min-width: 0;
}

.pg-card-title {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
.pg-name {
  font-size: var(--fs-md);
  font-weight: 600;
}
.pg-ver {
  font-size: var(--fs-xs);
  color: var(--text-3);
  font-family: var(--font-mono);
}
.pg-src {
  font-size: var(--fs-2xxs);
  padding: 1px 6px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  color: var(--text-3);
  background: var(--bg-hover);
}

.pg-desc {
  margin: 4px 0 0;
  font-size: var(--fs-sm);
  color: var(--text-2);
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}

.pg-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 6px;
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.pg-err {
  margin: 6px 0 0;
  font-size: var(--fs-xs);
  color: var(--danger);
}

.pg-card-actions {
  flex: none;
  display: flex;
  align-items: center;
  gap: 10px;
}

/* 卸载「保留插件数据」勾选行 */
.pg-keep-data {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  margin-top: 10px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  cursor: pointer;
}
.pg-keep-data-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: var(--fs-xs);
  color: var(--text-1);
}
.pg-keep-data-hint {
  font-size: var(--fs-xxs);
  color: var(--text-3);
}

/* 权限 chip（风险着色） */
.pg-perms-row {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  margin-top: 10px;
  padding-top: 9px;
  border-top: 1px solid var(--border);
}
.pg-perm-chip {
  font-size: var(--fs-2xxs);
  padding: 2px 8px;
  border-radius: var(--radius-pill);
  border: 1px solid var(--border);
  background: var(--bg-hover);
  color: var(--text-2);
}
.pg-perm-chip.risk-medium {
  border-color: color-mix(in srgb, var(--warning) 55%, transparent);
  color: var(--warning);
  background: var(--warning-tint);
}
.pg-perm-chip.risk-high {
  border-color: color-mix(in srgb, var(--danger) 55%, transparent);
  color: var(--danger);
  background: color-mix(in srgb, var(--danger) 8%, transparent);
}

/* 卸载 / 安装确认弹层 */
.pg-confirm-text {
  margin: 0 0 8px;
  font-size: var(--fs-sm);
  color: var(--text-1);
}
.pg-confirm-hint {
  margin: 0;
  font-size: var(--fs-xs);
  color: var(--text-3);
}

.pg-inspect-head {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  margin-bottom: 6px;
}
.pg-inspect-section {
  margin: 14px 0 6px;
  font-size: var(--fs-xs);
  color: var(--text-3);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
.pg-perm-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.pg-perm-item {
  display: flex;
  align-items: center;
  gap: 10px;
}
.pg-perm-id {
  font-size: var(--fs-xs);
  color: var(--text-3);
  font-family: var(--font-mono);
}
.pg-trust {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 12px;
  font-size: var(--fs-xs);
  color: var(--text-2);
  cursor: pointer;
}
/* High 风险确认行：危险色强调（与权限 chip 的 risk-high 同色系）。 */
.pg-trust-high {
  color: var(--danger);
}
.pg-integrity {
  margin: 10px 0 0;
  font-size: var(--fs-xs);
  color: var(--text-3);
  font-family: var(--font-mono);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pg-import-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  white-space: nowrap;
}

@media (max-width: 640px) {
  .pg-body {
    padding: 12px 12px 32px;
  }
  .pg-import-btn {
    width: var(--h-md);
    padding: 0;
    justify-content: center;
  }
  .pg-import-btn span {
    display: none;
  }
}

</style>
