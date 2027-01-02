<script setup lang="ts">
/**
 * SettingsMcpTab：MCP 服务页签（自 SettingsDialog 拆出，独立加载）。
 *
 * 自包含：启停开关 / 监听端口 / 运行状态 / 工具权限（read·write 分组逐个
 * 启停）。挂载时自行 loadMcpStatus（父级不再预取）；启停与端口保存后回读
 * 状态，失败路径同样回读（状态与后端事实对齐）。
 */
import { computed, onMounted, ref } from 'vue'
import { useMiyoApi } from '@/composables/useMiyoApi'
import { useToast } from '@/composables/useToast'
import { useLocaleStore } from '@/stores/locale'
import type {
  AgentIntegrationStatus,
  AgentMcpClientStatus,
  McpPermissionStatus,
  McpToolStatus,
} from '@/types/miyoApi.d'
import CustomNumberInput from '@/components/ui/CustomNumberInput.vue'
import Modal from '@/components/ui/Modal.vue'
import Icon from '@/components/ui/Icon.vue'
import Switch from '@/components/ui/Switch.vue'
import { errorText } from '@/utils/errorText'

const api = useMiyoApi()
const toast = useToast()
const t = useLocaleStore().t

// ---------- MCP 服务（Agent 控制面启停） ----------
const mcpEnabled = ref(true)
const mcpRunning = ref(false)
const mcpAddress = ref<string | null>(null)
const mcpPort = ref(4110)
/** 已持久化的端口：change 重复触发（失焦同值）时跳过保存。 */
const mcpPortSaved = ref(4110)
const mcpBusy = ref(false)

async function loadMcpStatus(): Promise<void> {
  try {
    mcpEnabled.value = await api.getMcpEnabled()
  } catch {
    mcpEnabled.value = true
  }
  try {
    mcpPort.value = await api.getMcpPort()
    mcpPortSaved.value = mcpPort.value
  } catch {
    mcpPort.value = 4110
    mcpPortSaved.value = 4110
  }
  try {
    const s = await api.agentStatus()
    mcpRunning.value = s.running
    mcpAddress.value = s.address
  } catch {
    mcpRunning.value = false
    mcpAddress.value = null
  }
}

/**
 * 启停开关：首次启用先展示权限说明（用户确认后才真正开启——MCP 会把
 * 项目数据暴露给 AI，高风险权限默认关闭）；先应用（启动失败不落盘）再刷新状态。
 */
const permExplainOpen = ref(false)
async function toggleMcp(): Promise<void> {
  const next = !mcpEnabled.value
  if (next) {
    // 首次启用 → 权限说明确认（确认后真正调用 setMcpEnabled）。
    permExplainOpen.value = true
    return
  }
  await applyMcpEnabled(false)
}

/** 用户确认权限说明后真正启用。 */
async function confirmPermExplain(): Promise<void> {
  permExplainOpen.value = false
  await applyMcpEnabled(true)
}

async function applyMcpEnabled(next: boolean): Promise<void> {
  mcpBusy.value = true
  try {
    await api.setMcpEnabled(next)
    mcpEnabled.value = next
    await loadMcpStatus()
    toast.success(next ? t('settings.mcpEnabledToast') : t('settings.mcpDisabledToast'))
  } catch (err) {
    toast.error(t('settings.saveFail'), {
      message: errorText(err),
    })
    await loadMcpStatus()
  } finally {
    mcpBusy.value = false
  }
}

/** 修改监听起始端口：校验 → 保存（运行中后端自动重启）→ 刷新状态。 */
async function saveMcpPort(port: number): Promise<void> {
  const v = Math.round(Number(port))
  if (!Number.isFinite(v) || v < 1 || v > 65535) {
    toast.error(t('settings.mcpPortInvalid'))
    mcpPort.value = mcpPortSaved.value
    return
  }
  if (v === mcpPortSaved.value) return
  mcpBusy.value = true
  try {
    await api.setMcpPort(v)
    await loadMcpStatus()
    toast.success(t('settings.mcpPortSaved'))
  } catch (err) {
    toast.error(t('settings.saveFail'), {
      message: errorText(err),
    })
    await loadMcpStatus()
  } finally {
    mcpBusy.value = false
  }
}

