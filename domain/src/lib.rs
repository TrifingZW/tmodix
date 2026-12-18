//! 领域层：纯业务模型与错误，不依赖任何基础设施。

pub mod command;
pub mod error;
pub mod event;
pub mod player;
pub mod process;
pub mod user;

pub use command::{
    ArgKind, ArgSpec, ArgValue, Availability, BoolStyle, CommandSpec, DangerLevel, build_command,
    builtin_commands, find_command, mask_raw_command, parse_playing_output, sanitize_raw_command,
    strip_ansi,
};
pub use error::DomainError;
pub use event::{ConsoleSnapshot, LogLine, LogStream, ServerEvent};
pub use player::{ParseStatus, Player, PlayerSnapshot, PlayerSource};
pub use process::{ProcessState, ProcessStatus, Readiness};
pub use user::User;
