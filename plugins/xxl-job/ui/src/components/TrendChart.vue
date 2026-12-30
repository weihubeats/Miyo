<script setup lang="ts">
import { computed, ref } from 'vue'
import { t } from '../i18n'
import { formatNumber } from '../services/display'
import type { DashboardTrendPoint } from '../types'

const props = defineProps<{
  points: DashboardTrendPoint[]
  unsupported?: boolean
}>()

const WIDTH = 760
const HEIGHT = 260
const PAD = { left: 46, right: 14, top: 16, bottom: 34 }
const PLOT_W = WIDTH - PAD.left - PAD.right
const PLOT_H = HEIGHT - PAD.top - PAD.bottom
const BASE_Y = PAD.top + PLOT_H

const hoveredIndex = ref<number | null>(null)

const hasData = computed(() =>
  props.points.some(
    (point) => (point.total ?? 0) > 0 || (point.success ?? 0) > 0 || (point.failure ?? 0) > 0,
  ),
)

function rawTotal(point: DashboardTrendPoint): number | null {
  if (typeof point.total === 'number') return point.total
  if (typeof point.success === 'number' || typeof point.failure === 'number') {
    return (point.success ?? 0) + (point.failure ?? 0)
  }
  return null
}

function niceStep(value: number): number {
  const exponent = Math.floor(Math.log10(Math.max(1, value)))
  const base = 10 ** exponent
  const fraction = value / base
  if (fraction <= 1) return base
  if (fraction <= 2) return 2 * base
  if (fraction <= 5) return 5 * base
  return 10 * base
}

const yScale = computed(() => {
  let max = 0
  for (const point of props.points) {
    const total = rawTotal(point)
    if (total !== null && total > max) max = total
  }
  const step = max <= 4 ? 1 : niceStep(max / 4)
  const niceMax = Math.max(4, step * 4)
  const unit = PLOT_H / niceMax
  const ticks = Array.from({ length: 5 }, (_, index) => {
    const value = step * (4 - index)
    return { value, y: PAD.top + (niceMax - value) * unit }
  })
  return { niceMax, unit, ticks }
})

const labelStep = computed(() => Math.max(1, Math.ceil(props.points.length / 7)))

function shortDate(value: string): string {
  return value.length >= 10 ? value.slice(5) : value
}

const bars = computed(() => {
  const count = Math.max(1, props.points.length)
  const slot = PLOT_W / count
  const barWidth = Math.max(8, Math.min(44, slot * 0.54))
  return props.points.map((point, index) => {
    const totalValue = rawTotal(point)
    const total = totalValue !== null && totalValue > 0 ? totalValue : 0
    const successValue = typeof point.success === 'number' ? point.success : null
    const failureValue = typeof point.failure === 'number' ? point.failure : null
    const success = Math.max(0, Math.min(total, successValue ?? 0))
    const failure = Math.max(0, Math.min(total - success, failureValue ?? 0))
    const other = Math.max(0, total - success - failure)
    const unit = yScale.value.unit
    const successH = success * unit
    const failureH = failure * unit
    const otherH = other * unit
    const successY = BASE_Y - successH
    const failureY = successY - failureH
    const otherY = failureY - otherH
    const center = PAD.left + slot * (index + 0.5)
    return {
      index,
      date: point.date,
      label: shortDate(point.date),
      showLabel: index % labelStep.value === 0 || index === count - 1,
      fullDate: point.date,
      totalValue,
      successValue,
      failureValue,
      hitX: PAD.left + slot * index,
      hitW: slot,
      center,
      x: center - barWidth / 2,
      width: barWidth,
      successH,
      successY,
      failureH,
      failureY,
      otherH,
      otherY,
    }
  })
})

const hoveredBar = computed(() =>
  hoveredIndex.value === null ? null : bars.value[hoveredIndex.value] ?? null,
)

const tooltipStyle = computed(() => {
  if (!hoveredBar.value) return {}
  const percent = (hoveredBar.value.center / WIDTH) * 100
  return { left: `${Math.min(88, Math.max(12, percent))}%`, top: '8px' }
})

