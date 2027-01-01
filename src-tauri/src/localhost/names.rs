//! What to call a program and the command that it was started with.

use std::path::{Path, PathBuf};

use crate::{memory::clip, redact::redact};

/// In letters.
const MAX_COMMAND: usize = 160;

/// Programs that run others, which are the ones to name.
const RUNNERS: [&str; 9] = ["node", "python", "ruby", "php", "bun", "deno", "perl", "java", "electron"];

const SHELLS: [&str; 8] = ["sh", "bash", "zsh", "dash", "fish", "ksh", "nu", "tcsh"];

/// How those are called that people know by another name than that of their program.
const KNOWN: [(&str, &str); 52] = [
    ("vite", "Vite"), ("next", "Next.js"), ("next-server", "Next.js"), ("nuxt", "Nuxt"), ("nuxi", "Nuxt"),
    ("astro", "Astro"), ("storybook", "Storybook"), ("start-storybook", "Storybook"), ("nest", "NestJS"),
    ("ng", "Angular"), ("webpack", "webpack"), ("webpack-dev-server", "webpack"), ("react-scripts", "React"),
    ("react-router", "React Router"), ("remix", "Remix"), ("gatsby", "Gatsby"), ("expo", "Expo"), ("metro", "Metro"),
    ("parcel", "Parcel"), ("wrangler", "Wrangler"), ("workerd", "Wrangler"), ("serve", "serve"), ("hugo", "Hugo"),
    ("jekyll", "Jekyll"), ("rails", "Rails"), ("puma", "Puma"), ("flask", "Flask"), ("uvicorn", "Uvicorn"),
    ("gunicorn", "Gunicorn"), ("manage.py", "Django"), ("artisan", "Laravel"), ("http.server", "Python server"),
    ("jupyter-lab", "Jupyter"), ("jupyter-notebook", "Jupyter"), ("nginx", "nginx"), ("caddy", "Caddy"),
    ("httpd", "Apache"), ("ollama", "Ollama"), ("postgres", "PostgreSQL"), ("postmaster", "PostgreSQL"),
    ("mysqld", "MySQL"), ("mariadbd", "MariaDB"), ("redis-server", "Redis"), ("valkey-server", "Valkey"),
    ("mongod", "MongoDB"), ("memcached", "Memcached"), ("beam.smp", "RabbitMQ"), ("minio", "MinIO"),
    ("clickhouse-server", "ClickHouse"), ("cockroach", "CockroachDB"), ("ssh", "SSH tunnel"), ("kubectl", "kubectl"),
];

/// They hold data, and ending them in the middle of their work could harm it.
const DATABASES: [&str; 12] = [
    "PostgreSQL", "MySQL", "MariaDB", "Redis", "Valkey", "MongoDB", "Memcached", "RabbitMQ", "MinIO", "ClickHouse",
    "CockroachDB", "Elasticsearch",
];