// ---------- MCP 权限等级（read/write/execute 默认启用；高风险需确认） ----------
const mcpPerms = ref<McpPermissionStatus[]>([])
const mcpPermBusy = ref(false)
/** 待确认启用的高风险等级（确认对话框数据）。 */
const pendingHighRisk = ref<McpPermissionStatus | null>(null)
/** 对话框开关的 computed 包装（关闭 = 放弃启用）。 */
const pendingHighRiskConfirm = computed({
  get: () => pendingHighRisk.value !== null,
  set: (v: boolean) => {
    if (!v) pendingHighRisk.value = null
  },
})
const pendingHighRiskLabel = computed(() =>
  pendingHighRisk.value ? permDesc(pendingHighRisk.value.level) : '',
)

/** 等级说明走 i18n（后端 description 仅兜底）。 */
const permDesc = (level: string): string => {
  const key = `settings.mcpPermLevel.${level}`
  const translated = t(key)
  return translated === key ? (mcpPerms.value.find((x) => x.level === level)?.description ?? '') : translated
}

async function loadMcpPermissions(): Promise<void> {
  try {
    mcpPerms.value = await api.getMcpPermissions()
  } catch {
    mcpPerms.value = []
  }
}

async function toggleMcpPerm(perm: McpPermissionStatus): Promise<void> {
  const next = !perm.enabled
  if (next && perm.highRisk) {
    // 高风险等级：必须用户在对话框中明确确认才启用。
    pendingHighRisk.value = perm
    return
  }
  const enabled = mcpPerms.value.filter((x) => x.enabled).map((x) => x.level)
  await savePermissions(
    next ? Array.from(new Set([...enabled, perm.level])) : enabled.filter((l) => l !== perm.level),
  )
}

/** 用户确认启用高风险等级。 */
async function confirmHighRisk(): Promise<void> {
  const perm = pendingHighRisk.value
  pendingHighRisk.value = null
  if (!perm) return
  await savePermissions(
    Array.from(new Set([...mcpPerms.value.filter((x) => x.enabled).map((x) => x.level), perm.level])),
    true,
  )
}

async function savePermissions(levels: string[], acknowledgeHighRisk = false): Promise<void> {
  mcpPermBusy.value = true
  try {
    await api.setMcpPermissions({ levels, acknowledgeHighRisk })
    await loadMcpPermissions()
  } catch (err) {
    toast.error(t('settings.mcpPermSaveFail'), {
      message: errorText(err),
    })
    await loadMcpPermissions()
  } finally {
    mcpPermBusy.value = false
  }
}

// ---------- 自定义敏感字段规则（脱敏单源） ----------
const sensitivePatterns = ref<string[]>([])
const newPattern = ref('')
const patternsBusy = ref(false)

async function loadSensitivePatterns(): Promise<void> {
  try {
    sensitivePatterns.value = await api.getSensitivePatterns()
  } catch {
    sensitivePatterns.value = []
  }
}

async function addPattern(): Promise<void> {
  const v = newPattern.value.trim()
  if (!v || sensitivePatterns.value.includes(v)) {
    newPattern.value = ''
    return
  }
  patternsBusy.value = true
  try {
    await api.setSensitivePatterns([...sensitivePatterns.value, v])
    sensitivePatterns.value = await api.getSensitivePatterns()
    newPattern.value = ''
  } catch (err) {
    toast.error(t('settings.patternSaveFail'), {
      message: errorText(err),
    })
  } finally {
    patternsBusy.value = false
  }
}

async function removePattern(pattern: string): Promise<void> {
  patternsBusy.value = true
  try {
    await api.setSensitivePatterns(sensitivePatterns.value.filter((p) => p !== pattern))
    sensitivePatterns.value = await api.getSensitivePatterns()
  } catch (err) {
    toast.error(t('settings.patternSaveFail'), {
      message: errorText(err),
    })
  } finally {
    patternsBusy.value = false
  }
}

// ---------- MCP 工具权限 ----------
const mcpTools = ref<McpToolStatus[]>([])
const mcpToolBusy = ref<string | null>(null)

const mcpReadTools = computed(() => mcpTools.value.filter((x) => x.kind === 'read'))
const mcpWriteTools = computed(() => mcpTools.value.filter((x) => x.kind === 'write'))

async function toggleMcpTool(tool: McpToolStatus): Promise<void> {
  mcpToolBusy.value = tool.name
  try {
    await api.setMcpToolEnabled({ name: tool.name, enabled: !tool.enabled })
    tool.enabled = !tool.enabled
  } catch (err) {
    toast.error(t('settings.mcpToolSaveFail'), { message: errorText(err) })
  } finally {
    mcpToolBusy.value = null
  }
}

