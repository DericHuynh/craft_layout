# Access control integration design

Use one typed permission request across route admission, views, and controls. Keep the policy adapter above those consumers so they can share decisions, and enforce each protected operation at the service or privileged host. Craft implements keyed view gates, per-request decisions, control requirements and scope-owned actions. Route admission and a network provider adapter remain application responsibilities. [Existing access control design](ACCESS_CONTROL.md) · [Craft access API](../../src/rx/access.rs)

## Framework patterns worth borrowing

The comparison draws on established web frameworks, Rust UI, and a native host. In Stack Overflow's 2025 survey, 61.3% of ASP.NET Core users and 52.1% of React users wanted to continue using them. The issue threads below identify authorization workflows and pain points. [2025 Stack Overflow Developer Survey, admired web frameworks](https://survey.stackoverflow.co/2025/technology#3-web-frameworks-and-technologies)

| Framework | Pattern to borrow for Craft |
| --- | --- |
| React Router and TanStack Router | React Router runs nested middleware before loaders and actions. TanStack Router's `beforeLoad` can stop descendant routes before they load. Admit the route first, then let its independent loaders run in parallel. [React Router middleware](https://reactrouter.com/how-to/middleware) · [TanStack authenticated routes](https://tanstack.com/router/latest/docs/framework/react/guide/authenticated-routes) |
| Next.js | Use an early session check for navigation, and centralize enforcement near data access and mutations. The guide explains that layouts can survive navigation and that hiding a slot can still leave its data in the server component payload. Apply the same distinction to Craft's route shell and serialized data. [Next.js authentication and authorization](https://nextjs.org/docs/app/guides/authentication) |
| Leptos and Blazor | Leptos `ProtectedRoute` exposes a pending fallback and a denial redirect. Blazor `AuthorizeView` takes a named policy and lets the app render authorized, authorizing, and unauthorized content. Give Craft routes and gates explicit outcomes with sensible defaults. [Leptos ProtectedRoute](https://docs.rs/leptos_router/latest/leptos_router/components/fn.ProtectedRoute.html) · [Blazor AuthorizeView](https://learn.microsoft.com/en-us/aspnet/core/blazor/security/?view=aspnetcore-10.0#authorizeview-component) |
| Refine and React-admin | Share a provider across view wrappers, buttons, and record-level controls. Refine can hide or disable a button and show a reason for disabling it. Let Craft's toolbar, menus, shortcuts, and command palette read the same decision. [Refine access control](https://refine.dev/docs/authorization/access-control-provider/) · [React-admin CanAccess](https://marmelab.com/react-admin/CanAccess.html) |
| Laravel and Rails with Pundit | Laravel reuses policies across controller authorization and Blade's `@can`. Pundit's `policy_scope` applies visibility to a collection or lookup. Keep named actions consistent and give collections a service-side scope. [Laravel authorization](https://laravel.com/docs/12.x/authorization) · [Pundit policy scopes](https://github.com/varvet/pundit#scopes) |
| Tauri | Bind native commands to a window or webview and scope their resource arguments. Apply the pattern to IPC and delegated host operations. [Tauri capabilities](https://v2.tauri.app/security/capabilities/) · [Tauri command scopes](https://v2.tauri.app/security/permissions/) |

## What developers asked for

These are themes from public issue threads. Reports of individual workloads help identify tests, while wider priorities still need validation in Craft applications.

| Feedback | Design requirement |
| --- | --- |
| React Router users wanted a reusable parent guard for protected data routes. A maintainer explained that parent and child loaders run in parallel. Pundit users asked to combine record authorization with a scoped lookup so controllers could avoid wiring both at every call site. [React Router loader discussion](https://github.com/remix-run/react-router/issues/9188) · [Pundit scoping request](https://github.com/varvet/pundit/issues/648) | Put admission ahead of protected loaders. Reuse the same request type across the route and the service, with explicit support for scoped queries. |
| Leptos developers requested a view while the guard is loading. Blazor users asked for access to a denial reason so the UI could explain a licensing restriction. [Leptos fallback request](https://github.com/leptos-rs/leptos/issues/3263) · [Blazor denial reason request](https://github.com/dotnet/aspnetcore/issues/43959) | Separate pending, denied, and unavailable behavior. Allow an optional approved reason such as “Plan upgrade required” when disclosing it is permitted. |
| TanStack users reported navigation latency from repeating server checks. A React-admin report observed roughly 250 permission query entries for a 100-row screen. OpenFGA users requested batching to cut round trips, and batch checks are now documented. [TanStack navigation report](https://github.com/TanStack/router/issues/3997) · [React-admin list report](https://github.com/marmelab/react-admin/issues/11392) · [OpenFGA batch request](https://github.com/openfga/openfga/issues/182) · [OpenFGA batch API](https://openfga.dev/docs/getting-started/perform-check) | Batch distinct checks for the visible working set. Share in-flight work and publish a correlated batch together. Measure network requests, decision evaluations, and UI updates separately. |
| A TanStack report described stale route context after logout. Refine users asked to make identity and permissions accessible within the provider. [TanStack logout report](https://github.com/TanStack/router/issues/2072) · [Refine provider request](https://github.com/refinedev/refine/issues/3924) | Let the session adapter own identity and tenant changes. Switch to a fresh decision scope and discard old replies without per-screen wiring. |

## Unified request and lifecycle

A permission request describes an operation such as `document.publish` on document `123`. The UI lookup key includes the session generation, tenant, action, resource, and relevant context revision. A new login by the same user gets a new generation. The service resolves the principal, tenant membership, and trusted attributes from authenticated context. It can assign coarse permissions through RBAC, add contextual rules with ABAC, evaluate sharing through ReBAC, or verify a scoped capability for a delegated operation. The renderer consumes the resulting decision through one interface. [AuthZEN authorization API](https://openid.net/specs/authorization-api-1_0-final.html) · [Policy model details](ACCESS_CONTROL.md#policy-models)

| Consumer | Responsibility |
| --- | --- |
| Route match and admission | Match the route and parse its resource key before checking access. Keep the route registered while the decision is pending. Start or prefetch protected loaders only after admission. An unauthenticated user can follow the sign-in flow and return to a validated in-app route. A denied user gets the appropriate denied or concealed outcome. |
| View gate and actions | Mount the keyed subtree on `Allowed`. Read the same decision for buttons, menus, shortcuts, and command palette entries. Keep fallback views in public scope. On revocation, dispose the protected subtree, restore focus to a safe visible target, and cancel its scope-owned work. |
| Service or privileged host | Authorize data, exports, listing, and mutations against the current caller and resource. Scope collection results before pagination and before sending rows, counts, or cursors to the client. Check privileged IPC against the initiating caller, action, and resource arguments. A write with a freshness requirement must use a decision valid for the state being written. [OWASP authorization guidance](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html) · [OpenFGA authorized listings](https://openfga.dev/docs/getting-started/perform-list-objects) |

```mermaid
flowchart LR
    R[Route match] --> A[Admission check]
    A -->|Allowed| V[Protected loaders and keyed view]
    A -->|Pending, denied, or unavailable| F[Public fallback]
    V --> S[Service or privileged host]
    C[Menu, shortcut, or accessibility action] --> S
    S --> E[Authorize current operation]
    E -->|Allowed| D[Read or mutate resource]
```

| Decision | Proposed presentation |
| --- | --- |
| `Pending` | Keep the public route shell available and render its loading state. Protected actions are unavailable. |
| `Denied` | Use the app's approved denial, concealment, or access-request view. A disabled control may show an approved, localized reason. |
| `Unavailable` | Keep the gate closed and show a retryable failure where appropriate. Keep provider diagnostics in service logs. |
| `Allowed` | Start the scoped loader and mount the protected view. A different session, tenant, or resource key creates a fresh protected scope. |

The existing `Decisions::begin` withdraws the previous decision as soon as a replacement check starts. Keep this fail-closed behavior for explicit refresh, expiry, and revocation. Reuse a current decision across navigation within the same session and freshness window. Logout or a tenant switch closes the old scope before the next route opens. Any protected loader completion must still belong to the current route scope before it can land. [Current decision store](../../src/rx/access.rs) · [Existing gate tests](../../tests/access.rs)

## Example syntax in Craft and GPUI

Both examples show a document's Publish action only while the current request is allowed. The application supplies the `publish` callback, which calls a service that checks authorization again. The request type fixes the action to publishing. Copy it into either example. [Service authorization and request keys](ACCESS_CONTROL.md#craft-integration)

```rust
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct PublishRequest {
    pub session_epoch: u64,
    pub tenant_id: u64,
    pub document_id: u64,
}
```

### Craft

Provide a `Decisions<PublishRequest>` store above the panel using [the session provider](ACCESS_CONTROL.md#typed-permissions). The panel tracks the active request. A changed request or decision disposes the old branch. Its authorized action belongs to the allowed branch, so a queued invocation cannot transfer to a new panel. The same command can drive a button, menu, palette and shortcut. [Craft gate and decision store](../../src/rx/access.rs) · [Action registration](../../src/rx/actions.rs) · [Provider update example](ACCESS_CONTROL.md#craft-integration)

```rust
use std::rc::Rc;
use craft_ui::prelude::*;
use craft_ui::rx::components::Button;

#[messages]
enum Msg {
    #[text("Publish")] Publish,
    #[text("Checking access…")] Checking,
    #[text("Your account can’t publish this document.")] AccessDenied,
    #[text("Couldn’t check access. Try again.")] AccessUnavailable,
}

impl Action for PublishRequest {}

impl craft_ui::rx::NamedAction for PublishRequest {
    fn label(&self) -> Text { Text::from(Msg::Publish) }
}

pub fn publish_panel<'b>(
    request: Input<'b, PublishRequest>,
    publish: Rc<dyn Fn(PublishRequest)>,
) -> impl IntoView<'b> {
    access(move |cx| permission(cx[request])(cx))
        .pending(|| Msg::Checking)
        .denied(|| Msg::AccessDenied)
        .unavailable(|| Msg::AccessUnavailable)
        .allowed_element(move |cx| {
            let key = cx[request];
            let publish = publish.clone();
            let command = action(cx, key)
                .requires(permission(key))
                .run(move |_| publish(key));
            column()
                .shortcut(craft_ui::shortcut!("f9"), command)
                .child(Button::of(command))
        })
}
```

For a visible control with a local callback, use `Button::new(Msg::Publish).requires(permission(key)).on_click(...)`. This controls only that widget. To share one requirement, register the action once in a common ancestor and use `Button::of(command)`, `menu.action_of(command)`, `Command::of(command)`, `.shortcut(keys, command)` and `craft_ui::rx::run_action(command)`. Keep the registration outside the gate if those controls need to remain visible while disabled.

### GPUI

The equivalent can use an application-owned `Entity` containing a permission map. The panel observes that entity and calls `cx.notify()` when it changes. The adapter updates the map and notifies the entity after correlating replies. The example uses GPUI's core click element for the action. [GPUI Render](https://docs.rs/gpui-pre/0.3.12/gpui/trait.Render.html) · [GPUI Context::observe](https://docs.rs/gpui-pre/0.3.12/gpui/struct.Context.html#method.observe)

```rust
use std::{collections::BTreeMap, rc::Rc};

use gpui::{App, Context, Entity, Subscription, Window, div, prelude::*};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Pending,
    Allowed,
    Denied,
    Unavailable,
}

pub struct PublishPanel {
    request: PublishRequest,
    decisions: Entity<BTreeMap<PublishRequest, Decision>>,
    publish: Rc<dyn Fn(PublishRequest)>,
    _subscription: Subscription,
}

impl PublishPanel {
    pub fn new(
        request: PublishRequest,
        decisions: Entity<BTreeMap<PublishRequest, Decision>>,
        publish: Rc<dyn Fn(PublishRequest)>,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.observe(&decisions, |_, _, cx| cx.notify());
        Self { request, decisions, publish, _subscription: subscription }
    }

    fn decision(&self, cx: &App) -> Decision {
        self.decisions.read(cx).get(&self.request).copied().unwrap_or(Decision::Pending)
    }
}

impl Render for PublishPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let request = self.request;
        let panel = div();
        match self.decision(cx) {
            Decision::Pending => panel.child("Checking access…"),
            Decision::Denied => panel.child("Publishing is unavailable for your account."),
            Decision::Unavailable => panel.child("Couldn’t check access. Try again."),
            Decision::Allowed => panel.child(
                div().id("publish").child("Publish").on_click(cx.listener(move |this, _, _, cx| {
                    if this.request == request && this.decision(cx) == Decision::Allowed {
                        (this.publish)(request);
                    }
                })),
            ),
        }
    }
}
```

| Behavior | Craft | GPUI example |
| --- | --- | --- |
| Permission update | A gate and its command subscribe to the decision for one key. | The panel observes the map entity and rerenders when that entity notifies. An application can use finer-grained entities for per-request observation. |
| Slow or stale reply | `Decisions::begin` and `resolve` correlate a result to its current check. | The application adapter correlates replies before it updates the map. |
| Changing document or revoking access | The typed gate disposes the old scope and its scope-owned work. A new allowed key mounts a fresh scope. | The render branch removes the action. For protected state or tasks held in a longer-lived entity, the application manages their lifetime explicitly. |

## Provider and API integration

1. **Route admission and fallbacks.** Build on the existing keyed lifecycle. Expose an app-defined destination or view for pending, denied, and unavailable requests. Give fine-grained gates a way to use the same fallbacks when they sit inside an admitted route. Start with one protected document route, a distinct edit permission, a deep link, and a public shell. [Keyed route cases](../../src/rx/switch.rs) · [Craft access API](../../src/rx/access.rs)
2. **Shared action availability (implemented).** Register one `action(cx, name).requires(rule).run(handler)` for every independently invocable operation. Additional `Ui::enable` rules also have to pass. [Tests for the six invocation paths](../../tests/access.rs) exercise revocation, scope replacement, shortcut priority and window isolation. [Craft named actions](../../src/rx/actions.rs)
3. **Batched provider adapter.** Start with a fake provider that can return mixed outcomes, partial replies, and out-of-order results. Deduplicate matching keys within a session and publish the batch in one reactive transaction. Map missing, expired, and uncorrelated replies to a closed gate, with retry for provider failures. Keep the working set bounded by session and active navigation. Attach a real provider behind the same contract when the application chooses one. [AuthZEN evaluations](https://openid.net/specs/authorization-api-1_0-final.html) · [OpenFGA batch checks](https://openfga.dev/docs/getting-started/perform-check)

## Acceptance checks

| Scenario | Pass condition |
| --- | --- |
| Cold deep link, denial, or provider outage | The public fallback renders correctly. Zero protected loaders start before a current allow. |
| Route changes during a pending check or load | Late replies and payloads never remount or populate the old route. |
| Logout or tenant switch while an allowed view is open | The old view, overlays, accessible nodes, and scope-owned work are removed. A pressed or queued action from the old scope cannot activate protected work through that scope. |
| Same action in the toolbar, menu, shortcut, and accessibility tree | Each surface follows the same decision. The service independently validates every operation. |
| A 100-row list with multiple actions per row | Network calls scale with unique uncached checks and the configured batch limit. A repeated check shares the in-flight result. A decision update touches only its subscribers. |
| Permission changes between viewing and writing | The service evaluates the current authorization requirement and rejects the write when the caller no longer qualifies. The client refreshes or closes the view from the updated result. |

The [enterprise benchmark](ACCESS_CONTROL_BENCHMARK.md) measures the 100-row list, per-action changes, team changes and project revocation. When a network adapter is available, benchmark the deep link and list on cold and warm navigation. Record p95 time to first authorized paint, policy calls, checks per batch, reactive updates, and time from a revocation event to gate closure. Replay the same workload with a slow or unavailable provider. Set budgets after measuring Craft's baseline and the chosen adapter.
