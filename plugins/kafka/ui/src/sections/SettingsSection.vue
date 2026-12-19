<script setup lang="ts">
import { computed } from 'vue'
import PluginIcon from '../components/PluginIcon.vue'
import SectionHeader from '../components/SectionHeader.vue'
import { saveSettings, settings, storageState, type MessageFormat, type ThemeMode } from '../settings'
import {
  formatUptime,
  refreshSidecarHealth,
  sidecarHealth,
  sidecarHealthError,
  sidecarHealthLoading,
  sidecarLastEvent,
  sidecarMonitorNotice,
  sidecarRuntime,
} from '../sidecar'

const sidecarBackendLabel = computed(() => {
  switch (sidecarHealth.value?.backend) {
    case 'rdkafka':
      return '真实 Kafka（rdkafka）：连接、测试、元数据、Topic Admin、Producer、Consumer 与 Consumer Group 只读查询'
    case 'unavailable':
      return '已禁用（Kafka 操作返回 NOT_IMPLEMENTED）'
    case 'simulated':
      return '测试后端（仅 IPC 联调，结果标记 simulated）'
    default:
      return sidecarHealth.value?.backend ?? '—'
  }
})

const sidecarLastEventText = computed(() => {
  const record = sidecarLastEvent.value
  if (!record) return ''
  try {
    return JSON.stringify(record.payload)
  } catch {
    return String(record.payload)
  }
})

const themes: { value: ThemeMode; label: string }[] = [
  { value: 'system', label: '跟随系统' },
  { value: 'light', label: '浅色' },
  { value: 'dark', label: '深色' },
]

const formats: { value: MessageFormat; label: string }[] = [
  { value: 'json', label: 'JSON' },
  { value: 'text', label: 'Text' },
  { value: 'raw', label: 'Raw' },
]
</script>

