<script setup lang="ts">
/**
 * WorkbenchSwitcher：PageHeader / WorkspaceView 顶栏内的紧凑工作台切换器。
 *
 * - 核心工作台：API 调试 / 集成测试 / 实时调试 / AI 自动化测试 / 插件中心；
 * - 插件工作台：直接读取 PluginManager 的 activeNavItems 运行时注册表——
 *   未安装不出现、已安装未启用不出现、停用 / 卸载自动消失，图标取 manifest /
 *   SDK 声明（data URI 走 <img>，IconName 走 Icon）。
 * - 切换走 router.push：保留 Pinia 内项目选择与模块状态，页面自身的离开守卫
 *   （未保存确认）与插件路由守卫照常生效；不新增常驻侧栏。
 */
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import Icon, { type IconName } from '@/components/ui/Icon.vue'
import { useLocaleStore } from '@/stores/locale'
import { usePluginManager } from '@/plugins/manager'
import { pushEscHandler } from '@/utils/escStack'

interface WorkbenchEntry {
  key: string
  label: string
  icon: string
  route: string
  isPlugin: boolean
}

const props = withDefaults(
  defineProps<{
    /** PageHeader 等已带页面标题的顶栏：触发器只显示通用「工作台」文案，避免与标题重复。 */
    genericLabel?: boolean
  }>(),
  { genericLabel: false },
)

const route = useRoute()
const router = useRouter()
const t = useLocaleStore().t
const pluginManager = usePluginManager()

const open = ref(false)
const rootEl = ref<HTMLElement | null>(null)
const triggerEl = ref<HTMLButtonElement | null>(null)
const menuPlacement = ref<'down' | 'up'>('down')
const menuAlign = ref<'left' | 'right'>('left')
const menuMaxHeight = ref(420)
let disposeEsc: (() => void) | null = null

const coreItems = computed<WorkbenchEntry[]>(() => [
  {
    key: 'dashboard',
    label: t('pnav.dashboard'),
    icon: 'gauge',
    route: '/projects',
    isPlugin: false,
  },
  {
    key: 'workspace',
    label: t('nav.workbench.api'),
    icon: 'terminal',
    route: '/workspace',
    isPlugin: false,
  },
  {
    key: 'integration',
    label: t('nav.workbench.integration'),
    icon: 'beaker',
    route: '/integration',
    isPlugin: false,
  },
  {
    key: 'realtime',
    label: t('nav.workbench.realtime'),
    icon: 'globe',
    route: '/realtime',
    isPlugin: false,
  },
  {
    key: 'ai-test',
    label: t('nav.workbench.ai'),
    icon: 'zap',
    route: '/ai-test',
    isPlugin: false,
  },
  {
    key: 'plugins',
    label: t('nav.workbench.pluginsCenter'),
    icon: 'plug',
    route: '/plugins',
    isPlugin: false,
  },
])

/** 激活态插件工作台（PluginManager 运行时注册表，响应式）。 */
const pluginItems = computed<WorkbenchEntry[]>(() =>
  pluginManager.activeNavItems.map(({ item, pluginId }) => ({
    key: `plugin-${pluginId}-${item.id}`,
    label: item.label_key ? t(item.label_key) : (item.label ?? pluginId),
    icon: item.icon ?? 'package',
    route: item.route,
    isPlugin: true,
  })),
)

const activeEntry = computed(
  () =>
    [...coreItems.value, ...pluginItems.value].find((e) => route.path === e.route) ?? null,
)

const triggerLabel = computed(() =>
  props.genericLabel
    ? t('nav.workbench.label')
    : (activeEntry.value?.label ?? t('nav.workbench.label')),
)

const KNOWN_ICONS = new Set<string>([
  'terminal',
  'beaker',
  'globe',
  'zap',
  'plug',
  'package',
  'server',
  'gauge',
  'code',
  'settings',
  'history',
  'layout-grid',
])
function iconOf(item: WorkbenchEntry): IconName {
  return KNOWN_ICONS.has(item.icon) ? (item.icon as IconName) : 'package'
}

