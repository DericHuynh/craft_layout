//! A draft shared by inline labels, table cells and rename controls.
use super::*;
use crate::events::Key;
use crate::name::Part;
use crate::rx::{self, Text};
use core::future::Future;
use core::pin::Pin;

/// Changes made during an edit. The owner publishes the draft only on success.
#[derive(Clone, Debug, PartialEq)]
pub struct EditSession {
    original: String,
    /// Text under edit.
    pub draft: String,
    /// Validation or persistence failure, shown with the draft.
    pub error: Option<Text>,
    /// A save is in flight.
    pub saving: bool,
}

impl EditSession {
    /// Begin with a snapshot of the current value.
    pub fn new(initial: impl Into<String>) -> Self {
        let original = initial.into();
        Self {
            draft: original.clone(),
            original,
            error: None,
            saving: false,
        }
    }
    /// Value at the start of the edit.
    pub fn original(&self) -> &str {
        &self.original
    }
    /// Whether the draft differs from the starting value.
    pub fn changed(&self) -> bool {
        self.draft != self.original
    }
    /// Discard local changes.
    pub fn cancel(&mut self) {
        self.draft.clone_from(&self.original);
        self.error = None;
        self.saving = false;
    }
    /// Update the error and return whether the draft is ready to save.
    pub fn validate(&mut self, check: impl FnOnce(&str) -> Result<(), Text>) -> bool {
        self.error = check(&self.draft).err();
        self.error.is_none()
    }
}

type Save<'b> = dyn Fn(String) -> Pin<Box<dyn Future<Output = Result<(), Text>> + 'b>> + 'b;

