//! The registry of error codes.
//!
//! Every failure a command can report carries one of these codes. A code is `area/slug`, stays
//! stable once released, and comes with an English message and a remedy. The Launcher window
//! translates by code; `docs/error-codes.md` is generated from this list by `ya-line codes
//! --markdown`, and a test keeps the two in step.

use crate::records::{Record, kind};

/// One error code with its English message and remedy.
///
/// The fields are private: a `Code` exists only as one of the registry's constants, so no
/// command can report a code the registry does not list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Code {
    id: &'static str,
    message: &'static str,
    remedy: &'static str,
}

impl Code {
    /// The stable identifier, `area/slug`.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// What went wrong, in one sentence.
    pub fn message(&self) -> &'static str {
        self.message
    }

    /// What the user can do about it, in one or two sentences.
    pub fn remedy(&self) -> &'static str {
        self.remedy
    }

    /// The area: the part before the slash.
    pub fn area(&self) -> &'static str {
        self.id.split_once('/').map_or(self.id, |(area, _)| area)
    }

    /// The error record for this code, with an optional reason that qualifies it.
    pub fn record(&self, reason: Option<&str>) -> Record {
        let mut record = Record::new(kind::ERROR)
            .field("code", self.id)
            .field("message", self.message);
        if let Some(reason) = reason.filter(|r| !r.is_empty()) {
            record.push("reason", reason);
        }
        record
    }
}

/// Looks a code up by its identifier.
pub fn find(id: &str) -> Option<&'static Code> {
    ALL.iter().find(|code| code.id == id)
}

macro_rules! registry {
    ($($name:ident: $id:literal => $message:literal, $remedy:literal;)*) => {
        $(
            #[doc = $message]
            pub const $name: Code = Code { id: $id, message: $message, remedy: $remedy };
        )*
        /// Every code, in the order the registry lists them.
        pub const ALL: &[Code] = &[$($name),*];
    };
}

