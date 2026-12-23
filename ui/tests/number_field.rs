//! Keyboard, pointer and accessibility behavior of the number field.

use craft_ui::a11y::Role;
use craft_ui::input::Host;
use craft_ui::intl::{Language, Quantity, number_in};
use craft_ui::prelude::*;
use craft_ui::rx;
use craft_ui::rx::components::{Button, Field, Fieldset, Form, NumberInput};
use craft_ui::script::{Check, Script, Step};

#[test]
fn the_unconfigured_number_field_exposes_an_empty_editable_textbox() {
    let mut app = Harness::rx(340.0, 180.0, |cx| {
        NumberInput::new(cx.input(None::<f64>)).into()
    });
    let read = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == Role::TextInput).unwrap();
    let textbox = read(&app);
    assert!(textbox.name.is_empty());
    assert_eq!(textbox.value, None);
    assert!(textbox.value_text.as_deref().unwrap_or_default().is_empty());
    assert!(!textbox.disabled && !textbox.read_only && !textbox.invalid && !textbox.required);
    assert!(!textbox.focused);
    assert!(app.audit().iter().any(|finding| finding.rule == craft_ui::a11y::audit::Rule::Label));

    app.press(Key::Tab).type_text("12");
    let textbox = read(&app);
    assert!(textbox.focused);
    assert_eq!(textbox.value_text.as_deref(), Some("12"));
}

#[test]
fn accessible_stepper_actions_change_the_value_once_each() {
    let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let report = changes.clone();
    let mut app = Harness::rx(340.0, 180.0, move |cx| {
        let value = cx.input(1024.0);
        let binding = rx::components::Binding::split(move |cx| cx[value], move |cx, next| {
            report.borrow_mut().push(next);
            cx[value] = next;
        });
        NumberInput::new(binding).label(Text::untranslated("Amount")).stepper(0.0, 2048.0, 1.0).fraction_digits(0).into()
    });
    app.play(&Script::new("Programmatic step buttons", vec![
        Step::new("a11y-activate:@Increase", "Increment once without a pointer press").check(Check::value("Amount", 1025.0)),
        Step::new("a11y-activate:@Decrease", "Decrement once without a pointer press").check(Check::value("Amount", 1024.0)),
    ])).unwrap();
    assert_eq!(&*changes.borrow(), &[1025.0, 1024.0]);
}

/// The field is as wide as its words, so what is typed must not be written
/// out in full while a press on a button beside it goes on: the button
/// would move from under the pointer, and the click be lost.
#[test]
fn the_first_press_of_a_button_steps_what_was_typed() {
    let mut app = Harness::rx(340.0, 180.0, |cx| {
        let value = cx.input(1.0);
        column().items_start()
            .child(NumberInput::new(value).label(Text::untranslated("Amount")).stepper(0.0, 9000.0, 1.0).fraction_digits(2))
            .into()
    });
    app.press(Key::Tab).press_with(Key::Char('a'), Modifiers { control: true, ..Default::default() }).type_text("1500");
    app.click(Target::Named("Increase"));
    Check::value("Amount", 1501.0).holds(&app).unwrap();
}

#[test]
fn a_held_stepper_stops_when_its_button_becomes_disabled() {
    let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let report = changes.clone();
    let mut app = Harness::rx(340.0, 180.0, move |cx| {
        let value = cx.input(4.0);
        let binding = rx::components::Binding::split(move |cx| cx[value], move |cx, next| {
            report.borrow_mut().push(next);
            cx[value] = next;
        });
        NumberInput::new(binding).label(Text::untranslated("Amount")).stepper(4.0, 8.0, 1.0).fraction_digits(0).into()
    });
    app.play(&Script::new("Repeat stops at a bound", vec![
        Step::new("a11y-activate:@Increase", "Enable the decrease button").check(Check::value("Amount", 5.0)),
        Step::new("press:@Decrease", "Set up a long press"),
        Step::new("wait:401", "The first long press reaches the minimum")
            .check(Check::value("Amount", 4.0)).check(Check::says("Decrease", "disabled")),
        Step::new("wait:1000", "Allow time for any previously scheduled repeats").check(Check::value("Amount", 4.0)),
        Step::new("release", "Release an already disabled button").check(Check::value("Amount", 4.0)),
    ])).unwrap();
    assert_eq!(&*changes.borrow(), &[5.0, 4.0]);
}

