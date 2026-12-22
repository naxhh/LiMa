import { browser } from 'wxt/browser';

export default defineBackground(() => {
  // First install: send the user to the options page to enter their Lima address.
  browser.runtime.onInstalled.addListener(({ reason }) => {
    if (reason === 'install') void browser.runtime.openOptionsPage();
  });
});
