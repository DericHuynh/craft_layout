//! Two contexts number their scopes and handlers alike: equal names one.
use craft_planes::Cx;

#[test]
fn scopes_and_handlers_of_two_contexts() {
    let make = || {
        let mut cx: Cx = Cx::new();
        let (scope, handler) = cx.scope(|cx| cx.handler(|_, _: &u32| ()));
        (cx, scope, handler)
    };
    let ((_a, scope, handler), (_b, other_scope, other_handler)) = (make(), make());
    assert!(scope == scope && scope != other_scope);
    assert!(handler == handler && handler != other_handler);
}
