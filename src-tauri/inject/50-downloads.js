// Detects file downloads (links, blob:/data: URLs and image context menus) and
// hands them to the native downloader, which validates hosts, sanitizes names
// and writes only inside the Downloads directory.
(() => {
  "use strict";
  const bridge = window.__MESSENGER_DESKTOP__;
  if (!bridge) return;

  const debug = (message) => {
    bridge.invoke("client_log", { message: `downloads: ${message}` }).catch(() => {});
  };
  debug("module loaded");

  const DOWNLOAD_EXTENSIONS = new Set([
    "pdf", "zip", "7z", "rar", "tar", "gz", "bz2", "xz", "zst",
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "csv", "rtf",
    "odt", "ods", "odp", "epub", "apk",
  ]);

  const MIME_EXTENSIONS = {
    "image/png": "png",
    "image/jpeg": "jpg",
    "image/gif": "gif",
    "image/webp": "webp",
    "image/avif": "avif",
    "video/mp4": "mp4",
    "video/webm": "webm",
    "application/pdf": "pdf",
  };

  function fileNameFromUrl(url) {
    const last = url.pathname.split("/").filter(Boolean).pop() || "";
    try {
      return decodeURIComponent(last);
    } catch {
      return last;
    }
  }

  function isSpecialUrl(value) {
    return typeof value === "string" && (value.startsWith("blob:") || value.startsWith("data:"));
  }

  function isDownload(anchor, url) {
    if (anchor.hasAttribute("download")) return true;
    if (url.searchParams && url.searchParams.has("download")) return true;
    const name = fileNameFromUrl(url);
    const dot = name.lastIndexOf(".");
    if (dot < 0 || dot === name.length - 1) return false;
    return DOWNLOAD_EXTENSIONS.has(name.slice(dot + 1).toLowerCase());
  }

  function timestampName() {
    const now = new Date();
    const pad = (value) => String(value).padStart(2, "0");
    return [
      "messenger-",
      now.getFullYear(),
      pad(now.getMonth() + 1),
      pad(now.getDate()),
      "-",
      pad(now.getHours()),
      pad(now.getMinutes()),
      pad(now.getSeconds()),
    ].join("");
  }

  const GENERIC_ALT = /^(open photo|open image|photo|image|picture|profile picture|cover photo|attachment|video|gif|sticker|emoji)$/i;

  function imageName(image, url) {
    const alt = (image.alt || "").trim();
    if (alt && alt.length <= 80 && !GENERIC_ALT.test(alt)) {
      return alt;
    }
    try {
      const path = new URL(url).pathname.split("/").filter(Boolean).pop() || "";
      const name = decodeURIComponent(path);
      if (/\.[a-z0-9]{1,10}$/i.test(name)) {
        return name;
      }
    } catch {
      // Fall through to the timestamp name.
    }
    return timestampName();
  }

  function withExtension(name, mimeType) {
    if (/\.[a-z0-9]{1,10}$/i.test(name)) return name;
    const extension = MIME_EXTENSIONS[String(mimeType).toLowerCase()] || "bin";
    return `${name}.${extension}`;
  }

  function readAsDataUrl(blob) {
    return new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(String(reader.result));
      reader.onerror = () => reject(reader.error || new Error("Could not read blob"));
      reader.readAsDataURL(blob);
    });
  }

  async function binaryPayload(url) {
    if (url.startsWith("data:")) {
      const comma = url.indexOf(",");
      if (comma < 0) throw new Error("Malformed data URL");
      const meta = url.slice(5, comma);
      const body = url.slice(comma + 1);
      const mimeType = meta.split(";")[0];
      if (/;base64/i.test(meta)) {
        return { binary: body, mimeType };
      }
      // Rare non-base64 data URL; encode its UTF-8 text as base64.
      const text = decodeURIComponent(body);
      return {
        binary: btoa(unescape(encodeURIComponent(text))),
        mimeType,
      };
    }

    const response = await fetch(url);
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const blob = await response.blob();
    const dataUrl = await readAsDataUrl(blob);
    return {
      binary: dataUrl.slice(dataUrl.indexOf(",") + 1),
      mimeType: blob.type,
    };
  }

  function completed(record) {
    bridge.emit("download-complete", record);
    bridge.notify(
      "Download complete",
      (record && record.filename) || "download",
    );
  }

  function failed(error) {
    bridge.emit("download-error", { message: String(error) });
    bridge.notify("Download failed", String(error));
  }

  async function saveSpecial(url, name) {
    const { binary, mimeType } = await binaryPayload(url);
    const record = await bridge.invoke("download_file_by_binary", {
      params: {
        binary,
        filename: withExtension(name || "image", mimeType),
        language: navigator.language,
      },
    });
    completed(record);
  }

  async function saveRemote(url, name) {
    const record = await bridge.invoke("download_file", {
      params: { url, filename: name, language: navigator.language },
    });
    completed(record);
  }

  async function save(url, name) {
    try {
      debug(`save url=${url.slice(0, 80)} name=${name}`);
      console.info("[messenger-desktop] saving", url.startsWith("data:") ? "data:" : url, name);
      if (isSpecialUrl(url)) await saveSpecial(url, name);
      else await saveRemote(url, name);
    } catch (error) {
      console.error("[messenger-desktop] save failed", error);
      failed(error);
    }
  }

  function handleClick(event) {
    if (!(event.target instanceof Element)) return;
    const anchor = event.target.closest("a[href]");
    if (!anchor) return;

    let url;
    try {
      url = new URL(anchor.href, location.href);
    } catch {
      return;
    }

    if (isSpecialUrl(url.href)) {
      if (!anchor.hasAttribute("download") && !isDownload(anchor, url)) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      save(anchor.href, anchor.getAttribute("download") || "download");
      return;
    }

    if (url.protocol !== "https:") return;
    if (!isDownload(anchor, url)) return;

    event.preventDefault();
    event.stopImmediatePropagation();
    save(url.href, anchor.getAttribute("download") || fileNameFromUrl(url) || "download");
  }

  // A small image context menu, equivalent to the original app's "Save image".
  const MENU_ID = "messenger-desktop-image-menu";

  function closeMenu() {
    const existing = document.getElementById(MENU_ID);
    if (existing) existing.remove();
  }

  function showImageMenu(x, y, image) {
    closeMenu();
    const host = document.createElement("div");
    host.id = MENU_ID;
    host.style.cssText = `position:fixed;left:${x}px;top:${y}px;z-index:2147483647;`;

    const root = host.attachShadow({ mode: "closed" });
    const style = document.createElement("style");
    const dark = window.matchMedia("(prefers-color-scheme: dark)").matches;
    style.textContent = `
      button {
        all: unset;
        display: block;
        padding: 8px 14px;
        font: 13px/1.4 system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
        border-radius: 8px;
        cursor: pointer;
        white-space: nowrap;
        background: ${dark ? "#242526" : "#ffffff"};
        color: ${dark ? "#e4e6eb" : "#1c1e21"};
        box-shadow: 0 4px 18px rgba(0, 0, 0, 0.3);
      }
      button:hover { background: ${dark ? "#3a3b3c" : "#f0f2f5"}; }
    `;

    const button = document.createElement("button");
    button.type = "button";
    button.textContent = "Save image";
    button.addEventListener("click", (event) => {
      event.preventDefault();
      event.stopPropagation();
      debug("menu button clicked");
      closeMenu();
      const url = image.currentSrc || image.src;
      const name = imageName(image, url);
      save(url, name);
    });

    root.append(style, button);
    document.documentElement.appendChild(host);

    const rect = host.getBoundingClientRect();
    const margin = 8;
    if (x + rect.width > window.innerWidth - margin) {
      host.style.left = `${Math.max(margin, window.innerWidth - rect.width - margin)}px`;
    }
    if (y + rect.height > window.innerHeight - margin) {
      host.style.top = `${Math.max(margin, window.innerHeight - rect.height - margin)}px`;
    }

    setTimeout(() => {
      const dismiss = (event) => {
        if (event.type === "keydown" && event.key !== "Escape") return;
        // The dismiss listener runs in the capture phase. Without this guard a
        // click on the menu button closes the menu before the button handler
        // runs, which made "Save image" appear to do nothing.
        if (event.type !== "keydown") {
          const path = typeof event.composedPath === "function" ? event.composedPath() : [];
          if (path.includes(host) || event.target === host) return;
        }
        closeMenu();
        document.removeEventListener("click", dismiss, true);
        document.removeEventListener("contextmenu", dismiss, true);
        document.removeEventListener("keydown", dismiss, true);
      };
      document.addEventListener("click", dismiss, true);
      document.addEventListener("contextmenu", dismiss, true);
      document.addEventListener("keydown", dismiss, true);
    }, 0);
  }

  function handleContextMenu(event) {
    if (!(event.target instanceof Element)) return;
    const image = event.target.closest("img");
    debug(
      `contextmenu target=${event.target.tagName} img=${Boolean(image)}`,
    );
    if (!image) return;
    const url = image.currentSrc || image.src;
    if (!url) return;
    if (!isSpecialUrl(url) && !url.startsWith("https:")) return;
    event.preventDefault();
    // Our menu is the only image menu; stop Facebook's handler from stacking
    // its own menu on top of ours.
    event.stopImmediatePropagation();
    showImageMenu(event.clientX, event.clientY, image);
  }

  document.addEventListener("click", handleClick, true);
  document.addEventListener("contextmenu", handleContextMenu, true);
})();
