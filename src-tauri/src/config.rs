use url::Url;

pub const MESSENGER_URL: &str = "https://www.facebook.com/messages";
pub const APP_NAME: &str = "Messenger Desktop";

/// Repository used by the "Check for updates" dialog. Override at build time:
/// `MESSENGER_DESKTOP_REPO=you/your-fork cargo build`.
pub const UPDATE_REPO: &str = match option_env!("MESSENGER_DESKTOP_REPO") {
    Some(repo) => repo,
    None => "messenger-desktop/messenger-desktop",
};

/// Messenger's "open in app" redirector. It has no useful desktop page and is
/// fired automatically during Facebook startup, so both the native guard and
/// the injected scripts swallow it instead of loading it or opening a browser.
pub fn is_app_link_proxy(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    (host == "fbsbx.com" || host.ends_with(".fbsbx.com")) && url.path().contains("maw_proxy_page")
}

pub fn is_facebook_host(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    // Meta-owned hosts that legitimately participate in Messenger web flows.
    // `fbsbx.com/maw_proxy_page` is the in-app link redirector; `fb.me` and
    // `m.me` are short links; the rest are the app origins.
    [
        "facebook.com",
        "messenger.com",
        "fbsbx.com",
        "fb.me",
        "m.me",
    ]
    .iter()
    .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

/// Navigation policy for the main webview. Everything that is not an official
/// Messenger origin is pushed to the user's normal browser instead of being
/// rendered next to the privileged IPC bridge.
pub fn is_allowed_navigation(url: &Url) -> bool {
    match url.scheme() {
        "https" => url.host_str().map(is_facebook_host).unwrap_or(false),
        "about" => url.as_str() == "about:blank",
        _ => false,
    }
}

/// Downloads are restricted to Meta-controlled content hosts. This prevents the
/// web page (or an injected third-party script) from using the native downloader
/// as a generic file-fetch primitive.
pub fn is_allowed_download(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    is_facebook_host(&host)
        || host == "fbcdn.net"
        || host.ends_with(".fbcdn.net")
        || host == "fbsbx.com"
        || host.ends_with(".fbsbx.com")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(value: &str) -> Url {
        Url::parse(value).unwrap()
    }

    #[test]
    fn navigation_allows_facebook_and_messenger() {
        assert!(is_allowed_navigation(&url(
            "https://www.facebook.com/messages"
        )));
        assert!(is_allowed_navigation(&url(
            "https://web.facebook.com/login"
        )));
        assert!(is_allowed_navigation(&url("https://www.messenger.com/")));
        assert!(is_allowed_navigation(&url(
            "https://www.fbsbx.com/maw_proxy_page/?x=1"
        )));
        assert!(is_allowed_navigation(&url("https://m.me/someone")));
        assert!(is_allowed_navigation(&url("https://fb.me/someone")));
        assert!(is_allowed_navigation(&url("about:blank")));
    }

    #[test]
    fn navigation_rejects_everything_else() {
        assert!(!is_allowed_navigation(&url(
            "https://facebook.com.evil.example/"
        )));
        assert!(!is_allowed_navigation(&url(
            "https://fbsbx.com.evil.example/"
        )));
        assert!(!is_allowed_navigation(&url("https://evil.example/")));
        assert!(!is_allowed_navigation(&url(
            "http://www.facebook.com/messages"
        )));
        assert!(!is_allowed_navigation(&url("javascript:alert(1)")));
    }

    #[test]
    fn downloads_are_limited_to_meta_hosts() {
        assert!(is_allowed_download(&url(
            "https://scontent.xx.fbcdn.net/a.pdf"
        )));
        assert!(is_allowed_download(&url("https://cdn.fbsbx.com/a.pdf")));
        assert!(is_allowed_download(&url("https://www.facebook.com/a.pdf")));
        assert!(!is_allowed_download(&url("https://evil.example/a.pdf")));
        assert!(!is_allowed_download(&url(
            "http://scontent.xx.fbcdn.net/a.pdf"
        )));
        assert!(!is_allowed_download(&url("file:///etc/passwd")));
    }

    #[test]
    fn app_link_proxy_is_recognized() {
        assert!(is_app_link_proxy(&url(
            "https://www.fbsbx.com/maw_proxy_page/?__cci=abc"
        )));
        assert!(!is_app_link_proxy(&url("https://www.fbsbx.com/other")));
        assert!(!is_app_link_proxy(&url(
            "https://fbsbx.com.evil.example/maw_proxy_page/"
        )));
    }
}
