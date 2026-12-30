//! Stenography systems, read from a `system.toml` file into a [`data::DataSystem`].

pub mod data;
#[cfg(test)]
pub(crate) mod test;

pub use qlover_core::systems::*;
