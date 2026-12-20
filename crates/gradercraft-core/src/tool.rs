//! Running one of the system's own programs, with a limit on how long.

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What a program answered. Its output is expected to be short: less than a
/// pipe holds.
#[derive(Debug, Default)]
pub(crate) struct Answer {
    pub ok: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// Run `command`, giving it `input`; `None` when it took too long and was
/// stopped.
pub(crate) fn run(
    mut command: Command,
    input: Option<&str>,
    limit: Duration,
) -> std::io::Result<Option<Answer>> {
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let started = Instant::now();
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        // A program that ended early says why in its answer.
        let _ = stdin.write_all(input.as_bytes());
    }
    let mut wait = Duration::from_millis(2);
    while child.try_wait()?.is_none() {
        if started.elapsed() >= limit {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        std::thread::sleep(wait);
        wait = (wait * 2).min(Duration::from_millis(50));
    }
    let output = child.wait_with_output()?;
    Ok(Some(Answer {
        ok: output.status.success(),
        code: output.status.code(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }))
}

/// What a program prints, trimmed; `None` when it fails, prints nothing or
/// takes longer than two seconds.
pub(crate) fn line(program: &str, args: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args);
    let answer = run(command, None, Duration::from_secs(2)).ok()??;
    let text = answer.stdout.trim();
    (answer.ok && !text.is_empty()).then(|| text.to_string())
}
