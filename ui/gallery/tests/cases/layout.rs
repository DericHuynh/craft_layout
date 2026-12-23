//! The Layout stories' tests: each opens its story on a desktop and a
//! phone and plays its steps there (`craft_ui_gallery::testing::play`).

use craft_ui_gallery::testing::*;

mod card {
    use super::*;

    /// Actions
    #[test]
    fn actions() {
        play(Story::Card, vec![
            see("The card shows its title and description").check(C::shows("Pro plan")).check(C::shows("Billed monthly. Cancel at any time.")),
            s("click:Upgrade", "Press its footer's action").check(C::shows("You're on Pro.")),
            s("click:Not now", "And the other one").check(C::shows("Unlimited projects, and help within a day.")),
        ]);
    }

    /// Title and description
    #[test]
    fn title_and_description() {
        play(Story::Card, [
            vec![
                s("click:#Arg::Title", "Put the caret in the title"),
                s("key:End", "Go to its end"),
                s("type: (yearly)", "Type more").check(C::shows("Pro plan (yearly)")),
                s("click:#Arg::Description", "Put the caret in the description").check(C::focused("#Arg::Description")),
                s("key:End", "Go to its end"),
                s("key:shift-Home", "Select all of it"),
                s("type:Billed yearly.", "Type a new one").check(C::shows("Billed yearly.")).check(C::shows("Pro plan (yearly)")),
            ],
            code_says(&[".title(\"Pro plan (yearly)\")", ".description(\"Billed yearly.\")"]),
        ].concat());
    }

    /// No footer
    #[test]
    fn no_footer() {
        play(Story::Card, vec![
            s("click:#Arg::Footer", "Turn the footer off").check(C::hides("Upgrade")),
            s("click:#Arg::Footer", "And on again").check(C::shows("Upgrade")),
        ]);
    }
}

mod aspect_ratio {
    use super::*;

    /// Presets
    #[test]
    fn presets() {
        play(Story::AspectRatio, [
            vec![
                see("Video: 16 by 9").check(C::aspect("#Ids::Subject", 16.0 / 9.0)),
                s("click:Square", "Make it square").check(C::aspect("#Ids::Subject", 1.0)).check(C::shows("1 : 1")),
                s("click:Portrait", "Stand it up").check(C::aspect("#Ids::Subject", 3.0 / 4.0)),
                s("click:Ultrawide", "Make it as wide as cinema").check(C::aspect("#Ids::Subject", 21.0 / 9.0)),
            ],
            code_says(&["AspectRatio::ultrawide()"]),
        ].concat());
    }

    /// Contain
    #[test]
    fn contain() {
        play(Story::AspectRatio, [
            vec![s("click:#Arg::Contain", "Keep the picture's own size").check(C::checked("#Arg::Contain", true))],
            code_says(&[".contain()"]),
        ].concat());
    }

    /// The picture shrinks in place and can fill the frame again.
    #[test]
    fn containing_the_picture_keeps_it_centered() {
        use craft_ui::prelude::Harness;
        for (name, width, height) in SIZES {
            craft_ui::trace::section(0, name);
            let mut app = Harness::rx(width, height, story_page(Story::AspectRatio));
            let picture = |app: &Harness| {
                let bounds = app.bounds("#Ids::Subject");
                let stage = app.bounds("#Ids::Stage");
                let (x, y) = bounds.center();
                (bounds.width, bounds.height, x - stage.x, y - stage.y)
            };
            let (w, h, x, y) = picture(&app);
            app.click("#Arg::Contain").advance(400.);
            let (small_w, small_h, cx, cy) = picture(&app);
            assert!(small_w > 0. && small_w < w && small_h > 0. && small_h < h);
            assert!((cx - x).abs() <= 1. && (cy - y).abs() <= 1.);
            app.click("#Arg::Contain").advance(400.);
            let (restored_w, restored_h, _, _) = picture(&app);
            assert_eq!((restored_w, restored_h), (w, h));
        }
    }
}

mod collapsible {
    use super::*;

