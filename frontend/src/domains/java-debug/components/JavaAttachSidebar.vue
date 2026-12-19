<script setup lang="ts">
/**
 * JavaAttachSidebar：本地进程调试左栏（方法浏览器）。
 *
 * 连接状态与「刷新 / 重连 / 断开」操作已统一收敛到顶部连接条；本组件只负责
 * 目标选择与方法浏览，不再重复渲染状态徽章、失败提示或连接按钮。
 *
 * 页签：类（类 / 包浏览 + 分类筛选 + 收藏）、进程（本地 JVM 发现与选择）、
 * Bean（Spring Bean 探测）。连接成功后自动切到「类」页签，断开后回到「进程」。
 */
import { computed, ref, watch } from 'vue'
import JavaBeansPanel from '@/domains/java-debug/components/JavaBeansPanel.vue'
import JavaMethodBrowser from '@/domains/java-debug/components/JavaMethodBrowser.vue'
import JavaProcessPanel from '@/domains/java-debug/components/JavaProcessPanel.vue'
import { useJavaAttachStore } from '@/domains/java-debug/stores/javaAttach'
import type { MethodRef } from '@/domains/java-debug/utils/methodBrowser'
import { useLocaleStore } from '@/stores/locale'
import type { JavaBeanInfo, SavedJavaMethod } from '@/types/miyoApi'

const props = withDefaults(
  defineProps<{
    /** 当前 Miyo 项目名（项目类与方法树的根节点展示）。 */
    projectName?: string
  }>(),
  { projectName: '' },
)

const emit = defineEmits<{
  attach: [pid: number]
  manualPid: [pid: number]
  openSaved: [id: string]
  deleteSaved: [method: SavedJavaMethod]
  saveMethod: [ref: MethodRef]
}>()

const store = useJavaAttachStore()
const t = useLocaleStore().t

const tab = ref<'classes' | 'processes' | 'beans'>(store.attached ? 'classes' : 'processes')

watch(
  () => store.attached,
  (attached, prev) => {
    if (attached) tab.value = 'classes'
    else if (prev) tab.value = 'processes'
  },
)

const attachedPids = computed(() => [...store.sessions.keys()])
const likelyPids = computed(() => [...store.likelyProjectPids])

function selectBean(bean: JavaBeanInfo): void {
  const className = bean.actual_type ?? bean.definition_type
  if (className) {
    void store.selectClass(className)
    tab.value = 'classes'
  }
}

function selectProcess(pid: number): void {
  store.selectProcess(pid)
}

defineExpose({
  showProcesses: () => {
    tab.value = 'processes'
  },
})
</script>

<template>
  <div class="jas" data-testid="java-attach-sidebar">
    <!-- 页签：类 / 进程 / Bean（连接状态与连接入口只在顶部连接条出现一次） -->
    <div class="jas-tabs" role="tablist">
      <button
        type="button"
        class="jas-tab"
        :class="{ active: tab === 'classes' }"
        role="tab"
        :aria-selected="tab === 'classes'"
        data-testid="java-tab-classes"
        @click="tab = 'classes'"
      >
        {{ t('java4.tabMethods') }}
      </button>
      <button
        type="button"
        class="jas-tab"
        :class="{ active: tab === 'processes' }"
        role="tab"
        :aria-selected="tab === 'processes'"
        data-testid="java-tab-processes"
        @click="tab = 'processes'"
      >
        {{ t('java2.tabProcesses') }}
      </button>
      <button
        type="button"
        class="jas-tab"
        :class="{ active: tab === 'beans' }"
        role="tab"
        :aria-selected="tab === 'beans'"
        data-testid="java-tab-beans"
        @click="tab = 'beans'"
      >
        {{ t('java2.tabBeans') }}
      </button>
    </div>

    <div class="jas-body">
      <JavaMethodBrowser
        v-if="tab === 'classes'"
        :project-name="props.projectName"
        @open-saved="emit('openSaved', $event)"
        @delete-saved="emit('deleteSaved', $event)"
        @save-method="emit('saveMethod', $event)"
        @go-attach="tab = 'processes'"
      />
      <JavaProcessPanel
        v-else-if="tab === 'processes'"
        :summary="store.summary"
        :processes="store.filteredProcesses"
        :loading="store.scanning"
        :search="store.processSearch"
        :active-pid="store.selectedPid"
        :attached-pids="attachedPids"
        :session-ports="store.sessionPorts"
        :auto-refresh="store.autoRefresh"
        :components-downloading="store.componentsDownloading"
        :likely-project-pids="likelyPids"
        :recent-pid="store.recentConnection?.pid ?? null"
        :scan-error="store.lastScanError"
        @update:search="store.processSearch = $event"
        @update:auto-refresh="store.setAutoRefresh($event)"
        @refresh="store.loadProcesses()"
        @select="selectProcess"
        @download-components="store.downloadComponents()"
        @attach="emit('attach', $event)"
        @manual-pid="emit('manualPid', $event)"
      />
      <JavaBeansPanel
        v-else
        :status="store.springStatus"
        :beans="store.beans"
        :total="store.beanTotal"
        :loading="store.beansLoading"
        :search="store.beanSearch"
        :active-bean-name="null"
        @update:search="store.beanSearch = $event"
        @select="selectBean"
        @reload="store.loadBeans()"
      />
    </div>
  </div>
</template>

<style scoped>
.jas {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
.jas-tabs {
  display: flex;
  align-items: stretch;
  gap: 2px;
  padding: 4px 8px 0;
  border-bottom: 1px solid var(--border);
  flex-shrink: 0;
}
.jas-tab {
  padding: 5px 10px;
  border: none;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--text-2);
  font-size: var(--fs-xs);
  cursor: pointer;
  white-space: nowrap;
}
.jas-tab:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}
.jas-tab.active {
  color: var(--text-1);
  font-weight: 600;
  border-bottom-color: var(--accent);
}
.jas-body {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  display: flex;
  flex-direction: column;
}
.jas-body > :deep(*) {
  flex: 1;
  min-height: 0;
}
</style>
