pub mod ffmpeg;
pub mod nfo;
pub mod potoken;
pub mod queue;
pub mod updater;
pub mod whisper;
pub mod ytdlp;

use std::ffi::OsStr;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Windows'ta konsol penceresi açmadan arka plan `tokio::process::Command` oluşturur.
pub(crate) fn hidden_command(program: impl AsRef<OsStr>) -> tokio::process::Command {
    let mut cmd = tokio::process::Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}
