//! The Overlays stories' tests: each opens its story on a desktop and a
//! phone and plays its steps there (`craft_ui_gallery::testing::play`).

use craft_ui_gallery::testing::*;

mod dialog {
    use super::*;

    /// Edit and save
    #[test]
    fn edit_and_save() {
        play(Story::Dialog, vec![
            s("click:Edit profile", "Open the dialog").check(C::shows("Profile")).check(C::focused("@Display name")),
            s("key:End", "Go to the end of the name"),
            s("type: Lovelace", "Type more of it"),
            s("click:Save", "Save").check(C::hides("Profile")).check(C::text("#Ids::Value", "Saved: Ada Lovelace")),
        ]);
    }

    #[test]
    fn opening_a_dialog_preserves_the_child_that_requested_focus() {
        play(Story::Dialog, vec![
            s("click:#Arg::FocusTitle", "Enable dialogue title focus when no child requests it"),
            s("click:#Arg::AutoFocus", "Make the second field request focus as it mounts"),
            s("click:Edit profile", "The dialog opens with focus in the second field")
                .check(C::aria("dialog \"Profile\"")).check(C::focused("@Profile note")),
            s("key:Escape", "Closing the dialog restores focus to the opener").check(C::focused("@Edit profile")),
        ]);
    }

    #[test]
    fn keyboard_activation_of_a_menu_item_preserves_the_dialog_fields_autofocus() {
        play(Story::Dialog, vec![
            s("click:#Arg::AutoFocus", "Show the menu and enable autofocus on the second field"),
            s("a11y-focus:@Edit profile", "Begin at the first control in the story"),
            s("key:Tab", "Reach the profile actions menu").check(C::focused("@Profile actions")),
            s("key:Enter", "Open the menu").check(C::focused("@Change display name")).check(C::aria("menuitem \"Change display name\"")),
            s("key:Enter", "Open the dialog from the menu").check(C::no_aria("menuitem \"Change display name\""))
                .check(C::aria("dialog \"Profile\"")).check(C::focused("@Profile note")),
        ]);
    }

    #[test]
    fn a_plain_dialog_can_focus_its_own_title_on_opening() {
        play(Story::Dialog, vec![
            s("click:#Arg::FocusTitle", "Make the dialog announce its title first"),
            s("click:Edit profile", "Focus the dialog itself before its first control")
                .check(C::aria("dialog \"Profile\"")).check(C::focused("@Profile")).check(C::unfocused("@Display name")),
            s("key:Tab", "Tab proceeds to the first dialog field").check(C::focused("@Display name")),
            s("key:Escape", "Return focus when the modal closes").check(C::focused("@Edit profile")),
        ]);
    }

    #[test]
    fn mounting_content_while_a_modal_is_open_exposes_only_its_own_content() {
        play(Story::Dialog, vec![
            s("click:#Arg::Removable", "Enable buttons that mount while the modal is open"),
            s("click:Edit profile", "Open before either new control has mounted")
                .check(C::no_aria("button \"Added inside dialog\"")).check(C::no_aria("button \"Added outside dialog\"")),
            s("click:@Add dialog content", "Mount a control inside the modal and one behind it")
                .check(C::aria("button \"Added inside dialog\"")).check(C::no_aria("button \"Added outside dialog\"")),
            s("key:Escape", "Closing the modal exposes the control it previously concealed")
                .check(C::no_aria("button \"Added inside dialog\"")).check(C::aria("button \"Added outside dialog\"")),
        ]);
    }

    #[test]
    fn notifications_created_during_a_modal_stay_exposed_alongside_it() {
        play(Story::Dialog, vec![
            s("click:#Arg::Removable", "Enable content that mounts dynamically"),
            s("click:Edit profile", "Open the modal before notification content is mounted")
                .check(C::no_aria("alertdialog \"Persistent notice\"")).check(C::no_aria("status \"Update from above the dialog\"")),
            s("click:@Add dialog content", "Mount a notification and live status in the top layer with ordinary page content")
                .check(C::aria("dialog \"Profile\"")).check(C::aria("alertdialog \"Persistent notice\""))
                .check(C::aria("status \"Update from above the dialog\"")).check(C::no_aria("button \"Added outside dialog\"")),
        ]);
    }

    #[test]
    fn the_underlying_page_cannot_scroll_until_a_modal_closes() {
        play(Story::Dialog, vec![
            s("click:#Arg::Scrollbar", "Show a scrollable page behind the dialog"),
            s("scroll:#Ids::Scroller:40", "The page scrolls before the modal opens").check(C::text("#Ids::Count", "Scroll position: 40")),
            s("click:@Open lower dialog", "Open the first modal").check(C::aria("dialog \"Lower dialog\"")),
            s("scroll:#Ids::Scroller:40", "A wheel event over the underlying page does not scroll it")
                .check(C::text("#Ids::Count", "Scroll position: 40")),
            s("key:Escape", "Close the modal"),
            s("scroll:#Ids::Scroller:40", "Scrolling works again").check(C::text("#Ids::Count", "Scroll position: 80")),
        ]);
    }

    #[test]
    fn stacked_modal_scroll_lock_lasts_until_the_last_modal_closes_in_either_order() {
        play(Story::Dialog, vec![
            s("click:#Arg::Scrollbar", "Show the stack of dialogs above a scrollable page"),
            s("click:@Open lower dialog", "Open the lower modal"),
            s("click:@Open upper dialog", "Open the upper modal").check(C::aria("dialog \"Upper dialog\"")),
            s("key:Escape", "Close the upper modal and keep the lower one").check(C::aria("dialog \"Lower dialog\"")),
            s("scroll:#Ids::Scroller:40", "The remaining lower modal locks the page").check(C::text("#Ids::Count", "Scroll position: 0")),
            s("click:@Open upper dialog", "Reopen the upper modal"),
            s("click:@Close lower dialog", "Close the lower one first").check(C::aria("dialog \"Upper dialog\""))
                .check(C::no_aria("dialog \"Lower dialog\"")).check(C::no_aria("button \"Open lower dialog\"")),
            s("scroll:#Ids::Scroller:40", "The remaining upper modal locks the page").check(C::text("#Ids::Count", "Scroll position: 0")),
            s("key:Escape", "Close the last modal").check(C::aria("button \"Open lower dialog\"")).check(C::focused("@Open lower dialog")),
            s("scroll:#Ids::Scroller:40", "The underlying page can scroll again").check(C::text("#Ids::Count", "Scroll position: 40")),
        ]);
    }

    #[test]
    fn an_outside_press_closes_only_the_upper_modal() {
        play(Story::Dialog, vec![
            s("click:#Arg::Scrollbar", "Show the dialog stack"),
            s("click:@Open lower dialog", "Open the lower modal"),
            s("click:@Open upper dialog", "Open the upper modal").check(C::no_aria("dialog \"Lower dialog\"")),
            s("click:4,4", "Dismiss the upper modal at its backdrop").check(C::no_aria("dialog \"Upper dialog\""))
                .check(C::aria("dialog \"Lower dialog\"")).check(C::focused("@Open upper dialog")),
        ]);
    }

    #[test]
    fn a_modal_can_filter_backdrop_clicks() {
        play(Story::Dialog, vec![
            s("click:#Arg::BackdropFilter", "Use the application's backdrop filter"),
            s("click:Edit profile", "Open the dialog").check(C::focused("@Display name")),
            s("click:4,4", "A rejected backdrop click leaves the dialog open")
                .check(C::aria("dialog \"Profile\"")).check(C::focused("@Display name")),
            s("click:@Allow backdrop dismissal", "Allow subsequent backdrop clicks"),
            s("click:4,4", "An accepted backdrop click dismisses the dialog")
                .check(C::no_aria("dialog \"Profile\"")).check(C::focused("@Edit profile")),
        ]);
    }

    #[test]
    fn dismissing_the_date_range_calendar_does_not_also_close_the_dialog() {
        play(Story::Dialog, vec![
            s("click:#Arg::Range", "Include a date range editor in the modal"),
            s("click:Edit profile", "Open the modal").check(C::aria("dialog \"Profile\"")),
            s("click:@Open calendar", "Show the range calendar").check(C::aria("grid \"April 2026\"")),
            s("click:@Tuesday, April 7, 2026", "Choose the first day and keep choosing").check(C::aria("grid \"April 2026\"")),
            s("click:4,4", "The first outside press dismisses only the date picker")
                .check(C::no_aria("grid \"April 2026\"")).check(C::aria("dialog \"Profile\"")),
            s("click:4,4", "A separate outside press dismisses the modal")
                .check(C::no_aria("dialog \"Profile\"")).check(C::focused("@Edit profile")),
        ]);
    }

    /// Escape and Cancel close it
    #[test]
    fn escape_and_cancel_close_it() {
        play(Story::Dialog, vec![
            s("click:Edit profile", "Open the dialog").check(C::shows("Profile")),
            s("key:Escape", "Escape closes it").check(C::hides("Profile")),
            s("click:Edit profile", "Open it again").check(C::shows("Profile")),
            s("click:Cancel", "Cancel closes it too").check(C::hides("Profile")).check(C::text("#Ids::Value", "Chosen: nothing")),
        ]);
    }

    /// Near the top, or centered
    #[test]
    fn near_the_top_or_centered() {
        play(Story::Dialog, [
            vec![
                s("click:Edit profile", "Open the dialog").check(C::near("@Profile", Side::Top)),
                s("key:Escape", "Close it").check(C::hides("Profile")),
                s("click:#Arg::Centered", "Center it").check(C::checked("#Arg::Centered", true)),
                s("click:Edit profile", "Open it again").check(C::near("@Profile", Side::Middle)),
                s("key:Escape", "Close it").check(C::hides("Profile")),
            ],
            code_says(&[".centered()"]),
        ].concat());
    }

