//! The Actions stories' tests: each opens its story on a desktop and a
//! phone and plays its steps there (`craft_ui_gallery::testing::play`).

use craft_ui_gallery::testing::*;

mod button {
    use super::*;

    /// Shows its label
    #[test]
    fn shows_its_label() {
        play(Story::Button, vec![see("The button shows its label").check(C::shows("Save changes")).check(C::selected("Primary"))]);
    }

    /// Variant and size
    #[test]
    fn variant_and_size() {
        play(Story::Button, [
            vec![
                s("click:Danger", "Choose the danger variant").check(C::selected("Danger")),
                s("click:Large", "Make it large").check(C::selected("Large")),
            ],
            code_says(&[".danger()", "Size::Large"]),
        ].concat());
    }

    /// Edit the label
    #[test]
    fn edit_the_label() {
        play(Story::Button, [
            vec![
                s("click:#Arg::Label", "Put the caret in the label").check(C::focused("#Arg::Label")),
                s("key:End", "Go to its end"),
                s("type: now", "Type more of it").check(C::shows("Save changes now")),
                s("key:Backspace", "Delete a letter").check(C::shows("Save changes no")),
                s("key:Backspace", "And another"),
                s("key:Backspace", "And another"),
                s("key:Backspace", "And the space").check(C::shows("Save changes")),
                s("key:shift-Home", "Select all of it"),
                s("type:Send", "Type over it").check(C::shows("Send")).check(C::hides("Save changes")),
            ],
            code_says(&["Button::new(\"Send\")"]),
        ].concat());
    }

    /// Icon and busy
    #[test]
    fn icon_and_busy() {
        play(Story::Button, [
            vec![
                s("click:#Arg::Icon", "Take the icon off").check(C::checked("#Arg::Icon", false)),
                s("click:#Arg::Loading", "Make it busy").check(C::checked("#Arg::Loading", true)),
            ],
            code_says(&[".loading("]),
        ].concat());
    }
}

mod tabs {
    use super::*;

    /// Choose a tab
    #[test]
    fn choose_a_tab() {
        play(Story::Tabs, vec![
            see("The first tab is chosen").check(C::selected("Overview")),
            s("click:Activity", "Choose a tab").check(C::selected("Activity")),
            s("key:Right", "The arrow key moves to the next").check(C::selected("Settings")),
            s("key:Right", "And from the last, round to the first").check(C::selected("Overview")),
            s("key:End", "End goes to the last").check(C::selected("Settings")),
        ]);
    }

    /// Style
    #[test]
    fn style() {
        play(Story::Tabs, [
            vec![
                s("click:Pill", "Show them as pills").check(C::selected("Pill")),
                s("click:Overview", "The tabs still choose").check(C::selected("Overview")),
                s("click:Segmented", "Show them segmented").check(C::selected("Segmented")),
            ],
            code_says(&[".segmented()"]),
        ].concat());
    }
}

mod toggle_group {
    use super::*;

    /// Any number
    #[test]
    fn any_number() {
        play(Story::ToggleGroup, vec![
            see("Nothing is on").check(C::text("#Ids::Subject", "Plain")),
            s("click:@Bold", "Turn bold on").check(C::selected("Bold")).check(C::text("#Ids::Subject", "Bold")),
            s("click:@Underline", "And underline").check(C::text("#Ids::Subject", "Bold, Underline")),
            s("click:@Italic", "And italic: kept in the buttons' order").check(C::text("#Ids::Subject", "Bold, Italic, Underline")),
            s("click:@Bold", "Turn bold off again").check(C::text("#Ids::Subject", "Italic, Underline")),
        ]);
    }

    /// One at a time
    #[test]
    fn one_at_a_time() {
        play(Story::ToggleGroup, [
            vec![
                s("click:One", "Choose one at a time").check(C::selected("One")).check(C::text("#Ids::Subject", "Bold")),
                s("click:@Italic", "Choose italic").check(C::selected("Italic")).check(C::text("#Ids::Subject", "Italic")),
                s("click:@Underline", "Choose underline: italic goes").check(C::text("#Ids::Subject", "Underline")),
            ],
            code_says(&[".selected(format)"]),
        ].concat());
    }

    /// Stacked
    #[test]
    fn stacked() {
        play(Story::ToggleGroup, [
            vec![s("click:#Arg::Vertical", "Stack them").check(C::checked("#Arg::Vertical", true))],
            code_says(&[".vertical()"]),
        ].concat());
    }
}

mod menu {
    use super::*;

    /// Choose an item
    #[test]
    fn choose_an_item() {
        play(Story::Menu, vec![
            s("click:File", "Open the menu").check(C::shows("Rename")).check(C::focused("@Rename"))
                .check(C::painted("@Delete", ColorToken::Danger)).check(C::unpainted("@Rename", ColorToken::Danger)).check(C::icons("@Rename", 1)),
            s("click:Delete", "Choose Delete").check(C::text("#Ids::Subject", "Chosen: Delete")).check(C::hides("Rename")),
        ]);
    }

    /// From the keyboard
    #[test]
    fn from_the_keyboard() {
        play(Story::Menu, vec![
            s("click:File", "Open the menu").check(C::focused("@Rename")),
            s("key:Down", "Down to Duplicate").check(C::focused("@Duplicate")),
            s("key:Enter", "Choose it").check(C::text("#Ids::Subject", "Chosen: Duplicate")),
        ]);
    }

    /// Not destructive
    #[test]
    fn not_destructive() {
        play(Story::Menu, [
            vec![
                s("click:#Arg::Destructive", "Draw Delete as the others").check(C::checked("#Arg::Destructive", false)),
                s("click:File", "Open the menu").check(C::unpainted("@Delete", ColorToken::Danger)),
                s("key:Escape", "Close it").check(C::hides("Rename")),
            ],
            code_says(&["MenuItem::new(\"Delete\").icon(IconName::Trash))"]),
        ].concat());
    }

    /// Without icons
    #[test]
    fn without_icons() {
        play(Story::Menu, [
            vec![
                s("click:#Arg::Icon", "Take the icons off").check(C::checked("#Arg::Icon", false)),
                s("click:File", "Open the menu").check(C::icons("@Rename", 0)).check(C::icons("@Delete", 0)),
                s("key:Escape", "Close it").check(C::hides("Rename")),
            ],
            code_says(&["MenuItem::new(\"Rename\"))"]),
        ].concat());
    }
}

mod toggle {
    use super::*;

    /// Press and release
    #[test]
    fn press_and_release() {
        play(Story::Toggle, vec![
            s("click:@Bold", "Press it").check(C::selected("Bold")).check(C::text("#Ids::Value", "on")),
            s("key:Space", "Space presses it again").check(C::text("#Ids::Value", "off")),
        ]);
    }
}
