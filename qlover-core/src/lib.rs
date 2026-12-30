//! The part of qlover that turns strokes into text, which runs on keyboards too.
//!
//! It needs only an allocator. The `qlover` crate adds the files, devices and output of a computer.

#![cfg_attr(not(test), no_std)]

extern crate alloc;

pub mod chord;
pub mod dictionary;
pub mod formatting;
pub mod hid;
pub mod key;
pub mod key_combo;
pub mod keyboard;
pub mod keys;
pub mod program;
pub mod spelling;
pub mod systems;
pub mod table;
pub mod translation;
