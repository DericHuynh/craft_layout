//! Element properties as binding families (`reactive/FAMILIES.md` §3.7):
//! one family per kind of property, a slot per element's binding, one
//! delivery per family, in place of an effect per binding.

#[allow(unused_imports)]
use super::*;
use craft_planes::Bindings;
use crate::blame::Target;

type Family<T, D> = Bindings<T, At<D>, Brand<'static>>;

/// A binding's target, and the contexts it was built under: its family
/// enters them around its compute (`around`), so a compute is the
/// builder's box as it is, not a second box capturing them.
pub(super) struct At<D> {
    pub(super) to: D,
    contexts: super::context::Contexts,
    /// The template row it is of (`template::Row::NONE` if none): its
    /// computes are its site's, shared, and read the row's entry.
    pub(super) row: super::template::Row,
}

/// Runs a binding's compute under the contexts it was built in (marked as
/// a rule in debug builds).
fn around<D: Target>(at: &At<D>, compute: &mut dyn FnMut()) {
    let _rule = super::context::RuleRunning::enter();
    let _within = crate::blame::Within::new(at.to.el(), D::WHAT);
    super::template::in_row(at.row, || super::context::with_captured(&at.contexts, compute))
}

/// A built text's element and what its delivery last sent.
pub(super) struct TextTarget {
    pub(super) el: El,
    /// The subtree's theme, for its runs' colors.
    pub(super) own: Option<crate::theme::RxTheme>,
    /// Whether it last sent runs, and a message key.
    pub(super) had: TextPresence,
}

/// The root's binding families, one per kind of element property.
#[derive(Clone, Copy)]
pub(super) struct Families {
    pub(super) text: Family<(super::Text, u64), TextTarget>,
    pub(super) label: Family<super::Text, El>,
    pub(super) value_text: Family<super::Text, El>,
    pub(super) controls: Family<Option<crate::view::ElementRef>, El>,
    pub(super) label_source: Family<[Option<crate::view::ElementRef>; 2], El>,
    pub(super) description_source: Family<[Option<crate::view::ElementRef>; 2], El>,
    pub(super) details_source: Family<Option<crate::view::ElementRef>, El>,
    pub(super) description: Family<super::Text, El>,
    pub(super) role_description: Family<super::Text, El>,
    pub(super) value: Family<Option<[f32; 3]>, El>,
    pub(super) set_position: Family<Option<(usize, usize)>, El>,
    pub(super) structure: Family<crate::a11y::Structure, El>,
    pub(super) tab_stop: Family<bool, El>,
    pub(super) inert: Family<bool, El>,
    pub(super) state_bit: Family<bool, (El, u32)>,
    pub(super) state: Family<bool, (El, crate::a11y::State)>,
    pub(super) scroll_to: Family<(f32, f32), El>,
    pub(super) style: Family<StyleValue, StyleTarget>,
}

/// What a style rule computes: its refined style (shared by value), which
/// of its conditions hold, and the theme's version when it reads tokens.
pub(super) type StyleValue = (Rc<StyleRefinement>, u64, u64);

/// What an element's style rule resolves against, the same for every row
/// of a template's site: its subtree's layout rules and theme, and its
/// condition styles.
pub(super) struct StyleSite {
    pub(super) layout: Option<crate::style::ScopeRules>,
    pub(super) theme: Option<crate::theme::RxTheme>,
    pub(super) conditions: Rc<[StyleRefinement]>,
    /// The styles lately resolved, most recent first, by what they were
    /// resolved from: a refinement (shared, `template::style`, and held
    /// here, so its address is not reused), the conditions holding and the
    /// theme's version. A site's rows take a few of them, the same ones.
    pub(super) resolved: core::cell::RefCell<Vec<(Rc<StyleRefinement>, u64, u64, alloc::sync::Arc<Style>)>>,
}

/// The styles a site keeps resolved.
const RESOLVED_KEPT: usize = 8;

