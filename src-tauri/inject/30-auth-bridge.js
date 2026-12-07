// Keeps Facebook authentication and 2FA popups inside the managed window and
// sends every other navigation to the user's real browser.
(() => {
  "use strict";
  const bridge = window.__MESSENGER_DESKTOP__;
  if (!bridge) return;

  function isMetaHost(hostname) {
    return [
      "facebook.com",
      "messenger.com",
      "fbsbx.com",
      "fb.me",
      "m.me",
    ].some(
      (domain) => hostname === domain || hostname.endsWith(`.${domain}`),
    );
  }

  function isAppLinkProxy(url) {
    return (
      (url.hostname === "fbsbx.com" || url.hostname.endsWith(".fbsbx.com")) &&
      url.pathname.includes("maw_proxy_page")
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

    // Messenger's "open in app" redirector: ignore it instead of navigating or
    // launching a browser tab.
    if (isAppLinkProxy(parsed)) {
      return null;
    }

    if (isMetaHost(parsed.hostname)) {
      if (target && target !== "_self") {
        // A separate native window would not have the guard or the bridge.
        location.assign(parsed.href);
        return window;
      }
      return nativeOpen(parsed.href, target, features);
    }

    bridge.openExternal(parsed.href);
    return null;
  };
})();
