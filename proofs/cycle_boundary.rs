//! Facts about the full solver's depth-first search that hold for any set of
//! ready slots: the search never rewrites a ready slot, and a replay of
//! events that never target a slot keeps its stored value.
use super::{Event, Storage, Compute, replay, kernel};
use super::dfs::*;
use vstd::prelude::*;

verus! {

pub(crate) proof fn ready_nodes_are_not_rewritten(
    s:Search, edges:Edges, initial:spec_fn(int)->Seq<crate::units::Word>, ready:Region, gas:nat,
)
    requires
        forall|k:int| #[trigger] ready(k) ==> (s.state)(k)==kernel::SOLVED,
        forall|i:int| 0<=i<s.todo.len() && (#[trigger] s.todo[i]) is Finish ==> !ready(s.todo[i].key()),
    ensures ({
        let events=drive(s,edges,initial,None,|_:int|true,gas).0;
        forall|i:int| 0<=i<events.len() ==> ({
            let event=#[trigger] events[i];
            &&& !ready(event.target())
            &&& event is Finish ==> event.inputs()==edges(event.target())
        })
    }),
    decreases gas,
{
    if gas>0 && s.todo.len()>0 {
        let t=s.todo.first();
        let k=t.key();
        let it=step(s,edges,initial,None);
        if ready(k) {
            assert(t==s.todo[0]);
            assert(it.event.is_none());
            assert(it.next.state==s.state);
        }
        assert forall|i:int| 0<=i<it.next.todo.len() && (#[trigger] it.next.todo[i]) is Finish
            implies !ready(it.next.todo[i].key()) by {
            if t is Visit && fresh(s,k) {
                let count=edges(k).len();
                if i<count {
                    assert(it.next.todo[i]==Task::Visit(edges(k)[i]));
                } else if i==count {
                    assert(it.next.todo[i]==Task::Finish(k));
                } else {
                    assert(it.next.todo[i]==s.todo[i-count]);
                }
            } else {
                assert(it.next.todo[i]==s.todo[i+1]);
            }
        }
        let restgas=(gas-1) as nat;
        ready_nodes_are_not_rewritten(it.next,edges,initial,ready,restgas);
        if let Some(e)=it.event {
            let rest=drive(it.next,edges,initial,None,|_:int|true,restgas).0;
            let events=drive(s,edges,initial,None,|_:int|true,gas).0;
            assert(!ready(e.target()) && (e is Finish ==> e.inputs()==edges(e.target())));
            assert forall|i:int| 0<=i<events.len() implies ({
                let event=#[trigger] events[i];
                &&& !ready(event.target())
                &&& event is Finish ==> event.inputs()==edges(event.target())
            }) by {
                if i>0 { assert(events[i]==rest[i-1]); }
                else { assert(events[i]==e); }
            }
        }
    }
}

pub(crate) proof fn ready_value_is_retained(events:Seq<Event>, a:Storage, eval:Compute, k:int)
    requires a.contains_key(k),
        forall|i:int| 0<=i<events.len() ==> (#[trigger] events[i]).target()!=k,
    ensures replay(events,a,eval).contains_key(k), replay(events,a,eval)[k]==a[k],
    decreases events.len(),
{
    if events.len()>0 {
        let prefix=events.drop_last();
        assert forall|i:int| 0<=i<prefix.len() implies (#[trigger] prefix[i]).target()!=k by {
            assert(prefix[i]==events[i]);
        }
        ready_value_is_retained(prefix,a,eval,k);
        assert(events.last()==events[events.len()-1]);
    }
}

} // verus!
