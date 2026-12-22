//! The Navigation stories' tests: each opens its story on a desktop and a
//! phone and plays its steps there (`craft_ui_gallery::testing::play`).

use craft_ui_gallery::testing::*;

mod stepper {
    use super::*;

    /// Steps
    #[test]
    fn steps() {
        play(Story::Stepper, [
            vec![
                s("click:#Arg::Step", "Take the step slider"),
                s("key:End", "Go to the last step"),
            ],
            code_says(&["cx.input(3)"]),
            vec![
                s("click:#Arg::Step", "Take the slider again"),
                s("key:Home", "Back to the first step"),
            ],
            code_says(&["cx.input(0)"]),
        ].concat());
    }

    /// Vertical
    #[test]
    fn vertical() {
        play(Story::Stepper, [
            vec![s("click:#Arg::Vertical", "Stack the steps").check(C::checked("#Arg::Vertical", true))],
            code_says(&[".vertical()"]),
        ].concat());
    }
    #[test]
    fn readonly_progress_status() {
        play(Story::Stepper, vec![
            see("The shipping step is current").check(C::says("Shipping", "current step")),
            s("click:#Arg::ReadOnly", "Show progress without interactive steps").check(C::aria("list \"Steps\"")).check(C::aria("img \"Completed\"")).check(C::aria("img \"Current\"")).check(C::aria("img \"Not completed\"")).check(C::never_says("Completed", "tab stop")).check(C::never_says("Current", "focusable")).check(C::never_says("Not completed", "focusable")),
            s("click:#Arg::Step", "Focus the step slider"),
            s("key:Home", "Return to the beginning").check(C::says("Cart", "current step")).check(C::no_aria("img \"Completed\"")),
            s("click:#Arg::Empty", "No current step").check(C::no_aria("img \"Current\"")).check(C::no_aria("img \"Completed\"")),
        ]);
    }

    #[test]
    fn a_progress_marker_names_its_status_before_its_custom_and_referenced_labels() {
        play(Story::Stepper, vec![
            s("click:Progress markers", "Use a custom marker on the current step")
                .check(C::aria("img \"Current Step A\"")).check(C::never_says("Current Step A", "tab stop")),
            s("click:Use a custom label", "Read the current status and custom label together")
                .check(C::aria("img \"Current Custom\"")),
            s("click:Use referenced labels", "Read the status before both referenced names")
                .check(C::aria("img \"Current External Details\""))
                .check(C::labelled_by("Current External Details", "text", "External"))
                .check(C::labelled_by("Current External Details", "text", "Details")),
            s("click:Use custom and referenced labels", "Read the custom label between the status and referenced labels")
                .check(C::aria("img \"Current Custom External Details\""))
                .check(C::labelled_by("Current Custom External Details", "text", "External"))
                .check(C::labelled_by("Current Custom External Details", "text", "Details"))
                .check(C::never_says("Current Custom External Details", "tab stop")).check(C::never_says("Current Custom External Details", "focusable")),
        ]);
    }

    #[test]
    fn a_standalone_progress_marker_uses_its_content_or_supplied_labels() {
        play(Story::Stepper, vec![
            s("click:Standalone marker", "Use the marker outside a progress list")
                .check(C::aria("img \"Step A\"")).check(C::never_says("Step A", "labelled by")),
            s("click:Use a custom label", "Use the supplied name without a step status")
                .check(C::aria("img \"Custom step\"")).check(C::never_says("Custom step", "labelled by")),
            s("click:Use referenced labels", "The referenced label replaces the marker text")
                .check(C::aria("img \"External step\"")).check(C::labelled_by("External step", "text", "External step")),
            s("click:Use custom and referenced labels", "Read the custom label before the referenced name")
                .check(C::aria("img \"Custom step External step\""))
                .check(C::labelled_by("Custom step External step", "text", "External step"))
                .check(C::never_says("Custom step External step", "tab stop")),
        ]);
    }

    #[test]
    fn navigation_controls_skip_disabled_steps() {
        play(Story::Stepper, vec![
            s("click:#Arg::Actions", "Show the navigation controls"),
            s("click:#Arg::Skip", "Disable shipping"),
            s("click:#Arg::Step", "Focus the step slider"),
            s("key:Home", "Go to the first step").check(C::says("Previous", "disabled")),
            s("click:@Next", "Skip shipping").check(C::says("Payment", "current step")),
            s("click:@Next", "Go to the last step").check(C::says("Done", "current step")).check(C::says("Next", "disabled")).check(C::focused("@Done")),
            s("click:@Previous", "Back to payment").check(C::says("Payment", "current step")),
            s("click:@Previous", "Skip back over shipping").check(C::says("Cart", "current step")).check(C::focused("@Cart")),
            s("click:#Arg::Disabled", "Disable the whole stepper").check(C::says("Previous", "disabled")).check(C::says("Next", "disabled")),
        ]);
    }

    fn wizard(first: bool) -> Vec<Step> {
        let mut steps = vec![s("click:Wizard", "Use the stepper with linked wizard panels")];
        if first {
            steps.extend([
                s("click:#Arg::Step", "Focus the current step control"),
                s("key:Home", "Begin at Domain"),
            ]);
        }
        steps
    }

    #[test]
    fn a_wizard_tablist_controls_the_selected_panel() {
        play(Story::Stepper, [wizard(true), vec![
            see("The named list exposes all steps, including the unavailable ones")
                .check(C::aria("tablist \"Setup\"")).check(C::selected("Domain"))
                .check(C::aria("tab \"Not completed DNS\" [disabled]"))
                .check(C::aria("tab \"Not completed Advanced\" [disabled]"))
                .check(C::aria("tab \"Not completed Review\" [disabled]")),
            see("Only the selected step has a mounted, linked panel")
                .check(C::aria("tabpanel \"Domain\"")).check(C::controls("Domain", "tabpanel", "Domain"))
                .check(C::shows("Domain panel")).check(C::hides("DNS panel")).check(C::hides("Advanced panel")).check(C::hides("Review panel")),
        ]].concat());
    }

