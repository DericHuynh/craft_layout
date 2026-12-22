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

    /// RA useFocus: should fire onBlur when a focused element is disabled;
    /// useFocusWithin: should fire onBlur when a focused element is
    /// disabled
    #[test]
    fn a_focused_button_disabled_loses_focus() {
        play(Story::Button, [
            vec![
                s("click:#Arg::DisableOnPress", "Disable it once pressed").check(C::checked("#Arg::DisableOnPress", true)),
                s("press:@Save changes", "Press it and hold: it has focus").check(C::focused(B)).check(C::within("#Ids::Group", true)),
                s("release", "Let go: pressed, it turns disabled and loses focus").check(C::says("Save changes", "disabled")).check(C::unfocused(B)).check(C::within("#Ids::Group", false)),
            ],
            code_says(&["cx[disabled] = true"]),
        ].concat());
    }

    /// RA Focusable: supports autoFocus
    #[test]
    fn a_button_that_takes_focus_as_it_shows() {
        play(Story::Button, [
            vec![
                see("It does not take focus").check(C::unfocused(B)),
                s("click:#Arg::AutoFocus", "Make it take focus as it shows: it does, with a ring").check(C::focused(B)).check(C::ring(B, true)),
            ],
            code_says(&[".auto_focus()"]),
        ].concat());
    }

    /// RA usePress: keyboard events: should handle when focus moves between
    /// keydown and keyup (each key press ends its press)
    #[test]
    fn each_key_press_ends_its_press() {
        play(Story::Button, vec![
            s("click:@Save changes", "Press it").check(C::text("#Ids::Value", "Presses: 1")),
            s("key:Space", "Space presses it, and the press ends").check(C::text("#Ids::Value", "Presses: 2")).check(C::pressed(B, false)),
            s("key:Space", "Again").check(C::text("#Ids::Value", "Presses: 3")).check(C::pressed(B, false)),
        ]);
    }

    /// RA usePress: touch events: should fire press change events when
    /// moving touch outside target
    #[test]
    fn the_press_follows_a_finger_out_and_back() {
        play(Story::Button, vec![
            s("touch-hold:@Save changes", "A finger on it").check(C::pressed(B, true)),
            s("touch-move:#Ids::Count", "Slide off it, where nothing scrolls: not pressed").check(C::pressed(B, false)),
            s("touch-move:@Save changes", "Back on it: pressed").check(C::pressed(B, true)),
            s("release", "Lift it on it: it presses").check(C::text("#Ids::Value", "Presses: 1")),
            s("touch-hold:@Save changes", "Again"),
            s("touch-move:#Ids::Count", "Slide off"),
            s("release", "Lift it off: no press").check(C::text("#Ids::Value", "Presses: 1")),
        ]);
    }

    /// RA usePress: touch events: should cancel press when moving outside
    /// and the shouldCancelOnPointerExit option is set
    #[test]
    fn a_finger_that_leaves_ends_the_press() {
        play(Story::Button, vec![
            s("click:#Arg::CancelOnExit", "End the press when it leaves"),
            s("touch-hold:@Save changes", "A finger on it").check(C::pressed(B, true)),
            s("touch-move:#Ids::Count", "Slide off").check(C::pressed(B, false)),
            s("touch-move:@Save changes", "Back on: the press is over").check(C::pressed(B, false)),
            s("release", "Lift it: no press").check(C::text("#Ids::Value", "Presses: 0")),
        ]);
    }

    /// RA usePress: touch events: should not cancel press after scroll
    /// events in unrelated scrollable regions
    #[test]
    fn scrolling_elsewhere_keeps_the_press() {
        play(Story::Button, vec![
            s("touch-hold:@Save changes", "A finger on it").check(C::pressed(B, true)),
            s("scroll:#Arg::Label:40", "Something else scrolls"),
            s("lift-near:@Save changes", "Lift it: it presses").check(C::text("#Ids::Value", "Presses: 1")),
        ]);
    }

    /// RA usePress: pointer events: should fire press event when pointerup
    /// close to the target (the pointer's contact area still over it)
    #[test]
    fn a_release_whose_contact_still_covers_it_presses() {
        play(Story::Button, vec![
            s("press:@Save changes", "A mouse presses it"),
            s("lift-near:@Save changes", "And lets go just off it: no press").check(C::text("#Ids::Value", "Presses: 0")),
            s("contact:20,20", "A pen, its tip 20 pixels across"),
            s("press:@Save changes", "Presses it"),
            s("lift-near:@Save changes", "And lifts just off it: its tip still covers it, so it presses").check(C::text("#Ids::Value", "Presses: 1")),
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

mod shortcuts {
    //! React Aria's `useKeyboard` shortcuts, as an element's own keys.
    use super::*;


    /// The keys to bind: the field emptied and `keys` typed.
    fn keys(select_all: &'static str, keys: &'static str) -> Vec<Step> {
        vec![s("click:#Arg::Keys", "Into the keys"), s(select_all, "Select them"), s(keys, "Type the shortcut")]
    }

    /// RA useKeyboard: shortcuts: ignores repeated keydown events by
    /// default (allowRepeats: false); handles repeated keydown events when
    /// allowRepeats is true
    #[test]
    fn a_held_key_repeats_only_when_asked() {
        play(Story::Shortcuts, [
            vec![
                s("click:@Keyboard area", "Focus the area"),
                s("key:ctrl-s", "Control+S runs it").check(C::text("#Ids::Value", "Ran 1 times")),
                s("key-repeat:ctrl-s", "Held, it does not run again").check(C::text("#Ids::Value", "Ran 1 times")),
                s("click:#Arg::Repeats", "Let it repeat"),
                s("click:@Keyboard area", "Back to the area"),
                s("key-repeat:ctrl-s", "Held, it runs again").check(C::text("#Ids::Value", "Ran 2 times")),
            ],
            code_says(&[".repeating()"]),
        ].concat());
    }

    /// RA useKeyboard: shortcuts: ignores composing keydown events by
    /// default (allowComposing: false); handles composing keydown events
    /// when allowComposing is true
    #[test]
    fn an_input_methods_keys_run_only_what_asks() {
        play(Story::Shortcuts, [
            vec![
                s("click:@Keyboard area", "Focus the area"),
                s("key-composing:ctrl-s", "Composing: the input method's, it does not run").check(C::text("#Ids::Value", "Ran 0 times")),
                s("click:#Arg::Composing", "Let it run while composing"),
                s("click:@Keyboard area", "Back to the area"),
                s("key-composing:ctrl-s", "Now it runs").check(C::text("#Ids::Value", "Ran 1 times")),
            ],
            code_says(&[".while_composing()"]),
        ].concat());
    }

    /// RA useKeyboard: shortcuts: Mac (Mod = Meta): plain key ignores meta
    #[test]
    fn a_plain_key_is_not_one_with_command() {
        play(Story::Shortcuts, [
            vec![s("click:#Arg::Keys", "Into the keys"), s("key:ctrl-a", "Select them"), s("type:s", "Bind the plain S")],
            vec![
                s("click:#Arg::Mac", "Mac keys"),
                s("click:@Keyboard area", "Focus the area"),
                s("key:cmd-s", "Command+S: not the plain S").check(C::text("#Ids::Value", "Ran 0 times")),
                s("key:s", "S runs it").check(C::text(AREA_VALUE, "Ran 1 times")),
            ],
        ].concat());
    }

    const AREA_VALUE: &str = "#Ids::Value";

    /// RA useKeyboard: shortcuts: Mac (Mod = Meta): Control+Shift distinct
    /// from Mod+Shift
    #[test]
    fn control_is_not_command_on_a_mac() {
        play(Story::Shortcuts, [
            keys("key:ctrl-a", "type:mod-shift-a"),
            vec![
                s("click:#Arg::Mac", "Mac keys"),
                s("click:@Keyboard area", "Focus the area"),
                s("key:cmd-shift-a", "Command+Shift+A is Mod+Shift+A").check(C::text(AREA_VALUE, "Ran 1 times")),
                s("key:ctrl-shift-a", "Control+Shift+A is not").check(C::text(AREA_VALUE, "Ran 1 times")),
            ],
            keys("key:cmd-a", "type:ctrl-shift-a"),
            vec![
                s("click:@Keyboard area", "Back to the area"),
                s("key:ctrl-shift-a", "Control+Shift+A runs the Control one").check(C::text(AREA_VALUE, "Ran 2 times")),
                s("key:cmd-shift-a", "Command+Shift+A does not").check(C::text(AREA_VALUE, "Ran 2 times")),
            ],
        ].concat());
    }

    /// RA useKeyboard: shortcuts: Mac (Mod = Meta): Meta+Control+Alt
    /// combination
    #[test]
    fn three_modifiers_match_exactly() {
        play(Story::Shortcuts, [
            keys("key:ctrl-a", "type:cmd-ctrl-alt-z"),
            vec![
                s("click:#Arg::Mac", "Mac keys"),
                s("click:@Keyboard area", "Focus the area"),
                s("key:cmd-ctrl-alt-z", "All three and Z").check(C::text(AREA_VALUE, "Ran 1 times")),
                s("key:cmd-ctrl-z", "Two of them: no").check(C::text(AREA_VALUE, "Ran 1 times")),
            ],
        ].concat());
    }

    /// RA useKeyboard: shortcuts: Mac (Mod = Meta): Shift+Alt and key
    /// aliases
    #[test]
    fn shift_alt_and_a_key_by_another_name() {
        play(Story::Shortcuts, [
            keys("key:ctrl-a", "type:shift-alt-down"),
            vec![
                s("click:#Arg::Mac", "Mac keys"),
                s("click:@Keyboard area", "Focus the area"),
                s("key:shift-alt-Down", "Shift+Option+Down, written \"down\"").check(C::text(AREA_VALUE, "Ran 1 times")),
            ],
        ].concat());
    }

    /// RA useKeyboard: shortcuts: Mac (Mod = Meta): Mod+Shift+a matches
    /// only that binding, not Mod+a
    #[test]
    fn shift_makes_another_shortcut() {
        play(Story::Shortcuts, [
            keys("key:ctrl-a", "type:mod-a"),
            vec![
                s("click:#Arg::Mac", "Mac keys"),
                s("click:@Keyboard area", "Focus the area"),
                s("key:cmd-shift-a", "Command+Shift+A is not Mod+A").check(C::text(AREA_VALUE, "Ran 0 times")),
                s("key:cmd-a", "Command+A is").check(C::text(AREA_VALUE, "Ran 1 times")),
            ],
        ].concat());
    }
}

mod tabs {
    use super::*;

    #[test]
    fn linked_tabs_keep_their_role_address_and_selection() {
        play(Story::Tabs, vec![
            s("click:#Arg::LinkedTabs", "Show linked tabs").check(C::selected("Overview"))
                .check(C::aria_tree("- tablist:\n  - tab \"Overview\" [selected]\n  - tab \"Activity\"\n  - tab \"Settings\""))
                .check(C::href("Overview", "https://example.com/overview"))
                .check(C::href("Activity", "https://example.com/activity"))
                .check(C::href("Settings", "https://example.com/settings")),
            s("click:@Activity", "Pick the linked tab by pointer").check(C::selected("Activity"))
                .check(C::opened_exactly("https://example.com/activity")),
            s("key:Right", "Automatic activation follows the arrow to its destination")
                .check(C::focused("@Settings")).check(C::selected("Settings"))
                .check(C::opened_exactly("https://example.com/activity https://example.com/settings")),
        ]);
    }

    #[test]
    fn a_linked_tab_opens_once_when_the_click_finishes() {
        play(Story::Tabs, vec![
            s("click:#Arg::LinkedTabs", "Show linked tabs"),
            s("press:@Activity", "Hold the pointer on Activity").check(C::selected("Overview")).check(C::opened_exactly("")),
            s("hover:@Overview", "Move outside Activity with the pointer held").check(C::selected("Overview")).check(C::opened_exactly("")),
            s("hover:@Activity", "Return to Activity while still held").check(C::selected("Overview")).check(C::opened_exactly("")),
            s("release", "Finish the click on Activity").check(C::selected("Activity")).check(C::opened_exactly("https://example.com/activity")),
            s("press:@Overview", "Start another press"),
            s("hover:@Settings", "Move away before releasing"),
            s("release", "An abandoned press stays on Activity").check(C::selected("Activity")).check(C::opened_exactly("https://example.com/activity")),
        ]);
    }

    #[test]
    fn tabs_show_keyboard_focus() {
        play(Story::Tabs, vec![
            s("click:@Overview", "Pointer focus").check(C::focused("@Overview")).check(C::ring("@Overview", false)),
            s("key:Right", "Keyboard focus").check(C::focused("@Activity")).check(C::ring("@Activity", true)),
            s("key:Tab", "Tab out of the tab list").check(C::ring("@Activity", false)),
        ]);
    }

    #[test]
    fn the_first_enabled_tab_is_selected_when_there_is_no_selection() {
        play(Story::Tabs, vec![
            s("click:First tab disabled", "Disable the first tab before a choice is made")
                .check(C::aria("tab \"Overview\" [disabled]")).check(C::selected("Activity")),
        ]);
    }

    #[test]
    fn an_entire_disabled_tab_list_cannot_be_focused() {
        play(Story::Tabs, vec![
            s("click:All tabs disabled", "Disable all tabs before a choice is made")
                .check(C::says("Overview", "disabled")).check(C::says("Activity", "disabled")).check(C::says("Settings", "disabled"))
                .check(C::selected("Overview")),
            s("click:@Activity", "Disabled tabs refuse focus and activation")
                .check(C::unfocused("@Activity")).check(C::selected("Overview")),
        ]);
    }

    #[test]
    fn the_active_panel_has_a_name_and_a_tab_that_controls_it() {
        play(Story::Tabs, vec![
            s("click:#Arg::Panels", "Show the panels").check(C::aria("tabpanel \"Overview\""))
                .check(C::controls("Overview", "tabpanel", "Overview")),
            s("click:@Activity", "Show the panel with an explicit label").check(C::aria("tabpanel \"Activity log\""))
                .check(C::controls("Activity", "tabpanel", "Activity log")).check(C::no_aria("tabpanel \"Overview\"")),
        ]);
    }

    #[test]
    fn nested_tabs_keep_their_own_arrow_keys() {
        play(Story::Tabs, vec![
            s("click:#Arg::Panels", "Show the nested tab list in Overview").check(C::selected("Overview")).check(C::selected("Summary")),
            s("click:@Summary", "Focus the nested tab list"),
            s("key:Right", "Change only the nested selection").check(C::selected("Details")).check(C::selected("Overview")),
            s("click:@Overview", "Focus the outer tab list"),
            s("key:Right", "Change the outer selection").check(C::selected("Activity")).check(C::no_aria("tab \"Details\"")),
            s("key:Left", "Return to the nested tab list").check(C::selected("Overview")).check(C::selected("Details")),
        ]);
    }

    #[test]
    fn a_tabs_tooltip_is_shown_and_describes_the_tab() {
        play(Story::Tabs, vec![
            s("click:#Arg::Panels", "Show the tabs with panels"),
            s("hover:@Settings", "Hover the tab with a tooltip"),
            s("wait:1000", "Wait for the tooltip").check(C::aria("tooltip \"Settings for this workspace\""))
                .check(C::described("Settings", "Settings for this workspace")),
        ]);
    }

    #[test]
    fn a_menu_inside_a_panel_keeps_its_arrow_keys() {
        play(Story::Tabs, vec![
            s("click:#Arg::Panels", "Show the panels"),
            s("click:@Activity", "Show the activity panel"),
            s("click:@File", "Open its menu").check(C::aria("menuitem \"Rename\"")).check(C::aria("menuitem \"Duplicate\"")),
            s("key:Down", "Move within the menu").check(C::active("Duplicate")).check(C::selected("Activity")),
            s("key:Escape", "Dismiss it").check(C::focused("@File")).check(C::hides("@Duplicate")),
        ]);
    }

    #[test]
    fn a_select_inside_a_panel_keeps_its_arrow_keys() {
        play(Story::Tabs, vec![
            s("click:#Arg::Panels", "Show the panels"),
            s("click:@Activity", "Show the activity panel"),
            s("click:@Fruit", "Open its select").check(C::aria("option \"Apple\""))
                .check(C::aria("option \"Banana\"")).check(C::aria("option \"Cherry\"")),
            s("key:Down", "Move within the select").check(C::active("Banana")).check(C::selected("Activity")),
            s("key:Escape", "Dismiss it").check(C::focused("@Fruit")).check(C::hides("@Banana")),
        ]);
    }

    #[test]
    fn a_combobox_inside_a_panel_keeps_its_arrow_keys() {
        play(Story::Tabs, vec![
            s("click:#Arg::Panels", "Show the panels"),
            s("click:@Activity", "Show the activity panel"),
            s("click:@Vegetables", "Focus its combobox"),
            s("key:Down", "Open its list").check(C::active("Carrot")).check(C::aria("option \"Pea\"")).check(C::aria("option \"Broccoli\"")),
            s("key:Down", "Move within the combobox").check(C::active("Pea")).check(C::selected("Activity")),
            s("key:Escape", "Dismiss it").check(C::focused("@Vegetables")).check(C::hides("@Pea")),
        ]);
    }

    #[test]
    fn a_popover_dialog_inside_a_panel_returns_focus_to_its_trigger() {
        play(Story::Tabs, vec![
            s("click:#Arg::Panels", "Show the panels"),
            s("click:@Settings", "Show the settings panel"),
            s("click:@Filter by", "Open its dialog").check(C::aria_tree("- dialog \"Filter by\":\n  - button \"Cancel\"\n  - button \"Save\""))
                .check(C::focused("@Cancel")),
            s("key:Tab", "Move between the dialog's controls").check(C::focused("@Save")).check(C::selected("Settings")),
            s("key:Escape", "Dismiss the dialog").check(C::focused("@Filter by")).check(C::no_aria("dialog \"Filter by\"")),
        ]);
    }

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
            s("click:@Bold", "Turn bold on").check(C::checked("Bold", true)).check(C::text("#Ids::Subject", "Bold")),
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
                s("click:@Italic", "Choose italic").check(C::checked("Italic", true)).check(C::text("#Ids::Subject", "Italic")),
                s("click:@Underline", "Choose underline: italic goes").check(C::text("#Ids::Subject", "Underline")),
            ],
            code_says(&[".selected(format)"]),
        ].concat());
    }

    /// Stacked
    #[test]
    fn stacked() {
        play(Story::ToggleGroup, [
            vec![s("click:#Arg::Vertical", "Stack them").check(C::checked("#Arg::Vertical", true)).check(C::says("Text style", "vertical"))],
            code_says(&[".vertical()"]),
        ].concat());
    }

    /// RAC ToggleButtonGroup: should support uncontrolled multiple
    /// selection (a toolbar of toggle buttons, each pressed or not)
    #[test]
    fn any_number_is_a_toolbar_of_toggles() {
        play(Story::ToggleGroup, vec![
            see("A named toolbar of buttons, none pressed").check(C::aria("toolbar \"Text style\"")).check(C::aria("button \"Bold\"")).check(C::checked("Bold", false)),
            s("click:@Italic", "Press italic").check(C::aria("button \"Italic\" [pressed]")).check(C::checked("Bold", false)),
            s("click:@Bold", "And bold").check(C::aria("button \"Bold\" [pressed]")).check(C::checked("Italic", true)),
        ]);
    }

    /// RAC ToggleButtonGroup: should support uncontrolled single selection
    /// (a radio group of radios, the chosen one checked)
    #[test]
    fn one_at_a_time_is_a_radio_group() {
        play(Story::ToggleGroup, vec![
            s("click:One", "One at a time").check(C::aria("radiogroup \"Text style\"")).check(C::aria("radio \"Bold\" [checked]")).check(C::checked("Italic", false)),
            s("click:@Italic", "Choose italic").check(C::aria("radio \"Italic\" [checked]")).check(C::checked("Bold", false)),
        ]);
    }

    /// RAC ToggleButtonGroup: should support horizontal and vertical
    /// keyboard navigation
    #[test]
    fn arrows_move_between_them() {
        play(Story::ToggleGroup, vec![
            s("click:@Bold", "Press bold: focus on it").check(C::focused("@Bold")),
            s("key:Right", "Right: italic, nothing else changes").check(C::focused("@Italic")).check(C::text("#Ids::Subject", "Bold")),
            s("key:Left", "Left: back to bold").check(C::focused("@Bold")),
            s("click:#Arg::Vertical", "Stack them"),
            s("click:@Bold", "Bold again").check(C::focused("@Bold")),
            s("key:Down", "Down: italic").check(C::focused("@Italic")),
            s("key:Up", "Up: bold").check(C::focused("@Bold")),
        ]);
    }

    /// RAC ToggleButtonGroup: should support disabled state
    #[test]
    fn disabled_with_all_its_buttons() {
        play(Story::ToggleGroup, [
            vec![
                s("click:#Arg::Disabled", "Disable the group").check(C::says("Text style", "disabled"))
                    .check(C::says("Bold", "disabled")).check(C::says("Italic", "disabled")).check(C::says("Underline", "disabled"))
                    .check(C::never_says("Bold", "tab stop")).check(C::never_says("Italic", "tab stop")).check(C::never_says("Underline", "tab stop")),
                s("click:@Bold", "A press does nothing").check(C::text("#Ids::Subject", "Plain")).check(C::unfocused("@Bold")),
            ],
            code_says(&[".disabled(|_| true)"]),
        ].concat());
    }
}

