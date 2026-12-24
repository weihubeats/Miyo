<script setup lang="ts" generic="T">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'

const props = withDefaults(
  defineProps<{
    items: T[]
    itemHeight: number | ((item: T, index: number) => number)
    itemKey?: (item: T, index: number) => string | number
    overscan?: number
  }>(),
  { overscan: 8 },
)

const viewport = ref<HTMLElement | null>(null)
const scrollTop = ref(0)
const viewportHeight = ref(0)
let resizeObserver: ResizeObserver | null = null

const heights = computed<number[]>(() => {
  const measure = props.itemHeight
  return props.items.map((item, index) =>
    typeof measure === 'function' ? measure(item, index) : measure,
  )
})

const offsets = computed<number[]>(() => {
  const list = heights.value
  const result = new Array<number>(list.length + 1)
  result[0] = 0
  for (let i = 0; i < list.length; i += 1) {
    result[i + 1] = result[i] + Math.max(0, list[i])
  }
  return result
})

const totalHeight = computed(() => offsets.value[heights.value.length] ?? 0)

const visibleEntries = computed(() => {
  const count = props.items.length
  if (!count) return []
  const list = offsets.value
  const average = totalHeight.value / count || 28
  const overscanPx = props.overscan * average
  const top = Math.max(0, scrollTop.value - overscanPx)
  const bottom = scrollTop.value + Math.max(viewportHeight.value, average) + overscanPx

  let lo = 0
  let hi = count - 1
  let start = 0
  while (lo <= hi) {
    const mid = (lo + hi) >> 1
    if (list[mid] <= top) {
      start = mid
      lo = mid + 1
    } else {
      hi = mid - 1
    }
  }
  let end = start
  while (end < count && list[end] < bottom) end += 1

  const entries: { item: T; index: number; top: number; height: number }[] = []
  for (let index = start; index < end; index += 1) {
    entries.push({
      item: props.items[index],
      index,
      top: list[index],
      height: heights.value[index],
    })
  }
  return entries
})

function keyOf(item: T, index: number): string | number {
  return props.itemKey ? props.itemKey(item, index) : index
}

function onScroll(): void {
  scrollTop.value = viewport.value?.scrollTop ?? 0
}

function measureViewport(): void {
  viewportHeight.value = viewport.value?.clientHeight ?? 0
}

function scrollToTop(): void {
  scrollTop.value = 0
  if (viewport.value) viewport.value.scrollTop = 0
}

// 列表变短时把滚动位置夹回有效范围，避免出现大片空白。
watch(totalHeight, (height) => {
  const el = viewport.value
  if (!el) return
  const max = Math.max(0, height - el.clientHeight)
  if (el.scrollTop > max) {
    el.scrollTop = max
    scrollTop.value = max
  }
})

onMounted(() => {
  measureViewport()
  if (typeof ResizeObserver !== 'undefined' && viewport.value) {
    resizeObserver = new ResizeObserver(measureViewport)
    resizeObserver.observe(viewport.value)
  }
})

onUnmounted(() => {
  resizeObserver?.disconnect()
  resizeObserver = null
})

defineExpose({ scrollToTop })
</script>

<template>
  <div ref="viewport" class="virtual-list" @scroll.passive="onScroll">
    <div class="virtual-list-spacer" :style="{ height: `${totalHeight}px` }">
      <div
        v-for="entry in visibleEntries"
        :key="keyOf(entry.item, entry.index)"
        class="virtual-list-row"
        :style="{ transform: `translateY(${entry.top}px)`, height: `${entry.height}px` }"
      >
        <slot :item="entry.item" :index="entry.index" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.virtual-list {
  position: relative;
  flex: 1 1 auto;
  min-height: 0;
  overflow-x: hidden;
  overflow-y: auto;
  padding-right: 2px;
}

.virtual-list-spacer {
  position: relative;
  width: 100%;
}

.virtual-list-row {
  position: absolute;
  top: 0;
  right: 0;
  left: 0;
  will-change: transform;
}
</style>