pub fn is_database(name: &str) -> bool {
    DATABASES.contains(&name)
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The name of the program without its folder, its version and the mark of a login shell.
pub fn program(arguments: &[String]) -> &str {
    let first = arguments.first().map_or("", String::as_str);
    // A title has more words, of which the first names it. A path can have spaces too.
    let name = if first.starts_with('/') { last(first) } else { last(first.split(' ').next().unwrap_or_default()) };
    name.trim_start_matches('-')
}

pub fn is_runner(arguments: &[String]) -> bool {
    let name = program(arguments).trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').to_ascii_lowercase();
    RUNNERS.contains(&name.as_str())
}

/// What a runner was given to run, and where that is among the arguments.
fn script(arguments: &[String]) -> Option<(usize, &str)> {
    if !is_runner(arguments) {
        return None;
    }
    let module = arguments.iter().position(|it| it == "-m").map(|at| at + 1);
    let at = module.or_else(|| (1..arguments.len()).find(|at| !arguments[*at].starts_with('-')))?;
    Some((at, arguments.get(at)?))
}

pub fn is_shell(arguments: &[String]) -> bool {
    SHELLS.contains(&program(arguments))
}

/// A shell in which someone types, and not one that runs a command and ends.
pub fn is_prompt(arguments: &[String]) -> bool {
    let is_option = |it: &String| it.starts_with('-') && (it.starts_with("--") || !it.contains('c'));
    is_shell(arguments) && arguments.iter().skip(1).all(is_option)
}

/// The name of an installed tool is that of its file, but for the ending.
fn tool_name(path: &str) -> &str {
    let name = last(path);
    if path.contains("/node_modules/") || path.contains("/bin/") {
        return [".js", ".mjs", ".cjs"].iter().find_map(|ending| name.strip_suffix(ending)).unwrap_or(name);
    }
    name
}

/// What people call the program of any of these commands, of which the first one counts most.
pub fn known<'a>(commands: impl IntoIterator<Item = &'a [String]>) -> Option<&'static str> {
    commands.into_iter().find_map(|arguments| {
        let named = [Some(program(arguments)), script(arguments).map(|(_, script)| tool_name(script))];
        let title = arguments.first().filter(|first| first.contains(' ') && !first.starts_with('/'));
        let words = title.into_iter().flat_map(|title| title.split(' ')).take(2);
        named.into_iter().flatten().chain(words).find_map(|name| Some(KNOWN.iter().find(|(it, _)| *it == name)?.1))
    })
}

/// A name for what is not known by one: the script that it runs, or else the program.
pub fn plain(arguments: &[String], path: Option<&Path>) -> String {
    let name = script(arguments).map_or_else(|| program(arguments), |(_, script)| tool_name(script));
    let file = || path.and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned());
    if name.is_empty() { file().unwrap_or_else(|| "Unknown".into()) } else { name.to_owned() }
}

/// The command as people would write it: without the folders of tools, and with other paths from
/// the folder that it runs in.
pub fn command(arguments: &[String], folder: Option<&Path>, home: Option<&Path>) -> String {
    let Some(first) = arguments.first() else { return String::new() };
    let shorten = |path: &str| {
        let from = |base: Option<&Path>| Some(Path::new(path).strip_prefix(base?).ok()?.display().to_string());
        from(folder).filter(|it| !it.is_empty()).or_else(|| Some(format!("~/{}", from(home)?))).unwrap_or_else(|| path.into())
    };
    let run = script(arguments).filter(|(_, path)| path.contains("/node_modules/") || path.contains("/bin/"));
    let (mut words, rest) = match run {
        Some((at, path)) => (vec![tool_name(path).to_owned()], at + 1),
        None => (vec![if first.starts_with('/') { last(first) } else { first }.trim_start_matches('-').to_owned()], 1),
    };
    words.extend(arguments[rest..].iter().map(|word| if word.starts_with('/') { shorten(word) } else { word.clone() }));
    clip(&redact(&words.join(" ")), MAX_COMMAND)
}

/// The app that a program belongs to, which can lie deep inside of it. Python comes as an app
/// too, in which everything runs that is written in it.
pub fn app(path: &Path) -> Option<PathBuf> {
    let text = path.to_str()?;
    if text.contains("/Python.framework/") || text.contains("/Python3.framework/") {
        return None;
    }
    let end = text.find(".app/")? + ".app".len();
    Some(PathBuf::from(&text[..end]))
}

pub fn app_name(app: &Path) -> String {
    let name = app.file_stem().unwrap_or_default().to_string_lossy();
    match &*name {
        "Visual Studio Code" => "VS Code".into(),
        "Docker" => "Docker Desktop".into(),
        // Many wonder who has port 5000.
        "ControlCenter" => "AirPlay Receiver".into(),
        _ => name.into_owned(),
    }
}

