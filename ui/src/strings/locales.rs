//! Typed, scoped locale installation. A language file contains one catalog
//! section per message family. Only the selected fallback chain is parsed.
use super::{Catalog, Layered, Schema, SharedStrings, validate_section};
use crate::{env, intl::Language, name::Message, rx, style};
use alloc::{collections::BTreeMap, format, rc::Rc, string::String, vec::Vec};
use core::{
    any::{Any, TypeId},
    cell::{Cell, RefCell},
    marker::PhantomData,
};

type Table = BTreeMap<TypeId, Rc<dyn Any>>;
type Section<'a> = (&'static str, &'a str);

/// One typed message family in a root, shared by tools and runtime loading.
pub struct Namespace {
    /// Stable catalog header.
    pub name: &'static str,
    /// Source text, fields, additional parts and source stamps.
    pub messages: &'static [Schema],
    check: fn(&str, &str, &str, usize) -> Vec<String>,
    load: fn(&mut Table, &'static str, &[Section<'_>]),
}

impl Namespace {
    #[doc(hidden)]
    pub fn of<M: Message>(name: &'static str) -> Self {
        Self {
            name,
            messages: M::schema(),
            check: validate_section::<M>,
            load: |table, name, sections| {
                let mut strings: SharedStrings<M> = Rc::new(super::English);
                for &(tag, section) in sections.iter().rev() {
                    let own = Rc::new(Catalog::<M>::embedded(section, name, tag));
                    strings = Rc::new(Layered { base: strings, own });
                }
                table.insert(TypeId::of::<M>(), Rc::new(strings));
            },
        }
    }
}

type Sections<'a> = BTreeMap<&'a str, (usize, &'a str)>;

fn sections<'a>(source: &'a str, problems: &mut Vec<String>) -> Sections<'a> {
    let mut result = BTreeMap::new();
    let mut start = None;
    let mut offset = 0;
    for (i, line) in source.split_inclusive('\n').enumerate() {
        if let Some(header) = line.strip_prefix("# catalog ") {
            if let Some((name, number, from)) = start.take() {
                result.insert(name, (number, &source[from..offset]));
            }
            let name = header.split_whitespace().next().unwrap_or("");
            if result.contains_key(name) {
                problems.push(format!("line {}: duplicate catalog {name}", i + 1));
            }
            start = Some((name, i + 1, offset));
        } else if start.is_none() && !line.trim().is_empty() && !line.starts_with('#') {
            problems.push(format!("line {}: entry outside a catalog", i + 1));
        }
        offset += line.len();
    }
    if let Some((name, number, from)) = start {
        result.insert(name, (number, &source[from..]));
    }
    result
}

/// Check every namespace, including entries that no current screen shows.
pub fn check_catalog<M: Message>(tag: &str, source: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut parts = sections(source, &mut problems);
    for family in M::namespaces() {
        let name = family.name;
        match parts.remove(name) {
            Some((line, section)) => problems.extend((family.check)(section, name, tag, line)),
            None => problems.push(format!("missing catalog {name} {tag}")),
        }
    }
    for (name, (line, _)) in parts {
        problems.push(format!("line {line}: unknown catalog {name}"));
    }
    problems
}

/// A locale registry for a typed message root. The source language uses
/// the messages themselves. Regional overrides may supply partial catalogs.
pub struct Locales<M> {
    source: &'static str,
    files: BTreeMap<&'static str, Sections<'static>>,
    fonts: BTreeMap<&'static str, &'static [u8]>,
    marker: PhantomData<fn() -> M>,
}

impl<M: Message> Locales<M> {
    /// The source tag, usually "en". Use canonical BCP 47 tags.
    pub fn new(source: &'static str) -> Self {
        assert_eq!(
            Language::parse(source)
                .expect("invalid source locale")
                .tag(),
            source
        );
        Self {
            source,
            files: BTreeMap::new(),
            fonts: BTreeMap::new(),
            marker: PhantomData,
        }
    }

    /// Register an embedded language file. Check completeness separately
    /// with the root's `check_catalog` when shipping complete translations.
    pub fn include(mut self, tag: &'static str, source: &'static str) -> Self {
        assert_eq!(
            Language::parse(tag).expect("invalid catalog locale").tag(),
            tag
        );
        assert!(
            tag != self.source && !self.files.contains_key(tag),
            "duplicate locale {tag}"
        );
        let mut problems = Vec::new();
        let parts = sections(source, &mut problems);
        assert!(problems.is_empty(), "{tag}: {problems:?}");
        self.files.insert(tag, parts);
        self
    }

