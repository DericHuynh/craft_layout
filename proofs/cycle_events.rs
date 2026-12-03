//! The events of the full solver's depth-first sizing search and their
//! replay. Shared by `cycles.rs` and `cycle_model.rs`.
use vstd::prelude::*;

verus! {
/// Entering an unsolved slot initializes its provisional bits. Finishing a
/// slot consumes the ordered values currently visible to that invocation. An
/// in-progress read thus sees exactly the same provisional bits as full DFS.
pub enum Event {
    Begin { key:int, provisional:Seq<crate::units::Word> },
    Finish { key:int, reads:Seq<int> },
}

impl Event {
    pub open spec fn target(self) -> int {
        match self { Self::Begin {key,..} | Self::Finish {key,..} => key }
    }
    pub open spec fn inputs(self) -> Seq<int> {
        match self { Self::Begin {..} => Seq::empty(), Self::Finish {reads,..} => reads }
    }
}

pub type Storage = Map<int,Seq<crate::units::Word>>;
pub type Compute = spec_fn(int,Seq<Seq<crate::units::Word>>) -> Seq<crate::units::Word>;

pub open spec fn arguments(reads:Seq<int>, state:Storage) -> Seq<Seq<crate::units::Word>> {
    Seq::new(reads.len(),|i:int| state[reads[i]])
}
pub open spec fn replay(events:Seq<Event>, initial:Storage, eval:Compute) -> Storage
    decreases events.len(),
{
    if events.len() == 0 { initial }
    else {
        let prior = replay(events.drop_last(),initial,eval);
        let event = events.last();
        let value = match event {
            Event::Begin { provisional,.. } => provisional,
            Event::Finish { key,reads } => eval(key,arguments(reads,prior)),
        };
        prior.insert(event.target(),value)
    }
}
pub open spec fn wrote(events:Seq<Event>, key:int) -> bool {
    exists|i:int| 0 <= i < events.len() && (#[trigger] events[i]).target() == key
}
}
