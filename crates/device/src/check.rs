// SPDX-FileCopyrightText: Contributors to the Continue project
// SPDX-License-Identifier: Apache-2.0

//! Works out why a paired device isn't connecting, and says it in words a person can act on.

use std::collections::HashSet;
use std::io;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::Duration;

use discovery::DiscoveryBrowser;
use sessions::SessionState;
use transport::TransportError;

use crate::{ConnectError, Device};

/// How long the check listens for other Continue devices on the network.
const LOOK_AROUND: Duration = Duration::from_secs(4);

/// How long a new connection must last to count. A device that no longer trusts this one
/// only rejects its key after the handshake looks finished from this side, then closes it.
const SETTLE: Duration = Duration::from_secs(1);

/// What stands between this device and the other one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Connected, or connected during the check.
    Connected,
    /// This device isn't on a network.
    NoNetwork,
    /// This device couldn't open its listener, so others can't reach it.
    NotListening,
    /// The other device has never been seen on a network.
    NotSeenYet,
    /// The other device answered but wouldn't connect: reset, reinstalled, or unpaired there.
    Refused,
    /// The other device was last seen on another network.
    DifferentNetwork,
    /// No answer, though this network lets devices see each other.
    NoAnswer,
    /// No answer, and no Continue device is visible here: the network may keep devices apart.
    NothingVisible,
}

/// The outcome of a check: the cause, a one-line summary, and what to try, most likely first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionCheck {
    pub cause: Cause,
    pub title: String,
    pub steps: Vec<String>,
}

impl Device {
    /// Checks why `fingerprint` isn't connected, connecting it if it can. Takes up to the dial
    /// timeout. Must be called inside the Tokio runtime the device runs on.
    pub async fn check_connection(
        &self,
        fingerprint: &str,
    ) -> Result<ConnectionCheck, ConnectError> {
        let peer = self
            .stores
            .trust
            .get_peer(fingerprint)?
            .ok_or(ConnectError::NotPaired)?;
        let name = if peer.display_name.is_empty() {
            "The other device".to_string()
        } else {
            peer.display_name
        };
        if self.sessions.state(fingerprint) == SessionState::Connected {
            return Ok(explain(Cause::Connected, &name, None));
        }
        let Ok(here) = lan_ip() else {
            return Ok(explain(Cause::NoNetwork, &name, None));
        };
        let our_port = self.this_device.listen_port();
        if our_port == 0 {
            return Ok(explain(Cause::NotListening, &name, None));
        }
        let last_seen = self
            .stores
            .trust
            .last_endpoint(fingerprint)?
            .and_then(|saved| saved.parse::<SocketAddr>().ok());
        let Some(last_seen) = last_seen else {
            return Ok(explain(Cause::NotSeenYet, &name, None));
        };

        let (dialed, visible) = tokio::join!(
            self.sessions
                .connect(fingerprint, peer.transport_spki_hash, last_seen),
            others_visible(here, our_port),
        );
        let cause = match dialed {
            Ok(()) => {
                tokio::time::sleep(SETTLE).await;
                if self.sessions.state(fingerprint) == SessionState::Connected {
                    Cause::Connected
                } else {
                    Cause::Refused
                }
            }
            Err(error) if !answered(&error) => {
                if on_other_network(here, last_seen.ip()) {
                    Cause::DifferentNetwork
                } else if visible == Some(0) {
                    Cause::NothingVisible
                } else {
                    Cause::NoAnswer
                }
            }
            Err(_) => Cause::Refused,
        };
        Ok(explain(cause, &name, Some(last_seen)))
    }
}

/// The address other devices on the network reach this one at. Connecting a UDP socket only
/// picks a route; nothing is sent, so this works without internet access as long as there
/// is a network.
pub fn lan_ip() -> io::Result<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0")?;
    socket.connect("192.0.2.1:9")?;
    Ok(socket.local_addr()?.ip())
}

/// Whether the other device got as far as the handshake. Anything else means it never
/// answered: it is off, asleep, or something on the way drops the traffic.
fn answered(error: &TransportError) -> bool {
    !matches!(
        error,
        TransportError::ConnectTimeout(_)
            | TransportError::Io(_)
            | TransportError::QuinnConnect(_)
            | TransportError::QuinnConnection(quinn::ConnectionError::TimedOut)
    )
}

/// Whether two private IPv4 addresses are on different home-sized networks. Anything else
/// (public, IPv6, a larger network) can't be told apart from here, so counts as the same.
fn on_other_network(here: IpAddr, there: IpAddr) -> bool {
    match (here, there) {
        (IpAddr::V4(here), IpAddr::V4(there)) if here.is_private() && there.is_private() => {
            here.octets()[..3] != there.octets()[..3]
        }
        _ => false,
    }
}

