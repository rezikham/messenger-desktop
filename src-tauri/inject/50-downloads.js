// Detects real file downloads and hands them to the native downloader, which
// re-validates the host before writing anything to disk.
(() => {
  "use strict";
  const bridge = window.__MESSENGER_DESKTOP__;
  if (!bridge) return;

  const DOWNLOAD_EXTENSIONS = new Set([
    "pdf", "zip", "7z", "rar", "tar", "gz", "bz2", "xz", "zst",
    "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "csv", "rtf",
    "odt", "ods", "odp", "epub", "apk",
  ]);

  function fileNameFromUrl(url) {
    const last = url.pathname.split("/").filter(Boolean).pop() || "";
    try {
      return decodeURIComponent(last);
    } catch {
      return last;
    }
  }

  function isDownload(anchor, url) {
    if (anchor.hasAttribute("download")) return true;
    if (url.searchParams.has("download")) return true;
    const name = fileNameFromUrl(url);
    const dot = name.lastIndexOf(".");
    if (dot < 0 || dot === name.length - 1) return false;
    return DOWNLOAD_EXTENSIONS.has(name.slice(dot + 1).toLowerCase());
  }

  function handle(event) {
    if (!(event.target instanceof Element)) return;
    const anchor = event.target.closest("a[href]");
    if (!anchor) return;

    let url;
    try {
      url = new URL(anchor.href, location.href);
    } catch {
      return;
    }
    if (url.protocol !== "https:") return;
    if (!isDownload(anchor, url)) return;

    event.preventDefault();
    event.stopImmediatePropagation();

    const requested =
      anchor.getAttribute("download") || fileNameFromUrl(url) || "download";

    bridge
      .invoke("download_file", {
        params: {
          url: url.href,
          filename: requested,
          language: navigator.language,
        },
      })
      .then((record) => {
        bridge.emit("download-complete", record);
        bridge.notify(
          "Download complete",
          record && record.filename ? record.filename : requested,
        );
      })
      .catch((error) => {
        bridge.emit("download-error", { message: String(error) });
        bridge.notify("Download failed", String(error));
      });
  }

  document.addEventListener("click", handle, true);
})();
