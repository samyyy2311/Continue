// SPDX-FileCopyrightText: Contributors to the Continue project
// SPDX-License-Identifier: Apache-2.0

//! Two devices for end-to-end tests, each on its own runtime and started the way the apps
//! start one: keys, paired devices and permissions come from its data folder, then it listens,
//! advertises and dials. Dropping the runtime stands in for quitting the app, so nothing
//! carries over a restart except what was saved to disk.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use device::{Device, Stores};
use identity::FileSecretStore;
use pairing::DeviceKeys;
use sessions::{SessionCapabilityHandlers, SessionState, ThisDevice};
use tokio::runtime::Runtime;

/// Long enough for a dial and a QUIC handshake on loopback, with room for a slow CI machine.
pub const WAIT: Duration = Duration::from_secs(20);

pub fn data_dir(name: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let dir = std::env::temp_dir().join(format!(
        "continue-restart-{name}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// One running copy of the app.
pub struct App {
    pub runtime: Runtime,
    pub device: Device,
    pub received: PathBuf,
    /// Where it accepts sessions: the default port, or another when that one is taken.
    pub port: u16,
}

impl App {
    /// Starts the app from what `dir` holds, creating it on first run, as a device called
    /// `name`.
    pub fn start(dir: &Path, name: &str) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let keys = DeviceKeys::load_or_create(&FileSecretStore::new(dir.join("secrets")).unwrap())
            .unwrap();
        let stores = Stores::open(dir.join("continue.db")).unwrap();
        let received = dir.join("received");
        let mut handlers = SessionCapabilityHandlers::new(&received)
            .with_this_device(ThisDevice::new(name, protocol::v1::Platform::Linux));
        let names = stores.clone();
        handlers.on_device_info = Some(Arc::new(move |peer, device| {
            names.rename_peer(peer, &device.name);
        }));

        let (device, port) = runtime.block_on(async {
            let device = Device::new(stores, keys, handlers, None).unwrap();
            let port = device.listen().unwrap().local_addr().unwrap().port();
            device.discover(port, 1);
            (device, port)
        });
        Self {
            runtime,
            device,
            received,
            port,
        }
    }

    pub fn fingerprint(&self) -> &str {
        &self.device.fingerprint
    }

    /// Quits the app: every task, socket and connection it had goes with its runtime.
    pub fn quit(self) {
        self.runtime.shutdown_background();
    }

    pub fn connected_to(&self, other: &App) -> bool {
        self.device.sessions.state(other.fingerprint()) == SessionState::Connected
    }

    /// The name this device shows for `other`.
    pub fn name_of(&self, other: &App) -> String {
        self.device.stores.peer_name(other.fingerprint())
    }

    /// The port this device would dial `other` at after a restart.
    pub fn saved_port_of(&self, other: &App) -> Option<u16> {
        self.device
            .stores
            .trust
            .last_endpoint(other.fingerprint())
            .unwrap()
            .and_then(|saved| saved.parse::<std::net::SocketAddr>().ok())
            .map(|saved| saved.port())
    }
}

/// The computer shows a code and the phone scans it, as in the apps.
pub fn pair(computer: &App, phone: &App) {
    let server = computer.runtime.block_on(async {
        computer
            .device
            .start_pairing(0, |port| format!("127.0.0.1:{port}"))
            .unwrap()
    });
    let computer_peer = phone
        .runtime
        .block_on(phone.device.pair_with_code(&server.code))
        .unwrap();
    let phone_peer = computer.runtime.block_on(server.finish()).unwrap();

    assert_eq!(phone_peer.fingerprint, phone.fingerprint());
    assert_eq!(computer_peer.fingerprint, computer.fingerprint());
}

pub fn eventually(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting until {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}
