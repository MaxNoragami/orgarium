//! Emacs in batch mode with the pinned Org, many documents per process.
//!
//! A script is called as `emacs -Q --batch -l SCRIPT IN OUT ORG-LISP ORG`.
//! `IN` holds the documents separated by NUL bytes. The script fails unless
//! `(org-version)` is `ORG`, and writes to `OUT` Org's version and then one
//! section per document, all separated by NUL bytes.
use std::borrow::Cow;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

/// The Org release the app matches, as `docs/org-parity.org` explains.
pub const ORG: &str = "9.8.13";

/// Emacs on `PATH`, with the pinned Org from the `lisp/` folder `ORG_LISP` names.
#[derive(Clone)]
pub struct Emacs {
    org_lisp: String,
    private: bool,
}

/// Held while Emacs runs, so one test binary runs at most two Emacs processes.
static RUNNING: Mutex<()> = Mutex::new(());

impl Emacs {
    /// Emacs with the pinned Org, or why it cannot run.
    pub fn find() -> Result<Emacs, String> {
        let org_lisp = std::env::var("ORG_LISP").unwrap_or_default();
        if !Path::new(&org_lisp).join("org.el").is_file() {
            return Err(format!("Org {ORG} not found: set ORG_LISP"));
        }
        match Command::new("emacs").arg("--version").output() {
            Ok(out) if out.status.success() => Ok(Emacs {
                org_lisp,
                private: false,
            }),
            Ok(out) => panic!(
                "emacs --version failed ({}): {}",
                out.status,
                String::from_utf8_lossy(&out.stderr)
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(format!("emacs is not on PATH ({e})"))
            }
            Err(e) => panic!("could not start Emacs: {e}"),
        }
    }

    /// Hide subprocess diagnostics that could contain private note text.
    pub fn private(mut self, private: bool) -> Self {
        self.private = private;
        self
    }

    /// Org's version, and what `script` prints for each of `docs`, in order.
    pub fn run(&self, script: &Path, docs: &[&str]) -> (String, Vec<String>) {
        let _one_at_a_time = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        let half = if docs.len() > 40 {
            docs.len().div_ceil(2)
        } else {
            docs.len().max(1)
        };
        let parts: Vec<(String, Vec<String>)> = std::thread::scope(|s| {
            let runs: Vec<_> = docs
                .chunks(half)
                .map(|part| s.spawn(move || self.run_one(script, part)))
                .collect();
            runs.into_iter()
                .map(|r| r.join().expect("emacs run"))
                .collect()
        });
        let version = parts.first().map(|p| p.0.clone()).unwrap_or_default();
        (version, parts.into_iter().flat_map(|p| p.1).collect())
    }

    fn run_one(&self, script: &Path, docs: &[&str]) -> (String, Vec<String>) {
        assert!(
            docs.iter().all(|d| !d.contains('\0')),
            "a NUL byte would split a document"
        );
        let dir = input_dir().expect("create private Emacs input directory");
        let (input, output) = (dir.path().join("in"), dir.path().join("out"));
        std::fs::write(&input, docs.join("\0")).expect("write documents");
        let run = Command::new("emacs")
            .args(["-Q", "--batch", "-l"])
            .arg(script)
            .arg(&input)
            .arg(&output)
            .arg(&self.org_lisp)
            .arg(ORG)
            .output()
            .expect("emacs runs");
        let stderr = diagnostics(&run.stderr, self.private);
        let stderr = &stderr[stderr.floor_char_boundary(stderr.len().saturating_sub(3000))..];
        let text = std::fs::read_to_string(&output);
        assert!(
            run.status.success(),
            "{} failed ({}):\n{stderr}",
            script.display(),
            run.status
        );
        let text = text.expect("emacs wrote its output");
        let mut sections = text.split('\0').map(str::to_owned);
        let version = sections.next().unwrap_or_default();
        let sections: Vec<String> = sections.collect();
        assert_eq!(
            sections.len(),
            docs.len(),
            "{} wrote a section per document:\n{stderr}",
            script.display()
        );
        (version, sections)
    }
}

fn diagnostics(stderr: &[u8], private: bool) -> Cow<'_, str> {
    if private {
        Cow::Borrowed("private corpus diagnostics omitted")
    } else {
        String::from_utf8_lossy(stderr)
    }
}

fn input_dir() -> std::io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("orgarium-org-check-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_emacs_errors_do_not_print_subprocess_output() {
        let output = b"error containing private note data";
        assert_eq!(
            diagnostics(output, true),
            "private corpus diagnostics omitted"
        );
        assert_eq!(diagnostics(output, false).as_bytes(), output);
    }

    #[cfg(unix)]
    #[test]
    fn emacs_input_directory_is_private_and_removed_on_drop() {
        use std::os::unix::fs::PermissionsExt;
        let dir = input_dir().unwrap();
        let path = dir.path().to_owned();
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        drop(dir);
        assert!(!path.exists());
    }
}