function ariaLabel(point: DashboardTrendPoint): string {
  return `${point.date} · ${t('dashboard.trend.total')} ${formatNumber(rawTotal(point))} · ${t('dashboard.trend.success')} ${formatNumber(point.success)} · ${t('dashboard.trend.failure')} ${formatNumber(point.failure)}`
}
</script>

<template>
  <div class="chart-block trend-chart-block">
    <div class="chart-legend">
      <span><i class="legend-dot legend-dot--total" />{{ t('dashboard.trend.total') }}</span>
      <span><i class="legend-dot legend-dot--success" />{{ t('dashboard.trend.success') }}</span>
      <span><i class="legend-dot legend-dot--failure" />{{ t('dashboard.trend.failure') }}</span>
    </div>

    <div v-if="unsupported" class="chart-empty">{{ t('dashboard.trend.unsupported') }}</div>
    <div v-else-if="!hasData" class="chart-empty">{{ t('dashboard.trend.empty') }}</div>
    <div v-else class="trend-chart">
      <svg
        class="trend-chart-svg"
        :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
        role="img"
        :aria-label="t('dashboard.trend.title')"
        @mouseleave="hoveredIndex = null"
      >
        <g class="trend-grid">
          <template v-for="tick in yScale.ticks" :key="tick.value">
            <line
              :x1="PAD.left"
              :x2="WIDTH - PAD.right"
              :y1="tick.y"
              :y2="tick.y"
              class="trend-grid-line"
            />
            <text :x="PAD.left - 8" :y="tick.y + 4" text-anchor="end" class="trend-axis-label">
              {{ formatNumber(tick.value) }}
            </text>
          </template>
        </g>

        <g v-for="bar in bars" :key="bar.date">
          <rect
            v-if="bar.successH > 0"
            :x="bar.x"
            :y="bar.successY"
            :width="bar.width"
            :height="bar.successH"
            rx="2"
            class="trend-seg trend-seg--success"
          />
          <rect
            v-if="bar.failureH > 0"
            :x="bar.x"
            :y="bar.failureY"
            :width="bar.width"
            :height="bar.failureH"
            rx="1.5"
            class="trend-seg trend-seg--failure"
          />
          <rect
            v-if="bar.otherH > 0"
            :x="bar.x"
            :y="bar.otherY"
            :width="bar.width"
            :height="bar.otherH"
            rx="1.5"
            class="trend-seg trend-seg--other"
          />
          <rect
            :x="bar.hitX"
            :y="PAD.top"
            :width="bar.hitW"
            :height="PLOT_H"
            class="trend-hit"
            tabindex="0"
            :aria-label="ariaLabel({ date: bar.fullDate, total: bar.totalValue, success: bar.successValue, failure: bar.failureValue })"
            @mouseenter="hoveredIndex = bar.index"
            @focus="hoveredIndex = bar.index"
            @blur="hoveredIndex = null"
          />
          <text
            v-if="bar.showLabel"
            :x="bar.center"
            :y="HEIGHT - 10"
            text-anchor="middle"
            class="trend-x-label"
          >
            {{ bar.label }}
          </text>
        </g>
      </svg>

      <div v-if="hoveredBar" class="chart-tooltip trend-tooltip" :style="tooltipStyle">
        <strong>{{ hoveredBar.fullDate }}</strong>
        <span>
          <i class="legend-dot legend-dot--total" />
          {{ t('dashboard.trend.total') }}
          <b>{{ formatNumber(hoveredBar.totalValue) }}</b>
        </span>
        <span>
          <i class="legend-dot legend-dot--success" />
          {{ t('dashboard.trend.success') }}
          <b>{{ formatNumber(hoveredBar.successValue) }}</b>
        </span>
        <span>
          <i class="legend-dot legend-dot--failure" />
          {{ t('dashboard.trend.failure') }}
          <b>{{ formatNumber(hoveredBar.failureValue) }}</b>
        </span>
      </div>
    </div>
  </div>
</template>
