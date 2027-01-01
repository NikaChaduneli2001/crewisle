use std::{
    collections::{BTreeMap, HashMap},
    env,
    net::TcpListener,
    os::unix::process::CommandExt,
    path::Path,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use super::{
    docker::Container,
    names, ports,
    ports::Port,
    processes::{Processes, Start},
    rows::{self, Context, Detail, End, Mac, Origin, Place, Row, Stop},
    stop, Point, Seen,
};
use serde_json::Value;

use crate::{
    agents::{process_info, Runtime},
    cli::Provider,
    database::{Database, Db},
    shell::Shells,
};

const ME: u32 = 900;

/// A Mac that is made up, with one process per line: its id, the one that started it, the program, the
/// folder, the arguments after a `|` each, and the variables after another.
fn mac(listed: &[(u32, u32, &str, &str, &[&str], &[&str])], listening: &[(u32, &[u16])]) -> Mac {
    let line = |(pid, parent, program, _, _, _): &(u32, u32, &str, &str, &[&str], &[&str])| {
        format!("{pid} {parent} {} 0:01.00 1024 10:00 {program}\n", if *parent == 0 { 0 } else { 501 })
    };
    let detail = |it: &(u32, u32, &str, &str, &[&str], &[&str])| {
        (it.0, Detail { program: Some(it.2.into()), folder: Some(it.3.into()), start: Start::new(it.4, it.5) })
    };
    Mac {
        listeners: listening
            .iter()
            .map(|(pid, ports)| (*pid, ports.iter().map(|port| (*port, Port::default())).collect::<BTreeMap<_, _>>()))
            .collect(),
        processes: Processes::read(&listed.iter().map(line).collect::<String>(), 501),
        details: listed.iter().map(detail).collect(),
    }
}

fn database() -> Database {
    let db = Database::in_memory();
    db.lock()
        .unwrap()
        .execute_batch(
            "INSERT INTO projects (id, name, path, created_at, updated_at) VALUES ('shop', 'Shop', '/Users/me/shop', '', '');
             INSERT INTO accounts (id, name, config_dir, created_at, updated_at) VALUES ('work', 'Work', '/a', '', '');
             INSERT INTO agents (id, name, project_id, account_id, execution_mode, worktree_path, created_at, updated_at) VALUES
                 ('a', 'Checkout', 'shop', 'work', 'shared', NULL, '', ''),
                 ('b', 'Tests', 'shop', 'work', 'worktree', '/Users/me/trees/b', '', '');
             INSERT INTO agent_sessions (id, agent_id, started_at) VALUES ('s1', 'a', ''), ('s2', 'b', '');
             INSERT INTO tasks (id, project_id, agent_id, title, created_at, updated_at) VALUES
                 ('t1', 'shop', 'a', 'Redesign the checkout', '2020-01-01', ''), ('t2', 'shop', 'a', 'Later', '2999-01-01', '');",
        )
        .unwrap();
    db
}

fn read(mac: &Mac, containers: Vec<Container>) -> Vec<Row> {
    let db = database();
    let context = Context {
        db: &db,
        agents: HashMap::from([(20, "a".into())]),
        shells: HashMap::from([(30, "a".into())]),
        is_connected: &|id| id == "a",
        containers,
        home: Some("/Users/me".into()),
        me: ME,
    };
    rows::all(mac, &context).unwrap()
}

const SHELL: &str = "/bin/zsh";
const NODE: &str = "/opt/homebrew/bin/node";
const VITE: &[&str] = &["node", "/Users/me/shop/node_modules/.bin/vite"];
const CREWISLE: (u32, u32, &str, &str, &[&str], &[&str]) =
    (ME, 1, "/Applications/Crewisle.app/Contents/MacOS/crewisle", "/", &["/Applications/Crewisle.app/Contents/MacOS/crewisle"], &[]);

#[test]
fn a_server_of_an_agent_is_one_entry_with_all_that_it_was_started_by() {
    let url = "CREWISLE_HOOK_URL=http://127.0.0.1:1/hooks/s1";
    let mac = mac(
        &[
            CREWISLE,
            (20, ME, "/Users/me/.local/share/claude/versions/2.1", "/Users/me/shop", &["claude"], &[]),
            (21, 20, SHELL, "/Users/me/shop", &["/bin/zsh", "-c", "npm run dev"], &[url]),
            (22, 21, NODE, "/Users/me/shop", &["npm run dev"], &[url]),
            (23, 22, NODE, "/Users/me/shop/apps/web", VITE, &[url]),
            (24, 23, "/Users/me/shop/node_modules/esbuild", "/Users/me/shop", &["esbuild"], &[url]),
        ],
        &[(23, &[24678, 3000, 9229]), (ME, &[49152])],
    );
    let rows = read(&mac, Vec::new());
    let web = &rows[0];
    let server = &web.server;
    assert_eq!((server.name.as_str(), server.command.as_str(), server.program.as_deref()), ("Vite", "npm run dev", Some("vite")));
    assert_eq!(server.ports, [3000, 24678, 9229], "the port of the debugger is not the one that matters");
    assert_eq!(server.place, Place::Project { id: "shop".into(), name: "Shop".into() });
    assert_eq!((server.inner.as_deref(), server.folder.as_deref()), (Some("apps/web"), Some("~/shop/apps/web")));
    assert_eq!(web.members, [21, 22, 23, 24], "but not the agent");
    assert_eq!((server.stop, server.opens), (Stop::Now, true));
    let Origin::Agent { id, name, provider, task, is_left } = &server.origin else { panic!("{:?}", server.origin) };
    assert_eq!((id.as_deref(), name.as_str(), *provider, *is_left), (Some("a"), "Checkout", Some(Provider::Claude), false));
    assert_eq!(task.as_deref(), Some("Redesign the checkout"), "the one that it worked on then");

    let own = &rows[1].server;
    assert_eq!((own.name.as_str(), &own.origin, own.stop), ("Crewisle", &Origin::Crewisle, Stop::Never));
    assert_eq!(rows[1].members, [ME], "and nothing of its agents");
}

#[test]
fn what_an_agent_left_running_is_still_known_as_its_own() {
    let of = |session: &str| format!("CREWISLE_HOOK_URL=http://127.0.0.1:1/hooks/{session}");
    let (known, gone) = (of("s2"), of("nobody"));
    let mac = mac(
        &[
            (40, 1, NODE, "/Users/me/trees/b/web", &["node", "/x/node_modules/.bin/storybook", "dev"], &[&known]),
            (41, 1, NODE, "/Users/me/shop", &["node", "server.js"], &[&gone]),
        ],
        &[(40, &[6006]), (41, &[8000])],
    );
    let rows = read(&mac, Vec::new());
    let origin = |at: usize| match &rows[at].server.origin {
        Origin::Agent { id, name, is_left, .. } => (id.clone(), name.clone(), *is_left),
        other => panic!("{other:?}"),
    };
    assert_eq!(origin(0), (Some("b".into()), "Tests".into(), true));
    assert_eq!(rows[0].server.command, "storybook dev");
    assert!(matches!(&rows[0].server.place, Place::Project { name, .. } if name == "Shop"), "its worktree is a part of the project");
    assert_eq!(origin(1), (None, "An agent that was removed".into(), true));
}

#[test]
fn two_servers_of_one_command_are_ended_apart() {
    let mac = mac(
        &[
            CREWISLE,
            (30, ME, SHELL, "/Users/me/shop", &["-zsh"], &["TERM_PROGRAM=Crewisle"]),
            (31, 30, NODE, "/Users/me/shop", &["npm run dev"], &[]),
            (32, 31, NODE, "/Users/me/shop/web", &["npm run web"], &[]),
            (33, 32, NODE, "/Users/me/shop/web", VITE, &[]),
            (34, 31, NODE, "/Users/me/shop/api", &["node", "/x/node_modules/.bin/nest", "start"], &[]),
            (35, 34, NODE, "/Users/me/shop/api", &["node", "dist/main"], &[]),
            // It listens by itself too, but came with the one above.
            (36, 35, "/x/worker", "/Users/me/shop/api", &["worker"], &[]),
        ],
        &[(33, &[3000]), (35, &[4000]), (36, &[50000])],
    );
    let rows = read(&mac, Vec::new());
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].server.name.as_str(), &rows[0].members[..]), ("Vite", &[32, 33][..]));
    assert_eq!((rows[1].server.name.as_str(), &rows[1].members[..]), ("NestJS", &[34, 35, 36][..]));
    assert_eq!(rows[1].server.ports, [4000, 50000]);
    assert_eq!(rows[0].server.origin, Origin::Terminal { agent_id: Some("a".into()) });
    assert_eq!(rows[0].server.stop, Stop::Now);
}