// ---------- 全局接入 AI 客户端（Cursor / Claude Code + 全局 Skill） ----------
const integration = ref<AgentIntegrationStatus | null>(null)
const integrationBusy = ref(false)

async function loadIntegrationStatus(): Promise<void> {
  try {
    integration.value = await api.getAgentIntegrationStatus()
  } catch {
    integration.value = null
  }
}

function clientStatusText(client: AgentMcpClientStatus): string {
  if (client.miyoConfigured && client.commandMatches) {
    return t('settings.mcpIntegrationConfigured')
  }
  if (client.miyoConfigured) {
    return t('settings.mcpIntegrationNeedsUpdate')
  }
  return t('settings.mcpIntegrationNotConfigured')
}

function clientActionLabel(client: AgentMcpClientStatus): string {
  if (client.hasLegacyRustfox ?? false) return t('settings.mcpIntegrationMigrateBtn')
  if (client.miyoConfigured) return t('settings.mcpIntegrationUpdateBtn')
  return t('settings.mcpIntegrationInstallBtn')
}

async function runIntegrationInstall(targets: string[]): Promise<void> {
  integrationBusy.value = true
  try {
    integration.value = await api.installAgentIntegration(targets)
    toast.success(t('settings.mcpIntegrationSuccess'))
  } catch (err) {
    toast.error(t('settings.mcpIntegrationFail'), {
      message: errorText(err),
    })
    await loadIntegrationStatus()
  } finally {
    integrationBusy.value = false
  }
}

async function installAllIntegrations(): Promise<void> {
  const detectedClients = (integration.value?.clients ?? [])
    .filter((c) => c.detected)
    .map((c) => c.id)
  const targets = detectedClients.length
    ? [...detectedClients, 'skill']
    : ['cursor', 'claude_code', 'opencode', 'skill']
  await runIntegrationInstall(targets)
}

onMounted(() => {
  void loadMcpStatus()
  void loadMcpPermissions()
  void loadSensitivePatterns()
  void loadIntegrationStatus()
  // 工具清单随页签自行加载（原为父级弹窗打开时预取；拆出后首访本页签时拉取）
  void api
    .getMcpTools()
    .then((v) => {
      mcpTools.value = v
    })
    .catch(() => {
      mcpTools.value = []
    })
})

</script>

<template>
<header>
  <h2 class="text-base font-medium text-ink1">{{ t('settings.mcp') }}</h2>
  <p class="mt-1 mb-5 text-xs text-ink2">{{ t('settings.mcpDesc') }}</p>
</header>

