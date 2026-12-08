//! Keeps Berang up to date through WinSparkle, from the same `appcast.xml` and with the same update key as the Mac's
//! Sparkle. `app/packaging/appcast.py` puts both builds in that one feed and says which each system takes
//! (model/Update.tla, SkipOtherOs). WinSparkle downloads the installer, checks its EdDSA signature, and runs it when
//! you choose Install. The installer replaces the program files and leaves the settings and positions, which live in a
//! folder of their own (`app/packaging/windows/berang.iss`).
//!
//! WinSparkle's own daily timer stays off. Berang looks once an hour, and checks when the last check was more than a
//! day ago (`due`), so Check for updates daily takes effect at once in either direction and no first-run question
//! appears. WinSparkle opens its window for what a check finds. Unlike the Mac there is no dot and menu item that
//! wait for you, so UpdateWindows.cfg sets GentleReminders to FALSE.
//!
//! WinSparkle.dll is loaded from the folder of Berang's program when Berang starts, so building Berang needs none of
//! it. Outside an installed copy, such as under `cargo run`, there is no updater.

/// The feed WinSparkle checks. It is the Mac's `SUFeedURL`, and `feed_and_key_match_the_mac` holds them together.
const FEED: &str = "https://github.com/Mona-kecil/berang/releases/latest/download/appcast.xml";
/// The public half of the update key, the Mac's `SUPublicEDKey`.
const PUBLIC_KEY: &str = "Y10AWo/4Ep2QeHMI2Lm04m8pej/Yf43taI/jLV9+8No=";
const DAY: i64 = 24 * 60 * 60;

/// The feed to ask: `BERANG_UPDATE_FEED` when it is set, so a test can serve its own feed from the machine it runs on.
/// WinSparkle still installs only an installer that the update key signed.
pub fn feed_url(from_environment: Option<String>) -> String {
    from_environment
        .filter(|url| !url.trim().is_empty())
        .unwrap_or_else(|| FEED.to_owned())
}

/// Whether a check is due: the daily check is on, and the last one was over a day ago or never happened. A check that
/// failed, such as one made offline, doesn't count, so Berang asks again at its next look.
pub fn due(daily: bool, last_check: i64, now: i64) -> bool {
    daily && (last_check < 0 || last_check > now || now - last_check >= DAY)
}

