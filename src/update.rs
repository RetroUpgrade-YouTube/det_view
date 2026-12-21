//! Update check against the project's GitHub releases, using the Windows HTTP
//! stack (WinHTTP) so no TLS crate or runtime has to be bundled.

pub struct Latest {
    pub tag: String,
    pub url: String,
}

#[cfg(windows)]
pub fn latest() -> Result<Latest, String> {
    use windows_sys::Win32::Networking::WinHttp::*;

    const HOST: &str = "api.github.com";
    const PATH: &str = "/repos/RetroUpgrade-YouTube/det_view/releases/latest";

    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let agent = wide("DET_VIEW-updater");

    unsafe {
        // 0 = WINHTTP_ACCESS_TYPE_DEFAULT_PROXY; WinHTTP picks up the system proxy
        let session = WinHttpOpen(agent.as_ptr(), 0, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() { return Err("cannot open WinHTTP".into()); }
        let host_w = wide(HOST);
        let connect = WinHttpConnect(session, host_w.as_ptr(), 443, 0);
        if connect.is_null() { WinHttpCloseHandle(session); return Err("cannot reach api.github.com".into()); }
        let path_w = wide(PATH);
        let verb = wide("GET");
        let req = WinHttpOpenRequest(connect, verb.as_ptr(), path_w.as_ptr(), std::ptr::null(),
            std::ptr::null(), std::ptr::null(), WINHTTP_FLAG_SECURE);
        if req.is_null() {
            WinHttpCloseHandle(connect); WinHttpCloseHandle(session);
            return Err("cannot build the request".into());
        }
        let headers = wide("User-Agent: DET_VIEW\r\nAccept: application/vnd.github+json\r\n");
        let sent = WinHttpSendRequest(req, headers.as_ptr(), u32::MAX,
            std::ptr::null_mut(), 0, 0, 0);
        let body = if sent != 0 && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0 {
            let mut out: Vec<u8> = Vec::new();
            loop {
                let mut buf = [0u8; 4096];
                let mut read: u32 = 0;
                if WinHttpReadData(req, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut read) == 0 { break; }
                if read == 0 { break; }
                out.extend_from_slice(&buf[..read as usize]);
                if out.len() > 1 << 20 { break; }
            }
            Some(String::from_utf8_lossy(&out).to_string())
        } else { None };

        WinHttpCloseHandle(req);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);

        let body = body.ok_or_else(|| "GitHub did not answer".to_string())?;
        let tag = json_field(&body, "tag_name").ok_or_else(|| "no release found".to_string())?;
        let url = json_field(&body, "html_url").unwrap_or_else(|| "https://github.com/RetroUpgrade-YouTube/det_view/releases".into());
        Ok(Latest { tag, url })
    }
}

#[cfg(not(windows))]
pub fn latest() -> Result<Latest, String> {
    Err("update check is Windows only".to_string())
}

/// The JSON here is a flat object; a full parser would be overkill.
fn json_field(body: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\":\"", key);
    let start = body.find(&needle)? + needle.len();
    let rest = &body[start..];
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

/// Compare "1.0.25" with "v1.0.26" the way a human expects.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let nums = |s: &str| -> Vec<u32> {
        s.trim_start_matches('v')
            .split(['.', '-', '+'])
            .take(3)
            .map(|p| p.parse::<u32>().unwrap_or(0))
            .collect()
    };
    let (a, b) = (nums(latest), nums(current));
    for i in 0..3 {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y { return x > y; }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison() {
        assert!(is_newer("v1.0.26", "1.0.25"));
        assert!(is_newer("1.1.0", "1.0.99"));
        assert!(!is_newer("1.0.25", "1.0.25"));
        assert!(!is_newer("v1.0.24", "1.0.25"));
    }

    /// Network test: run with cargo test -- --ignored to prove WinHTTP works here.
    #[test]
    #[ignore]
    fn live_check_against_github() {
        match super::latest() {
            Ok(l) => {
                eprintln!("latest tag: {} url: {}", l.tag, l.url);
                assert!(!l.tag.is_empty());
            }
            Err(e) => panic!("update check failed: {e}"),
        }
    }

    #[test]
    fn reads_tag_from_api_body() {
        let body = r#"{"url":"x","tag_name":"v1.0.30","html_url":"https://example/rel"}"#;
        assert_eq!(json_field(body, "tag_name").unwrap(), "v1.0.30");
        assert_eq!(json_field(body, "html_url").unwrap(), "https://example/rel");
    }
}


