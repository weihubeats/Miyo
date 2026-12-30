<script setup lang="ts">
import { computed, ref } from 'vue'
import { t } from '../i18n'
import type { DashboardTrendPoint } from '../types'

const props = defineProps<{
  points: DashboardTrendPoint[]
  unsupported?: boolean
}>()

const WIDTH = 360
const HEIGHT = 160
const PAD = { left: 36, right: 12, top: 14, bottom: 34 }
const PLOT_W = WIDTH - PAD.left - PAD.right
const PLOT_H = HEIGHT - PAD.top - PAD.bottom
const TOP_Y = PAD.top
const BASE_Y = PAD.top + PLOT_H

const hoveredIndex = ref<number | null>(null)

interface RatePoint {
  date: string
  label: string
  showLabel: boolean
  rate: number
  success: number
  total: number
  x: number
  y: number
  index: number
}

const ratePoints = computed<RatePoint[]>(() => {
  const valid = props.points.filter(
    (point) =>
      typeof point.total === 'number' &&
      point.total > 0 &&
      typeof point.success === 'number',
  )
  if (valid.length === 0) return []
  const labelStep = Math.max(1, Math.ceil(valid.length / 6))
  return valid.map((point, index) => {
    const total = point.total ?? 0
    const success = point.success ?? 0
    const rate = Math.round((success / total) * 100)
    const x = valid.length === 1
      ? (PAD.left + WIDTH - PAD.right) / 2
      : PAD.left + (index * PLOT_W) / (valid.length - 1)
    const y = BASE_Y - (Math.max(0, Math.min(100, rate)) / 100) * PLOT_H
    return {
      date: point.date,
      label: point.date.length >= 10 ? point.date.slice(5) : point.date,
      showLabel: index % labelStep === 0 || index === valid.length - 1,
      rate,
      success,
      total,
      x,
      y,
      index,
    }
  })
})

const polyline = computed(() =>
  ratePoints.value.map((point) => `${point.x.toFixed(1)},${point.y.toFixed(1)}`).join(' '),
)

const hoveredPoint = computed(() =>
  hoveredIndex.value === null ? null : ratePoints.value[hoveredIndex.value] ?? null,
)

const tooltipStyle = computed(() => {
  if (!hoveredPoint.value) return {}
  const percent = (hoveredPoint.value.x / WIDTH) * 100
  return { left: `${Math.min(86, Math.max(14, percent))}%`, top: '4px' }
})

function ariaLabel(point: RatePoint): string {
  return `${point.date} · ${point.rate}% · ${t('dashboard.trend.success')} ${point.success} / ${t('dashboard.trend.total')} ${point.total}`
}
</script>

<template>
  <div class="chart-block rate-chart-block">
    <div class="chart-legend">
      <span><i class="legend-dot legend-dot--success" />{{ t('dashboard.successRate.title') }}</span>
    </div>

    <div v-if="unsupported" class="chart-empty">{{ t('dashboard.successRate.unsupported') }}</div>
    <div v-else-if="ratePoints.length === 0" class="chart-empty">{{ t('dashboard.successRate.empty') }}</div>
    <div v-else class="rate-chart-wrap">
      <svg
        class="rate-chart"
        :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
        role="img"
        :aria-label="t('dashboard.successRate.title')"
        @mouseleave="hoveredIndex = null"
      >
        <line :x1="PAD.left" :y1="TOP_Y" :x2="WIDTH - PAD.right" :y2="TOP_Y" class="rate-grid" />
        <line :x1="PAD.left" :y1="(TOP_Y + BASE_Y) / 2" :x2="WIDTH - PAD.right" :y2="(TOP_Y + BASE_Y) / 2" class="rate-grid" />
        <line :x1="PAD.left" :y1="BASE_Y" :x2="WIDTH - PAD.right" :y2="BASE_Y" class="rate-grid" />
        <text x="2" :y="TOP_Y + 4" class="rate-label">100%</text>
        <text x="2" :y="(TOP_Y + BASE_Y) / 2 + 4" class="rate-label">50%</text>
        <text x="2" :y="BASE_Y + 4" class="rate-label">0%</text>

        <polyline v-if="ratePoints.length > 1" :points="polyline" class="rate-line" />
        <g v-for="point in ratePoints" :key="point.date">
          <circle :cx="point.x" :cy="point.y" r="3.4" class="rate-point" />
          <circle
            :cx="point.x"
            :cy="point.y"
            r="11"
            class="rate-hit"
            tabindex="0"
            :aria-label="ariaLabel(point)"
            @mouseenter="hoveredIndex = point.index"
            @focus="hoveredIndex = point.index"
            @blur="hoveredIndex = null"
          />
          <text
            v-if="point.showLabel"
            :x="point.x"
            :y="HEIGHT - 10"
            text-anchor="middle"
            class="rate-date"
          >
            {{ point.label }}
          </text>
        </g>
      </svg>

      <div v-if="hoveredPoint" class="chart-tooltip rate-tooltip" :style="tooltipStyle">
        <strong>{{ hoveredPoint.date }}</strong>
        <span>{{ t('dashboard.trend.success') }} <b>{{ hoveredPoint.success }}</b> / {{ hoveredPoint.total }}</span>
        <span>{{ hoveredPoint.rate }}%</span>
      </div>
    </div>
  </div>
</template>
