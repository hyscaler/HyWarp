import { defineConfig, mergeConfig } from 'vitest/config'
import viteConfig from './vite.config.ts'

const full = { lines: 100, branches: 100, functions: 100, statements: 100 }

export default mergeConfig(
  viteConfig,
  defineConfig({
    test: {
      environment: 'jsdom',
      globals: false,
      restoreMocks: true,
      unstubGlobals: true,
      unstubEnvs: true,
      include: ['src/**/*.test.{ts,tsx}'],
      setupFiles: ['src/test/setup.ts'],
      coverage: {
        provider: 'v8',
        reporter: [
          ['text', { skipFull: false }],
          'text-summary',
          'html',
          'lcov',
        ],
        include: ['src/**/*.{ts,tsx}'],
        // Left out of coverage: shadcn/ui primitives (vendored, edited only
        // for focus, size and contrast), the generated route tree, route files, presentational
        // pages and components that only compose primitives, constants, and
        // the app entry point. Logic lives in api, lib, stores and hooks,
        // which are held to 100% below.
        exclude: [
          'src/components/ui/**',
          'src/routeTree.gen.ts',
          'src/routes/**',
          'src/features/**',
          'src/components/**',
          'src/context/**',
          'src/assets/**',
          'src/config/**',
          'src/main.tsx',
          'src/vite-env.d.ts',
          'src/**/*.test.{ts,tsx}',
          'src/test/**',
        ],
        thresholds: {
          'src/api/**': full,
          'src/lib/**': full,
          'src/stores/**': full,
          'src/hooks/**': full,
        },
      },
    },
  })
)
