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
}

mod alert_dialog {
    use super::*;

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
}

mod popover {
    use super::*;

    /// Open, use and close
    #[test]
    fn open_use_and_close() {
        play(Story::Popover, vec![
            s("click:Filters", "Open it").check(C::shows("Only unread")),
            s("click:Only unread", "Use what it holds").check(C::checked("Only unread", true)).check(C::shows("Only unread")),
            s("key:Escape", "Escape closes it").check(C::hides("Only unread")).check(C::text("#Ids::Value", "on")),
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
}

mod hover_card {
    use super::*;

    /// Shown after a rest
    #[test]
    fn shown_after_a_rest() {
        play(Story::HoverCard, vec![
            s("hover:#Ids::Subject", "Rest the pointer on the name"),
            see("After a moment, the card shows").check(C::shows("Wrote the first program, in 1843.")),
            s("hover:#Ids::Panel", "Move away").check(C::hides("Wrote the first program, in 1843.")),
        ]);
    }
}

mod sheet {
    use super::*;

    /// Open and close
    #[test]
    fn open_and_close() {
        play(Story::Sheet, vec![
            s("click:Show cart", "Open the sheet").check(C::shows("Your cart")).check(C::shows("Two items, ready to order.")).check(C::near("@Your cart", Side::Right)),
            s("key:Escape", "Escape closes it").check(C::hides("Two items, ready to order.")),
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