registry! {
    CLI_USAGE: "cli/usage" =>
        "The command line could not be understood.",
        "Run `ya-line --help` for the commands and their options.";
    CONFIG_UNKNOWN_KEY: "config/unknown-key" =>
        "There is no setting with that name.",
        "Run `ya-line config get` to list every setting.";
    CONFIG_INVALID_VALUE: "config/invalid-value" =>
        "That value is not allowed for this setting.",
        "Run `ya-line config get` to see the setting and use one of the values the reason names.";
    CONFIG_UNREADABLE: "config/unreadable" =>
        "The configuration file could not be read.",
        "Correct the file named in the reason, or move it away to start again from the defaults.";
    CONFIG_UNWRITABLE: "config/unwritable" =>
        "The configuration file could not be written.",
        "Check that the directory named in the reason is writable and the disk is not full.";
    CONFIG_NEWER_SCHEMA: "config/newer-schema" =>
        "The configuration file was written by a newer ya-line.",
        "Use that newer ya-line, or move the file away to start again from the defaults.";
    PATHS_NO_HOME: "paths/no-home" =>
        "ya-line cannot tell where your home directory is.",
        "Set HOME, or set YA_LINE_ROOT to a directory ya-line may use.";
    PATHS_RELATIVE_ROOT: "paths/relative-root" =>
        "YA_LINE_ROOT is set to a relative path.",
        "Set YA_LINE_ROOT to an absolute path, or unset it.";
    DOWNLOAD_CACHE_FAILED: "download/cache-failed" =>
        "A download could not be kept in the cache directory.",
        "Check that the disk is not full and the cache directory is writable, then try again.";
    RUNTIME_BAD_MANIFEST: "runtime/bad-manifest" =>
        "The list of Runtimes ya-line can install could not be read.",
        "If YA_LINE_RUNTIME_MANIFEST is set, correct the file it names or unset it; otherwise report it.";
    RUNTIME_DOWNLOAD_FAILED: "runtime/download-failed" =>
        "The Runtime could not be downloaded.",
        "Check the network connection and any proxy settings, then try again; the download resumes where it stopped.";
    RUNTIME_CHECKSUM_MISMATCH: "runtime/checksum-mismatch" =>
        "The downloaded Runtime is not the one ya-line expects, so it was discarded.",
        "Try again. If it happens again, something between you and the server changes the file: report it.";
    RUNTIME_UNSAFE_ARCHIVE: "runtime/unsafe-archive" =>
        "The Runtime's archive holds something ya-line does not unpack, such as a file or link that reaches outside the Runtime's directory, so nothing was installed.",
        "Report it; do not use this archive.";
    RUNTIME_UNPACK_FAILED: "runtime/unpack-failed" =>
        "The Runtime could not be unpacked.",
        "Check that the disk is not full and the data directory is writable, then try again.";
    RUNTIME_OVERLAY_MISSING: "runtime/overlay-missing" =>
        "The files ya-line puts over this Runtime are not there.",
        "Install the Runtime from the AppImage, which carries them, or select a Runtime of your own.";
    RUNTIME_OVERLAY_MISMATCH: "runtime/overlay-mismatch" =>
        "A file ya-line puts over this Runtime is not the one this version names.",
        "Download the AppImage again: the file it carries is damaged or from another version.";
    RUNTIME_NOT_FOUND: "runtime/not-found" =>
        "There is no such Runtime.",
        "Run `ya-line runtime list` to see the Runtimes you can select.";
    RUNTIME_NOT_RUNNABLE: "runtime/not-runnable" =>
        "That Runtime does not run on this system.",
        "Select another Runtime. A Wine you selected by path may not be a working Wine; a downloaded one may need a library this system lacks.";
    RUNTIME_NO_PREVIOUS: "runtime/no-previous" =>
        "There is no Runtime to go back to: ya-line keeps the one from before an update only once an update was made.",
        "Select another Runtime in the Runtime settings or with `ya-line runtime use`.";
    RUNTIME_UNWRITABLE: "runtime/unwritable" =>
        "The record of the Runtimes ya-line keeps could not be written.",
        "Check that the disk is not full and the data directory is writable, then try again.";
    APPLICATION_DOWNLOAD_FAILED: "application/download-failed" =>
        "The application's installer could not be downloaded.",
        "Check the network connection and any proxy settings, then try again.";
    APPLICATION_REDIRECT_REFUSED: "application/redirect-refused" =>
        "The installer's server sent ya-line to a host the App profile does not allow, so nothing was downloaded.",
        "Try again later. If it happens again, report it with the host the reason names.";
    PROVISION_ENVIRONMENT_UNWRITABLE: "provision/environment-unwritable" =>
        "The Environment's directory could not be written.",
        "Check that the disk is not full and the data directory is writable, then try again.";
    PROVISION_PREFIX_BUSY: "provision/prefix-busy" =>
        "Programs still run in the Environment, so it could not be changed.",
        "Quit the application, wait a moment, then try again.";
    PROVISION_PREFIX_FAILED: "provision/prefix-failed" =>
        "The Environment's Prefix could not be created, or could not be updated for the Runtime.",
        "Check that the disk is not full and that `ya-line runtime list` shows the Runtime as ready, then try again.";
    PROVISION_REGISTRY_FAILED: "provision/registry-failed" =>
        "A setting could not be written to the Environment's registry.",
        "Try again. If it happens again, report it with the reason.";
    PROVISION_INSTALL_FAILED: "provision/install-failed" =>
        "The application's installer did not finish successfully.",
        "Try again; the installer is downloaded again. If it happens again, report it with the reason.";
    PROVISION_LINE_FAILED: "provision/line-failed" =>
        "LINE could not be made ready to run under Wine.",
        "Check that the disk is not full, then run `ya-line provision` again. If it fails again, run Repair (`ya-line reset repair`). The reason says what failed.";
    PROVISION_STEP_UNSATISFIED: "provision/step-unsatisfied" =>
        "A Provisioning step ran, but the Environment is still not as it should be.",
        "Report it with the reason: the step or the App profile needs a fix.";
    RESET_APPLICATION_RUNS: "reset/application-runs" =>
        "The application runs, so it cannot be reset now.",
        "Stop it first with `ya-line stop`, or let the reset stop it: `ya-line reset LEVEL --stop`, or the button in the Maintenance settings that offers to. If it does not stop, `ya-line status` shows what runs.";
    RESET_FAILED: "reset/failed" =>
        "Something ya-line keeps could not be removed, so the reset stopped part-way.",
        "Check that the disk is writable and that nothing else uses ya-line's folders, then reset again; an install also continues from what is left.";
    NOTICE_UNACKNOWLEDGED: "notice/unacknowledged" =>
        "The first-run notice has not been acknowledged yet, so nothing is installed.",
        "Read the notice, printed above, then run the command again with --acknowledge; in the Launcher window, press the notice's button.";
    NOTICE_OPEN_FAILED: "notice/open-failed" =>
        "The terms of use could not be opened.",
        "Open the address the notice gives in your web browser yourself. Installing xdg-utils, which provides xdg-open, and choosing a default web browser lets ya-line open it.";
    LOGS_NONE: "logs/none" =>
        "There are no logs yet.",
        "ya-line keeps the logs once the application has been installed or started.";
    LOGS_OPEN_FAILED: "logs/open-failed" =>
        "The folder of the logs could not be opened.",
        "Install xdg-utils, which provides xdg-open, and choose a file manager in your desktop's settings; the folder is the one `ya-line logs` names.";
    SESSION_NO_DISPLAY: "session/no-display" =>
        "There is no X display to show the application on.",
        "Start ya-line from your desktop session. On a Wayland desktop, check that XWayland is available.";
    SESSION_START_FAILED: "session/start-failed" =>
        "The application could not be started.",
        "Try again. If it happens again, report it with the reason.";
    SESSION_ENVIRONMENT_BUSY: "session/environment-busy" =>
        "ya-line is changing the Environment, so the application cannot start now.",
        "Wait until the install, Repair or reset that runs has finished, then start the application again.";
    SESSION_NO_WINDOW: "session/no-window" =>
        "The application did not show a window in time, so it was stopped.",
        "Try again. On a slow computer, allow it more time with `ya-line config set session.start_timeout SECONDS`.";
    SESSION_EXITED_EARLY: "session/exited-early" =>
        "The application ended before it showed a window.",
        "Try again. If it happens again, report it with the session log.";
    SESSION_STOPPED: "session/stopped" =>
        "The application was stopped before it showed a window.",
        "Start it again when you want it to run.";
    SESSION_NOT_RUNNING: "session/not-running" =>
        "The application is not running.",
        "Start it with `ya-line start`.";
    SESSION_SHOW_FAILED: "session/show-failed" =>
        "The application did not show its window.",
        "Try again. If the window still does not come, stop the application with `ya-line stop` and start it again.";
    SESSION_STOP_FAILED: "session/stop-failed" =>
        "Some of the application's programs could not be ended.",
        "Run `ya-line stop` again. If programs remain, restart the computer.";
    SESSION_SUPERVISOR_FAILED: "session/supervisor-failed" =>
        "ya-line's Supervisor, which looks after the running application, could not be started or did not answer.",
        "Try again. If it happens again, report it with the reason.";
    SESSION_CONTROL_FAILED: "session/control-failed" =>
        "ya-line could not reach the Supervisor through its control socket.",
        "Check that the directory named in the reason is writable, then try again.";
    SESSION_BAD_REQUEST: "session/bad-request" =>
        "The Supervisor was sent a request it does not understand.",
        "Send one of the requests the control socket takes: subscribe, start, show, stop or open-url.";
    COMPATIBILITY_NO_ADDRESS: "compatibility/no-address" =>
        "This build of ya-line has no address to fetch the Compatibility list from, so it never fetches one.",
        "Use a release of ya-line, which fetches the list from the project; this build goes by the list it carries.";
    COMPATIBILITY_FETCH_OFF: "compatibility/fetch-off" =>
        "Fetching the Compatibility list is switched off.",
        "Switch it on in the General settings or with `ya-line config set compatibility.fetch true`, then try again.";
    COMPATIBILITY_FETCH_FAILED: "compatibility/fetch-failed" =>
        "The Compatibility list could not be fetched.",
        "Check the network connection and any proxy settings, then try again; meanwhile ya-line goes by the list it has.";
    UPDATE_NO_ADDRESS: "update/no-address" =>
        "This build of ya-line has no release page to look for newer versions on.",
        "Use a release of ya-line, which looks on the project's release page; this build is updated by hand.";
    UPDATE_CHECK_FAILED: "update/check-failed" =>
        "ya-line could not look for a newer version.",
        "Check the network connection and any proxy settings, then try again.";
    UPDATE_UNUSABLE: "update/unusable" =>
        "What the release page gave is not a release this ya-line can trust or use.",
        "Try again later. If it happens again, report it with the reason; meanwhile ya-line stays as it is.";
    UPDATE_OPEN_FAILED: "update/open-failed" =>
        "The release page could not be opened.",
        "Open the page the reason names in your web browser yourself.";
    UPDATE_NOT_AN_APPIMAGE: "update/not-an-appimage" =>
        "ya-line can replace only the AppImage it runs from, and this ya-line does not run from one.",
        "Run the update from the AppImage, or download the new version from the release page yourself (`ya-line update open-page`).";
    UPDATE_UNWRITABLE: "update/unwritable" =>
        "The folder the AppImage is in cannot be written, so the AppImage cannot be replaced.",
        "Move the AppImage to a folder of your own, such as ~/Applications, start it from there and update again; or download the new version yourself.";
    UPDATE_NO_ASSET: "update/no-asset" =>
        "The new release holds no AppImage of the kind the settings choose.",
        "Choose the other kind in the General settings, or download the new version from the release page yourself.";
    UPDATE_DOWNLOAD_FAILED: "update/download-failed" =>
        "The new version could not be downloaded.",
        "Check the network connection and any proxy settings, then try again; the download resumes where it stopped.";
    UPDATE_CHECKSUM_MISMATCH: "update/checksum-mismatch" =>
        "The downloaded AppImage is not the one the release names, so it was discarded.",
        "Try again. If it happens again, something between you and the server changes the file: report it.";
    UPDATE_PROBE_FAILED: "update/probe-failed" =>
        "The new version did not start on this computer, so it was not put in place.",
        "Report it with the reason; the version you have stays as it is.";
    UPDATE_REPLACE_FAILED: "update/replace-failed" =>
        "The AppImage could not be replaced.",
        "Check that the disk is not full and the folder the reason names is writable, then try again; the version you have stays as it is.";
    UPDATE_RELAUNCH_FAILED: "update/relaunch-failed" =>
        "The new version could not be started.",
        "Close ya-line and start it again from the application menu; the new version starts then.";
    UPDATE_RELEASE_FILE_FAILED: "update/release-file-failed" =>
        "The release file could not be written.",
        "Name private release keys this build trusts, one of each algorithm, and AppImages that can be read, as the reason says.";
    HANDOFF_REFUSED: "handoff/refused" =>
        "The link was not opened: only web links (http and https) are handed to your browser.",
        "Open it yourself if you trust it; ya-line hands nothing else to the Host.";
    HANDOFF_FAILED: "handoff/failed" =>
        "The link could not be handed to your browser.",
        "Install xdg-utils, which provides xdg-open, and set a default web browser in your desktop's settings.";
    FONTS_NO_SUCH_OFFER: "fonts/no-such-offer" =>
        "ya-line offers no font under that name.",
        "Name one of the fonts `ya-line fonts` lists as offered.";
    FONTS_DOWNLOAD_FAILED: "fonts/download-failed" =>
        "The font could not be downloaded.",
        "Check the network connection and any proxy settings, then try again; the download resumes where it stopped.";
    FOLDERS_NO_FREE_LETTER: "folders/no-free-letter" =>
        "No drive letter is free for another shared folder: every letter from D to Y is taken.",
        "Stop sharing a folder you no longer need in the Files settings or with `ya-line config unset folders.drive.<letter>`, then share this one.";
    DESKTOP_UNWRITABLE: "desktop/unwritable" =>
        "The menu entry, its icon or the file that starts the application on login could not be written or removed.",
        "Check that the disk is not full and that your folders for menu entries and for what starts on login (`~/.local/share/applications`, `~/.config/autostart`) are yours and writable, then try again.";
    HOST_ARCHITECTURE: "host/architecture" =>
        "This computer's processor is not one ya-line runs on: ya-line needs a 64-bit x86 processor (x86_64).",
        "Use ya-line on a computer with a 64-bit x86 processor.";
    HOST_C_LIBRARY: "host/c-library" =>
        "The system's C library is not glibc 2.35 or newer.",
        "Use a distribution release with glibc 2.35 or newer, such as Ubuntu 22.04, Fedora 36 or later.";
    HOST_DISPLAY: "host/display" =>
        "No X display answers, so the application has nowhere to show its windows.",
        "Run ya-line from your desktop session, where `DISPLAY` names the display.";
    HOST_XWAYLAND: "host/xwayland" =>
        "The desktop runs on Wayland without XWayland, which the application's windows need.",
        "Install XWayland with the command shown, or turn it on in your desktop's settings, then log in again.";
    HOST_ORIGIN_OUTPUT: "host/origin-output" =>
        "The screens do not begin at the top-left corner of the desktop, and the selected Runtime places the application's windows as if they did: clicks land elsewhere, and some windows can open where you cannot see them.",
        "Select the Runtime ya-line recommends, which places them where the screens are, or arrange your screens in the display settings so that they begin at the top-left corner.";
    HOST_LIBRARIES: "host/libraries" =>
        "Libraries that Wine needs to run the application are missing.",
        "Install the missing packages with the command shown, then try again.";
    HOST_OPTIONAL_LIBRARIES: "host/optional-libraries" =>
        "Some libraries Wine uses for fonts, input, screens, graphics or sound are missing.",
        "Install the missing packages with the command shown for the application to work fully.";
    HOST_SESSION_BUS: "host/session-bus" =>
        "There is no D-Bus session bus, which notifications and the tray use.",
        "Run ya-line from a desktop session that starts a D-Bus session bus.";
    HOST_NOTIFICATIONS: "host/notifications" =>
        "No notification service runs, so the desktop cannot show notifications.",
        "Use a desktop that shows notifications, or start a notification service such as dunst or mako. Without one, let the application's own popups announce new messages (`notifications.mode` popups).";
    HOST_TRAY: "host/tray" =>
        "The desktop has no system tray, so the application's icon has nowhere to appear.",
        "Add a system tray to your panel, or switch the Tray bridge on if your panel shows StatusNotifierItems, if you want the icon. Without either, bring the application back with `ya-line show` or the Launcher window.";
    HOST_INPUT_METHOD: "host/input-method" =>
        "No input method runs, so text can be typed in the application only as the keyboard's layout gives it.",
        "To type Chinese, Japanese or Korean, start fcitx5 or ibus, or the one the Input settings name (`input.method`); ya-line sets Wine up for it at the next start of the application.";
    HOST_XIM: "host/xim" =>
        "The input method's XIM server does not answer, so the application cannot use the input method.",
        "Have the input method serve XIM, which Wine needs: fcitx5 does unless its XIM frontend is turned off, and ibus does when it starts with `--xim`. Then start the application again.";
    HOST_IBUS_XIM: "host/ibus-xim" =>
        "ibus runs without its XIM server, which the application needs to use it.",
        "Start ibus with its XIM server, `ibus-daemon --xim --daemonize --replace`, unless the desktop starts ibus and its XIM server itself; then start the application again.";
    HOST_OPENER: "host/opener" =>
        "Links the application opens cannot reach your browser the way ya-line hands them on.",
        "Install xdg-utils, which provides xdg-open; where it is installed, keep ya-line's data directory on a path without a comma or a quote.";
    HOST_MEDIA_DECODERS: "host/media-decoders" =>
        "Video messages may not play in the application: the Host's GStreamer, which Wine plays media with, has no decoder for H.264 video or AAC sound.",
        "Install GStreamer's libav plugin (gstreamer1.0-libav on Debian and Ubuntu, gst-libav on Arch Linux; on Fedora and openSUSE it comes from RPM Fusion or Packman), then start the application again.";
    HOST_MEDIA_ENCODERS: "host/media-encoders" =>
        "A video you send may go as a file rather than as a video message: the Host's GStreamer, which Wine re-encodes the video with first, lacks an H.264 encoder, an AAC encoder, H.264's parser or the MP4 muxer.",
        "Install GStreamer's ugly and bad plugins and its libav plugin (gstreamer1.0-plugins-ugly, gstreamer1.0-plugins-bad and gstreamer1.0-libav on Debian and Ubuntu, gst-plugins-ugly, gst-plugins-bad and gst-libav on Arch Linux; on Fedora and openSUSE some come from RPM Fusion or Packman), then start the application again.";
    HOST_SHARED_FOLDERS: "host/shared-folders" =>
        "A Shared folder cannot be shared, so the application has a folder of its own in its place, or no drive for it: it is not on the Host, its file system gives no answer, it is the Host's root or inside the Prefix, or the Prefix has a drive of its own by its letter.",
        "Create the folder again, or reconnect the server or disk it is on, or name your user directories with your desktop's settings or `xdg-user-dirs-update`; or share another folder, or the same one under another letter, in the Files settings or with `ya-line folders share`; or stop sharing it there or with `ya-line config set folders.downloads false` (`ya-line config unset folders.drive.d` for a drive). The application sees the change from its next start.";
    HOST_SCALE: "host/scale" =>
        "ya-line could not tell how large the desktop shows things, so the application draws at 100 percent.",
        "If the application looks too small or too large, choose its scale in the Display settings or with `ya-line config set display.scale 150`.";
    HOST_FONTS: "host/fonts" =>
        "No font covers a language the application shows, so its text in that language appears as boxes.",
        "Install a font for the language from your distribution's packages (Noto Sans CJK covers Chinese, Japanese and Korean; Noto Sans Thai covers Thai), or download one for the application in the Display settings. If fontconfig gave no answer, install your distribution's fontconfig package first. The application uses the font from its next start.";
    HOST_DISK_SPACE: "host/disk-space" =>
        "There is not enough free disk space to install what the application needs.",
        "Free disk space where ya-line keeps its data, then try again.";
    ENVIRONMENT_RUNTIME: "environment/runtime" =>
        "The selected Runtime is not there or does not answer.",
        "Run `ya-line provision` to install it, or select another Runtime with `ya-line runtime \
         use`.";
    ENVIRONMENT_RUNTIME_FIXES: "environment/runtime-fixes" =>
        "The selected Runtime lacks ya-line's fixes for the application, or ya-line cannot tell whether it has them: without them calls do not start, emoji show in one colour, videos are sent as files, clicks miss when the screens do not begin at the top-left corner of the desktop, and windows grow over the screen once a tiling window manager has tiled them.",
        "Select the Runtime ya-line recommends in the Runtime settings, or with `ya-line runtime use recommended`, and update to it when ya-line offers one.";
    ENVIRONMENT_RUNTIME_KNOWN: "environment/runtime-known" =>
        "The selected Runtime is not one the Compatibility list knows, so whether the application works on it cannot be told.",
        "Select the Runtime ya-line recommends, and update to it when it offers one, in the Runtime settings, or with `ya-line runtime use recommended` and `ya-line runtime update`.";
    ENVIRONMENT_STAMP: "environment/stamp" =>
        "The Environment was not made ready by this build of ya-line with the selected Runtime.",
        "Run `ya-line provision` to make it ready.";
    ENVIRONMENT_STEP: "environment/step" =>
        "A Provisioning step is not satisfied.",
        "Run `ya-line provision` to apply it; while the application runs, it is applied when the application starts again.";
    ENVIRONMENT_APPLICATION: "environment/application" =>
        "The application is not installed, or its version cannot be read.",
        "Install it with `ya-line provision` or the Install button of the Launcher window.";
    ENVIRONMENT_COMPATIBILITY: "environment/compatibility" =>
        "The installed application's version is known not to work with the selected Runtime.",
        "Follow the advice in the finding: update ya-line, select the Runtime ya-line recommends, or wait for a fix.";
    ENVIRONMENT_COMPATIBILITY_LIST: "environment/compatibility-list" =>
        "The Compatibility list could not be brought up to date.",
        "Check the network connection and any proxy settings; when the finding says the list is in a newer format, update ya-line. Meanwhile ya-line goes by the list it has.";
    ENVIRONMENT_DESKTOP_ENTRY: "environment/desktop-entry" =>
        "The menu entry, or the file that starts the application on login, runs an AppImage that is no longer there.",
        "Start ya-line once from the AppImage where it is now: it points the menu entry and start on login there.";
    ENVIRONMENT_LOCALE: "environment/locale" =>
        "The application cannot run in the locale its settings name: the Host lacks the locale and ya-line cannot compile it, so the application runs in the locale ya-line was started in.",
        "Install the packages shown, with which ya-line compiles the locale into its data folder as the application starts next, or have the system provide the locale; or choose another one in the General settings or with `ya-line config set environment.default.locale`.";
    INTERNAL_UNEXPECTED: "internal/unexpected" =>
        "ya-line met a situation it does not handle.",
        "Report it, with the command you ran and its output.";
}