#[test]
fn negative_spinbutton_values_use_a_spoken_minus_sign() {
    let mut app = Harness::rx(340.0, 180.0, |cx| {
        NumberInput::new(cx.input(-2.0)).label(Text::untranslated("Amount"))
            .stepper(-10.0, 10.0, 1.0).fraction_digits(0).format_value_text(|value| format!("{value} items")).into()
    });
    app.play(&Script::new("Spoken minus", vec![
        Step::see("The accessible value uses a minus sign")
            .check(Check::value("Amount", -2.0)).check(Check::says("Amount", "value text \"−2 items\"")),
        Step::new("a11y-focus:@Amount", "Focus the spin button"),
        Step::new("key:Down", "Announce the new signed value assertively")
            .check(Check::value("Amount", -3.0)).check(Check::says("Amount", "value text \"−3 items\""))
            .check(Check::announced("−3 items")),
    ])).unwrap();
}

#[test]
fn focus_and_blur_preserve_the_region_digits_and_increment() {
    for tag in ["sd", "ur-u-nu-arab", "pa-u-nu-arab"] {
        let region = Language::parse(tag).unwrap();
        let formatted = if tag.contains("-nu-arab") { "١٬٢٣٤٫٥".into() }
            else { number_in(&region, Quantity::decimal(1234.5, 1).unwrap()) };
        let field_region = region.clone();
        let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let report = changes.clone();
        let mut app = Harness::rx(340.0, 180.0, move |cx| {
            let value = cx.input(1234.5);
            let binding = rx::components::Binding::split(move |cx| cx[value], move |cx, next| {
                report.borrow_mut().push(next);
                cx[value] = next;
            });
            craft_ui::env::provide(craft_ui::env::Region, field_region, move |_| {
                NumberInput::new(binding).label(Text::untranslated("Amount")).stepper(0.0, 5000.0, 0.1).fraction_digits(1)
            })
        });
        let field = Role::SpinButton.labeled("Amount");
        assert_eq!(app.text(field), formatted, "{tag}");
        app.press(Key::Tab).press(Key::Tab);
        assert_eq!(app.text(field), formatted, "{tag}");
        assert!(changes.borrow().is_empty(), "{tag}");
        app.click(Role::Button.labeled("Increase"));
        assert_eq!(&*changes.borrow(), &[1234.6], "{tag}");
    }
}

#[test]
fn formatted_spinbutton_value_changes_are_announced_only_while_focused() {
    let controlled = HostCell::new(2.0);
    let from_host = controlled.clone();
    let mut app = Harness::rx(340.0, 180.0, move |cx| {
        let value = cx.input(from_host.peek());
        cx.effect(move |cx| from_host.get(cx), move |cx, next| cx[value] = next);
        column().child(NumberInput::new(value).label(Text::untranslated("Amount"))
            .stepper(0.0, 10.0, 1.0).fraction_digits(0)
            .format_value_text(|value| format!("{value} items")))
            .child(Button::new(Text::untranslated("Other"))).into()
    });
    let field = Role::SpinButton.labeled("Amount");
    app.focus(field);
    controlled.set(3.0);
    app.advance(0.0);
    app.play(&Script::new("Announce focused changes", vec![
        Step::see("The announcement and the accessible text agree")
            .check(Check::says("Amount", "value text \"3 items\"")).check(Check::announced("3 items")),
    ])).unwrap();
    app.focus(Role::Button.labeled("Other"));
    controlled.set(4.0);
    app.advance(0.0);
    let speech = app.accessibility().into_iter().find(|n| n.role == Role::SpinButton).unwrap().value_text;
    assert_eq!(speech.as_deref(), Some("4 items"));
    assert!(!app.announcements().iter().any(|spoken| spoken == "4 items"));
}

#[test]
fn german_ungrouped_fields_reject_typed_grouping_and_accept_grouped_paste() {
    let mut app = Harness::rx(340.0, 180.0, |cx| {
        let value = cx.input(None::<f64>);
        craft_ui::env::provide(craft_ui::env::Region, Language::parse("de-DE").unwrap(), move |_| {
            column().child(NumberInput::new(value).label(Text::untranslated("Amount")).fraction_digits(0).grouping(false))
                .child(Button::new(Text::untranslated("Other")))
        })
    });
    app.play(&Script::new("Ungrouped German number field", vec![
        Step::new("a11y-focus:@Amount", "Focus the empty field"),
        Step::new("type:102", "Write the first digits"),
        Step::new("type:.", "Ignore the German grouping separator").check(Check::caret("102|")),
        Step::new("type:4", "Continue typing").check(Check::caret("1024|")),
        Step::new("key:ctrl-a", "Replace the typed value"),
        Step::new("paste:102.4", "Strip grouping from the pasted number").check(Check::caret("1024|")),
        Step::new("key:Tab", "Blur shows an ungrouped value").check(Check::text("@Amount", "1024")),
        Step::new("key:shift-Tab", "Return to the editor"),
        Step::new("key:ctrl-a", "Replace the value again"),
        Step::new("paste:1.024", "Accept standard German grouping on paste").check(Check::caret("1024|")),
        Step::new("key:Tab", "The display remains ungrouped").check(Check::text("@Amount", "1024")),
    ])).unwrap();
}

