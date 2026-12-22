//! Exit codes shared by the command-line tool and automation.
//!
//! Errors take precedence over incomplete coverage, which takes precedence
//! over drift.

/// Process exit status of the `cubrid-schema` tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    /// Complete capture, or equivalent snapshots.
    Ok = 0,
    /// Confirmed drift in diff mode.
    Drift = 1,
    /// Input or execution failure.
    Error = 2,
    /// Incomplete coverage.
    Incomplete = 3,
}

impl Status {
    /// Numeric exit code.
    pub fn code(self) -> u8 {
        self as u8
    }

    /// Combine two outcomes using the documented precedence.
    pub fn combine(self, other: Status) -> Status {
        fn rank(s: Status) -> u8 {
            match s {
                Status::Ok => 0,
                Status::Drift => 1,
                Status::Incomplete => 2,
                Status::Error => 3,
            }
        }
        if rank(other) > rank(self) {
            other
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Status::*;

    #[test]
    fn errors_precede_incomplete_which_precedes_drift() {
        assert_eq!(Drift.combine(Incomplete), Incomplete);
        assert_eq!(Incomplete.combine(Error), Error);
        assert_eq!(Ok.combine(Drift), Drift);
        assert_eq!(Error.combine(Drift), Error);
    }
}
