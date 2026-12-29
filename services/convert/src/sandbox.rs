//! Runs a program that sees the installed programs, the files of its job and nothing else.

use std::collections::BTreeMap;
use std::env;
use std::env::consts::ARCH;
use std::io::{self, BufReader, PipeReader, Read, Write};
use std::os::fd::OwnedFd;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::Duration;

use command_fds::{CommandFdExt, FdMapping};
use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
use seccompiler::{
    BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter, SeccompRule,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::reader;

const LONGEST_ANSWER: u64 = 16 * 1024 * 1024;
const LONGEST_ERRORS: u64 = 64 * 1024;

const FILTER_FD: i32 = 3;
const STATUS_FD: i32 = 4;

pub struct Sandbox<'a> {
    /// Seen as `/source`, read-only.
    pub source: &'a Path,
    /// Seen as `/work`, the only place where a job can write.
    pub work: &'a Path,
    /// In bytes.
    pub largest_file: u64,
    /// The only drivers of rasters and vector files that GDAL has.
    pub drivers: &'a [&'a str],
}

pub struct Finished {
    /// 128 more than the number of a signal, if one ended the program.
    pub code: i32,
    pub output: Vec<u8>,
    pub errors: String,
}

impl Finished {
    /// Uploaded files may name things in other encodings, so this repairs what is not UTF-8.
    pub fn json<T: DeserializeOwned>(&self) -> Option<T> {
        serde_json::from_str(&String::from_utf8_lossy(&self.output)).ok()
    }
}

pub enum Ended {
    ByItself(Finished),
    /// `must_stop` said so. None of the processes is left.
    Stopped,
}

impl Sandbox<'_> {
    pub fn run(&self, program: &str, args: &[&str], must_stop: impl Fn() -> bool) -> io::Result<Ended> {
        let mut command = bwrap();
        command.args(["--setenv", "GDAL_SKIP", &all_drivers_but(self.drivers)?]);
        command.arg("--ro-bind").arg(self.source).arg("/source");
        command.arg("--bind").arg(self.work).arg("/work");
        // This program reads some formats itself.
        command.arg("--ro-bind").arg(env::current_exe()?).arg(reader::PROGRAM);
        command
            .args(["--chdir", "/work"])
            // Otherwise a job could fill the memory with files.
            .args(["--remount-ro", "/dev", "--remount-ro", "/"])
            .args(["--", "prlimit", "--core=0"])
            .arg(format!("--fsize={}", self.largest_file))
            .args(["--", program])
            .args(args);
        run(command, must_stop)
    }
}

/// Runs GDAL inside the sandbox, which proves that both work here.
pub fn gdal_version() -> io::Result<String> {
    Ok(about_gdal("gdalinfo", "--version")?.trim().to_owned())
}

/// The value of `GDAL_SKIP` that leaves only these drivers. GDAL has no setting that names the ones to keep.
/// Drivers for networks of features are in neither list, and open no raster or vector file.
fn all_drivers_but(kept: &[&str]) -> io::Result<String> {
    static ALL: OnceLock<Vec<String>> = OnceLock::new();
    let all = match ALL.get() {
        Some(all) => all,
        None => {
            // One lists those for rasters, the other those for vector files.
            let lists = about_gdal("gdalinfo", "--formats")? + &about_gdal("ogrinfo", "--formats")?;
            let found = driver_names(&lists);
            if !["VRT", "GTiff", "GPKG"]
                .iter()
                .all(|name| found.iter().any(|one| one == name))
            {
                return Err(io::Error::other("cannot tell which drivers GDAL has"));
            }
            ALL.get_or_init(|| found)
        }
    };
    let skipped: Vec<&str> = all
        .iter()
        .map(String::as_str)
        .filter(|name| !kept.contains(name))
        .collect();
    Ok(skipped.join(","))
}

/// The names in lines such as `  GTiff -raster- (rw+vs): GeoTIFF`.
fn driver_names(lists: &str) -> Vec<String> {
    let mut names: Vec<_> = lists
        .lines()
        .filter_map(|line| Some(line.strip_prefix("  ")?.split_once(" -")?.0.to_owned()))
        .collect();
    names.sort();
    // GDAL warns about one that it cannot find any more.
    names.dedup();
    names
}

/// What a program of GDAL says when it gets no file.
fn about_gdal(program: &str, question: &str) -> io::Result<String> {
    let mut command = bwrap();
    command.args(["--", program, question]);
    match run(command, || false)? {
        Ended::ByItself(finished) if finished.code == 0 => Ok(String::from_utf8_lossy(&finished.output).into_owned()),
        Ended::ByItself(finished) => Err(io::Error::other(finished.errors)),
        Ended::Stopped => Err(io::ErrorKind::Interrupted.into()),
    }
}