function closeMenu(): void {
  open.value = false
}

/** 根据窗口边缘调整菜单方向与最大高度，避免溢出视口或遮挡关键区域。 */
function updateMenuPosition(): void {
  const rect = triggerEl.value?.getBoundingClientRect()
  if (!rect) return
  const margin = 8
  const below = window.innerHeight - rect.bottom - margin
  const above = rect.top - margin
  if (below >= 220 || below >= above) {
    menuPlacement.value = 'down'
    menuMaxHeight.value = Math.min(420, Math.max(160, below))
  } else {
    menuPlacement.value = 'up'
    menuMaxHeight.value = Math.min(420, Math.max(160, above))
  }
  menuAlign.value = rect.left + 224 > window.innerWidth - margin ? 'right' : 'left'
}

function onViewportResize(): void {
  if (open.value) updateMenuPosition()
}

function toggleMenu(): void {
  open.value = !open.value
}

async function selectItem(item: WorkbenchEntry): Promise<void> {
  closeMenu()
  if (route.path === item.route) return
  try {
    await router.push(item.route)
  } catch {
    // 导航被守卫取消（未保存内容确认 / 插件停用）时保持当前页面
  }
}

async function openPluginMarket(): Promise<void> {
  closeMenu()
  try {
    await router.push({ path: '/plugins', query: { tab: 'market' } })
  } catch {
    // 导航被守卫取消时保持当前页面
  }
}

function onDocMouseDown(e: MouseEvent): void {
  if (!open.value) return
  const root = rootEl.value
  if (root && e.target instanceof Node && root.contains(e.target)) return
  closeMenu()
}

watch(open, async (isOpen) => {
  disposeEsc?.()
  disposeEsc = isOpen ? pushEscHandler(() => closeMenu()) : null
  if (isOpen) {
    await nextTick()
    updateMenuPosition()
    window.addEventListener('resize', onViewportResize)
  } else {
    window.removeEventListener('resize', onViewportResize)
  }
})

watch(
  () => route.path,
  () => closeMenu(),
)

onMounted(() => {
  document.addEventListener('mousedown', onDocMouseDown, true)
})
onBeforeUnmount(() => {
  document.removeEventListener('mousedown', onDocMouseDown, true)
  window.removeEventListener('resize', onViewportResize)
  disposeEsc?.()
  disposeEsc = null
})
</script>

