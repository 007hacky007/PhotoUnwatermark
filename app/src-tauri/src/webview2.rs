//! Tells the user when the Microsoft Edge WebView2 Runtime is missing, which would otherwise
//! leave the portable exe failing without a word.

/// Where the Evergreen runtime is downloaded.
#[cfg(windows)]
const DOWNLOAD_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

/// Title of the message box.
#[cfg(windows)]
const TITLE: &str = "PhotoUnwatermark";

/// What the message box says.
#[cfg_attr(not(windows), allow(dead_code))]
pub const MISSING_TEXT: &str = "PhotoUnwatermark needs the Microsoft Edge WebView2 Runtime, which is not installed on this PC.\n\nClick OK to open the download page. Install the Evergreen runtime, then start PhotoUnwatermark again.";

/// Whether the runtime is missing, given the answer of the version query: it is when the
/// query fails or reports an empty version.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn webview2_missing(version: Result<String, ()>) -> bool {
    !version.is_ok_and(|v| !v.is_empty())
}

/// Checks for the runtime. When it is missing, explains so in a message box, opens the
/// download page on OK and returns false.
#[cfg(windows)]
pub fn check_or_explain() -> bool {
    use webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString;
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        IDOK, MB_ICONWARNING, MB_OKCANCEL, MessageBoxW, SW_SHOWNORMAL,
    };
    use windows::core::{HSTRING, PCWSTR, PWSTR, w};

    let mut raw = PWSTR::null();
    // SAFETY: a null folder asks for the installed runtime; `raw` is a valid out pointer.
    let queried = unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut raw) };
    let version = queried
        .map(|()| webview2_com::take_pwstr(raw))
        .map_err(|_| ());
    if !webview2_missing(version) {
        return true;
    }
    let text = HSTRING::from(MISSING_TEXT);
    let title = HSTRING::from(TITLE);
    let url = HSTRING::from(DOWNLOAD_URL);
    // SAFETY: the strings outlive the calls.
    unsafe {
        if MessageBoxW(None, &text, &title, MB_OKCANCEL | MB_ICONWARNING) == IDOK {
            ShellExecuteW(
                None,
                w!("open"),
                &url,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_webview2_is_detected() {
        assert!(webview2_missing(Err(())));
        assert!(webview2_missing(Ok(String::new())));
        assert!(!webview2_missing(Ok("131.0.2903.70".to_string())));
    }

    #[test]
    fn text_is_plain() {
        assert!(MISSING_TEXT.is_ascii());
        assert!(MISSING_TEXT.contains("WebView2"));
        assert!(MISSING_TEXT.contains("start PhotoUnwatermark again"));
    }
}
