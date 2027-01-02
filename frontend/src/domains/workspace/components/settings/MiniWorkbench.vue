<script setup lang="ts">
/**
 * MiniWorkbench：主题 / 风格设置卡内的真实工作台缩略预览。
 *
 * 只消费全局语义 Token（--bg-* / --border / --card-* / --btn-* / --input-* /
 * --accent / 方法色 / 语法色），不写死颜色。外层由 ThemeCard 或 StyleCard 提供
 * `data-theme`/`data-theme-id`/`data-style` 作用域，因此预览与真实界面使用同一套
 * Token，三种视觉风格与任意配色组合都所见即所得；属性仅存在于预览子树，不泄漏到应用。
 */
import { useLocaleStore } from '@/stores/locale'

const t = useLocaleStore().t
const STATUS = '200 OK'
const LATENCY = '42 ms'
const JSON_LINES = {
  open: '{',
  close: '}',
  okKey: '"ok"',
  okVal: 'true',
  idKey: '"id"',
  idVal: '42',
}
</script>

<template>
  <div class="mw" aria-hidden="true">
    <aside class="mw-side">
      <div class="mw-brand">
        <span class="mw-logo" />
        <span class="mw-brandline" />
      </div>
      <div class="mw-nav is-active">
        <span class="mw-method get">GET</span>
        <span class="mw-navline" />
      </div>
      <div class="mw-nav">
        <span class="mw-method post">POST</span>
        <span class="mw-navline short" />
      </div>
      <div class="mw-nav">
        <span class="mw-method put">PUT</span>
        <span class="mw-navline" />
      </div>
    </aside>

    <div class="mw-main">
      <div class="mw-toolbar">
        <span class="mw-pill" />
        <span class="mw-pill short" />
        <span class="mw-spacer" />
        <span class="mw-iconbtn" />
        <span class="mw-iconbtn" />
      </div>

      <div class="mw-request">
        <span class="mw-method get is-chip">GET</span>
        <span class="mw-url">
          <span class="mw-url-text" />
        </span>
        <span class="mw-btn primary">{{ t('editor.send') }}</span>
        <span class="mw-btn">{{ t('common.save') }}</span>
      </div>

      <div class="mw-tabs">
        <span class="mw-tab is-active">{{ t('editor.tabParams') }}</span>
        <span class="mw-tab">{{ t('editor.tabHeaders') }}</span>
        <span class="mw-tab">{{ t('editor.tabBody') }}</span>
      </div>

      <div class="mw-response">
        <div class="mw-status">
          <span class="mw-status-dot" />
          <span class="mw-status-text">{{ STATUS }}</span>
          <span class="mw-ms">{{ LATENCY }}</span>
        </div>
        <div class="mw-json">
          <div><span class="mw-punc">{{ JSON_LINES.open }}</span></div>
          <div class="ind">
            <span class="mw-key">{{ JSON_LINES.okKey }}</span
            ><span class="mw-punc">: </span><span class="mw-bool">{{ JSON_LINES.okVal }}</span
            ><span class="mw-punc">,</span>
          </div>
          <div class="ind">
            <span class="mw-key">{{ JSON_LINES.idKey }}</span
            ><span class="mw-punc">: </span><span class="mw-num">{{ JSON_LINES.idVal }}</span>
          </div>
          <div><span class="mw-punc">{{ JSON_LINES.close }}</span></div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.mw {
  display: flex;
  width: 100%;
  height: 100%;
  min-height: 0;
  background: var(--bg-app);
  color: var(--text-1);
  font-family: var(--font-ui);
  line-height: 1;
  overflow: hidden;
}