/// No network, no other process, no environment and none of `/scratch`.
fn bwrap() -> Command {
    let mut command = Command::new("bwrap");
    command
        .args(["--unshare-all", "--die-with-parent", "--new-session", "--clearenv"])
        .args(["--cap-drop", "ALL"])
        .args(["--seccomp", &FILTER_FD.to_string()])
        .args(["--json-status-fd", &STATUS_FD.to_string()])
        .args(["--setenv", "PATH", "/usr/local/bin:/usr/bin"])
        .args(["--setenv", "LC_ALL", "C.UTF-8"])
        .args(["--setenv", "TMPDIR", "/work/tmp"])
        .args(["--setenv", "CPL_TMPDIR", "/work/tmp"])
        // It has readers of its own for other formats, which no upload needs.
        .args(["--setenv", "SPATIALITE_LOAD", "NO"])
        .args(["--ro-bind", "/usr", "/usr"])
        // GDAL finds its linear algebra libraries through links in this folder.
        .args(["--ro-bind", "/etc/alternatives", "/etc/alternatives"])
        .args(["--symlink", "usr/bin", "/bin"])
        .args(["--symlink", "usr/lib", "/lib"])
        .args(["--symlink", "usr/lib64", "/lib64"])
        // Docker does not let an unprivileged container mount a new /proc, so a job gets an empty one,
        // apart from two files without which GDAL crashes when it looks for the size of the memory, and one
        // that tells the models what the processor can do. Without it, they take half as long again.
        .args(["--ro-bind", "/proc/cpuinfo", "/proc/cpuinfo"])
        .args(["--ro-bind", "/proc/meminfo", "/proc/meminfo"])
        .args(["--ro-bind", "/proc/self/cgroup", "/proc/self/cgroup"])
        .args(["--dev", "/dev"]);
    command
}

/// What bubblewrap reports: first the process, and at its end the exit code. The code is missing
/// if the program never started.
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Status {
    child_pid: Option<i32>,
    exit_code: Option<i32>,
}

