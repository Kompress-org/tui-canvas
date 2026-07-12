// src/textarea/state/commandline.rs
// src/textarea/state.rs
#[cfg(feature = "commandline")]
use crate::commandline::{CommandLineCommand, CommandLineRegistry, CommandLineState};




#[cfg(feature = "commandline")]
pub struct TextAreaCommandLineState {
    pub(super) state: CommandLineState,
    pub(super) commands: CommandLineRegistry,
}

#[cfg(feature = "commandline")]
impl Default for TextAreaCommandLineState {
    fn default() -> Self {
        Self {
            state: CommandLineState::new(),
            commands: default_textarea_commandline_commands(),
        }
    }
}

#[cfg(feature = "commandline")]
impl TextAreaCommandLineState {
    pub fn state(&self) -> &CommandLineState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut CommandLineState {
        &mut self.state
    }

    pub fn commands(&self) -> &CommandLineRegistry {
        &self.commands
    }

    pub fn commands_mut(&mut self) -> &mut CommandLineRegistry {
        &mut self.commands
    }
}

#[cfg(feature = "commandline")]
fn default_textarea_commandline_commands() -> CommandLineRegistry {
    let mut registry = CommandLineRegistry::new();
    registry
        .register(
            CommandLineCommand::new("set-number")
                .alias("number")
                .alias("nu")
                .pattern(["set", "number"])
                .pattern(["set", "nu"]),
        )
        .unwrap()
        .register(
            CommandLineCommand::new("set-relative-number")
                .alias("relativenumber")
                .alias("rnu")
                .pattern(["set", "relativenumber"])
                .pattern(["set", "rnu"]),
        )
        .unwrap()
        .register(
            CommandLineCommand::new("set-no-number")
                .alias("nonumber")
                .alias("nonu")
                .pattern(["set", "nonumber"])
                .pattern(["set", "nonu"]),
        )
        .unwrap()
        .register(
            CommandLineCommand::new("no-highlight")
                .alias("noh")
                .alias("nohlsearch"),
        )
        .unwrap();
    registry
}

