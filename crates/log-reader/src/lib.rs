//! Vigil log reader: turns EVE Online game and chat log files into signals.
//!
//! Everything here follows `data/patterns/vigil_log_patterns.json` (the "spec"):
//!
//! 1. [`Spec`] loads and compiles the spec file.
//! 2. [`decode`] turns file bytes into text (UTF-16 with a byte order mark, else UTF-8).
//! 3. [`LogFile::parse`] reads the file name, the header (`Listener:`) and the log lines.
//! 4. [`clean`] strips markup from a message and remembers its first colour.
//! 5. [`Spec::classify`] tries the patterns in order; the first match wins.
//!
//! 6. [`Tailer`] follows the files while EVE writes them (polling, byte offset per file,
//!    sessions older than 26 h ignored).
//!
//! The timing rules (fight end, red hold, ...) are built on top of this crate.

mod clean;
mod decode;
mod file;
mod spec;
mod tail;

pub use clean::{clean, Cleaned};
pub use decode::{decode, split_lines, Encoding};
pub use file::{EveTime, FileName, Header, LogFile, LogLine};
pub use spec::{Format, Kind, Match, Pattern, Spec, SpecError};
pub use tail::{TailEvent, TailOptions, TailedFile, Tailer};
