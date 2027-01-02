<script setup lang="ts">
/**
 * 市场插件卡片：单列列表布局，左侧信息、右侧操作。
 * 安装方式基于真实目录命中关系：
 * - 命中内置目录 → 随应用内置，调用 installBuiltin；
 * - 未命中内置目录 → 独立发布，调用远程安装；
 * 不通过插件名称/ID 硬编码判断。
 */
import { computed } from 'vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import StatusBadge from '@/components/ui/StatusBadge.vue'
import PluginPermissionSummary from './PluginPermissionSummary.vue'
import { resolveMarketIcon } from './marketIcon'
import { useLocaleStore } from '@/stores/locale'
import { isMarketVersionNewer } from '@/plugins/market'
import type { MarketEntryView } from '@/types/generated/MarketEntryView'
import type { PluginCatalogView } from '@/types/generated/PluginCatalogView'
import type { MarketCardItem } from './marketTypes'

const props = defineProps<{
  item: MarketCardItem
  appVersion: string
  installing: boolean
  remoteBusy: boolean
}>()

const emit = defineEmits<{
  install: [entry: PluginCatalogView]
  update: [entry: PluginCatalogView]
  remoteInstall: [entry: MarketEntryView, url: string]
  copy: [url: string]
  details: [item: MarketCardItem]
}>()

const t = useLocaleStore().t

const icon = computed(() => resolveMarketIcon(props.item))

const typeLabel = computed(() =>
  props.item.builtin
    ? t('plugins.marketTypeBuiltin')
    : t('plugins.marketTypeIndependent'),
)

const categoryLabel = computed(() => {
  const id = props.item.entry.category
  const key = `plugins.category${id.charAt(0).toUpperCase()}${id.slice(1)}`
  const label = t(key)
  return label === key ? id : label
})

const platformLabel = computed(() => {
  const keys = Object.keys(props.item.entry.downloads ?? {})
  if (keys.length === 0) return t('plugins.marketPlatformsAll')
  const names: string[] = []
  const add = (name: string) => {
    if (!names.includes(name)) names.push(name)
  }
  for (const key of keys) {
    const head = key.split('-')[0] ?? key
    if (head === 'macos' || head === 'darwin') add('macOS')
    else if (head === 'windows' || head === 'win') add('Windows')
    else if (head === 'linux') add('Linux')
    else add(head)
  }
  return names.join(' / ')
})

const updateAvailable = computed(() => {
  const catalog = props.item.catalogEntry
  if (!catalog?.installed || !catalog.installed_version) return false
  return isMarketVersionNewer(catalog.manifest.version, catalog.installed_version)
})

const builtinInstallDisabled = computed(
  () => props.installing || !props.item.compatible || !props.item.platformSupported,
)
const remoteInstallDisabled = computed(
  () =>
    props.remoteBusy ||
    props.installing ||
    !props.item.downloadUrl ||
    !props.item.compatible ||
    !props.item.platformSupported,
)
</script>

