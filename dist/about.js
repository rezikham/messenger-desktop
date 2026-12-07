const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);
const status = document.getElementById("status");

function setStatus(text, isError = false) {
  status.textContent = text;
  status.classList.toggle("error", isError);
}

(async () => {
  try {
    const info = await invoke("get_project_info");
    document.getElementById("version").textContent = info.version;
    document.getElementById("repo").textContent = info.repo;
  } catch (error) {
    setStatus(String(error), true);
  }
})();

document.getElementById("source").addEventListener("click", async () => {
  try {
    const info = await invoke("get_project_info");
    await invoke("open_external", { url: info.repoUrl });
  } catch (error) {
    setStatus(String(error), true);
  }
});

document.getElementById("preferences").addEventListener("click", () => {
  invoke("open_preferences_window").catch((error) => setStatus(String(error), true));
});

document.getElementById("updates").addEventListener("click", () => {
  invoke("open_updates_window").catch((error) => setStatus(String(error), true));
});
