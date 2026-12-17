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

    // React Aria's `usePress`, `useHover`, `useLongPress` and focus-visible
    // on the button.

    const B: &str = "@Save changes";

    /// RA usePress: should fire press change events when moving pointer
    /// outside target (pointer and mouse events)
    #[test]
    fn the_press_follows_the_pointer_out_and_back() {
        play(Story::Button, vec![
            s("press:@Save changes", "Press the button and hold").check(C::pressed(B, true)),
            s("hover:#Ids::Value", "Move off it: it is not pressed").check(C::pressed(B, false)),
            s("hover:@Save changes", "Come back: pressed again").check(C::pressed(B, true)),
            s("release", "Let go on it: it presses").check(C::text("#Ids::Value", "Presses: 1")).check(C::pressed(B, false)),
            s("press:@Save changes", "Press again"),
            s("hover:#Ids::Value", "Move off it"),
            s("release", "Let go off it: no press").check(C::text("#Ids::Value", "Presses: 1")),
        ]);
    }

    /// RA usePress: should handle pointer cancel events
    #[test]
    fn a_cancelled_press_does_nothing() {
        play(Story::Button, vec![
            s("press:@Save changes", "Press the button").check(C::pressed(B, true)),
            s("cancel", "The host takes the press away").check(C::pressed(B, false)).check(C::text("#Ids::Value", "Presses: 0")),
            s("touch-hold:@Save changes", "A finger presses it").check(C::pressed(B, true)),
            s("cancel", "The touch is cancelled").check(C::pressed(B, false)).check(C::text("#Ids::Value", "Presses: 0")),
        ]);
    }

    /// RA usePress: should cancel press when moving outside and the
    /// shouldCancelOnPointerExit option is set (pointer and mouse events)
    #[test]
    fn a_press_that_ends_when_the_pointer_leaves() {
        play(Story::Button, [
            vec![
                s("click:#Arg::CancelOnExit", "End the press when the pointer leaves").check(C::checked("#Arg::CancelOnExit", true)),
                s("press:@Save changes", "Press the button").check(C::pressed(B, true)),
                s("hover:#Ids::Value", "Move off it").check(C::pressed(B, false)),
                s("hover:@Save changes", "Come back: the press is over").check(C::pressed(B, false)),
                s("release", "Let go on it: no press").check(C::text("#Ids::Value", "Presses: 0")),
            ],
            code_says(&[".cancel_press_on_exit()"]),
        ].concat());
    }

    /// RA usePress: should not focus the target on click if
    /// preventFocusOnPress is true (pointer, mouse and touch events)
    #[test]
    fn a_button_that_keeps_focus_where_it_is() {
        play(Story::Button, [
            vec![
                s("click:#Arg::KeepsFocus", "Keep focus off it on a press").check(C::focused("#Arg::KeepsFocus")),
                s("click:@Save changes", "Click it: it presses").check(C::text("#Ids::Value", "Presses: 1")).check(C::focused("#Arg::KeepsFocus")),
                s("tap:@Save changes", "Tap it").check(C::text("#Ids::Value", "Presses: 2")).check(C::focused("#Arg::KeepsFocus")),
            ],
            code_says(&[".keeps_focus()"]),
        ].concat());
    }

    /// RA usePress: should focus the target on touch by default; should
    /// fire press event when touchup close to the target
    #[test]
    fn a_tap_focuses_and_a_lift_just_off_it_presses() {
        play(Story::Button, vec![
            s("tap:@Save changes", "Tap the button").check(C::focused(B)).check(C::text("#Ids::Value", "Presses: 1")),
            s("touch-hold:@Save changes", "Rest a finger on it"),
            s("lift-near:@Save changes", "Lift it just past its edge: it presses").check(C::text("#Ids::Value", "Presses: 2")),
        ]);
    }

    /// RA usePress: keyboard events should handle modifier keys; should
    /// ignore repeating keyboard events
    #[test]
    fn keys_press_once_with_their_modifiers() {
        play(Story::Button, vec![
            s("click:@Save changes", "Press it").check(C::text("#Ids::Value", "Presses: 1")),
            s("key:shift-Enter", "Shift+Enter presses it, with Shift").check(C::text("#Ids::Value", "Presses: 2, Shift held")),
            s("key:Enter", "Enter presses it").check(C::text("#Ids::Value", "Presses: 3")),
            s("key-repeat:Enter", "Enter held repeats: no more presses").check(C::text("#Ids::Value", "Presses: 3")),
            s("key-repeat:Space", "Nor Space held").check(C::text("#Ids::Value", "Presses: 3")),
        ]);
    }

    /// RA useHover: should not fire hover events when pointerType is touch;
    /// should not visually change component when pointerType is touch;
    /// ignores emulated mouse events following touch events (pointer and
    /// mouse events); touch events: should not fire hover events, nor
    /// visually change the component
    #[test]
    fn a_finger_hovers_nothing() {
        play(Story::Button, vec![
            s("tap:@Save changes", "Tap the button").check(C::hovered(B, false)).check(C::text("#Ids::Value", "Presses: 1")),
            s("touch-hold:@Save changes", "Rest a finger on it").check(C::hovered(B, false)).check(C::pressed(B, true)),
            s("release", "Lift it").check(C::hovered(B, false)),
            s("hover:@Save changes", "A mouse over it hovers it").check(C::hovered(B, true)),
        ]);
    }

    /// RA useHover: mixed mouse and touch: should end mouse hover after
    /// touching another element; after touching the hovered element
    #[test]
    fn a_touch_ends_the_mouse_hover() {
        play(Story::Button, vec![
            s("hover:@Save changes", "Hover the button with the mouse").check(C::hovered(B, true)),
            s("tap:#Ids::Value", "Touch something else").check(C::hovered(B, false)),
            s("hover:@Save changes", "Hover it again").check(C::hovered(B, true)),
            s("tap:@Save changes", "Touch it").check(C::hovered(B, false)),
        ]);
    }

    /// RA useHover: does not handle hover events if disabled; should end
    /// hover when disabled (pointer and mouse events); mixed: should end
    /// mouse hover when disabled after a touch enters the hovered element
    #[test]
    fn a_disabled_button_takes_no_hover() {
        play(Story::Button, vec![
            s("click:#Arg::Disabled", "Disable the button").check(C::says("Save changes", "disabled")),
            s("hover:@Save changes", "Hover it: no hover").check(C::hovered(B, false)),
            s("key:Space", "Enable it again from its switch").check(C::never_says("Save changes", "disabled")),
            s("hover:@Save changes", "Hover it").check(C::hovered(B, true)),
            s("key:Space", "Disable it while hovered: the hover ends").check(C::hovered(B, false)),
            s("touch-hold:@Save changes", "A finger on it").check(C::hovered(B, false)),
            s("release", "Lift it: no press").check(C::text("#Ids::Value", "Presses: 0")),
        ]);
    }

    /// RA useLongPress: should perform a long press; should cancel other
    /// press events; should not cancel press events if pointer ends
    /// before timer; should cancel if pointer ends before timeout
    #[test]
    fn a_long_press() {
        play(Story::Button, [
            vec![
                s("click:Half a second", "Give it a long press").check(C::selected("Half a second")),
                s("long-press:@Save changes", "A finger held on it: a long press, not a press").check(C::text("#Ids::Count", "Long presses: 1")).check(C::text("#Ids::Value", "Presses: 0")),
                s("press:@Save changes", "The mouse held on it"),
                s("wait:600", "Past the threshold").check(C::text("#Ids::Count", "Long presses: 2")),
                s("release", "Let go: no press").check(C::text("#Ids::Value", "Presses: 0")),
                s("press:@Save changes", "Press it again (a step takes 400 ms)"),
                s("release", "Let go before the threshold: a press, no long press").check(C::text("#Ids::Value", "Presses: 1")).check(C::text("#Ids::Count", "Long presses: 2")),
                s("press:@Save changes", "Press and hold"),
                s("hover:#Ids::Value", "Move off it"),
                s("wait:600", "Past the threshold: moved off, no long press").check(C::text("#Ids::Count", "Long presses: 2")),
                s("release", "Let go"),
            ],
            code_says(&[".on_long_press(", ".long_press_threshold(500.0)"]),
        ].concat());
    }

    /// RA useLongPress: allows changing the threshold
    #[test]
    fn a_longer_threshold() {
        play(Story::Button, vec![
            s("click:A second", "A long press of a second").check(C::selected("A second")),
            s("press:@Save changes", "Hold it (a step takes 400 ms)"),
            s("wait:100", "Over half a second: not yet").check(C::text("#Ids::Count", "Long presses: 0")),
            s("wait:200", "Over a second: a long press").check(C::text("#Ids::Count", "Long presses: 1")),
            s("release", "Let go").check(C::text("#Ids::Value", "Presses: 0")),
        ]);
    }

    /// RA useLongPress: supports accessibilityDescription; does not show
    /// accessibilityDescription if disabled; if no onLongPress handler
    #[test]
    fn the_long_press_is_described() {
        play(Story::Button, vec![
            see("No long press: nothing described").check(C::never_says("Save changes", "described")),
            s("click:Half a second", "Give it a long press").check(C::says("Save changes", "described \"Long press for more ways to save\"")),
            s("click:#Arg::Disabled", "Disable it: the description goes").check(C::never_says("Save changes", "described")),
        ]);
    }

    /// RA useLongPress: should not fire any events for keyboard interactions
    #[test]
    fn keys_never_long_press() {
        play(Story::Button, vec![
            s("click:Half a second", "Give it a long press"),
            s("click:@Save changes", "Press it").check(C::text("#Ids::Value", "Presses: 1")),
            s("key:Enter", "Enter presses it").check(C::text("#Ids::Value", "Presses: 2")),
            s("key-repeat:Enter", "Held: no long press").check(C::text("#Ids::Count", "Long presses: 0")),
            s("wait:1200", "Nor later").check(C::text("#Ids::Count", "Long presses: 0")).check(C::text("#Ids::Value", "Presses: 2")),
        ]);
    }

    /// RAC Button: should support focus ring; should not have aria-disabled
    /// defined by default; useFocusVisible: returns positive and negative
    /// results after toggling browser tabs and windows
    #[test]
    fn a_ring_for_the_keyboard_and_none_for_the_pointer() {
        play(Story::Button, vec![
            see("Enabled, it is not exposed disabled").check(C::never_says("Save changes", "disabled")),
            s("click:@Save changes", "Click it: focused, no ring").check(C::focused(B)).check(C::ring(B, false)),
            s("deactivate", "Another window comes in front"),
            s("activate", "And goes: still no ring").check(C::focused(B)).check(C::ring(B, false)),
            s("key:shift-Tab", "Leave it by the keyboard"),
            s("key:Tab", "Come back: a ring").check(C::focused(B)).check(C::ring(B, true)),
            s("deactivate", "Another window comes in front"),
            s("activate", "And goes: the ring is still there").check(C::focused(B)).check(C::ring(B, true)),
        ]);
    }

    /// RAC Button: should support accessibility props (aria-current)
    #[test]
    fn the_current_button() {
        play(Story::Button, [
            vec![
                see("Not current").check(C::never_says("Save changes", "current")),
                s("click:#Arg::Current", "Make it the current one").check(C::says("Save changes", "current")),
            ],
            code_says(&[".current("]),
        ].concat());
    }

    /// RAC Button: displays a spinner when isPending prop is true; should
    /// prevent explicit mouse and keyboard form submission when isPending;
    /// disables press when in pending state for context
    #[test]
    fn a_busy_button_takes_no_press() {
        play(Story::Button, vec![
            s("click:@Save changes", "Press it").check(C::text("#Ids::Value", "Presses: 1")),
            s("click:#Arg::Loading", "Make it busy: a spinner, exposed disabled").check(C::says("Save changes", "disabled")),
            s("click:@Save changes", "Click it: nothing").check(C::text("#Ids::Value", "Presses: 1")),
            s("key:shift-Tab", "Go back to it by the keyboard"),
            s("key:Enter", "Enter: nothing").check(C::text("#Ids::Value", "Presses: 1")),
            s("key:Space", "Nor Space").check(C::text("#Ids::Value", "Presses: 1")),
        ]);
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
            s("click:@Bold", "Press it").check(C::aria("button \"Bold\" [pressed]")).check(C::text("#Ids::Value", "on")),
            s("key:Space", "Space presses it again").check(C::text("#Ids::Value", "off")).check(C::says("Bold", "not pressed")),
        ]);
    }

    /// RAC ToggleButton: should support selected state (aria-pressed)
    #[test]
    fn pressed_or_not() {
        play(Story::Toggle, vec![
            see("Off: not pressed").check(C::says("Bold", "not pressed")),
            s("click:@Bold", "Press it: pressed").check(C::says("Bold", "pressed")).check(C::aria("button \"Bold\" [pressed]")),
        ]);
    }

    /// RAC ToggleButton: should support focus ring
    #[test]
    fn a_ring_for_the_keyboard() {
        play(Story::Toggle, vec![
            s("click:@Bold", "Click it: no ring").check(C::ring("@Bold", false)),
            s("key:shift-Tab", "Leave it"),
            s("key:Tab", "Come back by the keyboard: a ring").check(C::focused("@Bold")).check(C::ring("@Bold", true)),
        ]);
    }

    /// RAC ToggleButton: should support disabled state
    #[test]
    fn a_disabled_toggle() {
        play(Story::Toggle, [
            vec![
                s("click:#Arg::Disabled", "Disable it").check(C::says("Bold", "disabled")),
                s("click:@Bold", "Click it: it stays off").check(C::text("#Ids::Value", "off")),
            ],
            code_says(&[".disabled("]),
        ].concat());
    }
}
