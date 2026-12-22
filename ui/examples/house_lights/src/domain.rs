//! Pricing inputs are separate from the final receipt. A price edit can
//! change an unsold reservation without repricing a ticket already issued.
use craft_ui::prelude::*;

pub const ROWS: u8 = 6;
pub const COLUMNS: u8 = 8;
pub const CAPACITY: usize = (ROWS * COLUMNS) as usize;
pub const LIMIT: usize = 6;

pub fn seat_name(index: u8) -> String {
    format!(
        "{}{}",
        (b'A' + index / COLUMNS) as char,
        1 + index % COLUMNS
    )
}

#[messages]
#[derive(Copy, Default)]
pub enum Ticket {
    #[default]
    #[text("Standard")]
    Standard,
    #[text("Program +$4")]
    Program,
    #[text("Patron +$10")]
    Patron,
}

impl Ticket {
    fn supplement(self) -> u64 {
        match self {
            Self::Standard => 0,
            Self::Program => 4,
            Self::Patron => 10,
        }
    }
}

#[models]
pub mod state {
    use super::*;

    #[derive(Clone, Default, PartialEq, Model)]
    pub struct Cart {
        pub seats: Vec<u8>,
        pub ticket: Ticket,
        pub donate: bool,
    }

    #[computed]
    impl Cart {
        pub fn quantity(&self) -> u64 {
            self.seats.len() as u64
        }

        pub fn donation(&self) -> u64 {
            if self.donate { 5 } else { 0 }
        }

        pub fn extras(&self) -> u64 {
            self.quantity() * self.ticket.supplement() + self.donation()
        }

        pub fn full(&self) -> bool {
            self.seats.len() >= LIMIT
        }

        pub fn seat_list(&self) -> String {
            self.seats
                .iter()
                .copied()
                .map(seat_name)
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    #[derive(Model, Default)]
    pub struct Office {
        pub cart: Cart,
        pub ledger: bool,
        pub selected: Option<u32>,
        pub pending_cancel: Option<u32>,
    }
}

use state::Cart;

impl Cart {
    pub fn toggle(&mut self, seat: u8) {
        match self.seats.binary_search(&seat) {
            Ok(at) => {
                self.seats.remove(at);
            }
            Err(at) if !self.full() => self.seats.insert(at, seat),
            Err(_) => {}
        }
    }

    pub fn overlaps(&self, other: &Cart) -> bool {
        self.seats.iter().any(|s| other.seats.contains(s))
    }
}

#[derive(Clone, PartialEq)]
pub struct Booking {
    pub id: u32,
    pub guest: String,
    pub cart: Cart,
    pub paid: u64,
}

pub fn seed() -> [Booking; 5] {
    use Ticket::*;
    let paid = |id, name: &str, seats: &[u8], ticket, donate, paid| Booking {
        id,
        guest: name.into(),
        cart: Cart {
            seats: seats.to_vec(),
            ticket,
            donate,
        },
        paid,
    };
    [
        paid(101, "Inez Reed", &[0, 1, 2], Standard, false, 72),
        paid(102, "Rory Lane", &[12, 13], Patron, true, 73),
        paid(103, "Sam Rivers", &[22, 23], Program, false, 56),
        paid(104, "Inès Park", &[26, 27, 28, 29], Standard, false, 96),
        paid(105, "Theo Bell", &[37, 38], Program, true, 61),
    ]
}