    // React Aria's `FocusScope` with `contain`: a modal dialog keeps Tab
    // inside it.

    /// RA FocusScope: focus containment: should contain focus within the
    /// scope (Shift+Tab wraps back); should work with nested elements;
    /// should do nothing if a modifier key is pressed
    #[test]
    fn tab_stays_in_the_dialog() {
        play(Story::Dialog, vec![
            s("click:Edit profile", "Open the dialog").check(C::focused("@Display name")),
            s("key:alt-Tab", "Alt+Tab: focus stays").check(C::focused("@Display name")),
            s("key:Tab", "Tab goes on, into the footer's row").check(C::focused("@Cancel")),
            s("key:Tab", "And on along it").check(C::focused("@Save")),
            s("key:shift-Tab", "Shift+Tab goes back").check(C::focused("@Cancel")),
            s("key:shift-Tab", "To the name").check(C::focused("@Display name")),
            s("key:shift-Tab", "Back to the close button, top right, first in reading order").check(C::focused("@Close")),
            s("key:shift-Tab", "From the first, Shift+Tab wraps to the dialog's last").check(C::focused("@Save")),
            s("key:Tab", "And Tab from the last wraps to the first").check(C::focused("@Close")),
        ]);
    }
    #[test]
    fn explicit_focus_restoration_and_fallback() {
        play(Story::Dialog, vec![
            s("click:#Arg::ChildFocus", "Set a restoration target"),
            s("click:Edit profile", "Open"),
            s("key:Escape", "Close to the explicit target").check(C::focused("@Next")),
            s("click:#Arg::Empty", "Remove the target"),
            s("click:Edit profile", "Open again"),
            s("key:Escape", "Restore to the opener when the target is absent").check(C::focused("@Edit profile")),
        ]);
    }

    #[test]
    fn a_modal_dialog_uses_the_callback_destination() {
        play(Story::Dialog, vec![
            s("click:#Arg::ChildFocus", "Mount the alternate destination"),
            s("click:#Arg::Action", "Have the dialog select the destination through a callback"),
            s("click:Edit profile", "Open from a different control").check(C::focused("@Display name")),
            s("key:Escape", "Close to the selected destination").check(C::focused("@Next")),
        ]);
    }

    #[test]
    fn focus_scope_containment_with_removable_content() {
        play(Story::Dialog, vec![
            s("click:#Arg::Actions", "Add removable controls"),
            s("click:Edit profile", "Open"),
            s("click:@Focus outside", "An app focus request cannot escape").check(C::focused("@Focus outside")),
            s("click:@Remove focused button", "Remove the focused control").check(C::hides("@Remove focused button")).check(C::focused("@Display name")),
            s("key:Escape", "Close after content changed").check(C::focused("@Edit profile")),
        ]);
    }

    #[test]
    fn restores_to_explicit_target_even_with_removed_opener() {
        play(Story::Dialog, vec![
            s("click:#Arg::ChildFocus", "Set the next button as restore target"),
            s("click:#Arg::Actions", "Add removable controls"),
            s("click:Edit profile", "Open"),
            s("click:@Remove opener", "Remove the original trigger"),
            s("key:Escape", "Close to the explicit target").check(C::focused("@Next")).check(C::hides("@Edit profile")),
        ]);
    }

    #[test]
    fn closing_after_removing_the_opener_leaves_focus_unassigned() {
        play(Story::Dialog, vec![
            s("click:#Arg::Actions", "Enable the control that removes the opener"),
            s("click:@Edit profile", "Open the dialog from its trigger"),
            s("click:@Remove opener", "Remove the trigger while the dialog is open"),
            s("key:Escape", "Close the dialog after the opener is gone").check(C::hides("@Edit profile")).check(C::no_focus()),
        ]);
    }

    #[test]
    fn removing_an_explicit_restore_target_while_open_restores_the_opener() {
        play(Story::Dialog, vec![
            s("click:#Arg::Actions", "Enable the control that removes the restore target"),
            s("click:#Arg::ChildFocus", "Use an explicit restoration target").check(C::shows("#Ids::Beside")),
            s("click:@Edit profile", "Open the dialog"),
            s("click:@Remove restoration target", "Remove the alternate target outside the dialog"),
            s("key:Escape", "Fall back to the original trigger").check(C::hides("#Ids::Beside")).check(C::focused("@Edit profile")),
        ]);
    }

    #[test]
    fn modal_tab_skips_unavailable_controls_and_selects_the_field_it_reaches() {
        play(Story::Dialog, vec![
            s("click:#Arg::TabKeys", "Add controls with different Tab behavior"),
            s("click:@Edit profile", "Open the modal").check(C::focused("@Display name"))
                .check(C::aria("button \"Disabled control\" [disabled]")).check(C::no_aria("button \"Hidden control\"")),
            s("key:Tab", "Skip the disabled, hidden, and programmatic-only controls").check(C::focused("@Profile note")),
            s("key:Delete", "Delete clears all of the note selected on Tab").check(C::caret("|")),
            s("type:Another note", "Give the note a new value"),
            s("key:Tab", "Focus the next tabbable control").check(C::focused("@Cancel")),
            s("key:shift-Tab", "Go back to the note").check(C::focused("@Profile note")),
            s("key:Delete", "Shift+Tab also selects the whole value").check(C::caret("|")),
            s("key:shift-Tab", "Reverse traversal also skips the excluded controls").check(C::focused("@Display name")),
        ]);
    }

    #[test]
    fn the_modal_keeps_its_last_focus_on_window_reentry() {
        play(Story::Dialog, vec![
            s("click:@Edit profile", "Open the modal").check(C::focused("@Display name")),
            s("key:Tab", "Move focus off its first field").check(C::focused("@Cancel")),
            s("deactivate", "Leave the window"),
            s("blur", "The host loses focus while the modal is open"),
            s("activate", "Return to the window").check(C::focused("@Cancel")).check(C::ring("@Cancel", true)),
            s("key:Tab", "Resume Tab traversal from the last focused control").check(C::focused("@Save")),
            s("key:Escape", "Close and return to the opener").check(C::focused("@Edit profile")),
        ]);
    }

    #[test]
    fn tab_stops_follow_selection_and_interleaved_controls_in_and_out_of_forms() {
        let mut steps = Vec::new();
        for setting in ["click:Radio group in a form", "click:Radio group outside a form"] {
            steps.extend([
                s(setting, "Set the radio group's form context"),
                s("click:@Edit profile", "Open the dialog before the radio group").check(C::focused("@Display name")),
                s("key:Tab", "Tab enters at the selected radio").check(C::focused("@Team")).check(C::checked("Team", true))
                    .check(C::described("Team", "Shared access for a team.")),
                s("key:Tab", "The interleaved button keeps its own Tab stop").check(C::focused("@Plan details")),
                s("key:Tab", "Skip the remaining radio in the selected group and enter the unchecked group").check(C::focused("@Email")),
                s("key:Tab", "The next unchecked radio is skipped in favor of the button").check(C::focused("@Contact details")),
                s("key:Tab", "A new run of unchecked radios has its own Tab stop").check(C::focused("@Text message")),
                s("key:Tab", "Leave the unchecked group").check(C::focused("@Cancel")),
                s("key:shift-Tab", "Shift+Tab reaches the final unchecked radio").check(C::focused("@Text message")),
                s("key:shift-Tab", "The interleaved button stays in the reverse order").check(C::focused("@Contact details")),
                s("key:shift-Tab", "Enter the previous run from the end").check(C::focused("@Phone call")),
                s("key:shift-Tab", "Skip the remaining unchecked radio").check(C::focused("@Plan details")),
                s("key:shift-Tab", "Shift+Tab returns to the selected radio").check(C::focused("@Team")),
                s("key:shift-Tab", "Shift+Tab leaves the selected group").check(C::focused("@Display name")),
                s("key:Escape", "Close the dialog"),
            ]);
        }
        play(Story::Dialog, steps);
    }

    #[test]
    fn tab_enters_an_unselected_radio_group_from_either_end() {
        play(Story::Dialog, vec![
            s("click:Unselected radio group", "Use a radio group with no selection"),
            s("click:@Edit profile", "Open the dialog before the radio group"),
            s("key:Tab", "Tab enters at the first radio").check(C::focused("@Free")).check(C::checked("Free", false)).check(C::ring("@Free", true)),
            s("key:Tab", "Tab moves past the rest of the group").check(C::focused("@Cancel")),
            s("key:shift-Tab", "Shift+Tab enters from the last radio").check(C::focused("@Enterprise"))
                .check(C::checked("Enterprise", false)).check(C::ring("@Enterprise", true)),
            s("key:shift-Tab", "Shift+Tab leaves after one stop").check(C::focused("@Display name")),
        ]);
    }

    #[test]
    fn radio_arrows_pass_over_other_controls_without_changing_their_focus_behavior() {
        play(Story::Dialog, vec![
            s("click:Radio group outside a form", "Include a button between two radios"),
            s("click:@Edit profile", "Open the dialog"),
            s("key:Tab", "Start at the selected radio").check(C::focused("@Team")),
            s("key:Right", "Right skips the intervening button").check(C::focused("@Enterprise")).check(C::checked("Enterprise", true)),
            s("key:Left", "Left skips it in the other direction").check(C::focused("@Team")).check(C::checked("Team", true)),
            s("key:Tab", "The button is still reachable by Tab").check(C::focused("@Plan details")),
            s("key:Right", "The button keeps its own keys").check(C::focused("@Plan details")).check(C::checked("Team", true)),
        ]);
    }