    #[test]
    fn wizard_arrows_stop_at_the_completion_frontier_and_enter_selects() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:Domain and DNS completed", "Complete the first two steps"),
            s("click:@Domain", "Focus the selected step"),
            s("key:Right", "Focus DNS without selecting it").check(C::focused("@Completed DNS")).check(C::selected("Domain")),
            s("key:Right", "Focus the next unfinished step").check(C::focused("@Not completed Advanced")).check(C::selected("Domain")),
            s("key:Right", "Stop before the unavailable Review step").check(C::focused("@Not completed Advanced")).check(C::selected("Domain"))
                .check(C::aria("tabpanel \"Domain\"")),
            s("key:Enter", "Choose the focused step").check(C::selected("Advanced")).check(C::focused("@Advanced"))
                .check(C::controls("Advanced", "tabpanel", "Advanced")).check(C::hides("Domain panel")),
        ]].concat());
    }

    #[test]
    fn inferred_completion_rewinds_when_an_earlier_step_is_selected() {
        play(Story::Stepper, [wizard(false), vec![
            s("click:#Arg::Step", "Focus the current step control"),
            s("key:Home", "Begin at the first step"),
            s("key:Right", "Advance the selected step to DNS"),
            s("key:Right", "Advance to Advanced").check(C::selected("Advanced"))
                .check(C::aria("tab \"Completed Domain\"")).check(C::aria("tab \"Completed DNS\""))
                .check(C::aria("tab \"Not completed Review\" [disabled]")),
            s("click:@Completed Domain", "Select the first step again").check(C::selected("Domain"))
                .check(C::aria("tab \"Not completed DNS\" [disabled]"))
                .check(C::aria("tab \"Not completed Advanced\" [disabled]"))
                .check(C::aria("tab \"Not completed Review\" [disabled]")),
        ]].concat());
    }

    #[test]
    fn a_wizard_announces_completion_with_its_own_or_a_referenced_label() {
        play(Story::Stepper, [wizard(false), vec![
            see("The selected step has its name alone, while the others announce state")
                .check(C::aria("tab \"Completed Domain\"")).check(C::selected("DNS")).check(C::aria("tab \"Not completed Advanced\"")),
            s("click:#Arg::LabelledBy", "Name the steps from the visible captions")
                .check(C::labelled_by("Completed Domain", "text", "Domain"))
                .check(C::labelled_by("DNS", "text", "DNS"))
                .check(C::labelled_by("Not completed Advanced", "text", "Advanced"))
                .check(C::selected("DNS")),
        ]].concat());
    }

    #[test]
    fn autofocus_in_a_new_panel_wins_when_the_focused_previous_button_disables() {
        for labels in [false, true] {
            let mut script = wizard(false);
            if labels { script.push(s("click:#Arg::LabelledBy", "Build the autofocus input inside a labelled field")); }
            script.extend([
                s("click:#Arg::Actions", "Show the previous and next buttons"),
                s("click:#Arg::AutoFocus", "Let the Domain field request focus when mounted"),
                s("click:@DNS", "Start on the second step").check(C::selected("DNS")),
                s("key:Tab", "Reach the Previous button").check(C::focused("@Previous")),
                s("a11y-activate:@Previous", "Activate without a pointer").check(C::selected("Domain"))
                    .check(C::says("Previous", "disabled")).check(C::focused("@Domain name")),
            ]);
            play(Story::Stepper, script);
        }
    }

    #[test]
    fn empty_or_unknown_completion_only_allows_the_first_step() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:#Arg::Actions", "Show wizard navigation"),
            s("click:No completed steps", "The app supplies an empty completion list")
                .check(C::says("Next", "disabled")).check(C::never_says("Domain", "disabled"))
                .check(C::says("Not completed DNS", "disabled")).check(C::says("Not completed Advanced", "disabled")).check(C::says("Not completed Review", "disabled")),
            s("click:@Not completed DNS", "Try to choose the unavailable step").check(C::selected("Domain")),
            s("click:Unlisted step completed", "An unknown completion key cannot unlock a step")
                .check(C::says("Next", "disabled")).check(C::says("Not completed DNS", "disabled"))
                .check(C::says("Not completed Advanced", "disabled")).check(C::says("Not completed Review", "disabled")),
            s("click:@Not completed DNS", "Try the unavailable step again").check(C::selected("Domain")),
        ]].concat());
    }

    #[test]
    fn only_the_app_completes_steps_before_the_frontier() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:DNS completed", "Mark DNS complete without completing Domain")
                .check(C::never_says("Domain", "disabled")).check(C::never_says("Completed DNS", "disabled"))
                .check(C::never_says("Not completed Advanced", "disabled")).check(C::says("Not completed Review", "disabled")),
            s("click:@Not completed Advanced", "Choose the first enabled step past the last completed one")
                .check(C::selected("Advanced")).check(C::aria("tab \"Not completed Domain\""))
                .check(C::aria("tab \"Completed DNS\"")).check(C::says("Not completed Review", "disabled")),
        ]].concat());
    }

    #[test]
    fn only_changes_to_app_completion_unlock_the_next_button() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:#Arg::Actions", "Show the previous and next controls"),
            s("click:No completed steps", "Start with no progress").check(C::says("Next", "disabled")),
            s("click:Domain completed", "The app finishes Domain").check(C::never_says("Next", "disabled"))
                .check(C::never_says("Not completed DNS", "disabled")).check(C::says("Not completed Advanced", "disabled")),
            s("click:@Next", "Go to DNS, which stays incomplete").check(C::selected("DNS"))
                .check(C::aria("tab \"Completed Domain\"")).check(C::says("Next", "disabled")),
            s("click:@Previous", "Going back leaves the existing completion in place").check(C::selected("Domain")).check(C::never_says("Next", "disabled")),
            s("click:No completed steps", "The app invalidates Domain and disables forward movement")
                .check(C::says("Next", "disabled")).check(C::says("Not completed DNS", "disabled")),
        ]].concat());
    }

    #[test]
    fn a_controlled_step_beyond_the_frontier_remains_available() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:#Arg::Actions", "Show the previous and next controls"),
            s("click:Domain completed", "Only the first step is complete"),
            s("click:#Arg::Step", "The application controls the selected step"),
            s("key:Home", "Select the first step"),
            s("key:Right", "Select DNS programmatically"),
            s("key:Right", "Select Advanced beyond the completion frontier").check(C::selected("Advanced"))
                .check(C::never_says("Completed Domain", "disabled")).check(C::never_says("Not completed DNS", "disabled"))
                .check(C::never_says("Advanced", "disabled")).check(C::says("Not completed Review", "disabled"))
                .check(C::never_says("Previous", "disabled")).check(C::says("Next", "disabled")),
        ]].concat());
    }

    #[test]
    fn completing_step_zero_unlocks_the_second_step() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:Domain completed", "Mark the current zero-indexed step complete").check(C::says("Domain", "current step"))
                .check(C::never_says("Not completed DNS", "disabled")).check(C::says("Not completed Advanced", "disabled")),
            s("click:@Not completed DNS", "The second step may be chosen")
                .check(C::selected("DNS")).check(C::aria("tab \"Completed Domain\"")),
        ]].concat());
    }

    #[test]
    fn random_access_keeps_explicit_completion_without_requiring_it_to_advance() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:#Arg::Actions", "Show the previous and next controls"),
            s("click:#Arg::AllowsEmpty", "Allow navigation in any order"),
            s("click:Advanced completed", "Only the third step is completed").check(C::aria("tab \"Completed Advanced\""))
                .check(C::never_says("Domain", "disabled")).check(C::never_says("Not completed DNS", "disabled"))
                .check(C::never_says("Completed Advanced", "disabled")).check(C::never_says("Not completed Review", "disabled")),
            s("click:@Next", "Move forward from the unfinished Domain step").check(C::selected("DNS"))
                .check(C::aria("tab \"Not completed Domain\"")).check(C::aria("tab \"Completed Advanced\"")),
        ]].concat());
    }

    #[test]
    fn the_completion_frontier_skips_a_disabled_step() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:#Arg::Actions", "Show the previous and next controls"),
            s("click:#Arg::Skip", "Disable DNS"),
            s("click:Domain completed", "The last completed step is immediately before the disabled step")
                .check(C::says("Not completed DNS", "disabled")).check(C::never_says("Not completed Advanced", "disabled"))
                .check(C::says("Not completed Review", "disabled")),
            s("click:@Next", "Advance past DNS directly to Advanced").check(C::selected("Advanced")),
        ]].concat());
    }

    #[test]
    fn a_wizard_validates_each_mounted_form_and_preserves_earlier_values() {
        play(Story::Stepper, vec![
            s("click:Domain setup form", "Show the domain setup forms").check(C::selected("Domain"))
                .check(C::says("Previous", "disabled")),
            s("click:@Next", "An empty form cannot advance").check(C::selected("Domain"))
                .check(C::marked("Domain name", "invalid")).check(C::focused("@Domain name")),
            s("type:example.com", "Fill the domain name"),
            s("click:@Next", "The valid domain opens the DNS form").check(C::selected("DNS"))
                .check(C::aria("form \"DNS\"")).check(C::no_aria("form \"Domain\"")).check(C::no_aria("form \"Advanced\"")),
            s("click:@Previous", "Go back to the previous form").check(C::selected("Domain")),
            s("click:@Domain name", "Read the restored value"),
            s("key:End", "The domain value has survived unmounting").check(C::caret("example.com|")),
            s("click:@Next", "Return to DNS"),
            s("click:@DNS record", "Focus the new field"),
            s("type:verification=123", "Fill a DNS record"),
            s("key:Enter", "Submit from the field to advance").check(C::selected("Advanced")),
            s("click:@Sender email", "Focus the sender field"),
            s("type:invalid-email", "Enter an invalid address"),
            s("click:@Finish", "The invalid form cannot finish").check(C::selected("Advanced")).check(C::marked("Sender email", "invalid"))
                .check(C::hides("Email domain setup complete.")),
            s("key:ctrl-a", "Select the invalid address"),
            s("type:sender@example.com", "Correct the address"),
            s("click:@Finish", "Finish with the corrected address")
                .check(C::text("#Ids::Value", "Email domain setup complete."))
                .check(C::aria("tab \"Completed Domain\"")).check(C::aria("tab \"Completed DNS\"")),
        ]);
    }

    #[test]
    fn a_project_wizard_advances_only_on_valid_form_submission() {
        play(Story::Stepper, vec![
            s("click:Project setup form", "Show the project creation wizard").check(C::selected("Project details")),
            s("click:@Next", "Reject an empty project name").check(C::selected("Project details")).check(C::marked("Project name", "invalid"))
                .check(C::no_aria("textbox \"Member email\"")),
            s("type:Website", "Fill the project name"),
            s("click:@Next", "Advance to the next form").check(C::selected("Members")).check(C::no_aria("textbox \"Project name\"")),
            s("click:@Member email", "Focus the members field"),
            s("type:devon@example.com", "Provide the email"),
            s("key:Enter", "Submit from the field").check(C::selected("Review")),
            s("click:@Create project", "Create the project with both values")
                .check(C::text("#Ids::Value", "Created Website for devon@example.com.")),
        ]);
    }

    #[test]
    fn slider_mirrors_navigation_in_both_directions() {
        play(Story::Stepper, vec![
            s("click:#Arg::Actions", "Show navigation buttons"),
            s("click:@Next", "Advance from Shipping to Payment")
                .check(C::says("Payment", "current step")).check(C::value("#Arg::Step", 2.0)),
            s("click:#Arg::Skip", "Disable Shipping"),
            s("click:@Previous", "Skip Shipping on the way back")
                .check(C::says("Cart", "current step")).check(C::value("#Arg::Step", 0.0)),
            s("click:#Arg::Step", "Focus the inspector slider"),
            s("key:End", "The slider still controls the current step")
                .check(C::says("Done", "current step")).check(C::says("Next", "disabled")),
        ]);
    }

    #[test]
    fn changing_other_stepper_settings_preserves_the_project_form() {
        play(Story::Stepper, vec![
            s("click:Project setup form", "Choose the validated form"),
            s("click:@Project name", "Start a project"),
            s("type:Website", "Enter the name"),
            s("click:@Next", "Advance to members").check(C::selected("Members")),
            s("click:@Member email", "Focus the email address"),
            s("type:devon@example.com", "Enter the address"),
            s("click:#Arg::Vertical", "Change the layout control").check(C::selected("Members")),
            s("click:#Arg::Disabled", "Pause the wizard")
                .check(C::says("Member email", "disabled")).check(C::says("Next", "disabled")),
            s("click:#Arg::Disabled", "Resume the same form"),
            s("click:@Next", "Submit the preserved email").check(C::selected("Review")),
            s("click:@Create project", "Both values were retained")
                .check(C::text("#Ids::Value", "Created Website for devon@example.com.")),
        ]);
    }

    #[test]
    fn editing_a_finished_form_revokes_completion_until_resubmitted() {
        play(Story::Stepper, vec![
            s("click:Project setup form", "Start a project"),
            s("click:@Project name", "Name the project"),
            s("type:Website", "Enter the name"),
            s("click:@Next", "Advance to members"),
            s("click:@Member email", "Enter a valid address"),
            s("type:devon@example.com", "Set the member"),
            s("click:@Next", "Review"),
            s("click:@Create project", "Complete the wizard")
                .check(C::text("#Ids::Value", "Created Website for devon@example.com.")),
            s("click:@Previous", "Revisit the member"),
            s("click:@Member email", "Edit the submitted address"),
            s("key:ctrl-a", "Replace the whole address"),
            s("key:Backspace", "Completion and its success notice must clear together")
                .check(C::hides("#Ids::Value")).check(C::says("Not completed Review", "disabled")),
            s("click:@Next", "Require a valid address again")
                .check(C::selected("Members")).check(C::marked("Member email", "invalid")),
            s("type:new@example.com", "Correct the address"),
            s("click:@Next", "Review the updated details"),
            s("click:@Create project", "Only this submission updates the success notice")
                .check(C::text("#Ids::Value", "Created Website for new@example.com.")),
        ]);
    }

    #[test]
    fn the_step_slider_is_disabled_where_a_form_owns_the_current_step() {
        play(Story::Stepper, vec![
            see("The slider controls the plain stepper").check(C::never_says("#Arg::Step", "disabled")),
            s("click:Project setup form", "Form submission owns the current step").check(C::says("#Arg::Step", "disabled")),
            s("click:Wizard", "The wizard panels follow the slider again").check(C::never_says("#Arg::Step", "disabled")),
        ]);
    }

    #[test]
    fn changing_wizard_settings_preserves_the_typed_domain_name() {
        play(Story::Stepper, [wizard(true), vec![
            s("click:#Arg::AutoFocus", "Mount the domain field"),
            s("click:@Domain name", "Focus the field"),
            s("type:example.com", "Enter a domain").check(C::caret("example.com|")),
            s("click:#Arg::Vertical", "Change the layout"),
            s("click:@Domain name", "Return to the field"),
            s("key:End", "The name was kept").check(C::caret("example.com|")),
            s("click:Domain completed", "Mark the step complete"),
            s("click:@Domain name", "Return to the field"),
            s("key:End", "The name is still there").check(C::caret("example.com|")),
        ]].concat());
    }

    #[test]
    fn editing_a_required_field_updates_ordered_wizard_completion_and_navigation() {
        play(Story::Stepper, vec![
            s("click:Project with ordered steps", "Show navigation controlled by field completion")
                .check(C::says("Next", "disabled")).check(C::says("Not completed Members", "disabled")),
            s("click:@Project name", "Focus the project name"),
            s("type:Website", "Completing Details enables Members and Next").check(C::never_says("Next", "disabled")),
            s("click:@Next", "Go to Members").check(C::selected("Members")).check(C::says("Next", "disabled")),
            s("click:@Member email", "Focus the address"),
            s("type:devon@example.com", "Completing Members enables Review").check(C::never_says("Next", "disabled")),
            s("click:@Next", "Go to Review").check(C::selected("Review"))
                .check(C::aria("tab \"Completed Project details\"")).check(C::aria("tab \"Completed Members\"")),
            s("click:@Completed Project details", "Go back while retaining ordered completion").check(C::aria("tab \"Completed Members\"")),
            s("click:@Project name", "Focus the project name again"),
            s("key:ctrl-a", "Select the name"),
            s("key:Backspace", "Clearing the first field invalidates both steps")
                .check(C::says("Next", "disabled")).check(C::says("Not completed Members", "disabled")).check(C::says("Not completed Review", "disabled")),
            s("type:Docs", "A valid name restores forward navigation").check(C::never_says("Next", "disabled")),
            s("click:@Not completed Review", "Return directly to Review"),
            s("click:@Create project", "Create with the updated name and stored email")
                .check(C::text("#Ids::Value", "Created Docs for devon@example.com.")),
        ]);
    }

    #[test]
    fn random_access_wizard_forms_can_be_completed_out_of_order() {
        play(Story::Stepper, vec![
            s("click:Project with any step order", "Show a project wizard that allows any step order")
                .check(C::never_says("Not completed Members", "disabled")).check(C::never_says("Not completed Review", "disabled")),
            s("click:@Not completed Review", "Go straight to Review").check(C::selected("Review")).check(C::says("Create project", "disabled")),
            s("click:@Not completed Members", "Complete Members before Project details"),
            s("click:@Member email", "Focus the address"),
            s("type:devon@example.com", "Fill the required email address"),
            s("click:@Previous", "Go back to Details").check(C::selected("Project details")).check(C::aria("tab \"Completed Members\"")),
            s("click:@Project name", "Focus the name"),
            s("type:Website", "Fill the required project name"),
            s("click:@Not completed Review", "Both steps are complete").check(C::aria("tab \"Completed Project details\""))
                .check(C::aria("tab \"Completed Members\"")).check(C::never_says("Create project", "disabled")),
            s("click:@Create project", "Create with the preserved values")
                .check(C::text("#Ids::Value", "Created Website for devon@example.com.")),
        ]);
    }

}

mod breadcrumb {
    use super::*;

    #[test]
    fn a_path_built_from_data_is_read_in_list_order() {
        play(Story::Breadcrumb, vec![
            see("The path's items are read in order inside the navigation landmark").check(C::aria_tree(
                "- navigation \"Breadcrumb\":\n  - list:\n    - listitem:\n      - link \"Home\"\n    - listitem:\n      - link \"Library\"\n    - listitem:\n      - link \"Data\"",
            )),
        ]);
    }

    /// Go back a step
    #[test]
    fn go_back_a_step() {
        play(Story::Breadcrumb, vec![
            s("click:Library", "Back to the library").check(C::text("#Ids::Subject", "Back to: Library")),
            s("click:Home", "Back to the top").check(C::text("#Ids::Subject", "Back to: Home")),
        ]);
    }

