//! A deterministic walkthrough using the same view as the desktop window.
use craft_ui::prelude::*;
use house_lights::{
    app,
    domain::Ticket,
    words::{Ids, Msg},
};
use std::path::Path;

fn main() {
    let folder = Path::new("target/frames/house_lights");
    let mut h = Harness::rx(1160., 816., app);
    assert_eq!(h.text(Ids::Available), "35 available");
    h.click(Ids::Seat(17))
        .click(Ids::Seat(18))
        .click(Ids::TicketClass)
        .click(Role::Option.named(Ticket::Program))
        .click(Ids::AddDonation)
        .click(Ids::Guest)
        .type_text("Maya Cruz");
    assert_eq!(h.text(Ids::Total), "$61");
    h.save_svg(folder.join("order.svg"));
    h.click(Ids::Book);
    assert_eq!(h.text(Ids::Notice), "Reservation 106 for Maya Cruz");
    h.save_svg(folder.join("receipt.svg"));
    h.click(Role::Radio.named(Msg::Ledger));
    assert_eq!(h.text(Ids::Gross), "$419");
    assert_eq!(h.text(Ids::Donations), "$15");
    h.save_svg(folder.join("guests.svg"));
    h.click(Role::Button.named(Msg::Cancel));
    h.save_svg(folder.join("cancel.svg"));
    h.click(Role::Button.named(Msg::Release));
    assert_eq!(h.text(Ids::Gross), "$358");
    h.click(Role::Button.named(Msg::Undo));
    assert_eq!(h.text(Ids::Gross), "$419");
    println!(
        "Saved the order, receipt, guest list and cancellation to {}",
        folder.display()
    );
}
