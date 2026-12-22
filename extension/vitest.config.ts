import { defineConfig } from 'vitest/config';
import { WxtVitest } from 'wxt/testing/vitest-plugin';

// `WxtVitest` swaps `wxt/browser` for an in-memory fake browser (storage, tabs, runtime...), so
// the popup and options run against the real `storage` code. Component tests opt into jsdom with
// `// @vitest-environment jsdom` at the top of the file; the rest run in node.
export default defineConfig({
  plugins: [WxtVitest()],
  test: {
    setupFiles: ['./test/setup.ts'],
    include: ['src/**/*.test.{ts,tsx}', 'test/**/*.test.{ts,tsx}'],
  },
});