/// The user documentation of every code, as Markdown.
pub fn markdown() -> String {
    let mut out = String::from(
        "# Error codes\n\n\
         Generated from the registry in `crates/ya-line/src/codes.rs` by `ya-line codes \
         --markdown`. \
         Do not edit by hand.\n\n\
         Every failure ya-line reports carries one of these codes. Search for the code to find \
         this \
         page; quote it when you report a problem.\n",
    );
    let mut area = "";
    for code in ALL {
        if code.area() != area {
            area = code.area();
            out.push_str(&format!("\n## {area}\n"));
        }
        out.push_str(&format!(
            "\n### `{}`\n\n{}\n\n**What to do:** {}\n",
            code.id, code.message, code.remedy
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn codes_are_unique_and_well_formed() {
        let mut seen = HashSet::new();
        for code in ALL {
            assert!(seen.insert(code.id), "{} is listed twice", code.id);
            let (area, slug) = code.id.split_once('/').expect("area/slug");
            let ok = |s: &str| {
                !s.is_empty()
                    && s.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            };
            assert!(ok(area) && ok(slug), "{} is not area/slug", code.id);
            assert!(
                code.message.ends_with('.'),
                "{}: message is a sentence",
                code.id
            );
            assert!(
                code.remedy.ends_with('.'),
                "{}: remedy is a sentence",
                code.id
            );
        }
    }

    #[test]
    fn codes_of_one_area_are_listed_together() {
        let mut finished = HashSet::new();
        let mut current = "";
        for code in ALL {
            if code.area() != current {
                assert!(finished.insert(current), "area {current} is split");
                current = code.area();
            }
        }
        assert!(!finished.contains(current), "area {current} is split");
    }

    #[test]
    fn the_error_record_carries_code_and_reason() {
        let r = CONFIG_UNKNOWN_KEY.record(Some("no.such.key"));
        assert_eq!(r.get("code"), Some("config/unknown-key"));
        assert_eq!(r.get("reason"), Some("no.such.key"));
        assert_eq!(CLI_USAGE.record(Some("")).get("reason"), None);
    }

    #[test]
    fn the_launcher_window_translates_every_code() {
        for language in ["en", "zh-TW", "ja"] {
            let path = format!(
                "{}/../../launcher/src/i18n/{language}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            let catalogue: serde_json::Value = serde_json::from_str(&text).unwrap();
            for code in ALL {
                for part in ["message", "remedy"] {
                    let entry = &catalogue["error"]["codes"][code.id][part];
                    assert!(
                        entry.as_str().is_some_and(|t| !t.trim().is_empty()),
                        "{language}: no {part} for {}",
                        code.id
                    );
                }
            }
        }
    }

    #[test]
    fn the_documentation_is_generated_from_the_registry() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/error-codes.md");
        let current = std::fs::read_to_string(path).unwrap_or_default();
        assert!(
            current == markdown(),
            "docs/error-codes.md is out of date: run `cargo run -q -p ya-line -- codes --markdown > docs/error-codes.md`"
        );
    }
}