/// A named value that becomes a single-line field. Enter saves, Escape
/// discards. Focus returns to the trigger on either outcome. Each edit
/// owns its field and undo history. A failed save preserves the draft.
pub struct Editable<'b> {
    metadata: crate::rx::Metadata,
    value: Binding<'b, String>,
    display: Option<Box<dyn Fn(&str) -> Text + 'b>>,
    label: Text,
    save: Text,
    cancel: Text,
    editing: Option<Binding<'b, bool>>,
    check: Option<Box<dyn Fn(&str) -> Result<(), Text> + 'b>>,
    persist: Option<Box<Save<'b>>>,
    committed: Option<Box<dyn Fn(&mut Ui<'b>, &str) + 'b>>,
    cancelled: Option<Box<dyn Fn(&mut Ui<'b>) + 'b>>,
    tab: bool,
    isolate_presses: bool,
    tabbed: Option<Box<dyn Fn(&mut Ui<'b>, bool) + 'b>>,
    disabled: Option<Prop<'b, bool>>,
    id: Option<crate::name::NameId>,
    style: StyleRefinement,
}

impl<'b> Editable<'b> {
    /// Bind a value and supply translated field and action labels.
    pub fn new(
        value: impl IntoBinding<'b, String>,
        label: impl Into<Text>,
        save: impl Into<Text>,
        cancel: impl Into<Text>,
    ) -> Self {
        Self {
            metadata: Default::default(),
            value: value.into_binding(),
            display: None,
            label: label.into(),
            save: save.into(),
            cancel: cancel.into(),
            editing: None,
            check: None,
            persist: None,
            committed: None,
            cancelled: None,
            tab: false,
            isolate_presses: false,
            tabbed: None,
            disabled: None,
            id: None,
            style: StyleRefinement::default(),
        }
    }
    /// Format a nonempty committed value for the trigger. Editing always uses
    /// the stored string, with no decoration or message formatting.
    pub fn display_with(mut self, display: impl Fn(&str) -> Text + 'b) -> Self {
        self.display = Some(Box::new(display));
        self
    }
    /// Bind whether this editor is open. Closing drops pending work.
    pub fn editing(mut self, editing: impl IntoBinding<'b, bool>) -> Self {
        self.editing = Some(editing.into_binding());
        self
    }
    /// Verify the draft before writing it or starting a save.
    pub fn validate(mut self, check: impl Fn(&str) -> Result<(), Text> + 'b) -> Self {
        self.check = Some(Box::new(check));
        self
    }
    /// Save before publishing the new value. The future belongs to this
    /// edit and is dropped when cancelled or unmounted.
    pub fn save_with<F: Future<Output = Result<(), Text>> + 'b>(
        mut self,
        save: impl Fn(String) -> F + 'b,
    ) -> Self {
        self.persist = Some(Box::new(move |value| Box::pin(save(value))));
        self
    }
    /// Called once after a successful save.
    pub fn on_commit(mut self, f: impl Fn(&mut Ui<'b>, &str) + 'b) -> Self {
        self.committed = Some(Box::new(f));
        self
    }
    /// Called on Escape or the cancel button.
    pub fn on_cancel(mut self, f: impl Fn(&mut Ui<'b>) + 'b) -> Self {
        self.cancelled = Some(Box::new(f));
        self
    }
    // Keep clicks on the editor out of the enclosing row's selection logic.
    pub(super) fn isolate_presses(mut self) -> Self {
        self.isolate_presses = true;
        self
    }
    /// Commit and let a containing grid choose the next editor. The flag
    /// is true for Shift+Tab. Validation failures leave the editor open.
    pub fn on_tab(mut self, f: impl Fn(&mut Ui<'b>, bool) + 'b) -> Self {
        self.tabbed = Some(Box::new(f));
        self.commit_on_tab()
    }
    /// Commit before Tab or Shift+Tab moves to the next cell. An error
    /// keeps focus in the field. An async save must finish before leaving.
    pub fn commit_on_tab(mut self) -> Self {
        self.tab = true;
        self
    }
}

impl Styled for Editable<'_> {
    fn style_mut(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
impl Control for Editable<'_> {
    fn id_slot(&mut self) -> &mut Option<crate::name::NameId> {
        &mut self.id
    }
}
impl<'b> Disable<'b> for Editable<'b> {
    fn disabled_slot(&mut self) -> &mut Option<Prop<'b, bool>> {
        &mut self.disabled
    }
}

accessible!(Editable, metadata);

impl<'b> rx::Component<'b> for Editable<'b> {
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b> {
        let Editable { metadata,
            value,
            display,
            label,
            save,
            cancel,
            editing,
            check,
            persist,
            committed,
            cancelled,
            tabbed,
            isolate_presses,
            tab,
            disabled,
            id,
            style,
        } = self;
        let display = display.map(|f| &**cx.alloc(f));
        let open = cx.bound_or(editing, false);
        let value = cx.place(value);
        let disabled = cx.disabled_flag(disabled);
        let this = cx.this();
        let restore = cx.input(false);
        let edit_label = label.clone();
        let fallback = label.clone();
        let owns_tab = tabbed.is_some();
        let complete = &*cx.alloc(
            move |cx: &mut Ui<'b>, draft: Option<String>, by_tab: Option<bool>| {
                if !cx[open] {
                    return;
                }
                cx[restore] = by_tab.is_none();
                cx[open] = false;
                if let Some(draft) = draft {
                    cx[value] = draft.clone();
                    if let Some(f) = &committed {
                        f(cx, &draft);
                    }
                    if let (Some(f), Some(backwards)) = (&tabbed, by_tab) {
                        f(cx, backwards);
                    }
                } else if let Some(f) = &cancelled {
                    f(cx);
                }
            },
        );
        let check = check.map(|f| &**cx.alloc(f));
        let persist = persist.map(|f| &**cx.alloc(f));
        // Only named controls own a part namespace. Multiple unnamed
        // inline editors often share the same ancestor (e.g. a grid).
        let named = id.is_some();
        let actions = EditActions {
            named,
            owns_tab,
            this,
            complete,
            check,
            persist,
            edit_label,
            save,
            cancel,
            tab,
            disabled,
        };
        let body = rx::show(move |cx| cx[open])
            .then(move |row| {
                let initial = rx::outer(row.cx)[value].clone();
                actions.form(row.cx, initial)
            })
            .otherwise(move |row| {
                let fallback = fallback.clone();
                let trigger = Button::blank().ghost();
                let trigger = if named {
                    trigger.part(Part::Trigger)
                } else {
                    trigger
                };
                let trigger = trigger
                    .label_with(move |cx| {
                        let text = &rx::outer(cx)[value];
                        if text.is_empty() {
                            fallback.clone()
                        } else if let Some(display) = display {
                            display(text)
                        } else {
                            Text::data(text.clone())
                        }
                    })
                    .disabled(move |cx| disabled.holds(rx::outer(cx)))
                    .on_click(move |cx| {
                        rx::enter(cx, this, move |cx| cx[open] = true);
                    });
                if row.cx[restore] {
                    trigger.auto_focus().into()
                } else {
                    trigger.into()
                }
            });
        let mut root = div()
            .named(id)
            .role(Role::Group)
            .aria_label(label)
            .child(body);
        if isolate_presses {
            root = root
                .on(rx::MouseDown(crate::events::MouseButton::Left), |_, e| e.stop_propagation())
                .on(rx::Click, |_, e| e.stop_propagation());
        }
        root.style.refine(&style);
        metadata.apply(root)
    }
}

