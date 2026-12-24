//! What Crewisle prints about its own problems. An app opened from Finder prints to nowhere, so
//! it then goes to a file that can be looked at afterwards.

use std::{
    fs::{self, OpenOptions},
    io,
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::Path,
};

const LIMIT: u64 = 1024 * 1024;

/// Sends what is printed as an error to `path`, unless someone reads it already.
pub fn start(path: &Path) {
    if goes_nowhere() {
        if let Ok(file) = open(path) {
            // SAFETY: both are open files of this process. The second keeps its own copy.
            unsafe { libc::dup2(file.as_raw_fd(), libc::STDERR_FILENO) };
            eprintln!("--- Crewisle {} opened at {}", env!("CARGO_PKG_VERSION"), crate::database::now());
        }
    }
}

fn goes_nowhere() -> bool {
    let device = |path: &str| fs::metadata(path).map(|meta| meta.rdev());
    match (device("/dev/fd/2"), device("/dev/null")) {
        (Ok(ours), Ok(nowhere)) => ours == nowhere,
        _ => true,
    }
}

/// Starts over when the file has grown too long.
fn open(path: &Path) -> io::Result<fs::File> {
    let is_long = fs::metadata(path).is_ok_and(|meta| meta.len() > LIMIT);
    if is_long {
        fs::remove_file(path)?;
    }
    OpenOptions::new().create(true).append(true).mode(0o600).open(path)
}

#[cfg(test)]
mod tests {
    use std::{io::Write, os::unix::fs::PermissionsExt};

    use super::*;

    #[test]
    fn the_file_goes_on_until_it_is_too_long() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("crewisle.log");
        for text in ["one\n", "two\n"] {
            open(&path).unwrap().write_all(text.as_bytes()).unwrap();
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        fs::write(&path, vec![b'x'; LIMIT as usize + 1]).unwrap();
        assert_eq!(open(&path).unwrap().metadata().unwrap().len(), 0);
    }
}