#[test]
fn what_was_started_elsewhere_is_there_too_and_says_from_where() {
    const CODE: &str = "/Applications/Visual Studio Code.app/Contents/MacOS/Code";
    const HELPER: &str = "/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper";
    let mac = mac(
        &[
            (50, 1, CODE, "/", &[CODE], &[]),
            (51, 50, HELPER, "/", &[HELPER], &[]),
            (52, 51, SHELL, "/Users/me/blog", &["/bin/zsh", "-l"], &[]),
            (53, 52, "/opt/homebrew/bin/hugo", "/Users/me/blog", &["hugo", "server"], &[]),
            (54, 52, "/Users/me/.local/bin/claude", "/Users/me/blog", &["claude", "--settings", "{}"], &[]),
            (55, 54, "/usr/bin/python3", "/Users/me/blog", &["python3", "-m", "http.server"], &["CLAUDECODE=1"]),
            (60, 1, "/opt/homebrew/bin/postgres", "/opt/homebrew/var", &["/opt/homebrew/bin/postgres"], &["XPC_SERVICE_NAME=homebrew.mxcl.postgresql@17"]),
            (61, 1, NODE, "/Users/me", &["node", "old.js"], &["TERM_PROGRAM=iTerm.app", "XPC_SERVICE_NAME=0"]),
            (62, 1, "/usr/libexec/rapportd", "/", &["/usr/libexec/rapportd"], &[]),
            (63, 1, NODE, "/", &["node", "/srv/thing.js"], &[]),
            (70, 1, "/opt/homebrew/bin/nvim", "/Users/me/blog", &["nvim"], &[]),
            (71, 70, "/usr/bin/ruby", "/Users/me/blog", &["ruby", "app.rb"], &[]),
        ],
        &[(51, &[40000]), (50, &[40001]), (53, &[1313]), (54, &[41000]), (55, &[8000]), (60, &[5432]), (61, &[7000]), (62, &[64000]), (63, &[9000]), (71, &[4567])],
    );
    let rows = read(&mac, Vec::new());
    let of = |port: u16| rows.iter().find(|row| row.server.ports.contains(&port)).unwrap();
    let code = || "VS Code".to_owned();
    assert_eq!(rows.len(), 9);

    assert_eq!(of(40000).server.ports, [40000, 40001], "all of an app is one entry");
    assert_eq!((of(40000).server.name.as_str(), of(40000).server.stop, &of(40000).end), ("VS Code", Stop::Quit, &End::App(50)));
    assert_eq!(of(1313).server.origin, Origin::App { name: code(), is_over: false });
    assert_eq!(of(1313).server.place, Place::Folder { name: "~/blog".into() });
    assert_eq!((of(1313).server.stop, &of(1313).members[..]), (Stop::Ask, &[53][..]));
    assert_eq!((of(41000).server.name.as_str(), of(41000).server.command.as_str()), ("Claude Code", "claude"));
    assert_eq!(of(8000).server.origin, Origin::Tool { provider: Provider::Claude, app: Some(code()) });
    assert_eq!(of(5432).server.origin, Origin::Service { name: "Homebrew (postgresql@17)".into() });
    assert_eq!((of(5432).server.stop, &of(5432).server.place), (Stop::Service, &Place::Programs));
    assert_eq!(of(7000).server.origin, Origin::App { name: "iTerm".into(), is_over: true });
    assert_eq!((&of(64000).server.place, of(64000).server.stop), (&Place::System, Stop::Never));
    assert_eq!(of(9000).server.origin, Origin::Unknown);
    assert_eq!(of(4567).members, [71], "an editor that it was started from goes on");
}