    /// Open and close
    #[test]
    fn open_and_close() {
        play(Story::Collapsible, vec![
            see("Closed").check(C::expanded("Order details", false)).check(C::hides("#Ids::Subject")),
            s("click:Order details", "Open it").check(C::expanded("Order details", true)).check(C::shows("#Ids::Subject")),
            s("key:Enter", "Enter closes it").check(C::hides("#Ids::Subject")),
            s("key:Space", "Space opens it").check(C::shows("#Ids::Subject")),
        ]);
    }

    /// RAC Disclosure: should support aria label (its trigger in a heading,
    /// its panel a group named by it)
    #[test]
    fn a_heading_over_a_named_panel() {
        play(Story::Collapsible, vec![
            see("Its trigger sits in a heading").check(C::aria("heading \"Order details\"")),
            s("click:Order details", "Open it: its panel is a group named by the trigger").check(C::aria("group \"Order details\"")).check(C::controls("Order details", "group", "Order details")).check(C::says("Order details", "labelled by")),
        ]);
    }

    /// RA useDisclosure: should keep panel hidden when toggling disabled
    /// state
    #[test]
    fn toggling_disabled_keeps_it_closed() {
        play(Story::Collapsible, [
            vec![
                s("click:#Arg::Disabled", "Disable it").check(C::says("Order details", "disabled")),
                s("click:Order details", "A press does nothing").check(C::expanded("Order details", false)).check(C::hides("#Ids::Subject")),
                s("click:#Arg::Disabled", "Enable it again: still closed").check(C::never_says("Order details", "disabled")).check(C::hides("#Ids::Subject")),
            ],
            code_says(&[".disabled(|_| false)"]),
        ].concat());
    }

    /// RAC Disclosure: should expand a disabled disclosure via isExpanded
    #[test]
    fn the_app_opens_a_disabled_one() {
        play(Story::Collapsible, vec![
            s("click:#Arg::Disabled", "Disable it").check(C::says("Order details", "disabled")),
            s("click:#Arg::Checked", "The app opens it").check(C::shows("#Ids::Subject")).check(C::expanded("Order details", true)),
        ]);
    }

    /// RAC Disclosure: should support interactive elements adjacent to
    /// heading
    #[test]
    fn a_control_beside_its_trigger() {
        play(Story::Collapsible, vec![
            s("click:@Copy order number", "Press the button beside it").check(C::text("#Ids::Count", "Order number copied 1 times"))
                .check(C::expanded("Order details", false)).check(C::hides("#Ids::Subject")),
        ]);
    }

    /// RAC Disclosure: should support nested Disclosures
    #[test]
    fn one_inside_another() {
        play(Story::Collapsible, vec![
            s("click:Order details", "Open the outer one: the inner stays closed").check(C::shows("#Ids::Subject")).check(C::hides("#Ids::Value")),
            s("click:Boxes", "Open the inner one").check(C::shows("#Ids::Value")).check(C::expanded("Order details", true)),
            s("click:Boxes", "Close it again").check(C::hides("#Ids::Value")).check(C::shows("#Ids::Subject")),
        ]);
    }

    /// RAC Disclosure: should not expand or collapse on repeat keydown
    /// events
    #[test]
    fn a_held_key_toggles_once() {
        play(Story::Collapsible, vec![
            s("click:Order details", "Open it").check(C::shows("#Ids::Subject")),
            s("key:Enter", "Enter closes it").check(C::hides("#Ids::Subject")),
            s("key-repeat:Enter", "Held, it does not open again").check(C::hides("#Ids::Subject")),
            s("key-repeat:Enter", "Still held").check(C::hides("#Ids::Subject")),
            s("key:Enter", "Pressed again: it opens").check(C::shows("#Ids::Subject")),
            s("key-repeat:Enter", "Held, it stays open").check(C::shows("#Ids::Subject")),
        ]);
    }

