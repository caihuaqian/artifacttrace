import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  server: {
    proxy: {
      // WebSocket 代理
      '/ws': {
        target: 'ws://127.0.0.1:8816',
        ws: true,
      },
      // HTTP API 代理
      '/api': {
        target: 'http://127.0.0.1:8816',
        changeOrigin: true,
      },
      // 健康检查等
      '/health': {
        target: 'http://127.0.0.1:8816',
        changeOrigin: true,
      },
    },
  },
})
