//! What the hub keeps in `~/.ssh` of the home that the sandboxes of a space share: the key and the
//! host key of each workbench, and what makes a plain `ssh` use them.
//!
//! Agents write in that home. So no link in it is followed: it could lead to a file of the hub's
//! own computer.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ring::signature::{Ed25519KeyPair, KeyPair};
use rustix::fs::{AtFlags, CWD, Mode, OFlags, mkdirat, openat, renameat, unlinkat};
use rustix::io::Errno;
use uuid::Uuid;

/// The port of a turn's sandbox that leads to the workbenches of its space. It is below the ports
/// that a system gives out by itself, so the tools port never has the same number.
pub const SSH_PORT: u16 = 7322;
/// The name that `known_hosts` has for every workbench: each has a file of its own.
const HOST_KEY_ALIAS: &str = "workbench";
const INCLUDE: &str = "Include polvo_arms\n";
const SCRIPT: &str = include_str!("polvo_ssh.py");
/// More than any `~/.ssh/config`. A file that is larger is left alone.
const MAX_FILE: u64 = 1024 * 1024;
/// What comes before the 32 secret bytes of an Ed25519 key in PKCS #8 (RFC 8410).
const PKCS8_ED25519: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

pub(super) struct SshFolder(OwnedFd);

impl SshFolder {
    /// `~/.ssh` in this home. It is made if there is none.
    pub fn open(home: &Path) -> Result<Self> {
        std::fs::create_dir_all(home)?;
        let folder = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let home = openat(CWD, home, folder, Mode::empty())?;
        match mkdirat(&home, ".ssh", Mode::RWXU) {
            Ok(()) | Err(Errno::EXIST) => {}
            Err(why) => return Err(why).context("failed to make `~/.ssh`"),
        }
        let opened = openat(&home, ".ssh", folder, Mode::empty());
        Ok(Self(opened.context(
            "`~/.ssh` must be a folder, not a link: the workbench's key goes there",
        )?))
    }

    /// The public half of the workbench's key. Without a private half that Polvo wrote, the key is
    /// new. Both files are written each time, so whatever became of the public one is repaired.
    pub fn key(&self, host: &str) -> Result<String> {
        let kept = self.read(host)?.and_then(|file| secret_in(&file));
        let (private, public) = pair(&kept.unwrap_or_else(rand::random));
        self.write(host, private.as_bytes())?;
        self.write(&format!("{host}.pub"), public.as_bytes())?;
        Ok(public)
    }

    /// From here on `ssh <host>` works in every sandbox with this home, and takes a workbench with
    /// this host key only.
    pub fn trust(&self, host: &str, host_key: &str) -> Result<()> {
        let known = format!("{HOST_KEY_ALIAS} {host_key}\n");
        self.write(&known_hosts(host), known.as_bytes())?;
        self.write("polvo_ssh.py", SCRIPT.as_bytes())?;
        self.write("polvo_arms", config().as_bytes())?;
        let own = self.read("config")?.unwrap_or_default();
        // First, since `ssh` takes the first value that it finds.
        if !own.starts_with(INCLUDE.as_bytes()) {
            self.write("config", &[INCLUDE.as_bytes(), &own].concat())?;
        }
        Ok(())
    }

    /// Deletes the key and the host key of a workbench.
    pub fn forget(&self, host: &str) -> Result<()> {
        for name in [host, &format!("{host}.pub"), &known_hosts(host)] {
            match unlinkat(&self.0, name, AtFlags::empty()) {
                Ok(()) | Err(Errno::NOENT) => {}
                Err(why) => {
                    return Err(why).with_context(|| format!("failed to delete `~/.ssh/{name}`"));
                }
            }
        }
        Ok(())
    }

    fn read(&self, name: &str) -> Result<Option<Vec<u8>>> {
        // An agent can leave anything here. A pipe must not hold the hub up.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let file = match openat(&self.0, name, flags, Mode::empty()) {
            Ok(file) => File::from(file),
            Err(Errno::NOENT) => return Ok(None),
            Err(why) => return Err(why).with_context(|| format!("failed to read `~/.ssh/{name}`")),
        };
        let known = file.metadata()?;
        ensure!(
            known.is_file() && known.len() <= MAX_FILE,
            "`~/.ssh/{name}` is not a file that Polvo can read"
        );
        let mut bytes = Vec::new();
        file.take(MAX_FILE).read_to_end(&mut bytes)?;
        Ok(Some(bytes))
    }

    /// Puts a new file in the place of whatever has this name. Only the owner can read it.
    fn write(&self, name: &str, bytes: &[u8]) -> Result<()> {
        let new = format!(".{name}.{}", Uuid::new_v4().simple());
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        let written = openat(&self.0, &new, flags, Mode::RUSR | Mode::WUSR)
            .map_err(std::io::Error::from)
            .and_then(|file| File::from(file).write_all(bytes))
            .and_then(|()| Ok(renameat(&self.0, &new, &self.0, name)?));
        if written.is_err() {
            let _ = unlinkat(&self.0, &new, AtFlags::empty());
        }
        written.with_context(|| format!("failed to write `~/.ssh/{name}`"))
    }
}

fn known_hosts(host: &str) -> String {
    format!("{host}.known_hosts")
}