    /// Without its chevron
    #[test]
    fn without_its_chevron() {
        play(Story::Collapsible, [
            vec![
                see("The trigger has a chevron").check(C::icons("@Order details", 1)),
                s("click:#Arg::Indicator", "Drop the chevron")
                    .check(C::checked("#Arg::Indicator", false))
                    .check(C::icons("@Order details", 0)),
                s("click:Order details", "The trigger still opens the panel")
                    .check(C::expanded("Order details", true))
                    .check(C::icons("@Order details", 0)),
            ],
            code_says(&[".show_indicator(false)"]),
        ].concat());
    }
}

mod control_sizes {
    use super::*;

    /// Choose a size
    #[test]
    fn choose_a_size() {
        play(Story::ControlSizes, [
            vec![
                see("The row is medium").check(C::selected("Medium")),
                s("click:Large", "Make the row large").check(C::selected("Large")),
                s("click:Extra small", "And extra small").check(C::selected("Extra small")),
            ],
            code_says(&["Size::XSmall", "env::ControlSize"]),
        ].concat());
    }

    /// Sized controls still work
    #[test]
    fn sized_controls_still_work() {
        play(Story::ControlSizes, vec![
            s("click:Large", "Make the row large").check(C::selected("Large")),
            s("click:I agree to the terms", "Tick the checkbox").check(C::checked("I agree to the terms", true)),
            s("click:Italic", "Choose in the group").check(C::checked("Italic", true)),
            s("click:Activity", "Choose a tab").check(C::selected("Activity")),
        ]);
    }

    /// A roomier scale
    #[test]
    fn a_roomier_scale() {
        play(Story::ControlSizes, [
            vec![
                see("The kit's scale").check(C::selected("Kit")),
                s("click:Roomy", "Every size taller and wider, through the theme").check(C::selected("Roomy")),
                s("click:I agree to the terms", "Its controls still work").check(C::checked("I agree to the terms", true)),
            ],
            code_says(&["with_controls"]),
        ].concat());
    }
}

mod accordion {
    use super::*;

    /// One open at a time
    #[test]
    fn one_open_at_a_time() {
        play(Story::Accordion, vec![
            see("All closed").check(C::expanded("Shipping", false)).check(C::hides("We ship within two working days.")),
            s("click:Shipping", "Open a section").check(C::expanded("Shipping", true)).check(C::shows("We ship within two working days.")),
            s("click:Returns", "Open another: the first closes").check(C::shows("Send it back within thirty days.")).check(C::hides("We ship within two working days.")),
            s("click:Warranty", "A disabled section stays closed").check(C::expanded("Warranty", false)),
        ]);
    }

    /// Several open
    #[test]
    fn several_open() {
        play(Story::Accordion, [
            vec![
                s("click:#Arg::Multiple", "Let several be open").check(C::checked("#Arg::Multiple", true)),
                s("click:Shipping", "Open one"),
                s("click:Returns", "And another").check(C::shows("We ship within two working days.")).check(C::shows("Send it back within thirty days.")),
            ],
            code_says(&[".multiple(true)"]),
        ].concat());
    }

    /// RAC DisclosureGroup: should disable all Disclosures when
    /// DisclosureGroup is disabled; stately: should respect isDisabled
    #[test]
    fn all_disabled_together() {
        play(Story::Accordion, [
            vec![
                s("click:#Arg::Disabled", "Disable the accordion").check(C::says("Shipping", "disabled")).check(C::says("Returns", "disabled")),
                s("click:Shipping", "Its headers do nothing").check(C::expanded("Shipping", false)).check(C::hides("We ship within two working days.")),
            ],
            code_says(&[".disabled(|_| true)"]),
        ].concat());
    }

    /// RAC DisclosureGroup: should support nested DisclosureGroups
    #[test]
    fn an_accordion_inside_another() {
        play(Story::Accordion, vec![
            s("click:Returns", "Open the section holding another accordion").check(C::shows("By mail")).check(C::hides("Print the label and drop the box at any post office.")),
            s("click:By mail", "Open the inner section").check(C::shows("Print the label and drop the box at any post office.")).check(C::expanded("Returns", true)),
            s("click:By mail", "Close it").check(C::hides("Print the label and drop the box at any post office.")).check(C::shows("Send it back within thirty days.")),
        ]);
    }
}

mod group_box {
    use super::*;