<div v-if="integration" class="miyo-card mb-4 p-5">
  <div class="flex items-start justify-between gap-4">
    <div class="min-w-0 max-w-md">
      <div class="text-sm font-medium text-ink1">{{ t('settings.mcpIntegrationTitle') }}</div>
      <p class="mt-0.5 text-xs text-ink2">{{ t('settings.mcpIntegrationDesc') }}</p>
    </div>
    <button
      type="button"
      class="miyo-btn miyo-btn-primary miyo-btn-sm shrink-0"
      :disabled="integrationBusy"
      @click="installAllIntegrations"
    >
      {{ t('settings.mcpIntegrationAllBtn') }}
    </button>
  </div>

  <p v-if="!integration.mcpBinExists" class="mcp-warn-callout mt-3 text-xs">
    {{ t('settings.mcpIntegrationBinMissing') }}
    <code class="font-mono text-xxs break-all">{{ integration.mcpBinPath }}</code>
  </p>
  <p v-else class="mt-3 truncate text-xxs text-ink3">
    {{ t('settings.mcpIntegrationBinPath') }}:
    <code class="font-mono">{{ integration.mcpBinPath }}</code>
  </p>

  <div class="mt-3 flex flex-col gap-2">
    <div
      v-for="client in integration.clients"
      :key="client.id"
      class="mcp-perm-row"
      :class="{ 'mcp-perm-row-hr': client.hasLegacyRustfox ?? false }"
    >
      <div class="min-w-0">
        <div class="flex flex-wrap items-center gap-2">
          <span class="text-xs font-medium text-ink1">{{ client.name }}</span>
          <span
            class="mcp-status-chip"
            :class="client.miyoConfigured && client.commandMatches ? 'mcp-status-chip-ok' : ''"
          >
            {{ clientStatusText(client) }}
          </span>
          <span v-if="client.hasLegacyRustfox ?? false" class="mcp-risk-chip">
            {{ t('settings.mcpIntegrationLegacyTag') }}
          </span>
        </div>
        <p class="mt-0.5 truncate font-mono text-xxs text-ink3">{{ client.configPath }}</p>
      </div>
      <button
        type="button"
        class="miyo-btn miyo-btn-sm shrink-0"
        :disabled="integrationBusy"
        @click="runIntegrationInstall([client.id])"
      >
        {{ clientActionLabel(client) }}
      </button>
    </div>

    <div
      class="mcp-perm-row"
      :class="{ 'mcp-perm-row-hr': integration.skill.hasLegacyRustfox ?? false }"
    >
      <div class="min-w-0">
        <div class="flex flex-wrap items-center gap-2">
          <span class="text-xs font-medium text-ink1">{{ t('settings.mcpIntegrationSkillTitle') }}</span>
          <span
            class="mcp-status-chip"
            :class="integration.skill.upToDate ? 'mcp-status-chip-ok' : ''"
          >
            {{
              integration.skill.upToDate
                ? t('settings.mcpIntegrationSkillInstalled')
                : integration.skill.agentsSkillInstalled
                  ? t('settings.mcpIntegrationSkillOutdated')
                  : t('settings.mcpIntegrationSkillNotInstalled')
            }}
          </span>
          <span v-if="integration.skill.hasLegacyRustfox ?? false" class="mcp-risk-chip">
            {{ t('settings.mcpIntegrationLegacyTag') }}
          </span>
        </div>
        <p class="mt-0.5 text-xxs text-ink3">{{ t('settings.mcpIntegrationSkillDesc') }}</p>
      </div>
      <button
        type="button"
        class="miyo-btn miyo-btn-sm shrink-0"
        :disabled="integrationBusy"
        @click="runIntegrationInstall(['skill'])"
      >
        {{
          integration.skill.agentsSkillInstalled
            ? t('settings.mcpIntegrationUpdateBtn')
            : t('settings.mcpIntegrationInstallBtn')
        }}
      </button>
    </div>
  </div>

  <p class="mt-3 text-xxs text-ink3">{{ t('settings.mcpIntegrationHint') }}</p>
</div>