mod drop_zone {
    use super::*;

    #[test]
    fn a_focusable_source_with_dragging_disabled_cannot_start_a_keyboard_drag() {
        play(Story::DropZone, vec![
            s("click:#Arg::Drag", "Turn off dragging at the source"),
            s("click:@Drag this note", "The item still takes focus").check(C::focused("@Drag this note"))
                .check(C::never_says("Drag this note", "described")),
            s("key:Enter", "Enter cannot begin a drag").check(C::focused("@Drag this note"))
                .check(C::text("#Ids::Group", "0")),
            s("key:Tab", "The target is reached by normal keyboard navigation").check(C::focused("@Drop notes here")),
            s("key:Enter", "There is no drag to complete").check(C::text("#Ids::Group", "0"))
                .check(C::text("#Ids::Value", "Nothing dropped")).check(C::text("#Ids::Inner", "Nothing dropped")),
        ]);
    }

    #[test]
    fn a_file_drag_offers_mime_types_before_any_files_are_delivered() {
        play(Story::DropZone, vec![
            s("click:@Move plain-text files", "Accept a move only when the file offer contains plain text alone"),
            s("file-drag-preview:move:text/plain -> #Ids::DropTarget", "Enter the drop target with a plain-text file")
                .check(C::painted("#Ids::DropTarget", ColorToken::Ring)).check(C::text("#Ids::Value", "Nothing dropped")).check(C::text("#Ids::Inner", "Nothing dropped")),
            s("file-drag-preview:cancel:text/html -> #Ids::DropTarget", "Decline an HTML file before delivery")
                .check(C::unpainted("#Ids::DropTarget", ColorToken::Ring)).check(C::text("#Ids::Value", "Nothing dropped")),
            s("file-drag-preview:cancel:text/plain|text/html -> #Ids::DropTarget", "The policy receives both types in a mixed offer")
                .check(C::text("#Ids::Value", "Nothing dropped")),
        ]);
    }

    #[test]
    fn a_drop_target_can_override_the_operation_or_decline_a_pointer_drag() {
        play(Story::DropZone, vec![
            s("click:Request copy", "The destination requests a copy"),
            s("drag-hold:@Drag this note -> #Ids::DropTarget", "Hold over the target")
                .check(C::outline("#Ids::DropTarget", true)),
            s("release", "Both sides receive the chosen copy operation")
                .check(C::text("#Ids::Count", "Copied")).check(C::text("#Ids::Inner", "Copied")),
            s("click:Refuse the drop", "The same destination now declines the drop"),
            s("drag-hold:@Drag this note -> #Ids::DropTarget", "It remains inactive while hovered")
                .check(C::outline("#Ids::DropTarget", false)),
            s("release", "No second drop occurs and the source records cancellation")
                .check(C::text("#Ids::Count", "Copied")).check(C::text("#Ids::Inner", "Canceled")),
        ]);
    }

    #[test]
    fn a_keyboard_drop_uses_the_operation_selected_by_the_target() {
        play(Story::DropZone, vec![
            s("click:Request copy", "Request a copy instead of the usual move"),
            s("click:@Drag this note", "Focus the source"),
            s("key:Enter", "Start the drag").check(C::focused("@Drop notes here")),
            s("key:Enter", "Drop the note using the target's requested operation")
                .check(C::text("#Ids::Value", "Drag this note")).check(C::text("#Ids::Count", "Copied"))
                .check(C::text("#Ids::Inner", "Copied")),
        ]);
    }

    #[test]
    fn a_keyboard_drag_hides_a_refusing_target_until_the_drop_ends() {
        play(Story::DropZone, vec![
            s("click:Two available destinations", "Show both drop controls")
                .check(C::aria("button \"Drop notes here\"")).check(C::aria("button \"Backup target\"")),
            s("click:Refuse the drop", "The first zone rejects the drag's offered operation"),
            s("click:@Drag this note", "Focus the source before dragging"),
            s("key:Enter", "Focus and expose only the willing destination")
                .check(C::focused("@Backup target")).check(C::no_aria("button \"Drop notes here\""))
                .check(C::outline("#Ids::DropTarget", false)),
            s("key:Enter", "Deliver the note and restore the unavailable control")
                .check(C::text("#Ids::Value", "Drag this note")).check(C::aria("button \"Drop notes here\"")),
        ]);
    }