    #[test]
    fn each_nested_dialog_has_its_own_tab_order_and_restores_its_opener() {
        play(Story::Dialog, vec![
            s("click:#Arg::Nested", "Include two levels of nested dialogs"),
            s("click:@Edit profile", "Open the outer dialog"),
            s("click:@Preferences", "Open the child dialog").check(C::focused("@Profile note")).check(C::no_aria("dialog \"Profile\"")),
            s("key:Tab", "Tab stays in the child dialog").check(C::focused("@Advanced settings")),
            s("key:Tab", "Wrap inside the child").check(C::focused("@Profile note")),
            s("key:shift-Tab", "Wrap back to its last control").check(C::focused("@Advanced settings")),
            s("key:Enter", "Open the third dialog").check(C::focused("@First permission")).check(C::no_aria("dialog \"Preferences\"")),
            s("key:Tab", "The third dialog has its own next control").check(C::focused("@Second permission")),
            s("key:Tab", "The third dialog wraps on itself").check(C::focused("@First permission")),
            s("key:shift-Tab", "Reverse traversal also stays in the third dialog").check(C::focused("@Second permission")),
            s("key:Escape", "Close the third dialog and restore its own trigger").check(C::focused("@Advanced settings")),
            s("key:Escape", "Close the second dialog and restore its trigger").check(C::focused("@Preferences")),
            s("key:Escape", "Close the outer dialog and restore its trigger").check(C::focused("@Edit profile")),
        ]);
    }

}

mod dialog_focus_examples {
    use super::*;

    #[test]
    fn a_popover_dialog_uses_its_visible_heading_and_restores_focus() {
        play(Story::Dialog, vec![
            s("click:@Help popover", "Show the help popover sample"),
            see("The help button starts closed").check(C::expanded("Get help", false)),
            s("click:@Get help", "Open the help dialog and move focus into it")
                .check(C::expanded("Get help", true)).check(C::controls("Get help", "dialog", "Account help"))
                .check(C::aria("heading \"Account help\"")).check(C::labelled_by("Account help", "heading", "Account help"))
                .check(C::focused("@Account help")),
            s("key:Escape", "Closing the dialog restores focus to the help button")
                .check(C::focused("@Get help")).check(C::expanded("Get help", false)).check(C::no_aria("dialog \"Account help\"")),
            s("click:@Get help", "Reopen the help dialog"),
            s("click:@Outside the help popover", "An outside press closes the dialog")
                .check(C::no_aria("dialog \"Account help\"")).check(C::focused("@Outside the help popover")),
        ]);
    }

    fn initially_open_samples() -> [(&'static str, &'static str, &'static str); 3] {
        [
            ("click:@Popover already open", "dialog \"Mounted overlay\"", "@Close mounted overlay"),
            ("click:@Select already open", "listbox \"Overlay trigger\"", "@Cat"),
            ("click:@Modal already open", "dialog \"Mounted overlay\"", "@Close mounted overlay"),
        ]
    }

    #[test]
    fn each_initially_open_overlay_returns_to_its_trigger_without_previous_focus() {
        for (sample, overlay, target) in initially_open_samples() {
            play(Story::Dialog, vec![
                s(sample, "Select a type of overlay that starts open"),
                s("click:#Ids::Control", "Mount the open overlay from an unfocusable region")
                    .check(C::aria(overlay)).check(C::focused(target)),
                s("key:Escape", "Close the overlay and return focus to its trigger")
                    .check(C::no_aria(overlay)).check(C::focused("@Overlay trigger")),
            ]);
        }
    }

    #[test]
    fn each_initially_open_overlay_returns_to_the_previously_focused_control() {
        for (sample, overlay, target) in initially_open_samples() {
            play(Story::Dialog, vec![
                s(sample, "Select a type of overlay that starts open"),
                s("a11y-focus:@Show open overlay", "Focus the control that mounts the example"),
                s("key:Enter", "Mount the open overlay with keyboard focus on Show")
                    .check(C::aria(overlay)).check(C::focused(target)),
                s("key:Escape", "Close the overlay and return focus where it started")
                    .check(C::no_aria(overlay)).check(C::focused("@Show open overlay")).check(C::unfocused("@Overlay trigger")),
            ]);
        }
    }

    #[test]
    fn deleting_a_row_returns_to_its_records_only_with_an_explicit_target() {
        for (sample, overlay) in [
            ("click:@Menu row deletion", "menuitem \"Delete row\""),
            ("click:@Modal row deletion", "dialog \"Confirm deletion\""),
        ] {
            for explicit in [false, true] {
                let mut steps = vec![s(sample, "Select a row with a delete action")];
                if explicit { steps.push(s("click:@Return to records", "Assign the containing records as the return target")); }
                steps.extend([
                    s("click:@Records", "Begin navigation at the records that contain the rows"),
                    s("key:Tab", "Tab reaches the first row's action").check(C::focused("@Alpha actions")),
                    s("key:Enter", "Open the row's delete action").check(C::aria(overlay)).check(C::focused("@Delete row")),
                    s("key:Enter", "Delete the row and close the overlay")
                        .check(C::no_aria("button \"Alpha actions\"")).check(C::no_aria(overlay))
                        .check(C::aria("button \"Beta actions\""))
                        .check(if explicit { C::focused("@Records") } else { C::no_focus() }),
                ]);
                play(Story::Dialog, steps);
            }
        }
    }
}

mod alert_dialog {
    use super::*;

    #[test]
    fn an_alert_dialog_can_reference_an_alternate_description() {
        const TITLE: &str = "Delete this project?";
        const STANDARD: &str = "The project will move to the trash.";
        const ALTERNATE: &str = "The project and its shared links will be removed.";
        play(Story::AlertDialog, vec![
            s("click:Standard detail", "Use the alert dialog's standard description"),
            s("click:Delete project", "The dialog refers to its visible header description")
                .check(C::described_by(TITLE, "text", STANDARD)).check(C::described(TITLE, STANDARD)),
            s("key:Escape", "Close the dialog"),
            s("click:Alternate detail", "Supply a different description element"),
            s("click:Delete project", "The explicit source supplies the description while both notes are visible")
                .check(C::shows(STANDARD)).check(C::shows(ALTERNATE))
                .check(C::described_by(TITLE, "text", ALTERNATE)).check(C::described(TITLE, ALTERNATE)),
        ]);
    }

    /// Cancel
    #[test]
    fn cancel() {
        play(Story::AlertDialog, vec![
            s("click:Delete project", "Ask to delete").check(C::shows("Delete this project?")),
            s("click:Cancel", "Cancel").check(C::hides("Delete this project?")).check(C::text("#Ids::Value", "Not deleted")),
        ]);
    }

    /// Confirm
    #[test]
    fn confirm() {
        play(Story::AlertDialog, vec![
            s("click:Delete project", "Ask to delete").check(C::shows("Delete this project?")),
            s("click:Delete", "Confirm").check(C::hides("Delete this project?")).check(C::text("#Ids::Value", "Deleted")),
        ]);
    }

    /// Danger, or not
    #[test]
    fn danger_or_not() {
        play(Story::AlertDialog, [
            vec![
                s("click:Delete project", "Ask to delete").check(C::painted("@Delete", ColorToken::Danger)),
                s("key:Escape", "Close it").check(C::hides("Delete this project?")),
                s("click:#Arg::Danger", "Not a dangerous action").check(C::checked("#Arg::Danger", false)),
                s("click:Delete project", "Ask again").check(C::unpainted("@Delete", ColorToken::Danger)),
                s("key:Escape", "Close it").check(C::hides("Delete this project?")),
            ],
            code_says(&[".ok_text(\"Delete\")\n"]),
        ].concat());
    }

    /// RA useInteractOutside: disable interact outside events: does not
    /// handle touch events if disabled
    #[test]
    fn a_touch_outside_does_nothing() {
        play(Story::AlertDialog, vec![
            s("click:Delete project", "Ask to delete").check(C::shows("Delete this project?")),
            s("tap:4,4", "Tap outside it, in the corner: it stays open").check(C::shows("Delete this project?")),
            s("click:4,4", "Nor does a click there close it").check(C::shows("Delete this project?")),
        ]);
    }
}

mod popover {
    use super::*;

    #[test]
    fn an_isolated_popover_hides_the_surrounding_page_until_dismissed() {
        play(Story::Popover, vec![
            s("click:#Arg::IsolateAccessibility", "Enable accessibility isolation")
                .check(C::aria("button \"Before scope\"")),
            s("click:Filters", "Read the focused dialog and its controls")
                .check(C::aria("dialog \"Filters\"")).check(C::focused("@Filters"))
                .check(C::aria("checkbox \"Only unread\"")).check(C::no_aria("button \"Filters\""))
                .check(C::no_aria("button \"Before scope\"")),
            s("key:Escape", "Dismiss the popover and restore the rest of the page")
                .check(C::no_aria("dialog \"Filters\"")).check(C::aria("button \"Before scope\""))
                .check(C::focused("@Filters")),
        ]);
    }