/// The app that a terminal says it belongs to.
pub fn terminal(named: &str) -> String {
    match named {
        "Apple_Terminal" => "Terminal",
        "vscode" => "VS Code",
        "WarpTerminal" => "Warp",
        "ghostty" => "Ghostty",
        "zed" => "Zed",
        other => other.strip_suffix(".app").unwrap_or(other),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_owned).collect()
    }

    fn title(line: &str) -> Vec<String> {
        vec![line.to_owned()]
    }

    #[test]
    fn a_command_reads_as_it_was_written() {
        let (folder, home) = (Path::new("/Users/me/shop/web"), Path::new("/Users/me"));
        let read = |line: &str| command(&words(line), Some(folder), Some(home));
        assert_eq!(read("node /Users/me/shop/node_modules/.bin/vite --port 3000"), "vite --port 3000");
        assert_eq!(read("/opt/homebrew/bin/node /opt/homebrew/bin/pnpm dev"), "pnpm dev");
        assert_eq!(read("node /Users/me/shop/web/dist/main.js"), "node dist/main.js");
        assert_eq!(read("python3 -m http.server 8000"), "python3 -m http.server 8000");
        assert_eq!(read("/opt/homebrew/opt/postgresql@17/bin/postgres -D /Users/me/data"), "postgres -D ~/data");
        assert_eq!(command(&title("npm run dev"), None, None), "npm run dev");
        assert_eq!(read("server --password=hunter2hunter2"), "server --password=[hidden]");
        assert_eq!(command(&[], None, None), "");
    }

    #[test]
    fn a_program_has_the_name_that_people_know() {
        let name = |arguments: Vec<String>| known([&arguments[..]]);
        assert_eq!(name(words("node /shop/node_modules/.bin/vite")), Some("Vite"));
        assert_eq!(name(words("node /shop/node_modules/vite/bin/vite.js")), Some("Vite"));
        assert_eq!(name(title("next-server (v15.1.2)")), Some("Next.js"));
        assert_eq!(name(words("/usr/bin/python3 -m http.server 8000")), Some("Python server"));
        assert_eq!(name(words("Python manage.py runserver")), Some("Django"));
        assert_eq!(name(words("/opt/homebrew/bin/postgres -D /data")), Some("PostgreSQL"));
        assert_eq!(name(words("node dist/main.js")), None);
        assert_eq!(known([&words("node dist/main.js")[..], &words("node /a/node_modules/.bin/nest start")[..]]), Some("NestJS"));
        assert_eq!(plain(&words("node dist/main.js"), None), "main.js");
        assert_eq!(plain(&words("/opt/bin/thing -x"), None), "thing");
        assert_eq!(plain(&[], Some(Path::new("/opt/bin/thing"))), "thing");
        assert!(KNOWN.iter().filter(|(_, name)| is_database(name)).count() > 8);
    }

    #[test]
    fn a_shell_that_waits_for_typing_is_told_from_one_that_runs_a_command() {
        for prompt in ["-zsh", "/bin/zsh -l", "bash --login -i", "zsh -f -i"] {
            assert!(is_prompt(&words(prompt)), "{prompt}");
        }
        for other in ["/bin/zsh -c ls", "sh -lc ls", "bash build.sh", "node"] {
            assert!(!is_prompt(&words(other)), "{other}");
        }
        assert!(is_shell(&words("bash build.sh")));
    }

    #[test]
    fn an_app_is_found_from_what_runs_inside_of_it() {
        let of = |path: &str| app(Path::new(path)).map(|app| app_name(&app));
        let helper = "/Applications/Visual Studio Code.app/Contents/Frameworks/Code Helper.app/Contents/MacOS/Code Helper";
        assert_eq!(of(helper).unwrap(), "VS Code");
        assert_eq!(of("/Applications/Docker.app/Contents/MacOS/com.docker.backend").unwrap(), "Docker Desktop");
        let python = "/opt/homebrew/Python.framework/Versions/3.13/Resources/Python.app/Contents/MacOS/Python";
        assert_eq!(of(python), None);
        assert_eq!(of("/opt/homebrew/bin/node"), None);
        assert_eq!(terminal("iTerm.app"), "iTerm");
    }
}
