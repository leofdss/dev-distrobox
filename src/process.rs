use std::{
    io,
    process::{Command, Stdio},
};

pub fn capture(command: &mut Command, operation: &str) -> io::Result<String> {
    let output = command
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!("{operation} failed")));
    }
    String::from_utf8(output.stdout)
        .map_err(|_| io::Error::other(format!("{operation} returned invalid UTF-8")))
}