    #[test]
    fn tab_leaves_a_restoring_scope_after_its_opener() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show controls on either side of the opener"),
            s("click:@Open scope", "Open a scope that focuses its first control").check(C::focused("@First scope action")),
            s("key:Tab", "Tab stays inside while there is another control").check(C::focused("@Middle scope action")),
            s("key:Tab", "Focus the last control").check(C::focused("@Last scope action")),
            s("key:Tab", "Leave the scope after the opener even when the scope is rendered last")
                .check(C::focused("@After scope")).check(C::shows("Last scope action")),
        ]);
    }

    #[test]
    fn tab_leaves_a_scope_even_when_its_controls_follow_the_opener() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the scope example"),
            s("click:#Arg::ScopeBetween", "Render the scope between the opener and the next control"),
            s("click:@Open scope", "Open it").check(C::focused("@First scope action")),
            s("click:@Last scope action", "Focus the last control"),
            s("key:Tab", "The next stop outside the scope is after the opener").check(C::focused("@After scope")),
        ]);
    }

    #[test]
    fn shift_tab_leaves_a_restoring_scope_before_its_opener() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show controls on either side of the opener"),
            s("click:@Open scope", "Open a scope that focuses its first control").check(C::focused("@First scope action")),
            s("key:shift-Tab", "Leave the scope before the opener").check(C::focused("@Before scope"))
                .check(C::shows("First scope action")),
        ]);
    }

    #[test]
    fn a_scope_resumes_tabbing_from_its_opener_after_a_child_autofocuses() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the scope example"),
            s("click:Last child", "Let the last child request focus on mount"),
            s("click:@Open scope", "Open it and let that child take focus").check(C::focused("@Last scope action")),
            s("key:Tab", "Tab leaves to the control immediately after the opener").check(C::focused("@After scope")),
            s("key:Escape", "Close while the focus is outside the scope"),
            s("click:First child", "Let the first child request focus on mount"),
            s("click:@Open scope", "Open it with the first child focused").check(C::focused("@First scope action")),
            s("key:shift-Tab", "Shift+Tab leaves to the control immediately before the opener").check(C::focused("@Before scope")),
        ]);
    }

    #[test]
    fn closing_a_scope_restores_its_opener_after_a_child_autofocuses() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the scope example"),
            s("click:Last child", "Let a later child request focus on mount"),
            s("click:@Open scope", "The last child takes focus instead of the first").check(C::focused("@Last scope action")),
            s("key:Escape", "Unmount the scope and the focused child").check(C::hides("Last scope action")).check(C::focused("@Open scope")),
        ]);
    }

    #[test]
    fn closing_a_scope_does_not_move_focus_from_an_outside_control() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the scope example"),
            s("click:Stay on trigger", "Open without automatically moving focus"),
            s("click:@Open scope", "The scope appears and focus stays on the trigger")
                .check(C::shows("First scope action")).check(C::focused("@Open scope")),
            s("click:@After scope", "Close it with a separate button and keep focus there")
                .check(C::hides("First scope action")).check(C::focused("@After scope")),
            s("click:@Open scope", "Open it again"),
            s("key:Tab", "Tab to the following control outside the scope").check(C::focused("@After scope")),
            s("key:Escape", "Closing it from that control leaves focus where it is")
                .check(C::hides("First scope action")).check(C::focused("@After scope")),
        ]);
    }

    #[test]
    fn a_scope_with_entry_focus_preserves_an_autofocused_child() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the focus scope"),
            s("click:Enter with last child focused", "Enable scope entry focus and autofocus on the last child"),
            s("click:@Open scope", "The scope preserves the last child's autofocus").check(C::focused("@Last scope action")),
        ]);
    }

    #[test]
    fn focus_stays_in_the_entered_scope_with_another_containing_scope_beside_it() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the scope example"),
            s("click:#Arg::Multiple", "Mount two adjacent scopes with separate containment")
                .check(C::aria("button \"First action in second scope\"")),
            s("click:@First scope action", "Enter the first scope").check(C::focused("@First scope action")),
            s("key:Tab", "Move forward within the first scope").check(C::focused("@Middle scope action")),
            s("key:Tab", "Skip its hidden control").check(C::focused("@Last scope action")),
            s("key:Tab", "Wrap within the entered scope").check(C::focused("@First scope action")),
            s("key:shift-Tab", "Wrap in reverse").check(C::focused("@Last scope action")),
            s("key:shift-Tab", "Move to the middle").check(C::focused("@Middle scope action")),
            s("key:shift-Tab", "Return to the first control").check(C::focused("@First scope action")),
            s("key:Home", "The first scope rejects an app focus request to the second").check(C::focused("@First scope action")),
            s("key:Escape", "Unmount both scopes and release their focus containment")
                .check(C::hides("@First action in second scope")),
        ]);
    }

    #[test]
    fn an_explicit_restore_target_is_skipped_after_focus_leaves_the_scope() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show controls on either side of the scope"),
            s("click:#Arg::ChildFocus", "Give restoration its own target before the scope"),
            s("click:Last child", "Open with focus inside the scope"),
            s("click:@Open scope", "First confirm the explicit target works").check(C::focused("@Last scope action")),
            s("key:Escape", "Restore focus to the designated target").check(C::focused("@Before scope")),
            s("click:@Open scope", "Reopen the scope").check(C::focused("@Last scope action")),
            s("key:Tab", "Move focus outside while the scope remains open").check(C::focused("@After scope"))
                .check(C::shows("First scope action")),
            s("key:Escape", "Close the scope and preserve focus on the outside control")
                .check(C::hides("First scope action")).check(C::focused("@After scope")),
        ]);
    }

    #[test]
    fn a_restore_callback_can_choose_a_target_the_default_or_no_focus() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the scope example"),
            s("click:Return to the first control", "Choose a separate destination"),
            s("click:@Open scope", "Open from the trigger"),
            s("key:Escape", "Use the separate destination").check(C::focused("@Before scope"))
                .check(C::text("#Ids::Count", "Restoration 1: keyboard, opener")),
            s("click:Return the default target", "Return the supplied target explicitly"),
            s("click:@Open scope", "Open the scope again"),
            s("key:Escape", "The callback returns the trigger reference").check(C::focused("@Open scope")),
            s("click:Let the scope choose", "Use the default restoration behavior"),
            s("click:@Open scope", "Open the scope again"),
            s("key:Escape", "The default behavior also reaches the trigger").check(C::focused("@Open scope")),
            s("click:Leave focus unset", "Tell the callback to skip restoration"),
            s("click:@Open scope", "Open the scope again"),
            s("key:Escape", "The scope closes without restoring focus")
                .check(C::no_focus()).check(C::text("#Ids::Count", "Restoration 4: keyboard, opener")),
        ]);
    }

    #[test]
    fn restoration_reports_the_current_interaction_and_default_target() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the scope example"),
            s("click:Return the default target", "Have the callback return the default target"),
            s("click:@Open scope", "Open the scope"),
            s("key:Escape", "Close with the keyboard").check(C::text("#Ids::Count", "Restoration 1: keyboard, opener"))
                .check(C::focused("@Open scope")),
            s("click:@Open scope", "Reopen the scope"),
            s("click:@First scope action", "Close with a pointer").check(C::text("#Ids::Count", "Restoration 2: pointer, opener"))
                .check(C::focused("@Open scope")),
            s("click:@Open scope", "Reopen the scope"),
            s("a11y-activate:@First scope action", "Close through the accessibility action")
                .check(C::text("#Ids::Count", "Restoration 3: virtual, opener")).check(C::focused("@Open scope")),
        ]);
    }

    #[test]
    fn restoration_reports_a_mounted_parent_scope_target_if_the_opener_is_removed() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the focus scope"),
            s("click:#Arg::Contain", "Place the scope inside a second focus scope"),
            s("click:Return the default target", "Have the callback use the supplied reference"),
            s("click:@Open scope", "Open before removing the trigger"),
            s("click:@Middle scope action", "Remove the original opener").check(C::hides("@Open scope")),
            s("key:Escape", "The callback receives the first control in the parent scope")
                .check(C::text("#Ids::Count", "Restoration 1: keyboard, first control")).check(C::focused("@Before scope")),
        ]);
    }

    #[test]
    fn restoration_can_select_a_destination_without_a_default_target() {
        play(Story::Popover, vec![
            s("click:#Arg::RestoringScope", "Show the scope example"),
            s("click:Use the first control if the opener is gone", "Give the callback a fallback of its own"),
            s("click:@Open scope", "Open before removing the trigger"),
            s("click:@Middle scope action", "Remove the original opener").check(C::hides("@Open scope")),
            s("key:Escape", "The callback receives no default and supplies its own reference")
                .check(C::text("#Ids::Count", "Restoration 1: keyboard, no target")).check(C::focused("@Before scope")),
        ]);
    }

    #[test]
    fn an_anchored_overlay_uses_the_callback_destination() {
        play(Story::Popover, vec![
            s("click:Return to the first control", "Choose a destination outside the overlay"),
            s("click:Filters", "Open the popover from its own trigger").check(C::focused("@Only unread")),
            s("key:Escape", "Dismiss the popover and focus the chosen destination")
                .check(C::no_aria("dialog \"Filters\"")).check(C::focused("@Before scope")),
        ]);
    }

    #[test]
    fn an_outside_press_can_be_allowed_or_ignored_based_on_its_element() {
        play(Story::Popover, vec![
            s("click:#Arg::OutsideFilter", "Protect the adjacent Activity scroller"),
            s("click:Filters", "Open the popover").check(C::aria("dialog \"Filters\"")),
            s("click:Activity 1", "An outside press on Activity leaves the popover open")
                .check(C::aria("dialog \"Filters\"")),
            s("click:4,4", "A click in the unprotected page margin dismisses the popover")
                .check(C::no_aria("dialog \"Filters\"")),
            s("click:Filters", "Reopen").check(C::aria("dialog \"Filters\"")),
            s("key:Escape", "Keyboard dismissal remains available")
                .check(C::no_aria("dialog \"Filters\"")).check(C::focused("@Filters")),
        ]);
    }

    /// RAC Popover: works with a dialog; labels a standalone popover by
    /// its trigger when no aria-label is provided; prefers aria-label over
    /// the trigger label
    #[test]
    fn a_dialog_named_by_its_trigger() {
        play(Story::Popover, [
            vec![
                s("click:Filters", "Open it: a dialog named by its trigger").check(C::aria("dialog \"Filters\"")).check(C::controls("Filters", "dialog", "Filters")).check(C::says("Filters", "labelled by")),
                s("key:Escape", "Close it"),
                s("click:#Arg::Label", "Give it a label of its own").check(C::checked("#Arg::Label", true)),
                s("click:Filters", "Open it: named by its label").check(C::aria("dialog \"Filter options\"")),
            ],
            code_says(&[".label(\"Filter options\")"]),
        ].concat());
    }

    /// RAC Popover: should handle focus
    #[test]
    fn focus_goes_in_and_back() {
        play(Story::Popover, vec![
            s("click:Filters", "Open it: focus goes in").check(C::focused("@Only unread")),
            s("key:Escape", "Close it: focus back on the trigger").check(C::hides("Only unread")).check(C::focused("@Filters")),
            s("click:Filters", "Open it again").check(C::focused("@Only unread")),
            s("click:#Ids::Panel", "A press outside closes it").check(C::hides("Only unread")),
        ]);
    }

    /// RA DismissButton: should have a default aria-label; should accept an
    /// aria-label; should accept an aria-labelledby (with and without an
    /// aria-label)
    #[test]
    fn hidden_dismiss_buttons_at_its_ends() {
        play(Story::Popover, [
            vec![
                s("click:Filters", "Open it: a Dismiss button for screen readers").check(C::aria("button \"Dismiss\"")).check(C::drawn("@Dismiss", false)),
                s("key:Escape", "Close it"),
                s("click:Close filters", "Name it").check(C::selected("Close filters")),
                s("click:Filters", "Open it").check(C::aria("button \"Close filters\"")),
                s("key:Escape", "Close it"),
                s("click:By the heading", "Name it by the heading").check(C::selected("By the heading")),
                s("click:Filters", "Open it").check(C::aria("button \"Filter by Dismiss\"")),
                s("click:@Filter by Dismiss", "Use it: it closes").check(C::hides("Only unread")),
            ],
            code_says(&[".dismiss_labelled_by("]),
        ].concat());
    }

    /// RA useOverlayPosition: should close the overlay when the trigger
    /// scrolls (and the body, the document, the window: whatever scroll
    /// container holds the trigger); useOverlayTrigger: the same with
    /// useOverlayPosition
    #[test]
    fn scrolling_its_trigger_closes_it() {
        play(Story::Popover, vec![
            s("click:Filters", "Open it").check(C::shows("Only unread")),
            s("scroll:#Ids::Subject:40", "Scroll what holds the trigger (over the trigger): it closes").check(C::hides("Only unread")),
        ]);
    }

    /// RA useOverlayPosition and useOverlayTrigger: should not close the
    /// overlay when an adjacent scrollable region scrolls; usePopover:
    /// should not close popover on scroll (of its own content)
    #[test]
    fn other_scrolling_keeps_it_open() {
        play(Story::Popover, vec![
            s("click:Filters", "Open it").check(C::shows("Only unread")),
            s("scroll:#Ids::Beside:60", "Scroll the area beside it: it stays").check(C::shows("Only unread")),
            s("scroll:#Ids::Inner:30", "Scroll its own list: it stays").check(C::shows("Only unread")),
        ]);
    }

    /// Open, use and close
    #[test]
    fn open_use_and_close() {
        play(Story::Popover, vec![
            s("click:Filters", "Open it").check(C::shows("Only unread")),
            s("click:Only unread", "Use what it holds").check(C::checked("Only unread", true)).check(C::shows("Only unread")),
            s("key:Escape", "Escape closes it").check(C::hides("Only unread")).check(C::text("#Ids::Value", "on")),
        ]);
    }

    // React Aria's `useInteractOutside`: what closes an overlay from
    // outside it, and what does not.

    /// RA useInteractOutside: should not fire interact outside if there is
    /// a pointer up (mouse up) event without a pointer down first
    #[test]
    fn a_press_from_inside_let_go_outside_keeps_it_open() {
        play(Story::Popover, vec![
            s("click:Filters", "Open it").check(C::shows("Only unread")),
            s("press:Only unread", "Press inside it and hold"),
            s("hover:#Ids::CodeTab", "Move out of it"),
            s("release", "Let go outside: it stays open").check(C::shows("Only unread")),
            s("click:#Ids::CodeTab", "A press that starts outside closes it").check(C::hides("Only unread")),
        ]);
    }

    /// RA useInteractOutside: touch events: should fire interact outside
    /// events; should not fire interact outside if there is a touch end
    /// event without a touch start first
    #[test]
    fn a_touch_outside_closes_it() {
        play(Story::Popover, vec![
            s("tap:Filters", "Open it with a tap").check(C::shows("Only unread")),
            s("touch-hold:Only unread", "A finger down inside it"),
            s("lift-near:#Ids::CodeTab", "Lifted outside: it stays open").check(C::shows("Only unread")),
            s("tap:#Ids::CodeTab", "A tap outside closes it").check(C::hides("Only unread")),
        ]);
    }

    /// RA useInteractOutside: should only listen for the left mouse button
    /// (pointer and mouse events)
    #[test]
    fn only_a_primary_press_outside_closes_it() {
        play(Story::Popover, vec![
            s("click:Filters", "Open it").check(C::shows("Only unread")),
            s("right-click:#Ids::CodeTab", "A right press outside: it stays open").check(C::shows("Only unread")),
            s("click:#Ids::CodeTab", "A primary press closes it").check(C::hides("Only unread")),
        ]);
    }

}