#[cfg(target_os = "windows")]
pub use imp::{app_version, check, checks_daily, set_checks_daily, start};

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::{CString, c_char, c_int};
    use std::os::windows::ffi::OsStrExt as _;
    use std::sync::OnceLock;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use async_channel::Sender;
    use gpui::{App, Global};
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{PCSTR, PCWSTR};

    use super::{PUBLIC_KEY, due, feed_url};
    use crate::{Command, Shell, log, run};

    /// After Berang starts, it waits this long before its first look, so the launch isn't slowed.
    const FIRST_LOOK: Duration = Duration::from_secs(60);
    /// Berang looks again this often. `due` decides whether a day has passed.
    const LOOK_AGAIN: Duration = Duration::from_secs(60 * 60);

    /// The WinSparkle functions Berang calls, found by name in `WinSparkle.dll`.
    macro_rules! winsparkle {
        ($($name:ident($($arg:ty),*) $(-> $ret:ty)?;)*) => {
            struct Api {
                $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            }

            impl Api {
                fn load(module: HMODULE) -> Result<Self, String> {
                    Ok(Self {
                        $($name: {
                            let name = concat!("win_sparkle_", stringify!($name), "\0");
                            // SAFETY: `name` ends in a NUL, and the module is loaded.
                            let address = unsafe { GetProcAddress(module, PCSTR(name.as_ptr())) }
                                .ok_or_else(|| format!("WinSparkle has no {}", name.trim_end_matches('\0')))?;
                            // SAFETY: WinSparkle declares the function with this signature in winsparkle.h
                            // (`__cdecl`, which is `extern "C"` on x64).
                            unsafe {
                                std::mem::transmute::<
                                    unsafe extern "system" fn() -> isize,
                                    unsafe extern "C" fn($($arg),*) $(-> $ret)?,
                                >(address)
                            }
                        },)*
                    })
                }
            }
        };
    }

    winsparkle! {
        init();
        set_appcast_url(*const c_char);
        set_eddsa_public_key(*const c_char) -> c_int;
        set_app_details(*const u16, *const u16, *const u16);
        set_automatic_check_for_updates(c_int);
        get_last_check_time() -> i64;
        set_can_shutdown_callback(extern "C" fn() -> c_int);
        set_shutdown_request_callback(extern "C" fn());
        set_error_callback(extern "C" fn());
        set_did_find_update_callback(extern "C" fn());
        set_did_not_find_update_callback(extern "C" fn());
        check_update_with_ui();
        check_update_without_ui();
    }

    struct WinSparkle {
        api: Api,
    }

    impl Global for WinSparkle {}

    /// Where WinSparkle's request to shut down goes. It comes from a thread of WinSparkle's, after the installer has
    /// started.
    static QUIT: OnceLock<Sender<()>> = OnceLock::new();

    extern "C" fn can_shutdown() -> c_int {
        1
    }

    extern "C" fn shutdown_requested() {
        if let Some(quit) = QUIT.get() {
            let _ = quit.try_send(());
        }
    }

    extern "C" fn found() {
        log("update found");
    }

    extern "C" fn none_found() {
        log("update: Berang is up to date");
    }

    extern "C" fn failed() {
        log("update failed");
    }

    fn wide(text: &str) -> Vec<u16> {
        std::ffi::OsStr::new(text)
            .encode_wide()
            .chain(Some(0))
            .collect()
    }

    fn load() -> Result<Api, String> {
        let dll = std::env::current_exe()
            .map_err(|error| error.to_string())?
            .with_file_name("WinSparkle.dll");
        if !dll.is_file() {
            return Err("WinSparkle.dll is not next to Berang".into());
        }
        let path: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: The path is a full one, to the DLL that the installer put beside Berang's program.
        let module = unsafe { LoadLibraryW(PCWSTR(path.as_ptr())) }
            .map_err(|error| format!("WinSparkle.dll would not load: {error}"))?;
        Api::load(module)
    }

    /// Starts WinSparkle and the daily look, and quits Berang when WinSparkle asks, after it has started the installer.
    pub fn start(cx: &mut App) {
        let api = match load() {
            Ok(api) => api,
            Err(reason) => {
                log(&format!("updates off: {reason}"));
                return;
            }
        };
        let Ok(feed) = CString::new(feed_url(std::env::var("BERANG_UPDATE_FEED").ok())) else {
            log("updates off: the feed address has a NUL in it");
            return;
        };
        let key = CString::new(PUBLIC_KEY).expect("the key has no NUL");
        let (company, version) = (wide("Berang"), wide(&app_version()));
        // SAFETY: The strings outlive the calls, which copy them, and the callbacks are `extern "C"` functions.
        unsafe {
            (api.set_appcast_url)(feed.as_ptr());
            if (api.set_eddsa_public_key)(key.as_ptr()) != 1 {
                log("updates off: WinSparkle refused the update key");
                return;
            }
            (api.set_app_details)(company.as_ptr(), company.as_ptr(), version.as_ptr());
            (api.set_automatic_check_for_updates)(0);
            (api.set_can_shutdown_callback)(can_shutdown);
            (api.set_shutdown_request_callback)(shutdown_requested);
            (api.set_did_find_update_callback)(found);
            (api.set_did_not_find_update_callback)(none_found);
            (api.set_error_callback)(failed);
            (api.init)();
        }
        cx.set_global(WinSparkle { api });

        let (quit, quit_requests) = async_channel::unbounded();
        let _ = QUIT.set(quit);
        cx.spawn(async move |cx| {
            while quit_requests.recv().await.is_ok() {
                cx.update(|cx| run(Command::Quit, cx));
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(FIRST_LOOK).await;
            loop {
                cx.update(check_if_due);
                cx.background_executor().timer(LOOK_AGAIN).await;
            }
        })
        .detach();
        log("updates on");
    }

    /// WinSparkle asks the feed with no window of its own, and opens the update window only if it finds an update.
    fn check_if_due(cx: &mut App) {
        let Some(updater) = cx.try_global::<WinSparkle>() else {
            return;
        };
        // SAFETY: WinSparkle is started, since the global exists.
        let last = unsafe { (updater.api.get_last_check_time)() };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs() as i64);
        if due(checks_daily(cx), last, now) {
            log("update: daily check");
            // SAFETY: As above.
            unsafe { (updater.api.check_update_without_ui)() };
        }
    }

    /// Settings' Check now: WinSparkle shows its window while it asks, and tells you if Berang is up to date.
    pub fn check(cx: &App) {
        match cx.try_global::<WinSparkle>() {
            // SAFETY: WinSparkle is started, since the global exists.
            Some(updater) => unsafe { (updater.api.check_update_with_ui)() },
            None => log("update: there is no updater in this copy of Berang"),
        }
    }

    /// Whether Berang checks once a day. Berang keeps this in its own settings, so it stays through an update.
    pub fn checks_daily(cx: &App) -> bool {
        cx.global::<Shell>().data.preferences.check_updates_daily
    }

    pub fn set_checks_daily(daily: bool, cx: &mut App) {
        let shell = cx.global_mut::<Shell>();
        shell.data.preferences.check_updates_daily = daily;
        shell.data.store_preferences();
    }

    /// The version this was built as: the release's tag, set by the installer build in `BERANG_VERSION`.
    pub fn app_version() -> String {
        option_env!("BERANG_VERSION")
            .unwrap_or(env!("CARGO_PKG_VERSION"))
            .to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    #[test]
    fn a_check_is_due_after_a_day_and_when_there_was_none() {
        assert!(due(true, -1, NOW));
        assert!(due(true, NOW - DAY, NOW));
        assert!(due(true, NOW - 3 * DAY, NOW));
        assert!(!due(true, NOW - DAY + 1, NOW));
        assert!(!due(true, NOW, NOW));
    }

    #[test]
    fn a_clock_set_back_does_not_hold_the_check_off() {
        assert!(due(true, NOW + 10 * DAY, NOW));
    }

    #[test]
    fn nothing_is_due_while_the_daily_check_is_off() {
        assert!(!due(false, -1, NOW));
        assert!(!due(false, NOW - 9 * DAY, NOW));
    }

    #[test]
    fn the_feed_is_the_releases_unless_a_test_names_its_own() {
        assert_eq!(feed_url(None), FEED);
        assert_eq!(feed_url(Some(String::new())), FEED);
        assert_eq!(feed_url(Some("  ".into())), FEED);
        assert_eq!(
            feed_url(Some("http://127.0.0.1:8000/appcast.xml".into())),
            "http://127.0.0.1:8000/appcast.xml"
        );
    }

    #[test]
    fn feed_and_key_match_the_mac() {
        let plist = include_str!("../../../../mac/App/Info.plist");
        let value_after = |key: &str| {
            let rest = &plist[plist.find(key).unwrap() + key.len()..];
            let start = rest.find("<string>").unwrap() + "<string>".len();
            &rest[start..rest.find("</string>").unwrap()]
        };
        assert_eq!(value_after("<key>SUFeedURL</key>"), FEED);
        assert_eq!(value_after("<key>SUPublicEDKey</key>"), PUBLIC_KEY);
    }
}
