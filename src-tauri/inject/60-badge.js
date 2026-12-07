// Mirrors the unread counter in the page title to the taskbar/dock badge.
(() => {
  "use strict";
  const bridge = window.__MESSENGER_DESKTOP__;
  if (!bridge) return;

  let lastSent = -1;

  function unreadCount() {
    const match = /^\((\d+)\)/.exec(document.title || "");
    if (!match) return 0;
    const value = Number.parseInt(match[1], 10);
    return Number.isFinite(value) && value > 0 ? value : 0;
  }

  function update() {
    if (!bridge.settings.badgeEnabled) {
      if (lastSent !== 0) {
        lastSent = 0;
        bridge.invoke("clear_app_badge").catch(() => {});
      }
      return;
    }

    const count = unreadCount();
    if (count === lastSent) return;
    lastSent = count;

    if (count > 0) {
      bridge.invoke("set_app_badge", { count }).catch(() => {});
    } else {
      bridge.invoke("clear_app_badge").catch(() => {});
    }
  }

  function watchTitle() {
    const target = document.querySelector("title") || document.head;
    if (!target) return;
    new MutationObserver(update).observe(target, {
      childList: true,
      subtree: true,
      characterData: true,
    });
  }

  if (document.head) watchTitle();
  else document.addEventListener("DOMContentLoaded", watchTitle, { once: true });

  setInterval(update, 5000);
  window.addEventListener("focus", update);
  bridge.on("preferences-changed", update);
  bridge.ready.then(() => setTimeout(update, 1000));
})();
