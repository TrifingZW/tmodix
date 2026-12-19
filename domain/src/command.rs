use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;

/// 原始控制台输入长度上限
pub const MAX_RAW_COMMAND_CHARS: usize = 512;

/// 参数值类型
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum ArgValue {
    /// 自由文本
    Text(String),
    /// 整数
    Integer(i64),
    /// 枚举选项值
    Enum(String),
    /// 布尔值
    Boolean(bool),
    /// 玩家名称
    Player(String),
}

/// 布尔参数的呈现语义
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoolStyle {
    /// 开启时直接输出参数键名，关闭时省略
    Flag,
    /// 输出 `true` 或 `false`
    Literal,
}

/// 参数规格
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ArgKind {
    /// 文本参数
    Text {
        max_len: usize,
    },
    /// 整数参数
    Integer {
        min: i64,
        max: i64,
    },
    /// 枚举参数
    Enum {
        options: Vec<String>,
    },
    /// 布尔参数
    Boolean {
        style: BoolStyle,
    },
    /// 在线玩家参数
    Player,
}

/// 命令参数定义
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArgSpec {
    /// 参数字段键
    pub key: String,
    /// 界面标签
    pub label: String,
    /// 辅助说明
    pub help: Option<String>,
    /// 参数类型
    pub kind: ArgKind,
    /// 是否必填
    pub required: bool,
    /// 默认值
    pub default: Option<ArgValue>,
}

/// 操作风险级别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DangerLevel {
    /// 无副作用或只读
    Safe,
    /// 修改运行状态或配置
    Mutating,
    /// 破坏性操作（踢出、封禁等）
    Destructive,
}

/// 命令可用时机
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// 进程存活即可
    Always,
    /// 仅运行中可用
    Running,
}

/// 可翻译为界面的命令能力规格
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandSpec {
    /// 能力唯一标识
    pub id: String,
    /// 分类名称
    pub category: String,
    /// 界面标题
    pub title: String,
    /// 功能说明
    pub description: String,
    /// 发送到服务端的命令名
    pub command: String,
    /// 参数定义
    pub args: Vec<ArgSpec>,
    /// 危险操作确认文案
    pub confirm: Option<String>,
    /// 风险级别
    pub danger: DangerLevel,
    /// 可用时机
    pub availability: Availability,
    /// 参数是否需要脱敏，不写入日志与历史
    pub sensitive: bool,
}

/// 依据规格校验参数并构造单行命令
pub fn build_command(
    spec: &CommandSpec,
    values: &BTreeMap<String, ArgValue>,
) -> Result<String, DomainError> {
    // 1) 拒绝规格未声明的参数键，避免绕过校验追加指令片段
    for key in values.keys() {
        if !spec.args.iter().any(|arg| &arg.key == key) {
            return Err(DomainError::InvalidInput(format!("未知参数：{key}")));
        }
    }

    let mut tokens = vec![spec.command.clone()];

    // 2) 逐项校验参数并转换为命令行片段
    for arg in &spec.args {
        let value = values.get(&arg.key).or(arg.default.as_ref());

        let Some(value) = value else {
            if arg.required {
                return Err(DomainError::InvalidInput(format!("缺少参数：{}", arg.label)));
            }
            continue;
        };

        if let Some(token) = validate_arg(arg, value)? {
            tokens.push(token);
        }
    }

    let line = tokens.join(" ");
    if line.is_empty() || line.chars().any(char::is_control) {
        return Err(DomainError::InvalidInput("构造出的命令不合法".to_string()));
    }

    Ok(line)
}

