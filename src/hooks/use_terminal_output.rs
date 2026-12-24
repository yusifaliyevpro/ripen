use ink_tui::prelude::*;

/// What the loading screen shows.
#[derive(Clone, PartialEq, Default)]
pub struct TerminalOutput {
    pub message: String,
    pub command: String,
    pub lines: Vec<String>,
}

#[derive(Clone, Copy)]
pub struct ChangeTerminalOutput {
    set_output: SetState<TerminalOutput>,
    max_lines: usize,
}

/// Keeps the last `max_lines` lines of some output.
pub fn use_terminal_output(max_lines: usize) -> (TerminalOutput, ChangeTerminalOutput) {
    let (output, set_output) = use_state(TerminalOutput::default);
    (output, ChangeTerminalOutput { set_output, max_lines })
}

impl ChangeTerminalOutput {
    fn update(self, change: impl Fn(&mut TerminalOutput) + 'static) {
        self.set_output.update(move |mut output| {
            change(&mut output);
            output
        });
    }

    pub fn add_line(self, line: String) {
        self.update(move |output| {
            output.lines.push(line.clone());
            let excess = output.lines.len().saturating_sub(self.max_lines);
            output.lines.drain(..excess);
        });
    }

    pub fn set_message(self, message: String) {
        self.update(move |output| output.message.clone_from(&message));
    }

    pub fn set_command(self, command: String) {
        self.update(move |output| output.command.clone_from(&command));
    }

    pub fn reset(self) {
        self.set_output.set(TerminalOutput::default());
    }
}