#[test]
fn paste_with_wrong_region_separators_keeps_the_number_and_its_digits() {
    for (tag, paste) in [("sd", "١,٢٣٤"), ("sd", "١،٢٣٤"), ("pa-u-nu-arab", "١,٢٣٤،٥"),
        ("ur-u-nu-arab", "١.٢٣٤،٥"), ("ur-u-nu-arab", "١.٥"), ("fr-FR", "1.000"), ("fa-IR", "۱.۲۳۴")]
    {
        let region = Language::parse(tag).unwrap();
        let formatted = number_in(&region, 42);
        let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let report = changes.clone();
        let mut app = Harness::rx(340.0, 180.0, move |cx| {
            let value = cx.input(42.0);
            let binding = rx::components::Binding::split(move |cx| cx[value], move |cx, next| {
                report.borrow_mut().push(next);
                cx[value] = next;
            });
            craft_ui::env::provide(craft_ui::env::Region, region, move |_| {
                column().child(NumberInput::new(binding).label(Text::untranslated("Amount")).fraction_digits(0))
                    .child(Button::new(Text::untranslated("Other")))
            })
        });
        let field = Role::TextInput.labeled("Amount");
        assert_eq!(app.text(field), formatted, "{tag}");
        app.focus(field).press_with(Key::Char('a'), Modifiers { control: true, ..Default::default() });
        app.send(craft_ui::input::Input::Paste(paste.into())).unwrap();
        assert_eq!(app.text(field), formatted, "{tag}: {paste}");
        app.press(Key::Tab);
        assert_eq!(app.text(field), formatted, "{tag}: {paste}");
        assert!(changes.borrow().is_empty(), "{tag}: {paste}");
    }
}

#[test]
fn validation_keeps_off_step_numbers_and_requires_a_value_on_submit() {
    let submissions = std::rc::Rc::new(std::cell::Cell::new(0));
    let report = submissions.clone();
    let mut app = Harness::rx(340.0, 220.0, move |cx| {
        craft_ui::rx::components::Form::new()
            .child(NumberInput::new(cx.input(Some(20.0))).label(Text::untranslated("Width")).fraction_digits(0)
                .stepper(10.0, 50.0, 10.0).validate_step().required())
            .child(Button::new(Text::untranslated("Save")).submit())
            .on_submit(move |_| report.set(report.get() + 1)).into()
    });
    let field = Role::SpinButton.labeled("Width");
    let submit = Role::Button.labeled("Save");
    let read = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == Role::SpinButton).unwrap();
    assert!(read(&app).required);
    assert!(!read(&app).invalid);
    for (typed, displayed, invalid) in [("1024", "1,024", true), ("30", "30", false),
        ("2", "2", true), ("31", "31", true), ("", "", true), ("30", "30", false)] {
        app.focus(field).press_with(Key::Char('a'), Modifiers { control: true, ..Default::default() });
        if typed.is_empty() { app.press(Key::Backspace); } else { app.type_text(typed); }
        app.press(Key::Tab);
        assert_eq!(app.text(field), displayed, "draft {typed}");
        let current = read(&app);
        assert_eq!(current.invalid, invalid, "draft {typed}");
        assert_eq!(current.described_by.is_some(), invalid, "draft {typed}");
        if invalid {
            let before = submissions.get();
            app.click(submit);
            assert!(read(&app).focused, "draft {typed}");
            assert_eq!(submissions.get(), before, "draft {typed}");
        }
    }
    app.click(submit);
    assert_eq!(submissions.get(), 1);
}

