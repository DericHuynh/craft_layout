//! craft_planes' `Writer` inbox (`src/shared.rs`: `Inbox::push`,
//! `Inbox::take`, `Cx::receive`): a lock-free stack of sent edits. A send
//! allocates a node, then loops: `node.next = head` (the head it read),
//! `compare_exchange(head, node)`; on failure it reads the head again.
//! `take` swaps the whole stack out (`swap(null)`), walks it and turns it
//! around. Nothing is ever popped alone.
//!
//! Modelled over addresses that may be reused: a node taken out and freed
//! may be allocated again for a later send, while a sender still holds an
//! old head it read (ABA). State: the head, each address's `next`, the
//! edits sent since the last take, in send order (`sent`), each sender's
//! node and the head it expects. Invariant (`inv`): the stack from the
//! head, following `next`, is `sent` reversed, its addresses distinct;
//! a sender's node is in no stack.
//!
//! Proved: each step keeps it (a send's `next = head` write, a failed and
//! a successful compare-exchange whatever the head went through, a take,
//! an address reused for a new send); a successful compare-exchange puts
//! exactly its edit on top (`sent` grows by it); a take returns `sent`, in
//! the order sent, and leaves nothing behind. So no edit is lost or run
//! twice, and the reuse of an address (ABA) changes nothing: the exchange
//! succeeds only when the head is the address its node points at, and
//! that address, whatever it was before, is the stack's top then.
use vstd::prelude::*;

