//! Element properties as binding families (`reactive/FAMILIES.md` §3.7):
//! one family per kind of property, a slot per element's binding, one
//! delivery per family, in place of an effect per binding.

#[allow(unused_imports)]
use super::*;
use craft_planes::Bindings;

type Family<T, D> = Bindings<T, At<D>, Brand<'static>>;

/// A binding's target, and the contexts it was built under: its family
/// enters them around its compute (`around`), so a compute is the
/// builder's box as it is, not a second box capturing them.
pub(super) struct At<D> {
    pub(super) to: D,
    contexts: super::context::Contexts,
}

/// Runs a binding's compute under the contexts it was built in (marked as
/// a rule in debug builds).
fn around<D>(at: &At<D>, compute: &mut dyn FnMut()) {
    let _rule = super::context::RuleRunning::enter();
    if at.contexts.is_empty() { compute() } else { super::context::with_contexts(at.contexts.clone(), || compute()) }
}

/// A built text's element and what its delivery last sent.
pub(super) struct TextTarget {
    pub(super) el: El,
    /// The subtree's theme, for its runs' colors.
    pub(super) own: Option<crate::theme::RxTheme>,
    /// Whether it last sent runs, and a message key.
    pub(super) had: (bool, bool),
}

/// The root's binding families, one per kind of element property.
#[derive(Clone, Copy)]
pub(super) struct Families {
    pub(super) text: Family<(super::Text, u64), TextTarget>,
    pub(super) label: Family<super::Text, El>,
    pub(super) value_text: Family<super::Text, El>,
    pub(super) value: Family<Option<[f32; 3]>, El>,
    pub(super) tab_stop: Family<bool, El>,
    pub(super) inert: Family<bool, El>,
    pub(super) state_bit: Family<bool, (El, u32)>,
    pub(super) state: Family<bool, (El, crate::a11y::State)>,
    pub(super) scroll_to: Family<(f32, f32), El>,
}

crate::local::window_local! {
    static FAMILIES: core::cell::Cell<Option<Families>> = core::cell::Cell::new(None);
}

/// Makes the families with the root.
pub(super) fn install(root: &mut Ctx<'static>) {
    let families = Families {
        text: root.bindings_around(deliver_text, around),
        label: root.bindings_around(|_, at, text: &super::Text| {
            let key = text.message_parts().map(|(key, _)| key);
            graph::set(at.to, graph::Attr::Label(ElementText::Owned(text.clone().into_words()), key));
        }, around),
        value_text: root.bindings_around(|_, at, text: &super::Text| graph::set(at.to, graph::Attr::ValueText(ElementText::Owned(text.clone().into_words()))), around),
        value: root.bindings_around(|_, at, v: &Option<[f32; 3]>| graph::set(at.to, graph::Attr::Value(*v)), around),
        tab_stop: root.bindings_around(|_, at, on: &bool| graph::set(at.to, graph::Attr::TabStop(*on)), around),
        inert: root.bindings_around(|_, at, on: &bool| graph::set(at.to, graph::Attr::Inert(*on)), around),
        state_bit: root.bindings_around(|_, at, on: &bool| { let (el, bit) = at.to; graph::set(el, graph::Attr::StateBit(bit, *on)) }, around),
        state: root.bindings_around(|_, at, on: &bool| { let (el, state) = at.to; graph::set(el, graph::Attr::State(state, *on)) }, around),
        scroll_to: root.bindings_around(|_, at, to: &(f32, f32)| graph::set(at.to, graph::Attr::ScrollTo(*to)), around),
    };
    FAMILIES.with(|f| f.set(Some(families)));
}

/// Forgets the families: their root is ending.
pub(super) fn uninstall() { FAMILIES.with(|f| f.set(None)); }

/// The root's families.
pub(super) fn families() -> Families { FAMILIES.with(|f| f.get()).expect("the root is running") }

/// A built text: its words, its runs' colors, its message key.
fn deliver_text(_: &mut Ctx<'static>, at: &mut At<TextTarget>, (text, _): &(super::Text, u64)) {
    let target = &mut at.to;
    let el = target.el;
    graph::set(el, graph::Attr::Text(ElementText::Owned(text.shown())));
    let (had_runs, had_key) = target.had;
    if !text.runs().is_empty() || had_runs {
        let theme = target.own.as_ref().map_or_else(crate::theme::current_theme, |t| t.now());
        graph::set(el, graph::Attr::TextSpans(text.runs().iter().map(|run| run.resolve(&theme)).collect()));
    }
    let (key, origin) = (text.key(), text.origin());
    target.had = (!text.runs().is_empty(), key.is_some());
    graph::with(|graph| if let Some(data) = graph.data_mut(el) {
        let extra = data.extra_mut();
        if key.is_some() || had_key {
            extra.semantics.get_or_insert_with(Default::default).label_message = key;
        }
        extra.text_origin = Some(origin);
    });
}

impl<'b> Ui<'b> {
    /// Binds `compute` to `target` in `family`, ending with this scope;
    /// run under the contexts it was built in.
    pub(super) fn bind<T: PartialEq + 'static, D: 'static>(&mut self, family: Family<T, D>, target: D, compute: Box<dyn Fn(&Ctx<'b>) -> T + 'b>) {
        // The builder's box, as it is: the family enters the contexts.
        self.0.bind_boxed(family.within(), At { to: target, contexts: super::context::captured() }, compute);
    }
}