<template>
  <article
    class="pmc"
    :class="{ 'pmc--incompatible': !item.compatible }"
    :aria-busy="installing || remoteBusy"
  >
    <div class="pmc-main">
      <span class="pmc-icon" :class="{ 'pmc-icon--img': icon.image }" aria-hidden="true">
        <img v-if="icon.image" :src="icon.image" alt="" />
        <Icon v-else :name="icon.name" :size="20" />
      </span>

      <div class="pmc-content">
        <div class="pmc-title-row">
          <h3 class="pmc-name">{{ item.entry.name }}</h3>
          <span class="pmc-version">v{{ item.entry.version }}</span>
          <span class="pmc-type" :class="{ builtin: item.builtin }">{{ typeLabel }}</span>
          <span class="pmc-category">{{ categoryLabel }}</span>
          <StatusBadge v-if="item.installed" tone="ok" :label="t('plugins.installedBadge')" />
          <StatusBadge
            v-if="updateAvailable"
            tone="warn"
            :label="t('plugins.marketUpdateAvailable')"
          />
          <StatusBadge
            v-if="!item.compatible"
            tone="fail"
            :label="t('plugins.incompatible', { v: item.entry.min_app_version })"
          />
          <StatusBadge
            v-else-if="!item.platformSupported"
            tone="fail"
            :label="t('plugins.platformUnsupported')"
          />
        </div>

        <p class="pmc-desc">{{ item.entry.description }}</p>

        <div class="pmc-facts">
          <span class="pmc-fact">
            <span class="pmc-fact-label">{{ t('plugins.marketAuthor') }}</span>
            {{ item.entry.authors.join(', ') || '—' }}
          </span>
          <span class="pmc-fact">
            <span class="pmc-fact-label">{{ t('plugins.marketMinApp') }}</span>
            v{{ item.entry.min_app_version }}
          </span>
          <span class="pmc-fact">
            <span class="pmc-fact-label">{{ t('plugins.marketPlatforms') }}</span>
            {{ platformLabel }}
          </span>
        </div>

        <PluginPermissionSummary :permissions="item.entry.permissions" />

        <p v-if="!item.compatible" class="pmc-note pmc-note--danger" role="status">
          {{
            t('plugins.marketIncompatibleHint', {
              current: appVersion,
              v: item.entry.min_app_version,
            })
          }}
        </p>
        <p v-else-if="!item.platformSupported" class="pmc-note" role="status">
          {{ t('plugins.marketPlatformUnsupportedHint') }}
        </p>
      </div>
    </div>

    <div class="pmc-side">
      <button
        class="pmc-detail-link"
        type="button"
        :aria-label="t('plugins.marketViewDetailsFor', { name: item.entry.name })"
        @click="emit('details', item)"
      >
        {{ t('plugins.marketViewDetails') }}
        <Icon name="chevron-right" :size="13" aria-hidden="true" />
      </button>

      <div class="pmc-actions">
        <template v-if="item.catalogEntry">
          <template v-if="!item.catalogEntry.installed">
            <button
              class="miyo-btn miyo-btn-sm miyo-btn-primary"
              type="button"
              :disabled="builtinInstallDisabled"
              @click="emit('install', item.catalogEntry)"
            >
              {{ installing ? t('plugins.installing') : t('plugins.installAction') }}
            </button>
          </template>
          <template v-else>
            <button
              v-if="updateAvailable"
              class="miyo-btn miyo-btn-sm miyo-btn-primary"
              type="button"
              :disabled="installing"
              @click="emit('update', item.catalogEntry)"
            >
              {{
                installing
                  ? t('plugins.updating')
                  : t('plugins.updateAction', { v: item.catalogEntry.manifest.version })
              }}
            </button>
            <StatusBadge v-else tone="ok" :label="t('plugins.upToDate')" />
          </template>
        </template>

        <template v-else-if="item.installed">
          <StatusBadge tone="ok" :label="t('plugins.installedBadge')" />
          <IconButton
            v-if="item.downloadUrl"
            name="copy"
            :size="15"
            :title="t('plugins.copyDownloadUrl')"
            @click="emit('copy', item.downloadUrl)"
          />
        </template>

        <template v-else>
          <button
            class="miyo-btn miyo-btn-sm miyo-btn-primary"
            type="button"
            :disabled="remoteInstallDisabled"
            @click="emit('remoteInstall', item.entry, item.downloadUrl)"
          >
            {{
              remoteBusy
                ? t('plugins.remoteDownloading')
                : t('plugins.remoteInstall')
            }}
          </button>
          <IconButton
            v-if="item.downloadUrl"
            name="copy"
            :size="15"
            :title="t('plugins.copyDownloadUrl')"
            @click="emit('copy', item.downloadUrl)"
          />
        </template>
      </div>
    </div>
  </article>
