//! Runs a Python program the user has read and confirmed, inside a bubblewrap sandbox: no
//! network, no home folder, no desktop services, a read-only system and hard limits. There is
//! deliberately no way to run it without the sandbox.

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        io::{Read, Write},
        path::Path,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    const BWRAP: &str = "/usr/bin/bwrap";
    const PRLIMIT: &str = "/usr/bin/prlimit";
    const PYTHON: &str = "/usr/bin/python3";
    const LIMIT: Duration = Duration::from_secs(10);
    const SHOWN: usize = 3000;

    /// Reads everything, so the program never blocks, but keeps only the start.
    fn collect(stream: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
        thread::spawn(move || {
            let mut kept = Vec::new();
            if let Some(mut stream) = stream {
                let mut buffer = [0; 4096];
                while let Ok(n @ 1..) = stream.read(&mut buffer) {
                    let room = (SHOWN * 4).saturating_sub(kept.len());
                    kept.extend_from_slice(&buffer[..n.min(room)]);
                }
            }
            String::from_utf8_lossy(&kept).chars().take(SHOWN).collect()
        })
    }

    pub fn run(code: &str) -> Result<String, String> {
        if ![BWRAP, PRLIMIT, PYTHON]
            .iter()
            .all(|p| Path::new(p).exists())
        {
            return Err(
                "Running code needs bubblewrap and Python. Nothing was run. Install them with: \
                 sudo apt install bubblewrap python3"
                    .into(),
            );
        }
        let python = Path::new(PYTHON)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let mut child = Command::new(BWRAP)
            .args(["--unshare-all", "--die-with-parent", "--new-session"])
            .args(["--clearenv", "--setenv", "HOME", "/tmp"])
            .args(["--ro-bind", "/usr", "/usr"])
            .args(["--ro-bind-try", "/etc/alternatives", "/etc/alternatives"])
            .args([
                "--symlink",
                "usr/bin",
                "/bin",
                "--symlink",
                "usr/lib",
                "/lib",
            ])
            .args(["--symlink", "usr/lib64", "/lib64"])
            .args(["--proc", "/proc", "--dev", "/dev"])
            .args(["--size", "67108864", "--tmpfs", "/tmp", "--chdir", "/tmp"])
            .args([PRLIMIT, "--as=536870912", "--cpu=10", "--fsize=10485760"])
            .arg(python)
            // "-" reads the program from the input, so it is never a file on disk.
            .args(["-I", "-B", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("The sandbox could not start, so nothing was run: {e}"))?;
        let output = collect(child.stdout.take());
        let errors = collect(child.stderr.take());
        if let Some(mut input) = child.stdin.take() {
            // A failure here shows up as the program's exit status.
            let _ = input.write_all(code.as_bytes());
        }
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break Some(status);
            }
            if started.elapsed() > LIMIT {
                // Ending the sandbox ends everything inside it.
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            thread::sleep(Duration::from_millis(30));
        };
        let output = output.join().unwrap_or_default();
        let errors = errors.join().unwrap_or_default();
        if errors.starts_with("bwrap:") {
            return Err(format!(
                "The sandbox could not start, so nothing was run.\n\n{errors}"
            ));
        }
        let summary = match status {
            None => "I stopped it after 10 seconds, Sir.",
            Some(s) if s.success() => "It ran successfully, Sir.",
            Some(_) => "It failed with an error, Sir.",
        };
        let mut report = summary.to_string();
        for (name, text) in [("Output", output), ("Errors", errors)] {
            if !text.trim().is_empty() {
                report.push_str(&format!("\n\n{name}:\n```\n{}\n```", text.trim_end()));
            }
        }
        Ok(report)
    }

    #[cfg(test)]
    mod tests {
        use super::run;

        // Needs bubblewrap and user namespaces, which build servers often refuse.
        #[test]
        #[ignore]
        fn keeps_the_program_shut_in() {
            let text = run("import os, socket\n\
                 print('home', os.path.exists('/home'), os.path.exists('/etc/passwd'))\n\
                 try: socket.create_connection(('1.1.1.1', 80), 2)\n\
                 except OSError: print('no network')\n\
                 try: open('/usr/x', 'w')\n\
                 except OSError: print('read only')\n")
            .unwrap();
            assert!(
                text.contains("home False False\nno network\nread only"),
                "{text}"
            );
            assert!(run("while True: pass").unwrap().contains("stopped it"));
            assert!(run("x = ' ' * 10**9").unwrap().contains("MemoryError"));
            assert!(run("print('a' * 10**7)").unwrap().len() < 3200);
        }
    }
}

pub fn run(code: &str) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    return linux::run(code);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = code;
        Err("Running code works only on Linux for now. Nothing was run.".into())
    }
}