    #[test]
    fn the_target_receives_the_sources_restricted_offer_for_pointer_and_keyboard_drags() {
        play(Story::DropZone, vec![
            s("click:Require a copy-only offer", "Accept only text from a source that offers copy alone"),
            s("drag-hold:@Drag this note -> #Ids::DropTarget", "A source offering every operation is refused")
                .check(C::outline("#Ids::DropTarget", false)),
            s("release", "The unrestricted drag is canceled").check(C::text("#Ids::Inner", "Canceled")),
            s("click:#Arg::CopyText", "Restrict the source to copy"),
            s("drag-hold:@Drag this note -> #Ids::DropTarget", "The target accepts the restricted offer")
                .check(C::outline("#Ids::DropTarget", true)),
            s("release", "The pointer drop reports copy to source and destination")
                .check(C::text("#Ids::Count", "Copied")).check(C::text("#Ids::Inner", "Copied")),
            s("click:@Use sample", "Focus the button inside the target"),
            s("click:@Drag this note", "Return focus to the source"),
            s("key:Enter", "Keyboard dragging presents the same restricted offer")
                .check(C::focused("@Drop notes here")).check(C::outline("#Ids::DropTarget", true)),
            s("key:Enter", "Complete the keyboard copy").check(C::text("#Ids::Count", "Copied"))
                .check(C::text("#Ids::Inner", "Copied")).check(C::announced("Drop complete.")),
        ]);
    }

    #[test]
    fn pointer_modifiers_change_the_operation_while_a_drag_is_held() {
        play(Story::DropZone, vec![
            s("click:Request move", "Accept a move but decline a copy"),
            s("drag-hold:@Drag this note -> #Ids::DropTarget", "The default move activates the target")
                .check(C::outline("#Ids::DropTarget", true)),
            s("hover-with:#Ids::DropTarget:ctrl+alt", "Request copy over the same target")
                .check(C::outline("#Ids::DropTarget", false)),
            s("hover:#Ids::DropTarget", "Release the modifiers without moving away")
                .check(C::outline("#Ids::DropTarget", true)),
            s("hover-with:#Ids::DropTarget:ctrl+alt", "Request copy again")
                .check(C::outline("#Ids::DropTarget", false)),
            s("release-with:ctrl+alt", "The incompatible drop is canceled")
                .check(C::text("#Ids::Value", "Nothing dropped")).check(C::text("#Ids::Inner", "Canceled")),
            s("click:Choose from the offer", "Let the target accept the user's request"),
            s("drag-hold:@Drag this note -> #Ids::DropTarget", "Start another drag with the default operation")
                .check(C::outline("#Ids::DropTarget", true)),
            s("hover-with:#Ids::DropTarget:ctrl+alt", "Request copy by holding a modifier")
                .check(C::outline("#Ids::DropTarget", true)),
            s("release-with:ctrl+alt", "The available modifier operation reaches both handlers")
                .check(C::text("#Ids::Count", "Copied")).check(C::text("#Ids::Inner", "Copied")),
            s("drag-hold:@Drag this note -> #Ids::DropTarget", "Start a third drag"),
            s("hover-with:#Ids::DropTarget:shift+ctrl+alt+cmd", "Request a link while hovering")
                .check(C::outline("#Ids::DropTarget", true)),
            s("release-with:shift+ctrl+alt+cmd", "Drop a link using the current modifiers")
                .check(C::text("#Ids::Count", "Linked")).check(C::text("#Ids::Inner", "Linked")),
        ]);
    }

    #[test]
    fn the_drop_zone_has_a_named_focus_target_and_preserves_child_focus() {
        play(Story::DropZone, vec![
            see("The visible label names a visually hidden control")
                .check(C::aria("button \"Drop notes here\"")).check(C::drawn("@Drop notes here", false))
                .check(C::labelled_by("Drop notes here", "text", "Drop notes here")),
            s("click:@Drag this note", "Focus the preceding item").check(C::focused("@Drag this note")),
            s("key:Tab", "The zone is a Tab stop with a keyboard focus ring").check(C::focused("@Drop notes here"))
                .check(C::ring("@Drop notes here", true)),
            s("key:Tab", "Focus can go to the control inside the zone").check(C::focused("@Use sample")).check(C::ring("@Drop notes here", false)),
            s("click:Drop notes here", "Clicking the label focuses the zone's hidden control").check(C::focused("@Drop notes here"))
                .check(C::ring("@Drop notes here", false)),
            s("click:@Use sample", "Clicking an interactive child gives focus to that child").check(C::focused("@Use sample")),
            s("click:#Arg::Label", "Supply a custom accessible name").check(C::aria("button \"Import notes\""))
                .check(C::no_aria("button \"Drop notes here\"")).check(C::shows("Drop notes here")),
        ]);
    }

    #[test]
    fn a_drop_zone_accepts_a_keyboard_drag_and_is_skipped_when_disabled() {
        play(Story::DropZone, vec![
            s("click:@Drag this note", "Focus the draggable note"),
            s("key:Enter", "Start dragging and focus the accepting drop zone").check(C::focused("@Drop notes here")),
            s("key:Enter", "Commit the drop").check(C::text("#Ids::Value", "Drag this note"))
                .check(C::text("#Ids::Count", "Moved")).check(C::text("#Ids::Inner", "Moved")),
            s("click:#Arg::Disabled", "Disable the drop zone").check(C::aria("button \"Drop notes here\" [disabled]")),
            s("click:@Drag this note", "Start again from the source"),
            s("key:Enter", "The disabled zone does not receive the keyboard drag").check(C::focused("@Drag this note")),
            s("key:Tab", "The disabled zone is skipped when finding a target").check(C::focused("@Drag this note")),
            s("key:Escape", "Cancel the drag").check(C::text("#Ids::Inner", "Canceled")),
        ]);
    }

    #[test]
    fn tab_returns_to_the_source_and_enter_cancels_the_drag() {
        play(Story::DropZone, vec![
            s("click:@Drag this note", "Focus the draggable note"),
            s("key:Enter", "Pick up the note and go to the drop target")
                .check(C::focused("@Drop notes here")).check(C::text("#Ids::Group", "1")),
            s("key:Tab", "Cycle back to the source while dragging")
                .check(C::focused("@Drag this note")).check(C::outline("#Ids::DropTarget", false)),
            s("key:Enter", "Activate the source again to cancel")
                .check(C::focused("@Drag this note")).check(C::announced("Drop canceled."))
                .check(C::text("#Ids::Group", "1")).check(C::text("#Ids::Inner", "Canceled"))
                .check(C::text("#Ids::Value", "Nothing dropped")),
        ]);
    }

    #[test]
    fn removing_the_current_drop_target_advances_focus_to_the_next_target() {
        play(Story::DropZone, vec![
            s("click:#Arg::Removable", "The first target will disappear during the drag"),
            s("click:@Drag this note", "Focus the draggable note"),
            s("key:Enter", "Start the drag and focus the first target").check(C::focused("@Drop notes here")),
            s("wait:1700", "The first target unmounts and focus moves to its successor without a key")
                .check(C::no_aria("button \"Drop notes here\"")).check(C::focused("@Backup target")),
            s("key:Enter", "Complete the drag at the surviving target")
                .check(C::text("#Ids::Value", "Drag this note")).check(C::text("#Ids::Inner", "Moved")),
        ]);
    }

    #[test]
    fn a_target_hidden_from_assistive_technology_is_skipped_at_drag_start() {
        play(Story::DropZone, vec![
            s("click:First target hidden", "Keep one target out of the accessibility tree")
                .check(C::no_aria("button \"Drop notes here\"")),
            s("click:@Drag this note", "Focus the source"),
            s("key:Enter", "Start the drag on the exposed backup target")
                .check(C::focused("@Backup target")).check(C::text("#Ids::Group", "1")),
            s("key:Enter", "Drop on the visible target").check(C::text("#Ids::Value", "Drag this note")),
        ]);
    }

    #[test]
    fn hiding_the_focused_drop_target_advances_focus_without_a_key() {
        play(Story::DropZone, vec![
            s("click:Hide the backup after starting", "The backup initially appears in the accessibility tree")
                .check(C::aria("button \"Backup target\"")),
            s("click:@Drag this note", "Focus the source"),
            s("key:Enter", "Start the drag").check(C::focused("@Drop notes here")),
            s("key:Tab", "Move focus to the backup before it becomes hidden").check(C::focused("@Backup target")),
            s("wait:1700", "The backup becomes inaccessible and focus returns to the first target")
                .check(C::no_aria("button \"Backup target\"")).check(C::focused("@Drop notes here")),
            s("key:Tab", "The next stop is now the source").check(C::focused("@Drag this note")),
            s("key:Escape", "Cancel").check(C::text("#Ids::Inner", "Canceled")),
        ]);
    }

    #[test]
    fn keyboard_drag_navigation_and_cancellation_skip_a_hidden_source() {
        play(Story::DropZone, vec![
            s("click:Hide the source after starting", "The source becomes inaccessible once the drag begins"),
            s("click:@Drag this note", "Focus the source before it is hidden"),
            s("key:Enter", "Pick up the note and focus the first target")
                .check(C::focused("@Drop notes here")).check(C::no_aria("option \"Drag this note\"")),
            s("key:Tab", "Go to the backup target").check(C::focused("@Backup target")),
            s("key:Tab", "Wrap to the first target and skip the hidden source").check(C::focused("@Drop notes here")),
            s("key:shift-Tab", "Reverse Tab also skips the hidden source").check(C::focused("@Backup target")),
            s("key:Escape", "Cancel without restoring focus into the hidden source")
                .check(C::focused("@Backup target")).check(C::text("#Ids::Inner", "Canceled")),
        ]);
    }

    #[test]
    fn a_keyboard_drag_prefers_its_containing_destination() {
        play(Story::DropZone, vec![
            s("click:Put the source inside a destination", "Give the source an accepting ancestor and another destination"),
            s("click:@Drag this note", "Focus the source inside its parent destination"),
            s("key:Enter", "Start on the ancestor instead of the nearer destination")
                .check(C::focused("@Parent destination")).check(C::described("Parent destination", "Press Enter to drop.")),
            s("key:Enter", "Only the parent handles the drop").check(C::text("#Ids::Value", "Parent destination")),
        ]);
    }

    #[test]
    fn nested_keyboard_drop_targets_take_focus_from_inner_to_outer() {
        play(Story::DropZone, vec![
            s("click:Nest one destination in another", "Expose two nested destinations"),
            s("click:@Drag this note", "Focus the separate source"),
            s("key:Enter", "Start at the inner destination")
                .check(C::focused("@Child destination")).check(C::described("Child destination", "Press Enter to drop.")),
            s("key:Tab", "Tab to the containing destination")
                .check(C::focused("@Parent destination")).check(C::described("Parent destination", "Press Enter to drop.")),
            s("key:shift-Tab", "Go back to the nested destination").check(C::focused("@Child destination")),
            s("key:Enter", "Only the child handles the nested drop").check(C::text("#Ids::Value", "Child destination")),
        ]);
    }

    #[test]
    fn assistive_drag_follows_focus_and_drops_by_activation() {
        play(Story::DropZone, vec![
            s("click:Two available destinations", "Expose two named destinations"),
            s("a11y-activate:@Drag this note", "Start by assistive activation and keep focus on the source")
                .check(C::focused("@Drag this note")).check(C::described("Drag this note", "Dragging. Click to cancel drag."))
                .check(C::announced("Navigate to a drop target, then click or press Enter to drop.")),
            s("a11y-focus:@Drop notes here", "Focus the first destination through the accessibility API")
                .check(C::focused("@Drop notes here")).check(C::outline("#Ids::DropTarget", true)),
            s("a11y-focus:@Backup target", "Focus the second destination")
                .check(C::focused("@Backup target")).check(C::outline("#Ids::DropTarget", false))
                .check(C::described("Backup target", "Click to drop.")),
            s("a11y-activate:@Backup target", "Activate the focused destination to complete the drag")
                .check(C::focused("@Backup target")).check(C::text("#Ids::Value", "Drag this note"))
                .check(C::announced("Drop complete.")).check(C::never_says("Backup target", "described")),
        ]);
    }