<template>
  <section>
    <SectionHeader
      title="插件设置"
      description="这里保存工作台偏好与消息调试默认值；Kafka 连接配置由独立 Sidecar 加密存储。"
    />

    <div class="settings-grid">
      <article class="card">
        <h3>外观</h3>
        <p class="card-hint">仅作用于 Kafka 工作台 iframe；Miyo 宿主主题不会被修改。</p>
        <div class="segmented" role="group" aria-label="工作台主题">
          <button
            v-for="theme in themes"
            :key="theme.value"
            type="button"
            class="segment"
            :class="{ active: settings.theme === theme.value }"
            :aria-pressed="settings.theme === theme.value"
            @click="settings.theme = theme.value"
          >
            {{ theme.label }}
          </button>
        </div>
      </article>

      <article class="card">
        <h3>消息调试默认值</h3>
        <div class="field">
          <label for="kafka-default-format">默认消息格式</label>
          <select id="kafka-default-format" v-model="settings.defaultFormat" class="input">
            <option v-for="format in formats" :key="format.value" :value="format.value">
              {{ format.label }}
            </option>
          </select>
        </div>
        <div class="field">
          <label for="kafka-max-messages">消息列表最大保留条数</label>
          <input
            id="kafka-max-messages"
            v-model.number="settings.maxMessages"
            class="input"
            type="number"
            min="100"
            max="50000"
            step="100"
          />
          <span class="field-hint">消费页会据此限制内存占用；当前版本先保存设置。</span>
        </div>
        <label class="check-row">
          <input v-model="settings.autoRefresh" type="checkbox" />
          <span>连接页自动刷新状态（5 秒）</span>
        </label>
      </article>

      <article class="card card-wide">
        <h3>Topic 管理安全</h3>
        <p class="card-hint">
          Topic 列表与详情为只读，默认即可查看。创建 Topic、修改配置、增加 Partition 与删除 Topic
          属于变更操作，默认锁定；开启后仍需逐次二次确认。删除 Topic 不可恢复，必须输入完整 Topic 名称。
        </p>
        <label class="check-row">
          <input v-model="settings.adminUnlocked" type="checkbox" />
          <span>允许 Topic 变更操作（高级管理，默认关闭；保存设置后生效）</span>
        </label>
      </article>

      <article class="card card-wide">
        <div class="health-head">
          <div>
            <h3>Sidecar 通信自检</h3>
            <p class="card-hint">
              通过插件 SDK 的 <code>commands.invoke('plugin_sidecar_request')</code> 调用独立
              Sidecar 的 <code>health</code>，查看后端能力与运行状态；连接测试请在 Kafka 集群页发起。
            </p>
          </div>
          <button
            class="btn"
            type="button"
            :disabled="sidecarHealthLoading"
            @click="refreshSidecarHealth"
          >
            {{ sidecarHealthLoading ? '检查中…' : '重新检查' }}
          </button>
        </div>
        <template v-if="sidecarHealth">
          <dl class="health-grid">
            <dt>状态</dt>
            <dd class="health-ok">{{ sidecarHealth.status }}</dd>
            <dt>Sidecar 版本</dt>
            <dd><code>{{ sidecarHealth.sidecar_version }}</code></dd>
            <dt>协议版本</dt>
            <dd>v{{ sidecarHealth.protocol_version }}</dd>
            <dt>后端能力</dt>
            <dd>{{ sidecarBackendLabel }}</dd>
            <dt>真实 Kafka</dt>
            <dd>{{ sidecarHealth.real_kafka ? '是' : '否' }}</dd>
            <dt>运行时长</dt>
            <dd>{{ formatUptime(sidecarHealth.uptime_ms) }}</dd>
            <dt>连接 / 活跃任务</dt>
            <dd>{{ sidecarHealth.connections }} / {{ sidecarHealth.active_tasks }}</dd>
            <dt>已注册操作</dt>
            <dd class="health-ops">{{ sidecarHealth.operations.join('、') }}</dd>
          </dl>
          <p v-if="sidecarHealth.config_store_error" class="error" role="alert">
            连接配置存储不可用：{{ sidecarHealth.config_store_error }}
          </p>
        </template>
        <p v-else-if="sidecarHealthError" class="error" role="alert">
          Sidecar 健康检查失败：{{ sidecarHealthError }}
        </p>
        <p v-else class="card-hint">正在检测 Sidecar…</p>
        <p v-if="sidecarRuntime?.lastError" class="error" role="alert">
          Sidecar 生命周期错误：{{ sidecarRuntime.lastError }}
        </p>
        <p v-if="sidecarMonitorNotice" class="error" role="alert">
          {{ sidecarMonitorNotice }}
        </p>
        <div v-if="sidecarLastEvent" class="last-event">
          <span>最近 Sidecar 事件：<code>{{ sidecarLastEvent.event }}</code></span>
          <code class="event-payload">{{ sidecarLastEventText }}</code>
        </div>
      </article>

      <article class="card card-wide">
        <h3>保存设置</h3>
        <p class="card-hint">
          设置保存在 Miyo 插件私有存储的 <code>kafka.settings.v1</code> 键中。
          卸载时勾选「保留插件数据」，重新安装后可恢复。
        </p>
        <div class="save-row">
          <button class="btn primary" type="button" :disabled="storageState.saving" @click="saveSettings">
            {{ storageState.saving ? '保存中…' : '保存设置' }}
          </button>
          <span v-if="storageState.savedAt" class="saved">已保存 {{ storageState.savedAt }}</span>
          <span v-else-if="!storageState.loaded" class="saved">正在读取设置…</span>
        </div>
        <p v-if="storageState.error" class="error" role="alert">
          无法读写插件设置：{{ storageState.error }}
        </p>
      </article>

      <article class="card card-wide boundary">
        <div class="boundary-icon">
          <PluginIcon name="lock" :size="20" />
        </div>
        <div>
          <h3>当前版本边界</h3>
          <p class="card-hint">
            当前版本已接入 rdkafka 真实客户端：支持多集群配置、PLAINTEXT / SSL / SASL_PLAINTEXT / SASL_SSL、
            SASL/PLAIN 与 SCRAM-SHA-256/512、加密保存密码与私钥、测试连接、状态与 Broker 元数据；
            支持真实 Topic 列表、详情、配置查看、创建、配置修改、增加 Partition 与删除，真实 Kafka Producer 消息发送、真实调试 Consumer 消息消费，以及 Consumer Group 只读观察（成员、分配、Offset、LEO 与 Lag）。
            SASL/GSSAPI 首版未启用；Consumer Group 的 Offset 重置等写操作未实现。
          </p>
        </div>
      </article>
    </div>
  </section>
