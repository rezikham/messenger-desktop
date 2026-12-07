// Messenger Desktop bootstrap. Runs at document start in the main webview.
// It exposes a tiny, auditable bridge used by the other injected modules.
(() => {
  "use strict";
  if (window.__MESSENGER_DESKTOP__) return;

  const DEFAULT_SETTINGS = Object.freeze({
    notificationsEnabled: true,
    showDetails: false,
    badgeEnabled: true,
    badgeCountEnabled: true,
    startupNotifications: false,
    mutedChatPolicy: "respect",
    theme: "system",
    zoom: 1,
  });

  let resolveReady;
  const ready = new Promise((resolve) => {
    resolveReady = resolve;
  });
  let lastExternal = { url: "", at: 0 };

  const bridge = {
    version: "0.1.0",
    ready,
    settings: { ...DEFAULT_SETTINGS },
    platform: /Mac/i.test(navigator.platform || "")
      ? "macos"
      : /Win/i.test(navigator.platform || "")
        ? "windows"
        : "linux",
    isChinese: /^zh/i.test(navigator.language || ""),

    async invoke(command, args) {
      await Promise.race([
        ready,
        new Promise((_, reject) =>
          setTimeout(() => reject(new Error("Tauri bridge timeout")), 15000),
        ),
      ]);
      const core = window.__TAURI__ && window.__TAURI__.core;
      if (!core || typeof core.invoke !== "function") {
        throw new Error("Tauri bridge is not available");
      }
      return core.invoke(command, args);
    },

    emit(name, detail) {
      window.dispatchEvent(
        new CustomEvent(`messenger-desktop:${name}`, { detail }),
      );
    },

    on(name, handler) {
      const listener = (event) => handler(event.detail);
      window.addEventListener(`messenger-desktop:${name}`, listener);
      return () =>
        window.removeEventListener(`messenger-desktop:${name}`, listener);
    },

    async getPreferences() {
      try {
        const prefs = await bridge.invoke("get_runtime_preferences");
        bridge.settings = { ...DEFAULT_SETTINGS, ...prefs };
      } catch {
        // Keep defaults when the native side is unavailable.
      }
      return bridge.settings;
    },

    async setPreferences(patch) {
      const next = { ...bridge.settings, ...patch };
      const saved = await bridge.invoke("set_runtime_preferences", {
        preferences: next,
      });
      bridge.settings = { ...DEFAULT_SETTINGS, ...saved };
      bridge.emit("preferences-changed", bridge.settings);
      return bridge.settings;
    },

    notify(title, body) {
      if (!bridge.settings.notificationsEnabled) return;
      bridge
        .invoke("send_notification", { title, body, silent: false })
        .catch(() => {});
    },

    openExternal(url) {
      // Messenger can retry the same blocked navigation several times in a
      // row. Opening one browser tab per retry is hostile, so collapse
      // identical opens inside a short window.
      const now = Date.now();
      if (url === lastExternal.url && now - lastExternal.at < 3000) {
        return Promise.resolve();
      }
      lastExternal = { url, at: now };
      return bridge.invoke("open_external", { url }).catch(() => {});
    },

    focusComposer() {
      const selectors = [
        'div[contenteditable="true"][role="textbox"]',
        'div[contenteditable="true"][aria-label]',
        '[contenteditable="true"]',
      ];
      for (const selector of selectors) {
        const element = document.querySelector(selector);
        if (element) {
          element.focus();
          element.click();
          return true;
        }
      }
      return false;
    },
  };

  function markReady() {
    if (window.__TAURI__ && window.__TAURI__.core) {
      resolveReady();
      return true;
    }
    return false;
  }

  if (!markReady()) {
    const interval = setInterval(() => {
      if (markReady()) clearInterval(interval);
    }, 50);
    setTimeout(() => clearInterval(interval), 30000);
  }

  ready
    .then(async () => {
      await bridge.getPreferences();
      bridge.emit("ready", bridge.settings);
      try {
        const eventApi = window.__TAURI__ && window.__TAURI__.event;
        if (eventApi && typeof eventApi.listen === "function") {
          await eventApi.listen("preferences-changed", (event) => {
            bridge.settings = { ...DEFAULT_SETTINGS, ...event.payload };
            bridge.emit("preferences-changed", bridge.settings);
          });
        }
      } catch {
        // Event bridge is optional; the UI still works without live updates.
      }
    })
    .catch(() => {});

  window.__MESSENGER_DESKTOP__ = bridge;
})();