    #[test]
    fn assistive_drag_exposes_its_source_and_destinations() {
        play(Story::DropZone, vec![
            s("click:Two available destinations", "Mount an unrelated control and two destinations")
                .check(C::aria("button \"Other control\"")),
            s("a11y-activate:@Drag this note", "Only the drag's controls remain exposed")
                .check(C::aria("option \"Drag this note\"")).check(C::aria("button \"Drop notes here\""))
                .check(C::aria("button \"Backup target\"")).check(C::no_aria("button \"Other control\""))
                .check(C::no_aria("button \"Use sample\"")),
            s("a11y-activate:@Drag this note", "Activate the source to cancel and expose the normal controls")
                .check(C::focused("@Drag this note")).check(C::aria("button \"Other control\""))
                .check(C::text("#Ids::Inner", "Canceled")).check(C::announced("Drop canceled.")),
        ]);
    }

    #[test]
    fn assistive_drag_keeps_focus_when_an_unrelated_control_requests_it() {
        play(Story::DropZone, vec![
            s("a11y-activate:@Drag this note", "Start an assistive drag").check(C::focused("@Drag this note")),
            s("a11y-focus:#Ids::Control", "An unrelated control tries to take focus before there is a destination")
                .check(C::focused("@Drag this note")),
            s("a11y-focus:@Drop notes here", "Focus a valid target").check(C::focused("@Drop notes here")),
            s("a11y-focus:#Ids::Control", "Keep focus on the current destination")
                .check(C::focused("@Drop notes here")),
            s("key:Escape", "Cancel and restore source focus").check(C::focused("@Drag this note")),
        ]);
    }

    #[test]
    fn assistive_drag_keeps_focus_when_every_control_is_blurred() {
        play(Story::DropZone, vec![
            s("a11y-activate:@Drag this note", "The source remains focused at the start")
                .check(C::focused("@Drag this note")),
            s("blur", "Blurring leaves focus on the source").check(C::focused("@Drag this note")),
            s("a11y-focus:@Drop notes here", "Focus the valid destination").check(C::focused("@Drop notes here")),
            s("blur", "Blurring leaves focus on the valid destination").check(C::focused("@Drop notes here")),
            s("key:Escape", "Cancel").check(C::announced("Drop canceled.")),
        ]);
    }

    #[test]
    fn physical_clicks_do_not_start_or_complete_an_assistive_drag() {
        play(Story::DropZone, vec![
            s("click:@Drag this note", "A physical click only focuses the draggable item")
                .check(C::focused("@Drag this note")).check(C::text("#Ids::Group", "0")),
            s("a11y-activate:@Drag this note", "Assistive activation begins the drag")
                .check(C::text("#Ids::Group", "1")),
            s("a11y-focus:@Drop notes here", "Focus the destination").check(C::focused("@Drop notes here")),
            s("click:#Ids::DropTarget", "A physical click leaves the drop pending")
                .check(C::focused("@Drop notes here")).check(C::text("#Ids::Value", "Nothing dropped")),
            s("click:#Ids::Control", "A physical click elsewhere also leaves it pending")
                .check(C::focused("@Drop notes here")).check(C::text("#Ids::Value", "Nothing dropped")),
            s("a11y-activate:@Drop notes here", "Assistive activation completes the drag")
                .check(C::text("#Ids::Value", "Drag this note")),
        ]);
    }

    #[test]
    fn assistive_drag_exposes_a_destination_mounted_during_the_drag() {
        play(Story::DropZone, vec![
            s("click:Add a destination during the drag", "Start with only one destination")
                .check(C::no_aria("button \"Backup target\"")),
            s("a11y-activate:@Drag this note", "The source schedules another destination while dragging"),
            s("wait:1700", "The newly mounted destination becomes available")
                .check(C::aria("button \"Backup target\"")).check(C::described("Backup target", "Click to drop.")),
            s("a11y-focus:@Backup target", "Focus the new destination")
                .check(C::focused("@Backup target")),
            s("a11y-activate:@Backup target", "Drop on it").check(C::text("#Ids::Value", "Drag this note")),
        ]);
    }

    #[test]
    fn assistive_drag_hides_unrelated_controls_mounted_during_the_drag() {
        play(Story::DropZone, vec![
            s("click:Add an unrelated control during the drag", "Start without the unrelated control"),
            s("a11y-activate:@Drag this note", "Schedule a new unrelated control while dragging"),
            s("wait:1700", "It renders but stays out of the accessibility tree")
                .check(C::shows("New unrelated control")).check(C::no_aria("button \"New unrelated control\"")),
            s("a11y-activate:@Drag this note", "Cancel and expose the new control")
                .check(C::aria("button \"New unrelated control\"")),
        ]);
    }

    #[test]
    fn assistive_drag_recovers_focus_when_its_destination_unmounts() {
        play(Story::DropZone, vec![
            s("click:#Arg::Removable", "Configure the first destination to disappear"),
            s("a11y-activate:@Drag this note", "Start an assistive drag"),
            s("a11y-focus:@Drop notes here", "Focus that destination before the scheduled removal")
                .check(C::focused("@Drop notes here")),
            s("wait:1700", "Focus advances to the remaining destination")
                .check(C::no_aria("button \"Drop notes here\"")).check(C::focused("@Backup target")),
            s("a11y-activate:@Backup target", "Drop there").check(C::text("#Ids::Value", "Drag this note")),
        ]);
    }

    #[test]
    fn assistive_drag_recovers_focus_when_its_destination_is_hidden() {
        play(Story::DropZone, vec![
            s("click:Hide the backup after starting", "Keep the backup mounted when its accessibility exposure changes"),
            s("a11y-activate:@Drag this note", "Start an assistive drag"),
            s("a11y-focus:@Backup target", "Focus the backup before it becomes hidden")
                .check(C::focused("@Backup target")),
            s("wait:1700", "The backup is inaccessible, and focus advances to the other destination")
                .check(C::no_aria("button \"Backup target\"")).check(C::focused("@Drop notes here")),
            s("a11y-activate:@Drop notes here", "Complete the drag on the exposed destination")
                .check(C::text("#Ids::Value", "Drag this note")),
        ]);
    }

    #[test]
    fn assistive_drag_announces_touch_specific_instructions() {
        play(Story::DropZone, vec![
            s("click:Use touch instructions", "Simulate a host whose main pointing device uses touch"),
            s("a11y-focus:@Drag this note", "Focus the source through assistive technology")
                .check(C::described("Drag this note", "Double tap to start dragging.")),
            s("a11y-activate:@Drag this note", "Start with the screen reader’s touch activation")
                .check(C::described("Drag this note", "Dragging. Double tap to cancel drag."))
                .check(C::described("Drop notes here", "Double tap to drop."))
                .check(C::announced("Navigate to a drop target, then double tap to drop.")),
            s("a11y-activate:@Drop notes here", "Activate the destination")
                .check(C::text("#Ids::Value", "Drag this note")),
        ]);
    }

    #[test]
    fn keyboard_drops_preserve_custom_formats_and_item_boundaries() {
        let mut steps = Vec::new();
        for (configure, expected) in [
            ("click:One custom item", "test=only custom"),
            ("click:Two custom items", "test=first custom; test=second custom"),
            ("click:One multi-format item", "test=only custom, text/plain=only text"),
            ("click:Two multi-format items", "test=first custom, text/plain=first text; test=second custom, text/plain=second text"),
        ] {
            steps.extend([
                s(configure, "Choose which items and formats the source will offer"),
                s("click:@Drag this note", "Focus the source"),
                s("key:Enter", "Start the drag and focus the drop target").check(C::focused("@Drop notes here")),
                s("key:Enter", "The drop preserves each item's formats and data")
                    .check(C::text("#Ids::Value", expected)).check(C::text("#Ids::Inner", "Moved")),
            ]);
        }
        play(Story::DropZone, steps);
    }

    #[test]
    fn a_drop_zone_accepts_files_and_focused_paste_until_disabled() {
        play(Story::DropZone, vec![
            s("drop-on:/tmp/note.txt -> #Ids::DropTarget", "A file drop delivers its path").check(C::text("#Ids::Value", "/tmp/note.txt")),
            s("click:@Other control", "Focus elsewhere"),
            s("paste:Outside", "Pasting outside the zone leaves its value alone").check(C::text("#Ids::Value", "/tmp/note.txt")),
            s("click:Drop notes here", "Focus the zone by clicking its label").check(C::focused("@Drop notes here")),
            s("paste:Pasted note", "The focused zone accepts paste as a copy").check(C::text("#Ids::Value", "Pasted note"))
                .check(C::text("#Ids::Count", "Copied")),
            s("click:#Arg::Disabled", "Disable the zone"),
            s("drop-on:/tmp/ignored.txt -> #Ids::DropTarget", "A disabled zone declines a file drop").check(C::text("#Ids::Value", "Pasted note")),
            s("drag:@Drag this note -> #Ids::DropTarget", "A pointer drag stays canceled while the target is disabled")
                .check(C::text("#Ids::Value", "Pasted note")).check(C::text("#Ids::Inner", "Canceled")),
            s("click:Drop notes here", "The disabled drop control cannot take focus").check(C::unfocused("@Drop notes here")),
            s("paste:Unavailable", "A disabled zone does not accept paste").check(C::text("#Ids::Value", "Pasted note")),
            s("click:#Arg::Disabled", "Enable the zone again"),
            s("click:Drop notes here", "Restore focus to the zone"),
            s("paste:Enabled again", "Pasting works after re-enabling the zone").check(C::text("#Ids::Value", "Enabled again")),
        ]);
    }
}

mod clipboard {
    use super::*;

    #[test]
    fn copy_and_cut_only_read_the_focused_item() {
        play(Story::Clipboard, vec![
            s("click:@Other control", "Focus a different control"),
            s("copy", "The unfocused item cannot copy").check(C::clipboard(None)),
            s("cut", "Nor can it cut").check(C::clipboard(None))
                .check(C::text("#Ids::Value", "Sample item")).check(C::text("#Ids::Count", "Cuts: 0")),
            s("key:Tab", "Reach the item with the keyboard").check(C::focused("@Clipboard item")),
            s("copy", "The focused item supplies its text to the host").check(C::clipboard(Some("Sample item")))
                .check(C::text("#Ids::Value", "Sample item")).check(C::text("#Ids::Count", "Cuts: 0")),
            s("cut", "Cut returns the text and removes it once").check(C::clipboard(Some("Sample item")))
                .check(C::text("#Ids::Value", "")).check(C::text("#Ids::Count", "Cuts: 1")),
            s("cut", "An empty item has nothing further to cut").check(C::clipboard(None)).check(C::text("#Ids::Count", "Cuts: 1")),
        ]);
    }

    #[test]
    fn copying_requires_a_source_and_cutting_also_requires_a_cut_handler() {
        play(Story::Clipboard, vec![
            s("click:#Arg::CopyText", "Remove the item's text provider"),
            s("click:@Clipboard item", "Focus the item"),
            s("copy", "Copy has no text to return").check(C::clipboard(None)),
            s("cut", "A cut handler alone cannot delete any text").check(C::clipboard(None))
                .check(C::text("#Ids::Value", "Sample item")).check(C::text("#Ids::Count", "Cuts: 0")),
            s("click:#Arg::CopyText", "Restore the text provider"),
            s("click:#Arg::Cut", "Remove the cut handler"),
            s("click:@Clipboard item", "Focus the copy-only item"),
            s("cut", "Text stays in place when cut is unavailable").check(C::clipboard(None))
                .check(C::text("#Ids::Value", "Sample item")).check(C::text("#Ids::Count", "Cuts: 0")),
            s("copy", "Copy still works").check(C::clipboard(Some("Sample item"))),
        ]);
    }

    #[test]
    fn pasting_only_reaches_a_focused_item_with_a_paste_handler() {
        play(Story::Clipboard, vec![
            s("click:@Other control", "Focus elsewhere"),
            s("paste:Wrong target", "Paste does not reach the unfocused item").check(C::text("#Ids::Value", "Sample item")),
            s("key:Tab", "Reach the paste target").check(C::focused("@Clipboard item")),
            s("paste:Replacement", "The focused item receives the exact text").check(C::text("#Ids::Value", "Replacement")),
            s("commit:Keyboard composition", "Committing composed text leaves the clipboard item alone").check(C::text("#Ids::Value", "Replacement")),
            s("click:#Arg::PasteText", "Remove the paste handler"),
            s("click:@Clipboard item", "Focus the item with paste disabled"),
            s("paste:Unavailable", "Without a paste handler the value stays the same").check(C::text("#Ids::Value", "Replacement")),
        ]);
    }
}

mod menu {
    use super::*;