/// `style`, interned by the window's graph where it can be (shared with
/// an equal one an element holds), else alone.
pub(super) fn shared_style(style: Style) -> alloc::sync::Arc<Style> {
    let mut style = Some(style);
    crate::graph::peek(|graph| graph.intern_style(style.take().unwrap_or_default()))
        .unwrap_or_else(|| alloc::sync::Arc::new(style.take().unwrap_or_default()))
}

impl StyleSite {
    /// `refined` over the default under the subtree's layout, with the
    /// condition styles that `bits` hold over it.
    pub(super) fn resolve(&self, refined: &StyleRefinement, bits: u64) -> Style {
        let theme = self.theme.as_ref().map_or_else(crate::theme::current_theme, |t| t.now());
        let mut style = Style::default();
        style.layout = self.layout;
        refined.apply(&mut style, &theme);
        for (i, refinement) in self.conditions.iter().enumerate() {
            if bits >> i & 1 == 1 { refinement.apply(&mut style, &theme); }
        }
        style
    }

    /// [`resolve`](Self::resolve), shared: the same style for each row
    /// that resolves it from the same refinement, conditions and theme
    /// version (the theme is read only where it is tracked, so its
    /// version is part of what the rule gives).
    pub(super) fn resolve_shared(&self, refined: &Rc<StyleRefinement>, bits: u64, theme: u64) -> alloc::sync::Arc<Style> {
        let mut kept = self.resolved.borrow_mut();
        if let Some(i) = kept.iter().position(|(r, b, t, _)| Rc::ptr_eq(r, refined) && *b == bits && *t == theme) {
            let found = kept[i].3.clone();
            if i > 0 { kept[..=i].rotate_right(1); }
            return found;
        }
        let shared = shared_style(self.resolve(refined, bits));
        if kept.len() == RESOLVED_KEPT { kept.pop(); }
        kept.insert(0, (refined.clone(), bits, theme, shared.clone()));
        shared
    }
}

/// A template site's styled element: which of its conditions hold, and
/// whether it was made with the style its rule first gives (the site's
/// `StyleSite` is held once, by its delivery).
pub(super) struct StyleAt {
    pub(super) el: El,
    pub(super) holding: Option<Derived<'static, u64>>,
    pub(super) made_with: bool,
}

impl Target for StyleAt {
    fn el(&self) -> El { self.el }
    const WHAT: &'static str = "style";
}

/// A template's row table, and a site of it.
pub(super) type Table<'b> = craft_planes::RowTable<Brand<'b>>;
pub(super) type SiteOf<'b, T, D> = craft_planes::Site<T, D, Brand<'b>>;

/// A styled element: its site, which of its conditions hold (an output of
/// the layout family), and whether it was made with the style the rule
/// first gives (nothing to send then).
pub(super) struct StyleTarget {
    pub(super) el: El,
    pub(super) site: Rc<StyleSite>,
    pub(super) holding: Option<Derived<'static, u64>>,
    pub(super) made_with: bool,
}

crate::local::window_local! {
    static FAMILIES: core::cell::Cell<Option<Families>> = core::cell::Cell::new(None);
}

