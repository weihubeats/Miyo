<script setup lang="ts">
/**
 * 市场插件详情抽屉：在安装前展示完整信息、权限声明与安装说明。
 * 只依赖市场索引条目与 catalog 命中关系，不复用已安装插件的数据，避免与插件管理逻辑耦合。
 */
import { computed } from 'vue'
import Drawer from '@/components/ui/Drawer.vue'
import Icon from '@/components/ui/Icon.vue'
import IconButton from '@/components/ui/IconButton.vue'
import StatusBadge from '@/components/ui/StatusBadge.vue'
import PluginPermissionSummary from './PluginPermissionSummary.vue'
import { resolveMarketIcon } from './marketIcon'
import { useLocaleStore } from '@/stores/locale'
import { isMarketPlatformSupported, isMarketVersionNewer, resolveMarketDownloadUrl } from '@/plugins/market'
import type { MarketEntryView } from '@/types/generated/MarketEntryView'
import type { PluginCatalogView } from '@/types/generated/PluginCatalogView'
import type { MarketCardItem } from './marketTypes'

const props = defineProps<{
  open: boolean
  item: MarketCardItem | null
  appVersion: string
  hostPlatform: string
  installing: boolean
  remoteBusy: boolean
}>()

const emit = defineEmits<{
  close: []
  install: [entry: PluginCatalogView]
  update: [entry: PluginCatalogView]
  remoteInstall: [entry: MarketEntryView, url: string]
  copy: [url: string]
  viewInstalled: [pluginId: string]
}>()

const t = useLocaleStore().t

const icon = computed(() => resolveMarketIcon(props.item))

const categoryLabel = computed(() => {
  if (!props.item) return ''
  const id = props.item.entry.category
  const key = `plugins.category${id.charAt(0).toUpperCase()}${id.slice(1)}`
  const label = t(key)
  return label === key ? id : label
})

const typeLabel = computed(() =>
  props.item?.builtin
    ? t('plugins.marketTypeBuiltin')
    : t('plugins.marketTypeIndependent'),
)

const platformLabel = computed(() => {
  if (!props.item) return ''
  const keys = Object.keys(props.item.entry.downloads ?? {})
  if (keys.length === 0) return t('plugins.marketPlatformsAll')
  const names: string[] = []
  for (const key of keys) {
    const head = key.split('-')[0] ?? key
    const name =
      head === 'macos' || head === 'darwin'
        ? 'macOS'
        : head === 'windows' || head === 'win'
          ? 'Windows'
          : head === 'linux'
            ? 'Linux'
            : head
    if (!names.includes(name)) names.push(name)
  }
  return names.join(' / ')
})

const platformSupported = computed(() =>
  props.item ? isMarketPlatformSupported(props.item.entry, props.hostPlatform) : false,
)
const downloadUrl = computed(() =>
  props.item ? resolveMarketDownloadUrl(props.item.entry, props.hostPlatform) : '',
)

const updateAvailable = computed(() => {
  const catalog = props.item?.catalogEntry
  if (!catalog?.installed || !catalog.installed_version) return false
  return isMarketVersionNewer(catalog.manifest.version, catalog.installed_version)
})

const builtinInstallDisabled = computed(
  () =>
    !props.item ||
    props.installing ||
    !props.item.compatible ||
    !platformSupported.value,
)
const remoteInstallDisabled = computed(
  () =>
    !props.item ||
    props.remoteBusy ||
    props.installing ||
    !downloadUrl.value ||
    !props.item.compatible ||
    !platformSupported.value,
)

const installSourceLabel = computed(() =>
  props.item?.builtin
    ? t('plugins.marketSourceBuiltin')
    : t('plugins.marketSourceIndependent'),
)

function requestViewInstalled(): void {
  if (props.item) emit('viewInstalled', props.item.entry.id)
}
</script>

