use std::{fs, path::{Path, PathBuf}};

use tempfile::TempDir;

use crate::{
    agents::{self, Agent},
    changes::Snapshots,
    database::Database,
    projects::git,
};

pub struct World {
    pub snapshots: Snapshots,
    pub agent: Agent,
    pub folder: PathBuf,
    pub dir: TempDir,
}

pub fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap().join("Ana's project");
    fs::create_dir(&folder).unwrap();
    let db = Database::in_memory();
    let sql = format!(
        "INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES ('a', 'A', '/a', '', '');
         INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('p', 'P', '{}', '', '');
         INSERT INTO agents (id, name, project_id, account_id, execution_mode, status, created_at, updated_at)
             VALUES ('x', 'X', 'p', 'a', 'shared', 'idle', '', '');",
        folder.to_string_lossy().replace('\'', "''")
    );
    db.lock().unwrap().execute_batch(&sql).unwrap();
    let (agent, _) = agents::place(&db, "x").unwrap();
    let it = World { snapshots: Snapshots::new(dir.path().join("snapshots")), agent, folder, dir };
    it.git(&["init", "-b", "main"]);
    for (key, value) in [("user.name", "Test"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
        it.git(&["config", key, value]);
    }
    it
}

impl World {
    pub fn git(&self, arguments: &[&str]) -> String {
        git::run(&self.folder, arguments).unwrap()
    }

    pub fn write(&self, path: &str, text: impl AsRef<[u8]>) {
        let path = self.folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.folder.join(path)).unwrap()
    }

    pub fn commit(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-m", message]);
    }

    /// Another repository that this one pushes to.
    pub fn remote(&self) -> PathBuf {
        let remote = self.dir.path().join("remote.git");
        let name: &str = &remote.to_string_lossy();
        self.git(&["init", "--bare", "-b", "main", name]);
        self.git(&["remote", "add", "origin", name]);
        remote
    }

    pub fn has(&self, path: &str) -> bool {
        Path::new(&self.folder).join(path).exists()
    }
}