fn validate_arg(arg: &ArgSpec, value: &ArgValue) -> Result<Option<String>, DomainError> {
    match (&arg.kind, value) {
        (
            ArgKind::Text {
                max_len,
            },
            ArgValue::Text(raw),
        ) => {
            let text = raw.trim();
            if text.is_empty() {
                if arg.required {
                    return Err(DomainError::InvalidInput(format!("参数不能为空：{}", arg.label)));
                }
                return Ok(None);
            }
            if text.chars().count() > *max_len {
                return Err(DomainError::InvalidInput(format!(
                    "参数 {} 不能超过 {max_len} 个字符",
                    arg.label
                )));
            }
            if text.chars().any(char::is_control) {
                return Err(DomainError::InvalidInput(format!(
                    "参数 {} 不能包含控制字符",
                    arg.label
                )));
            }
            Ok(Some(text.to_string()))
        }
        (
            ArgKind::Integer {
                min,
                max,
            },
            ArgValue::Integer(number),
        ) => {
            if number < min || number > max {
                return Err(DomainError::InvalidInput(format!(
                    "参数 {} 必须在 {min} 到 {max} 之间",
                    arg.label
                )));
            }
            Ok(Some(number.to_string()))
        }
        (
            ArgKind::Enum {
                options,
            },
            ArgValue::Enum(choice),
        ) => {
            if !options.iter().any(|option| option == choice) {
                return Err(DomainError::InvalidInput(format!(
                    "参数 {} 不在可选范围内",
                    arg.label
                )));
            }
            Ok(Some(choice.clone()))
        }
        (
            ArgKind::Boolean {
                style,
            },
            ArgValue::Boolean(enabled),
        ) => match style {
            BoolStyle::Flag => Ok((*enabled).then(|| arg.key.clone())),
            BoolStyle::Literal => Ok(Some(
                if *enabled {
                    "true"
                } else {
                    "false"
                }
                .to_string(),
            )),
        },
        (ArgKind::Player, ArgValue::Player(raw)) => {
            let name = raw.trim();
            if name.is_empty() {
                return Err(DomainError::InvalidInput("玩家名称不能为空".to_string()));
            }
            if name.chars().count() > 64 {
                return Err(DomainError::InvalidInput("玩家名称过长".to_string()));
            }
            if name.chars().any(char::is_control) {
                return Err(DomainError::InvalidInput("玩家名称不能包含控制字符".to_string()));
            }
            Ok(Some(name.to_string()))
        }
        _ => Err(DomainError::InvalidInput(format!("参数 {} 的取值类型不匹配", arg.label))),
    }
}

/// 校验并规范化原始控制台输入
pub fn sanitize_raw_command(input: &str) -> Result<String, DomainError> {
    let line = input.trim();
    if line.is_empty() {
        return Err(DomainError::InvalidInput("命令不能为空".to_string()));
    }
    if line.chars().count() > MAX_RAW_COMMAND_CHARS {
        return Err(DomainError::InvalidInput(format!(
            "命令不能超过 {MAX_RAW_COMMAND_CHARS} 个字符"
        )));
    }
    if line.chars().any(char::is_control) {
        return Err(DomainError::InvalidInput("命令不能包含控制字符或换行".to_string()));
    }

    Ok(line.to_string())
}

/// 对敏感命令的参数值进行脱敏
pub fn mask_raw_command(input: &str, specs: &[CommandSpec]) -> String {
    let line = input.trim();
    let mut parts = line.split_whitespace();
    let Some(command) = parts.next() else {
        return String::new();
    };

    let is_sensitive =
        specs.iter().any(|spec| spec.sensitive && spec.command.eq_ignore_ascii_case(command));
    if !is_sensitive {
        return line.to_string();
    }

    if parts.next().is_some() {
        format!("{command} ***")
    } else {
        command.to_string()
    }
}

