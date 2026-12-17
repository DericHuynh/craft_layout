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
}

mod breadcrumb {
    use super::*;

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
