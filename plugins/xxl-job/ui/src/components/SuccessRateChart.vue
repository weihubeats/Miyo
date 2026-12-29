<script setup lang="ts">
import { computed } from 'vue'
import { t } from '../i18n'
import type { DashboardTrendPoint } from '../types'

const props = defineProps<{
  points: DashboardTrendPoint[]
  unsupported?: boolean
}>()

interface RatePoint {
  date: string
  rate: number
  x: number
  y: number
}

const ratePoints = computed<RatePoint[]>(() => {
  const valid = props.points.filter(
    (point) =>
      typeof point.total === 'number' &&
      point.total > 0 &&
      typeof point.success === 'number',
  )
  if (valid.length === 0) return []
  const left = 28
  const right = 310
  const top = 12
  const bottom = 96
  return valid.map((point, index) => {
    const rate = point.total ? Math.round(((point.success ?? 0) / point.total) * 100) : 0
    const x = valid.length === 1 ? (left + right) / 2 : left + (index * (right - left)) / (valid.length - 1)
    const y = bottom - (Math.max(0, Math.min(100, rate)) / 100) * (bottom - top)
    return { date: point.date, rate, x, y }
  })
})

const polyline = computed(() =>
  ratePoints.value.map((point) => `${point.x.toFixed(1)},${point.y.toFixed(1)}`).join(' '),
)

function ariaLabel(point: RatePoint): string {
  return `${point.date} · ${point.rate}%`
}
</script>

<template>
  <div class="chart-block">
    <div v-if="unsupported" class="chart-empty">{{ t('dashboard.successRate.unsupported') }}</div>
    <div v-else-if="ratePoints.length === 0" class="chart-empty">{{ t('dashboard.successRate.empty') }}</div>
    <svg
      v-else
      class="rate-chart"
      viewBox="0 0 320 110"
      role="img"
      :aria-label="t('dashboard.successRate.title')"
    >
      <line x1="28" y1="12" x2="310" y2="12" class="rate-grid" />
      <line x1="28" y1="54" x2="310" y2="54" class="rate-grid" />
      <line x1="28" y1="96" x2="310" y2="96" class="rate-grid" />
      <text x="2" y="15" class="rate-label">100%</text>
      <text x="2" y="57" class="rate-label">50%</text>
      <text x="2" y="99" class="rate-label">0%</text>
      <polyline v-if="ratePoints.length > 1" :points="polyline" class="rate-line" />
      <circle
        v-for="point in ratePoints"
        :key="point.date"
        :cx="point.x"
        :cy="point.y"
        r="3.2"
        class="rate-point"
      >
        <title>{{ ariaLabel(point) }}</title>
      </circle>
      <text
        v-for="point in ratePoints"
        :key="`${point.date}-label`"
        :x="point.x"
        y="107"
        text-anchor="middle"
        class="rate-date"
      >
        {{ point.date }}
      </text>
    </svg>
  </div>
</template>