mod focus_scope_examples {
    use super::*;

    #[test]
    fn a_later_portaled_scope_takes_focus_when_it_is_requested() {
        play(Story::Popover, vec![
            s("click:@Delayed portal", "Select the example with a delayed portal"),
            s("a11y-focus:@Parent control", "Activate the parent scope").check(C::focused("@Parent control")),
            s("key:Home", "Mount a nested scope in the separate overlay layer")
                .check(C::aria("button \"Child one\"")).check(C::focused("@Parent control")),
            s("a11y-focus:@Child one", "The newly mounted portal can take focus")
                .check(C::focused("@Child one")),
        ]);
    }

    #[test]
    fn a_non_containing_portal_allows_focus_back_to_the_parent() {
        play(Story::Popover, vec![
            s("click:@Non-containing portal", "The parent scope takes focus").check(C::focused("@Parent control")),
            s("a11y-focus:@Child one", "Focus can enter the portal").check(C::focused("@Child one")),
            s("key:Tab", "Tab reaches the next control in the same portal").check(C::focused("@Child two")),
            s("key:Tab", "The portal belongs to the parent's Tab order").check(C::focused("@Parent control")),
            s("a11y-focus:@Child one", "Move focus back into the child scope"),
            s("a11y-focus:@Parent control", "The child scope allows focus to return to the parent").check(C::focused("@Parent control")),
        ]);
    }

    #[test]
    fn a_containing_portal_keeps_focus_in_the_child_scope_once_entered() {
        play(Story::Popover, vec![
            s("click:@Containing portal", "The parent scope takes focus").check(C::focused("@Parent control")),
            s("a11y-focus:@Child one", "The child scope becomes active").check(C::focused("@Child one")),
            s("a11y-focus:@Parent control", "An app focus request cannot escape the containing portal").check(C::focused("@Child one")),
            s("key:Tab", "Tab moves through the child scope").check(C::focused("@Child two")),
            s("key:Tab", "Tab wraps within the child portal").check(C::focused("@Child one")),
        ]);
    }

    #[test]
    fn inline_non_containing_scopes_share_the_parent_tab_order() {
        for (pick, description) in [
            ("click:@Inline scope", "Open the inline example without restoration"),
            ("click:@Restoring inline scope", "Open the inline example with restoration"),
        ] {
            play(Story::Popover, vec![
                s(pick, description).check(C::focused("@Parent control")),
                s("key:Tab", "Tab reaches the first child").check(C::focused("@Child one")),
                s("key:Tab", "Tab reaches the second child").check(C::focused("@Child two")),
                s("key:Tab", "Tab reaches the third child").check(C::focused("@Child three")),
                s("key:Tab", "Tab wraps to the parent control").check(C::focused("@Parent control")),
                s("key:shift-Tab", "Shift+Tab wraps to the third child").check(C::focused("@Child three")),
            ]);
        }
    }

    #[test]
    fn a_scope_without_an_opener_tabs_in_tree_order() {
        play(Story::Popover, vec![
            s("click:@Scope without opener", "Select the scope that can mount without an opener"),
            s("click:#Ids::Control", "Mount the scope by pressing a non-focusable region")
                .check(C::no_focus()),
            s("a11y-focus:@Inside the scope", "Set focus directly on its child"),
            s("key:Tab", "Tab follows tree order after the scope").check(C::focused("@After the scope")),
            s("a11y-focus:@Inside the scope", "Set focus on the same child again"),
            s("key:shift-Tab", "Shift+Tab follows tree order before the scope").check(C::focused("@Before the scope")),
        ]);
    }