/// 内置命令能力目录
pub fn builtin_commands() -> Vec<CommandSpec> {
    #[allow(clippy::too_many_arguments)]
    fn spec(
        id: &str,
        category: &str,
        title: &str,
        description: &str,
        command: &str,
        args: Vec<ArgSpec>,
        danger: DangerLevel,
        confirm: Option<&str>,
    ) -> CommandSpec {
        CommandSpec {
            id: id.to_string(),
            category: category.to_string(),
            title: title.to_string(),
            description: description.to_string(),
            command: command.to_string(),
            args,
            confirm: confirm.map(str::to_string),
            danger,
            availability: Availability::Running,
            sensitive: false,
        }
    }

    fn text_arg(key: &str, label: &str, help: &str, max_len: usize) -> ArgSpec {
        ArgSpec {
            key: key.to_string(),
            label: label.to_string(),
            help: Some(help.to_string()),
            kind: ArgKind::Text {
                max_len,
            },
            required: true,
            default: None,
        }
    }

    fn player_arg() -> ArgSpec {
        ArgSpec {
            key: "player".to_string(),
            label: "玩家".to_string(),
            help: Some("选择在线玩家".to_string()),
            kind: ArgKind::Player,
            required: true,
            default: None,
        }
    }

    let mut password = spec(
        "password",
        "管理",
        "设置服务器密码",
        "修改进入服务器所需的密码，参数不会写入日志与命令历史。",
        "password",
        vec![text_arg("password", "新密码", "留空或由管理员填写，最长 64 个字符", 64)],
        DangerLevel::Mutating,
        None,
    );
    password.sensitive = true;

    vec![
        spec(
            "save",
            "服务器",
            "保存世界",
            "立即将当前世界数据保存到磁盘。",
            "save",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "help",
            "服务器",
            "查看命令帮助",
            "请求服务端输出可用命令列表。",
            "help",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "playing",
            "玩家",
            "查询在线玩家",
            "请求服务端输出当前在线玩家列表。",
            "playing",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "motd",
            "服务器",
            "设置欢迎语",
            "设置玩家进入服务器时看到的欢迎信息。",
            "motd",
            vec![text_arg("message", "欢迎语", "最长 256 个字符", 256)],
            DangerLevel::Mutating,
            None,
        ),
        spec(
            "maxplayers",
            "服务器",
            "查询最大玩家数",
            "查询当前服务器允许同时在线的最大玩家数量。",
            "maxplayers",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "port",
            "服务器",
            "查询监听端口",
            "查询当前服务器监听端口。",
            "port",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "say",
            "服务器",
            "发送广播消息",
            "向所有在线玩家发送一条聊天消息。",
            "say",
            vec![text_arg("message", "消息内容", "最长 256 个字符", 256)],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "version",
            "服务器",
            "查看版本",
            "输出服务端版本信息。",
            "version",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "time",
            "世界",
            "查看游戏时间",
            "输出当前世界的游戏内时间。",
            "time",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "seed",
            "世界",
            "查看世界种子",
            "输出当前世界的种子。",
            "seed",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "settle",
            "世界",
            "平衡液体",
            "让世界中的液体重新平衡。",
            "settle",
            vec![],
            DangerLevel::Mutating,
            None,
        ),
        password,
        spec(
            "kick",
            "管理",
            "踢出玩家",
            "将指定玩家从服务器中踢出。",
            "kick",
            vec![player_arg()],
            DangerLevel::Destructive,
            Some("确认将选中的玩家踢出服务器？"),
        ),
        spec(
            "ban",
            "管理",
            "封禁玩家",
            "将指定玩家加入服务器黑名单。",
            "ban",
            vec![player_arg()],
            DangerLevel::Destructive,
            Some("确认封禁选中的玩家？"),
        ),
        spec(
            "dawn",
            "世界",
            "切换到黎明",
            "将世界时间设置为黎明。",
            "dawn",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "noon",
            "世界",
            "切换到正午",
            "将世界时间设置为正午。",
            "noon",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "dusk",
            "世界",
            "切换到黄昏",
            "将世界时间设置为黄昏。",
            "dusk",
            vec![],
            DangerLevel::Safe,
            None,
        ),
        spec(
            "midnight",
            "世界",
            "切换到午夜",
            "将世界时间设置为午夜。",
            "midnight",
            vec![],
            DangerLevel::Safe,
            None,
        ),
    ]
}

