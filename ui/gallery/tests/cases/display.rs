//! The Display stories' tests: each opens its story on a desktop and a
//! phone and plays its steps there (`craft_ui_gallery::testing::play`).

use craft_ui_gallery::testing::*;

/// The first toast the Toast story shows.
const FIRST_TOAST: &str = "#Ids::Stage / Part::Toaster / ToastId::Auto(1)";

mod tag {
    use super::*;

    /// Variant
    #[test]
    fn variant() {
        play(Story::Tag, [
            vec![
                see("The tag shows its label").check(C::shows("Beta")),
                s("click:Success", "Make it a success").check(C::selected("Success")),
                s("click:Danger", "Then a danger").check(C::selected("Danger")),
            ],
            code_says(&[".danger()"]),
        ].concat());
    }

    /// Edit the label
    #[test]
    fn edit_the_label() {
        play(Story::Tag, [
            vec![
                s("click:#Arg::Label", "Put the caret in the label"),
                s("key:End", "Go to its end"),
                s("key:Backspace", "Delete a letter").check(C::shows("Bet")),
                s("type:a 2", "Type more").check(C::shows("Beta 2")),
            ],
            code_says(&["Tag::new(\"Beta 2\")"]),
        ].concat());
    }
}

mod tag_group {
    use super::*;
    use craft_ui::theme::ColorToken;

    const SELECTED: &str = "#Ids::Value";
    const REMOVED: &str = "#Ids::Count";
    const ACTIONS: &str = "#Ids::Control";

    /// Start at the button before the group, then Tab into it.
    fn tab_in() -> Vec<Step> {
        vec![s("click:Reset the tags", "Start at the button before the group"), s("key:Tab", "Tab into the group").check(C::focused("@Cat"))]
    }

    /// RA TagGroup: the grid is named by its label and described by its
    /// description and error message; a tag's description slot is read
    /// with its name, and its own description with the remove hint
    #[test]
    fn a_grid_named_and_described() {
        play(Story::TagGroup, vec![
            see("A grid named Tags, described by its hint").check(C::aria("grid \"Tags\"")).check(C::described("Tags", "Press a tag to choose it.")),
            see("A tag's detail is read with its name").check(C::aria("row \"Kangaroo Rare\"")),
            see("A tag's description, then how to remove it").check(C::described("Cat", "Sleeps all day Press Delete or Backspace to remove.")),
            s("click:#Arg::Error", "An error").check(C::described("Tags", "Press a tag to choose it. Keep two at most.")),
        ]);
    }

    #[test]
    fn hovering_a_tag_opens_its_tooltip() {
        play(Story::TagGroup, vec![
            s("click:#Arg::TagTooltips", "Enable tag tooltips").check(C::no_aria("- tooltip")),
            s("hover:@Dog", "Hover the Dog row"),
            s("wait:900", "The tag's tooltip appears after the hover delay")
                .check(C::aria("tooltip \"Vet appointment on Friday\"")).check(C::shows("Vet appointment on Friday")),
        ]);
    }

    #[test]
    fn a_tag_keeps_its_description_and_adds_the_open_tooltip() {
        play(Story::TagGroup, [
            vec![s("click:#Arg::TagTooltips", "Enable tooltips without changing the original description")
                .check(C::described("Cat", "Sleeps all day Press Delete or Backspace to remove."))],
            tab_in(),
            vec![
                see("The keyboard tooltip follows the tag's original description")
                    .check(C::aria("tooltip \"Feed in the morning\"")).check(C::shows("Feed in the morning"))
                    .check(C::described("Cat", "Sleeps all day Press Delete or Backspace to remove. Feed in the morning")),
                s("key:Escape", "Closing the tooltip removes only its part of the description").check(C::no_aria("- tooltip"))
                    .check(C::described("Cat", "Sleeps all day Press Delete or Backspace to remove.")),
            ],
        ].concat());
    }

    /// RA useTagGroup: one Tab stop, the arrows moving between the tags
    #[test]
    fn one_tab_stop_and_arrows_between_tags() {
        play(Story::TagGroup, [
            tab_in(),
            vec![
                s("key:Right", "Right: the next").check(C::focused("@Dog")),
                s("key:Right", "And the next").check(C::focused("@Kangaroo Rare")),
                s("key:Right", "Round to the first").check(C::focused("@Cat")),
                s("key:Left", "Left: round to the last").check(C::focused("@Kangaroo Rare")),
                s("key:Left", "Left: the one before").check(C::focused("@Dog")),
                s("key:Down", "Down: the next").check(C::focused("@Kangaroo Rare")),
                s("key:Up", "Up: the one before").check(C::focused("@Dog")),
                s("key:Home", "Home: the first").check(C::focused("@Cat")),
                s("key:End", "End: the last").check(C::focused("@Kangaroo Rare")),
            ],
        ].concat());
    }

    /// RA TagGroup: right to left, Left goes to the next tag
    #[test]
    fn right_to_left() {
        play(Story::TagGroup, [
            vec![s("click:#Arg::Rtl", "Lay it out right to left")],
            tab_in(),
            vec![
                s("key:Left", "Left: the next").check(C::focused("@Dog")),
                s("key:Right", "Right: back").check(C::focused("@Cat")),
            ],
        ].concat());
    }

    /// RA TagGroup: Tab goes from a tag to its remove button, Space on it
    /// removes the tag, Delete on a tag removes it, Shift+Tab goes back
    #[test]
    fn tab_reaches_a_tags_remove_button() {
        play(Story::TagGroup, [
            tab_in(),
            vec![
                s("key:Tab", "Tab: its remove button").check(C::focused("@Remove")),
                s("key:Space", "Space removes the tag").check(C::text(REMOVED, "Removed: Cat")).check(C::focused("@Dog")),
                s("key:Tab", "Tab: the next tag's remove button").check(C::focused("@Remove")),
                s("key:shift-Tab", "Shift+Tab: the tag").check(C::focused("@Dog")),
                s("key:Right", "To the next").check(C::focused("@Kangaroo Rare")),
                s("key:Delete", "Delete removes it").check(C::text(REMOVED, "Removed: Cat, Kangaroo")).check(C::focused("@Dog")),
            ],
        ].concat());
    }

    #[test]
    fn explicit_selection_keeps_collection_order() {
        play(Story::TagGroup, vec![
            s("click:multiple", "Allow an explicit multiple selection"),
            s("click:@Kangaroo Rare", "Select the last tag first")
                .check(C::text(SELECTED, "Selected: Kangaroo")),
            s("click:@Cat", "Add the first tag while leaving the middle tag clear")
                .check(C::text(SELECTED, "Selected: Cat, Kangaroo"))
                .check(C::aria("row \"Cat\" [selected]"))
                .check(C::aria("row \"Kangaroo Rare\" [selected]"))
                .check(C::no_aria("row \"Dog\" [selected]")),
        ]);
    }

    /// RA useTagGroup: Space selects the focused tag while the arrows move
    #[test]
    fn keyboard_selection() {
        play(Story::TagGroup, [
            vec![s("click:multiple", "Several can be selected")],
            tab_in(),
            vec![
                s("key:Space", "Space selects it").check(C::text(SELECTED, "Selected: Cat")).check(C::aria("row \"Cat\" [selected]")),
                s("key:Right", "To the next").check(C::focused("@Dog")),
                s("key:Space", "Space selects it too").check(C::text(SELECTED, "Selected: Cat, Dog")),
                s("key:Right", "Moving selects nothing").check(C::focused("@Kangaroo Rare")).check(C::text(SELECTED, "Selected: Cat, Dog")),
            ],
        ].concat());
    }

    /// RA useTagGroup: presses select; Backspace on a selected tag removes
    /// the selection, a remove button only its tag
    #[test]
    fn presses_select_and_backspace_removes_the_selection() {
        play(Story::TagGroup, vec![
            s("click:multiple", "Several can be selected"),
            s("click:@Cat", "Press Cat").check(C::text(SELECTED, "Selected: Cat")),
            s("click:@Kangaroo Rare", "Press Kangaroo").check(C::text(SELECTED, "Selected: Cat, Kangaroo")),
            s("key:Backspace", "Backspace removes both").check(C::text(REMOVED, "Removed: Cat, Kangaroo")).check(C::focused("@Dog")),
            s("click:Reset the tags", "Bring them back"),
            s("click:@Cat", "Select Cat").check(C::text(SELECTED, "Selected: Cat")),
            s("key:Tab", "To its remove button").check(C::focused("@Remove")),
            s("key:Enter", "Its button removes only it").check(C::text(REMOVED, "Removed: Cat")),
        ]);
    }

    /// RA TagGroup: a press selects a tag, another unselects it
    #[test]
    fn a_press_toggles_selection() {
        play(Story::TagGroup, vec![
            s("click:multiple", "Several can be selected"),
            s("click:@Cat", "Press Cat").check(C::text(SELECTED, "Selected: Cat")).check(C::aria("row \"Cat\" [selected]")),
            s("wait:600", "A moment"),
            s("click:@Cat", "Again").check(C::text(SELECTED, "Selected: ")),
        ]);
    }

    /// RA TagGroup: focus from the keyboard shows the focus ring; from a
    /// press it does not
    #[test]
    fn the_focus_ring_shows_for_the_keyboard() {
        play(Story::TagGroup, [
            tab_in(),
            vec![
                see("Tabbed to, Cat shows its ring").check(C::painted("@Cat", ColorToken::Ring)),
                s("click:@Dog", "Press Dog").check(C::focused("@Dog")).check(C::unpainted("@Dog", ColorToken::Ring)),
            ],
        ].concat());
    }

    /// RA TagGroup: a disabled tag is exposed disabled, passed over by the
    /// arrows, and its remove button is disabled; neither removes it
    #[test]
    fn a_disabled_tag() {
        play(Story::TagGroup, [
            vec![s("click:#Arg::Disabled", "Disable Dog").check(C::aria("row \"Dog\" [disabled]")).check(C::aria("button \"Remove\" [disabled]"))],
            tab_in(),
            vec![
                s("key:Right", "Right passes over Dog").check(C::focused("@Kangaroo Rare")),
                s("click:@Dog", "A press does not focus it").check(C::unfocused("@Dog")),
            ],
        ].concat());
    }

    /// RA TagGroup: a remove button is named Remove, and removes its tag
    #[test]
    fn a_remove_button() {
        play(Story::TagGroup, vec![
            see("Each tag has a remove button").check(C::aria("button \"Remove\"")),
            s("click:@Remove", "Press the first").check(C::text(REMOVED, "Removed: Cat")).check(C::hides("@Cat")),
        ]);
    }

    /// RA TagGroup: holding the remove key removes a tag a press, focus
    /// going on to the next each time; with none left the empty state
    /// shows
    #[test]
    fn holding_the_remove_key() {
        play(Story::TagGroup, [
            tab_in(),
            vec![
                s("key:Backspace", "Backspace").check(C::focused("@Dog")),
                s("key:Backspace", "Again").check(C::focused("@Kangaroo Rare")),
                s("key:Backspace", "And again").check(C::text(REMOVED, "Removed: Cat, Dog, Kangaroo")).check(C::shows("No tags")),
            ],
        ].concat());
    }

    /// RA TagGroup: with no tags, a group saying so
    #[test]
    fn the_empty_state() {
        play(Story::TagGroup, vec![
            s("click:Nothing", "No tags").check(C::shows("No tags")).check(C::aria("group \"Tags\"")),
        ]);
    }

    /// RA TagGroup: links open on a press or Enter and are never
    /// selected; other tags still are. A tag can be named in place of
    /// what it shows, its detail read after
    #[test]
    fn links() {
        play(Story::TagGroup, vec![
            s("click:Links", "Links among the tags"),
            s("click:@Docs", "Press a link").check(C::opened("https://example.com/docs")),
            s("click:multiple", "Several can be selected"),
            see("A tag named in place of what it shows, its detail after").check(C::aria("row \"Upload status Over 25 MB\"")),
            s("click:@Upload status Over 25 MB", "Press a plain tag: it is selected").check(C::text(SELECTED, "Selected: Notes")),
            s("click:@Blog", "Press the other link").check(C::opened("https://example.com/docs https://example.com/blog")).check(C::text(SELECTED, "Selected: Notes")),
            s("key:Enter", "Enter opens it").check(C::opened("https://example.com/docs https://example.com/blog https://example.com/blog")),
        ]);
    }

    /// RA TagGroup: focus after a removal goes to the tag after, else the
    /// one before; with none that takes focus, to the grid
    #[test]
    fn focus_goes_to_the_grid_with_no_tag_to_take_it() {
        play(Story::TagGroup, [
            vec![s("click:Fruits", "Two fruits disabled")],
            tab_in().into_iter().take(1).collect(),
            vec![
                s("key:Tab", "Tab: the one that takes focus").check(C::focused("@Watermelon")),
                s("key:Backspace", "Remove it").check(C::text(REMOVED, "Removed: Watermelon")).check(C::focused("#Ids::Subject")),
                s("key:Backspace", "A disabled tag is not removed").check(C::text(REMOVED, "Removed: Watermelon")),
                s("click:@Grape", "Press a disabled one"),
                s("key:Backspace", "Still not removed").check(C::text(REMOVED, "Removed: Watermelon")),
            ],
        ].concat());
    }

    /// RA TagGroup: with no selection, a press or Enter runs the action
    #[test]
    fn an_action_on_a_press_or_enter() {
        play(Story::TagGroup, vec![
            s("click:#Arg::Actions", "Tags act"),
            s("click:@Cat", "Press Cat").check(C::text(ACTIONS, "1 actions, the last on Cat")),
            s("key:Enter", "Enter").check(C::text(ACTIONS, "2 actions, the last on Cat")),
        ]);
    }

    /// RA TagGroup: one selected, presses replacing: a double click acts,
    /// a click selects
    #[test]
    fn actions_beside_a_single_selection() {
        play(Story::TagGroup, vec![
            s("click:#Arg::Actions", "Tags act"),
            s("click:single", "One can be selected"),
            s("click:#Arg::Replace", "Presses replace"),
            s("click:@Cat", "Press Cat"),
            s("click:@Cat", "Again: a double click acts").check(C::text(ACTIONS, "1 actions, the last on Cat")),
            s("wait:600", "A moment"),
            s("click:@Dog", "Press Dog: it is selected").check(C::text(SELECTED, "Selected: Dog")).check(C::text(ACTIONS, "1 actions, the last on Cat")),
            s("wait:600", "A moment"),
            s("click:@Cat", "Double click Cat"),
            s("click:@Cat", "Its action runs; nothing stays selected").check(C::text(ACTIONS, "2 actions, the last on Cat")).check(C::text(SELECTED, "Selected: ")),
            s("key:Enter", "Enter acts").check(C::text(ACTIONS, "3 actions, the last on Cat")).check(C::text(SELECTED, "Selected: ")),
        ]);
    }

    /// RA TagGroup: several selected, presses replacing: a double click
    /// acts, a click selects
    #[test]
    fn actions_beside_a_multiple_selection() {
        play(Story::TagGroup, vec![
            s("click:#Arg::Actions", "Tags act"),
            s("click:multiple", "Several can be selected"),
            s("click:#Arg::Replace", "Presses replace"),
            s("click:@Cat", "Press Cat"),
            s("click:@Cat", "Again: a double click acts").check(C::text(ACTIONS, "1 actions, the last on Cat")).check(C::text(SELECTED, "Selected: Cat")),
            s("wait:600", "A moment"),
            s("click:@Dog", "Press Dog: it alone is selected").check(C::text(SELECTED, "Selected: Dog")).check(C::text(ACTIONS, "1 actions, the last on Cat")),
            s("wait:600", "A moment"),
            s("click:@Cat", "Double click Cat"),
            s("click:@Cat", "Its action runs; it alone is selected").check(C::text(ACTIONS, "2 actions, the last on Cat")).check(C::text(SELECTED, "Selected: Cat")),
            s("key:Enter", "Enter acts").check(C::text(ACTIONS, "3 actions, the last on Cat")).check(C::text(SELECTED, "Selected: Cat")),
        ]);
    }

    /// RA TagGroup: a press selects as it goes down
    #[test]
    fn a_press_selects_as_it_goes_down() {
        play(Story::TagGroup, vec![
            s("click:single", "One can be selected"),
            s("drag-hold:@Cat -> @Cat", "Press Cat and hold").check(C::text(SELECTED, "Selected: Cat")),
            s("release", "Let go").check(C::text(SELECTED, "Selected: Cat")),
        ]);
    }