#[test]
fn containers_stand_for_the_ports_of_docker() {
    const DOCKER: &str = "/Applications/Docker.app/Contents/MacOS/com.docker.backend";
    let mac = mac(&[(80, 1, DOCKER, "/", &[DOCKER], &[])], &[(80, &[5432, 8080])]);
    assert!(mac.has_docker());
    let container = Container {
        id: "c".into(),
        name: "shop-db".into(),
        image: "postgres:17".into(),
        ports: vec![5432],
        folder: Some("/Users/me/shop".into()),
        started: None,
        cpu: Some(0.4),
        memory: 96,
    };
    let rows = read(&mac, vec![container]);
    let shown: Vec<_> = rows.iter().map(|row| (row.server.name.as_str(), &row.server.ports[..], row.server.stop)).collect();
    assert_eq!(shown, [("PostgreSQL", &[5432][..], Stop::Container), ("Docker Desktop", &[8080][..], Stop::Quit)]);
    assert!(matches!(&rows[0].server.place, Place::Project { name, .. } if name == "Shop"));
    assert!(!rows[0].server.opens, "a browser has nothing to show for a database");
}

#[test]
fn use_is_measured_from_one_look_to_the_next() {
    let at = |used: &str| {
        let listed = format!("40 1 501 0:0{used} 1024 10:00 node\n41 40 501 0:01.00 1024 00:01 new\n");
        let mut mac = mac(&[(40, 1, NODE, "/Users/me/shop", &["node", "server.js"], &[])], &[(40, &[3000])]);
        mac.processes = Processes::read(&listed, 501);
        mac
    };
    let (mut seen, begin) = (Seen::default(), Instant::now());
    let first = at("1.00");
    seen.update(read(&first, Vec::new()), &first, begin, 0);
    assert_eq!((seen.rows[0].server.cpu, seen.rows[0].server.curve.len()), (None, 0), "once tells nothing");
    seen.used.remove(&41);
    let second = at("2.00");
    seen.update(read(&second, Vec::new()), &second, begin + Duration::from_secs(4), 4_000);
    assert_eq!(seen.rows[0].server.cpu, Some(50.0), "one second of its own and one of what it has just started");
    assert_eq!(seen.rows[0].server.curve.len(), 1);
}

