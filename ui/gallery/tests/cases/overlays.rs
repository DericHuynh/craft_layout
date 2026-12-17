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