    /// RA TagGroup: with select on release, a press selects as it lifts
    #[test]
    fn a_press_selects_as_it_lifts() {
        play(Story::TagGroup, vec![
            s("click:single", "One can be selected"),
            s("click:#Arg::OnRelease", "Select on release"),
            s("drag-hold:@Cat -> @Cat", "Press Cat and hold").check(C::text(SELECTED, "Selected: ")),
            s("release", "Let go").check(C::text(SELECTED, "Selected: Cat")),
        ]);
    }
}

mod progress {
    use super::*;

    #[test]
    fn progress_formats_value_and_custom_range() {
        play(Story::Progress, vec![
            see("A named progress bar").check(C::aria("progressbar \"Progress\"")).check(C::says("#Ids::Subject", "value text \"64%\"")),
            s("click:20–60", "Give it a custom range").check(C::says("#Ids::Subject", "range 20..60")).check(C::value("#Ids::Subject", 45.6)).check(C::says("#Ids::Subject", "value text \"64%\"")),
            s("click:#Arg::Value", "Focus the value control"),
            s("key:Home", "At the start").check(C::value("#Ids::Subject", 20.0)).check(C::says("#Ids::Subject", "value text \"0%\"")),
            s("key:End", "At the end").check(C::value("#Ids::Subject", 60.0)).check(C::says("#Ids::Subject", "value text \"100%\"")),
            s("click:#Arg::Description", "Read a custom value").check(C::says("#Ids::Subject", "value text \"60 of 60\"")),
            s("click:#Arg::Description", "Use percentage again"),
            s("click:0–0", "Empty zero range").check(C::value("#Ids::Subject", 0.0)).check(C::says("#Ids::Subject", "value text \"0%\"")),
            s("click:20–20", "Empty nonzero range").check(C::value("#Ids::Subject", 20.0)).check(C::says("#Ids::Subject", "value text \"0%\"")),
        ]);
    }

    #[test]
    fn meter_reports_a_measurement() {
        play(Story::Progress, vec![
            s("click:#Arg::Meter", "A meter measures a quantity").check(C::aria("meter \"Meter\"")).check(C::says("#Ids::Subject", "value text \"64%\"")).check(C::never_says("#Ids::Subject", "tab stop")),
            s("click:20–60", "Custom range").check(C::says("#Ids::Subject", "range 20..60")).check(C::value("#Ids::Subject", 45.6)),
            s("click:0–0", "Empty range").check(C::value("#Ids::Subject", 0.0)).check(C::says("#Ids::Subject", "value text \"0%\"")),
        ]);
    }

    /// Value
    #[test]
    fn value() {
        play(Story::Progress, [
            vec![
                see("Done as far as 64%").check(C::shows("64%")),
                s("click:#Arg::Value", "Take the value's slider"),
                s("key:End", "Finish it").check(C::shows("100%")),
                s("key:Home", "Start over").check(C::shows("0%")),
            ],
            code_says(&["let done = cx.input(0.0);", "cx[done]).label(\"Progress\")"]),
        ].concat());
    }

    /// Variant
    #[test]
    fn variant() {
        play(Story::Progress, [
            vec![
                s("click:Success", "Done well").check(C::selected("Success")),
                s("click:Danger", "Running out").check(C::selected("Danger")).check(C::shows("64%")),
            ],
            code_says(&[".variant(ProgressVariant::Danger)"]),
        ].concat());
    }
}

mod spinner {
    use super::*;

    /// Variant
    #[test]
    fn variant() {
        play(Story::Spinner, [
            vec![
                see("A busy arc, read as loading").check(C::shows("@Loading")),
                s("click:Braille", "Text frames").check(C::selected("Braille")),
                s("click:Dots", "Three dots").check(C::selected("Dots")).check(C::shows("@Loading")),
            ],
            code_says(&["SpinnerVariant::Dots"]),
        ].concat());
    }

    /// Braille counter
    #[test]
    fn braille_counter() {
        play(Story::Spinner, [
            vec![s("click:Braille counter", "A braille cell counting through its patterns").check(C::selected("Braille counter")).check(C::shows("@Loading"))],
            code_says(&["SpinnerVariant::BrailleCounter"]),
        ].concat());
    }

    /// Pause
    #[test]
    fn pause() {
        play(Story::Spinner, [
            vec![s("click:#Arg::Paused", "Hold it still").check(C::checked("#Arg::Paused", true))],
            code_says(&[".paused(|_| true)"]),
        ].concat());
    }
}

mod alert {
    use super::*;

    /// Variant
    #[test]
    fn variant() {
        play(Story::Alert, vec![
            see("The alert shows its title").check(C::shows("Heads up")),
            s("click:Error", "Make it an error").check(C::selected("Error")),
            s("click:Success", "Then a success").check(C::selected("Success")),
        ]);
    }

    /// Edit the title
    #[test]
    fn edit_the_title() {
        play(Story::Alert, vec![
            s("click:#Arg::Title", "Put the caret in the title"),
            s("key:End", "Go to its end"),
            s("type:!", "Type more").check(C::shows("Heads up!")),
            s("key:Backspace", "Delete it again").check(C::shows("Heads up")),
        ]);
    }

    /// Close
    #[test]
    fn close() {
        play(Story::Alert, vec![
            s("click:#Arg::Dismissible", "Let it be closed").check(C::shows("@Dismiss")),
            s("click:@Dismiss", "Close it").check(C::hides("@Dismiss")),
        ]);
    }

    /// Neutral, without its icon
    #[test]
    fn neutral_without_its_icon() {
        play(Story::Alert, [
            vec![
                s("click:Neutral", "A plain note").check(C::selected("Neutral")),
                s("click:#Arg::Icon", "Drop its icon"),
            ],
            code_says(&["AlertVariant::Neutral", ".no_icon()"]),
        ].concat());
    }
}

mod avatar {
    use super::*;

    /// Initials
    #[test]
    fn initials() {
        play(Story::Avatar, vec![
            see("Initials from the name").check(C::text("#Ids::Subject", "AL")),
            s("click:#Arg::Name", "Put the caret in the name"),
            s("key:End", "Go to its end"),
            s("key:shift-Home", "Select all of it"),
            s("type:Grace Hopper", "Type a new name").check(C::text("#Ids::Subject", "GH")),
            s("key:Backspace", "Delete a letter: the initials stay").check(C::text("#Ids::Subject", "GH")),
        ]);
    }

    /// Size
    #[test]
    fn size() {
        play(Story::Avatar, vec![
            s("click:Large", "Make it large").check(C::selected("Large")),
            s("click:Small", "Then small").check(C::selected("Small")),
        ]);
    }
}

mod kbd {
    use super::*;

    /// Edit the keys
    #[test]
    fn edit_the_keys() {
        play(Story::Kbd, vec![
            see("The keys of the shortcut").check(C::contains("#Ids::Subject", "P")),
            s("click:#Arg::Keys", "Put the caret in the keys"),
            s("key:End", "Go to their end"),
            s("key:Backspace", "Take off the last key"),
            s("type:k", "Type another").check(C::contains("#Ids::Subject", "K")),
            s("click:#Ids::CodeTab", "Open the code").check(C::contains("#Ids::CodeBlock", "Kbd::new(Text::data(shortcut!(\"mod-shift-k\").symbols()))")),
            s("click:#Ids::ControlsTab", "Back to the controls"),
            s("click:#Arg::Keys", "Put the caret in the keys"),
            s("key:End", "Go to their end"),
            s("type:-zq", "What is no shortcut shows as it is").check(C::contains("#Ids::Subject", "mod-shift-k-zq")),
            s("click:#Ids::CodeTab", "Open the code").check(C::contains("#Ids::CodeBlock", "Kbd::new(Text::data(\"mod-shift-k-zq\"))")),
        ]);
    }

    /// Keys one by one
    #[test]
    fn keys_one_by_one() {
        play(Story::Kbd, [
            vec![s("click:#Arg::Combo", "A cap for each key").check(C::checked("#Arg::Combo", true)).check(C::contains("#Ids::Subject", "P"))],
            code_says(&["Kbd::combo(", ".caps().into_iter().map(Text::data))"]),
        ].concat());
    }
}

mod typography {
    use super::*;

    /// Kind and tone
    #[test]
    fn kind_and_tone() {
        play(Story::Typography, [
            vec![
                see("A section's heading").check(C::shows("The quick brown fox jumps over the lazy dog")),
                s("click:H1", "Make it the page's title").check(C::selected("H1")),
                s("click:Danger", "In the danger tone").check(C::selected("Danger")).check(C::painted("#Ids::Subject", ColorToken::Danger)),
                s("click:Quote", "Set it as a quote").check(C::selected("Quote")),
            ],
            code_says(&["Typography::blockquote(", ".danger()"]),
        ].concat());
    }

    /// Muted and accent tones
    #[test]
    fn muted_and_accent_tones() {
        play(Story::Typography, vec![
            see("In the text's own color").check(C::unpainted("#Ids::Subject", ColorToken::MutedForeground)),
            s("click:Muted", "In the muted tone").check(C::painted("#Ids::Subject", ColorToken::MutedForeground)),
            s("click:Accent", "In the accent tone").check(C::painted("#Ids::Subject", ColorToken::LinkForeground)).check(C::unpainted("#Ids::Subject", ColorToken::MutedForeground)),
        ]);
    }

    /// Edit the text
    #[test]
    fn edit_the_text() {
        play(Story::Typography, vec![
            s("click:#Arg::Text", "Put the caret in the text"),
            s("key:End", "Go to its end"),
            s("type:!", "Type more").check(C::shows("The quick brown fox jumps over the lazy dog!")),
            s("key:Backspace", "Delete it again").check(C::shows("The quick brown fox jumps over the lazy dog")),
        ]);
    }

    /// Code, in bold
    #[test]
    fn code_in_bold() {
        play(Story::Typography, [
            vec![
                s("click:Inline code", "Set it as code").check(C::selected("Inline code")),
                s("click:#Arg::Bold", "In bold").check(C::checked("#Arg::Bold", true)),
            ],
            code_says(&["Typography::code(", ".bold()"]),
        ].concat());
    }
}

mod toast {
    use super::*;

    const SECOND_TOAST: &str = "#Ids::Stage / Part::Toaster / ToastId::Auto(2)";
    const THIRD_TOAST: &str = "#Ids::Stage / Part::Toaster / ToastId::Auto(3)";
    const CLOSE_FIRST: &str = "#Ids::Stage / Part::Toaster / ToastId::Auto(1) / Part::Close";
    const CLOSE_SECOND: &str = "#Ids::Stage / Part::Toaster / ToastId::Auto(2) / Part::Close";

    #[test]
    fn closing_a_toast_by_pointer_restores_the_original_focus() {
        play(Story::Toast, vec![
            s("click:@Show toast", "Show the first toast"),
            s("click:@Show toast", "Show a second toast").check(C::shows(SECOND_TOAST)),
            s("click:#Ids::Stage / Part::Toaster / ToastId::Auto(1) / Part::Close", "Close one by pointer")
                .check(C::hides(FIRST_TOAST)).check(C::shows(SECOND_TOAST))
                .check(C::focused("@Show toast")).check(C::ring("@Show toast", false)),
            s("click:#Ids::Stage / Part::Toaster / ToastId::Auto(2) / Part::Close", "Close the remaining toast by pointer")
                .check(C::hides(SECOND_TOAST)).check(C::focused("@Show toast")),
        ]);
    }

    #[test]
    fn closing_the_focused_toast_moves_focus_to_the_other_visible_toast() {
        for (first, closed, remaining) in [(true, FIRST_TOAST, SECOND_TOAST), (false, SECOND_TOAST, FIRST_TOAST)] {
            let mut steps = vec![
                s("click:@Show toast", "Show the first toast"),
                s("key:Enter", "Show a second toast from the same control"),
                s("key:shift-F6", "Focus the notifications region").check(C::focused("@Notifications")),
                s("key:Tab", "Reach the first toast's action"),
                s("key:Tab", "Reach its close button").check(C::focused(CLOSE_FIRST)),
            ];
            if !first { steps.extend([
                s("key:Tab", "Reach the second toast's action"),
                s("key:Tab", "Reach its close button").check(C::focused(CLOSE_SECOND)),
            ]); }
            steps.extend([
                s("key:Enter", "Close the focused toast and focus the remaining alert dialog")
                    .check(C::hides(closed)).check(C::focused(remaining)),
                s("key:Tab", "Tab reaches its action"),
                s("key:Tab", "Tab reaches its close button").check(C::focused(if first { CLOSE_SECOND } else { CLOSE_FIRST })),
                s("key:Enter", "Closing the last toast returns focus").check(C::hides(remaining)).check(C::focused("@Show toast")),
            ]);
            play(Story::Toast, steps);
        }
    }

    #[test]
    fn a_queue_with_one_visible_toast_focuses_the_revealed_toast() {
        play(Story::Toast, vec![
            s("click:#Arg::Multiple", "Show one toast at a time"),
            s("click:#Arg::NewestFirst", "Show the most recent toast first"),
            s("click:@Show toast", "Show the older toast").check(C::shows(FIRST_TOAST)),
            s("click:@Show archived notice", "Show the newer toast in its place")
                .check(C::hides(FIRST_TOAST)).check(C::aria("alertdialog \"Archived\"")),
            s("key:shift-F6", "Focus the notifications region"),
            s("key:Tab", "The newer toast has one close button").check(C::focused(CLOSE_SECOND)),
            s("key:Enter", "Close it and focus the toast that returns to view")
                .check(C::hides(SECOND_TOAST)).check(C::focused(FIRST_TOAST)),
            s("key:Tab", "Reach the revealed toast's action"),
            s("key:Tab", "Reach its close button").check(C::focused(CLOSE_FIRST)),
            s("key:Enter", "Close the last toast and restore focus")
                .check(C::hides(FIRST_TOAST)).check(C::focused("@Show archived notice")),
        ]);
    }

    #[test]
    fn a_toast_that_returns_to_view_restarts_its_timer() {
        play(Story::Toast, vec![
            s("click:#Arg::Multiple", "Show one toast at a time"),
            s("click:#Arg::NewestFirst", "Let a newer toast replace it in view"),
            s("click:@Show toast", "Start the first toast's five-second timeout").check(C::shows(FIRST_TOAST)),
            s("wait:3000", "Use part of the original timeout"),
            s("click:@Show archived notice", "A new toast hides the original").check(C::hides(FIRST_TOAST)).check(C::shows(SECOND_TOAST)),
            s("click:@Dismiss archived notice", "Remove the replacement without moving the pointer into the toast region").check(C::shows(FIRST_TOAST)),
            s("wait:3000", "The original toast is still visible after its previous deadline").check(C::shows(FIRST_TOAST)),
            s("wait:3000", "The new timeout now expires").check(C::hides(FIRST_TOAST)),
        ]);
    }

    #[test]
    fn a_middle_toast_can_time_out_without_removing_either_neighbor() {
        play(Story::Toast, vec![
            s("click:#Arg::NewestFirst", "Show newer toasts first"),
            s("click:@Show persistent notice", "Add a first toast with no timeout").check(C::shows(FIRST_TOAST)),
            s("click:@Show archived notice", "Add a second toast with a timeout").check(C::shows(SECOND_TOAST)),
            s("click:@Show persistent notice", "Add a third toast with no timeout")
                .check(C::shows(FIRST_TOAST)).check(C::shows(SECOND_TOAST)).check(C::shows(THIRD_TOAST)),
            s("wait:500", "All three remain before the second toast's deadline")
                .check(C::shows(FIRST_TOAST)).check(C::shows(SECOND_TOAST)).check(C::shows(THIRD_TOAST)),
            s("wait:6000", "Only the middle toast times out")
                .check(C::shows(FIRST_TOAST)).check(C::hides(SECOND_TOAST)).check(C::shows(THIRD_TOAST)),
            s("click:#Ids::Stage / Part::Toaster / ToastId::Auto(3) / Part::Close", "Close the newest toast and keep the oldest")
                .check(C::shows(FIRST_TOAST)).check(C::hides(SECOND_TOAST)).check(C::hides(THIRD_TOAST)),
        ]);
    }

    #[test]
    fn removing_a_queued_toast_leaves_the_others_in_order() {
        play(Story::Toast, vec![
            s("click:#Arg::Multiple", "Show one toast at a time"),
            s("click:#Arg::NewestFirst", "Show the newest toast ahead of the waiting ones"),
            s("click:@Show persistent notice", "Add a first toast").check(C::shows(FIRST_TOAST)),
            s("click:@Show archived notice", "Add a second toast").check(C::hides(FIRST_TOAST)).check(C::shows(SECOND_TOAST)),
            s("click:@Show persistent notice", "Add a third toast")
                .check(C::hides(FIRST_TOAST)).check(C::hides(SECOND_TOAST)).check(C::shows(THIRD_TOAST)),
            s("click:@Dismiss archived notice", "Remove the second toast while it is queued").check(C::shows(THIRD_TOAST)),
            s("click:#Ids::Stage / Part::Toaster / ToastId::Auto(3) / Part::Close", "Closing the newest reveals the first toast")
                .check(C::shows(FIRST_TOAST)).check(C::hides(SECOND_TOAST)).check(C::hides(THIRD_TOAST)),
        ]);
    }

