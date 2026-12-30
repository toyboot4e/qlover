//! Programs of steno systems, for logic that a system file cannot describe.
//!
//! [`wasm`] runs programs in WebAssembly modules.

#[cfg(test)]
pub(crate) mod test;
#[cfg(test)]
mod typist;
pub mod wasm;

pub use qlover_core::program::*;