/// 按标识查找内置命令规格
pub fn find_command<'a>(specs: &'a [CommandSpec], id: &str) -> Option<&'a CommandSpec> {
    specs.iter().find(|spec| spec.id == id)
}

/// 规范化控制台输出行：移除 ANSI、首尾空白与命令提示符前缀
pub fn normalize_console_line(line: &str) -> String {
    let stripped = strip_ansi(line);
    let mut current = stripped.trim();
    while let Some(rest) = current.strip_prefix(": ") {
        current = rest.trim();
    }
    current.to_string()
}

/// 解析 `playing` 输出中的玩家行：`玩家名 (远端地址)`
pub fn parse_player_line(line: &str) -> Option<String> {
    let clean = normalize_console_line(line);
    if !clean.ends_with(')') {
        return None;
    }
    let (name, remote) = clean.rsplit_once(" (")?;
    let remote = remote.strip_suffix(')')?;
    if name.trim().is_empty() || !remote.contains(':') {
        return None;
    }
    Some(name.trim().to_string())
}

/// 解析 `playing` 输出中的汇总行
///
/// 官方输出为 `No players connected.`、`1 player connected.` 或 `N players connected.`。
pub fn parse_players_summary(line: &str) -> Option<usize> {
    let clean = normalize_console_line(line).to_ascii_lowercase();
    if clean.starts_with("no players connected") {
        return Some(0);
    }
    if clean.contains("player connected") || clean.contains("players connected") {
        return clean.split_whitespace().next()?.parse::<usize>().ok();
    }
    None
}

/// 解析 `playing` 完整输出文本列表，返回玩家名称集合
pub fn parse_playing_output(lines: &[String]) -> Option<Vec<String>> {
    let normalized: Vec<String> = lines
        .iter()
        .map(|line| normalize_console_line(line))
        .filter(|line| !line.is_empty())
        .collect();

    let summary_index =
        normalized.iter().rposition(|line| parse_players_summary(line).is_some())?;
    let count = parse_players_summary(&normalized[summary_index])?;

    let mut players = Vec::with_capacity(count);
    for line in &normalized[..summary_index] {
        if let Some(name) = parse_player_line(line) {
            players.push(name);
        }
    }

    (players.len() == count).then_some(players)
}