    #[test]
    fn closing_the_last_focused_toast_does_not_pause_the_next_timer() {
        play(Story::Toast, vec![
            s("click:#Arg::NewestFirst", "Show the persistent and timed notice controls"),
            s("click:@Show persistent notice", "Show a toast that stays open until dismissed").check(C::shows(FIRST_TOAST)),
            s("key:shift-F6", "Focus notifications"),
            s("key:Tab", "Focus the persistent notice's close button").check(C::focused(CLOSE_FIRST)),
            s("key:Enter", "Close the last focused toast").check(C::hides(FIRST_TOAST)),
            s("click:@Show archived notice", "Show a new timed toast").check(C::shows(SECOND_TOAST)),
            s("wait:6500", "The new toast times out normally").check(C::hides(SECOND_TOAST)),
        ]);
    }

    #[test]
    fn single_visible_toast_queue() {
        const SECOND: &str = "#Ids::Stage / Part::Toaster / ToastId::Auto(2)";
        const THIRD: &str = "#Ids::Stage / Part::Toaster / ToastId::Auto(3)";
        play(Story::Toast, vec![
            s("click:#Arg::Multiple", "Only one toast at a time"),
            s("click:Show toast", "First toast").check(C::shows(FIRST_TOAST)).check(C::aria("region \"Notifications\"")).check(C::aria("alertdialog \"Moved to trash\"")),
            s("click:Show toast", "Queue the second").check(C::shows(FIRST_TOAST)).check(C::hides(SECOND)),
            s("click:Show toast", "Queue the third").check(C::shows(FIRST_TOAST)).check(C::hides(THIRD)),
            s("click:#Ids::Stage / Part::Toaster / ToastId::Auto(1) / Part::Close", "Dismiss first").check(C::hides(FIRST_TOAST)).check(C::shows(SECOND)).check(C::hides(THIRD)),
            s("click:#Ids::Stage / Part::Toaster / ToastId::Auto(2) / Part::Close", "Dismiss second").check(C::hides(SECOND)).check(C::shows(THIRD)),
        ]);
    }


    #[test]
    fn accessible_toast_region_and_title() {
        play(Story::Toast, vec![
            s("click:#Arg::Label", "Use a custom region name"),
            s("click:#Arg::Title", "Give the notification a title"),
            s("click:Show toast", "Announce the new toast").check(C::aria("region \"Activity\"")).check(C::aria("alertdialog \"Notifications\"")).check(C::described("Notifications", "Moved to trash")).check(C::aria("button \"Close\"")),
            s("key:shift-F6", "Navigate to notifications").check(C::focused("@Activity")),
            s("key:Tab", "Enter the toast").check(C::focused("@Undo")),
            s("wait:7000", "Keyboard focus pauses its timeout").check(C::shows(FIRST_TOAST)),
            s("key:Tab", "Go to the close button").check(C::focused("#Ids::Stage / Part::Toaster / ToastId::Auto(1) / Part::Close")),
            s("key:Enter", "Dismiss the focused toast").check(C::hides(FIRST_TOAST)).check(C::focused("@Show toast")),
        ]);
    }

    /// Show and undo
    #[test]
    fn show_and_undo() {
        play(Story::Toast, vec![
            s("click:Show toast", "Show a toast").check(C::shows("Moved to trash")),
            s("click:Undo", "Undo from it").check(C::text("#Ids::Subject", "Undone: 1")).check(C::hides("Moved to trash")),
        ]);
    }

    /// Corner
    #[test]
    fn corner() {
        play(Story::Toast, [
            vec![
                s("click:Show toast", "At the bottom right first").check(C::near(FIRST_TOAST, Side::Bottom)).check(C::near(FIRST_TOAST, Side::Right)),
                s("click:Top left", "Show toasts at the top left").check(C::selected("Top left")),
                s("click:Show toast", "Show one there").check(C::near(FIRST_TOAST, Side::Top)).check(C::near(FIRST_TOAST, Side::Left)),
            ],
            code_says(&["ToastPosition::TopLeft"]),
        ].concat());
    }

    /// Other corners
    #[test]
    fn other_corners() {
        play(Story::Toast, [
            vec![
                s("click:Bottom left", "At the bottom left").check(C::selected("Bottom left")),
                s("click:Show toast", "Show one there").check(C::near(FIRST_TOAST, Side::Bottom)).check(C::near(FIRST_TOAST, Side::Left)),
                s("click:Top right", "At the top right").check(C::selected("Top right")),
                s("click:Show toast", "Show one there").check(C::near(FIRST_TOAST, Side::Top)).check(C::near(FIRST_TOAST, Side::Right)),
            ],
            code_says(&["ToastPosition::TopRight"]),
        ].concat());
    }

    /// Without its icon
    #[test]
    fn without_its_icon() {
        play(Story::Toast, [
            vec![
                s("click:Show toast", "With its icon, in the success color").check(C::painted(FIRST_TOAST, ColorToken::Success)),
                s("click:#Arg::Icon", "No icon").check(C::checked("#Arg::Icon", false)),
                s("click:Show toast", "Show one without").check(C::unpainted("#Ids::Stage / Part::Toaster / ToastId::Auto(2)", ColorToken::Success)),
            ],
            code_says(&[".no_icon()"]),
        ].concat());
    }

    /// Without its button
    #[test]
    fn without_its_button() {
        play(Story::Toast, vec![
            s("click:#Arg::Action", "No undo button").check(C::checked("#Arg::Action", false)),
            s("click:Show toast", "Show a toast").check(C::shows("Moved to trash")).check(C::hides("Undo")),
        ]);
    }
}

mod live_announcer {
    use super::*;

    #[test]
    fn clearing_one_live_log_keeps_the_other_priority() {
        for (clear, polite, assertive) in [
            ("click:@Clear assertive announcements",
                "- log \"Polite announcements\":\n  - /children: equal\n  - text: Draft saved",
                "- log \"Assertive announcements\":\n  - /children: equal"),
            ("click:@Clear polite announcements",
                "- log \"Polite announcements\":\n  - /children: equal",
                "- log \"Assertive announcements\":\n  - /children: equal\n  - text: Connection lost"),
        ] {
            play(Story::LiveAnnouncer, vec![
                see("Both live logs are ready")
                    .check(C::aria("log \"Assertive announcements\""))
                    .check(C::aria("log \"Polite announcements\"")),
                s("click:@Announce both messages", "Add one message to each log")
                    .check(C::announced("Connection lost")).check(C::announced("Draft saved"))
                    .check(C::shows("Connection lost")).check(C::shows("Draft saved"))
                    .check(C::aria_tree("- log \"Assertive announcements\":\n  - /children: equal\n  - text: Connection lost"))
                    .check(C::aria_tree("- log \"Polite announcements\":\n  - /children: equal\n  - text: Draft saved")),
                s(clear, "Clear one priority")
                    .check(C::aria_tree(polite)).check(C::aria_tree(assertive)),
            ]);
        }
    }
}

mod table {
    use super::*;

    fn enter_fruit_table(sample: &'static str) -> Vec<Step> {
        vec![s(sample, "Show the fruit inventory"),
            s("click:@Before the inventory", "Start before the table"),
            s("key:Tab", "Tab to the inventory").check(C::focused("#Ids::Group"))]
    }

    fn enter_invoice_table(sample: &'static str) -> Vec<Step> {
        vec![s(sample, "Show the invoice table"),
            s("click:@Before the inventory", "Start before the table"),
            s("key:Tab", "Tab to the invoices").check(C::focused("#Ids::Group"))]
    }

