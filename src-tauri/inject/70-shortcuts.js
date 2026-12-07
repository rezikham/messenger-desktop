// Keyboard access to the transparent parts of the app.
(() => {
  "use strict";
  const bridge = window.__MESSENGER_DESKTOP__;
  if (!bridge) return;

  document.addEventListener(
    "keydown",
    (event) => {
      const modifier = event.ctrlKey || event.metaKey;
      if (!modifier) return;

      if (event.key === "," && !event.shiftKey && !event.altKey) {
        event.preventDefault();
        bridge.invoke("open_preferences_window").catch(() => {});
        return;
      }

      if (event.shiftKey && (event.key === "U" || event.key === "u")) {
        event.preventDefault();
        bridge.invoke("open_updates_window").catch(() => {});
        return;
      }

      if (event.shiftKey && (event.key === "M" || event.key === "m")) {
        event.preventDefault();
        bridge.focusComposer();
      }
    },
    true,
  );
})();