/// Makes the families with the root.
pub(super) fn install(root: &mut Ctx<'static>) {
    let families = Families {
        text: root.bindings_around(deliver_text, around),
        label: root.bindings_around(|_, at, text: &super::Text| {
            graph::set(at.to, graph::Attr::Label(text.graph_words(), text.key()));
        }, around),
        controls: root.bindings_around(|_, at, target: &Option<crate::view::ElementRef>| graph::set(at.to, graph::Attr::Controls(*target)), around),
        label_source: root.bindings_around(|_, at, targets: &[Option<crate::view::ElementRef>; 2]| graph::set(at.to, graph::Attr::LabelSource(*targets)), around),
        description_source: root.bindings_around(|_, at, targets: &[Option<crate::view::ElementRef>; 2]| graph::set(at.to, graph::Attr::DescriptionSource(*targets)), around),
        details_source: root.bindings_around(|_, at, target: &Option<crate::view::ElementRef>| graph::set(at.to, graph::Attr::DetailsSource(*target)), around),
        value_text: root.bindings_around(|_, at, text: &super::Text| graph::set(at.to, graph::Attr::ValueText(text.graph_value_text())), around),
        description: root.bindings_around(|_, at, text: &super::Text| graph::set(at.to, graph::Attr::Description(text.graph_words())), around),
        role_description: root.bindings_around(|_, at, text: &super::Text| graph::set(at.to, graph::Attr::RoleDescription(text.graph_words())), around),
        value: root.bindings_around(|_, at, v: &Option<[f32; 3]>| graph::set(at.to, graph::Attr::Value(*v)), around),
        set_position: root.bindings_around(|_, at, p: &Option<(usize, usize)>| graph::set(at.to, graph::Attr::SetPosition(*p)), around),
        structure: root.bindings_around(|_, at, s: &crate::a11y::Structure| graph::set(at.to, graph::Attr::Structure(*s)), around),
        tab_stop: root.bindings_around(|_, at, on: &bool| graph::set(at.to, graph::Attr::TabStop(*on)), around),
        inert: root.bindings_around(|_, at, on: &bool| graph::set(at.to, graph::Attr::Inert(*on)), around),
        state_bit: root.bindings_around(|_, at, on: &bool| { let (el, bit) = at.to; graph::set(el, graph::Attr::StateBit(bit, *on)) }, around),
        state: root.bindings_around(|_, at, on: &bool| { let (el, state) = at.to; graph::set(el, graph::Attr::State(state, *on)) }, around),
        scroll_to: root.bindings_around(|_, at, to: &(f32, f32)| graph::set(at.to, graph::Attr::ScrollTo(*to)), around),
        style: root.bindings_around(|_, at, (refined, bits, _): &StyleValue| {
            let target = &mut at.to;
            if core::mem::replace(&mut target.made_with, false) && *bits == 0 { return; }
            graph::send(Command::Style(target.el, Box::new(target.site.resolve(refined, *bits))));
        }, around),
    };
    // Styles and words size what they reach: a layout in a flush waits
    // while any wait to deliver (`layout::round`).
    root.fence(families.style);
    root.fence(families.text);
    FAMILIES.with(|f| f.set(Some(families)));
}

/// Forgets the families: their root is ending.
pub(super) fn uninstall() { FAMILIES.with(|f| f.set(None)); }

/// The root's families.
pub(super) fn families() -> Families { FAMILIES.with(|f| f.get()).expect("the root is running") }

/// A built text: its words, its runs' colors, its message key.
fn deliver_text(_: &mut Ctx<'static>, at: &mut At<TextTarget>, (text, _): &(super::Text, u64)) {
    let target = &mut at.to;
    send_text(target.el, target.own.as_ref(), &mut target.had, text);
}

/// A template site's text: its element and what it last sent (the
/// subtree's theme is the site's).
pub(super) struct TextAt {
    pub(super) el: El,
    pub(super) had: TextPresence,
}

impl Target for TextAt {
    fn el(&self) -> El { self.el }
    const WHAT: &'static str = "text";
}

impl Target for TextTarget {
    fn el(&self) -> El { self.el }
    const WHAT: &'static str = "text";
}

impl Target for StyleTarget {
    fn el(&self) -> El { self.el }
    const WHAT: &'static str = "style";
}

