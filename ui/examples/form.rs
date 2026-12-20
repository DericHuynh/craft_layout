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

#[messages]
enum Msg {
    #[text("Create an account")] CreateAccount,
    #[text("Name")] Name,
    #[text("Email")] Email,
    #[text("you@example.com")] EmailHint,
    #[text("Plan")] Plan,
    #[text("I accept the terms")] AcceptTerms,
    #[text("Sign up")] SignUp,
    #[text("Enter your name")] MissingName,
    #[text("Enter your email")] MissingEmail,
    #[text("That is not an email address")] InvalidEmail,
    #[text("Welcome, {0} ({1}, {2})")] Welcome(String, String, Plan),
}

#[messages]
#[derive(Copy)]
enum Plan {
    #[text("Free")] Free,
    #[text("Team")] Team,
    #[text("Enterprise")] Enterprise,
}

/// What is wrong with a name, if anything.
fn name_error(name: &str) -> Option<Msg> {
    if name.trim().is_empty() { Some(Msg::MissingName) } else { None }
}

/// What is wrong with an address, if anything.
fn email_error(email: &str) -> Option<Msg> {
    match email.split_once('@') {
        _ if email.is_empty() => Some(Msg::MissingEmail),
        Some((user, host)) if !user.is_empty() && host.contains('.') => None,
        _ => Some(Msg::InvalidEmail),
    }
}

#[view]
fn form<'b>(cx: &mut Ui<'b>) {
    let name = cx.input(String::new());
    let email = cx.input(String::new());
    let plan = cx.input(Some(Plan::Free));
    let terms = cx.input(false);
    // Errors show after a try to submit: not while the user is still typing.
    let tried = cx.input(false);
    let sent = cx.input(None::<Msg>);
    let valid = cx.derive(move |cx| name_error(&cx[name]).is_none() && email_error(&cx[email]).is_none());
    let submit = move |cx: &mut Ctx<'b>| {
        cx[tried] = true;
        if cx[valid] && cx[terms] {
            cx[sent] = Some(Msg::Welcome(cx[name].trim().into(), cx[email].clone(), cx[plan].unwrap_or(Plan::Free)));
        }
    };
    let error = move |cx: &Ctx<'b>, e: Option<Msg>| if cx[tried] { e.map(Text::from) } else { None };
    column().w(px(380.)).gap_4().p_6().rounded_xl().border_1().border_color(Sides::ALL, colors().border)
        .on(KeyDown, move |cx, e| if e.is(Key::Enter) { submit(cx) })
        .child(label(Msg::CreateAccount).text_lg().font_semibold())
        .child(Field::new(Msg::Name, TextInput::new(name).id(Ids::Name)).required()
            .error(move |cx| error(cx, name_error(&cx[name]))))
        .child(Field::new(Msg::Email, TextInput::new(email).id(Ids::Email).placeholder(Msg::EmailHint)).required()
            .error(move |cx| error(cx, email_error(&cx[email]))))
        .child(Field::control(Msg::Plan, Select::new(plan).id(Ids::Plan).items(Plan::ALL)))
        .child(Checkbox::new(terms).id(Ids::Terms).label(Msg::AcceptTerms))
        .child(Button::new(Msg::SignUp).id(Ids::Submit).primary()
            .disabled(move |cx| !cx[terms])
            .on_click(move |cx| submit(cx)))
        .child(text(move |cx| cx[sent].clone().map(Text::from).unwrap_or_default()).id(Ids::Sent).text_sm().text_color(colors().success))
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