fn run(mut command: Command, must_stop: impl Fn() -> bool) -> io::Result<Ended> {
    let (filter, mut filter_writer) = io::pipe()?;
    filter_writer.write_all(&system_call_filter()?)?;
    drop(filter_writer);
    let (status, status_writer) = io::pipe()?;

    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .fd_mappings(vec![
            FdMapping {
                parent_fd: filter.into(),
                child_fd: FILTER_FD,
            },
            FdMapping {
                parent_fd: status_writer.into(),
                child_fd: STATUS_FD,
            },
        ])
        .map_err(io::Error::other)?;
    let mut child = command.spawn()?;
    // It holds our copies of the pipes, which would never end.
    drop(command);

    let output = child.stdout.take().map(|pipe| read_in_background(pipe, LONGEST_ANSWER));
    let errors = child.stderr.take().map(|pipe| read_in_background(pipe, LONGEST_ERRORS));
    let mut running = Running { child, init: None };
    let mut statuses = statuses(status);
    if let Some(pid) = statuses
        .next()
        .and_then(|status| status.child_pid)
        .and_then(Pid::from_raw)
    {
        // Fails if the process has already ended.
        running.init = pidfd_open(pid, PidfdFlags::empty()).ok();
    }

    let mut stopped = false;
    while running.child.try_wait()?.is_none() {
        if must_stop() {
            running.stop()?;
            stopped = true;
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    let output = join(output)?;
    let errors = String::from_utf8_lossy(&join(errors)?).into_owned();
    if stopped {
        return Ok(Ended::Stopped);
    }
    match statuses.find_map(|status| status.exit_code) {
        Some(code) => Ok(Ended::ByItself(Finished { code, output, errors })),
        None => Err(io::Error::other(format!(
            "the sandbox did not start: {}",
            errors.trim()
        ))),
    }
}

/// Ends everything in the sandbox, also when its thread panics.
struct Running {
    child: Child,
    init: Option<OwnedFd>,
}

impl Running {
    /// The system ends all other processes of a sandbox before it reports the end of the first.
    /// Bubblewrap, outside the sandbox, waits for that report. So this kills the first process,
    /// and once bubblewrap has ended, nothing is left.
    fn stop(&mut self) -> io::Result<()> {
        match &self.init {
            // Fails if it has just ended.
            Some(init) => _ = pidfd_send_signal(init, Signal::KILL),
            None => self.child.kill()?,
        }
        self.child.wait().map(drop)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            _ = self.stop();
        }
    }
}

fn statuses(pipe: PipeReader) -> impl Iterator<Item = Status> {
    serde_json::Deserializer::from_reader(BufReader::new(pipe))
        .into_iter()
        .map_while(Result::ok)
}

type Reading = thread::JoinHandle<io::Result<Vec<u8>>>;

/// Keeps the first `limit` bytes and reads on, so that the program never waits.
fn read_in_background(mut pipe: impl Read + Send + 'static, limit: u64) -> Reading {
    thread::spawn(move || {
        let mut start = Vec::new();
        pipe.by_ref().take(limit).read_to_end(&mut start)?;
        io::copy(&mut pipe, &mut io::sink())?;
        Ok(start)
    })
}

fn join(reading: Option<Reading>) -> io::Result<Vec<u8>> {
    match reading.map(thread::JoinHandle::join) {
        Some(Ok(bytes)) => bytes,
        _ => Err(io::Error::other("cannot read what the program wrote")),
    }
}

/// Stops a job from making namespaces, in which it would have rights that make holes in the
/// kernel easier to reach, and from other calls that no converter needs.
fn system_call_filter() -> io::Result<Vec<u8>> {
    const NAMESPACES: [i32; 7] = [
        libc::CLONE_NEWNS,
        libc::CLONE_NEWCGROUP,
        libc::CLONE_NEWUTS,
        libc::CLONE_NEWIPC,
        libc::CLONE_NEWUSER,
        libc::CLONE_NEWPID,
        libc::CLONE_NEWNET,
    ];
    let mut rules: BTreeMap<i64, Vec<SeccompRule>> = [
        libc::SYS_unshare,
        libc::SYS_setns,
        // Its flags are in memory, where a filter cannot see them. Programs fall back to `clone`.
        libc::SYS_clone3,
        libc::SYS_mount,
        libc::SYS_umount2,
        libc::SYS_pivot_root,
        libc::SYS_chroot,
        libc::SYS_open_tree,
        libc::SYS_move_mount,
        libc::SYS_mount_setattr,
        libc::SYS_fsopen,
        libc::SYS_fsconfig,
        libc::SYS_fsmount,
        libc::SYS_fspick,
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_bpf,
        libc::SYS_perf_event_open,
        libc::SYS_userfaultfd,
        libc::SYS_io_uring_setup,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
    ]
    .map(|call| (call, vec![]))
    .into();
    let clone = NAMESPACES.iter().map(|&flag| {
        let flag = flag as u64;
        let is_set = SeccompCondition::new(0, SeccompCmpArgLen::Qword, SeccompCmpOp::MaskedEq(flag), flag)?;
        SeccompRule::new(vec![is_set])
    });
    rules.insert(
        libc::SYS_clone,
        clone.collect::<Result<_, _>>().map_err(io::Error::other)?,
    );

    // The same calls have a second number on x86-64, for programs with 32-bit pointers.
    #[cfg(target_arch = "x86_64")]
    rules.extend(
        rules
            .clone()
            .into_iter()
            .map(|(call, rules)| (call | 0x4000_0000, rules)),
    );

    let filter = SeccompFilter::new(
        rules,
        SeccompAction::Allow,
        SeccompAction::Errno(libc::ENOSYS as u32),
        ARCH.try_into().map_err(io::Error::other)?,
    );
    let program: BpfProgram = filter.and_then(TryInto::try_into).map_err(io::Error::other)?;
    Ok(program
        .iter()
        .flat_map(|step| {
            let [code_low, code_high] = step.code.to_ne_bytes();
            let [a, b, c, d] = step.k.to_ne_bytes();
            [code_low, code_high, step.jt, step.jf, a, b, c, d]
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::TcpListener;
    use std::time::Instant;

    use super::*;

    /// Runs a shell script as the job of one version, with the files of another next to it.
    fn shell(script: &str, must_stop: impl Fn() -> bool) -> Ended {
        let scratch = tempfile::tempdir().unwrap();
        for folder in ["mine/source", "mine/work", "other/source"] {
            fs::create_dir_all(scratch.path().join(folder)).unwrap();
        }
        fs::write(scratch.path().join("mine/source/file"), "mine").unwrap();
        fs::write(scratch.path().join("other/source/file"), "secret").unwrap();
        let sandbox = Sandbox {
            source: &scratch.path().join("mine/source"),
            work: &scratch.path().join("mine/work"),
            largest_file: 1000,
            drivers: &[],
        };
        let script = script.replace("SCRATCH", scratch.path().to_str().unwrap());
        sandbox.run("bash", &["-c", &script], must_stop).unwrap()
    }

    fn finished(script: &str) -> Finished {
        match shell(script, || false) {
            Ended::ByItself(finished) => finished,
            Ended::Stopped => panic!("nobody stopped it"),
        }
    }

    #[test]
    fn a_job_sees_only_its_own_files() {
        assert_eq!(finished("cat /source/file").output, b"mine");
        for hidden in [
            "SCRATCH/other/source/file",
            "SCRATCH",
            "/etc/passwd",
            "/home",
            "/proc/1",
        ] {
            let finished = finished(&format!("ls {hidden}"));
            assert_ne!(finished.code, 0, "{hidden}");
            assert!(finished.errors.contains("No such file"), "{}", finished.errors);
        }
    }

    #[test]
    fn a_job_writes_only_to_its_work_folder() {
        assert_eq!(finished("echo x > /work/file").code, 0);
        for folder in ["/source", "/", "/dev", "/dev/shm", "/usr", "/proc"] {
            assert_ne!(finished(&format!("echo x > {folder}/file")).code, 0, "{folder}");
        }
    }

    #[test]
    fn a_job_has_no_network() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        assert_ne!(finished(&format!("echo x > /dev/tcp/127.0.0.1/{port}")).code, 0);
    }

    #[test]
    fn a_job_has_no_environment() {
        let output = finished("env").output;
        assert!(!String::from_utf8(output).unwrap().contains("CARGO"));
    }

    #[test]
    fn gdal_has_only_the_named_drivers() {
        for drivers in [&["GTiff"][..], &["VRT", "ESRI Shapefile", "GPKG"], &[]] {
            let folder = tempfile::tempdir().unwrap();
            let sandbox = Sandbox {
                source: folder.path(),
                work: folder.path(),
                largest_file: 1000,
                drivers,
            };
            let lists = "gdalinfo --formats && ogrinfo --formats && gdalmdiminfo --formats";
            let Ended::ByItself(finished) = sandbox.run("bash", &["-c", lists], || false).unwrap() else {
                panic!("nobody stopped it");
            };
            assert_eq!((finished.code, finished.errors.as_str()), (0, ""));
            let mut expected = drivers.to_vec();
            expected.sort_unstable();
            assert_eq!(driver_names(&String::from_utf8_lossy(&finished.output)), expected);
        }
    }

    #[test]
    fn a_geopackage_is_read_without_spatialite() {
        let folder = tempfile::tempdir().unwrap();
        let sandbox = Sandbox {
            source: &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/data"),
            work: folder.path(),
            largest_file: 1000,
            drivers: &["GPKG"],
        };
        let args = ["-ro", "/source/europe.gpkg", "-sql", "SELECT spatialite_version()"];
        let Ended::ByItself(finished) = sandbox.run("ogrinfo", &args, || false).unwrap() else {
            panic!("nobody stopped it");
        };
        assert!(finished.errors.contains("no such function"), "{}", finished.errors);
    }

    #[test]
    fn a_job_cannot_make_namespaces() {
        let flags = libc::CLONE_NEWUSER | libc::SIGCHLD;
        for call in [
            format!("{}, {}", libc::SYS_unshare, libc::CLONE_NEWUSER),
            format!("{}, {flags}, 0, 0, 0, 0", libc::SYS_clone),
            format!("{}, 0, 0", libc::SYS_clone3),
        ] {
            let finished = finished(&format!("perl -e 'syscall({call}); print $!'"));
            assert_eq!(
                String::from_utf8_lossy(&finished.output),
                "Function not implemented",
                "{call}"
            );
        }
    }

    #[test]
    fn a_file_cannot_grow_past_the_limit() {
        let finished = finished("head -c 5000 /dev/zero > /work/file");
        assert_eq!(finished.code, 128 + 25);
    }

    #[test]
    fn stopping_a_job_ends_all_its_processes() {
        let start = Instant::now();
        let script = "(setsid sleep 98765 &) ; sleep 98765";
        let ended = shell(script, || start.elapsed() > Duration::from_millis(500));
        assert!(matches!(ended, Ended::Stopped));
        let left = fs::read_dir("/proc").unwrap().filter_map(|entry| {
            let command = fs::read(entry.ok()?.path().join("cmdline")).ok()?;
            command.ends_with(b"sleep\x0098765\0").then_some(())
        });
        assert_eq!(left.count(), 0);
    }

    #[test]
    fn a_sandbox_that_does_not_start_is_an_error() {
        let sandbox = Sandbox {
            source: Path::new("/does/not/exist"),
            work: Path::new("/does/not/exist"),
            largest_file: 1000,
            drivers: &[],
        };
        assert!(sandbox.run("true", &[], || false).is_err());
    }
}
