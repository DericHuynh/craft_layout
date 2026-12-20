# Authorization for gated views

See [Access control integration design](ACCESS_CONTROL_INTEGRATION.md) for the framework comparison, developer feedback, and view and action examples, and proposed route integration.

Use a common request shape for authorization, with application services enforcing decisions at the boundary where data is read or changed. A request names the subject, action, resource, and relevant context. The service derives identity, tenant membership, and trusted attributes from authenticated session and service data. Craft consumes the resulting decision and mounts a protected view only while that request is allowed. This allows applications to change policy engines without wiring roles and permissions into individual widgets. [OpenID AuthZEN Authorization API 1.0](https://openid.net/specs/authorization-api-1_0-final.html) · [OWASP Authorization Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html)

## Policy models

| Model | Use in an application |
| --- | --- |
| Role-based access control (RBAC) | Assign stable permissions to tenant-scoped roles. Ask whether the user can `document.publish` on the current document. A tenant role can remain unchanged when the application reorganizes its UI. |
| Attribute-based access control (ABAC) | Narrow an operation using verified subject, resource, and environment attributes. A publisher might need a device that meets policy and a document in a publishable state. Pass typed, validated context to the policy engine. |
| Relationship-based access control (ReBAC) | Evaluate ownership, sharing, group membership, and inheritance when permissions follow a resource graph. Use an indexed relationship service such as OpenFGA when these relationships outgrow queries in the application's own service. |
| Capabilities | Delegate authority over a specific object and operation. A privileged host can issue a scoped handle, or a service can issue a scoped, audience-bound grant using its established authorization infrastructure. The holder presents it at the operation boundary, where the host or service enforces the scope and lifetime. |

Start with tenant-scoped permissions and add attributes where a rule needs them. Add graph authorization when ownership or sharing relationships govern large numbers of objects. Keep action names stable across UI surfaces. A composite policy needs an explicit rule for how permits and restrictions combine, with an applicable deny taking precedence wherever the application defines a restriction. Cedar provides a typed policy model and explicit `forbid` semantics. Validate Cedar policies against a schema and handle evaluation diagnostics explicitly because an evaluation error can cause a policy to be skipped. OpenFGA provides relationship evaluation, batch checks, and authorized object listing. AuthZEN provides evaluation and search contracts for a provider-neutral service adapter. [NIST SP 800-162](https://csrc.nist.gov/pubs/sp/800/162/upd2/final) · [Cedar authorization](https://docs.cedarpolicy.com/auth/authorization.html) · [Cedar schema validation](https://docs.cedarpolicy.com/policies/validation.html) · [OpenFGA batch checks](https://openfga.dev/docs/getting-started/perform-check) · [OpenFGA authorized object listing](https://openfga.dev/docs/getting-started/perform-list-objects)

Use capability grants for delegation and host isolation. Store grants with the service or host code that needs them. Give the renderer a decision or a constrained operation handle as appropriate. Restrict native IPC by caller and operation, including the resource arguments. For OAuth-backed delegation, resource indicators and authorization details give the issuer ways to describe the audience and permitted operations. [Tauri capabilities](https://v2.tauri.app/security/capabilities/) · [RFC 8707](https://www.rfc-editor.org/rfc/rfc8707.html) · [RFC 9396](https://www.rfc-editor.org/rfc/rfc9396.html)

## Typed permissions

Use one request enum per policy domain. Provide the decision store at the session or tenant boundary. A document view can then name its read and publish permissions without passing the store through each component. Missing providers produce `Unavailable`. Missing decisions produce `Pending`. Both keep protected operations closed.

In this example the session owns the store and the resource ID identifies a document within that session. The read check succeeds. Publish stays disabled until its own check succeeds. The service call is a placeholder for the application's authenticated endpoint.

```rust
use craft_ui::prelude::*;
use craft_ui::rx::components::{Button, Spinner};

#[messages]
enum Msg {
    #[text("Publish")] Publish,
    #[text("Access denied")] AccessDenied,
    #[text("Couldn’t check access")] AccessUnavailable,
}

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
enum Document {
    Read(u32),
    Publish(u32),
}

impl Document {
    fn read(id: u32) -> impl Permission<Self> { permission(Self::Read(id)) }
    fn publish(id: u32) -> impl Permission<Self> { permission(Self::Publish(id)) }
}

#[derive(Clone, Copy, Debug, Hash, Eq, PartialEq)]
struct Publish(u32);
impl Action for Publish {}

struct DocumentView(u32);

impl<'b> Component<'b> for DocumentView {
    fn view(self, cx: &mut Ui<'b>) -> impl IntoView<'b> {
        let id = self.0;
        let publish = action(cx, Publish(id))
            .requires(Document::publish(id))
            .run(move |_| send_to_service(id));
        column()
            .shortcut(craft_ui::shortcut!("f9"), publish)
            .child(Button::new(Msg::Publish).action(publish))
    }
}

fn document_page<'b>(id: u32) -> impl IntoView<'b> {
    access(Document::read(id))
        .allowed(move || DocumentView(id))
        .pending(|| Spinner::new())
        .denied(|| Msg::AccessDenied)
        .unavailable(|| Msg::AccessUnavailable)
}

fn send_to_service(_: u32) { /* Service authorizes the current operation. */ }

let app = Harness::rx(480.0, 320.0, |cx| {
    let decisions = Decisions::new(cx);
    let check = decisions.begin(cx, Document::Read(7));
    decisions.resolve(cx, check, Decision::Allowed);
    decisions.provide(|_| document_page(7))
});
assert!(app.accessibility().iter().any(|n| n.name == "Publish" && n.disabled));
```

A single control can use `Button::new(Msg::Publish).requires(Document::publish(id))` for local availability. Put the requirement on the action when several controls or shortcuts can invoke the operation.

Typed gates retain the request key and the decision. A different allowed request gets a fresh child scope. The zero-argument factories accept values that can mount in any child scope, including messages, text, spinners and ordinary structs implementing `Component` for every scope. Place controls with callbacks inside the component's `view` so their handlers and tasks belong to that scope. For a scoped inline element such as a column of buttons, use [`.allowed_element(|cx| ...)`](ACCESS_CONTROL_INTEGRATION.md#craft). The same form is available on the other three branches. Both forms use stable Rust and need no conversion at the call site.

## Craft integration

Use the prelude’s `access(rule)` for a gate with optional `.allowed`, `.pending`, `.denied` and `.unavailable` builders. Missing branches are empty. For a rule returning `Decision` directly, builders receive the active child scope and return a `View`. Add `.keyed(move |cx| cx[request])` when switching identities can leave the decision unchanged. The lower-level `rx::access::gated_view` also accepts a stable request key. Include a session generation, tenant, resource, action, and relevant context revision. The session generation distinguishes a new login by the same user. A different allowed key builds a new subtree, including fresh local state. Pending, denied, and unavailable decisions leave protected content unmounted. Revocation disposes the mounted subtree and its portals and cancels its scope-owned tasks. Put protected view loaders inside that scope and keep mutable drafts there when they must be discarded at a scope change.

`rx::access::Decisions` uses a reactive keyed collection. A view subscribes to its own request. A provider adapter calls `begin` for each request before submitting a batch, carries each returned `Check` with its corresponding request, and resolves each check on return. A newer request or an invalidation makes the previous check unusable. Resolve transport failures as `Unavailable`. Treat a missing or uncorrelated batch reply as a failure and keep its gate closed. Keep stores scoped to a session or a bounded working set. Craft's keyed collections retain slots for previously seen keys until the collection is disposed.

```rust,ignore
let decisions = Decisions::new(cx);
// The navigation or session scope owns the batch task.
let check = decisions.begin(cx, request);
let future = policy.check(check.key().clone());
cx.task(future, move |cx, result| {
    let outcome = match result {
        Ok(true) => Decision::Allowed,
        Ok(false) => Decision::Denied,
        Err(_) => Decision::Unavailable,
    };
    decisions.resolve(cx, check, outcome);
});

// The route tracks the current request, including the session generation.
gated_view(current_request, move |cx, key| decisions.decision(cx, key), document_view)
```

## Actions and controls

Register `action(cx, name).requires(decisions.for_key(key)).run(handler)` once per window and action name in a scope shared by its consumers. Use a typed action that identifies the intended operation and resource. Duplicate live registrations panic. A disposed registration stays disabled until the next registration of that name. Queue entries capture the current handler identity, and dispatch rechecks permission before running. Additional `Ui::enable` conditions all have to hold. [Working Publish example](ACCESS_CONTROL_INTEGRATION.md#craft)

Controls implementing `Disable` accept `.requires(rule)` for a local restriction. Multiple `.disabled(...)` and `.requires(...)` calls now compose, so a later disabled condition cannot erase a permission requirement. A disabled control remains visible. Use a view gate to keep sensitive content unmounted. Use an action requirement to guard other invocation paths.

Keep operation authorization at the command handler's service or native host boundary. Recheck every protected read or mutation, including calls from deep links, accessibility actions, and stale UI. A check used to guide presentation can become stale before a later operation. At sensitive writes, enforce authorization against current state at the point of the write and coordinate policy and resource revisions when they live in different stores. Authorize list results before sending them to the client. Put pending or denied messaging outside the protected branch and keep provider diagnostics in trusted logs. [OWASP Authorization Cheat Sheet](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html)

## Scale and consistency

- Fetch decisions in a single batch for navigation and the visible working set. Use an authorized search or listing API for large collections. Measure intersections and inherited sharing against representative relationship graphs. [AuthZEN evaluation and search APIs](https://openid.net/specs/authorization-api-1_0-final.html) · [OpenFGA authorized object listing](https://openfga.dev/docs/getting-started/perform-list-objects)
- Keep decision caches scoped to the session or principal, tenant, policy model or revision, action, resource, and relevant context. Invalidate affected entries on scope, membership, policy, and resource changes. Bound the lifetime of presentation decisions by the application's revocation requirement. `Decisions` rejects stale in-flight replies. The application supplies expiration and invalidation events, and chooses the provider consistency level independently of the UI. [OpenFGA consistency](https://openfga.dev/docs/interacting/consistency)
- Require a fresh policy decision where a recent permission change must take effect before a sensitive operation. Some relationship services can enforce a minimum revision. Zanzibar describes causal ordering between ACL and object changes, and reports under 10 ms p95 at Google's operating scale. This result depends on its deployment and data model. Measure the same request path against the chosen provider. [Zanzibar](https://www.usenix.org/conference/atc19/presentation/pang) · [OpenFGA consistency](https://openfga.dev/docs/interacting/consistency)
- Measure p95 and p99 for route access and first permitted paint, batch size and check volume, cache hit rate, and time from a permission change to a closed gate. Include cold and warm checks, out-of-order replies, tenant switches, outages, and changes to inherited relationships. Monitor service enforcement independently, especially denied calls from a client with stale presentation state.

The window keeps retired action names so a stale invocation cannot reach an ordinary handler. Use stable action identities and avoid encoding secrets or unbounded event IDs in them. Service authentication, policy evaluation, authorized queries, and revocation events are responsibilities of the application adapter.