/// The same for every workbench: `%n` is the host as the agent wrote it. The calls of a turn share
/// one connection, which ends with the turn's sandbox. Its socket is in `/tmp`, which only this chat
/// has: in the home, a turn without a port of its own could use it. One that died without a word
/// ends after about a minute (three checks without an answer), or every later call would hang on it.
fn config() -> String {
    format!(
        "# Polvo writes this file. It leads `ssh` to the workbenches of this space.
Host *.arm
  User sandcrab
  ProxyCommand python3 ~/.ssh/polvo_ssh.py %n {SSH_PORT}
  ProxyUseFdpass yes
  IdentityFile ~/.ssh/%n
  IdentitiesOnly yes
  UserKnownHostsFile ~/.ssh/%n.known_hosts
  HostKeyAlias {HOST_KEY_ALIAS}
  StrictHostKeyChecking yes
  BatchMode yes
  ControlMaster auto
  ControlPersist yes
  ControlPath /tmp/polvo-ssh-%C
  ServerAliveInterval 15
  ForwardAgent no
"
    )
}

/// The secret bytes in a private half, as `pair` writes it.
fn secret_in(file: &[u8]) -> Option<[u8; 32]> {
    let key = STANDARD.decode(str::from_utf8(file).ok()?.lines().nth(1)?);
    key.ok()?.strip_prefix(&PKCS8_ED25519)?.try_into().ok()
}

/// A key as two files of `ssh`: the private and the public half.
fn pair(secret: &[u8; 32]) -> (String, String) {
    let pair = Ed25519KeyPair::from_seed_unchecked(secret).expect("32 bytes are a seed");
    let private = STANDARD.encode([PKCS8_ED25519.as_slice(), secret].concat());
    let mut public = Vec::new();
    for part in [b"ssh-ed25519".as_slice(), pair.public_key().as_ref()] {
        public.extend((part.len() as u32).to_be_bytes());
        public.extend(part);
    }
    (
        format!("-----BEGIN PRIVATE KEY-----\n{private}\n-----END PRIVATE KEY-----\n"),
        format!("ssh-ed25519 {}\n", STANDARD.encode(public)),
    )
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::process::Command;

    use tempfile::TempDir;

    use super::*;

    const HOST: &str = "build.1.arm";

    #[test]
    fn ssh_reads_the_key_and_only_its_owner_can() {
        let home = TempDir::new().unwrap();
        let folder = SshFolder::open(home.path()).unwrap();
        let public = folder.key(HOST).unwrap();
        folder.trust(HOST, "ssh-ed25519 AAAA").unwrap();
        assert_eq!(folder.key(HOST).unwrap(), public);

        let ssh = home.path().join(".ssh");
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&ssh), mode(&ssh.join(HOST))), (0o700, 0o600));
        let mut read = Command::new("ssh-keygen");
        let read = read.arg("-yf").arg(ssh.join(HOST)).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&read.stdout), public, "{read:?}");

        std::fs::remove_file(ssh.join(format!("{HOST}.pub"))).unwrap();
        assert_eq!(folder.key(HOST).unwrap(), public);
        // The public half opens nothing.
        std::fs::remove_file(ssh.join(HOST)).unwrap();
        let second = folder.key(HOST).unwrap();
        assert_ne!(second, public);
        std::fs::write(ssh.join(HOST), "garbled\ngarbled\n").unwrap();
        assert_ne!(folder.key(HOST).unwrap(), second);
        folder.forget(HOST).unwrap();
        let mut left: Vec<_> = std::fs::read_dir(&ssh)
            .unwrap()
            .map(|file| file.unwrap().file_name())
            .collect();
        left.sort();
        assert_eq!(left, ["config", "polvo_arms", "polvo_ssh.py"]);
    }

    #[test]
    fn what_an_agent_has_in_its_ssh_config_stays_and_comes_second() {
        let home = TempDir::new().unwrap();
        let folder = SshFolder::open(home.path()).unwrap();
        let config = home.path().join(".ssh/config");
        std::fs::write(&config, "Host \u{e9} *\n  User me\n").unwrap();
        for _ in 0..2 {
            folder.trust(HOST, "ssh-ed25519 AAAA").unwrap();
            assert_eq!(
                std::fs::read_to_string(&config).unwrap(),
                "Include polvo_arms\nHost \u{e9} *\n  User me\n"
            );
        }
    }

    #[test]
    fn no_link_that_an_agent_left_is_followed() {
        let home = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let ssh = home.path().join(".ssh");
        symlink(outside.path(), &ssh).unwrap();
        assert!(SshFolder::open(home.path()).is_err());
        std::fs::remove_file(&ssh).unwrap();

        let folder = SshFolder::open(home.path()).unwrap();
        let secret = outside.path().join("secret");
        std::fs::write(&secret, "secret").unwrap();
        symlink(&secret, ssh.join("polvo_arms")).unwrap();
        folder.trust(HOST, "ssh-ed25519 AAAA").unwrap();
        for name in ["config", HOST] {
            let _ = std::fs::remove_file(ssh.join(name));
            symlink(&secret, ssh.join(name)).unwrap();
        }
        assert!(folder.trust(HOST, "ssh-ed25519 AAAA").is_err());
        assert!(folder.key(HOST).is_err());
        folder.forget(HOST).unwrap();
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "secret");
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1);
    }
}