/* ---- Sidebar ---- */
.mw-side {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  width: 27%;
  padding: 4px 3px;
  background: var(--sidebar-bg);
  border-right: 1px solid var(--sidebar-border);
}
.mw-brand {
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 2px 2px 4px;
}
.mw-logo {
  flex: none;
  width: 7px;
  height: 7px;
  border-radius: var(--radius-sm);
  background: var(--accent);
}
.mw-brandline {
  width: 55%;
  height: 3px;
  border-radius: 1px;
  background: var(--text-2);
  opacity: 0.55;
}
.mw-nav {
  display: flex;
  align-items: center;
  gap: 3px;
  width: 100%;
  padding: 3px 3px;
  border-radius: var(--btn-radius);
  color: var(--text-2);
}
.mw-nav.is-active {
  background: var(--accent-tint);
  color: var(--accent);
}
.mw-method {
  flex: none;
  font-family: var(--font-mono);
  font-size: 6px;
  font-weight: 700;
  letter-spacing: 0.02em;
}
.mw-method.get {
  color: var(--get);
}
.mw-method.post {
  color: var(--post);
}
.mw-method.put {
  color: var(--put);
}
.mw-method.is-chip {
  padding: 1px 3px;
  border-radius: var(--radius-sm);
  background: color-mix(in srgb, var(--get) 14%, transparent);
}
.mw-navline {
  flex: 1;
  min-width: 0;
  height: 3px;
  border-radius: 1px;
  background: currentColor;
  opacity: 0.35;
}
.mw-navline.short {
  max-width: 60%;
}

/* ---- Main ---- */
.mw-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-panel);
}
.mw-toolbar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 3px;
  height: 13px;
  padding: 0 5px;
  background: var(--topbar-bg, var(--bg-panel));
  border-bottom: 1px solid var(--toolbar-border);
}
.mw-pill {
  width: 22%;
  height: 4px;
  border-radius: var(--radius-pill);
  background: var(--bg-elevated);
  border: 1px solid var(--btn-border);
}
.mw-pill.short {
  width: 12%;
}
.mw-spacer {
  flex: 1;
}
.mw-iconbtn {
  width: 5px;
  height: 5px;
  border-radius: var(--btn-radius);
  background: var(--text-3);
  opacity: 0.45;
}

.mw-request {
  flex: none;
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 4px 5px 3px;
}
.mw-url {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  height: 10px;
  padding: 0 3px;
  border: 1px solid var(--input-border);
  border-radius: var(--input-radius);
  background: var(--input-bg);
}
.mw-url-text {
  width: 62%;
  height: 2px;
  border-radius: 1px;
  background: var(--text-3);
  opacity: 0.55;
}
.mw-btn {
  flex: none;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  height: 10px;
  padding: 0 4px;
  border: 1px solid var(--btn-border);
  border-radius: var(--btn-radius);
  background: var(--btn-bg);
  color: var(--text-2);
  font-size: 5.5px;
  font-weight: 500;
  white-space: nowrap;
}
.mw-btn.primary {
  border-color: transparent;
  background: var(--grad-primary);
  color: var(--text-on-accent);
}

.mw-tabs {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 5px;
  border-bottom: 1px solid var(--border);
  font-size: 5.5px;
  color: var(--text-3);
}
.mw-tab {
  position: relative;
  padding: 3px 0 2px;
  white-space: nowrap;
}
.mw-tab.is-active {
  color: var(--accent);
  font-weight: 600;
}
.mw-tab.is-active::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  bottom: -1px;
  height: 1.5px;
  background: var(--accent);
}

.mw-response {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 3px 5px;
  background: var(--bg-card);
  border-top: 1px solid var(--card-border);
}
.mw-status {
  display: flex;
  align-items: center;
  gap: 3px;
  font-size: 5.5px;
}
.mw-status-dot {
  width: 4px;
  height: 4px;
  flex: none;
  border-radius: var(--radius-pill);
  background: var(--success);
}
.mw-status-text {
  color: var(--success);
  font-weight: 600;
}
.mw-ms {
  margin-left: auto;
  color: var(--text-3);
  font-family: var(--font-mono);
}
.mw-json {
  font-family: var(--font-mono);
  font-size: 5.5px;
  line-height: 1.45;
  color: var(--text-2);
  overflow: hidden;
}
.mw-json .ind {
  padding-left: 7px;
}
.mw-key {
  color: var(--tok-key);
}
.mw-bool {
  color: var(--tok-bool);
}
.mw-num {
  color: var(--tok-num);
}
.mw-punc {
  color: var(--tok-punct);
}
</style>