    fn navigate_invoice_rows(rows: &[&'static str]) -> Vec<Step> {
        let mut steps = vec![see("Tab enters the first data row").check(C::active(rows[0]))];
        steps.extend(rows[1..].iter().map(|&name| s("key:Down", "Move down one row").check(C::active(name))));
        steps.push(s("key:Down", "Stop at the footer").check(C::active("Total"))
            .check(C::entirely_visible_in("@Total", "#Ids::Group")).check(C::outline("@Total", true)));
        steps.extend(rows[..rows.len() - 1].iter().rev().map(|&name| s("key:Up", "Move up one row").check(C::active(name))));
        steps.push(see("The first row is revealed again and the footer loses its focus ring")
            .check(C::visible_in(rows[0], "#Ids::Group")).check(C::outline("@Total", false)));
        steps
    }

    #[test]
    fn table_footer_has_its_own_rowgroup_and_participates_in_navigation() {
        let structure = r#"- table "Invoices":
  - /children: equal
  - rowgroup:
    - /children: equal
    - row:
      - columnheader "Title"
      - columnheader "Status"
      - columnheader "Payment Method"
      - columnheader "Price"
  - rowgroup:
    - /children: equal
    - row "Website Design"
    - row "Logo Creation"
    - row "SEO Optimization"
    - row "Social Media Setup"
    - row "Content Writing"
    - row "App Development"
    - row "Maintenance Plan"
  - rowgroup "Invoice totals":
    - /children: equal
    - row "Total":
      - rowheader "Total"
      - cell "$8,600""#;
        play(Story::Table, [
            enter_invoice_table("click:Invoice totals"),
            vec![see("The eight data and footer rows belong to their own groups")
                .check(C::aria_tree(structure)).check(C::structure("$8,600", "column 4"))],
            navigate_invoice_rows(&["Website Design", "Logo Creation", "SEO Optimization", "Social Media Setup",
                "Content Writing", "App Development", "Maintenance Plan", "Total"]),
        ].concat());
    }

    #[test]
    fn table_multiple_bodies_keep_their_rows_and_keyboard_order() {
        let structure = r#"- table "Invoices":
  - /children: equal
  - rowgroup:
    - /children: equal
    - row:
      - columnheader "Title"
      - columnheader "Payment Method"
      - columnheader "Price"
  - rowgroup "Overdue":
    - /children: equal
    - row "Overdue":
      - /children: equal
      - rowheader "Overdue"
    - row "SEO Optimization"
    - row "Maintenance Plan"
  - rowgroup "Pending":
    - /children: equal
    - row "Pending":
      - /children: equal
      - rowheader "Pending"
    - row "Logo Creation"
    - row "Content Writing"
  - rowgroup "Paid":
    - /children: equal
    - row "Paid":
      - /children: equal
      - rowheader "Paid"
    - row "Website Design"
    - row "Social Media Setup"
    - row "App Development"
  - rowgroup "Invoice totals":
    - /children: equal
    - row "Total":
      - rowheader "Total"
      - cell "$8,600""#;
        play(Story::Table, [
            enter_invoice_table("click:Grouped invoices"),
            vec![see("The three bodies retain their respective three, three and four rows")
                .check(C::aria_tree(structure)).check(C::structure("$8,600", "column 3"))],
            navigate_invoice_rows(&["Overdue", "SEO Optimization", "Maintenance Plan", "Pending", "Logo Creation",
                "Content Writing", "Paid", "Website Design", "Social Media Setup", "App Development", "Total"]),
        ].concat());
    }

    #[test]
    fn keyboard_focus_draws_a_ring_on_the_current_table_part() {
        play(Story::Table, [
            enter_fruit_table("click:Fruit inventory"),
            vec![
                see("Keyboard entry focuses the first row").check(C::active("Apple row"))
                    .check(C::outline("@Apple row", true)).check(C::outline("@Apple", false)),
                s("key:Right", "Enter the first cell").check(C::active("Apple"))
                    .check(C::outline("@Apple", true)).check(C::outline("@Apple row", false)),
                s("key:Up", "Move to its column heading").check(C::active("Fruit"))
                    .check(C::outline("@Fruit", true)).check(C::outline("@Apple", false)),
                s("click:@Apple", "Focus the body cell with the pointer").check(C::active("Apple"))
                    .check(C::outline("@Apple", false)).check(C::outline("@Fruit", false)),
            ],
        ].concat());
    }

    #[test]
    fn removing_the_focused_row_keeps_the_column_at_the_same_position() {
        play(Story::Table, vec![
            s("click:Remove the focused row", "Show a table where Apricot can be removed"),
            s("click:@Remove Apricot after a delay", "Schedule removal without clicking a cell"),
            s("key:Tab", "Focus the first row").check(C::active("Apple row")),
            s("key:Down", "Move to Apricot").check(C::active("Apricot row")),
            s("key:Right", "Enter its first cell").check(C::active("Apricot")),
            s("key:Right", "Move to the inventory cell").check(C::active("Two boxes")),
            s("wait:2800", "Avocado replaces Apricot in its position").check(C::hides("@Apricot row"))
                .check(C::focused("#Ids::Group")).check(C::active("Three boxes"))
                .check(C::structure("Avocado row", "row 3")),
        ]);
    }

    #[test]
    fn table_typeahead_wraps_between_matching_rows() {
        play(Story::Table, [
            enter_fruit_table("click:Fruit inventory"),
            vec![
                see("Start on Apple").check(C::active("Apple row")),
                s("key:a", "First repeated letter finds Apricot").check(C::active("Apricot row")),
                s("key:a", "The same letter finds Avocado").check(C::active("Avocado row")),
                s("key:a", "Wrap to Apple").check(C::active("Apple row")),
                s("wait:1100", "Let the typeahead reset"),
                s("key:a", "The next search still starts after Apple").check(C::active("Apricot row")),
                s("key:v", "Extend the search to find Avocado").check(C::active("Avocado row")),
                s("wait:1100", "Start a new search"),
                s("key:a", "Wrap past the last matching row").check(C::active("Apple row")),
                s("key:p", "The longer prefix still finds a row above the old focus").check(C::active("Apple row")),
                s("key:p", "Only Apple matches app").check(C::active("Apple row")),
                s("wait:1100", "Clear the search"),
                s("key:z", "A missing match leaves focus alone").check(C::active("Apple row")),
                s("wait:1100", "Clear the failed search"),
                s("key:b", "A single match finds Banana").check(C::active("Banana row")),
                s("key:b", "Find the same row when it is the only match").check(C::active("Banana row")),
            ],
        ].concat());
    }

    #[test]
    fn table_typeahead_keeps_the_current_column_when_it_wraps() {
        play(Story::Table, [
            enter_fruit_table("click:Fruit inventory"),
            vec![
                s("key:Right", "Enter Apple's name cell").check(C::active("Apple")),
                s("key:a", "Another matching name cell").check(C::active("Apricot")),
                s("key:a", "Another matching name cell").check(C::active("Avocado")),
                s("key:a", "Wrap to Apple's name cell").check(C::active("Apple")),
                s("click:#Arg::CellFocus", "Use cell-only keyboard focus"),
                s("click:@Before the inventory", "Start outside the table"),
                s("key:Tab", "The first cell takes focus").check(C::active("Apple")),
                s("key:a", "Cell-only navigation goes to Apricot's name").check(C::active("Apricot")),
                s("key:a", "The next matching name is Avocado").check(C::active("Avocado")),
                s("key:a", "Cell-only navigation wraps to Apple's name").check(C::active("Apple")),
                s("key:Right", "Move to the inventory column").check(C::active("One box")),
                s("key:a", "Search moves to Apricot without leaving the column").check(C::active("Two boxes")),
                s("key:a", "Keep the inventory column on Avocado").check(C::active("Three boxes")),
                s("key:a", "Wrap without leaving the inventory column").check(C::active("One box")),
            ],
        ].concat());
    }

    #[test]
    fn a_tables_search_text_overrides_its_visible_cell_prefix() {
        play(Story::Table, [
            enter_fruit_table("click:Search by fruit name"),
            vec![
                see("Cells have a prefix absent from their search text")
                    .check(C::shows("Fruit: Apricot")).check(C::active("Apple row")),
                s("key:a", "Find Apricot even though its visible text starts with Fruit").check(C::active("Apricot row")),
                s("key:v", "Continue the same search to find Avocado").check(C::active("Avocado row")),
            ],
        ].concat());
    }

    #[test]
    fn escape_can_close_a_dialog_when_its_table_selection_cannot_be_cleared() {
        play(Story::Table, vec![
            s("click:Required selection in a dialog", "Show the dialog example"),
            s("click:@Open the fruit chooser", "Open a dialog containing a required table selection")
                .check(C::selected("Apple row")),
            s("key:Tab", "Enter the table").check(C::focused("#Ids::Group")).check(C::active("Apple row")),
            s("key:Escape", "Escape reaches and closes the dialog").check(C::hides("@Choose a fruit"))
                .check(C::focused("@Open the fruit chooser")),
        ]);
    }

    fn enter_loading_table() -> Vec<Step> {
        let mut steps = enter_fruit_table("click:Loading more rows");
        steps.push(see("The loader is an announced row, not a selectable item")
            .check(C::aria("row \"Loading more…\"")).check(C::aria("rowheader \"Loading more…\""))
            .check(C::aria("progressbar \"Loading\"")).check(C::structure("Loading more…", "spans 3 columns")));
        steps
    }

    #[test]
    fn the_table_exposes_a_spanning_loading_row_and_spinner() {
        play(Story::Table, [
            enter_loading_table(),
            vec![
                s("click:@Finish loading", "Stop loading more rows")
                    .check(C::hides("@Loading more…")).check(C::hides("@Loading"))
                    .check(C::shows("@Banana row")),
            ],
        ].concat());
    }

    #[test]
    fn table_navigation_skips_the_loading_row_in_every_direction() {
        play(Story::Table, [
            enter_loading_table(),
            vec![
                see("The first data row takes focus").check(C::active("Apple row")),
                s("key:Down", "Move to Apricot").check(C::active("Apricot row")),
                s("key:Down", "Move to Avocado").check(C::active("Avocado row")),
                s("key:Down", "Move to Banana").check(C::active("Banana row")),
                s("key:Down", "Down cannot reach the spinner").check(C::active("Banana row")),
                s("key:Up", "Up starts from Banana, not the loader").check(C::active("Avocado row")),
                s("key:Home", "Go back to the first row").check(C::active("Apple row")),
                s("key:End", "End stops at the last data row").check(C::active("Banana row")),
                s("key:Up", "Up again goes to the preceding row").check(C::active("Avocado row")),
                s("key:Home", "Go back to the first row").check(C::active("Apple row")),
                s("key:PageDown", "Paging down also stops at Banana").check(C::active("Banana row")),
                s("key:Up", "Up follows the same row order").check(C::active("Avocado row")),
                s("key:Right", "Enter the name cell").check(C::active("Avocado")),
                s("key:Up", "Move to the same cell on the preceding row").check(C::active("Apricot")),
                s("key:PageDown", "Paging a cell reaches the last data cell in that column").check(C::active("Banana")),
            ],
        ].concat());
    }

    #[test]
    fn an_empty_loading_table_disables_selection_and_waits_to_show_its_empty_message() {
        play(Story::Table, vec![
            s("click:Loading more rows", "Show the loader and populated table"),
            s("click:#Arg::Empty", "Remove all data rows while loading")
                .check(C::says("Select all rows", "disabled"))
                .check(C::aria("progressbar \"Loading\"")).check(C::hides("No fruit in stock")),
            s("click:@Before the inventory", "Start before the empty table"),
            s("key:Tab", "The table, not one of its headers, takes focus")
                .check(C::focused("#Ids::Group")).check(C::active("Fruit inventory")),
            s("key:Down", "Down cannot focus a placeholder or header").check(C::active("Fruit inventory")),
            s("key:Up", "Up cannot focus a header either").check(C::active("Fruit inventory")),
            s("click:@Finish loading", "Finish without any data rows")
                .check(C::hides("@Loading")).check(C::shows("No fruit in stock")),
        ]);
    }

    #[test]
    fn selecting_every_table_row_excludes_the_loader() {
        play(Story::Table, [
            enter_loading_table(),
            vec![
                s("click:@Select all rows", "Select the data rows")
                    .check(C::text("#Ids::Count", "4 checked"))
                    .check(C::selected("Apple row")).check(C::selected("Banana row"))
                    .check(C::no_aria("row \"Loading more…\" [selected]")),
                s("click:@Apricot row", "Turn one row's checkbox off while loading")
                    .check(C::text("#Ids::Count", "3 checked"))
                    .check(C::checked("Apricot row", false))
                    .check(C::selected("Avocado row"))
                    .check(C::no_aria("row \"Loading more…\" [selected]")),
            ],
        ].concat());
    }

    #[test]
    fn an_asynchronous_page_updates_table_indices_without_numbering_the_loader() {
        play(Story::Table, vec![
            s("click:Load a page of fruit after a delay", "An empty table loading its first page")
                .check(C::aria("progressbar \"Loading\"")).check(C::hides("@Apple row"))
                ,
            s("click:@Load fruit", "Start loading the page"),
            s("wait:1100", "The page replaces the spinner with indexed rows")
                .check(C::structure("Apple row", "row 2")).check(C::structure("Apricot row", "row 3"))
                .check(C::structure("Avocado row", "row 4")).check(C::structure("Banana row", "row 5"))
                .check(C::hides("@Loading")),
            s("click:@Load another page", "Show the loader after the populated page")
                .check(C::structure("Apple row", "row 2")).check(C::structure("Apricot row", "row 3"))
                .check(C::structure("Avocado row", "row 4")).check(C::structure("Banana row", "row 5"))
                .check(C::aria("progressbar \"Loading\"")),
        ]);
    }

    #[test]
    fn shift_clicking_row_checkboxes_extends_from_the_same_anchor() {
        play(Story::Table, [
            enter_fruit_table("click:Loading more rows"),
            vec![
                s("click:@Finish loading", "Show the data without a loader"),
                s("click:@Apple row", "Check Apple using its own checkbox")
                    .check(C::checked("Apple row", true)).check(C::text("#Ids::Count", "1 checked")),
                s("shift-click:@Avocado row", "Extend to Avocado's checkbox")
                    .check(C::checked("Apple row", true)).check(C::checked("Apricot row", true))
                    .check(C::checked("Avocado row", true)).check(C::checked("Banana row", false))
                    .check(C::text("#Ids::Count", "3 checked")),
                s("shift-click:@Apricot row", "Shorten the run to Apricot without changing its anchor")
                    .check(C::checked("Apple row", true)).check(C::checked("Apricot row", true))
                    .check(C::checked("Avocado row", false)).check(C::text("#Ids::Count", "2 checked")),
                s("click:@Avocado row", "A plain click toggles only Avocado")
                    .check(C::checked("Avocado row", true)).check(C::text("#Ids::Count", "3 checked")),
            ],
        ].concat());
    }

    const PROJECT_URL: &str = "https://example.com/project";

    #[test]
    fn table_row_links_navigate_without_selection() {
        for keyboard in [false, true] {
            let mut steps = vec![
                s("click:Row links", "Show a table with link activation and no selection")
                    .check(C::aria("row \"Project files row\"")).check(C::href("Project files row", PROJECT_URL))
                    .check(C::never_says("Project files row", "selection state")),
            ];
            if keyboard {
                steps.push(s("click:Before the linked files", "Start before the table"));
                steps.push(s("key:Tab", "Enter the table").check(C::active("Project files row")));
                steps.push(s("key:Enter", "Follow the first row's link"));
            } else {
                steps.push(s("click:Project files", "Follow the first row's link"));
            }
            steps.push(see("Exactly one navigation occurred").check(C::opened_exactly(PROJECT_URL)));
            play(Story::Table, steps);
        }
    }

    #[test]
    fn table_row_links_separate_activation_from_toggle_selection() {
        for (mode, selected) in [
            ("a11y-activate:@Toggle one linked row", "Toggle one linked row"),
            ("a11y-activate:@Toggle multiple linked rows", "Toggle multiple linked rows"),
        ] {
            for keyboard in [false, true] {
                let mut steps = vec![
                    s("click:Row links", "Show the linked rows"),
                    s(mode, "Choose toggle selection").check(C::selected(selected)).check(C::href("Project files row", PROJECT_URL)),
                ];
                if keyboard {
                    steps.push(s("click:Before the linked files", "Start before the table"));
                    steps.push(s("key:Tab", "Enter the table").check(C::active("Project files row")));
                    steps.push(s("key:Enter", "Enter follows the link"));
                } else {
                    steps.push(s("click:Project files", "A click follows the link while the selection is empty"));
                }
                steps.extend([
                    see("Following the link leaves the row's selection unchanged")
                        .check(C::opened_exactly(PROJECT_URL)).check(C::no_aria("row \"Project files row\" [selected]")),
                    s("click:@Project files row", "Select the first row using its checkbox")
                        .check(C::aria("row \"Project files row\" [selected]")),
                    s("click:Before the linked files", "Reenter the table by keyboard"),
                    s("key:Tab", "Return to the current linked row"),
                    s("key:Down", "Move to the next linked row"),
                    s("key:Space", "Space selects the new row without following the link")
                        .check(C::aria("row \"Reference files row\" [selected]")).check(C::opened_exactly(PROJECT_URL)),
                ]);
                play(Story::Table, steps);
            }
        }
    }

    #[test]
    fn table_row_links_with_replace_select_before_link_activation() {
        for (mode, selected) in [
            ("a11y-activate:@Replace one linked row", "Replace one linked row"),
            ("a11y-activate:@Replace multiple linked rows", "Replace multiple linked rows"),
        ] {
            for keyboard in [false, true] {
                let mut steps = vec![
                    s("click:Row links", "Show the linked rows"),
                    s(mode, "Choose replace selection").check(C::selected(selected)).check(C::href("Project files row", PROJECT_URL)),
                ];
                if keyboard {
                    steps.push(s("click:Before the linked files", "Start before the table"));
                    steps.push(s("key:Tab", "Enter the table").check(C::active("Project files row")));
                    steps.push(s("key:Escape", "Clear the initial selection without moving focus")
                        .check(C::no_aria("row \"Project files row\" [selected]")));
                    steps.push(s("key:Space", "Use Space to select the first row"));
                } else {
                    steps.push(s("click:Project files", "Use a click to select the first row"));
                }
                steps.push(see("The first row is selected with no navigation").settle_ms(0.0)
                    .check(C::aria("row \"Project files row\" [selected]")).check(C::opened_exactly("")));
                steps.push(if keyboard {
                    s("key:Enter", "Enter follows the selected link")
                } else {
                    s("click:Project files", "Click the selected row again to follow its link")
                }.check(C::opened_exactly(PROJECT_URL)));
                play(Story::Table, steps);
            }
        }
    }

    #[test]
    fn merged_table_cells_expose_their_spans_and_logical_indices() {
        play(Story::Table, vec![
            s("click:Merged table cells", "Show rows with different cell spans")
                .check(C::aria("rowheader \"Avocado\""))
                .check(C::structure("Apple", "column 1"))
                .check(C::structure("Apple bin", "column 2"))
                .check(C::structure("Apple bin", "spans 2 columns"))
                .check(C::hides("@Apple aisle"))
                .check(C::structure("Apple cost", "column 4")),
            see("Every unmerged cell retains its own place")
                .check(C::structure("Apricot", "column 1"))
                .check(C::structure("Apricot bin", "column 2"))
                .check(C::structure("Apricot aisle", "column 3"))
                .check(C::structure("Apricot cost", "column 4")),
            see("Whole-row and partial-row spans preserve later column indices")
                .check(C::structure("Avocado", "spans 4 columns"))
                .check(C::hides("@Avocado bin")).check(C::hides("@Avocado aisle")).check(C::hides("@Avocado cost"))
                .check(C::structure("Banana", "spans 3 columns"))
                .check(C::hides("@Banana bin")).check(C::hides("@Banana aisle"))
                .check(C::structure("Banana cost", "column 4")),
        ]);
    }

    #[test]
    fn table_navigation_keeps_the_logical_column_through_spanning_cells() {
        play(Story::Table, [
            enter_fruit_table("click:Merged table cells"),
            vec![
                s("key:Right", "Enter the first column of Apple").check(C::active("Apple")),
                s("key:Right", "Enter Apple's cell across columns two and three").check(C::active("Apple bin")),
                s("key:Down", "Continue down the second column").check(C::active("Apricot bin")),
                s("key:Right", "Move across one column on the regular row").check(C::active("Apricot aisle")),
                s("key:Up", "Column three also falls in Apple's merged cell").check(C::active("Apple bin")),
                s("key:Down", "Coming back keeps the third logical column").check(C::active("Apricot aisle")),
                s("key:Down", "Avocado has only a whole-row cell").check(C::active("Avocado")),
                s("key:Down", "Banana's first cell also covers column three").check(C::active("Banana")),
                s("key:Right", "Skip the full span and move to the fourth column").check(C::active("Banana cost")),
                s("key:Up", "Column four passes through the full span").check(C::active("Avocado")),
                s("key:Up", "Recover the fourth column in the regular row").check(C::active("Apricot cost")),
                s("key:Up", "Keep the fourth column next to a span").check(C::active("Apple cost")),
                s("key:Left", "Move over the merged columns in a single step").check(C::active("Apple bin")),
                s("key:Left", "Skip to the cell before the merged columns").check(C::active("Apple")),
            ],
        ].concat());
    }

    #[test]
    fn replace_tables_select_rows_without_rendering_checkboxes() {
        play(Story::Table, vec![
            s("click:Replace selected rows", "Open a table with replace selection")
                .check(C::aria("row \"Apple row\"")).check(C::text("#Ids::Count", "0 selected"))
                .check(C::no_aria("checkbox \"Select all rows\""))
                .check(C::no_aria("checkbox \"Apple row\"")).check(C::no_aria("checkbox \"Apricot row\""))
                .check(C::no_aria("checkbox \"Avocado row\"")).check(C::no_aria("checkbox \"Banana row\"")),
            s("click:Apple", "Click Apple without a checkbox")
                .check(C::aria("row \"Apple row\" [selected]")).check(C::text("#Ids::Count", "1 selected")),
        ]);
    }

    #[test]
    fn modified_mouse_and_keyboard_presses_toggle_in_a_replace_table() {
        play(Story::Table, [
            vec![
                s("click:Replace selected rows", "Open a table with replace selection"),
                s("press:@Avocado row", "Press the third row"),
                s("release-with:ctrl", "Control-click adds the third row").check(C::aria("row \"Avocado row\" [selected]")),
                s("press:@Apricot row", "Press the second row"),
                s("release-with:ctrl", "Control-click adds the second row without losing the third")
                    .check(C::aria("row \"Apricot row\" [selected]")).check(C::aria("row \"Avocado row\" [selected]"))
                    .check(C::text("#Ids::Count", "2 selected")),
                s("press:@Apricot row", "Press the selected second row again"),
                s("release-with:ctrl", "Control-click removes only the second row")
                    .check(C::no_aria("row \"Apricot row\" [selected]")).check(C::aria("row \"Avocado row\" [selected]"))
                    .check(C::text("#Ids::Count", "1 selected")),
                s("click:Plans", "Leave the fruit inventory to reset selection"),
            ],
            enter_fruit_table("click:Replace selected rows"),
            vec![
                see("Keyboard entry selects the first row").check(C::aria("row \"Apple row\" [selected]")),
                s("key:ctrl-Down", "Move without selecting the second row").check(C::active("Apricot row")),
                s("key:ctrl-Down", "Move without selecting the third row").check(C::active("Avocado row")),
                s("key:ctrl-Space", "Add the third row as well as the first").check(C::aria("row \"Avocado row\" [selected]"))
                    .check(C::aria("row \"Apple row\" [selected]")).check(C::text("#Ids::Count", "2 selected")),
                s("key:ctrl-Up", "Focus the second row without changing selection").check(C::active("Apricot row")),
                s("key:ctrl-Space", "Add the second row").check(C::aria("row \"Apricot row\" [selected]"))
                    .check(C::text("#Ids::Count", "3 selected")),
                s("key:ctrl-Space", "Remove only the second row").check(C::no_aria("row \"Apricot row\" [selected]"))
                    .check(C::aria("row \"Apple row\" [selected]")).check(C::aria("row \"Avocado row\" [selected]")),
            ],
        ].concat());
    }

    #[test]
    fn replace_tables_replace_on_mouse_and_keyboard_but_touch_toggles() {
        play(Story::Table, [
            vec![
                s("click:Replace selected rows", "Open a table with replace selection"),
                s("click:Avocado", "Click selects the third row").check(C::aria("row \"Avocado row\" [selected]")),
                s("click:Apricot", "Click replaces the third row with the second")
                    .check(C::aria("row \"Apricot row\" [selected]")).check(C::no_aria("row \"Avocado row\" [selected]"))
                    .check(C::text("#Ids::Count", "1 selected")),
                s("click:Apricot", "Clicking again keeps the second row").check(C::aria("row \"Apricot row\" [selected]")),
                s("click:Plans", "Leave the fruit inventory to reset selection"),
            ],
            enter_fruit_table("click:Replace selected rows"),
            vec![
                s("key:Down", "Move to the second row").check(C::aria("row \"Apricot row\" [selected]")),
                s("key:Down", "Move selection to the third row").check(C::aria("row \"Avocado row\" [selected]")),
                s("key:Space", "Space on the third row keeps it selected").check(C::aria("row \"Avocado row\" [selected]"))
                    .check(C::text("#Ids::Count", "1 selected")),
                s("key:Up", "Arrow navigation replaces the third with the second").check(C::aria("row \"Apricot row\" [selected]"))
                    .check(C::no_aria("row \"Avocado row\" [selected]")),
                s("key:Space", "Space again keeps the second selected").check(C::aria("row \"Apricot row\" [selected]")),
                s("click:Plans", "Leave the fruit inventory to reset selection"),
                s("click:Replace selected rows", "Use the replace table with touch"),
                s("tap:Avocado", "A touch selects the third row").check(C::aria("row \"Avocado row\" [selected]")),
                s("tap:Apricot", "A touch adds the second row as well").check(C::aria("row \"Apricot row\" [selected]"))
                    .check(C::aria("row \"Avocado row\" [selected]")).check(C::text("#Ids::Count", "2 selected")),
                s("tap:Apricot", "A second touch takes only the second row out").check(C::no_aria("row \"Apricot row\" [selected]"))
                    .check(C::aria("row \"Avocado row\" [selected]")).check(C::text("#Ids::Count", "1 selected")),
            ],
        ].concat());
    }

    #[test]
    fn column_resize_stops_at_each_maximum_from_start_to_end() {
        play(Story::Table, vec![
            s("click:Resize columns", "Show the bounded column resizers")
                .check(C::aria("slider \"Minimum stock\"")).check(C::aria("slider \"Maximum stock\""))
                .check(C::value("Minimum stock", 64.0)).check(C::value("Maximum stock", 64.0))
                .check(C::says("Minimum stock", "range 48..92")).check(C::says("Maximum stock", "range 48..100")),
            s("drag:@Minimum stock -> #Ids::Control", "Drag the first column beyond its maximum")
                .check(C::value("Minimum stock", 92.0)).check(C::value("Maximum stock", 64.0)),
            s("drag:@Maximum stock -> #Ids::Control", "Drag the last column beyond its maximum")
                .check(C::value("Minimum stock", 92.0)).check(C::value("Maximum stock", 100.0))
                .check(C::says("Minimum stock", "range 48..92")).check(C::says("Maximum stock", "range 48..100")),
        ]);
    }

    #[test]
    fn column_resize_stops_at_each_maximum_from_end_to_start() {
        play(Story::Table, vec![
            s("click:Resize columns", "Show the bounded column resizers")
                .check(C::value("Minimum stock", 64.0)).check(C::value("Maximum stock", 64.0)),
            s("drag:@Maximum stock -> #Ids::Control", "Drag the last column beyond its maximum first")
                .check(C::value("Minimum stock", 64.0)).check(C::value("Maximum stock", 100.0)),
            s("drag:@Minimum stock -> #Ids::Control", "Drag the first column beyond its maximum")
                .check(C::value("Minimum stock", 92.0)).check(C::value("Maximum stock", 100.0))
                .check(C::says("Minimum stock", "range 48..92")).check(C::says("Maximum stock", "range 48..100")),
        ]);
    }

    #[test]
    fn closing_a_dialog_returns_focus_to_its_own_trigger_in_a_table_cell() {
        play(Story::Table, vec![
            s("click:Cell dialogs", "Show three dialog openers in the same cell")
                .check(C::aria("button \"Open 1\"")).check(C::aria("button \"Open 2\"")).check(C::aria("button \"Open 3\"")),
            s("click:@Open 2", "Open the second dialog")
                .check(C::aria("dialog \"Second permission\"")).check(C::focused("@Agree")),
            s("key:Escape", "Close the dialog and restore the exact opener")
                .check(C::no_aria("dialog \"Second permission\"")).check(C::focused("@Open 2"))
                .check(C::unfocused("@Open 1")).check(C::unfocused("@Open 3")),
        ]);
    }

    #[test]
    fn clicking_a_tag_groups_inner_cell_does_not_select_the_table_row() {
        play(Story::Table, vec![
            s("click:Cell with tags", "Show tags inside a table cell")
                .check(C::aria("grid \"Games tags\"")).check(C::aria("gridcell \"Adventure\""))
                .check(C::text("#Ids::Count", "0 selected")),
            s("click:Adventure", "Click the inner tag cell itself")
                .check(C::focused("@Adventure")).check(C::no_aria("row \"Games\" [selected]"))
                .check(C::text("#Ids::Count", "0 selected")),
        ]);
    }

    /// Check every row
    #[test]
    fn check_every_row() {
        play(Story::Table, vec![
            see("Nothing is checked").check(C::text("#Ids::Subject", "0 checked")),
            s("click:@Select all rows", "Check them all").check(C::text("#Ids::Subject", "4 checked")).check(C::checked("Select all rows", true)),
            s("click:@Select all rows", "And none").check(C::text("#Ids::Subject", "0 checked")),
        ]);
    }

    /// Space checks a row (a click toggles one, as React Aria's toggle
    /// selection does)
    #[test]
    fn space_checks_a_row() {
        play(Story::Table, vec![
            s("click:Team", "A click checks Team").check(C::text("#Ids::Subject", "1 checked")).check(C::text("#Ids::Value", "On Team")),
            s("key:Space", "Space unchecks it").check(C::text("#Ids::Subject", "0 checked")),
            s("key:Space", "And checks it").check(C::text("#Ids::Subject", "1 checked")),
            s("key:Down", "Down to Enterprise").check(C::text("#Ids::Value", "On Enterprise")),
            s("key:Space", "Check it too").check(C::text("#Ids::Subject", "2 checked")),
        ]);
    }

    /// Shift checks a run
    #[test]
    fn shift_checks_a_run() {
        play(Story::Table, vec![
            s("click:Hobby", "Check Hobby: the run starts there").check(C::text("#Ids::Subject", "1 checked")),
            s("key:shift-Down", "Shift+Down checks Hobby and Pro").check(C::text("#Ids::Subject", "2 checked")),
            s("key:shift-Down", "And on to Team").check(C::text("#Ids::Subject", "3 checked")),
            s("key:shift-Up", "Back up: the run is Hobby and Pro again").check(C::text("#Ids::Subject", "2 checked")),
        ]);
    }

    /// Wrap a column
    #[test]
    fn wrap_a_column() {
        play(Story::Table, [
            vec![
                see("Long words are cut short").check(C::shows("Side projects and trying things out")),
                s("click:#Arg::Wrap", "Wrap them onto more lines").check(C::checked("#Arg::Wrap", true)).check(C::shows("Side projects and trying things out")),
            ],
            code_says(&[".wrap()"]),
        ].concat());
    }

    /// No rows
    #[test]
    fn no_rows() {
        play(Story::Table, vec![
            s("click:#Arg::Empty", "Take the rows away").check(C::shows("No plans yet")).check(C::hides("Hobby")),
            s("click:#Arg::Empty", "Bring them back").check(C::hides("No plans yet")).check(C::shows("Hobby")),
        ]);
    }

    /// RA Table: should render checkboxes for selection; should support
    /// virtualizer (the rows and columns counted, each row's and cell's
    /// place given)
    #[test]
    fn rows_and_cells_say_where_they_stand() {
        play(Story::Table, vec![
            see("The table counts its rows and columns").check(C::structure("Plans", "5 rows")).check(C::structure("Plans", "4 columns"))
                .check(C::structure("Team", "column 2")).check(C::structure("$50", "column 4")).check(C::structure("Price", "column 4")),
            s("click:Team", "A checked row is selected").check(C::aria("[selected]")).check(C::checked("Select all rows", false)),
        ]);
    }

    /// RA Table: should support range selection with shift+space on row
    /// checkboxes
    #[test]
    fn shift_space_checks_a_run() {
        play(Story::Table, vec![
            s("click:Hobby", "Check Hobby").check(C::text("#Ids::Subject", "1 checked")),
            s("key:Down", "Down to Pro"),
            s("key:Down", "And Team").check(C::text("#Ids::Value", "On Team")),
            s("key:shift-Space", "Shift+Space checks the run from Hobby").check(C::text("#Ids::Subject", "3 checked")),
        ]);
    }

    /// RA Table: should support disabled state; should support isDisabled
    /// prop on rows
    #[test]
    fn a_disabled_row_is_passed_over() {
        play(Story::Table, [
            vec![
                s("click:#Arg::Disabled", "Enterprise is disabled").check(C::aria("[disabled]")),
                s("click:Enterprise", "A click checks nothing").check(C::text("#Ids::Subject", "0 checked")),
                s("click:Team", "Check Team"),
                s("key:Down", "Down stays: the row below is disabled").check(C::text("#Ids::Value", "On Team")),
                s("click:@Select all rows", "All: the rows that can be").check(C::text("#Ids::Subject", "3 checked")),
            ],
            code_says(&[".disabled(|_, plan| *plan == ENTERPRISE)"]),
        ].concat());
    }

    /// RA Table: should support sorting
    #[test]
    fn a_heading_says_how_it_sorts() {
        play(Story::Table, vec![
            see("Not sorted").check(C::structure("Price", "column 4")),
            s("click:@Plan", "Sort by plan").check(C::structure("Plan", "sorted ascending")).check(C::structure("Plan", "column 2")),
            s("click:@Plan", "The other way").check(C::structure("Plan", "sorted descending")),
        ]);
    }

    /// RA Table: should support empty state
    #[test]
    fn an_empty_table_says_so() {
        play(Story::Table, vec![
            s("click:#Arg::Empty", "No rows").check(C::aria("No plans yet")).check(C::structure("Plans", "1 rows")),
        ]);
    }

    /// RA Table: should support columnHeader typeahead
    #[test]
    fn typing_finds_a_row() {
        play(Story::Table, vec![
            s("click:#Arg::Checkboxes", "No checkboxes: one row at a time"),
            s("click:Hobby", "Start at Hobby").check(C::text("#Ids::Value", "On Hobby")),
            s("key:t", "A letter: the row its first column starts").check(C::text("#Ids::Value", "On Team")),
        ]);
    }

    /// RA useGrid: gridFocusMode = row, cellFocusMode = cell
    #[test]
    fn arrows_go_from_a_row_into_its_cells() {
        play(Story::Table, vec![
            s("click:#Arg::Checkboxes", "No checkboxes"),
            s("click:Hobby", "A click on a cell focuses it").check(C::active("Hobby")),
            s("key:Right", "Right: the next cell").check(C::active("Side projects and trying things out")),
            s("key:Down", "Down keeps the column").check(C::active("One person shipping to customers")).check(C::text("#Ids::Value", "On Pro")),
            s("key:Right", "On along the row").check(C::active("$20")),
            s("key:Right", "Past the last cell, the row").check(C::text("#Ids::Value", "On Pro")),
            s("key:Left", "Left from the row: its last cell").check(C::active("$20")),
            s("key:Home", "Home: the row's first cell").check(C::active("Pro")),
        ]);
    }

    /// RA useGrid: gridFocusMode = cell, cellFocusMode = cell
    #[test]
    fn in_cell_focus_the_cells_alone_take_focus() {
        play(Story::Table, [
            vec![
                s("click:#Arg::Checkboxes", "No checkboxes"),
                s("click:#Arg::CellFocus", "Focus cells, never rows"),
                s("click:Pro", "A cell").check(C::active("Pro")),
                s("key:Left", "Left at the start stays").check(C::active("Pro")),
                s("key:End", "End: the row's last cell").check(C::active("$20")),
                s("key:Right", "Right at the end stays").check(C::active("$20")),
                s("key:ctrl-End", "Ctrl+End: the last row's last cell").check(C::active("$200")),
                s("key:ctrl-Home", "Ctrl+Home: the first row's first cell").check(C::active("Hobby")),
            ],
            code_says(&[".focus_mode(FocusMode::Cell)"]),
        ].concat());
    }

    /// Right to left, Right goes back along a row and Left on.
    #[test]
    fn right_to_left_swaps_the_arrows() {
        play(Story::Table, [
            vec![
                s("click:#Arg::Checkboxes", "No checkboxes"),
                s("click:#Arg::Rtl", "Right to left"),
                s("click:Hobby", "A cell").check(C::active("Hobby")),
                s("key:Left", "Left: on along the row").check(C::active("Side projects and trying things out")),
                s("key:Right", "Right: back").check(C::active("Hobby")),
            ],
            code_says(&[".rtl(true)"]),
        ].concat());
    }

    /// RA Table drag and drop: pointerDragSource should allow dragging
    /// from anywhere on the row by default; should render drop
    /// indicators; support drop target keyboard navigation.
    /// Searching by name (`filter_narrowing`): typing narrows the rows,
    /// deleting brings them back, and Empty still empties the table.
    #[test]
    fn rows_narrow_as_a_search_is_typed() {
        play(Story::Table, vec![
            s("click:#Arg::Search", "Put the caret in the search"),
            s("type:p", "p: Hobby has none").check(C::shows("Pro")).check(C::shows("Enterprise")).check(C::hides("Hobby")),
            s("type:r", "pr: Pro and Enterprise").check(C::shows("Pro")).check(C::shows("Enterprise")).check(C::hides("Team")),
            s("type:o", "pro: only Pro").check(C::shows("Pro")).check(C::hides("Enterprise")),
            s("key:Backspace", "pr again: Enterprise is back").check(C::shows("Enterprise")),
            s("key:Backspace", "p").check(C::hides("Hobby")),
            s("key:Backspace", "Nothing searched: every plan").check(C::shows("Hobby")).check(C::shows("Team")),
        ]);
    }

    #[test]
    fn select_all_tracks_selectable_search_results() {
        play(Story::Table, vec![
            s("click:#Arg::Disabled", "Disable Enterprise"),
            s("click:@Select all rows", "Check every enabled row")
                .check(C::checked("Select all rows", true)).check(C::text("#Ids::Subject", "3 checked")),
            s("click:#Arg::Search", "Search the checked table"),
            s("type:ent", "Only disabled Enterprise matches")
                .check(C::shows("Enterprise")).check(C::structure("Plans", "2 rows"))
                .check(C::says("Select all rows", "disabled")).check(C::checked("Select all rows", false)),
            s("type:z", "No plans match, so the header still has nothing to select")
                .check(C::shows("No plans yet")).check(C::checked("Select all rows", false))
                .check(C::says("Select all rows", "disabled")),
            s("key:ctrl-a", "Select the whole search"),
            s("key:Backspace", "The three previous checks return")
                .check(C::checked("Select all rows", true)).check(C::never_says("Select all rows", "disabled"))
                .check(C::text("#Ids::Subject", "3 checked")),
        ]);
    }

    #[test]
    fn reorder_respects_search_sort_and_empty() {
        play(Story::Table, vec![
            s("click:#Arg::Search", "Filter the plans"),
            s("type:pr", "Two plans match").check(C::structure("Plans", "3 rows")),
            s("click:#Arg::Reorder", "Enable drag sorting without dropping the search")
                .check(C::hides("Hobby")).check(C::hides("Team")).check(C::structure("Plans", "3 rows")),
            s("click:@Plan", "Sort the matches alphabetically").check(C::structure("Plan", "sorted ascending")),
            s("click:Enterprise", "Check the first match").check(C::text("#Ids::Subject", "1 checked")),
            s("key:Down", "The next sorted match is Pro").check(C::text("#Ids::Value", "On Pro")),
            s("click:#Arg::Empty", "Hide the draggable rows")
                .check(C::shows("No plans yet")).check(C::checked("Select all rows", false)),
            s("click:#Arg::Empty", "Restore the filtered rows, sort, and selection")
                .check(C::structure("Plans", "3 rows")).check(C::structure("Plan", "sorted ascending"))
                .check(C::text("#Ids::Subject", "1 checked")),
        ]);
    }

    #[test]
    fn the_reorder_code_orders_the_rows_it_searched() {
        play(Story::Table, [
            vec![s("click:#Arg::Reorder", "Drag to reorder")],
            code_says(&["let ordered = cx.sort_by(plans,", "Table::new(ordered)"]),
            vec![s("click:#Arg::Search", "Search the draggable rows"), s("type:pr", "Two plans match")],
            code_says(&["let ordered = cx.sort_by(searched,", "Table::new(ordered)"]),
        ].concat());
    }

    #[test]
    fn invoice_samples_show_their_own_code() {
        play(Story::Table, [
            vec![s("click:Invoice totals", "Show the invoice totals")],
            code_says(&["Table::new(invoices)", ".footer(TableRows::new(|_| vec![TOTAL])"]),
            vec![s("click:Grouped invoices", "Group the invoices by status")],
            code_says(&["Table::new(invoices)", ".selection(selected)", ".body(TableRows::new(|_| vec![OVERDUE, 2, 6])", ".footer(TableRows::new(|_| vec![TOTAL])"]),
        ].concat());
    }

    #[test]
    fn rows_reorder_by_drag() {
        play(Story::Table, vec![
            s("click:#Arg::Reorder", "Drag to reorder"),
            s("drag:Hobby -> Team @bottom", "Drag Hobby below Team"),
            s("click:Hobby", "At Hobby").check(C::text("#Ids::Value", "On Hobby")),
            s("key:Up", "Above it, Team").check(C::text("#Ids::Value", "On Team")),
            s("key:Up", "Above that, Pro").check(C::text("#Ids::Value", "On Pro")),
            s("key:Escape", "Escape clears the checks").check(C::text("#Ids::Subject", "0 checked")),
            s("click:Enterprise", "At Enterprise"),
            s("key:Enter", "Enter starts a drag of what is checked; its target before it").check(C::announced("Started dragging.")).check(C::active("Insert between Hobby and Enterprise")),
            s("key:Up", "Up: the place before Hobby").check(C::active("Insert between Team and Hobby")),
            s("key:Enter", "Drop").check(C::announced("Drop complete.")).check(C::text("#Ids::Value", "On Enterprise")),
            s("key:Down", "Hobby is after it now").check(C::text("#Ids::Value", "On Hobby")),
        ]);
    }

    /// What a column orders, a drag does not: the rows would only move in
    /// the order the sort hides.
    #[test]
    fn sorted_rows_do_not_drag() {
        play(Story::Table, [
            vec![
                s("click:#Arg::Reorder", "Drag to reorder"),
                s("click:@Plan", "Sort by name").check(C::structure("Plan", "sorted ascending")),
                s("drag:Hobby -> Team @bottom", "Try to drag Hobby below Team"),
                s("click:@Plan", "The other way"),
                s("click:@Plan", "And back to the rows' own order"),
                s("click:Hobby", "At Hobby").check(C::text("#Ids::Value", "On Hobby")),
                s("key:Down", "Pro is still after it").check(C::text("#Ids::Value", "On Pro")),
            ],
            code_says(&[".disabled_when(|cx| cx[sort].is_some())"]),
        ].concat());
    }

    #[test]
    fn a_table_row_has_a_named_drag_button() {
        play(Story::Table, vec![
            s("click:File drag handles", "Open the table with a drag button in each row")
                .check(C::aria("table \"Draggable files\""))
                .check(C::aria("button \"Drag Games\""))
                .check(C::aria("button \"Drag Projects\""))
                .check(C::aria("button \"Drag Reports\"")),
        ]);
    }

    #[test]
    fn only_the_table_drag_handle_starts_pointer_dragging_in_handle_mode() {
        play(Story::Table, vec![
            s("click:File drag handles", "Open the draggable files"),
            s("click:Drag by the handle", "Limit drag initiation to the grip"),
            s("drag:text=Games -> @Projects @bottom", "Try to drag by the row header with the mouse")
                .check(C::text("#Ids::Count", "Drag starts: 0")),
            s("touch-hold:text=Games", "Hold a finger on the same row header"),
            s("wait:250", "The long press cannot start a drag").check(C::text("#Ids::Count", "Drag starts: 0")),
            s("touch-move:@Projects", "Move across the next row"),
            s("release", "Neither row-header gesture reordered the table")
                .check(C::text("#Ids::Inner", "Order: Games, Projects, Reports")),
            s("drag-hold:@Drag Games -> @Projects @bottom", "Drag the named Games grip below Projects")
                .check(C::text("#Ids::Count", "Drag starts: 1")).check(C::text("#Ids::DropTarget", "Games")),
            s("release", "Drop Games below Projects")
                .check(C::text("#Ids::Inner", "Order: Projects, Games, Reports")),
        ]);
    }

    #[test]
    fn clicking_a_table_drag_handle_leaves_selection_unchanged() {
        play(Story::Table, vec![
            s("click:File drag handles", "Open the draggable files"),
            s("click:Drag by the handle", "Give drag initiation to the grip"),
            s("click:@Drag Games", "Click the grip without moving the pointer")
                .check(C::text("#Ids::Group", "0 selected")).check(C::text("#Ids::Control", "Selection changes: 0"))
                .check(C::says("Games", "selection state unselected")).check(C::text("#Ids::Count", "Drag starts: 0")),
            s("click:text=Projects", "Select Projects through its row header")
                .check(C::aria("row \"Projects\" [selected]")).check(C::text("#Ids::Control", "Selection changes: 1")),
            s("click:@Drag Games", "Pressing another row's grip preserves that selection")
                .check(C::aria("row \"Projects\" [selected]")).check(C::text("#Ids::Group", "1 selected"))
                .check(C::says("Games", "selection state unselected")).check(C::text("#Ids::Control", "Selection changes: 1")),
        ]);
    }

    #[test]
    fn a_table_drag_handle_can_start_and_cancel_a_keyboard_drag() {
        play(Story::Table, vec![
            s("click:File drag handles", "Open the draggable files"),
            s("click:Drag by the handle", "Use grips for pointer drags"),
            s("click:Before the draggable files", "Start just before the table"),
            s("key:Tab", "Tab into Games").check(C::active("Games")),
            s("key:Right", "Right reaches Games's grip").check(C::focused("@Drag Games")),
            s("key:Enter", "Enter starts dragging Games")
                .check(C::text("#Ids::Count", "Drag starts: 1")).check(C::text("#Ids::DropTarget", "Games"))
                .check(C::focused("@Insert between Games and Projects")).check(C::announced("Started dragging.")),
            s("key:Escape", "Escape cancels the drag and preserves the order")
                .check(C::announced("Drop canceled.")).check(C::text("#Ids::Inner", "Order: Games, Projects, Reports")),
        ]);
    }

    #[test]
    fn a_disabled_table_row_keeps_the_insertion_positions_on_both_sides() {
        play(Story::Table, vec![
            s("click:File drag handles", "Open the draggable files"),
            s("click:Disabled project row", "Disable Projects").check(C::aria("row \"Projects\" [disabled]")),
            s("click:Before the draggable files", "Start just before the table"),
            s("key:Tab", "Tab into Games"),
            s("key:Right", "Reach Games's grip"),
            s("key:Enter", "Start dragging before the disabled row").check(C::focused("@Insert between Games and Projects")),
            s("key:Down", "Move after the disabled row").check(C::focused("@Insert between Projects and Reports")),
            s("key:Down", "Continue to the end").check(C::focused("@Insert after Reports")),
            s("key:Escape", "Cancel the drag"),
        ]);
    }

    #[test]
    fn disabled_table_dragging_disables_the_grips_and_the_row_sources() {
        play(Story::Table, vec![
            s("click:File drag handles", "Open the draggable files"),
            s("click:Disable dragging", "Disable drag initiation throughout the table")
                .check(C::aria("button \"Drag Games\" [disabled]"))
                .check(C::aria("button \"Drag Projects\" [disabled]"))
                .check(C::aria("button \"Drag Reports\" [disabled]")),
            s("drag:text=Games -> @Projects @bottom", "Try to drag the row body")
                .check(C::text("#Ids::Count", "Drag starts: 0"))
                .check(C::text("#Ids::Inner", "Order: Games, Projects, Reports")),
        ]);
    }

    #[test]
    fn a_table_can_still_select_all_when_dragging_is_disabled() {
        play(Story::Table, vec![
            s("click:File drag handles", "Open the draggable files"),
            s("click:Disable dragging", "Turn off dragging while keeping selection")
                .check(C::checked("Select all rows", false)).check(C::text("#Ids::Group", "0 selected")),
            s("click:@Select all rows", "Check the header control")
                .check(C::checked("Select all rows", true)).check(C::text("#Ids::Group", "3 selected"))
                .check(C::aria("row \"Games\" [selected]"))
                .check(C::aria("row \"Projects\" [selected]"))
                .check(C::aria("row \"Reports\" [selected]")),
        ]);
    }

    #[test]
    fn a_table_selects_the_item_inserted_by_a_keyboard_drop() {
        play(Story::Table, vec![
            s("click:Transfer files between tables", "Open the source and receiving tables")
                .check(C::text("#Ids::Group", "0 selected")),
            s("click:Before the draggable files", "Start just before the source"),
            s("key:Tab", "Tab into the source table"),
            s("key:Right", "Reach the Games grip"),
            s("key:Enter", "Start dragging Games").check(C::focused("@Insert between Games and Studio")),
            s("key:Tab", "Move the drag to the receiving table").check(C::focused("@Drop on")),
            s("key:Down", "Move before its first row").check(C::focused("@Insert before Projects")),
            s("key:Enter", "Drop Games before Projects"),
            s("wait:240", "Wait for the app to insert and select the dropped file")
                .check(C::text("#Ids::Inner", "Order: Games, Projects, Reports"))
                .check(C::text("#Ids::Group", "1 selected")).check(C::aria("row \"Games\" [selected]")),
        ]);
    }

    #[test]
    fn dragging_below_the_last_table_row_inserts_after_it() {
        play(Story::Table, vec![
            s("click:Transfer files between tables", "Open the source and receiving tables"),
            s("drag:text=Games -> @Receiving files @bottom", "Drop into the empty space below Reports"),
            s("wait:240", "The insertion callback targets the last row")
                .check(C::text("#Ids::DropTarget", "After Reports"))
                .check(C::text("#Ids::Inner", "Order: Projects, Reports, Games")),
        ]);
    }

    #[test]
    fn a_table_exposes_accessible_drop_buttons_for_each_accepting_row() {
        play(Story::Table, vec![
            s("click:Transfer files between tables", "Open the source and receiving tables"),
            s("click:Drop on a receiving row", "Let the destination rows take drops"),
            s("click:Before the draggable files", "Start just before the source"),
            s("key:Tab", "Tab into the source table"),
            s("key:Right", "Reach the Games grip"),
            s("key:Enter", "Expose all accepting rows and focus its first drop button")
                .check(C::aria("button \"Drop on Projects\""))
                .check(C::aria("button \"Drop on Reports\""))
                .check(C::focused("@Drop on Projects"))
                .check(C::drawn("@Drop on Projects", true)).check(C::drawn("@Drop on Reports", false)),
            s("key:Enter", "Drop Games on Projects")
                .check(C::text("#Ids::DropTarget", "On Projects")).check(C::text("#Ids::Count", "Received Games")),
        ]);
    }

    #[test]
    fn a_table_exposes_an_accessible_drop_button_for_its_root() {
        play(Story::Table, vec![
            s("click:Transfer files between tables", "Open the source and receiving tables"),
            s("click:Drop on the receiving table", "Let the receiving table take drops on its root"),
            s("click:Before the draggable files", "Start just before the source"),
            s("key:Tab", "Tab into the source table"),
            s("key:Right", "Reach the Games grip"),
            s("key:Enter", "Focus the receiving table's drop button")
                .check(C::aria("button \"Drop on\"")).check(C::focused("@Drop on")),
            s("key:Enter", "Drop Games on the receiving table")
                .check(C::text("#Ids::Count", "Received Games")).check(C::no_aria("button \"Drop on\"")),
        ]);
    }

    #[test]
    fn a_table_long_touch_reveals_the_selection_checkboxes() {
        play(Story::Table, vec![
            s("click:Touch selection", "Open a table whose rows have actions and replace selection")
                .check(C::no_aria("- checkbox")).check(C::structure("Games", "column 1")),
            s("press:text=Games", "Press the first row with a mouse"),
            s("wait:550", "Holding a mouse button keeps the checkbox column hidden").check(C::no_aria("- checkbox")),
            s("release", "Release the mouse"),
            s("key:Escape", "Clear the mouse selection").check(C::text("#Ids::Count", "0 selected")),
            s("tap:text=Games", "A short touch runs the row's action")
                .check(C::text("#Ids::Control", "File actions: 1")).check(C::no_aria("- checkbox")),
            s("touch-hold:text=Games", "Hold a finger on the first row"),
            s("wait:250", "Select Games and show the checkboxes for the whole table")
                .check(C::aria("row \"Games row\" [selected]"))
                .check(C::aria("checkbox \"Select all rows\""))
                .check(C::aria("checkbox \"Games row\" [checked]"))
                .check(C::aria("checkbox \"Projects row\""))
                .check(C::aria("checkbox \"Reports row\""))
                .check(C::structure("Games", "column 2")).check(C::text("#Ids::Control", "File actions: 1")),
            s("release", "Release without running the action").check(C::text("#Ids::Control", "File actions: 1")),
            s("tap:text=Projects", "A short touch now adds Projects to the selection")
                .check(C::text("#Ids::Count", "2 selected")).check(C::text("#Ids::Control", "File actions: 1")),
            s("key:Escape", "Clearing the selection restores the original columns and touch behavior")
                .check(C::no_aria("- checkbox")).check(C::structure("Games", "column 1")),
            s("tap:text=Reports", "A new tap runs the row action again")
                .check(C::text("#Ids::Control", "File actions: 2")),
        ]);
    }

    #[test]
    fn tree_table_exposes_branches_and_sibling_positions() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the file tree with its folders collapsed")
                .check(C::aria("treegrid \"File tree\""))
                .check(C::structure("File tree", "5 rows"))
                .check(C::expanded("Games row", false)).check(C::expanded("Applications row", false))
                .check(C::structure("Games row", "level 1")).check(C::position("Games row", 1, 4))
                .check(C::structure("Applications row", "level 1")).check(C::position("Applications row", 2, 4))
                .check(C::structure("2024 Financial Report row", "level 1")).check(C::position("2024 Financial Report row", 3, 4))
                .check(C::structure("Job Posting row", "level 1")).check(C::position("Job Posting row", 4, 4))
                .check(C::aria("row \"2024 Financial Report row\" [level=1]"))
                .check(C::aria("row \"Job Posting row\" [level=1]"))
                .check(C::aria("rowheader \"Games\"")).check(C::aria("gridcell \"Folder\""))
                .check(C::aria("button \"Expand Games\""))
                .check(C::labelled_by("Expand Games", "rowheader", "Games"))
                .check(C::never_says("Expand Games", "tab stop"))
                .check(C::no_aria("row \"Mario Kart row\"")),
            s("click:@Expand Games", "A pointer can open the Games folder")
                .check(C::expanded("Games row", true)).check(C::structure("Mario Kart row", "level 2")),
            s("tap:@Collapse Games", "A touch can close the folder")
                .check(C::expanded("Games row", false)).check(C::no_aria("row \"Mario Kart row\"")),
        ]);
    }

    #[test]
    fn tree_table_default_expansion_still_reports_later_changes() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the tree table"),
            s("click:Default expansion", "Games starts open")
                .check(C::expanded("Games row", true)).check(C::expanded("Applications row", false))
                .check(C::structure("File tree", "8 rows"))
                .check(C::structure("Mario Kart row", "level 2")).check(C::position("Mario Kart row", 1, 3))
                .check(C::structure("Tetris row", "level 2")).check(C::position("Tetris row", 2, 3))
                .check(C::structure("Pac-Man row", "level 2")).check(C::position("Pac-Man row", 3, 3))
                .check(C::text("#Ids::Inner", "Expansion changes: 0")),
            s("click:@Expand Applications", "Opening a second folder keeps the first open and reports both keys")
                .check(C::expanded("Games row", true)).check(C::expanded("Applications row", true))
                .check(C::structure("File tree", "11 rows"))
                .check(C::structure("Photoshop row", "level 2")).check(C::position("Photoshop row", 1, 3))
                .check(C::position("Premiere row", 2, 3)).check(C::position("Lightroom row", 3, 3))
                .check(C::text("#Ids::Inner", "Expansion changes: 1")).check(C::text("#Ids::Control", "Games, Applications")),
            s("click:@Collapse Applications", "Closing Applications reports only Games and removes those children")
                .check(C::expanded("Games row", true)).check(C::expanded("Applications row", false))
                .check(C::structure("File tree", "8 rows")).check(C::no_aria("row \"Photoshop row\""))
                .check(C::text("#Ids::Inner", "Expansion changes: 2")).check(C::text("#Ids::Control", "Games")),
        ]);
    }

    #[test]
    fn tree_table_reports_controlled_expansion_without_opening_the_branch() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the tree table"),
            s("click:Controlled expansion", "Games is the only externally expanded branch")
                .check(C::expanded("Games row", true)).check(C::expanded("Applications row", false))
                .check(C::structure("File tree", "8 rows")).check(C::position("Mario Kart row", 1, 3)),
            s("click:@Expand Applications", "The table requests both keys and waits for the app's value")
                .check(C::text("#Ids::Inner", "Expansion changes: 1")).check(C::text("#Ids::Control", "Games, Applications"))
                .check(C::expanded("Applications row", false)).check(C::no_aria("row \"Photoshop row\""))
                .check(C::structure("File tree", "8 rows")),
            s("click:@Apply expansion request", "The app's update reveals the requested children")
                .check(C::expanded("Applications row", true)).check(C::position("Photoshop row", 1, 3))
                .check(C::structure("File tree", "11 rows")).check(C::text("#Ids::Inner", "Expansion changes: 1")),
        ]);
    }

    #[test]
    fn tree_table_arrows_follow_the_visible_row_order() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the tree table"),
            s("click:Default expansion", "Expand Games by default"),
            s("click:@Before the file tree", "Start before the tree table"),
            s("key:Tab", "Enter on the first root").check(C::active("Games row")),
            s("key:Down", "Go to its first child").check(C::active("Mario Kart row")),
            s("key:Down", "Go to the second child").check(C::active("Tetris row")),
            s("key:Down", "Go to the third child").check(C::active("Pac-Man row")),
            s("key:Down", "Go to the next root").check(C::active("Applications row")),
            s("key:Down", "Skip hidden children").check(C::active("2024 Financial Report row")),
            s("key:Down", "Go to the last visible root").check(C::active("Job Posting row")),
            s("key:Down", "Moving down at the end stays on the last row").check(C::active("Job Posting row")),
            s("key:Home", "Return to the first root").check(C::active("Games row")),
            s("key:End", "Go to the last root").check(C::active("Job Posting row")),
        ]);
    }

    #[test]
    fn tree_table_arrows_open_branches_and_traverse_cells() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the tree table"),
            s("click:@Before the file tree", "Start outside the hierarchy"),
            s("key:Tab", "Enter with Games collapsed").check(C::active("Games row")).check(C::expanded("Games row", false)),
            s("key:Right", "Open Games without moving into a cell").check(C::active("Games row")).check(C::expanded("Games row", true)),
            s("key:Right", "Enter the row heading").check(C::active("Games")),
            s("key:Right", "Move to the type cell").check(C::active("Folder")),
            s("key:Right", "Move to the date cell").check(C::active("6/7/2023")),
            s("key:Right", "Wrap back to the row").check(C::active("Games row")),
            s("key:Left", "Collapse Games without leaving the row").check(C::active("Games row")).check(C::expanded("Games row", false)),
            s("key:Left", "Move backward into the last cell").check(C::active("6/7/2023")),
            s("key:Left", "Move backward to the type cell").check(C::active("Folder")),
            s("key:Left", "Move backward to the row heading").check(C::active("Games")),
            s("key:Left", "Wrap backward to the row").check(C::active("Games row")),
        ]);
    }

    #[test]
    fn tree_table_extends_selection_through_expanded_child_rows() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the tree table"),
            s("click:Default expansion", "Games starts open"),
            s("click:@Before the file tree", "Start before the tree table"),
            s("key:Tab", "Focus Games").check(C::active("Games row")),
            s("key:Space", "Select Games alone").check(C::selected("Games row"))
                .check(C::text("#Ids::Count", "Selection changes: 1")),
            s("shift-click:@Tetris row", "Extend selection through the first two children")
                .check(C::selected("Games row")).check(C::selected("Mario Kart row")).check(C::selected("Tetris row"))
                .check(C::says("Pac-Man row", "selection state unselected"))
                .check(C::text("#Ids::Count", "Selection changes: 2")).check(C::text("#Ids::DropTarget", "Games, Mario Kart, Tetris")),
        ]);
    }

    #[test]
    fn tree_table_opens_a_drop_folder_and_moves_a_row_into_it() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the tree table"),
            s("click:Move files between folders", "Start with Photos open and Documents closed"),
            s("click:@Before the file tree", "Start before the hierarchy"),
            s("key:Tab", "Enter on Documents").check(C::active("Documents row")),
            s("key:Down", "Go to Photos").check(C::active("Photos row")),
            s("key:Down", "Go to the first image").check(C::active("Image 1 row")),
            s("key:Down", "Go to the second image").check(C::active("Image 2 row")),
            s("key:Right", "Meet the second image's drag handle").check(C::focused("@Drag Image 2")),
            s("key:Enter", "Expose the valid drop positions around folders and images")
                .check(C::focused("@Insert after Image 2")).check(C::says("File tree", "multiselectable"))
                .check(C::aria_tree(r#"- treegrid "File tree":
  - rowgroup:
    - row:
      - gridcell:
        - button "Insert before Documents"
    - row:
      - gridcell:
        - button "Drop on Documents"
    - row:
      - gridcell:
        - button "Insert between Documents and Photos"
    - row:
      - gridcell:
        - button "Drop on Photos"
    - row:
      - gridcell:
        - button "Insert before Image 1"
    - row:
      - gridcell:
        - button "Drop on Image 1"
    - row:
      - gridcell:
        - button "Insert between Image 1 and Image 2"
    - row "Image 2 row":
      - gridcell:
        - button "Drag Image 2"
    - row:
      - gridcell:
        - button "Insert after Image 2"
    - row:
      - gridcell:
        - button "Insert after Photos""#))
                .check(C::no_aria("button \"Drag Image 1\"")).check(C::no_aria("button \"Drop on Image 2\""))
                .check(C::no_aria("button \"Drop on Project\"")),
            s("key:Up", "Move before Image 2").check(C::focused("@Insert between Image 1 and Image 2")),
            s("key:Up", "Move onto Image 1").check(C::focused("@Drop on Image 1")),
            s("key:Up", "Move before Image 1").check(C::focused("@Insert before Image 1")),
            s("key:Up", "Move onto Photos").check(C::focused("@Drop on Photos")),
            s("key:Up", "Move between Documents and Photos").check(C::focused("@Insert between Documents and Photos")),
            s("key:Up", "Move onto Documents").check(C::focused("@Drop on Documents")),
            s("key:Right", "Open Documents and keep its drop target focused")
                .check(C::focused("@Drop on Documents")).check(C::expanded("Documents row", true))
                .check(C::aria_tree(r#"- treegrid "File tree":
  - rowgroup:
    - row:
      - gridcell:
        - button "Drop on Documents"
    - row:
      - gridcell:
        - button "Insert before Project"
    - row:
      - gridcell:
        - button "Drop on Project"
    - row:
      - gridcell:
        - button "Insert after Project"
    - row:
      - gridcell:
        - button "Insert between Documents and Photos""#)),
            s("key:Enter", "Drop Image 2 under Documents, after Project")
                .check(C::announced("Drop complete.")).check(C::position("Documents row", 1, 2))
                .check(C::position("Project row", 1, 2)).check(C::position("Image 2 row", 2, 2))
                .check(C::position("Photos row", 2, 2)).check(C::position("Image 1 row", 1, 1))
                .check(C::structure("Image 2 row", "row 4")).check(C::structure("Image 2 row", "level 2"))
                .check(C::structure("Photos row", "row 5")).check(C::no_aria("button \"Drop on Documents\"")),
        ]);
    }

    #[test]
    fn tree_table_walks_nested_drop_boundaries_in_both_directions() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the tree table"),
            s("click:Walk nested drop boundaries", "Start with Documents and Project open"),
            s("click:@Before the file tree", "Start before the hierarchy"),
            s("key:Tab", "Enter on Documents").check(C::active("Documents row")),
            s("key:Down", "Go to the next level").check(C::active("Project row")),
            s("key:Down", "Go to the first report").check(C::active("Weekly Report row")),
            s("key:Down", "Go to the adjacent report").check(C::active("Budget row")),
            s("key:Right", "Focus its drag handle").check(C::focused("@Drag Budget")),
            s("key:Enter", "Start at the boundary after Budget").check(C::focused("@Insert after Budget")),
            s("key:Down", "Move up one nesting level").check(C::focused("@Insert after Project")),
            s("key:Down", "Move up to the root level").check(C::focused("@Insert between Documents and Photos")),
            s("key:Down", "Move onto the next root").check(C::focused("@Drop on Photos")),
            s("key:Up", "Return between the roots").check(C::focused("@Insert between Documents and Photos")),
            s("key:Up", "Enter the level after Project").check(C::focused("@Insert after Project")),
            s("key:Up", "Enter the level after Budget").check(C::focused("@Insert after Budget")),
            s("key:Up", "Find the boundary between the deepest siblings").check(C::focused("@Insert between Weekly Report and Budget")),
            s("key:Up", "Find the other report itself").check(C::focused("@Drop on Weekly Report")),
            s("key:Up", "Find the first boundary in this level").check(C::focused("@Insert before Weekly Report")),
            s("key:Up", "Return to Project").check(C::focused("@Drop on Project")),
            s("key:Up", "Find the boundary at the start of its level").check(C::focused("@Insert before Project")),
            s("key:Up", "Return to the Documents root").check(C::focused("@Drop on Documents")),
            s("key:Up", "Find the first boundary in the whole tree").check(C::focused("@Insert before Documents")),
            s("key:Escape", "Cancel without moving Budget").check(C::announced("Drop canceled.")).check(C::position("Budget row", 2, 2)),
        ]);
    }

    #[test]
    fn tree_table_moves_rows_by_pointer_and_assistive_activation() {
        play(Story::Table, vec![
            s("click:File hierarchy", "Open the tree table"),
            s("click:Move files between folders", "Start with Photos open and Documents closed"),
            s("drag:@Image 2 row -> @Documents row", "Drop the second image into Documents with the pointer")
                .check(C::no_aria("row \"Image 2 row\"")).check(C::position("Image 1 row", 1, 1)),
            s("click:@Expand Documents", "Check the image's new parent")
                .check(C::position("Project row", 1, 2)).check(C::position("Image 2 row", 2, 2)),
            s("a11y-activate:@Drag Image 2", "Start another move by activating its accessible grip")
                .check(C::aria("button \"Drop on Image 1\"")),
            s("a11y-focus:@Drop on Image 1", "Focus the first image's valid target")
                .check(C::focused("@Drop on Image 1")),
            s("a11y-activate:@Drop on Image 1", "Make Image 2 a child of Image 1")
                .check(C::announced("Drop complete.")).check(C::expanded("Image 1 row", false)),
            s("click:@Expand Image 1", "Reveal the newly nested image")
                .check(C::structure("Image 2 row", "level 3")).check(C::position("Image 2 row", 1, 1)),
        ]);
    }

    /// RA Table: should support select all with Mod+A; should not select
    /// all with Mod+A when selection mode is single
    #[test]
    fn ctrl_a_checks_every_row() {
        play(Story::Table, [
            vec![
                s("click:Pro", "Check Pro").check(C::text("#Ids::Subject", "1 checked")),
                s("key:ctrl-a", "Ctrl+A checks every row").check(C::text("#Ids::Subject", "4 checked")),
                s("key:Escape", "Escape clears them").check(C::text("#Ids::Subject", "0 checked")),
                s("click:#Arg::Checkboxes", "One row selected: the focused one"),
                s("click:Team", "Team").check(C::text("#Ids::Value", "On Team")),
                s("key:ctrl-a", "Ctrl+A selects no more than the one").check(C::text("#Ids::Value", "On Team")),
            ],
        ].concat());
    }

    /// RA Table: should prevent Esc from clearing selection if
    /// escapeKeyBehavior is "none"
    #[test]
    fn escape_can_keep_the_checked_rows() {
        play(Story::Table, [
            vec![
                s("click:Pro", "Check Pro").check(C::text("#Ids::Subject", "1 checked")),
                s("key:Escape", "Escape clears it").check(C::text("#Ids::Subject", "0 checked")),
                s("click:#Arg::EscapeKeeps", "Escape keeps the rows"),
                s("click:Team", "Check Team").check(C::text("#Ids::Subject", "1 checked")),
                s("key:Escape", "Escape leaves it checked").check(C::text("#Ids::Subject", "1 checked")),
            ],
            code_says(&[".escape(Escape::Keep)"]),
        ].concat());
    }

    /// RA useGrid: gridFocusMode = row, cellFocusMode = child
    #[test]
    fn past_the_last_control_the_row_and_back() {
        play(Story::Table, vec![
            s("click:#Arg::Checkboxes", "No checkboxes"),
            s("click:arrows go in", "A column of controls the arrows go into"),
            s("click:$20", "Pro's price"),
            s("key:Right", "Right: the notes cell's first control").check(C::focused("@Edit Pro")),
            s("key:Right", "Its last").check(C::focused("@Details for Pro")),
            s("key:Right", "Past it, the row").check(C::focused("@Plans")).check(C::text("#Ids::Value", "On Pro")),
            s("key:Left", "Left from the row: the last cell's last control").check(C::focused("@Details for Pro")),
            s("key:Left", "Its first").check(C::focused("@Edit Pro")),
            s("key:Left", "The cell before").check(C::active("$20")),
        ]);
    }

    #[test]
    fn reentering_a_child_focused_cell_restores_its_last_control() {
        play(Story::Table, vec![
            s("click:#Arg::Checkboxes", "Show the controls without selection checkboxes"),
            s("click:#Arg::CellFocus", "Focus moves between cells"),
            s("click:arrows go in", "A cell hands off focus to one of its controls"),
            s("click:$20", "Start at Pro's price"),
            s("key:Right", "Pro's first control takes focus on first entry").check(C::focused("@Edit Pro")),
            s("key:Right", "Use Pro's second control").check(C::focused("@Details for Pro")),
            s("key:Down", "Move to the next cell's first control").check(C::focused("@Edit Team")),
            s("key:Up", "Return to Pro's last focused control").check(C::focused("@Details for Pro")),
        ]);
    }

    /// RA useGrid: gridFocusMode = cell, cellFocusMode = child
    #[test]
    fn in_cell_focus_the_arrows_still_go_through_controls() {
        play(Story::Table, vec![
            s("click:#Arg::Checkboxes", "No checkboxes"),
            s("click:#Arg::CellFocus", "Focus cells, never rows"),
            s("click:arrows go in", "A column of controls the arrows go into"),
            s("click:$20", "Pro's price"),
            s("key:Right", "Right: the first control").check(C::focused("@Edit Pro")),
            s("key:Right", "The next").check(C::focused("@Details for Pro")),
            s("key:Right", "The end of the row keeps it").check(C::focused("@Details for Pro")),
            s("key:Left", "Left goes back").check(C::focused("@Edit Pro")),
            s("key:Down", "Down: Team's notes cell, into its controls").check(C::focused("@Edit Team")),
        ]);
    }

    /// RA Table: cells with focusable children in arrow navigation mode >
    /// default focusMode: ArrowRight crosses from last child to first
    /// child of next cell, ArrowLeft reverses
    #[test]
    fn the_arrows_go_through_a_cells_controls() {
        play(Story::Table, [
            vec![
                s("click:#Arg::Checkboxes", "No checkboxes"),
                s("click:arrows go in", "A column of controls the arrows go into"),
                s("click:$20", "Pro's price").check(C::active("$20")),
                s("key:Right", "Right goes on into the next cell's first control").check(C::focused("@Edit Pro")),
                s("key:Right", "Then its next").check(C::focused("@Details for Pro")),
                s("key:Left", "Left goes back").check(C::focused("@Edit Pro")),
                s("key:Left", "And out to the cell before").check(C::active("$20")),
                s("key:Down", "Down to Team's price").check(C::active("$50")),
                s("key:Right", "Into Team's controls").check(C::focused("@Edit Team")),
            ],
            code_says(&[".column(|c| c.view_with_row(\"Notes\""]),
        ].concat());
    }

    /// RA Table: cells with focusable children in arrow navigation mode >
    /// focusMode='cell' > arrow navigation with focusMode="cell": cell
    /// element stays focused on navigate, arrows enter/exit children within
    /// cell
    #[test]
    fn a_cell_that_keeps_focus_is_entered_by_right() {
        play(Story::Table, [
            vec![
                s("click:#Arg::Checkboxes", "No checkboxes"),
                s("click:cells keep focus", "Cells keep focus"),
                s("click:$20", "Pro's price"),
                s("key:Right", "Right goes to the cell, which keeps focus").check(C::focused("@Plans")).check(C::unfocused("@Edit Pro")),
                s("key:Right", "Right goes into it").check(C::focused("@Edit Pro")),
                s("key:Right", "And along").check(C::focused("@Details for Pro")),
                s("key:Left", "Left goes back").check(C::focused("@Edit Pro")),
                s("key:Left", "And out to the cell").check(C::focused("@Plans")),
                s("key:Left", "And the cell before").check(C::active("$20")),
            ],
            code_says(&[".focus_children(false)"]),
        ].concat());
    }

    /// RA Table: keyboardNavigationBehavior='tab' and textfields in row >
    /// Tab from a focused cell moves focus to the first tabbable child;
    /// Shift+Tab from a child returns focus to the cell; should not navigate
    /// to next cell when arrow keys are pressed while a text input child has
    /// focus; should not trigger typeahead when typing in a text input
    /// child; should not trigger selection when pressing Space or Enter in a
    /// text input child
    #[test]
    fn tab_goes_into_a_cells_controls() {
        play(Story::Table, [
            vec![
                s("click:Tab goes in", "Tab reaches the cells' controls"),
                s("click:Pro", "Pro").check(C::text("#Ids::Subject", "1 checked")),
                s("key:Right", "Its next cells"),
                s("key:Right", "On"),
                s("key:Right", "The notes cell").check(C::focused("@Plans")),
                s("key:Tab", "Tab goes to its first control").check(C::focused("@Pro notes")),
                s("key:Down", "The field keeps Down").check(C::focused("@Pro notes")),
                s("key:Left", "And Left").check(C::focused("@Pro notes")),
                s("type:Te", "Typing writes in it, it does not find Team").check(C::focused("@Pro notes")).check(C::shows("Te")),
                s("key:Space", "Space writes too").check(C::text("#Ids::Subject", "1 checked")),
                s("key:Enter", "Enter selects nothing").check(C::text("#Ids::Subject", "1 checked")).check(C::focused("@Pro notes")),
                s("key:Tab", "Tab goes to the next control").check(C::focused("@Details for Pro")),
                s("key:shift-Tab", "Shift+Tab back").check(C::focused("@Pro notes")),
                s("key:shift-Tab", "And to the cell").check(C::focused("@Plans")),
                s("key:Tab", "Tab goes in again").check(C::focused("@Pro notes")),
                s("key:Tab", "On").check(C::focused("@Details for Pro")),
                s("key:Tab", "And from the last control out of the table").check(C::unfocused("@Details for Pro")).check(C::unfocused("@Plans")),
            ],
            code_says(&[".tab_keys()"]),
        ].concat());
    }

    /// RA Table: keyboardNavigationBehavior='tab' and textfields in row >
    /// should not trigger selection when clicking on a tabbable child
    /// element; should still trigger selection when clicking on a row with
    /// no tabbable children
    #[test]
    fn a_click_on_a_cells_control_is_the_controls() {
        // The notes column is past a phone's edge: the phone clicks a row.
        play_sized(Story::Table, |wide| [
            vec![s("click:Tab goes in", "Tab reaches the cells' controls")],
            if wide { vec![
                s("click:@Hobby notes", "Click Hobby's field").check(C::focused("@Hobby notes")).check(C::text("#Ids::Subject", "0 checked")),
                s("click:@Details for Team", "Click Team's button").check(C::shows("shown")).check(C::text("#Ids::Subject", "0 checked")),
            ] } else { vec![] },
            vec![s("click:Pro", "A click on the row's text checks it").check(C::text("#Ids::Subject", "1 checked"))],
        ].concat());
    }

    /// RA Table: focusMode='child' > arrow navigating to a
    /// focusMode="child" cell focuses the child directly; Shift+Tab from a
    /// focusMode="child" child skips the cell and does not return to it;
    /// allowsArrowNavigation allows arrow key row navigation when focused on
    /// child
    #[test]
    fn with_tab_keys_a_cell_can_send_focus_straight_to_its_controls() {
        play(Story::Table, [
            vec![
                s("click:#Arg::Checkboxes", "No checkboxes"),
                s("click:Tab, straight to them", "Its cells send focus to their controls"),
                s("click:$20", "Pro's price"),
                s("key:Right", "Right goes straight to the first control").check(C::focused("@Pro notes")),
                s("key:Tab", "Tab to the next").check(C::focused("@Details for Pro")),
                s("key:Down", "Down is the button's").check(C::focused("@Details for Pro")),
                s("key:shift-Tab", "Shift+Tab back").check(C::focused("@Pro notes")),
                s("key:shift-Tab", "And past the cell, out of the table").check(C::unfocused("@Pro notes")).check(C::unfocused("@Plans")),
                s("click:Tab, arrows move rows", "And the arrows move rows from them"),
                s("click:$20", "Pro's price again"),
                s("key:Right", "Into its controls").check(C::focused("@Pro notes")),
                s("key:Tab", "The button"),
                s("key:Down", "Down goes to Team's").check(C::focused("@Team notes")),
            ],
            code_says(&[".focus_children(true).arrows_from_controls()"]),
        ].concat());
    }

    /// RA Table: shouldSelectOnPressUp > should select an item on pressing
    /// down when shouldSelectOnPressUp is not provided; should select an
    /// item on pressing down when shouldSelectOnPressUp is false; should
    /// select an item on pressing up when shouldSelectOnPressUp is true
    #[test]
    fn a_press_checks_a_row_as_it_goes_down_unless_told_otherwise() {
        play(Story::Table, [
            vec![
                s("press:Pro", "Press a row and hold: checked").check(C::text("#Ids::Subject", "1 checked")),
                s("release", "Let go: checked once").check(C::text("#Ids::Subject", "1 checked")),
                s("click:#Arg::OnRelease", "Select as the button comes up"),
                s("press:Team", "Press and hold: nothing yet").check(C::text("#Ids::Subject", "1 checked")),
                s("release", "Let go: checked").check(C::text("#Ids::Subject", "2 checked")),
            ],
            code_says(&[".select_on_press_up()"]),
        ].concat());
    }

}

