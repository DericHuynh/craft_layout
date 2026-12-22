use super::{Binding, Ctx, IntoBinding, Labeled, List, ListSection, Ui};
use crate::style::{StyleRefinement, Styled};
use crate::rx::Text;
#[allow(unused_imports)]
use crate::alloc_prelude::*;
use alloc::boxed::Box;
use alloc::vec::Vec;

/// What a command does.
enum Run<'b> {
    Call(Box<dyn Fn(&mut Ui<'b>) + 'b>),
    Action(crate::name::NameId),
}

/// A command in a [`CommandPalette`].
pub struct Command<'b> {
    label: Text,
    run: Run<'b>,
    keywords: Vec<Text>,
    disabled: bool,
    checked: Option<Box<dyn Fn(&Ctx<'b>) -> bool + 'b>>,
    shortcut: Option<crate::keymap::Shortcut>,
    icon: Option<crate::components::IconName>,
    subtitle: Option<Text>,
}

impl<'b> Command<'b> {
    /// A command that runs `f`.
    pub fn new(label: impl Into<Text>, f: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        Command { label: label.into(), run: Run::Call(Box::new(f)), keywords: Vec::new(), disabled: false, checked: None, shortcut: None, icon: None, subtitle: None }
    }
    /// A command named by its action's own words ([`NamedAction`](crate::rx::NamedAction)),
    /// running it and showing its shortcut; disabled while it is not
    /// available (`cx.enable`).
    pub fn of(action: impl crate::rx::NamedAction) -> Self {
        let icon = action.icon();
        let mut command = Command::action(action.label(), action);
        command.icon = icon;
        command
    }
    /// A command that runs `action` (`keymap::Action`), showing its
    /// shortcut; disabled while it is not available (`cx.enable`).
    pub fn action(label: impl Into<Text>, action: impl crate::keymap::Action) -> Self {
        let shortcut = crate::keymap::shortcut_for(action.clone());
        Command { label: label.into(), run: Run::Action(crate::name::intern(&action)), keywords: Vec::new(), disabled: false, checked: None, shortcut, icon: None, subtitle: None }
    }
    /// More words a search finds it by.
    pub fn keywords(mut self, words: impl IntoIterator<Item = impl Into<Text>>) -> Self { self.keywords.extend(words.into_iter().map(Into::into)); self }
    /// Shown, but not run.
    pub fn disabled(mut self) -> Self { self.disabled = true; self }
    /// A check before it while `f` holds (a setting the command toggles).
    pub fn checked(mut self, f: impl Fn(&Ctx<'b>) -> bool + 'b) -> Self { self.checked = Some(Box::new(f)); self }
    /// A shortcut shown at its end (an action's own is shown already).
    pub fn shortcut(mut self, shortcut: crate::keymap::Shortcut) -> Self { self.shortcut = Some(shortcut); self }
    /// An icon before its label.
    pub fn icon(mut self, icon: crate::components::IconName) -> Self { self.icon = Some(icon); self }
    /// A line under its label saying more (where it goes, what it
    /// changes): read as its description, and found by the search.
    pub fn subtitle(mut self, text: impl Into<Text>) -> Self { self.subtitle = Some(text.into()); self }
}

/// A command palette.
///
/// A command palette, after the kit's `Command`: a dialog with a search
/// field over commands in groups. Typing narrows the commands (by label
/// or keywords) and highlights the first usable match; Up and Down move
/// the highlight past disabled commands, around the ends; Enter or a click
/// runs a command and closes the palette; Escape closes it.
///
/// A command runs a closure, or a keymap action (and shows its shortcut).
/// The app opens the palette by setting its `open` cell, from a button or
/// from a keymap action of its own.
pub struct CommandPalette<'b> {
    metadata: crate::rx::Metadata,
    open: Binding<'b, bool>,
    groups: Vec<(Option<Text>, Vec<Command<'b>>)>,
    placeholder: Text,
    name: Option<Text>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

/// Styles the palette's dialog card.
impl Styled for CommandPalette<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement { &mut self.style }
}

impl<'b> CommandPalette<'b> {
    /// A palette shown while `open` holds.
    pub fn new(open: impl IntoBinding<'b, bool>) -> Self {
        CommandPalette { metadata: Default::default(), open: open.into_binding(), groups: Vec::new(), placeholder: Text::from(crate::strings::KitMessage::CommandSearch), name: None, id: None, style: StyleRefinement::default() }
    }
    /// Append a named action to the current unheaded group.
    pub fn action(mut self, action: impl crate::rx::NamedAction) -> Self {
        if let Some((None, commands)) = self.groups.last_mut() {
            commands.push(Command::of(action));
            self
        } else {
            self.commands([Command::of(action)])
        }
    }
    /// Commands under no heading.
    pub fn commands(mut self, commands: impl IntoIterator<Item = Command<'b>>) -> Self { self.groups.push((None, commands.into_iter().collect())); self }
    /// Commands under `title`.
    pub fn group(mut self, title: impl Into<Text>, commands: impl IntoIterator<Item = Command<'b>>) -> Self { self.groups.push((Some(title.into()), commands.into_iter().collect())); self }
    /// What the search field shows while empty.
    pub fn placeholder(mut self, text: impl Into<Text>) -> Self { self.placeholder = text.into(); self }
}

accessible!(CommandPalette, metadata);

impl<'b> crate::rx::Component<'b> for CommandPalette<'b> {
    fn view(self, cx: &mut crate::rx::Ui<'b>) -> impl crate::rx::IntoView<'b> {
        let CommandPalette { metadata, open, groups, placeholder, name, id, style } = self;
        let open = cx.place(open);
        // Every command, by its index; the groups as sections of indices.
        let mut commands: Vec<Command<'b>> = Vec::new();
        let mut sections: Vec<ListSection<usize>> = Vec::new();
        for (title, group) in groups {
            let at = commands.len();
            sections.push(ListSection { title, items: (at..at + group.len()).collect() });
            commands.extend(group);
        }
        let commands: &'b [Command<'b>] = cx.alloc(commands);
        let sections: &'b [ListSection<usize>] = cx.alloc(sections);
        let this = cx.this();
        let mut dialog = super::Dialog::new(open).width(crate::style::px(520.0)).not_closable().keyboard(true)
            .label(name.unwrap_or_else(|| Text::from(crate::strings::KitMessage::Commands)))
            .content(move |cx| {
                // Each opening starts with an empty search and the first
                // command highlighted.
                let highlight = cx.input(None::<usize>);
                List::labeled(highlight, move |_, &i| commands[i].label.clone())
                    .sections(move |_| sections.to_vec())
                    .searchable()
                    .placeholder(placeholder.clone())
                    .follow_search()
                    .disabled_items(move |cx, &i| commands[i].disabled || matches!(commands[i].run, Run::Action(name) if !crate::rx::enabled(cx, name)))
                    .keywords(move |_, &i| commands[i].keywords.iter().cloned().chain(commands[i].subtitle.clone()).collect())
                    .icon(move |&i| commands[i].icon)
                    .subtitle(move |&i| commands[i].subtitle.clone())
                    .hint(move |&i| commands[i].shortcut.map(|keys| Text::data(keys.symbols())))
                    .checked(move |cx, &i| commands[i].checked.as_ref().is_some_and(|f| f(crate::rx::outer(cx))))
                    .on_confirm(move |cx, &i| {
                        cx[open] = false;
                        match &commands[i].run {
                            Run::Call(f) => { crate::rx::enter(cx, this, |cx| f(cx)); }
                            Run::Action(name) => crate::rx::queue_action(*name),
                        }
                    })
                    .into()
            });
        dialog.id = id;
        dialog.style_mut().refine(&style);
        dialog.metadata = metadata;
        dialog
    }
}


controls! {
    { CommandPalette => value(bool): open; id: id; label: name }
}