    /// Holds its controls
    #[test]
    fn holds_its_controls() {
        play(Story::GroupBox, [
            vec![
                see("Its title and controls").check(C::shows("Connectivity")).check(C::checked("Wi-Fi", true)),
                s("click:Wi-Fi", "Its controls work").check(C::checked("Wi-Fi", false)),
                s("click:Outline", "Outline it").check(C::selected("Outline")),
            ],
            code_says(&["GroupBoxVariant::Outline"]),
        ].concat());
    }
}

mod toolbar {
    use super::*;

    #[test]
    fn its_divider_is_exposed_across_the_toolbar() {
        play(Story::Toolbar, vec![
            see("The horizontal toolbar has a vertical divider").check(C::says("#Ids::Subject", "horizontal"))
                .check(C::aria("separator")).check(C::says("#Ids::Inner", "vertical")),
            s("click:#Arg::Vertical", "The vertical toolbar has a horizontal divider")
                .check(C::says("#Ids::Subject", "vertical")).check(C::aria("separator"))
                .check(C::never_says("#Ids::Inner", "vertical")),
        ]);
    }

    /// Arrow keys move between tools
    #[test]
    fn arrow_keys_move_between_tools() {
        play(Story::Toolbar, vec![
            s("click:@Bold", "Press a tool").check(C::says("Bold", "pressed")).check(C::focused("@Bold")),
            s("key:Right", "Right moves to the next").check(C::focused("@Italic")),
            s("key:Right", "And the next").check(C::focused("@Undo")),
            s("key:Enter", "Use it").check(C::text("#Ids::Value", "Undone")),
        ]);
    }

    /// RA Toolbar: supports RTL
    #[test]
    fn right_to_left() {
        play(Story::Toolbar, [
            vec![
                s("click:#Arg::Rtl", "Lay it out right to left").check(C::checked("#Arg::Rtl", true)),
                s("click:@Bold", "Press a tool").check(C::focused("@Bold")),
                s("key:Left", "Left moves to the next").check(C::focused("@Italic")),
                s("key:Right", "Right moves back").check(C::focused("@Bold")),
                s("key:Down", "Down does not move across").check(C::focused("@Bold")),
            ],
            code_says(&["Dir::Rtl"]),
        ].concat());
    }

    /// RA Toolbar: supports RTL with orientation vertical
    #[test]
    fn vertical_right_to_left() {
        play(Story::Toolbar, [
            vec![
                s("click:#Arg::Vertical", "Stack the tools").check(C::checked("#Arg::Vertical", true)),
                s("click:#Arg::Rtl", "Right to left"),
                s("click:@Bold", "Press a tool").check(C::focused("@Bold")),
                s("key:Down", "Down moves to the next").check(C::focused("@Italic")),
                s("key:Up", "Up moves back").check(C::focused("@Bold")),
                s("key:Left", "Left and Right do not move").check(C::focused("@Bold")),
                s("key:Right", "Nor Right").check(C::focused("@Bold")),
            ],
            code_says(&[".vertical()", "Dir::Rtl"]),
        ].concat());
    }

    /// Arrows pass a disabled tool; Home and End go to the ends
    #[test]
    fn arrows_pass_a_disabled_tool() {
        play(Story::Toolbar, [
            vec![
                s("click:#Arg::Disabled", "Add a disabled Redo").check(C::checked("#Arg::Disabled", true)),
                s("click:@Undo", "Take Undo").check(C::focused("@Undo")),
                s("key:Right", "Right passes Redo, round to the first").check(C::focused("@Bold")),
                s("key:End", "End goes to the last that can take focus").check(C::focused("@Undo")),
                s("key:Home", "Home to the first").check(C::focused("@Bold")),
            ],
            code_says(&[".disabled(|_| true)"]),
        ].concat());
    }

