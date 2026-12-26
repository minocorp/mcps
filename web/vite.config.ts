import path from 'node:path';
import tailwindcss from '@tailwindcss/vite';
import react from '@vitejs/plugin-react';
import { defineConfig } from 'vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:4242',
      '/mcp': 'http://127.0.0.1:4242',
      '/auth': 'http://127.0.0.1:4242',
      '/.well-known': 'http://127.0.0.1:4242',
      '/healthz': 'http://127.0.0.1:4242',
    },
  },
});
