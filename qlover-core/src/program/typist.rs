//! Turns the text to type into the keys that a program picks for it.

use alloc::{string::String, vec::Vec};
use core::mem;

use serde_json::Value;

use crate::{
    formatting::OutputCommand,
    program::{Keys, Program, RenderRequest},
};

/// Types text by the keys of a [`Program`], which may hold back its end until more text follows.
#[derive(Debug, Clone, Default)]
pub struct Typist {
    /// Text that is formatted but not typed.
    held: String,
    /// Mode that the text was held back in.
    mode: Value,
}

impl Typist {
    /// Returns the text that is formatted but not typed.
    pub fn held(&self) -> &str {
        &self.held
    }

    /// Turns the commands of a stroke into those to send, in the mode of the program after it.
    pub fn render(
        &mut self,
        program: &dyn Program,
        mode: &Value,
        commands: Vec<OutputCommand>,
    ) -> Vec<OutputCommand> {
        let mut output = Vec::new();
        if self.mode != *mode {
            self.flush(program, &mut output);
            self.mode.clone_from(mode);
        }
        for command in commands {
            match command {
                OutputCommand::Backspace(count) => {
                    let typed = (0..count).filter(|_| self.held.pop().is_none()).count();
                    if typed > 0 {
                        output.push(OutputCommand::Backspace(typed));
                    }
                }
                OutputCommand::Text(text) => {
                    self.held.push_str(&text);
                    self.type_held(program, false, &mut output);
                }
                command => {
                    self.flush(program, &mut output);
                    output.push(command);
                }
            }
        }
        output
    }

    /// Types the text held back.
    fn flush(&mut self, program: &dyn Program, output: &mut Vec<OutputCommand>) {
        if !self.held.is_empty() {
            self.type_held(program, true, output);
        }
    }

    /// Types the text held back but for what the program holds back again, which is nothing at the
    /// end.
    fn type_held(&mut self, program: &dyn Program, end: bool, output: &mut Vec<OutputCommand>) {
        let request = RenderRequest {
            text: mem::take(&mut self.held),
            mode: self.mode.clone(),
            end,
        };
        let Some(reply) = program.render(&request) else {
            output.push(OutputCommand::Text(request.text));
            return;
        };
        output.extend(reply.keys.into_iter().map(|keys| match keys {
            Keys::Text(text) => OutputCommand::Text(text),
            Keys::Type(text) => OutputCommand::Type(text),
            Keys::Press(combo) => OutputCommand::KeyCombo(combo),
            Keys::Action(name) => OutputCommand::Action(name),
        }));
        if !end {
            let typed = request.text.chars().count().saturating_sub(reply.held);
            self.held = request.text.chars().skip(typed).collect();
        }
    }
}
