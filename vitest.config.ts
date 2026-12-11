import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

let repositoryRoot = fileURLToPath(new URL(".", import.meta.url));

export default defineConfig({
  resolve: {
    alias: {
      "@adaptate/core/admit": `${repositoryRoot}packages/core/src/admit.ts`,
      "@adaptate/core/result": `${repositoryRoot}packages/core/src/result.ts`,
    },
  },
  test: {
    globals: true,
    environment: 'node',
    coverage: {
      reporter: ['text', 'json', 'html', 'json-summary'],
      reportsDirectory: './coverage',
      include: ['packages/**/*.ts'],
      exclude: [
        'node_modules',
        'build',
        'test',
        'packages/**/*.test.ts',
        // export only no source code
        'packages/utils/src/index.ts',
      ],
      thresholds: {
        lines: 100,
        statements: 100,
        branches: 100,
        functions: 100,
      },
    },
  },
});