#[test]
fn partial_separators_restore_a_percent_unit_without_writing_a_value() {
    for separator in [".", ","] {
        let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let report = changes.clone();
        let mut app = Harness::rx(340.0, 180.0, move |cx| {
            let value = cx.input(1.0);
            let binding = Binding::split(move |cx| cx[value], move |cx, next| {
                report.borrow_mut().push(next);
                cx[value] = next;
            });
            NumberInput::new(binding).label(Text::untranslated("Amount")).fraction_digits(0)
                .stepper(1.0, 99.0, 1.0).number_affixes("", "%").into()
        });
        let field = Role::SpinButton.labeled("Amount");
        assert_eq!(app.text(field), "1%");
        app.focus(field).press_with(Key::Char('a'), Modifiers { control: true, ..Default::default() });
        app.press(Key::Backspace).type_text(separator);
        assert_eq!(app.text(field), separator);
        app.press(Key::Tab);
        assert_eq!(app.text(field), "1%");
        assert!(changes.borrow().is_empty());
    }
}

#[test]
fn a_lone_percentage_decimal_commits_zero_in_the_same_region() {
    let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let report = changes.clone();
    let mut app = Harness::rx(340.0, 180.0, move |cx| {
        let value = cx.input(0.05);
        let binding = Binding::split(move |cx| cx[value], move |cx, next| {
            report.borrow_mut().push(next);
            cx[value] = next;
        });
        column().child(NumberInput::new(binding).label(Text::untranslated("Amount")).fraction_digits(0).percentage())
            .child(Button::new(Text::untranslated("Other"))).into()
    });
    let field = Role::TextInput.labeled("Amount");
    assert_eq!(app.text(field), "5%");
    app.focus(field).press_with(Key::Char('a'), Modifiers { control: true, ..Default::default() });
    app.press(Key::Backspace).type_text(".");
    assert_eq!(app.text(field), ".");
    app.press(Key::Tab);
    assert_eq!(app.text(field), "0%");
    assert_eq!(&*changes.borrow(), &[0.0]);
}

#[test]
fn pasted_grouping_and_decimals_follow_the_locale_through_a_currency_change() {
    let currency = HostCell::new(false);
    let configured = currency.clone();
    let mut app = Harness::rx(380.0, 190.0, move |cx| {
        let value = cx.input(1024.0);
        dynamic(move |cx| configured.get(cx), move |_, use_currency| {
            let field = NumberInput::new(value).label(Text::untranslated("Amount"))
                .stepper(0.0, 10_000_000_000_000.0, 0.01);
            if use_currency { field.fraction_digits(2).number_affixes("$", "").into() }
            else { field.fraction_digits(0).into() }
        })
    });
    let field = Role::SpinButton.labeled("Amount");
    let paste_value = |app: &mut Harness, text: &str| {
        app.focus(field).press_with(Key::Char('a'), Modifiers { control: true, ..Default::default() });
        app.send(craft_ui::input::Input::Paste(text.into())).unwrap();
        app.press(Key::Enter);
    };
    paste_value(&mut app, "3.000.000,25");
    assert_eq!(app.text(field), "1,024");
    paste_value(&mut app, "3 000 000,25");
    assert_eq!(app.text(field), "300,000,025");
    currency.set(true);
    app.advance(0.0);
    paste_value(&mut app, "3 000 000,256789");
    assert_eq!(app.text(field), "$3,000,000,256,789.00");
    paste_value(&mut app, "1,000");
    assert_eq!(app.text(field), "$1,000.00");
    paste_value(&mut app, "1.000");
    assert_eq!(app.text(field), "$1.00");
}

#[test]
fn arabic_units_format_the_singular_and_dual_when_the_field_steps() {
    let region = Language::parse("ar-AE").unwrap();
    let unit_region = region.clone();
    let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let report = changes.clone();
    let mut app = Harness::rx(340.0, 180.0, move |cx| {
        let value = cx.input(0.0);
        let binding = Binding::split(move |cx| cx[value], move |cx, next| {
            report.borrow_mut().push(next);
            cx[value] = next;
        });
        craft_ui::env::provide(craft_ui::env::Region, region, move |_| {
            NumberInput::new(binding).label(Text::untranslated("Days")).fraction_digits(0).stepper(0.0, 90.0, 1.0)
                .format_value(move |value, digits| {
                    use craft_ui::intl::{PluralCategory, plural};
                    match plural(&unit_region, Quantity::decimal(value, 0).unwrap()) {
                        PluralCategory::One => "يوم".into(),
                        PluralCategory::Two => "يومان".into(),
                        PluralCategory::Few => format!("{digits} أيام"),
                        _ => format!("{digits} يوم"),
                    }
                })
        })
    });
    let field = Role::SpinButton.labeled("Days");
    app.press(Key::Tab).press(Key::Up);
    assert_eq!(app.text(field), "يوم");
    app.press(Key::Up);
    assert_eq!(app.text(field), "يومان");
    assert_eq!(&*changes.borrow(), &[1.0, 2.0]);
}

