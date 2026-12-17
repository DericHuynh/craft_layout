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

    /// RA Tabs: should support orientation
    #[test]
    fn vertical_tabs_move_with_up_and_down() {
        play(Story::Tabs, [
            vec![
                s("click:#Arg::Vertical", "Stack the tabs").check(C::checked("#Arg::Vertical", true)),
                s("click:Overview", "Take the first tab").check(C::selected("Overview")),
                s("key:Down", "Down moves to the next").check(C::selected("Activity")).check(C::focused("@Activity")),
                s("key:Right", "Right does not move").check(C::selected("Activity")),
                s("key:Up", "Up moves back").check(C::selected("Overview")),
                s("key:Up", "And from the first, round to the last").check(C::selected("Settings")),
            ],
            code_says(&[".vertical()"]),
        ].concat());
    }

    /// RA Tabs: allows user to change tab item selection via arrow keys
    /// with vertical tabs (rtl)
    #[test]
    fn right_to_left_tabs_run_the_other_way() {
        play(Story::Tabs, [
            vec![
                s("click:#Arg::Rtl", "Lay them out right to left").check(C::checked("#Arg::Rtl", true)),
                s("click:Overview", "Take the first tab").check(C::selected("Overview")),
                s("key:Left", "Left moves to the next").check(C::selected("Activity")),
                s("key:Right", "Right moves back").check(C::selected("Overview")),
                s("click:#Arg::Vertical", "Stack them"),
                s("click:Overview", "Take the first again"),
                s("key:Down", "Up and Down keep their way").check(C::selected("Activity")),
            ],
            code_says(&["Dir::Rtl"]),
        ].concat());
    }

    /// RA Tabs: does not wrap focus when shouldFocusWrap is false
    #[test]
    fn tabs_that_do_not_go_round() {
        play(Story::Tabs, [
            vec![
                s("click:#Arg::FocusWrap", "Stop at the ends").check(C::checked("#Arg::FocusWrap", false)),
                s("click:Settings", "Take the last tab").check(C::selected("Settings")),
                s("key:Right", "Right stays on it").check(C::selected("Settings")).check(C::focused("@Settings")),
                s("key:Home", "Home goes to the first").check(C::selected("Overview")),
                s("key:Left", "Left stays on it").check(C::selected("Overview")),
            ],
            code_says(&[".no_wrap()"]),
        ].concat());
    }

    /// RA Tabs: does not move focus with PageUp or PageDown
    #[test]
    fn page_keys_do_not_move() {
        play(Story::Tabs, vec![
            s("click:Activity", "Take a tab").check(C::selected("Activity")),
            s("key:PageDown", "Page Down stays").check(C::selected("Activity")).check(C::focused("@Activity")),
            s("key:PageUp", "Page Up stays").check(C::selected("Activity")).check(C::focused("@Activity")),
        ]);
    }

    /// RA Tabs: should support keyboardActivation=manual
    #[test]
    fn manual_activation() {
        play(Story::Tabs, [
            vec![
                s("click:#Arg::Manual", "Choose with Enter or Space").check(C::checked("#Arg::Manual", true)),
                s("click:Overview", "Take the first tab").check(C::selected("Overview")),
                s("key:Right", "Right moves focus alone").check(C::focused("@Activity")).check(C::selected("Overview")),
                s("key:Enter", "Enter chooses it").check(C::selected("Activity")),
                s("key:Right", "On to the last").check(C::focused("@Settings")).check(C::selected("Activity")),
                s("key:Space", "Space chooses it").check(C::selected("Settings")),
            ],
            code_says(&[".activation(Activation::Manual)"]),
        ].concat());
    }

    /// Arrows pass a disabled tab
    #[test]
    fn arrows_pass_a_disabled_tab() {
        play(Story::Tabs, [
            vec![
                s("click:#Arg::Disabled", "Disable Activity").check(C::checked("#Arg::Disabled", true)),
                s("click:Overview", "Take the first tab"),
                s("key:Right", "Right passes Activity").check(C::selected("Settings")),
                s("key:Left", "And Left").check(C::selected("Overview")),
            ],
            code_says(&[".disabled_tab(1, \"Activity\")"]),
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

    /// RA useMenuTrigger: should return default props for menu and menu
    /// trigger; AriaMenuTrigger: has default behavior (button renders, menu
    /// is closed); toggles the menu display on button click
    #[test]
    fn the_trigger_says_it_opens_a_menu() {
        play(Story::Menu, vec![
            see("The trigger opens a menu and is closed").check(C::popup("File", "menu")).check(C::expanded("File", false)).check(C::hides("Rename")),
            s("click:File", "A click opens it").check(C::expanded("File", true)).check(C::shows("Rename")),
            s("click:File", "Another closes it").check(C::expanded("File", false)).check(C::hides("Rename")),
        ]);
    }

    /// RA AriaMenuTrigger: can open the menu display via ArrowUp key
    #[test]
    fn up_opens_on_the_last_item() {
        play(Story::Menu, vec![
            s("click:File", "Open the menu"),
            s("key:Escape", "Close it: focus goes back to the trigger").check(C::hides("Rename")).check(C::focused("@File")),
            s("key:Up", "Up opens it on the last item").check(C::shows("Rename")).check(C::focused("@Delete")),
            s("key:Down", "Down goes round to the first").check(C::focused("@Rename")),
        ]);
    }

    /// RA Menu: should support separators
    #[test]
    fn separators_are_exposed() {
        play(Story::Menu, vec![
            s("click:File", "Open the menu").check(C::aria("separator")),
        ]);
    }

    /// Typing a letter moves to the item it starts; the same letter again
    /// goes on to the next
    #[test]
    fn typing_finds_an_item() {
        play(Story::Menu, vec![
            s("click:File", "Open the menu").check(C::focused("@Rename")),
            s("key:d", "D goes to Duplicate").check(C::focused("@Duplicate")),
            s("key:d", "D again goes on to Delete").check(C::focused("@Delete")),
            s("wait:1100", "A pause starts a new search"),
            s("key:r", "R finds Rename").check(C::focused("@Rename")),
        ]);
    }

    /// RA Menu: should support selection state
    #[test]
    fn checked_and_radio_items() {
        play(Story::Menu, [
            vec![
                s("click:#Arg::Submenu", "Add a check item and a submenu").check(C::checked("#Arg::Submenu", true)),
                s("click:File", "Open the menu").check(C::aria("menuitemcheckbox \"Word wrap\"")).check(C::checked("Word wrap", false)).check(C::popup("Sort by", "menu")),
                s("click:Word wrap", "Turn word wrap on").check(C::text("#Ids::Value", "Wrap: on, sort by name")),
                s("click:File", "Open the menu again").check(C::checked("Word wrap", true)),
                s("click:Sort by", "Open the submenu").check(C::aria("menuitemradio \"Name\"")).check(C::checked("Name", true)).check(C::checked("Date", false)),
                s("click:Date", "Sort by date").check(C::text("#Ids::Value", "Wrap: on, sort by date")),
            ],
            code_says(&[".check_item(\"Word wrap\"", ".radio_item(\"Date\""]),
        ].concat());
    }

    /// RA AriaMenuTrigger: should close current submenu with Escape; Menu >
    /// Submenus: should restore focus to menu trigger if submenu is closed
    /// with Escape key
    #[test]
    fn escape_closes_the_submenu_alone() {
        play(Story::Menu, vec![
            s("click:#Arg::Submenu", "Add a submenu"),
            s("click:File", "Open the menu").check(C::focused("@Rename")),
            s("key:End", "End goes to Delete").check(C::focused("@Delete")),
            s("key:Up", "Up to Sort by").check(C::focused("@Sort by")),
            s("key:Right", "Right opens the submenu").check(C::focused("@Name")).check(C::expanded("Sort by", true)),
            s("key:Escape", "Escape closes the submenu alone").check(C::hides("Date")).check(C::shows("Rename")).check(C::focused("@Sort by")),
            s("key:Right", "Open it again"),
            s("key:Left", "Left closes it too").check(C::hides("Date")).check(C::focused("@Sort by")),
        ]);
    }

    /// Right to left, Left opens a submenu and Right closes it
    #[test]
    fn right_to_left_submenus() {
        play(Story::Menu, [
            vec![
                s("click:#Arg::Submenu", "Add a submenu"),
                s("click:#Arg::Rtl", "Lay it out right to left").check(C::checked("#Arg::Rtl", true)),
                s("click:File", "Open the menu"),
                s("key:End", "End goes to Delete"),
                s("key:Up", "Up to Sort by").check(C::focused("@Sort by")),
                s("key:Right", "Right does not open it, nor move").check(C::hides("Date")).check(C::focused("@Sort by")),
                s("key:Left", "Left opens it").check(C::focused("@Name")),
                s("key:Right", "Right closes it").check(C::hides("Date")).check(C::focused("@Sort by")),
            ],
            code_says(&["Dir::Rtl"]),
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
