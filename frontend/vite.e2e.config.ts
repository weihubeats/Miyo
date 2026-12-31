import { fileURLToPath, URL } from 'node:url'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'

/**
 * E2E 模式的 Vite 配置。
 *
 * 只把 @tauri-apps/api 的 IPC/事件入口替换为内存假后端；页面、store、
 * useMiyoApi、组件树都保持生产代码不变。生产构建不使用此配置。
 */
export default defineConfig({
  plugins: [vue(), tailwindcss()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
      '@tauri-apps/api/core': fileURLToPath(new URL('./src/e2e/mockCore.ts', import.meta.url)),
      '@tauri-apps/api/event': fileURLToPath(new URL('./src/e2e/mockEvent.ts', import.meta.url)),
      '@tauri-apps/api/path': fileURLToPath(new URL('./src/e2e/mockPath.ts', import.meta.url)),
      '@tauri-apps/api/window': fileURLToPath(new URL('./src/e2e/mockWindows.ts', import.meta.url)),
      '@tauri-apps/api/webview': fileURLToPath(new URL('./src/e2e/mockWindows.ts', import.meta.url)),
      '@tauri-apps/api/webviewWindow': fileURLToPath(new URL('./src/e2e/mockWindows.ts', import.meta.url)),
      '@tauri-apps/plugin-dialog': fileURLToPath(new URL('./src/e2e/mockDialog.ts', import.meta.url)),
    },
  },
  server: { host: '127.0.0.1', port: 5199, strictPort: true },
  base: './',
  clearScreen: false,
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    target: ['es2020', 'chrome87', 'edge88', 'firefox78', 'safari14'],
    cssTarget: ['chrome90', 'edge90', 'firefox88', 'safari14'],
  },
})