    fn panels() -> [&'static str; 3] {
        ["click:@Independent panel", "click:@Restoring panel", "click:@Panel with callback"]
    }

    #[test]
    fn a_later_dialog_restores_to_its_rows_after_deleting_its_opener() {
        for sample in panels() {
            play(Story::Popover, vec![
                s(sample, "Select a panel focus restoration policy"),
                s("click:@Panel", "Open the independent panel"),
                s("click:@Panel action", "Put focus in the independent panel"),
                s("click:@Delete Alpha", "Open the delete dialog from a row")
                    .check(C::focused("@Confirm deletion")),
                s("click:@Confirm deletion", "Remove the opening row and close the dialog")
                    .check(C::no_aria("button \"Delete Alpha\"")).check(C::aria("button \"Delete Beta\""))
                    .check(C::aria("button \"Panel action\"")).check(C::focused("@Rows")).check(C::unfocused("@Panel")),
            ]);
        }
    }

    #[test]
    fn popover_tabs_out_after_its_trigger_regardless_of_independent_panel_policy() {
        for sample in panels() {
            play(Story::Popover, vec![
                s(sample, "Select a panel focus restoration policy"),
                s("click:@Open sample popover", "Open the popover"),
                s("click:@Panel", "Open another panel while the popover is mounted"),
                s("click:@Panel action", "Focus the other panel"),
                s("click:@Save", "Move focus outside both scopes"),
                s("click:@Popover action", "Move focus into the popover"),
                s("key:Tab", "Tab continues after the popover trigger").check(C::focused("@After popover")),
            ]);
        }
    }

    #[test]
    fn an_independent_replacement_dialog_restores_the_removed_menu_items_trigger() {
        play(Story::Popover, vec![
            s("click:@Replacement dialog", "Open the sibling scope example"),
            s("a11y-focus:@Extra control", "Give an earlier control focus for disambiguation"),
            s("key:Tab", "Reach the menu opener").check(C::focused("@Open sample menu")),
            s("key:Enter", "Open the menu from its trigger").check(C::focused("@Open replacement dialog")),
            s("key:Enter", "Close the menu and open an independent dialog in the same update")
                .check(C::no_aria("button \"Open replacement dialog\"")).check(C::focused("@Close replacement dialog")),
            s("key:Enter", "Closing the replacement dialog returns to the original trigger")
                .check(C::focused("@Open sample menu")).check(C::unfocused("@Extra control")),
        ]);
    }
}

mod tooltip {
    use super::*;

    /// Shown after a rest
    #[test]
    fn shown_after_a_rest() {
        play(Story::Tooltip, vec![
            s("hover:Copy link", "Rest the pointer on the button"),
            see("After a moment, its hint shows").check(C::shows("Copies the page's address")),
            s("hover:#Ids::Panel", "Move away").check(C::hides("Copies the page's address")),
        ]);
    }

    /// RA useTooltip: opens tooltip immediately on hover with `delay: 0`
    #[test]
    fn no_delay_shows_it_at_once() {
        play(Story::Tooltip, vec![
            s("click:No delay", "No delay").check(C::selected("No delay")),
            s("hover:Copy link", "The pointer comes: it shows at once").check(C::shows("Copies the page's address")),
        ]);
    }

    /// RA useTooltip: keeps tooltip open when it gets hovered; hides
    /// tooltip when hover leaves; keeps tooltip open when hover returns to
    /// trigger from the tooltip
    #[test]
    fn the_pointer_may_rest_on_it() {
        play(Story::Tooltip, vec![
            s("hover:Copy link", "Rest the pointer on the button"),
            see("It shows").check(C::shows("Copies the page's address")),
            s("hover:Copies the page's address", "Move onto the tooltip: it stays").check(C::shows("Copies the page's address")),
            s("hover:Copy link", "Back to the button: it stays").check(C::shows("Copies the page's address")),
            s("hover:Copies the page's address", "Onto it again"),
            s("hover:#Ids::Panel", "Away from both: it goes").check(C::hides("Copies the page's address")),
        ]);
    }

    /// RAC Tooltip: shows on hover when button has isPending
    #[test]
    fn a_pending_button_shows_it_too() {
        play(Story::Tooltip, vec![
            s("click:#Arg::Loading", "The button is pending").check(C::says("Copy link", "busy")),
            s("hover:Copy link", "Rest the pointer on it"),
            see("Its tooltip shows").check(C::shows("Copies the page's address")),
        ]);
    }

    /// RAC Tooltip: shows on focus; should support custom Focusable trigger
    /// on focus
    #[test]
    fn keyboard_focus_shows_it_at_once() {
        play(Story::Tooltip, vec![
            s("click:Share", "Click the other button: a pointer's focus shows nothing").check(C::hides("Copies the page's address")),
            s("key:shift-Tab", "Tab back to Copy link: its tooltip shows at once").check(C::focused("@Copy link")).check(C::shows("Copies the page's address"))
                .check(C::aria("tooltip")).check(C::says("Copy link", "described \"Copies the page's address\"")),
            s("key:Tab", "Tab away: it goes").check(C::hides("Copies the page's address")),
        ]);
    }

    /// RAC Tooltip: should hide tooltip on scroll
    #[test]
    fn a_scroll_hides_it() {
        play(Story::Tooltip, vec![
            s("hover:Copy link", "Rest the pointer on the button"),
            see("It shows").check(C::shows("Copies the page's address")),
            s("scroll:#Ids::Scroller:60", "Scroll what holds the button: it goes").check(C::hides("Copies the page's address")),
        ]);
    }

    /// RA useTooltipTriggerState: closes with a custom close delay less
    /// than the default
    #[test]
    fn a_short_close_delay() {
        play(Story::Tooltip, vec![
            s("click:Closes after 450 ms", "A short close delay").check(C::selected("Closes after 450 ms")),
            s("hover:Copy link", "Rest the pointer on the button"),
            see("It shows").check(C::shows("Copies the page's address")),
            s("hover:#Ids::Panel", "Move away: it stays a moment").check(C::shows("Copies the page's address")),
            see("Then goes").check(C::hides("Copies the page's address")),
        ]);
    }

    /// RA useTooltipTriggerState: closes with a custom close delay more
    /// than the default
    #[test]
    fn a_long_close_delay() {
        play(Story::Tooltip, vec![
            s("click:Closes after 1.5 s", "A long close delay").check(C::selected("Closes after 1.5 s")),
            s("hover:Copy link", "Rest the pointer on the button"),
            see("It shows").check(C::shows("Copies the page's address")),
            s("hover:#Ids::Panel", "Move away: it stays").check(C::shows("Copies the page's address")),
            see("Still there").check(C::shows("Copies the page's address")),
            see("Still there").check(C::shows("Copies the page's address")),
            see("Gone").settle_ms(craft_ui::script::SETTLE_MS + craft_ui::motion::Motion::Fast.ms()).check(C::hides("Copies the page's address")),
        ]);
    }

    /// RA useTooltipTriggerState: clears previous warmup timeout when open
    /// is called multiple times rapidly; does not open immediately when
    /// open() is called twice during warmup
    #[test]
    fn coming_back_starts_the_wait_again() {
        play(Story::Tooltip, vec![
            s("click:Waits a second", "A one-second delay").check(C::selected("Waits a second")),
            s("hover:Copy link", "The pointer comes"),
            s("hover:#Ids::Panel", "Leaves before the second"),
            s("hover:Copy link", "Comes back: the first wait does not count").check(C::hides("Copies the page's address")),
            see("Not yet").check(C::hides("Copies the page's address")),
            see("A second after it came back").check(C::shows("Copies the page's address")),
        ]);
    }

    /// React Stately: the first tooltip fades in, warm tooltips swap at
    /// once, and the last fades out before the following cold entry.
    #[test]
    fn warm_tooltips_swap_instantly_between_the_first_and_last_fades() {
        use craft_ui::render::PaintOp;
        use craft_ui::prelude::{Harness, Role};
        craft_ui::env::set(craft_ui::env::ReducedMotion, false);
        let first = Role::Tooltip.labeled("Copies the page's address");
        let second = Role::Tooltip.labeled("Sends the page to someone");
        for (size, width, height) in SIZES {
            craft_ui::trace::section(0, size);
            let mut app = Harness::rx(width, height, story_page(Story::Tooltip));
            let theme = app.theme_at("Copy link");
            let delay = theme.motion.tooltip_delay;
            let fade = theme.motion.fast;
            let partial_layers = |app: &Harness| app.paint().iter().filter(|op| {
                matches!(op, PaintOp::PushLayer { opacity } if *opacity > 0.0 && *opacity < 1.0)
            }).count();

            app.hover("Copy link").advance(delay - 1.0);
            assert!(!app.exists(first));
            app.advance(1.0 + fade / 2.0);
            let entering = app.computed_style(first).opacity;
            assert!(entering > 0.0 && entering < 1.0, "{entering}");
            app.advance(fade / 2.0);
            assert_eq!(app.computed_style(first).opacity, 1.0);

            app.hover("Share");
            assert!(!app.texts().iter().any(|text| text == "Copies the page's address"));
            assert_eq!(app.computed_style(second).opacity, 1.0);
            let at_rest = partial_layers(&app);

            app.hover("#Ids::Panel").advance(fade / 2.0);
            assert!(!app.exists(second));
            let trigger = app.accessibility().into_iter().find(|node| node.name == "Share").unwrap();
            assert!(trigger.description.is_empty());
            assert!(app.texts().iter().any(|text| text == "Sends the page to someone"));
            assert!(partial_layers(&app) > at_rest);
            app.advance(fade / 2.0);
            assert!(!app.texts().iter().any(|text| text == "Sends the page to someone"));

            app.advance(250.0).hover("Copy link");
            assert_eq!(app.computed_style(first).opacity, 1.0, "the window is still warm");
            app.hover("#Ids::Panel").advance(500.0).hover("Share").advance(delay - 1.0);
            assert!(!app.exists(second));
            app.advance(1.0 + fade / 2.0);
            let entering_again = app.computed_style(second).opacity;
            assert!(entering_again > 0.0 && entering_again < 1.0, "{entering_again}");
        }
    }

}

