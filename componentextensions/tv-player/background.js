import { handleTV } from './backgrounds/tv.js';

chrome.runtime.onMessage.addListener((message) => {
  if (message?.action === 'openFullscreen' && typeof message.url === 'string') {
    void handleTV(message.url);
  }
});