<template>
  <Drawer
    :open="open"
    :title="item ? item.entry.name : t('plugins.marketDetailsTitle')"
    width="620px"
    @close="emit('close')"
  >
    <div v-if="item" class="pmd">
      <header class="pmd-head">
        <span class="pmd-icon" :class="{ 'pmd-icon--img': icon.image }" aria-hidden="true">
          <img v-if="icon.image" :src="icon.image" alt="" />
          <Icon v-else :name="icon.name" :size="24" />
        </span>
        <div class="pmd-head-text">
          <div class="pmd-name-row">
            <strong>{{ item.entry.name }}</strong>
            <span class="pmd-version">v{{ item.entry.version }}</span>
          </div>
          <div class="pmd-subline">
            <code class="pmd-id">{{ item.entry.id }}</code>
            <span class="pmd-sep" aria-hidden="true">·</span>
            <span>{{ item.entry.authors.join(', ') || '—' }}</span>
            <span class="pmd-sep" aria-hidden="true">·</span>
            <span>{{ typeLabel }}</span>
            <span class="pmd-sep" aria-hidden="true">·</span>
            <span>{{ categoryLabel }}</span>
          </div>
          <div class="pmd-badges">
            <StatusBadge v-if="item.installed" tone="ok" :label="t('plugins.installedBadge')" />
            <StatusBadge
              v-else-if="item.compatible && platformSupported"
              tone="wait"
              :label="t('plugins.marketNotInstalled')"
            />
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
              v-else-if="!platformSupported"
              tone="fail"
              :label="t('plugins.platformUnsupported')"
            />
          </div>
        </div>
      </header>

      <p class="pmd-desc">{{ item.entry.description }}</p>

      <dl class="pmd-facts">
        <div>
          <dt>{{ t('plugins.marketAuthor') }}</dt>
          <dd>{{ item.entry.authors.join(', ') || '—' }}</dd>
        </div>
        <div>
          <dt>{{ t('plugins.marketMinApp') }}</dt>
          <dd>v{{ item.entry.min_app_version }}</dd>
        </div>
        <div>
          <dt>{{ t('plugins.marketSDKVersion') }}</dt>
          <dd>{{ item.entry.sdk_version }}</dd>
        </div>
        <div>
          <dt>{{ t('plugins.marketCurrentPlatform') }}</dt>
          <dd>
            {{ hostPlatform || '—' }} ·
            {{
              platformSupported
                ? t('plugins.marketCurrentPlatformSupported')
                : t('plugins.marketCurrentPlatformUnsupported')
            }}
          </dd>
        </div>
        <div>
          <dt>{{ t('plugins.marketPlatforms') }}</dt>
          <dd>{{ platformLabel }}</dd>
        </div>
        <div>
          <dt>{{ t('plugins.marketInstallSource') }}</dt>
          <dd>{{ installSourceLabel }}</dd>
        </div>
      </dl>

      <p v-if="!item.compatible" class="pmd-note pmd-note--danger" role="status">
        {{
          t('plugins.marketIncompatibleHint', {
            current: appVersion,
            v: item.entry.min_app_version,
          })
        }}
      </p>
      <p v-else-if="!platformSupported" class="pmd-note" role="status">
        {{ t('plugins.marketPlatformUnsupportedHint') }}
      </p>

      <section class="pmd-section">
        <h3>{{ t('plugins.permSection') }}</h3>
        <PluginPermissionSummary :permissions="item.entry.permissions" start-expanded />
        <p class="pmd-perm-note">{{ t('plugins.marketPermissionNote') }}</p>
      </section>

      <section class="pmd-section">
        <h3>{{ t('plugins.marketInstallSection') }}</h3>
        <p class="pmd-install-desc">
          {{
            item.builtin
              ? t('plugins.marketInstallBuiltin')
              : t('plugins.marketInstallIndependent')
          }}
        </p>
      </section>

      <section class="pmd-section">
        <h3>{{ t('plugins.marketChangelog') }}</h3>
        <p v-if="item.entry.changelog" class="pmd-changelog">{{ item.entry.changelog }}</p>
        <p v-else class="pmd-empty">{{ t('plugins.marketNoChangelog') }}</p>
      </section>
    </div>

    <template v-if="item" #footer>
      <div class="pmd-actions">
        <button
          v-if="item.installed"
          class="miyo-btn miyo-btn-sm"
          type="button"
          @click="requestViewInstalled"
        >
          {{ t('plugins.marketViewInstalled') }}
        </button>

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
            v-if="downloadUrl"
            name="copy"
            :size="15"
            :title="t('plugins.copyDownloadUrl')"
            @click="emit('copy', downloadUrl)"
          />
        </template>
        <template v-else>
          <button
            class="miyo-btn miyo-btn-sm miyo-btn-primary"
            type="button"
            :disabled="remoteInstallDisabled"
            @click="emit('remoteInstall', item.entry, downloadUrl)"
          >
            {{
              remoteBusy
                ? t('plugins.remoteDownloading')
                : t('plugins.remoteInstall')
            }}
          </button>
          <IconButton
            v-if="downloadUrl"
            name="copy"
            :size="15"
            :title="t('plugins.copyDownloadUrl')"
            @click="emit('copy', downloadUrl)"
          />
        </template>
      </div>
    </template>
  </Drawer>