    /// Separator
    #[test]
    fn separator() {
        play(Story::Breadcrumb, [
            vec![s("click:Slash", "Slashes between the steps").check(C::selected("Slash"))],
            code_says(&["BreadcrumbSeparator::Slash"]),
        ].concat());
    }
    #[test]
    fn current_page_disabled_link_and_landmark_name() {
        play(Story::Breadcrumb, vec![
            see("The current page is a link in a navigation list").check(C::aria("list:")).check(C::aria("listitem")).check(C::aria("link \"Data\"")).check(C::says("Data", "current page")),
            s("click:#Arg::Disabled", "Disable Library").check(C::says("Library", "disabled")).check(C::never_says("Library", "tab stop")),
            s("click:@Library", "Activation does nothing").check(C::text("#Ids::Subject", "Data")),
            s("click:#Arg::Label", "Name the landmark").check(C::aria("navigation \"Library\"")),
        ]);
    }

}

mod sidebar {
    use super::*;

    /// Choose a page
    #[test]
    fn choose_a_page() {
        play(Story::Sidebar, vec![
            see("Inbox is open").check(C::text("#Ids::Subject", "Inbox")),
            s("click:@Sent", "Go to Sent").check(C::text("#Ids::Subject", "Sent")).check(C::selected("Sent")),
        ]);
    }

    /// Collapse and open
    #[test]
    fn collapse_and_open() {
        play(Story::Sidebar, vec![
            // On a desktop it closes, then opens; on a phone, where it starts
            // closed, the drawer opens and stays over the trigger.
            s("click:@Toggle sidebar", "Collapse it (a phone: open the drawer)"),
            s("click:@Toggle sidebar", "Open it again").check(C::expanded("Toggle sidebar", true)),
        ]);
    }

    /// A disabled trigger
    #[test]
    fn a_disabled_trigger() {
        // Open on a desktop, a closed drawer on a phone: as it was after.
        play_sized(Story::Sidebar, |open| [
            vec![
                s("click:#Arg::Disabled", "Disable the trigger").check(C::checked("#Arg::Disabled", true)).check(C::expanded("Toggle sidebar", open)),
                s("click:@Toggle sidebar", "A press flips nothing").check(C::expanded("Toggle sidebar", open)),
            ],
            code_says(&[".disabled(move |cx| cx[locked])"]),
        ].concat());
    }

    /// Right edge
    #[test]
    fn right_edge() {
        play(Story::Sidebar, [
            vec![s("click:#Arg::Edge", "Dock it to the right").check(C::checked("#Arg::Edge", true))],
            code_says(&[".right()"]),
        ].concat());
    }
}

mod pagination {
    use super::*;

    /// Next, previous and a page
    #[test]
    fn next_previous_and_a_page() {
        play(Story::Pagination, vec![
            see("On the first page").check(C::text("#Ids::Value", "Page 1")).check(C::selected("1")),
            s("click:Next", "Go to the next").check(C::text("#Ids::Value", "Page 2")).check(C::selected("2")),
            s("click:10", "Jump to the last").check(C::text("#Ids::Value", "Page 10")),
            s("click:Previous", "Back one").check(C::text("#Ids::Value", "Page 9")),
        ]);
    }
}

mod link {
    use super::*;

    /// Follow it
    #[test]
    fn follow_it() {
        play(Story::Link, vec![
            s("click:Read the docs", "Follow the link").check(C::text("#Ids::Value", "Opened")),
        ]);
    }

    /// RAC Link: should support focus ring
    #[test]
    fn the_keyboard_rings_it() {
        play(Story::Link, vec![
            s("click:@Read the docs", "Click it: focused, no ring").check(C::focused("@Read the docs")).check(C::ring("@Read the docs", false)),
            s("key:shift-Tab", "Leave it by the keyboard"),
            s("key:Tab", "Come back: a ring").check(C::focused("@Read the docs")).check(C::ring("@Read the docs", true)),
        ]);
    }

    /// RAC Link: should support disabled state
    #[test]
    fn a_disabled_link_does_nothing() {
        play(Story::Link, vec![
            s("click:#Arg::Disabled", "Disable it").check(C::says("Read the docs", "disabled")).check(C::never_says("Read the docs", "tab stop")),
            s("click:Read the docs", "Click it: nothing opens").check(C::text("#Ids::Value", "Not opened")),
            s("click:#Arg::Disabled", "Enable it"),
            s("click:Read the docs", "Click it: it opens").check(C::text("#Ids::Value", "Opened")),
        ]);
    }

    /// RAC Link: should support aria-current
    #[test]
    fn the_current_page_link_says_so() {
        play(Story::Link, vec![
            see("Not the current page").check(C::never_says("Read the docs", "current")),
            s("click:#Arg::Current", "Mark it current").check(C::says("Read the docs", "current")),
        ]);
    }
}

mod menu_bar {
    use super::*;

    /// Open a menu and choose
    #[test]
    fn open_a_menu_and_choose() {
        play(Story::MenuBar, vec![
            s("click:File", "Open the File menu").check(C::shows("Open")).check(C::expanded("File", true)),
            s("click:Open", "Choose an item").check(C::text("#Ids::Value", "Chosen: Open")).check(C::hides("New")),
        ]);
    }

    /// Move between menus
    #[test]
    fn move_between_menus() {
        play(Story::MenuBar, vec![
            s("click:File", "Open the File menu").check(C::shows("New")),
            s("key:Right", "Right opens the next menu").check(C::shows("Redo")).check(C::hides("New")),
            s("key:Escape", "Escape closes it").check(C::hides("Redo")),
        ]);
    }
}

mod tree {
    use super::*;

    #[test]
    fn a_tree_row_draws_a_focus_ring_when_it_is_keyboard_active() {
        play(Story::Tree, vec![
            s("click:Rows disabled for selection", "Show a row that can take focus without being selectable")
                .check(C::outline("@Manual", false)).check(C::outline("@License", false)),
            s("click:@Manual", "Make the first row active by pointer").check(C::active("Manual"))
                .check(C::outline("@Manual", false)),
            s("key:Enter", "Keyboard input shows the active row's focus ring").check(C::active("Manual"))
                .check(C::outline("@Manual", true)).check(C::outline("@License", false)),
            s("key:Down", "The ring follows focus to the row disabled for selection")
                .check(C::active("License")).check(C::outline("@Manual", false)).check(C::outline("@License", true))
                .check(C::never_says("License", "disabled")),
            s("key:Space", "The focused row is unavailable for selection").check(C::active("License"))
                .check(C::never_says("License", "selected")),
        ]);
    }

    #[test]
    fn an_empty_tree_is_one_keyboard_stop() {
        play(Story::Tree, vec![
            s("click:Empty tree", "Show a tree with no files")
                .check(C::aria_tree("- treegrid \"Files\":\n  - row [level=1]:\n    - gridcell \"No files\""))
                .check(C::unfocused("#Ids::Subject")).check(C::ring("#Ids::Subject", false)),
            s("click:@Before files", "Start just before the empty tree"),
            s("key:Tab", "The tree itself takes keyboard focus").check(C::focused("#Ids::Subject"))
                .check(C::ring("#Ids::Subject", true)).check(C::shows("No files")),
            s("key:Tab", "The next Tab leaves the tree").check(C::focused("@After files"))
                .check(C::unfocused("#Ids::Subject")).check(C::ring("#Ids::Subject", false)),
        ]);
    }

    #[test]
    fn tab_visits_an_empty_trees_links_in_both_directions() {
        play(Story::Tree, vec![
            s("click:Empty tree with links", "Give the empty tree two links")
                .check(C::aria("link \"Read the docs\"")).check(C::aria("link \"Examples\"")),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Tab reaches the first link").check(C::focused("@Read the docs")),
            s("key:Tab", "Then the second link").check(C::focused("@Examples")),
            s("key:Tab", "Then the following button").check(C::focused("@After files")),
            s("key:shift-Tab", "Shift+Tab reenters on the last link").check(C::focused("@Examples")),
            s("key:shift-Tab", "Then the first link").check(C::focused("@Read the docs")),
            s("key:shift-Tab", "Then the preceding button").check(C::focused("@Before files")),
        ]);
    }

    #[test]
    fn a_disabled_empty_tree_keeps_its_links_out_of_the_tab_order() {
        play(Story::Tree, vec![
            s("click:Empty tree with links", "Show the empty tree's links").check(C::aria("link \"Read the docs\"")),
            s("click:#Arg::Disabled", "Disable the empty tree").check(C::no_aria("link \"Read the docs\""))
                .check(C::no_aria("link \"Examples\"")),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Tab skips the disabled empty tree").check(C::focused("@After files")),
            s("click:#Arg::Disabled", "Reenable the empty tree"),
            s("click:@Before files", "Start before the tree again"),
            s("key:Tab", "The links work again").check(C::focused("@Read the docs")),
        ]);
    }

    #[test]
    fn an_empty_tree_keeps_focus_when_its_rows_arrive() {
        play(Story::Tree, vec![
            s("click:Load files after a delay", "Use the tree whose files arrive later"),
            s("click:@Before files", "Start loading files"),
            s("key:Tab", "Focus the tree while it is still empty").check(C::focused("#Ids::Subject")).check(C::shows("No files")),
            s("wait:2200", "The same tree gains two rows and keeps focus")
                .check(C::focused("#Ids::Subject")).check(C::hides("No files"))
                .check(C::aria("row \"Manual\" [level=1]")).check(C::aria("row \"License\" [level=1]")),
            s("key:Down", "Move to the first newly loaded row").check(C::active("Manual")),
            s("key:Down", "Move to the next row").check(C::active("License")),
        ]);
    }

    #[test]
    fn expanding_folders_adds_children_to_keyboard_navigation() {
        play(Story::Tree, vec![
            s("click:Load folders on expansion", "Load children only when each folder opens")
                .check(C::expanded("Library", false)).check(C::hides("Manual")),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Enter the tree by keyboard").check(C::focused("#Ids::Subject")),
            s("key:Down", "Focus the unloaded parent").check(C::active("Library")),
            s("key:Right", "Expand and load its children, keeping the parent active")
                .check(C::expanded("Library", true)).check(C::active("Library")),
            s("key:Down", "The added child is already in the keyboard order")
                .check(C::active("Manual")).check(C::structure("Manual", "level 2")),
            s("key:Down", "Move to the nested, unloaded folder").check(C::active("Examples")).check(C::expanded("Examples", false)),
            s("key:Right", "Expand the nested folder").check(C::active("Examples")).check(C::expanded("Examples", true)),
            s("key:Down", "Navigate to the new grandchild").check(C::active("Snippet")).check(C::structure("Snippet", "level 3")),
            s("key:Left", "Return to the grandchild's parent").check(C::active("Examples")),
        ]);
    }

    /// Open folders
    #[test]
    fn open_folders() {
        play(Story::Tree, vec![
            see("Folders closed").check(C::expanded("src", false)).check(C::hides("main.rs")),
            s("click:src", "Open a folder").check(C::expanded("src", true)).check(C::shows("main.rs")).check(C::selected("src")),
            s("click:ui", "And one inside it").check(C::shows("view.rs")),
            s("click:src", "Close the outer one").check(C::hides("main.rs")).check(C::hides("view.rs")),
        ]);
    }

    /// Keys move and open
    #[test]
    fn keys_move_and_open() {
        play(Story::Tree, vec![
            s("click:README.md", "Choose a file").check(C::selected("README.md")),
            s("key:Enter", "Enter opens it").check(C::text("#Ids::Value", "Opened README.md")),
            s("key:Home", "Home goes to the first").check(C::selected("src")),
            s("key:Right", "Right opens a folder").check(C::expanded("src", true)),
            s("key:Down", "Down goes into it").check(C::selected("main.rs")),
        ]);
    }

    /// RA Tree: should include the row as part of the expand/collapse
    /// button accessible label; expanding and collapsing > should apply the
    /// proper attributes to the chevron
    #[test]
    fn a_folders_chevron_is_named_for_what_it_does() {
        play(Story::Tree, vec![
            see("src's chevron would expand it").check(C::aria("button \"Expand src\"")),
            s("click:src", "Open src").check(C::expanded("src", true)).check(C::aria("button \"Collapse src\"")),
            s("click:@Collapse src", "Its chevron closes it").check(C::expanded("src", false)).check(C::aria("button \"Expand src\"")),
        ]);
    }

