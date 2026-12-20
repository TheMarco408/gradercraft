//! Ask the person at this computer to pick a folder, with the system's own
//! window.
//!
//! A web page never learns the path of a folder picked in a browser, so
//! Browse… asks the server, which shows the window here. The desktop app
//! shows its own native window instead; this is for `gradercraft serve`.
//! The window runs in a child process, and the text reaches it as arguments
//! or environment variables, never inside a script, so no quoting can break
//! out of it.

use crate::tool;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// How long the window waits before it counts as closed.
const TIMEOUT: Duration = Duration::from_secs(15 * 60);

const UNAVAILABLE: &str = "The folder window could not open. Type the folder's path instead.";

#[cfg(target_os = "macos")]
const MAC_SCRIPT: &str = r#"on run argv
activate
if (count of argv) > 1 then
  return POSIX path of (choose folder with prompt (item 1 of argv) default location (POSIX file (item 2 of argv)))
end if
return POSIX path of (choose folder with prompt (item 1 of argv))
end run"#;

#[cfg(target_os = "windows")]
const WINDOWS_SCRIPT: &str = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Windows.Forms
$window = New-Object System.Windows.Forms.FolderBrowserDialog
$window.Description = $env:GRADERCRAFT_FOLDER_PROMPT
if ($env:GRADERCRAFT_FOLDER_START) { $window.SelectedPath = $env:GRADERCRAFT_FOLDER_START }
$owner = New-Object System.Windows.Forms.Form -Property @{ TopMost = $true }
if ($window.ShowDialog($owner) -eq [System.Windows.Forms.DialogResult]::OK) { $window.SelectedPath }
"#;

/// Show the window, starting in `start` when that is a folder. `None` when
/// it was closed without choosing; an error, in words for the person, when no
/// window can be shown. Waits for the answer: call it off the async threads.
pub fn choose_folder(start: Option<&Path>, prompt: &str) -> Result<Option<PathBuf>, String> {
    let mut last = UNAVAILABLE.to_string();
    for command in commands(start.filter(|s| s.is_dir()), prompt) {
        match run(command, TIMEOUT) {
            Ok(answer) => return answer.folder(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => last = format!("{UNAVAILABLE} ({error})"),
        }
    }
    Err(last)
}

/// The programs to try, in order.
#[cfg(target_os = "macos")]
fn commands(start: Option<&Path>, prompt: &str) -> Vec<Command> {
    let mut command = Command::new("/usr/bin/osascript");
    command.args(["-e", MAC_SCRIPT, prompt]);
    command.args(start);
    vec![command]
}

#[cfg(target_os = "windows")]
fn commands(start: Option<&Path>, prompt: &str) -> Vec<Command> {
    let mut command = Command::new("powershell");
    command
        .args(["-NoProfile", "-STA", "-Command", WINDOWS_SCRIPT])
        .env("GRADERCRAFT_FOLDER_PROMPT", prompt)
        .env_remove("GRADERCRAFT_FOLDER_START");
    if let Some(start) = start {
        command.env("GRADERCRAFT_FOLDER_START", start);
    }
    vec![command]
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn commands(start: Option<&Path>, prompt: &str) -> Vec<Command> {
    let mut zenity = Command::new("zenity");
    zenity.args(["--file-selection", "--directory", "--title", prompt]);
    if let Some(start) = start {
        // The slash at the end opens the folder itself.
        zenity.arg("--filename").arg(start.join(""));
    }
    let mut kdialog = Command::new("kdialog");
    kdialog.args(["--title", prompt, "--getexistingdirectory"]);
    kdialog.arg(start.unwrap_or(Path::new("/")));
    vec![zenity, kdialog]
}

struct Answer {
    chosen: bool,
    stdout: String,
    stderr: String,
}

impl Answer {
    fn folder(self) -> Result<Option<PathBuf>, String> {
        // One newline ends the output; a folder's name may end in a space.
        let path = self.stdout.trim_end_matches(['\r', '\n']);
        if self.chosen {
            return Ok((!path.is_empty()).then(|| PathBuf::from(path)));
        }
        // Closing the window is AppleScript error -128; zenity and kdialog
        // then say nothing about a folder and end with 1.
        let error = self.stderr.trim();
        if error.contains("-128") || !cfg!(target_os = "macos") && !error.contains("display") {
            return Ok(None);
        }
        Err(UNAVAILABLE.to_string())
    }
}

fn run(command: Command, timeout: Duration) -> std::io::Result<Answer> {
    // A window left open too long counts as closed.
    Ok(match tool::run(command, None, timeout)? {
        Some(answer) => Answer {
            chosen: answer.ok,
            stdout: answer.stdout,
            stderr: answer.stderr,
        },
        None => Answer {
            chosen: true,
            stdout: String::new(),
            stderr: String::new(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(chosen: bool, stdout: &str, stderr: &str) -> Result<Option<PathBuf>, String> {
        Answer {
            chosen,
            stdout: stdout.into(),
            stderr: stderr.into(),
        }
        .folder()
    }

    #[test]
    fn a_chosen_folder_keeps_its_whole_name() {
        assert_eq!(
            answer(true, "/Users/ana/Quiz 3 é /\n", ""),
            Ok(Some(PathBuf::from("/Users/ana/Quiz 3 é /")))
        );
    }

    #[test]
    fn a_closed_window_is_not_an_error() {
        assert_eq!(
            answer(false, "", "execution error: User canceled. (-128)"),
            Ok(None)
        );
        assert_eq!(answer(true, "", ""), Ok(None));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_window_that_cannot_open_says_to_type_the_path() {
        assert!(answer(false, "", "execution error: -1713").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn a_window_left_open_too_long_counts_as_closed() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let found = run(command, Duration::from_millis(60)).unwrap();
        assert_eq!(found.folder(), Ok(None));
    }
}