    /// Add an OpenType fallback to the window for a script, e.g. "Arab".
    /// Register each script once. Mixed-script data needs all faces available.
    pub fn fallback_font(mut self, script: &'static str, bytes: &'static [u8]) -> Self {
        assert!(
            script.len() == 4 && script.bytes().all(|b| b.is_ascii_alphabetic()),
            "expected ISO 15924 script code"
        );
        assert!(
            self.fonts.insert(script, bytes).is_none(),
            "duplicate fallback for {script}"
        );
        self
    }

    /// Most specific available catalog first, followed by the source language.
    pub fn fallback_chain(&self, requested: &Language) -> Vec<&'static str> {
        let mut tags = Vec::new();
        for lang in requested.chain() {
            let tag = lang.tag();
            if tag == self.source {
                break;
            }
            if let Some((&key, _)) = self.files.get_key_value(tag.as_str()) {
                tags.push(key);
            }
        }
        tags.push(self.source);
        tags
    }

    fn resolve(
        &self,
        request: &Language,
        cache: &mut BTreeMap<&'static str, Rc<Table>>,
    ) -> Selection {
        let chain = self.fallback_chain(request);
        let tag = chain[0];
        let table = cache.entry(tag).or_insert_with(|| {
            let mut table = Table::new();
            if tag != self.source {
                for family in M::namespaces() {
                    let parts: Vec<_> = chain
                        .iter()
                        .filter_map(|&tag| {
                            let &(_, section) = self.files.get(tag)?.get(family.name)?;
                            Some((tag, section))
                        })
                        .collect();
                    (family.load)(&mut table, family.name, &parts);
                }
            }
            Rc::new(table)
        });
        Selection {
            tag: (tag != self.source).then_some(tag),
            table: table.clone(),
        }
    }

    /// Mount once. A change invalidates readers of messages and regional
    /// formatting, preserving the state and identity of mounted children.
    pub fn provide<'b, V: rx::IntoView<'b>>(
        self,
        selected: impl Fn(&rx::Ctx<'b>) -> Language + 'b,
        children: impl FnOnce(&mut rx::Ui<'b>) -> V + 'b,
    ) -> rx::View<'b> {
        rx::view(move |cx| {
            for (&script, &font) in &self.fonts {
                assert!(
                    crate::text::add_font(font),
                    "invalid fallback font for {script}"
                );
            }
            let choice = cx.derive(move |cx| (selected(cx), env::get(cx, env::Locale)));
            let (request, mode) = cx[choice].clone();
            let mut cache = BTreeMap::new();
            let initial = self.resolve(&request, &mut cache);
            let mut layout = style::layout_defaults();
            layout.dir = direction(initial.tag.unwrap_or(self.source), mode);
            layout.dir_auto = false;
            let scope = style::new_scope(layout);
            let region = Rc::new(RefCell::new(request.clone()));
            let revision = cx.input(0u64);
            let live = Rc::new(Active {
                current: RefCell::new(initial),
                revision: Cell::new(u64::from(scope.id) << 32),
            });
            let mut previous = (request, mode);
            rx::provide_with(style::ScopedLayout(scope), move |cx| {
                let state = live.clone();
                let formatting = region.clone();
                cx.effect(
                    move |cx| cx[choice].clone(),
                    move |cx, next| {
                        if previous == next {
                            return;
                        }
                        let selection = self.resolve(&next.0, &mut cache);
                        let dir = direction(selection.tag.unwrap_or(self.source), next.1);
                        *formatting.borrow_mut() = next.0.clone();
                        *state.current.borrow_mut() = selection;
                        state.revision.set(state.revision.get().wrapping_add(1));
                        previous = next;
                        style::set_scope_direction(scope.id, dir);
                        cx[revision] += 1;
                    },
                );
                rx::provide_with(crate::intl::live_region(region), move |_| {
                    rx::provide_with(live, move |_| {
                        env::provide_rule(Clock, move |cx| cx[revision], children)
                    })
                })
            })
        })
    }
}

fn direction(tag: &str, mode: super::Locale) -> style::Dir {
    if super::right_to_left(tag) || mode == super::Locale::PseudoRtl {
        style::Dir::Rtl
    } else {
        style::Dir::Ltr
    }
}

