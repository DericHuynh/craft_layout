# Scoped backing representation: follow-up experiments

These standalone Rust 2024 probes are **research, not part of the UI API**.
Run `sh check.sh` from this directory to reproduce the positive and negative
cases. The conditional Clone/Copy implementation in `#[view]` is independent
of the representation experiments.

## Starting point

An identity projection can use Rust's native output lifetime elision to
resolve an arbitrary path, including a type alias, without a proc macro
knowing how many lifetime parameters it takes:

```rust
trait Output { type Value; }
impl<'s, T> Output for fn(&'s ()) -> T { type Value = T; }
type Scoped<F> = <F as Output>::Value;
```

A field declared as the projection is invariant in the lifetime. Moving
the projection to a type alias specializing a nominal, field-generic
backing struct instead preserves covariance:

```rust
struct Backing<C> { child: C }
type Parent<'s> = Backing<Scoped<fn(&'s ()) -> Child>>;
```

This is compile-time machinery, with no additional allocation or field.
It does change the nominal identity model, which must be handled carefully.

## What the follow-up solves in isolation

| Concern | Result | Probe |
| --- | --- | --- |
| Tuple constructors and destructuring | A glob re-export of the backing constructor plus a same-name type alias preserves both namespaces. A validity bound prevents constructing unrelated backing instantiations. | `combined_repr.rs` |
| Generic parameter appearing only inside a projected child alias | A recoverable child parameter tuple supplies an associated-type equality bound, which constrains the original generic in inherent and trait impls. A private identity witness supplies typed conversions for the backing fields. | `combined_repr.rs` |
| Generic methods and constructors without impl-level recovery | Move the generic to the method and use the equality witness; a factory returning Self gives inference an anchor. This does not solve generic trait impls by itself. | `generic_methods_self.rs` |
| Direct recursive state | Keep self-recursive fields on the backing struct, using its nominal Self instead of passing the alias as a type argument. The tree remains covariant and cloneable. | `recursive_repr.rs` |
| Conditional fields | Collect only active fields with cfg-gated macro invocations before emitting the representation and alias. Tested with both feature configurations, including a type defined only when the feature is active. | `cfg_backing.rs` |
| Privacy and readable Debug | Name the backing type the same as the state in a private module, restrict the validity witness, and forward only the constructor. Debug retains the state name, but type_name still exposes its backing path and generic arguments. | `combined_repr.rs`, `recursive_repr.rs` |

The generic recovery probe works through a real type alias, including a
`Parent::new(...)` call, tuple pattern, covariance, and an implementation of
a trait whose signature has the scope but not the payload parameter. A
wrong tuple constructor and the original projection-only impl both fail.

## Important limits

An arbitrary type alias need not preserve its input parameters. A projection
can map two distinct payload types to exactly the same field type. The
`noninjective.rs` probe demonstrates that two resulting backing aliases
become interchangeable. A nominal generic struct would retain distinct
type identities. This is not just a compiler diagnostic: the proposed
representation can change type equality.

The recoverable-parameter technique therefore requires evidence that the
field types carry the original parameters injectively. It is suitable for
a child view state with a known parameter mapping. It is not a blanket
solution for arbitrary aliases, whose definitions a proc macro cannot
inspect. Other open cases include mutually recursive states, recursion that
changes generic arguments, advanced const/generic/lifetime mappings, ordinary
unattributed impls on projected aliases, local items, and complete hygiene
and visibility handling. A sealed equality witness cannot manufacture lost
type information.

A universal backing representation could carry an explicit
`PhantomData` marker for otherwise erased parameters. That preserves
identity but changes struct literals and patterns, even if it costs no
runtime bytes. It is not a transparent migration.

## Recommended direction

1. Keep the conditional field-trait implementation on nominal structs.
2. Explore output projections for function/closure return types, which
   do not require changing the identity of a state struct.
3. For nested view states, prefer a nominal representation when the
   scope and parameter mapping are known. One avenue is a namespaced
   companion macro exported alongside each attributed state; the ordinary
   type and macro namespaces allow this without a new user attribute.
   Raw Rust aliases cannot automatically publish that metadata.
4. If a generic backing representation is used, limit it to cases with
   sufficient evidence to retain nominal semantics. A fully general
   fallback continues to need an explicit scope marker (or opt-in to
   marker-bearing state).

Do not enable the backing rewrite globally on the strength of these
standalone probes. It needs integration tests in the actual framework,
including type identity, trait coherence, remounts and scope-escape failures.
