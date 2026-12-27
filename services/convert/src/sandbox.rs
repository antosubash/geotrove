use std::io;
use std::process::Command;

/// A command that sees the installed programs and nothing else: no network, no other process, no
/// environment and none of `/scratch`.
pub fn command(program: &str) -> Command {
    let mut command = Command::new("bwrap");
    command
        .args(["--unshare-all", "--die-with-parent", "--new-session", "--clearenv"])
        .args(["--setenv", "PATH", "/usr/bin"])
        .args(["--ro-bind", "/usr", "/usr"])
        // GDAL finds its linear algebra libraries through links in this folder.
        .args(["--ro-bind", "/etc/alternatives", "/etc/alternatives"])
        .args(["--symlink", "usr/bin", "/bin"])
        .args(["--symlink", "usr/lib", "/lib"])
        .args(["--symlink", "usr/lib64", "/lib64"])
        // Docker does not let an unprivileged container mount a new /proc, so a job gets an empty one.
        .args(["--dir", "/proc"])
        .args(["--dev", "/dev"])
        .args(["--", program]);
    command
}

/// Runs GDAL inside the sandbox, which proves that both work here.
pub fn gdal_version() -> io::Result<String> {
    let output = command("gdalinfo").arg("--version").output()?;

    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
