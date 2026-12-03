use craft_ui::rx::prelude::*;
use tracker::model::Data;
use tracker::{Ids, Screen, app};
#[test]
#[ignore]
fn open() {
    let mut t = Harness::rx(1280.0, 820.0, app(Data::seeded()));
    let _ = t.frame();
    if std::env::var("OPEN").is_ok() {
        match std::env::var("OPEN").unwrap().as_str() {
            "issues" => { t.click(Ids::Nav(Screen::Issues)); let _ = t.frame(); }
            _ => {
                t.click(Ids::Nav(Screen::Board)); let _ = t.frame();
                let id = (1..=240).find(|&id| t.exists(Ids::Right(id))).unwrap();
                if std::env::var("MOVE").is_ok() { t.click(Ids::Right(id)); let _ = t.frame(); }
            }
        }
    }
}
