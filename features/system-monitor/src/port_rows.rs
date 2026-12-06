//! The ports the user's programs listen on, one row per server as the ports list shows it.

use crate::application_rows::{Feedback, FeedbackKind, feedback_for};
use crate::{ActionReport, Exposure, ListeningSocket, ProcessKey, Transport};
use std::net::IpAddr;

/// One port as the ports list shows it. A server bound on both IPv4 and IPv6 is one row: the
/// same program answering on the same port, listed twice, reads as two servers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PortRow {
    pub key: String,
    pub port: u16,
    pub transport: &'static str,
    pub address: String,
    /// `everywhere`, `local` or `interface`.
    pub exposure: &'static str,
    pub exposure_text: String,
    pub name: String,
    pub icon: String,
    /// The lowest pid holding the socket, 0 when none of the user's processes does.
    pub pid: u32,
    pub holders: Vec<ProcessKey>,
    /// What Open in browser opens, TCP only, with a wildcard address read as this machine.
    pub url: String,
    /// False for a socket handed in by a socket-activating manager, which no process of the
    /// user's holds and so nothing here can end.
    pub endable: bool,
    pub confirm_text: String,
    /// False once an action closed it, until the next refresh drops the row.
    pub open: bool,
    pub feedback: Option<Feedback>,
}

fn exposure_rank(exposure: Exposure) -> u8 {
    match exposure {
        Exposure::Everywhere => 2,
        Exposure::Interface => 1,
        Exposure::Loopback => 0,
    }
}

fn unmapped(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 => v4,
    }
}

pub fn browser_url(address: IpAddr, port: u16) -> String {
    match unmapped(address) {
        address if address.is_unspecified() => format!("http://localhost:{port}"),
        IpAddr::V6(v6) => format!("http://[{v6}]:{port}"),
        IpAddr::V4(v4) => format!("http://{v4}:{port}"),
    }
}

fn url_for(socket: &ListeningSocket) -> String {
    match socket.transport {
        Transport::Tcp => browser_url(socket.address, socket.port),
        Transport::Udp => String::new(),
    }
}

pub fn port_rows(sockets: &[ListeningSocket]) -> Vec<PortRow> {
    let mut rows: Vec<(PortRow, Exposure)> = Vec::new();
    for socket in sockets {
        let mut holders: Vec<ProcessKey> = socket.holders.iter().map(|holder| holder.key).collect();
        holders.sort();
        let transport = match socket.transport {
            Transport::Tcp => "TCP",
            Transport::Udp => "UDP",
        };
        let pids: Vec<String> = holders.iter().map(|key| key.pid.to_string()).collect();
        let key = format!("{}:{}:{}", transport.to_ascii_lowercase(), socket.port, pids.join(","));
        if let Some((row, widest)) = rows.iter_mut().find(|(row, _)| row.key == key) {
            if exposure_rank(socket.exposure) > exposure_rank(*widest) {
                *widest = socket.exposure;
                row.address = unmapped(socket.address).to_string();
                row.url = url_for(socket);
            }
            continue;
        }
        let first = socket.holders.iter().min_by_key(|holder| holder.key.pid);
        let name = first.map_or_else(|| "Started by the system".to_owned(), |h| h.name.clone());
        rows.push((
            PortRow {
                key,
                port: socket.port,
                transport,
                address: unmapped(socket.address).to_string(),
                exposure: "",
                exposure_text: String::new(),
                icon: first.and_then(|holder| holder.icon.clone()).unwrap_or_default(),
                pid: first.map_or(0, |holder| holder.key.pid),
                url: url_for(socket),
                endable: !holders.is_empty(),
                confirm_text: if holders.is_empty() {
                    String::new()
                } else {
                    format!("This closes port {} by ending {name}", socket.port)
                },
                name,
                holders,
                open: true,
                feedback: None,
            },
            socket.exposure,
        ));
    }
    rows.into_iter()
        .map(|(mut row, exposure)| {
            (row.exposure, row.exposure_text) = match exposure {
                Exposure::Everywhere => ("everywhere", "Everywhere".to_owned()),
                Exposure::Loopback => ("local", "This computer only".to_owned()),
                Exposure::Interface => ("interface", format!("Only on {}", row.address)),
            };
            row
        })
        .collect()
}