verus! {

pub open spec fn null() -> int { 0 }

pub struct Sender { pub node: int, pub expect: int }

pub struct S {
    pub head: int,
    pub next: Map<int, int>,
    /// Sent since the last take, oldest first.
    pub sent: Seq<int>,
    pub senders: Seq<Sender>,
}

/// The stack from the head: `sent` reversed (newest first).
pub open spec fn stack(s: S) -> Seq<int> { s.sent.reverse() }

pub open spec fn inv(s: S) -> bool {
    let l = stack(s);
    &&& forall|i: int| 0 <= i < l.len() ==> #[trigger] l[i] != null() && s.next.dom().contains(l[i])
    &&& (l.len() == 0 ==> s.head == null()) && (l.len() > 0 ==> s.head == l[0])
    &&& forall|i: int| 0 <= i < l.len() - 1 ==> s.next[#[trigger] l[i]] == l[i + 1]
    &&& l.len() > 0 ==> s.next[l[l.len() - 1]] == null()
    &&& forall|i: int, j: int| 0 <= i < j < l.len() ==> l[i] != l[j]
    // A sender's node is its own: in no stack, no other sender's.
    &&& forall|t: int, i: int| 0 <= t < s.senders.len() && 0 <= i < l.len() ==> #[trigger] s.senders[t].node != #[trigger] l[i]
    &&& forall|t: int| 0 <= t < s.senders.len() ==> #[trigger] s.senders[t].node != null()
}

/// A send starts: a node at `addr` (fresh, or one taken and freed: in no
/// stack, no other sender's), the head read.
pub open spec fn start(s: S, addr: int) -> S {
    S { senders: s.senders.push(Sender { node: addr, expect: s.head }), next: s.next.insert(addr, s.head), ..s }
}

/// `node.next = expect` (each loop round, before the exchange).
pub open spec fn link(s: S, t: int) -> S { S { next: s.next.insert(s.senders[t].node, s.senders[t].expect), ..s } }

/// The exchange fails (the head is not what it expected): it reads it.
pub open spec fn fail(s: S, t: int) -> S { S { senders: s.senders.update(t, Sender { expect: s.head, ..s.senders[t] }), ..s } }

/// The exchange succeeds (the head is what it expected): its node is the
/// head, its edit sent; the sender is done.
pub open spec fn succeed(s: S, t: int) -> S {
    S { head: s.senders[t].node, sent: s.sent.push(s.senders[t].node), senders: s.senders.remove(t), ..s }
}

/// `take`: the whole stack swapped out; returns it turned around.
pub open spec fn take(s: S) -> (S, Seq<int>) { (S { head: null(), sent: Seq::empty(), ..s }, stack(s).reverse()) }

pub proof fn lemma_empty(next: Map<int, int>) ensures inv(S { head: null(), next, sent: Seq::empty(), senders: Seq::empty() }) {
    assert(stack(S { head: null(), next, sent: Seq::empty(), senders: Seq::empty() }) =~= Seq::<int>::empty());
}

pub proof fn lemma_start(s: S, addr: int)
    requires inv(s), addr != null(),
        forall|i: int| 0 <= i < stack(s).len() ==> #[trigger] stack(s)[i] != addr,
        forall|t: int| 0 <= t < s.senders.len() ==> #[trigger] s.senders[t].node != addr,
    ensures inv(start(s, addr)),
{
    let h = start(s, addr);
    assert(stack(h) == stack(s));
    assert forall|i: int| 0 <= i < stack(h).len() - 1 implies h.next[#[trigger] stack(h)[i]] == stack(h)[i + 1] by {
        assert(stack(s)[i] != addr);
    }
    if stack(h).len() > 0 { assert(stack(s)[stack(s).len() - 1] != addr); }
    assert forall|t: int, i: int| 0 <= t < h.senders.len() && 0 <= i < stack(h).len() implies #[trigger] h.senders[t].node != #[trigger] stack(h)[i] by {
        if t < s.senders.len() { assert(h.senders[t] == s.senders[t]); }
    }
    assert forall|i: int| 0 <= i < stack(h).len() implies #[trigger] stack(h)[i] != null() && h.next.dom().contains(stack(h)[i]) by {}
}

pub proof fn lemma_link(s: S, t: int)
    requires inv(s), 0 <= t < s.senders.len(),
    ensures inv(link(s, t)),
{
    let h = link(s, t);
    let n = s.senders[t].node;
    assert(stack(h) == stack(s));
    assert forall|i: int| 0 <= i < stack(h).len() - 1 implies h.next[#[trigger] stack(h)[i]] == stack(h)[i + 1] by {
        assert(stack(s)[i] != n);
    }
    if stack(h).len() > 0 { assert(stack(s)[stack(s).len() - 1] != n); }
}

pub proof fn lemma_fail(s: S, t: int)
    requires inv(s), 0 <= t < s.senders.len(),
    ensures inv(fail(s, t)),
{
    let h = fail(s, t);
    assert(stack(h) == stack(s));
    assert forall|u: int, i: int| 0 <= u < h.senders.len() && 0 <= i < stack(h).len() implies #[trigger] h.senders[u].node != #[trigger] stack(h)[i] by {
        assert(h.senders[u].node == s.senders[u].node);
    }
    assert forall|u: int| 0 <= u < h.senders.len() implies #[trigger] h.senders[u].node != null() by {
        assert(h.senders[u].node == s.senders[u].node);
    }
}

