//! Element properties as binding families (`reactive/FAMILIES.md` §3.7):
//! one family per kind of property, a slot per element's binding, one
//! delivery per family, in place of an effect per binding.

#[allow(unused_imports)]
use super::*;
use craft_reactive::Bindings;

type Family<T, D> = &'static Bindings<'static, 'static, T, D>;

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
pub(super) fn install(root: &mut Ctx) {
    let families = Families {
        text: root.bindings(deliver_text),
        label: root.bindings(|_, &mut el, text: &super::Text| {
            let key = text.message_parts().map(|(key, _)| key);
            graph::send(Command::Label(el, ElementText::Owned(text.clone().into_words()), key));
        }),
        value_text: root.bindings(|_, &mut el, text: &super::Text| graph::send(Command::ValueText(el, ElementText::Owned(text.clone().into_words())))),
        value: root.bindings(|_, &mut el, v: &Option<[f32; 3]>| graph::send(Command::Value(el, *v))),
        tab_stop: root.bindings(|_, &mut el, on: &bool| graph::send(Command::TabStop(el, *on))),
        inert: root.bindings(|_, &mut el, on: &bool| graph::send(Command::Inert(el, *on))),
        state_bit: root.bindings(|_, &mut (el, bit), on: &bool| graph::send(Command::StateBit(el, bit, *on))),
        state: root.bindings(|_, &mut (el, state), on: &bool| graph::send(Command::State(el, state, *on))),
        scroll_to: root.bindings(|_, &mut el, at: &(f32, f32)| graph::send(Command::ScrollTo(el, *at))),
    };
    FAMILIES.with(|f| f.set(Some(families)));
}

/// Forgets the families: their root is ending.
pub(super) fn uninstall() { FAMILIES.with(|f| f.set(None)); }

/// The root's families.
pub(super) fn families() -> Families { FAMILIES.with(|f| f.get()).expect("the root is running") }

/// A built text: its words, its runs' colors, its message key.
fn deliver_text(_: &mut Ctx, target: &mut TextTarget, (text, _): &(super::Text, u64)) {
    let el = target.el;
    graph::send(Command::Text(el, ElementText::Owned(text.shown())));
    let (had_runs, had_key) = target.had;
    if !text.runs().is_empty() || had_runs {
        let theme = target.own.as_ref().map_or_else(crate::theme::current_theme, |t| t.now());
        graph::send(Command::TextSpans(el, text.runs().iter().map(|run| run.resolve(&theme)).collect()));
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
    pub(super) fn bind<T: PartialEq + 'static, D: 'static>(&mut self, family: Family<T, D>, target: D, compute: Box<dyn Fn(&Ctx) -> T + 'b>) {
        let contexts = super::context::captured();
        if contexts.is_empty() {
            // The builder's box, as it is (marked as a rule in debug builds).
            #[cfg(debug_assertions)]
            let compute: Box<dyn Fn(&Ctx) -> T + 'b> = Box::new(move |cx| { let _rule = super::context::RuleRunning::enter(); compute(cx) });
            self.0.bind_boxed(family, target, compute);
        } else {
            self.0.bind(family, target, move |cx| { let _rule = super::context::RuleRunning::enter(); super::context::with_contexts(contexts.clone(), || compute(cx)) });
        }
    }
}
