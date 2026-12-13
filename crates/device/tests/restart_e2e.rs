// SPDX-FileCopyrightText: Contributors to the Continue project
// SPDX-License-Identifier: Apache-2.0

//! Pair once, restart both devices, and the phone reconnects by itself and can send a
//! file to the computer.

mod common;

use common::{data_dir, eventually, pair, App};
use permissions::PermissionState;
use protocol::CapabilityId;

#[test]
fn paired_devices_reconnect_after_both_restart_and_the_phone_can_send_a_file() {
    let (computer_dir, phone_dir) = (data_dir("computer"), data_dir("phone"));

    let computer = App::start(&computer_dir, "Work laptop");
    let phone = App::start(&phone_dir, "Sam's Pixel");
    let (computer_fingerprint, phone_fingerprint) = (
        computer.fingerprint().to_string(),
        phone.fingerprint().to_string(),
    );
    pair(&computer, &phone);
    // The person allows files from the phone, as they would in the computer's settings.
    computer
        .device
        .stores
        .permissions
        .set_state(
            phone.fingerprint(),
            CapabilityId::FILE_TRANSFER,
            PermissionState::Allow,
        )
        .unwrap();
    eventually("the new pair connects", || {
        phone.connected_to(&computer) && computer.connected_to(&phone)
    });
    eventually("each knows the other's name", || {
        phone.name_of(&computer) == "Work laptop" && computer.name_of(&phone) == "Sam's Pixel"
    });
    // Both run on this machine, so at most one has the default port; the other's must be saved.
    assert_ne!(computer.port, phone.port);
    eventually("each saved the port the other listens on", || {
        phone.saved_port_of(&computer) == Some(computer.port)
            && computer.saved_port_of(&phone) == Some(phone.port)
    });

    phone.quit();
    computer.quit();

    // The computer was renamed while it was off.
    let computer = App::start(&computer_dir, "Studio desktop");
    let phone = App::start(&phone_dir, "Sam's Pixel");
    assert_eq!(
        computer.fingerprint(),
        computer_fingerprint,
        "the computer kept its identity"
    );
    assert_eq!(
        phone.fingerprint(),
        phone_fingerprint,
        "the phone kept its identity"
    );
    eventually("both restarted devices reconnect on their own", || {
        phone.connected_to(&computer) && computer.connected_to(&phone)
    });
    eventually("the phone shows the computer's new name", || {
        phone.name_of(&computer) == "Studio desktop"
    });
    assert_eq!(
        computer.name_of(&phone),
        "Sam's Pixel",
        "kept across the restart"
    );

    let photo = data_dir("photo").join("photo.jpg");
    std::fs::write(&photo, b"not really a photo").unwrap();
    let session = phone.device.sessions.get(computer.fingerprint()).unwrap();
    let sent = phone.runtime.block_on(session.send_file_to_peer(
        &photo,
        "tx-photo".to_string(),
        None::<fn(u64, u64)>,
    ));
    assert_eq!(sent.unwrap(), 18);
    eventually("the computer saved the file", || {
        std::fs::read(computer.received.join("photo.jpg")).is_ok_and(|b| b == b"not really a photo")
    });

    phone.quit();
    computer.quit();
}
