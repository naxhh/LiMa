import { defineConfig } from 'wxt';

// One MV3 codebase for Chrome and Firefox. The Lima server is wherever the user runs it, so its
// address is an optional host permission requested at setup, never a blanket grant.
export default defineConfig({
  srcDir: 'src',
  modules: ['@wxt-dev/module-react'],
  manifest: {
    name: 'Lima Importer',
    description: 'Send Printables, MakerWorld and Thingiverse models to your Lima library.',
    permissions: ['storage', 'cookies', 'activeTab', 'contextMenus', 'notifications', 'alarms'],
    // The sites the in-page button runs on. MakerWorld's cookie also carries the Bambu login
    // token that its downloads need.
    host_permissions: [
      '*://makerworld.com/*',
      '*://*.makerworld.com/*',
      '*://*.printables.com/*',
      '*://*.thingiverse.com/*',
    ],
    optional_host_permissions: ['http://*/*', 'https://*/*'],
    browser_specific_settings: {
      gecko: {
        id: 'lima-importer@lima.local',
        // Firefox asks every new extension to declare data collection. Nothing leaves the
        // user's own Lima server.
        data_collection_permissions: { required: ['none'] },
      },
    } as never,
  },
});
