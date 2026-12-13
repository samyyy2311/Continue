// SPDX-FileCopyrightText: Contributors to the Continue project
// SPDX-License-Identifier: Apache-2.0

//! The connection check names the right cause for a paired device that is connected, that
//! has quit, and that has forgotten this one.

mod common;

use common::{data_dir, eventually, pair, App};
use device::Cause;

#[test]
fn the_check_tells_connected_gone_and_forgotten_apart() {
    let computer = App::start(&data_dir("check-computer"), "Work laptop");
    let phone = App::start(&data_dir("check-phone"), "Sam's Pixel");
    pair(&computer, &phone);
    eventually("the new pair connects", || {
        phone.connected_to(&computer) && computer.connected_to(&phone)
    });
    eventually("the computer knows the phone's name", || {
        computer.name_of(&phone) == "Sam's Pixel"
    });

    let phone_fingerprint = phone.fingerprint().to_string();
    let check = |app: &App| {
        app.runtime
            .block_on(app.device.check_connection(&phone_fingerprint))
            .unwrap()
    };
    let connected = check(&computer);
    assert_eq!(connected.cause, Cause::Connected);
    assert_eq!(connected.title, "Sam's Pixel is connected.");

    // The phone unpairs the computer; its listener now turns the computer away.
    phone
        .runtime
        .block_on(phone.device.forget(computer.fingerprint()))
        .unwrap();
    eventually("the session ends", || !computer.connected_to(&phone));
    let forgotten = check(&computer);
    assert_eq!(forgotten.cause, Cause::Refused, "{forgotten:?}");
    assert!(forgotten.steps[0].contains("pair again"));

    phone.quit();
    let gone = check(&computer);
    assert!(
        matches!(gone.cause, Cause::NoAnswer | Cause::NothingVisible),
        "{gone:?}"
    );
    assert!(gone
        .steps
        .iter()
        .any(|step| step == "Open Continue on Sam's Pixel."));

    computer.quit();
}