</template>

<style scoped>
.settings-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
}

.card {
  padding: 18px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-panel);
}

.card-wide {
  grid-column: 1 / -1;
}

h3 {
  margin: 0 0 6px;
  font-size: 14px;
  font-weight: 650;
  color: var(--text-1);
}

.card-hint {
  margin: 0 0 14px;
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--text-2);
}

code {
  padding: 1px 5px;
  border-radius: var(--radius-sm);
  background: var(--bg-hover);
  font-size: 12px;
}

.segmented {
  display: inline-flex;
  padding: 3px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-app);
}

.segment {
  padding: 6px 14px;
  border: 0;
  border-radius: var(--radius);
  background: transparent;
  color: var(--text-2);
  font: inherit;
  font-size: 12.5px;
  cursor: pointer;
}

.segment:hover {
  color: var(--text-1);
  background: var(--bg-hover);
}

.segment.active {
  color: var(--accent);
  background: var(--accent-tint);
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin-bottom: 14px;
}

.field label {
  font-size: 12.5px;
  color: var(--text-1);
}

.input {
  width: 100%;
  box-sizing: border-box;
  padding: 7px 10px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-md);
  background: var(--bg-app);
  color: var(--text-1);
  font: inherit;
  font-size: 13px;
  outline: none;
}

.input:focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px var(--accent-tint);
}

.field-hint {
  font-size: 11.5px;
  line-height: 1.55;
  color: var(--text-3);
}

.check-row {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12.5px;
  color: var(--text-1);
}

.check-row input {
  accent-color: var(--accent);
}

.health-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
}

.health-head .card-hint {
  margin-bottom: 14px;
}

.health-grid {
  display: grid;
  grid-template-columns: 140px minmax(0, 1fr);
  gap: 8px 14px;
  margin: 0 0 14px;
  font-size: 12.5px;
}

.health-grid dt {
  color: var(--text-3);
}

.health-grid dd {
  margin: 0;
  color: var(--text-1);
  min-width: 0;
  overflow-wrap: anywhere;
}

.health-grid .health-ok {
  color: var(--success);
}

.health-ops {
  color: var(--text-2) !important;
  line-height: 1.55;
}

.last-event {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-top: 10px;
  border-top: 1px solid var(--border);
  color: var(--text-2);
  font-size: 12px;
}

.event-payload {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.save-row {
  display: flex;
  align-items: center;
  gap: 12px;
}

.saved {
  font-size: 12px;
  color: var(--text-3);
}

.error {
  margin: 12px 0 0;
  padding: 9px 10px;
  border: 1px solid var(--danger-border);
  border-radius: var(--radius-md);
  color: var(--danger-fg);
  background: var(--danger-tint);
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.boundary {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}

.boundary .card-hint {
  margin-bottom: 0;
}

.boundary-icon {
  display: grid;
  place-items: center;
  width: 34px;
  height: 34px;
  flex: 0 0 auto;
  border-radius: var(--radius-md);
  color: var(--accent);
  background: var(--accent-tint);
}

@media (max-width: 760px) {
  .settings-grid {
    grid-template-columns: 1fr;
  }
}
</style>
