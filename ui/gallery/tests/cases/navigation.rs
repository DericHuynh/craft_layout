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
