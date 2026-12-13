//! macOS App Nap opt-out. FluffyFrame does its work while hidden behind the
//! game: following EE.log, reading the inventory after a riven cycle, showing
//! and hiding the overlay. All of that runs on short timers (log polls, read
//! retries, the overlay's tick). App Nap throttles the timers of an app whose
//! windows are all covered, so the overlay would come seconds late, or only
//! once FluffyFrame is brought to the front. An activity declared for the
//! app's whole life keeps it out of App Nap; idle system sleep stays allowed.

/// Call once at startup.
pub fn disable() {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
        let reason = NSString::from_str("Following the game's log and showing the in-game overlay");
        let activity = NSProcessInfo::processInfo()
            .beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, &reason);
        // The activity lasts as long as its token: for the rest of the process.
        std::mem::forget(activity);
    }
}
