//! The status line: a message with a severity that the code states, never one guessed from its wording.

/// How serious a status message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Level {
    /// A result or a confirmation.
    #[default]
    Info,
    /// Worth a look, but nothing failed.
    Warn,
    /// Something failed; drawn in the bad colour.
    Error,
}

/// One status-line message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub level: Level,
    pub text: String,
    /// A help topic (key into `help::content::TOPICS`) that explains this message, if there is one.
    pub help: Option<&'static str>,
}

impl Status {
    pub fn info(text: impl Into<String>) -> Self {
        Status {
            level: Level::Info,
            text: text.into(),
            help: None,
        }
    }
    pub fn warn(text: impl Into<String>) -> Self {
        Status {
            level: Level::Warn,
            text: text.into(),
            help: None,
        }
    }
    /// The same message with a "What does this mean?" link to a help topic.
    pub fn with_help(mut self, topic: &'static str) -> Self {
        self.help = Some(topic);
        self
    }
    pub fn error(text: impl Into<String>) -> Self {
        Status {
            level: Level::Error,
            text: text.into(),
            help: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_is_stated_not_guessed() {
        // Wording that used to trigger the old string heuristic is not an error by itself.
        assert_eq!(
            Status::info("Constraint 'x' could not be loaded is fine").level,
            Level::Info
        );
        assert_eq!(Status::error("Optimizer stopped").level, Level::Error);
        assert_eq!(Status::warn("Check the tank").level, Level::Warn);
        assert_eq!(Status::error("x").help, None);
        assert_eq!(
            Status::error("x").with_help("errors.save").help,
            Some("errors.save")
        );
    }
}