mod badge {
    use super::*;

    /// Count and cap
    #[test]
    fn count_and_cap() {
        play(Story::Badge, vec![
            see("It shows the count").check(C::shows("3")),
            s("click:Add a message", "Add more").check(C::shows("7")),
            s("click:Add a message", "Past its cap").check(C::shows("9+")).check(C::hides("11")),
        ]);
    }

    /// Just a dot
    #[test]
    fn just_a_dot() {
        play(Story::Badge, [
            vec![
                s("click:Add a message", "Add more").check(C::shows("7")),
                s("click:#Arg::Dot", "Show only a dot").check(C::hides("7")),
            ],
            code_says(&[".dot()"]),
        ].concat());
    }
}

mod separator {
    use super::*;

    /// Across and down
    #[test]
    fn across_and_down() {
        play(Story::Separator, [
            vec![
                see("A line between two blocks").check(C::shows("Above the line")).check(C::shows("Below the line")),
                s("click:#Arg::Vertical", "Draw it down").check(C::checked("#Arg::Vertical", true)),
                s("click:#Arg::Dashed", "Dash it").check(C::checked("#Arg::Dashed", true)),
            ],
            code_says(&["Separator::vertical().dashed()"]),
        ].concat());
    }

    /// RSP Separator: should render a vertical separator
    #[test]
    fn down_it_says_vertical() {
        play(Story::Separator, vec![
            see("Across: no orientation said").check(C::aria("separator")).check(C::never_says("#Ids::Subject", "vertical")),
            s("click:#Arg::Vertical", "Down: it says vertical").check(C::says("#Ids::Subject", "vertical")),
        ]);
    }

