//! 领域层：纯业务模型与错误，不依赖任何基础设施。

pub mod command;
pub mod error;
pub mod event;
pub mod player;
pub mod process;
pub mod server_config;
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
pub use server_config::{
    IssueSeverity, JourneyPermissions, LaunchPlan, LegacyMigration, ParamCategory, ParamKind,
    ParamOption, PasswordAction, PathEntry, PathListing, ServerConfigInput, ServerConfigView,
    ServerParamSpec, ServerSettings, TriState, ValidationIssue, WorldEntry, WorldListing,
    WorldQuery, build_launch_plan, derive_world_path, field_map_to_settings,
    import_legacy_server_config, is_journey_permission_suffix, is_managed_cli_flag,
    is_managed_config_key, parse_legacy_cli_args, render_server_config_lines, server_param_specs,
    settings_to_field_map, validate_extra_args_tokens, validate_server_settings,
};
pub use user::User;
