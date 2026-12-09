import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'

export default defineConfig({
  plugins: [
    // Stringified static markup goes in through innerHTML, where the CSP's style-src 'self' blocks its style attributes.
    vue({ template: { compilerOptions: { hoistStatic: false } } }),
    tailwindcss(),
  ],
  server: {
    port: 5173,
    proxy: { '/api': `http://localhost:${process.env.MYND_E2E_PORT || 3456}` },
  },
  build: {
    outDir: 'dist',
    // Wipes dist/, including the tracked dist/.gitkeep that src/http.rs's
    // include_dir! needs on fresh clones; public/.gitkeep copies it back.
    emptyOutDir: true,
  },
  test: {
    environment: 'jsdom',
    globals: true,
    include: ['src/**/*.test.js'],
    exclude: ['e2e/**', 'node_modules/**'],
  },
})
