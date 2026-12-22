//! Run with `python3 -B verify_reload.py`. The editor only writes to a copy.
#![cfg(all(feature = "auto-reload", debug_assertions, target_os = "linux"))]

use craft_ui::{prelude::*, view::ElementRef};
use house_lights::{
    app,
    domain::Ticket,
    words::{Ids, Msg},
};
use std::{path::PathBuf, time::Duration};

fn controls(ui: &mut TestApp) -> [ElementRef; 6] {
    [
        Ids::Seat(17),
        Ids::Seat(18),
        Ids::Guest,
        Ids::TicketClass,
        Ids::AddDonation,
        Ids::Book,
    ]
    .map(|id| ui.harness().element(id).unwrap())
}

fn draft(ui: &mut TestApp, first_seat: u8, guest: &str) {
    ui.get(Ids::Seat(first_seat)).click();
    ui.get(Ids::Seat(first_seat + 1)).click();
    ui.combobox(Msg::Class).click();
    ui.control(Role::Option, Ticket::Program).click();
    ui.checkbox(Msg::Donate).click();
    ui.get(Ids::Guest).type_text(guest);
}

fn assert_draft(ui: &mut TestApp, first_seat: u8, guest: &str, due: &str, stacked: bool) {
    ui.get(Ids::Guest).expect_value(guest).expect_focused();
    for seat in first_seat..first_seat + 2 {
        ui.get(Ids::Seat(seat)).expect_state(State::Checked, true);
    }
    ui.expect_message(Msg::Quantity(2));
    ui.expect_message(Ticket::Program);
    ui.checkbox(Msg::Donate).expect_state(State::Checked, true);
    ui.get(Ids::Total).expect_text(due);
    ui.button(Msg::Reserve)
        .expect_state(State::Disabled, due == "Unavailable");
    let h = ui.harness();
    let title = h.bounds(Ids::Due);
    let price = h.bounds(Ids::Total);
    assert_eq!(h.exists("Opening offer"), stacked);
    if stacked {
        let offer = h.bounds("Opening offer");
        assert!((price.y - title.y - title.height - 12.).abs() < 1.);
        assert!((offer.y - price.y - price.height - 12.).abs() < 1.);
    } else {
        assert!((price.x - title.x - title.width - 8.).abs() < 1.);
    }
    ui.expect_no_overflow();
    ui.expect_no_text_overlap();
}

#[ui_test]
#[ignore = "requires the temporary source editor in verify_reload.py"]
fn source_edits(ui: &mut TestApp) {
    let shots = PathBuf::from(std::env::var_os("HOUSE_SHOTS").expect("run verify_reload.py"));
    let watcher = house_lights::watch().unwrap();
    ui.mount(app);
    draft(ui, 17, "Maya Cruz");
    let original = controls(ui);
    assert_draft(ui, 17, "Maya Cruz", "$61", false);
    ui.harness().save_svg(shots.join("before.svg"));
    let mut generation = 0;
    let mut seat = 17;
    let mut guest = "Maya Cruz";
    for (stage, due, stacked) in [
        ("rate", "$51", false),
        ("overflow", "Unavailable", false),
        ("mixed", "$57", true),
        ("reject_capture", "$57", true),
        ("reject_parse", "$57", true),
        ("restore", "$61", false),
        ("action", "$61", false),
        ("undo_action", "$61", false),
    ] {
        println!("HOUSE_EDIT {stage}");
        let update = watcher
            .recv_timeout(Duration::from_secs(30))
            .expect("missing save");
        if stage.starts_with("reject_") {
            let error = update.expect_err("unexpected partial acceptance");
            println!("Rejected {stage} ({error})");
        } else {
            let next = update.unwrap_or_else(|error| panic!("{stage}: {error}"));
            assert!(next > generation);
            generation = next;
        }

        ui.advance(16.);
        assert_eq!(controls(ui), original);
        assert_draft(ui, seat, guest, due, stacked);

        match stage {
            "overflow" => {
                ui.harness().press(Key::Enter);
                ui.expect_valid_frames();
                assert_draft(ui, seat, guest, due, stacked);
                ui.expect_message(Msg::Available(35));
            }
            "mixed" => {
                ui.harness().save_svg(shots.join("mixed.svg"));
            }
            "reject_parse" => {
                // Even after two rejected edits, the accepted price and handler both apply.
                ui.button(Msg::Reserve).click();
                ui.expect_message(Msg::Booked(106, "MAYA CRUZ".into()));
                ui.harness().save_svg(shots.join("edited_receipt.svg"));
                seat = 19;
                guest = "Rae Walk";
                draft(ui, seat, guest);
            }
            "restore" | "action" | "undo_action" => {
                let (id, recorded, next) = match stage {
                    "restore" => (107, "Rae Walk", Some("Finn Lee")),
                    "action" => (108, "FINN LEE", Some("Kai Hill")),
                    _ => (109, "Kai Hill", None),
                };
                ui.harness().press(Key::Enter);
                ui.expect_valid_frames();
                ui.expect_message(Msg::Booked(id, recorded.into()));
                ui.get(Ids::Guest).expect_value("");
                if let Some(name) = next {
                    seat = if id == 107 { 32 } else { 40 };
                    guest = name;
                    draft(ui, seat, guest);
                }
            }
            _ => (),
        }
        println!("Checked {stage} in generation {generation}");
    }
    ui.radio(Msg::Ledger).click();
    ui.get(Ids::Sold).expect_text("21");
    // The first pair stays at $57 after undo. Subsequent pairs cost $61.
    ui.get(Ids::Gross).expect_text("$598");
    ui.expect_message(Msg::Results(9));
    ui.harness().save_svg(shots.join("restored.svg"));
}