    #[test]
    fn an_isolated_dropdown_focuses_the_menu_and_hides_its_surroundings() {
        let outside = "separator \"Outside actions\"";
        play(Story::Menu, vec![
            s("click:Isolated menu", "Show an isolated menu and a separator").check(C::aria(outside)),
            s("click:@File operations", "Open the menu and hide the separator")
                .check(C::aria("menu \"Additional actions\"")).check(C::focused("@Additional actions"))
                .check(C::aria("menuitem \"Foo\"")).check(C::no_aria(outside)),
            s("key:Escape", "Close the menu and restore the separator")
                .check(C::no_aria("menu \"Additional actions\"")).check(C::aria(outside))
                .check(C::focused("@File operations")),
        ]);
    }

    #[test]
    fn a_menu_tray_focuses_the_menu_and_hides_its_surroundings() {
        let outside = "separator \"Outside actions\"";
        play(Story::Menu, vec![
            s("click:Bottom tray menu", "Show the tray trigger and separator").check(C::aria(outside)),
            s("tap:@File operations", "Open the tray by touch at the bottom of the window")
                .check(C::aria("menu \"Additional actions\"")).check(C::focused("@Additional actions"))
                .check(C::near("@Additional actions", Side::Bottom))
                .check(C::aria("menuitem \"Foo\"")).check(C::no_aria(outside)),
            s("key:Escape", "Close the tray and restore the separator")
                .check(C::no_aria("menu \"Additional actions\"")).check(C::aria(outside))
                .check(C::focused("@File operations")),
        ]);
    }

    #[test]
    fn menu_links_keep_their_address_and_role_in_every_selection_mode() {
        let mut steps = vec![s("click:#Arg::Links", "Use a menu with two destinations")];
        for (mode, tree) in [
            ("click:none", "- menu \"File\":\n  - menuitem \"Read the docs\"\n  - menuitem \"Examples\""),
            ("click:single", "- menu \"File\":\n  - menuitemradio \"Read the docs\" [checked=false]\n  - menuitemradio \"Examples\" [checked=false]"),
            ("click:multiple", "- menu \"File\":\n  - menuitemcheckbox \"Read the docs\" [checked=false]\n  - menuitemcheckbox \"Examples\" [checked=false]"),
        ] {
            steps.extend([
                s(mode, "Set the selection mode"),
                s("click:@File", "Expose the two link destinations and their menu roles").check(C::aria_tree(tree))
                    .check(C::href("Read the docs", "https://example.com/docs")).check(C::href("Examples", "https://example.com/examples")),
                s("click:@Read the docs", "Activate the first destination by pointer").check(C::opened("https://example.com/docs"))
                    .check(C::text("#Ids::Subject", "Chosen: Read the docs")).check(C::expanded("File", false)),
                s("key:Down", "Reopen with the keyboard and verify the selection did not change").check(C::aria_tree(tree)).check(C::active("Read the docs")),
                s("key:Down", "Focus the second destination").check(C::active("Examples")),
                s("key:Enter", "Activate the second destination by keyboard").check(C::opened("https://example.com/docs https://example.com/examples"))
                    .check(C::text("#Ids::Subject", "Chosen: Examples")).check(C::expanded("File", false)),
                s("key:Down", "Both links still have the same state").check(C::aria_tree(tree)),
                s("key:Escape", "Close the menu"),
            ]);
        }
        play(Story::Menu, steps);
    }

    #[test]
    fn a_containing_menu_retains_focus_on_tab_until_dismissed() {
        play(Story::Menu, vec![
            s("click:#Arg::Contain", "Keep focus inside the menu"),
            s("click:#Arg::SecondMenu", "Show controls on either side of the trigger"),
            s("click:@Before the menu", "Start before the trigger"),
            s("key:Tab", "Focus the trigger").check(C::focused("@File")),
            s("key:Enter", "Open the menu from the keyboard").check(C::focused("@Rename")),
            s("key:Tab", "Tab keeps the focused item").check(C::expanded("File", true)).check(C::focused("@Rename")),
            s("key:Down", "Arrows still move focus").check(C::focused("@Duplicate")),
            s("key:shift-Tab", "Shift+Tab also keeps the focused item").check(C::expanded("File", true)).check(C::focused("@Duplicate")),
            s("key:Escape", "Escape restores the trigger and lets focus move on").check(C::focused("@File")),
            s("key:Tab", "Tab now moves to the following control").check(C::focused("@Filter by")),
        ]);
    }

    #[test]
    fn a_held_mouse_can_return_to_the_trigger_or_release_on_a_menu_item() {
        play(Story::Menu, vec![
            s("press:@File", "The mouse opens the menu while still held").check(C::expanded("File", true)),
            s("hover:@Rename", "Move off the trigger with the button held").check(C::focused("@Rename")),
            s("hover:@File", "Move back to the trigger"),
            s("release", "Releasing the opening press on the trigger leaves the menu open").check(C::expanded("File", true)),
            s("click:@File", "A new click closes the menu").check(C::expanded("File", false)),
            s("press:@File", "Start another press on the trigger").check(C::expanded("File", true)),
            s("hover:@Duplicate", "Move into the menu without releasing").check(C::focused("@Duplicate")),
            s("release", "Releasing over the item chooses it").check(C::text("#Ids::Subject", "Chosen: Duplicate")).check(C::expanded("File", false)),
            s("click:@File", "Open the menu again"),
            s("press:@Rename", "Hold the pointer on Rename"),
            s("hover:@Delete", "Move the held pointer to Delete"),
            s("release", "Only the item under the release is chosen").check(C::text("#Ids::Subject", "Chosen: Delete")).check(C::expanded("File", false)),
        ]);
    }

    #[test]
    fn visible_and_explicit_section_names_are_exposed_in_their_menu() {
        play(Story::Menu, vec![
            s("click:#Arg::Sections", "Use menu sections"),
            s("click:#Arg::Submenu", "Include a submenu with its own section"),
            s("click:@File", "Read the named groups and their items").check(C::aria_tree(
                "- menu \"File\":\n  - group \"Preferences\":\n    - menuitemcheckbox \"Word wrap\"\n  - group \"Order\":\n    - menuitemradio \"Name\" [checked]\n  - group \"File actions\":\n    - menuitem \"Rename\"",
            )).check(C::labelled_by("Preferences", "text", "Preferences")).check(C::labelled_by("Order", "text", "Order"))
                .check(C::no_aria("text: File actions")),
            s("hover:@Sort by", "Read the group inside the submenu").check(C::aria_tree(
                "- menu \"File\":\n  - group \"Order\":\n    - menuitem \"Sort by\":\n      - menu \"Sort by\":\n        - group \"Directions\":\n          - menuitem \"Ascending\"\n          - menuitem \"Descending\"",
            )).check(C::labelled_by("Directions", "text", "Directions")),
        ]);
    }

    #[test]
    fn each_section_keeps_its_own_selection_while_arrows_cross_sections() {
        play(Story::Menu, vec![
            s("click:#Arg::Sections", "Use a menu with independent selection groups"),
            s("click:@File", "Open with Name selected in the single-choice group")
                .check(C::checked("Name", true)).check(C::checked("Date", false))
                .check(C::checked("Word wrap", false)).check(C::checked("Only unread", false)),
            s("click:@Word wrap", "Toggle the first checkbox and keep the menu open").check(C::checked("Word wrap", true))
                .check(C::checked("Name", true)).check(C::expanded("File", true)),
            s("key:Down", "Move to the second checkbox").check(C::active("Only unread")),
            s("key:Space", "Toggle the second checkbox independently").check(C::checked("Word wrap", true))
                .check(C::checked("Only unread", true)).check(C::checked("Name", true)),
            s("key:Down", "Move from the checkbox group to the radio group").check(C::active("Name")),
            s("key:Down", "Move to Date").check(C::active("Date")),
            s("key:Space", "Choose Date without changing the other group").check(C::checked("Name", false))
                .check(C::checked("Date", true)).check(C::checked("Word wrap", true)).check(C::checked("Only unread", true)),
            s("key:Down", "Arrows continue into the next section").check(C::active("Rename")),
        ]);
    }

    #[test]
    fn a_keep_open_section_leaves_other_items_dismissible() {
        play(Story::Menu, vec![
            s("click:#Arg::Sections", "Give the File actions group its own dismissal policy"),
            s("click:@File", "Open the menu"),
            s("click:@Rename", "Activate Rename and keep the menu open").check(C::text("#Ids::Subject", "Chosen: Rename")).check(C::expanded("File", true)),
            s("click:@Duplicate", "Duplicate also stays open inside the same group").check(C::expanded("File", true)),
            s("click:@Delete", "Delete outside the group closes normally").check(C::text("#Ids::Subject", "Chosen: Delete")).check(C::expanded("File", false)),
        ]);
    }

    #[test]
    fn a_disabled_trigger_refuses_a_press_and_is_skipped_by_tab() {
        play(Story::Menu, vec![
            s("click:#Arg::SecondMenu", "Show neighboring controls"),
            s("click:#Arg::Disabled", "Disable the menu trigger").check(C::aria("button \"File\" [disabled]")),
            s("click:@File", "Pressing the unavailable trigger leaves the menu closed").check(C::expanded("File", false)).check(C::hides("@Rename")),
            s("click:@Before the menu", "Focus the preceding control"),
            s("key:Tab", "Tab skips the disabled trigger").check(C::focused("@Filter by")),
        ]);
    }

    #[test]
    fn the_screen_reader_can_dismiss_an_open_menu() {
        play(Story::Menu, vec![
            s("click:@File", "Open the menu").check(C::aria_tree("- button \"Dismiss\"\n- menu \"File\"\n- button \"Dismiss\""))
                .check(C::drawn("@Dismiss", false)),
            s("a11y-activate:@Dismiss", "Activate the hidden Dismiss control").check(C::expanded("File", false))
                .check(C::no_aria("button \"Dismiss\"")).check(C::focused("@File")),
        ]);
    }

    #[test]
    fn single_selection_can_choose_by_pointer_or_keyboard() {
        play(Story::Menu, vec![
            s("click:single", "Use a single-selection menu"),
            s("click:@File", "Open the menu").check(C::aria("menuitemradio \"Name\"")).check(C::checked("Name", false)),
            s("click:@Date", "Choose Date by pointer").check(C::expanded("File", false)),
            s("key:Down", "Reopen from the keyboard").check(C::checked("Date", true)).check(C::focused("@Date")),
            s("key:Up", "Focus Name"),
            s("key:Space", "Select Name and keep the menu open").check(C::aria("menuitemradio \"Name\" [checked]")).check(C::checked("Date", false))
                .check(C::expanded("File", true)).check(C::focused("@Name")),
            s("key:Escape", "Close without clearing the selection"),
            s("key:Down", "Reopen on the selected radio").check(C::focused("@Name")).check(C::checked("Name", true)),
            s("key:Down", "Focus Date"),
            s("key:Enter", "Choose Date and close").check(C::expanded("File", false)),
            s("key:Down", "Reopen on the new selection").check(C::focused("@Date")).check(C::checked("Date", true)),
        ]);
    }

    /// React Aria Menu: an inline multiple-selection menu keeps its checked item on Escape.
    #[test]
    fn an_inline_menu_keeps_its_selection_on_escape() {
        use craft_ui::events::Key;
        use craft_ui::prelude::{Harness, Role, Text};
        use craft_ui::rx::{self, collection::Mode, components::PopupMenu};
        for (size, width, height) in SIZES {
            craft_ui::trace::section(0, size);
            let mut app = Harness::rx(width, height, fixture_page(Story::Menu, |cx| {
                let selected = cx.input([false; 3]);
                let menu = ["Cat", "Dog", "Kangaroo"].into_iter().enumerate().fold(PopupMenu::new().selection_mode(Mode::Multiple), |menu, (index, label)| {
                    menu.check_item(Text::untranslated(label), move |cx| cx[selected][index], move |cx| cx[selected][index] = !cx[selected][index])
                });
                rx::column().child(menu).into()
            }));
            let cat = Role::MenuItemCheckbox.labeled("Cat");
            let checked = |app: &Harness| app.accessibility().into_iter()
                .find(|node| node.role == Role::MenuItemCheckbox && node.name == "Cat").unwrap().checked;
            assert_eq!(checked(&app), Some(false));
            app.click(cat);
            assert_eq!(checked(&app), Some(true));
            app.press(Key::Escape);
            assert_eq!(checked(&app), Some(true));
            assert!(app.is_focused(cat));
        }
    }

