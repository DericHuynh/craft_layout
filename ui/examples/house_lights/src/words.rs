use craft_ui::prelude::*;

#[name(Id)]
pub enum Ids {
    Seat(u8),
    Guest,
    Quantity,
    AddDonation,
    TicketClass,
    Total,
    Due,
    Book,
    Notice,
    Available,
    Selected,
    Results,
    LedgerDetails,
    Sold,
    Gross,
    Donations,
}

#[messages]
pub enum Msg {
    #[text("Lantern Theatre")]
    Theatre,
    #[text("The Night Ferry")]
    Performance,
    #[text("Saturday  ·  7:30 pm  ·  Studio 2")]
    Schedule,
    #[text("Box office")]
    Sell,
    #[text("Guest list")]
    Ledger,
    #[text("Seating plan")]
    Map,
    #[text("{0} available")]
    Available(usize),
    #[text("Stage")]
    Stage,
    #[text("Available")]
    Open,
    #[text("Selected")]
    Chosen,
    #[text("Sold")]
    Sold,
    #[text("Seat {0}")]
    Seat(String),
    #[text("Choose up to six seats.")]
    LimitHint,
    #[text("Six selected. Deselect a seat to switch.")]
    AtLimit,
    #[text("Ticket order")]
    Order,
    #[text("Select seats on the map")]
    Empty,
    #[text("{0} selected")]
    Quantity(u64),
    #[text("Ticket class")]
    Class,
    #[text("Guest name")]
    Guest,
    #[text("Full name")]
    NameHint,
    #[text("Add $5 to the access fund")]
    Donate,
    #[text("Total")]
    Due,
    #[text("${0}")]
    Money(u64),
    #[text("Unavailable")]
    Unavailable,
    #[text("Reserve seats")]
    Reserve,
    #[text("Clear")]
    Clear,
    #[text("Reservation {0} for {1}")]
    Booked(u32, String),
    #[text("Tickets sold")]
    TicketsSold,
    #[text("Gross receipts")]
    Gross,
    #[text("Access fund")]
    Donations,
    #[text("Search guests")]
    Search,
    #[text("Search by name or booking number")]
    Query,
    #[text("Reservations")]
    Bookings,
    #[text("Booking")]
    Number,
    #[text("Seats")]
    Seats,
    #[text("Paid")]
    Paid,
    #[text("No reservations found")]
    EmptyList,
    #[text("{0} shown")]
    Results(usize),
    #[text("Choose a guest to see their tickets.")]
    NoGuest,
    #[text("Cancel reservation")]
    Cancel,
    #[text("Release seats and refund ${0}?")]
    Confirm(u64),
    #[text("Keep booking")]
    Keep,
    #[text("Release seats")]
    Release,
    #[text("Undo cancellation")]
    Undo,
    #[text("Clear overlapping draft seats to undo.")]
    Conflict,
}