<div class="miyo-card p-5">
  <div class="flex items-center justify-between gap-4">
      <div class="max-w-md">
        <div class="text-sm font-medium text-ink1">{{ t('settings.mcpEnable') }}</div>
        <p class="mt-0.5 text-xs text-ink2">
          {{ t('settings.mcpEnableDesc') }}
        </p>
      </div>
      <Switch
        :model-value="mcpEnabled"
        :disabled="mcpBusy"
        :label="t('settings.mcpEnable')"
        @change="toggleMcp"
      />
  </div>

  <div class="mt-5 border-t border-line pt-5">
      <div class="flex items-center justify-between gap-4">
        <div class="max-w-md">
          <div class="text-sm font-medium text-ink1">{{ t('settings.mcpPort') }}</div>
          <p class="mt-0.5 text-xs text-ink2">
            {{ t('settings.mcpPortDesc') }}
          </p>
        </div>
        <div class="w-32 shrink-0">
          <CustomNumberInput
            :model-value="mcpPort"
            :min="1"
            :max="65535"
            size="md"
            tone="inset"
            :disabled="mcpBusy"
            @change="saveMcpPort"
          />
        </div>
      </div>

      <!-- 权限等级：read/write/execute 默认启用；高风险（真实网络请求 / 删除）需明确确认 -->
      <div class="mt-5 border-t border-line pt-5">
        <div class="text-sm font-medium text-ink1">{{ t('settings.mcpPermTitle') }}</div>
        <p class="mt-0.5 mb-4 text-xs text-ink2">
          {{ t('settings.mcpPermDesc') }}
        </p>
        <div class="flex flex-col gap-2">
          <div
            v-for="perm in mcpPerms"
            :key="perm.level"
            class="mcp-perm-row"
            :class="{ 'mcp-perm-row-hr': perm.highRisk && perm.enabled }"
          >
            <div class="min-w-0">
              <div class="flex items-center gap-2">
                <span class="text-xs font-medium text-ink1">{{ permDesc(perm.level) }}</span>
                <code class="font-mono text-xxs text-ink3">{{ perm.level }}</code>
                <span
                  v-if="perm.highRisk"
                  class="mcp-risk-chip"
                >{{ t('settings.mcpPermHighRisk') }}</span>
              </div>
              <p class="mt-0.5 text-xxs text-ink3">
                {{ t('settings.mcpPermToolCount', { n: perm.toolCount }) }}
              </p>
            </div>
            <Switch
              :model-value="perm.enabled"
              :disabled="mcpPermBusy"
              :label="permDesc(perm.level)"
              @change="toggleMcpPerm(perm)"
            />
          </div>
        </div>
      </div>

      <!-- 自定义敏感字段规则：脱敏单源的自定义词根（MCP 返回 / 导出全生效） -->
      <div class="mt-5 border-t border-line pt-5">
        <div class="text-sm font-medium text-ink1">{{ t('settings.patternTitle') }}</div>
        <p class="mt-0.5 mb-3 text-xs text-ink2">{{ t('settings.patternDesc') }}</p>
        <div class="flex items-center gap-2">
          <input
            v-model="newPattern"
            class="miyo-input flex-1"
            type="text"
            spellcheck="false"
            :placeholder="t('settings.patternPh')"
            :disabled="patternsBusy"
            @keydown.enter="addPattern"
          />
          <button
            type="button"
            class="miyo-btn miyo-btn-sm shrink-0"
            :disabled="patternsBusy || !newPattern.trim()"
            @click="addPattern"
          >
            {{ t('common.add') }}
          </button>
        </div>
        <div v-if="sensitivePatterns.length" class="mt-3 flex flex-wrap gap-1.5">
          <span
            v-for="p in sensitivePatterns"
            :key="p"
            class="mcp-chip"
          >
            {{ p }}
            <button
              type="button"
              class="mcp-chip-x"
              :aria-label="t('common.delete')"
              :disabled="patternsBusy"
              @click="removePattern(p)"
            >
              ×
            </button>
          </span>
        </div>
        <p v-else class="mt-3 text-xxs text-ink3">{{ t('settings.patternEmpty') }}</p>
      </div>

      <!-- 工具权限：逐个停用 MCP 工具，停用后 AI 不可见且控制面拒绝调用 -->
      <div class="mt-5 border-t border-line pt-5">
        <div class="text-sm font-medium text-ink1">{{ t('settings.mcpToolsTitle') }}</div>
        <p class="mt-0.5 mb-4 text-xs text-ink2">
          {{ t('settings.mcpToolsDesc') }}
        </p>
        <div
          v-for="group in [
            { key: 'read', label: t('settings.mcpGroupRead'), tools: mcpReadTools },
            { key: 'write', label: t('settings.mcpGroupWrite'), tools: mcpWriteTools },
          ]"
          :key="group.key"
          class="mb-4 last:mb-0"
        >
          <div class="mb-2 text-xxs font-medium uppercase tracking-wide text-ink3">
            {{ group.label }}
          </div>
          <div class="flex flex-col gap-2">
            <div
              v-for="tool in group.tools"
              :key="tool.name"
              class="mcp-perm-row"
            >
              <div class="min-w-0">
                <div class="text-xs font-medium text-ink1">
                  {{ t(`settings.mcpTool.${tool.name}`) }}
                </div>
                <code class="font-mono text-xxs text-ink3">{{ tool.name }}</code>
              </div>
              <Switch
                :model-value="tool.enabled"
                :disabled="mcpToolBusy === tool.name"
                :label="t(`settings.mcpTool.${tool.name}`)"
                @change="toggleMcpTool(tool)"
              />
            </div>
          </div>
        </div>
      </div>
  </div>

  <div class="mt-5 border-t border-line pt-5">
      <div class="flex items-center justify-between gap-4">
        <div class="min-w-0 max-w-md">
          <div class="text-sm font-medium text-ink1">{{ t('settings.mcpStatus') }}</div>
          <p class="mt-0.5 truncate text-xs text-ink2">
            <span
              class="mr-1.5 inline-block h-2 w-2 rounded-full align-middle"
              :class="mcpRunning ? 'bg-success' : 'bg-ink3'"
              aria-hidden="true"
            ></span>
            {{ mcpRunning ? t('settings.mcpRunning') : t('settings.mcpStopped') }}
            <template v-if="mcpRunning && mcpAddress">
              · {{ t('settings.mcpAddress') }}
              <code class="font-mono text-xxs">{{ mcpAddress }}</code>
            </template>
          </p>
        </div>
      </div>
  </div>
</div>

