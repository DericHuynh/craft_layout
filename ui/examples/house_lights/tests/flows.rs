use craft_ui::prelude::*;
use house_lights::{
    app,
    domain::Ticket,
    words::{Ids, Msg},
};

fn check_layout(ui: &mut TestApp) {
    ui.expect_no_text_overlap();
    ui.expect_no_overflow();
    ui.expect_accessible();
}

#[ui_test]
#[devices(tablet, desktop)]
#[themes(light, dark)]
fn reserve_cancel_and_restore(ui: &mut TestApp) {
    ui.mount(app);
    check_layout(ui);
    ui.button(Msg::Reserve).expect_state(State::Disabled, true);
    ui.get(Ids::Seat(0)).expect_state(State::Disabled, true);
    ui.get(Ids::Seat(18))
        .click()
        .expect_state(State::Checked, true);
    ui.button(Msg::Seat("C2".into())).press(Key::Enter);
    ui.get(Ids::Selected).expect_text("C2, C3");
    ui.get(Ids::Total).expect_text("$48");
    ui.combobox(Msg::Class).click();
    ui.control(Role::Option, Ticket::Program).click();
    ui.get(Ids::Total).expect_text("$56");
    ui.checkbox(Msg::Donate).click();
    ui.get(Ids::Total).expect_text("$61");
    ui.get(Ids::Guest).type_text("  Maya Cruz  ");
    check_layout(ui);
    ui.button(Msg::Reserve).click();
    ui.expect_message(Msg::Booked(106, "Maya Cruz".into()));
    ui.expect_message(Msg::Available(33));
    ui.get(Ids::Guest).expect_value("");
    ui.get(Ids::Seat(17)).expect_state(State::Disabled, true);
    ui.get(Ids::Total).expect_text("$0");
    ui.checkbox(Msg::Donate).expect_state(State::Checked, false);
    ui.radio(Msg::Ledger).click();
    ui.get(Ids::Sold).expect_text("15");
    ui.get(Ids::Gross).expect_text("$419");
    ui.get(Ids::Donations).expect_text("$15");
    ui.button(Msg::Cancel).click();
    ui.expect_message(Msg::Confirm(61));
    check_layout(ui);
    ui.button(Msg::Keep).click();
    ui.expect_no_message(Msg::Confirm(61));
    ui.button(Msg::Cancel).click();
    ui.button(Msg::Release).click();
    ui.get(Ids::Sold).expect_text("13");
    ui.get(Ids::Gross).expect_text("$358");
    ui.get(Ids::Donations).expect_text("$10");
    ui.radio(Msg::Sell).click();
    ui.expect_message(Msg::Available(35));
    ui.get(Ids::Seat(17)).click();
    ui.radio(Msg::Ledger).click();
    ui.button(Msg::Undo).expect_state(State::Disabled, true);
    ui.expect_message(Msg::Conflict);
    ui.radio(Msg::Sell).click();
    ui.button(Msg::Clear).click();
    ui.radio(Msg::Ledger).click();
    ui.button(Msg::Undo).click();
    ui.get(Ids::Gross).expect_text("$419");
    ui.get(Ids::LedgerDetails)
        .expect_text("Reservation 106 for Maya Cruz");
    check_layout(ui);
}

#[ui_test]
fn submit_once_and_respect_the_party_limit(ui: &mut TestApp) {
    ui.mount(app);
    ui.get(Ids::Guest).type_text("Ada").press(Key::Enter);
    ui.get(Ids::Guest).expect_value("Ada");
    for i in 40..46 {
        ui.get(Ids::Seat(i)).click();
    }
    ui.get(Ids::Seat(46)).expect_state(State::Disabled, true);
    ui.expect_message(Msg::AtLimit);
    ui.get(Ids::Seat(40)).click();
    ui.get(Ids::Seat(46)).click();
    ui.get(Ids::Selected).expect_text("F2, F3, F4, F5, F6, F7");
    ui.get(Ids::Total).expect_text("$144");
    ui.get(Ids::Guest).press(Key::Enter);
    ui.expect_message(Msg::Booked(106, "Ada".into()));
    ui.get(Ids::Guest).expect_value("").press(Key::Enter);
    ui.get(Ids::Seat(46)).expect_state(State::Disabled, true);
    ui.radio(Msg::Ledger).click();
    ui.expect_message(Msg::Results(6));
    ui.get(Ids::Gross).expect_text("$502");
}

#[ui_test]
fn filtered_selection_and_reissued_seat(ui: &mut TestApp) {
    ui.mount(app);
    ui.radio(Msg::Ledger).click();
    ui.control(Role::ColumnHeader, Msg::Guest).click();
    ui.get("Theo Bell").click();
    ui.searchbox(Msg::Search).type_text("INES");
    ui.expect_message(Msg::Results(1));
    ui.expect_message(Msg::NoGuest);
    ui.expect_no_message(Msg::Cancel);
    ui.get("Inès Park").click();
    ui.expect_message(Msg::Booked(104, "Inès Park".into()));
    ui.searchbox(Msg::Search)
        .press(Key::Escape)
        .type_text("101");
    ui.expect_message(Msg::NoGuest);
    ui.searchbox(Msg::Search).press(Key::Escape);
    ui.expect_message(Msg::Booked(104, "Inès Park".into()));
    ui.button(Msg::Cancel).click();
    ui.button(Msg::Release).click();
    ui.radio(Msg::Sell).click();
    ui.get(Ids::Seat(26)).click();
    ui.get(Ids::Guest).type_text("Ren").press(Key::Enter);
    ui.radio(Msg::Ledger).click();
    ui.expect_no_message(Msg::Undo);
    ui.get(Ids::Sold).expect_text("10");
    ui.get(Ids::Gross).expect_text("$286");
}

#[ui_test]
fn refund_consent_ends_when_leaving_a_reservation(ui: &mut TestApp) {
    ui.mount(app);
    ui.radio(Msg::Ledger).click();
    ui.expect_message(Msg::Booked(105, "Theo Bell".into()));
    ui.button(Msg::Cancel).click();
    ui.get("Inès Park").click();
    ui.expect_message(Msg::Booked(104, "Inès Park".into()));
    ui.get("Theo Bell").click();
    ui.expect_no_message(Msg::Release);

    ui.button(Msg::Cancel).press(Key::Enter);
    ui.expect_message(Msg::Confirm(61));
    ui.searchbox(Msg::Search)
        .type_text("Theo")
        .press(Key::Escape);
    ui.expect_no_message(Msg::Release);

    ui.button(Msg::Cancel).click();
    ui.radio(Msg::Sell).press(Key::Space);
    ui.expect_message(Msg::Map);
    ui.radio(Msg::Ledger).press(Key::Space);
    ui.expect_message(Msg::Booked(105, "Theo Bell".into()));
    ui.expect_no_message(Msg::Release);
    ui.get(Ids::Gross).expect_text("$358");
}
