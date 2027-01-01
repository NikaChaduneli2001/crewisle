//! The containers behind the ports that Docker listens on. To macOS they are all one program.

use std::{
    path::PathBuf,
    process::Command,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use serde_json::Value;

use super::names;
use crate::{
    environment,
    error::{AppError, AppResult},
    process,
};

const TIMEOUT: Duration = Duration::from_secs(15);
/// Docker waits 10 seconds for a container to end before it kills it.
const STOP_TIMEOUT: Duration = Duration::from_secs(40);
/// Docker takes two seconds to tell what its containers use.
const PAUSE: Duration = Duration::from_secs(8);

#[derive(Debug, Clone, PartialEq)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub ports: Vec<u16>,
    /// Where its compose file is.
    pub folder: Option<PathBuf>,
    pub started: Option<DateTime<Utc>>,
    pub cpu: Option<f64>,
    pub memory: u64,
}

impl Container {
    /// What runs in it, as far as the name of its image says.
    pub fn known(&self) -> Option<&'static str> {
        let image = self.image.rsplit('/').next()?.split([':', '@']).next()?;
        let program = match image {
            "mysql" => "mysqld",
            "mariadb" => "mariadbd",
            "redis" | "redis-stack" => "redis-server",
            "valkey" => "valkey-server",
            "mongo" => "mongod",
            "rabbitmq" => "beam.smp",
            "postgis" | "pgvector" | "timescaledb" => "postgres",
            other => other,
        };
        names::known([&[program.to_owned()][..]])
    }
}

#[derive(Default)]
struct Known {
    containers: Vec<Container>,
    asked: Option<Instant>,
    is_asking: bool,
}

#[derive(Clone, Default)]
pub struct Docker(Arc<Mutex<Known>>);

/// Whether a program listens for containers: Docker itself, or one of those that stand in for it.
pub fn is_it(line: &str) -> bool {
    let line = line.to_ascii_lowercase();
    ["com.docker.", "orbstack", "/.colima/", "/.lima/", "rancher desktop", "podman"].iter().any(|name| line.contains(name))
}