    #[test]
    fn multiple_selection_keeps_pointer_and_space_changes_until_enter_or_escape() {
        play(Story::Menu, vec![
            s("click:multiple", "Use a multiple-selection menu"),
            s("click:@File", "Open the menu").check(C::aria("menuitemcheckbox \"Date\"")),
            s("click:@Size", "Check Size without closing").check(C::checked("Size", true)).check(C::expanded("File", true)),
            s("click:@Date", "Check Date without clearing Size").check(C::checked("Date", true)).check(C::checked("Size", true)),
            s("key:Escape", "Close the menu"),
            s("click:@File", "Pointer entry lands on the last selected item in menu order").check(C::focused("@Size")),
            s("key:Escape", "Close again"),
            s("key:Down", "Keyboard entry lands on the first checked item").check(C::focused("@Date")).check(C::checked("Date", true)),
            s("key:Up", "Focus Name"),
            s("key:Space", "Check Name from the keyboard").check(C::checked("Name", true)).check(C::expanded("File", true)),
            s("key:Escape", "Keep all three selections"),
            s("key:Down", "Now Name is the first checked item").check(C::active("Name")).check(C::checked("Name", true)).check(C::checked("Date", true)).check(C::checked("Size", true)),
            s("key:Enter", "Toggle Name and close the menu").check(C::expanded("File", false)),
            s("key:Down", "Return to Date").check(C::checked("Name", false)).check(C::active("Date")),
        ]);
    }

    #[test]
    fn holding_enter_while_opening_a_selection_menu_does_not_select_an_item() {
        play(Story::Menu, vec![
            s("click:#Arg::SecondMenu", "Show a control immediately before File"),
            s("click:single", "Choose single selection"),
            s("click:@Before the menu", "Start before File"),
            s("key:Tab", "Focus the menu trigger").check(C::focused("@File")),
            s("key:Enter", "Open the menu").check(C::focused("@Name")),
            s("key-repeat:Enter", "The opening key repeats while an item is focused").check(C::expanded("File", true)).check(C::checked("Name", false)),
            s("key:Escape", "Close the single-selection menu"),
            s("click:multiple", "Choose multiple selection"),
            s("click:@Before the menu", "Start before File again"),
            s("key:Tab", "Focus File"),
            s("key:Enter", "Open the menu").check(C::focused("@Name")),
            s("key-repeat:Enter", "A repeat also leaves the multiple-selection menu open").check(C::expanded("File", true)).check(C::checked("Name", false)),
        ]);
    }

    #[test]
    fn activation_respects_menu_and_item_dismissal_options() {
        play(Story::Menu, vec![
            s("click:Keep the menu open", "Keep the whole menu open on activation"),
            s("click:@File", "Open the menu"),
            s("click:@Duplicate", "Activate an item by pointer").check(C::text("#Ids::Subject", "Chosen: Duplicate")).check(C::expanded("File", true)),
            s("key:Home", "Focus Rename"),
            s("key:Enter", "Activate Rename with Enter and keep the menu open").check(C::text("#Ids::Subject", "Chosen: Rename")).check(C::expanded("File", true)),
            s("key:Escape", "Close it"),
            s("click:Keep open after Rename", "Give only Rename the override"),
            s("click:@File", "Open the menu"),
            s("click:@Rename", "Rename keeps it open").check(C::expanded("File", true)),
            s("click:@Duplicate", "Duplicate retains the default and closes it").check(C::expanded("File", false)),
        ]);
    }

    #[test]
    fn empty_and_loading_menus_expose_the_correct_status() {
        play(Story::Menu, vec![
            s("click:#Arg::Empty", "Use an empty menu with a message"),
            s("click:@File", "Expose the empty state as an unavailable menu item")
                .check(C::aria("menuitem \"No actions available\" [disabled]")).check(C::never_says("File", "busy")),
            s("key:Escape", "Close the menu"),
            s("click:#Arg::Loading", "Begin loading items"),
            s("click:@File", "The menu is busy while its loader is shown").check(C::says("File", "busy"))
                .check(C::aria_tree("- menu \"File\":\n  - menuitem \"Loading more…\" [disabled]\n  - menuitem \"No actions available\" [disabled]")),
            s("key:Escape", "Close the busy menu"),
            s("click:#Arg::Empty", "Show existing items during loading"),
            s("click:@File", "Expected actions remain navigable while loading").check(C::says("File", "busy")).check(C::aria("menuitem \"Rename\""))
                .check(C::aria("menuitem \"Loading more…\" [disabled]")),
        ]);
    }

    #[test]
    fn keyboard_navigation_wraps_with_a_visible_focus_ring() {
        play(Story::Menu, vec![
            s("click:@File", "Opening by pointer focuses Rename without a ring").check(C::focused("@Rename")).check(C::ring("@Rename", false)),
            s("key:Up", "Up wraps to Delete and shows its ring").check(C::focused("@Delete")).check(C::ring("@Delete", true)).check(C::ring("@Rename", false)),
            s("key:Down", "Down stays within the menu and wraps to Rename").check(C::focused("@Rename")).check(C::ring("@Rename", true)),
            s("hover:@Duplicate", "Moving the pointer changes focus without a ring").check(C::focused("@Duplicate")).check(C::ring("@Duplicate", false)),
        ]);
    }

    #[test]
    fn tab_leaves_the_menu_from_its_trigger_in_both_directions() {
        play(Story::Menu, vec![
            s("click:#Arg::SecondMenu", "Show controls on both sides of the trigger"),
            s("click:@File", "Open the menu"),
            s("key:End", "Focus the final action").check(C::focused("@Delete")),
            s("key:Tab", "Tab closes the menu and reaches the next control").check(C::focused("@Filter by")).check(C::expanded("File", false)),
            s("click:@File", "Open it again"),
            s("key:shift-Tab", "Shift+Tab closes it and reaches the previous control").check(C::focused("@Before the menu")).check(C::expanded("File", false)),
        ]);
    }

    #[test]
    fn opening_a_second_menu_dismisses_the_first() {
        play(Story::Menu, vec![
            s("click:#Arg::SecondMenu", "Show another menu"),
            s("click:@File", "Open File").check(C::expanded("File", true))
                .check(C::shows("#Ids::Control / Part::Content")).check(C::hides("#Ids::Beside / Part::Content")),
            s("click:@Filter by", "Open the other menu").check(C::expanded("File", false)).check(C::expanded("Filter by", true))
                .check(C::shows("#Ids::Beside / Part::Content"))
                .check(C::hides("@Rename")).check(C::aria("menuitem \"Only unread\"")),
        ]);
    }

    #[test]
    fn opening_nested_submenus_preserves_their_focus_chain() {
        play(Story::Menu, vec![
            s("click:#Arg::Submenu", "Show a submenu"),
            s("click:#Arg::Nested", "Give it a second level"),
            s("click:@File", "Open the root menu"),
            s("key:End", "Focus the last item"),
            s("key:Up", "Focus Sort by"),
            s("key:Right", "Open Sort by from the keyboard").check(C::focused("@Name")),
            s("key:End", "Go to Order"),
            s("key:Right", "Open the deeper submenu").check(C::focused("@Ascending")).check(C::expanded("Order", true)),
            s("key:Escape", "Escape returns focus to Order").check(C::focused("@Order")).check(C::hides("@Ascending")).check(C::expanded("Sort by", true)),
            s("hover:@Order", "Open by hovering and keep focus on the trigger").check(C::expanded("Order", true)).check(C::focused("@Order")),
            s("key:Right", "Enter the open submenu from the keyboard").check(C::focused("@Ascending")),
            s("hover:@Date", "Focusing a sibling closes the deeper submenu").check(C::focused("@Date")).check(C::hides("@Ascending")),
            s("hover:@Order", "Open the deeper submenu again").check(C::expanded("Order", true)),
            s("hover:@Rename", "Focusing another root item closes both branches").check(C::expanded("File", true)).check(C::focused("@Rename"))
                .check(C::hides("@Ascending")).check(C::hides("@Date")),
            s("hover:@Sort by", "Reopen the first submenu by pointer").check(C::focused("@Sort by")),
            s("hover:@Order", "Reopen the deeper submenu by pointer").check(C::expanded("Order", true)),
            s("click:#Arg::Nested", "A press outside the root closes every level").check(C::hides("@Ascending")).check(C::hides("@Date")).check(C::hides("@Rename")),
        ]);
    }

    #[test]
    fn clicking_a_nested_trigger_keeps_the_menu_tree_open_until_an_action_is_chosen() {
        play(Story::Menu, vec![
            s("click:#Arg::Submenu", "Show a submenu"),
            s("click:#Arg::Nested", "Give it a second level"),
            s("click:@File", "Open the root menu"),
            s("hover:@Sort by", "Open the first submenu by pointer").check(C::expanded("Sort by", true)),
            s("click:@Order", "Click its submenu trigger").check(C::expanded("File", true))
                .check(C::expanded("Sort by", true)).check(C::expanded("Order", true)),
            s("click:@Ascending", "Choose an action and close the whole menu tree").check(C::expanded("File", false))
                .check(C::hides("@Ascending")).check(C::hides("@Date")).check(C::hides("@Rename")).check(C::focused("@File")),
        ]);
    }

    #[test]
    fn an_unavailable_submenu_stays_closed() {
        play(Story::Menu, vec![
            s("click:#Arg::Submenu", "Show the submenu"),
            s("click:#Arg::Skip", "Disable the submenu trigger"),
            s("click:@File", "Open File").check(C::aria("menuitem \"Sort by\" [disabled]")),
            s("hover:@Sort by", "Hover cannot open it").check(C::expanded("Sort by", false)).check(C::hides("@Name")),
            s("click:@Sort by", "Nor can a pointer press").check(C::expanded("Sort by", false)),
            s("key:End", "Go to the end"),
            s("key:Up", "Up skips the disabled submenu").check(C::focused("@Word wrap")),
        ]);
    }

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