<!-- 首次启用：权限说明（确认后才真正开启 MCP） -->
<Modal v-model:open="permExplainOpen" :title="t('settings.mcpPermFirstTitle')" width="480px">
  <div class="flex flex-col gap-3 text-xs leading-relaxed text-ink2">
    <p>{{ t('settings.mcpPermFirstBody') }}</p>
    <ul class="flex flex-col gap-1.5 rounded-lg bg-code p-3">
      <li v-for="perm in mcpPerms" :key="perm.level" class="flex items-start gap-1.5">
        <Icon
          name="dot"
          class="mt-1 h-3 w-3 shrink-0"
          :class="perm.highRisk ? 'text-warning' : 'text-accent'"
        />
        <span>
          <span class="font-medium">{{ permDesc(perm.level) }}</span>
          <span class="text-ink3">
            — {{ perm.highRisk ? t('settings.mcpPermFirstHighRisk') : t('settings.mcpPermFirstDefault') }}
          </span>
        </span>
      </li>
    </ul>
  </div>
  <template #footer>
    <button
      type="button"
      class="miyo-btn"
      @click="permExplainOpen = false"
    >{{ t('common.cancel') }}</button>
    <button
      type="button"
      class="miyo-btn miyo-btn-primary"
      @click="confirmPermExplain"
    >{{ t('settings.mcpPermFirstConfirm') }}</button>
  </template>
</Modal>

<!-- 高风险等级启用确认 -->
<Modal v-model:open="pendingHighRiskConfirm" :title="t('settings.mcpPermRiskTitle')" width="440px">
  <div class="flex flex-col gap-3 text-xs leading-relaxed text-ink2">
    <p>{{ t('settings.mcpPermRiskBody', { level: pendingHighRiskLabel }) }}</p>
    <p class="mcp-warn-callout">
      {{ t('settings.mcpPermRiskWarn') }}
    </p>
  </div>
  <template #footer>
    <button
      type="button"
      class="miyo-btn"
      @click="pendingHighRiskConfirm = false"
    >{{ t('common.cancel') }}</button>
    <button
      type="button"
      class="mcp-btn-warn"
      @click="confirmHighRisk"
    >{{ t('settings.mcpPermRiskConfirm') }}</button>
  </template>
</Modal>
</template>

<style scoped>
/* 权限/工具行：hairline 行卡（跟随主题 border/panel token，禁止调色板字面量） */
.mcp-perm-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  padding: 10px 14px;
}
/* 已启用的高风险行：warning 描边 + 淡 tint 底（深浅成对 token） */
.mcp-perm-row-hr {
  border-color: color-mix(in srgb, var(--warning) 45%, transparent);
  background: var(--warning-tint);
}
/* 高风险徽章 */
.mcp-risk-chip {
  border-radius: var(--radius-sm);
  padding: 2px 6px;
  font-size: var(--fs-xxs);
  font-weight: 500;
  color: var(--warning);
  background: color-mix(in srgb, var(--warning) 15%, transparent);
}
/* 接入状态徽章 */
.mcp-status-chip {
  border-radius: var(--radius-sm);
  padding: 2px 6px;
  font-size: var(--fs-xxs);
  font-weight: 500;
  color: var(--text-3);
  background: var(--bg-hover);
}
.mcp-status-chip-ok {
  color: var(--success);
  background: color-mix(in srgb, var(--success) 15%, transparent);
}
/* 敏感词根 chip */
.mcp-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border-radius: var(--radius-pill);
  padding: 4px 10px;
  font-family: var(--font-mono);
  font-size: var(--fs-xxs);
  color: var(--text-2);
  background: var(--bg-hover);
}
.mcp-chip-x {
  border: 0;
  padding: 0 2px;
  font-size: var(--fs-sm);
  line-height: 1;
  color: var(--text-3);
  background: transparent;
  cursor: pointer;
  transition: color var(--dur) var(--ease);
}
.mcp-chip-x:hover:not(:disabled) {
  color: var(--danger);
}
.mcp-chip-x:disabled {
  opacity: var(--opacity-disabled);
  cursor: default;
}
/* 高风险确认警示框 */
.mcp-warn-callout {
  margin: 0;
  border-radius: var(--radius-md);
  padding: 12px;
  color: var(--warning);
  background: var(--warning-tint);
}
/* 高风险确认主按钮：warning 实底（对应 --danger-solid 的琥珀语义档） */
.mcp-btn-warn {
  border-radius: var(--radius-md);
  padding: 6px 12px;
  font-size: var(--fs-xs);
  font-weight: 500;
  color: var(--text-on-accent);
  background: var(--warning);
  transition: background var(--dur) var(--ease);
}
.mcp-btn-warn:hover {
  background: color-mix(in srgb, var(--warning) 85%, black);
}
</style>