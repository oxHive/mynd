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
      // The demo at /demo/ and the landing page's embed at /demo/embed/ are the same page (src/main.js).
      generateBundle: {
        order: 'post',
        handler(_options, bundle) {
          for (const fileName of ['demo/index.html', 'demo/embed/index.html']) {
            this.emitFile({ type: 'asset', fileName, source: bundle['index.html'].source })
          }
        },
      },
    },
  ],
  server: {
    port: 5173,
    proxy: { '/api': `http://localhost:${process.env.MYND_E2E_PORT || 3456}` },
  },
  // public-hosted/_headers holds the hosted site's security headers, read by Cloudflare.
  publicDir: hosted ? 'public-hosted' : 'public',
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
