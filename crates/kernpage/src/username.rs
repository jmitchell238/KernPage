//! The user's name (File > Options > Personalize): the author of every new publication.
//! Saved as `username.txt` next to the other settings; until the user sets one it is the Windows
//! account's display name, else the `USERNAME` environment variable.

use std::path::{Path, PathBuf};

/// Where the name is saved.
pub fn settings_file() -> PathBuf {
    crate::autorecover::settings_file()
        .map_or_else(|| PathBuf::from("username.txt"), |p| p.with_file_name("username.txt"))
}

/// The saved name, or None when the user never set one.
pub fn load_from(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok().map(|t| t.lines().next().unwrap_or("").trim().to_owned())
}

pub fn save_to(path: &Path, name: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, name.trim());
}

/// The name to start with: the saved one, else the account's.
pub fn initial(path: &Path) -> String {
    load_from(path).unwrap_or_else(account_name)
}

/// The Windows account's display name, else `USERNAME`. Empty in tests (they must not depend on
/// the machine they run on).
pub fn account_name() -> String {
    #[cfg(test)]
    {
        String::new()
    }
    #[cfg(not(test))]
    {
        #[cfg(windows)]
        if let Some(n) = windows_display_name() {
            return n;
        }
        std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default().trim().to_owned()
    }
}

#[cfg(all(windows, not(test)))]
fn windows_display_name() -> Option<String> {
    use windows_sys::Win32::Security::Authentication::Identity::{GetUserNameExW, NameDisplay};
    let mut len = 0u32;
    // SAFETY: the first call only asks for the length; the second fills a buffer of that size.
    unsafe {
        GetUserNameExW(NameDisplay, std::ptr::null_mut(), &mut len);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if !GetUserNameExW(NameDisplay, buf.as_mut_ptr(), &mut len) {
            return None;
        }
        buf.truncate(len as usize);
        let s = String::from_utf16_lossy(&buf).trim().to_owned();
        (!s.is_empty()).then_some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_name_wins_and_an_empty_one_stays_empty() {
        let dir = std::env::temp_dir().join(format!("kp-username-{}", std::process::id()));
        let f = dir.join("username.txt");
        assert_eq!(load_from(&f), None);
        save_to(&f, "  Pastor Jim \n");
        assert_eq!(load_from(&f).as_deref(), Some("Pastor Jim"));
        save_to(&f, "");
        assert_eq!(initial(&f), "", "clearing the name is respected");
        let _ = std::fs::remove_dir_all(dir);
    }
}
