//! Programs in WebAssembly modules.
//!
//! A module imports nothing, so that it reaches neither files nor the network, and exports:
//!
//! | Export             | Type                | Meaning                                               |
//! |--------------------|---------------------|-------------------------------------------------------|
//! | `memory`           | memory              | Where requests and replies are                        |
//! | `qlover_abi`       | `() -> i32`         | Version of this interface, [`ABI`]                    |
//! | `qlover_alloc`     | `(i32) -> i32`      | Returns room for a request of a size in bytes         |
//! | `qlover_translate` | `(i32, i32) -> i64` | Answers a [`StrokeRequest`]                           |
//! | `qlover_render`    | `(i32, i32) -> i64` | Answers a [`RenderRequest`], if exported              |
//! | `qlover_look_up`   | `(i32, i32) -> i64` | Lists outlines for `{ "text": … }`, if exported       |
//!
//! Requests and replies are JSON in UTF-8. Each request also has the `options` of the system file.
//! A function takes the address and the size of its request, whose room it owns from then on, and
//! returns the address of its reply in the upper half of the result and the size in the lower one.
//! The reply stays valid until the next call. `null` stands for no answer.
//!
//! A call that runs for too long or fails has no answer, and the next one starts the module anew.

#[cfg(test)]
mod test;

use std::{
    fmt,
    sync::{Mutex, PoisonError},
};

use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use thiserror::Error;
use wasmi::{
    Config, Engine, Instance, Linker, Memory, Module, Store, StoreLimits, StoreLimitsBuilder,
    TypedFunc,
};

use crate::model::{
    dictionary::Outline,
    program::{Program, RenderReply, RenderRequest, StrokeReply, StrokeRequest},
};

/// Version of the interface between qlover and programs.
pub const ABI: i32 = 2;

/// Fuel for a call, about one unit for each instruction, which lasts about a second.
const FUEL: u64 = 500_000_000;

/// Number of bytes that the memory of a program can grow to.
const MAX_MEMORY: usize = 64 << 20;