struct EditActions<'b> {
    named: bool,
    owns_tab: bool,
    this: Option<rx::Scope<'b>>,
    complete: &'b dyn Fn(&mut Ui<'b>, Option<String>, Option<bool>),
    check: Option<&'b dyn Fn(&str) -> Result<(), Text>>,
    persist: Option<&'b Save<'b>>,
    edit_label: Text,
    save: Text,
    cancel: Text,
    tab: bool,
    disabled: Flag<'b>,
}

impl<'b> EditActions<'b> {
    fn form<'c>(&self, cx: &mut Ui<'c>, initial: String) -> View<'c>
    where
        'b: 'c,
    {
        let Self {
            this,
            complete,
            check,
            persist,
            named,
            owns_tab,
            ref edit_label,
            ref save,
            ref cancel,
            tab,
            disabled,
        } = *self;
        let session = cx.input(EditSession::new(initial));
        let slot = cx.node_ref();
        let finish = move |cx: &mut Ui<'c>, draft, by_tab| {
            rx::enter(cx, this, move |cx| complete(cx, draft, by_tab));
        };
        let save_draft = move |cx: &mut Ui<'c>, by_tab: Option<bool>| {
            if disabled.holds(rx::outer(cx)) || cx[session].saving {
                return false;
            }
            if let Some(check) = check
                && !cx[session].validate(check)
            {
                if let Some(field) = cx[slot] {
                    field.focus_within();
                }
                return false;
            }
            let draft = cx[session].draft.clone();
            if let Some(persist) = persist {
                cx[session].saving = true;
                cx[session].error = None;
                cx.task(persist(draft.clone()), move |cx, result| {
                    cx[session].saving = false;
                    match result {
                        Ok(()) => finish(cx, Some(draft), by_tab.filter(|_| owns_tab)),
                        Err(error) => {
                            cx[session].error = Some(error);
                            if let Some(field) = cx[slot] {
                                field.focus_within();
                            }
                        }
                    }
                });
                return false;
            }
            finish(cx, Some(draft), by_tab);
            !owns_tab
        };
        let input = TextInput::new(Binding::split(
            move |cx| cx[session].draft.clone(),
            move |cx, draft| {
                cx[session].draft = draft;
                cx[session].error = None;
            },
        ))
        .auto_focus()
        .disabled(move |cx| disabled.holds(rx::outer(cx)))
        .read_only_with(move |cx| cx[session].saving)
        .on_submit(move |cx| {
            save_draft(cx, None);
        });
        let field =
            Field::new(edit_label.clone(), input).error(move |cx| cx[session].error.clone());
        let content = rx::column().gap_2();
        let content = if named {
            content.part(Part::Content)
        } else {
            content
        };
        let button = |label: &Text, part| {
            let button = Button::new(label.clone());
            if named { button.part(part) } else { button }
        };
        content
            .node_ref(slot)
            .state(State::Busy, move |cx| cx[session].saving)
            .on(rx::KeyDown, move |cx, event| {
                if event.key == Key::Escape {
                    event.stop_propagation();
                    finish(cx, None, None);
                }
            })
            .child(div().child(field).on(rx::KeyDown, move |cx, event| {
                let m = event.modifiers;
                if tab
                    && event.key == Key::Tab
                    && !(m.control || m.alt || m.platform)
                    && !save_draft(cx, Some(m.shift))
                {
                    event.stop_propagation();
                }
            }))
            .child(
                rx::row()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        button(save, Part::Ok)
                            .primary()
                            .disabled(move |cx| disabled.holds(rx::outer(cx)))
                            .loading(move |cx| cx[session].saving)
                            .on_click(move |cx| {
                                save_draft(cx, None);
                            }),
                    )
                    .child(button(cancel, Part::Cancel).on_click(move |cx| finish(cx, None, None))),
            )
            .into()
    }
}

controls! { { Editable => value(String): value } }
