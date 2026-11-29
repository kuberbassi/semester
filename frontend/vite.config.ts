import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import path from 'path'
import { fileURLToPath } from 'node:url'

const __dirname = path.dirname(fileURLToPath(import.meta.url))

// https://vite.dev/config/
export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
  server: { port: 5173 },
  esbuild: {
    drop: process.env.NODE_ENV === 'production' ? ['console', 'debugger'] : [],
  },
  build: {
    // Target modern browsers — smaller output, better tree-shaking
    target: 'ES2022',
    // No sourcemaps in production — reduces bundle size
    sourcemap: false,
    rollupOptions: {
      output: {
        manualChunks: {
          vendor:     ['react', 'react-dom', 'react-router-dom'],
          charts:     ['chart.js', 'react-chartjs-2'],
          animations: ['framer-motion'],
          // Split all Tiptap extensions into their own chunk — kept out of the main bundle
          tiptap:     [
            '@tiptap/react',
            '@tiptap/starter-kit',
            '@tiptap/extension-image',
            '@tiptap/extension-link',
            '@tiptap/extension-placeholder',
            '@tiptap/extension-task-item',
            '@tiptap/extension-task-list',
            '@tiptap/extension-text-align',
            '@tiptap/extension-underline',
            '@tiptap/extension-youtube',
          ],
          // PDF/canvas libs only needed on demand — isolated from main entry
          pdf:        ['jspdf', 'jspdf-autotable', 'html2canvas'],
        },
      },
    },
  },
})