    /// RA Tree: should have the expected attributes on the rows (and
    /// AriaTree's); should expand/collapse a row when clicking/using Enter
    /// on the row itself and there arent any other primary actions; single
    /// selection can select items
    #[test]
    fn rows_say_their_level_place_and_state() {
        play(Story::Tree, vec![
            see("Three rows at the top").check(C::aria("treeitem \"src\" [level=1]")).check(C::position("src", 1, 3)).check(C::position("README.md", 3, 3))
                .check(C::aria("treeitem \"target\" [disabled] [level=1]")).check(C::expanded("src", false)),
            s("click:src", "A click selects and opens it").check(C::aria("treeitem \"src\" [expanded] [level=1] [selected]"))
                .check(C::aria("treeitem \"main.rs\" [level=2]")).check(C::position("main.rs", 1, 2)).check(C::position("ui", 2, 2)).check(C::structure("ui", "level 2")),
            s("click:ui", "One level down").check(C::position("view.rs", 1, 2)).check(C::structure("theme.rs", "level 3")).check(C::selected("ui")),
            s("click:src", "Closed again").check(C::expanded("src", false)).check(C::hides("main.rs")),
        ]);
    }

    /// RA Tree: should navigate between visible rows when using Home/End;
    /// should navigate between visible rows when using Arrow Up/Down;
    /// should support collapse key to navigate to parent; ArrowRight
    /// expands collapsed parent item in tab mode
    #[test]
    fn arrows_home_and_end_walk_the_rows_that_show() {
        play(Story::Tree, vec![
            s("click:README.md", "Start at the last row").check(C::active("README.md")),
            s("key:Home", "Home: the first row").check(C::active("src")),
            s("key:Right", "Right opens it").check(C::expanded("src", true)),
            s("key:Right", "Right again goes in").check(C::active("main.rs")),
            s("key:Down", "Down: the next row that shows").check(C::active("ui")),
            s("key:Down", "Past the disabled folder").check(C::active("README.md")),
            s("key:Down", "The end stays").check(C::active("README.md")),
            s("key:Up", "Up passes the disabled folder too").check(C::active("ui")),
            s("key:Left", "Left on a closed folder: its parent").check(C::active("src")),
            s("key:Left", "Left on an open one closes it").check(C::expanded("src", false)).check(C::hides("main.rs")),
            s("key:End", "End: the last row that shows").check(C::active("README.md")),
        ]);
    }

