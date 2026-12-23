/**
 * Build of the plugin client runtime page the GPUI web client frames beside its
 * canvas (`plugin-runtime.html`, entry `src/gpui-bridge.ts`). The output is the
 * page plus its scripts and styles under `plugin-runtime/`; the GPUI build copies
 * the directory into its distribution.
 */
import { fileURLToPath } from 'node:url'
import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import { clientBuildEnvironmentDefines } from '../../scripts/client-build-environment.ts'

const src = (rel: string): string => fileURLToPath(new URL(rel, import.meta.url))

export default defineConfig({
  // The page resolves Host routes (`api/…`, `plugins/…`) against the site root
  // through its `<base href="/">`, so its own assets carry their absolute path.
  base: '/gpui/',
  plugins: [react()],
  // Same Node probes as the Web client build (`vite.config.ts`) for the vendored loader.
  define: {
    ...clientBuildEnvironmentDefines(process.env),
    'process.versions.node': '"0.0.0"',
    'process.execArgv': '[]',
    'process.platform': '"browser"',
    'process.env.CORDIS_SHARED': 'undefined',
  },
  publicDir: false,
  resolve: {
    // The package's built `./client` is a Loader registration bundle, not ESM; this
    // runtime links the module system statically from source.
    dedupe: ['react', 'react-dom'],
    alias: [
      { find: /^node:module$/, replacement: src('./src/node-module-stub.ts') },
      { find: '@deepseek-ai/dsh-client-modules/client', replacement: src('../../packages/client/modules/src/client/index.ts') },
    ],
  },
  build: {
    target: 'es2022',
    outDir: 'dist-gpui-bridge',
    emptyOutDir: true,
    sourcemap: true,
    rollupOptions: {
      input: { 'plugin-runtime': src('./plugin-runtime.html'), 'plugin-surface': src('./plugin-surface.html') },
      output: {
        entryFileNames: 'plugin-runtime/[name]-[hash].js',
        chunkFileNames: 'plugin-runtime/[name]-[hash].js',
        assetFileNames: 'plugin-runtime/[name]-[hash][extname]',
      },
    },
  },
})