    #[test]
    fn tab_restores_the_last_tool_without_redirecting_pointer_or_accessibility_focus() {
        for example in ["click:Keyboard entry with kit buttons", "click:Keyboard entry with native buttons"] {
            play(Story::Toolbar, vec![
                s(example, "Use a one-stop toolbar with this button kind")
                    .check(C::says("First tool", "tab stop")).check(C::never_says("Second tool", "tab stop")),
                s("click:@Second tool", "Click the second tool directly").check(C::focused("@Second tool"))
                    .check(C::says("Second tool", "tab stop")).check(C::never_says("First tool", "tab stop")),
                s("key:Tab", "Tab once to leave the toolbar").check(C::focused("@After tools")),
                s("click:@First tool", "A pointer may focus the first tool").check(C::focused("@First tool")),
                s("click:@After tools", "Focus the control after the toolbar"),
                s("key:shift-Tab", "Keyboard reentry restores the most recent tool").check(C::focused("@First tool")),
                s("key:Right", "Focus the second tool using an arrow").check(C::focused("@Second tool")),
                s("key:Tab", "Tab again leaves the toolbar").check(C::focused("@After tools")),
                s("a11y-activate:@First tool", "An accessibility action may explicitly focus the first tool").check(C::focused("@First tool")),
                s("key:Down", "Returning to keyboard interaction leaves the explicit focus intact").check(C::focused("@First tool")),
                s("key:shift-Tab", "The toolbar has one stop in the reverse direction too").check(C::focused("@Before tools")),
                s("key:Tab", "Reenter on the control last focused through accessibility").check(C::focused("@First tool")),
            ]);
        }
    }

    #[test]
    fn arrow_focus_reveals_each_tool_in_the_scroll_viewport() {
        play(Story::Toolbar, vec![
            s("click:Scrolling tools", "Show two tools wider than their viewport"),
            s("click:@Before tools", "Focus the button before the scroller"),
            s("key:Tab", "Enter on the first tool without scrolling").check(C::focused("@First tool"))
                .check(C::text("#Ids::Value", "Start in view")),
            s("key:Right", "Reveal the far tool by moving focus").check(C::focused("@Last tool"))
                .check(C::text("#Ids::Value", "End revealed")),
            s("key:Left", "Reveal the first tool again by moving focus back").check(C::focused("@First tool"))
                .check(C::text("#Ids::Value", "Start in view")),
        ]);
    }

    #[test]
    fn toolbar_arrows_preserve_the_roles_and_keys_of_mixed_controls() {
        play(Story::Toolbar, vec![
            s("click:Mixed tools", "Show a text field next to buttons, a checkbox and a link")
                .check(C::aria("toolbar \"Tools\"")).check(C::aria("textbox \"Input before toolbar\""))
                .check(C::aria("button \"B\"")).check(C::aria("button \"U\"")).check(C::aria("button \"I\""))
                .check(C::aria("checkbox \"Night mode\"")).check(C::aria("link \"Help\"")),
            s("click:@Input before toolbar", "Focus the preceding text field"),
            s("type:abc", "Type in the field"),
            s("key:Left", "Move its caret without entering the toolbar").check(C::focused("@Input before toolbar")).check(C::caret("ab|c")),
            s("key:Tab", "Enter the toolbar on Bold").check(C::focused("@B")),
            s("key:Space", "Toggle Bold without moving focus").check(C::says("B", "pressed")).check(C::focused("@B")),
            s("key:Right", "Move to Underline").check(C::focused("@U")),
            s("key:Right", "Move to Italic").check(C::focused("@I")),
            s("key:Right", "Move to the Night mode checkbox").check(C::focused("@Night mode")).check(C::checked("Night mode", false)),
            s("key:Space", "Toggle the checkbox").check(C::checked("Night mode", true)).check(C::focused("@Night mode")),
            s("key:Right", "Move to Help").check(C::focused("@Help")),
            s("key:Right", "Arrows stop at the last tool").check(C::focused("@Help")),
            s("key:Enter", "Activate the link with its own key").check(C::opened("https://example.com/toolbar-help")),
        ]);
    }
}

mod resizable {
    use super::*;

