//! The Inputs stories' tests: each opens its story on a desktop and a
//! phone and plays its steps there (`craft_ui_gallery::testing::play`).

use craft_ui_gallery::testing::*;

mod switch {
    use super::*;

    /// Press and Space
    #[test]
    fn press_and_space() {
        play(Story::Switch, vec![
            see("It starts on").check(C::checked("Wi-Fi", true)),
            s("click:#Ids::Subject", "Turn it off").check(C::checked("Wi-Fi", false)),
            s("key:Space", "Space turns it back on").check(C::checked("Wi-Fi", true)),
        ]);
    }

    /// From the control
    #[test]
    fn from_the_control() {
        play(Story::Switch, [
            vec![s("click:#Arg::Checked", "Turn the control off").check(C::checked("#Arg::Checked", false)).check(C::checked("Wi-Fi", false))],
            code_says(&["cx.input(false)"]),
        ].concat());
    }

    /// RAC Switch: should support read only state
    #[test]
    fn read_only_it_stays() {
        play(Story::Switch, [
            vec![
                s("click:#Arg::ReadOnly", "Make it read only").check(C::says("Wi-Fi", "read only")),
                s("click:#Ids::Subject", "A press: still on, but focused").check(C::checked("Wi-Fi", true)).check(C::focused("#Ids::Subject")),
                s("key:Space", "Space: still on").check(C::checked("Wi-Fi", true)),
            ],
            code_says(&[".read_only(|_| true)"]),
        ].concat());
    }

    /// RAC Switch: should support implicit form submission from a focused
    /// switch on Enter
    #[test]
    fn enter_submits_its_form() {
        play(Story::Switch, vec![
            s("click:#Ids::Subject", "Focus it: off now").check(C::checked("Wi-Fi", false)),
            s("key:Enter", "Enter submits, and leaves it off").check(C::text("#Ids::Count", "Submitted 1 times")).check(C::checked("Wi-Fi", false)),
        ]);
    }

    /// RAC Switch: should support required state
    #[test]
    fn required_and_invalid() {
        play(Story::Switch, vec![
            see("Neither").check(C::never_says("Wi-Fi", "required")).check(C::never_says("Wi-Fi", "invalid")),
            s("click:#Arg::Required", "Required").check(C::says("Wi-Fi", "required")),
            s("click:#Arg::Invalid", "Invalid").check(C::says("Wi-Fi", "invalid")),
        ]);
    }

    /// RAC Switch: should support description, and follow its changes
    #[test]
    fn its_description_is_read() {
        play(Story::Switch, vec![
            see("No description").check(C::never_says("Wi-Fi", "described")),
            s("click:#Arg::Description", "Describe it").check(C::says("Wi-Fi", "described \"Uses more battery.\"")).check(C::shows("Uses more battery.")),
            s("click:#Arg::Description", "Take it away").check(C::never_says("Wi-Fi", "described")),
        ]);
    }
}

mod checkbox {
    use super::*;

    /// Press and Space
    #[test]
    fn press_and_space() {
        play(Story::Checkbox, vec![
            see("It starts unchecked").check(C::checked("I agree to the terms", false)),
            s("click:I agree to the terms", "Press its label").check(C::checked("I agree to the terms", true)),
            s("key:Space", "Space unchecks it").check(C::checked("I agree to the terms", false)),
        ]);
    }

    /// RAC Checkbox: should support focus ring
    #[test]
    fn the_keyboard_rings_it() {
        play(Story::Checkbox, vec![
            s("click:@I agree to the terms", "Click it: focused, no ring").check(C::focused("@I agree to the terms")).check(C::ring("@I agree to the terms", false)),
            s("key:shift-Tab", "Leave it by the keyboard"),
            s("key:Tab", "Come back: a ring").check(C::focused("@I agree to the terms")).check(C::ring("@I agree to the terms", true)),
        ]);
    }

    /// Mixed
    #[test]
    fn mixed() {
        play(Story::Checkbox, [
            vec![s("click:#Arg::Mixed", "Show it mixed").check(C::checked("#Arg::Mixed", true))],
            code_says(&[".indeterminate("]),
        ].concat());
    }

    /// RAC Checkbox: should support read only state
    #[test]
    fn read_only_it_stays() {
        play(Story::Checkbox, [
            vec![
                s("click:#Arg::ReadOnly", "Make it read only").check(C::says("I agree to the terms", "read only")),
                s("click:I agree to the terms", "A press: unchecked still").check(C::checked("I agree to the terms", false)).check(C::focused("#Ids::Subject")),
                s("key:Space", "Space: unchecked still").check(C::checked("I agree to the terms", false)),
                s("click:#Arg::ReadOnly", "Not read only"),
                s("click:I agree to the terms", "Now a press checks it").check(C::checked("I agree to the terms", true)),
            ],
            code_says(&["cx.input(true)"]),
        ].concat());
    }

    /// RAC Checkbox: should support implicit form submission from a
    /// focused checkbox on Enter
    #[test]
    fn enter_submits_its_form() {
        play(Story::Checkbox, vec![
            s("click:I agree to the terms", "Check it"),
            s("key:Enter", "Enter submits, and leaves it checked").check(C::text("#Ids::Count", "Submitted 1 times")).check(C::checked("I agree to the terms", true)),
            s("key:Space", "Space still toggles").check(C::checked("I agree to the terms", false)).check(C::text("#Ids::Count", "Submitted 1 times")),
        ]);
    }

    /// RAC Checkbox: should support invalid and required state
    #[test]
    fn required_and_invalid() {
        play(Story::Checkbox, vec![
            see("Neither").check(C::never_says("I agree to the terms", "required")).check(C::never_says("I agree to the terms", "invalid")),
            s("click:#Arg::Required", "Required").check(C::says("I agree to the terms", "required")),
            s("click:#Arg::Invalid", "Invalid").check(C::says("I agree to the terms", "invalid")),
            s("click:#Arg::Invalid", "Valid again").check(C::never_says("I agree to the terms", "invalid")),
        ]);
    }

    /// RAC Checkbox: should support description, and follow its changes
    #[test]
    fn its_description_is_read() {
        play(Story::Checkbox, vec![
            see("No description").check(C::never_says("I agree to the terms", "described")),
            s("click:#Arg::Description", "Describe it").check(C::says("I agree to the terms", "described \"You can read them any time.\"")).check(C::shows("You can read them any time.")),
            s("click:#Arg::Description", "Take it away").check(C::never_says("I agree to the terms", "described")).check(C::hides("You can read them any time.")),
        ]);
    }
}

mod slider {
    use super::*;

    #[test]
    fn tab_focus_draws_the_slider_focus_ring() {
        play(Story::Slider, vec![
            s("click:#Ids::Subject", "Focus the slider by pointer").check(C::ring("#Ids::Subject", false)),
            s("key:Tab", "Tab to the next control").check(C::unfocused("#Ids::Subject")),
            s("key:shift-Tab", "Return by keyboard").check(C::focused("#Ids::Subject")).check(C::ring("#Ids::Subject", true)),
            s("key:Tab", "Tab away again").check(C::ring("#Ids::Subject", false)),
        ]);
    }

    #[test]
    fn pressing_the_visible_label_focuses_the_named_slider() {
        play(Story::Slider, vec![
            s("click:#Arg::Label", "Show a label for both the group and the thumb")
                .check(C::aria_tree("- group \"Volume\":\n  - slider \"Volume\""))
                .check(C::labelled_by("#Ids::Subject", "text", "Volume")),
            s("click:Volume", "Press the visible label").check(C::focused("#Ids::Subject"))
                .check(C::ring("#Ids::Subject", true)).check(C::value("Volume", 40.0)),
        ]);
    }

    #[test]
    fn a_visible_thumb_label_names_the_slider_before_its_group() {
        play(Story::Slider, vec![
            s("click:Visible thumb label", "Show a named group and a visible thumb label")
                .check(C::aria("group \"Volume\"")).check(C::aria("slider \"Minimum Volume\""))
                .check(C::labelled_by("Minimum Volume", "text", "Minimum")).check(C::labelled_by("Minimum Volume", "group", "Volume"))
                .check(C::value("Minimum Volume", 50.0)).check(C::says("Minimum Volume", "range 10..200")),
            s("click:Minimum", "The visible thumb label focuses the slider").check(C::focused("@Minimum Volume"))
                .check(C::value("Minimum Volume", 50.0)),
            s("key:Right", "The thumb follows its declared step").check(C::value("Minimum Volume", 52.0)),
        ]);
    }

    #[test]
    fn explicit_thumb_names_precede_the_group_and_keep_neighbor_bounds() {
        play(Story::Slider, vec![
            s("click:Explicit thumb labels", "Give both thumbs an explicit name under the same group")
                .check(C::aria_tree("- group \"Volume\":\n  - slider \"Minimum Volume\"\n  - slider \"Maximum Volume\""))
                .check(C::labelled_by("Minimum Volume", "group", "Volume"))
                .check(C::labelled_by("Maximum Volume", "group", "Volume"))
                .check(C::value("Minimum Volume", 50.0)).check(C::value("Maximum Volume", 70.0))
                .check(C::says("Minimum Volume", "range 10..70")).check(C::says("Maximum Volume", "range 50..200")),
            s("click:@Minimum Volume", "Focus the first thumb"),
            s("key:Right", "Move by two and update the other thumb's minimum")
                .check(C::value("Minimum Volume", 52.0)).check(C::says("Maximum Volume", "range 52..200")),
        ]);
    }

    #[test]
    fn a_currency_formatter_follows_the_value_and_clamps_to_the_range() {
        play(Story::Slider, vec![
            s("click:Formatted currency", "Start at 50 on a 10 to 200 track")
                .check(C::value("Price", 50.0)).check(C::says("Price", "value text \"$50.00\"")).check(C::shows("$50.00")),
            s("click:Set price to 100", "Update the controlled value")
                .check(C::value("Price", 100.0)).check(C::says("Price", "value text \"$100.00\"")),
            s("click:Set price above the range", "Clamp the visual and announced value at the upper bound")
                .check(C::value("Price", 200.0)).check(C::says("Price", "value text \"$200.00\"")),
            s("click:Set price below the range", "Clamp the visual and announced value at the lower bound")
                .check(C::value("Price", 10.0)).check(C::says("Price", "value text \"$10.00\"")),
        ]);
    }

    #[test]
    fn an_editable_slider_value_has_its_label_and_an_independent_field_keeps_its_own() {
        play(Story::Slider, vec![
            s("click:Editable value", "Add a field linked to the slider and an independent field")
                .check(C::labelled_by("#Ids::Subject", "text", "Volume"))
                .check(C::labelled_by("Volume", "text", "Volume"))
                .check(C::aria("textbox \"Volume\"")).check(C::aria("textbox \"Example\""))
                .check(C::value("#Ids::Subject", 25.0)),
            s("click:@Example", "Edit the independent field").check(C::caret("5|")),
            s("key:ctrl-a", "Select its current number"),
            s("type:9", "Replace it with nine"),
            s("key:Enter", "The slider keeps its value").check(C::caret("9|")).check(C::value("#Ids::Subject", 25.0)),
            s("key:shift-Tab", "Tab back to the field linked to the slider"),
            s("key:End", "The linked field shows the slider value").check(C::caret("25|")),
            s("key:ctrl-a", "Select the current slider value"),
            s("type:40", "Update the slider from its field").check(C::value("#Ids::Subject", 40.0)),
            s("click:@Example", "The independent field still reads nine").check(C::caret("9|")),
        ]);
    }

    #[test]
    fn the_editable_value_and_thumb_share_both_disabled_states() {
        play(Story::Slider, vec![
            s("click:Editable value", "Start with the slider and linked field enabled")
                .check(C::no_aria("textbox \"Volume\" [disabled]")),
            s("click:@Disable thumb", "Disable the thumb alone")
                .check(C::aria("textbox \"Volume\" [disabled]")).check(C::aria("slider \"Volume\" [disabled]"))
                .check(C::no_aria("textbox \"Example\" [disabled]")),
            s("click:@Disable slider", "Disable the slider as well"),
            s("click:@Disable thumb", "The slider still disables the linked field")
                .check(C::aria("textbox \"Volume\" [disabled]")).check(C::aria("slider \"Volume\" [disabled]")),
            s("click:@Disable slider", "Enable both controls")
                .check(C::no_aria("textbox \"Volume\" [disabled]")).check(C::no_aria("slider \"Volume\" [disabled]")),
            s("click:@Disable thumb", "Disabling the thumb again disables the field")
                .check(C::aria("textbox \"Volume\" [disabled]")).check(C::aria("slider \"Volume\" [disabled]")),
        ]);
    }

    #[test]
    fn a_named_slider_and_its_number_field_share_form_submission_and_reset() {
        play(Story::Slider, vec![
            s("click:Slider form", "A slider with an explicit name also names its NumberField")
                .check(C::aria("slider \"Volume\"")).check(C::aria("textbox \"Volume\"")).check(C::value("#Ids::Subject", 25.0)),
            s("a11y-focus:#Ids::Subject", "Focus the slider without changing the value"),
            s("key:Tab", "Enter its linked NumberField"),
            s("key:End", "The editable value starts at 25").check(C::caret("25|")),
            s("key:ctrl-a", "Select 25"),
            s("type:60", "Edit the shared value"),
            s("key:Enter", "The slider reflects the edit").check(C::value("#Ids::Subject", 60.0)),
            s("click:@Submit", "Submit just the shared volume").check(C::text("#Ids::Value", "volume=60")),
            s("click:@Reset volume", "Restore the form value").check(C::value("#Ids::Subject", 25.0)),
            s("key:shift-Tab", "Move back to Submit"),
            s("key:shift-Tab", "Move back to the NumberField"),
            s("key:End", "The NumberField also reset to 25").check(C::caret("25|")),
            s("click:@Disable slider", "Both controls now report their disabled state")
                .check(C::aria("textbox \"Volume\" [disabled]")).check(C::aria("slider \"Volume\" [disabled]")),
        ]);
    }

    #[test]
    fn percentage_edits_commit_once_revert_empty_and_share_slider_steps() {
        play(Story::Slider, vec![
            s("click:Editable percentage", "Start at thirty percent")
                .check(C::aria("slider \"Opacity\"")).check(C::aria("textbox \"Opacity\""))
                .check(C::value("#Ids::Subject", 0.3)).check(C::shows("30%")).check(C::text("#Ids::Count", "Committed 0 times")),
            s("a11y-focus:#Ids::Subject", "Focus the thumb"),
            s("key:Tab", "Move into the linked textbox"),
            s("key:ctrl-a", "Select the current percentage"),
            s("type:75", "Edit the number without committing it")
                .check(C::value("#Ids::Subject", 0.3)).check(C::text("#Ids::Count", "Committed 0 times")),
            s("key:Enter", "Commit seventy-five percent exactly once")
                .check(C::value("#Ids::Subject", 0.75)).check(C::shows("75%"))
                .check(C::text("#Ids::Count", "Committed 1 times")).check(C::text("#Ids::Value", "Last commit: 75%")),
            s("key:Tab", "Blur without another edit").check(C::text("#Ids::Count", "Committed 1 times")),
            s("key:shift-Tab", "Return to the linked textbox"),
            s("key:ctrl-a", "Select the committed value"),
            s("type:150", "Enter an out-of-range percentage"),
            s("key:Tab", "Blur and clamp to one hundred percent")
                .check(C::value("#Ids::Subject", 1.0)).check(C::shows("100%"))
                .check(C::text("#Ids::Count", "Committed 2 times")).check(C::text("#Ids::Value", "Last commit: 100%")),
            s("key:shift-Tab", "Return to the linked textbox"),
            s("key:ctrl-a", "Select the current number"),
            s("key:Backspace", "Empty the textbox"),
            s("key:Tab", "Blur and restore the last value without committing")
                .check(C::value("#Ids::Subject", 1.0)).check(C::shows("100%")).check(C::text("#Ids::Count", "Committed 2 times")),
            s("a11y-focus:#Ids::Subject", "Focus the slider"),
            s("key:PageDown", "Page down moves the field to ninety percent")
                .check(C::value("#Ids::Subject", 0.9)).check(C::shows("90%")),
            s("key:Tab", "Return to the linked textbox"),
            s("key:Down", "Step the slider down to eighty-nine percent from the linked field")
                .check(C::value("#Ids::Subject", 0.89)).check(C::shows("89%")),
        ]);
    }

    #[test]
    fn range_fields_clamp_to_neighbors_and_move_focus_at_caret_boundaries() {
        play(Story::Slider, vec![
            s("click:Editable range", "Start with two named thumbs and their named fields")
                .check(C::aria("slider \"Minimum Price\"")).check(C::aria("slider \"Maximum Price\""))
                .check(C::aria("textbox \"Minimum Price\"")).check(C::aria("textbox \"Maximum Price\""))
                .check(C::value("Minimum Price", 20.0)).check(C::value("Maximum Price", 60.0)),
            s("a11y-focus:@Maximum Price", "Focus the second thumb before the editable fields"),
            s("key:Tab", "Move into the lower field"),
            s("key:End", "The lower field shows twenty").check(C::caret("20|")),
            s("key:ctrl-a", "Select the lower value"),
            s("type:80", "Enter a draft beyond the next thumb").check(C::value("Minimum Price", 20.0)),
            s("key:Enter", "Commit at the next thumb's boundary")
                .check(C::caret("60|")).check(C::value("Minimum Price", 60.0)).check(C::value("Maximum Price", 60.0)),
            s("key:ctrl-a", "Select the newly committed value"),
            s("type:35", "Draft thirty-five").check(C::caret("35|")),
            s("key:Right", "At the end, commit and focus the start of the upper field")
                .check(C::value("Minimum Price", 35.0)).check(C::caret("|60")),
            s("key:Right", "Inside the upper field, move the caret only").check(C::caret("6|0")),
            s("key:Left", "Return to the start of the upper field").check(C::caret("|60")),
            s("key:Left", "At the start, focus the end of the lower field").check(C::caret("35|")),
            s("click:@Disable slider", "Both thumbs and both fields inherit the disabled group")
                .check(C::aria("group \"Price\" [disabled]"))
                .check(C::aria("slider \"Minimum Price\" [disabled]")).check(C::aria("slider \"Maximum Price\" [disabled]"))
                .check(C::aria("textbox \"Minimum Price\" [disabled]")).check(C::aria("textbox \"Maximum Price\" [disabled]")),
        ]);
    }

    #[test]
    fn two_thumbs_have_independent_names_and_neighbor_bounds() {
        play(Story::Slider, vec![
            s("click:Two thumbs", "Show two individually named sliders")
                .check(C::aria("slider \"Minimum volume\"")).check(C::aria("slider \"Maximum volume\""))
                .check(C::says("Minimum volume", "range 0..75")).check(C::says("Maximum volume", "range 25..100")),
            s("click:#Arg::ShowValue", "Expose the two values as an output").check(C::aria_tree("- status:\n  - text: 25–75")),
            s("click:@Minimum volume", "Focus the lower thumb"),
            s("key:End", "The lower thumb stops at its neighbor").check(C::value("Minimum volume", 75.0)).check(C::value("Maximum volume", 75.0)),
            s("key:Tab", "Tab to the other thumb").check(C::focused("@Maximum volume")),
            s("key:Down", "The upper thumb cannot cross the lower thumb").check(C::value("Maximum volume", 75.0)),
            s("key:End", "The upper thumb can reach the end of the track").check(C::value("Maximum volume", 100.0))
                .check(C::says("Maximum volume", "value text \"100\"")),
        ]);
    }

    #[test]
    fn three_controlled_thumbs_snap_to_the_shared_step_grid() {
        play(Story::Slider, vec![
            s("click:Three thumbs", "Show three individually named sliders").check(C::aria("slider \"Middle volume\"")),
            s("click:#Arg::ShowValue", "Expose all three values").check(C::aria_tree("- status:\n  - text: 25, 50, 75")),
            s("click:10%", "Snap to ten-unit steps"),
            s("click:@Middle volume", "Focus the middle thumb").check(C::says("Middle volume", "range 30..80")),
            s("key:Right", "Move the middle thumb by one step").check(C::value("Middle volume", 60.0))
                .check(C::value("Minimum volume", 30.0)).check(C::value("Maximum volume", 80.0)),
            s("key:End", "Clamp to the upper neighbor").check(C::value("Middle volume", 80.0)),
            s("click:@Stack at 25", "Write all three values from the app")
                .check(C::value("Minimum volume", 30.0)).check(C::value("Middle volume", 30.0)).check(C::value("Maximum volume", 30.0)),
            s("click:#Ids::Subject", "A press beyond stacked thumbs moves the last one")
                .check(C::value("Minimum volume", 30.0)).check(C::value("Middle volume", 30.0)).check(C::value("Maximum volume", 50.0)),
            s("click:@Stack at 75", "Stack the thumbs beyond the midpoint"),
            s("click:#Ids::Subject", "A press before stacked thumbs moves the first one")
                .check(C::value("Minimum volume", 50.0)).check(C::value("Middle volume", 80.0)).check(C::value("Maximum volume", 80.0)),
        ]);
    }

    #[test]
    fn the_track_moves_the_thumb_on_the_clicked_side_of_a_stack() {
        play(Story::Slider, vec![
            s("click:Two thumbs", "Show the range slider"),
            s("click:@Stack at 25", "Stack both thumbs below the midpoint"),
            s("click:#Ids::Subject", "Press after the stack")
                .check(C::value("Minimum volume", 25.0)).check(C::value("Maximum volume", 50.0)).check(C::focused("@Maximum volume")),
            s("click:@Stack at 75", "Stack both thumbs above the midpoint"),
            s("click:#Ids::Subject", "Press before the stack")
                .check(C::value("Minimum volume", 50.0)).check(C::value("Maximum volume", 75.0)).check(C::focused("@Minimum volume")),
            s("click:10%", "Both values snap to the new step grid")
                .check(C::value("Minimum volume", 50.0)).check(C::value("Maximum volume", 80.0)),
        ]);
    }

    #[test]
    fn vertical_slider_keys_and_track() {
        play(Story::Slider, vec![
            see("Named volume slider").check(C::aria("slider \"Volume\"")).check(C::says("Volume", "horizontal")),
            s("click:#Arg::Vertical", "Set vertical orientation").check(C::says("Volume", "vertical")),
            s("click:#Ids::Subject", "Press halfway up the track").check(C::value("Volume", 50.0)).check(C::ring("#Ids::Subject", false)),
            s("key:Up", "Increase").check(C::value("Volume", 51.0)),
            s("key:Down", "Decrease").check(C::value("Volume", 50.0)),
            s("key:Home", "Minimum").check(C::value("Volume", 0.0)),
            s("key:Down", "Clamp at bottom").check(C::value("Volume", 0.0)),
            s("key:Left", "Still at bottom").check(C::value("Volume", 0.0)),
            s("key:End", "Maximum").check(C::value("Volume", 100.0)),
            s("key:Up", "Clamp at top").check(C::value("Volume", 100.0)),
            s("drag:#Ids::Subject -> #Ids::Subject @bottom", "Drag near the bottom of the track").check(C::value("Volume", 2.0)),
            s("key:Home", "Return to the exact lower bound").check(C::value("Volume", 0.0)),
        ]);
    }

    #[test]
    fn page_keys_move_by_large_steps() {
        play(Story::Slider, vec![
            s("click:#Ids::Subject", "Start at halfway"),
            s("key:PageUp", "Large step up").check(C::value("Volume", 60.0)),
            s("key-repeat:PageUp", "Held PageUp repeats").check(C::value("Volume", 70.0)),
            s("key:PageDown", "Large step down").check(C::value("Volume", 60.0)),
            s("key-repeat:PageDown", "Held PageDown repeats").check(C::value("Volume", 50.0)),
        ]);
    }

    /// Pointer and keys
    #[test]
    fn pointer_and_keys() {
        play(Story::Slider, vec![
            see("It starts at 40").check(C::shows("40 of 100")),
            s("click:#Ids::Subject", "Press the middle of the track").check(C::shows("50 of 100")),
            s("key:Right", "The arrow key steps it").check(C::shows("51 of 100")),
            s("key:End", "End goes to the most").check(C::shows("100 of 100")),
            s("key:Home", "Home goes to the least").check(C::shows("0 of 100")),
            s("key:Left", "At the minimum Left does nothing").check(C::value("Volume", 0.0)),
            s("key:Down", "At the minimum Down does nothing").check(C::value("Volume", 0.0)),
        ]);
    }

    /// Step
    #[test]
    fn step() {
        play(Story::Slider, [
            vec![
                s("click:10%", "Step by ten").check(C::selected("10%")),
                s("click:#Ids::Subject", "Press the middle of the track").check(C::shows("50 of 100")),
                s("key:Right", "The arrow key steps ten").check(C::shows("60 of 100")),
            ],
            code_says(&[".step(10.0)"]),
        ].concat());
    }

    /// Quarters
    #[test]
    fn quarters() {
        play(Story::Slider, [
            vec![
                s("click:25%", "Step by quarters").check(C::selected("25%")),
                s("click:#Ids::Subject", "Press the middle of the track").check(C::shows("50 of 100")),
                s("key:Right", "The arrow key steps a quarter").check(C::shows("75 of 100")).check(C::value("Volume", 75.0)),
            ],
            code_says(&[".step(25.0)"]),
        ].concat());
    }

    /// Its value beside it
    #[test]
    fn its_value_beside_it() {
        play(Story::Slider, [
            vec![s("click:#Arg::ShowValue", "Show the value").check(C::shows("40"))],
            code_says(&[".show_value()"]),
        ].concat());
    }
}

mod rating {
    use super::*;

    /// Keys
    #[test]
    fn keys() {
        play(Story::Rating, vec![
            see("Three stars of five").check(C::shows("3 of 5")),
            s("click:#Ids::Subject", "Press a star").check(C::focused("#Ids::Subject")),
            s("key:End", "End gives every star").check(C::shows("5 of 5")),
            s("key:Left", "The arrow key takes one away").check(C::shows("4 of 5")),
            s("key:Right", "And adds it back").check(C::shows("5 of 5")),
        ]);
    }

    /// More stars
    #[test]
    fn more_stars() {
        play(Story::Rating, [
            vec![
                s("click:#Arg::Stars", "Take the stars slider"),
                s("key:End", "As many as it goes").check(C::shows("3 of 10")),
            ],
            code_says(&[".max(10)"]),
        ].concat());
    }
}

mod text_field {
    use super::*;

    /// RA useLabel: should combine aria-labelledby if visible label is
    /// also provided (the other element's words, then its own label)
    #[test]
    fn named_by_a_heading_and_its_label() {
        play(Story::TextField, [
            vec![
                see("Named by its label").check(C::aria("textbox \"Text field\"")),
                s("click:#Arg::LabelledBy", "Named by the heading too").check(C::aria("textbox \"Billing Text field\"")),
            ],
            code_says(&[".labelled_by("]),
        ].concat());
    }

    /// RAC TextField: should support focus visible state
    #[test]
    fn a_ring_from_the_keyboard_not_the_pointer() {
        play(Story::TextField, vec![
            s("click:#Ids::Subject", "Click into it: no ring").check(C::focused("#Ids::Subject")).check(C::ring("#Ids::Subject", false)),
            s("key:Tab", "Tab away").check(C::unfocused("#Ids::Subject")),
            s("key:shift-Tab", "Tab back: a ring").check(C::focused("#Ids::Subject")).check(C::ring("#Ids::Subject", true)),
        ]);
    }

    /// RA useFocusVisibleListener: emits on modality change (text input):
    /// keys typed after a click make focus visible; a press makes it not
    #[test]
    fn typing_shows_the_ring_a_click_hides_it() {
        play(Story::TextField, vec![
            s("click:#Ids::Subject", "Click into the field: no ring").check(C::focused("#Ids::Subject")).check(C::ring("#Ids::Subject", false)),
            s("key:a", "A key: the keyboard is in use, a ring").check(C::ring("#Ids::Subject", true)),
            s("key:Escape", "Escape keeps it").check(C::ring("#Ids::Subject", true)),
            s("click:#Ids::Subject", "A click: no ring again").check(C::ring("#Ids::Subject", false)),
        ]);
    }

    /// A finger's selection: a long press takes a word, the bar of actions
    /// cuts it, a tap elsewhere puts the handles away
    #[test]
    fn a_finger_selects_and_cuts() {
        play(Story::TextField, vec![
            s("tap:#Ids::Subject", "Tap the field").check(C::focused("#Ids::Subject")),
            s("type:ada lovelace", "Type a name"),
            s("long-press:#Ids::Subject", "Press and hold: the last word").check(C::shows("@Selection start")).check(C::shows("@Text actions")),
            s("tap:@Cut", "Cut it").check(C::hides("ada lovelace")).check(C::hides("@Text actions")).check(C::hides("@Selection start")),
            s("tap:#Ids::Subject", "Tap the field again").check(C::hides("@Selection end")),
        ]);
    }

    /// Type and delete
    #[test]
    fn type_and_delete() {
        play(Story::TextField, vec![
            s("click:#Ids::Subject", "Focus the field").check(C::focused("#Ids::Subject")),
            s("type:ada@example.com", "Type an address").check(C::shows("ada@example.com")),
            s("key:Backspace", "Delete a letter").check(C::shows("ada@example.co")),
            s("key:Home", "Go to the start"),
            s("key:Delete", "Delete forward").check(C::shows("da@example.co")),
            s("key:shift-End", "Select the rest"),
            s("key:Backspace", "Delete it all").check(C::shows("you@example.com")),
        ]);
    }

    /// Placeholder
    #[test]
    fn placeholder() {
        play(Story::TextField, [
            vec![
                s("click:#Arg::Placeholder", "Put the caret in the placeholder").check(C::focused("#Arg::Placeholder")),
                s("key:End", "Go to its end"),
                s("key:shift-Home", "Select all of it"),
                s("type:name@work.com", "Type a new one").check(C::text("#Arg::Placeholder", "name@work.com")),
            ],
            code_says(&[".placeholder(\"name@work.com\")"]),
        ].concat());
    }

    /// Read only
    #[test]
    fn read_only() {
        play(Story::TextField, [
            vec![
                s("click:#Ids::Subject", "Press the field"),
                s("type:ada", "Type a name").check(C::shows("ada")),
                s("click:#Arg::ReadOnly", "Make it read-only").check(C::checked("#Arg::ReadOnly", true)),
                s("click:#Ids::Subject", "Press the field"),
                s("type:xyz", "Typing changes nothing").check(C::shows("ada")).check(C::hides("adaxyz")),
                s("click:#Arg::ReadOnly", "Unlock it: the same field, its text kept").check(C::checked("#Arg::ReadOnly", false)),
                s("click:#Ids::Subject", "Press the field"),
                s("key:End", "To the end"),
                s("type:!", "It takes edits again").check(C::shows("ada!")),
            ],
            code_says(&["let locked = cx.input(false);", ".read_only_with(move |cx| cx[locked])"]),
        ].concat());
    }

    /// Prefix and suffix
    #[test]
    fn prefix_and_suffix() {
        play(Story::TextField, [
            vec![
                s("click:#Arg::Affixes", "An icon before, a domain after").check(C::shows(".com")),
                s("click:#Ids::Subject", "Press the field"),
                s("type:ada", "What is typed goes between them").check(C::shows("ada")),
            ],
            code_says(&[".prefix(icon(", ".suffix(Text::data("]),
        ].concat());
    }

    /// Several lines
    #[test]
    fn several_lines() {
        play(Story::TextField, [
            vec![
                s("click:#Arg::Multiline", "Make it a text area, four lines tall").check(C::checked("#Arg::Multiline", true)),
                s("click:#Ids::Subject", "Press the field"),
                s("type:First line", "Type a line"),
                s("key:Enter", "Enter starts a new line, not a submit"),
                s("type:Second line", "Type another").check(C::contains("#Ids::Subject", "First line\nSecond line")),
            ],
            code_says(&[".multiline(4)"]),
        ].concat());
    }

    /// Tab types a tab
    #[test]
    fn tab_types_a_tab() {
        play(Story::TextField, [
            vec![
                s("click:#Arg::Multiline", "Make it a text area").check(C::checked("#Arg::Multiline", true)),
                s("click:#Arg::TabTypes", "Let Tab type").check(C::checked("#Arg::TabTypes", true)),
                s("click:#Ids::Subject", "Press the field"),
                s("type:name", "Type a word"),
                s("key:Tab", "Tab types a tab, and the focus stays").check(C::focused("#Ids::Subject")),
                s("type:value", "Type another").check(C::contains("#Ids::Subject", "name\tvalue")),
            ],
            code_says(&[".multiline(4)", ".tab_types()"]),
        ].concat());
    }
}

mod combobox {
    use super::*;

    #[test]
    fn editing_after_escape_restores_the_same_match_and_keeps_hidden_choices() {
        play(Story::Combobox, vec![
            s("click:Preselected choices", "Start with Cat and Dog selected"),
            s("click:@Language", "Focus the field"),
            s("type:an", "Filter to Kangaroo").check(C::active("Kangaroo")),
            s("key:Escape", "Dismiss the options").check(C::expanded("Language", false)).check(C::caret("an|")),
            s("type:g", "Keep typing with the same result").check(C::active("Kangaroo")),
            s("key:Enter", "Add the match to the existing selection")
                .check(C::text("#Ids::Group", "Chosen: Cat, Dog, Kangaroo")).check(C::expanded("Language", true)),
            s("key:Enter", "Remove only the visible match").check(C::text("#Ids::Group", "Chosen: Cat, Dog"))
                .check(C::text("#Ids::Count", "Changes: 2")),
        ]);
    }

    #[test]
    fn the_visible_caption_names_the_combobox_and_its_listbox() {
        use craft_ui::prelude::{Harness, Role};
        use craft_ui::script::Script;
        for (size, width, height) in SIZES {
            craft_ui::trace::section(0, size);
            let mut app = Harness::rx(width, height, story_page(Story::Combobox));
            let closed = Script::new("Closed combobox", vec![
                s("click:Visible label", "Show the combobox with its visible label")
                    .check(C::aria("combobox \"Language\"")).check(C::says("Language", "autocomplete list"))
                    .check(C::no_aria("listbox \"Language\"")),
                s("click:Language", "Press the visible caption to focus its field").check(C::active("Language")),
            ]);
            let result = app.play(&closed);
            assert!(result.is_ok(), "{result:?}");
            let nodes = app.accessibility();
            let caption = nodes.iter().find(|node| node.role == Role::Text && node.name == "Language").map(|node| node.id);
            assert!(caption.is_some());
            assert!(nodes.iter().any(|node| node.role == Role::Combobox && node.focused
                && node.labelled_by == caption && node.controls.is_none() && node.active_descendant.is_none()));

            let opened = Script::new("Open combobox", vec![
                s("key:Down", "Open the suggestions while focus stays in the field")
                    .check(C::controls("Language", "listbox", "Language")).check(C::active("Rust")),
            ]);
            let result = app.play(&opened);
            assert!(result.is_ok(), "{result:?}");
            let nodes = app.accessibility();
            assert!(nodes.iter().any(|node| node.role == Role::Listbox && node.name == "Language" && node.labelled_by == caption));
        }
    }

    #[test]
    fn select_all_replaces_the_query_without_selecting_options() {
        play(Story::Combobox, vec![
            s("click:Multiple choices", "Use an editable combobox with a multiple selection"),
            s("click:@Language", "Focus the field"),
            s("type:an", "Filter the list").check(C::expanded("Language", true)).check(C::active("Kangaroo"))
                .check(C::caret("an|")).check(C::text("#Ids::Count", "Changes: 0")),
            s("key:ctrl-a", "Select the input text while the list is open").check(C::caret("[an]"))
                .check(C::no_aria("option \"Kangaroo\" [selected]")).check(C::text("#Ids::Count", "Changes: 0")),
            s("type:do", "Replace the query without selecting anything")
                .check(C::caret("do|")).check(C::active("Dog")).check(C::no_aria("option \"Kangaroo\""))
                .check(C::text("#Ids::Group", "Chosen: nothing")).check(C::text("#Ids::Count", "Changes: 0")),
        ]);
    }

    #[test]
    fn a_multi_combobox_keeps_unmatched_text_after_tab() {
        play(Story::Combobox, vec![
            s("click:Multiple choices", "Use a combobox that allows custom text"),
            s("click:@Language", "Focus the field"),
            s("type:Test", "Enter a query that matches no option").check(C::caret("Test|")).check(C::expanded("Language", false)),
            s("key:Tab", "The input keeps its custom text on blur")
                .check(C::text("#Ids::Control", "Test")).check(C::text("#Ids::Group", "Chosen: nothing")),
        ]);
    }

    #[test]
    fn escape_enter_and_tab_leave_unmatched_text_and_existing_choices_intact() {
        for key in ["key:Escape", "key:Enter", "key:Tab"] {
            play(Story::Combobox, vec![
                s("click:Preselected choices", "Start with Cat and Dog selected").check(C::text("#Ids::Group", "Chosen: Cat, Dog")),
                s("click:@Language", "Focus the field"),
                s("type:Den", "Enter unmatched text").check(C::caret("Den|")).check(C::expanded("Language", false)),
                s(key, "Leave unmatched text and choices intact").check(C::expanded("Language", false))
                    .check(C::text("#Ids::Control", "Den")).check(C::text("#Ids::Group", "Chosen: Cat, Dog")).check(C::text("#Ids::Count", "Changes: 0")),
            ]);
        }
    }

    #[test]
    fn keyboard_deselection_updates_the_value_and_keeps_the_list_open() {
        play(Story::Combobox, vec![
            s("click:Preselected choices", "Start with Cat and Dog selected"),
            s("click:@Show options", "Open at the first selected option").check(C::active("Cat")).check(C::selected("Cat")).check(C::selected("Dog")),
            s("key:Enter", "Deselect Cat").check(C::text("#Ids::Group", "Chosen: Dog"))
                .check(C::text("#Ids::Count", "Changes: 1")).check(C::expanded("Language", true)),
            s("key:Down", "Move to Dog").check(C::active("Dog")),
            s("key:Enter", "Deselect Dog").check(C::text("#Ids::Group", "Chosen: nothing"))
                .check(C::text("#Ids::Count", "Changes: 2")).check(C::expanded("Language", true)),
        ]);
    }

    #[test]
    fn keyboard_deselection_reports_requests_without_replacing_controlled_choices() {
        play(Story::Combobox, vec![
            s("click:Controlled choices", "The app keeps Cat and Dog selected"),
            s("click:@Show options", "Open at Cat").check(C::active("Cat")),
            s("key:Enter", "Request deselecting Cat, without changing the app's value")
                .check(C::text("#Ids::Beside", "Requested: Dog")).check(C::text("#Ids::Count", "Changes: 1"))
                .check(C::selected("Cat")).check(C::selected("Dog")),
            s("key:Down", "Move to Dog").check(C::active("Dog")),
            s("key:Enter", "Request deselecting Dog from the original controlled choice")
                .check(C::text("#Ids::Beside", "Requested: Cat")).check(C::text("#Ids::Count", "Changes: 2"))
                .check(C::text("#Ids::Group", "Chosen: Cat, Dog")),
        ]);
    }

    #[test]
    fn required_multiple_choices_block_submission_until_a_selection_exists() {
        play(Story::Combobox, vec![
            s("click:Required multiple choices", "Show an empty required multi-combobox").check(C::marked("Language", "required")),
            s("click:@Submit", "The form rejects the empty selection")
                .check(C::focused("@Language")).check(C::marked("Language", "invalid"))
                .check(C::described("Language", "Choose one of these options.")).check(C::text("#Ids::Inner", "Submitted 0 times")),
            s("click:@Show options", "Open the options"),
            s("click:@Cat", "Choose a value without closing the list").check(C::expanded("Language", true)).check(C::marked("Language", "!invalid")),
            s("key:Tab", "Leave the field with its choice intact").check(C::text("#Ids::Group", "Chosen: Cat")),
            s("click:@Submit", "Submit with one chosen option").check(C::text("#Ids::Inner", "Submitted 1 times")),
            s("click:@Show options", "Reopen the selected options"),
            s("click:@Cat", "Remove the last selected option: the submitted form starts over, so nothing is wrong yet").check(C::marked("Language", "!invalid")),
            s("key:Tab", "Leave the field, closing the list that covers the submit button").check(C::marked("Language", "!invalid")),
            s("click:@Submit", "The empty selection blocks submission again").check(C::marked("Language", "invalid")).check(C::text("#Ids::Inner", "Submitted 1 times")),
        ]);
    }

    #[test]
    fn filtering_keeps_only_the_group_and_option_that_match() {
        play(Story::Combobox, vec![
            s("click:Grouped options", "Show grouped choices"),
            s("click:@Language", "Focus the combobox"),
            s("type:p", "Search for a letter in only one choice")
                .check(C::expanded("Language", true)).check(C::active("Apple"))
                .check(C::aria("group \"Fruit\"")).check(C::labelled_by("Fruit", "text", "Fruit"))
                .check(C::aria("option \"Apple\"")).check(C::no_aria("option \"Banana\""))
                .check(C::no_aria("group \"Vegetables\"")).check(C::no_aria("option \"Broccoli\"")),
        ]);
    }

    #[test]
    fn pressing_a_section_heading_keeps_the_list_open_and_the_field_focused() {
        play(Story::Combobox, vec![
            s("click:Grouped options", "Show two groups"),
            s("click:@Show options", "Open both groups").check(C::expanded("Language", true)).check(C::aria("group \"Vegetables\"")),
            s("click:Fruit", "Press the visible section heading")
                .check(C::expanded("Language", true)).check(C::focused("@Language")).check(C::aria("option \"Apple\"")),
        ]);
    }

    #[test]
    fn enter_chooses_from_an_open_list_without_submitting() {
        play(Story::Combobox, vec![
            s("click:In a dialog", "Put the combobox inside a submit handler"),
            s("click:Choose a language", "Open the dialog"),
            s("click:@Language", "Focus the combobox").check(C::text("#Ids::Count", "Submitted 0 times")),
            s("key:Down", "Highlight the first option").check(C::active("Rust")),
            s("key:Enter", "Choose it without submitting")
                .check(C::caret("Rust|")).check(C::expanded("Language", false)).check(C::text("#Ids::Count", "Submitted 0 times")),
            s("key:Enter", "With the list closed, Enter reaches the outer submit handler")
                .check(C::text("#Ids::Count", "Submitted 1 times")),
        ]);
    }

    #[test]
    fn escape_closes_the_list_before_the_containing_dialog() {
        play(Story::Combobox, vec![
            s("click:In a dialog", "Put the combobox inside a dialog"),
            s("click:Choose a language", "Open the dialog").check(C::aria("dialog \"Choose a language\"")),
            s("click:@Language", "Focus the combobox"),
            s("key:Down", "Open suggestions").check(C::expanded("Language", true)),
            s("key:Escape", "Close only the suggestions").check(C::expanded("Language", false))
                .check(C::focused("@Language")).check(C::aria("dialog \"Choose a language\"")),
            s("key:Escape", "The next Escape reaches the dialog").check(C::no_aria("dialog \"Choose a language\""))
                .check(C::focused("@Choose a language")),
        ]);
    }

    #[test]
    fn required_combobox_validation_reaches_the_field() {
        play(Story::Combobox, vec![
            s("click:Required in a form", "Show an empty required combobox")
                .check(C::marked("Language", "required")).check(C::marked("Language", "!invalid"))
                .check(C::never_says("Language", "described")),
            s("click:@Submit", "Submit without choosing a language")
                .check(C::focused("@Language")).check(C::marked("Language", "invalid"))
                .check(C::described("Language", "Choose one of these options."))
                .check(C::described_by("Language", "text", "Choose one of these options."))
                .check(C::shows("Choose one of these options.")).check(C::text("#Ids::Count", "Submitted 0 times")),
            s("key:Down", "Open the options").check(C::active("Rust")),
            s("key:Enter", "Choose a language while the field still has focus")
                .check(C::marked("Language", "!invalid")).check(C::described_by("Language", "text", "Choose one of these options.")),
            s("click:@Submit", "The valid form submits and the field's description clears")
                .check(C::text("#Ids::Count", "Submitted 1 times")).check(C::never_says("Language", "described"))
                .check(C::hides("@Choose one of these options.")),
        ]);
    }

    #[test]
    fn scrolling_the_container_that_holds_the_field_closes_the_list() {
        play(Story::Combobox, vec![
            s("click:In scrolling content", "Show a combobox in a fixed-height scroll area"),
            s("click:@Language", "Focus the combobox"),
            s("key:Down", "Open suggestions").check(C::expanded("Language", true)),
            s("scroll:#Ids::Subject:36", "Scroll the inner container over the field")
                .check(C::expanded("Language", false)).check(C::focused("@Language")),
        ]);
    }

    #[test]
    fn scrolling_the_outer_page_closes_the_list() {
        play(Story::Combobox, vec![
            s("click:In scrolling content", "Show a combobox inside nested scroll areas"),
            s("click:@Language", "Focus the combobox"),
            s("key:Down", "Open suggestions").check(C::expanded("Language", true)),
            s("scroll:#Ids::Beside:36", "Scroll the outer area outside the inner scroller")
                .check(C::expanded("Language", false)).check(C::focused("@Language")),
        ]);
    }

    #[test]
    fn scrolling_the_inputs_text_to_follow_the_caret_keeps_the_list_open() {
        play(Story::Combobox, vec![
            s("click:In scrolling content", "Use a field with a long suggestion"),
            s("click:@Language", "Focus the combobox"),
            s("type:Rust with tools for building reliable software on a wide variety of devices", "Enter text longer than the field")
                .check(C::expanded("Language", true)),
            s("key:Home", "Move the caret to the hidden beginning")
                .check(C::caret("|Rust with tools for building reliable software on a wide variety of devices"))
                .check(C::expanded("Language", true)),
            s("key:End", "Scroll the text back to the end")
                .check(C::caret("Rust with tools for building reliable software on a wide variety of devices|"))
                .check(C::expanded("Language", true)),
        ]);
    }

    #[test]
    fn opening_by_keyboard_reveals_the_first_enabled_windowed_option() {
        play(Story::Combobox, vec![
            s("click:Windowed options", "The first twenty options are disabled"),
            s("click:@Language", "Focus the combobox"),
            s("key:Down", "Open and scroll to the first enabled option")
                .check(C::active("Item 20")).check(C::position("Item 20", 21, 50))
                .check(C::no_aria("option \"Item 0\"")).check(C::no_aria("option \"Item 49\"")),
            s("key:Down", "Move from the first enabled option to its neighbor").check(C::active("Item 21")),
        ]);
    }

    #[test]
    fn a_windowed_combobox_exposes_only_nearby_items_and_their_global_positions() {
        play(Story::Combobox, vec![
            s("click:Windowed options", "Use fifty options"),
            s("click:@Show options", "Open without moving the active option")
                .check(C::position("Item 0", 1, 50)).check(C::position("Item 1", 2, 50))
                .check(C::no_aria("option \"Item 20\"")).check(C::no_aria("option \"Item 49\"")),
        ]);
    }

    #[test]
    fn escape_while_waiting_for_initial_results_does_not_open_the_list_later() {
        play(Story::Combobox, vec![
            s("click:Awaiting initial results", "Start with no results"),
            s("click:@Language", "Focus the combobox"),
            s("type:r", "Start a load with no current results").check(C::expanded("Language", false)).check(C::text("#Ids::Count", "Loaded: 0")),
            s("key:Escape", "Dismiss while still waiting").check(C::text("#Ids::Count", "Loaded: 0")),
            s("wait:1600", "Results arrive without opening the list")
                .check(C::text("#Ids::Count", "Loaded: 1")).check(C::expanded("Language", false)).check(C::no_aria("option \"Rust\"")),
        ]);
    }

    #[test]
    fn escape_after_controlled_results_disappear_prevents_delayed_reopening() {
        play(Story::Combobox, vec![
            s("click:Replacing results", "Start with a controlled result"),
            s("click:@Language", "Focus the combobox"),
            s("key:Down", "Open the initial list").check(C::active("Rust")),
            s("type:r", "The current items disappear as the new query starts").check(C::expanded("Language", false)).check(C::text("#Ids::Count", "Loaded: 0")),
            s("key:Escape", "Dismiss the pending list and revert the text").check(C::caret("|")).check(C::expanded("Language", false)),
            s("wait:1600", "Returning controlled items do not reopen the list")
                .check(C::text("#Ids::Count", "Loaded: 1")).check(C::expanded("Language", false)).check(C::no_aria("option \"Rust\"")),
        ]);
    }

    #[test]
    fn blurring_before_results_load_keeps_the_list_closed_even_on_refocus() {
        play(Story::Combobox, vec![
            s("click:Awaiting initial results", "Start with no results"),
            s("click:@Language", "Focus the combobox"),
            s("type:r", "Start loading while the list is closed").check(C::expanded("Language", false)),
            s("key:Tab", "Move focus away before the load finishes").check(C::focused("#Ids::Control")).check(C::text("#Ids::Count", "Loaded: 0")),
            s("wait:1600", "Results arrive while the field is blurred")
                .check(C::expanded("Language", false)).check(C::text("#Ids::Count", "Loaded: 1")),
            s("key:shift-Tab", "Return to the field without opening suggestions")
                .check(C::focused("@Language")).check(C::expanded("Language", false)),
        ]);
    }

    #[test]
    fn action_options_work_by_keyboard_and_pointer_without_replacing_the_choice() {
        for (first, second) in [("key:Enter", "key:Enter"), ("click:@Create L", "click:@Create Cats")] {
            play(Story::Combobox, vec![
                s("click:Action options", "Show a combobox with action options"),
                s("click:@Language", "Focus the field"),
                s("type:L", "Filter to a single action option").check(C::active("Create L")),
                s(first, "Run the action and restore the empty value")
                    .check(C::text("#Ids::Count", "Ran action: Create L")).check(C::caret("|"))
                    .check(C::text("#Ids::Group", "Chosen: nothing")).check(C::text("#Ids::Inner", "Actions run: 1")),
                s("click:@Show options", "Show regular options"),
                s("click:@Cat", "Choose Cat").check(C::text("#Ids::Group", "Chosen: Cat")),
                s("type:s", "Filter to the Cats action").check(C::active("Create Cats")),
                s(second, "Run the action and restore Cat")
                    .check(C::text("#Ids::Count", "Ran action: Create Cats")).check(C::caret("Cat|"))
                    .check(C::text("#Ids::Group", "Chosen: Cat")).check(C::text("#Ids::Inner", "Actions run: 2")),
            ]);
        }
    }

    #[test]
    fn editable_field_and_button_control_the_listbox() {
        play(Story::Combobox, vec![
            see("A text-completing combobox and its popup button").check(C::aria("combobox \"Language\"")).check(C::says("Language", "autocomplete list")).check(C::popup("Language", "listbox")).check(C::popup("Show options", "listbox")).check(C::expanded("Show options", false)),
            s("click:#Ids::Subject", "Focus the field").check(C::says("Language", "tab stop")),
            s("key:Down", "Open suggestions and move virtual focus").check(C::controls("Language", "listbox", "Language")).check(C::controls("Show options", "listbox", "Language")).check(C::expanded("Show options", true)).check(C::active("Rust")),
            s("key:Escape", "Close suggestions").check(C::expanded("Show options", false)).check(C::never_says("Show options", "controls")),
        ]);
    }

    /// Type to filter and choose
    #[test]
    fn type_to_filter_and_choose() {
        play(Story::Combobox, vec![
            see("Nothing is chosen").check(C::text("#Ids::Value", "Chosen: nothing")).check(C::expanded("Language", false)),
            s("click:#Ids::Subject", "Focus the field"),
            s("type:ru", "Type part of a name").check(C::expanded("Language", true)).check(C::shows("Rust")).check(C::shows("Ruby")).check(C::hides("Python")).check(C::selected("Rust")),
            s("key:Down", "Move to the next match").check(C::selected("Ruby")),
            s("key:Enter", "Choose it").check(C::text("#Ids::Value", "Chosen: Ruby")).check(C::expanded("Language", false)),
        ]);
    }

    /// Arrow keys open the whole list
    #[test]
    fn arrow_keys_open_the_whole_list() {
        play(Story::Combobox, vec![
            s("click:#Ids::Subject", "Focus the field"),
            s("key:Down", "Down opens the list").check(C::expanded("Language", true)).check(C::shows("TypeScript")).check(C::selected("Rust")),
            s("key:Up", "Up wraps to the last").check(C::selected("TypeScript")),
            s("key:Enter", "Choose it").check(C::text("#Ids::Value", "Chosen: TypeScript")),
            s("key:Backspace", "Typing clears the choice").check(C::text("#Ids::Value", "Chosen: nothing")),
        ]);
    }

    /// RA useComboBox: calls open and toggle with the expected parameters
    /// when arrow down/up/trigger button is pressed
    #[test]
    fn down_up_and_the_button_open_it() {
        play(Story::Combobox, vec![
            s("click:#Ids::Subject", "Focus the field"),
            s("key:Up", "Up opens it on the last option").check(C::expanded("Language", true)).check(C::active("TypeScript")),
            s("key:Escape", "Close it").check(C::expanded("Language", false)),
            s("key:Down", "Down opens it on the first").check(C::expanded("Language", true)).check(C::active("Rust")),
            s("key:Escape", "Close it"),
            s("click:@Show options", "The button opens it").check(C::expanded("Language", true)),
            s("click:@Show options", "And closes it").check(C::expanded("Language", false)),
        ]);
    }

    /// A press on an option
    #[test]
    fn a_press_on_an_option() {
        play(Story::Combobox, vec![
            s("click:@Show options", "Open the list").check(C::expanded("Language", true)),
            s("click:Haskell", "Press an option").check(C::text("#Ids::Value", "Chosen: Haskell")).check(C::expanded("Language", false)),
        ]);
    }

    /// RA ComboBox: read-only, it is exposed read-only and its list does
    /// not open, by the keys, the button or typing
    #[test]
    fn read_only() {
        play(Story::Combobox, [
            vec![
                s("click:#Arg::ReadOnly", "Make it read-only").check(C::aria("combobox \"Language\"")).check(C::marked("Language", "readonly")),
                s("click:#Ids::Subject", "Focus the field"),
                s("key:Down", "Down does not open it").check(C::expanded("Language", false)),
                s("click:@Show options", "Nor does its button").check(C::expanded("Language", false)),
                s("type:ru", "Typing changes nothing").check(C::expanded("Language", false)).check(C::hides("ru")),
            ],
            code_says(&[".read_only()"]),
        ].concat());
    }

    /// RA ComboBox: with nothing matching the list closes, and opens again
    /// once the text matches
    #[test]
    fn the_list_closes_with_nothing_to_show() {
        play(Story::Combobox, vec![
            s("click:#Ids::Subject", "Focus the field"),
            s("type:ru", "Type part of a name").check(C::expanded("Language", true)),
            s("type:x", "Now nothing matches: the list closes").check(C::expanded("Language", false)),
            s("key:Backspace", "Back to a match: it opens again").check(C::expanded("Language", true)).check(C::shows("Rust")),
        ]);
    }

    /// RA ComboBox: loaded as typed, an empty answer closes the list, and
    /// editing the text to one with answers opens it again
    #[test]
    fn an_empty_answer_closes_and_the_next_opens() {
        play(Story::Combobox, vec![
            s("click:#Arg::Async", "Load options as you type"),
            s("click:#Ids::Subject", "Focus the field"),
            s("type:rux", "Type what has no answer").check(C::expanded("Language", false)),
            s("key:Backspace", "Back to text with answers").check(C::expanded("Language", true)).check(C::shows("Rust")),
        ]);
    }

    /// RA ComboBox: allowed to be empty, the list stays open with its
    /// empty state, after its loader
    #[test]
    fn an_empty_list_when_allowed() {
        play(Story::Combobox, [
            vec![
                s("click:#Arg::AllowsEmpty", "Let the list stay open empty"),
                s("click:#Arg::Async", "Load options as you type"),
                s("click:#Ids::Subject", "Focus the field"),
                s("type:rux", "Type what has no answer").check(C::expanded("Language", true)).check(C::shows("No matches")),
            ],
            code_says(&[".allows_empty()"]),
        ].concat());
    }

    /// RA ComboBox: a press on the field does not close the open list
    #[test]
    fn a_press_on_the_field_keeps_the_list_open() {
        play(Story::Combobox, vec![
            s("click:#Ids::Subject", "Focus the field"),
            s("key:Down", "Open the list").check(C::expanded("Language", true)),
            s("click:#Ids::Subject", "Press the field").check(C::expanded("Language", true)),
        ]);
    }

    /// RA useComboBox: Tab with the list open takes the highlighted
    /// option; with it closed, Tab takes nothing
    #[test]
    fn tab_takes_the_highlighted_option() {
        play(Story::Combobox, vec![
            s("click:#Ids::Subject", "Focus the field"),
            s("type:ru", "Type part of a name").check(C::selected("Rust")),
            s("key:Tab", "Tab takes it").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("click:#Ids::Subject", "Back in the field"),
            s("key:Escape", "Closed"),
            s("key:Backspace", "Edit the text").check(C::text("#Ids::Value", "Chosen: nothing")),
            s("key:Escape", "Close the list it opened").check(C::expanded("Language", false)),
            s("key:Tab", "Tab with it closed takes nothing").check(C::text("#Ids::Value", "Chosen: nothing")),
        ]);
    }

    /// Escape, then leave with no match
    #[test]
    fn escape_then_leave_with_no_match() {
        play(Story::Combobox, vec![
            s("click:#Ids::Subject", "Focus the field"),
            s("type:zz", "Type what matches nothing: the list closes").check(C::expanded("Language", false)).check(C::hides("No matches")),
            s("key:Escape", "Escape closes it for good").check(C::expanded("Language", false)),
            s("key:Tab", "Tab out of the field").check(C::hides("zz")).check(C::text("#Ids::Value", "Chosen: nothing")),
        ]);
    }

    /// An exact name on leaving
    #[test]
    fn an_exact_name_on_leaving() {
        play(Story::Combobox, vec![
            s("click:#Ids::Subject", "Focus the field"),
            s("type:python", "Type a whole name in lower case"),
            s("key:Tab", "Tab out of the field").check(C::text("#Ids::Value", "Chosen: Python")),
        ]);
    }

    /// Create
    #[test]
    fn create() {
        play(Story::Combobox, [
            vec![
                s("click:Create", "Make unmatched text create an option").check(C::selected("Create")),
                s("click:#Ids::Subject", "Focus the field"),
                s("type:Zig", "Type a new language"),
                s("key:Tab", "Tab out of the field").check(C::text("#Ids::Value", "Chosen: Zig")),
                s("click:@Show options", "Open the list").check(C::shows("Zig")),
                s("key:Escape", "Close it").check(C::expanded("Language", false)),
            ],
            code_says(&[".on_create("]),
        ].concat());
    }

    /// Keep
    #[test]
    fn keep() {
        play(Story::Combobox, vec![
            s("click:Keep", "Keep unmatched text").check(C::selected("Keep")),
            s("click:#Ids::Subject", "Focus the field"),
            s("type:Kotlin", "Type a language not listed"),
            s("key:Tab", "Tab out of the field").check(C::shows("Kotlin")).check(C::text("#Ids::Value", "Chosen: nothing")),
        ]);
    }

    /// Disabled
    #[test]
    fn disabled() {
        play(Story::Combobox, vec![
            s("click:#Arg::Disabled", "Disable it").check(C::checked("#Arg::Disabled", true)),
            s("click:#Ids::Subject", "Press the field"),
            s("key:Down", "Down does nothing").check(C::expanded("Language", false)),
        ]);
    }

    /// RA ComboBox: async filtering with useAsyncList (the options shown
    /// are the latest text's; an older text's answer does not land); RA
    /// useComboBoxState: should open on first character typed with
    /// initially-empty useAsyncList.
    #[test]
    fn options_load_as_you_type() {
        play(Story::Combobox, vec![
            s("click:#Arg::Async", "Options load as you type"),
            s("click:#Ids::Subject", "Focus the field"),
            s("type:r", "Type").check(C::expanded("Language", true)),
            s("wait:350", "The answer comes").check(C::shows("Rust")).check(C::shows("Ruby")).check(C::shows("TypeScript")).check(C::hides("Go")),
            s("type:u", "Type more"),
            s("wait:350", "The newer answer").check(C::shows("Rust")).check(C::shows("Ruby")).check(C::hides("TypeScript")),
            s("key:Down", "Move to the next").check(C::selected("Ruby")),
            s("key:Enter", "Choose it").check(C::text("#Ids::Value", "Chosen: Ruby")),
        ]);
    }
}

mod label {
    use super::*;

    /// A press focuses the field
    #[test]
    fn a_press_focuses_the_field() {
        play(Story::Label, vec![
            see("Marked required").check(C::shows("@required")),
            s("click:#Ids::Subject", "Press the label").check(C::focused("#Ids::Value")),
        ]);
    }

    /// Not required
    #[test]
    fn not_required() {
        play(Story::Label, [
            vec![s("click:#Arg::Required", "Make it optional").check(C::hides("@required"))],
            code_says(&["Label::new(\"Email\")\n"]),
        ].concat());
    }

    /// Disabled
    #[test]
    fn disabled() {
        play(Story::Label, [
            vec![
                s("click:#Arg::Disabled", "Disable the field and its label").check(C::checked("#Arg::Disabled", true)),
            ],
            code_says(&[".disabled(|_| true)"]),
        ].concat());
    }
}

mod field {
    use super::*;

    /// An error until it is filled
    #[test]
    fn an_error_until_it_is_filled() {
        play(Story::Field, vec![
            see("Empty, it says what is wrong").check(C::shows("Say what to call you")),
            s("click:Display name", "A press on the label focuses the field").check(C::focused("#Ids::Subject")),
            s("type:Ada", "Give a name").check(C::hides("Say what to call you")),
            s("key:shift-Home", "Select it"),
            s("key:Backspace", "Delete it: the error is back").check(C::shows("Say what to call you")),
        ]);
    }

    /// Label beside
    #[test]
    fn label_beside() {
        play(Story::Field, [
            vec![s("click:#Arg::Beside", "Put the label beside the field").check(C::checked("#Arg::Beside", true))],
            code_says(&[".beside()"]),
        ].concat());
    }

    /// No checks
    #[test]
    fn no_checks() {
        play(Story::Field, [
            vec![
                s("click:#Arg::Error", "Stop checking the value").check(C::hides("Say what to call you")),
                s("click:#Arg::Required", "Make it optional"),
            ],
            code_says(&["you work with.\")"]),
        ].concat());
    }
}

mod radio_group {
    use super::*;

    /// Arrows pass over what can't be chosen
    #[test]
    fn arrows_pass_over_what_cant_be_chosen() {
        play(Story::RadioGroup, vec![
            see("Free is chosen").check(C::checked("Free", true)),
            s("click:Team", "Team can't be chosen").check(C::checked("Free", true)),
            s("click:Free", "Back on Free"),
            s("key:Down", "Down goes past Team").check(C::checked("Enterprise", true)).check(C::text("#Ids::Value", "Chosen: Enterprise")),
            s("key:Up", "Up comes back past it").check(C::checked("Free", true)),
        ]);
    }

    /// RAC RadioGroup: should support focus ring
    #[test]
    fn the_keyboard_rings_the_chosen_one() {
        play(Story::RadioGroup, vec![
            s("click:@Free", "Click the chosen one: focused, no ring").check(C::focused("@Free")).check(C::ring("@Free", false)),
            s("key:shift-Tab", "Leave the group by the keyboard"),
            s("key:Tab", "Come back: a ring on the chosen one").check(C::focused("@Free")).check(C::ring("@Free", true)),
        ]);
    }

    /// RAC RadioGroup: should support repeat keydown events when holding
    /// an arrow key
    #[test]
    fn a_held_arrow_goes_on() {
        play(Story::RadioGroup, vec![
            s("click:@Free", "Start on Free"),
            s("key:Down", "Down, past Team, which can't be chosen").check(C::checked("Enterprise", true)),
            s("key-repeat:Down", "Held, it repeats: round to Free").check(C::checked("Free", true)),
            s("key-repeat:Down", "And on").check(C::checked("Enterprise", true)),
        ]);
    }

    /// Every option
    #[test]
    fn every_option() {
        play(Story::RadioGroup, vec![
            s("click:#Arg::Disabled", "Let Team be chosen"),
            s("click:Team", "Choose Team").check(C::checked("Team", true)),
        ]);
    }

    /// RA RadioGroup: should support orientation (a horizontal group moves
    /// with Left and Right, right to left the other way)
    #[test]
    fn across_and_right_to_left() {
        play(Story::RadioGroup, [
            vec![
                s("click:#Arg::Disabled", "Let Team be chosen"),
                s("click:#Arg::Horizontal", "Lay the options across"),
                s("click:Free", "Take Free"),
                s("key:Right", "Right chooses the next").check(C::checked("Team", true)),
                s("key:Left", "Left the one before").check(C::checked("Free", true)),
                s("key:Left", "And round to the last").check(C::checked("Enterprise", true)),
                s("click:#Arg::Rtl", "Right to left").check(C::checked("#Arg::Rtl", true)),
                s("click:Free", "Take Free again"),
                s("key:Left", "Left now chooses the next").check(C::checked("Team", true)),
                s("key:Right", "And Right the one before").check(C::checked("Free", true)),
            ],
            code_says(&[".horizontal()", "Dir::Rtl"]),
        ].concat());
    }

    /// RAC RadioGroup: should not change the selection with arrow keys
    /// when read only
    #[test]
    fn read_only_the_arrows_only_move() {
        play(Story::RadioGroup, [
            vec![
                s("click:#Arg::ReadOnly", "Make it read only").check(C::says("#Ids::Subject", "read only")),
                s("click:Enterprise", "A press does not choose").check(C::checked("Free", true)).check(C::focused("@Enterprise")),
                s("key:Up", "Up moves focus, not the choice").check(C::focused("@Free")).check(C::checked("Free", true)),
            ],
            code_says(&[".read_only(|_| true)"]),
        ].concat());
    }

    /// RAC RadioGroup: should support implicit form submission from a
    /// focused radio on Enter
    #[test]
    fn enter_submits_its_form() {
        play(Story::RadioGroup, vec![
            s("click:Enterprise", "Choose Enterprise"),
            s("key:Enter", "Enter submits").check(C::text("#Ids::Count", "Submitted 1 times")).check(C::checked("Enterprise", true)),
        ]);
    }

    /// RAC RadioGroup: should support invalid and required state
    #[test]
    fn required_and_invalid() {
        play(Story::RadioGroup, vec![
            see("Neither").check(C::never_says("#Ids::Subject", "required")).check(C::never_says("#Ids::Subject", "invalid")),
            s("click:#Arg::Required", "Required").check(C::says("#Ids::Subject", "required")),
            s("click:#Arg::Invalid", "Invalid").check(C::says("#Ids::Subject", "invalid")),
        ]);
    }

    /// RAC RadioGroup: supports help text
    #[test]
    fn its_help_text_is_read() {
        play(Story::RadioGroup, vec![
            s("click:#Arg::Description", "Describe it").check(C::says("#Ids::Subject", "described \"You can change plans later.\"")).check(C::shows("You can change plans later.")),
        ]);
    }
}

mod fieldset {
    use super::*;

    /// An error for the group
    #[test]
    fn an_error_for_the_group() {
        play(Story::Fieldset, vec![
            see("One way is chosen").check(C::hides("Choose at least one")),
            s("click:Email", "Turn off the last one").check(C::checked("Email", false)).check(C::shows("Choose at least one")),
            s("click:Text message", "Choose another").check(C::hides("Choose at least one")),
        ]);
    }

    /// Disabled together
    #[test]
    fn disabled_together() {
        play(Story::Fieldset, [
            vec![
                s("click:#Arg::Disabled", "Disable the fieldset"),
                s("click:Email", "Its boxes don't change").check(C::checked("Email", true)),
            ],
            code_says(&[".disabled(|_| true)"]),
        ].concat());
    }

    /// RAC CheckboxGroup: should support read only state
    #[test]
    fn read_only_together() {
        play(Story::Fieldset, [
            vec![
                s("click:#Arg::ReadOnly", "Make the group read only").check(C::says("Notifications", "read only")).check(C::says("Email", "read only")).check(C::says("Text message", "read only")),
                s("click:Email", "Its boxes don't change").check(C::checked("Email", true)),
                s("click:Text message", "Not this one either").check(C::checked("Text message", false)),
            ],
            code_says(&[".read_only(|_| true)"]),
        ].concat());
    }

    /// RAC CheckboxGroup: should support required and validation state
    #[test]
    fn required_and_invalid_together() {
        play(Story::Fieldset, vec![
            see("A group named by its legend, its help text read").check(C::aria("group \"Notifications\"")).check(C::says("Notifications", "described \"Where we reach you about your account.\"")),
            s("click:#Arg::Required", "Required").check(C::says("Notifications", "required")),
            s("click:Email", "Leave none chosen: invalid").check(C::says("Notifications", "invalid")),
        ]);
    }
}

mod form {
    use super::*;

    /// RAC Form: shows the focus ring on the first invalid field when
    /// submitting with the mouse
    #[test]
    fn a_submit_focuses_the_first_wrong_field() {
        play(Story::Form, vec![
            see("Nothing is wrong yet").check(C::hides("Enter a username.")).check(C::never_says("#Ids::Subject", "invalid")),
            s("click:Submit", "Submit it empty").check(C::shows("Enter a username.")).check(C::says("#Ids::Subject", "invalid"))
                .check(C::focused("#Ids::Subject")).check(C::ring("#Ids::Subject", true)).check(C::text("#Ids::Count", "Submitted 0 times")),
            s("type:ada", "Type a name: the error follows the value").check(C::hides("Enter a username.")).check(C::never_says("#Ids::Subject", "invalid")),
            s("click:Submit", "Submit again: the box is next").check(C::focused("@I accept the terms")).check(C::says("I accept the terms", "invalid")),
        ]);
    }

    /// RAC Form: supports server validation errors
    #[test]
    fn the_server_says_what_is_wrong() {
        play(Story::Form, vec![
            s("click:#Ids::Subject", "Into the name"),
            s("type:admin", "A name the server turns down"),
            s("click:I accept the terms", "Accept"),
            s("click:Free", "A plan"),
            s("click:Email", "A way to reach you"),
            s("click:Submit", "Submit: it runs, and the server answers").check(C::text("#Ids::Count", "Submitted 1 times"))
                .check(C::shows("That username is taken.")).check(C::says("#Ids::Subject", "invalid")).check(C::focused("#Ids::Subject")),
            s("key:Backspace", "Change the name: the server's word goes").check(C::hides("That username is taken.")).check(C::never_says("#Ids::Subject", "invalid")),
            s("click:Submit", "Now it goes through").check(C::text("#Ids::Count", "Submitted 2 times")),
        ]);
    }

    /// RAC TextField: supports validation errors; RA useField: should
    /// return props for description and error message, and can label both
    /// at the same time
    #[test]
    fn its_error_is_read_after_its_description() {
        play(Story::Form, [
            vec![
                see("Its description is read").check(C::says("#Ids::Subject", "described \"Shown on your profile.\"")),
                s("click:ARIA", "ARIA validation: what is wrong shows at once").check(C::shows("Enter a username."))
                    .check(C::says("#Ids::Subject", "invalid")).check(C::says("#Ids::Subject", "described \"Shown on your profile. Enter a username.\"")),
                s("click:#Ids::Subject", "Into the name"),
                s("type:ada", "A name: only the description").check(C::says("#Ids::Subject", "described \"Shown on your profile.\"")).check(C::never_says("#Ids::Subject", "invalid")),
                s("click:Submit", "Nothing holds an ARIA form back").check(C::text("#Ids::Count", "Submitted 1 times")),
            ],
            code_says(&[".validation(ValidationBehavior::Aria)"]),
        ].concat());
    }

    /// RAC Checkbox: should inherit validation from Form without a group;
    /// useCheckboxGroup: should re-validate in realtime
    #[test]
    fn a_required_box_follows_the_form() {
        play(Story::Form, vec![
            s("click:Submit", "Submit: the required box is wrong too").check(C::says("I accept the terms", "invalid")),
            s("click:I accept the terms", "Check it: right again at once").check(C::never_says("I accept the terms", "invalid")),
            s("click:I accept the terms", "Uncheck it: wrong again").check(C::says("I accept the terms", "invalid")),
            s("click:ARIA", "An ARIA form").check(C::never_says("I accept the terms", "invalid")),
            s("click:Submit", "It submits with the box unchecked").check(C::text("#Ids::Count", "Submitted 1 times")),
        ]);
    }

    /// RAC CheckboxGroup: should support validation errors; RadioGroup:
    /// supports validation errors (also when its last radio is disabled)
    #[test]
    fn groups_say_what_is_wrong() {
        play(Story::Form, vec![
            s("click:#Ids::Subject", "Into the name"),
            s("type:ada", "A name"),
            s("click:I accept the terms", "Accept"),
            s("click:Submit", "Submit: no plan, no way to reach you").check(C::text("#Ids::Count", "Submitted 0 times"))
                .check(C::shows("Choose one of these options.")).check(C::says("#Ids::Group", "invalid")).check(C::says("#Ids::Group", "described \"Choose one of these options.\""))
                .check(C::shows("Choose at least one way to reach you.")).check(C::says("Contact", "invalid")).check(C::says("Email", "invalid")).check(C::says("Text message", "invalid"))
                .check(C::focused("@Free")),
            s("click:Team", "Choose a plan").check(C::hides("Choose one of these options.")).check(C::never_says("#Ids::Group", "invalid")),
            s("click:Text message", "A way to reach you").check(C::hides("Choose at least one way to reach you.")).check(C::never_says("Email", "invalid")),
            s("click:Submit", "Now it goes through").check(C::text("#Ids::Count", "Submitted 1 times")),
        ]);
    }

    /// RAC CheckboxGroup: should inherit validationBehavior="aria" from the
    /// group inside a form; should allow a native checkbox to override an
    /// aria group, and an aria one a native group
    #[test]
    fn a_group_and_a_box_choose_their_own() {
        play(Story::Form, [
            vec![
                s("click:#Ids::Subject", "Into the name"),
                s("type:ada", "A name"),
                s("click:I accept the terms", "Accept"),
                s("click:Free", "A plan"),
                s("click:Group ARIA", "The contact group validates by ARIA: its error shows at once").check(C::selected("Group ARIA"))
                    .check(C::shows("Choose at least one way to reach you.")).check(C::says("Email", "invalid")),
                s("click:Submit", "Its boxes inherit ARIA: nothing holds the form back").check(C::text("#Ids::Count", "Submitted 1 times")),
                s("click:Email native", "The email box validates natively").check(C::contains("#Arg::BoxValidation", "Email native")),
                s("click:Submit", "It holds the form back").check(C::text("#Ids::Count", "Submitted 1 times")).check(C::focused("@Email")),
                s("click:Group native", "A native group").check(C::contains("#Arg::GroupValidation", "Group native")),
                s("click:Email ARIA", "An ARIA box in it"),
                s("click:Submit", "The ARIA box does not hold it back: the text message box, native as its group, does").check(C::text("#Ids::Count", "Submitted 1 times")).check(C::says("Text message", "invalid")).check(C::says("Email", "invalid")).check(C::focused("@Text message")),
            ],
            code_says(&[".validation(ValidationBehavior::Aria)"]),
        ].concat());
    }

    /// RAC CheckboxGroup: should support aria-describedby on a checkbox
    #[test]
    fn a_box_in_a_group_has_its_own_description() {
        play(Story::Form, vec![
            see("The text message box's description is read").check(C::says("Text message", "described \"Only when something is urgent.\"")),
        ]);
    }
}

mod calendar {
    use super::*;

    fn today_in(berlin: bool) -> (C, C) {
        if berlin {
            (C::says("Today, Friday, December 11, 2026", "current date"),
                C::no_aria(r#"button "Today, Thursday, December 10, 2026""#))
        } else {
            (C::says("Today, Thursday, December 10, 2026", "current date"),
                C::no_aria(r#"button "Today, Friday, December 11, 2026""#))
        }
    }

    #[test]
    fn today_follows_the_zone_in_single_and_range_calendars() {
        for range in [false, true] {
            let (berlin, not_new_york) = today_in(true);
            let (new_york, not_berlin) = today_in(false);
            let mut steps = vec![s("click:Berlin calendar", "Show the calendar in Berlin at 23:30 UTC")];
            if range { steps.push(s("click:#Arg::Range", "Switch to a date range")); }
            steps.extend([
                see("Berlin is already on December 11").check(berlin).check(not_new_york),
                s("click:@Use New York time", "Change the same calendar to New York time")
                    .check(new_york.clone()).check(not_berlin.clone()),
                s("click:New York calendar", "Mount a new calendar in New York at the same instant")
                    .check(new_york).check(not_berlin),
            ]);
            play(Story::Calendar, steps);
        }
    }

    #[test]
    fn date_only_values_use_the_local_zone_until_it_is_overridden() {
        let (december_10, not_december_11) = today_in(false);
        let (berlin, not_december_10) = today_in(true);
        play(Story::Calendar, vec![
            s("click:Date-only appointment", "With a December 25 date, use local time in Los Angeles")
                .check(december_10.clone()),
            s("click:@Use Berlin time", "Rerender with Berlin time")
                .check(berlin.clone()).check(not_december_10.clone()),
            s("click:@Use New York time", "Rerender with New York time")
                .check(december_10.clone()).check(not_december_11.clone()),
            s("click:@Use Berlin time", "Change back to Berlin time").check(berlin).check(not_december_10),
            s("click:@Use default time zone", "Clear the override and restore local time in Los Angeles")
                .check(december_10).check(not_december_11).check(C::aria("Picked: Dec 25, 2026")),
        ]);
    }

    #[test]
    fn an_explicit_zone_temporarily_overrides_the_zoned_date_value() {
        let (berlin, not_new_york) = today_in(true);
        let (new_york, not_berlin) = today_in(false);
        play(Story::Calendar, vec![
            s("click:Zoned appointment", "A 9 a.m. New York appointment supplies the time zone")
                .check(new_york.clone()).check(not_berlin.clone()),
            s("click:@Use Berlin time", "Rerender with Berlin explicitly selected")
                .check(berlin).check(not_new_york).check(C::aria("Picked: Dec 25, 2026")),
            s("click:@Use default time zone", "Clear the override to use the appointment's New York zone")
                .check(new_york).check(not_berlin),
        ]);
    }

    #[test]
    fn tab_enters_the_empty_calendar_on_today_in_its_time_zone() {
        play(Story::Calendar, vec![
            s("click:Berlin calendar", "Open without a selected day in Berlin"),
            s("a11y-focus:@Next", "Focus the final calendar navigation button"),
            s("key:Tab", "Enter on December 11 in Berlin")
                .check(C::focused("@Today, Friday, December 11, 2026")),
            s("click:New York calendar", "Open without a selected day in New York"),
            s("a11y-focus:@Next", "Focus the final calendar navigation button"),
            s("key:Tab", "Enter on December 10 in New York")
                .check(C::focused("@Today, Thursday, December 10, 2026")),
        ]);
    }

    #[test]
    fn a_retail_calendar_announces_all_twelve_single_periods() {
        let mut steps = vec![s("click:Retail year 2023", "Open the 2023 retail year")
            .check(C::aria(r#"grid "February 2023""#))
            .check(C::aria_tree("- status:\n  - text: February 2023"))];
        for (month, status) in [
            ("March 2023", "- status:\n  - text: March 2023"),
            ("April 2023", "- status:\n  - text: April 2023"),
            ("May 2023", "- status:\n  - text: May 2023"),
            ("June 2023", "- status:\n  - text: June 2023"),
            ("July 2023", "- status:\n  - text: July 2023"),
            ("August 2023", "- status:\n  - text: August 2023"),
            ("September 2023", "- status:\n  - text: September 2023"),
            ("October 2023", "- status:\n  - text: October 2023"),
            ("November 2023", "- status:\n  - text: November 2023"),
            ("December 2023", "- status:\n  - text: December 2023"),
            ("January 2024", "- status:\n  - text: January 2024"),
        ] {
            steps.push(s("click:@Next", "Move ahead one fiscal period")
                .check(C::aria_tree(status)).check(C::announced(month)));
        }
        play(Story::Calendar, steps);
    }

    #[test]
    fn retail_calendar_range_announces_months_with_one_or_two_years() {
        play(Story::Calendar, vec![
            s("click:Retail quarter", "Show three retail periods within 2023")
                .check(C::aria_tree("- status:\n  - text: August to October 2023"))
                .check(C::aria(r#"grid "August 2023""#))
                .check(C::aria(r#"grid "September 2023""#))
                .check(C::aria(r#"grid "October 2023""#)),
            s("click:@Next", "Advance three periods into the next Gregorian year")
                .check(C::aria_tree("- status:\n  - text: November 2023 to January 2024"))
                .check(C::announced("November 2023 to January 2024"))
                .check(C::aria(r#"grid "November 2023""#))
                .check(C::aria(r#"grid "December 2023""#))
                .check(C::aria(r#"grid "January 2024""#)),
        ]);
    }

    #[test]
    fn the_retail_heading_uses_the_nominal_month_and_selects_the_iso_day() {
        play(Story::Calendar, vec![
            s("click:Retail appointment", "Open on the February 3 appointment")
                .check(C::aria(r#"button "February 2022""#)),
            s("a11y-focus:@Thursday, February 3, 2022", "The initial keyboard entry is the fifth fiscal day")
                .check(C::focused("@Thursday, February 3, 2022"))
                .check(C::text("@Thursday, February 3, 2022", "5")),
        ]);
        play(Story::Calendar, vec![
            s("click:Retail calendar", "The first February period starts in Gregorian January")
                .check(C::aria(r#"button "February 2022""#))
                .check(C::text("@Sunday, January 30, 2022", "1")),
            s("a11y-focus:@Sunday, January 30, 2022", "Enter the grid on its first fiscal day"),
            s("key:Right", "Move to the second fiscal day"),
            s("key:Right", "Move to the third fiscal day"),
            s("key:Right", "Move to the fourth fiscal day"),
            s("key:Right", "February 3 is the fifth fiscal day")
                .check(C::focused("@Thursday, February 3, 2022")).check(C::aria(r#"button "February 2022""#))
                .check(C::text("@Thursday, February 3, 2022", "5")),
            s("key:Enter", "Commit the ISO civil day").check(C::text("#Ids::Subject", "Picked: Feb 3, 2022")),
            s("key:PageDown", "The next period starts 28 days after the first one")
                .check(C::focused("@Thursday, March 3, 2022")).check(C::text("@Thursday, March 3, 2022", "5")),
            s("key:PageDown", "The third period starts 35 days after the second one")
                .check(C::focused("@Thursday, April 7, 2022")).check(C::text("@Thursday, April 7, 2022", "5")),
        ]);
    }

    #[test]
    fn the_retail_month_picker_starts_in_february_and_ends_in_january() {
        play(Story::Calendar, vec![
            s("click:Retail calendar", "Open the retail calendar at the start of a fiscal year"),
            s("click:@February 2022", "Open the fiscal months in order")
                .check(C::selected("Feb"))
                .check(C::says("Feb", "current true")).check(C::never_says("Jan", "current"))
                .check(C::aria_tree(r#"- application "Calendar":
  - button "Feb"
  - button "Mar"
  - button "Apr"
  - button "May"
  - button "Jun"
  - button "Jul"
  - button "Aug"
  - button "Sep"
  - button "Oct"
  - button "Nov"
  - button "Dec"
  - button "Jan""#)),
            s("click:@Jan", "January opens the final period of 2022")
                .check(C::aria(r#"button "January 2023""#))
                .check(C::text("@Sunday, January 1, 2023", "1")),
        ]);
    }

    #[test]
    fn calendar_exposes_its_label_description_and_structured_details() {
        play(Story::Calendar, vec![
            s("click:Calendar references", "Open the calendar with visible naming and help elements")
                .check(C::aria(r#"application "Appointment date Booking schedule""#))
                .check(C::labelled_by("#Ids::Control", "text", "Booking schedule"))
                .check(C::described_by("#Ids::Control", "text", "Choose a day for your visit."))
                .check(C::details("#Ids::Control", "group", "Booking guidelines")),
            s("click:@Hide calendar references", "Remove the reference targets")
                .check(C::aria(r#"application "Appointment date""#))
                .check(C::described("#Ids::Control", "Use the calendar to pick an appointment."))
                .check(C::no_aria(r#"group "Booking guidelines""#)),
        ]);
    }

    #[test]
    fn calendar_day_bounds_limit_day_navigation_and_year_options() {
        play(Story::Calendar, vec![
            s("click:Maximum date", "Open the calendar with this date limit")
                .check(C::says("Next", "disabled")),
            s("click:@June 2026", "Open the months"),
            s("click:@2026", "Show the allowed years in calendar order")
                .check(C::aria_tree(r#"- application "Calendar":
  - button "2007"
  - button "2008"
  - button "2009"
  - button "2010"
  - button "2011"
  - button "2012"
  - button "2013"
  - button "2014"
  - button "2015"
  - button "2016"
  - button "2017"
  - button "2018"
  - button "2019"
  - button "2020"
  - button "2021"
  - button "2022"
  - button "2023"
  - button "2024"
  - button "2025"
  - button "2026""#))
                .check(C::no_aria(r#"button "2006""#)).check(C::no_aria(r#"button "2027""#)),
        ]);
        play(Story::Calendar, vec![
            s("click:Minimum date", "Open the calendar with this date limit")
                .check(C::says("Previous", "disabled")),
            s("click:@June 2020", "Open the months"),
            s("click:@2020", "Show the allowed years in calendar order")
                .check(C::aria_tree(r#"- application "Calendar":
  - button "2020"
  - button "2021"
  - button "2022"
  - button "2023"
  - button "2024"
  - button "2025"
  - button "2026"
  - button "2027"
  - button "2028"
  - button "2029"
  - button "2030"
  - button "2031"
  - button "2032"
  - button "2033"
  - button "2034"
  - button "2035"
  - button "2036"
  - button "2037"
  - button "2038"
  - button "2039""#))
                .check(C::no_aria(r#"button "2019""#)).check(C::no_aria(r#"button "2040""#)),
        ]);
        play(Story::Calendar, vec![
            s("click:Both date bounds", "Open the calendar with this date limit")
                .check(C::says("Next", "disabled")),
            s("click:@June 2026", "Open the months"),
            s("click:@2026", "Show the allowed years in calendar order")
                .check(C::aria_tree(r#"- application "Calendar":
  - button "2020"
  - button "2021"
  - button "2022"
  - button "2023"
  - button "2024"
  - button "2025"
  - button "2026""#))
                .check(C::no_aria(r#"button "2019""#)).check(C::no_aria(r#"button "2027""#)),
        ]);
        play(Story::Calendar, vec![
            s("click:Cross-year bounds", "Open February with a limit on its third day")
                .check(C::says("Next", "disabled"))
                .check(C::says("Tuesday, February 4, 2025", "disabled")),
            s("a11y-focus:@Saturday, February 1, 2025", "Focus the calendar's selected keyboard entry point"),
            s("key:Right", "Move to February 2").check(C::focused("@Sunday, February 2, 2025")),
            s("key:Right", "Move to the last selectable day").check(C::focused("@Monday, February 3, 2025")),
            s("key:Right", "The keyboard cannot leave the date range")
                .check(C::focused("@Monday, February 3, 2025")),
            s("key:Enter", "The end date is included").check(C::text("#Ids::Subject", "Picked: Feb 3, 2025")),
            s("click:@February 2025", "Open the months"),
            s("click:@2025", "The year picker only offers the two years in the range")
                .check(C::aria_tree(r#"- application "Calendar":
  - button "2024"
  - button "2025""#))
                .check(C::no_aria(r#"button "2023""#)).check(C::no_aria(r#"button "2026""#)),
            s("click:@2024", "Return to the year containing the first allowed month")
                .check(C::says("Jul", "disabled")),
            s("click:@Aug", "Open the first allowed month").check(C::says("Previous", "disabled"))
                .check(C::says("Friday, August 2, 2024", "disabled")),
            s("a11y-focus:@Saturday, August 3, 2024", "Focus the lower bound"),
            s("key:Left", "The day before the minimum cannot receive focus")
                .check(C::focused("@Saturday, August 3, 2024")),
            s("key:Enter", "The first day is included").check(C::text("#Ids::Subject", "Picked: Aug 3, 2024")),
        ]);
    }

    #[test]
    fn two_months_have_named_grids_and_page_together() {
        play(Story::Calendar, vec![
            s("click:Two named months", "Open the two-month appointment calendar")
                .check(C::aria_tree("- application \"Appointment date\":\n  - heading \"April 2026\"\n  - grid \"Appointment date, April 2026\"\n  - heading \"May 2026\"\n  - grid \"Appointment date, May 2026\""))
                .check(C::no_aria("grid \"Appointment date, June 2026\"")),
            s("click:@Thursday, April 30, 2026", "Focus the last day of April"),
            s("key:Right", "Move focus to the next grid without changing the page")
                .check(C::focused("@Friday, May 1, 2026"))
                .check(C::aria("grid \"Appointment date, April 2026\"")),
            s("click:@Next", "Move both displayed months forward")
                .check(C::no_aria("grid \"Appointment date, May 2026\""))
                .check(C::aria("grid \"Appointment date, June 2026\""))
                .check(C::aria("grid \"Appointment date, July 2026\"")).check(C::focused("@Next")),
            s("key:Tab", "Tab reaches the focused date on the new page")
                .check(C::focused("@Wednesday, July 1, 2026")).check(C::ring("@Wednesday, July 1, 2026", true)),
            s("click:@Wednesday, July 1, 2026", "Select the visible date by pointer")
                .check(C::aria("gridcell \"1\" [selected]")),
            s("click:@Previous", "Move both displayed months back")
                .check(C::aria("grid \"Appointment date, April 2026\""))
                .check(C::aria("grid \"Appointment date, May 2026\"")),
        ]);
    }

    #[test]
    fn a_range_can_span_two_named_month_grids() {
        play(Story::Calendar, vec![
            s("click:#Arg::Range", "Enable range selection"),
            s("click:Two named months", "Open the two-month trip calendar")
                .check(C::aria_tree("- application \"Trip dates\":\n  - heading \"April 2026\"\n  - grid \"Trip dates, April 2026\"\n  - heading \"May 2026\"\n  - grid \"Trip dates, May 2026\""))
                .check(C::no_aria("grid \"Trip dates, June 2026\"")),
            s("click:@Thursday, April 30, 2026", "Start the range in the first grid"),
            s("key:Right", "Cross into the second grid").check(C::focused("@Friday, May 1, 2026")),
            s("key:Space", "Finish the range in the second grid")
                .check(C::text("#Ids::Subject", "Picked: Apr 30, 2026 – May 1, 2026")),
        ]);
    }

    fn calendars_align_the_initial_month(as_range: bool, [first, middle, last]: [&'static str; 3]) {
        let mut steps = Vec::new();
        if as_range { steps.push(s("click:#Arg::Range", "Enable range selection")); }
        steps.extend([
            s(first, "Place the selected February at the start")
                .check(C::aria_tree("- application \"Calendar\":\n  - grid \"February 2020\"\n  - grid \"March 2020\"\n  - grid \"April 2020\""))
                .check(C::no_aria("grid \"January 2020\"")),
            s(middle, "Place the selected February in the middle")
                .check(C::aria_tree("- application \"Calendar\":\n  - grid \"January 2020\"\n  - grid \"February 2020\"\n  - grid \"March 2020\""))
                .check(C::no_aria("grid \"April 2020\"")),
            s(last, "Place the selected February at the end")
                .check(C::aria_tree("- application \"Calendar\":\n  - grid \"December 2019\"\n  - grid \"January 2020\"\n  - grid \"February 2020\""))
                .check(C::no_aria("grid \"March 2020\"")),
        ]);
        play(Story::Calendar, steps);
    }

    #[test]
    fn aligned_selection_and_reset_follow_the_visible_calendar() {
        play(Story::Calendar, vec![
            s("click:#Arg::Range", "Enable range selection"),
            s("click:@Monday, September 7, 2026", "Leave an unfinished range in the single month"),
            s("click:Selected month centered", "Show the preselected range in the middle grid")
                .check(C::text("#Ids::Subject", "Picked: Feb 3, 2020 – Feb 10, 2020")),
            s("click:@Friday, January 31, 2020", "Start a new range in January"),
            s("click:@Tuesday, February 4, 2020", "Finish it in February")
                .check(C::text("#Ids::Subject", "Picked: Jan 31, 2020 – Feb 4, 2020")),
            s("click:@Reset dates", "Clear the visible range")
                .check(C::text("#Ids::Subject", "Picked: nothing")).check(C::no_aria("gridcell \"31\" [selected]")),
            s("click:One month", "The previous month keeps its own start")
                .check(C::text("#Ids::Subject", "Picked: Sep 7, 2026 –")),
        ]);
    }

    #[test]
    fn switching_from_a_bounded_to_a_retail_sample_respects_each_opening_date() {
        play(Story::Calendar, vec![
            s("click:Maximum date", "Show the last available month"),
            s("click:@Tuesday, June 30, 2026", "Pick the upper bound")
                .check(C::text("#Ids::Subject", "Picked: Jun 30, 2026")),
            s("click:#Arg::Disabled", "Disable the calendar"),
            s("click:Retail calendar", "Open the retail sample without the previous selection")
                .check(C::aria("grid \"February 2022\"")).check(C::text("#Ids::Subject", "Picked: nothing"))
                .check(C::says("Sunday, January 30, 2022", "disabled")),
            s("click:#Arg::Disabled", "Enable the retail calendar"),
            s("click:@Sunday, January 30, 2022", "Select its first fiscal day")
                .check(C::text("#Ids::Subject", "Picked: Jan 30, 2022")),
            s("click:Maximum date", "Restore the date from the bounded example")
                .check(C::text("#Ids::Subject", "Picked: Jun 30, 2026")),
        ]);
    }

    #[test]
    fn marking_a_zoned_calendar_invalid_keeps_its_selection_and_zone() {
        play(Story::Calendar, vec![
            s("click:Berlin calendar", "Show the calendar in Berlin"),
            s("click:@Use New York time", "Override the sample's zone")
                .check(C::says("Today, Thursday, December 10, 2026", "current date")),
            s("click:@Friday, December 25, 2026", "Pick a day").check(C::aria("Picked: Dec 25, 2026")),
            s("click:#Arg::Invalid", "Report an error on the picked day")
                .check(C::aria("Picked: Dec 25, 2026")).check(C::says("Friday, December 25, 2026", "invalid"))
                .check(C::says("Today, Thursday, December 10, 2026", "current date")),
        ]);
    }

    #[test]
    fn marking_a_calendar_invalid_leaves_its_references_hidden() {
        const DETAILS: &str = r#"group "Booking guidelines""#;
        play(Story::Calendar, vec![
            s("click:Calendar references", "Open the calendar with visible references").check(C::aria(DETAILS)),
            s("click:@Hide calendar references", "Hide them").check(C::no_aria(DETAILS)),
            s("click:#Arg::Invalid", "An error leaves them hidden").check(C::no_aria(DETAILS)),
        ]);
    }

    #[test]
    fn a_key_after_a_cancelled_press_uses_the_focused_neighbouring_day() {
        play(Story::Calendar, vec![
            s("press:@Thursday, October 1, 2026", "Press a day of the next month"),
            s("cancel", "Abandon the press before it clicks")
                .check(C::focused("@Thursday, October 1, 2026")).check(C::text("#Ids::Subject", "Picked: nothing"))
                .check(C::aria("grid \"September 2026\"")),
            s("key:Enter", "Enter picks the focused day")
                .check(C::text("#Ids::Subject", "Picked: Oct 1, 2026")).check(C::aria("grid \"October 2026\""))
                .check(C::focused("@Thursday, October 1, 2026")),
        ]);
    }

    #[test]
    fn a_calendar_aligns_its_initial_date_in_a_month_span() {
        calendars_align_the_initial_month(false, [
            "click:Selected month first",
            "click:Selected month centered",
            "click:Selected month last",
        ]);
    }

    #[test]
    fn a_range_calendar_aligns_its_initial_date_in_a_month_span() {
        calendars_align_the_initial_month(true, [
            "click:Selected month first",
            "click:Selected month centered",
            "click:Selected month last",
        ]);
    }

    fn short_calendar(duration: &'static str, range: &'static str, keys: &[(&'static str, &'static str, &'static str)]) {
        let mut steps = vec![
            s("click:June 2019 calendar", "Show the June example"),
            s("click:Week from Sunday", "Align weeks to Sunday"),
            s(duration, "Choose the visible duration").check(C::aria(range)),
            s("click:@Wednesday, June 5, 2019", "Start on June 5")
                .check(C::focused("@Wednesday, June 5, 2019")).check(C::aria(range)),
        ];
        steps.extend(keys.iter().map(|&(key, focus, grid)| {
            s(key, "Navigate within the visible duration").check(C::focused(focus)).check(C::aria(grid))
        }));
        play(Story::Calendar, steps);
    }

    const THREE_DAYS: &str = "grid \"June 4 to 6, 2019\"";
    const PREVIOUS_DAYS: &str = "grid \"June 1 to 3, 2019\"";
    const NEXT_DAYS: &str = "grid \"June 7 to 9, 2019\"";
    const ONE_WEEK: &str = "grid \"June 2 to 8, 2019\"";
    const PREVIOUS_WEEK: &str = "grid \"May 26 to June 1, 2019\"";
    const NEXT_WEEK: &str = "grid \"June 9 to 15, 2019\"";
    const TWO_WEEKS: &str = "grid \"June 2 to 15, 2019\"";
    const PREVIOUS_WEEKS: &str = "grid \"May 19 to June 1, 2019\"";
    const NEXT_WEEKS: &str = "grid \"June 16 to 29, 2019\"";

    #[test]
    fn three_days_left_and_right() {
        short_calendar("click:Three days", THREE_DAYS, &[
            ("key:Left", "@Tuesday, June 4, 2019", THREE_DAYS),
            ("key:Left", "@Monday, June 3, 2019", PREVIOUS_DAYS),
            ("key:Right", "@Tuesday, June 4, 2019", THREE_DAYS),
            ("key:Right", "@Wednesday, June 5, 2019", THREE_DAYS),
            ("key:Right", "@Thursday, June 6, 2019", THREE_DAYS),
            ("key:Right", "@Friday, June 7, 2019", NEXT_DAYS),
        ]);
    }

    #[test]
    fn three_days_up_and_down() {
        short_calendar("click:Three days", THREE_DAYS, &[
            ("key:Up", "@Sunday, June 2, 2019", PREVIOUS_DAYS),
            ("key:Down", "@Wednesday, June 5, 2019", THREE_DAYS),
            ("key:Down", "@Saturday, June 8, 2019", NEXT_DAYS),
        ]);
    }

    #[test]
    fn three_days_page_up_and_down() {
        short_calendar("click:Three days", THREE_DAYS, &[
            ("key:PageUp", "@Sunday, June 2, 2019", PREVIOUS_DAYS),
            ("key:PageDown", "@Wednesday, June 5, 2019", THREE_DAYS),
            ("key:PageDown", "@Saturday, June 8, 2019", NEXT_DAYS),
        ]);
    }

    #[test]
    fn three_days_shift_page_up_and_down() {
        short_calendar("click:Three days", THREE_DAYS, &[
            ("key:shift-PageUp", "@Sunday, June 2, 2019", PREVIOUS_DAYS),
            ("key:shift-PageDown", "@Wednesday, June 5, 2019", THREE_DAYS),
            ("key:shift-PageDown", "@Saturday, June 8, 2019", NEXT_DAYS),
        ]);
    }

    #[test]
    fn three_days_home_and_end() {
        short_calendar("click:Three days", THREE_DAYS, &[
            ("key:Home", "@Tuesday, June 4, 2019", THREE_DAYS),
            ("key:End", "@Thursday, June 6, 2019", THREE_DAYS),
        ]);
    }

    #[test]
    fn one_week_left_and_right() {
        short_calendar("click:One week", ONE_WEEK, &[
            ("key:Left", "@Tuesday, June 4, 2019", ONE_WEEK),
            ("key:Left", "@Monday, June 3, 2019", ONE_WEEK),
            ("key:Left", "@Sunday, June 2, 2019", ONE_WEEK),
            ("key:Left", "@Saturday, June 1, 2019", PREVIOUS_WEEK),
            ("key:Right", "@Sunday, June 2, 2019", ONE_WEEK),
            ("key:End", "@Saturday, June 8, 2019", ONE_WEEK),
            ("key:Right", "@Sunday, June 9, 2019", NEXT_WEEK),
        ]);
    }

    #[test]
    fn one_week_up_and_down() {
        short_calendar("click:One week", ONE_WEEK, &[
            ("key:Up", "@Wednesday, May 29, 2019", PREVIOUS_WEEK),
            ("key:Down", "@Wednesday, June 5, 2019", ONE_WEEK),
            ("key:Down", "@Wednesday, June 12, 2019", NEXT_WEEK),
        ]);
    }

    #[test]
    fn one_week_page_up_and_down() {
        short_calendar("click:One week", ONE_WEEK, &[
            ("key:PageUp", "@Wednesday, May 29, 2019", PREVIOUS_WEEK),
            ("key:PageDown", "@Wednesday, June 5, 2019", ONE_WEEK),
            ("key:PageDown", "@Wednesday, June 12, 2019", NEXT_WEEK),
        ]);
    }

    #[test]
    fn one_week_shift_page_up_and_down() {
        short_calendar("click:One week", ONE_WEEK, &[
            ("key:shift-PageUp", "@Sunday, May 5, 2019", "grid \"May 5 to 11, 2019\""),
            ("key:shift-PageDown", "@Wednesday, June 5, 2019", ONE_WEEK),
            ("key:shift-PageDown", "@Friday, July 5, 2019", "grid \"June 30 to July 6, 2019\""),
        ]);
    }

    #[test]
    fn one_week_home_and_end() {
        short_calendar("click:One week", ONE_WEEK, &[
            ("key:Home", "@Sunday, June 2, 2019", ONE_WEEK),
            ("key:End", "@Saturday, June 8, 2019", ONE_WEEK),
        ]);
    }

    #[test]
    fn two_weeks_left_and_right() {
        short_calendar("click:Two weeks", TWO_WEEKS, &[
            ("key:Left", "@Tuesday, June 4, 2019", TWO_WEEKS),
            ("key:Left", "@Monday, June 3, 2019", TWO_WEEKS),
            ("key:Left", "@Sunday, June 2, 2019", TWO_WEEKS),
            ("key:Left", "@Saturday, June 1, 2019", PREVIOUS_WEEKS),
            ("key:Right", "@Sunday, June 2, 2019", TWO_WEEKS),
            ("key:Down", "@Sunday, June 9, 2019", TWO_WEEKS),
            ("key:End", "@Saturday, June 15, 2019", TWO_WEEKS),
            ("key:Right", "@Sunday, June 16, 2019", NEXT_WEEKS),
        ]);
    }

    #[test]
    fn two_weeks_up_and_down() {
        short_calendar("click:Two weeks", TWO_WEEKS, &[
            ("key:Up", "@Wednesday, May 29, 2019", PREVIOUS_WEEKS),
            ("key:Down", "@Wednesday, June 5, 2019", TWO_WEEKS),
            ("key:Down", "@Wednesday, June 12, 2019", TWO_WEEKS),
            ("key:Down", "@Wednesday, June 19, 2019", NEXT_WEEKS),
        ]);
    }

    #[test]
    fn two_weeks_page_up_and_down() {
        short_calendar("click:Two weeks", TWO_WEEKS, &[
            ("key:PageUp", "@Wednesday, May 29, 2019", PREVIOUS_WEEKS),
            ("key:PageDown", "@Wednesday, June 5, 2019", TWO_WEEKS),
            ("key:PageDown", "@Wednesday, June 12, 2019", TWO_WEEKS),
        ]);
    }

    #[test]
    fn two_weeks_shift_page_up_and_down() {
        short_calendar("click:Two weeks", TWO_WEEKS, &[
            ("key:shift-PageUp", "@Sunday, May 5, 2019", "grid \"April 28 to May 11, 2019\""),
            ("key:shift-PageDown", "@Wednesday, June 5, 2019", TWO_WEEKS),
            ("key:shift-PageDown", "@Friday, July 5, 2019", "grid \"June 30 to July 13, 2019\""),
        ]);
    }

    #[test]
    fn two_weeks_home_and_end() {
        short_calendar("click:Two weeks", TWO_WEEKS, &[
            ("key:Home", "@Sunday, June 2, 2019", TWO_WEEKS),
            ("key:End", "@Saturday, June 8, 2019", TWO_WEEKS),
            ("key:Down", "@Saturday, June 15, 2019", TWO_WEEKS),
            ("key:Home", "@Sunday, June 9, 2019", TWO_WEEKS),
        ]);
    }

    fn short_calendar_layout(as_range: bool, one_week: bool) {
        let mut steps = vec![
            s("click:April 2026 calendar", "Show April 1"),
            s("click:Week from Sunday", "Begin weeks on Sunday"),
        ];
        if as_range { steps.push(s("click:#Arg::Range", "Select date ranges")); }
        let (mode, heading, range, columns, outside) = if one_week {
            ("click:One week", "March 29 – April 4, 2026", "March 29 to April 4, 2026", "7 columns", "@Saturday, March 28, 2026")
        } else {
            ("click:Two days", "April 1 – 2, 2026", "April 1 to 2, 2026", "2 columns", "@Friday, April 3, 2026")
        };
        steps.push(s(mode, "Show a shorter date grid")
            .check(C::shows(heading)).check(C::structure(range, "1 rows")).check(C::structure(range, columns))
            .check(C::hides(outside)));
        if as_range {
            steps.extend([
                s("click:@Wednesday, April 1, 2026", "Pick the beginning of the range"),
                s("click:@Thursday, April 2, 2026", "Pick the end of the range")
                    .check(C::text("#Ids::Subject", "Picked: Apr 1, 2026 – Apr 2, 2026")),
            ]);
        }
        play(Story::Calendar, steps);
    }

    #[test]
    fn calendar_shows_one_week() { short_calendar_layout(false, true); }

    #[test]
    fn calendar_shows_two_days() { short_calendar_layout(false, false); }

    #[test]
    fn range_calendar_shows_one_week() { short_calendar_layout(true, true); }

    #[test]
    fn range_calendar_shows_two_days() { short_calendar_layout(true, false); }

    #[test]
    fn changing_duration_keeps_the_current_date() {
        play(Story::Calendar, vec![
            s("click:April 2026 calendar", "Show April"),
            s("click:Week from Sunday", "Begin weeks on Sunday"),
            s("click:@Tuesday, April 7, 2026", "Choose April 7"),
            s("click:One week", "Show the week containing the date")
                .check(C::shows("April 5 – 11, 2026")).check(C::aria("grid \"April 5 to 11, 2026\"")),
            s("click:Full month", "Change the duration without losing the chosen date")
                .check(C::aria("grid \"April 2026\"")).check(C::aria("gridcell \"7\" [selected]"))
                .check(C::text("#Ids::Subject", "Picked: Apr 7, 2026")),
        ]);
    }

    #[test]
    fn a_pending_range_can_disable_ends_relative_to_its_start() {
        play(Story::Calendar, vec![
            s("click:#Arg::Range", "Enable date ranges"),
            s("click:Week-limited range calendar", "Use a calendar with a relative range limit")
                .check(C::never_says("Wednesday, September 9, 2026", "disabled"))
                .check(C::never_says("Friday, September 25, 2026", "disabled")),
            s("click:@Today, Thursday, September 17, 2026", "Choose the start and apply the range limit")
                .check(C::says("Wednesday, September 9, 2026", "disabled"))
                .check(C::says("Friday, September 25, 2026", "disabled"))
                .check(C::never_says("Thursday, September 10, 2026", "disabled"))
                .check(C::never_says("Thursday, September 24, 2026", "disabled")),
            s("click:@Friday, September 25, 2026", "An end beyond the limit cannot complete the range")
                .check(C::text("#Ids::Subject", "Picked: Sep 17, 2026 –")),
            s("click:@Tuesday, September 22, 2026", "Choose an eligible end; the other dates become available again")
                .check(C::text("#Ids::Subject", "Picked: Sep 17, 2026 – Sep 22, 2026"))
                .check(C::never_says("Wednesday, September 9, 2026", "disabled"))
                .check(C::never_says("Friday, September 25, 2026", "disabled")),
        ]);
    }

    #[test]
    fn a_calendar_can_toggle_separate_dates_independently() {
        play(Story::Calendar, vec![
            s("click:April 2026 calendar", "Show the April calendar")
                .check(C::never_says("April 2026", "multiselectable")),
            s("click:#Arg::PickMany", "Allow separate days to be selected")
                .check(C::says("April 2026", "multiselectable"))
                .check(C::no_aria("gridcell \"8\" [selected]"))
                .check(C::no_aria("gridcell \"12\" [selected]")),
            s("click:@Wednesday, April 8, 2026", "Pick the first day")
                .check(C::aria("gridcell \"8\" [selected]"))
                .check(C::text("#Ids::Subject", "Picked: Apr 8, 2026")),
            s("click:@Sunday, April 12, 2026", "Pick another day without creating a range")
                .check(C::aria("gridcell \"8\" [selected]"))
                .check(C::aria("gridcell \"12\" [selected]"))
                .check(C::no_aria("gridcell \"9\" [selected]"))
                .check(C::text("#Ids::Subject", "Picked: Apr 8, 2026 and Apr 12, 2026")),
            s("click:@Sunday, April 12, 2026", "Toggle off just the second day")
                .check(C::no_aria("gridcell \"12\" [selected]"))
                .check(C::aria("gridcell \"8\" [selected]"))
                .check(C::text("#Ids::Subject", "Picked: Apr 8, 2026")),
        ]);
    }

    #[test]
    fn day_focus_follows_the_input_method() {
        play(Story::Calendar, vec![
            see("The calendar exposes its grid and today").check(C::aria("application \"Calendar\"")).check(C::aria("grid \"September 2026\""))
                .check(C::says("Today, Thursday, September 17, 2026", "current date")),
            s("click:@Wednesday, September 16, 2026", "Pointer focus").check(C::active("Wednesday, September 16, 2026"))
                .check(C::ring("@Wednesday, September 16, 2026", false)),
            s("key:Right", "Arrow focus").check(C::active("Today, Thursday, September 17, 2026"))
                .check(C::ring("@Today, Thursday, September 17, 2026", true)),
            s("key:Tab", "Tab out of the grid").check(C::ring("@Today, Thursday, September 17, 2026", false)),
        ]);
    }

    #[test]
    fn range_day_focus_follows_the_input_method() {
        play(Story::Calendar, vec![
            s("click:#Arg::Range", "Choose a range"),
            s("click:@Monday, September 7, 2026", "Start by pointer").check(C::active("Monday, September 7, 2026"))
                .check(C::ring("@Monday, September 7, 2026", false)),
            s("key:Right", "Continue by keyboard").check(C::active("Tuesday, September 8, 2026"))
                .check(C::ring("@Tuesday, September 8, 2026", true)),
            s("key:Tab", "Tab out of the grid").check(C::ring("@Tuesday, September 8, 2026", false)),
        ]);
    }

    #[test]
    fn unavailable_day_keeps_the_previous_selection() {
        play(Story::Calendar, vec![
            s("click:@Wednesday, September 16, 2026", "Pick the 16th").check(C::contains("#Ids::Subject", "Sep 16")),
            s("key:Left", "The unavailable date remains reachable").check(C::active("Tuesday, September 15, 2026")),
            s("key:Enter", "Enter cannot choose it").check(C::contains("#Ids::Subject", "Sep 16")),
            s("key:Space", "Space cannot choose it").check(C::contains("#Ids::Subject", "Sep 16")),
        ]);
    }

    #[test]
    fn repeated_arrow_keys_keep_moving() {
        play(Story::Calendar, vec![
            s("click:@Thursday, September 24, 2026", "Pick the 24th"),
            s("key:Right", "Advance once").check(C::active("Friday, September 25, 2026")),
            s("key-repeat:Right", "Advance again on repeat").check(C::active("Saturday, September 26, 2026")),
        ]);
    }

    #[test]
    fn changing_the_visible_month_leaves_focus_on_the_external_button() {
        play(Story::Calendar, vec![
            s("click:@Next", "Show the next month").check(C::shows("October 2026")),
            s("click:@Today", "Change the visible month from outside the calendar")
                .check(C::focused("@Today")).check(C::aria("grid \"September 2026\"")),
            s("key:shift-Tab", "Return to the calendar using Tab").check(C::active("Today, Thursday, September 17, 2026")),
        ]);
    }

    #[test]
    fn disabled_single_and_range_calendars_refuse_focus_and_selection() {
        play(Story::Calendar, vec![
            s("click:#Arg::Disabled", "Disable the single-date calendar")
                .check(C::aria("button \"Monday, September 7, 2026\" [disabled]"))
                .check(C::aria("button \"Previous\" [disabled]")).check(C::aria("button \"Next\" [disabled]")),
            s("click:@Monday, September 7, 2026", "A disabled date cannot be chosen")
                .check(C::unfocused("@Monday, September 7, 2026")).check(C::text("#Ids::Subject", "Picked: nothing")),
            s("click:#Arg::Range", "Switch to a disabled range calendar")
                .check(C::aria("button \"Monday, September 7, 2026\" [disabled]")).check(C::aria("button \"Next\" [disabled]")),
        ]);
    }

    #[test]
    fn invalid_dates_expose_the_error() {
        play(Story::Calendar, vec![
            s("click:@Monday, September 7, 2026", "Choose a date"),
            s("click:#Arg::Invalid", "Report a validation error")
                .check(C::says("Monday, September 7, 2026", "invalid"))
                .check(C::says("Monday, September 7, 2026", "described \"Enter a valid value.\""))
                .check(C::never_says("Tuesday, September 8, 2026", "invalid")),
            s("click:#Arg::Range", "Check the same error on a range"),
            s("click:@Monday, September 7, 2026", "Choose the start"),
            s("click:@Friday, September 11, 2026", "Choose the end")
                .check(C::says("Friday, September 11, 2026", "invalid"))
                .check(C::says("Wednesday, September 9, 2026", "described \"Enter a valid value.\""))
                .check(C::never_says("Saturday, September 12, 2026", "invalid")),
        ]);
    }

    #[test]
    fn all_days_of_the_selected_range_are_exposed_until_reset() {
        play(Story::Calendar, vec![
            s("click:#Arg::Range", "Choose a range"),
            s("click:@Monday, September 7, 2026", "Only the start is selected").check(C::aria("gridcell \"7\" [selected]"))
                .check(C::no_aria("gridcell \"9\" [selected]")),
            s("click:@Friday, September 11, 2026", "Expose the whole range").check(C::aria("gridcell \"11\" [selected]"))
                .check(C::aria("gridcell \"9\" [selected]"))
                .check(C::no_aria("gridcell \"12\" [selected]")),
            s("click:@Reset dates", "Clear the app's selection").check(C::no_aria("gridcell \"7\" [selected]"))
                .check(C::no_aria("gridcell \"9\" [selected]"))
                .check(C::no_aria("gridcell \"11\" [selected]")),
        ]);
    }

    #[test]
    fn changing_months_while_selecting_keeps_the_range_start() {
        play(Story::Calendar, vec![
            s("click:#Arg::Range", "Choose a range"),
            s("click:@Monday, September 7, 2026", "Set its start"),
            s("click:@September 2026", "Open the month view"),
            s("click:@Oct", "Show October").check(C::aria("grid \"October 2026\"")),
            s("click:@Friday, October 9, 2026", "Complete the range").check(C::text("#Ids::Subject", "Picked: Sep 7, 2026 – Oct 9, 2026")),
        ]);
    }

    /// Pick a day
    #[test]
    fn pick_a_day() {
        play(Story::Calendar, vec![
            see("It opens on today's month").check(C::shows("September 2026")).check(C::text("#Ids::Value", "Showing September 2026, turned 0 times")),
            s("click:24", "Pick the 24th").check(C::contains("#Ids::Subject", "24")),
        ]);
    }

    /// From the keyboard
    #[test]
    fn from_the_keyboard() {
        play(Story::Calendar, vec![
            s("click:24", "Pick the 24th"),
            s("key:Right", "On a day"),
            s("key:Enter", "Pick it").check(C::contains("#Ids::Subject", "25")),
        ]);
    }

    /// The month it shows
    #[test]
    fn the_month_it_shows() {
        play(Story::Calendar, [
            vec![
                s("click:@Next", "Turn to the next month").check(C::shows("October 2026")).check(C::text("#Ids::Value", "Showing October 2026, turned 1 times")),
                s("click:@Next", "And the next").check(C::text("#Ids::Value", "Showing November 2026, turned 2 times")),
                s("click:Today", "The app turns it back").check(C::shows("September 2026")).check(C::text("#Ids::Value", "Showing September 2026, turned 3 times")),
                s("click:@Previous", "Back a month").check(C::text("#Ids::Value", "Showing August 2026, turned 4 times")),
            ],
            code_says(&[".visible_month(month)", ".on_month_change("]),
        ].concat());
    }

    /// Weeks from Sunday
    #[test]
    fn weeks_from_sunday() {
        play(Story::Calendar, [
            vec![s("click:Week from Sunday", "Start the weeks on Sunday").check(C::selected("Week from Sunday"))],
            code_says(&["Weekday::Sunday"]),
        ].concat());
    }
}

mod search_field {
    use super::*;

    #[test]
    fn a_required_searchbox_links_its_error_until_focus_leaves() {
        play(Story::SearchField, vec![
            s("click:#Arg::Required", "Require a search term in the form")
                .check(C::aria("searchbox \"Find a contact\"")).check(C::marked("Find a contact", "required"))
                .check(C::marked("Find a contact", "!invalid")).check(C::never_says("Find a contact", "described")),
            s("click:@Submit", "Submit an empty search")
                .check(C::focused("#Ids::Subject")).check(C::marked("Find a contact", "invalid"))
                .check(C::described_by("Find a contact", "text", "Enter a search term."))
                .check(C::text("#Ids::Group", "Submitted 0 times")),
            s("type:Devon", "Correct the search while the field is focused")
                .check(C::text("#Ids::Subject", "Devon")).check(C::marked("Find a contact", "!invalid"))
                .check(C::described_by("Find a contact", "text", "Enter a search term.")),
            s("key:Tab", "Leave the corrected field").check(C::focused("@Submit"))
                .check(C::never_says("Find a contact", "described")).check(C::hides("@Enter a search term.")),
            s("key:Enter", "Submit the corrected search").check(C::text("#Ids::Group", "Submitted 1 times")),
        ]);
    }

    /// RA useSearchField: the field is a search box with the value typed
    #[test]
    fn a_search_box_with_its_value() {
        play(Story::SearchField, vec![
            see("A search box named for what it finds").check(C::aria("searchbox \"Find a contact\"")),
            s("click:#Ids::Subject", "Focus it"),
            s("type:ada", "Type a name").check(C::text("#Ids::Subject", "ada")).check(C::aria("button \"Clear search\"")),
            s("key:Enter", "Enter searches").check(C::text("#Ids::Count", "Searched for: ada")),
        ]);
    }

    /// RA useSearchField: Escape empties the field and calls onClear;
    /// once empty, Escape does nothing more
    #[test]
    fn escape_empties_it_once() {
        play(Story::SearchField, vec![
            s("click:#Ids::Subject", "Focus it"),
            s("type:ada", "Type a name").check(C::text("#Ids::Subject", "ada")),
            s("key:Escape", "Escape empties it").check(C::caret("|")).check(C::text("#Ids::Subject", "Name or email")).check(C::text("#Ids::Value", "Cleared 1 times")).check(C::focused("#Ids::Subject")),
            s("key:Escape", "Empty, Escape does nothing more").check(C::text("#Ids::Value", "Cleared 1 times")),
        ]);
    }

    /// RA useSearchField: the clear button has a localized name, is not
    /// tabbable, and a press empties the field, gives it focus back and
    /// calls onClear
    #[test]
    fn the_clear_button() {
        play(Story::SearchField, vec![
            see("Empty, there is nothing to clear").check(C::hides("@Clear search")),
            s("click:#Ids::Subject", "Focus it"),
            s("type:grace", "Type a name").check(C::shows("@Clear search")),
            s("key:Tab", "Tab passes over the clear button").check(C::unfocused("#Ids::Subject")).check(C::unfocused("@Clear search")),
            s("click:@Clear search", "Press the clear button").check(C::text("#Ids::Subject", "Name or email")).check(C::focused("#Ids::Subject")).check(C::text("#Ids::Value", "Cleared 1 times")).check(C::hides("@Clear search")),
        ]);
    }

    /// RA SearchField: read-only: its text stays, and neither Escape nor a
    /// clear button empties it
    #[test]
    fn read_only() {
        play(Story::SearchField, [
            vec![
                s("click:#Ids::Subject", "Focus it"),
                s("type:ada", "Type a name"),
                s("click:#Arg::ReadOnly", "Make it read-only").check(C::checked("#Arg::ReadOnly", true)).check(C::hides("@Clear search")),
                s("click:#Ids::Subject", "Focus it again"),
                s("key:Escape", "Escape leaves the text").check(C::text("#Ids::Subject", "ada")).check(C::text("#Ids::Value", "Cleared 0 times")),
                s("type:x", "Typing changes nothing").check(C::text("#Ids::Subject", "ada")),
            ],
            code_says(&[".read_only()"]),
        ].concat());
    }
}

mod select {
    use super::*;

    #[test]
    fn disabling_a_clearable_multi_select_protects_the_selection() {
        play(Story::Select, vec![
            s("click:#Arg::PickMany", "Allow multiple choices"),
            s("click:#Arg::Clearable", "Show the clear button"),
            s("click:#Ids::Subject", "Open the options"),
            s("click:Go", "Choose Go"),
            s("click:Rust", "Add Rust").check(C::text("#Ids::Value", "Chosen: Go, Rust")),
            s("key:Escape", "Close the list"),
            s("click:#Arg::Disabled", "Disable the whole select").check(C::says("Clear", "disabled")),
            s("click:@Clear", "Try to clear the disabled field").check(C::text("#Ids::Value", "Chosen: Go, Rust"))
                .check(C::expanded("#Ids::Subject", false)),
            s("click:#Arg::Disabled", "Enable the select again"),
            s("click:@Clear", "Clear both choices").check(C::text("#Ids::Value", "Chosen: nothing")),
        ]);
    }

    #[test]
    fn an_isolated_select_exposes_its_trigger_and_list_and_restores_the_page() {
        play(Story::Select, vec![
            s("click:#Arg::IsolateAccessibility", "Enable accessibility isolation")
                .check(C::aria("button \"Language help\"")),
            s("click:#Ids::Subject", "Open the list and keep it and its trigger exposed")
                .check(C::aria("combobox \"Language\"")).check(C::aria("option \"Rust\""))
                .check(C::no_aria("button \"Language help\"")),
            s("key:Escape", "Dismiss the list and expose the page again")
                .check(C::no_aria("option \"Rust\"")).check(C::aria("button \"Language help\""))
                .check(C::focused("#Ids::Subject")),
        ]);
    }

    #[test]
    fn a_required_select_links_its_validation_message() {
        play(Story::Select, vec![
            s("click:#Arg::Required", "Require a choice").check(C::marked("#Ids::Subject", "required"))
                .check(C::marked("#Ids::Subject", "!invalid")).check(C::never_says("#Ids::Subject", "described")),
            s("click:@Submit", "Submit without a choice").check(C::focused("#Ids::Subject"))
                .check(C::marked("#Ids::Subject", "invalid")).check(C::described_by("#Ids::Subject", "text", "Choose one of these options."))
                .check(C::text("#Ids::Count", "Submitted 0 times")),
            s("click:#Ids::Subject", "Open the required select").check(C::expanded("#Ids::Subject", true)),
            s("click:Rust", "Choose a language and clear the error")
                .check(C::text("#Ids::Value", "Chosen: Rust")).check(C::marked("#Ids::Subject", "!invalid"))
                .check(C::never_says("#Ids::Subject", "described")).check(C::hides("@Choose one of these options.")),
        ]);
    }

    #[test]
    fn clearing_a_required_select_blocks_the_next_submit() {
        play(Story::Select, vec![
            s("click:#Arg::Required", "Require a choice").check(C::text("#Ids::Value", "Chosen: nothing")),
            s("click:#Ids::Subject", "Open the choices"),
            s("click:Rust", "Choose a language").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("click:@Submit", "Submit the chosen language").check(C::text("#Ids::Count", "Submitted 1 times")),
            s("click:@Clear", "Clear the choice from outside the select").check(C::text("#Ids::Value", "Chosen: nothing")),
            s("click:@Submit", "The now-empty select blocks submission")
                .check(C::text("#Ids::Count", "Submitted 1 times")).check(C::focused("#Ids::Subject"))
                .check(C::marked("#Ids::Subject", "invalid")),
        ]);
    }

    #[test]
    fn trigger_controls_the_mounted_listbox() {
        play(Story::Select, vec![
            see("Closed").check(C::never_says("Language", "controls")),
            s("click:#Ids::Subject", "Open").check(C::controls("Language", "listbox", "Language")),
            s("key:Escape", "Close").check(C::never_says("Language", "controls")),
        ]);
    }

    /// Open and choose
    #[test]
    fn open_and_choose() {
        play(Story::Select, vec![
            see("Nothing is chosen").check(C::text("#Ids::Value", "Chosen: nothing")).check(C::expanded("Language", false)),
            s("click:#Ids::Subject", "Open it").check(C::expanded("Language", true)).check(C::shows("Haskell")),
            s("click:Go", "Choose an option").check(C::text("#Ids::Value", "Chosen: Go")).check(C::expanded("Language", false)),
        ]);
    }

    /// Clear the choice
    #[test]
    fn clear_the_choice() {
        play(Story::Select, [
            vec![
                s("click:#Arg::Clearable", "Let it be cleared").check(C::checked("#Arg::Clearable", true)),
                s("click:#Ids::Subject", "Open it"),
                s("click:Rust", "Choose an option").check(C::text("#Ids::Value", "Chosen: Rust")),
                s("click:@Clear", "Clear it").check(C::text("#Ids::Value", "Chosen: nothing")),
            ],
            code_says(&[".clearable()"]),
        ].concat());
    }

    /// Type a letter to choose
    #[test]
    fn type_a_letter_to_choose() {
        play(Story::Select, vec![
            s("click:#Ids::Subject", "Open it"),
            s("click:Go", "Choose Go; the list closes, the select keeps the focus").check(C::text("#Ids::Value", "Chosen: Go")),
            s("key:h", "Closed, a letter chooses the option it starts").check(C::text("#Ids::Value", "Chosen: Haskell")).check(C::expanded("Language", false)),
            s("wait:1100", "A pause starts a new search"),
            s("key:r", "R: Rust").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("key:r", "R again: the next that starts with it").check(C::text("#Ids::Value", "Chosen: Ruby")),
            s("wait:1100", "A pause"),
            s("key:Enter", "Open it").check(C::expanded("Language", true)),
            s("key:p", "Open, a letter moves to the option it starts"),
            s("key:Enter", "Enter chooses it").check(C::text("#Ids::Value", "Chosen: Python")),
        ]);
    }

    /// Backspace clears it
    #[test]
    fn backspace_clears_it() {
        play(Story::Select, [
            vec![
                s("click:#Arg::Clearable", "Let it be cleared").check(C::checked("#Arg::Clearable", true)),
                s("click:#Ids::Subject", "Open it"),
                s("click:Rust", "Choose an option").check(C::text("#Ids::Value", "Chosen: Rust")),
                s("key:Backspace", "Backspace on the select clears it").check(C::text("#Ids::Value", "Chosen: nothing")),
                s("key:t", "A letter chooses again").check(C::text("#Ids::Value", "Chosen: TypeScript")),
                s("key:Delete", "And Delete clears it too").check(C::text("#Ids::Value", "Chosen: nothing")),
            ],
            code_says(&[".clearable()"]),
        ].concat());
    }

    /// Search the options
    #[test]
    fn search_the_options() {
        play(Story::Select, [
            vec![
                s("click:#Arg::Searchable", "Let it be searched").check(C::checked("#Arg::Searchable", true)),
                s("click:#Ids::Subject", "Open it").check(C::shows("Go")),
                s("type:has", "Type part of a name").check(C::shows("Haskell")).check(C::hides("Go")),
                s("key:Enter", "Choose the match").check(C::text("#Ids::Value", "Chosen: Haskell")),
            ],
            code_says(&[".searchable(true)"]),
        ].concat());
    }

    /// Disabled
    #[test]
    fn disabled() {
        play(Story::Select, vec![
            s("click:#Arg::Disabled", "Disable it").check(C::checked("#Arg::Disabled", true)),
            s("click:#Ids::Subject", "A press does nothing").check(C::expanded("Language", false)),
        ]);
    }

    /// RA useMenuTrigger: returns the proper aria-haspopup based on the
    /// menu's type (a select's trigger opens a listbox)
    #[test]
    fn the_trigger_says_it_opens_a_listbox() {
        play(Story::Select, vec![
            see("The trigger opens a listbox").check(C::popup("Language", "listbox")).check(C::expanded("Language", false)),
        ]);
    }

    /// RA Select typeahead: should move to the next matching item when the
    /// same letter is typed again after timeout
    #[test]
    fn the_same_letter_after_a_pause_goes_on() {
        play(Story::Select, vec![
            s("click:#Ids::Subject", "Open it"),
            s("key:Escape", "Close it; the trigger keeps the focus").check(C::expanded("Language", false)),
            s("key:r", "R chooses Rust").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("wait:1100", "A pause"),
            s("key:r", "R again goes on to Ruby").check(C::text("#Ids::Value", "Chosen: Ruby")),
            s("wait:1100", "A pause"),
            s("key:r", "And round to Rust").check(C::text("#Ids::Value", "Chosen: Rust")),
        ]);
    }

    /// RA Select typeahead: searches the next item that starts with the
    /// same letter, not the next item that starts with the same letter
    /// twice
    #[test]
    fn several_letters_search_together() {
        play(Story::Select, vec![
            s("click:#Ids::Subject", "Open it"),
            s("key:Escape", "Close it"),
            s("key:t", "T finds TypeScript").check(C::text("#Ids::Value", "Chosen: TypeScript")),
            s("wait:1100", "A pause"),
            s("key:r", "R finds Rust").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("key:u", "U straight after: \"ru\" is still Rust").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("key:b", "And B: \"rub\" finds Ruby").check(C::text("#Ids::Value", "Chosen: Ruby")),
        ]);
    }

    /// Down opens the list on the chosen option, Up on the last
    #[test]
    fn arrows_open_the_list() {
        play(Story::Select, vec![
            s("click:#Ids::Subject", "Open it"),
            s("key:Escape", "Close it"),
            s("key:Down", "Down opens it on the first option").check(C::expanded("Language", true)).check(C::focused("@Rust")),
            s("key:Escape", "Close it"),
            s("key:Up", "Up opens it on the last").check(C::expanded("Language", true)).check(C::focused("@TypeScript")),
            s("key:Enter", "Choose it").check(C::text("#Ids::Value", "Chosen: TypeScript")),
            s("key:Down", "Down opens it on the chosen one").check(C::active("TypeScript")),
        ]);
    }

    /// RA Select: should support multiple selection; should support
    /// deselection if multiple selection is enabled
    #[test]
    fn choose_several() {
        play(Story::Select, [
            vec![
                s("click:#Arg::PickMany", "Choose several").check(C::checked("#Arg::PickMany", true)),
                s("click:#Ids::Subject", "Open it"),
                s("click:Go", "Choose Go: the list stays open").check(C::text("#Ids::Value", "Chosen: Go")).check(C::expanded("Language", true)),
                s("click:Rust", "And Rust").check(C::text("#Ids::Value", "Chosen: Go, Rust")).check(C::aria("option \"Rust\" [selected]")),
                s("key:Space", "Space on Rust takes it out again").check(C::text("#Ids::Value", "Chosen: Go")).check(C::expanded("Language", true)),
                s("key:Escape", "Close it").check(C::expanded("Language", false)),
            ],
            code_says(&["Vec::<String>::new()"]),
        ].concat());
    }

    /// RA Select: should support empty state
    #[test]
    fn an_empty_select_when_allowed() {
        play(Story::Select, [
            vec![
                s("click:#Arg::Empty", "No options").check(C::checked("#Arg::Empty", true)),
                s("click:#Arg::AllowsEmpty", "Let it open empty").check(C::checked("#Arg::AllowsEmpty", true)),
                s("click:#Ids::Subject", "It opens and says so").check(C::expanded("#Ids::Subject", true)).check(C::shows("No options")),
                s("key:Escape", "Escape closes it").check(C::expanded("#Ids::Subject", false)),
            ],
            code_says(&[".allows_empty()"]),
        ].concat());
    }

    /// RA Select: shouldn't allow the user to open the select if there
    /// are no items
    #[test]
    fn no_options_no_list() {
        play(Story::Select, vec![
            s("click:#Arg::Empty", "No options").check(C::checked("#Arg::Empty", true)),
            s("click:#Ids::Subject", "A press does not open it").check(C::expanded("#Ids::Subject", false)).check(C::hides("No options")),
            s("key:Down", "Nor does an arrow").check(C::expanded("#Ids::Subject", false)),
            s("key:Enter", "Nor Enter").check(C::expanded("#Ids::Subject", false)),
        ]);
    }

    /// RA Select: should stay open on selecting an option if
    /// shouldCloseOnSelect is false and single selection mode
    #[test]
    fn one_choice_kept_open() {
        play(Story::Select, [
            vec![
                s("click:keeps it open", "Keep it open on a choice"),
                s("click:#Ids::Subject", "Open it"),
                s("click:Go", "Choose Go: the list stays").check(C::text("#Ids::Value", "Chosen: Go")).check(C::expanded("#Ids::Subject", true)),
                s("click:Rust", "Rust replaces it").check(C::text("#Ids::Value", "Chosen: Rust")).check(C::expanded("#Ids::Subject", true)),
                s("key:Escape", "Escape closes it").check(C::expanded("#Ids::Subject", false)),
            ],
            code_says(&[".close_on_select(false)"]),
        ].concat());
    }

    /// RA Select: should close on selecting an option if
    /// shouldCloseOnSelect is true and multiple selection mode
    #[test]
    fn several_choices_closing() {
        play(Story::Select, [
            vec![
                s("click:#Arg::PickMany", "Choose several"),
                s("click:closes it", "But close on a choice"),
                s("click:#Ids::Subject", "Open it"),
                s("click:Go", "Choose Go: the list closes").check(C::text("#Ids::Value", "Chosen: Go")).check(C::expanded("#Ids::Subject", false)),
                s("click:#Ids::Subject", "Open it again"),
                s("click:Rust", "Rust joins it and it closes").check(C::text("#Ids::Value", "Chosen: Go, Rust")).check(C::expanded("#Ids::Subject", false)),
            ],
            code_says(&[".close_on_select(true)"]),
        ].concat());
    }

    /// RA Select: should support repeat keydown events when holding an
    /// arrow key (closed, Right moves the choice on each time)
    #[test]
    fn arrows_choose_while_closed() {
        play(Story::Select, vec![
            s("click:#Ids::Subject", "Open it"),
            s("key:Escape", "Close it; the trigger keeps the focus").check(C::focused("#Ids::Subject")),
            s("key:Right", "Right takes the first").check(C::text("#Ids::Value", "Chosen: Rust")).check(C::expanded("#Ids::Subject", false)),
            s("key:Right", "Held, it goes on").check(C::text("#Ids::Value", "Chosen: Ruby")),
            s("key:Right", "And on").check(C::text("#Ids::Value", "Chosen: Python")),
            s("key:Left", "Left goes back").check(C::text("#Ids::Value", "Chosen: Ruby")).check(C::expanded("#Ids::Subject", false)),
        ]);
    }

    /// RA Select: should support autoFocus
    #[test]
    fn focus_on_show() {
        play(Story::Select, [
            vec![
                s("click:#Arg::AutoFocus", "Focus the select as it shows").check(C::focused("#Ids::Subject")),
            ],
            code_says(&[".auto_focus()"]),
        ].concat());
    }

    /// RA Select: should show the focus ring on the trigger when clicking
    /// the label
    #[test]
    fn a_press_on_the_label() {
        play(Story::Select, vec![
            s("click:text=Language", "Press the label").check(C::focused("#Ids::Subject")).check(C::expanded("#Ids::Subject", false)),
            see("The trigger shows its ring").check(C::painted("#Ids::Subject", craft_ui::theme::ColorToken::Ring)),
        ]);
    }

    /// RA Select: range selection in multiple selection mode: should
    /// select a range with shift+click
    #[test]
    fn shift_press_takes_a_run() {
        play(Story::Select, vec![
            s("click:#Arg::PickMany", "Choose several"),
            s("click:#Ids::Subject", "Open it"),
            s("click:Rust", "Choose Rust").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("shift-click:Go", "Shift and Go takes those between").check(C::text("#Ids::Value", "Chosen: Rust, Ruby, Python, Go")).check(C::aria("option \"Python\" [selected]")),
        ]);
    }

    /// RA Select: range selection in multiple selection mode: should
    /// extend the selection with shift+ArrowDown
    #[test]
    fn shift_down_extends() {
        play(Story::Select, vec![
            s("click:#Arg::PickMany", "Choose several"),
            s("click:#Ids::Subject", "Open it"),
            s("click:Rust", "Choose Rust").check(C::text("#Ids::Value", "Chosen: Rust")),
            s("key:shift-Down", "Shift+Down adds Ruby").check(C::text("#Ids::Value", "Chosen: Rust, Ruby")),
            s("key:shift-Down", "And Python").check(C::text("#Ids::Value", "Chosen: Rust, Ruby, Python")).check(C::aria("option \"Go\"")),
        ]);
    }
}

mod number_input {
    use super::*;

    #[test]
    fn an_empty_number_field_shows_its_placeholder() {
        play(Story::NumberInput, vec![
            s("click:#Ids::Subject", "Focus the numeric editor"),
            s("key:shift-Home", "Select the existing value"),
            s("key:Backspace", "Remove the selected number").check(C::text("#Ids::Value", "Chosen: nothing")),
            s("key:Tab", "Leave the field empty").check(C::text("#Ids::Subject", "Amount")),
        ]);
    }

    #[test]
    fn keyboard_focus_shows_the_number_field_focus_ring() {
        play(Story::NumberInput, vec![
            s("click:@Amount", "The pointer focuses the field").check(C::focused("@Amount")).check(C::ring("@Amount", false)),
            s("key:Tab", "Leave the field").check(C::unfocused("@Amount")),
            s("key:shift-Tab", "Tab back into the field").check(C::focused("@Amount")).check(C::ring("@Amount", true)),
        ]);
    }

    /// Type a number
    #[test]
    fn type_a_number() {
        play(Story::NumberInput, vec![
            see("It shows its value the region's way").check(C::text("#Ids::Value", "Chosen: 12.5")).check(C::shows("12.50")),
            s("click:@Amount", "Put the caret in it"),
            s("key:shift-Home", "Select what it holds"),
            s("type:42", "Type a number").check(C::text("#Ids::Value", "Chosen: 42")),
            s("key:Tab", "Leave it").check(C::shows("42.00")),
        ]);
    }

    /// Letters are not numbers
    #[test]
    fn letters_are_not_numbers() {
        play(Story::NumberInput, vec![
            s("click:@Amount", "Put the caret in it"),
            s("key:shift-Home", "Select what it holds"),
            s("type:7", "Replace the number").check(C::text("#Ids::Value", "Chosen: 7")),
            s("type:x", "Reject a letter without changing the draft").check(C::text("#Ids::Value", "Chosen: 7")),
            s("type:2", "Continue entering digits").check(C::text("#Ids::Value", "Chosen: 72")),
        ]);
    }
    #[test]
    fn spinbutton_keys_and_bounds() {
        play(Story::NumberInput, vec![
            s("click:#Arg::Step", "Enable step controls").check(C::aria("spinbutton \"Amount\"")).check(C::says("Amount", "range 0..100")),
            s("click:@Amount", "Focus the editor"),
            s("key:Up", "Increment by half").check(C::text("#Ids::Value", "Chosen: 13")),
            s("key-repeat:Up", "A held arrow increments again").check(C::text("#Ids::Value", "Chosen: 13.5")),
            s("key:Down", "Decrement by half").check(C::text("#Ids::Value", "Chosen: 13")),
            s("key:Home", "Go to the minimum").check(C::text("#Ids::Value", "Chosen: 0")),
            s("key:End", "Go to the maximum").check(C::text("#Ids::Value", "Chosen: 100")),
            s("key:PageDown", "Decrement by ten steps").check(C::text("#Ids::Value", "Chosen: 95")),
            s("key:PageUp", "Increment by ten steps").check(C::text("#Ids::Value", "Chosen: 100")),
        ]);
    }

    #[test]
    fn read_only_and_invalid() {
        play(Story::NumberInput, vec![
            s("click:#Arg::ReadOnly", "Read only").check(C::says("Amount", "read only")),
            s("click:@Amount", "The field remains focusable"),
            s("type:4", "Editing is suppressed").check(C::text("#Ids::Value", "Chosen: 12.5")),
            s("click:#Arg::Invalid", "Show the validation state").check(C::says("Amount", "invalid")).check(C::described("Amount", "Enter a valid value.")),
            s("click:@Amount", "Re-enter the field without changing it"),
            s("key:Tab", "Blur without changes").check(C::says("Amount", "invalid")).check(C::described("Amount", "Enter a valid value.")),
            s("click:#Arg::Disabled", "Disable the field").check(C::says("Amount", "disabled")).check(C::never_says("Amount", "tab stop")),
        ]);
    }

    #[test]
    fn disabling_grouping_rejects_group_marks() {
        play(Story::NumberInput, vec![
            s("click:#Arg::Multiple", "Turn digit grouping off"),
            s("click:@Amount", "Focus the number"),
            s("key:shift-Home", "Select its value"),
            s("type:1234", "Enter a large number").check(C::text("#Ids::Value", "Chosen: 1234")),
            s("type:,", "Reject a grouping mark").check(C::text("#Ids::Value", "Chosen: 1234")),
            s("key:Tab", "Blur shows ungrouped digits").check(C::shows("1234.00")),
        ]);
    }
    // The gallery always names its controls. Exercise the negative audit
    // case on the raw component in isolation, on the same two screen sizes.
    #[test]
    fn standalone_number_input_reports_the_missing_label_and_accepts_digits() {
        use craft_ui::{prelude::*, rx::components::NumberInput, script::Script};

        #[name(Id)]
        enum Ids { Subject, Value }

        for (size, width, height) in SIZES {
            craft_ui::trace::section(0, size);
            let mut app = Harness::rx(width, height, fixture_page(Story::NumberInput, |cx| {
                let value = cx.input(None::<f64>);
                column()
                    .child(NumberInput::new(value).id(Ids::Subject))
                    .child(text(move |cx| Text::data(match cx[value] {
                        Some(n) => format!("Chosen: {n}"),
                        None => String::from("Chosen: nothing"),
                    })).id(Ids::Value))
                    .into()
            }));
            let script = Script::new("Unconfigured number input", vec![
                see("Mount a number field with no options")
                    .check(C::aria_tree("- textbox")).check(C::flagged("label", true))
                    .check(C::text("#Ids::Value", "Chosen: nothing")),
                s("click:#Ids::Subject", "Focus the default editor"),
                s("type:12", "The textbox accepts and reports a numeric edit")
                    .check(C::caret("12|")).check(C::text("#Ids::Value", "Chosen: 12")),
            ]);
            let result = app.play(&script);
            assert!(result.is_ok(), "{result:?}");
        }
    }

    #[test]
    fn the_unconfigured_number_field_exposes_an_empty_editable_textbox() {
        play(Story::NumberInput, vec![
            s("click:Empty field", "Mount an empty number field named Amount")
                .check(C::aria_tree("- textbox \"Amount\"")).check(C::flagged("label", false))
                .check(C::text("#Ids::Value", "Chosen: nothing")),
            s("click:#Ids::Subject", "Focus the default editor"),
            s("type:12", "The textbox accepts and reports a numeric edit")
                .check(C::caret("12|")).check(C::text("#Ids::Value", "Chosen: 12")),
        ]);
    }

    #[test]
    fn accessible_stepper_actions_change_the_value_once_each() {
        play(Story::NumberInput, vec![
            s("click:#Arg::Step", "Enable the accessible step controls")
                .check(C::says("Amount", "role description Number field")).check(C::value("Amount", 12.5)),
            s("a11y-activate:@Increase", "Activate increment without a pointer")
                .check(C::value("Amount", 13.0)).check(C::text("#Ids::Value", "Chosen: 13")),
            s("a11y-activate:@Decrease", "Activate decrement without a pointer")
                .check(C::value("Amount", 12.5)).check(C::text("#Ids::Value", "Chosen: 12.5")),
        ]);
    }

    #[test]
    fn a_held_stepper_stops_when_its_button_becomes_disabled() {
        play(Story::NumberInput, vec![
            s("click:#Arg::Step", "Enable the step controls"),
            s("a11y-focus:@Amount", "Focus the numeric editor"),
            s("key:Home", "Reach the minimum"),
            s("key:Up", "Move one step above the minimum").check(C::value("Amount", 0.5)),
            s("press:@Decrease", "Hold the decrease button"),
            s("wait:401", "The first long press reaches the minimum")
                .check(C::value("Amount", 0.0)).check(C::says("Decrease", "disabled")),
            s("wait:1000", "Any scheduled repeat leaves the disabled control alone").check(C::value("Amount", 0.0)),
            s("release", "Release the disabled decrease button").check(C::value("Amount", 0.0)),
        ]);
    }

    #[test]
    fn negative_spinbutton_values_use_a_spoken_minus_sign() {
        play(Story::NumberInput, vec![
            s("click:Spoken units", "Give accessible numeric values a unit")
                .check(C::value("Amount", -2.0)).check(C::says("Amount", r#"value text "−2 items""#)),
            s("a11y-focus:@Amount", "Focus the spin button"),
            s("key:Down", "Announce the next negative number with a real minus sign")
                .check(C::value("Amount", -3.0)).check(C::says("Amount", r#"value text "−3 items""#))
                .check(C::announced("−3 items")),
        ]);
    }

    #[test]
    fn formatted_spinbutton_value_changes_are_announced_only_while_focused() {
        play(Story::NumberInput, vec![
            s("click:Spoken units", "Use a custom accessible value"),
            s("click:@Set to 2", "Set the value from another control")
                .check(C::says("Amount", r#"value text "2 items""#)),
            s("a11y-focus:@Amount", "Focus the spin button"),
            s("key:Up", "Announce the changed formatted value")
                .check(C::says("Amount", r#"value text "3 items""#)).check(C::announced("3 items")),
            s("key:Tab", "Leave the editable spin button").check(C::unfocused("@Amount")),
            s("click:@Set to 2", "Update the accessible value again while the editor stays unfocused")
                .check(C::says("Amount", r#"value text "2 items""#)).check(C::unfocused("@Amount")),
        ]);
    }

    #[test]
    fn focus_and_blur_preserve_the_region_digits_and_increment() {
        for (locale, display) in [
            ("click:Sindhi", "١٬٢٣٤.٥٠"),
            ("click:Urdu with Arabic digits", "١٬٢٣٤٫٥٠"),
            ("click:Punjabi with Arabic digits", "١٬٢٣٤٫٥٠"),
        ] {
            play(Story::NumberInput, vec![
                s("click:Localized digits", "Use the regional number formatter and step controls"),
                s(locale, "Display the number in the formatting region's digits").check(C::text("@Amount", display)),
                s("a11y-focus:@Amount", "Enter the numeric editor"),
                s("key:Tab", "Leave the editor for its own stepper button")
                    .check(C::text("@Amount", display)).check(C::text("#Ids::Value", "Chosen: 1234.5")),
                s("click:@Increase", "Increment the unchanged decimal by one tenth")
                    .check(C::text("#Ids::Value", "Chosen: 1234.6")),
            ]);
        }
    }

    #[test]
    fn german_ungrouped_fields_reject_typed_grouping_and_accept_grouped_paste() {
        play(Story::NumberInput, vec![
            s("click:German (Germany)", "Use German number separators"),
            s("click:#Arg::Multiple", "Turn digit grouping off"),
            s("click:0", "Show an integer without trailing decimal digits"),
            s("a11y-focus:@Amount", "Enter the number field"),
            s("key:ctrl-a", "Replace the old value"),
            s("type:102", "Type the first digits"),
            s("type:.", "Ignore a typed German grouping mark").check(C::caret("102|")),
            s("type:4", "Continue entering digits").check(C::caret("1024|")),
            s("key:ctrl-a", "Select the number"),
            s("paste:102.4", "Strip grouping from a paste").check(C::caret("1024|")),
            s("key:Tab", "Display the ungrouped integer").check(C::text("@Amount", "1024")),
            s("a11y-focus:@Amount", "Return to the number field"),
            s("key:ctrl-a", "Replace the number again"),
            s("paste:1.024", "Accept standard German grouping on paste").check(C::caret("1024|")),
            s("key:Tab", "Keep the ungrouped display").check(C::text("@Amount", "1024")),
        ]);
    }

    #[test]
    fn paste_with_wrong_region_separators_keeps_the_number_and_its_digits() {
        for (locale, paste, display) in [
            ("click:Sindhi", "paste:١,٢٣٤", "٤٢"),
            ("click:Sindhi", "paste:١،٢٣٤", "٤٢"),
            ("click:Punjabi with Arabic digits", "paste:١,٢٣٤،٥", "٤٢"),
            ("click:Urdu with Arabic digits", "paste:١.٢٣٤،٥", "٤٢"),
            ("click:Urdu with Arabic digits", "paste:١.٥", "٤٢"),
            ("click:French (France)", "paste:1.000", "42"),
            ("click:Persian (Iran)", "paste:۱.۲۳۴", "۴۲"),
        ] {
            play(Story::NumberInput, vec![
                s("click:Localized digits", "Use the region's number format"),
                s("click:0", "Show an integer"),
                s(locale, "Set the formatting region"),
                s("click:@Set to 42", "Start at forty-two").check(C::text("@Amount", display)),
                s("a11y-focus:@Amount", "Enter the editor"),
                s("key:ctrl-a", "Select the prior value"),
                s(paste, "Reject the pasted non-native punctuation").check(C::text("@Amount", display)),
                s("key:Tab", "Blur without changing the numeric value or its digits")
                    .check(C::text("#Ids::Value", "Chosen: 42")).check(C::text("@Amount", display)),
            ]);
        }
    }

    #[test]
    fn partial_separators_restore_a_percent_unit_without_writing_a_value() {
        for (input, draft) in [("type:.", ".|"), ("type:,", ",|")] {
            play(Story::NumberInput, vec![
                s("click:Percent unit", "Render an integer with a percent unit").check(C::text("@Amount", "1%")),
                s("a11y-focus:@Amount", "Focus the editor"),
                s("key:ctrl-a", "Replace its previous value"),
                s("key:Backspace", "Clear the draft"),
                s(input, "A lone separator remains a temporary draft").check(C::caret(draft)),
                s("key:Tab", "Restore the actual integer and its unit on blur")
                    .check(C::text("@Amount", "1%")).check(C::text("#Ids::Value", "Chosen: 1")),
            ]);
        }
    }

    #[test]
    fn a_lone_percentage_decimal_commits_zero_in_the_same_region() {
        play(Story::NumberInput, vec![
            s("click:Percentage", "Render a fraction as a percentage").check(C::text("@Amount", "5%")),
            s("a11y-focus:@Amount", "Enter the percentage editor"),
            s("key:ctrl-a", "Replace the previous value"),
            s("key:Backspace", "Clear the draft"),
            s("type:.", "A lone decimal mark remains editable").check(C::caret(".|")),
            s("key:Tab", "Commit zero percent on blur")
                .check(C::text("@Amount", "0%")).check(C::text("#Ids::Value", "Chosen: 0")),
        ]);
    }

    #[test]
    fn pasted_grouping_and_decimals_follow_the_locale_through_a_currency_change() {
        play(Story::NumberInput, vec![
            s("click:Localized digits", "Start in the regular decimal format"),
            s("click:0", "Show an integer"),
            s("click:@Set to 1,024", "Use one thousand and twenty-four as the previous value"),
            s("a11y-focus:@Amount", "Enter the editor"),
            s("key:ctrl-a", "Select the previous value"),
            s("paste:3.000.000,25", "Reject punctuation that is not a valid regional number"),
            s("key:Enter", "Continue to show the previous number").check(C::text("@Amount", "1,024")),
            s("key:ctrl-a", "Select the number"),
            s("paste:3 000 000,25", "Interpret spaces and the comma as grouping marks"),
            s("key:Enter", "Show the regional grouping").check(C::text("@Amount", "300,000,025")),
            s("click:Currency", "Format the same number as dollars"),
            s("a11y-focus:@Amount", "Enter the currency editor"),
            s("key:ctrl-a", "Replace the existing currency value"),
            s("paste:3 000 000,256789", "Accept grouped digits and restore the currency format")
                .check(C::text("@Amount", "$3,000,000,256,789.00")),
            s("key:ctrl-a", "Replace the currency value"),
            s("paste:1,000", "Use the region's interpretation of a grouping mark")
                .check(C::text("@Amount", "$1,000.00")),
            s("key:ctrl-a", "Replace it with the same digits and a decimal mark"),
            s("paste:1.000", "Use the region's interpretation of a decimal mark")
                .check(C::text("@Amount", "$1.00")),
        ]);
    }

    #[test]
    fn arabic_units_format_the_singular_and_dual_when_the_field_steps() {
        play(Story::NumberInput, vec![
            s("click:Arabic days", "Use Arabic plural categories for a day count"),
            s("a11y-focus:@Amount", "Enter the numeric editor"),
            s("key:Up", "The first step uses the singular unit").check(C::text("@Amount", "يوم"))
                .check(C::text("#Ids::Value", "Chosen: 1")),
            s("key:Up", "The second step uses the dual unit").check(C::text("@Amount", "يومان"))
                .check(C::text("#Ids::Value", "Chosen: 2")),
        ]);
    }

    #[test]
    fn a_pasted_currency_is_formatted_announced_and_committed() {
        play(Story::NumberInput, vec![
            s("click:Currency", "Use a currency field"),
            s("click:@Set to 200", "Start at two hundred dollars"),
            s("a11y-focus:@Amount", "Enter the currency editor"),
            s("key:ctrl-a", "Select the formatted dollar amount"),
            s("key:Backspace", "Clear the current draft"),
            s("paste:1,024", "Format and announce the pasted amount while focus stays put")
                .check(C::text("@Amount", "$1,024.00")).check(C::announced("$1,024.00"))
                .check(C::text("#Ids::Value", "Chosen: 1024")),
        ]);
    }

    #[test]
    fn validation_keeps_off_step_numbers_and_requires_a_value_on_submit() {
        let mut steps = vec![
            s("click:Range validation", "Keep an out-of-range draft and validate it on commit")
                .check(C::says("Amount", "required")).check(C::never_says("Amount", "invalid")),
        ];
        for (input, display, invalid) in [
            ("type:1024", "1,024", true), ("type:30", "30", false),
            ("type:2", "2", true), ("type:31", "31", true),
            ("key:Backspace", "Amount", true), ("type:30", "30", false),
        ] {
            steps.push(s("a11y-focus:@Amount", "Enter the editor"));
            steps.push(s("key:ctrl-a", "Replace the existing value"));
            steps.push(s(input, "Edit the number"));
            let blur = s("key:Tab", "Preserve the entry and validate it").check(C::text("@Amount", display));
            steps.push(if invalid {
                blur.check(C::says("Amount", "invalid")).check(C::described("Amount", "Enter a number in the allowed range and step."))
            } else { blur.check(C::never_says("Amount", "invalid")) });
            if invalid {
                steps.push(s("click:@Submit", "Return focus to the invalid editor without submitting")
                    .check(C::focused("@Amount")).check(C::text("#Ids::Count", "Submitted 0 times")));
            }
        }
        steps.push(s("click:@Submit", "Submit the valid value").check(C::text("#Ids::Count", "Submitted 1 times")));
        play(Story::NumberInput, steps);
    }

}

mod otp_input {
    use super::*;

    /// Type the digits
    #[test]
    fn type_the_digits() {
        play(Story::OtpInput, vec![
            s("click:#Ids::Subject", "Focus it"),
            s("type:12", "Type two digits").check(C::text("#Ids::Value", "Chosen: 12")),
            s("key:Backspace", "Take one back").check(C::text("#Ids::Value", "Chosen: 1")),
            s("type:a345", "A letter is dropped, and it stops at four").check(C::text("#Ids::Value", "Chosen: 1345")),
        ]);
    }

    /// Masked
    #[test]
    fn masked() {
        play(Story::OtpInput, [
            vec![
                s("click:#Arg::Masked", "Hide the digits").check(C::checked("#Arg::Masked", true)),
                s("click:#Ids::Subject", "Focus it"),
                s("type:9", "Type a digit").check(C::text("#Ids::Value", "Chosen: 9")).check(C::shows("•")),
            ],
            code_says(&[".masked()"]),
        ].concat());
    }
}

mod time_field {
    use super::*;

    #[test]
    fn zero_padded_hours_survive_period_and_clock_changes() {
        play(Story::TimeField, vec![
            s("click:12-hour", "Show the period segment"),
            s("click:@Hour", "Focus the hour"),
            s("type:0130p", "Enter half past one in the afternoon")
                .check(C::value("Hour", 1.0)).check(C::text("#Ids::Value", "Chosen: 13:30:00")),
            s("click:24-hour", "Show the same time on a 24-hour clock").check(C::value("Hour", 13.0)),
            s("click:12-hour", "Restore the period segment"),
            s("click:@Hour", "Replace the hour and minutes"),
            s("type:0205a", "Enter five past two in the morning")
                .check(C::text("#Ids::Value", "Chosen: 02:05:00")),
        ]);
    }

    #[test]
    fn spanish_periods_follow_midnight_noon_and_typed_initials() {
        // Check the Spanish abbreviations before the locale-specific
        // space in “a. m.” and “p. m.”, distinguishing both from AM/PM.
        const MORNING: &str = "value text \"a.";
        const AFTERNOON: &str = "value text \"p.";
        play(Story::TimeField, vec![
            s("click:Spanish (Spain)", "Use Spanish time markers").check(C::selected("Spanish (Spain)")),
            s("click:12-hour", "Show the period segment"),
            s("click:@Set midnight", "Start in the morning").check(C::says("AM or PM", MORNING)),
            s("click:@AM or PM", "Focus the period segment"),
            s("type:p", "Switch to the Spanish afternoon period")
                .check(C::says("AM or PM", AFTERNOON)).check(C::text("#Ids::Value", "Chosen: 12:00:00")),
            s("type:a", "Return to the Spanish morning period")
                .check(C::says("AM or PM", MORNING)).check(C::text("#Ids::Value", "Chosen: 00:00:00")),
        ]);
    }

    #[test]
    fn system_language_changes_direction_in_the_mounted_time_field() {
        play(Story::TimeField, vec![
            s("click:System language preview", "Open the live system-language preview")
                .check(C::text("#Ids::Group", "en-US ltr")),
            s("click:@Use Hebrew as the system language", "Update the host to a right-to-left language")
                .check(C::text("#Ids::Group", "he-IL rtl")),
            s("click:@Use Portuguese as the system language", "Return to a left-to-right language")
                .check(C::text("#Ids::Group", "pt-PT ltr")),
        ]);
    }

    #[test]
    fn a_time_field_with_an_explicit_locale_survives_system_language_changes() {
        play(Story::TimeField, vec![
            s("click:System language preview", "Expose a time field with an explicit French locale")
                .check(C::text("#Ids::Inner", "fr-FR ltr")).check(C::aria("group \"Heure locale\"")),
            s("click:@Use Hebrew as the system language", "The inherited field follows the host and the French field stays left to right")
                .check(C::text("#Ids::Group", "he-IL rtl")).check(C::text("#Ids::Inner", "fr-FR ltr"))
                .check(C::aria("group \"Heure locale\"")),
            s("click:@Use Portuguese as the system language", "The French field retains its locale and translated label")
                .check(C::text("#Ids::Group", "pt-PT ltr")).check(C::text("#Ids::Inner", "fr-FR ltr"))
                .check(C::aria("group \"Heure locale\"")),
        ]);
    }

    #[test]
    fn typed_day_periods_follow_the_fields_region() {
        const AM: &str = "value text \"AM\"";
        const PM: &str = "value text \"PM\"";
        const JAPANESE_AM: &str = "value text \"午前\"";
        for (locale, am, pm_key, pm, noon, am_key) in [
            ("click:French (France)", AM, "type:p", PM, "Chosen: 12:00:00", "type:a"),
            ("click:German (Germany)", AM, "type:p", PM, "Chosen: 12:00:00", "type:a"),
            ("click:Arabic (Egypt)", "value text \"ص\"", "type:م", "value text \"م\"", "Chosen: 12:00:00", "type:ص"),
            ("click:Chinese (Taiwan)", "value text \"上午\"", "type:下", "value text \"下午\"", "Chosen: 12:00:00", "type:上"),
            ("click:Japanese (Japan)", JAPANESE_AM, "type:p", JAPANESE_AM, "Chosen: 00:00:00", "type:午"),
        ] {
            play(Story::TimeField, vec![
                s(locale, "Choose a region for the time field"),
                s("click:12-hour", "Show a day-period segment"),
                s("click:@Set midnight", "Start with the locale's morning period").check(C::says("AM or PM", am)),
                s("click:@AM or PM", "Focus the day-period segment"),
                s(pm_key, "Type into the period and check its displayed marker and time")
                    .check(C::says("AM or PM", pm)).check(C::text("#Ids::Value", noon)),
                s(am_key, "Type the first character of the locale's morning marker")
                    .check(C::says("AM or PM", am)).check(C::text("#Ids::Value", "Chosen: 00:00:00")),
            ]);
        }
    }

    #[test]
    fn a_shared_korean_day_period_initial_selects_the_morning() {
        play(Story::TimeField, vec![
            s("click:Korean (South Korea)", "Use Korean day periods"),
            s("click:12-hour", "Show the period"),
            s("click:@Set midnight", "Start at midnight").check(C::says("AM or PM", "value text \"오전\"")),
            s("click:@AM or PM", "Focus the day period"),
            s("key:Up", "Step to the afternoon").check(C::says("AM or PM", "value text \"오후\"")),
            s("type:오", "The shared initial matches the morning period first")
                .check(C::says("AM or PM", "value text \"오전\"")).check(C::text("#Ids::Value", "Chosen: 00:00:00")),
        ]);
    }

    /// Type a time
    #[test]
    fn type_a_time() {
        play(Story::TimeField, vec![
            see("No time yet").check(C::text("#Ids::Value", "Chosen: nothing")),
            s("click:@Hour", "Go to the hours").check(C::focused("@Hour")),
            s("type:1430", "Type the hours and minutes").check(C::text("#Ids::Value", "Chosen: 14:30:00")),
            s("key:Up", "Step the minutes up").check(C::text("#Ids::Value", "Chosen: 14:31:00")),
        ]);
    }

    /// Seconds
    #[test]
    fn seconds() {
        play(Story::TimeField, [
            vec![
                s("click:Seconds", "Show the seconds").check(C::selected("Seconds")),
                s("click:@Hour", "Go to the hours"),
                s("type:0915", "Type the hours and minutes").check(C::focused("@Second")),
                s("type:45", "And the seconds").check(C::text("#Ids::Value", "Chosen: 09:15:45")),
            ],
            code_says(&["TimePrecision::Second"]),
        ].concat());
    }
    #[test]
    fn segment_spinbutton_keys() {
        play(Story::TimeField, vec![
            s("click:@Hour", "Focus the hour"),
            s("key:End", "Go to 23").check(C::says("Hour", "value text \"23\"")),
            s("key:PageDown", "Step down when a page step is absent").check(C::says("Hour", "value text \"22\"")).check(C::announced("22")),
            s("key:PageUp", "Step up").check(C::says("Hour", "value text \"23\"")),
            s("key:Home", "Go to 00").check(C::says("Hour", "value text \"0\"")),
        ]);
    }

    #[test]
    fn required_invalid_read_only_disabled_segments() {
        play(Story::TimeField, vec![
            s("click:#Arg::Required", "Required segments").check(C::says("Hour", "required")).check(C::says("Minute", "required")),
            s("click:#Arg::Invalid", "Invalid segments").check(C::says("Hour", "invalid")).check(C::described("Hour", "Enter a valid value.")),
            s("click:#Arg::ReadOnly", "Read only").check(C::says("Hour", "read only")).check(C::says("Minute", "read only")),
            s("click:@Hour", "The segment remains focusable"),
            s("key:Up", "No editing").check(C::text("#Ids::Value", "Chosen: nothing")),
            s("click:#Arg::Disabled", "Disable the field").check(C::says("Hour", "disabled")).check(C::never_says("Hour", "tab stop")),
            s("click:@Hour", "Pointer cannot focus a disabled segment").check(C::unfocused("@Hour")).check(C::text("#Ids::Value", "Chosen: nothing")),
        ]);
    }

}

mod date_field {
    use super::*;

    #[test]
    fn date_segments_keep_local_time_across_an_offset_change() {
        play(Story::DateField, vec![
            s("click:Month across a clock change", "Set a Lisbon appointment before the autumn change")
                .check(C::text("#Ids::Value", "2026-10-14T09:44:00+01:00[Europe/Lisbon]")),
            s("click:@Month", "Select the month segment").check(C::focused("@Month")),
            s("key:Up", "Move from October into November"),
            s("click:@Keep departure", "Keep the resulting month and wall-clock time")
                .check(C::text("#Ids::Value", "2026-11-14T09:44:00+00:00[Europe/Lisbon]")),
            s("click:Day across a clock change", "Set another Lisbon appointment the day before the change")
                .check(C::text("#Ids::Value", "2026-10-24T09:33:00+01:00[Europe/Lisbon]")),
            s("click:@Day", "Select the day segment").check(C::focused("@Day")),
            s("key:Up", "Move the appointment to the following day"),
            s("click:@Keep departure", "Keep the resulting day and wall-clock time")
                .check(C::text("#Ids::Value", "2026-10-25T09:33:00+00:00[Europe/Lisbon]")),
        ]);
    }


    #[test]
    fn a_date_field_shows_keyboard_focus_on_its_group_and_segment() {
        play(Story::DateField, vec![
            see("The untouched field draws no focus outlines").check(C::outline("#Ids::Subject", false)).check(C::outline("@Month", false)),
            s("click:@Set example date", "Start on the preceding control"),
            s("key:Tab", "Move to the month with keyboard focus")
                .check(C::focused("@Month")).check(C::outline("@Month", true)).check(C::outline("#Ids::Subject", true)),
            s("key:shift-Tab", "Return to the preceding control")
                .check(C::outline("@Month", false)).check(C::outline("#Ids::Subject", false)),
        ]);
    }

    #[test]
    fn a_disabled_date_field_marks_all_segments_and_skips_focus() {
        play(Story::DateField, vec![
            s("click:#Arg::Disabled", "Disable the segmented date field").check(C::says("Birth date", "disabled"))
                .check(C::says("Month", "disabled")).check(C::says("Day", "disabled")).check(C::says("Year", "disabled"))
                .check(C::marked("Month", "!readonly")).check(C::marked("Day", "!readonly")).check(C::marked("Year", "!readonly")),
            s("click:@Set example date", "Start before the disabled field"),
            s("key:Tab", "Skip the field and its segments").check(C::focused("@Submit")),
        ]);
    }

    #[test]
    fn a_disabled_read_only_date_field_exposes_both_states() {
        play(Story::DateField, vec![
            s("click:#Arg::ReadOnly", "Mark the field read-only"),
            s("click:#Arg::Disabled", "Disable it as well").check(C::says("Birth date", "disabled"))
                .check(C::marked("Birth date", "readonly")).check(C::says("Month", "disabled")).check(C::marked("Month", "readonly"))
                .check(C::says("Day", "disabled")).check(C::marked("Day", "readonly"))
                .check(C::says("Year", "disabled")).check(C::marked("Year", "readonly")),
        ]);
    }

    #[test]
    fn a_read_only_date_field_can_be_focused_but_cannot_be_edited() {
        play(Story::DateField, vec![
            s("click:@Set example date", "Set December 31, 2024"),
            s("click:#Arg::ReadOnly", "Keep it readable and keep its segment values")
                .check(C::marked("Birth date", "readonly")).check(C::never_says("Birth date", "disabled"))
                .check(C::marked("Month", "readonly")).check(C::marked("Day", "readonly")).check(C::marked("Year", "readonly")),
            s("click:@Day", "Focus the day").check(C::focused("@Day")),
            s("key:Up", "The keyboard does not change the day").check(C::value("Day", 31.0))
                .check(C::text("#Ids::Value", "Picked: Dec 31, 2024")),
        ]);
    }

    #[test]
    fn a_date_field_exposes_required_state() {
        play(Story::DateField, vec![
            see("The field starts optional").check(C::marked("Birth date", "!required")),
            s("click:#Arg::Required", "Make the date required").check(C::marked("Birth date", "required"))
                .check(C::marked("Month", "required")).check(C::marked("Day", "required")).check(C::marked("Year", "required")),
        ]);
    }

    #[test]
    fn an_invalid_required_date_gets_an_error_until_focus_leaves() {
        play(Story::DateField, vec![
            s("click:#Arg::Required", "Require a complete date").check(C::marked("Birth date", "!invalid")),
            s("click:@Submit", "Check validity and focus the first empty segment")
                .check(C::marked("Birth date", "invalid")).check(C::described("Birth date", "Enter a complete date."))
                .check(C::described_by("Birth date", "text", "Enter a complete date."))
                .check(C::focused("@Month")).check(C::text("#Ids::Count", "Submissions: 0")),
            s("key:Up", "Fill the month"),
            s("key:Tab", "Focus the day"),
            s("key:Up", "Fill the day"),
            s("key:Tab", "Focus the year"),
            s("key:Up", "Fill the year while the error stays visible").check(C::described("Birth date", "Enter a complete date.")),
            s("key:Tab", "The completed field loses its error when focus leaves")
                .check(C::marked("Birth date", "!invalid")).check(C::hides("Enter a complete date.")),
        ]);
    }

    #[test]
    fn a_controlled_valid_state_hides_a_native_required_error() {
        play(Story::DateField, vec![
            s("click:#Arg::Required", "Require a complete date"),
            s("click:#Arg::Invalid", "Keep the visible invalid state controlled"),
            s("click:@Submit", "The incomplete date still blocks submission")
                .check(C::text("#Ids::Count", "Submissions: 0")).check(C::focused("@Month"))
                .check(C::marked("Birth date", "!invalid")).check(C::hides("Enter a complete date.")),
        ]);
    }

    #[test]
    fn backspace_only_moves_back_after_a_date_segment_is_empty() {
        play(Story::DateField, vec![
            s("click:@Set example date", "Fill December 31, 2024"),
            s("click:@Year", "Focus the year"),
            s("key:Backspace", "Remove the final digit").check(C::value("Year", 202.0)),
            s("key:Backspace", "Remove the next digit").check(C::value("Year", 20.0)),
            s("key:Backspace", "Remove the next digit").check(C::value("Year", 2.0)),
            s("key:Backspace", "Remove the last digit").check(C::focused("@Year")).check(C::shows("yyyy")),
            s("key:Backspace", "Move back to the day").check(C::focused("@Day")),
            s("key:Backspace", "Remove the second digit of the day").check(C::value("Day", 3.0)),
            s("key:Backspace", "Empty the day").check(C::focused("@Day")).check(C::shows("dd")),
            s("key:Backspace", "Move back to the month").check(C::focused("@Month")),
        ]);
    }

    #[test]
    fn repeated_backspace_moves_across_empty_date_segments() {
        play(Story::DateField, vec![
            s("click:@Year", "Focus the empty year"),
            s("key:Backspace", "Move to the empty day").check(C::focused("@Day")),
            s("key-repeat:Backspace", "Repeat the key-down to move to the month").check(C::focused("@Month")),
        ]);
    }

    #[test]
    fn repeated_arrows_move_across_date_segments() {
        play(Story::DateField, vec![
            s("click:@Set example date", "Fill December 31, 2024"),
            s("click:@Month", "Focus the month"),
            s("key:Right", "Move to the day").check(C::focused("@Day")),
            s("key-repeat:Right", "Repeat the key-down to move to the year").check(C::focused("@Year")),
        ]);
    }

    #[test]
    fn enter_leaves_a_date_segment_focused_and_unchanged() {
        play(Story::DateField, vec![
            s("click:@Set example date", "Fill December 31, 2024"),
            s("click:@Year", "Focus the year"),
            s("key:Enter", "Keep both the focused segment and the date").check(C::focused("@Year"))
                .check(C::value("Year", 2024.0)).check(C::text("#Ids::Count", "Submissions: 0")),
        ]);
    }

    #[test]
    fn localized_date_fields_keep_editable_segments_in_order() {
        for (locale, first) in [
            ("click:French (France)", "@Day"),
            ("click:German (Germany)", "@Day"),
            ("click:Japanese (Japan)", "@Year"),
            ("click:Arabic (Egypt)", "@Day"),
            ("click:Thai (Thailand)", "@Day"),
        ] {
            play(Story::DateField, vec![
                s(locale, "Use the locale's short date order")
                    .check(C::aria("spinbutton \"Month\"")).check(C::aria("spinbutton \"Day\"")).check(C::aria("spinbutton \"Year\"")),
                s("click:@Set example date", "Start before the date field"),
                s("key:Tab", "Focus the locale's leading segment").check(C::focused(first)),
                s("click:@Day", "Focus the day"),
                s("type:15", "Edit its day segment").check(C::value("Day", 15.0)),
            ]);
        }
    }

    #[test]
    fn spanish_date_segments_accept_day_month_year_in_order() {
        play(Story::DateField, vec![
            s("click:Spanish (Spain)", "Use Spain's short date order"),
            s("click:@Set example date", "Start before the date field"),
            s("key:Tab", "The first segment is the day").check(C::focused("@Day")),
            s("type:23", "Type the day and advance to the month")
                .check(C::value("Day", 23.0)).check(C::focused("@Month")),
            s("type:09", "Type September and advance to the year")
                .check(C::value("Month", 9.0)).check(C::focused("@Year")),
            s("type:2026", "Complete the year").check(C::value("Year", 2026.0)),
        ]);
    }

    #[test]
    fn deleting_the_only_date_segment_restores_all_placeholders() {
        play(Story::DateField, vec![
            s("click:@Month", "Focus the month placeholder").check(C::shows("mm")),
            s("type:11", "Type a month without filling the other segments")
                .check(C::value("Month", 11.0)).check(C::text("#Ids::Value", "Picked: nothing")),
            s("click:@Month", "Return to the partially filled month"),
            s("key:Backspace", "Remove one digit").check(C::value("Month", 1.0)),
            s("key:Backspace", "Restore the month placeholder")
                .check(C::shows("mm")).check(C::shows("dd")).check(C::shows("yyyy"))
                .check(C::text("#Ids::Value", "Picked: nothing")),
        ]);
    }
}

mod date_picker {
    use super::*;

    fn editable_picker(is_range: bool) -> Vec<craft_ui::script::Step> {
        let mut steps = vec![s("click:#Arg::LiveEdit", "Show editable calendar segments")];
        if is_range { steps.push(s("click:#Arg::Range", "Edit both dates in the range")); }
        steps
    }

    #[test]
    fn plain_pickers_honor_disabled_and_required_when_switching_to_a_range() {
        play(Story::DatePicker, vec![
            s("click:#Arg::Disabled", "Disable the single-date trigger"),
            s("click:#Ids::Subject", "The disabled trigger cannot open the popup")
                .check(C::no_aria("grid \"September 2026\"")),
            s("click:#Arg::Range", "Switch to a range while disabled"),
            s("click:#Arg::Required", "Require both dates").check(C::marked("Trip dates", "required")),
            s("click:#Ids::Subject", "The range trigger remains disabled")
                .check(C::no_aria("grid \"September 2026\"")),
            s("click:#Arg::Disabled", "Enable the range trigger"),
            s("click:@Submit", "An empty range cannot be submitted")
                .check(C::marked("Trip dates", "invalid")).check(C::text("#Ids::Count", "Submissions: 0")),
            s("click:#Ids::Subject", "Open the popup and choose a range"),
            s("click:@Monday, September 7, 2026", "Start the range"),
            s("click:@Friday, September 11, 2026", "Complete the range")
                .check(C::marked("Trip dates", "!invalid")),
            s("click:@Submit", "Submit the completed range").check(C::text("#Ids::Count", "Submissions: 1")),
        ]);
    }

    #[test]
    fn an_editable_date_picker_exposes_required_state() {
        let mut steps = editable_picker(false);
        steps.extend([
            see("The date starts optional").check(C::marked("Birth date", "!required")),
            s("click:#Arg::Required", "Require a date")
                .check(C::marked("Birth date", "required")).check(C::marked("Month", "required")),
        ]);
        play(Story::DatePicker, steps);
    }

    #[test]
    fn an_editable_date_range_picker_exposes_required_state() {
        let mut steps = editable_picker(true);
        steps.extend([
            see("The range starts optional").check(C::marked("Trip dates", "!required")),
            s("click:#Arg::Required", "Require both dates").check(C::marked("Trip dates", "required"))
                .check(C::marked("Start date", "required")).check(C::marked("End date", "required")),
        ]);
        play(Story::DatePicker, steps);
    }

    #[test]
    fn an_invalid_date_picker_links_the_error_and_focuses_the_first_segment() {
        let mut steps = editable_picker(false);
        steps.extend([
            s("click:#Arg::Required", "Require a complete date").check(C::marked("Birth date", "!invalid")),
            s("click:@Submit", "Validation links its error and gives the first segment focus")
                .check(C::marked("Birth date", "invalid"))
                .check(C::described_by("Birth date", "text", "Enter a complete date."))
                .check(C::text("#Ids::Count", "Submissions: 0")).check(C::focused("@Month")),
            s("type:09072026", "Fill the date while editing")
                .check(C::described("Birth date", "Enter a complete date."))
                .check(C::text("#Ids::Value", "Picked: Sep 7, 2026")),
            s("key:Tab", "Move to the calendar button and clear the resolved error")
                .check(C::marked("Birth date", "!invalid")).check(C::hides("Enter a complete date.")),
            s("click:@Submit", "The completed date can be submitted").check(C::text("#Ids::Count", "Submissions: 1")),
        ]);
        play(Story::DatePicker, steps);
    }

    #[test]
    fn an_invalid_date_range_picker_links_the_error_until_both_dates_are_edited() {
        let mut steps = editable_picker(true);
        steps.extend([
            s("click:#Arg::Required", "Require a complete date range").check(C::marked("Trip dates", "!invalid")),
            s("click:@Submit", "Validation links its error and focuses the start date")
                .check(C::marked("Trip dates", "invalid"))
                .check(C::described_by("Trip dates", "text", "Enter a complete date range."))
                .check(C::text("#Ids::Count", "Submissions: 0")).check(C::focused("@Month")),
            s("type:09072026", "Enter the start date").check(C::text("#Ids::Value", "Picked: Sep 7, 2026 –")),
            s("key:Tab", "Move into the end date").check(C::described("Trip dates", "Enter a complete date range.")),
            s("type:09112026", "Fill the end date while the error stays available")
                .check(C::text("#Ids::Value", "Picked: Sep 7, 2026 – Sep 11, 2026"))
                .check(C::described("Trip dates", "Enter a complete date range.")),
            s("key:Tab", "Leave the two date inputs and clear the resolved error")
                .check(C::marked("Trip dates", "!invalid")).check(C::hides("Enter a complete date range.")),
            s("click:@Submit", "The complete range can be submitted").check(C::text("#Ids::Count", "Submissions: 1")),
        ]);
        play(Story::DatePicker, steps);
    }

    #[test]
    fn a_disabled_date_picker_disables_the_segments_and_calendar_button() {
        let mut steps = editable_picker(false);
        steps.extend([
            s("click:#Arg::Disabled", "Disable the date entry and its calendar trigger")
                .check(C::says("Birth date", "disabled")).check(C::says("Open calendar", "disabled"))
                .check(C::says("Month", "disabled")).check(C::says("Day", "disabled")).check(C::says("Year", "disabled")),
            s("click:@Open calendar", "The disabled button cannot open the calendar")
                .check(C::no_aria("grid \"September 2026\"")),
            s("click:@Month", "The disabled input cannot take focus")
                .check(C::unfocused("@Month")).check(C::text("#Ids::Value", "Picked: nothing")),
        ]);
        play(Story::DatePicker, steps);
    }

    #[test]
    fn a_disabled_date_range_picker_disables_both_dates_and_its_button() {
        let mut steps = editable_picker(true);
        steps.extend([
            s("click:#Arg::Disabled", "Disable both date inputs and the popup trigger")
                .check(C::says("Trip dates", "disabled")).check(C::says("Open calendar", "disabled"))
                .check(C::aria_tree("- group \"Trip dates\" [disabled]:\n  - group \"Start date\" [disabled]:\n    - spinbutton \"Month\" [disabled]\n    - spinbutton \"Day\" [disabled]\n    - spinbutton \"Year\" [disabled]\n  - group \"End date\" [disabled]:\n    - spinbutton \"Month\" [disabled]\n    - spinbutton \"Day\" [disabled]\n    - spinbutton \"Year\" [disabled]")),
            s("click:@Open calendar", "The disabled range trigger cannot open the calendar")
                .check(C::no_aria("grid \"September 2026\""))
                .check(C::text("#Ids::Value", "Picked: nothing")),
        ]);
        play(Story::DatePicker, steps);
    }

    #[test]
    fn single_and_range_pickers_can_stay_open_after_selection() {
        play(Story::DatePicker, vec![
            s("click:#Arg::CloseOnSelect", "Keep the popup open on selection"),
            s("click:#Ids::Subject", "Open the single-date picker"),
            s("click:@Monday, September 7, 2026", "Pick a date").check(C::shows("Sep 7, 2026")).check(C::aria("grid \"September 2026\"")),
            s("key:Escape", "Dismiss the popup").check(C::no_aria("grid \"September 2026\"")),
            s("click:#Arg::Range", "Switch to a range"),
            s("click:#Ids::Subject", "Open the range picker"),
            s("click:@Monday, September 7, 2026", "Pick the start"),
            s("click:@Friday, September 11, 2026", "Pick the end")
                .check(C::shows("Sep 7, 2026 – Sep 11, 2026")).check(C::aria("grid \"September 2026\"")),
        ]);
    }

    #[test]
    fn a_date_and_time_range_fills_unset_times_when_the_calendar_closes() {
        play(Story::DatePicker, vec![
            s("click:#Arg::DateAndTime", "Show both editable date and time endpoints")
                .check(C::aria_tree(r#"- group "Trip dates":
  - group "Start date"
  - group "Start time":
    - spinbutton "Hour"
    - spinbutton "Minute"
    - spinbutton "Second"
    - spinbutton "AM or PM"
  - group "End date"
  - group "End time":
    - spinbutton "Hour"
    - spinbutton "Minute"
    - spinbutton "Second"
    - spinbutton "AM or PM""#))
                .check(C::text("#Ids::Control", "Times: unset – unset")),
            s("click:#Ids::Subject", "Open January 2023").check(C::aria("grid \"January 2023\"")),
            s("click:@Friday, January 6, 2023", "Pick January 6 and leave the time draft unset")
                .check(C::aria("grid \"January 2023\"")),
            s("click:@Wednesday, January 11, 2023", "Pick January 11 and close with both times set to midnight")
                .check(C::no_aria("grid \"January 2023\"")).check(C::no_aria("dialog"))
                .check(C::text("#Ids::Value", "Picked: Jan 6, 2023 – Jan 11, 2023"))
                .check(C::text("#Ids::Control", "Times: 00:00:00 – 00:00:00"))
                .check(C::value("Hour", 12.0)).check(C::value("Second", 0.0)),
            s("click:@Hour", "Enter the start hour segment").check(C::focused("@Hour")),
            s("key:Up", "The defaulted time remains editable")
                .check(C::text("#Ids::Control", "Times: 01:00:00 – 00:00:00")),
        ]);
    }

    #[test]
    fn closing_a_date_and_time_range_preserves_an_entered_time() {
        play(Story::DatePicker, vec![
            s("click:#Arg::DateAndTime", "Show date and time entry"),
            s("click:#Arg::CloseOnSelect", "Leave the calendar open after choosing dates"),
            s("click:@Hour", "Edit the start time before choosing a date"),
            s("type:093015", "Enter the clock segments").check(C::value("Minute", 30.0)).check(C::value("Second", 15.0)),
            s("key:p", "Choose PM").check(C::text("#Ids::Control", "Times: 21:30:15 – unset")),
            s("click:#Ids::Subject", "Open the calendar"),
            s("click:@Friday, January 6, 2023", "Start on January 6"),
            s("click:@Wednesday, January 11, 2023", "Select the end while the calendar stays open")
                .check(C::aria("grid \"January 2023\"")),
            s("key:Escape", "Close the calendar and fill only the unset end time")
                .check(C::no_aria("grid \"January 2023\""))
                .check(C::text("#Ids::Value", "Picked: Jan 6, 2023 – Jan 11, 2023"))
                .check(C::text("#Ids::Control", "Times: 21:30:15 – 00:00:00")),
        ]);
    }

    /// Pick a day
    #[test]
    fn pick_a_day() {
        play(Story::DatePicker, vec![
            see("Nothing is picked").check(C::shows("Pick a date")),
            s("click:#Ids::Subject", "Open the calendar").check(C::shows("September 2026")),
            s("click:@Monday, September 7, 2026", "Pick a day").check(C::shows("Sep 7, 2026")).check(C::hides("September 2026")),
        ]);
    }

    /// Pick a range
    #[test]
    fn pick_a_range() {
        play(Story::DatePicker, [
            vec![
                s("click:#Arg::Range", "Pick a range instead").check(C::checked("#Arg::Range", true)),
                s("click:#Ids::Subject", "Open the calendar"),
                s("click:@Monday, September 7, 2026", "Pick its start").check(C::shows("September 2026")),
                s("click:@Friday, September 11, 2026", "And its end").check(C::shows("Sep 7, 2026 – Sep 11, 2026")).check(C::hides("September 2026")),
            ],
            code_says(&["DateRange"]),
        ].concat());
    }
}

mod color_picker {
    use super::*;

    #[test]
    fn the_color_area_has_one_tab_stop_and_exposes_both_channel_ranges() {
        play(Story::ColorPicker, vec![
            s("click:@Color area", "Show a red and green color area")
                .check(C::aria_tree("- group \"Pick a color\":\n  - slider \"Red\"\n  - slider \"Green\""))
                .check(C::says("Red", "horizontal")).check(C::says("Green", "vertical"))
                .check(C::value("Red", 255.0)).check(C::value("Green", 0.0)).check(C::outline("#Ids::Subject", false)),
            s("click:@Reset color", "Begin immediately before the area"),
            s("key:Tab", "Tab focuses the thumb and draws its focus ring")
                .check(C::focused("#Ids::Subject")).check(C::ring("#Ids::Subject", true)).check(C::outline("#Ids::Subject", true)),
            s("key:Left", "Left reduces red only").check(C::value("Red", 254.0)).check(C::value("Green", 0.0)),
            s("key:Up", "Up increases green only").check(C::value("Green", 1.0)).check(C::value("Red", 254.0)),
            s("key:Tab", "Tab leaves the area and clears the focus ring")
                .check(C::focused("@Set sample color")).check(C::ring("#Ids::Subject", false)).check(C::outline("#Ids::Subject", false)),
            s("click:#Ids::Beside", "A pointer press in the middle updates both axes").check(C::focused("#Ids::Subject"))
                .check(C::value("Red", 128.0)).check(C::value("Green", 128.0)).check(C::text("#Ids::Value", "Chosen: #808000")),
        ]);
    }

    #[test]
    fn a_disabled_color_area_is_skipped_and_cannot_change() {
        play(Story::ColorPicker, vec![
            s("click:@Color area", "Show the color area"),
            s("click:#Arg::Disabled", "Disable the group and both ranges")
                .check(C::says("Pick a color", "disabled")).check(C::says("Red", "disabled")).check(C::says("Green", "disabled")),
            s("click:@Reset color", "Begin immediately before the color area"),
            s("key:Tab", "Tab skips the thumb").check(C::focused("@Set sample color")),
            s("click:#Ids::Beside", "A disabled surface cannot receive focus or update")
                .check(C::unfocused("#Ids::Subject")).check(C::value("Red", 255.0)).check(C::value("Green", 0.0)),
            s("key:PageUp", "The keyboard cannot update the disabled area")
                .check(C::value("Green", 0.0)).check(C::text("#Ids::Count", "Color changes: 0")),
        ]);
    }

    #[test]
    fn a_color_area_repeats_page_steps_on_the_vertical_channel() {
        play(Story::ColorPicker, vec![
            s("click:@Color area", "Show the color area"),
            s("click:@Reset color", "Begin immediately before the area"),
            s("key:Tab", "Focus the thumb").check(C::focused("#Ids::Subject")),
            s("key:PageUp", "The first Page Up adds 17 green").check(C::value("Green", 17.0)),
            s("key-repeat:PageUp", "Hold Page Up to add another 17").check(C::value("Green", 34.0)),
            s("key-repeat:PageUp", "The next repeat adds another 17").check(C::value("Green", 51.0)).check(C::value("Red", 255.0)),
            s("key:PageDown", "The first Page Down removes 17").check(C::value("Green", 34.0)),
            s("key-repeat:PageDown", "Holding Page Down continues to move").check(C::value("Green", 17.0)),
            s("key-repeat:PageDown", "The next repeat returns to the original color")
                .check(C::value("Green", 0.0)).check(C::text("#Ids::Value", "Chosen: #FF0000")),
        ]);
    }

    #[test]
    fn the_color_slider_draws_a_focus_ring_for_keyboard_focus() {
        play(Story::ColorPicker, vec![
            s("click:@Channel slider", "Show the red channel slider").check(C::aria("slider \"Red\""))
                .check(C::value("Red", 255.0)).check(C::outline("#Ids::Subject", false)),
            s("click:@Reset color", "Begin immediately before the slider"),
            s("key:Tab", "Tab shows the focus ring")
                .check(C::focused("#Ids::Subject")).check(C::ring("#Ids::Subject", true)).check(C::outline("#Ids::Subject", true)),
            s("key:Tab", "Moving on clears the ring")
                .check(C::focused("@Set sample color")).check(C::ring("#Ids::Subject", false)).check(C::outline("#Ids::Subject", false)),
        ]);
    }

    #[test]
    fn a_disabled_color_slider_cannot_take_focus_or_change() {
        play(Story::ColorPicker, vec![
            s("click:@Channel slider", "Show the color slider"),
            s("click:#Arg::Disabled", "Disable the slider").check(C::says("#Ids::Subject", "disabled")),
            s("click:@Reset color", "Begin immediately before the slider"),
            s("key:Tab", "Tab skips the slider").check(C::focused("@Set sample color")),
            s("click:#Ids::Subject", "Clicking the track cannot change it or give it focus")
                .check(C::unfocused("#Ids::Subject")).check(C::value("Red", 255.0)),
            s("key:Left", "The keyboard cannot adjust a disabled slider")
                .check(C::value("Red", 255.0)).check(C::text("#Ids::Count", "Color changes: 0")),
            s("click:@Palette and sliders", "A disabled picker also exposes its state").check(C::says("Pick a color", "disabled")),
            s("click:@Pick a color", "A disabled trigger cannot open its panel").check(C::no_aria("dialog \"Pick a color\"")),
        ]);
    }

    #[test]
    fn the_color_slider_can_be_horizontal_or_vertical() {
        play(Story::ColorPicker, vec![
            s("click:@Channel slider", "Show the color slider in its default orientation")
                .check(C::says("#Ids::Subject", "horizontal")).check(C::says("#Ids::Subject", "range 0..255")),
            s("click:#Arg::Vertical", "Apply the vertical orientation to the same control")
                .check(C::says("#Ids::Subject", "vertical")).check(C::never_says("#Ids::Subject", "horizontal")),
            s("click:@Reset color", "Begin immediately before the slider"),
            s("key:Tab", "Focus the vertical slider").check(C::focused("#Ids::Subject")),
            s("key:Down", "Down decreases red").check(C::value("Red", 254.0)).check(C::text("#Ids::Value", "Chosen: #FE0000")),
            s("key:Up", "Up increases red").check(C::value("Red", 255.0)).check(C::text("#Ids::Value", "Chosen: #FF0000")),
        ]);
    }

    #[test]
    fn a_hex_code_committed_on_blur_updates_the_picker_swatch_and_sliders() {
        play(Story::ColorPicker, vec![
            see("The current swatch has a color name").check(C::aria("img \"vibrant red\"")),
            s("click:@Pick a color", "Open the picker and inspect its bound controls")
                .check(C::value("Hue", 0.0)).check(C::value("Saturation", 100.0)).check(C::says("Hex code", "value text \"#FF0000\"")),
            s("click:@Hex code", "Focus the editable code"),
            s("key:Home", "Go to the start of the code"),
            s("key:shift-End", "Select the starting code").check(C::caret("[#FF0000]")),
            s("type:00f", "Type a short blue code").check(C::caret("00f|")).check(C::aria("img \"vibrant red\"")),
            s("key:shift-Tab", "Tabbing away applies the code to the swatch and both sliders")
                .check(C::aria("img \"dark vibrant blue\"")).check(C::value("Hue", 240.0)).check(C::value("Saturation", 100.0))
                .check(C::says("Hex code", "value text \"#0000FF\"")).check(C::aria("dialog \"Pick a color\"")),
        ]);
    }

    #[test]
    fn a_picker_slider_can_return_to_its_opening_color() {
        play(Story::ColorPicker, vec![
            s("click:@Pick a color", "Open the red picker").check(C::value("Hue", 0.0)),
            s("click:@Hex code", "Use the field as the focus starting point"),
            s("key:shift-Tab", "Move onto opacity"),
            s("key:shift-Tab", "Move onto lightness"),
            s("key:shift-Tab", "Move onto saturation"),
            s("key:shift-Tab", "Move onto hue"),
            s("key:Right", "Move hue away from its opening value")
                .check(C::value("Hue", 1.0)).check(C::text("#Ids::Value", "Chosen: #FF0400"))
                .check(C::says("Hex code", "value text \"#FF0400\"")),
            s("key:Left", "Returning the slider to zero also restores the committed red")
                .check(C::value("Hue", 0.0)).check(C::text("#Ids::Value", "Chosen: #FF0000"))
                .check(C::says("Hex code", "value text \"#FF0000\"")),
        ]);
    }

    #[test]
    fn a_swatch_has_a_perceptual_color_name_in_the_app_language() {
        play(Story::ColorPicker, vec![
            s("click:@Single swatch", "Show a red swatch").check(C::aria("img \"vibrant red\"")),
            s("click:#Arg::Label", "Append the app's label to the color name").check(C::aria("img \"vibrant red, Background\"")),
            s("click:#Arg::Label", "Return to the color's own name").check(C::aria("img \"vibrant red\"")),
            s("click:@German (Germany)", "The same color uses the German color vocabulary").check(C::aria("img \"lebhaftes rot\"")),
        ]);
    }

    #[test]
    fn a_swatch_accepts_an_app_defined_color_name() {
        play(Story::ColorPicker, vec![
            s("click:@Single swatch", "Show a red swatch").check(C::aria("img \"vibrant red\"")),
            s("click:#Arg::Name", "Use a product-specific name for the color")
                .check(C::aria("img \"Fire truck red\"")).check(C::no_aria("img \"vibrant red\"")),
        ]);
    }

    #[test]
    fn a_swatch_keeps_its_color_name_when_referencing_a_visible_label() {
        play(Story::ColorPicker, vec![
            s("click:@Single swatch", "Show the swatch's color name").check(C::aria("img \"vibrant red\"")),
            s("click:#Arg::LabelledBy", "Reference a visible label after the color name")
                .check(C::aria("img \"vibrant red Background\"")).check(C::labelled_by("vibrant red Background", "text", "Background")),
            s("click:#Arg::LabelledBy", "Removing the label restores the swatch's own name")
                .check(C::aria("img \"vibrant red\"")).check(C::never_says("vibrant red", "labelled by")),
        ]);
    }

    #[test]
    fn the_swatch_palette_exposes_named_colors_and_selects_by_pointer() {
        play(Story::ColorPicker, vec![
            s("click:@Swatch palette", "Expose four color options as a listbox")
                .check(C::aria_tree("- listbox \"Color swatches\":\n  - option \"vibrant red\":\n    - img \"vibrant red\"\n  - option \"very light vibrant green\"\n  - option \"very light vibrant cyan\"\n  - option \"dark vibrant blue\""))
                .check(C::text("#Ids::Value", "Chosen: nothing")),
            s("click:@very light vibrant green", "Choose green with one pointer press")
                .check(C::selected("very light vibrant green")).check(C::text("#Ids::Count", "Color changes: 1"))
                .check(C::text("#Ids::Value", "Chosen: #00FF00")),
        ]);
    }

    #[test]
    fn the_swatch_palette_uses_an_explicit_or_referenced_label() {
        play(Story::ColorPicker, vec![
            s("click:@Swatch palette", "Show a listbox with its default name").check(C::aria("listbox \"Color swatches\"")),
            s("click:#Arg::Label", "Use an app-supplied accessible name")
                .check(C::aria("listbox \"Available colors\"")).check(C::no_aria("listbox \"Color swatches\"")),
            s("click:#Arg::Label", "Remove the explicit name").check(C::aria("listbox \"Color swatches\"")),
            s("click:#Arg::LabelledBy", "Give the listbox the name of a visible label")
                .check(C::aria("listbox \"Available colors\"")).check(C::labelled_by("Available colors", "text", "Available colors")),
        ]);
    }

    #[test]
    fn the_swatch_palette_marks_the_bound_color_selected_on_mount() {
        play(Story::ColorPicker, vec![
            s("click:@Swatch palette", "Show the palette"),
            s("click:#Arg::Preselected", "Mount the palette with cyan already chosen")
                .check(C::selected("very light vibrant cyan")).check(C::text("#Ids::Value", "Chosen: #00FFFF"))
                .check(C::text("#Ids::Count", "Color changes: 0")),
            s("click:@Clear selection", "Begin just ahead of the listbox"),
            s("key:Tab", "When empty it enters on the first swatch").check(C::focused("@vibrant red")),
        ]);
    }

    #[test]
    fn the_swatch_palette_moves_focus_then_selects_with_enter() {
        play(Story::ColorPicker, vec![
            s("click:@Swatch palette", "Show the palette"),
            s("click:@Clear selection", "Begin immediately before the palette"),
            s("key:Tab", "Tab enters on the first swatch").check(C::focused("@vibrant red")),
            s("key:Right", "Right moves focus without changing the chosen color")
                .check(C::focused("@very light vibrant green")).check(C::text("#Ids::Value", "Chosen: nothing")),
            s("key:Enter", "Enter chooses the focused color")
                .check(C::selected("very light vibrant green")).check(C::text("#Ids::Value", "Chosen: #00FF00"))
                .check(C::text("#Ids::Count", "Color changes: 1")),
            s("key:Tab", "The remaining swatches are not separate Tab stops")
                .check(C::unfocused("@very light vibrant green")).check(C::unfocused("@very light vibrant cyan"))
                .check(C::unfocused("@dark vibrant blue")),
        ]);
    }

    #[test]
    fn the_hex_field_exposes_text_and_follows_the_bound_color() {
        play(Story::ColorPicker, vec![
            s("click:@Hex color field", "Show a field with no initial color")
                .check(C::aria("textbox \"Hex code\"")).check(C::marked("Hex code", "!required"))
                .check(C::marked("Hex code", "!readonly")).check(C::marked("Hex code", "!invalid"))
                .check(C::never_says("Hex code", "disabled")).check(C::never_says("Hex code", "range")),
            s("click:@Hex code", "The field starts empty").check(C::caret("|")),
            s("click:@Set sample color", "An app change fills the same field with the normalized code")
                .check(C::says("Hex code", "value text \"#FF88A0\"")).check(C::text("#Ids::Value", "Chosen: #FF88A0"))
                .check(C::text("#Ids::Count", "Color changes: 0")),
        ]);
    }

    #[test]
    fn a_color_field_exposes_required_and_invalid_states() {
        play(Story::ColorPicker, vec![
            s("click:@Hex color field", "Show an optional unflagged field")
                .check(C::marked("Hex code", "!required")).check(C::marked("Hex code", "!invalid")),
            s("click:#Arg::Required", "Mark the value as required")
                .check(C::marked("Hex code", "required")).check(C::marked("Hex code", "!invalid")),
            s("click:#Arg::Invalid", "An app can flag the field")
                .check(C::marked("Hex code", "invalid")).check(C::marked("Hex code", "required")),
            s("click:#Arg::Invalid", "Remove the app flag")
                .check(C::marked("Hex code", "!invalid")).check(C::marked("Hex code", "required")),
        ]);
    }

    #[test]
    fn a_read_only_color_field_can_be_focused_but_cannot_be_edited() {
        play(Story::ColorPicker, vec![
            s("click:@Hex color field", "Show an editable color field").check(C::marked("Hex code", "!readonly")),
            s("click:@Set sample color", "Set the field's color"),
            s("click:#Arg::ReadOnly", "Make the field read-only").check(C::marked("Hex code", "readonly")),
            s("click:@Hex code", "Read-only text remains focusable").check(C::focused("@Hex code")),
            s("key:Home", "Put the caret at the start").check(C::caret("|#FF88A0")),
            s("key:shift-End", "Select the code").check(C::caret("[#FF88A0]")),
            s("type:#0000ff", "Typing cannot replace a read-only value").check(C::caret("[#FF88A0]")),
            s("key:Up", "The step key cannot change a read-only value")
                .check(C::text("#Ids::Value", "Chosen: #FF88A0")).check(C::text("#Ids::Count", "Color changes: 0")),
        ]);
    }

    #[test]
    fn a_disabled_color_field_is_skipped_by_tab_and_pointer_focus() {
        play(Story::ColorPicker, vec![
            s("click:@Hex color field", "Show the color field"),
            s("click:#Arg::Disabled", "Disable the field").check(C::says("Hex code", "disabled")),
            s("click:@Set sample color", "Start at the button before the field"),
            s("key:Tab", "Tab moves past the field").check(C::focused("@Submit")).check(C::unfocused("@Hex code")),
            s("click:@Hex code", "A pointer press cannot focus the disabled field").check(C::unfocused("@Hex code")),
            s("type:#0000ff", "The disabled field cannot be edited").check(C::says("Hex code", "value text \"#FF88A0\""))
                .check(C::text("#Ids::Count", "Color changes: 0")),
        ]);
    }

    #[test]
    fn the_hex_field_rejects_non_hex_edits_and_reverts_an_incomplete_code() {
        play(Story::ColorPicker, vec![
            s("click:@Hex color field", "Show the color field"),
            s("click:@Set sample color", "Set the last valid color"),
            s("click:@Hex code", "Focus the field"),
            s("key:Home", "Put the caret at the start"),
            s("key:shift-End", "Select the displayed value").check(C::caret("[#FF88A0]")),
            s("paste:invalidColor", "Reject a paste that contains invalid characters").check(C::caret("[#FF88A0]")),
            s("type:ab", "An in-progress code can still be typed").check(C::caret("ab|"))
                .check(C::text("#Ids::Value", "Chosen: #FF88A0")),
            s("key:Enter", "Enter restores the last valid code and reports no change")
                .check(C::says("Hex code", "value text \"#FF88A0\"")).check(C::text("#Ids::Count", "Color changes: 0")),
        ]);
    }

    #[test]
    fn a_required_color_field_reports_a_missing_color_and_recovers_on_blur() {
        play(Story::ColorPicker, vec![
            s("click:@Hex color field", "Show an empty field in a form"),
            s("click:#Arg::Required", "Require a color at submission")
                .check(C::marked("Hex code", "required")).check(C::marked("Hex code", "!invalid"))
                .check(C::never_says("Hex code", "described")),
            s("click:@Submit", "Submitting with no color exposes an error and focuses the field")
                .check(C::marked("Hex code", "invalid")).check(C::described("Hex code", "Enter a color."))
                .check(C::described_by("Hex code", "text", "Enter a color."))
                .check(C::focused("@Hex code")).check(C::text("#Ids::Control", "Submitted 0 times")),
            s("type:ff0", "Typing a valid code does not yet commit it")
                .check(C::text("#Ids::Value", "Chosen: nothing")).check(C::described("Hex code", "Enter a color.")),
            s("key:Tab", "Blur commits the code and clears the error")
                .check(C::says("Hex code", "value text \"#FFFF00\"")).check(C::marked("Hex code", "!invalid"))
                .check(C::never_says("Hex code", "described")).check(C::no_aria("text \"Enter a color.\""))
                .check(C::text("#Ids::Value", "Chosen: #FFFF00")),
        ]);
    }

    #[test]
    fn editing_the_hue_channel_preserves_the_other_channels() {
        play(Story::ColorPicker, vec![
            s("click:@Hue channel field", "Show hue as degrees").check(C::aria("textbox \"Hue\""))
                .check(C::says("Hue", "value text \"210°\"")).check(C::text("#Ids::Value", "Chosen: #AABBCC")),
            s("click:@Set sample color", "Give focus to the button before the field"),
            s("key:Tab", "Tab selects the formatted hue").check(C::focused("@Hue")),
            s("type:100", "Replace the hue but leave the change uncommitted").check(C::caret("100|"))
                .check(C::text("#Ids::Value", "Chosen: #AABBCC")),
            s("key:Tab", "Leaving the field commits only its hue")
                .check(C::says("Hue", "value text \"100°\"")).check(C::text("#Ids::Value", "Chosen: #B5CCAA"))
                .check(C::text("#Ids::Count", "Color changes: 1")),
        ]);
    }

    /// Pick from the palette
    #[test]
    fn pick_from_the_palette() {
        play(Story::ColorPicker, vec![
            see("It starts red").check(C::text("#Ids::Value", "Chosen: #FF0000")),
            s("click:@Pick a color", "Open it").check(C::shows("@Hex code")).check(C::shows("@Lightness")),
            s("click:@#3B82F6", "Pick a color from the palette").check(C::text("#Ids::Value", "Chosen: #3B82F6")),
        ]);
    }

    /// Type a hex code
    #[test]
    fn type_a_hex_code() {
        play(Story::ColorPicker, vec![
            s("click:@Pick a color", "Open it"),
            s("click:@Hex code", "Go to the hex field"),
            s("key:shift-Home", "Select it"),
            s("type:#00ff00", "Type a code"),
            s("key:Enter", "Commit it").check(C::text("#Ids::Value", "Chosen: #00FF00")),
        ]);
    }

    #[test]
    fn hue_wheel_exposes_a_degree_slider() {
        play(Story::ColorPicker, vec![
            s("click:@Hue wheel", "Show the hue wheel")
                .check(C::aria("slider \"Hue\"")).check(C::says("Hue", "range 0..360"))
                .check(C::says("Hue", "value text \"0°, red\"")).check(C::value("Hue", 0.0)),
            s("click:@Reset wheel", "Begin before the wheel"),
            s("key:Tab", "Focus the slider"),
            s("key:Right", "The slider steps one degree").check(C::value("Hue", 1.0)),
        ]);
    }

    #[test]
    fn hue_wheel_is_a_single_tab_stop_with_a_focus_ring() {
        play(Story::ColorPicker, vec![
            s("click:@Hue wheel", "Show the hue wheel").check(C::ring("@Hue", false)),
            s("click:@Reset wheel", "Begin before the wheel").check(C::focused("@Reset wheel")),
            s("key:Tab", "Tab reaches the thumb").check(C::focused("@Hue")).check(C::ring("@Hue", true))
                .check(C::outline("@Hue", true)),
            s("key:Tab", "The next Tab leaves the wheel").check(C::focused("@Rotate hue by 90°"))
                .check(C::ring("@Hue", false)).check(C::outline("@Hue", false)),
            s("key:shift-Tab", "Shift+Tab reaches the same thumb").check(C::focused("@Hue")).check(C::ring("@Hue", true)),
        ]);
    }

    #[test]
    fn a_disabled_hue_wheel_cannot_take_keyboard_focus_or_change() {
        play(Story::ColorPicker, vec![
            s("click:@Hue wheel", "Show the hue wheel"),
            s("click:#Arg::Disabled", "Disable the wheel").check(C::says("Hue", "disabled")),
            s("click:@Reset wheel", "Begin before the wheel"),
            s("key:Tab", "Tab skips the thumb").check(C::focused("@Rotate hue by 90°")),
            s("key:shift-Tab", "Shift+Tab also skips the thumb").check(C::focused("@Reset wheel")),
            s("click:@Hue", "A click cannot put focus on the disabled thumb").check(C::unfocused("@Hue")),
            s("key:Right", "Right cannot adjust the disabled wheel").check(C::value("Hue", 0.0)).check(C::text("#Ids::Count", "Color changes: 0")),
            s("key:Left", "Left cannot adjust it either").check(C::value("Hue", 0.0)).check(C::text("#Ids::Count", "Color changes: 0")),
        ]);
    }

    #[test]
    fn hue_wheel_steps_with_both_arrow_axes_and_wraps() {
        play(Story::ColorPicker, vec![
            s("click:@Hue wheel", "Show the hue wheel"),
            s("click:@Reset wheel", "Start at red"),
            s("key:Tab", "Focus the thumb").check(C::focused("@Hue")),
            s("key:Right", "Right adds one degree and leaves the other channels at full red's levels")
                .check(C::value("Hue", 1.0)).check(C::text("#Ids::Value", "Chosen: #FF0400")).check(C::text("#Ids::Count", "Color changes: 1")),
            s("key:Left", "Left goes back to red").check(C::value("Hue", 0.0)).check(C::text("#Ids::Value", "Chosen: #FF0000"))
                .check(C::text("#Ids::Count", "Color changes: 2")),
            s("key:Up", "Up adds one degree").check(C::value("Hue", 1.0)).check(C::text("#Ids::Value", "Chosen: #FF0400"))
                .check(C::text("#Ids::Count", "Color changes: 3")),
            s("key:Down", "Down goes back to red").check(C::value("Hue", 0.0)).check(C::text("#Ids::Value", "Chosen: #FF0000"))
                .check(C::text("#Ids::Count", "Color changes: 4")),
            s("key:Left", "Moving back from zero wraps to 359 degrees").check(C::value("Hue", 359.0))
                .check(C::text("#Ids::Value", "Chosen: #FF0004")).check(C::text("#Ids::Count", "Color changes: 5")),
            s("key:Right", "Moving forward from 359 returns to zero").check(C::value("Hue", 0.0)),
        ]);
    }

    #[test]
    fn hue_wheel_steps_fifteen_degrees_per_page_and_repeats() {
        play(Story::ColorPicker, vec![
            s("click:@Hue wheel", "Show the hue wheel"),
            s("click:@Reset wheel", "Start at zero degrees"),
            s("key:Tab", "Focus the thumb").check(C::focused("@Hue")),
            s("key:PageUp", "Page Up adds 15 degrees").check(C::value("Hue", 15.0)).check(C::text("#Ids::Value", "Chosen: #FF4000")),
            s("key:PageDown", "Page Down subtracts 15 degrees").check(C::value("Hue", 0.0)).check(C::text("#Ids::Count", "Color changes: 2")),
            s("key:PageUp", "Hold Page Up").check(C::value("Hue", 15.0)),
            s("key-repeat:PageUp", "The first repeat adds 15").check(C::value("Hue", 30.0)),
            s("key-repeat:PageUp", "The second repeat adds 15").check(C::value("Hue", 45.0)),
            s("key:PageDown", "Hold Page Down").check(C::value("Hue", 30.0)),
            s("key-repeat:PageDown", "The first repeat subtracts 15").check(C::value("Hue", 15.0)),
            s("key-repeat:PageDown", "The second repeat returns to red").check(C::value("Hue", 0.0)).check(C::text("#Ids::Count", "Color changes: 8")),
        ]);
    }

    #[test]
    fn hue_wheel_thumb_follows_mouse_and_touch_drags() {
        let mut steps = vec![s("click:@Hue wheel", "Show the hue wheel")];
        for (press, follow) in [("press:@Hue", "hover:#Ids::Control"), ("touch-hold:@Hue", "touch-move:#Ids::Control")] {
            steps.extend([
                s("click:@Reset wheel", "Start at zero degrees with focus outside the wheel"),
                s(press, "Holding the thumb focuses it without changing the hue").check(C::focused("@Hue"))
                    .check(C::value("Hue", 0.0)).check(C::text("#Ids::Count", "Color changes: 0")),
                s(follow, "Dragging to the bottom sets a quarter turn").check(C::focused("@Hue"))
                    .check(C::value("Hue", 90.0)).check(C::text("#Ids::Value", "Chosen: #80FF00")).check(C::text("#Ids::Count", "Color changes: 1")),
                s("release", "Release keeps focus and does not report another color").check(C::focused("@Hue")).check(C::text("#Ids::Count", "Color changes: 1")),
            ]);
        }
        play(Story::ColorPicker, steps);
    }

    #[test]
    fn hue_wheel_track_accepts_mouse_and_touch_drags() {
        let mut steps = vec![s("click:@Hue wheel", "Show the hue wheel")];
        for (press, follow) in [("press:#Ids::Control", "hover:#Ids::Beside"), ("touch-hold:#Ids::Control", "touch-move:#Ids::Beside")] {
            steps.extend([
                s("click:@Reset wheel", "Start at zero degrees"),
                s(press, "Pressing the bottom of the track immediately sets 90 degrees").check(C::focused("@Hue"))
                    .check(C::value("Hue", 90.0)).check(C::text("#Ids::Count", "Color changes: 1")),
                s(follow, "Dragging left sets 180 degrees").check(C::focused("@Hue"))
                    .check(C::value("Hue", 180.0)).check(C::text("#Ids::Value", "Chosen: #00FFFF")).check(C::text("#Ids::Count", "Color changes: 2")),
                s("release", "Release leaves 180 degrees and focus on the thumb").check(C::focused("@Hue")).check(C::text("#Ids::Count", "Color changes: 2")),
            ]);
        }
        play(Story::ColorPicker, steps);
    }

    #[test]
    fn a_disabled_hue_wheel_ignores_mouse_and_touch_drags() {
        let mut steps = vec![s("click:@Hue wheel", "Show the hue wheel"), s("click:#Arg::Disabled", "Disable the wheel")];
        for (press, follow) in [
            ("press:@Hue", "hover:#Ids::Control"), ("touch-hold:@Hue", "touch-move:#Ids::Control"),
            ("press:#Ids::Control", "hover:#Ids::Beside"), ("touch-hold:#Ids::Control", "touch-move:#Ids::Beside"),
        ] {
            steps.extend([
                s("click:@Reset wheel", "Start at zero degrees with focus outside the wheel"),
                s(press, "A press cannot focus the disabled thumb or change its value").check(C::unfocused("@Hue"))
                    .check(C::value("Hue", 0.0)).check(C::text("#Ids::Count", "Color changes: 0")),
                s(follow, "Dragging cannot change it").check(C::unfocused("@Hue")).check(C::value("Hue", 0.0))
                    .check(C::text("#Ids::Count", "Color changes: 0")),
                s("release", "Release still reports no change or focus").check(C::unfocused("@Hue"))
                    .check(C::value("Hue", 0.0)).check(C::text("#Ids::Count", "Color changes: 0")),
            ]);
        }
        play(Story::ColorPicker, steps);
    }
}

mod list {
    use super::*;

    /// Choose and confirm
    #[test]
    fn choose_and_confirm() {
        play(Story::List, vec![
            see("Two sections").check(C::shows("Fruit")).check(C::shows("Vegetables")).check(C::text("#Ids::Value", "Nothing confirmed")),
            s("click:Banana", "Choose one").check(C::selected("Banana")),
            s("key:Down", "The arrows move the choice past a disabled one").check(C::selected("Carrot")),
            s("key:Enter", "Enter confirms it").check(C::text("#Ids::Value", "Carrot")),
        ]);
    }

    /// Search
    #[test]
    fn search() {
        play(Story::List, vec![
            s("click:#Ids::Subject / Part::Search", "Put the caret in the search"),
            s("type:pe", "Type part of a name").check(C::shows("Pea")).check(C::hides("Banana")).check(C::hides("Apple")),
            s("key:Backspace", "Take a letter back").check(C::shows("Apple")),
        ]);
    }

    /// Without a search
    #[test]
    fn without_a_search() {
        play(Story::List, [
            vec![s("click:#Arg::Searchable", "Turn the search off").check(C::checked("#Arg::Searchable", false)).check(C::hides("#Ids::Subject / Part::Search"))],
            code_says(&["List::labeled"]),
        ].concat());
    }

    /// Check several
    #[test]
    fn check_several() {
        play(Story::List, [
            vec![
                s("click:#Arg::Searchable", "No search, so Space checks").check(C::checked("#Arg::Searchable", false)),
                s("click:#Arg::Checkboxes", "Check several").check(C::checked("#Arg::Checkboxes", true)).check(C::text("#Ids::Count", "0 checked")),
                s("click:Apple", "Select Apple"),
                s("key:Space", "Check it").check(C::text("#Ids::Count", "1 checked")),
                s("key:Down", "Down to Banana"),
                s("key:Space", "Check it too").check(C::text("#Ids::Count", "2 checked")),
                s("key:Space", "Space again unchecks it").check(C::text("#Ids::Count", "1 checked")),
            ],
            code_says(&[".checked_items(checked)"]),
        ].concat());
    }

    /// RA GridList drag and drop: should support drag and drop with
    /// sections (reordering within a section by the pointer and the
    /// keyboard).
    #[test]
    fn items_reorder_in_their_section() {
        play(Story::List, [
            vec![s("click:#Arg::Searchable", "No search field"), s("click:#Arg::Reorder", "Drag to reorder").check(C::position("Apple", 1, 3))],
            vec![
                s("drag:Apple -> Cherry @bottom", "Drag Apple below Cherry").check(C::position("Apple", 3, 3)).check(C::position("Banana", 1, 3)),
                s("click:Carrot", "At Carrot"),
                s("key:alt-Enter", "Alt+Enter starts a drag: Enter opens it").check(C::announced("Started dragging.")),
                s("key:End", "After the last").check(C::active("Insert after Pea")),
                s("key:Enter", "Drop").check(C::position("Carrot", 2, 2)).check(C::announced("Drop complete.")),
            ],
            code_says(&[".on_reorder("]),
        ].concat());
    }
}

mod listbox {
    use super::*;

    const CAT_URL: &str = "https://example.com/cat";
    const DOG_URL: &str = "https://example.com/dog";

    fn positioned_list_drop(setup: &'static str, drag: &'static str, expected: &'static str) {
        play(Story::Listbox, vec![
            s("click:drop by position", "Show a drag source and a receiving list"),
            s(setup, "Set up the receiving list"),
            s(drag, "Drop Cat on the chosen part of the list").check(C::text("#Ids::DropTarget", expected)),
        ]);
    }

    fn drop_assistive_touch_selection() -> Vec<Step> {
        vec![
            s("a11y-long-press:@Dog", "The screen reader's long press picks up both selected rows")
                .check(C::focused("@Dog")).check(C::text("#Ids::Count", "Drag starts: 1. Items: 2"))
                .check(C::announced("Started dragging. Navigate to a drop target, then double tap to drop.")),
            s("a11y-focus:@Drop touch selection", "Navigate to the destination")
                .check(C::focused("@Drop touch selection")).check(C::described("Drop touch selection", "Double tap to drop.")),
            s("a11y-activate:@Drop touch selection", "Activate the destination")
                .check(C::text("#Ids::Value", "Drops: 1. Items: Cat, Dog")).check(C::text("#Ids::Inner", "Moves: 1. Items: Cat, Dog")),
        ]
    }

    #[test]
    fn assistive_touch_drags_selected_listbox_rows_without_a_grip() {
        let mut steps = vec![
            s("click:@Assistive touch drag", "Open a Listbox without a separate drag button"),
            s("a11y-focus:@Cat", "Focus the first option"),
            s("tap:@Cat", "Tap to select the first option").check(C::selected("Cat"))
                .check(C::described("Cat", "Long press to start dragging.")).check(C::text("#Ids::Count", "Drag starts: 0. Items: 0")),
            s("tap:@Dog", "Tap to add the second option").check(C::selected("Cat")).check(C::selected("Dog"))
                .check(C::described("Dog", "Long press to drag 2 selected items.")),
        ];
        steps.extend(drop_assistive_touch_selection());
        play(Story::Listbox, steps);
    }

    #[test]
    fn assistive_touch_preserves_row_actions_and_selects_before_dragging() {
        let mut steps = vec![
            s("click:@Assistive touch drag with row actions", "Open a Listbox with actions and replacement selection"),
            s("a11y-focus:@Cat", "Focus the first option without selecting it")
                .check(C::never_says("Cat", "selection state selected")).check(C::never_says("Cat", "described")),
            s("tap:@Cat", "The first tap runs Cat’s action")
                .check(C::text("#Ids::Beside", "Actions: 1. Last: Cat")).check(C::never_says("Cat", "selection state selected"))
                .check(C::never_says("Cat", "described")).check(C::text("#Ids::Count", "Drag starts: 0. Items: 0")),
            s("a11y-long-press:@Cat", "The first long press selects Cat without starting a drag")
                .check(C::selected("Cat")).check(C::described("Cat", "Long press to start dragging."))
                .check(C::text("#Ids::Count", "Drag starts: 0. Items: 0")).check(C::text("#Ids::Beside", "Actions: 1. Last: Cat")),
            s("tap:@Dog", "Tap to add Dog to the selection")
                .check(C::selected("Cat")).check(C::selected("Dog"))
                .check(C::described("Dog", "Long press to drag 2 selected items.")).check(C::text("#Ids::Beside", "Actions: 1. Last: Cat")),
        ];
        steps.extend(drop_assistive_touch_selection());
        play(Story::Listbox, steps);
    }

    #[test]
    fn a_horizontal_list_drops_before_from_the_left() {
        positioned_list_drop("click:#Arg::Horizontal", "drag:@Cat -> @Kangaroo @left", "Dropped before Kangaroo");
    }

    #[test]
    fn a_horizontal_list_drops_after_from_the_right() {
        positioned_list_drop("click:#Arg::Horizontal", "drag:@Cat -> @Kangaroo @right", "Dropped after Kangaroo");
    }

    #[test]
    fn an_empty_vertical_list_drops_on_the_collection() {
        play(Story::Listbox, vec![
            s("click:drop by position", "Show a drag source and a receiving list"),
            s("click:#Arg::Long", "Use a virtualized list"),
            s("click:#Arg::Empty", "Empty the receiving list"),
            s("drag:@Cat -> #Ids::Subject", "Drop on the empty list").check(C::text("#Ids::DropTarget", "Dropped on the collection")),
        ]);
    }

    #[test]
    fn an_empty_horizontal_list_drops_on_the_collection() {
        play(Story::Listbox, vec![
            s("click:drop by position", "Show a drag source and a receiving list"),
            s("click:#Arg::Horizontal", "Set the receiving list horizontally"),
            s("click:#Arg::Empty", "Empty the receiving list"),
            s("drag:@Cat -> #Ids::Subject", "Drop on the empty list").check(C::text("#Ids::DropTarget", "Dropped on the collection")),
        ]);
    }

    #[test]
    fn linked_options_open_with_pointer_and_keyboard_without_selecting() {
        for mode in ["click:none", "click:single", "click:multiple"] {
            play(Story::Listbox, vec![
                s(mode, "Set the selection mode"),
                s("click:#Arg::Links", "Show options with destinations")
                    .check(C::aria("option \"Cat\"")).check(C::href("Cat", CAT_URL))
                    .check(C::aria("option \"Dog\"")).check(C::href("Dog", DOG_URL)),
                s("click:@Cat", "Click Cat to open its destination without selecting it")
                    .check(C::opened_exactly(CAT_URL)).check(C::never_says("Cat", "selected")),
                s("key:Down", "Focus Dog without opening it").check(C::focused("@Dog")).check(C::opened_exactly(CAT_URL)),
                s("key:Enter", "Open Dog with the keyboard and keep the selection empty")
                    .check(C::opened_exactly("https://example.com/cat https://example.com/dog"))
                    .check(C::never_says("Dog", "selected")).check(C::text("#Ids::Value", "Selected: 0")),
            ]);
        }
    }

    #[test]
    fn replace_mode_uses_single_click_and_space_for_selection_and_enter_for_links() {
        for mode in ["click:single", "click:multiple"] {
            play(Story::Listbox, vec![
                s(mode, "Set the selection mode"),
                s("click:Windows", "Use Control to move without selecting"),
                s("click:#Arg::Links", "Use linked options").check(C::href("Cat", CAT_URL)).check(C::href("Dog", DOG_URL)),
                s("click:#Arg::Replace", "Use replace selection"),
                s("click:@Cat", "A single click selects Cat without opening the link")
                    .check(C::selected("Cat")).check(C::opened_exactly("")),
                s("key:ctrl-Down", "Focus Dog without replacing the selection")
                    .check(C::focused("@Dog")).check(C::selected("Cat")).check(C::never_says("Dog", "selected")),
                s("key:Space", "Space selects Dog without opening the link").check(C::selected("Dog")).check(C::opened_exactly("")),
                s("key:Enter", "Enter opens Dog once").check(C::opened_exactly(DOG_URL)),
                s("click:@Cat", "Select Cat for a pointer activation").check(C::opened_exactly(DOG_URL)),
                s("click:@Cat", "Complete the double click to open Cat")
                    .check(C::opened_exactly("https://example.com/dog https://example.com/cat")),
            ]);
        }
    }

    #[test]
    fn options_can_have_names_distinct_from_their_visible_text() {
        play(Story::Listbox, vec![
            s("click:#Arg::Label", "Give each option an explicit accessible name")
                .check(C::shows("Cat")).check(C::shows("Dog")).check(C::shows("Kangaroo"))
                .check(C::aria("option \"Animal option: Cat\""))
                .check(C::aria("option \"Animal option: Dog\""))
                .check(C::aria("option \"Animal option: Kangaroo\""))
                .check(C::no_aria("option \"Cat\"")),
            s("click:@Animal option: Dog", "Select the option using its accessible name")
                .check(C::selected("Animal option: Dog")),
            s("key:k", "Typeahead still uses the visible option text")
                .check(C::focused("@Animal option: Kangaroo")),
        ]);
    }

    #[test]
    fn a_virtual_focus_listbox_takes_focus_on_mount_when_requested() {
        play(Story::Listbox, vec![
            s("click:#Arg::AutoFocus", "Mount a listbox that asks for focus")
                .check(C::focused("@Favorite animal")).check(C::active("Cat")).check(C::unfocused("@Cat")),
            s("click:#Arg::Preselected", "Mount it again with Dog and Kangaroo preselected")
                .check(C::focused("@Favorite animal")).check(C::active("Dog")).check(C::unfocused("@Dog")),
            s("key:Down", "The active option changes while the listbox keeps focus")
                .check(C::focused("@Favorite animal")).check(C::active("Kangaroo")),
        ]);
    }

    #[test]
    fn pointer_selection_respects_press_timing() {
        play(Story::Listbox, vec![
            s("click:single", "Use a single selection"),
            s("press:@Dog", "The default selects on pointer down").check(C::selected("Dog"))
                .check(C::text("#Ids::Value", "Selected: 1")),
            s("release", "Releasing does not toggle the option back")
                .check(C::selected("Dog")).check(C::text("#Ids::Value", "Selected: 1")),
            s("click:On pointer down", "Explicitly select on pointer down")
                .check(C::text("#Ids::Value", "Selected: 0")),
            s("press:@Cat", "The explicit setting selects while pressed").check(C::selected("Cat")),
            s("release", "The option stays selected after release").check(C::selected("Cat")),
            s("click:On pointer up", "Explicitly select on pointer up")
                .check(C::text("#Ids::Value", "Selected: 0")),
            s("press:@Dog", "Holding the button does not select yet")
                .check(C::text("#Ids::Value", "Selected: 0")),
            s("release", "Releasing over the option selects it")
                .check(C::selected("Dog")).check(C::text("#Ids::Value", "Selected: 1")),
        ]);
    }

    #[test]
    fn a_plain_listbox_does_not_move_focus_on_hover() {
        play(Story::Listbox, vec![
            s("click:Clear selection", "Focus the control preceding the listbox"),
            s("hover:@Cat", "Hover over the first option")
                .check(C::hovered("@Cat", true)).check(C::unfocused("@Cat"))
                .check(C::focused("@Clear selection")),
            s("key:Tab", "Move focus into the listbox").check(C::focused("@Cat")),
            s("hover:@Dog", "Hover over a different option")
                .check(C::hovered("@Dog", true)).check(C::unfocused("@Dog")).check(C::focused("@Cat")),
        ]);
    }

    #[test]
    fn sections_draw_a_divider_without_exposing_an_accessible_separator() {
        use craft_ui::theme::ColorToken;
        play(Story::Listbox, vec![
            see("The ungrouped listbox has no dividing line").check(C::unpainted("#Ids::Subject", ColorToken::Border)),
            s("click:#Arg::Separator", "Draw a divider between the two sections")
                .check(C::painted("#Ids::Subject", ColorToken::Border)).check(C::no_aria("- separator"))
                .check(C::aria("option \"Cat\"")).check(C::aria("option \"Snake\"")),
            s("click:@Kangaroo", "Start above the divider"),
            s("key:Down", "Move directly to the next enabled option in the next section").check(C::focused("@Snake")),
        ]);
    }

    #[test]
    fn a_touch_hold_starts_multiple_selection_instead_of_running_the_action() {
        play(Story::Listbox, vec![
            s("click:#Arg::Actions", "Give options an action as well as selection"),
            s("press:@Dog", "Hold the mouse button over Dog").settle_ms(650.0)
                .check(C::text("#Ids::Value", "Selected: 0")).check(C::text("#Ids::Count", "No action yet")),
            s("release", "Releasing the mouse calls Dog's action").check(C::text("#Ids::Count", "Dog")),
            s("tap:@Kangaroo", "A short touch calls Kangaroo's action before selection begins")
                .check(C::text("#Ids::Value", "Selected: 0")).check(C::text("#Ids::Count", "Kangaroo")),
            s("long-press:@Cat", "A touch hold selects Cat and does not call Cat's action")
                .check(C::selected("Cat")).check(C::text("#Ids::Value", "Selected: 1")).check(C::text("#Ids::Count", "Kangaroo")),
            s("tap:@Dog", "The next short touch adds Dog to the selection")
                .check(C::selected("Cat")).check(C::selected("Dog")).check(C::text("#Ids::Value", "Selected: 2"))
                .check(C::text("#Ids::Count", "Kangaroo")),
        ]);
    }

    #[test]
    fn enter_does_not_activate_a_button_focused_by_the_selection_callback() {
        play(Story::Listbox, vec![
            s("click:#Arg::Action", "Use a selection callback that focuses a button"),
            s("click:@Selection trigger", "Start at the button before the listbox").check(C::text("#Ids::Count", "Trigger presses: 1")),
            s("key:Tab", "Tab into the first option").check(C::focused("@Cat")).check(C::never_says("Cat", "selected")),
            s("key:Enter", "Select Cat and move focus to the button without clicking it")
                .check(C::selected("Cat")).check(C::focused("@Selection trigger")).check(C::text("#Ids::Count", "Trigger presses: 1")),
        ]);
    }

    /// What is active with no option highlighted: the search field.
    const FIELD: &str = "Find an animal";

    /// A search field over the listbox, Tabbed into.
    fn searching(field: &'static str) -> Vec<Step> {
        vec![
            s(field, "Give the list a search field"),
            s("click:Clear selection", "Start at the button before the list"),
            s("key:Tab", "Tab into the search field").check(C::focused("@Find an animal")),
        ]
    }

    #[test]
    fn typing_announces_the_first_match_after_a_delay_without_overriding_arrows() {
        play(Story::Listbox, [searching("click:a search field"), vec![
            s("type:a", "Type a letter so the screen reader can announce it first").settle_ms(0.0)
                .check(C::caret("a|")).check(C::active(FIELD)).check(C::hides("@Dog")),
            see("The first match is still unannounced after a short pause").settle_ms(100.0).check(C::active(FIELD)),
            see("The first matching option is now the active descendant").settle_ms(250.0).check(C::active("Cat")),
            s("key:Backspace", "Clear the field"),
            s("type:a", "Highlight an option visually while delaying its announcement").settle_ms(0.0).check(C::active(FIELD)),
            s("key:Down", "The arrow moves from the first visual match immediately").settle_ms(0.0).check(C::active("Kangaroo")),
            see("The earlier text edit cannot replace the later keyboard announcement").check(C::active("Kangaroo")),
        ]].concat());
    }

    #[test]
    fn externally_filtered_autocomplete_waits_for_the_new_options_before_announcing() {
        play(Story::Listbox, [searching("click:Search using external results"), vec![
            see("The application has supplied the initial collection").check(C::shows("@Dog")).check(C::active(FIELD)),
            s("type:d", "Send the query while the previous collection remains visible").settle_ms(0.0)
                .check(C::shows("@Dog")).check(C::active(FIELD)),
            see("Use the app's match instead of the stale result").settle_ms(150.0)
                .check(C::hides("@Dog")).check(C::shows("@Kangaroo")).check(C::active(FIELD)),
            see("Announce the first result only after the new collection arrives").settle_ms(270.0)
                .check(C::active("Kangaroo")).check(C::focused("@Find an animal")),
        ]].concat());
    }

    #[test]
    fn escape_clears_multiple_selection_in_an_autocomplete() {
        play(Story::Listbox, [searching("click:a search field"), vec![
            s("key:Down", "Highlight the first option").check(C::active("Cat")),
            s("key:Enter", "Choose the first option").check(C::selected("Cat")),
            s("key:Down", "Highlight the second option").check(C::active("Dog")),
            s("key:Enter", "Choose it as well").check(C::selected("Dog")).check(C::text("#Ids::Value", "Selected: 2")),
            s("key:Escape", "Clear both selected options while keeping the field focused")
                .check(C::text("#Ids::Value", "Selected: 0")).check(C::focused("@Find an animal")),
        ]].concat());
    }

    #[test]
    fn escape_clears_the_modal_listbox_before_closing_the_dialog() {
        play(Story::Listbox, vec![
            s("click:#Arg::Contain", "Put the listbox in a modal dialog"),
            s("click:Open animal chooser", "Open the dialog and focus the first option")
                .check(C::aria("dialog \"Choose an animal\"")).check(C::focused("@Cat")),
            s("key:Enter", "Select Cat").check(C::selected("Cat")),
            s("key:Escape", "Clear the selection without closing the dialog")
                .check(C::text("#Ids::Value", "Selected: 0")).check(C::aria("dialog \"Choose an animal\"")),
            s("key:Escape", "Close the dialog and restore its opener")
                .check(C::no_aria("dialog \"Choose an animal\"")).check(C::focused("@Open animal chooser")),
        ]);
    }

    #[test]
    fn modal_autocomplete_escape_leaves_selection_when_configured_to_keep_it() {
        play(Story::Listbox, vec![
            s("click:#Arg::Contain", "Put the autocomplete in a modal dialog"),
            s("click:single", "Use single selection"),
            s("click:#Arg::Preselected", "Start with a selected option"),
            s("click:a search field", "Search before activating an option"),
            s("click:#Arg::EscapeKeeps", "Keep selection on Escape"),
            s("click:Open animal chooser", "Open and focus its searchbox")
                .check(C::focused("@Find an animal")).check(C::selected("Cat")),
            s("type:d", "Filter the options"),
            s("key:Escape", "Clear the search without changing selection")
                .check(C::caret("|")).check(C::selected("Cat")).check(C::focused("@Find an animal")),
            s("key:Escape", "Escape from the empty search closes the dialog")
                .check(C::no_aria("dialog \"Choose an animal\"")).check(C::focused("@Open animal chooser")),
            s("click:#Arg::EscapeKeeps", "Restore the default selection behavior"),
            s("click:Open animal chooser", "Open again with an initially selected option").check(C::selected("Cat")),
            s("type:d", "Filter again"),
            s("key:Escape", "Clear the query first").check(C::caret("|")).check(C::selected("Cat")),
            s("key:Escape", "Clear the selection next").check(C::text("#Ids::Value", "Selected: 0"))
                .check(C::aria("dialog \"Choose an animal\"")),
            s("key:Escape", "Close only after input and selection are empty")
                .check(C::no_aria("dialog \"Choose an animal\"")).check(C::focused("@Open animal chooser")),
        ]);
    }

    #[test]
    fn autocomplete_searchbox_points_to_its_list_and_supplies_keyboard_hints() {
        play(Story::Listbox, [searching("click:a search field"), vec![
            see("The focused searchbox exposes its suggestions and keyboard hints")
                .check(C::aria("searchbox \"Find an animal\"")).check(C::controls(FIELD, "listbox", "Favorite animal"))
                .check(C::says(FIELD, "autocomplete list")).check(C::search_keyboard()).check(C::active(FIELD)),
        ]].concat());
    }

    #[test]
    fn a_roving_autocomplete_leaves_arrow_keys_with_the_searchbox() {
        play(Story::Listbox, [searching("click:Search with independent option focus"), vec![
            see("Search and the list keep separate focus")
                .check(C::aria("searchbox \"Find an animal\"")).check(C::active(FIELD))
                .check(C::controls(FIELD, "listbox", "Favorite animal"))
                .check(C::says(FIELD, "autocomplete list")).check(C::search_keyboard()),
            s("key:Down", "Down leaves the field focused without an active option")
                .check(C::active(FIELD)).check(C::focused("@Find an animal")),
            s("type:dog", "Typing filters the list without moving focus or highlighting an option")
                .check(C::caret("dog|")).check(C::active(FIELD)).check(C::shows("@Dog")).check(C::hides("@Cat")),
            s("key:Tab", "Tab moves actual focus to the matching option").check(C::focused("@Dog")),
        ]].concat());
    }

    #[test]
    fn autocomplete_can_leave_the_first_match_unhighlighted_until_navigation() {
        play(Story::Listbox, [searching("click:Search without automatic highlighting"), vec![
            s("type:dog", "Filter to one option without automatically highlighting it")
                .check(C::caret("dog|")).check(C::active(FIELD)).check(C::shows("@Dog")).check(C::hides("@Cat")),
            s("key:Down", "Keyboard navigation still highlights the first match")
                .check(C::active("Dog")).check(C::focused("@Find an animal")),
        ]].concat());
    }

    #[test]
    fn pasting_into_the_searchbox_clears_the_highlight_until_an_arrow() {
        play(Story::Listbox, [searching("click:a search field"), vec![
            s("type:a", "Type a search prefix and highlight its first result")
                .check(C::active("Cat")).check(C::caret("a|")),
            s("paste:n", "Paste a continuation that still matches")
                .check(C::active(FIELD)).check(C::caret("an|")).check(C::shows("@Kangaroo")).check(C::hides("@Cat")),
            s("key:Down", "Down starts at the first valid result of the pasted query")
                .check(C::active("Kangaroo")).check(C::focused("@Find an animal")),
        ]].concat());
    }

    #[test]
    fn autocomplete_clear_button_empties_the_search_and_restores_input_focus() {
        play(Story::Listbox, [searching("click:a search field"), vec![
            s("type:dog", "Narrow the list to Dog")
                .check(C::caret("dog|")).check(C::hides("@Cat")).check(C::aria("button \"Clear search\"")),
            s("click:@Clear search", "Clear the query using its named button")
                .check(C::caret("|")).check(C::focused("@Find an animal")).check(C::active(FIELD))
                .check(C::shows("@Cat")).check(C::hides("@Clear search")),
        ]].concat());
    }

    #[test]
    fn enter_opens_the_highlighted_autocomplete_link_without_moving_input_focus() {
        play(Story::Listbox, [vec![s("click:#Arg::Links", "Use links for the search results")], searching("click:a search field"), vec![
            s("type:dog", "Filter to Dog and highlight its link")
                .check(C::active("Dog")).check(C::href("Dog", DOG_URL)).check(C::opened_exactly("")),
            s("key:Enter", "Open only that destination and preserve focus on the input")
                .check(C::opened_exactly(DOG_URL)).check(C::focused("@Find an animal")).check(C::text("#Ids::Value", "Selected: 0")),
        ]].concat());
    }

    #[test]
    fn checked_starts_with_every_enabled_option_selected_and_can_be_cleared() {
        play(Story::Listbox, vec![
            see("Start with an empty selection")
                .check(C::checked("#Arg::Checked", false)).check(C::text("#Ids::Value", "Selected: 0")),
            s("click:#Arg::Checked", "Select all enabled animals immediately")
                .check(C::checked("#Arg::Checked", true)).check(C::text("#Ids::Value", "Selected: all"))
                .check(C::selected("Cat")).check(C::selected("Dog")).check(C::selected("Kangaroo")).check(C::selected("Snake"))
                .check(C::says("Panda", "disabled")).check(C::never_says("Panda", "selected")),
            s("click:#Arg::Checked", "Return to the empty selection")
                .check(C::checked("#Arg::Checked", false)).check(C::text("#Ids::Value", "Selected: 0"))
                .check(C::never_says("Cat", "selected")).check(C::never_says("Dog", "selected"))
                .check(C::never_says("Kangaroo", "selected")).check(C::never_says("Snake", "selected")),
        ]);
    }

    fn searching_with_every_animal_selected() -> Vec<Step> {
        vec![
            s("click:a search field", "Add a search field"),
            s("click:#Arg::Checked", "Start with select-all active"),
            s("click:Select all animals", "Focus the preceding button")
                .check(C::selected("Cat")).check(C::selected("Dog")).check(C::selected("Kangaroo")).check(C::selected("Snake"))
                .check(C::says("Panda", "disabled")).check(C::never_says("Panda", "selected")),
            s("key:Tab", "Focus the search field").check(C::focused("@Find an animal")),
        ]
    }

    #[test]
    fn toggling_in_a_filtered_list_preserves_hidden_selections() {
        play(Story::Listbox, [searching_with_every_animal_selected(), vec![
            s("type:a", "Hide Dog while leaving the matching options selected")
                .check(C::hides("@Dog")).check(C::active("Cat")).check(C::selected("Cat")).check(C::selected("Kangaroo")),
            s("key:Down", "Move to Kangaroo").check(C::active("Kangaroo")),
            s("key:Enter", "Deselect the focused option").check(C::never_says("Kangaroo", "selected"))
                .check(C::text("#Ids::Value", "Selected: 3")),
            s("key:Backspace", "Clear the filter and check the full selection")
                .check(C::selected("Cat")).check(C::selected("Dog")).check(C::selected("Snake"))
                .check(C::never_says("Kangaroo", "selected")).check(C::never_says("Panda", "selected")),
        ]].concat());
    }

    #[test]
    fn filtering_without_toggling_keeps_select_all_active() {
        play(Story::Listbox, [searching_with_every_animal_selected(), vec![
            s("type:dog", "Show only Dog").check(C::selected("Dog")).check(C::hides("@Cat"))
                .check(C::hides("@Kangaroo")).check(C::hides("@Snake")).check(C::text("#Ids::Value", "Selected: all")),
            s("key:ctrl-a", "Select the search text"),
            s("key:Backspace", "Clear the filter without changing the selection")
                .check(C::selected("Cat")).check(C::selected("Dog")).check(C::selected("Kangaroo")).check(C::selected("Snake"))
                .check(C::never_says("Panda", "selected")).check(C::text("#Ids::Value", "Selected: all")),
        ]].concat());
    }

    #[test]
    fn filtered_section_toggles_keep_the_other_sections_selected() {
        play(Story::Listbox, [vec![s("click:#Arg::Sections", "Divide the options into two named sections")],
            searching_with_every_animal_selected(), vec![
                s("type:a", "Filter the named sections while retaining their matches")
                    .check(C::aria("group \"Mammals\"")).check(C::aria("group \"Other animals\"")).check(C::hides("@Dog")),
                s("key:Down", "Move to Kangaroo").check(C::active("Kangaroo")),
                s("key:Enter", "Deselect Kangaroo"),
                s("type:t", "Filter away the second section")
                    .check(C::no_aria("group \"Other animals\"")).check(C::selected("Cat")),
                s("key:ctrl-a", "Select the search text"),
                s("key:Backspace", "Both sections return with their other selections")
                    .check(C::aria("group \"Other animals\"")).check(C::selected("Cat")).check(C::selected("Dog"))
                    .check(C::selected("Snake")).check(C::never_says("Kangaroo", "selected")),
            ]].concat());
    }

    #[test]
    fn multiple_filter_toggle_and_clear_cycles_preserve_selection() {
        play(Story::Listbox, [searching_with_every_animal_selected(), vec![
            s("type:a", "Apply the first filter"),
            s("key:Down", "Move to Kangaroo").check(C::active("Kangaroo")),
            s("key:Enter", "Deselect Kangaroo"),
            s("key:Backspace", "Clear the first filter").check(C::selected("Dog")).check(C::never_says("Kangaroo", "selected")),
            s("type:dog", "Apply a different filter").check(C::active("Dog")).check(C::selected("Dog")),
            s("key:Enter", "Deselect Dog").check(C::text("#Ids::Value", "Selected: 2")),
            s("key:ctrl-a", "Select the search text"),
            s("key:Backspace", "Clear the second filter")
                .check(C::selected("Cat")).check(C::selected("Snake")).check(C::never_says("Dog", "selected"))
                .check(C::never_says("Kangaroo", "selected")),
        ]].concat());
    }

    #[test]
    fn filtered_select_all_omits_disabled_options_when_materialized() {
        play(Story::Listbox, [searching_with_every_animal_selected(), vec![
            s("type:an", "Show Kangaroo and disabled Panda")
                .check(C::selected("Kangaroo")).check(C::says("Panda", "disabled"))
                .check(C::never_says("Panda", "selected")).check(C::hides("@Dog")),
            s("key:Enter", "Deselect Kangaroo and turn select-all into explicit keys")
                .check(C::active("Kangaroo")).check(C::text("#Ids::Value", "Selected: 3")),
            s("key:ctrl-a", "Select the search text"),
            s("key:Backspace", "Reveal the other options")
                .check(C::selected("Cat")).check(C::selected("Dog")).check(C::selected("Snake"))
                .check(C::never_says("Panda", "selected")).check(C::never_says("Kangaroo", "selected")),
        ]].concat());
    }

    /// RA Autocomplete: should support keyboard navigation
    #[test]
    fn arrows_move_the_highlight_and_focus_stays() {
        play(Story::Listbox, [
            searching("click:a search field"),
            vec![
                see("The searchbox has focus before an option is highlighted").check(C::active(FIELD)),
                s("key:Down", "Down highlights the first option").check(C::active("Cat")),
                s("key:Down", "Down").check(C::active("Dog")),
                s("key:Down", "Down").check(C::active("Kangaroo")),
                s("key:Up", "Up").check(C::active("Dog")).check(C::focused("@Find an animal")),
            ],
            code_says(&[".search(query).autocomplete()"]),
        ].concat());
    }

    /// RA Autocomplete: should clear the focused key when using ArrowLeft
    /// and ArrowRight but preserves it internally for future keyboard
    /// operations
    #[test]
    fn left_and_right_put_the_highlight_aside() {
        play(Story::Listbox, [
            searching("click:a search field"),
            vec![
                s("type:a", "Type a: Cat first").check(C::active("Cat")),
                s("key:Left", "Left moves the caret; no option is highlighted").check(C::active(FIELD)),
                s("key:Down", "Down goes on from Cat").check(C::active("Kangaroo")),
                s("key:Right", "Right too").check(C::active(FIELD)),
                s("key:Up", "Up goes back from Kangaroo").check(C::active("Cat")).check(C::focused("@Find an animal")),
            ],
        ].concat());
    }

    /// RA Autocomplete: should not move the text input cursor when using
    /// Home/End/ArrowUp/ArrowDown
    #[test]
    fn the_lists_keys_leave_the_caret() {
        play(Story::Listbox, [
            searching("click:a search field"),
            vec![
                s("type:kan", "Type \"kan\"").check(C::caret("kan|")).check(C::active("Kangaroo")),
                s("key:Left", "Left moves the caret").check(C::caret("ka|n")),
                s("key:Home", "Home leaves it").check(C::caret("ka|n")),
                s("key:End", "End too").check(C::caret("ka|n")),
                s("key:Down", "Down too").check(C::caret("ka|n")).check(C::active("Kangaroo")),
                s("key:Up", "And Up").check(C::caret("ka|n")),
            ],
        ].concat());
    }

    /// RA Autocomplete: should completely clear the focused key when
    /// Backspacing
    #[test]
    fn a_deletion_takes_the_highlight_off() {
        play(Story::Listbox, [
            searching("click:a search field"),
            vec![
                s("type:d", "D: Dog").check(C::active("Dog")),
                s("key:Backspace", "Backspace: nothing highlighted").check(C::active(FIELD)).check(C::shows("Cat")),
                s("key:Down", "Down starts at the top").check(C::active("Cat")),
            ],
        ].concat());
    }

    /// RA Autocomplete: should maintain the newest focused item as the
    /// activedescendant if set after autofocusing the first option
    #[test]
    fn down_after_typing_goes_on_from_the_first_match() {
        play(Story::Listbox, [
            searching("click:a search field"),
            vec![
                s("type:a", "A: Cat first").check(C::active("Cat")).check(C::hides("Dog")),
                s("key:Down", "Down: the next match").check(C::active("Kangaroo")),
            ],
        ].concat());
    }

    /// RA Autocomplete: should focus the input when clicking on an item;
    /// should move focus to the input field if clicking on a menu item via
    /// mouse
    #[test]
    fn a_press_on_an_option_leaves_focus_in_the_field() {
        play(Story::Listbox, [
            searching("click:a search field"),
            vec![
                s("click:Kangaroo", "Press Kangaroo").check(C::text("#Ids::Value", "Selected: 1")).check(C::focused("@Find an animal")),
                s("key:Down", "The keys go on from it").check(C::active("Snake")),
            ],
        ].concat());
    }

    /// RA Autocomplete: should support default value
    #[test]
    fn a_query_to_start_with() {
        play(Story::Listbox, [
            searching("click:one starting with a"),
            vec![
                see("Only the matches of \"a\" show").check(C::shows("Kangaroo")).check(C::hides("Dog")),
                s("key:End", "To the field's end"),
                s("type:n", "\"an\"").check(C::shows("Kangaroo")).check(C::hides("Cat")),
            ],
            code_says(&["starting \"a\""]),
        ].concat());
    }

    /// RA Autocomplete: supports multiple selection: should trigger the
    /// wrapped element's onSelectionChange when hitting Enter
    #[test]
    fn enter_toggles_in_a_multiple_selection() {
        play(Story::Listbox, [
            searching("click:a search field"),
            vec![
                s("key:Down", "Move to the first option").check(C::active("Cat")),
                s("key:Enter", "Enter selects Cat").check(C::text("#Ids::Value", "Selected: 1")).check(C::aria("option \"Cat\" [selected]")),
                s("key:Down", "Down to Dog"),
                s("key:Enter", "Enter adds it").check(C::text("#Ids::Value", "Selected: 2")),
                s("key:Up", "Up to Cat"),
                s("key:Enter", "Enter takes Cat out").check(C::text("#Ids::Value", "Selected: 1")).check(C::aria("option \"Dog\" [selected]")),
            ],
        ].concat());
    }

    /// RA Autocomplete: should not autofocus the first item if
    /// backspacing from a list state where there are only disabled items
    #[test]
    fn only_a_disabled_match_then_a_deletion() {
        play(Story::Listbox, [
            searching("click:a search field"),
            vec![
                s("type:p", "P: only Panda, disabled").check(C::active(FIELD)).check(C::hides("Cat")),
                s("key:Backspace", "Backspace: all again, nothing highlighted").check(C::shows("Cat")).check(C::active(FIELD)),
                s("key:Down", "Down highlights the first").check(C::active("Cat")),
            ],
        ].concat());
    }


    /// Into the listbox from the button before it, as React Aria's tests
    /// Tab into it: the first option, or the selected one, takes focus.
    fn tab_in() -> Vec<Step> {
        vec![s("click:Clear selection", "Start at the button before the list"), s("key:Tab", "Tab into the list")]
    }

    /// RA ListBox: should support disabled state; should support isDisabled
    /// prop on items
    #[test]
    fn a_disabled_option_is_passed_over() {
        play(Story::Listbox, [
            vec![see("Panda is disabled").check(C::aria("option \"Panda\" [disabled]")),
                s("click:Panda", "Pressing it selects nothing").check(C::text("#Ids::Value", "Selected: 0"))],
            tab_in(),
            vec![
                s("key:End", "End goes to the last").check(C::active("Snake")),
                s("key:Up", "Up passes Panda").check(C::active("Kangaroo")),
                s("key:Down", "And Down").check(C::active("Snake")),
            ],
        ].concat());
    }

    /// RA ListBox: should support empty state
    #[test]
    fn an_empty_listbox_says_so() {
        play(Story::Listbox, [
            vec![s("click:#Arg::Empty", "No animals").check(C::shows("No animals")).check(C::aria("status"))],
            code_says(&[".empty(\"No animals\")"]),
        ].concat());
    }

    /// RA ListBox: should support horizontal orientation
    #[test]
    fn horizontal() {
        play(Story::Listbox, [
            vec![s("click:#Arg::Horizontal", "Lay it out in a row")],
            tab_in(),
            vec![
                see("Cat has focus").check(C::active("Cat")),
                s("key:Right", "Right moves on").check(C::active("Dog")),
                s("key:Right", "And on").check(C::active("Kangaroo")),
                s("key:Left", "Left moves back").check(C::active("Dog")),
            ],
            code_says(&[".orientation(Orientation::Horizontal)"]),
        ].concat());
    }

    /// RA ListBox: should support focus ring
    #[test]
    fn an_option_focused_by_keys_shows_a_ring() {
        play(Story::Listbox, [
            tab_in(),
            vec![
                see("Tab's focus shows a ring").check(C::ring("@Cat", true)),
                s("key:Down", "As do the arrows'").check(C::ring("@Dog", true)),
                s("click:Kangaroo", "A click's does not").check(C::ring("@Kangaroo", false)),
            ],
        ].concat());
    }

    /// RA ListBox: should support grid layout; should support keyboard
    /// navigation across grid layout via the test util
    #[test]
    fn a_grid_layout_moves_in_two_dimensions() {
        play(Story::Listbox, [
            vec![s("click:#Arg::GridLayout", "Two to a line")],
            tab_in(),
            vec![
                see("Cat has focus").check(C::active("Cat")),
                s("key:Down", "Down goes a line down").check(C::active("Kangaroo")),
                s("key:Left", "Left goes back one").check(C::active("Dog")),
                s("key:Left", "And another").check(C::active("Cat")),
                s("key:Right", "Right goes on").check(C::active("Dog")),
                s("key:Up", "Up from the first line stays").check(C::active("Dog")),
            ],
            code_says(&[".grid_layout(2)"]),
        ].concat());
    }

    /// RA ListBox: should support horizontal grid layout
    #[test]
    fn a_horizontal_grid_layout_runs_in_columns() {
        play(Story::Listbox, [
            vec![s("click:#Arg::GridLayout", "Two to a column"), s("click:#Arg::Horizontal", "Columns across")],
            tab_in(),
            vec![
                s("key:Right", "Right goes a column on").check(C::active("Kangaroo")),
                s("key:Up", "Up goes back one").check(C::active("Dog")),
                s("key:Up", "And another").check(C::active("Cat")),
                s("key:Down", "Down goes on").check(C::active("Dog")),
            ],
            code_says(&[".grid_layout(2)", ".orientation(Orientation::Horizontal)"]),
        ].concat());
    }

    /// RA ListBox: should support virtualizer
    #[test]
    fn a_long_list_says_where_each_option_is() {
        play(Story::Listbox, [
            vec![s("click:#Arg::Long", "Two hundred animals, the ones in view mounted").check(C::position("Cat", 1, 200)).check(C::position("Dog", 2, 200)).check(C::hides("Animal 200"))],
            tab_in(),
            vec![
                s("key:End", "End mounts the last and focuses it").check(C::active("Animal 200")).check(C::position("Animal 200", 200, 200)),
                s("key:Home", "Home goes back").check(C::active("Cat")),
            ],
            code_says(&[".virtualized(32.0)"]),
        ].concat());
    }

    /// RA useSelectableCollection: navigates by page with PageDown and
    /// PageUp
    #[test]
    fn page_keys_move_by_what_is_in_view() {
        play(Story::Listbox, [
            vec![s("click:#Arg::Long", "A long list, 200 px tall")],
            tab_in(),
            vec![
                s("key:PageDown", "A page down").check(C::active("Animal 7")),
                s("key:PageDown", "Another").check(C::active("Animal 13")),
                s("key:PageUp", "And back up").check(C::active("Animal 7")),
                s("key:PageUp", "To the top").check(C::active("Cat")),
            ],
        ].concat());
    }

    /// RA ListBox: should prevent Esc from clearing selection if
    /// escapeKeyBehavior is "none"
    #[test]
    fn escape_clears_unless_told_not_to() {
        play(Story::Listbox, [
            vec![
                s("click:Cat", "Select Cat").check(C::aria("option \"Cat\" [selected]")),
                s("key:Escape", "Escape clears it").check(C::text("#Ids::Value", "Selected: 0")),
                s("click:#Arg::EscapeKeeps", "Keep the selection on Escape"),
                s("click:Dog", "Select Dog").check(C::text("#Ids::Value", "Selected: 1")),
                s("key:Escape", "Escape keeps it").check(C::text("#Ids::Value", "Selected: 1")),
            ],
            code_says(&[".escape(Escape::Keep)"]),
        ].concat());
    }

    /// RA ListBox: should trigger onAction on double click if
    /// selectionBehavior="replace"
    #[test]
    fn a_double_click_acts_when_a_click_replaces() {
        play(Story::Listbox, [
            vec![
                s("click:#Arg::Replace", "Clicks replace the selection"),
                s("click:#Arg::Actions", "Options have an action"),
                s("click:Dog", "A click selects").check(C::aria("option \"Dog\" [selected]")).check(C::text("#Ids::Count", "No action yet")),
                s("click:Dog", "A second click soon after acts").check(C::text("#Ids::Count", "Dog")),
            ],
            code_says(&[".behavior(Behavior::Replace)", ".on_action("]),
        ].concat());
    }

    /// RA ListBox: selectionBehavior="replace" (keyboard): should perform
    /// replace selection in highlight mode when not using modifier keys;
    /// should perform toggle selection in highlight mode when using
    /// modifier keys
    #[test]
    fn replace_without_modifiers_toggle_with_them() {
        play(Story::Listbox, [
            vec![s("click:#Arg::Replace", "Replace behavior"), s("click:Windows", "Keys as Windows takes them, whatever runs the test")],
            tab_in(),
            vec![
                s("key:Down", "Down selects Dog alone").check(C::aria("option \"Dog\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:ctrl-Down", "Control moves without selecting").check(C::active("Kangaroo")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:ctrl-Space", "Control+Space adds Kangaroo").check(C::aria("option \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 2")),
                s("key:ctrl-Space", "And takes it back").check(C::text("#Ids::Value", "Selected: 1")),
                s("key:Up", "A bare arrow replaces again").check(C::aria("option \"Dog\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
            ],
        ].concat());
    }

    /// RA useSelectableCollection: focuses first/last selected item on focus
    /// enter and does not change the selection
    #[test]
    fn focus_enters_on_the_selected_items() {
        play(Story::Listbox, [
            vec![
                s("click:#Arg::Preselected", "Start with Dog and Kangaroo selected").check(C::text("#Ids::Value", "Selected: 2")),
                s("click:#Ids::ControlsTab", "Go to the tab after the list"),
                s("key:shift-Tab", "Shift+Tab enters on the last selected").check(C::active("Kangaroo")).check(C::text("#Ids::Value", "Selected: 2")),
            ],
            code_says(&["Picked::from_iter([1, 2])"]),
            vec![
                s("click:#Arg::Preselected", "Start with nothing"),
                s("click:#Arg::Preselected", "And again with Dog and Kangaroo"),
                s("click:Select Dog and Kangaroo", "The button before the list selects them again"),
                s("key:Tab", "Tab enters on the first selected").check(C::active("Dog")).check(C::text("#Ids::Value", "Selected: 2")),
            ],
        ].concat());
    }

    /// RA useSelectableCollection: selects the first item it focuses if
    /// selectOnFocus; does not change the selection when autofocusing an
    /// already selected collection
    #[test]
    fn focus_selects_when_selection_follows_focus() {
        play(Story::Listbox, [
            vec![s("click:#Arg::Replace", "Selection follows focus")],
            tab_in(),
            vec![
                see("Tabbing in selects Cat").check(C::active("Cat")).check(C::aria("option \"Cat\" [selected]")),
                s("key:End", "End selects Snake alone").check(C::aria("option \"Snake\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:shift-Tab", "Out to the button"),
                s("key:Tab", "And back: focus returns to Snake").check(C::active("Snake")).check(C::aria("option \"Snake\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
            ],
        ].concat());
    }

    /// RA useSelectableCollection: can navigate without replacing the
    /// selection in multiple selection selectOnFocus
    #[test]
    fn control_arrows_keep_the_selection() {
        play(Story::Listbox, [
            vec![s("click:#Arg::Replace", "Selection follows focus"), s("click:Windows", "Keys as Windows takes them, whatever runs the test")],
            tab_in(),
            vec![
                s("key:ctrl-Down", "Control+Down moves focus alone").check(C::active("Dog")).check(C::aria("option \"Cat\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:ctrl-Down", "Again").check(C::active("Kangaroo")).check(C::text("#Ids::Value", "Selected: 1")),
            ],
        ].concat());
    }

    /// RA ListBox keyboard modifier keys > mac: should not navigate when
    /// using unsupported modifier keys
    #[test]
    fn mac_unsupported_modifiers_do_not_move() {
        play(Story::Listbox, [
            vec![s("click:none", "Nothing to select"), s("click:Mac", "Keys as a Mac takes them, whatever runs the test")],
            tab_in(),
            vec![
                s("key:Down", "Down moves").check(C::active("Dog")),
                s("key:cmd-Down", "Command+Down does not").check(C::active("Dog")),
                s("key:cmd-Up", "Command+Up does not").check(C::active("Dog")),
                s("key:ctrl-Home", "Control+Home does not").check(C::active("Dog")),
            ],
        ].concat());
    }

    /// RA ListBox keyboard modifier keys > mac > multiple selection,
    /// replace behavior: replaces selection as focus moves with arrow
    /// keys; navigates focus without changing selection when Alt is held;
    /// extends selection when Shift is held; replaces selection with Home
    /// and End
    #[test]
    fn mac_replace_behavior() {
        play(Story::Listbox, [
            vec![s("click:#Arg::Replace", "Replace behavior"), s("click:Mac", "Keys as a Mac takes them, whatever runs the test")],
            tab_in(),
            vec![
                s("key:shift-Down", "Shift+Down extends from Cat").check(C::active("Dog")).check(C::aria("option \"Cat\" [selected]")).check(C::text("#Ids::Value", "Selected: 2")),
                s("key:Down", "Down selects Kangaroo alone").check(C::active("Kangaroo")).check(C::aria("option \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:alt-Up", "Option+Up moves focus alone").check(C::active("Dog")).check(C::aria("option \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:End", "End replaces").check(C::active("Snake")).check(C::aria("option \"Snake\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:Home", "Home replaces").check(C::active("Cat")).check(C::aria("option \"Cat\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
            ],
        ].concat());
    }

    /// RA ListBox keyboard modifier keys > mac: selects all with Mod+A
    /// (Meta); extends selection with Meta+Shift+End and Meta+Shift+Home;
    /// does not select all with Mod+A when selection mode is single
    #[test]
    fn mac_select_all_and_extend_to_the_ends() {
        play(Story::Listbox, [
            vec![s("click:Mac", "Keys as a Mac takes them, whatever runs the test")],
            tab_in(),
            vec![
                s("key:ctrl-a", "Control+A is not select-all on a Mac").check(C::text("#Ids::Value", "Selected: 0")),
                s("key:cmd-a", "Command+A selects all").check(C::text("#Ids::Value", "Selected: all")),
                s("click:Clear selection", "Clear it"),
                s("key:Tab", "Back in"),
                s("key:cmd-shift-End", "Command+Shift+End extends to the end").check(C::active("Snake")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:cmd-shift-Home", "Command+Shift+Home extends back to the start").check(C::active("Cat")).check(C::text("#Ids::Value", "Selected: 4")),
                s("click:single", "Single selection"),
            ],
            tab_in(),
            vec![s("key:cmd-a", "Command+A selects nothing").check(C::text("#Ids::Value", "Selected: 0"))],
        ].concat());
    }

    /// RA ListBox keyboard modifier keys > windows: should not navigate
    /// when using unsupported modifier keys; navigates focus when Control
    /// is held (non-contiguous)
    #[test]
    fn windows_modifiers() {
        play(Story::Listbox, [
            vec![s("click:Windows", "Keys as Windows takes them, whatever runs the test")],
            tab_in(),
            vec![
                s("key:Down", "Down moves").check(C::active("Dog")),
                s("key:cmd-Down", "The Windows key with Down does not").check(C::active("Dog")),
                s("key:ctrl-Down", "Control+Down moves without selecting").check(C::active("Kangaroo")).check(C::text("#Ids::Value", "Selected: 0")),
            ],
        ].concat());
    }

    /// RA ListBox keyboard modifier keys > windows: extends selection with
    /// Control+Shift+End and Control+Shift+Home; selects all with Mod+A
    /// (Control)
    #[test]
    fn windows_select_all_and_extend_to_the_ends() {
        play(Story::Listbox, [
            vec![s("click:Windows", "Keys as Windows takes them, whatever runs the test")],
            tab_in(),
            vec![
                s("key:cmd-a", "The Windows key with A is not select-all").check(C::text("#Ids::Value", "Selected: 0")),
                s("key:ctrl-a", "Control+A selects all").check(C::text("#Ids::Value", "Selected: all")),
                s("click:Clear selection", "Clear it"),
                s("key:Tab", "Back in"),
                s("key:ctrl-shift-End", "Control+Shift+End extends to the end").check(C::active("Snake")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:ctrl-shift-Home", "Control+Shift+Home extends back to the start").check(C::active("Cat")).check(C::text("#Ids::Value", "Selected: 4")),
            ],
        ].concat());
    }

    /// Typing finds an option by its first letters; the same letter again
    /// goes on to the next.
    #[test]
    fn typing_finds_an_option() {
        play(Story::Listbox, [
            vec![s("click:single", "Single selection")],
            tab_in(),
            vec![
                s("key:k", "K finds Kangaroo").check(C::active("Kangaroo")),
                s("wait:1100", "A pause ends the search"),
                s("key:s", "S finds Snake").check(C::active("Snake")),
                s("key:Space", "Space during the search is part of it: nothing selected").check(C::text("#Ids::Value", "Selected: 0")),
                s("wait:1100", "A pause ends it"),
                s("key:Space", "Now Space selects").check(C::aria("option \"Snake\" [selected]")),
            ],
        ].concat());
    }

    /// Drag to reorder on, then into the list as `tab_in` does.
    fn reorder_on() -> Vec<Step> {
        [vec![s("click:reorder", "Drag and drop: reorder").check(C::shows("Cat"))], tab_in()].concat()
    }

    /// RA ListBox drag and drop: should support draggable items; should
    /// render drop indicators; should not skip drop positions before/after
    /// a disabled item. RA useDraggableCollection keyboard: should drag a
    /// single item. RA useDroppableCollection keyboard: should perform
    /// basic drag and drop; should support arrow key navigation; should
    /// default to before the selected items if the last focused item is
    /// the first selected item. RA DropTargetKeyboardNavigation: sanity
    /// test collection; should navigate forward vertically; should
    /// navigate backward vertically. RA useDrag and useDrop keyboard:
    /// should perform basic drag and drop.
    #[test]
    fn options_reorder_from_the_keyboard() {
        play(Story::Listbox, [
            vec![s("click:none", "Nothing to select"), s("click:reorder", "Drag and drop: reorder")],
            vec![s("click:Cat", "Pick a drag up at Cat")],
            vec![
                s("key:Enter", "Enter starts a drag, its target after Cat").check(C::announced("Started dragging.")).check(C::active("Insert between Cat and Dog")),
                s("key:Down", "Down: the next place it could go").check(C::active("Insert between Dog and Kangaroo")),
                s("key:Down", "Beside a disabled option is a place too").check(C::active("Insert between Kangaroo and Panda")),
                s("key:Down", "And after it").check(C::active("Insert between Panda and Snake")),
                s("key:Up", "Up goes back").check(C::active("Insert between Kangaroo and Panda")),
                s("key:Up", "And back").check(C::active("Insert between Dog and Kangaroo")),
                s("key:Up", "Before Cat too").check(C::active("Insert between Cat and Dog")).check(C::hides("Drop on Cat")),
                s("key:Down", "Down again").check(C::active("Insert between Dog and Kangaroo")),
                s("key:Enter", "Enter drops it there").check(C::announced("Drop complete.")).check(C::position("Cat", 2, 5)).check(C::position("Dog", 1, 5))
                    .check(C::active("Cat")),
            ],
            code_says(&[".on_reorder("]),
        ].concat());
    }

    /// RA useDrag and useDrop keyboard: should cancel the drag when
    /// pressing the escape key. RA DropTargetKeyboardNavigation (Home and
    /// End): useDroppableCollection keyboard supports Home and End.
    #[test]
    fn escape_cancels_a_keyboard_drag() {
        play(Story::Listbox, [
            vec![s("click:none", "Nothing to select"), s("click:reorder", "Drag and drop: reorder"), s("click:Dog", "At Dog")],
            vec![
                s("key:Enter", "Start a drag").check(C::active("Insert between Dog and Kangaroo")),
                s("key:End", "End: after the last").check(C::active("Insert after Snake")),
                s("key:Home", "Home: before the first").check(C::active("Insert before Cat")),
                s("key:Escape", "Escape puts it back").check(C::announced("Drop canceled.")).check(C::position("Dog", 2, 5)).check(C::active("Dog")),
            ],
        ].concat());
    }

    /// RA useDraggableCollection native drag and drop: should drag a
    /// single item. RA useDroppableCollection native drag and drop: should
    /// perform basic drag and drop.
    #[test]
    fn options_reorder_by_the_pointer() {
        play(Story::Listbox, [
            reorder_on(),
            vec![
                s("drag:Cat -> Kangaroo @bottom", "Drag Cat below Kangaroo").check(C::position("Cat", 3, 5)).check(C::position("Dog", 1, 5)),
                s("drag:Snake -> Dog @top", "Snake above Dog").check(C::position("Snake", 1, 5)),
                see("No indicator is left").check(C::hides("drop indicator")),
            ],
        ].concat());
    }

    /// RA GridList drag and drop: after touch selection, should drag after
    /// long pressing.
    #[test]
    fn a_long_press_drags_by_touch() {
        play(Story::Listbox, [
            reorder_on(),
            vec![s("long-press-drag:Dog -> Snake @bottom", "Hold Dog, then move it below Snake").check(C::position("Dog", 5, 5))],
        ].concat());
    }

    /// RA useDraggableCollection native drag and drop: should drag
    /// multiple selected items; keyboard: should drag multiple selected
    /// items.
    #[test]
    fn a_drag_carries_the_selection() {
        play(Story::Listbox, [
            vec![s("click:reorder", "Drag and drop: reorder"), s("click:Cat", "Select Cat"), s("click:Dog", "And Dog")],
            vec![
                s("drag:Dog -> Snake @bottom", "Drag them both below Snake").check(C::position("Cat", 4, 5)).check(C::position("Dog", 5, 5)),
                s("key:Enter", "From the keyboard too").check(C::announced("Started dragging.")),
                s("key:Home", "To the start").check(C::active("Insert before Kangaroo")),
                s("key:Enter", "Drop").check(C::position("Cat", 1, 5)).check(C::position("Dog", 2, 5)),
            ],
        ].concat());
    }

    #[test]
    fn an_option_can_receive_a_keyboard_drop_on_it() {
        play(Story::Listbox, vec![
            s("click:drop on options", "Make the destination's options accept drops"),
            s("click:@Cat", "Focus the source option"),
            s("key:Enter", "Start a drag and focus the first receiving option")
                .check(C::active("Drop on Dog")).check(C::text("#Ids::Value", "Drops: 0")),
            s("key:Enter", "Drop on Dog rather than inserting before it")
                .check(C::text("#Ids::Value", "Drops: 1")).check(C::text("#Ids::Count", "Dog"))
                .check(C::announced("Drop complete.")),
        ]);
    }

    #[test]
    fn a_list_accepts_a_keyboard_drop_on_its_root() {
        play(Story::Listbox, vec![
            s("click:drop on a list", "Make the destination itself accept drops"),
            s("click:@Cat", "Focus the source option"),
            s("key:Enter", "The root drop target gets keyboard focus").check(C::active("Drop on")),
            s("key:Enter", "Drop on the list as a whole").check(C::text("#Ids::Value", "Drops: 1"))
                .check(C::text("#Ids::Count", "No action yet")).check(C::announced("Drop complete.")),
        ]);
    }

    #[test]
    fn a_list_accepts_a_root_drop_while_its_first_page_is_loading() {
        play(Story::Listbox, vec![
            s("click:drop into a loading list", "Start loading the empty destination")
                .check(C::aria("option \"Loading more…\"")),
            s("click:@Cat", "Focus the source option"),
            s("key:Enter", "The loading indicator does not receive the drag")
                .check(C::active("Drop on")).check(C::aria("option \"Loading more…\"")),
            s("key:Enter", "Drop on the list root while it is still loading")
                .check(C::text("#Ids::Value", "Drops: 1")).check(C::announced("Drop complete."))
                .check(C::aria("option \"Loading more…\"")),
        ]);
    }

    #[test]
    fn a_drag_held_at_the_bottom_keeps_scrolling_without_pointer_movement() {
        play(Story::Listbox, vec![
            s("click:scroll while dragging", "A separate virtualized destination starts at its first options")
                .check(C::shows("Dog")).check(C::hides("Animal 20")),
            s("drag-hold:@Cat -> #Ids::Subject @bottom", "Hold the drag at the bottom edge of the destination"),
            s("wait:0", "The viewport continues through options while the pointer stays still")
                .check(C::shows("Animal 20")).check(C::hides("Dog")),
            s("hover:#Ids::Count", "Leave the scrolling edge while remaining in the drag"),
            s("wait:550", "The viewport stops where it was when the pointer left")
                .check(C::shows("Animal 20")).check(C::hides("Dog")),
            s("release", "Releasing outside the destination makes no drop").check(C::text("#Ids::Value", "Drops: 0")),
        ]);
    }

    #[test]
    fn page_keys_move_the_drop_target_in_both_directions() {
        play(Story::Listbox, vec![
            s("click:page through insertion targets", "Use pages of two options"),
            s("click:@Cat", "Focus a source outside the destination"),
            s("key:Enter", "The drag starts at the root target").check(C::active("Drop on")),
            s("key:PageDown", "Move one page from the root").check(C::active("Insert between Panda and Snake")),
            s("key:PageDown", "Move down one more page").check(C::active("Insert between Animal 6 and Animal 7")),
            s("key:PageDown", "Stop at the end of the list").check(C::active("Insert after Animal 7")),
            s("key:PageUp", "Move back one page").check(C::active("Insert between Snake and Animal 6")),
            s("key:PageUp", "Move up another page").check(C::active("Insert between Kangaroo and Panda")),
            s("key:PageUp", "Reach the first option").check(C::active("Insert between Dog and Kangaroo")),
            s("key:PageUp", "Reach the root at the start").check(C::active("Drop on")),
            s("key:Escape", "Cancel the drag").check(C::focused("@Cat")),
        ]);
    }

    #[test]
    fn page_keys_skip_options_that_do_not_accept_drops() {
        play(Story::Listbox, vec![
            s("click:page past unavailable options", "Refuse drops on the second and fifth options"),
            s("click:@Cat", "Focus the source"),
            s("key:Enter", "The initial target is the first option").check(C::active("Drop on Dog")),
            s("key:PageDown", "Move one page down").check(C::active("Drop on Panda")),
            s("key:PageDown", "Skip the fifth option, which refuses the drop").check(C::active("Drop on Animal 7")),
            s("key:PageUp", "Move one page up").check(C::active("Drop on Snake")),
            s("key:PageUp", "Skip the second option, which also refuses the drop").check(C::active("Drop on Dog")),
            s("key:Escape", "Cancel the drag").check(C::focused("@Cat")),
        ]);
    }

    #[test]
    fn page_keys_find_the_nearest_accepting_target_at_unavailable_ends() {
        play(Story::Listbox, vec![
            s("click:page past unavailable ends", "Refuse drops on the first and last options"),
            s("click:@Cat", "Focus the source"),
            s("key:Enter", "Start at the first option that accepts the drop").check(C::active("Drop on Kangaroo")),
            s("key:PageDown", "Move one page down").check(C::active("Drop on Snake")),
            s("key:PageDown", "The last option refuses the drop, so stop just before it").check(C::active("Drop on Animal 6")),
            s("key:PageUp", "Move one page up").check(C::active("Drop on Panda")),
            s("key:PageUp", "The first option refuses the drop, so stop just after it").check(C::active("Drop on Kangaroo")),
            s("key:Escape", "Cancel the drag").check(C::focused("@Cat")),
        ]);
    }

    #[test]
    fn a_pointer_drag_on_an_unselected_option_leaves_the_selection_in_place() {
        play(Story::Listbox, vec![
            s("click:reorder", "Enable reordering"),
            s("click:Dog", "Select Dog"),
            s("click:Kangaroo", "Also select Kangaroo").check(C::text("#Ids::Value", "Selected: 2")),
            s("drag:Cat -> Snake @bottom", "Move the unselected Cat below Snake")
                .check(C::position("Cat", 5, 5)).check(C::position("Dog", 1, 5)).check(C::position("Kangaroo", 2, 5))
                .check(C::selected("Dog")).check(C::selected("Kangaroo")),
        ]);
    }

    #[test]
    fn a_keyboard_drag_on_an_unselected_option_leaves_the_selection_in_place() {
        play(Story::Listbox, vec![
            s("click:reorder", "Enable reordering"),
            s("click:Dog", "Select Dog"),
            s("click:Kangaroo", "Also select Kangaroo").check(C::text("#Ids::Value", "Selected: 2")),
            s("key:Home", "Focus Cat without selecting it").check(C::focused("@Cat"))
                .check(C::text("#Ids::Value", "Selected: 2")),
            s("key:Enter", "Begin dragging Cat").check(C::announced("Started dragging.")),
            s("key:End", "Move the target below Snake").check(C::active("Insert after Snake")),
            s("key:Enter", "Drop Cat alone").check(C::position("Cat", 5, 5)).check(C::position("Dog", 1, 5))
                .check(C::position("Kangaroo", 2, 5)).check(C::selected("Dog")).check(C::selected("Kangaroo")),
        ]);
    }

    /// RA ListBox drag and drop: dropping in another list (RA
    /// useDroppableCollection: should perform basic drag and drop
    /// between collections); RA useDrag and useDrop keyboard: should Tab
    /// forward and skip non drop target elements.
    #[test]
    fn options_move_between_two_lists() {
        play(Story::Listbox, vec![
            s("click:two lists", "Drag and drop: two lists").check(C::position("Cat", 1, 3)).check(C::position("Panda", 1, 2)),
            s("drag:Cat -> Panda @bottom", "Drag Cat into the other list, below Panda").check(C::position("Cat", 2, 3)).check(C::position("Dog", 1, 2)),
            s("click:Dog", "At Dog"),
            s("key:Enter", "Start a drag").check(C::active("Insert before Dog")),
            s("key:Tab", "Tab: on to the other list").check(C::active("Insert before Panda")),
            s("key:Enter", "Drop it there").check(C::position("Dog", 1, 4)).check(C::position("Kangaroo", 1, 1)).check(C::announced("Drop complete.")),
        ]);
    }

    #[test]
    fn horizontal_drop_positions_follow_reading_direction() {
        play(Story::Listbox, vec![
            s("click:none", "Use action-only options"),
            s("click:reorder", "Enable reordering"),
            s("click:#Arg::Horizontal", "Lay out the options horizontally"),
            s("click:Dog", "Focus the item to drag"),
            s("key:Enter", "Pick it up").check(C::active("Insert between Dog and Kangaroo")),
            s("key:Right", "Right advances in left-to-right order").check(C::active("Insert between Kangaroo and Panda")),
            s("key:Left", "Left goes backward").check(C::active("Insert between Dog and Kangaroo")),
            s("key:Escape", "Cancel"),
            s("click:#Arg::Rtl", "Reverse the reading direction"),
            s("click:Dog", "Focus the same item"),
            s("key:Enter", "Pick it up again").check(C::active("Insert between Dog and Kangaroo")),
            s("key:Left", "Left advances in right-to-left order").check(C::active("Insert between Kangaroo and Panda")),
            s("key:Right", "Right goes backward").check(C::active("Insert between Dog and Kangaroo")),
            s("key:Escape", "Cancel and restore focus").check(C::focused("@Dog")),
        ]);
    }

    #[test]
    fn grid_drags_move_a_full_line_in_either_orientation() {
        play(Story::Listbox, vec![
            s("click:none", "Use a list without selection"),
            s("click:reorder", "Enable drag reordering"),
            s("click:#Arg::GridLayout", "Lay out two options per row"),
            s("click:@Cat", "Focus the first option"),
            s("key:Enter", "Pick it up with the keyboard").check(C::active("Insert between Cat and Dog")),
            s("key:Down", "Move to the same place on the next row").check(C::active("Insert between Kangaroo and Panda")),
            s("key:Escape", "Cancel the first drag").check(C::focused("@Cat")),
            s("click:#Arg::Horizontal", "Lay out two options per column"),
            s("click:@Cat", "Focus the same option"),
            s("key:Enter", "Pick it up again").check(C::active("Insert between Cat and Dog")),
            s("key:Right", "Move to the same place in the next column").check(C::active("Insert between Kangaroo and Panda")),
            s("key:Escape", "Cancel and restore the source focus").check(C::focused("@Cat")),
        ]);
    }

    #[test]
    fn virtualized_options_keep_their_action_and_their_separate_drag_shortcut() {
        play(Story::Listbox, vec![
            s("click:none", "Use options without selection"),
            s("click:#Arg::Long", "Virtualize the long list"),
            s("click:#Arg::Actions", "Give each option an action"),
            s("click:reorder", "Enable reordering as well"),
            s("click:@Cat", "A pointer click still runs the option's action").check(C::text("#Ids::Count", "Cat")),
            s("key:Down", "Focus Dog by keyboard").check(C::focused("@Dog")),
            s("key:Enter", "Enter acts without picking it up")
                .check(C::text("#Ids::Count", "Dog")).check(C::focused("@Dog")),
            s("key:alt-Enter", "Alt+Enter starts dragging instead")
                .check(C::active("Insert between Dog and Kangaroo")).check(C::announced("Started dragging.")),
            s("key:Down", "Move the target past Kangaroo").check(C::active("Insert between Kangaroo and Panda")),
            s("key:Enter", "Drop at the new position without another row action")
                .check(C::position("Dog", 3, 200)).check(C::text("#Ids::Count", "Dog"))
                .check(C::announced("Drop complete.")),
        ]);
    }

    #[test]
    fn keyboard_drag_skips_collections_that_refuse_the_drop() {
        play(Story::Listbox, vec![
            s("click:none", "Use action-only options"),
            s("click:two lists", "Enable moves between lists"),
            s("click:#Arg::Disabled", "Place a collection that refuses drops between them").check(C::aria("listbox \"No animals\"")),
            s("click:Dog", "Focus an item to move"),
            s("key:Enter", "Start a drag").check(C::active("Insert between Dog and Kangaroo")),
            s("key:Tab", "Skip the collection that refuses the drop").check(C::active("Insert before Panda")),
            s("key:shift-Tab", "Skip it again going backward").check(C::active("Insert after Kangaroo")),
            s("key:shift-Tab", "Wrap backward to the far end of the other list").check(C::active("Insert after Snake")),
            s("key:Escape", "Cancel and focus the item that started the drag").check(C::focused("@Dog")),
        ]);
    }

    #[test]
    fn a_new_drag_inserts_after_the_last_selected_option_in_its_destination() {
        play(Story::Listbox, vec![
            s("click:insert around selected options", "Allow drops between selected options"),
            s("click:@Dog", "Select the first destination item").check(C::selected("Dog")),
            s("click:@Panda", "Also select the last destination item").check(C::selected("Panda")),
            s("key:Up", "Focus an unselected item between them").check(C::focused("@Kangaroo")),
            s("key:shift-Tab", "Return to the draggable source").check(C::focused("@Cat")),
            s("key:Enter", "The destination starts after its last selected item").check(C::active("Insert after Panda")),
            s("key:Enter", "Place the dragged item at the selected insertion point").check(C::text("#Ids::Value", "Drops: 1")),
        ]);
    }

    #[test]
    fn a_new_item_drop_uses_the_focused_first_selected_option() {
        play(Story::Listbox, vec![
            s("click:drop on selected options", "Allow item drops"),
            s("click:@Panda", "Select the last option"),
            s("click:@Kangaroo", "Select and focus the first selected option").check(C::selected("Kangaroo")).check(C::selected("Panda")),
            s("key:shift-Tab", "Return to the source").check(C::focused("@Cat")),
            s("key:Enter", "Skip unavailable insertion targets and target the focused option").check(C::active("Drop on Kangaroo")),
            s("key:Enter", "Drop on the first selected option").check(C::text("#Ids::Count", "Kangaroo")),
        ]);
    }

    #[test]
    fn a_new_item_drop_uses_the_last_selected_option_when_focus_is_elsewhere() {
        play(Story::Listbox, vec![
            s("click:drop on selected options", "Allow item drops"),
            s("click:@Dog", "Select the first option"),
            s("click:@Panda", "Also select the last option"),
            s("key:Up", "Focus an option outside the selection").check(C::focused("@Kangaroo")),
            s("key:shift-Tab", "Return to the source").check(C::focused("@Cat")),
            s("key:Enter", "Skip unavailable insertion targets and target the last selected option").check(C::active("Drop on Panda")),
            s("key:Enter", "Drop on the last selected option").check(C::text("#Ids::Count", "Panda")),
        ]);
    }

    #[test]
    fn a_disabled_option_cannot_start_a_pointer_drag() {
        play(Story::Listbox, vec![
            s("click:none", "Use action-only options"),
            s("click:reorder", "Enable reordering").check(C::aria("option \"Panda\" [disabled]")).check(C::position("Cat", 1, 5)),
            s("drag-hold:@Panda -> @Panda", "Move the pointer while pressing the disabled option")
                .check(C::no_aria("option \"Insert")),
            s("release", "Release the pointer").check(C::position("Panda", 4, 5)).check(C::position("Cat", 1, 5)),
        ]);
    }

    #[test]
    fn cancel_returns_to_the_item_that_started_a_multi_item_drag() {
        play(Story::Listbox, vec![
            s("click:reorder", "Enable reordering"),
            s("click:Cat", "Select Cat"),
            s("click:Dog", "Select Dog as well").check(C::text("#Ids::Value", "Selected: 2")),
            s("key:Enter", "Start the drag from Dog").check(C::announced("Started dragging.")),
            s("key:End", "Move the drop indicator").check(C::active("Insert after Snake")),
            s("key:Escape", "Restore focus to Dog").check(C::focused("@Dog")).check(C::text("#Ids::Value", "Selected: 2")),
        ]);
    }

    #[test]
    fn select_all_stays_active_when_a_second_page_arrives() {
        play(Story::Listbox, vec![
            s("click:#Arg::InPages", "Use asynchronous pages"),
            s("click:#Arg::Removable", "Open the collection data controls"),
            s("wait:1800", "Wait for the first two animals").check(C::position("Cat", 1, 2)),
            s("click:@Select all animals", "Select the collection before loading more")
                .check(C::text("#Ids::Value", "Selected: all")).check(C::selected("Cat")).check(C::selected("Dog")),
            s("click:@Load next animals", "Keep select-all active while the page is pending")
                .check(C::text("#Ids::Value", "Selected: all")).check(C::aria("option \"Loading more…\"")),
            s("wait:1800", "Both newly loaded animals arrive selected")
                .check(C::position("Kangaroo", 3, 4)).check(C::selected("Kangaroo")).check(C::selected("Snake"))
                .check(C::selected("Cat")).check(C::text("#Ids::Value", "Selected: all")),
        ]);
    }

    #[test]
    fn select_all_survives_removing_every_loaded_item_before_the_next_page() {
        play(Story::Listbox, vec![
            s("click:#Arg::InPages", "Use asynchronous pages"),
            s("click:#Arg::Removable", "Open the collection data controls"),
            s("wait:1800", "Wait for the first page").check(C::position("Dog", 2, 2)),
            s("click:@Select all animals", "Select the loaded page and future items"),
            s("click:@Remove all loaded animals", "Clear the visible page while the collection still has more")
                .check(C::no_aria("option \"Cat\"")).check(C::no_aria("option \"Dog\""))
                .check(C::shows("No animals")).check(C::text("#Ids::Value", "Selected: all")),
            s("click:@Load next animals", "Request the next page"),
            s("wait:1800", "The new first row and the rest of its page arrive selected")
                .check(C::position("Kangaroo", 1, 2)).check(C::selected("Kangaroo")).check(C::selected("Snake"))
                .check(C::text("#Ids::Value", "Selected: all")),
        ]);
    }

    #[test]
    fn select_all_survives_async_filter_results() {
        play(Story::Listbox, vec![
            s("click:a search field", "Turn on searching"),
            s("click:#Arg::Removable", "Start a remote filtered load"),
            s("click:@Select all animals", "Select all while the first query is pending")
                .check(C::aria("option \"Loading more…\"")).check(C::text("#Ids::Value", "Selected: all")),
            s("wait:1800", "The initial filtered option is automatically selected")
                .check(C::selected("Dog")).check(C::no_aria("option \"Cat\"")),
            s("click:@Find an animal", "Focus the search field"),
            s("key:ctrl-a", "Select the first query"),
            s("type:cat", "Request a different filtered result").check(C::text("#Ids::Value", "Selected: all")),
            s("wait:1800", "The replacement result is selected and the old result is gone")
                .check(C::selected("Cat")).check(C::no_aria("option \"Dog\""))
                .check(C::text("#Ids::Value", "Selected: all")),
        ]);
    }

    #[test]
    fn removing_a_list_item_keeps_the_collection_selected() {
        play(Story::Listbox, vec![
            s("click:#Arg::Removable", "Open controls for the local collection"),
            s("click:@Select all animals", "Select every option")
                .check(C::selected("Cat")).check(C::selected("Dog")).check(C::selected("Kangaroo")),
            s("click:@Remove first animal", "Remove Cat from the underlying collection")
                .check(C::no_aria("option \"Cat\"")).check(C::position("Dog", 1, 2))
                .check(C::selected("Dog")).check(C::selected("Kangaroo")).check(C::text("#Ids::Value", "Selected: all")),
        ]);
    }

    /// RA ListBox async loading: should render the loading element when
    /// loading; RA useAsyncList: loads more as the list nears its end.
    #[test]
    fn pages_load_as_the_list_scrolls() {
        play(Story::Listbox, vec![
            s("click:#Arg::InPages", "Load the animals in pages: the first is loading").check(C::aria("option \"Loading more…\"")).check(C::hides("Cat")),
            s("wait:300", "The first page comes").check(C::position("Cat", 1, 20)),
            s("scroll:#Ids::Subject:800", "Near its end the next page was asked for, and came").check(C::position("Animal 20", 20, 40)),
            s("wait:600", "Scrolled to the end, one more").check(C::position("Animal 20", 20, 60)),
        ]);
    }

}

mod code_editor {
    use super::*;

    /// The status line follows the caret
    #[test]
    fn the_status_line_follows_the_caret() {
        play(Story::CodeEditor, vec![
            s("click:@Snippet", "Into the code").check(C::focused("@Snippet")),
            s("key:ctrl-Home", "To the start").check(C::shows("Ln 1, Col 1")).check(C::shows("Rust")),
            s("key:Down", "A line down").check(C::shows("Ln 2, Col 1")),
            s("key:shift-End", "Select the line").check(C::shows("11 selected")),
            s("key:shift-Down", "And the next").check(C::shows("2 lines, 24 characters selected")).check(C::shows("Ln 3, Col 13")),
        ]);
    }

    /// A finger selects code: a long press takes a word, its handles move
    /// the ends, and the bar selects all
    #[test]
    fn a_finger_selects_code() {
        play(Story::CodeEditor, vec![
            s("long-press:@Snippet", "Press and hold in the code: the bar of actions").check(C::shows("@Text actions")),
            s("tap:@Select all", "Select all of it: a handle at each end").check(C::shows("8 lines, 179 characters selected")).check(C::shows("@Selection start")).check(C::shows("@Selection end")),
            s("touch-drag:@Selection end:0,-20", "Drag its end a line up").check(C::hides("8 lines, 179 characters selected")).check(C::shows("@Text actions")),
            s("tap:@Copy", "Copy it: the bar goes").check(C::hides("@Text actions")),
        ]);
    }

    /// Typing edits the code
    #[test]
    fn typing_edits_the_code() {
        play(Story::CodeEditor, vec![
            s("click:@Snippet", "Into the code"),
            s("key:ctrl-End", "To the end").check(C::shows("Ln 8, Col 2")),
            s("key:Enter", "A new line").check(C::shows("Ln 9, Col 1")),
            s("type:// the end", "Add a comment").check(C::shows("Ln 9, Col 11")),
            s("key:ctrl-z", "Undo it").check(C::shows("Ln 9, Col 1")),
        ]);
    }

    /// Other languages
    #[test]
    fn other_languages() {
        play(Story::CodeEditor, [
            vec![
                s("click:Python", "Python: the caret at the end").check(C::shows("Ln 6, Col 24")),
                s("click:JSON", "JSON").check(C::shows("Ln 6, Col 2")),
            ],
            code_says(&[".language(Language::Json)"]),
        ].concat());
    }

    /// Scrolling shows other lines
    #[test]
    fn scrolling_shows_other_lines() {
        play(Story::CodeEditor, [
            vec![
                see("Nine rows show all eight lines").check(C::text("#Ids::Value", "Lines 1 to 8 of 8")),
                s("click:4 rows", "Four rows tall").check(C::selected("4 rows")),
                s("click:@Snippet", "Into the code"),
                s("key:ctrl-Home", "To the start: the top rows").check(C::text("#Ids::Value", "Lines 1 to 4 of 8")),
                s("key:ctrl-End", "To the end: it scrolls to the caret").check(C::text("#Ids::Value", "Lines 5 to 8 of 8")),
                s("key:Up", "Up a line stays in view").check(C::text("#Ids::Value", "Lines 5 to 8 of 8")),
            ],
            code_says(&[".rows(4)", ".scroll_row(top)"]),
        ].concat());
    }

    /// Read only
    #[test]
    fn read_only() {
        play(Story::CodeEditor, [
            vec![
                s("click:#Arg::ReadOnly", "Make it read only").check(C::checked("#Arg::ReadOnly", true)),
                s("click:@Snippet", "Into the code"),
                s("key:ctrl-End", "To the end").check(C::shows("Ln 8, Col 2")),
                s("type:xyz", "Typing changes nothing").check(C::shows("Ln 8, Col 2")),
            ],
            code_says(&[".read_only()"]),
        ].concat());
    }
}

mod grid_list {
    use super::*;

    fn positioned_grid_drop(rtl: bool, drag: &'static str, expected: &'static str) {
        let mut steps = vec![
            s("click:drop by position", "Show a drag source and a receiving grid"),
            s("click:#Arg::GridLayout", "Lay out two items per line"),
        ];
        if rtl { steps.push(s("click:#Arg::Rtl", "Lay out the grid right to left")); }
        steps.extend([
            s(drag, "Hold Cat near the item's edge")
                .check(C::drawn("@Insert between Dog and Kangaroo", true)),
            s("release", "Use the indicated insertion position")
                .check(C::text("#Ids::DropTarget", expected))
                .check(C::hides("@Insert between Dog and Kangaroo")),
        ]);
        play(Story::GridList, steps);
    }

    #[test]
    fn a_grid_drops_before_from_the_left_in_ltr() {
        positioned_grid_drop(false, "drag-hold:@Cat -> @Kangaroo @left", "Dropped before Kangaroo");
    }

    #[test]
    fn a_grid_drops_after_from_the_right_in_ltr() {
        positioned_grid_drop(false, "drag-hold:@Cat -> @Dog @right", "Dropped after Dog");
    }

    #[test]
    fn a_grid_drops_before_from_the_right_in_rtl() {
        positioned_grid_drop(true, "drag-hold:@Cat -> @Kangaroo @right", "Dropped before Kangaroo");
    }

    #[test]
    fn a_grid_drops_after_from_the_left_in_rtl() {
        positioned_grid_drop(true, "drag-hold:@Cat -> @Dog @left", "Dropped after Dog");
    }

    #[test]
    fn an_empty_grid_drops_on_the_collection() {
        play(Story::GridList, vec![
            s("click:drop by position", "Show a drag source and a receiving grid"),
            s("click:#Arg::GridLayout", "Lay out two items per line"),
            s("click:a message", "Empty the receiving grid").check(C::contains("#Ids::Subject", "No animals")),
            s("drag:@Cat -> #Ids::Subject", "Drop on the empty grid").check(C::text("#Ids::DropTarget", "Dropped on the collection")),
        ]);
    }

    #[test]
    fn a_scrolled_single_column_grid_drops_before_from_the_top_in_either_direction() {
        for rtl in [false, true] {
            let mut steps = vec![
                s("click:drop by position", "Show a drag source and a receiving grid"),
                s("click:#Arg::Long", "Use a virtualized grid with a single column"),
            ];
            if rtl { steps.push(s("click:#Arg::Rtl", "Lay out the grid right to left")); }
            steps.extend([
                s("scroll:#Ids::Subject:112", "Scroll to rows beyond the first viewport"),
                s("drag:@Cat -> @Animal 8 @top", "Drop Cat at the measured top edge of the row")
                    .check(C::text("#Ids::DropTarget", "Dropped before Animal 8")),
            ]);
            play(Story::GridList, steps);
        }
    }

    /// Into the list from the button before it.
    fn tab_in() -> Vec<Step> {
        vec![s("click:Clear selection", "Start at the button before the list"), s("key:Tab", "Tab into the list")]
    }

    #[test]
    fn a_grid_can_take_focus_when_it_mounts() {
        play(Story::GridList, vec![
            s("click:Focus the grid", "Autofocus on the grid itself")
                .check(C::focused("@Animals")).check(C::text("#Ids::Value", "Selected: 0")),
            s("key:Down", "The first arrow enters the rows").check(C::focused("@Cat")),
        ]);
    }

    #[test]
    fn autofocus_leaves_a_grid_with_no_selection_empty() {
        play(Story::GridList, vec![
            s("click:#Arg::Replace", "Ask for selection to follow focus"),
            s("click:none", "Turn off selection"),
            s("click:Focus the first row", "Autofocus still reaches the first row")
                .check(C::focused("@Cat")).check(C::never_says("Cat", "selection state"))
                .check(C::text("#Ids::Value", "Selected: 0")),
        ]);
    }

    #[test]
    fn autofocus_preserves_the_all_selection_in_a_replacing_grid() {
        play(Story::GridList, vec![
            s("click:#Arg::Replace", "Ask for selection to follow focus"),
            s("click:#Arg::Preselected", "Mount with all rows selected"),
            s("click:Focus the first row", "First-row autofocus preserves All")
                .check(C::focused("@Cat")).check(C::text("#Ids::Value", "Selected: all"))
                .check(C::aria("row \"Cat\" [selected]")).check(C::aria("row \"Dog\" [selected]"))
                .check(C::aria("row \"Kangaroo\" [selected]")).check(C::aria("row \"Panda\" [selected]"))
                .check(C::aria("row \"Snake\" [selected]")),
        ]);
    }

    #[test]
    fn autofocus_selects_the_requested_row_in_a_replacing_grid() {
        play(Story::GridList, vec![
            s("click:single", "Allow a single selection"),
            s("click:#Arg::Replace", "Ask for selection to follow focus"),
            s("click:Focus the first row", "First-row autofocus selects Cat")
                .check(C::focused("@Cat")).check(C::aria("row \"Cat\" [selected]"))
                .check(C::text("#Ids::Value", "Selected: 1")),
            s("click:Focus the last row", "Last-row autofocus selects Snake")
                .check(C::focused("@Snake")).check(C::aria("row \"Snake\" [selected]"))
                .check(C::no_aria("row \"Cat\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
        ]);
    }

    #[test]
    fn escape_bubbles_when_a_grid_requires_a_selection() {
        play(Story::GridList, [
            vec![s("click:single", "Allow one selected row"), s("click:#Arg::Required", "Start with Cat selected and require a selection")],
            tab_in(),
            vec![
                see("Cat is focused and selected").check(C::focused("@Cat")).check(C::aria("row \"Cat\" [selected]")),
                s("key:Escape", "Escape reaches the parent and leaves Cat selected")
                    .check(C::shows("Escape reached the page")).check(C::aria("row \"Cat\" [selected]"))
                    .check(C::text("#Ids::Value", "Selected: 1")),
            ],
        ].concat());
    }

    #[test]
    fn modified_mouse_and_keyboard_presses_toggle_rows_in_a_replacing_grid() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::Replace", "Use multiple selection with replace behavior"),
                s("click:#Arg::OnRelease", "Report the modified click on release"),
                s("press:Kangaroo", "Press Kangaroo"),
                s("release-with:ctrl", "Control-click selects Kangaroo").check(C::aria("row \"Kangaroo\" [selected]")),
                s("press:Dog", "Press Dog"),
                s("release-with:ctrl", "Control-click adds Dog without losing Kangaroo")
                    .check(C::aria("row \"Dog\" [selected]")).check(C::aria("row \"Kangaroo\" [selected]"))
                    .check(C::text("#Ids::Value", "Selected: 2")),
                s("press:Dog", "Press Dog again"),
                s("release-with:ctrl", "Control-click removes only Dog")
                    .check(C::no_aria("row \"Dog\" [selected]")).check(C::aria("row \"Kangaroo\" [selected]")),
                s("click:#Arg::OnRelease", "Remount with no selection for the keyboard"),
            ],
            tab_in(),
            vec![
                see("Keyboard entry selects Cat").check(C::aria("row \"Cat\" [selected]")),
                s("key:ctrl-Down", "Move to Dog without changing selection").check(C::focused("@Dog")),
                s("key:ctrl-Down", "Move to Kangaroo without changing selection").check(C::focused("@Kangaroo"))
                    .check(C::text("#Ids::Value", "Selected: 1")),
                s("key:ctrl-Space", "Control-Space adds Kangaroo beside Cat")
                    .check(C::aria("row \"Cat\" [selected]")).check(C::aria("row \"Kangaroo\" [selected]")),
                s("key:ctrl-Up", "Return to Dog").check(C::focused("@Dog")),
                s("key:ctrl-Space", "Control-Space adds Dog").check(C::text("#Ids::Value", "Selected: 3")),
                s("key:ctrl-Space", "Control-Space removes only Dog")
                    .check(C::no_aria("row \"Dog\" [selected]")).check(C::aria("row \"Cat\" [selected]"))
                    .check(C::aria("row \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 2")),
            ],
        ].concat());
    }

    #[test]
    fn plain_presses_replace_rows_with_mouse_and_keys_but_toggle_by_touch() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::Replace", "Use multiple selection with replace behavior"),
                s("click:Kangaroo", "A plain mouse click selects Kangaroo").check(C::aria("row \"Kangaroo\" [selected]")),
                s("click:Dog", "A plain click replaces the previous selection")
                    .check(C::aria("row \"Dog\" [selected]")).check(C::no_aria("row \"Kangaroo\" [selected]")),
                s("click:Dog", "Another click leaves Dog selected").check(C::aria("row \"Dog\" [selected]")),
                s("click:#Arg::OnRelease", "Remount with no selection for the keyboard"),
            ],
            tab_in(),
            vec![
                s("key:Down", "Down replaces Cat with Dog").check(C::aria("row \"Dog\" [selected]")),
                s("key:Down", "Down replaces Dog with Kangaroo").check(C::focused("@Kangaroo"))
                    .check(C::aria("row \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:Up", "Up replaces Kangaroo with Dog").check(C::aria("row \"Dog\" [selected]"))
                    .check(C::no_aria("row \"Kangaroo\" [selected]")),
                s("key:Space", "Space keeps Dog selected").check(C::aria("row \"Dog\" [selected]")),
                s("click:Clear selection", "Clear the keyboard selection"),
                s("tap:Kangaroo", "Touch selects Kangaroo").check(C::aria("row \"Kangaroo\" [selected]")),
                s("tap:Dog", "A second touch adds Dog").check(C::aria("row \"Dog\" [selected]"))
                    .check(C::aria("row \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 2")),
                s("tap:Dog", "Another tap removes only Dog").check(C::no_aria("row \"Dog\" [selected]"))
                    .check(C::aria("row \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
            ],
        ].concat());
    }

    #[test]
    fn grid_links_navigate_by_pointer_or_keyboard_with_no_selection() {
        const URL: &str = "https://example.com/cat";
        play(Story::GridList, [
            vec![
                s("click:none", "Turn selection off"),
                s("click:#Arg::Links", "Add destinations to the first two rows")
                    .check(C::aria("row \"Cat\"")).check(C::href("Cat", URL))
                    .check(C::never_says("Cat", "selection state")),
                s("click:Cat", "A pointer click navigates").check(C::opened_exactly(URL))
                    .check(C::text("#Ids::Value", "Selected: 0")),
            ],
            tab_in(),
            vec![
                s("key:Enter", "Keyboard activation navigates to the same destination")
                    .check(C::opened_exactly("https://example.com/cat https://example.com/cat"))
                    .check(C::text("#Ids::Value", "Selected: 0")),
            ],
        ].concat());
    }

    #[test]
    fn grid_links_toggle_selection_when_space_or_checkboxes_select() {
        for mode in ["click:single", "click:multiple"] {
            for keyboard in [false, true] {
                let mut steps = vec![
                    s(mode, "Set the grid's selection mode"),
                    s("click:#Arg::Checkboxes", "Add selection checkboxes"),
                    s("click:#Arg::Links", "Use rows with destinations").check(C::href("Cat", "https://example.com/cat")),
                ];
                if keyboard {
                    steps.extend(tab_in());
                    steps.push(s("key:Enter", "Enter on Cat navigates"));
                } else {
                    steps.push(s("click:Cat", "Clicking Cat with no selection navigates"));
                }
                steps.push(see("One navigation and no selection").check(C::opened_exactly("https://example.com/cat"))
                    .check(C::text("#Ids::Value", "Selected: 0")));
                steps.push(s("click:@Select row", "Cat's checkbox selects without navigating").check(C::aria("row \"Cat\" [selected]")));
                if keyboard {
                    steps.push(s("click:Clear selection", "Start before the list to give the row focus"));
                    steps.push(s("key:Tab", "Tab to the last focused row"));
                    steps.push(s("key:Space", "Select Cat again by keyboard").check(C::aria("row \"Cat\" [selected]")));
                    steps.push(s("key:Down", "Focus Dog").check(C::focused("@Dog")));
                    steps.push(s("key:Space", "Space selects Dog without navigating"));
                } else {
                    steps.push(s("click:Dog", "Clicking Dog in selection mode selects without navigating"));
                }
                steps.push(see("Dog is selected and no additional navigation occurred")
                    .check(C::aria("row \"Dog\" [selected]")).check(C::opened_exactly("https://example.com/cat")));
                play(Story::GridList, steps);
            }
        }
    }

    #[test]
    fn grid_links_with_replace_select_on_click_or_space_and_navigate_on_activation() {
        for mode in ["click:single", "click:multiple"] {
            for keyboard in [false, true] {
                let mut steps = vec![
                    s(mode, "Set the grid's selection mode"),
                    s("click:#Arg::Replace", "Use replace selection"),
                    s("click:#Arg::Links", "Use rows with destinations").check(C::href("Cat", "https://example.com/cat")),
                ];
                if keyboard {
                    steps.extend(tab_in());
                    steps.push(s("key:Space", "Space selects Cat without navigating"));
                    if mode == "click:single" {
                        steps.push(s("key:Space", "In single selection, Space again after the focus selection was toggled off"));
                    }
                } else {
                    steps.push(s("click:Cat", "A single click selects Cat without navigating"));
                }
                steps.push(see("Cat is selected and no navigation has occurred").settle_ms(0.0)
                    .check(C::aria("row \"Cat\" [selected]")).check(C::opened_exactly("")));
                steps.push(if keyboard {
                    s("key:Enter", "Enter on the selected row follows its destination")
                } else {
                    s("click:Cat", "The second click on the same row follows its destination")
                }.check(C::opened_exactly("https://example.com/cat")));
                play(Story::GridList, steps);
            }
        }
    }

    #[test]
    fn a_grid_inside_a_dialog_restores_the_focused_row_before_its_checkbox() {
        play(Story::GridList, vec![
            s("click:#Arg::Contain", "Use a grid inside a dialog"),
            s("click:@Open animals dialog", "Open the dialog").check(C::aria("dialog \"Animals dialog\"")),
            s("click:@Search animals", "Focus the field before the grid").check(C::focused("@Search animals")),
            s("key:Tab", "Tab first enters the Cat row").check(C::focused("@Cat")),
            s("key:Down", "Focus the Dog row").check(C::focused("@Dog")),
            s("key:shift-Tab", "Shift-Tab returns to the search field").check(C::focused("@Search animals")),
            s("key:Tab", "Focus goes straight back to Dog, with its selection checkbox untouched")
                .check(C::focused("@Dog")).check(C::unfocused("@Select row")).check(C::no_aria("row \"Dog\" [selected]")),
        ]);
    }

    #[test]
    fn arrows_enter_and_leave_a_tag_group_inside_a_grid_row() {
        play(Story::GridList, [
            vec![s("click:#Arg::RowControls", "Put a tag group in the first row").check(C::aria("grid \"Animal tags\""))],
            tab_in(),
            vec![
                see("Tab lands on the containing row").check(C::focused("@Cat")),
                s("key:Right", "Right enters the tag group at its first tag").check(C::focused("@Tag 1")),
                s("key:Right", "The tag group's Right focuses its second tag").check(C::focused("@Tag 2")),
                s("key:Down", "Down leaves the horizontal tags for the next outer row").check(C::focused("@Dog")),
                s("key:Tab", "Tab exits the grid").check(C::focused("@Select Dog")),
            ],
        ].concat());
    }

    #[test]
    fn tabbing_into_tags_reaches_the_focused_tags_remove_button() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::RowControls", "Put a tag group in the first row"),
                s("click:#Arg::TabKeys", "Use Tab to enter row contents"),
            ],
            tab_in(),
            vec![
                s("key:Right", "The outer row leaves Right alone").check(C::focused("@Cat")),
                s("key:Tab", "Tab enters the tag group at the first tag").check(C::focused("@Tag 1")),
                s("key:Right", "Focus the second tag").check(C::focused("@Tag 2")),
                s("key:Tab", "Tab reaches the button inside the second tag")
                    .check(C::within("@Tag 2", true)).check(C::unfocused("@Tag 2")),
                s("key:Space", "Space asks to remove only the second tag").check(C::shows("Removed tag 2")),
                s("key:shift-Tab", "Shift-Tab returns to the tag").check(C::focused("@Tag 2")),
                s("key:shift-Tab", "Shift-Tab returns to the containing row").check(C::focused("@Cat")),
            ],
        ].concat());
    }

    #[test]
    fn tab_exits_nested_combobox_and_toolbar_in_both_grid_navigation_styles() {
        for (mode, next) in [("click:#Arg::TabKeys", "key:Down"), ("click:#Arg::GridLayout", "key:Right")] {
            play(Story::GridList, [
                vec![s("click:#Arg::Combo", "Use rows containing a combobox, a toolbar, and an input"),
                    s(mode, "Make the contents of the focused row tabbable")],
                tab_in(),
                vec![
                    s("key:Tab", "Tab enters the combobox input").check(C::focused("@Pick a name")),
                    s("key:Tab", "Tab leaves the grid instead of moving to the next row").check(C::focused("@Select Dog")),
                    s("key:shift-Tab", "Reenter on the combobox's containing row").check(C::focused("@Cat")),
                    s(next, "Navigate to the toolbar's containing row").check(C::focused("@Dog")),
                    s("key:Tab", "Tab enters the toolbar at Bold").check(C::focused("@Bold")),
                    s("key:Tab", "Tab leaves the grid instead of stepping through toolbar buttons").check(C::focused("@Select Dog")),
                    s("key:shift-Tab", "Reenter on the toolbar's containing row").check(C::focused("@Dog")),
                ],
            ].concat());
        }
    }

    #[test]
    fn a_grid_row_exposes_its_named_drag_handle() {
        play(Story::GridList, vec![
            s("click:Drag with the row", "Show the draggable grid")
                .check(C::aria("row \"Cat\"")).check(C::aria("button \"Drag Cat\""))
                .check(C::described("Drag Cat", "Press Enter to start dragging.")),
        ]);
    }

    #[test]
    fn a_drag_of_all_selected_grid_rows_starts_after_the_last_one() {
        play(Story::GridList, vec![
            s("click:Drag with the row", "Show the draggable grid"),
            s("click:#Arg::Preselected", "Select every row as the grid mounts"),
            s("click:@Keep all rows selected", "Start before the grid without clearing selection"),
            s("key:Tab", "Tab to Cat").check(C::focused("@Cat")),
            s("key:End", "Move to the last selected row").check(C::focused("@Kangaroo")),
            s("key:Right", "Focus the last row's grip for all three selected items")
                .check(C::active("Drag 3 selected items")).check(C::within("@Kangaroo", true)).check(C::unfocused("@Kangaroo")),
            s("key:Enter", "The initial drop position is after the whole selection")
                .check(C::focused("@Insert after Kangaroo")).check(C::text("#Ids::Count", "Drag starts: 1")),
            s("key:Escape", "Cancel the drag without moving a row").check(C::text("#Ids::Value", "Order: Cat, Dog, Kangaroo")),
        ]);
    }

    #[test]
    fn a_pointer_drag_can_start_from_grid_row_content_by_default() {
        play(Story::GridList, vec![
            s("click:Drag with the row", "Use the row itself as the drag source"),
            s("drag:Cat -> Dog @bottom", "Drag Cat's content after Dog")
                .check(C::text("#Ids::Count", "Drag starts: 1")).check(C::text("#Ids::Value", "Order: Dog, Cat, Kangaroo")),
        ]);
    }

    #[test]
    fn a_grid_can_limit_pointer_dragging_to_the_handle() {
        play(Story::GridList, vec![
            s("click:Drag with the handle", "Only the grip may start a drag"),
            s("drag:Cat -> Dog @bottom", "Dragging the row content cannot start")
                .check(C::text("#Ids::Count", "Drag starts: 0")).check(C::text("#Ids::Group", "Drag ends: 0"))
                .check(C::text("#Ids::Value", "Order: Cat, Dog, Kangaroo")),
            s("drag:@Drag Cat -> Dog @bottom", "Dragging the named grip moves Cat")
                .check(C::text("#Ids::Count", "Drag starts: 1")).check(C::text("#Ids::Group", "Drag ends: 1"))
                .check(C::text("#Ids::Value", "Order: Dog, Cat, Kangaroo")),
        ]);
    }

    #[test]
    fn a_grid_can_drag_by_touch_or_mouse_after_a_separate_long_press_selects() {
        for (mode, mouse, touch) in [
            ("click:Drag with the row", "press:Cat", "touch-hold:Cat"),
            ("click:Drag with the handle", "press:@Drag Cat", "touch-hold:@Drag Cat"),
        ] {
            for touch_input in [false, true] {
                let mut steps = vec![
                    s(mode, "Choose whether the row body or just its handle can start a drag"),
                    s("click:#Arg::Actions", "Also give the row an action"),
                    s("touch-hold:Cat", "A first touch rests on the row to select it"),
                    s("wait:250", "Selection starts without a drag or an action")
                        .check(C::aria("row \"Cat\" [selected]")).check(C::text("#Ids::Count", "Drag starts: 0"))
                        .check(C::text("#Ids::Control", "No action yet")),
                    s("release", "Finish the touch selection"),
                ];
                if touch_input {
                    steps.push(s(touch, "Start a new touch on the drag source"));
                    steps.push(s("wait:250", "The new press starts a drag").check(C::text("#Ids::Count", "Drag starts: 1")));
                    steps.push(s("touch-move:Dog", "Move the drag to Dog"));
                } else {
                    steps.push(s(mouse, "Press the drag source with a mouse"));
                    steps.push(s("hover:Dog", "Move toward Dog while holding the mouse button")
                        .check(C::text("#Ids::Count", "Drag starts: 1")));
                }
                steps.push(s("release", "Complete the drag with no row action")
                    .check(C::text("#Ids::Count", "Drag starts: 1")).check(C::text("#Ids::Control", "No action yet")));
                play(Story::GridList, steps);
            }
        }
    }

    #[test]
    fn touching_image_content_selects_a_grid_row_without_dragging_it() {
        for handle in [false, true] {
            let mut steps = vec![s("click:#Arg::Actions", "Give the row an action and image content")];
            if handle { steps.push(s("click:Drag with the handle", "Only the grip can start a drag")); }
            let mut held = s("wait:250", "A long press on the image selects the row without acting or dragging")
                .check(C::aria("row \"Cat\" [selected]"))
                .check(C::text(if handle { "#Ids::Control" } else { "#Ids::Count" }, "No action yet"));
            if handle { held = held.check(C::text("#Ids::Count", "Drag starts: 0")).check(C::text("#Ids::Group", "Drag ends: 0")); }
            steps.extend([
                s("touch-hold:@Cat picture", "Press the image with a finger").check(C::aria("img \"Cat picture\"")),
                held,
                s("release", "Release the image and preserve its row selection").check(C::aria("row \"Cat\" [selected]")),
            ]);
            play(Story::GridList, steps);
        }
    }

    #[test]
    fn a_draggable_grid_selects_on_mouse_down_only_when_the_handle_owns_dragging() {
        play(Story::GridList, vec![
            s("click:Drag with the row", "The whole row is draggable"),
            s("press:Cat", "Press Cat's content down").check(C::never_says("Cat", "selection state selected")),
            s("release", "Release onto Cat").check(C::aria("row \"Cat\" [selected]")),
            s("click:Drag with the handle", "The handle takes drags and the rest of each row can select immediately"),
            s("press:Cat", "Press Cat's content down").check(C::aria("row \"Cat\" [selected]")),
            s("release", "Release Cat").check(C::aria("row \"Cat\" [selected]")).check(C::text("#Ids::Count", "Drag starts: 0")),
        ]);
    }

    #[test]
    fn a_grid_drag_handle_starts_keyboard_dragging_in_handle_only_mode() {
        play(Story::GridList, [
            vec![s("click:Drag with the handle", "Use drag handles")],
            tab_in(),
            vec![
                s("key:Right", "Reach the named handle from its row").check(C::focused("@Drag Cat")),
                s("key:Enter", "Begin a drag from that handle").check(C::focused("@Insert between Cat and Dog"))
                    .check(C::text("#Ids::Count", "Drag starts: 1")),
                s("key:Escape", "Cancel from the keyboard").check(C::announced("Drop canceled.")),
            ],
        ].concat());
    }

    #[test]
    fn a_grid_exposes_custom_drop_indicators_and_draws_only_the_active_one() {
        play(Story::GridList, [
            vec![s("click:Customize drop indicators", "Use a reorderable grid with custom insertion markers")],
            tab_in(),
            vec![
                s("key:Right", "Reach Cat's drag handle"),
                s("key:Enter", "Expose each insertion position as an accessible control")
                    .check(C::aria("button \"Insert before Cat\""))
                    .check(C::aria("button \"Insert between Cat and Dog\""))
                    .check(C::aria("button \"Insert between Dog and Kangaroo\""))
                    .check(C::aria("button \"Insert after Kangaroo\""))
                    .check(C::shows("Custom insertion marker"))
                    .check(C::drawn("@Insert before Cat", false))
                    .check(C::focused("@Insert between Cat and Dog"))
                    .check(C::drawn("@Insert between Cat and Dog", true))
                    .check(C::drawn("@Insert between Dog and Kangaroo", false))
                    .check(C::drawn("@Insert after Kangaroo", false)),
                s("key:Down", "Move the active indicator after Dog")
                    .check(C::focused("@Insert between Dog and Kangaroo"))
                    .check(C::drawn("@Insert between Cat and Dog", false))
                    .check(C::drawn("@Insert between Dog and Kangaroo", true)),
                s("key:Enter", "Apply the reorder and remove the indicators")
                    .check(C::text("#Ids::Value", "Order: Dog, Cat, Kangaroo"))
                    .check(C::no_aria("button \"Insert between Dog and Kangaroo\"")),
            ],
        ].concat());
    }

    #[test]
    fn accessible_drag_exposes_the_chosen_grid_row_and_its_cells() {
        play(Story::GridList, vec![
            s("click:Drag with the row", "Show three draggable rows")
                .check(C::aria_tree("- grid \"Animals\":\n  - row \"Cat\":\n    - gridcell\n  - row \"Dog\":\n    - gridcell\n  - row \"Kangaroo\":\n    - gridcell")),
            s("a11y-activate:@Dog", "Expose the dragged row and its cells to assistive technology")
                .check(C::aria_tree("- grid \"Animals\":\n  - row \"Dog\":\n    - gridcell"))
                .check(C::no_aria("row \"Cat\"")).check(C::no_aria("row \"Kangaroo\"")),
            s("a11y-activate:@Dog", "Cancel and expose all rows and their cells again")
                .check(C::aria_tree("- grid \"Animals\":\n  - row \"Cat\":\n    - gridcell\n  - row \"Dog\":\n    - gridcell\n  - row \"Kangaroo\":\n    - gridcell")),
        ]);
    }

    #[test]
    fn assistive_activation_drags_one_grid_item_by_its_handle() {
        play(Story::GridList, vec![
            s("click:Drag grid items with a screen reader", "Show named handles in the grid"),
            s("a11y-focus:@Drag Dog", "Focus Dog's drag handle"),
            s("a11y-activate:@Drag Dog", "Start an assistive drag on Dog's handle")
                .check(C::focused("@Drag Dog")).check(C::no_aria("row \"Cat\""))
                .check(C::says("Collect dragged animals", "described \"Click to drop.")),
            s("a11y-activate:@Collect dragged animals", "Drop Dog on the accepting destination")
                .check(C::text("#Ids::Count", "Started dragging: Dog")).check(C::text("#Ids::Group", "Moved out of the grid: Dog"))
                .check(C::text("#Ids::DropTarget", "Collected Dog in both formats: Dog"))
                .check(C::aria("row \"Cat\"")).check(C::aria("row \"Kangaroo\"")).check(C::no_aria("row \"Dog\"")),
        ]);
    }

    #[test]
    fn assistive_activation_drags_the_selected_grid_items_together() {
        play(Story::GridList, vec![
            s("click:Drag grid items with a screen reader", "Show draggable grid items"),
            s("click:Cat", "Select Cat").check(C::selected("Cat")),
            s("click:Dog", "Add Dog to the selection").check(C::selected("Dog")),
            s("a11y-focus:@Drag 2 selected items", "The grip names the size of the selection"),
            s("a11y-activate:@Drag 2 selected items", "Start a drag of the two selected items")
                .check(C::focused("@Drag 2 selected items")),
            s("a11y-activate:@Collect dragged animals", "Drop both items and their multiple text formats")
                .check(C::text("#Ids::Count", "Started dragging: Cat, Dog"))
                .check(C::text("#Ids::Group", "Moved out of the grid: Cat, Dog"))
                .check(C::text("#Ids::DropTarget", "Collected Cat, Dog in both formats: Cat, Dog"))
                .check(C::no_aria("row \"Cat\"")).check(C::no_aria("row \"Dog\"")).check(C::aria("row \"Kangaroo\"")),
        ]);
    }

    #[test]
    fn assistive_activation_of_an_unselected_grid_item_drags_it_alone() {
        play(Story::GridList, vec![
            s("click:Drag grid items with a screen reader", "Show draggable grid items"),
            s("click:Cat", "Select a different item").check(C::selected("Cat")),
            s("a11y-focus:@Drag Dog", "Find the grip of the unselected item"),
            s("a11y-activate:@Drag Dog", "Start the drag using Dog's handle").check(C::focused("@Drag Dog")),
            s("a11y-activate:@Collect dragged animals", "Drop Dog alone and retain Cat's selection")
                .check(C::text("#Ids::Count", "Started dragging: Dog")).check(C::text("#Ids::Group", "Moved out of the grid: Dog"))
                .check(C::text("#Ids::DropTarget", "Collected Dog in both formats: Dog"))
                .check(C::selected("Cat")).check(C::no_aria("row \"Dog\"")),
        ]);
    }

    #[test]
    fn an_assistive_drop_inserts_and_focuses_a_grid_item() {
        play(Story::GridList, vec![
            s("click:Drop between grid rows with a screen reader", "Mount a source and a grid of three items")
                .check(C::aria_tree(r#"- grid "Destination grid":
  - row "One"
  - row "Two"
  - row "Three""#)),
            s("a11y-focus:@Note to drag", "Focus the drag source through the accessibility tree"),
            s("a11y-activate:@Note to drag", "Expose the insertion points through assistive technology"),
            s("a11y-focus:@Insert between One and Two", "Focus the insertion point before Two")
                .check(C::focused("@Insert between One and Two")),
            s("a11y-activate:@Insert between One and Two", "Move the text before Two, select it, and focus the new row")
                .check(C::text("#Ids::DropTarget", "Drop calls: 1. Move Before Two (text/plain: hello world)"))
                .check(C::aria_tree(r#"- grid "Destination grid":
  - row "One"
  - row "hello world" [selected]
  - row "Two"
  - row "Three""#))
                .check(C::focused("@hello world"))
                .check(C::no_aria(r#"button "Insert between One and Two""#)),
        ]);
    }

    const ASSISTIVE_DROP_INDICATORS: [&str; 5] = [
        "Drop on Destination grid", "Insert before One", "Insert between One and Two", "Insert between Two and Three", "Insert after Three",
    ];

    #[test]
    fn assistive_grid_drop_controls_announce_how_to_drop() {
        let mut start = s("a11y-activate:@Note to drag", "Expose the activation instructions on each drop control");
        for target in ASSISTIVE_DROP_INDICATORS {
            start = start.check(C::described_by(target, "text", "Click to drop."));
        }
        play(Story::GridList, vec![
            s("click:Drop between grid rows with a screen reader", "The idle grid has no drop hint")
                .check(C::never_says("Destination grid", "described")),
            start,
            s("a11y-activate:@Note to drag", "Cancel the drag and clear its instructions")
                .check(C::no_aria(r#"button "Insert before One""#))
                .check(C::no_aria(r#"button "Drop on Destination grid""#))
                .check(C::never_says("Destination grid", "described")),
        ]);
    }

    #[test]
    fn assistive_grid_insertion_controls_are_exposed_in_order() {
        let mut start = s("a11y-activate:@Note to drag", "Expose the before, between, after, and root controls")
            .check(C::aria_tree(r#"- grid "Destination grid":
  - row:
    - gridcell:
      - button "Drop on Destination grid"
  - row:
    - gridcell:
      - button "Insert before One"
  - row "One"
  - row:
    - gridcell:
      - button "Insert between One and Two"
  - row:
    - gridcell:
      - button "Insert between Two and Three"
  - row "Three"
  - row:
    - gridcell:
      - button "Insert after Three""#))
            .check(C::labelled_by("Drop on Destination grid", "grid", "Destination grid"));
        for target in ASSISTIVE_DROP_INDICATORS {
            start = start.check(C::says(target, "role description drop indicator"))
                .check(C::never_says(target, "tab stop")).check(C::described(target, "Click to drop."));
        }
        play(Story::GridList, vec![
            s("click:Drop between grid rows with a screen reader", "The insertion controls are absent while idle")
                .check(C::no_aria(r#"button "Insert before One""#)),
            start,
            s("a11y-activate:@Note to drag", "Cancel and remove the insertion controls")
                .check(C::no_aria(r#"button "Insert before One""#))
                .check(C::no_aria(r#"button "Insert after Three""#)),
        ]);
    }

    #[test]
    fn assistive_grid_drops_hide_a_row_that_refuses_the_offer() {
        play(Story::GridList, vec![
            s("click:Drop between grid rows with a screen reader", "The refusing row is visible and exposed before dragging")
                .check(C::shows("Two")).check(C::aria(r#"row "Two""#)),
            s("a11y-activate:@Note to drag", "Keep the row drawn and hide it from the accessibility tree")
                .check(C::shows("Two")).check(C::aria(r#"row "One""#))
                .check(C::no_aria(r#"row "Two""#)).check(C::aria(r#"row "Three""#))
                .check(C::aria(r#"button "Insert between One and Two""#))
                .check(C::aria(r#"button "Insert between Two and Three""#)),
            s("a11y-activate:@Note to drag", "Restore the row to the accessibility tree when the drag ends")
                .check(C::aria(r#"row "Two""#)),
        ]);
    }

    #[test]
    fn a_grid_drop_indicator_can_be_activated_by_assistive_technology() {
        play(Story::GridList, vec![
            s("click:Customize drop indicators", "Use a reorderable grid with custom insertion markers"),
            s("a11y-activate:@Drag Cat", "Activate the drag handle through the accessibility tree")
                .check(C::focused("@Drag Cat")).check(C::aria("button \"Insert before Cat\"")),
            s("a11y-activate:@Insert after Kangaroo", "Activate another exposed drop indicator")
                .check(C::text("#Ids::Value", "Order: Dog, Kangaroo, Cat"))
                .check(C::no_aria("button \"Insert after Kangaroo\"")),
        ]);
    }

    #[test]
    fn a_custom_grid_drag_preview_keeps_the_row_offset_when_dragging_by_the_handle() {
        play(Story::GridList, vec![
            s("click:Customize the drag preview", "Use a custom preview with drag handles at the far edge"),
            s("hover:@Cat", "Bring the first and second rows fully into view"),
            s("press:@Drag Cat", "Press the handle at the end of Cat's row"),
            s("hover:@Drag Dog", "Move vertically to the corresponding point on Dog's handle")
                .check(C::text("#Ids::Count", "Drag starts: 1"))
                .check(C::same_origin("Preview of Cat", "@Dog")),
            s("release", "Finish the drag and remove the preview").check(C::hides("Preview of Cat")),
        ]);
    }

    #[test]
    fn a_disabled_grid_row_keeps_the_drop_positions_on_both_sides() {
        play(Story::GridList, [
            vec![s("click:Drag with the row", "Use the reorderable grid"),
                s("click:#Arg::Disabled", "Disable Dog without hiding its insertion positions").check(C::aria("row \"Dog\" [disabled]"))],
            tab_in(),
            vec![
                s("key:Right", "Reach the Cat handle"),
                s("key:Enter", "The first target is before disabled Dog")
                    .check(C::focused("@Insert between Cat and Dog")).check(C::says("Insert between Cat and Dog", "role description drop indicator")),
                s("key:Down", "The next target is after disabled Dog").check(C::focused("@Insert between Dog and Kangaroo")),
                s("key:Down", "Continue to the last position").check(C::focused("@Insert after Kangaroo")),
                s("key:Escape", "Cancel the drag"),
            ],
        ].concat());
    }

    #[test]
    fn a_keyboard_grid_drag_can_drop_on_a_specific_row() {
        play(Story::GridList, [
            vec![s("click:Drop on another grid's row", "Use a grid whose rows take drops")],
            tab_in(),
            vec![
                s("key:Right", "Reach the Cat drag handle"),
                s("key:Enter", "The destination grid focuses its first accepting row indicator")
                    .check(C::focused("@Drop on Panda")).check(C::says("Drop on Panda", "role description drop indicator")),
                s("key:Enter", "Drop Cat on Panda").check(C::text("#Ids::DropTarget", "Dropped on Panda: Cat")),
            ],
        ].concat());
    }

    #[test]
    fn a_keyboard_grid_drag_can_drop_on_the_whole_destination_grid() {
        play(Story::GridList, [
            vec![s("click:Drop on another grid", "Use a grid that takes the whole drop")],
            tab_in(),
            vec![
                s("key:Right", "Reach the Cat drag handle"),
                s("key:Enter", "Focus the destination grid's root drop control").check(C::focused("@Drop on")),
                s("key:Enter", "Drop Cat on the grid").check(C::text("#Ids::DropTarget", "Dropped on the grid: Cat")),
            ],
        ].concat());
    }

    #[test]
    fn a_horizontal_grid_drag_moves_its_drop_indicator_left_and_right() {
        play(Story::GridList, [
            vec![s("click:Drag with the row", "Use the reorderable grid"), s("click:#Arg::Horizontal", "Lay it out horizontally")],
            tab_in(),
            vec![
                s("key:Enter", "Start dragging Cat").check(C::focused("@Insert between Cat and Dog")),
                s("key:Right", "Right moves the indicator forward").check(C::focused("@Insert between Dog and Kangaroo")),
                s("key:Left", "Left moves the indicator back").check(C::focused("@Insert between Cat and Dog")),
                s("key:Right", "Choose the position after Dog"),
                s("key:Enter", "Drop there").check(C::text("#Ids::Value", "Order: Dog, Cat, Kangaroo")),
            ],
        ].concat());
    }

    #[test]
    fn grid_rows_can_move_within_and_between_sections_by_pointer() {
        play(Story::GridList, vec![
            s("click:Drag with the row", "Use the reorderable grid"),
            s("click:#Arg::Sections", "Group the rows into two named sections")
                .check(C::aria("rowgroup \"Mammals\"")).check(C::aria("rowgroup \"Others\"")),
            s("hover:@Cat", "Reveal the top of both sections before starting the drag"),
            s("drag:@Dog -> @Cat @top", "Move Dog before Cat within Mammals")
                .check(C::text("#Ids::Value", "Order: Dog, Cat, Kangaroo, Panda, Snake"))
                .check(C::shows("Reordered within a section")),
            s("drag:@Dog -> @Panda @top", "Move Dog before Panda in Others")
                .check(C::text("#Ids::Value", "Order: Cat, Kangaroo, Dog, Panda, Snake"))
                .check(C::shows("Moved between sections"))
                .check(C::text("#Ids::Count", "Drag starts: 2")),
        ]);
    }

    #[test]
    fn a_virtual_grid_scrolls_the_focused_keyboard_drop_indicator_into_view() {
        play(Story::GridList, [
            vec![s("click:Drag with the row", "Use the reorderable grid"),
                s("click:#Arg::Long", "Window the rows in a short viewport")],
            tab_in(),
            vec![
                s("key:Enter", "Start dragging Cat").check(C::focused("@Insert between Cat and Dog")),
                s("key:End", "Reveal and focus the drop target after the last row")
                    .check(C::focused("@Insert after Animal 24")).check(C::visible_in("@Insert after Animal 24", "#Ids::Subject")),
                s("key:Home", "Reveal the first drop target again")
                    .check(C::focused("@Insert before Cat")).check(C::visible_in("@Insert before Cat", "#Ids::Subject")),
                s("key:Escape", "Cancel the drag"),
            ],
        ].concat());
    }

    /// RA GridList: should support disabled state; should support
    /// isDisabled prop on items
    #[test]
    fn a_disabled_row_is_passed_over() {
        play(Story::GridList, [
            vec![see("Panda is disabled").check(C::aria("row \"Panda\" [disabled]")),
                s("click:Panda", "Pressing it selects nothing").check(C::text("#Ids::Value", "Selected: 0"))],
            tab_in(),
            vec![
                see("Cat has focus").check(C::focused("@Cat")),
                s("key:End", "End goes to the last").check(C::active("Snake")),
                s("key:Up", "Up passes Panda").check(C::active("Kangaroo")),
            ],
        ].concat());
    }

    /// RA GridList: should support focus ring
    #[test]
    fn a_row_focused_by_keys_shows_a_ring() {
        play(Story::GridList, [
            tab_in(),
            vec![
                see("Tab's focus shows a ring").check(C::ring("@Cat", true)),
                s("key:Down", "As do the arrows'").check(C::ring("@Dog", true)),
                s("click:Kangaroo", "A click's does not").check(C::focused("@Kangaroo")).check(C::ring("@Kangaroo", false)),
            ],
        ].concat());
    }

    /// RA GridList: should support selection state with Checkbox; should
    /// support selection state with CheckboxField
    #[test]
    fn checkboxes_show_and_toggle_the_selection() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::Checkboxes", "A checkbox in each row").check(C::checked("Select row", false)),
                s("click:@Select row", "Cat's checkbox selects Cat").check(C::aria("row \"Cat\" [selected]")).check(C::checked("Select row", true)).check(C::text("#Ids::Value", "Selected: 1")),
                s("click:@Select row", "And unselects it").check(C::checked("Select row", false)).check(C::text("#Ids::Value", "Selected: 0")),
            ],
            code_says(&[".checkboxes()"]),
        ].concat());
    }

    /// RA GridList: selectionBehavior="replace" > should perform selection
    /// with single selection (by the pointer and the keyboard)
    #[test]
    fn one_row_selected_follows_focus_and_presses() {
        play(Story::GridList, [
            vec![s("click:single", "One at a time"), s("click:#Arg::Replace", "Presses and focus replace it")],
            tab_in(),
            vec![
                see("Focus selects Cat").check(C::aria("row \"Cat\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("key:Down", "Down selects Dog instead").check(C::aria("row \"Dog\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("click:Kangaroo", "A press selects Kangaroo instead").check(C::aria("row \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
            ],
            code_says(&[".mode(Mode::Single)", ".behavior(Behavior::Replace)"]),
        ].concat());
    }

    /// RA GridList: should support selectionMode="replace" with checkboxes
    #[test]
    fn a_checkbox_adds_where_presses_replace() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::Replace", "Presses replace the selection"),
                s("click:#Arg::Checkboxes", "With checkboxes"),
                s("click:Dog", "Dog").check(C::aria("row \"Dog\" [selected]")),
                s("click:Kangaroo", "Kangaroo replaces it").check(C::aria("row \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 1")),
                s("click:@Select row", "Cat's checkbox adds Cat").check(C::aria("row \"Cat\" [selected]")).check(C::aria("row \"Kangaroo\" [selected]")).check(C::text("#Ids::Value", "Selected: 2")),
            ],
        ].concat());
    }

    /// RA GridList: should support disabled state (its controls are
    /// disabled with it)
    #[test]
    fn a_disabled_rows_controls_are_disabled() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::Checkboxes", "With checkboxes"),
                see("Panda's button is disabled").check(C::aria("button \"About Panda\" [disabled]")),
                s("click:About Panda", "Pressing it does nothing").check(C::text("#Ids::Value", "Selected: 0")).check(C::shows("Nothing shown yet")),
            ],
        ].concat());
    }

    /// RA GridList: should support onAction on items; should support
    /// onAction on list and list items
    #[test]
    fn a_row_acts() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::Actions", "Rows act"),
                s("click:none", "And select nothing"),
                s("click:Dog", "A press acts on Dog").check(C::text("#Ids::Count", "Dog")),
                s("key:Down", "Down to Kangaroo"),
                s("key:Enter", "Enter acts on it").check(C::text("#Ids::Count", "Kangaroo")),
            ],
            code_says(&[".on_action("]),
        ].concat());
    }

    /// RA GridList: should prevent Esc from clearing selection if
    /// escapeKeyBehavior is "none"
    #[test]
    fn escape_clears_rows_unless_told_not_to() {
        play(Story::GridList, [
            vec![
                s("click:Cat", "Select Cat").check(C::aria("row \"Cat\" [selected]")),
                s("click:Dog", "And Dog").check(C::text("#Ids::Value", "Selected: 2")),
                s("key:Escape", "Escape clears them").check(C::text("#Ids::Value", "Selected: 0")),
                s("click:#Arg::EscapeKeeps", "Keep the selection on Escape"),
                s("click:Cat", "Select Cat"),
                s("click:Dog", "And Dog").check(C::text("#Ids::Value", "Selected: 2")),
                s("key:Escape", "Escape keeps them").check(C::text("#Ids::Value", "Selected: 2")),
            ],
            code_says(&[".escape(Escape::Keep)"]),
        ].concat());
    }

    /// RA GridList: should support empty state
    #[test]
    fn an_empty_list_says_so() {
        play(Story::GridList, [
            vec![s("click:a message", "No animals").check(C::shows("No animals")).check(C::aria("status")).check(C::hides("Cat"))],
            code_says(&[".empty(\"No animals\")"]),
        ].concat());
    }

    /// RA GridList: should tab through interactive empty state (shift=false);
    /// (shift=true)
    #[test]
    fn tab_goes_through_an_empty_states_controls() {
        play(Story::GridList, [
            vec![
                s("click:controls of its own", "Its controls").check(C::shows("Add an animal")),
                s("click:Clear selection", "Start before the list"),
                s("key:Tab", "Tab goes to the first control, not the list").check(C::focused("@Add an animal")),
                s("key:Tab", "Then the next").check(C::focused("@Import animals")),
                s("key:shift-Tab", "Shift+Tab goes back").check(C::focused("@Add an animal")),
                s("key:shift-Tab", "And out").check(C::focused("@Clear selection")),
            ],
            code_says(&[".empty_view("]),
        ].concat());
    }

    /// RA GridList: should allow text selection in an empty state input
    #[test]
    fn a_field_in_the_empty_state_keeps_its_keys() {
        play(Story::GridList, [
            vec![
                s("click:controls of its own", "Its controls"),
                s("click:@Search animals", "Into its field"),
                s("key:ctrl-a", "Select its text"),
                s("type:x", "And type over it").check(C::shows("x")).check(C::hides("hello")),
            ],
        ].concat());
    }

    /// RA GridList: should support sections
    #[test]
    fn sections_are_row_groups() {
        play(Story::GridList, [
            vec![s("click:#Arg::Sections", "In sections").check(C::aria("rowgroup \"Mammals\"")).check(C::aria("rowgroup \"Others\"")).check(C::shows("Snake"))],
            tab_in(),
            vec![
                s("key:End", "End goes to the last, in the second").check(C::active("Snake")),
                s("key:Up", "Up goes back into the first, past Panda").check(C::active("Kangaroo")),
            ],
        ].concat());
    }

    /// RA GridList: should support virtualizer; async loading > virtualized >
    /// should have the correct row indicies after loading more items
    #[test]
    fn a_long_lists_rows_say_their_place() {
        play(Story::GridList, [
            vec![s("click:#Arg::Long", "Two hundred animals, those in view mounted").check(C::structure("Cat", "row 1")).check(C::structure("Dog", "row 2")).check(C::hides("Animal 200"))],
            tab_in(),
            vec![s("key:End", "End mounts the last and focuses it").check(C::active("Animal 200")).check(C::structure("Animal 200", "row 200"))],
            code_says(&[".virtualized(40.0)"]),
        ].concat());
    }

    #[test]
    fn an_empty_grid_exposes_its_message_row_even_while_loading() {
        play(Story::GridList, vec![
            s("click:a message", "An empty grid exposes the empty-state row")
                .check(C::aria("row \"No animals\"")).check(C::no_aria("row \"Loading more…\"")),
            s("click:#Arg::InPages", "Before the first page, the loading row and empty message coexist")
                .check(C::aria("row \"Loading more…\"")).check(C::aria("row \"No animals\"")),
            s("wait:1500", "Loaded rows take the place of the empty state")
                .check(C::aria("row \"Cat\"")).check(C::no_aria("row \"No animals\"")),
        ]);
    }

    #[test]
    fn virtual_grid_rows_keep_their_absolute_indices_when_a_page_arrives() {
        play(Story::GridList, vec![
            s("click:#Arg::InPages", "The first loading row occupies the first index")
                .check(C::says("Loading more…", "row index 1")).check(C::no_aria("row \"Cat\"")),
            s("wait:1500", "The data rows acquire their actual indices")
                .check(C::structure("Cat", "row 1")).check(C::structure("Dog", "row 2"))
                .check(C::no_aria("row \"Loading more…\"")),
            s("click:Cat", "Focus the first loaded row"),
            s("key:End", "Reach the end of the page and request the next one")
                .check(C::structure("Animal 20", "row 20")).check(C::aria("row \"Loading more…\""))
                .check(C::never_says("Loading more…", "row index")),
            s("wait:3000", "The second page lands"),
            s("key:Down", "The first newly loaded row follows the previous page")
                .check(C::focused("@Animal 21")).check(C::structure("Animal 21", "row 21")),
        ]);
    }

    /// RA GridList: async loading > should render the loading element when
    /// loading; items arriving after an empty list > should navigate to the
    /// new rows while the list is focused
    #[test]
    fn rows_arriving_while_the_list_has_focus_take_it() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::InPages", "Animals in pages, the first loading").check(C::shows("Loading more…")),
                s("click:Clear selection", "Start before the list"),
                s("key:Tab", "Tab to the list itself, empty").check(C::focused("@Animals")),
                s("wait:1500", "The first page lands").check(C::shows("Cat")),
                s("key:Down", "Down goes into the rows").check(C::focused("@Cat")),
            ],
        ].concat());
    }

    /// RA GridList: items arriving after an empty list > should leave focus
    /// outside the list when items arrive after tabbing away
    #[test]
    fn rows_arriving_after_focus_left_leave_it_be() {
        play(Story::GridList, [
            vec![
                s("click:#Arg::InPages", "Animals in pages, the first loading"),
                s("click:Clear selection", "Start before the list"),
                s("key:Tab", "Tab to the list itself"),
                s("key:Tab", "And past it").check(C::focused("@Select Dog")),
                s("wait:1500", "The first page lands").check(C::shows("Cat")).check(C::focused("@Select Dog")),
            ],
        ].concat());
    }

    /// RA GridList: should support grid layout
    #[test]
    fn a_grid_layouts_arrows_move_between_rows_and_tab_into_one() {
        play(Story::GridList, [
            vec![s("click:#Arg::GridLayout", "Two to a line")],
            tab_in(),
            vec![
                see("Cat has focus").check(C::focused("@Cat")),
                s("key:Right", "Right goes to Dog").check(C::focused("@Dog")),
                s("key:Left", "Left goes back to Cat").check(C::focused("@Cat")),
                s("key:Down", "Down goes a line down").check(C::focused("@Kangaroo")),
                s("key:Down", "And another").check(C::focused("@Snake")),
                s("key:Up", "Up goes back").check(C::focused("@Kangaroo")),
                s("key:Up", "To Cat").check(C::focused("@Cat")),
                s("key:Right", "Right to Dog").check(C::focused("@Dog")),
                s("key:Tab", "Tab goes into Dog's controls").check(C::focused("@About Dog")),
                s("key:Tab", "And on out of the list").check(C::focused("@Select Dog")),
            ],
            code_says(&[".grid_layout(2)"]),
        ].concat());
    }

    /// RA GridList: should support horizontal orientation; should support
    /// horizontal orientation with grid layout
    #[test]
    fn a_horizontal_grid_list() {
        play(Story::GridList, [
            vec![s("click:#Arg::Horizontal", "In a row")],
            tab_in(),
            vec![
                s("key:Down", "Down goes on").check(C::focused("@Dog")),
                s("key:Down", "And on").check(C::focused("@Kangaroo")),
                s("key:Up", "Up goes back").check(C::focused("@Dog")),
                s("key:Tab", "Tab goes into Dog's controls").check(C::focused("@About Dog")),
                s("click:#Arg::GridLayout", "In lines of two"),
            ],
            tab_in(),
            vec![
                s("key:Down", "Down goes on").check(C::focused("@Dog")),
                s("key:Up", "Up goes back").check(C::focused("@Cat")),
                s("key:Right", "Right goes a column on").check(C::focused("@Kangaroo")),
                s("key:Left", "Left goes back").check(C::focused("@Cat")),
                s("key:Tab", "Tab goes into Cat's controls").check(C::focused("@About Cat")),
            ],
            code_says(&[".orientation(Orientation::Horizontal)", ".grid_layout(2)"]),
        ].concat());
    }

    /// RA GridList: focusMode and allowsArrowNavigation > focusMode="child"
    /// with default arrow navigation > ArrowDown from child navigates to
    /// first child of next item; ArrowUp from child navigates to first
    /// child of previous item
    #[test]
    fn focus_coming_to_a_row_goes_to_its_first_control() {
        play(Story::GridList, [
            vec![s("click:first control", "Rows focus their first control")],
            tab_in(),
            vec![
                see("Cat's button has focus").check(C::focused("@About Cat")),
                s("key:Down", "Down goes to Dog's").check(C::focused("@About Dog")),
                s("key:Down", "And Kangaroo's").check(C::focused("@About Kangaroo")),
                s("key:Up", "Up goes back to Dog's").check(C::focused("@About Dog")),
                s("key:Right", "Right from the control goes round to the row").check(C::focused("@Dog")),
                s("key:Right", "And back to the control").check(C::focused("@About Dog")),
            ],
            code_says(&[".child_focus()"]),
        ].concat());
    }

    /// RA GridList: focusMode="child" with default arrow navigation >
    /// ArrowLeft/Right cycles through children and row element
    #[test]
    fn left_and_right_go_round_a_rows_controls() {
        play(Story::GridList, [
            tab_in(),
            vec![
                s("key:Down", "Down to Dog"),
                s("key:Down", "And Kangaroo").check(C::focused("@Kangaroo")),
                s("key:Right", "Right goes to its first control").check(C::focused("@About Kangaroo")),
                s("key:Left", "Left goes back to the row").check(C::focused("@Kangaroo")),
                s("key:Left", "And round to its last control").check(C::focused("@Kangaroo notes")),
                s("key:Down", "A field keeps the arrows").check(C::focused("@Kangaroo notes")),
                s("key:Tab", "Tab leaves the list").check(C::focused("@Select Dog")),
                s("key:shift-Tab", "Shift+Tab comes back to the row").check(C::focused("@Kangaroo")),
            ],
        ].concat());
    }

    /// RA GridList: focusMode="child" with default arrow navigation > RTL >
    /// ArrowLeft/Right RTL cycle: ArrowLeft advances forward, ArrowRight
    /// wraps to last child
    #[test]
    fn right_to_left_the_arrows_swap() {
        play(Story::GridList, [
            vec![s("click:#Arg::Rtl", "Right to left")],
            tab_in(),
            vec![
                s("key:Down", "Down to Dog"),
                s("key:Down", "And Kangaroo"),
                s("key:Left", "Left goes to its first control").check(C::focused("@About Kangaroo")),
                s("key:Right", "Right goes back to the row").check(C::focused("@Kangaroo")),
                s("key:Right", "And round to its last control").check(C::focused("@Kangaroo notes")),
            ],
        ].concat());
    }

    /// RA GridList: focusMode="row" (default) with tab navigation > Tab into
    /// list focuses row, Tab from row enters child, Shift+Tab returns to row
    #[test]
    fn tab_goes_into_a_rows_controls() {
        play(Story::GridList, [
            vec![s("click:#Arg::TabKeys", "Tab reaches the controls")],
            tab_in(),
            vec![
                see("Cat has focus").check(C::focused("@Cat")),
                s("key:Tab", "Tab goes to Cat's button").check(C::focused("@About Cat")),
                s("key:shift-Tab", "Shift+Tab back to the row").check(C::focused("@Cat")),
                s("key:Down", "Down to Dog").check(C::focused("@Dog")),
                s("key:Down", "And Kangaroo").check(C::focused("@Kangaroo")),
                s("key:Tab", "Tab to its button").check(C::focused("@About Kangaroo")),
                s("key:Tab", "Its field").check(C::focused("@Kangaroo notes")),
                s("key:shift-Tab", "Shift+Tab back").check(C::focused("@About Kangaroo")),
                s("key:Down", "Down is the button's, not the list's").check(C::focused("@About Kangaroo")),
                s("key:shift-Tab", "To the row").check(C::focused("@Kangaroo")),
            ],
            code_says(&[".tab_keys()"]),
        ].concat());
    }

    /// RA GridList: tab navigation and textfields > should not navigate rows
    /// when arrow keys are pressed while a text input child has focus
    /// (keyboardNavigationBehavior="tab"); should not trigger typeahead when
    /// typing in a text input child; should not trigger selection when
    /// pressing Space or Enter in a text input child
    #[test]
    fn a_field_in_a_row_keeps_its_keys() {
        play(Story::GridList, [
            vec![s("click:#Arg::TabKeys", "Tab reaches the controls")],
            tab_in(),
            vec![
                s("key:Down", "Down to Dog"),
                s("key:Down", "And Kangaroo"),
                s("key:Tab", "Its button"),
                s("key:Tab", "Its field").check(C::focused("@Kangaroo notes")),
                s("key:Down", "Down stays in the field").check(C::focused("@Kangaroo notes")),
                s("key:Up", "Up too").check(C::focused("@Kangaroo notes")),
                s("key:Left", "Left too").check(C::focused("@Kangaroo notes")),
                s("key:Right", "Right too").check(C::focused("@Kangaroo notes")),
                s("type:d", "Typing writes, it does not find Dog").check(C::focused("@Kangaroo notes")).check(C::shows("d")),
                s("key:Space", "Space writes, it does not select").check(C::text("#Ids::Value", "Selected: 0")),
                s("key:Enter", "Nor does Enter").check(C::text("#Ids::Value", "Selected: 0")).check(C::focused("@Kangaroo notes")),
            ],
        ].concat());
    }

    /// RA GridList: tab navigation and textfields > should not trigger
    /// selection when clicking on a tabbable child in arrow navigation mode;
    /// should not trigger selection when clicking on a tabbable child element
    #[test]
    fn a_click_on_a_rows_control_is_the_controls() {
        play(Story::GridList, [
            vec![
                s("click:@Kangaroo notes", "Click the field").check(C::focused("@Kangaroo notes")).check(C::text("#Ids::Value", "Selected: 0")),
                s("click:About Cat", "Click Cat's button").check(C::shows("Shown: Cat")).check(C::text("#Ids::Value", "Selected: 0")),
                s("click:#Arg::TabKeys", "Tab reaches the controls"),
                s("click:About Dog", "Click Dog's button").check(C::shows("Shown: Dog")).check(C::text("#Ids::Value", "Selected: 0")),
                s("click:Dog", "A click on the row itself selects").check(C::text("#Ids::Value", "Selected: 1")).check(C::aria("row \"Dog\" [selected]")),
            ],
        ].concat());
    }

    /// RA GridList: focusMode and allowsArrowNavigation > focusMode="child"
    /// auto-focuses first child when item receives focus; allowsArrowNavigation
    /// allows arrow key row navigation when focused on child
    #[test]
    fn with_tab_keys_the_arrows_move_rows_from_a_row_or_when_asked() {
        play(Story::GridList, [
            vec![s("click:#Arg::TabKeys", "Tab reaches the controls"), s("click:first control", "Rows focus their first control")],
            tab_in(),
            vec![
                see("Cat's button has focus").check(C::focused("@About Cat")),
                s("key:Down", "Down is the button's").check(C::focused("@About Cat")),
                s("key:shift-Tab", "Shift+Tab to the row").check(C::focused("@Cat")),
                s("key:Down", "Down from the row goes to Dog's button").check(C::focused("@About Dog")),
                s("click:first control, arrows move rows", "The arrows move rows from controls too"),
            ],
            tab_in(),
            vec![
                see("Cat's button has focus").check(C::focused("@About Cat")),
                s("key:Down", "Down goes to Dog's").check(C::focused("@About Dog")),
            ],
            code_says(&[".arrows_from_controls()"]),
        ].concat());
    }

    /// RA GridList: shouldSelectOnPressUp > should select an item on
    /// pressing down when shouldSelectOnPressUp is not provided; should
    /// select an item on pressing down when shouldSelectOnPressUp is false;
    /// should select an item on pressing up when shouldSelectOnPressUp is
    /// true
    #[test]
    fn a_press_selects_a_row_as_it_goes_down_unless_told_otherwise() {
        play(Story::GridList, [
            vec![
                s("press:Dog", "Press a row and hold: selected").check(C::text("#Ids::Value", "Selected: 1")),
                s("release", "Let go: selected once").check(C::text("#Ids::Value", "Selected: 1")),
                s("click:#Arg::OnRelease", "Select as the button comes up"),
                s("press:Dog", "Press and hold: nothing yet").check(C::text("#Ids::Value", "Selected: 0")),
                s("release", "Let go: selected").check(C::text("#Ids::Value", "Selected: 1")),
            ],
            code_says(&[".select_on_press_up()"]),
        ].concat());
    }

}

mod token_field {
    use super::*;

    const V: &str = "#Ids::Value";

    /// Focus the field, the caret put by `select` (UTF-16 units).
    fn at(select: &'static str) -> Vec<Step> {
        vec![s("click:#Ids::Subject", "Focus the field"), s(select, "Put the caret")]
    }

    /// RA TokenField: a named textbox showing its tokens; labelled by its
    /// visible label, described by its description
    #[test]
    fn a_named_textbox_with_its_tokens() {
        play(Story::TokenField, vec![
            see("A text box named Message, a token in its text").check(C::aria("textbox \"Message\"")).check(C::text(V, "Ask [@ada] to review")).check(C::shows("text=@ada")),
            see("Its hint describes it").check(C::described("Message", "Type @ and a name")),
            s("click:#Ids::Control", "A press on its visible label focuses it").check(C::focused("#Ids::Subject")),
        ]);
    }

    #[test]
    fn a_wrapping_token_field_scrolls_a_new_token_into_its_viewport() {
        play(Story::TokenField, vec![
            s("click:Wrapping tags", "Use a growing tag field in a short scroll viewport"),
            s("click:#Ids::Subject", "Focus the empty tags field").check(C::aria("textbox \"Tags\"")),
            s("type:Design,", "Create the first tag").check(C::entirely_visible_in("text=Design", "#Ids::Scroller")),
            s("type: Engineering,", "Type another tag"),
            s("type: Accessibility,", "Create a third tag on a wrapping line"),
            s("type: Testing,", "Create the fourth tag and reveal its entire line")
                .check(C::text(V, "[Design], [Engineering], [Accessibility], [Testing],"))
                .check(C::entirely_visible_in("text=Testing", "#Ids::Scroller"))
                .check(C::focused("#Ids::Subject")),
        ]);
    }

    /// RA TokenField: read only, it takes no edit
    #[test]
    fn read_only_refuses_edits() {
        play(Story::TokenField, [
            vec![s("click:#Arg::ReadOnly", "Make it read-only").check(C::checked("#Arg::ReadOnly", true))],
            at("select:18,18"),
            vec![
                s("type:x", "Type").check(C::text(V, "Ask [@ada] to review")),
                s("key:Backspace", "Backspace").check(C::text(V, "Ask [@ada] to review")),
            ],
        ].concat());
    }

    /// RA TokenField: disabled, it is neither editable nor focusable
    #[test]
    fn disabled_takes_no_focus() {
        play(Story::TokenField, vec![
            s("click:#Arg::Disabled", "Disable it").check(C::aria("textbox \"Message\" [disabled]")),
            s("click:#Ids::Subject", "Press it").check(C::unfocused("#Ids::Subject")),
            s("type:x", "Type").check(C::text(V, "Ask [@ada] to review")),
        ]);
    }

    /// RA TokenField: not focused on mount, and a value changed from
    /// elsewhere does not take focus
    #[test]
    fn focus_stays_where_it_is() {
        play(Story::TokenField, vec![
            see("Nothing focuses it as it shows").check(C::unfocused("#Ids::Subject")),
            s("click:#Ids::Count", "Focus the other field"),
            s("type:x", "Typing there sets the message").check(C::text(V, "x")).check(C::focused("#Ids::Count")).check(C::unfocused("#Ids::Subject")),
        ]);
    }

    /// RA TokenField: the arrows cross a token as one unit, either way
    #[test]
    fn arrows_cross_a_token_whole() {
        play(Story::TokenField, [
            at("select:4,4"),
            vec![
                see("Before the token").check(C::caret("Ask |@ada to review")),
                s("key:Right", "Right crosses it").check(C::caret("Ask @ada| to review")),
                s("key:Left", "Left crosses it back").check(C::caret("Ask |@ada to review")),
                s("key:End", "To the end"),
                s("key:Left", "Left through the text after it"), s("key:Left", "Left"), s("key:Left", "Left"), s("key:Left", "Left"), s("key:Left", "Left"),
                s("key:Left", "Left"), s("key:Left", "Left"), s("key:Left", "Left"), s("key:Left", "Left"),
                s("key:Left", "Left to the token's end").check(C::caret("Ask @ada| to review")),
                s("key:Left", "Left crosses it").check(C::caret("Ask |@ada to review")),
                s("key:Right", "And Right again").check(C::caret("Ask @ada| to review")),
            ],
        ].concat());
    }

    /// RA TokenField: tokens side by side: the arrows go from one to the
    /// next, a token at a time
    #[test]
    fn arrows_between_tokens_side_by_side() {
        play(Story::TokenField, vec![
            s("click:Side by side", "Two tokens side by side").check(C::text(V, "[@ada][@grace] review")),
            s("click:#Ids::Subject", "Focus the field"),
            s("key:Home", "To the start").check(C::caret("|@ada@grace review")),
            s("key:Right", "Right crosses the first").check(C::caret("@ada|@grace review")),
            s("key:Right", "And the second").check(C::caret("@ada@grace| review")),
            s("key:Left", "Left crosses the second back").check(C::caret("@ada|@grace review")),
            s("key:Left", "And the first").check(C::caret("|@ada@grace review")),
        ]);
    }

    /// RA TokenField: a word's move crosses a token as one unit
    #[test]
    fn a_word_crosses_a_token_whole() {
        play(Story::TokenField, [
            at("select:8,8"),
            vec![
                s("key:ctrl-Left", "A word back").check(C::caret("Ask |@ada to review")),
                s("key:ctrl-Right", "A word on").check(C::caret("Ask @ada| to review")),
                s("key:shift-ctrl-Left", "A word back, selecting").check(C::caret("Ask [@ada] to review")),
            ],
        ].concat());
    }

    /// RA TokenField: on macOS, Command with an arrow goes to the line's
    /// start or end, with Shift selecting to it
    #[test]
    fn command_arrows_go_to_the_line_ends_on_a_mac() {
        play(Story::TokenField, [
            vec![
                s("click:Mac", "macOS's keys").check(C::selected("Mac")),
                s("click:#Arg::Multiline", "Several lines"),
            ],
            at("select:18,18"),
            vec![
                s("key:Enter", "A new line"),
                s("type:next", "Type on it").check(C::caret("Ask @ada to review\nnext|")),
                s("key:cmd-Left", "Command+Left: the line's start").check(C::caret("Ask @ada to review\n|next")),
                s("key:cmd-Right", "Command+Right: its end").check(C::caret("Ask @ada to review\nnext|")),
                s("key:shift-cmd-Left", "With Shift, selecting to its start").check(C::caret("Ask @ada to review\n[next]")),
                s("key:Left", "Collapse it").check(C::caret("Ask @ada to review\n|next")),
                s("key:shift-cmd-Right", "Selecting to its end").check(C::caret("Ask @ada to review\n[next]")),
                s("key:alt-Left", "Option+Left: a word").check(C::caret("Ask @ada to review\n|next")),
            ],
        ].concat());
    }

    /// RA TokenField: macOS's Control keys: Control+A and E to the line's
    /// start and end, F and B a character on and back (a token, an emoji
    /// whole)
    #[test]
    fn control_keys_on_a_mac() {
        play(Story::TokenField, [
            vec![s("click:Mac", "macOS's keys").check(C::selected("Mac"))],
            at("select:9,9"),
            vec![
                s("key:ctrl-a", "Control+A: the start").check(C::caret("|Ask @ada to review")),
                s("key:ctrl-e", "Control+E: the end").check(C::caret("Ask @ada to review|")),
                s("select:4,4", "Before the token"),
                s("key:ctrl-f", "Control+F crosses it").check(C::caret("Ask @ada| to review")),
                s("key:ctrl-b", "Control+B crosses it back").check(C::caret("Ask |@ada to review")),
                s("key:ctrl-e", "To the end"),
                s("type:😀", "Type an emoji"),
                s("key:ctrl-b", "Control+B: before the whole emoji").check(C::caret("Ask @ada to review|😀")),
                s("key:ctrl-f", "Control+F: after it").check(C::caret("Ask @ada to review😀|")),
            ],
        ].concat());
    }

    /// RA TokenField: macOS's Control+A and E in several lines go to the
    /// caret's line's start and end
    #[test]
    fn control_keys_by_line_on_a_mac() {
        play(Story::TokenField, [
            vec![s("click:Mac", "macOS's keys"), s("click:#Arg::Multiline", "Several lines")],
            at("select:18,18"),
            vec![
                s("key:Enter", "A new line"),
                s("type:next", "Type on it"),
                s("key:ctrl-a", "Control+A: this line's start").check(C::caret("Ask @ada to review\n|next")),
                s("key:ctrl-e", "Control+E: its end").check(C::caret("Ask @ada to review\nnext|")),
                s("select:2,2", "On the first line"),
                s("key:ctrl-e", "Control+E: the first line's end").check(C::caret("Ask @ada to review|\nnext")),
            ],
        ].concat());
    }

    /// RA TokenField: in right-to-left text the arrows go the way it
    /// reads: Left forward, Right back, by character, word or token, with
    /// Shift selecting; Home and End go to the line's ends; Backspace
    /// deletes the character before the caret
    #[test]
    fn right_to_left_text() {
        play(Story::TokenField, vec![
            s("click:Hebrew", "Hebrew around a token").check(C::text(V, "שלום [@ada] עולם")),
            s("click:#Ids::Subject", "Focus the field"),
            s("key:Home", "Home: the start").check(C::caret("|שלום @ada עולם")),
            s("key:Left", "Left goes forward").check(C::caret("ש|לום @ada עולם")),
            s("key:Right", "Right goes back").check(C::caret("|שלום @ada עולם")),
            s("key:shift-Left", "Shift+Left selects forward"),
            s("key:shift-Left", "Again").check(C::caret("[של]ום @ada עולם")),
            s("key:Home", "Back to the start"),
            s("key:ctrl-Left", "Control+Left: a word forward").check(C::caret("שלום| @ada עולם")),
            s("select:5,5", "Before the token"),
            s("key:Left", "Left crosses the token forward").check(C::caret("שלום @ada| עולם")),
            s("key:Right", "Right crosses it back").check(C::caret("שלום |@ada עולם")),
            s("key:shift-Left", "Shift+Left selects it whole").check(C::caret("שלום [@ada] עולם")),
            s("key:End", "End: the end").check(C::caret("שלום @ada עולם|")),
            s("key:Backspace", "Backspace deletes the character before the caret").check(C::text(V, "שלום [@ada] עול")),
        ]);
    }

    /// RA TokenField: through mixed left-to-right and right-to-left text
    /// and back
    #[test]
    fn mixed_directions_round_trip() {
        let mut steps = vec![
            s("click:Nothing yet", "Start empty"),
            s("click:#Ids::Subject", "Focus the field"),
            s("type:abגדef", "Type mixed text"),
            s("key:Home", "To the start").check(C::caret("|abגדef")),
        ];
        for _ in 0..6 { steps.push(s("key:Right", "Right")); }
        steps.push(see("At the end").check(C::caret("abגדef|")));
        for _ in 0..6 { steps.push(s("key:Left", "Left")); }
        steps.push(see("Back at the start").check(C::caret("|abגדef")));
        play(Story::TokenField, steps);
    }

    /// RA TokenField: a triple click in an empty field, then End, leaves
    /// a caret that types
    #[test]
    fn a_triple_click_in_an_empty_field() {
        play(Story::TokenField, vec![
            s("click:Nothing yet", "Start empty"),
            s("click:#Ids::Subject", "Press the field"),
            s("click:#Ids::Subject", "Twice"),
            s("click:#Ids::Subject", "Three times"),
            s("key:End", "End").check(C::caret("|")),
            s("type:a", "Type").check(C::text(V, "a")),
        ]);
    }

    /// RA TokenField: Shift with the arrows selects a token as one unit,
    /// keeps the selection's direction as it shrinks, and shrinks back to
    /// its anchor before growing the other way
    #[test]
    fn a_selection_grows_over_a_token_whole() {
        play(Story::TokenField, [
            at("select:3,3"),
            vec![
                s("key:shift-Right", "Shift+Right: the space").check(C::caret("Ask[ ]@ada to review")),
                s("key:shift-Right", "And the token, whole").check(C::caret("Ask[ @ada] to review")),
                s("key:shift-Left", "Shift+Left shrinks it, the token whole").check(C::caret("Ask[ ]@ada to review")),
                s("key:shift-Left", "Back to the anchor").check(C::caret("Ask| @ada to review")),
                s("key:shift-Left", "Then the other way").check(C::caret("As[k] @ada to review")),
                s("key:shift-Right", "And back to the anchor").check(C::caret("Ask| @ada to review")),
                s("select:8,8", "After the token"),
                s("key:shift-Left", "Shift+Left selects it whole").check(C::caret("Ask [@ada] to review")),
            ],
        ].concat());
    }

    /// RA TokenField: Shift+arrows after a double click grow the word;
    /// on macOS the word has no direction, so Shift+Left grows it to the
    /// left (elsewhere it is anchored at its start and shrinks)
    #[test]
    fn shift_arrows_grow_a_double_clicked_word() {
        play(Story::TokenField, vec![
            s("click:Nothing yet", "Start empty"),
            s("click:#Ids::Subject", "Focus the field"),
            s("type:aaaa bbbb cccc", "Type three words"),
            s("wait:600", "A moment"),
            s("click:text=bbbb", "Press the middle word"),
            s("click:text=bbbb", "Twice: it is selected").check(C::caret("aaaa [bbbb] cccc")),
            s("key:shift-Right", "Shift+Right grows it to the right").check(C::caret("aaaa [bbbb ]cccc")),
            s("click:Mac", "macOS's keys"),
            s("click:text=bbbb", "Press the word"),
            s("click:text=bbbb", "Twice").check(C::caret("aaaa [bbbb] cccc")),
            s("key:shift-Left", "Shift+Left grows it to the left").check(C::caret("aaaa[ bbbb] cccc")),
        ]);
    }

    /// RA TokenField: Shift with the word keys selects a word at a time
    #[test]
    fn shift_word_keys_select_by_word() {
        play(Story::TokenField, vec![
            s("click:Nothing yet", "Start empty"),
            s("click:#Ids::Subject", "Focus the field"),
            s("type:hello world", "Type two words"),
            s("key:shift-ctrl-Left", "Shift+Control+Left: the last word").check(C::caret("hello [world]")),
            s("key:Home", "To the start"),
            s("key:shift-ctrl-Right", "Shift+Control+Right: the first").check(C::caret("[hello] world")),
        ]);
    }

    /// RA TokenField: on macOS Control+K deletes to the line's end
    #[test]
    fn control_k_deletes_to_the_lines_end_on_a_mac() {
        play(Story::TokenField, [
            vec![s("click:Mac", "macOS's keys"), s("click:#Arg::Multiline", "Several lines"), s("click:Nothing yet", "Start empty")],
            at("select:0,0"),
            vec![
                s("type:hello", "Type a line"), s("key:Enter", "A new line"), s("type:world", "And another"),
                s("select:7,7", "After its first letter"),
                s("key:ctrl-k", "Control+K").check(C::text(V, "hello\nw")).check(C::caret("hello\nw|")),
            ],
        ].concat());
    }

    /// RA TokenField: Windows' keys: Control with an arrow goes by word
    /// (stopping at a token's end), over a token whole, and Control+A selects everything (not, as on a
    /// Mac, the line's start)
    #[test]
    fn control_keys_on_windows() {
        play(Story::TokenField, [
            vec![s("click:Windows", "Windows' keys").check(C::selected("Windows"))],
            at("select:18,18"),
            vec![
                s("key:ctrl-Left", "Control+Left: a word back").check(C::caret("Ask @ada to |review")),
                s("key:ctrl-Left", "Again").check(C::caret("Ask @ada |to review")),
                s("key:ctrl-Left", "To the token's end").check(C::caret("Ask @ada| to review")),
                s("key:ctrl-Left", "Over the token whole").check(C::caret("Ask |@ada to review")),
                s("key:ctrl-a", "Control+A selects it all").check(C::caret("[Ask @ada to review]")),
            ],
        ].concat());
    }

    /// RA TokenField: a press on a token selects it; typing replaces it
    #[test]
    fn a_press_selects_a_token_and_typing_replaces_it() {
        play(Story::TokenField, vec![
            s("click:#Ids::Subject", "Focus the field"),
            s("click:text=@ada", "Press the token").check(C::caret("Ask [@ada] to review")),
            s("type:Ada", "Type over it").check(C::text(V, "Ask Ada to review")),
        ]);
    }

    /// RA TokenField: a double click on a token selects it
    #[test]
    fn a_double_click_selects_a_token() {
        play(Story::TokenField, vec![
            s("click:text=@ada", "Press the token"),
            s("click:text=@ada", "Again, a double click").check(C::caret("Ask [@ada] to review")),
        ]);
    }

    /// RA TokenField: a triple click selects the line, tokens and all
    /// (craft_ui's takes the line's break too)
    #[test]
    fn a_triple_click_selects_the_line() {
        play(Story::TokenField, [
            vec![s("click:#Arg::Multiline", "Several lines")],
            at("select:18,18"),
            vec![
                s("key:Enter", "A new line"),
                s("type:next", "Type on it"),
                s("click:text=@ada", "Press the token"),
                s("click:text=@ada", "Twice"),
                s("click:text=@ada", "Three times").check(C::caret("[Ask @ada to review\n]next")),
            ],
        ].concat());
    }

    /// RA TokenField: deleting or typing over a selection that takes in a
    /// token removes the token whole
    #[test]
    fn an_edit_over_a_token_removes_it_whole() {
        play(Story::TokenField, [
            at("select:1,6"),
            vec![
                s("key:Backspace", "Delete from inside the text into the token").check(C::text(V, "A to review")),
                s("key:ctrl-z", "Undo").check(C::text(V, "Ask [@ada] to review")),
                s("select:2,10", "Select across the token"),
                s("type:X", "Type over it").check(C::text(V, "AsXo review")),
                s("key:ctrl-z", "Undo").check(C::text(V, "Ask [@ada] to review")),
                s("select:2,10", "Select across it again"),
                s("paste:X", "Paste over it").check(C::text(V, "AsXo review")),
            ],
        ].concat());
    }

    /// RA TokenField: tokens side by side: one selection takes both
    #[test]
    fn a_selection_over_tokens_side_by_side() {
        play(Story::TokenField, vec![
            s("click:Side by side", "Two tokens side by side"),
            s("click:#Ids::Subject", "Focus the field"),
            s("select:0,12", "Select both and a letter after").check(C::caret("[@ada@grace r]eview")),
            s("key:Backspace", "Delete them").check(C::text(V, "eview")),
        ]);
    }

    /// RA TokenField: a selection from text to text over several tokens
    /// takes them all
    #[test]
    fn a_selection_over_several_tokens() {
        play(Story::TokenField, [
            at("select:18,18"),
            vec![
                s("type: and @grace ", "Mention another").check(C::text(V, "Ask [@ada] to review and [@grace] ")),
                s("select:1,26", "From the text into the second token"),
                s("key:Delete", "Delete").check(C::text(V, "A ")),
            ],
        ].concat());
    }

    /// RA TokenField: text typed at a token's edge goes before or after
    /// it, never into it
    #[test]
    fn typing_at_a_tokens_edge() {
        play(Story::TokenField, [
            at("select:4,4"),
            vec![
                s("type:X", "Type at the token's start").check(C::text(V, "Ask X[@ada] to review")),
                s("key:ctrl-z", "Undo"),
                s("select:6,6", "A caret inside the token"),
                s("type:Y", "Typing goes after it").check(C::text(V, "Ask [@ada]Y to review")),
                s("key:ctrl-z", "Undo"),
                s("select:8,8", "After it"),
                s("type:Z", "Typing goes after it").check(C::text(V, "Ask [@ada]Z to review")),
            ],
        ].concat());
    }

    /// RA TokenField: text typed before a token at the field's start goes
    /// before it
    #[test]
    fn typing_before_a_lone_token() {
        play(Story::TokenField, vec![
            s("click:Side by side", "Tokens at the start"),
            s("click:#Ids::Subject", "Focus the field"),
            s("key:Home", "To the start"),
            s("type:X", "Type").check(C::text(V, "X[@ada][@grace] review")),
        ]);
    }

    /// RA TokenField: Backspace or Delete beside a token removes it
    /// whole, else the character beyond it
    #[test]
    fn backspace_and_delete_beside_a_token() {
        play(Story::TokenField, [
            at("select:8,8"),
            vec![
                s("key:Backspace", "Backspace after the token").check(C::text(V, "Ask  to review")),
                s("key:ctrl-z", "Undo").check(C::text(V, "Ask [@ada] to review")),
                s("select:4,4", "Before the token"),
                s("key:Delete", "Delete before it").check(C::text(V, "Ask  to review")),
                s("key:ctrl-z", "Undo"),
                s("select:4,4", "Before the token"),
                s("key:Backspace", "Backspace before it: the character before").check(C::text(V, "Ask[@ada] to review")),
                s("key:ctrl-z", "Undo"),
                s("select:8,8", "After the token"),
                s("key:Delete", "Delete after it: the character after").check(C::text(V, "Ask [@ada]to review")),
            ],
        ].concat());
    }

    /// RA TokenField: between tokens side by side, Backspace removes the
    /// one before and Delete the one after; at the start Backspace does
    /// nothing and Delete removes the first
    #[test]
    fn backspace_and_delete_between_tokens() {
        play(Story::TokenField, vec![
            s("click:Side by side", "Two tokens side by side"),
            s("click:#Ids::Subject", "Focus the field"),
            s("select:4,4", "Between them"),
            s("key:Backspace", "Backspace: the first").check(C::text(V, "[@grace] review")),
            s("key:ctrl-z", "Undo").check(C::text(V, "[@ada][@grace] review")),
            s("select:4,4", "Between them"),
            s("key:Delete", "Delete: the second").check(C::text(V, "[@ada] review")),
            s("key:ctrl-z", "Undo").check(C::text(V, "[@ada][@grace] review")),
            s("key:Home", "At the start"),
            s("key:Backspace", "Backspace: nothing").check(C::text(V, "[@ada][@grace] review")),
            s("key:Delete", "Delete: the first").check(C::text(V, "[@grace] review")),
        ]);
    }

    /// RA TokenField: deleting the last character between two tokens
    /// leaves the caret between them
    #[test]
    fn deleting_the_last_character_between_tokens() {
        play(Story::TokenField, vec![
            s("click:Side by side", "Two tokens side by side"),
            s("click:#Ids::Subject", "Focus the field"),
            s("select:4,4", "Between them"),
            s("type:x", "Type a letter").check(C::text(V, "[@ada]x[@grace] review")),
            s("key:Backspace", "Backspace it").check(C::caret("@ada|@grace review")).check(C::text(V, "[@ada][@grace] review")),
            s("type:x", "Again"),
            s("key:Left", "Before it"),
            s("key:Delete", "Delete it").check(C::caret("@ada|@grace review")),
        ]);
    }

    /// RA TokenField: typed or pasted text that matches the pattern
    /// becomes a token, the space after it in what was inserted; not
    /// without it, and never on a deletion
    #[test]
    fn mentions_become_tokens() {
        play(Story::TokenField, [
            at("select:18,18"),
            vec![
                s("paste: @bob ", "Paste a mention and a space").check(C::text(V, "Ask [@ada] to review [@bob] ")),
                s("paste:@a @b ", "Paste two").check(C::text(V, "Ask [@ada] to review [@bob] [@a] [@b] ")),
                s("select:3,3", "Before the space before the token"),
                s("paste:@cy", "Paste a mention with nothing after it").check(C::text(V, "Ask@cy [@ada] to review [@bob] [@a] [@b] ")),
                s("key:Backspace", "A deletion makes no token").check(C::text(V, "Ask@c [@ada] to review [@bob] [@a] [@b] ")),
            ],
        ].concat());
    }

    /// RA TokenField: copied text keeps its tokens when pasted
    #[test]
    fn copy_and_paste_keep_tokens() {
        play(Story::TokenField, [
            at("select:0,8"),
            vec![
                s("copy", "Copy the start, its token with it"),
                s("select:18,18", "At the end"),
                s("paste:Ask @ada", "Paste it").check(C::text(V, "Ask [@ada] to reviewAsk [@ada]")),
                s("select:4,8", "Select the token"),
                s("copy", "Copy it"),
                s("select:13,13", "Inside a word"),
                s("paste:@ada", "Paste it there").check(C::text(V, "Ask [@ada] to r[@ada]eviewAsk [@ada]")),
            ],
        ].concat());
    }

    /// RA TokenField: a paste into several lines keeps its line breaks
    #[test]
    fn a_paste_keeps_its_lines() {
        play(Story::TokenField, vec![
            s("click:Nothing yet", "Start empty"),
            s("click:#Arg::Multiline", "Several lines"),
            s("click:#Ids::Subject", "Focus the field"),
            s("paste:a\nb", "Paste two lines").check(C::text(V, "a\nb")),
        ]);
    }

    /// RA TokenField: a run of typing is one undo step, each field its own
    #[test]
    fn typing_is_one_undo_step_per_field() {
        play(Story::TokenField, vec![
            s("click:#Ids::Count", "Focus the other field"),
            s("type:q", "Type there"),
            s("click:#Ids::Subject", "Focus the message"),
            s("key:End", "To the end"),
            s("type:x", "Type"), s("type:y", "Type"), s("type:z", "Type").check(C::text(V, "qxyz")),
            s("key:ctrl-z", "Undo: the run, not the other field's").check(C::text(V, "q")),
        ]);
    }
}