/// A successful exchange: the head was what it expected, and its node
/// points there (`link` since the last read). Whatever the head went
/// through (taken, freed, its address reused), the node goes on top of the
/// stack as it is now.
pub proof fn lemma_succeed(s: S, t: int)
    requires inv(s), 0 <= t < s.senders.len(), s.head == s.senders[t].expect, s.next[s.senders[t].node] == s.senders[t].expect,
        s.next.dom().contains(s.senders[t].node),
        // Senders' nodes are distinct (each allocated apart).
        forall|a: int, b: int| 0 <= a < b < s.senders.len() ==> s.senders[a].node != s.senders[b].node,
    ensures inv(succeed(s, t)), stack(succeed(s, t)) == seq![s.senders[t].node] + stack(s), succeed(s, t).sent == s.sent.push(s.senders[t].node),
{
    let h = succeed(s, t);
    let n = s.senders[t].node;
    let (l, m) = (stack(s), stack(h));
    assert(m =~= seq![n] + l) by {
        assert(h.sent.reverse() =~= seq![n] + s.sent.reverse());
    }
    assert forall|i: int| 0 <= i < m.len() - 1 implies h.next[#[trigger] m[i]] == m[i + 1] by {
        if i == 0 { if l.len() == 0 { assert(s.head == null()); } else { assert(s.head == l[0]); } }
        else { assert(m[i] == l[i - 1]); }
    }
    if l.len() == 0 { assert(m.len() == 1 && h.next[m[0]] == null()); }
    else { assert(m[m.len() - 1] == l[l.len() - 1]); }
    assert forall|i: int, j: int| 0 <= i < j < m.len() implies m[i] != m[j] by {
        if i == 0 { assert(m[j] == l[j - 1]); assert(s.senders[t].node != l[j - 1]); }
        else { assert(m[i] == l[i - 1] && m[j] == l[j - 1]); }
    }
    assert forall|u: int, i: int| 0 <= u < h.senders.len() && 0 <= i < m.len() implies #[trigger] h.senders[u].node != #[trigger] m[i] by {
        let uu = if u < t { u } else { u + 1 };
        assert(h.senders[u] == s.senders[uu]);
        if i == 0 { assert(uu != t); } else { assert(m[i] == l[i - 1]); }
    }
    assert forall|u: int| 0 <= u < h.senders.len() implies #[trigger] h.senders[u].node != null() by {
        let uu = if u < t { u } else { u + 1 };
        assert(h.senders[u] == s.senders[uu]);
    }
    assert forall|i: int| 0 <= i < m.len() implies #[trigger] m[i] != null() && h.next.dom().contains(m[i]) by {
        if i > 0 { assert(m[i] == l[i - 1]); }
    }
}

/// A take returns every edit sent since the last, in the order sent, and
/// leaves an empty stack.
pub proof fn lemma_take(s: S)
    requires inv(s),
    ensures inv(take(s).0), take(s).1 == s.sent, stack(take(s).0).len() == 0,
{
    assert(s.sent.reverse().reverse() =~= s.sent);
    assert(stack(take(s).0) =~= Seq::<int>::empty());
}

/// ABA: a sender read head `a` (the stack's top then); the stack was
/// taken, `a` freed and allocated again for another send that went on top,
/// so the head is `a` again. The first sender's exchange succeeds, and its
/// node goes on top of the stack as it is: `[mine, a]`, where `a` is the
/// new edit. Nothing lost: the old `a` was taken (run) before.
pub proof fn lemma_aba(a: int, mine: int, next: Map<int, int>)
    requires a != null(), mine != null(), a != mine,
    ensures ({
        let s0 = S { head: null(), next, sent: Seq::empty(), senders: Seq::empty() };
        let s1 = succeed(start(s0, a), 0);
        let s2 = start(s1, mine);
        let (s3, taken) = take(s2);
        let s4 = succeed(start(s3, a), 1);
        let s5 = succeed(link(s4, 0), 0);
        taken == seq![a] && s4.head == a && s5.sent == seq![a, mine] && inv(s5)
    }),
{
    let s0 = S { head: null(), next, sent: Seq::empty(), senders: Seq::empty() };
    lemma_empty(next);
    let s1a = start(s0, a);
    lemma_start(s0, a);
    let s1 = succeed(s1a, 0);
    lemma_succeed(s1a, 0);
    assert(stack(s1) =~= seq![a]);
    let s2 = start(s1, mine);
    lemma_start(s1, mine);
    assert(s2.senders[0].expect == a);
    let (s3, taken) = take(s2);
    lemma_take(s2);
    assert(taken =~= seq![a]);
    let s4a = start(s3, a);
    assert(stack(s3) =~= Seq::<int>::empty());
    lemma_start(s3, a);
    let s4 = succeed(s4a, 1);
    lemma_succeed(s4a, 1);
    assert(s4.senders.len() == 1 && s4.senders[0].node == mine && s4.senders[0].expect == a && s4.head == a);
    let s5a = link(s4, 0);
    lemma_link(s4, 0);
    lemma_succeed(s5a, 0);
    assert(succeed(s5a, 0).sent =~= seq![a, mine]);
}

} // verus!
