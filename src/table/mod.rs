mod raw;
// The inner module shares its parent module's name; kept for the existing layout.
#[allow(clippy::module_inception)]
mod table;

pub use self::{
    raw::{InvalidTableKey, NextValue, RawTable},
    table::{Table, TableInner, TableState},
};
