<script setup lang="ts">
import { computed } from 'vue'
import { t } from '../i18n'
import type { DashboardTrendPoint } from '../types'

const props = defineProps<{
  points: DashboardTrendPoint[]
  unsupported?: boolean
}>()

const hasData = computed(() => props.points.some((point) => (point.total ?? 0) > 0))

const maxTotal = computed(() => {
  let max = 1
  for (const point of props.points) {
    if (typeof point.total === 'number' && point.total > max) max = point.total
  }
  return max
})

function barHeight(point: DashboardTrendPoint): string {
  if (point.total === null || point.total === 0) return '0%'
  return `${Math.max(2, Math.round((point.total / maxTotal.value) * 100))}%`
}

function segmentHeight(point: DashboardTrendPoint, value: number | null): string {
  if (!point.total || point.total <= 0 || !value) return '0%'
  return `${Math.min(100, Math.round((value / point.total) * 100))}%`
}

function otherHeight(point: DashboardTrendPoint): string {
  if (!point.total || point.total <= 0) return '0%'
  const used = (point.success ?? 0) + (point.failure ?? 0)
  const other = Math.max(0, point.total - used)
  return `${Math.round((other / point.total) * 100)}%`
}

function ariaLabel(point: DashboardTrendPoint): string {
  return `${point.date} · ${t('dashboard.trend.total')} ${point.total ?? '—'} · ${t('dashboard.trend.success')} ${point.success ?? '—'} · ${t('dashboard.trend.failure')} ${point.failure ?? '—'}`
}
</script>

<template>
  <div class="chart-block">
    <div class="chart-legend">
      <span><i class="legend-dot legend-dot--success" />{{ t('dashboard.trend.success') }}</span>
      <span><i class="legend-dot legend-dot--failure" />{{ t('dashboard.trend.failure') }}</span>
      <span><i class="legend-dot legend-dot--other" />{{ t('dashboard.trend.total') }}</span>
    </div>
    <div v-if="unsupported" class="chart-empty">{{ t('dashboard.trend.unsupported') }}</div>
    <div v-else-if="!hasData" class="chart-empty">{{ t('dashboard.trend.empty') }}</div>
    <div v-else class="trend-chart" role="img" :aria-label="t('dashboard.trend.title')">
      <div class="trend-axis">
        <span>{{ maxTotal.toLocaleString() }}</span>
        <span>0</span>
      </div>
      <div class="trend-bars">
        <div v-for="point in points" :key="point.date" class="trend-column" :title="ariaLabel(point)">
          <div class="trend-bar-slot">
            <div class="trend-bar" :style="{ height: barHeight(point) }">
              <div class="trend-seg trend-seg--other" :style="{ height: otherHeight(point) }" />
              <div class="trend-seg trend-seg--failure" :style="{ height: segmentHeight(point, point.failure) }" />
              <div class="trend-seg trend-seg--success" :style="{ height: segmentHeight(point, point.success) }" />
            </div>
          </div>
          <span class="trend-date">{{ point.date }}</span>
        </div>
      </div>
    </div>
  </div>
</template>
