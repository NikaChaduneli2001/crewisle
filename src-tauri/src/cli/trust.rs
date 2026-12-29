//! Claude Code asks once for each folder whether what is in it can be trusted. A folder that Crewisle
//! has just made has nothing in it, so there it answers that itself.

use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::{AppError, AppResult};

const PATIENCE: Duration = Duration::from_secs(2);

/// The lock that Claude Code itself takes before it writes the file: a folder beside it.
struct Lock(PathBuf);

impl Lock {
    fn take(file: &Path) -> AppResult<Self> {
        let lock = file.with_extension("json.lock");
        let end = Instant::now() + PATIENCE;
        loop {
            match fs::create_dir(&lock) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists && Instant::now() < end => {
                    thread::sleep(Duration::from_millis(20));
                }
                Err(error) => return Err(error.into()),
                Ok(()) => return Ok(Self(lock)),
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_dir(&self.0);
    }
}

/// Notes in the account at `home` that `folder` can be trusted, and leaves everything else there as
/// it is. An account that has no such file yet asks for more than that anyway.
pub fn note(home: &Path, folder: &Path) -> AppResult<()> {
    let file = home.join(".claude.json");
    let is_noted = |state: &Value| state["projects"][&*folder.to_string_lossy()]["hasTrustDialogAccepted"] == true;
    let read = || -> AppResult<Option<Value>> {
        match fs::read(&file) {
            Ok(text) => Ok(Some(serde_json::from_slice(&text)?)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    };
    if read()?.is_none_or(|state| is_noted(&state)) {
        return Ok(());
    }
    let _lock = Lock::take(&file)?;
    // Another session may have changed it until now.
    let Some(mut state) = read()? else { return Ok(()) };
    let is_table = |value: &Value| value.is_object() || value.is_null();
    if !state.is_object() || !is_table(&state["projects"]) || !is_table(&state["projects"][&*folder.to_string_lossy()]) {
        return Err(AppError::Invalid(format!("{} is not as expected", file.display())));
    }
    state["projects"][&*folder.to_string_lossy()]["hasTrustDialogAccepted"] = json!(true);
    // It can be a link, which has to stay one.
    let file = fs::canonicalize(&file)?;
    let half = file.with_extension(format!("json.{}", Uuid::new_v4().simple()));
    let write = || -> AppResult<()> {
        OpenOptions::new().create_new(true).write(true).mode(0o600).open(&half)?.write_all(&serde_json::to_vec_pretty(&state)?)?;
        Ok(fs::rename(&half, &file)?)
    };
    write().inspect_err(|_| drop(fs::remove_file(&half)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_new_folder_is_trusted_and_the_rest_stays() {
        let dir = tempfile::tempdir().unwrap();
        let (home, file) = (dir.path(), dir.path().join(".claude.json"));
        let folder = Path::new("/Users/me/Crewisle/Nika's \"plan\"");
        note(home, folder).unwrap();
        assert!(!file.exists(), "a new account is set up by its person");

        let before = json!({ "zeta": 1, "alpha": { "b": 2, "a": 1.5 }, "projects": { "/work": { "hasTrustDialogAccepted": false } } });
        fs::write(&file, before.to_string()).unwrap();
        note(home, folder).unwrap();
        let mut after: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(after["projects"][folder.to_str().unwrap()], json!({ "hasTrustDialogAccepted": true }));
        after["projects"].as_object_mut().unwrap().remove(folder.to_str().unwrap());
        assert_eq!(after, before);
        assert_eq!(fs::read_dir(home).unwrap().count(), 1, "neither the lock nor a half file stays");

        fs::create_dir(home.join(".claude.json.lock")).unwrap();
        note(home, folder).unwrap();
        assert!(note(home, Path::new("/other")).is_err(), "someone else is writing it");
        fs::remove_dir(home.join(".claude.json.lock")).unwrap();
        for odd in ["", "[]", "{\"projects\": []}"] {
            fs::write(&file, odd).unwrap();
            assert!(note(home, folder).is_err());
            assert_eq!(fs::read_to_string(&file).unwrap(), odd, "what is not understood is left alone");
        }
    }
}
