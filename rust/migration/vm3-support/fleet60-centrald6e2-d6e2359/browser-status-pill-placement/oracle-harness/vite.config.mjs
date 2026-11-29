import { defineConfig } from '/Users/devin/repos/deepseek-harness/apps/web/node_modules/vite/dist/node/index.js'

export default defineConfig({
  plugins: [],
  esbuild: { jsx: 'automatic' },
  optimizeDeps: { include: ['react', 'react-dom', 'react-dom/client', 'react/jsx-dev-runtime', 'react/jsx-runtime'], force: true },
  resolve: {
    alias: {
      react: '/Users/devin/repos/deepseek-harness/packages/client/ui-directory-picker-browse/node_modules/react',
      'react-dom': '/Users/devin/repos/deepseek-harness/packages/client/ui-directory-picker-browse/node_modules/react-dom',
      '@deepseek-ai/dsh-client-ui-primitives': '/Users/devin/repos/deepseek-harness/packages/client/ui-primitives/src/index.ts',
      '@deepseek-ai/dsh-client-store': '/Users/devin/repos/deepseek-harness/packages/client/store/src/index.ts',
      '@deepseek-ai/dsh-util-code-language': '/Users/devin/repos/deepseek-harness/packages/util/code-language/src/index.ts',
      '@deepseek-ai/dsh-util-file-drag': '/Users/devin/repos/deepseek-harness/packages/util/file-drag/src/index.ts',
      '@deepseek-ai/dsh-util-workspace-path': '/Users/devin/repos/deepseek-harness/packages/util/workspace-path/src/index.ts',
      '@deepseek-ai/dsh-brand': '/Users/devin/repos/deepseek-harness/packages/util/brand/src/index.ts',
      oracle: '/Users/devin/repos/deepseek-harness/packages/client',
      db: '/Users/devin/repos/deepseek-harness/packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx',
    },
    dedupe: ['react', 'react-dom'],
  },
  server: { host: '127.0.0.1', strictPort: true },
})
