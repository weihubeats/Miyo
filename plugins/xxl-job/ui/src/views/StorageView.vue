<script setup lang="ts">
import PageHeader from '../components/PageHeader.vue'
import StatePanel from '../components/StatePanel.vue'
import {
  deleteStorageValue,
  loadStorageKeys,
  readStorageValue,
  saveStorageValue,
  storageBusy,
  storageDraftKey,
  storageDraftValue,
  storageKeys,
  storageMessage,
} from '../stores/plugin'
</script>

<template>
  <div class="view-stack">
    <PageHeader
      title="私有存储自检"
      description="写入 Sidecar 插件私有数据目录的 plugin-store.json（键必须以 xxl. 开头）。"
    >
      <template #actions>
        <button class="btn" :disabled="storageBusy.value" @click="loadStorageKeys">刷新键列表</button>
      </template>
    </PageHeader>

    <section class="panel">
      <div class="storage-layout">
        <div class="field">
          <label for="storage-key">键</label>
          <input id="storage-key" v-model="storageDraftKey.value" class="input" maxlength="128" />
        </div>
        <div class="field">
          <label for="storage-value">值（JSON）</label>
          <textarea id="storage-value" v-model="storageDraftValue.value" class="textarea" rows="8" spellcheck="false" />
        </div>
        <div class="actions">
          <button class="btn btn--primary" :disabled="storageBusy.value" @click="saveStorageValue">
            保存
          </button>
          <button class="btn" :disabled="storageBusy.value" @click="readStorageValue(storageDraftKey.value)">
            读取
          </button>
          <button class="btn btn--danger" :disabled="storageBusy.value" @click="deleteStorageValue(storageDraftKey.value)">
            删除
          </button>
        </div>
        <p v-if="storageMessage.value" class="notice">{{ storageMessage.value }}</p>
      </div>
    </section>

    <section class="panel">
      <h2>已保存的键</h2>
      <StatePanel v-if="storageKeys.length === 0" kind="empty" message="暂无数据" />
      <ul v-else class="key-list">
        <li v-for="key in storageKeys" :key="key" class="key-list__item">
          <button class="link-button" @click="readStorageValue(key)">{{ key }}</button>
          <button class="btn btn--small" @click="deleteStorageValue(key)">删除</button>
        </li>
      </ul>
    </section>
  </div>
</template>
