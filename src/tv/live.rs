//! A colorimeter reading that stays open: one `spotread` process for the whole live white-balance session, a newline
//! sent for each reading, so the meter is not started again for every step the person turns the TV's menu through.
//! Built from how `jobs::read_spot` runs the tool; not run in this build (it needs the colorimeter on a real TV).

use crate::{jobs, paths, sys};
use anyhow::{Context, Result, bail};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

pub struct LiveSpot {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    /// Held while the reading stays open; dropped after the child, so the meter is free once the tool has stopped.
    _lock: crate::measuring::MeterLock,
}

impl LiveSpot {
    pub fn start(
        instrument: u32,
        ccss: &Option<PathBuf>,
        observer: &Option<String>,
    ) -> Result<LiveSpot> {
        let lock = crate::measuring::MeterLock::take()?;
        let exe = paths::argyll_tool("spotread")?;
        let mut args = vec![format!("-c{instrument}"), "-e".to_string()];
        if let Some(c) = ccss {
            args.extend(["-X".to_string(), c.display().to_string()]);
            if let Some(o) = observer {
                args.extend(["-Q".to_string(), o.clone()]);
            }
        }
        let mut cmd = Command::new(&exe);
        cmd.args(&args)
            .env("ARGYLL_NOT_INTERACTIVE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
        let mut child = cmd
            .spawn()
            .with_context(|| format!("cannot start {}", exe.display()))?;
        sys::tie_to_this_program(&child);
        let stdin = child
            .stdin
            .take()
            .context("no input to the colorimeter tool")?;
        let (tx, lines) = mpsc::channel::<String>();
        for stream in [
            child
                .stdout
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
            child
                .stderr
                .take()
                .map(|s| Box::new(s) as Box<dyn Read + Send>),
        ]
        .into_iter()
        .flatten()
        {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut s = stream;
                let (mut buf, mut chunk) = (Vec::new(), [0u8; 2048]);
                while let Ok(n) = s.read(&mut chunk) {
                    if n == 0 {
                        break;
                    }
                    for &b in &chunk[..n] {
                        if b == b'\n' || b == b'\r' {
                            if !buf.is_empty() {
                                let _ = tx.send(String::from_utf8_lossy(&buf).into_owned());
                                buf.clear();
                            }
                        } else {
                            buf.push(b);
                        }
                    }
                }
            });
        }
        Ok(LiveSpot {
            child,
            stdin,
            lines,
            _lock: lock,
        })
    }

    /// One reading: a newline starts it. The tool may ask for another key first (the colorimeter's own calibration), so
    /// another newline goes in every few seconds until a result line arrives or the time is up.
    pub fn read(&mut self, wait: Duration) -> Result<[f64; 3]> {
        let started = Instant::now();
        let mut sent = Instant::now();
        self.stdin.write_all(b"\n")?;
        let mut seen = Vec::new();
        while started.elapsed() < wait {
            match self.lines.recv_timeout(Duration::from_millis(500)) {
                Ok(l) => {
                    seen.push(l);
                    if let Some(xyz) = jobs::parse_spot_xyz(&seen[seen.len() - 1..]) {
                        return Ok(xyz);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    if sent.elapsed() > Duration::from_secs(5) {
                        self.stdin.write_all(b"\n")?;
                        sent = Instant::now();
                    }
                }
                Err(RecvTimeoutError::Disconnected) => bail!("the colorimeter tool stopped"),
            }
        }
        bail!(
            "no reading from the colorimeter ({})",
            seen.last().cloned().unwrap_or_default()
        )
    }

    pub fn stop(mut self) {
        let _ = self.stdin.write_all(b"q\n");
        std::thread::sleep(Duration::from_millis(300));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
