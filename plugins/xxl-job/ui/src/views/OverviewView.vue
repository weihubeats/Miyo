<script setup lang="ts">
import { computed } from 'vue'
import StatePanel from '../components/StatePanel.vue'
import {
  formatUptime,
  sidecarHealth,
  sidecarHealthError,
  sidecarHealthLoading,
  sidecarLastEvent,
  sidecarMonitorNotice,
  sidecarRuntime,
} from '../services/sidecar'
import { reloadHealth, restart, sidecarPhaseLabel } from '../stores/plugin'

const health = computed(() => sidecarHealth.value)
const runtime = computed(() => sidecarRuntime.value)
const lastEvent = computed(() => sidecarLastEvent.value)

async function onRetry(): Promise<void> {
  try {
    await restart()
  } catch {
    await reloadHealth()
  }
}
</script>

<template>
  <div class="view-stack">
    <section class="panel">
      <div class="panel__head">
        <div>
          <h2>Sidecar 状态</h2>
          <p class="muted">受 Miyo Sidecar Supervisor 托管：握手鉴权、心跳与崩溃自动重启。</p>
        </div>
        <span class="badge" :class="`badge--${runtime?.phase ?? 'idle'}`">
          {{ sidecarPhaseLabel }}
        </span>
      </div>

      <dl class="meta-grid">
        <div>
          <dt>进程 PID</dt>
          <dd>{{ runtime?.pid ?? '—' }}</dd>
        </div>
        <div>
          <dt>Sidecar 版本</dt>
          <dd>{{ health?.sidecar_version ?? runtime?.sidecarVersion ?? '—' }}</dd>
        </div>
        <div>
          <dt>修复次数（崩溃重试）</dt>
          <dd>{{ runtime?.restarts ?? 0 }}</dd>
        </div>
        <div>
          <dt>最近错误</dt>
          <dd>{{ runtime?.lastError || '无' }}</dd>
        </div>
      </dl>

      <p v-if="sidecarMonitorNotice" class="notice notice--warn">
        {{ sidecarMonitorNotice }}
      </p>
      <p v-if="runtime?.phase === 'error' || runtime?.phase === 'stopped'" class="notice notice--warn">
        Sidecar 当前不可用，可尝试重新启动。
      </p>

      <div class="actions">
        <button class="btn btn--primary" :disabled="sidecarHealthLoading" @click="reloadHealth">
          {{ sidecarHealthLoading ? '健康检查中…' : '健康检查' }}
        </button>
        <button class="btn" @click="onRetry">重新启动 Sidecar</button>
      </div>
    </section>

    <section class="panel">
      <div class="panel__head">
        <div>
          <h2>健康检查</h2>
          <p class="muted">调用 Sidecar 的 `health` 操作，验证协议与私有存储。</p>
        </div>
      </div>

      <StatePanel
        v-if="sidecarHealthLoading && !health"
        kind="loading"
        message="正在等待 Sidecar 响应…"
      />
      <StatePanel
        v-else-if="sidecarHealthError"
        kind="error"
        title="Sidecar 健康检查失败"
        :message="sidecarHealthError"
      />
      <StatePanel v-else-if="!health" kind="empty" message="尚未获取到 Sidecar 健康状态" />
      <dl v-else class="meta-grid">
        <div>
          <dt>状态</dt>
          <dd><span class="dot dot--ok" /> {{ health.status }}</dd>
        </div>
        <div>
          <dt>传输协议</dt>
          <dd>v{{ health.protocol_version }}</dd>
        </div>
        <div>
          <dt>应用协议</dt>
          <dd>v{{ health.api_version }}</dd>
        </div>
        <div>
          <dt>运行时长</dt>
          <dd>{{ formatUptime(health.uptime_ms) }}</dd>
        </div>
        <div>
          <dt>私有存储</dt>
          <dd>
            <span :class="health.storage_ok ? 'dot dot--ok' : 'dot dot--bad'" />
            {{ health.storage_ok ? '可用' : '不可用' }}
            <span class="muted">（{{ health.storage_keys }} 个键）</span>
          </dd>
        </div>
        <div>
          <dt>测试模式</dt>
          <dd>{{ health.test_mode ? '是（仅限调试）' : '否' }}</dd>
        </div>
      </dl>
      <p v-if="health?.storage_error" class="notice notice--warn">{{ health.storage_error }}</p>
      <ul v-if="health" class="chip-list">
        <li v-for="op in health.operations" :key="op" class="chip">{{ op }}</li>
      </ul>
    </section>

    <section v-if="lastEvent" class="panel">
      <h2>最近 Sidecar 事件</h2>
      <p class="mono">{{ lastEvent.event }} · {{ new Date(lastEvent.receivedAt).toLocaleTimeString() }}</p>
    </section>
  </div>
</template>