#[test]
fn a_curve_keeps_its_points_apart_and_forgets_old_ones() {
    let mut curve = std::collections::VecDeque::new();
    for second in 0..=60 {
        super::add(&mut curve, Point { at: second * 1000, cpu: 1.0, memory: 1 });
    }
    assert_eq!(curve.iter().map(|point| point.at / 1000).collect::<Vec<_>>(), [0, 10, 20, 30, 40, 50, 60]);
    super::add(&mut curve, Point { at: super::KEPT + 30_000, cpu: 1.0, memory: 1 });
    assert_eq!(curve.front().unwrap().at, 30_000);
}

fn start(script: &str) -> (Child, Vec<(u32, String)>) {
    let child = Command::new("/bin/sh").args(["-c", script]).process_group(0).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    std::thread::sleep(Duration::from_millis(400));
    let all = Processes::now().unwrap().branch(child.id(), |_| false);
    (child, all.into_iter().filter_map(|pid| Some((pid, process_info::started_at(pid)?))).collect())
}

#[test]
fn a_command_ends_with_all_that_it_has_started() {
    let (mut child, all) = start("sleep 60 & sleep 60; true");
    assert_eq!(all.len(), 3);
    // Who started it has to take note of its end, or it stays in the list.
    let waiting = std::thread::spawn(move || child.wait().unwrap());
    stop::end(&all).unwrap();
    assert!(!waiting.join().unwrap().success());
    assert!(all.iter().all(|(pid, start)| process_info::started_at(*pid).as_ref() != Some(start)));
}

#[test]
fn one_that_does_not_listen_is_ended_by_force_but_never_another() {
    let (mut child, all) = start("trap '' TERM; while true; do sleep 0.1; done");
    let other = vec![(all[0].0, "1".to_owned())];
    stop::end(&other).unwrap();
    assert!(child.try_wait().unwrap().is_none(), "its id alone is not enough");
    let waiting = std::thread::spawn(move || child.wait().unwrap());
    stop::end(&all[..1]).unwrap();
    assert!(!waiting.join().unwrap().success());
}

#[test]
fn a_real_server_is_found_with_its_folder_and_its_end() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap();
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut child = Command::new("/usr/bin/nc").args(["-l", "127.0.0.1", &port.to_string()]).current_dir(&folder).spawn().unwrap();
    let limit = Instant::now() + Duration::from_secs(10);
    while !ports::listeners().unwrap().contains_key(&child.id()) {
        assert!(Instant::now() < limit, "it listens");
        std::thread::sleep(Duration::from_millis(50));
    }
    let (db, mac) = (Database::in_memory(), Mac::now().unwrap());
    let context = Context {
        db: &db,
        agents: HashMap::new(),
        shells: HashMap::new(),
        is_connected: &|_| false,
        containers: Vec::new(),
        home: folder.parent().map(Path::to_path_buf),
        me: std::process::id(),
    };
    let rows = rows::all(&mac, &context).unwrap();
    let found = rows.iter().find(|row| row.server.pid == Some(child.id())).unwrap();
    assert_eq!((found.server.name.as_str(), &found.server.ports[..]), ("nc", &[port][..]));
    let End::Processes(all) = &found.end else { panic!("{:?}", found.end) };
    assert_eq!(all.len(), 1);
    let waiting = std::thread::spawn(move || child.wait().unwrap());
    stop::end(all).unwrap();
    waiting.join().unwrap();
}