/// Sends `text` to `el`: its words, its runs' colors under `own` (else the
/// current theme), its message key; `had` what it last sent.
pub(super) fn send_text(el: El, own: Option<&crate::theme::RxTheme>, had: &mut TextPresence, text: &super::Text) {
    // Setting text can synchronously announce a live region. Publish
    // its origin first so sensitive text is redacted from the first frame.
    let (key, origin) = (text.key(), text.origin());
    graph::with(|graph| if let Some(data) = graph.data_mut(el) {
        if key.is_some() || had.message {
            // An explicit accessible label owns the lookup key, even if
            // its visible content updates in a later binding delivery.
            let semantics = data.extra_mut().semantics.get_or_insert_with(Default::default);
            if semantics.label.is_none() { semantics.label_message = key; }
        }
        data.text_origin = Some(origin);
    });
    graph::set(el, graph::Attr::Text(text.graph_text()));
    let viewport = text.viewport();
    if viewport.is_some() || had.viewport {
        graph::set(el, graph::Attr::TextViewport(viewport.cloned()));
    }
    if !text.runs().is_empty() || had.runs {
        let theme = own.map_or_else(crate::theme::current_theme, |t| t.now());
        graph::set(el, graph::Attr::TextSpans(text.runs().iter().map(|run| run.resolve(&theme)).collect()));
    }
    *had = TextPresence { runs: !text.runs().is_empty(), message: key.is_some(), viewport: viewport.is_some() };
}

/// Optional attributes last sent for this element, so the next text can clear them.
#[derive(Clone, Copy, Default)]
pub(super) struct TextPresence {
    runs: bool,
    message: bool,
    viewport: bool,
}

impl<'b> Ui<'b> {
    /// Binds `compute` to `target` in `family`, ending with this scope;
    /// run under the contexts it was built in.
    pub(super) fn bind<T: PartialEq + 'static, D: Target + 'static>(&mut self, family: Family<T, D>, target: D, compute: Box<dyn Fn(&Ctx<'b>) -> T + 'b>) {
        // The builder's box is sufficient outside a live locale scope.
        let compute: Box<dyn Fn(&Ctx<'b>) -> T + 'b> = if crate::strings::has_locale_scope() {
            Box::new(move |cx| crate::strings::track_locale_reads(cx, || compute(cx)))
        } else { compute };
        #[cfg(feature = "inspector")]
        let compute: Box<dyn Fn(&Ctx<'b>) -> T + 'b> = match crate::debug::observe(target.el(), D::WHAT) {
            None => compute,
            Some(record) => Box::new(move |cx| {
                let result = compute(cx);
                record.capture(cx);
                result
            }),
        };
        self.0.bind_boxed(family.within(), At { to: target, contexts: super::context::captured(), row: super::template::Row::NONE }, compute);
    }

    /// A site of template rows `table` (`rows` its id for `Item`): its
    /// compute runs as its row's, under the contexts of this scope;
    /// `deliver` sends a value (each run, unless `keep`).
    pub(super) fn site<T: PartialEq + 'static, D: Target + 'static>(&mut self, table: Table<'b>, rows: u32, keep: bool, compute: impl Fn(&Ctx<'b>, &D) -> T + 'b, deliver: impl Fn(&mut Ctx<'b>, &mut D, &T) + 'b) -> SiteOf<'b, T, D> {
        let contexts = super::context::captured();
        self.0.site(table, keep, move |cx, slot, at: &D| {
            let _rule = super::context::RuleRunning::enter();
            let _within = crate::blame::Within::new(at.el(), D::WHAT);
            super::template::in_row(super::template::Row::new(rows, slot), || super::context::with_captured(&contexts, || {
                crate::strings::track_locale_reads(cx, || compute(cx, at))
            }))
        }, deliver)
    }

    /// A new row of `table`, its edge what `reads` reads (its entry).
    pub(super) fn add_row(&mut self, table: Table<'_>, reads: impl FnOnce(&Ctx<'b>)) -> u32 {
        // SAFETY: made by an enclosing scope (the template's), which ends
        // after its rows.
        let table: Table<'b> = unsafe { erase(table) };
        self.0.add_row(table, reads)
    }

    /// Row `row`'s member of `site`: `target`.
    pub(super) fn put_member<T: PartialEq + 'static, D: 'static>(&mut self, site: SiteOf<'_, T, D>, row: u32, target: D) {
        // SAFETY: as `add_row`.
        let site: SiteOf<'b, T, D> = unsafe { erase(site) };
        self.0.put_member(site, row, target)
    }
}
