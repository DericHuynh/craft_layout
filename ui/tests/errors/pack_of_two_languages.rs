// A language pack's translations must all be in one language.
craft_ui::messages! { pub enum A in a_views { Hi => "Hi" } }
craft_ui::messages! { pub enum B in b_views { Bye => "Bye" } }
craft_ui::translations! { pub GermanA for A as "de" { A::Hi => "Hallo" } }
craft_ui::translations! { pub FrenchB for B as "fr" { B::Bye => "Salut" } }
craft_ui::language_pack! { pub Mixed = GermanA, FrenchB }

fn main() {}
