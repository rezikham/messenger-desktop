// Keeps Facebook authentication and 2FA popups inside the managed window and
// sends every other navigation to the user's real browser.
(() => {
  "use strict";
  const bridge = window.__MESSENGER_DESKTOP__;
  if (!bridge) return;

  function isFacebookHost(hostname) {
    return (
      hostname === "facebook.com" ||
      hostname.endsWith(".facebook.com") ||
      hostname === "messenger.com" ||
      hostname.endsWith(".messenger.com")
    );
  }

  const nativeOpen = window.open.bind(window);

  window.open = function (url, target, features) {
    if (!url) return nativeOpen(url, target, features);

    let parsed;
    try {
      parsed = new URL(String(url), location.href);
    } catch {
      return null;
    }

    if (parsed.protocol !== "https:" && parsed.protocol !== "http:") {
      return null;
    }

    if (isFacebookHost(parsed.hostname)) {
      if (target && target !== "_self") {
        // A separate native window would not have the guard or the bridge.
        location.assign(parsed.href);
        return window;
      }
      return nativeOpen(parsed.href, target, features);
    }

    bridge.invoke("open_external", { url: parsed.href }).catch(() => {});
    return null;
  };
})();