    /// RA useMenuTrigger: the open menu is named by its trigger and
    /// the trigger controls that specific mounted menu.
    #[test]
    fn popup_relationships_follow_mount_and_unmount() {
        play(Story::Menu, vec![
            see("No menu to control yet").check(C::never_says("File", "controls")),
            s("click:File", "Open the menu").check(C::controls("File", "menu", "File")).check(C::says("File", "labelled by")),
            s("key:Escape", "Close it").check(C::never_says("File", "controls")).check(C::no_aria("menu \"File\"")),
            s("key:Down", "Reopen from the keyboard").check(C::controls("File", "menu", "File")),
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

mod menu_virtualized {
    use super::*;
    use craft_ui::a11y::A11yNode;
    use craft_ui::events::Key;
    use craft_ui::prelude::{Harness, Role};

    fn window(variant: &str, run: impl Fn(&mut Harness)) {
        for (size, width, height) in SIZES {
            craft_ui::trace::section(0, size);
            let mut app = Harness::rx(width, height, story_page(Story::Menu));
            app.click(Role::Tab.labeled(variant)).click(Role::Button.labeled("Actions"));
            assert!(app.accessibility().iter().any(|node| node.role == Role::Menu));
            run(&mut app);
        }
    }

    fn items(app: &Harness) -> Vec<A11yNode> {
        app.accessibility().into_iter().filter(|node| node.role == Role::MenuItem).collect()
    }

    #[test]
    fn virtual_menu_positions_are_one_based() {
        window("Virtual menu with three items", |app| {
            let positions = items(app).into_iter().map(|item| item.pos_in_set).collect::<Vec<_>>();
            assert_eq!(positions, [Some(1), Some(2), Some(3)]);
        });
    }

    #[test]
    fn virtual_menu_rows_report_the_full_set_size() {
        window("Virtual menu with three items", |app| {
            let sizes = items(app).into_iter().map(|item| item.size_of_set).collect::<Vec<_>>();
            assert_eq!(sizes, [Some(3), Some(3), Some(3)]);
        });
    }

    #[test]
    fn virtual_menu_positions_continue_across_sections() {
        window("Virtual menu with two sections", |app| {
            let nodes = app.accessibility();
            let group = |name| nodes.iter().find(|node| node.role == Role::Group && node.name == name).unwrap().id;
            let first = group("First section");
            let second = group("Second section");
            let rows = items(app).into_iter().map(|item| (item.parent, item.pos_in_set, item.size_of_set)).collect::<Vec<_>>();
            assert_eq!(rows, [(Some(first), Some(1), Some(4)), (Some(first), Some(2), Some(4)),
                (Some(second), Some(3), Some(4)), (Some(second), Some(4), Some(4))]);
        });
        window("Virtual menu with long sections", |app| {
            assert!(items(app).len() < 50);
            app.press(Key::End);
            let last = items(app).into_iter().find(|item| item.name == "Object 50").unwrap();
            assert_eq!((last.pos_in_set, last.size_of_set, last.focused), (Some(50), Some(50), true));
            let second = app.accessibility().into_iter().find(|node| node.role == Role::Group && node.name == "Second section").unwrap();
            assert_eq!(last.parent, Some(second.id));
            app.press(Key::Home);
            assert!(app.is_focused(Role::MenuItem.labeled("Object 1")));
        });
    }

    #[test]
    fn a_virtual_menu_mounts_a_window_and_end_reveals_the_last_item() {
        window("Virtual menu", |app| {
            let first_rows = items(app);
            assert!(!first_rows.is_empty() && first_rows.len() < 50);
            assert_eq!((first_rows[0].pos_in_set, first_rows[0].size_of_set), (Some(1), Some(50)));
            assert_eq!(first_rows.last().unwrap().pos_in_set, Some(first_rows.len()));
            app.press(Key::End);
            let last_rows = items(app);
            assert!(last_rows.len() < 50);
            let last = last_rows.last().unwrap();
            assert_eq!((last.pos_in_set, last.size_of_set, last.focused), (Some(50), Some(50), true));
            app.press(Key::Enter);
            assert_eq!(app.text("#Ids::Count"), "Chosen: 50");
            assert!(!app.accessibility().iter().any(|node| node.role == Role::Menu));
            assert!(app.is_focused(Role::Button.labeled("Actions")));
        });
    }

    #[test]
    fn a_virtual_named_menu_keeps_pointer_focus_and_isolates_its_surroundings() {
        use craft_ui::prelude::{Tailwind, TailwindContainer, Text, px};
        use craft_ui::rx::{self, components::{Button, DropdownMenu}};
        use craft_ui::script::Script;
        let trigger = Role::Button.labeled("Open actions");
        let menu = Role::Menu.labeled("Windowed actions");
        let outside = Role::Separator.labeled("Outside the menu");
        for (size, width, height) in SIZES {
            craft_ui::trace::section(0, size);
            for tray in [false, true] {
                let mut app = Harness::rx(width, height, fixture_page(Story::Menu, move |_| {
                    let menu = DropdownMenu::new().trigger(Button::new(Text::untranslated("Open actions")))
                        .menu(|menu| (1..=50).fold(menu.accessibility_label(Text::untranslated("Windowed actions")).virtualized(32.0, px(100.0)), |menu, index| {
                            menu.item(Text::data(format!("Action {index}")), |_| {})
                        }));
                    let menu = if tray { menu.tray() } else { menu.isolate_accessibility() };
                    rx::column().items_start().child(menu).child(rx::div().role(Role::Separator)
                        .aria_label(Text::untranslated("Outside the menu")).w_full().h(px(1.0))).into()
                }));
                assert!(app.exists(outside));
                let open = if tray { "tap:@Open actions" } else { "click:@Open actions" };
                app.play(&Script::new("Open the virtual menu", vec![s(open, "Open from the pointer")])).unwrap();
                assert!(app.is_focused(menu));
                assert!(!app.exists(outside));
                let mounted = items(&app).len();
                assert!(mounted > 0 && mounted < 50);
                app.press(Key::End);
                assert!(app.is_focused(Role::MenuItem.labeled("Action 50")));
                assert!(!app.exists(outside));
                app.press(Key::Escape);
                assert!(!app.exists(menu));
                assert!(app.exists(outside));
                assert!(app.is_focused(trigger));
            }
        }
    }

}

mod menu_subdialogs {
    use super::*;
    use craft_ui::a11y::Popup;
    use craft_ui::events::Key;
    use craft_ui::prelude::{Harness, Role};

    const TRIGGER: &str = "Menu button";
    const SHARE: &str = "Share…";
    const NESTED: &str = "Nested subdialog";
    const DELETE: &str = "Delete…";
    const PERMISSION: &str = "Contact your administrator for permissions to delete.";

    fn ordinary_menu(variant: &str, run: impl Fn(&mut Harness)) {
        for (name, width, height) in SIZES {
            craft_ui::trace::section(0, name);
            let mut app = Harness::rx(width, height, story_page(Story::Menu));
            app.click(Role::Tab.labeled(variant));
            run(&mut app);
        }
    }

    fn dialogs(app: &Harness, expected: &[&str]) {
        let nodes = app.accessibility();
        let names = nodes.iter().filter(|node| node.role == Role::Dialog).map(|node| node.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names, expected);
    }

    fn branch(app: &Harness, label: &str, expanded: bool) {
        let node = app.accessibility().into_iter().find(|node| node.role == Role::MenuItem && node.name == label).unwrap();
        assert_eq!(node.has_popup, Some(Popup::Menu));
        assert_eq!(node.expanded, Some(expanded));
    }

    /// React Aria Subdialog: forward and reverse Tab stay in the form once entered.
    #[test]
    fn a_menu_subdialog_contains_tab_focus_in_its_form() {
        ordinary_menu("Menu form dialog", |app| {
            dialogs(app, &[]);
            app.click(Role::Button.labeled(TRIGGER));
            dialogs(app, &[TRIGGER]);
            assert_eq!(app.accessibility().iter().filter(|node| node.role == Role::MenuItem).count(), 5);
            branch(app, SHARE, false);
            app.hover(Role::MenuItem.labeled(SHARE));
            dialogs(app, &[TRIGGER, "Sign up"]);
            branch(app, SHARE, true);
            app.click(Role::TextInput.labeled("First name"));
            assert!(app.is_focused(Role::TextInput.labeled("First name")));
            app.press(Key::Tab);
            assert!(app.is_focused(Role::TextInput.labeled("Last name")));
            app.press(Key::Tab);
            assert!(app.is_focused(Role::TextInput.labeled("First name")));
        });
    }

    fn open_nested(app: &mut Harness) {
        app.click(Role::Button.labeled(TRIGGER));
        branch(app, SHARE, false);
        app.hover(Role::MenuItem.labeled(SHARE));
        dialogs(app, &[TRIGGER, "Share options"]);
        assert!(app.exists(Role::Button.labeled("Test")));
        assert_eq!(app.accessibility().iter().filter(|node| node.role == Role::Menu).count(), 2);
        branch(app, NESTED, false);
        app.hover(Role::MenuItem.labeled(NESTED));
        dialogs(app, &[TRIGGER, "Share options", "Contact"]);
        branch(app, NESTED, true);
        assert!(app.is_focused(Role::TextInput.labeled("Email")));
    }

    /// React Aria Subdialog: Escape unwinds the nested layers in order.
    #[test]
    fn nested_menu_subdialogs_restore_focus_one_level_at_a_time() {
        ordinary_menu("Nested menu dialogs", |app| {
            open_nested(app);
            app.press(Key::Escape);
            dialogs(app, &[TRIGGER, "Share options"]);
            assert!(app.is_focused(Role::MenuItem.labeled(NESTED)));
            app.press(Key::Escape);
            dialogs(app, &[TRIGGER]);
            assert!(app.is_focused(Role::MenuItem.labeled(SHARE)), "{}", app.aria_snapshot());
        });
    }

    /// React Aria Subdialog: a press outside the menu closes the whole chain.
    #[test]
    fn a_press_outside_an_ordinary_menu_closes_all_subdialogs() {
        ordinary_menu("Nested menu dialogs", |app| {
            open_nested(app);
            app.click(Role::Button.labeled("Outside menu"));
            dialogs(app, &[]);
            assert!(!app.accessibility().iter().any(|node| node.role == Role::Menu));
        });
    }

    /// React Aria SubmenuTrigger with non-menu content, opened by pointer.
    #[test]
    fn a_pointer_opened_menu_dialog_keeps_the_item_focused_without_an_action() {
        ordinary_menu("Menu information dialog", |app| {
            app.click(Role::Button.labeled(TRIGGER)).click(Role::MenuItem.labeled(DELETE));
            dialogs(app, &[TRIGGER, "Delete permissions"]);
            assert!(app.exists(PERMISSION));
            assert_eq!(app.text("#Ids::Count"), "Actions: 0");
            assert!(app.is_focused(Role::MenuItem.labeled(DELETE)), "{}", app.aria_snapshot());
            app.press(Key::Escape);
            dialogs(app, &[]);
            assert!(app.is_focused(Role::Button.labeled(TRIGGER)));
            app.click(Role::Button.labeled(TRIGGER)).click(Role::MenuItem.labeled("Open"));
            assert_eq!(app.text("#Ids::Count"), "Actions: 1");
        });
    }

    /// React Aria SubmenuTrigger with non-menu content, opened by keyboard.
    #[test]
    fn a_keyboard_opened_menu_dialog_focuses_itself_and_returns_to_its_item() {
        ordinary_menu("Menu information dialog", |app| {
            app.focus(Role::Button.labeled(TRIGGER)).press(Key::Down);
            assert!(app.is_focused(Role::MenuItem.labeled(DELETE)), "{}", app.aria_snapshot());
            app.press(Key::Enter);
            dialogs(app, &[TRIGGER, "Delete permissions"]);
            assert!(app.exists(PERMISSION));
            assert_eq!(app.text("#Ids::Count"), "Actions: 0");
            assert!(app.is_focused(Role::Dialog.labeled("Delete permissions")));
            app.press(Key::Escape);
            dialogs(app, &[TRIGGER]);
            assert!(app.is_focused(Role::MenuItem.labeled(DELETE)), "{}", app.aria_snapshot());
        });
    }
}

mod menu_autocomplete {
    use super::*;
    use craft_ui::a11y::State;

    const FIELD: &str = "Search actions";
    const INPUT: &str = "@Search actions";
    const FOO: &str = "@Foo";
    const BAR: &str = "@Bar";
    const BAZ: &str = "@Baz";

    fn start(mode: &'static str) -> Vec<Step> {
        vec![
            s(mode, "Show a searchable menu"),
            s("click:@Outside actions", "Begin before the search field"),
            s("key:Tab", "Tab to the field").check(C::focused(INPUT)).check(C::active(FIELD)),
        ]
    }

    fn standard(steps: Vec<Step>) {
        play(Story::Menu, [start("click:@Autocomplete menu"), steps].concat());
    }

    fn to_branch(mode: &'static str) -> Vec<Step> {
        [start(mode), vec![
            s("key:Down", "Move to the first menu item").check(C::active("Foo")),
            s("key:Down", "Move to the branch that opens another panel")
                .check(C::active("Bar")).check(C::popup("Bar", "menu")).check(C::ring(BAR, true)),
        ]].concat()
    }

    #[test]
    fn hovering_a_menu_item_changes_the_searchbox_active_descendant() {
        standard(vec![
            s("click:@Search actions", "Use mouse modality while keeping focus in the field"),
            s("hover:@Baz", "Move over Baz without moving keyboard focus")
                .check(C::active("Baz")).check(C::focused(INPUT)).check(C::State(BAZ, State::Focus, true))
                .check(C::ring(BAZ, false)).check(C::State(INPUT, State::Focus, false)),
        ]);
    }

    #[test]
    fn keyboard_navigation_moves_the_focus_ring_between_the_searchbox_and_the_menu() {
        standard(vec![
            see("The field shows keyboard focus before navigation").check(C::ring(INPUT, true)).check(C::outline(INPUT, true)),
            s("key:Down", "Move the visible ring to the first menu item")
                .check(C::active("Foo")).check(C::focused(INPUT)).check(C::ring(FOO, true)).check(C::outline(FOO, true))
                .check(C::ring(INPUT, false)).check(C::State(INPUT, State::Focus, false)),
            s("click:@Search actions", "Switch to pointer modality"),
            s("hover:@Baz", "Highlight a menu item without a keyboard ring")
                .check(C::State(BAZ, State::Focus, true)).check(C::ring(BAZ, false)).check(C::ring(INPUT, false)),
            s("key:Tab", "Tab out of the search menu").check(C::focused("@After actions")),
            s("key:shift-Tab", "Return to the search field from the keyboard").check(C::focused(INPUT)),
            s("type:ba", "Search the menu and put the ring on the first enabled match").settle_ms(550.0)
                .check(C::active("Baz")).check(C::ring(BAZ, true)).check(C::ring(INPUT, false)),
            s("key:Left", "Move the caret and restore the field's ring")
                .check(C::active(FIELD)).check(C::ring(INPUT, true)).check(C::caret("b|a")),
            s("key:Down", "Return to menu navigation").check(C::active("Baz")).check(C::ring(BAZ, true)),
            s("key:Backspace", "Deleting a character restores the field's ring")
                .check(C::active(FIELD)).check(C::ring(INPUT, true)).check(C::ring(BAZ, false)),
        ]);
    }

    #[test]
    fn clicking_the_searchbox_after_hover_restores_its_focus_style() {
        standard(vec![
            s("click:@Search actions", "Focus the field by mouse").check(C::State(INPUT, State::Focus, true)),
            s("hover:@Baz", "Move the focus style to an option").check(C::State(BAZ, State::Focus, true)).check(C::active("Baz")),
            s("click:@Search actions", "Return the focus style to the field")
                .check(C::active(FIELD)).check(C::State(INPUT, State::Focus, true)).check(C::ring(INPUT, false))
                .check(C::State(BAZ, State::Focus, false)),
        ]);
    }

    #[test]
    fn returning_by_pointer_after_leaving_the_menu_restores_searchbox_focus_style() {
        standard(vec![
            s("hover:@Baz", "Show the item highlight").check(C::active("Baz")),
            s("click:@Outside actions", "Focus a control outside the autocomplete")
                .check(C::focused("@Outside actions")).check(C::State(INPUT, State::Focus, false)).check(C::ring(INPUT, false)),
            s("click:@Search actions", "Start editing the search field again")
                .check(C::active(FIELD)).check(C::State(INPUT, State::Focus, true)).check(C::ring(INPUT, false))
                .check(C::State(BAZ, State::Focus, false)),
        ]);
    }

    #[test]
    fn clicking_the_searchbox_after_keyboard_navigation_removes_the_item_ring() {
        standard(vec![
            s("key:Down", "Highlight a menu item with the keyboard").check(C::active("Foo")).check(C::ring(FOO, true)),
            s("click:@Search actions", "Refocus the field by pointer")
                .check(C::active(FIELD)).check(C::State(INPUT, State::Focus, true)).check(C::ring(INPUT, false))
                .check(C::State(FOO, State::Focus, false)).check(C::ring(FOO, false)),
        ]);
    }

    #[test]
    fn a_virtual_menu_hides_its_focus_style_while_focus_is_outside() {
        standard(vec![
            s("key:Down", "Highlight Foo without moving keyboard focus").check(C::ring(FOO, true)).check(C::active("Foo")),
            s("key:Tab", "Leave the autocomplete")
                .check(C::focused("@After actions")).check(C::State(FOO, State::Focus, false)).check(C::ring(FOO, false))
                .check(C::State(INPUT, State::Focus, false)).check(C::ring(INPUT, false)),
            s("key:shift-Tab", "Return to the previous virtual highlight")
                .check(C::focused(INPUT)).check(C::active("Foo")).check(C::ring(FOO, true)).check(C::ring(INPUT, false)),
        ]);
    }

    #[test]
    fn a_search_with_only_disabled_results_keeps_the_ring_on_the_field() {
        standard(vec![
            s("type:Ba", "Show an enabled match and a disabled match").settle_ms(550.0)
                .check(C::active("Baz")).check(C::ring(BAZ, true)).check(C::ring(INPUT, false)),
            s("type:r", "Leave only the disabled match")
                .check(C::aria("menuitem \"Bar\" [disabled]")).check(C::active(FIELD)).check(C::ring(BAR, false))
                .check(C::State(INPUT, State::Focus, true)).check(C::ring(INPUT, true)),
        ]);
    }

    #[test]
    fn an_empty_menu_search_keeps_the_ring_on_the_field() {
        standard(vec![
            s("type:Q", "Filter every entry out").check(C::no_aria("menuitem")).check(C::active(FIELD))
                .check(C::State(INPUT, State::Focus, true)).check(C::ring(INPUT, true)),
        ]);
    }

    #[test]
    fn deleting_before_the_announcement_restores_the_search_field_ring() {
        standard(vec![
            s("type:F", "Highlight Foo before announcing it to a screen reader").settle_ms(300.0)
                .check(C::active(FIELD)).check(C::ring(FOO, true)).check(C::ring(INPUT, false)),
            s("key:Backspace", "Delete while the announcement is still scheduled")
                .check(C::active(FIELD)).check(C::State(INPUT, State::Focus, true)).check(C::ring(INPUT, true)).check(C::ring(FOO, false)),
        ]);
    }

    #[test]
    fn handled_menu_navigation_does_not_reach_the_searchbox_ancestors() {
        play(Story::Menu, vec![
            s("click:@Autocomplete menu", "Show the standalone search menu"),
            s("click:@Search actions", "Focus the searchbox by pointer").check(C::focused(INPUT)).check(C::text("#Ids::Count", "Parent keys: 0")),
            s("key:Down", "Handle Down within the searchbox")
                .check(C::active("Foo")).check(C::text("#Ids::Count", "Parent keys: 0")),
        ]);
    }

    fn dialog_tabs(mode: &'static str) {
        play(Story::Menu, vec![
            s(mode, "Choose where the menu sits in the dialog"),
            s("click:@Open search menu", "Open the dialog and autofocus its searchbox").check(C::focused(INPUT)),
            s("key:Tab", "Tab to the first action inside the dialog").check(C::focused("@First action")),
            s("key:shift-Tab", "Return to the searchbox inside the dialog").check(C::focused(INPUT)),
            s("key:shift-Tab", "Move back to the second action while staying in the dialog").check(C::focused("@Second action")),
        ]);
    }

    #[test]
    fn tabs_wrap_when_the_search_menu_follows_dialog_buttons() { dialog_tabs("click:@Search after dialog buttons"); }

    #[test]
    fn tabs_wrap_when_dialog_buttons_follow_the_search_menu() { dialog_tabs("click:@Search before dialog buttons"); }

    #[test]
    fn pressing_a_virtual_menu_trigger_opens_its_submenu() {
        play(Story::Menu, [start("click:@Search with submenus"), vec![
            see("Bar exposes a submenu").check(C::popup("Bar", "menu")).check(C::hides("@First entry")),
            s("click:@Bar", "Open its submenu").check(C::expanded("Bar", true)).check(C::aria("menuitem \"First entry\"")),
        ]].concat());
    }

    #[test]
    fn hovering_a_virtual_menu_sibling_closes_the_submenu() {
        play(Story::Menu, [start("click:@Search with submenus"), vec![
            s("click:@Bar", "Open the submenu").check(C::shows("@First entry")),
            s("hover:@Baz", "Hover the next item back in the virtual menu")
                .check(C::hides("@First entry")).check(C::expanded("Bar", false)),
        ]].concat());
    }

    #[test]
    fn opening_a_submenu_keeps_the_parent_searchbox_active_descendant() {
        play(Story::Menu, [to_branch("click:@Search with submenus"), vec![
            s("key:Right", "Open the submenu and give its first item keyboard focus")
                .check(C::focused("@First entry")).check(C::active_descendant(FIELD, "Bar"))
                .check(C::State(BAR, State::Focus, false)).check(C::ring(BAR, false)),
            s("key:Left", "Return to the same virtual item in the parent")
                .check(C::focused(INPUT)).check(C::active("Bar")).check(C::State(BAR, State::Focus, true)).check(C::ring(BAR, true)),
            s("key:Down", "Go on from the previous highlight").check(C::active("Baz")).check(C::ring(BAZ, true)),
        ]].concat());
    }

    #[test]
    fn escape_leaves_nested_submenus_one_level_at_a_time() {
        play(Story::Menu, [to_branch("click:@Search with submenus"), vec![
            s("key:Right", "Open the first submenu").check(C::focused("@First entry")),
            s("key:Down", "Focus the nested submenu trigger").check(C::focused("@More entries")),
            s("key:Right", "Open the next submenu").check(C::focused("@Last entry")),
            s("key:Escape", "Return to the first submenu without closing it")
                .check(C::hides("@Last entry")).check(C::focused("@More entries")).check(C::expanded("Bar", true)),
            s("key:Escape", "Close the first submenu and focus its owner's search field")
                .check(C::hides("@More entries")).check(C::focused(INPUT)).check(C::active("Bar")),
        ]].concat());
    }

    #[test]
    fn clicking_outside_closes_all_open_submenus_of_a_search_menu() {
        play(Story::Menu, [start("click:@Search with submenus"), vec![
            s("click:@Bar", "Open the first submenu").check(C::shows("@First entry")),
            s("hover:@More entries", "Open the nested submenu by pointer").check(C::shows("@Last entry")),
            s("click:@Outside actions", "Dismiss both submenus in one outside click")
                .check(C::hides("@Last entry")).check(C::hides("@More entries")).check(C::aria("menuitem \"Bar\"")),
        ]].concat());
    }

    #[test]
    fn assistive_dismissal_closes_the_open_submenu_and_restores_the_searchbox() {
        play(Story::Menu, [to_branch("click:@Search with submenus"), vec![
            s("key:Right", "Open the submenu").check(C::focused("@First entry")),
            s("a11y-activate:@Dismiss", "Dismiss this submenu through its accessibility action")
                .check(C::hides("@First entry")).check(C::focused(INPUT)).check(C::active("Bar")),
            s("a11y-focus:@Bar", "Move accessibility focus to the parent menu item itself").check(C::focused(BAR)),
            s("a11y-activate:@Bar", "Open from the focused menu item").check(C::shows("@First entry")),
            s("a11y-activate:@Dismiss", "Dismiss and return to the menu item")
                .check(C::hides("@First entry")).check(C::focused(BAR)),
        ]].concat());
    }

    #[test]
    fn pointer_activation_opens_nested_search_subdialogs() {
        play(Story::Menu, [start("click:@Search with subdialogs"), vec![
            see("The trigger advertises the menu opened in the dialog").check(C::popup("Bar", "menu")),
            s("click:@Bar", "Open the first subdialog").check(C::aria("dialog \"Bar\"")).check(C::shows("@Search branch")),
            s("click:@More entries", "Open a deeper subdialog from its menu")
                .check(C::aria("dialog \"Bar\"")).check(C::aria("dialog \"More entries\"")).check(C::shows("@Search deeper")),
        ]].concat());
    }

    #[test]
    fn hovering_a_sibling_closes_the_nested_subdialog_only() {
        play(Story::Menu, [start("click:@Search with subdialogs"), vec![
            s("click:@Bar", "Open the first subdialog").check(C::aria("dialog \"Bar\"")),
            s("hover:@More entries", "Open a deeper subdialog by pointer").check(C::aria("dialog \"More entries\"")),
            s("hover:@First entry", "Close the deeper subdialog by hovering its sibling")
                .check(C::no_aria("dialog \"More entries\"")).check(C::aria("dialog \"Bar\"")),
        ]].concat());
    }

    #[test]
    fn a_virtual_focus_subdialog_keeps_tab_and_shift_tab_inside() {
        play(Story::Menu, [to_branch("click:@Search with subdialogs"), vec![
            s("key:Right", "Open the subdialog and focus its own searchbox").check(C::focused("@Search branch")),
            s("key:Tab", "Keep forward tabbing inside the subdialog").check(C::focused("@Search branch")),
            s("key:shift-Tab", "Keep backward tabbing inside the subdialog").check(C::focused("@Search branch")),
        ]].concat());
    }

    #[test]
    fn escape_leaves_nested_search_subdialogs_one_level_at_a_time() {
        play(Story::Menu, [to_branch("click:@Search with subdialogs"), vec![
            s("key:Right", "Open the first subdialog").check(C::focused("@Search branch")),
            s("key:Down", "Highlight the first item"),
            s("key:Down", "Highlight the next subdialog trigger").check(C::active("More entries")),
            s("key:Right", "Open the next subdialog").check(C::focused("@Search deeper")),
            s("key:Escape", "Return to the first subdialog and restore its previous highlight")
                .check(C::focused("@Search branch")).check(C::active("More entries")).check(C::no_aria("dialog \"More entries\"")),
            s("key:Escape", "Return to the root searchbox and keep its previous highlight")
                .check(C::focused(INPUT)).check(C::active("Bar")).check(C::no_aria("dialog \"Bar\"")),
        ]].concat());
    }

    #[test]
    fn assistive_dismissal_closes_the_open_subdialog_and_restores_the_searchbox() {
        play(Story::Menu, [to_branch("click:@Search with subdialogs"), vec![
            s("key:Right", "Open the subdialog").check(C::focused("@Search branch")),
            s("a11y-activate:@Dismiss", "Dismiss the subdialog through its accessibility action")
                .check(C::no_aria("dialog \"Bar\"")).check(C::focused(INPUT)).check(C::active("Bar")),
            s("a11y-focus:@Bar", "Move accessibility focus to the parent menu item itself").check(C::focused(BAR)),
            s("a11y-activate:@Bar", "Open from the focused menu item").check(C::aria("dialog \"Bar\"")),
            s("a11y-activate:@Dismiss", "Dismiss and return to the menu item")
                .check(C::no_aria("dialog \"Bar\"")).check(C::focused(BAR)),
        ]].concat());
    }

    #[test]
    fn submenu_and_subdialog_can_open_each_other_with_the_keyboard() {
        play(Story::Menu, [to_branch("click:@Search with both panel types"), vec![
            s("key:Right", "Open a subdialog from the root menu").check(C::focused("@Search branch")),
            s("key:Down", "Highlight the first item in the subdialog menu"),
            s("key:Down", "Highlight the submenu trigger").check(C::active("More entries")),
            s("key:Right", "Open a standard submenu within the subdialog").check(C::focused("@Last entry")),
            s("key:Down", "Focus the submenu's subdialog trigger").check(C::focused("@Deep details")),
            s("key:Right", "Open a subdialog from the submenu")
                .check(C::aria("dialog \"Deep details\"")).check(C::focused("@Search deeper")),
            s("key:Escape", "Return to the submenu trigger").check(C::focused("@Deep details")),
        ]].concat());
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
