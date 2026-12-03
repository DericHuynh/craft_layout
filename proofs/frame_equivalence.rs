//! Project the native host callbacks onto the verified output view: the
//! rows a frame writes through `TreeAdapter` commit the same rectangle words
//! the retained view publishes.
use vstd::prelude::*;
use crate::retained_view::Outputs;
use crate::{Geometry, Key, RectBits, replay_publication};

verus! {

pub(crate) type NativeEdges = crate::placement_adapter::Edges<f32>;
pub(crate) type NativeOutputs<I> = Map<I, (NativeEdges, NativeEdges)>;
pub(crate) type NativeWrite<I> = (I, NativeEdges, NativeEdges);

pub(crate) open spec fn edge_words<F: crate::prepare_frame::FrameFloat>(edges: NativeEdges) -> RectBits {
    let [[left, right], [top, bottom]] = edges;
    (F::declared_word(left), F::declared_word(right), F::declared_word(top), F::declared_word(bottom))
}

pub(crate) open spec fn callback_words<F: crate::prepare_frame::FrameFloat>(edges: (NativeEdges, NativeEdges)) -> Geometry {
    Geometry { absolute: edge_words::<F>(edges.0), local: edge_words::<F>(edges.1) }
}

/// The native host callback overwrites exactly one row for the logical ID.
pub(crate) open spec fn native_commit<I>(previous: NativeOutputs<I>, rows: Seq<NativeWrite<I>>) -> NativeOutputs<I>
    decreases rows.len(),
{
    if rows.len() == 0 { previous } else {
        let (id, absolute, local) = rows.last();
        native_commit(previous, rows.drop_last()).insert(id, (absolute, local))
    }
}

pub(crate) open spec fn native_rows<I, F: crate::prepare_frame::FrameFloat>(
    events: Seq<NativeWrite<I>>, key: spec_fn(I) -> Key,
) -> Seq<(Key, Geometry)> {
    events.map_values(|event: NativeWrite<I>| (key(event.0), callback_words::<F>((event.1, event.2))))
}

pub(crate) open spec fn project_native_view<I, F: crate::prepare_frame::FrameFloat>(
    visible: Set<Key>, id: spec_fn(Key) -> I, native: NativeOutputs<I>,
) -> Outputs {
    Map::new(visible.filter(|key: Key| native.contains_key(id(key))),
        |key: Key| callback_words::<F>(native[id(key)]))
}

/// Compare actual pairs of host rectangles by their four words on each side.
/// A live incarnation identifies the exact record used by its native callback.
pub(crate) proof fn native_callbacks_project_to_frame_commit<I, F: crate::prepare_frame::FrameFloat>(
    previous: NativeOutputs<I>, rows: Seq<NativeWrite<I>>, visible: Set<Key>,
    id: spec_fn(Key) -> I, key: spec_fn(I) -> Key,
)
    requires
        forall |k: Key| #[trigger] visible.contains(k) ==> key(id(k)) == k,
        forall |i: int| 0 <= i < rows.len() ==> {
            let node = (#[trigger] rows[i]).0;
            visible.contains(key(node)) && id(key(node)) == node
        },
    ensures project_native_view::<I, F>(visible, id, native_commit(previous, rows))
        == replay_publication::apply_rows(project_native_view::<I, F>(visible, id, previous), native_rows::<I, F>(rows, key)),
    decreases rows.len(),
{
    let projected = project_native_view::<I, F>(visible, id, previous);
    let observed = native_rows::<I, F>(rows, key);
    if rows.len() == 0 {
        assert(observed =~= Seq::<(Key, Geometry)>::empty());
    } else {
        let prefix = rows.drop_last();
        assert forall|i: int| 0 <= i < prefix.len() implies
            visible.contains(key((#[trigger] prefix[i]).0)) && id(key(prefix[i].0)) == prefix[i].0 by {
            assert(prefix[i] == rows[i]);
        }
        native_callbacks_project_to_frame_commit::<I, F>(previous, prefix, visible, id, key);
        let (node, absolute, local) = rows.last();
        let record = (absolute, local);
        let current = key(node);
        assert(rows[rows.len() - 1] == rows.last());
        assert(visible.contains(current) && id(current) == node);
        let past = native_commit(previous, prefix);
        let replay = replay_publication::apply_rows(projected, native_rows::<I, F>(prefix, key));
        assert(observed.drop_last() =~= native_rows::<I, F>(prefix, key));
        assert(observed.last() == (current, callback_words::<F>(record)));
        let after = project_native_view::<I, F>(visible, id, past.insert(node, record));
        let expected = replay.insert(current, callback_words::<F>(record));
        assert forall|k: Key| after.contains_key(k) || expected.contains_key(k) implies {
            &&& #[trigger] after.contains_key(k) == expected.contains_key(k)
            &&& after.contains_key(k) ==> after[k] == expected[k]
        } by {
            if k != current {
                assert(visible.contains(k));
                assert(key(id(k)) == k);
                assert(id(k) != node);
            }
        }
        assert(after =~= expected);
    }
}

} // verus!
