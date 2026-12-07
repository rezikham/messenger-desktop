const invoke = (command, args) => {
  const core = window.__TAURI__ && window.__TAURI__.core;
  if (!core) throw new Error("Tauri API unavailable");
  return core.invoke(command, args);
};

const ids = [
  "notificationsEnabled",
  "showDetails",
  "badgeEnabled",
  "badgeCountEnabled",
  "startupNotifications",
  "mutedChatPolicy",
  "theme",
  "zoom",
];

const status = document.getElementById("status");

function setStatus(text, isError = false) {
  status.textContent = text;
  status.classList.toggle("error", isError);
}

function applyToForm(settings) {
  document.getElementById("notificationsEnabled").checked = settings.notificationsEnabled;
  document.getElementById("showDetails").checked = settings.showDetails;
  document.getElementById("badgeEnabled").checked = settings.badgeEnabled;
  document.getElementById("badgeCountEnabled").checked = settings.badgeCountEnabled;
  document.getElementById("startupNotifications").checked = settings.startupNotifications;
  document.getElementById("mutedChatPolicy").value = settings.mutedChatPolicy;
  document.getElementById("theme").value = settings.theme;
  document.getElementById("zoom").value = String(settings.zoom);
  document.getElementById("zoomValue").textContent = `${Math.round(settings.zoom * 100)}%`;
  syncDisabledStates();
}

function readForm() {
  return {
    notificationsEnabled: document.getElementById("notificationsEnabled").checked,
    showDetails: document.getElementById("showDetails").checked,
    badgeEnabled: document.getElementById("badgeEnabled").checked,
    badgeCountEnabled: document.getElementById("badgeCountEnabled").checked,
    startupNotifications: document.getElementById("startupNotifications").checked,
    mutedChatPolicy: document.getElementById("mutedChatPolicy").value,
    theme: document.getElementById("theme").value,
    zoom: Number(document.getElementById("zoom").value),
  };
}

function syncDisabledStates() {
  const notifications = document.getElementById("notificationsEnabled").checked;
  document.getElementById("showDetailsRow").classList.toggle("is-disabled", !notifications);
  document.getElementById("showDetails").disabled = !notifications;
  const badge = document.getElementById("badgeEnabled").checked;
  document.getElementById("badgeCountRow").classList.toggle("is-disabled", !badge);
  document.getElementById("badgeCountEnabled").disabled = !badge;
}

let saveTimer = null;

async function save() {
  try {
    const settings = await invoke("set_runtime_preferences", {
      preferences: readForm(),
    });
    applyToForm(settings);
    setStatus("Saved.");
  } catch (error) {
    setStatus(String(error), true);
  }
}

function scheduleSave() {
  syncDisabledStates();
  setStatus("Saving…");
  clearTimeout(saveTimer);
  saveTimer = setTimeout(save, 250);
}

for (const id of ids) {
  const element = document.getElementById(id);
  element.addEventListener("input", () => {
    if (id === "zoom") {
      document.getElementById("zoomValue").textContent =
        `${Math.round(Number(element.value) * 100)}%`;
    }
    scheduleSave();
  });
}

function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const index = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  return `${(bytes / 1024 ** index).toFixed(index === 0 ? 0 : 1)} ${units[index]}`;
}

async function refreshDownloads() {
  const container = document.getElementById("downloads");
  try {
    const history = await invoke("get_download_history");
    if (!history.length) {
      container.innerHTML = '<p class="hint">No downloads yet.</p>';
      return;
    }
    container.replaceChildren();
    for (const record of history.slice(0, 12)) {
      const row = document.createElement("div");
      row.className = "download";

      const info = document.createElement("div");
      info.className = "info";
      const name = document.createElement("div");
      name.className = "name";
      name.textContent = record.filename;
      const meta = document.createElement("div");
      meta.className = "meta";
      const when = new Date(record.createdAt).toLocaleString();
      meta.textContent = `${formatBytes(record.bytes)} · ${when}`;
      info.append(name, meta);

      const open = document.createElement("button");
      open.type = "button";
      open.textContent = "Open";
      open.addEventListener("click", () =>
        invoke("open_download_history_item", { id: record.id }).catch((error) =>
          setStatus(String(error), true),
        ),
      );

      const reveal = document.createElement("button");
      reveal.type = "button";
      reveal.textContent = "Show";
      reveal.addEventListener("click", () =>
        invoke("reveal_download_history_item", { id: record.id }).catch((error) =>
          setStatus(String(error), true),
        ),
      );

      row.append(info, open, reveal);
      container.append(row);
    }
  } catch (error) {
    container.innerHTML = `<p class="hint">Could not read downloads: ${String(error)}</p>`;
  }
}

document.getElementById("clearDownloads").addEventListener("click", async () => {
  try {
    await invoke("clear_download_history");
    await refreshDownloads();
    setStatus("Download history cleared.");
  } catch (error) {
    setStatus(String(error), true);
  }
});

document.getElementById("openDownloadsFolder").addEventListener("click", async () => {
  try {
    const history = await invoke("get_download_history");
    if (history.length) {
      await invoke("reveal_download_history_item", { id: history[0].id });
    } else {
      setStatus("No downloads yet.", false);
    }
  } catch (error) {
    setStatus(String(error), true);
  }
});

document.getElementById("about").addEventListener("click", () => {
  invoke("open_about_window").catch((error) => setStatus(String(error), true));
});

document.getElementById("updates").addEventListener("click", () => {
  invoke("open_updates_window").catch((error) => setStatus(String(error), true));
});

(async () => {
  try {
    const settings = await invoke("get_runtime_preferences");
    applyToForm(settings);
    await refreshDownloads();
  } catch (error) {
    setStatus(String(error), true);
  }
})();
