use std::process::{Command, Stdio};

use uuid::Uuid;

/// The name of a Docker container that Polvo starts for a job. Dropping it removes the
/// container, so a time limit or a cancel that drops the job stops the container too. Killing
/// the `docker run` client alone leaves the container running.
pub struct Container {
    name: String,
}

impl Container {
    pub fn new(job: &str) -> Self {
        Self {
            name: format!("polvo-{job}-{}", Uuid::new_v4().simple()),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        let name = std::mem::take(&mut self.name);
        // A container that already ended with `--rm` is gone, and this does nothing.
        std::thread::spawn(move || {
            let _ = Command::new("docker")
                .args(["rm", "-f", &name])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        });
    }
}