#[test]
fn a_pasted_currency_is_formatted_announced_and_committed() {
    let changes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let report = changes.clone();
    let mut app = Harness::rx(340.0, 180.0, move |cx| {
        let value = cx.input(200.0);
        let binding = Binding::split(move |cx| cx[value], move |cx, next| {
            report.borrow_mut().push(next);
            cx[value] = next;
        });
        NumberInput::new(binding).label(Text::untranslated("Amount")).stepper(0.0, 2000.0, 0.01)
            .fraction_digits(2).number_affixes("$", "").into()
    });
    app.play(&Script::new("Paste and announce currency", vec![
        Step::new("a11y-focus:@Amount", "Focus the formatted amount"),
        Step::new("key:ctrl-a", "Replace the current amount"),
        Step::new("key:Backspace", "Clear that draft"),
        Step::new("paste:1,024", "Paste a grouped number in the regional notation")
            .check(Check::text("@Amount", "$1,024.00")).check(Check::announced("$1,024.00")),
    ])).unwrap();
    assert_eq!(&*changes.borrow(), &[1024.0]);
}

/// What `app` says of `words`: how often it shows them, and how often the
/// change just made read them aloud.
fn said(app: &mut Harness, words: &str) -> (usize, usize) {
    let shown = app.texts().iter().filter(|t| t.as_str() == words).count();
    (shown, app.announcements().iter().filter(|t| t.as_str() == words).count())
}

const WRONG: &str = "Must be even";

fn odd(value: Option<f64>) -> Option<Text> { value.is_some_and(|v| v % 2.0 != 0.0).then(|| Text::untranslated(WRONG)) }

#[test]
fn an_error_shows_under_the_field_while_there_is_one() {
    // Plain, a stepper's row, and one that has errors of its own.
    for kind in 0..3 {
        let mut app = Harness::rx(340.0, 220.0, move |cx| {
            let value = cx.input(Some(2.0));
            let field = NumberInput::new(value).label(Text::untranslated("Amount")).fraction_digits(0).error(move |cx| odd(cx[value]));
            let field = match kind { 0 => field, 1 => field.stepper(0.0, 10.0, 1.0), _ => field.stepper(0.0, 10.0, 1.0).validate_step().required() };
            column().child(field).child(Button::new(Text::untranslated("Next"))).into()
        });
        let role = if kind == 0 { Role::TextInput } else { Role::SpinButton };
        let field = role.labeled("Amount");
        let read = |app: &Harness| app.accessibility().into_iter().find(|n| n.role == role).unwrap();
        let next = app.bounds("@Next");
        app.announcements();
        assert_eq!((said(&mut app, WRONG), read(&app).invalid), ((0, 0), false), "{kind}");
        app.focus(field).press_with(Key::Char('a'), Modifiers { control: true, ..Default::default() }).type_text("3");
        assert_eq!((said(&mut app, WRONG), read(&app).invalid), ((1, 1), true), "{kind}");
        assert_eq!(read(&app).description, WRONG, "{kind}");
        assert!(app.bounds(WRONG).y >= app.bounds(field).bottom(), "{kind}");
        assert!(app.bounds("@Next").y > next.y, "{kind}: it takes room");
        app.press(Key::Backspace).type_text("4");
        assert_eq!((said(&mut app, WRONG), read(&app).invalid), ((0, 0), false), "{kind}");
        assert_eq!(app.bounds("@Next"), next, "{kind}");
    }
}

#[test]
fn one_message_shows_when_the_range_is_wrong_too() {
    let mut app = Harness::rx(340.0, 220.0, move |cx| {
        let value = cx.input(Some(2.0));
        NumberInput::new(value).label(Text::untranslated("Amount")).fraction_digits(0)
            .stepper(0.0, 10.0, 1.0).validate_step().error(move |cx| odd(cx[value])).into()
    });
    let field = Role::SpinButton.labeled("Amount");
    let range = String::from(craft_ui::strings::KitMessage::NumberRangeError.english());
    for (typed, own, ranged) in [("13", 1, 0), ("12", 0, 1), ("4", 0, 0)] {
        app.focus(field).press_with(Key::Char('a'), Modifiers { control: true, ..Default::default() }).type_text(typed).press(Key::Tab);
        assert_eq!((said(&mut app, WRONG).0, said(&mut app, &range).0), (own, ranged), "{typed}");
        let node = app.accessibility().into_iter().find(|n| n.role == Role::SpinButton).unwrap();
        assert_eq!(node.description, if own == 1 { WRONG } else if ranged == 1 { &range } else { "" }, "{typed}");
    }
}

