//! An avatar's initials, for `rx::components::Avatar`.

#[allow(unused_imports)]
use crate::alloc_prelude::*;






/// The initials an avatar shows for `name`: the first letter or digit of
/// its first two words, upper-cased.
pub(crate) fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|word| word.chars().find(|c| c.is_alphanumeric())).take(2).collect::<String>().to_uppercase()
}
