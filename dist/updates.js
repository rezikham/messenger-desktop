const invoke = (command, args) => window.__TAURI__.core.invoke(command, args);
const status = document.getElementById("status");
const container = document.getElementById("releases");

function setStatus(text, isError = false) {
  status.textContent = text;
  status.classList.toggle("error", isError);
}

async function load() {
  container.innerHTML = '<p class="hint">Loading releases…</p>';
  try {
    const releases = await invoke("fetch_releases", {});
    if (!releases.length) {
      container.innerHTML =
        '<p class="hint">No published releases were found. This is expected for a fresh fork.</p>';
      return;
    }
    container.replaceChildren();
    for (const release of releases) {
      const row = document.createElement("div");
      row.className = "release";

      const title = document.createElement("h3");
      title.textContent = release.name || release.tagName;

      const tag = document.createElement("div");
      tag.className = "tag";
      const date = release.publishedAt
        ? new Date(release.publishedAt).toLocaleDateString()
        : "";
      tag.textContent = `${release.tagName}${release.prerelease ? " · pre-release" : ""}${date ? ` · ${date}` : ""}`;

      const notes = document.createElement("div");
      notes.className = "notes";
      notes.textContent = (release.body || "").slice(0, 1200);

      const open = document.createElement("button");
      open.type = "button";
      open.textContent = "Open release page";
      open.addEventListener("click", () =>
        invoke("open_release_page", { url: release.htmlUrl }).catch((error) =>
          setStatus(String(error), true),
        ),
      );

      row.append(title, tag, notes, open);
      container.append(row);
    }
  } catch (error) {
    container.innerHTML = "";
    setStatus(String(error), true);
  }
}

document.getElementById("refresh").addEventListener("click", load);
document.getElementById("preferences").addEventListener("click", () => {
  invoke("open_preferences_window").catch((error) => setStatus(String(error), true));
});

load();