/// How many other Continue devices advertise themselves on this network, or `None` if this
/// device can't look.
async fn others_visible(here: IpAddr, our_port: u16) -> Option<usize> {
    let browser = DiscoveryBrowser::start().ok()?;
    let mut seen = HashSet::new();
    let looking = async {
        while let Some(found) = browser.next_peer().await {
            let ourselves =
                found.port == our_port && found.addresses.iter().any(|addr| addr.ip() == here);
            if !ourselves {
                seen.insert(found.ephemeral_id);
            }
        }
    };
    let _ = tokio::time::timeout(LOOK_AROUND, looking).await;
    Some(seen.len())
}

fn explain(cause: Cause, name: &str, last_seen: Option<SocketAddr>) -> ConnectionCheck {
    let open = format!("Open Continue on {name}.");
    let same_wifi = "Put both on the same Wi-Fi. Guest networks, and routers with client or \
                     AP isolation turned on, keep devices from reaching each other."
        .to_string();
    let vpn = "Turn off any VPN on either device; it can send local traffic elsewhere.".to_string();
    let battery = "On an Android phone, set Continue's battery use to Unrestricted, so it keeps \
                   listening in the background."
        .to_string();
    let last_ip = last_seen.map_or_else(String::new, |addr| addr.ip().to_string());

    let (title, steps) = match cause {
        Cause::Connected => (format!("{name} is connected."), Vec::new()),
        Cause::NoNetwork => (
            "This device isn't on a network.".to_string(),
            vec!["Connect to Wi-Fi, then check again.".to_string()],
        ),
        Cause::NotListening => (
            "Continue couldn't start listening for other devices here.".to_string(),
            vec![
                "Quit Continue and open it again.".to_string(),
                platform_tip(),
            ],
        ),
        Cause::NotSeenYet => (
            format!("{name} hasn't been seen on a network since pairing."),
            vec![open, same_wifi, platform_tip()],
        ),
        Cause::Refused => (
            format!("{name} answered but wouldn't connect."),
            vec![format!(
                "It may have been reset or reinstalled, or have removed this device. Remove \
                 {name} here and pair again."
            )],
        ),
        Cause::DifferentNetwork => (
            format!("{name} was last seen on a different network, at {last_ip}."),
            vec![same_wifi, open, vpn],
        ),
        Cause::NoAnswer => (
            format!(
                "{name} didn't answer at {last_ip}, though other devices can be seen on this \
                 network."
            ),
            vec![open, battery, vpn],
        ),
        Cause::NothingVisible => (
            format!(
                "{name} didn't answer, and no other Continue devices can be seen on this network."
            ),
            vec![open, same_wifi, vpn, platform_tip(), battery],
        ),
    };
    ConnectionCheck {
        cause,
        title,
        steps: steps.into_iter().filter(|step| !step.is_empty()).collect(),
    }
}

/// What on this device's own system most often blocks local connections.
fn platform_tip() -> String {
    let tip = if cfg!(target_os = "windows") {
        "In Windows Settings, under Network & internet, set this Wi-Fi to Private, and allow \
         Continue through Windows Defender Firewall."
    } else if cfg!(target_os = "macos") {
        "In System Settings, under Privacy & Security, then Local Network, turn Continue on."
    } else if cfg!(target_os = "linux") {
        "If a firewall such as ufw or firewalld is on, allow UDP port 47470 and mDNS on UDP \
         port 5353."
    } else {
        ""
    };
    tip.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_networks_are_told_apart_only_when_both_are_private_ipv4() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        assert!(on_other_network(ip("192.168.1.20"), ip("10.0.0.7")));
        assert!(!on_other_network(ip("192.168.1.20"), ip("192.168.1.31")));
        assert!(!on_other_network(ip("192.168.1.20"), ip("8.8.8.8")));
        assert!(!on_other_network(ip("fe80::1"), ip("192.168.1.31")));
    }

    #[test]
    fn a_timeout_is_no_answer_but_a_refused_handshake_is_an_answer() {
        let addr = "192.168.1.20:47470".parse().unwrap();
        assert!(!answered(&TransportError::ConnectTimeout(addr)));
        assert!(answered(&TransportError::ConnectionClosed));
    }

    #[test]
    fn every_step_says_something() {
        for cause in [
            Cause::NoNetwork,
            Cause::NotListening,
            Cause::NotSeenYet,
            Cause::Refused,
            Cause::DifferentNetwork,
            Cause::NoAnswer,
            Cause::NothingVisible,
        ] {
            let check = explain(
                cause,
                "Sam's Pixel",
                Some("10.0.0.7:47470".parse().unwrap()),
            );
            assert!(!check.steps.is_empty(), "{cause:?}");
            assert!(check.steps.iter().all(|step| !step.is_empty()));
        }
    }
}