    /// RSP Separator: should render a presentation separator
    #[test]
    fn a_decorative_line_is_not_a_separator() {
        play(Story::Separator, vec![
            see("A separator").check(C::aria("- separator")),
            s("click:#Arg::Decorative", "Decorative: drawn, but no separator").check(C::no_aria("- separator")).check(C::shows("Above the line")),
        ]);
    }
}

mod skeleton {
    use super::*;

    /// Loads
    #[test]
    fn loads() {
        play(Story::Skeleton, vec![
            see("Blocks stand in for the content").check(C::hides("Ada Lovelace, mathematician")),
            s("click:#Arg::Loading", "Finish loading").check(C::shows("Ada Lovelace, mathematician")),
        ]);
    }
}

mod empty {
    use super::*;

    /// Says what to do
    #[test]
    fn says_what_to_do() {
        play(Story::Empty, vec![
            see("It says why it is empty").check(C::shows("No messages")).check(C::shows("When someone writes to you, it shows here.")),
            s("click:Compose", "Do what it offers").check(C::text("#Ids::Value", "Composing")),
        ]);
    }
}

mod description_list {
    use super::*;

    /// Labels and values
    #[test]
    fn labels_and_values() {
        play(Story::DescriptionList, [
            vec![
                see("Each label with its value").check(C::shows("Born")).check(C::shows("1815")),
                s("click:#Arg::Vertical", "Values under their labels").check(C::checked("#Arg::Vertical", true)).check(C::shows("The first program")),
                s("click:1", "One column").check(C::selected("1")),
            ],
            code_says(&[".columns(1)", ".vertical()"]),
        ].concat());
    }
}