mod hover_card {
    use super::*;

    #[test]
    fn trigger_controls_the_mounted_preview() {
        play(Story::HoverCard, vec![
            see("The unmounted preview has no target").check(C::popup("#Ids::Subject", "dialog")).check(C::expanded("#Ids::Subject", false)).check(C::never_says("#Ids::Subject", "controls")),
            s("hover:#Ids::Subject", "Rest the pointer"),
            see("The trigger identifies its mounted preview").check(C::expanded("#Ids::Subject", true)).check(C::controls("Ada Lovelace", "dialog", "Ada Lovelace")),
            s("hover:#Ids::Panel", "Move away").check(C::expanded("#Ids::Subject", false)).check(C::never_says("#Ids::Subject", "controls")),
        ]);
    }

    /// Shown after a rest
    #[test]
    fn shown_after_a_rest() {
        play(Story::HoverCard, vec![
            s("hover:#Ids::Subject", "Rest the pointer on the name"),
            see("After a moment, the card shows").check(C::shows("Wrote the first program, in 1843.")),
            s("hover:#Ids::Panel", "Move away").check(C::hides("Wrote the first program, in 1843.")),
        ]);
    }

    /// RAC PreviewTrigger: opens on keyboard focus; delays opening on
    /// keyboard focus
    #[test]
    fn keyboard_focus_opens_it_after_a_moment() {
        play(Story::HoverCard, vec![
            s("click:Previous", "Start before it"),
            s("key:Tab", "Tab to the name: not at once").check(C::focused("#Ids::Subject")).check(C::hides("Wrote the first program, in 1843.")),
            see("After a moment, the card shows").check(C::shows("Wrote the first program, in 1843.")).check(C::expanded("#Ids::Subject", true)),
        ]);
    }

    /// RAC PreviewTrigger: does not open when tabbing through before the
    /// delay elapses
    #[test]
    fn tabbing_past_opens_nothing() {
        play(Story::HoverCard, vec![
            s("click:Previous", "Start before it"),
            s("key:Tab", "Tab to the name"),
            s("key:Tab", "And on past it before the delay").check(C::focused("@Next")),
            see("Nothing opened").check(C::hides("Wrote the first program, in 1843.")),
        ]);
    }

    /// RAC PreviewTrigger: moves focus into the preview when tabbing from
    /// the link; stays open while focus is inside the preview; tabs out of
    /// the preview to the element after the trigger
    #[test]
    fn tab_goes_through_it() {
        play(Story::HoverCard, vec![
            s("click:Previous", "Start before it"),
            s("key:Tab", "Tab to the name"),
            see("The card shows").check(C::shows("Wrote the first program, in 1843.")),
            s("key:Tab", "Tab goes into the card").check(C::focused("@Follow")),
            see("It stays open while focus is inside").check(C::shows("Wrote the first program, in 1843.")),
            s("key:Tab", "Tab out: to what follows the name, and it closes").check(C::focused("@Next")).check(C::hides("Wrote the first program, in 1843.")),
        ]);
    }

    /// RAC PreviewTrigger: closes on Escape and restores focus to the link;
    /// does not reopen when closed (focus restore)
    #[test]
    fn escape_closes_it_and_focus_goes_back() {
        play(Story::HoverCard, vec![
            s("click:Previous", "Start before it"),
            s("key:Tab", "Tab to the name"),
            see("The card shows").check(C::shows("Wrote the first program, in 1843.")),
            s("key:Tab", "Into the card").check(C::focused("@Follow")),
            s("key:Escape", "Escape: it closes, focus back on the name").check(C::hides("Wrote the first program, in 1843.")).check(C::focused("#Ids::Subject")),
            see("Focus coming back does not open it again").check(C::hides("Wrote the first program, in 1843.")),
        ]);
    }

    /// RAC PreviewTrigger: does not open when disabled
    #[test]
    fn a_disabled_one_never_opens() {
        play(Story::HoverCard, vec![
            s("click:#Arg::Disabled", "Disable it").check(C::checked("#Arg::Disabled", true)),
            s("hover:#Ids::Subject", "Rest the pointer on the name"),
            see("Nothing").check(C::hides("Wrote the first program, in 1843.")),
            see("Still nothing").check(C::hides("Wrote the first program, in 1843.")),
        ]);
    }

    /// RAC PreviewTrigger: is non-modal (no underlay); opens on hover,
    /// stays open across the safe area, and closes when the pointer leaves
    #[test]
    fn the_pointer_may_move_onto_it() {
        play(Story::HoverCard, vec![
            s("hover:#Ids::Subject", "Rest the pointer on the name"),
            see("The card shows, the rest of the page still there").check(C::shows("Wrote the first program, in 1843.")).check(C::aria("button \"Previous\"")).check(C::aria("dialog")),
            s("hover:Wrote the first program, in 1843.", "Onto the card: it stays").check(C::shows("Wrote the first program, in 1843.")),
            s("hover:#Ids::Panel", "Away from both: it goes").check(C::hides("Wrote the first program, in 1843.")),
        ]);
    }

    /// RAC PreviewTrigger: labels the preview dialog by its trigger by
    /// default; labels it by a trigger with its own id; prefers an
    /// aria-label, and an aria-labelledby, on the Popover over the trigger
    #[test]
    fn named_by_its_trigger_or_its_own() {
        play(Story::HoverCard, vec![
            s("hover:#Ids::Subject", "Rest the pointer on the name"),
            see("A dialog named by its trigger").check(C::aria("dialog \"Ada Lovelace\"")),
            s("click:By a label", "Its own label").check(C::selected("By a label")),
            s("hover:#Ids::Subject", "Rest on the name again"),
            see("Named by its label").check(C::aria("dialog \"Profile preview\"")),
            s("click:By its heading", "Named by its heading").check(C::selected("By its heading")),
            s("hover:#Ids::Subject", "Rest on the name again"),
            see("Named by its heading").check(C::aria("dialog \"Countess of Lovelace\"")),
        ]);
    }

    /// RAC PreviewTrigger: only describe the long press interaction during touch.
    #[test]
    fn the_preview_hint_is_described_only_during_touch_interaction() {
        play(Story::HoverCard, vec![
            s("click:Previous", "Start before the preview trigger"),
            s("key:Tab", "Reach the preview by keyboard without the touch instructions")
                .check(C::focused("#Ids::Subject")).check(C::no_aria("Long press to open preview")),
            s("tap:4,4", "Use touch elsewhere in the page")
                .check(C::aria("text: Long press to open preview"))
                .check(C::described_by("#Ids::Subject", "text", "Long press to open preview")),
            s("click:4,4", "Switch from touch to a mouse and clear the touch instructions")
                .check(C::no_aria("Long press to open preview")),
            s("tap:4,4", "Restore the instructions by touch")
                .check(C::described_by("#Ids::Subject", "text", "Long press to open preview")),
            s("key:Tab", "Return to the keyboard and clear the touch instructions")
                .check(C::no_aria("Long press to open preview")),
        ]);
    }

    #[test]
    fn a_long_press_opens_it_with_focus_inside() {
        play(Story::HoverCard, vec![
            s("touch-hold:#Ids::Subject", "A finger rests on the name"),
            s("wait:300", "Past the long press").check(C::shows("Wrote the first program, in 1843.")).check(C::focused("@Follow")),
        ]);
    }
}

mod sheet {
    use super::*;

    #[test]
    fn the_top_sheet_opens_above_the_workspace_and_restores_focus() {
        play(Story::Sheet, vec![
            s("click:Top", "Choose the top edge").check(C::selected("Top")),
            s("click:@Show cart", "Open the cart from the top")
                .check(C::aria("dialog \"Your cart\"")).check(C::near("@Your cart", Side::Top)),
            s("key:Escape", "Dismiss the cart and return to its trigger")
                .check(C::hides("@Your cart")).check(C::focused("@Show cart")),
        ]);
    }

    #[test]
    fn an_outward_swipe_dismisses_a_sheet_and_restores_its_trigger() {
        play(Story::Sheet, vec![
            s("click:@Show cart", "Open the sheet with its trigger").check(C::aria("dialog \"Your cart\"")),
            s("touch-drag:@Your cart:30,0", "A short outward swipe keeps the sheet open")
                .check(C::aria("dialog \"Your cart\"")).check(C::text("#Ids::Value", "Sheet close requests: 0")),
            s("touch-drag:@Your cart:220,0", "A long outward swipe closes the sheet and reports it once")
                .check(C::no_aria("dialog \"Your cart\"")).check(C::text("#Ids::Value", "Sheet close requests: 1")).check(C::focused("@Show cart")),
        ]);
    }

