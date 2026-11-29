//! Emacs in batch mode with the pinned Org, many documents per process.
//!
//! A script is called as `emacs -Q --batch -l SCRIPT IN OUT ORG-LISP ORG`.
//! `IN` holds the documents separated by NUL bytes. The script fails unless
//! `(org-version)` is `ORG`, and writes to `OUT` Org's version and then one
//! section per document, all separated by NUL bytes.
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The Org release the app matches, as `docs/org-parity.org` explains.
pub const ORG: &str = "9.8.13";

/// Emacs on `PATH`, with the pinned Org from the `lisp/` folder `ORG_LISP` names.
#[derive(Clone)]
pub struct Emacs {
    org_lisp: String,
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
            Ok(out) if out.status.success() => Ok(Emacs { org_lisp }),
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
        static RUN: AtomicUsize = AtomicUsize::new(0);
        assert!(
            docs.iter().all(|d| !d.contains('\0')),
            "a NUL byte would split a document"
        );
        let n = RUN.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("testkit-emacs-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let (input, output) = (dir.join("in"), dir.join("out"));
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
        let stderr = String::from_utf8_lossy(&run.stderr);
        let stderr = &stderr[stderr.floor_char_boundary(stderr.len().saturating_sub(3000))..];
        let text = std::fs::read_to_string(&output);
        let _ = std::fs::remove_dir_all(&dir);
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
