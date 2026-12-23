import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import tailwindcss from '@tailwindcss/vite'

// The hosted site (MYND-020): VITE_TARGET=hosted. Only changes what people see, never a security check.
const hosted = process.env.VITE_TARGET === 'hosted'

export default defineConfig({
  // Use __HOSTED__ directly in each file. Imported from a shared module it isn't folded in time,
  // and demo code ends up in the build embedded in the binary (scripts/check-builds.js).
  define: { __HOSTED__: JSON.stringify(hosted) },
  plugins: [
    // Stringified static markup goes in through innerHTML, where the CSP's style-src 'self' blocks its style attributes.
    vue({ template: { compilerOptions: { hoistStatic: false } } }),
    tailwindcss(),
    // Only the Rust server provides /config.js. The viewport is for the sign-in page on phones (HostedApp.vue).
    hosted && {
      name: 'hosted-html',
      transformIndexHtml: html => ({
        html: html.replace(/\s*<script src="\/config\.js"><\/script>/, ''),
        tags: [{ tag: 'meta', attrs: { name: 'viewport', content: 'width=device-width, initial-scale=1' }, injectTo: 'head' }],
      }),
    },
  ],
  server: {
    port: 5173,
    proxy: { '/api': `http://localhost:${process.env.MYND_E2E_PORT || 3456}` },
  },
  // The policy planned for the hosted site (#254): the demo can't contact anything.
  preview: hosted ? {
    headers: {
      'Content-Security-Policy': "default-src 'self'; script-src 'self'; connect-src 'none'; img-src 'self' data:; "
        + "style-src 'self'; font-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
    },
  } : {},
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
