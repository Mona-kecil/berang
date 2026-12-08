//! Whether Berang opens at login, through `SMAppService.mainApp`, which lists it under Login Items in System Settings.
//! The calls take a quarter second, so Settings makes them off the main thread. Tests never reach the system's list.

use objc2_service_management::{SMAppService, SMAppServiceStatus};

/// What macOS says of Berang's login item.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Login {
    #[default]
    Off,
    On,
    /// Registered, but switched off in System Settings until the user allows it.
    NeedsApproval,
}

/// What macOS says of Berang's login item.
pub fn status() -> Login {
    if cfg!(test) {
        return Login::Off;
    }
    // SAFETY: `mainAppService` and `status` take no arguments that could be invalid.
    match unsafe { SMAppService::mainAppService().status() } {
        SMAppServiceStatus::Enabled => Login::On,
        SMAppServiceStatus::RequiresApproval => Login::NeedsApproval,
        _ => Login::Off,
    }
}

/// Registers or removes the login item. The reason, if macOS refuses.
pub fn set(enabled: bool) -> Result<(), String> {
    if cfg!(test) {
        return Ok(());
    }
    // SAFETY: registering takes no arguments, and a failure comes back as an error.
    let result = unsafe {
        let service = SMAppService::mainAppService();
        if enabled {
            service.registerAndReturnError()
        } else {
            service.unregisterAndReturnError()
        }
    };
    result.map_err(|error| error.localizedDescription().to_string())
}

pub fn open_system_settings() {
    if cfg!(test) {
        return;
    }
    // SAFETY: opens System Settings; no arguments.
    unsafe { SMAppService::openSystemSettingsLoginItems() }
}