    /// Keys move the handle
    #[test]
    fn keys_move_the_handle() {
        play(Story::Resizable, vec![
            see("Two panels and a handle").check(C::shows("Navigator")).check(C::shows("Editor")).check(C::shows("@Resize")),
            s("click:@Resize", "Take the handle"),
            s("key:Right", "Right widens the first panel").check(C::text("#Ids::Value", "Resized 1 times")),
            s("key:Left", "Left narrows it").check(C::text("#Ids::Value", "Resized 2 times")),
        ]);
    }

    /// Vertical
    #[test]
    fn vertical() {
        play(Story::Resizable, [
            vec![
                s("click:#Arg::Vertical", "Stack the panels").check(C::checked("#Arg::Vertical", true)),
                s("click:@Resize", "Take the handle"),
                s("key:Down", "Down moves it").check(C::text("#Ids::Value", "Resized 1 times")),
            ],
            code_says(&["Resizable::vertical()"]),
        ].concat());
    }

    /// An arrow moves it a control's height
    #[test]
    fn an_arrow_moves_it_a_controls_height() {
        play(Story::Resizable, [
            vec![
                s("click:@Resize", "Take the handle"),
                s("key:Right", "Medium: 32 pixels a step").check(C::text("#Ids::Count", "Navigator 144 px wide")),
                s("click:Small", "Small controls").check(C::selected("Small")),
                s("click:@Resize", "Take the handle"),
                s("key:Right", "Small: 24 pixels a step").check(C::text("#Ids::Count", "Navigator 136 px wide")),
                s("click:Extra small", "Extra small controls").check(C::selected("Extra small")),
                s("click:@Resize", "Take the handle"),
                s("key:Right", "Extra small: 20 pixels a step").check(C::text("#Ids::Count", "Navigator 132 px wide")),
            ],
            code_says(&[".with_size(Size::XSmall)"]),
        ].concat());
    }

    /// Name the handle
    #[test]
    fn name_the_handle() {
        play(Story::Resizable, [
            vec![
                s("click:#Arg::Label", "Into the label"),
                s("type:Navigator width", "Name the group").check(C::shows("@Navigator width")).check(C::hides("@Resize")),
                s("click:@Navigator width", "The handle has its name"),
                s("key:Right", "And still moves").check(C::text("#Ids::Value", "Resized 1 times")),
            ],
            code_says(&[".label(\"Navigator width\")", "cx[width] = sizes[0]"]),
        ].concat());
    }
}

mod scroll_area {
    use super::*;

    /// Scrolls its content
    #[test]
    fn scrolls_its_content() {
        play(Story::ScrollArea, vec![
            see("At the top").check(C::text("#Ids::Value", "Scrolled 0 px")),
            s("scroll:#Ids::Subject:120", "Scroll down").check(C::hides("Scrolled 0 px")),
            s("scroll:#Ids::Subject:-1000", "And back to the top").check(C::text("#Ids::Value", "Scrolled 0 px")),
        ]);
    }

    /// A scrollbar always shown
    #[test]
    fn a_scrollbar_always_shown() {
        play(Story::ScrollArea, [
            vec![s("click:Always", "Always show the bar").check(C::selected("Always"))],
            code_says(&["ScrollbarShow::Always"]),
        ].concat());
    }
}

mod title_bar {
    use super::*;

    /// Holds a title
    #[test]
    fn holds_a_title() {
        play(Story::TitleBar, [
            vec![
                see("Its title").check(C::shows("Untitled")),
                s("click:#Arg::Title", "Put the caret in the title"),
                s("key:End", "Go to its end"),
                s("key:shift-Home", "Select all of it"),
                s("type:Report.md", "Name the window").check(C::shows("Report.md")),
            ],
            code_says(&["\"Report.md\""]),
        ].concat());
    }
}

mod status_bar {
    use super::*;

    /// Items at both ends
    #[test]
    fn items_at_both_ends() {
        play(Story::StatusBar, vec![
            see("Its items").check(C::shows("Ready")).check(C::shows("Ln 4, Col 12")).check(C::shows("UTF-8")),
            s("click:#Ids::Value", "Its controls work").check(C::shows("UTF-16")),
        ]);
    }
}

mod header {
    use super::*;

