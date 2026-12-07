// Bridges the Web Notification API used by Messenger to the operating
// system's notification center. Message text never leaves the machine.
(() => {
  "use strict";
  const bridge = window.__MESSENGER_DESKTOP__;
  if (!bridge) return;

  let lastKey = "";
  let lastAt = 0;
  const loadedAt = Date.now();

  function visibleToUser() {
    return document.visibilityState === "visible" && document.hasFocus();
  }

  function push(title, options) {
    if (!bridge.settings.notificationsEnabled) return;
    // Messenger pings while the conversation is already on screen are noise.
    if (visibleToUser()) return;
    // Avoid a burst of old notifications when the page first loads.
    if (!bridge.settings.startupNotifications && Date.now() - loadedAt < 5000) {
      return;
    }
    // A silent notification is the closest signal Messenger gives us for a
    // muted conversation.
    if (bridge.settings.mutedChatPolicy === "respect" && options && options.silent) {
      return;
    }

    const safeTitle = String(title || "Messenger").slice(0, 300);
    const rawBody = options && options.body ? String(options.body) : "";
    const body = bridge.settings.showDetails
      ? rawBody.slice(0, 1000)
      : bridge.isChinese
        ? "新消息"
        : "New message";

    const key = `${safeTitle}|${body}|${options && options.tag ? options.tag : ""}`;
    const now = Date.now();
    if (key === lastKey && now - lastAt < 2500) return;
    lastKey = key;
    lastAt = now;

    bridge
      .invoke("send_notification", {
        title: safeTitle,
        body,
        silent: Boolean(options && options.silent),
      })
      .catch(() => {});
  }

  class DesktopNotification {
    constructor(title, options) {
      this.title = title;
      this.body = (options && options.body) || "";
      this.tag = (options && options.tag) || "";
      this.onclick = null;
      this.onclose = null;
      push(title, options || {});
    }
    close() {}
    addEventListener() {}
    removeEventListener() {}
    dispatchEvent() {
      return true;
    }
  }
  DesktopNotification.permission = "granted";
  DesktopNotification.maxActions = 2;
  DesktopNotification.requestPermission = (callback) => {
    if (typeof callback === "function") setTimeout(() => callback("granted"), 0);
    return Promise.resolve("granted");
  };

  try {
    Object.defineProperty(window, "Notification", {
      configurable: true,
      writable: true,
      value: DesktopNotification,
    });
  } catch {
    // Leave the native implementation alone if the property is locked.
  }

  // Service-worker notifications (Messenger uses these on the web build).
  try {
    if (window.ServiceWorkerRegistration) {
      ServiceWorkerRegistration.prototype.showNotification = function (
        title,
        options,
      ) {
        push(title, options || {});
        return Promise.resolve();
      };
    }
  } catch {
    // Ignore; the constructor override above usually covers this path.
  }
})();
