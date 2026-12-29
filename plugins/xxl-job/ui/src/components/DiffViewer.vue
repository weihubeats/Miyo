<script setup lang="ts">
import { computed } from 'vue'
import { t } from '../i18n'
import { diffLines } from '../services/diff'

const props = defineProps<{
  previous: string
  next: string
}>()

const result = computed(() => diffLines(props.previous, props.next))
const hasChanges = computed(() => result.value.added > 0 || result.value.removed > 0)
</script>

<template>
  <div class="diff-viewer">
    <div class="diff-viewer__summary">
      <span class="diff-stat diff-stat--add">+{{ result.added }}</span>
      <span class="diff-stat diff-stat--del">-{{ result.removed }}</span>
      <span v-if="!hasChanges" class="muted">{{ t('diff.noChanges') }}</span>
    </div>
    <div class="diff-viewer__scroll">
      <table class="diff-table">
        <tbody>
          <tr v-for="(row, index) in result.rows" :key="index" :class="`diff-row diff-row--${row.kind}`">
            <td class="diff-line-no">{{ row.oldLine ?? '' }}</td>
            <td class="diff-line-no">{{ row.newLine ?? '' }}</td>
            <td class="diff-sign">{{ row.kind === 'add' ? '+' : row.kind === 'del' ? '-' : '' }}</td>
            <td class="diff-text"><pre>{{ row.text }}</pre></td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>
