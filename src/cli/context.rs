use std::fmt::Display;

pub struct CliContext {
    pub verbose: bool,
    pub quiet: bool,
}

impl CliContext {
    pub fn show_progress(&self, no_progress: bool) -> bool {
        !no_progress && !self.quiet
    }

    pub fn info(&self, msg: impl Display) {
        if !self.quiet {
            println!("{msg}");
        }
    }

    pub fn debug(&self, msg: impl Display) {
        if self.verbose && !self.quiet {
            println!("{msg}");
        }
    }
}