    /// The arrows go round when told to.
    #[test]
    fn arrows_go_round_when_told_to() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::FocusWrap", "Let the arrows go round"),
                s("click:README.md", "Start at the last row"),
                s("key:Down", "Down goes round to the first").check(C::active("src")),
                s("key:Up", "And Up back").check(C::active("README.md")),
            ],
            code_says(&[".wrap()"]),
        ].concat());
    }

    /// RA Tree: should support type ahead
    #[test]
    fn typing_finds_a_row() {
        play(Story::Tree, vec![
            s("click:src", "Open the folder"),
            s("key:u", "A letter: the next row it starts").check(C::active("ui")).check(C::selected("ui")),
            s("key:v", "A file inside a closed folder is not found").check(C::active("ui")),
        ]);
    }

    /// Right to left, Left opens and goes in and Right goes out and closes
    /// (React Aria's tree swaps them).
    #[test]
    fn right_to_left_swaps_the_arrows() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::Rtl", "Lay it out right to left"),
                s("click:README.md", "Start at a file"),
                s("key:Home", "Home: the folder").check(C::active("src")),
                s("key:Left", "Left opens it").check(C::expanded("src", true)),
                s("key:Left", "Left again goes in").check(C::active("main.rs")),
                s("key:Right", "Right goes out").check(C::active("src")),
                s("key:Right", "And closes it").check(C::expanded("src", false)),
            ],
            code_says(&[".rtl(true)"]),
        ].concat());
    }

    /// `*` opens every folder beside the one focused.
    #[test]
    fn star_opens_the_folders_beside() {
        play(Story::Tree, vec![
            s("click:README.md", "Start at a file"),
            s("key:*", "Star opens the folders at its level, not the disabled one").check(C::expanded("src", true)).check(C::shows("main.rs")).check(C::expanded("ui", false)),
        ]);
    }

    /// RA Tree: should not expand when clicking/using Enter on the row if
    /// the row is selectable; multiple selection with Shift over the rows
    /// that show
    #[test]
    fn many_selected_a_click_selects_and_shift_runs_over_what_shows() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::PickMany", "Select any number"),
                s("click:src", "A click selects without opening").check(C::text("#Ids::Count", "Selected: 1")).check(C::expanded("src", false)).check(C::aria("treeitem \"src\" [level=1] [selected]")),
                s("key:Right", "Right opens it").check(C::expanded("src", true)),
                s("key:shift-Down", "Shift+Down adds main.rs").check(C::text("#Ids::Count", "Selected: 2")).check(C::selected("main.rs")),
                s("key:shift-Down", "And ui").check(C::text("#Ids::Count", "Selected: 3")),
                s("key:shift-Down", "The disabled folder is passed").check(C::active("README.md")).check(C::text("#Ids::Count", "Selected: 4")),
                s("key:Escape", "Escape clears").check(C::text("#Ids::Count", "Selected: 0")),
            ],
            code_says(&[".selection(picked)"]),
        ].concat());
    }

    /// RA Tree: should prevent Esc from clearing selection if
    /// escapeKeyBehavior is "none"
    #[test]
    fn escape_keeps_the_selection_when_told_to() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::PickMany", "Select any number"),
                s("click:#Arg::EscapeKeeps", "Escape keeps it"),
                s("click:src", "Select a row").check(C::text("#Ids::Count", "Selected: 1")),
                s("key:Escape", "Escape changes nothing").check(C::text("#Ids::Count", "Selected: 1")),
            ],
            code_says(&[".escape(Escape::Keep)"]),
        ].concat());
    }

    /// RA Tree: should support virtualizer
    #[test]
    fn a_long_tree_builds_the_rows_in_view() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::Long", "Forty folders of fifty files").check(C::position("Folder 1", 1, 40)).check(C::hides("Folder 40")),
                s("click:Folder 1", "Open the first").check(C::position("File 1.1", 1, 50)).check(C::structure("File 1.1", "level 2")),
                s("key:End", "End builds and focuses the last row").check(C::active("Folder 40")).check(C::position("Folder 40", 40, 40)),
                s("key:Home", "Home goes back").check(C::active("Folder 1")),
            ],
            code_says(&[".virtualized(28.0)"]),
        ].concat());
    }

    /// RA Tree drag and drop: should support dropping on items; should
    /// render drop indicators. RA useDroppableCollection native drag and
    /// drop: supports dropping on an item.
    #[test]
    fn files_move_into_folders() {
        play(Story::Tree, vec![
            s("click:#Arg::MoveInto", "Drag into folders").check(C::structure("README.md", "level 1")),
            s("drag:README.md -> src", "Drop README.md on src: src opens to show it").check(C::expanded("src", true)).check(C::structure("README.md", "level 2")).check(C::selected("README.md")),
            s("drag:LICENSE -> main.rs @bottom", "LICENSE below main.rs").check(C::structure("LICENSE", "level 2")),
            s("click:LICENSE", "At LICENSE"),
            s("key:alt-Enter", "Alt+Enter starts a drag: Enter opens it").check(C::announced("Started dragging.")),
            s("key:Escape", "Put it back").check(C::announced("Drop canceled.")).check(C::active("LICENSE")),
        ]);
    }

    #[test]
    fn tree_links_activate_by_mouse_or_keyboard_without_selection() {
        for activate in ["click:@Documents", "key:Enter"] {
            play(Story::Tree, vec![
                s("click:Links without selection", "Show rows with destinations")
                    .check(C::aria("row \"Documents\"")).check(C::href("Documents", "https://example.com/documents")),
                s("click:@Before files", "Start before the tree"),
                s("key:Tab", "Tab in on its first row").check(C::active("Documents")),
                s(activate, "Activation opens the row's destination")
                    .check(C::opened_exactly("https://example.com/documents"))
                    .check(C::expanded("Documents", false)).check(C::no_aria("row \"Documents\" [level=1] [selected]")),
            ]);
        }
    }

    #[test]
    fn toggle_tree_links_open_and_checkbox_or_space_selects_without_opening() {
        for variant in ["click:Toggle single link selection", "click:Toggle multiple link selection"] {
            for (activate, select) in [("click:@Documents", "click:@License"), ("key:Enter", "key:Space")] {
                let keyboard = activate == "key:Enter";
                let mut steps = vec![
                    s(variant, "Enable toggle selection and row destinations")
                        .check(C::aria("row \"Documents\"")).check(C::href("Documents", "https://example.com/documents")),
                    s("click:@Before files", "Start before the tree"),
                    s("key:Tab", "Tab in on its first row").check(C::active("Documents")),
                    s(activate, "Activation first opens the row's destination")
                        .check(C::opened_exactly("https://example.com/documents")),
                    s("click:@Select row", "The first row's checkbox selects without opening again")
                        .check(C::selected("Documents")).check(C::opened_exactly("https://example.com/documents")),
                ];
                if keyboard {
                    steps.extend([
                        s("click:@Before files", "Reenter the tree after using its checkbox"),
                        s("key:Tab", "Return to the first row"),
                        s("key:Down", "Move to the second link").check(C::active("License")),
                    ]);
                }
                steps.push(s(select, "Select the second row without following its link")
                    .check(C::selected("License")).check(C::opened_exactly("https://example.com/documents")));
                play(Story::Tree, steps);
            }
        }
    }

    #[test]
    fn replace_tree_links_select_then_open_on_enter_or_two_presses() {
        for variant in ["click:Replace single link selection", "click:Replace multiple link selection"] {
            for activate in ["click:@Documents", "key:Enter"] {
                let keyboard = activate == "key:Enter";
                let select = if keyboard { "key:Space" } else { "click:@Documents" };
                let mut steps = vec![
                    s(variant, "Enable replace selection for link rows")
                        .check(C::aria("row \"Documents\"")).check(C::href("Documents", "https://example.com/documents")),
                    s("click:@Before files", "Start before the tree"),
                    s("key:Tab", "Tab in on its first row").check(C::active("Documents")),
                    s(select, "Select the row alone").check(C::selected("Documents")).check(C::opened_exactly("")),
                ];
                if !keyboard {
                    steps.extend([
                        s("wait:600", "End the original pointer press sequence"),
                        s("click:@Documents", "Start a new double press").settle_ms(70.0).check(C::opened_exactly("")),
                    ]);
                }
                steps.push(s(activate, "Activation opens the selected link")
                    .check(C::opened_exactly("https://example.com/documents")).check(C::selected("Documents")));
                play(Story::Tree, steps);
            }
        }
    }

    #[test]
    fn folder_actions_do_not_toggle_expansion() {
        for activate in ["click:@Documents", "key:Enter"] {
            play(Story::Tree, vec![
                s("click:Folder row actions", "The expanded folder has its own action"),
                s("click:@Before files", "Start before the tree"),
                s("key:Tab", "Enter on the folder").check(C::active("Documents")).check(C::expanded("Documents", true)),
                s(activate, "Run the folder action without changing expansion")
                    .check(C::text("#Ids::Value", "Opened Documents")).check(C::expanded("Documents", true)),
                s("click:@Collapse Documents", "The chevron still collapses the folder")
                    .check(C::expanded("Documents", false)).check(C::hides("@Manual")),
            ]);
        }
    }

    /// RA useDrag and useDrop: fires onDropActivate when a drag is held
    /// over the target (a closed folder opens under a held drag).
    #[test]
    fn a_held_drag_opens_a_folder() {
        play(Story::Tree, vec![
            s("click:#Arg::MoveInto", "Drag into folders"),
            s("drag-hold:README.md -> src", "Hold README.md over src").check(C::expanded("src", false)),
            s("wait:900", "It opens").check(C::expanded("src", true)).check(C::shows("main.rs")),
            s("release", "Let go: it drops in").check(C::structure("README.md", "level 2")),
        ]);
    }

    #[test]
    fn leaving_a_folder_before_its_drag_timer_expires_keeps_it_closed() {
        play(Story::Tree, vec![
            s("click:#Arg::MoveInto", "Allow moving files into folders"),
            s("drag-hold:README.md -> src", "Hold README.md over the closed folder briefly")
                .check(C::expanded("src", false)),
            s("hover:#Ids::Value", "Leave the folder while the button is still down"),
            s("wait:900", "The pending activation does not open it")
                .check(C::expanded("src", false)).check(C::hides("main.rs")),
            s("release", "Release outside the tree").check(C::structure("README.md", "level 1")),
        ]);
    }

    /// RA Tree: should expand a row with hasChildItems even if it has no
    /// child rows; loading sentinels: should render the loading elements
    /// when loading.
    #[test]
    fn a_lazy_folder_loads_its_children() {
        play(Story::Tree, vec![
            s("click:#Arg::Lazy", "Lazy children").check(C::expanded("remote", false)),
            s("click:remote", "Open it").check(C::expanded("remote", true)).check(C::hides("notes.md")),
            s("wait:600", "Its children came").check(C::shows("notes.md")).check(C::structure("notes.md", "level 2")),
        ]);
    }

    #[test]
    fn load_more_rows_expose_their_level_and_progress() {
        play(Story::Tree, vec![
            s("click:Loading more tree rows", "Start both the root page and a nested page")
                .check(C::aria("row \"Loading more files\" [level=1]")),
            s("click:@Expand Library", "Open the outer branch"),
            s("click:@Expand Examples", "Open the branch that is loading another page")
                .check(C::aria("row \"Loading more examples\" [level=3]"))
                .check(C::aria_tree("- treegrid \"Files\":\n  - row \"Snippet\"\n  - row \"Loading more examples\" [level=3]:\n    - gridcell:\n      - progressbar \"Loading more examples\"\n  - row \"Guide\"\n  - row \"Notices\"\n  - row \"Loading more files\" [level=1]:\n    - gridcell:\n      - progressbar \"Loading more files\"")),
        ]);
    }

    #[test]
    fn up_and_down_skip_a_nested_loading_row() {
        play(Story::Tree, vec![
            s("click:Loading more tree rows", "Start with the root loader mounted"),
            s("click:@Expand Library", "Open the outer branch"),
            s("click:@Expand Examples", "Expose the branch loader").check(C::aria("row \"Loading more examples\"")),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Enter the tree").check(C::focused("#Ids::Subject")),
            s("key:Home", "Go to the first item").check(C::active("Library")),
            s("key:Down", "Go to the nested folder").check(C::active("Examples")),
            s("key:Down", "Go to its child").check(C::active("Snippet")),
            s("key:Down", "Skip the loader to the next real item").check(C::active("Guide")),
            s("key:Up", "Skip the loader in reverse too").check(C::active("Snippet")),
        ]);
    }

    #[test]
    fn end_skips_the_root_loading_row() {
        play(Story::Tree, vec![
            s("click:Loading more tree rows", "Show the root loader after the last item").check(C::aria("row \"Loading more files\"")),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Enter on the first item").check(C::active("Library")),
            s("key:End", "End goes to the last real item").check(C::active("Notices")),
            s("key:Up", "Up moves from that item").check(C::active("License")),
        ]);
    }

    #[test]
    fn page_down_skips_the_root_loading_row() {
        play(Story::Tree, vec![
            s("click:Loading more tree rows", "Show the root loader after the last item").check(C::aria("row \"Loading more files\"")),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Enter on the first item").check(C::active("Library")),
            s("key:PageDown", "Page Down goes to the last real item").check(C::active("Notices")),
            s("key:Up", "Up moves from that item").check(C::active("License")),
        ]);
    }

    #[test]
    fn initial_loading_and_empty_states_do_not_overlap() {
        play(Story::Tree, vec![
            s("click:Loading an empty tree", "The empty collection is still loading")
                .check(C::says("Files", "busy")).check(C::hides("No files"))
                .check(C::aria_tree("- treegrid \"Files\":\n  - row \"Loading more files\" [level=1]:\n    - gridcell:\n      - progressbar \"Loading more files\"")),
            s("click:@Finish loading files", "The same collection now shows its empty state")
                .check(C::never_says("Files", "busy")).check(C::no_aria("row \"Loading more files\""))
                .check(C::aria_tree("- treegrid \"Files\":\n  - row [level=1]:\n    - gridcell \"No files\"")),
        ]);
    }

    #[test]
    fn loading_rows_follow_expanded_branches() {
        play(Story::Tree, vec![
            s("click:Loading more tree rows", "Only the root loader shows while the branch is collapsed")
                .check(C::aria("row \"Loading more files\"")).check(C::no_aria("row \"Loading more examples\"")),
            s("click:@Expand Library", "Show the nested folder, still closed")
                .check(C::aria("row \"Examples\"")).check(C::no_aria("row \"Loading more examples\"")),
            s("click:@Expand Examples", "The nested and root loaders now both show")
                .check(C::aria("row \"Loading more files\"")).check(C::aria("row \"Loading more examples\"")),
            s("click:@Collapse Library", "Collapsing the outer folder hides only the nested loader")
                .check(C::aria("row \"Loading more files\"")).check(C::no_aria("row \"Loading more examples\"")),
            s("click:@Finish loading files", "When loading finishes, neither loading row remains")
                .check(C::no_aria("row \"Loading more files\"")).check(C::no_aria("row \"Loading more examples\"")),
        ]);
    }
    /// RA Tree: keyboard interactions > left and right arrows should
    /// navigate between interactive elements in the row; AriaTree: should
    /// have the base set of aria and data attributes
    #[test]
    fn a_rows_controls_are_reached_by_the_arrows() {
        play(Story::Tree, [
            vec![
                s("click:arrows go in", "Each row holds two buttons").check(C::aria("treegrid \"Files\"")),
                s("click:src", "Open src").check(C::expanded("src", true)).check(C::selected("src")).check(C::structure("src", "level 1")),
                s("key:Right", "Right on an open folder goes into its controls").check(C::focused("@Edit src")),
                s("key:Right", "Along them").check(C::focused("@Details for src")),
                s("key:Right", "Past the last, the row").check(C::focused("@Files")).check(C::expanded("src", true)),
                s("key:Left", "Left on the open folder closes it").check(C::expanded("src", false)).check(C::focused("@Files")),
                s("key:Right", "Right opens it again").check(C::expanded("src", true)).check(C::focused("@Files")),
                s("key:Left", "Closed"),
                s("key:Left", "Left on a closed one comes in from the end").check(C::focused("@Details for src")),
                s("key:Left", "Back along").check(C::focused("@Edit src")),
                s("key:Down", "Down: the next row, focus back on the tree").check(C::focused("@Files")).check(C::selected("README.md")),
                s("click:@Edit README.md", "A click on a control is the control's").check(C::shows("shown")).check(C::selected("README.md")),
            ],
            code_says(&[".row_controls(|cx, file| edit_and_details(cx, file))"]),
        ].concat());
    }

    /// RA Tree: tab navigation and textfields > should not navigate rows
    /// when arrow keys are pressed while a text input child has focus;
    /// should not trigger typeahead when typing in a text input child;
    /// should not trigger selection when pressing Space in a text input
    /// child of a leaf row; should allow typing space in the text input
    /// child of a parent row; focusMode="row" (default) with tab
    /// navigation > Tab into tree focuses row, Tab from row enters child,
    /// Shift+Tab returns to row
    #[test]
    fn with_tab_keys_tab_goes_into_a_rows_controls() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::PickMany", "Select any number"),
                s("click:Tab goes in", "Tab reaches each row's field and button"),
                s("click:README.md", "A file: a click opens it").check(C::text("#Ids::Value", "Opened README.md")).check(C::focused("@Files")),
                s("key:Tab", "Tab goes to its field").check(C::focused("@README.md notes")),
                s("key:Down", "The field keeps Down").check(C::focused("@README.md notes")),
                s("key:Up", "Up").check(C::focused("@README.md notes")),
                s("key:Right", "Right").check(C::focused("@README.md notes")),
                s("key:Left", "And Left").check(C::focused("@README.md notes")),
                s("type:row", "Typing writes, it finds no row").check(C::shows("row")).check(C::focused("@README.md notes")),
                s("key:Space", "Space writes too, selecting nothing").check(C::text("#Ids::Count", "Selected: 0")),
                s("key:Tab", "Tab: the button").check(C::focused("@Details for README.md")),
                s("key:shift-Tab", "Shift+Tab back").check(C::focused("@README.md notes")),
                s("key:shift-Tab", "And to the row").check(C::focused("@Files")),
                s("click:src", "A folder").check(C::text("#Ids::Count", "Selected: 1")),
                s("key:Right", "Right still opens it").check(C::expanded("src", true)).check(C::focused("@Files")),
                s("key:Tab", "Tab: its field").check(C::focused("@src notes")),
                s("key:Space", "A space in a folder's field").check(C::text("#Ids::Count", "Selected: 1")).check(C::expanded("src", true)),
            ],
            code_says(&[".tab_keys()"]),
        ].concat());
    }

    /// RA Tree: focusMode and allowsArrowNavigation > focusMode="child"
    /// auto-focuses first child when item receives focus; focusMode="child"
    /// with default arrow navigation > ArrowDown from child navigates to
    /// first child of next item; ArrowUp from child navigates to first child
    /// of previous item
    #[test]
    fn rows_can_send_focus_straight_to_their_controls() {
        play(Story::Tree, [
            vec![
                s("click:straight to them", "Rows send focus to their controls"),
                s("click:README.md", "A row").check(C::focused("@Edit README.md")),
                s("key:Up", "Up: the row before (the disabled one passed), its first control").check(C::focused("@Edit src")),
                s("key:Down", "Down").check(C::focused("@Edit README.md")),
                s("key:Right", "Along").check(C::focused("@Details for README.md")),
                s("key:Right", "The end keeps it").check(C::focused("@Details for README.md")),
                s("key:shift-Tab", "Shift+Tab leaves the tree").check(C::unfocused("@Details for README.md")).check(C::unfocused("@Files")),
            ],
            code_says(&[".focus_children()"]),
        ].concat());
    }

    /// RA Tree: focusMode and allowsArrowNavigation > allowsArrowNavigation
    /// allows arrow key navigation when focused on child
    #[test]
    fn with_tab_keys_up_and_down_can_still_move_rows() {
        play(Story::Tree, [
            vec![
                s("click:Tab, straight to them", "Tab's keys, rows sending focus on"),
                s("click:README.md", "A row: its field").check(C::focused("@README.md notes")),
                s("key:Tab", "The button").check(C::focused("@Details for README.md")),
                s("key:Up", "Up is the button's").check(C::focused("@Details for README.md")),
                s("key:shift-Tab", "Back").check(C::focused("@README.md notes")),
                s("key:shift-Tab", "And past the row, out").check(C::unfocused("@README.md notes")).check(C::unfocused("@Files")),
                s("click:Tab, arrows move rows", "Now the arrows move rows"),
                s("click:README.md", "The field again").check(C::focused("@README.md notes")),
                s("key:Tab", "The button"),
                s("key:Up", "Up: src's field").check(C::focused("@src notes")),
            ],
            code_says(&[".tab_keys().focus_children().arrows_from_controls()"]),
        ].concat());
    }


    /// RA AriaTree: all interactions disabled > should not be able to
    /// interact with the tree
    #[test]
    fn a_disabled_tree_opens_and_selects_nothing() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::Disabled", "The whole tree disabled").check(C::says("Files", "disabled")),
                s("click:src", "A click opens nothing, selects nothing").check(C::expanded("src", false)).check(C::aria("treeitem \"src\" [disabled] [level=1]:")),
                s("click:@Expand src", "Nor does its chevron").check(C::expanded("src", false)),
                s("key:Down", "Nor do the keys").check(C::aria("treeitem \"src\" [disabled] [level=1]:")),
            ],
            code_says(&[".disabled()"]),
        ].concat());
    }

    /// RA Tree: descriptions > includes the description in the row name;
    /// includes the description with an explicit item aria-label; keeps
    /// the row name when there is no description
    #[test]
    fn an_items_name_and_detail_name_its_row() {
        play(Story::Tree, vec![
            s("click:#Arg::Description", "Names and descriptions")
                .check(C::aria("treeitem \"Source code 2 items\""))
                .check(C::aria("treeitem \"README.md Read me first\""))
                .check(C::aria("treeitem \"target\"")),
        ]);
    }

    /// RA Tree: should render checkboxes for selection using %s
    #[test]
    fn checkboxes_select_rows() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::Checkboxes", "A checkbox in each row").check(C::aria("treegrid \"Files\"")).check(C::checked("Select row", false)),
                s("click:@Select row", "src's checkbox selects it").check(C::checked("Select row", true)).check(C::selected("src")),
                s("click:README.md", "Another row: the one selected").check(C::selected("README.md")).check(C::checked("Select row", false)),
            ],
            code_says(&[".checkboxes()"]),
        ].concat());
    }

    #[test]
    fn replace_selection_uses_tree_rows_without_checkboxes() {
        play(Story::Tree, vec![
            s("click:#Arg::PickMany", "Allow several files to be selected"),
            s("click:#Arg::Checkboxes", "Request selection checkboxes").check(C::aria("checkbox \"Select row\"")),
            s("click:#Arg::Replace", "Use row replacement instead of selection checkboxes")
                .check(C::aria("treegrid \"Files\"")).check(C::says("Files", "multiselectable"))
                .check(C::no_aria("checkbox \"Select row\"")).check(C::text("#Ids::Count", "Selected: 0")),
            s("click:@src", "The first row is selected without a checkbox")
                .check(C::selected("src")).check(C::expanded("src", false)).check(C::text("#Ids::Count", "Selected: 1")),
            s("click:@README.md", "A second plain press replaces the selected row")
                .check(C::selected("README.md")).check(C::no_aria("row \"src\" [level=1] [selected]"))
                .check(C::text("#Ids::Count", "Selected: 1")),
        ]);
    }

    /// RA NavigationTree: renders a treegrid with default classes and
    /// nested items; expands and collapses a level with the chevron; marks
    /// the link matching selectedRoute with aria-current and data-current
    /// on the row; toggles expansion when pressing the label (a no-href
    /// Link) of a parent row
    #[test]
    fn a_navigation_trees_rows_are_links() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::Links", "Files are links").check(C::aria("treegrid \"Files\"")).check(C::aria("link \"README.md\"")).check(C::expanded("src", false)).check(C::hides("main.rs")),
                s("click:@Expand src", "The chevron opens src").check(C::expanded("src", true)).check(C::aria("link \"main.rs\"")),
                s("click:@Expand ui", "And ui: view.rs is the page shown").check(C::says("view.rs", "current")),
                s("click:ui", "A folder that is no link: its label opens and closes it").check(C::expanded("ui", false)),
                s("click:@README.md", "A link opens its file").check(C::text("#Ids::Value", "Opened README.md")).check(C::says("README.md", "current")).check(C::expanded("src", true)),
            ],
            code_says(&[".navigation(|cx| cx[opened].clone())"]),
        ].concat());
    }

    #[test]
    fn tree_sections_have_named_row_groups_and_a_visible_heading() {
        play(Story::Tree, vec![
            s("click:Named tree sections", "Show one labelled section and one section named by its heading")
                .check(C::aria_tree("- treegrid \"Files\":\n  - rowgroup \"Media\":\n    - row \"Photos\"\n  - rowgroup \"Work files\":\n    - row:\n      - rowheader \"Work files\"\n    - row \"Projects\""))
                .check(C::never_says("Media", "labelled by"))
                .check(C::says("Work files", "labelled by")),
        ]);
    }

    #[test]
    fn tree_drag_reorders_siblings_and_moves_between_sections_onto_a_leaf() {
        play(Story::Tree, vec![
            s("click:Drag across tree sections", "Show the two drag and drop sections")
                .check(C::aria("rowgroup \"Media\"")).check(C::aria("rowgroup \"Work files\""))
                .check(C::text("#Ids::Value", "No tree drop yet")),
            s("drag-hold:Projects -> Reports @bottom", "Target the indicator after a sibling in the same section")
                .check(C::shows("@Insert after Reports")),
            s("release", "Dropping here calls reorder with the source and insertion position")
                .check(C::text("#Ids::Value", "Reordered Projects after Reports")),
            s("drag-hold:Photos -> Planning", "Target an expanded branch's leaf in the other section")
                .check(C::shows("@Drop on Planning")),
            s("release", "Dropping onto a leaf calls move with the cross-section target")
                .check(C::text("#Ids::Value", "Moved Photos onto Planning")),
        ]);
    }

    #[test]
    fn a_tree_root_drop_exposes_only_the_focused_drop_control() {
        play(Story::Tree, vec![
            s("click:Drop on a tree root", "Use a populated receiving tree that accepts root drops only")
                .check(C::aria("row \"Archive\"")).check(C::text("#Ids::Value", "Root drops: 0")),
            s("click:@Before files", "Start before the source"),
            s("key:Tab", "Enter the source tree").check(C::active("Projects")),
            s("key:Right", "Open Projects"),
            s("key:Right", "Reach the drag handle").check(C::focused("@Drag Projects")),
            s("key:Enter", "The receiving tree exposes only its active root drop row")
                .check(C::focused("@Drop on")).check(C::drawn("@Drop on", true))
                .check(C::no_aria("row \"Archive\""))
                .check(C::aria_tree("- treegrid \"Destination files\":\n  - /children: equal\n  - row \"Drop on\":\n    - gridcell \"Drop on\":\n      - button \"Drop on\"\n  - status")),
            s("key:Enter", "Commit the root drop once and restore the destination rows")
                .check(C::text("#Ids::Value", "Root drops: 1")).check(C::aria("row \"Archive\""))
                .check(C::no_aria("button \"Drop on\"")).check(C::announced("Drop complete.")),
        ]);
    }

    #[test]
    fn a_tree_focuses_new_rows_after_pointer_and_keyboard_drops() {
        play(Story::Tree, vec![
            s("click:Copy branches between trees", "Start with an empty destination")
                .check(C::aria_tree("- treegrid \"Destination files\":\n  - /children: equal\n  - status\n  - row \"No files\":\n    - gridcell \"No files\"")),
            s("drag-hold:Reports -> @Destination files", "Drag Reports over the destination root")
                .check(C::drawn("@Drop on", true)),
            s("release", "Drop Reports and focus its asynchronously inserted row")
                .check(C::focused("@Destination files")).check(C::active_descendant("Destination files", "Reports"))
                .check(C::aria_tree("- treegrid \"Destination files\":\n  - /children: equal\n  - status\n  - row \"Reports\"")),
            s("key:shift-Tab", "Return to the source").check(C::focused("@Source files")),
            s("key:Home", "Go to Projects").check(C::active("Projects")),
            s("key:alt-Enter", "Drag Projects to the last destination insertion point")
                .check(C::focused("@Insert after Reports")),
            s("key:Up", "Move onto Reports").check(C::focused("@Drop on Reports")),
            s("key:Enter", "Drop into the collapsed row and focus that row")
                .check(C::focused("@Destination files")).check(C::active_descendant("Destination files", "Reports"))
                .check(C::aria_tree("- treegrid \"Destination files\":\n  - /children: equal\n  - status\n  - row \"Reports\"")),
            s("key:Right", "Open Reports to confirm the keyboard drop inserted Projects inside it")
                .check(C::aria_tree("- treegrid \"Destination files\":\n  - row \"Reports\"\n  - row \"Projects\" [level=2]")),
        ]);
    }

    #[test]
    fn a_tree_selects_a_dropped_branch_and_all_its_children() {
        play(Story::Tree, vec![
            s("click:Copy branches between trees", "Start with an empty destination"),
            s("click:#Arg::PickMany", "Enable multiple selection in the destination"),
            s("click:@Before files", "Start before the source"),
            s("key:Tab", "Focus the Projects branch").check(C::active("Projects")),
            s("key:alt-Enter", "Drag the whole branch").check(C::focused("@Drop on")),
            s("key:Enter", "Drop Projects as a closed branch, selecting its root")
                .check(C::selected("Projects")).check(C::active_descendant("Destination files", "Projects"))
                .check(C::no_aria("row \"Project 2\"")),
            s("key:Right", "Open Projects"),
            s("key:Down", "Move to Project 1"),
            s("key:Down", "Move to Project 2"),
            s("key:Right", "Open Project 2 and verify all nine inserted rows are selected")
                .check(C::aria_tree(r#"- treegrid "Destination files":
  - /children: equal
  - status
  - row "Projects" [selected]
  - row "Project 1" [selected]
  - row "Project 2" [selected]
  - row "Planning" [selected]
  - row "Milestones" [selected]
  - row "Designs" [selected]
  - row "Brief" [selected]
  - row "Timeline" [selected]
  - row "Notes" [selected]"#)),
        ]);
    }

    fn drop_into_project_two(expanded: bool) -> Vec<Step> {
        let mut steps = vec![
            s("click:Copy branches between trees", "Start with an empty receiving tree"),
            s("click:@Before files", "Start before the source"),
            s("key:Tab", "Focus Projects").check(C::active("Projects")),
            s("key:alt-Enter", "Drag Projects to the empty destination").check(C::focused("@Drop on")),
            s("key:Enter", "Copy the Projects branch into the destination").check(C::active_descendant("Destination files", "Projects")),
            s("key:Right", "Expand Projects in the destination"),
            s("key:Down", "Move to Project 1"),
            s("key:Down", "Move to Project 2").check(C::active("Project 2")),
        ];
        if expanded {
            steps.push(s("key:Right", "Expand Project 2 before dropping onto it").check(C::expanded("Project 2", true)));
        }
        steps.extend([
            s("key:shift-Tab", "Return to the source").check(C::focused("@Source files")),
            s("key:End", "Go to Reports").check(C::active("Reports")),
            s("key:Right", "Reach the Reports handle").check(C::focused("@Drag Reports")),
            s("key:Enter", "Drag Reports to the destination"),
            s("key:Home", "Start at the root drop target").check(C::focused("@Drop on")),
            s("key:Down", "Move before Projects").check(C::focused("@Insert before Projects")),
            s("key:Down", "Move onto Projects").check(C::focused("@Drop on Projects")),
            s("key:Down", "Move before Project 1").check(C::focused("@Insert before Project 1")),
            s("key:Down", "Move onto Project 1").check(C::focused("@Drop on Project 1")),
            s("key:Down", "Move between the two projects"),
            s("key:Down", "Target Project 2").check(C::focused("@Drop on Project 2")),
        ]);
        steps
    }

    #[test]
    fn a_tree_focuses_the_closed_parent_after_dropping_inside_it() {
        let mut steps = drop_into_project_two(false);
        steps.extend([
            s("key:Enter", "Focus the receiving parent while its new child stays hidden")
                .check(C::focused("@Destination files")).check(C::active_descendant("Destination files", "Project 2"))
                .check(C::expanded("Project 2", false)),
            s("key:Right", "Opening the parent reveals that Reports was dropped into it")
                .check(C::aria_tree("- treegrid \"Destination files\":\n  - row \"Project 2\" [expanded]\n  - row \"Reports\" [level=3]")),
        ]);
        play(Story::Tree, steps);
    }

    #[test]
    fn a_tree_focuses_the_new_child_when_dropped_into_an_open_parent() {
        let mut steps = drop_into_project_two(true);
        steps.push(s("key:Enter", "Focus the visible child inserted in the expanded parent")
            .check(C::focused("@Destination files")).check(C::active_descendant("Destination files", "Reports"))
            .check(C::aria_tree("- treegrid \"Destination files\":\n  - row \"Project 2\" [expanded]\n  - row \"Reports\" [level=3]")));
        play(Story::Tree, steps);
    }

    #[test]
    fn tree_drag_handles_have_names_and_belong_to_their_rows() {
        play(Story::Tree, vec![
            s("click:Tree drop indicators", "Show a tree with named drag controls")
                .check(C::aria_tree("- treegrid \"Files\":\n  - row \"Projects\":\n    - button \"Drag Projects\"\n  - row \"Reports\":\n    - button \"Drag Reports\""))
                .check(C::says("Drag Projects", "described \"Press Enter to start dragging.")),
        ]);
    }

    #[test]
    fn a_tree_can_limit_mouse_and_touch_drags_to_the_handle() {
        play(Story::Tree, vec![
            s("click:Drag a tree by its handle", "Choose a tree whose handles start pointer drags"),
            s("drag:Cat -> Dog @bottom", "Mouse drag on row content leaves its order")
                .check(C::text("#Ids::Count", "Tree drag starts: 0")).check(C::text("#Ids::Group", "Tree drag ends: 0")),
            s("long-press-drag:Cat -> Dog @bottom", "Touch drag on row content leaves its order")
                .check(C::text("#Ids::Count", "Tree drag starts: 0")).check(C::text("#Ids::Value", "Tree order: Cat, Dog, Kangaroo")),
            s("drag-hold:@Drag Cat -> Dog @bottom", "The named handle starts the same pointer gesture")
                .check(C::text("#Ids::Count", "Tree drag starts: 1")).check(C::shows("@Insert between Dog and Kangaroo")),
            s("release", "Dropping the dragged row applies its move and ends the session")
                .check(C::text("#Ids::Group", "Tree drag ends: 1")).check(C::text("#Ids::Value", "Tree order: Dog, Cat, Kangaroo")),
        ]);
    }

    #[test]
    fn a_tree_handle_starts_a_keyboard_drag_in_handle_only_mode() {
        play(Story::Tree, vec![
            s("click:Drag a tree by its handle", "Choose handle-only dragging"),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Tree keyboard focus starts on Cat").check(C::active("Cat")),
            s("key:Right", "Move focus to Cat's drag handle").check(C::focused("@Drag Cat")),
            s("key:Enter", "Start a drag directly with the handle")
                .check(C::focused("@Insert between Cat and Dog")).check(C::text("#Ids::Count", "Tree drag starts: 1")),
            s("key:Escape", "Cancel without changing the tree")
                .check(C::announced("Drop canceled.")).check(C::text("#Ids::Value", "Tree order: Cat, Dog, Kangaroo")),
        ]);
    }

    #[test]
    fn a_tree_exposes_custom_drop_indicators_and_draws_the_active_one() {
        play(Story::Tree, vec![
            s("click:Tree drop indicators", "Use custom indicator content"),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Enter the tree"),
            s("key:Right", "Reach the Projects drag handle").check(C::focused("@Drag Projects")),
            s("key:Enter", "Expose the three insertion controls")
                .check(C::aria("button \"Insert before Projects\""))
                .check(C::aria("button \"Insert between Projects and Reports\""))
                .check(C::aria("button \"Insert after Reports\""))
                .check(C::shows("Tree insertion marker"))
                .check(C::drawn("@Insert before Projects", false))
                .check(C::focused("@Insert between Projects and Reports"))
                .check(C::drawn("@Insert between Projects and Reports", true))
                .check(C::drawn("@Insert after Reports", false)),
            s("key:Down", "Move the active insertion point after Reports")
                .check(C::focused("@Insert after Reports"))
                .check(C::drawn("@Insert between Projects and Reports", false))
                .check(C::drawn("@Insert after Reports", true)),
            s("key:Enter", "Drop Projects after Reports")
                .check(C::text("#Ids::Value", "Tree order: Reports, Projects"))
                .check(C::no_aria("button \"Insert after Reports\"")),
        ]);
    }

    #[test]
    fn a_tree_drag_visits_both_edges_of_a_disabled_row() {
        play(Story::Tree, vec![
            s("click:Tree drops beside a disabled row", "Dog stays disabled during the drag")
                .check(C::aria("row \"Dog\" [disabled]")),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Enter the tree on Cat"),
            s("key:Right", "Reach Cat's drag handle").check(C::focused("@Drag Cat")),
            s("key:Enter", "The first target is before the disabled row").check(C::focused("@Insert between Cat and Dog")),
            s("key:Down", "The second target is after the disabled row").check(C::focused("@Insert between Dog and Kangaroo")),
            s("key:Down", "The next target is at the end").check(C::focused("@Insert after Kangaroo")),
            s("key:Escape", "Cancel the reorder").check(C::text("#Ids::Value", "Tree order: Cat, Dog, Kangaroo")),
        ]);
    }

    #[test]
    fn disabling_tree_drag_and_drop_disables_handles_and_row_dragging() {
        play(Story::Tree, vec![
            s("click:#Arg::TreeDragSelection", "Open the tree with separately configurable dragging")
                .check(C::never_says("Drag Projects", "disabled")),
            s("click:@Disable drag and drop", "Disable the drag handles while keeping the files available")
                .check(C::says("Drag Projects", "disabled")).check(C::says("Drag Reports", "disabled"))
                .check(C::says("Drag Project 1", "disabled")).check(C::says("Drag Report appendix", "disabled"))
                .check(C::never_says("Projects", "disabled")).check(C::never_says("Files", "disabled")),
            s("drag:@Projects -> @Downloads", "A pointer gesture on the row makes no payload request")
                .check(C::text("#Ids::Count", "Payload requests: 0")),
            s("click:@Before files", "Start before the tree"),
            s("key:Tab", "Focus the Projects row").check(C::active("Projects")),
            s("key:alt-Enter", "The keyboard shortcut cannot start a disabled drag")
                .check(C::text("#Ids::Count", "Payload requests: 0")),
            s("click:@Disable drag and drop", "Re-enable drag and drop")
                .check(C::never_says("Drag Projects", "disabled")),
            s("drag:@Projects -> @Downloads", "The same row can start dragging again")
                .check(C::text("#Ids::Count", "Payload requests: 1")).check(C::text("#Ids::Value", "Drag payload: Projects")),
        ]);
    }

    #[test]
    fn disabling_tree_drag_and_drop_leaves_row_selection_enabled() {
        play(Story::Tree, vec![
            s("click:#Arg::TreeDragSelection", "Open the tree with selection and dragging"),
            s("click:@Disable drag and drop", "Disable dragging alone")
                .check(C::no_aria("checkbox \"Select row\" [checked]")).check(C::says("Drag Projects", "disabled")),
            s("click:@Select row", "Select Projects with the first row checkbox")
                .check(C::checked("Select row", true)).check(C::selected("Projects")),
            s("press:@Downloads", "Ordinary pointer selection still occurs on mouse down")
                .check(C::selected("Downloads")).check(C::selected("Projects")),
            s("release", "Releasing the row leaves both selections intact")
                .check(C::selected("Downloads")).check(C::selected("Projects"))
                .check(C::text("#Ids::Count", "Payload requests: 0")),
        ]);
    }

    #[test]
    fn tree_drag_payload_carries_selected_ancestors_once() {
        play(Story::Tree, vec![
            s("click:#Arg::TreeDragSelection", "Open the tree with both branches expanded"),
            s("click:@Select folders and children", "Select the two folders and three of their descendants")
                .check(C::selected("Projects")).check(C::selected("Project 1")).check(C::selected("Reports"))
                .check(C::selected("Report appendix")).check(C::selected("Report 2")),
            s("drag-hold:@Projects -> @Downloads", "Request a payload once for the two selected roots")
                .check(C::text("#Ids::Count", "Payload requests: 1"))
                .check(C::text("#Ids::Value", "Drag payload: Projects, Reports")),
            s("release", "Ending the drag leaves descendant selection intact")
                .check(C::selected("Project 1")).check(C::selected("Report appendix")).check(C::selected("Report 2")),
            s("drag-hold:@Report appendix -> @Downloads", "Grabbing an already selected descendant still drags the selected branches")
                .check(C::text("#Ids::Count", "Payload requests: 2"))
                .check(C::text("#Ids::Value", "Drag payload: Projects, Reports")),
            s("release", "Finish the second drag").check(C::selected("Report appendix")),
        ]);
    }

    #[test]
    fn tree_section_items_keep_their_levels_and_sibling_positions() {
        play(Story::Tree, vec![
            s("click:Named tree sections", "Two groups contain leaves and open folders")
                .check(C::aria("row \"Photos\" [level=1]")).check(C::position("Photos", 1, 1))
                .check(C::aria("row \"Projects\" [expanded] [level=1]")).check(C::position("Projects", 1, 1))
                .check(C::aria("row \"Planning\" [expanded] [level=2]")).check(C::position("Planning", 1, 3))
                .check(C::aria("row \"Milestones\" [level=3]")).check(C::position("Milestones", 1, 1))
                .check(C::aria("row \"Designs\" [level=2]")).check(C::position("Designs", 2, 3))
                .check(C::aria("row \"Reports\" [level=2]")).check(C::position("Reports", 3, 3)),
            s("click:Photos", "Start on the first section's file").check(C::active("Photos")),
            s("key:Down", "Arrow Down skips the heading row").check(C::active("Projects")),
            s("key:Down", "The branch remains in the same collection").check(C::active("Planning")),
            s("key:Left", "A folder still closes in its section")
                .check(C::expanded("Planning", false)).check(C::hides("@Milestones")).check(C::position("Designs", 2, 3)),
        ]);
    }

    #[test]
    fn current_route_ancestors_follow_navigation_even_when_collapsed() {
        play(Story::Tree, vec![
            s("click:Current route path", "Show the current page in a nested, collapsed branch")
                .check(C::expanded("src", false)).check(C::hides("@view.rs"))
                .check(C::shows("src contains the current page")),
            s("click:@Expand src", "The current route stays in the path as the outer folder opens")
                .check(C::expanded("ui", false)).check(C::shows("src contains the current page"))
                .check(C::shows("ui contains the current page")),
            s("click:@Expand ui", "Open the route's immediate parent")
                .check(C::shows("src contains the current page")).check(C::shows("ui contains the current page"))
                .check(C::says("view.rs", "current page")).check(C::hides("view.rs contains the current page")),
            s("click:@Collapse src", "Close the outer folder while the inner folder remains open")
                .check(C::hides("ui contains the current page")).check(C::shows("src contains the current page")),
            s("click:@src", "Navigate to the outer folder's own page")
                .check(C::expanded("src", false)).check(C::says("src", "current page"))
                .check(C::hides("src contains the current page")),
        ]);
    }

    /// RA NavigationTree: initial focus moves to the selected route; falls
    /// back to the closest visible ancestor when selectedRoute is under a
    /// collapsed parent; skips an expanded-but-hidden (by something higher
    /// up) ancestor and lands on the closest rendered ancestor; takes one
    /// tab to leave the NavigationTree from a link; takes one shift+tab to
    /// leave the NavigationTree from a link
    #[test]
    fn tab_goes_to_the_current_link_or_the_folder_it_is_in() {
        // A phone's page has no control before the tree to Tab from.
        play_sized(Story::Tree, |wide| if !wide { vec![s("click:#Arg::Links", "Files are links")] } else { [
            vec![
                s("click:#Arg::Links", "Files are links; view.rs is shown, src closed"),
                s("click:@Full width", "Start before the tree"),
                s("key:Tab", "Tab: src's link, the nearest folder that shows").check(C::focused("@src")),
                s("key:shift-Tab", "One Shift+Tab leaves").check(C::unfocused("@src")).check(C::unfocused("@Files")),
                s("click:@Expand src", "Open src"),
                s("click:@Expand ui", "And ui"),
                s("click:@Full width", "Before the tree again"),
                s("key:Tab", "Tab: the current link").check(C::focused("@view.rs")),
                s("key:Tab", "One Tab leaves").check(C::unfocused("@view.rs")).check(C::unfocused("@Files")),
                s("click:@Collapse src", "Close src: ui stays open, hidden"),
                s("click:@Full width", "Before the tree"),
                s("key:Tab", "Tab: src, past the hidden ui").check(C::focused("@src")),
            ],
        ].concat() });
    }

    /// RA NavigationTree: expands/collapses with ArrowRight/ArrowLeft on
    /// the link; arrow left from a deep leaf steps to parent, collapses it,
    /// then moves to the grandparent; keeps focus on the row (not a
    /// secondary action) for an item with no href/link
    #[test]
    fn the_arrows_move_through_links_and_open_folders() {
        play(Story::Tree, vec![
            s("click:#Arg::Links", "Files are links"),
            s("click:@README.md", "A link").check(C::focused("@README.md")),
            s("key:Up", "Up: src's link, the disabled row passed").check(C::focused("@src")),
            s("key:Right", "Right opens src, focus stays").check(C::expanded("src", true)).check(C::focused("@src")),
            s("key:Down", "Down: main.rs").check(C::focused("@main.rs")),
            s("key:Down", "ui is no link: the row has focus").check(C::focused("@Files")).check(C::active("ui")),
            s("key:Right", "Open it").check(C::expanded("ui", true)),
            s("key:Down", "view.rs").check(C::focused("@view.rs")),
            s("key:Left", "Left: its folder").check(C::focused("@Files")).check(C::active("ui")),
            s("key:Left", "Closes it").check(C::expanded("ui", false)),
            s("key:Left", "Then its folder's link").check(C::focused("@src")),
            s("key:Left", "Which closes").check(C::expanded("src", false)).check(C::focused("@src")),
        ]);
    }


    /// RA Tree: shouldSelectOnPressUp > should select an item on pressing
    /// down when shouldSelectOnPressUp is not provided; should select an
    /// item on pressing down when shouldSelectOnPressUp is false; should
    /// select an item on pressing up when shouldSelectOnPressUp is true
    #[test]
    fn a_press_selects_as_it_goes_down_unless_told_otherwise() {
        play(Story::Tree, [
            vec![
                s("click:#Arg::PickMany", "Select any number"),
                s("press:src", "Press a folder and hold: selected").check(C::text("#Ids::Count", "Selected: 1")),
                s("release", "Let go: selected once").check(C::text("#Ids::Count", "Selected: 1")).check(C::expanded("src", false)),
                s("click:#Arg::OnRelease", "Select as the button comes up"),
                s("press:src", "Press and hold: nothing yet").check(C::text("#Ids::Count", "Selected: 0")),
                s("release", "Let go: selected").check(C::text("#Ids::Count", "Selected: 1")),
            ],
            code_says(&[".select_on_press_up()"]),
        ].concat());
    }

    /// RA Tree: expanding and collapsing > should not expand when
    /// clicking/using Enter on the row if the row has a link
    #[test]
    fn a_folders_link_opens_its_page_not_the_folder() {
        play(Story::Tree, vec![
            s("click:#Arg::Links", "Files are links"),
            s("click:@src", "src's link").check(C::text("#Ids::Value", "Opened src")).check(C::expanded("src", false)),
            s("key:Enter", "Enter on it").check(C::text("#Ids::Value", "Opened src")).check(C::expanded("src", false)),
        ]);
    }

}

mod settings {
    use super::*;

    /// Pages
    #[test]
    fn pages() {
        play(Story::Settings, vec![
            see("The first page").check(C::text("#Ids::Value", "Page 1")).check(C::shows("@Notifications")),
            s("click:@Appearance", "Go to another page").check(C::text("#Ids::Value", "Page 2")).check(C::shows("@Dark mode")),
            s("click:#Ids::Control", "Its controls work").check(C::checked("Dark mode", true)),
        ]);
    }

    /// Search every page
    #[test]
    fn search_every_page() {
        play(Story::Settings, vec![
            s("click:#Ids::Subject / Part::Search", "Put the caret in the search"),
            s("type:night", "Search a keyword: its page shows only what matches").check(C::shows("@Dark mode")).check(C::hides("@Tight spacing")).check(C::text("#Ids::Value", "Page 2")),
            s("key:Escape", "Escape clears it").check(C::shows("@Tight spacing")),
        ]);
    }
}

mod landmarks {
    //! React Aria's landmark manager: F6, Shift+F6 and Alt+F6 between the
    //! page's landmarks.
    use super::*;

    /// RA LandmarkManager: can tab into a landmark region; can shift+tab
    /// into a landmark region
    #[test]
    fn tab_goes_into_landmarks() {
        play(Story::Landmarks, vec![
            see("A navigation and a main landmark, named").check(C::aria("navigation \"Site\"")).check(C::aria("main \"Content\"")).check(C::aria("region \"Details\"")),
            s("click:@First name", "Into the field in the main landmark").check(C::focused("@First name")),
            s("key:shift-Tab", "Shift+Tab goes back into the navigation").check(C::focused("@Contact")),
            s("key:Tab", "Tab goes on into the main landmark").check(C::focused("@First name")),
        ]);
    }

    /// RA VisuallyHidden: hides element; unhides element if focused and
    /// isFocusable
    #[test]
    fn a_skip_link_shows_only_while_focused() {
        play(Story::Landmarks, vec![
            see("Read, but not drawn").check(C::aria("button \"Skip to content\"")).check(C::drawn("@Skip to content", false)),
            s("click:@First name", "Into the field"),
            s("key:shift-Tab", "Back to Contact").check(C::focused("@Contact")),
            s("key:shift-Tab", "About"),
            s("key:shift-Tab", "Home").check(C::focused("@Home")),
            s("key:shift-Tab", "The skip link: drawn now").check(C::focused("@Skip to content")).check(C::drawn("@Skip to content", true)),
            s("key:Enter", "It skips to the main landmark, back to the field focused there last, and hides again").check(C::focused("@First name")).check(C::drawn("@Skip to content", false)),
        ]);
    }

    /// RA LandmarkManager: can F6 to a landmark region; can F6 to the next
    /// landmark region; can F6 to a nested landmark region that is last;
    /// landmark navigation forward wraps; can shift+F6 to a landmark
    /// region; can shift+F6 to the previous landmark region; landmark
    /// navigation backward wraps
    #[test]
    fn f6_moves_between_landmarks() {
        play(Story::Landmarks, vec![
            s("key:F6", "F6 goes to the first landmark").check(C::focused("@Site")),
            s("key:F6", "Then the main one").check(C::focused("@Content")),
            s("key:F6", "Then the one inside it").check(C::focused("@Details")),
            s("key:F6", "From the last, round to the first").check(C::focused("@Site")),
            s("key:shift-F6", "Shift+F6 goes back, round to the last").check(C::focused("@Details")),
            s("key:shift-F6", "And back again").check(C::focused("@Content")),
            s("key:Tab", "Tab goes on into the landmark's content").check(C::focused("@First name")),
        ]);
    }

    /// RA LandmarkManager: F6 should focus the last focused element in a
    /// landmark region; components that already handle focus management,
    /// should handle focus themselves
    #[test]
    fn f6_returns_to_where_focus_was() {
        play(Story::Landmarks, vec![
            s("key:F6", "To the navigation").check(C::focused("@Site")),
            s("key:Tab", "Into it").check(C::focused("@Home")),
            s("key:Tab", "On to About").check(C::focused("@About")),
            s("click:Team", "Choose a plan in the main landmark").check(C::focused("@Team")),
            s("key:Down", "The arrow moves the choice on").check(C::focused("@Enterprise")),
            s("key:shift-F6", "Shift+F6 goes back to the navigation, where focus was").check(C::focused("@About")),
            s("key:F6", "F6 comes back to the plan chosen last").check(C::focused("@Enterprise")),
        ]);
    }

    /// RA LandmarkManager: can F6 to a nested landmark region that is
    /// first; Should navigate to a landmark that has been added as a parent
    /// to an existing landmark
    #[test]
    fn a_landmark_around_another() {
        play(Story::Landmarks, vec![
            s("click:#Arg::Search", "Put the navigation in a search landmark").check(C::aria("search \"Find\"")),
            s("key:F6", "F6 goes to the outer one first").check(C::focused("@Find")),
            s("key:F6", "Then the navigation in it").check(C::focused("@Site")),
            s("key:F6", "Then the main one").check(C::focused("@Content")),
        ]);
    }

    /// RA LandmarkManager: goes in dom order with two nested landmarks;
    /// Should navigate to a landmark that has been added to the DOM; added
    /// as a child to an existing landmark; Should not navigate to a
    /// landmark that has been removed from the DOM
    #[test]
    fn landmarks_that_come_and_go() {
        play(Story::Landmarks, [
            vec![
                s("click:#Arg::Aside", "Add a landmark inside the main one").check(C::aria("complementary \"Related\"")),
                s("key:shift-F6", "From its switch, Shift+F6 goes to the last landmark: the new one").check(C::focused("@Related")),
                s("key:shift-F6", "Before it, the other inside the main one").check(C::focused("@Details")),
                s("key:shift-F6", "Then the main one").check(C::focused("@Content")),
                s("click:#Arg::Aside", "Take it away again"),
                s("key:shift-F6", "Shift+F6 from its switch goes to Details: the other is gone").check(C::focused("@Details")),
            ],
            code_says(&["focus::landmark"]),
        ].concat());
    }

    /// RA LandmarkManager: can alt+F6 to main landmark; alt+F6 does nothing
    /// if no main landmark
    #[test]
    fn alt_f6_goes_to_the_main_landmark() {
        play(Story::Landmarks, vec![
            s("click:@Home", "Focus the navigation's first link").check(C::focused("@Home")),
            s("key:alt-F6", "Alt+F6 goes to the main landmark").check(C::focused("@Content")),
            s("click:#Arg::Main", "Make the content a plain region").check(C::aria("region \"Content\"")),
            s("click:@Home", "Back to the first link"),
            s("key:alt-F6", "Alt+F6 does nothing: there is no main landmark").check(C::focused("@Home")),
        ]);
    }

    /// RA LandmarkManager: skips over aria-hidden landmarks; can F6 to a
    /// landmark region when there is only one landmark
    #[test]
    fn behind_a_dialog_only_its_landmark_counts() {
        play(Story::Landmarks, vec![
            s("click:Open the dialog", "Open a dialog: what is behind is hidden"),
            s("key:F6", "F6 stays in the one landmark in it, where focus is").check(C::focused("@Done")),
            s("key:shift-F6", "So does Shift+F6").check(C::focused("@Done")),
            s("key:Tab", "Tab in the dialog: to its close button").check(C::focused("@Close")),
            s("key:F6", "F6 from there: to the dialog's landmark, where focus last was").check(C::focused("@Done")),
        ]);
    }

    /// RA LandmarkManager: cannot focus landmark with mouse
    #[test]
    fn a_click_does_not_focus_a_landmark() {
        play(Story::Landmarks, vec![
            s("click:@Details", "Click in the details landmark, off its checkbox").check(C::unfocused("@Details")),
        ]);
    }

    /// RA LandmarkManager: focuses the landmark again after toggling browser
    /// tabs; after toggling browser windows; focus restores to previously
    /// focused landmark after blur and F6
    #[test]
    fn the_landmark_keeps_focus_while_the_window_is_away() {
        play(Story::Landmarks, vec![
            s("key:F6", "F6 to the navigation").check(C::focused("@Site")),
            s("deactivate", "Another tab comes in front"),
            s("activate", "And goes: the navigation still has focus").check(C::focused("@Site")),
            s("blur", "Focus leaves the page's elements").check(C::unfocused("@Site")),
            s("key:F6", "F6 goes to the navigation again").check(C::focused("@Site")),
        ]);
    }

    /// RA LandmarkManager: updates the landmark if the label changes
    #[test]
    fn a_landmark_name_that_changes() {
        play(Story::Landmarks, [
            vec![
                s("click:#Arg::Label", "Edit the navigation's name"),
                s("key:shift-Home", "Select it"),
                s("type:Pages", "Rename it").check(C::aria("navigation \"Pages\"")),
            ],
            code_says(&["aria_label(\"Pages\")"]),
        ].concat());
    }

    /// RA LandmarkManager: Should allow 2+ landmarks with same role if they
    /// are labelled; Should warn if 2+ landmarks with same role are used but
    /// not labelled; Should warn if 2+ landmarks with same role and same
    /// label
    #[test]
    fn landmarks_of_one_role_need_names_that_differ() {
        play(Story::Landmarks, vec![
            s("click:Named", "A second navigation, named Footer").check(C::aria("navigation \"Footer\"")).check(C::flagged("landmark-unique", false)),
            s("click:Same name", "Named as the first: the audit flags it").check(C::flagged("landmark-unique", true)),
            s("click:Unnamed", "Unnamed beside a named one: they differ").check(C::flagged("landmark-unique", false)),
            s("click:#Arg::Label", "Edit the first's name"),
            s("key:shift-Home", "Select it"),
            s("key:Backspace", "Unname it: two unnamed navigations are flagged").check(C::flagged("landmark-unique", true)),
        ]);
    }

    /// RA LandmarkManager: can alt+F6 to main landmark if main is the only
    /// landmark
    #[test]
    fn alt_f6_with_the_main_landmark_alone() {
        play(Story::Landmarks, [
            vec![
                s("click:#Arg::OnlyMain", "Only the main landmark").check(C::checked("#Arg::OnlyMain", true)),
                s("key:alt-F6", "Alt+F6 goes to it").check(C::focused("@Content")),
                s("key:alt-F6", "And again stays").check(C::focused("@Content")),
                s("key:F6", "F6 too: it is the only one").check(C::focused("@Content")),
            ],
            code_says(&["only the main landmark"]),
        ].concat());
    }

    /// RA LandmarkController: should navigate forward; should navigate
    /// backward; should focus main
    #[test]
    fn landmarks_from_the_app() {
        play(Story::Landmarks, vec![
            s("click:Next landmark", "The app moves on from its button, before the landmarks: the first").check(C::focused("@Site")),
            s("click:Next landmark", "The next press advances from the navigation").check(C::focused("@Content")),
            s("click:Next landmark", "Advance into the nested details landmark").check(C::focused("@Details")),
            s("click:Next landmark", "Wrap around within the example").check(C::focused("@Site")),
            s("click:Previous landmark", "Back from its button: round to the last").check(C::focused("@Details")),
            s("click:Main landmark", "To the main landmark").check(C::focused("@Content")),
        ]);
    }
}