    #[test]
    fn a_controlled_sheet_without_a_trigger_reports_a_swipe_before_the_app_closes_it() {
        play(Story::Sheet, vec![
            s("click:Controlled without trigger", "Mount a standalone sheet already open")
                .check(C::aria("dialog \"Your cart\"")).check(C::flagged("focus-order", false))
                .check(C::focused("@Apply requested close")),
            s("key:Tab", "Tab wraps from the action to the header").check(C::focused("@Close")),
            s("key:Tab", "Tab follows reading order into the body").check(C::focused("@Apply requested close")),
            s("touch-drag:@Your cart:220,0", "The swipe sends a close request to the app")
                .check(C::aria("dialog \"Your cart\"")).check(C::text("#Ids::Value", "Sheet close requests: 1")),
            s("click:@Apply requested close", "The app closes the sheet")
                .check(C::no_aria("dialog \"Your cart\"")).check(C::hides("@Show cart")).check(C::text("#Ids::Value", "Sheet close requests: 1")),
        ]);
    }

    #[test]
    fn an_uncontrolled_sheet_without_a_trigger_dismisses_by_swipe() {
        play(Story::Sheet, vec![
            s("click:Uncontrolled without trigger", "Mount a standalone sheet that starts open").check(C::aria("dialog \"Your cart\"")),
            s("touch-drag:@Your cart:220,0", "The sheet updates its own state and reports the dismissal")
                .check(C::no_aria("dialog \"Your cart\"")).check(C::hides("@Show cart")).check(C::text("#Ids::Value", "Sheet close requests: 1")),
        ]);
    }

    #[test]
    fn a_swipe_requests_a_controlled_sheet_close_without_invoking_its_trigger() {
        play(Story::Sheet, vec![
            s("click:Controlled with trigger", "Mount the controlled sheet alongside its separate trigger")
                .check(C::aria("dialog \"Your cart\"")),
            s("touch-drag:@Your cart:220,0", "Only the sheet receives the close request")
                .check(C::aria("dialog \"Your cart\"")).check(C::text("#Ids::Value", "Sheet close requests: 1"))
                .check(C::text("#Ids::Count", "Trigger changes: 0")),
            s("click:@Apply requested close", "Apply the controlled dismissal and expose the trigger again")
                .check(C::no_aria("dialog \"Your cart\"")).check(C::aria("button \"Show cart\""))
                .check(C::text("#Ids::Count", "Trigger changes: 0")),
        ]);
    }

    #[test]
    fn a_sheet_does_not_dismiss_before_its_entrance_lands() {
        play(Story::Sheet, vec![
            s("click:@Show cart", "Start opening the sheet").settle_ms(0.0),
            s("wait:120", "Wait until the edge is on screen but still moving").settle_ms(0.0),
            s("touch-drag:@Your cart:220,0", "A swipe beginning during the entrance is ignored")
                .check(C::aria("dialog \"Your cart\"")).check(C::text("#Ids::Value", "Sheet close requests: 0")),
            s("touch-drag:@Your cart:220,0", "The same swipe dismisses the fully open sheet")
                .check(C::no_aria("dialog \"Your cart\"")).check(C::text("#Ids::Value", "Sheet close requests: 1")),
        ]);
    }

    /// Open and close
    #[test]
    fn open_and_close() {
        play(Story::Sheet, vec![
            s("click:Show cart", "Open the sheet").check(C::shows("Your cart")).check(C::shows("Two items, ready to order.")).check(C::near("@Your cart", Side::Right)),
            s("key:Escape", "Escape closes the sheet and restores its trigger").check(C::hides("Two items, ready to order."))
                .check(C::focused("@Show cart")),
        ]);
    }

    #[test]
    fn a_sheet_uses_the_callback_destination() {
        play(Story::Sheet, vec![
            s("click:#Arg::Action", "Have the sheet callback choose the other control"),
            s("click:Show cart", "Open the sheet from its usual trigger").check(C::aria("dialog \"Your cart\"")),
            s("key:Escape", "Close the sheet and focus the chosen destination").check(C::focused("@Before scope")),
        ]);
    }

    #[test]
    fn outside_presses_follow_the_sheets_dismissal_policy() {
        play(Story::Sheet, vec![
            s("click:@Show cart", "Open the default sheet").check(C::aria("dialog \"Your cart\"")),
            s("click:4,4", "An outside press dismisses it by default").check(C::hides("@Your cart")).check(C::focused("@Show cart")),
            s("click:#Arg::Dismissible", "Keep the sheet open on an outside press"),
            s("click:@Show cart", "Open the sheet with dismissal disabled"),
            s("click:4,4", "An outside press leaves the sheet open").check(C::aria("dialog \"Your cart\"")),
            s("key:Escape", "Escape still restores focus to the trigger").check(C::hides("@Your cart")).check(C::focused("@Show cart")),
        ]);
    }

    /// From another edge
    #[test]
    fn from_another_edge() {
        play(Story::Sheet, [
            vec![
                s("click:Bottom", "Slide it up from the bottom").check(C::selected("Bottom")),
                s("click:Show cart", "Open the sheet").check(C::shows("Your cart")).check(C::near("@Your cart", Side::Bottom)),
                s("key:Escape", "Close it").check(C::hides("Your cart")),
            ],
            code_says(&["Edge::Bottom"]),
        ].concat());
    }

    /// From the left
    #[test]
    fn from_the_left() {
        play(Story::Sheet, [
            vec![
                s("click:Left", "Slide it in from the left").check(C::selected("Left")),
                s("click:Show cart", "Open the sheet").check(C::near("@Your cart", Side::Left)),
                s("key:Escape", "Close it").check(C::hides("Your cart")),
            ],
            code_says(&["Edge::Left"]),
        ].concat());
    }
}

mod context_menu {
    use super::*;

    #[test]
    fn a_secondary_press_closes_the_context_menu_only_from_outside() {
        play(Story::ContextMenu, vec![
            s("right-click:@Right-click this card", "Open the context menu").check(C::shows("@Rename")),
            s("right-click:@Rename", "Right-clicking inside keeps it open").check(C::shows("@Rename")),
            s("right-click:#Arg::Mac", "Right-clicking outside lets the context menu dismiss").check(C::hides("@Rename")),
        ]);
    }

    /// Right-click and choose
    #[test]
    fn right_click_and_choose() {
        play(Story::ContextMenu, vec![
            s("right-click:Right-click this card", "Right-click the card").check(C::shows("Duplicate")),
            s("click:Duplicate", "Choose an item").check(C::hides("Rename")).check(C::text("#Ids::Value", "Chosen: Duplicate")),
        ]);
    }

    /// Escape closes it
    #[test]
    fn escape_closes_it() {
        play(Story::ContextMenu, vec![
            s("right-click:Right-click this card", "Right-click the card").check(C::shows("Rename")),
            s("key:Escape", "Escape closes it").check(C::hides("Rename")).check(C::text("#Ids::Value", "Chosen: nothing")),
        ]);
    }

    /// RA useContextMenu: macOS keyboard shortcut (Ctrl + Enter): triggers
    /// onContextMenu via Ctrl+Enter on macOS; does not trigger on
    /// Ctrl+Enter on non-macOS; does not trigger on Enter without Ctrl on
    /// macOS
    #[test]
    fn control_enter_opens_it_on_a_mac() {
        play(Story::ContextMenu, [
            vec![
                s("click:@Right-click this card", "Focus the card").check(C::focused("@Right-click this card")),
                s("key:ctrl-Enter", "Not a Mac: Control+Enter does nothing").check(C::hides("Rename")),
                s("click:#Arg::Mac", "Mac keys").check(C::checked("#Arg::Mac", true)),
                s("click:@Right-click this card", "Back to the card"),
                s("key:Enter", "Enter alone does nothing").check(C::hides("Rename")),
                s("key:ctrl-Enter", "Control+Enter opens the menu").check(C::shows("Rename")),
                s("key:Escape", "Close it").check(C::hides("Rename")),
                s("key:shift-F10", "Shift+F10 still opens it").check(C::shows("Rename")),
            ],
            code_says(&["ContextMenu::new()"]),
        ].concat());
    }

    /// RA useContextMenu: iOS long press: triggers onContextMenu via long
    /// press; does not trigger if the press is cancelled before the long
    /// press threshold
    #[test]
    fn a_long_touch_opens_it() {
        play(Story::ContextMenu, vec![
            s("touch-hold:Right-click this card", "A finger on the card, not yet long"),
            s("release", "Lifted before the threshold: no menu").check(C::hides("Rename")),
            s("long-press:Right-click this card", "Held past it: the menu").check(C::shows("Rename")),
            s("click:Duplicate", "Choose an item").check(C::text("#Ids::Value", "Chosen: Duplicate")),
        ]);
    }
}

mod command_palette {
    use super::*;

    /// Search and run
    #[test]
    fn search_and_run() {
        play(Story::CommandPalette, vec![
            s("click:Search commands", "Open the palette").check(C::shows("Open recent")),
            s("type:theme", "Type part of a command").check(C::shows("Toggle theme")).check(C::hides("New file")),
            s("key:Enter", "Run the first match").check(C::text("#Ids::Value", "Ran: Toggle theme")).check(C::hides("Toggle theme")),
        ]);
    }

    /// Escape closes it
    #[test]
    fn escape_closes_it() {
        play(Story::CommandPalette, vec![
            s("click:Search commands", "Open the palette").check(C::shows("New file")),
            s("key:Escape", "Escape closes it").check(C::hides("New file")).check(C::text("#Ids::Value", "Ran: nothing")),
        ]);
    }
}