/// What the window is told of the one at a port, if there is one, and a way to end it.
pub fn at(port: u16, db: &Db, runtime: &Runtime) -> Option<(Value, impl FnOnce())> {
    let rows = super::read(&Mac::now().unwrap(), db, runtime, &Shells::default(), Vec::new()).unwrap();
    let row = rows.into_iter().find(|row| row.server.ports.contains(&port))?;
    let shown = serde_json::to_value(&row.server).unwrap();
    Some((shown, move || {
        let End::Processes(all) = &row.end else { panic!("{:?}", row.end) };
        stop::end(all).unwrap();
    }))
}

pub fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

pub const SERVER: &str = "require('http').createServer((_, out) => out.end('hi')).listen(process.argv[2], '127.0.0.1')";

/// macOS starts a service again when its process ends, so that is not enough.
#[test]
#[ignore = "it hands macOS a service for a moment"]
fn a_service_is_ended_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let (script, list, port) = (dir.path().join("server.js"), dir.path().join("made.up.plist"), free_port());
    let label = format!("homebrew.mxcl.made-up-{port}");
    std::fs::write(&script, SERVER).unwrap();
    let node = crate::environment::find("node").unwrap();
    let arguments = [node.to_str().unwrap(), script.to_str().unwrap(), &port.to_string()].map(|it| format!("<string>{it}</string>")).concat();
    std::fs::write(
        &list,
        format!(
            "<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Label</key><string>{label}</string><key>KeepAlive</key><true/>\
             <key>RunAtLoad</key><true/><key>ProgramArguments</key><array>{arguments}</array></dict></plist>"
        ),
    )
    .unwrap();
    // SAFETY: it only returns a number.
    let domain = format!("gui/{}", unsafe { libc::getuid() });
    assert!(Command::new("/bin/launchctl").args(["bootstrap", &domain]).arg(&list).status().unwrap().success());
    let found = || read(&Mac::now().unwrap(), Vec::new()).into_iter().find(|row| row.server.ports.contains(&port));
    let limit = Instant::now() + Duration::from_secs(10);
    let row = loop {
        match found() {
            Some(row) => break row,
            None if Instant::now() > limit => break assert_gone(&domain, &label),
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };
    let ended = stop::stop_service(&label);
    assert_eq!(row.server.origin, Origin::Service { name: format!("Homebrew (made-up-{port})") });
    assert_eq!((row.server.stop, row.end), (Stop::Service, End::Service(label)));
    ended.unwrap();
    std::thread::sleep(Duration::from_secs(1));
    assert!(found().is_none(), "it is not started again");
}

/// Leaves no service behind.
fn assert_gone(domain: &str, label: &str) -> Row {
    let _ = Command::new("/bin/launchctl").args(["bootout", &format!("{domain}/{label}")]).status();
    panic!("the service did not listen");
}

/// Shows what listens on this Mac. `cargo test -- --ignored --nocapture what_listens_here`
#[test]
#[ignore = "it depends on what runs on this Mac"]
fn what_listens_here() {
    let db = Database::in_memory();
    let begun = Instant::now();
    let mac = Mac::now().unwrap();
    let context = Context {
        db: &db,
        agents: HashMap::new(),
        shells: HashMap::new(),
        is_connected: &|_| false,
        containers: Vec::new(),
        home: env::home_dir(),
        me: std::process::id(),
    };
    let rows = rows::all(&mac, &context).unwrap();
    println!("{} in {:?}", rows.len(), begun.elapsed());
    for Row { server, members, .. } in &rows {
        println!(
            "{:?} {} | {} | {:?} | {:?} | {:?} | {} MB, {} processes, {:?}, data: {}",
            server.ports, server.name, server.command, server.program, server.place, server.origin,
            server.memory >> 20, members.len(), server.stop, names::is_database(&server.name),
        );
    }
}