    /// Start, title and end
    #[test]
    fn start_title_and_end() {
        play(Story::Header, [
            vec![
                see("Its title").check(C::shows("Inbox")),
                s("click:Back", "Its start button works").check(C::shows("Went back")),
                s("click:#Arg::Title", "Put the caret in the title"),
                s("key:End", "Go to its end"),
                s("type: (3)", "Change the title").check(C::shows("Inbox (3)")),
            ],
            code_says(&[".title(\"Inbox (3)\")"]),
        ].concat());
    }
}

mod focus_group {
    //! React Aria's focus manager (`useFocusManager` in a `FocusScope`),
    //! as `craft_ui::focus` moves.
    use super::*;

    /// RA FocusScope focus manager: should move focus forward; should move
    /// focus forward but only to tabbable elements while accounting for
    /// container elements within the scope (without tabbable); Focusable:
    /// supports excludeFromTabOrder
    #[test]
    fn on_past_what_takes_no_focus() {
        play(Story::FocusGroup, vec![
            s("click:@One", "Start on One").check(C::focused("@One")),
            s("key:Down", "On to Two, in a box of its own").check(C::focused("@Two")),
            s("key:Down", "On to Three, left out of Tab's order but focusable").check(C::focused("@Three")).check(C::says("Three", "focusable")),
            s("key:Down", "Past Four, which is disabled, to Five").check(C::focused("@Five")),
            s("key:Down", "From the last, nowhere").check(C::focused("@Five")),
            s("click:@Two", "Back to Two"),
            s("key:Tab", "Tab passes Three and Four").check(C::focused("@Five")),
        ]);
    }

    /// RA FocusScope focus manager: should move focus backward
    #[test]
    fn back() {
        play(Story::FocusGroup, vec![
            s("click:@Five", "Start on Five"),
            s("key:Up", "Back past Four to Three").check(C::focused("@Three")),
            s("key:Up", "To Two").check(C::focused("@Two")),
            s("key:Up", "To One").check(C::focused("@One")),
            s("key:Up", "From the first, nowhere").check(C::focused("@One")),
            s("key:End", "End goes to the last").check(C::focused("@Five")),
            s("key:Home", "Home to the first").check(C::focused("@One")),
        ]);
    }

    /// RA FocusScope focus manager: should move focus forward and wrap
    /// around; should move focus backward and wrap around
    #[test]
    fn round() {
        play(Story::FocusGroup, [
            vec![
                s("click:#Arg::Wrap", "Go round at the ends").check(C::checked("#Arg::Wrap", true)),
                s("click:@Five", "Start on Five"),
                s("key:Down", "Down goes round to One").check(C::focused("@One")),
                s("key:Up", "Up goes round to Five").check(C::focused("@Five")),
            ],
            code_says(&["wrap: true"]),
        ].concat());
    }

    /// RA FocusScope focus manager: should move focus forward but only to
    /// tabbable elements; backward but only to tabbable elements; both
    /// while accounting for container elements within the scope
    #[test]
    fn tab_stops_only() {
        play(Story::FocusGroup, [
            vec![
                s("click:#Arg::Tabbable", "Move to Tab stops only").check(C::checked("#Arg::Tabbable", true)),
                s("click:@Two", "Start on Two, in its box"),
                s("key:Down", "Down passes Three, out of Tab's order").check(C::focused("@Five")),
                s("key:Up", "Up passes it too").check(C::focused("@Two")),
                s("key:Up", "Out of the box to One").check(C::focused("@One")),
            ],
            code_says(&["tabbable: true"]),
        ].concat());
    }

    /// RA FocusScope focus manager: should move focus forward and allow
    /// users to skip certain elements; backward too
    #[test]
    fn skip_what_the_filter_turns_away() {
        play(Story::FocusGroup, [
            vec![
                s("click:#Arg::Skip", "Turn Two away").check(C::checked("#Arg::Skip", true)),
                s("click:@One", "Start on One"),
                s("key:Down", "Down passes Two").check(C::focused("@Three")),
                s("key:Up", "Up passes it too").check(C::focused("@One")),
            ],
            code_says(&["accept: Some("]),
        ].concat());
    }
}