struct Selection {
    tag: Option<&'static str>,
    table: Rc<Table>,
}
struct Active {
    current: RefCell<Selection>,
    revision: Cell<u64>,
}

pub(super) fn active_strings<M: Message>() -> Option<SharedStrings<M>> {
    note_locale_read();
    rx::with_context::<Rc<Active>, _>(|active| {
        active
            .current
            .borrow()
            .table
            .get(&TypeId::of::<M>())?
            .downcast_ref::<SharedStrings<M>>()
            .cloned()
    })
    .flatten()
}

pub(super) fn active_tag() -> Option<&'static str> {
    rx::with_context::<Rc<Active>, _>(|active| active.current.borrow().tag).flatten()
}

pub(crate) fn locale_revision() -> u64 {
    note_locale_read();
    rx::with_context::<Rc<Active>, _>(|active| active.revision.get()).unwrap_or_default()
}

pub(crate) fn has_locale_scope() -> bool {
    rx::context::<Rc<Active>>().is_some()
}

struct Clock;
impl env::EnvKey for Clock {
    type Value = u64;
    fn default() -> u64 {
        0
    }
}

crate::local::ui_local! {
    static READ: Cell<bool> = const { Cell::new(false) };
}
pub(crate) fn note_locale_read() {
    READ.with(|read| read.set(true));
}

/// Record ambient reads in this computation only. A nested derived value
/// owns its dependencies and the caller already tracks that derived value.
pub(crate) fn track_locale_reads<T>(cx: &rx::Ctx<'_>, f: impl FnOnce() -> T) -> T {
    let before = READ.with(|read| read.replace(false));
    let result = f();
    if READ.with(|read| read.replace(before)) {
        env::get(cx, Clock);
    }
    result
}

// A partial refinement must consult the active catalog when a message is
// requested. Capturing the resolved catalog at mount would freeze its fallback.
struct RefinementBase<M>(SharedStrings<M>);
impl<M: Message> super::Strings<M> for RefinementBase<M> {
    fn text(&self, message: &M) -> String {
        active_strings::<M>()
            .as_ref()
            .unwrap_or(&self.0)
            .text(message)
    }
    fn part(&self, message: &M, part: super::MessagePart) -> Option<String> {
        active_strings::<M>()
            .as_ref()
            .unwrap_or(&self.0)
            .part(message, part)
    }
    fn language(&self) -> Option<&'static str> {
        active_strings::<M>().as_ref().unwrap_or(&self.0).language()
    }
}

pub(super) fn refinement_base<M: Message>(base: SharedStrings<M>) -> SharedStrings<M> {
    if has_locale_scope() {
        Rc::new(RefinementBase(base))
    } else {
        base
    }
}

impl<'b> rx::Ui<'b> {
    /// A localized initial value for an editable field. Follows locale
    /// changes until edited, including if the user later restores the
    /// original spelling. Use a plain input for user or server data.
    pub fn translated_input(&mut self, message: impl Message) -> rx::Input<'b, String> {
        self.translated_seed(message).0
    }

    /// The editable value and its display text. The latter keeps the typed
    /// message key until the first edit, then becomes user data permanently.
    pub fn translated_draft(
        &mut self,
        message: impl Message,
    ) -> (rx::Input<'b, String>, rx::Derived<'b, rx::Text>) {
        let (value, seed) = self.translated_seed(message.clone());
        let display = self.derive(move |cx| {
            if cx[seed].is_some() {
                rx::Text::from(message.clone())
            } else {
                rx::Text::data(cx[value].clone())
            }
        });
        (value, display)
    }

    fn translated_seed(
        &mut self,
        message: impl Message,
    ) -> (rx::Input<'b, String>, rx::Input<'b, Option<String>>) {
        let initial = super::text(&message);
        let value = self.input(initial.clone());
        let seed = self.input(Some(initial));
        let translation = self.derive(move |_| super::text(&message));
        self.effect(
            move |cx| {
                cx[seed]
                    .as_ref()
                    .map(|old| (cx[value] == *old, cx[translation] != *old))
            },
            move |cx, state| match state {
                Some((false, _)) => cx[seed] = None,
                Some((true, true)) => {
                    cx[value] = cx[translation].clone();
                    cx[seed] = Some(cx[translation].clone());
                }
                _ => {}
            },
        );
        (value, seed)
    }
}