</template>

<style scoped>
.pmd {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
.pmd-head {
  display: flex;
  gap: 14px;
}
.pmd-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 48px;
  height: 48px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-code);
  color: var(--text-3);
}
.pmd-icon--img {
  overflow: hidden;
}
.pmd-icon img {
  width: 100%;
  height: 100%;
  object-fit: contain;
}
.pmd-head-text {
  min-width: 0;
}
.pmd-name-row {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  color: var(--text-1);
  font-size: var(--fs-md);
}
.pmd-version {
  color: var(--text-3);
  font-family: var(--font-mono);
  font-size: var(--fs-xs);
}
.pmd-subline {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  margin-top: 5px;
  color: var(--text-3);
  font-size: var(--fs-xs);
}
.pmd-id {
  color: var(--text-2);
  font-family: var(--font-mono);
  font-size: var(--fs-2xxs);
}
.pmd-sep {
  color: var(--text-3);
}
.pmd-badges {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
  margin-top: 8px;
}
.pmd-desc {
  margin: 0;
  color: var(--text-2);
  font-size: var(--fs-sm);
  line-height: 1.65;
  white-space: pre-wrap;
}
.pmd-facts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px 18px;
  margin: 0;
  padding: 12px 14px;
  border: 1px solid var(--border);
  border-radius: var(--radius-md);
  background: var(--bg-code);
}
.pmd-facts div {
  min-width: 0;
}
.pmd-facts dt {
  color: var(--text-3);
  font-size: var(--fs-2xxs);
}
.pmd-facts dd {
  margin: 3px 0 0;
  overflow: hidden;
  color: var(--text-2);
  font-size: var(--fs-xs);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pmd-facts code {
  font-family: var(--font-mono);
}
.pmd-note {
  margin: 0;
  color: var(--warning);
  font-size: var(--fs-xs);
  line-height: 1.55;
}
.pmd-note--danger {
  color: var(--danger);
}
.pmd-section h3 {
  margin: 0 0 8px;
  color: var(--text-2);
  font-size: var(--fs-xs);
  font-weight: 600;
  letter-spacing: 0.03em;
  text-transform: uppercase;
}
.pmd-section :deep(.pps) {
  margin-top: 0;
}
.pmd-section :deep(.pps-list) {
  grid-template-columns: 1fr;
}
.pmd-perm-note,
.pmd-install-desc {
  margin: 8px 0 0;
  color: var(--text-3);
  font-size: var(--fs-xs);
  line-height: 1.6;
}
.pmd-changelog {
  margin: 0;
  color: var(--text-2);
  font-size: var(--fs-sm);
  line-height: 1.65;
  white-space: pre-wrap;
}
.pmd-empty {
  margin: 0;
  color: var(--text-3);
  font-size: var(--fs-xs);
}
.pmd-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  flex-wrap: wrap;
}
@media (max-width: 640px) {
  .pmd-facts {
    grid-template-columns: 1fr;
  }
}
</style>