mod carousel {
    use super::*;

    /// Arrows move and stop at the ends
    #[test]
    fn arrows_move_and_stop_at_the_ends() {
        play(Story::Carousel, vec![
            see("The first slide").check(C::text("#Ids::Value", "Slide 1")).check(C::shows("Mountains")),
            s("click:@Next", "Go to the next").check(C::text("#Ids::Value", "Slide 2")),
            s("click:@Next", "And the last").check(C::text("#Ids::Value", "Slide 3")),
            s("click:@Next", "At the end it stops").check(C::text("#Ids::Value", "Slide 3")),
            s("click:@Previous", "Back one").check(C::text("#Ids::Value", "Slide 2")),
        ]);
    }

    /// Looping goes around
    #[test]
    fn looping_goes_around() {
        play(Story::Carousel, [
            vec![
                s("click:#Arg::Looping", "Let it loop").check(C::checked("#Arg::Looping", true)),
                s("click:@Previous", "Back from the first: the last").check(C::text("#Ids::Value", "Slide 3")),
                s("click:@Next", "On from the last: the first").check(C::text("#Ids::Value", "Slide 1")),
            ],
            code_says(&[".looping()"]),
        ].concat());
    }

    /// Vertical
    #[test]
    fn vertical() {
        play(Story::Carousel, [
            vec![
                s("click:#Arg::Vertical", "Stack the slides").check(C::checked("#Arg::Vertical", true)),
                s("click:@Next", "Its arrows still move").check(C::text("#Ids::Value", "Slide 2")),
            ],
            code_says(&[".vertical()"]),
        ].concat());
    }
}

