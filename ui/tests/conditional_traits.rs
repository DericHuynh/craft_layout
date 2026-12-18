//! Trait eligibility is determined by Rust, including opaque concrete types.
#![deny(elided_lifetimes_in_paths)]
use craft_ui::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode { Edit }
#[derive(Clone, Debug, PartialEq)]
struct Title(String);
struct Unique(u32);
type ModeAlias = Mode;

#[derive(ViewState)]
struct CopyState<'b> { mode: ModeAlias, signal: Input<'b, Unique> }
#[derive(ViewState)]
struct CloneState(Title, Mode);
#[derive(ViewState)]
struct UniqueState { value: Unique }
#[derive(ViewState)]
struct Generic<T>(T, Mode);
#[derive(ViewState)]
struct NestedCopy<'a> { state: CopyState<'a>, mode: Mode }
#[derive(ViewState)]
struct Unit;

#[derive(ViewState)]
struct Configured {
    #[cfg(any())]
    missing: NotDefined,
    #[cfg(not(any()))]
    mode: Mode,
}
#[derive(ViewState)]
struct ConfiguredTuple(#[cfg(any())] NotDefined, Mode, #[cfg(not(any()))] Title);

#[derive(Clone)]
struct Explicit { title: Title }
#[cfg_attr(not(any()), derive(Clone))]
struct ExplicitConditional { title: Title }

struct CustomDrop(Unique);
impl Drop for CustomDrop { fn drop(&mut self) {} }

struct Recursive { children: Vec<Recursive> }
#[derive(Clone)]
struct RecursiveClone { children: Vec<RecursiveClone>, title: Title }
#[derive(ViewState)]
struct RecursivePointer { next: *const RecursivePointer }

fn copy<T: Copy>(x: T) -> T { x }
fn clone<T: Clone>(x: &T) -> T { x.clone() }

#[test]
fn concrete_and_generic_fields_use_actual_trait_implementations() {
    assert_eq!(copy(Generic(4u32, Mode::Edit)).0, 4);
    let generic = Generic(Title("text".into()), Mode::Edit);
    assert_eq!(clone(&generic).0, generic.0);
    let state = CloneState(Title("title".into()), Mode::Edit);
    assert_eq!(clone(&state).0, state.0);
    let unique = UniqueState { value: Unique(7) };
    assert_eq!(unique.value.0, 7);
    let _ = Generic(Unique(3), Mode::Edit);
    let _ = copy(Unit);
    assert_eq!(copy(Configured { mode: Mode::Edit }).mode, Mode::Edit);
    let tuple = ConfiguredTuple(Mode::Edit, Title("tuple".into()));
    let ConfiguredTuple(mode, title) = clone(&tuple);
    assert_eq!(mode, Mode::Edit);
    assert_eq!(title, tuple.1);
    let explicit = Explicit { title: Title("explicit".into()) };
    assert_eq!(explicit.clone().title, explicit.title);
    let conditional = ExplicitConditional { title: Title("cfg".into()) };
    assert_eq!(conditional.clone().title, conditional.title);
    let dropped = CustomDrop(Unique(8));
    assert_eq!(dropped.0.0, 8);
    let recursive = Recursive { children: vec![] };
    assert!(recursive.children.is_empty());
    let tree = RecursiveClone { children: vec![], title: Title("root".into()) };
    let branch = RecursiveClone { children: vec![tree], title: Title("branch".into()) };
    assert_eq!(branch.clone().children[0].title.0, "root");
    let pointer = RecursivePointer { next: core::ptr::null() };
    assert!(copy(pointer).next.is_null());
}

#[test]
fn scope_handles_are_copyable_even_for_nonclone_values() {
    #[view]
    fn app(cx: &mut Ui) {
        let state = CopyState { mode: Mode::Edit, signal: cx.input(Unique(42)) };
        let state = copy(NestedCopy { state, mode: Mode::Edit });
        let state2 = copy(state);
        assert_eq!(state2.state.mode, state.mode);
        assert_eq!(cx[state2.state.signal].0, 42);
        div()
    }
    let _ = Harness::rx(100.0, 100.0, app);
}