</template>

<style scoped>
.pmc {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 164px;
  gap: 16px;
  padding: 16px 18px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--bg-elevated);
  transition:
    border-color var(--dur) var(--ease),
    box-shadow var(--dur) var(--ease);
}
.pmc:hover {
  border-color: var(--border-strong);
  box-shadow: var(--shadow-sm);
}
.pmc--incompatible {
  border-color: color-mix(in srgb, var(--danger) 35%, var(--border));
}

.pmc-main {
  display: flex;
  gap: 14px;
  min-width: 0;
}

.pmc-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 42px;
  height: 42px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-code);
  color: var(--text-3);
}
.pmc-icon--img {
  overflow: hidden;
  background: var(--bg-hover);
}
.pmc-icon img {
  width: 100%;
  height: 100%;
  object-fit: contain;
}

.pmc-content {
  flex: 1;
  min-width: 0;
}

.pmc-title-row {
  display: flex;
  align-items: center;
  gap: 7px;
  flex-wrap: wrap;
}
.pmc-name {
  margin: 0;
  color: var(--text-1);
  font-size: var(--fs-md);
  font-weight: 600;
  line-height: 1.35;
}
.pmc-version {
  color: var(--text-3);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}
.pmc-type,
.pmc-category {
  padding: 1px 7px;
  border: 1px solid var(--border);
  border-radius: var(--radius-pill);
  background: var(--bg-hover);
  color: var(--text-3);
  font-size: var(--fs-2xxs);
  line-height: 1.5;
  white-space: nowrap;
}
.pmc-type.builtin {
  border-color: color-mix(in srgb, var(--accent) 38%, transparent);
  background: var(--accent-tint);
  color: var(--accent);
}

.pmc-desc {
  display: -webkit-box;
  margin: 6px 0 0;
  overflow: hidden;
  color: var(--text-2);
  font-size: var(--fs-sm);
  line-height: 1.55;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
}

.pmc-facts {
  display: flex;
  align-items: center;
  gap: 6px 16px;
  flex-wrap: wrap;
  margin-top: 9px;
  color: var(--text-2);
  font-size: var(--fs-xs);
}
.pmc-fact {
  display: inline-flex;
  align-items: baseline;
  gap: 5px;
  min-width: 0;
}
.pmc-fact-label {
  color: var(--text-3);
}
.pmc-fact-label::after {
  content: '·';
  margin-left: 5px;
  color: var(--text-3);
}

.pmc-note {
  margin: 8px 0 0;
  color: var(--warning);
  font-size: var(--fs-xs);
}
.pmc-note--danger {
  color: var(--danger);
}

.pmc-side {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  justify-content: space-between;
  gap: 12px;
  min-width: 0;
}

.pmc-detail-link {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 0;
  border: none;
  background: none;
  color: var(--text-2);
  font-family: inherit;
  font-size: var(--fs-xs);
  cursor: pointer;
  white-space: nowrap;
}
.pmc-detail-link:hover {
  color: var(--accent);
}

.pmc-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  flex-wrap: wrap;
}
.pmc-actions :deep(.miyo-btn) {
  white-space: nowrap;
}

@media (max-width: 960px) {
  .pmc {
    grid-template-columns: 1fr;
  }
  .pmc-side {
    align-items: center;
    flex-direction: row;
    flex-wrap: wrap;
    padding-left: 56px;
  }
  .pmc-actions {
    margin-left: auto;
  }
}
@media (max-width: 640px) {
  .pmc {
    padding: 14px;
  }
  .pmc-side {
    align-items: stretch;
    flex-direction: column;
    padding-left: 50px;
  }
  .pmc-detail-link {
    align-self: flex-start;
  }
  .pmc-actions {
    justify-content: flex-start;
    margin-left: 0;
  }
  .pmc-actions :deep(button) {
    min-height: 34px;
  }
}
</style>
