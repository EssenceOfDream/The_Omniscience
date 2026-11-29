use super::is_supported_popup_url;

#[test]
fn popup_url_support_is_limited_to_web_pages_and_blank_documents() {
    for url in [
        "https://example.com/login",
        "http://example.com/login",
        "about:blank",
        "about:blank#dialog",
    ] {
        assert!(is_supported_popup_url(&url.parse().unwrap()), "{url}");
    }

    for url in [
        "file:///C:/private.txt",
        "javascript:alert(1)",
        "tauri://localhost/index.html",
    ] {
        assert!(!is_supported_popup_url(&url.parse().unwrap()), "{url}");
    }
}