mod chart {
    use super::*;

    /// Every kind draws
    #[test]
    fn every_kind_draws() {
        play(Story::Chart, [
            vec![
                see("Bars, named for a reader").check(C::shows("@Chart")),
                s("click:Lines", "Lines").check(C::selected("Lines")).check(C::shows("@Chart")),
                s("click:Areas", "Areas").check(C::shows("@Chart")),
                s("click:Pie", "A pie").check(C::shows("@Chart")),
                s("click:Radar", "A radar").check(C::shows("@Chart")),
                s("click:Flow", "A flow between stages").check(C::selected("Flow")),
            ],
            code_says(&["Sankey::new"]),
        ].concat());
    }
}

mod markdown {
    use super::*;

    /// Blocks are what they are
    #[test]
    fn blocks_are_what_they_are() {
        play(Story::Markdown, vec![
            see("Headings, marks, lists, a quote, a table and code").check(C::shows("Release notes")).check(C::shows("What is new"))
                .check(C::shows("nested lists too")).check(C::shows("Quotes, set off by a rule.")).check(C::shows("600 lines")),
            see("An image the app has is a picture, named by its words").check(C::shows("@A gradient from blue to violet")),
            see("Task items show their boxes").check(C::checked("Write the parser", true)).check(C::checked("Color the syntax", false)),
        ]);
    }

    /// A link reports its address
    #[test]
    fn a_link_reports_its_address() {
        play(Story::Markdown, vec![
            s("click:Read the guide", "Click the link").check(C::text("#Ids::Value", "Opened https://example.com/guide")),
        ]);
    }

    /// Alerts, footnotes and strikes
    #[test]
    fn alerts_footnotes_and_strikes() {
        play(Story::Markdown, vec![
            see("A quote marked [!NOTE] is a note").check(C::shows("Note")).check(C::shows("Alerts are quotes with a kind.")),
            see("And [!WARNING] a warning").check(C::shows("Warning")).check(C::shows("Old themes need a new token.")),
            see("A Hebrew paragraph, read right to left").check(C::shows("עברית נקראת מימין לשמאל, וכל פסקה בכיוון שלה.")),
            see("A Hebrew list item and quote, their marker and bar on the right").check(C::shows("רשימה: הסימן בצד ימין")).check(C::shows("ציטוט: הקו בצד ימין")),
            see("And [!CAUTION] a caution").check(C::shows("Caution")).check(C::shows("Back up before you upgrade.")),
            see("A footnote's mark, and the note at the end").check(C::contains("#Ids::Subject", "[spec]")).check(C::contains("#Ids::Subject", "CommonMark 0.31, with GitHub's extensions.")),
            see("One tilde strikes, as two do").check(C::contains("#Ids::Subject", "one tilde")).check(C::hides("~one tilde~")),
        ]);
    }

    /// Streaming in
    #[test]
    fn streaming_in() {
        play(Story::Markdown, [
            vec![
                s("click:#Arg::Cut", "Cut the source mid-way, as a stream arriving").check(C::checked("#Arg::Cut", true))
                    .check(C::shows("Release notes")).check(C::hides("600 lines")),
                s("click:#Arg::Cut", "All of it again").check(C::shows("600 lines")),
                s("click:#Arg::Source", "Into the source"),
                s("key:ctrl-End", "To its end"),
                s("type:\n\nStill **arriv", "A bold that has not closed yet: shown bold already").check(C::contains("#Ids::Subject", "Still arriv")),
                s("click:#Arg::ClosePartial", "Leave the marks open").check(C::checked("#Arg::ClosePartial", false)).check(C::contains("#Ids::Subject", "Still **arriv")),
            ],
            code_says(&[".close_partial(false)"]),
        ].concat());
    }

    /// Select its text
    #[test]
    fn select_its_text() {
        play(Story::Markdown, vec![
            see("Nothing selected").check(C::text("#Ids::Count", "Nothing selected")),
            s("click:Select the title", "The app selects the title's words").check(C::text("#Ids::Count", "Selected: Release notes")),
            s("click:Alerts are quotes with a kind.", "A press on other words clears it").check(C::text("#Ids::Count", "Nothing selected")),
        ]);
    }

    /// Edits show as typed
    #[test]
    fn edits_show_as_typed() {
        play(Story::Markdown, vec![
            s("click:#Arg::Source", "Into the source").check(C::focused("#Arg::Source")),
            s("key:ctrl-End", "To its end"),
            s("type:\n\n## Typed heading", "Write a heading").check(C::shows("Typed heading")),
        ]);
    }
}

mod diff_view {
    use super::*;

    /// Unified, then side by side
    #[test]
    fn unified_then_side_by_side() {
        play(Story::DiffView, [
            vec![
                see("Unified: each side's line number, then the code").check(C::shows("Old line")).check(C::shows("New line")).check(C::shows("Changes: 2")),
                s("click:Side by side", "Side by side: the before text on the left").check(C::selected("Side by side")).check(C::shows("Before")),
            ],
            code_says(&["DiffMode::SideBySide", ".structural(true)"]),
        ].concat());
    }

    /// From change to change by key
    #[test]
    fn from_change_to_change_by_key() {
        play(Story::DiffView, vec![
            s("click:Old line", "Into the diff").check(C::focused("@Changes")),
            s("key:n", "The next change").check(C::shows("Change 1 of 2")),
            s("key:F7", "F7 too").check(C::shows("Change 2 of 2")),
            s("key:shift-F7", "Shift+F7 goes back").check(C::shows("Change 1 of 2")),
        ]);
    }

    /// A folded stretch opens
    #[test]
    fn a_folded_stretch_opens() {
        play(Story::DiffView, vec![
            s("click:JSON change", "The JSON change: its last lines folded").check(C::shows("Show 6 unchanged lines")),
            s("click:Show 6 unchanged lines", "Open the fold").check(C::contains("#Ids::Subject", "aarch64-apple-ios")),
        ]);
    }

    /// Live editing diffs as you type
    #[test]
    fn live_editing_diffs_as_you_type() {
        play(Story::DiffView, [
            vec![
                s("click:JSON change", "The JSON change"),
                s("click:#Arg::LiveEdit", "Edit the after text").check(C::checked("#Arg::LiveEdit", true)),
                s("click:@After", "Into the editor"),
                s("key:ctrl-End", "To its end"),
                s("type:\n", "A new last line").check(C::shows("Changes: 5")),
            ],
            code_says(&[".live(true)"]),
        ].concat());
    }

    /// Colors by another language, and the line diff alone
    #[test]
    fn colors_by_another_language_and_the_line_diff_alone() {
        play(Story::DiffView, [
            vec![
                s("click:JSON", "Color it as JSON").check(C::selected("JSON")),
                s("click:Plain text", "No colors").check(C::selected("Plain text")),
                s("click:Rust", "As Rust again").check(C::selected("Rust")),
                s("click:#Arg::Structural", "By lines, not syntax").check(C::checked("#Arg::Structural", false)).check(C::shows("Changes: 2")),
            ],
            code_says(&[".language(Language::Rust)"]),
        ].concat());
    }
}
