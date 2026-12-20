//! A collection whose items load a page at a time (React Aria's
//! `useAsyncList`), as data: which load is current, the cursor of the
//! next page, and whether one is under way. Each load gets a ticket; an
//! answer for a ticket that is no longer current (the query changed, the
//! list was reloaded) is refused, so a cancelled load writes nothing.
//! The cursor a page names is asked for once: scrolling to the end again
//! while it loads, or after it landed, asks for no page twice.

/// What a load is: the first page for a query, or the next one after a
/// cursor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket<C> {
    /// Which load this is: a newer query or reload makes older tickets
    /// stale.
    pub generation: u64,
    /// The page to load: `None` for the first.
    pub cursor: Option<C>,
}

impl<C> Ticket<C> {
    /// Whether it loads more after a page already shown (not the first).
    pub fn is_more(&self) -> bool { self.cursor.is_some() }
}

/// Where a paged load is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Nothing asked yet.
    Idle,
    /// The first page is loading (for a new query, or a reload).
    Loading,
    /// A page after those shown is loading.
    LoadingMore,
    /// Pages shown; more may be asked for if there is a cursor.
    Loaded,
    /// The last load failed.
    Failed,
}

/// A paged load's state (see the [module](self)).
#[derive(Clone, Debug)]
pub struct Pages<C> {
    generation: u64,
    phase: Phase,
    /// The cursor of the page after those shown; `None` when the last
    /// page is shown.
    next: Option<C>,
    /// The cursor last asked for, so a cursor is asked for once.
    asked: Option<C>,
}

impl<C> Default for Pages<C> {
    fn default() -> Self { Pages { generation: 0, phase: Phase::Idle, next: None, asked: None } }
}

impl<C: Clone + PartialEq> Pages<C> {
    /// Nothing loaded yet.
    pub fn new() -> Self { Self::default() }

    /// Starts over (a new query, a reload): the first page, a new
    /// generation, so whatever was loading is stale.
    pub fn start(&mut self) -> Ticket<C> {
        self.generation += 1;
        self.phase = Phase::Loading;
        self.next = None;
        self.asked = None;
        Ticket { generation: self.generation, cursor: None }
    }

    /// The next page, if there is one, nothing is loading, and its cursor
    /// was not asked for already.
    pub fn more(&mut self) -> Option<Ticket<C>> {
        if self.phase != Phase::Loaded { return None; }
        let next = self.next.clone()?;
        if self.asked.as_ref() == Some(&next) { return None; }
        self.asked = Some(next.clone());
        self.phase = Phase::LoadingMore;
        Some(Ticket { generation: self.generation, cursor: Some(next) })
    }

    /// A page for `ticket` landed, naming the cursor of the one after it
    /// (`None`: it was the last). Whether it is current: a stale ticket's
    /// page must not be shown.
    pub fn land(&mut self, ticket: &Ticket<C>, next: Option<C>) -> bool {
        if ticket.generation != self.generation || !self.is_loading() { return false; }
        self.phase = Phase::Loaded;
        self.next = next;
        true
    }

    /// The load for `ticket` failed. Whether it is current.
    pub fn fail(&mut self, ticket: &Ticket<C>) -> bool {
        if ticket.generation != self.generation || !self.is_loading() { return false; }
        self.phase = Phase::Failed;
        true
    }

    /// Stops what is loading: its answer will be stale.
    pub fn cancel(&mut self) {
        if self.is_loading() {
            self.generation += 1;
            self.phase = if self.next.is_some() || self.asked.is_some() { Phase::Loaded } else { Phase::Idle };
            self.asked = None;
        }
    }

    /// Where it is.
    pub fn phase(&self) -> Phase { self.phase }
    /// Whether a page is loading (the first or a later one).
    pub fn is_loading(&self) -> bool { matches!(self.phase, Phase::Loading | Phase::LoadingMore) }
    /// Whether there is a page after those shown.
    pub fn has_more(&self) -> bool { self.next.is_some() }
    /// The current generation.
    pub fn generation(&self) -> u64 { self.generation }
}