#[cfg(windows)]
fn get(url_host: &str, path: &str) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    unsafe {
        let agent = wide("DET_VIEW-updater");
        let session = WinHttpOpen(agent.as_ptr(), 0, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() { return Err("cannot open WinHTTP".into()); }
        let host_w = wide(url_host);
        let connect = WinHttpConnect(session, host_w.as_ptr(), 443, 0);
        if connect.is_null() { WinHttpCloseHandle(session); return Err("cannot connect".into()); }
        let path_w = wide(path);
        let verb = wide("GET");
        let req = WinHttpOpenRequest(connect, verb.as_ptr(), path_w.as_ptr(), std::ptr::null(),
            std::ptr::null(), std::ptr::null(), WINHTTP_FLAG_SECURE);
        if req.is_null() { WinHttpCloseHandle(connect); WinHttpCloseHandle(session); return Err("request failed".into()); }
        let headers = wide("User-Agent: DET_VIEW-updater\r\n");
        // GitHub redirects release assets to a CDN; follow them
        let mut opts: u32 = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        WinHttpSetOption(req, WINHTTP_OPTION_REDIRECT_POLICY, &mut opts as *mut _ as *mut _, 4);
        let mut out: Vec<u8> = Vec::new();
        let ok = WinHttpSendRequest(req, headers.as_ptr(), u32::MAX, std::ptr::null_mut(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0;
        if ok {
            loop {
                let mut buf = [0u8; 16384];
                let mut read: u32 = 0;
                if WinHttpReadData(req, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut read) == 0 { break; }
                if read == 0 { break; }
                out.extend_from_slice(&buf[..read as usize]);
                if out.len() > 400 * 1024 * 1024 { return Err("download too large".into()); }
            }
        }
        WinHttpCloseHandle(req);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        if !ok { return Err("download failed".into()); }
        if out.is_empty() { return Err("the download was empty".into()); }
        Ok(out)
    }
}

/// Download the release zip, unpack it, and return the path of a helper script
/// that swaps the files once this process has exited.
#[cfg(windows)]
pub fn stage_update(tag: &str) -> Result<std::path::PathBuf, String> {
    let version = tag.trim_start_matches('v');
    let asset = format!("det_view-{}-win64.zip", version);
    let path = format!("/RetroUpgrade-YouTube/det_view/releases/download/{}/{}", tag, asset);

    let tmp = std::env::temp_dir().join("det_view_update");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let zip = tmp.join(&asset);
    let bytes = get("github.com", &path)?;
    std::fs::write(&zip, &bytes).map_err(|e| format!("cannot save the download: {e}"))?;

    // Expand-Archive keeps us out of zip parsing; it ships with Windows.
    // CREATE_NO_WINDOW: the window is a GUI program, so powershell would otherwise open a
    // console of its own and flash it in front of the viewer.
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command",
               &format!("Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                        zip.display(), tmp.join("new").display())])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("cannot unpack: {e}"))?;
    if !out.status.success() {
        return Err(format!("cannot unpack: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }

    // the zip contains one folder; find the exe inside it
    let inner = std::fs::read_dir(tmp.join("new"))
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.join("det_view-gui.exe").exists())
        .unwrap_or_else(|| tmp.join("new"));

    let dest = std::env::current_exe().map_err(|e| e.to_string())?
        .parent().map(|p| p.to_path_buf()).ok_or("no program folder")?;

    // outside tmp: the script deletes tmp, and a batch file cannot delete itself
    let bat = std::env::temp_dir().join("det_view_apply_update.cmd");
    let script = format!(
        "@echo off\r\n\
         timeout /t 3 /nobreak >nul\r\n\
         xcopy \"{}\\*\" \"{}\\*\" /E /Y /I >nul\r\n\
         rd /s /q \"{}\" >nul 2>&1\r\n\
         start \"\" \"{}\\det_view-gui.exe\"\r\n",
        inner.display(), dest.display(), tmp.display(), dest.display());
    std::fs::write(&bat, script).map_err(|e| e.to_string())?;
    Ok(bat)
}

#[cfg(not(windows))]
pub fn stage_update(_tag: &str) -> Result<std::path::PathBuf, String> {
    Err("updates are Windows only".to_string())
}
