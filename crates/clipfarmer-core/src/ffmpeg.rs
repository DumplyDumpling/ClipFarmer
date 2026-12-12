//! FFmpeg-Prozesse starten: ohne Konsolenfenster, mit Priorität und in einem
//! Job-Objekt, das alle Kindprozesse beendet, sobald ClipFarmer endet – auch bei
//! einem Absturz. So bleibt nie ein verwaistes ffmpeg.exe im Hintergrund.

use std::io::Read;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows::core::PCWSTR;

use crate::config::Priority;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn priority_flag(p: Priority) -> u32 {
    match p {
        Priority::BelowNormal => 0x0000_4000,
        Priority::Normal => 0x0000_0020,
        Priority::AboveNormal => 0x0000_8000,
        Priority::High => 0x0000_0080,
    }
}

/// Das Job-Objekt lebt so lange wie der Prozess; sein Handle wird nie geschlossen.
/// Windows schließt es beim Prozessende und beendet dabei alle zugeordneten FFmpegs.
fn job_handle() -> Option<isize> {
    static JOB: OnceLock<Option<isize>> = OnceLock::new();
    *JOB.get_or_init(|| {
        // SAFETY: Standard-Win32-Aufrufe mit gültigen, lokal lebenden Argumenten.
        unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .ok()?;
            Some(job.0 as isize)
        }
    })
}

/// Basis-Kommando: verstecktes Fenster, kein Banner, keine Rückfragen.
pub fn command(ffmpeg: &Path, priority: Priority) -> Command {
    let mut cmd = command_plain(ffmpeg, priority);
    cmd.args(["-hide_banner", "-nostats"]);
    cmd
}

/// Wie [`command`], aber ohne FFmpeg-spezifische Argumente (z. B. für ffprobe).
pub fn command_plain(exe: &Path, priority: Priority) -> Command {
    let mut cmd = Command::new(exe);
    cmd.creation_flags(CREATE_NO_WINDOW | priority_flag(priority));
    cmd
}

/// Führt das Programm aus und liefert stdout (z. B. JSON von ffprobe).
pub fn output(mut cmd: Command, timeout: Duration) -> Result<Vec<u8>> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = spawn(&mut cmd)?;
    let mut out_pipe = child.stdout.take().expect("stdout piped");
    let mut err_pipe = child.stderr.take().expect("stderr piped");
    let out_reader = std::thread::spawn(move || {
        let mut v = Vec::new();
        let _ = out_pipe.read_to_end(&mut v);
        v
    });
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err_pipe.read_to_string(&mut s);
        s
    });
    let status = wait_timeout(&mut child, timeout)?;
    let out = out_reader.join().unwrap_or_default();
    let err = err_reader.join().unwrap_or_default();
    if !status {
        bail!("{}", tail(&err, 2));
    }
    Ok(out)
}

/// FFmpeg mit Fortschrittsmeldung: `cmd` darf `-progress` nicht selbst setzen.
/// `on_progress` bekommt die bisher geschriebene Ausgabedauer in Sekunden.
/// `cancel` bricht ab (Prozess wird beendet, Ergebnis = Fehler "abgebrochen").
pub fn run_progress(
    mut cmd: Command,
    timeout: Duration,
    cancel: &std::sync::atomic::AtomicBool,
    mut on_progress: impl FnMut(f64),
) -> Result<Finished> {
    use std::io::BufRead;
    cmd.args(["-progress", "pipe:1"]);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = spawn(&mut cmd)?;
    let out_pipe = child.stdout.take().expect("stdout piped");
    let mut err_pipe = child.stderr.take().expect("stderr piped");
    let (tx, rx) = std::sync::mpsc::channel::<f64>();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(out_pipe).lines().map_while(Result::ok) {
            if let Some(us) = line.strip_prefix("out_time_us=").and_then(|v| v.trim().parse::<f64>().ok()) {
                let _ = tx.send(us / 1e6);
            }
        }
    });
    let err_reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err_pipe.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let ok = loop {
        while let Ok(t) = rx.try_recv() {
            on_progress(t);
        }
        if let Some(st) = child.try_wait()? {
            break st.success();
        }
        if cancel.load(std::sync::atomic::Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("abgebrochen");
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("FFmpeg hat nach {} s nicht geantwortet", timeout.as_secs());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let stderr = err_reader.join().unwrap_or_default();
    Ok(Finished { success: ok, stderr })
}

/// Wartet auf das Prozessende; `true` = erfolgreich. Nach `timeout` wird beendet.
fn wait_timeout(child: &mut Child, timeout: Duration) -> Result<bool> {
    let start = Instant::now();
    loop {
        if let Some(st) = child.try_wait()? {
            return Ok(st.success());
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            bail!("Zeitüberschreitung nach {} s", timeout.as_secs());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Startet den Prozess und hängt ihn an das Job-Objekt.
pub fn spawn(cmd: &mut Command) -> Result<Child> {
    let child = cmd.spawn().context("ffmpeg starten")?;
    if let Some(job) = job_handle() {
        // SAFETY: Beide Handles sind gültig, solange `child` lebt.
        let r = unsafe {
            AssignProcessToJobObject(
                HANDLE(job as *mut _),
                HANDLE(child.as_raw_handle() as *mut _),
            )
        };
        if let Err(e) = r {
            tracing::warn!("FFmpeg konnte nicht dem Job-Objekt zugeordnet werden: {e}");
        }
    }
    Ok(child)
}

pub struct Finished {
    pub success: bool,
    pub stderr: String,
}

/// Führt FFmpeg aus und wartet höchstens `timeout`. stdout wird verworfen.
pub fn run(cmd: Command, timeout: Duration) -> Result<Finished> {
    run_inner(cmd, timeout, None)
}

/// Wie [`run`], aber `feed` schreibt in einem eigenen Thread in FFmpegs stdin
/// (Eingabe `-i pipe:0`). Schließt FFmpeg die Pipe vorzeitig (z. B. wegen `-t`),
/// ist das kein Fehler.
pub fn run_fed<F>(cmd: Command, timeout: Duration, feed: F) -> Result<Finished>
where
    F: FnOnce(ChildStdin) -> std::io::Result<()> + Send + 'static,
{
    run_inner(cmd, timeout, Some(Box::new(feed)))
}

type Feeder = Box<dyn FnOnce(ChildStdin) -> std::io::Result<()> + Send>;

fn run_inner(mut cmd: Command, timeout: Duration, feed: Option<Feeder>) -> Result<Finished> {
    let stdin = if feed.is_some() { Stdio::piped() } else { Stdio::null() };
    cmd.stdin(stdin).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = spawn(&mut cmd)?;
    if let Some(feed) = feed {
        let pipe = child.stdin.take().expect("stdin piped");
        std::thread::spawn(move || {
            if let Err(e) = feed(pipe) {
                tracing::debug!("FFmpeg-Eingabe beendet: {e}");
            }
        });
    }
    let mut stderr_pipe = child.stderr.take().expect("stderr piped");
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr_pipe.read_to_string(&mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break Some(st);
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let stderr = reader.join().unwrap_or_default();
    match status {
        Some(st) => Ok(Finished { success: st.success(), stderr }),
        None => bail!("FFmpeg hat nach {} s nicht geantwortet", timeout.as_secs()),
    }
}

/// Letzte sinnvolle Zeilen aus FFmpegs Fehlerausgabe, für Logs und Meldungen.
pub fn tail(stderr: &str, lines: usize) -> String {
    let v: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
    v[v.len().saturating_sub(lines)..].join(" | ")
}