/// What the `Field` or `Fieldset` around it says already, it does not say
/// again; another message shows beside theirs.
#[test]
fn a_message_its_field_shows_is_not_shown_twice() {
    for around in 0..4 {
        for same in [true, false] {
            let outer = if same { WRONG } else { "Not this one" };
            let mut app = Harness::rx(340.0, 300.0, move |cx| {
                let value = cx.input(Some(2.0));
                let theirs = move |value| odd(value).map(|_| Text::untranslated(outer));
                let field = NumberInput::new(value).label(Text::untranslated("Amount")).fraction_digits(0).error(move |cx| odd(cx[value]));
                let label = Text::untranslated("Around");
                match around {
                    0 => Field::labelled(label).control(field).error(move |cx| theirs(cx[value])).into(),
                    1 => Field::control(label, field).error(move |cx| theirs(cx[value])).into(),
                    2 => Fieldset::new(label).child(field).error(move |cx| theirs(cx[value])).into(),
                    _ => Fieldset::new(label).child(Field::labelled(Text::untranslated("Amount")).control(field)).error(move |cx| theirs(cx[value])).into(),
                }
            });
            app.announcements();
            app.focus(Role::TextInput.labeled(if around == 0 { "Around" } else { "Amount" }));
            app.press(Key::End).press(Key::Backspace).type_text("3");
            assert!(app.accessibility().into_iter().find(|n| n.role == Role::TextInput).unwrap().invalid);
            assert_eq!(said(&mut app, WRONG), (1, 1), "around {around}, same {same}");
            assert_eq!(app.texts().iter().filter(|t| *t == outer).count(), 1, "around {around}, same {same}");
        }
    }
}

#[test]
fn nor_when_the_fieldset_around_its_field_says_it() {
    let mut app = Harness::rx(340.0, 300.0, |cx| {
        let value = cx.input(Some(3.0));
        let field = Field::labelled(Text::untranslated("Amount")).control(NumberInput::new(value).error(move |cx| odd(cx[value])));
        Fieldset::new(Text::untranslated("Around")).error(move |cx| odd(cx[value])).child(field.error(|_| Some(Text::untranslated("Not this one")))).into()
    });
    assert_eq!(said(&mut app, WRONG).0, 1);
    assert_eq!(said(&mut app, "Not this one").0, 1);
}

/// In a native form it waits, as the field's own errors do: for the submit
/// it holds back, or for the field to be left.
#[test]
fn a_native_form_shows_the_error_from_its_submit_or_as_the_field_is_left() {
    for leave in [false, true] {
        let saved = std::rc::Rc::new(std::cell::Cell::new(0));
        let report = saved.clone();
        let mut app = Harness::rx(340.0, 220.0, move |cx| {
            let value = cx.input(Some(3.0));
            Form::new()
                .child(NumberInput::new(value).label(Text::untranslated("Amount")).fraction_digits(0).error(move |cx| odd(cx[value])))
                .child(Button::new(Text::untranslated("Save")).submit())
                .on_submit(move |_| report.set(report.get() + 1)).into()
        });
        let field = Role::TextInput.labeled("Amount");
        app.announcements();
        assert_eq!(said(&mut app, WRONG), (0, 0));
        app.focus(field);
        assert_eq!(said(&mut app, WRONG), (0, 0));
        app.press(if leave { Key::Tab } else { Key::Enter });
        assert_eq!(said(&mut app, WRONG), (1, 1), "leave {leave}");
        app.click("@Save");
        assert_eq!(saved.get(), 0, "leave {leave}: held back");
        assert!(app.accessibility().iter().any(|n| n.role == Role::TextInput && n.focused && n.invalid));
        app.press(Key::End).press(Key::Backspace).type_text("4").click("@Save");
        assert_eq!((saved.get(), said(&mut app, WRONG)), (1, (0, 0)), "leave {leave}");
    }
}
