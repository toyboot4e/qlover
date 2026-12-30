//! Steno engine of qlover as a C library, for the firmware of keyboards.
//!
//! `include/qlover.h` declares it. There is one engine, which only one thread may use. On a
//! keyboard, it allocates from memory that the firmware gives to [`qlover_start`].

#![cfg_attr(target_os = "none", no_std)]

#[cfg(target_os = "none")]
mod bare;
#[cfg(test)]
mod test;

extern crate alloc;

use alloc::vec::Vec;
use core::{cell::UnsafeCell, ffi::c_void, slice};

use qlover_core::{
    keyboard::{Event, Keyboard},
    table::{Table, TableError},
};

/// Result of [`qlover_start`].
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The engine is ready.
    Ok = 0,
    /// The bytes are not a table.
    NoTable = 1,
    /// The table is for another version of the engine.
    Version = 2,
    /// The table is damaged.
    Damaged = 3,
}

/// Kinds of [`CEvent`]s.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Presses and releases a key.
    Tap = 0,
    /// Types a character without a key.
    Char = 1,
    /// Runs a command of the dictionaries.
    Command = 2,
}

/// [`Event`] for C.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CEvent {
    /// Which of the other fields count.
    pub kind: Kind,
    /// Usage of the key to tap in the keyboard page of USB HID.
    pub usage: u8,
    /// Modifiers held with it, as in the first byte of a boot keyboard report.
    pub modifiers: u8,
    /// Unicode code point of the character to type.
    pub character: u32,
    /// Command in UTF-8, which has no zero at its end and lives until the callback returns.
    pub command: *const u8,
    /// Number of bytes of the command.
    pub command_size: usize,
}

/// Callback that takes each event of a stroke, in order, with the pointer given along with it.
pub type Emit = unsafe extern "C" fn(context: *mut c_void, event: *const CEvent);

/// The engine, before and after [`qlover_start`].
struct Engine(UnsafeCell<Option<Keyboard<'static>>>);

#[expect(unsafe_code, reason = "the C functions are for one thread only")]
// SAFETY: Callers of the C functions must use one thread, which has the only access.
unsafe impl Sync for Engine {}

/// The only engine.
static ENGINE: Engine = Engine(UnsafeCell::new(None));

/// Runs a function on the engine if it is started.
///
/// # Safety
///
/// No other call may be in progress, on any thread.
#[expect(unsafe_code, reason = "C has no way to hold the engine")]
unsafe fn with_engine(run: impl FnOnce(&mut Keyboard<'static>) -> Vec<Event>) -> Vec<Event> {
    // SAFETY: The caller has the only access.
    let engine = unsafe { &mut *ENGINE.0.get() };
    engine.as_mut().map(run).unwrap_or_default()
}

/// Passes events to a callback.
///
/// # Safety
///
/// The callback must be sound to call with the context.
#[expect(unsafe_code, reason = "calls a function of C")]
unsafe fn emit_all(events: &[Event], emit: Emit, context: *mut c_void) {
    for event in events {
        let mut c = CEvent {
            kind: Kind::Tap,
            usage: 0,
            modifiers: 0,
            character: 0,
            command: core::ptr::null(),
            command_size: 0,
        };
        match event {
            Event::Tap(tap) => {
                c.usage = tap.usage;
                c.modifiers = tap.modifiers;
            }
            Event::Char(character) => {
                c.kind = Kind::Char;
                c.character = u32::from(*character);
            }
            Event::Command(command) => {
                c.kind = Kind::Command;
                c.command = command.as_ptr();
                c.command_size = command.len();
            }
        }
        // SAFETY: The caller vouches for the callback, and the event outlives the call.
        unsafe { emit(context, &raw const c) };
    }
}

/// Starts the engine with a table that `qlover export` wrote, or starts it over with another one.
///
/// The size of the table may be larger than it is. The heap is only for keyboards.
///
/// # Safety
///
/// The table must stay readable and unchanged from now on. The heap must be memory that nothing
/// else uses from now on, and the same in each call. No other call may be in progress.
#[expect(unsafe_code, reason = "exported to C")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qlover_start(
    table: *const u8,
    table_size: usize,
    heap: *mut u8,
    heap_size: usize,
) -> Status {
    // SAFETY: The caller has the only access.
    let engine = unsafe { &mut *ENGINE.0.get() };
    *engine = None;
    #[cfg(target_os = "none")]
    // SAFETY: The engine was the only user of the heap, which the caller vouches for.
    unsafe {
        bare::start_heap(heap, heap_size);
    }
    #[cfg(not(target_os = "none"))]
    let _ = (heap, heap_size);
    // SAFETY: The caller vouches for the table.
    let bytes = unsafe { slice::from_raw_parts(table, table_size) };
    match Table::new(bytes) {
        Ok(table) => {
            *engine = Some(Keyboard::new(table));
            Status::Ok
        }
        Err(TableError::Magic) => Status::NoTable,
        Err(TableError::Version(_)) => Status::Version,
        Err(TableError::Damaged) => Status::Damaged,
    }
}

/// Forgets the keys held and the text typed, for when other keys type or the keyboard changes the
/// computer that it types on.
///
/// # Safety
///
/// No other call may be in progress.
#[expect(unsafe_code, reason = "exported to C")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qlover_reset() {
    // SAFETY: As for this function.
    unsafe {
        with_engine(|engine| {
            engine.reset();
            Vec::new()
        });
    }
}

/// Takes the steno keys held now, and passes what to do to the callback once a chord is complete.
///
/// The keys are bits as in the reports of Plover HID, where the first key is the highest bit.
///
/// # Safety
///
/// The callback must be sound to call with the context, and must not call this library. No other
/// call may be in progress.
#[expect(unsafe_code, reason = "exported to C")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qlover_update(held: u64, emit: Emit, context: *mut c_void) {
    // SAFETY: As for this function.
    unsafe {
        let events = with_engine(|engine| engine.update(held));
        emit_all(&events, emit, context);
    }
}

/// Translates a complete chord, for a firmware that detects chords by itself.
///
/// The keys are bits as in [`qlover_update`].
///
/// # Safety
///
/// As for [`qlover_update`].
#[expect(unsafe_code, reason = "exported to C")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qlover_chord(keys: u64, emit: Emit, context: *mut c_void) {
    // SAFETY: As for this function.
    unsafe {
        let events = with_engine(|engine| engine.chord(keys));
        emit_all(&events, emit, context);
    }
}
