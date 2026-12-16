//! A sign-up form: fields with labels and errors shown once a field has
//! been left or the form submitted, a select, a checkbox the submit button
//! waits on, and the submitted values shown back. `main` fills it in as a
//! user would and checks what it says.
use craft_ui::a11y::Role;
use craft_ui::events::Key;
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Checkbox, Field, Select, TextInput};
use craft_ui::theme::colors;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Ids { Name, Email, Plan, Terms, Submit, Sent }
impl Names<kind::Id> for Ids {}

const PLANS: [&str; 3] = ["Free", "Team", "Enterprise"];

/// What is wrong with a name, if anything.
fn name_error(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() { Some("Enter your name") } else { None }
}

/// What is wrong with an address, if anything.
fn email_error(email: &str) -> Option<&'static str> {
    match email.split_once('@') {
        _ if email.is_empty() => Some("Enter your email"),
        Some((user, host)) if !user.is_empty() && host.contains('.') => None,
        _ => Some("That is not an email address"),
    }
}

fn form<'b>(cx: &mut Ui<'b>) -> View<'b> {
    let name = cx.input(String::new());
    let email = cx.input(String::new());
    let plan = cx.input(Some("Free"));
    let terms = cx.input(false);
    // Errors show after a try to submit: not while the user is still typing.
    let tried = cx.input(false);
    let sent = cx.input(None::<String>);
    let valid = cx.derive(move |cx| name_error(&cx[name]).is_none() && email_error(&cx[email]).is_none());
    let submit = move |cx: &mut Ctx<'b>| {
        cx[tried] = true;
        if cx[valid] && cx[terms] {
            cx[sent] = Some(format!("Welcome, {} ({}, {})", cx[name].trim(), cx[email], cx[plan].unwrap_or("Free")));
        }
    };
    let error = move |cx: &Ctx<'b>, e: Option<&'static str>| if cx[tried] { e.map(Text::untranslated) } else { None };
    column().w(px(380.)).gap_4().p_6().rounded_xl().border_1().border_color(Sides::ALL, colors().border)
        .on(KeyDown, move |cx, e| if e.is(Key::Enter) { submit(cx) })
        .child(label(Text::untranslated("Create an account")).text_lg().font_semibold())
        .child(Field::new(Text::untranslated("Name"), TextInput::new(name).id(Ids::Name)).required()
            .error(move |cx| error(cx, name_error(&cx[name]))))
        .child(Field::new(Text::untranslated("Email"), TextInput::new(email).id(Ids::Email).placeholder(Text::untranslated("you@example.com"))).required()
            .error(move |cx| error(cx, email_error(&cx[email]))))
        .child(Field::control(Text::untranslated("Plan"), Select::new(plan).id(Ids::Plan).items(PLANS.to_vec())))
        .child(Checkbox::new(terms).id(Ids::Terms).label(Text::untranslated("I accept the terms")))
        .child(Button::new(Text::untranslated("Sign up")).id(Ids::Submit).primary()
            .disabled(move |cx| !cx[terms])
            .on_click(move |cx| submit(cx)))
        .child(text(move |cx| Text::data(cx[sent].clone().unwrap_or_default())).id(Ids::Sent).text_sm().text_color(colors().success))
        .into()
}

pub fn main() {
    let mut app = Harness::rx(460.0, 560.0, |cx| column().p_6().child(form(cx)).into());
    assert!(!app.exists("Enter your name"), "no errors before a try");
    app.click(Ids::Terms).click(Ids::Submit);
    assert!(app.exists("Enter your name") && app.exists("Enter your email"), "a try shows what is missing");
    app.click(Ids::Name).type_text("Grace Hopper");
    app.click(Ids::Email).type_text("grace@navy");
    assert!(!app.exists("Enter your name") && app.exists("That is not an email address"));
    app.type_text(".mil");
    app.click(Ids::Plan).click(Role::Option.labeled("Team"));
    app.click(Ids::Submit);
    assert_eq!(app.text(Ids::Sent), "Welcome, Grace Hopper (grace@navy.mil, Team)");
    app.save_svg("target/frames/form.svg");
    println!("form: ok");
}