impl Docker {
    fn known(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Those known from the last time. They are asked for anew meanwhile.
    pub fn containers(&self) -> Vec<Container> {
        let mut known = self.known();
        if !known.is_asking && known.asked.is_none_or(|asked| asked.elapsed() > PAUSE) {
            known.is_asking = true;
            let docker = self.clone();
            thread::spawn(move || {
                docker.ask();
                let mut known = docker.known();
                (known.is_asking, known.asked) = (false, Some(Instant::now()));
            });
        }
        known.containers.clone()
    }

    fn ask(&self) {
        let mut found = running().unwrap_or_default();
        for container in &mut found {
            let before = self.known().containers.iter().find(|it| it.id == container.id).cloned();
            (container.cpu, container.memory) = before.map_or((None, 0), |it| (it.cpu, it.memory));
        }
        self.known().containers.clone_from(&found);
        if found.is_empty() {
            return;
        }
        let Ok(used) = docker(&["stats", "--no-stream", "--no-trunc", "--format", "{{json .}}"], TIMEOUT) else { return };
        add_use(&mut found, &used);
        self.known().containers = found;
    }

    pub fn stop(&self, id: &str) -> AppResult<()> {
        docker(&["stop", id], STOP_TIMEOUT)?;
        self.known().containers.retain(|container| container.id != id);
        Ok(())
    }
}

fn docker(arguments: &[&str], timeout: Duration) -> AppResult<String> {
    let program = environment::find("docker").ok_or_else(|| AppError::Tool("The docker command was not found".into()))?;
    let mut command = Command::new(program);
    command.args(arguments).envs(environment::variables()).env("PATH", environment::path_variable());
    let finished = process::run(command, timeout).map_err(|error| AppError::Tool(format!("docker: {error}")))?;
    if finished.success { Ok(finished.stdout) } else { Err(AppError::Tool(finished.stderr.trim().to_owned())) }
}

fn running() -> AppResult<Vec<Container>> {
    let ids = docker(&["ps", "--quiet", "--no-trunc"], TIMEOUT)?;
    let ids: Vec<&str> = ids.split_whitespace().collect();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(read(&docker(&[&["inspect"], &ids[..]].concat(), TIMEOUT)?)?)
}

/// Reads what `docker inspect` says. Those without a port on this Mac are left out.
fn read(inspected: &str) -> serde_json::Result<Vec<Container>> {
    let all: Vec<Value> = serde_json::from_str(inspected)?;
    Ok(all.iter().filter_map(container).collect())
}

fn container(it: &Value) -> Option<Container> {
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let bound = it["NetworkSettings"]["Ports"].as_object()?.values().filter_map(Value::as_array).flatten();
    let mut ports: Vec<u16> = bound.filter_map(|to| to["HostPort"].as_str()?.parse().ok()).collect();
    ports.sort_unstable();
    ports.dedup();
    let labels = &it["Config"]["Labels"];
    (!ports.is_empty()).then_some(Container {
        id: text(&it["Id"])?,
        name: text(&it["Name"])?.trim_start_matches('/').to_owned(),
        image: text(&it["Config"]["Image"]).unwrap_or_default(),
        ports,
        folder: text(&labels["com.docker.compose.project.working_dir"]).map(PathBuf::from),
        started: it["State"]["StartedAt"].as_str().and_then(|at| at.parse().ok()),
        cpu: None,
        memory: 0,
    })
}

/// Adds what `docker stats` says that they use, one in each line.
fn add_use(containers: &mut [Container], used: &str) {
    for line in used.lines().filter_map(|line| serde_json::from_str::<Value>(line).ok()) {
        let id = line["ID"].as_str().unwrap_or_default();
        let Some(container) = containers.iter_mut().find(|it| !id.is_empty() && it.id.starts_with(id)) else { continue };
        container.cpu = line["CPUPerc"].as_str().and_then(|cpu| cpu.trim_end_matches('%').parse().ok());
        container.memory = line["MemUsage"].as_str().and_then(|it| bytes(it.split(" / ").next()?)).unwrap_or(0);
    }
}

fn bytes(text: &str) -> Option<u64> {
    let unit = text.find(|c: char| c.is_ascii_alphabetic())?;
    let factor: u64 = match &text[unit..] {
        "B" => 1,
        "KiB" | "kB" => 1 << 10,
        "MiB" | "MB" => 1 << 20,
        "GiB" | "GB" => 1 << 30,
        _ => return None,
    };
    Some((text[..unit].trim().parse::<f64>().ok()? * factor as f64) as u64)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_container_is_read_with_its_ports_and_what_it_uses() {
        let inspected = json!([
            {
                "Id": "abcdef123456", "Name": "/shop-db", "State": { "StartedAt": "2026-01-01T10:00:00.5Z" },
                "Config": { "Image": "docker.io/library/postgres:17", "Env": ["POSTGRES_PASSWORD=x"], "Labels": {
                    "com.docker.compose.project.working_dir": "/Users/me/shop" } },
                "NetworkSettings": { "Ports": {
                    "5432/tcp": [{ "HostIp": "0.0.0.0", "HostPort": "5432" }, { "HostIp": "::", "HostPort": "5432" }],
                    "9187/tcp": null } },
            },
            { "Id": "ff", "Name": "/worker", "State": {}, "Config": {}, "NetworkSettings": { "Ports": {} } },
        ]);
        let mut containers = read(&inspected.to_string()).unwrap();
        assert_eq!(containers.len(), 1, "one without a port is on no localhost");
        add_use(&mut containers, r#"{"ID":"abcdef12","CPUPerc":"0.43%","MemUsage":"95.5MiB / 7.66GiB"}"#);
        let found = &containers[0];
        assert_eq!((found.name.as_str(), &found.ports[..], found.known()), ("shop-db", &[5432][..], Some("PostgreSQL")));
        assert_eq!((found.cpu, found.memory), (Some(0.43), 95 * 1024 * 1024 + 512 * 1024));
        assert_eq!(found.folder.as_deref(), Some("/Users/me/shop".as_ref()));
        assert_eq!(found.started.unwrap().to_rfc3339(), "2026-01-01T10:00:00.500+00:00");
        assert_eq!(bytes("1.5GiB"), Some(1_610_612_736));
    }

    #[test]
    fn programs_that_listen_for_containers_are_known() {
        assert!(is_it("/Applications/Docker.app/Contents/MacOS/com.docker.backend run"));
        assert!(is_it("ssh: /Users/me/.colima/_lima/colima/ssh.sock [mux]"));
        assert!(!is_it("node server.js"));
    }
}
