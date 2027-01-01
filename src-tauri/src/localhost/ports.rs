//! Which processes listen on a port of this Mac, and how many are connected to them.

use std::{
    collections::{BTreeMap, HashMap},
    process::Command,
    time::Duration,
};

use crate::{
    error::{AppError, AppResult},
    process,
};

const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Default, PartialEq)]
pub struct Port {
    /// It can be reached from other devices too, as it is not bound to this Mac alone.
    pub is_open: bool,
    pub connections: usize,
}

/// The ports that each process listens on, by its id.
pub type Listeners = HashMap<u32, BTreeMap<u16, Port>>;

/// Those of other users, such as what was started with `sudo`, are not shown to this one.
pub fn listeners() -> AppResult<Listeners> {
    let mut lsof = Command::new("/usr/sbin/lsof");
    lsof.args(["-nP", "-iTCP", "-F", "pnT"]);
    // It also fails when there is nothing to list.
    let listed = process::run(lsof, TIMEOUT).map_err(|error| AppError::Tool(format!("lsof: {error}")))?;
    Ok(read(&listed.stdout))
}

/// Reads one field per line, each after the letter that says which it is.
fn read(listed: &str) -> Listeners {
    let mut listeners = Listeners::new();
    let mut connected: HashMap<(u32, u16), usize> = HashMap::new();
    let (mut pid, mut name) = (0, "");
    for line in listed.lines() {
        match line.split_at_checked(1) {
            Some(("p", id)) => pid = id.parse().unwrap_or(0),
            Some(("n", address)) => name = address,
            Some(("T", "ST=LISTEN")) => {
                if let Some((host, port)) = split(name) {
                    let known = listeners.entry(pid).or_default().entry(port).or_default();
                    known.is_open |= !is_local(host);
                }
            }
            Some(("T", "ST=ESTABLISHED")) => {
                if let Some((_, port)) = name.split_once("->").and_then(|(here, _)| split(here)) {
                    *connected.entry((pid, port)).or_default() += 1;
                }
            }
            _ => {}
        }
    }
    for (pid, ports) in &mut listeners {
        for (port, known) in ports {
            known.connections = connected.get(&(*pid, *port)).copied().unwrap_or(0);
        }
    }
    listeners
}

fn split(address: &str) -> Option<(&str, u16)> {
    let (host, port) = address.rsplit_once(':')?;
    Some((host, port.parse().ok()?))
}

fn is_local(host: &str) -> bool {
    host.starts_with("127.") || host == "[::1]" || host.starts_with("[fe80:1::1")
}

#[cfg(test)]
mod tests {
    use std::net::{TcpListener, TcpStream};

    use super::*;

    #[test]
    fn a_port_is_told_apart_from_what_is_connected_to_it() {
        let listed = "p10\nf3\nn127.0.0.1:3000\nTST=LISTEN\nTQR=0\nf4\nn[::1]:3000\nTST=LISTEN\n\
                      f5\nn127.0.0.1:3000->127.0.0.1:50000\nTST=ESTABLISHED\n\
                      p11\nf3\nn*:5432\nTST=LISTEN\nf4\nn192.168.0.2:50001->1.2.3.4:443\nTST=ESTABLISHED\n\
                      p12\nf3\nn127.0.0.1:50000->127.0.0.1:3000\nTST=ESTABLISHED\n";
        let listeners = read(listed);
        assert_eq!(listeners.len(), 2, "one that is only connected listens to nothing");
        assert_eq!(listeners[&10], BTreeMap::from([(3000, Port { is_open: false, connections: 1 })]));
        assert_eq!(listeners[&11], BTreeMap::from([(5432, Port { is_open: true, connections: 0 })]));
    }

    #[test]
    fn a_port_of_our_own_is_found() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let _client = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _accepted = server.accept().unwrap();
        let listeners = listeners().unwrap();
        assert_eq!(listeners[&std::process::id()][&port], Port { is_open: false, connections: 1 });
    }
}
