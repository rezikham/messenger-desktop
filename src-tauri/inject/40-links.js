// External links open in the system browser. Facebook's tracking redirector
// (l.facebook.com/l.php?u=...) is unwrapped first so the destination host is
// what actually gets opened.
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

  function unwrap(url) {
    if (url.hostname === "l.facebook.com" && url.pathname === "/l.php") {
      const target = url.searchParams.get("u");
      if (target) {
        try {
          return new URL(target);
        } catch {
          return null;
        }
      }
    }
    return null;
  }

  function handle(event) {
    if (!(event.target instanceof Element)) return;
    const anchor = event.target.closest("a[href]");
    if (!anchor) return;

    const href = anchor.getAttribute("href");
    if (!href || href.startsWith("#")) return;

    let url;
    try {
      url = new URL(href, location.href);
    } catch {
      return;
    }

    // Ignore Messenger's automatic "open in app" redirector.
    if (isAppLinkProxy(url)) {
      event.preventDefault();
      return;
    }

    if (url.protocol === "mailto:" || url.protocol === "tel:") {
      event.preventDefault();
      bridge.openExternal(url.href);
      return;
    }

    if (url.protocol !== "http:" && url.protocol !== "https:") return;

    const unwrapped = unwrap(url);
    if (unwrapped) {
      event.preventDefault();
      if (isAppLinkProxy(unwrapped)) return;
      if (
        unwrapped.protocol === "https:" ||
        unwrapped.protocol === "http:"
      ) {
        bridge.openExternal(unwrapped.href);
      }
      return;
    }

    if (!isMetaHost(url.hostname)) {
      event.preventDefault();
      bridge.openExternal(url.href);
      return;
    }

    if (anchor.target && anchor.target !== "_self") {
      anchor.target = "_self";
    }
  }

  document.addEventListener("click", handle, true);
  document.addEventListener("auxclick", (event) => {
    if (event.button === 1) handle(event);
  }, true);
})();