/// Error of loading a program.
#[derive(Debug, Error)]
pub enum ProgramError {
    /// The file is not a WebAssembly module that qlover can start.
    #[error("invalid program")]
    Module(#[from] wasmi::Error),
    /// The program is for another version of the interface.
    #[error("program interface {found} is not supported; Qlover has version {ABI}")]
    Abi {
        /// Version that the program declares.
        found: i32,
    },
    /// The module does not export its memory.
    #[error("the program does not export its memory")]
    NoMemory,
}

/// Error of a call of a program.
#[derive(Debug, Error)]
enum CallError {
    /// The program failed, ran out of fuel, or could not start.
    #[error(transparent)]
    Load(#[from] ProgramError),
    /// The program gave an address out of its memory.
    #[error("address out of memory")]
    Address,
    /// The request does not fit into the interface, or the reply is not what it should be.
    #[error("invalid message")]
    Message(#[from] serde_json::Error),
}

impl From<wasmi::Error> for CallError {
    fn from(e: wasmi::Error) -> Self {
        Self::Load(e.into())
    }
}

/// Function of a module that answers a request.
type Answer = TypedFunc<(i32, i32), i64>;

/// Module that was started.
struct Running {
    /// State of the module.
    store: Store<StoreLimits>,
    /// Memory of the module.
    memory: Memory,
    /// `qlover_alloc`.
    alloc: TypedFunc<i32, i32>,
    /// `qlover_translate`.
    translate: Answer,
    /// `qlover_render`, if exported.
    render: Option<Answer>,
    /// `qlover_look_up`, if exported.
    look_up: Option<Answer>,
}

impl Running {
    /// Starts a module.
    fn start(module: &Module) -> Result<Self, ProgramError> {
        let limits = StoreLimitsBuilder::new().memory_size(MAX_MEMORY).build();
        let mut store = Store::new(module.engine(), limits);
        store.limiter(|limits| limits);
        store.set_fuel(FUEL)?;
        let instance = Linker::new(module.engine()).instantiate_and_start(&mut store, module)?;
        let abi = instance.get_typed_func::<(), i32>(&store, "qlover_abi")?;
        let found = abi.call(&mut store, ())?;
        if found != ABI {
            return Err(ProgramError::Abi { found });
        }
        let memory = instance.get_memory(&store, "memory");
        Ok(Self {
            memory: memory.ok_or(ProgramError::NoMemory)?,
            alloc: instance.get_typed_func(&store, "qlover_alloc")?,
            translate: instance.get_typed_func(&store, "qlover_translate")?,
            render: optional(&instance, &store, "qlover_render")?,
            look_up: optional(&instance, &store, "qlover_look_up")?,
            store,
        })
    }

    /// Calls a function with a request, and reads its reply.
    fn call<T: DeserializeOwned>(
        &mut self,
        function: Answer,
        request: &[u8],
    ) -> Result<Option<T>, CallError> {
        self.store.set_fuel(FUEL)?;
        let size = i32::try_from(request.len()).map_err(|_| CallError::Address)?;
        let at = self.alloc.call(&mut self.store, size)?;
        self.memory
            .write(&mut self.store, address(at), request)
            .map_err(|_| CallError::Address)?;
        let reply = function.call(&mut self.store, (at, size))?.cast_unsigned();
        let (start, size) = (reply >> 32, reply & u64::from(u32::MAX));
        let reply = usize::try_from(start).ok().zip(usize::try_from(size).ok());
        let reply = reply.and_then(|(start, size)| {
            let memory = self.memory.data(&self.store);
            memory.get(start..start.checked_add(size)?)
        });
        Ok(serde_json::from_slice(reply.ok_or(CallError::Address)?)?)
    }
}

/// Reads an address of a module, which is unsigned.
fn address(at: i32) -> usize {
    at.cast_unsigned() as usize
}

/// Returns a function of a module, or `None` if it does not export one.
fn optional(
    instance: &Instance,
    store: &Store<StoreLimits>,
    name: &str,
) -> Result<Option<Answer>, wasmi::Error> {
    let exported = instance.get_export(store, name);
    exported
        .map(|_| instance.get_typed_func(store, name))
        .transpose()
}

/// Request with the options of the system.
#[derive(Serialize)]
struct WithOptions<'a, T> {
    /// Fields of the request.
    #[serde(flatten)]
    request: &'a T,
    /// Options of the system file.
    options: &'a Map<String, Value>,
}

/// Request for the outlines of a text.
#[derive(Serialize)]
struct LookUpRequest<'a> {
    /// Text to find.
    text: &'a str,
}

/// [`Program`] in a WebAssembly module.
pub struct WasmProgram {
    /// Compiled module.
    module: Module,
    /// Options of the system file.
    options: Map<String, Value>,
    /// Started module, or `None` after a call that failed.
    running: Mutex<Option<Running>>,
}

impl fmt::Debug for WasmProgram {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WasmProgram")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl WasmProgram {
    /// Loads a module, with the options for each request.
    ///
    /// # Errors
    ///
    /// Returns a [`ProgramError`] if the module is not valid, imports anything, lacks an export or
    /// is for another version of the interface.
    pub fn new(module: &[u8], options: Map<String, Value>) -> Result<Self, ProgramError> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let module = Module::new(&Engine::new(&config), module)?;
        let running = Running::start(&module)?;
        Ok(Self {
            module,
            options,
            running: Mutex::new(Some(running)),
        })
    }

    /// Answers a request with one of the functions, or returns `None` if it is not exported, has no
    /// answer or fails.
    fn answer<T: DeserializeOwned>(
        &self,
        function: impl Fn(&Running) -> Option<Answer>,
        request: &impl Serialize,
    ) -> Option<T> {
        let mut guard = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        let mut call = || {
            let running = match &mut *guard {
                Some(running) => running,
                stopped => stopped.insert(Running::start(&self.module)?),
            };
            let Some(function) = function(running) else {
                return Ok(None);
            };
            let request = serde_json::to_vec(&WithOptions {
                request,
                options: &self.options,
            })?;
            running.call(function, &request)
        };
        let answer: Result<_, CallError> = call();
        answer.unwrap_or_else(|e| {
            log::warn!("the program of the system failed: {e}");
            *guard = None;
            None
        })
    }
}

impl Program for WasmProgram {
    fn translate(&self, request: &StrokeRequest) -> Option<StrokeReply> {
        self.answer(|running| Some(running.translate), request)
    }

    fn render(&self, request: &RenderRequest) -> Option<RenderReply> {
        self.answer(|running| running.render, request)
    }

    fn look_up(&self, text: &str) -> Vec<Outline> {
        let found = self.answer(|running| running.look_up, &LookUpRequest { text });
        found.unwrap_or_default()
    }
}
