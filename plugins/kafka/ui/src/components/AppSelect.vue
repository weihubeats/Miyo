<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'

export interface AppSelectOption {
  label: string
  value: string | number
  disabled?: boolean
}

const props = withDefaults(
  defineProps<{
    modelValue: any
    options: AppSelectOption[]
    disabled?: boolean
    compact?: boolean
    placeholder?: string
    ariaLabel?: string
  }>(),
  {
    disabled: false,
    compact: false,
    placeholder: '—',
    ariaLabel: '',
  },
)

const emit = defineEmits<{
  (event: 'update:modelValue', value: any): void
  (event: 'change', value: any): void
}>()

const rootRef = ref<HTMLElement | null>(null)
const triggerRef = ref<HTMLButtonElement | null>(null)
const menuRef = ref<HTMLElement | null>(null)
const open = ref(false)
const activeIndex = ref(-1)
const menuStyle = ref<Record<string, string>>({})

const selectedIndex = computed(() =>
  props.options.findIndex((option) => option.value === props.modelValue),
)
const selectedOption = computed(() => (selectedIndex.value >= 0 ? props.options[selectedIndex.value] : null))
const selectedLabel = computed(() => selectedOption.value?.label ?? props.placeholder)

function updatePosition(): void {
  const trigger = triggerRef.value
  if (!trigger) return
  const rect = trigger.getBoundingClientRect()
  const gap = 6
  const menuHeight = Math.min(300, Math.max(44, props.options.length * 36 + 10))
  const spaceBelow = window.innerHeight - rect.bottom - gap
  const spaceAbove = rect.top - gap
  const openUp = spaceBelow < menuHeight && spaceAbove > spaceBelow
  const maxHeight = Math.max(112, Math.min(300, openUp ? spaceAbove : spaceBelow))
  const style: Record<string, string> = {
    left: `${Math.max(8, Math.min(rect.left, window.innerWidth - rect.width - 8))}px`,
    width: `${Math.max(120, rect.width)}px`,
    maxHeight: `${maxHeight}px`,
  }
  if (openUp) style.bottom = `${window.innerHeight - rect.top + gap}px`
  else style.top = `${rect.bottom + gap}px`
  menuStyle.value = style
}

function moveActive(direction: number): void {
  const count = props.options.length
  if (count === 0) return
  let next = activeIndex.value
  for (let step = 0; step < count; step += 1) {
    next = (next + direction + count) % count
    if (!props.options[next]?.disabled) {
      activeIndex.value = next
      return
    }
  }
}

function openMenu(): void {
  if (props.disabled || open.value) return
  open.value = true
  activeIndex.value = selectedIndex.value >= 0 ? selectedIndex.value : -1
  updatePosition()
  void nextTick(() => {
    const active = menuRef.value?.querySelector<HTMLElement>('.app-select-option--active')
    if (active && typeof active.scrollIntoView === 'function') {
      active.scrollIntoView({ block: 'nearest' })
    }
  })
}

function closeMenu(): void {
  if (!open.value) return
  open.value = false
  activeIndex.value = -1
}

function toggleMenu(): void {
  if (open.value) closeMenu()
  else openMenu()
}

function selectOption(option: AppSelectOption): void {
  if (option.disabled) return
  const changed = option.value !== props.modelValue
  emit('update:modelValue', option.value)
  if (changed) emit('change', option.value)
  closeMenu()
  triggerRef.value?.focus()
}

function onTriggerKeydown(event: KeyboardEvent): void {
  switch (event.key) {
    case 'ArrowDown':
      event.preventDefault()
      if (!open.value) openMenu()
      else moveActive(1)
      break
    case 'ArrowUp':
      event.preventDefault()
      if (!open.value) openMenu()
      else moveActive(-1)
      break
    case 'Home':
      if (open.value) {
        event.preventDefault()
        activeIndex.value = -1
        moveActive(1)
      }
      break
    case 'End':
      if (open.value) {
        event.preventDefault()
        activeIndex.value = 0
        moveActive(-1)
      }
      break
    case 'Enter':
    case ' ':
      event.preventDefault()
      if (!open.value) {
        openMenu()
      } else if (activeIndex.value >= 0) {
        const option = props.options[activeIndex.value]
        if (option) selectOption(option)
      }
      break
    case 'Escape':
      if (open.value) {
        event.preventDefault()
        closeMenu()
      }
      break
    case 'Tab':
      closeMenu()
      break
  }
}

function onDocumentPointerDown(event: PointerEvent): void {
  if (!open.value) return
  const target = event.target as Node | null
  if (target && (rootRef.value?.contains(target) || menuRef.value?.contains(target))) return
  closeMenu()
}

function onViewportChange(): void {
  if (open.value) updatePosition()
}

watch(
  () => props.disabled,
  (disabled) => {
    if (disabled) closeMenu()
  },
)

onMounted(() => {
  document.addEventListener('pointerdown', onDocumentPointerDown)
  window.addEventListener('resize', onViewportChange)
  window.addEventListener('scroll', onViewportChange, true)
})

onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onDocumentPointerDown)
  window.removeEventListener('resize', onViewportChange)
  window.removeEventListener('scroll', onViewportChange, true)
})
</script>

<template>
  <div
    ref="rootRef"
    class="app-select"
    :class="{
      'app-select--open': open,
      'app-select--disabled': disabled,
      'app-select--compact': compact,
    }"
  >
    <button
      ref="triggerRef"
      class="app-select__trigger"
      type="button"
      :disabled="disabled"
      :aria-label="ariaLabel || selectedLabel"
      aria-haspopup="listbox"
      :aria-expanded="open"
      @click="toggleMenu"
      @keydown="onTriggerKeydown"
    >
      <span class="app-select__value">{{ selectedLabel }}</span>
      <svg class="app-select__caret" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>
    </button>
    <Teleport to="body">
      <div
        v-if="open"
        ref="menuRef"
        class="app-select-menu"
        role="listbox"
        :style="menuStyle"
      >
        <button
          v-for="(option, index) in options"
          :key="`${option.value}-${index}`"
          class="app-select-option"
          :class="{
            'app-select-option--selected': option.value === modelValue,
            'app-select-option--active': index === activeIndex,
            'app-select-option--disabled': option.disabled,
          }"
          type="button"
          role="option"
          :aria-selected="option.value === modelValue"
          :disabled="option.disabled"
          @mouseenter="!option.disabled && (activeIndex = index)"
          @mousedown.prevent
          @click="selectOption(option)"
        >
          <span class="app-select-option__label">{{ option.label }}</span>
          <svg v-if="option.value === modelValue" class="app-select-option__check" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 4.5 4.5L19 7"/></svg>
        </button>
      </div>
    </Teleport>
  </div>
</template>