/// 移除文本中的 ANSI 转义序列
pub fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
        } else {
            output.push(ch);
        }
    }

    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, ArgValue)]) -> BTreeMap<String, ArgValue> {
        pairs.iter().map(|(key, value)| ((*key).to_string(), value.clone())).collect()
    }

    #[test]
    fn builds_text_and_player_commands() {
        let specs = builtin_commands();

        let motd = find_command(&specs, "motd").unwrap();
        assert_eq!(
            build_command(motd, &values(&[("message", ArgValue::Text("欢迎 游玩".into()))]))
                .unwrap(),
            "motd 欢迎 游玩"
        );

        let kick = find_command(&specs, "kick").unwrap();
        assert_eq!(
            build_command(kick, &values(&[("player", ArgValue::Player("Steve".into()))])).unwrap(),
            "kick Steve"
        );
    }

    fn test_spec(id: &str, command: &str, args: Vec<ArgSpec>) -> CommandSpec {
        CommandSpec {
            id: id.to_string(),
            category: "测试".to_string(),
            title: "测试".to_string(),
            description: String::new(),
            command: command.to_string(),
            args,
            confirm: None,
            danger: DangerLevel::Safe,
            availability: Availability::Running,
            sensitive: false,
        }
    }

    #[test]
    fn validates_integer_enum_and_boolean_arguments() {
        let integer_spec = test_spec(
            "count-test",
            "maxplayers",
            vec![ArgSpec {
                key: "count".to_string(),
                label: "最大人数".to_string(),
                help: None,
                kind: ArgKind::Integer {
                    min: 1,
                    max: 255,
                },
                required: true,
                default: None,
            }],
        );
        assert_eq!(
            build_command(&integer_spec, &values(&[("count", ArgValue::Integer(16))])).unwrap(),
            "maxplayers 16"
        );
        assert!(build_command(&integer_spec, &values(&[("count", ArgValue::Integer(0))])).is_err());

        let boolean_spec = test_spec(
            "flag-test",
            "setflag",
            vec![ArgSpec {
                key: "enabled".to_string(),
                label: "启用".to_string(),
                help: None,
                kind: ArgKind::Boolean {
                    style: BoolStyle::Literal,
                },
                required: true,
                default: None,
            }],
        );
        assert_eq!(
            build_command(&boolean_spec, &values(&[("enabled", ArgValue::Boolean(false))]))
                .unwrap(),
            "setflag false"
        );

        let enum_spec = test_spec(
            "time-test",
            "time",
            vec![ArgSpec {
                key: "mode".to_string(),
                label: "模式".to_string(),
                help: None,
                kind: ArgKind::Enum {
                    options: vec!["day".to_string(), "night".to_string()],
                },
                required: true,
                default: None,
            }],
        );
        assert_eq!(
            build_command(&enum_spec, &values(&[("mode", ArgValue::Enum("day".into()))])).unwrap(),
            "time day"
        );
        assert!(
            build_command(&enum_spec, &values(&[("mode", ArgValue::Enum("x".into()))])).is_err()
        );
    }

    #[test]
    fn rejects_injection_unknown_args_and_empty_input() {
        let specs = builtin_commands();
        let motd = find_command(&specs, "motd").unwrap();

        assert!(
            build_command(motd, &values(&[("message", ArgValue::Text("hi\nexit".into()))]))
                .is_err()
        );
        assert!(build_command(motd, &values(&[("other", ArgValue::Text("x".into()))])).is_err());
        assert!(sanitize_raw_command("  \n ").is_err());
        assert!(sanitize_raw_command("save\nexit").is_err());
        assert_eq!(sanitize_raw_command("  save  ").unwrap(), "save");
    }

    #[test]
    fn masks_sensitive_commands() {
        let specs = builtin_commands();
        assert_eq!(mask_raw_command("password secret123", &specs), "password ***");
        assert_eq!(mask_raw_command("PASSWORD secret123", &specs), "PASSWORD ***");
        assert_eq!(mask_raw_command("password", &specs), "password");
        assert_eq!(mask_raw_command("save", &specs), "save");
    }

    #[test]
    fn catalog_ids_are_unique_and_buildable() {
        let specs = builtin_commands();
        let mut ids = std::collections::BTreeSet::new();
        for spec in &specs {
            assert!(ids.insert(spec.id.clone()), "重复的命令标识：{}", spec.id);
            assert!(!spec.command.is_empty());
        }
    }

    #[test]
    fn parses_playing_output_variants() {
        let empty = vec![": No players connected.".to_string()];
        assert_eq!(parse_playing_output(&empty), Some(vec![]));

        let one = vec![": Alice (127.0.0.1:5000)".to_string(), "1 player connected.".to_string()];
        assert_eq!(parse_playing_output(&one), Some(vec!["Alice".into()]));

        let two = vec![
            "\u{1b}[32m: Alice (127.0.0.1:5000)\u{1b}[0m".to_string(),
            "Bob (127.0.0.1:5001)".to_string(),
            "2 players connected.".to_string(),
        ];
        assert_eq!(parse_playing_output(&two), Some(vec!["Alice".into(), "Bob".into()]));

        let malformed =
            vec!["Alice (127.0.0.1:5000)".to_string(), "2 players connected.".to_string()];
        assert_eq!(parse_playing_output(&malformed), None);
        assert_eq!(parse_playing_output(&["unexpected".to_string()]), None);
    }
}
