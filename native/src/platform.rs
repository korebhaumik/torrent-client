use std::path::Path;

#[cfg(target_os = "macos")]
pub(crate) const REVEAL_LABEL: &str = "Show in Finder";
#[cfg(target_os = "windows")]
pub(crate) const REVEAL_LABEL: &str = "Show in Explorer";
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub(crate) const REVEAL_LABEL: &str = "Show in folder";

/// Whether the system asks apps to avoid decorative movement. Read once, so a
/// change to the setting applies the next time the app opens.
pub(crate) fn reduce_motion() -> bool {
    static REDUCE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *REDUCE.get_or_init(|| {
        #[cfg(target_os = "macos")]
        {
            use objc2::{class, msg_send, runtime::AnyObject};
            // SAFETY: NSWorkspace belongs to AppKit, which the window toolkit has
            // loaded. Both selectors take no arguments and return the types named.
            unsafe {
                let workspace: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
                !workspace.is_null() && msg_send![workspace, accessibilityDisplayShouldReduceMotion]
            }
        }
        #[cfg(windows)]
        {
            use windows::Win32::UI::WindowsAndMessaging::{
                SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
                SystemParametersInfoW,
            };
            let mut animate = windows_core::BOOL(1);
            // SAFETY: this action writes one BOOL to the pointer it receives.
            let read = unsafe {
                SystemParametersInfoW(
                    SPI_GETCLIENTAREAANIMATION,
                    0,
                    Some((&raw mut animate).cast()),
                    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
                )
            };
            read.is_ok() && !animate.as_bool()
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        false
    })
}

pub(crate) fn reveal_file(path: &Path) -> anyhow::Result<()> {
    #[cfg(target_os = "macos")]
    std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .spawn()?;

    #[cfg(target_os = "windows")]
    {
        let mut selection = std::ffi::OsString::from("/select,");
        selection.push(std::path::absolute(path)?);
        // Pass the selection as one native argument, without a command shell,
        // so Unicode, spaces, and shell metacharacters in filenames survive.
        std::process::Command::new("explorer.exe")
            .arg(selection)
            .spawn()?;
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    open::that(
        path.parent()
            .ok_or_else(|| anyhow::anyhow!("Missing parent folder"))?,
    )?;

    Ok(())
}

pub(crate) fn video_player() -> anyhow::Result<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let mut roots = vec![std::path::PathBuf::from("/Applications")];
        if let Some(dirs) = directories::UserDirs::new() {
            roots.push(dirs.home_dir().join("Applications"));
        }
        for app in ["IINA.app", "VLC.app"] {
            for root in &roots {
                let path = root.join(app);
                if path.is_dir() {
                    return Ok(path);
                }
            }
        }
        anyhow::bail!("Install IINA or VLC in Applications to stream video")
    }
    #[cfg(windows)]
    {
        for root in ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(std::env::var_os)
        {
            let path = Path::new(&root).join("VideoLAN/VLC/vlc.exe");
            if path.is_file() {
                return Ok(path);
            }
        }
        anyhow::bail!("Install VLC in Program Files to stream video")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    Ok("vlc".into())
}

pub(crate) fn launch_video(player: std::path::PathBuf, url: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    #[cfg(target_os = "macos")]
    {
        // open exits after Launch Services accepts the URL, independently of playback.
        let status = std::process::Command::new("/usr/bin/open")
            .arg("-a")
            .arg(&player)
            .arg(url)
            .status()
            .context("Cannot start video player")?;
        if !status.success() {
            anyhow::bail!(
                "Cannot open {}. Check the player installation.",
                player.display()
            );
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut child = std::process::Command::new(player)
            .arg(url)
            .spawn()
            .context("Cannot start video player")?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    Ok(())
}