#[derive(Debug, Clone, Default)]
pub struct PortsShown {
    pub refreshing: bool,
    /// False until the first read has finished, which is what tells "nothing listens" from
    /// "not looked yet".
    pub read: bool,
    pub rows: Vec<PortRow>,
}

impl PortsShown {
    pub fn status_text(&self) -> &'static str {
        if self.refreshing && self.rows.is_empty() {
            "Looking…"
        } else if self.read && self.rows.is_empty() {
            "Nothing of yours is listening"
        } else {
            ""
        }
    }
}

/// The words for a port after its holders were asked to end, read against the sockets as they
/// are afterwards rather than assumed from the signal.
pub fn port_feedback(report: &ActionReport, port: u16, still_listening: bool) -> Feedback {
    let said = feedback_for(report);
    match said.kind {
        FeedbackKind::Ended if still_listening => Feedback {
            kind: FeedbackKind::Ended,
            text: format!("Ended, but port {port} is still open"),
        },
        _ => said,
    }
}

pub fn listening_ports_json() -> String {
    let ports: Vec<serde_json::Value> = port_rows(&crate::listening_sockets())
        .iter()
        .map(|row| {
            serde_json::json!({
                "port": row.port,
                "transport": row.transport,
                "address": row.address,
                "exposure": row.exposure,
                "exposure_text": row.exposure_text,
                "name": row.name,
                "icon": row.icon,
                "pid": row.pid,
                "pids": row.holders.iter().map(|key| key.pid).collect::<Vec<_>>(),
                "url": row.url,
            })
        })
        .collect();
    serde_json::Value::Array(ports).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SocketHolder;

    fn holder(pid: u32, name: &str) -> SocketHolder {
        SocketHolder {
            key: ProcessKey { pid, started: 7 },
            command: name.to_ascii_lowercase(),
            name: name.into(),
            icon: Some("icon".into()),
        }
    }

    fn socket(
        transport: Transport,
        address: &str,
        port: u16,
        exposure: Exposure,
        holders: Vec<SocketHolder>,
    ) -> ListeningSocket {
        ListeningSocket { transport, address: address.parse().unwrap(), port, exposure, holders }
    }

    #[test]
    fn a_dual_stack_server_is_one_row_reachable_as_widely_as_either_socket() {
        let node = || vec![holder(5, "Node")];
        let rows = port_rows(&[
            socket(Transport::Tcp, "127.0.0.1", 3000, Exposure::Loopback, node()),
            socket(Transport::Tcp, "::", 3000, Exposure::Everywhere, node()),
            socket(Transport::Udp, "0.0.0.0", 3000, Exposure::Everywhere, node()),
        ]);
        assert_eq!(rows.len(), 2, "UDP on the same port is another service");
        let tcp = &rows[0];
        assert_eq!((tcp.transport, tcp.exposure), ("TCP", "everywhere"));
        assert_eq!(tcp.url, "http://localhost:3000", "a wildcard opens on this machine");
        assert_eq!(tcp.confirm_text, "This closes port 3000 by ending Node");
        assert_eq!(rows[1].url, "", "a datagram socket has nothing to open in a browser");
    }

    #[test]
    fn a_port_nobody_of_yours_holds_cannot_be_ended() {
        let rows = port_rows(&[socket(Transport::Tcp, "::1", 631, Exposure::Loopback, Vec::new())]);
        assert!(!rows[0].endable);
        assert_eq!(rows[0].confirm_text, "");
        assert_eq!(rows[0].exposure_text, "This computer only");
        assert_eq!(rows[0].url, "http://[::1]:631");
    }
}