<template>
  <div ref="rootEl" class="wb-switcher">
    <button
      ref="triggerEl"
      type="button"
      class="wb-trigger"
      :class="{ open }"
      :title="t('nav.workbench.switch')"
      :aria-label="t('nav.workbench.switch')"
      aria-haspopup="menu"
      :aria-expanded="open"
      @click="toggleMenu"
    >
      <img
        v-if="activeEntry?.icon.startsWith('data:image/')"
        class="wb-trigger-img"
        :src="activeEntry.icon"
        alt=""
        aria-hidden="true"
      />
      <Icon v-else :name="iconOf(activeEntry ?? coreItems[0]!)" :size="13" class="wb-trigger-icon" />
      <span class="wb-trigger-label">{{ triggerLabel }}</span>
      <Icon name="chevron-down" :size="11" class="wb-trigger-chevron" />
    </button>

    <div
      v-if="open"
      class="wb-menu"
      :class="[`align-${menuAlign}`, `drop-${menuPlacement}`]"
      :style="{ maxHeight: `${menuMaxHeight}px` }"
      role="menu"
      :aria-label="t('nav.workbench.switch')"
    >
      <div class="wb-section-title">{{ t('nav.workbench.core') }}</div>
      <button
        v-for="item in coreItems"
        :key="item.key"
        type="button"
        class="wb-item"
        :class="{ active: item.key === activeEntry?.key }"
        role="menuitemradio"
        :aria-checked="item.key === activeEntry?.key"
        @click="selectItem(item)"
      >
        <span class="wb-item-icon"><Icon :name="iconOf(item)" :size="13" /></span>
        <span class="wb-item-label">{{ item.label }}</span>
        <Icon v-if="item.key === activeEntry?.key" name="check" :size="12" class="wb-item-check" />
      </button>

      <template v-if="pluginItems.length">
        <div class="wb-section-title">{{ t('nav.workbench.plugins') }}</div>
        <button
          v-for="item in pluginItems"
          :key="item.key"
          type="button"
          class="wb-item"
          :class="{ active: item.key === activeEntry?.key }"
          role="menuitemradio"
          :aria-checked="item.key === activeEntry?.key"
          @click="selectItem(item)"
        >
          <span class="wb-item-icon">
            <img
              v-if="item.icon.startsWith('data:image/')"
              class="wb-item-img"
              :src="item.icon"
              alt=""
              aria-hidden="true"
            />
            <Icon v-else :name="iconOf(item)" :size="13" />
          </span>
          <span class="wb-item-label">{{ item.label }}</span>
          <Icon v-if="item.key === activeEntry?.key" name="check" :size="12" class="wb-item-check" />
        </button>
      </template>
      <div v-else class="wb-empty-plugins">
        <span>{{ t('nav.workbench.noPlugins') }}</span>
        <button type="button" class="wb-empty-action" @click="openPluginMarket">
          {{ t('nav.workbench.browsePluginMarket') }}
          <Icon name="chevron-right" :size="11" aria-hidden="true" />
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.wb-switcher {
  position: relative;
  flex: none;
  -webkit-app-region: no-drag;
}
.wb-trigger {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: var(--h-sm, 28px);
  max-width: 176px;
  padding: 0 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-xs);
  font-family: inherit;
  cursor: pointer;
}
.wb-trigger:hover,
.wb-trigger.open {
  background: var(--bg-hover);
  color: var(--text-1);
  border-color: var(--border-strong);
}
.wb-trigger-icon,
.wb-trigger-img {
  flex: none;
  width: 13px;
  height: 13px;
  object-fit: contain;
  color: var(--text-3);
}
.wb-trigger-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.wb-trigger-chevron {
  flex: none;
  color: var(--text-3);
}
.wb-menu {
  position: absolute;
  top: calc(100% + 4px);
  left: 0;
  z-index: var(--z-popover);
  min-width: 208px;
  max-height: min(70vh, 420px);
  overflow-y: auto;
  padding: 4px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-lg);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-lg);
  -webkit-app-region: no-drag;
}
.wb-menu.align-right {
  left: auto;
  right: 0;
}
.wb-menu.drop-up {
  top: auto;
  bottom: calc(100% + 4px);
}
.wb-section-title {
  padding: 6px 8px 3px;
  font-size: var(--fs-2xxs);
  font-weight: 600;
  color: var(--text-3);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}
.wb-item {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  height: 30px;
  padding: 0 8px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-xs);
  font-family: inherit;
  text-align: left;
  cursor: pointer;
}
.wb-item:hover {
  background: var(--bg-hover);
  color: var(--text-1);
}
.wb-item.active {
  background: var(--accent-tint);
  color: var(--accent);
  font-weight: 600;
}
.wb-item-icon {
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 15px;
  height: 15px;
  color: var(--text-3);
}
.wb-item.active .wb-item-icon {
  color: var(--accent);
}
.wb-item-img {
  width: 14px;
  height: 14px;
  object-fit: contain;
  border-radius: var(--radius-sm);
}
.wb-item-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.wb-item-check {
  flex: none;
}
.wb-empty-plugins {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  padding: 4px 8px 8px;
  font-size: var(--fs-2xxs);
  color: var(--text-3);
}
.wb-empty-action {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 0;
  border: none;
  background: none;
  color: var(--accent);
  font-family: inherit;
  font-size: var(--fs-2xxs);
  cursor: pointer;
}
.wb-empty-action:hover {
  color: var(--accent-hover);
  text-decoration: underline;
}
</style>
