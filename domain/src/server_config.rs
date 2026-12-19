//! tModLoader 服务端启动参数：模型、参数目录、校验、渲染与预览。

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    net::IpAddr,
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::error::DomainError;

/// 三态选项：未设置 / 启用 / 禁用
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TriState {
    #[default]
    Unset,
    Enabled,
    Disabled,
}

impl TriState {
    /// 序列化与表单使用的文本值
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unset => "unset",
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
        }
    }

    /// 从表单文本解析三态值
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "unset" | "" => Some(Self::Unset),
            "enabled" => Some(Self::Enabled),
            "disabled" => Some(Self::Disabled),
            _ => None,
        }
    }
}

/// 旅途模式权限
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct JourneyPermissions {
    pub time_setfrozen: Option<u8>,
    pub time_setdawn: Option<u8>,
    pub time_setnoon: Option<u8>,
    pub time_setdusk: Option<u8>,
    pub time_setmidnight: Option<u8>,
    pub godmode: Option<u8>,
    pub wind_setstrength: Option<u8>,
    pub rain_setstrength: Option<u8>,
    pub time_setspeed: Option<u8>,
    pub rain_setfrozen: Option<u8>,
    pub wind_setfrozen: Option<u8>,
    pub increaseplacementrange: Option<u8>,
    pub setdifficulty: Option<u8>,
    pub biomespread_setfrozen: Option<u8>,
    pub setspawnrate: Option<u8>,
}

impl JourneyPermissions {
    /// 是否未设置任何权限项
    pub fn is_empty(&self) -> bool {
        !self.any_set()
    }

    /// 是否存在已设置的权限项
    pub fn any_set(&self) -> bool {
        self.values().into_iter().any(|(_, value)| value.is_some())
    }

    /// 全部权限值（键名使用配置键后缀）
    pub fn values(&self) -> Vec<(&'static str, Option<u8>)> {
        vec![
            ("time_setfrozen", self.time_setfrozen),
            ("time_setdawn", self.time_setdawn),
            ("time_setnoon", self.time_setnoon),
            ("time_setdusk", self.time_setdusk),
            ("time_setmidnight", self.time_setmidnight),
            ("godmode", self.godmode),
            ("wind_setstrength", self.wind_setstrength),
            ("rain_setstrength", self.rain_setstrength),
            ("time_setspeed", self.time_setspeed),
            ("rain_setfrozen", self.rain_setfrozen),
            ("wind_setfrozen", self.wind_setfrozen),
            ("increaseplacementrange", self.increaseplacementrange),
            ("setdifficulty", self.setdifficulty),
            ("biomespread_setfrozen", self.biomespread_setfrozen),
            ("setspawnrate", self.setspawnrate),
        ]
    }

    /// 按配置键后缀读取权限值
    pub fn get(&self, suffix: &str) -> Option<u8> {
        self.values().into_iter().find(|(name, _)| *name == suffix).and_then(|(_, value)| value)
    }

    /// 按配置键后缀写入权限值
    pub fn set(&mut self, suffix: &str, value: Option<u8>) -> bool {
        let slot = match suffix {
            "time_setfrozen" => &mut self.time_setfrozen,
            "time_setdawn" => &mut self.time_setdawn,
            "time_setnoon" => &mut self.time_setnoon,
            "time_setdusk" => &mut self.time_setdusk,
            "time_setmidnight" => &mut self.time_setmidnight,
            "godmode" => &mut self.godmode,
            "wind_setstrength" => &mut self.wind_setstrength,
            "rain_setstrength" => &mut self.rain_setstrength,
            "time_setspeed" => &mut self.time_setspeed,
            "rain_setfrozen" => &mut self.rain_setfrozen,
            "wind_setfrozen" => &mut self.wind_setfrozen,
            "increaseplacementrange" => &mut self.increaseplacementrange,
            "setdifficulty" => &mut self.setdifficulty,
            "biomespread_setfrozen" => &mut self.biomespread_setfrozen,
            "setspawnrate" => &mut self.setspawnrate,
            _ => return false,
        };
        *slot = value;
        true
    }
}

/// 受管的 tModLoader 服务端启动参数
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerSettings {
    // 世界与存档
    pub world: String,
    pub worldpath: String,
    pub autocreate: Option<u8>,
    pub worldname: String,
    pub seed: String,
    pub difficulty: Option<u8>,
    pub worldrollbackstokeep: Option<u32>,
    pub savedirectory: String,
    pub tmlsavedirectory: String,
    // 网络与连接
    pub port: u16,
    pub maxplayers: u16,
    pub ip: String,
    pub upnp: TriState,
    pub secure: bool,
    pub steam: TriState,
    pub lobby: String,
    pub friendsoffriends: bool,
    // 服务端信息与行为
    pub password: String,
    pub motd: String,
    pub language: String,
    pub banlist: String,
    pub npcstream: Option<u32>,
    pub priority: Option<u8>,
    pub forcepriority: Option<u8>,
    pub slowliquids: TriState,
    pub disableannouncementbox: bool,
    pub announcementboxrange: Option<i32>,
    // 旅途权限
    #[serde(skip_serializing_if = "JourneyPermissions::is_empty")]
    pub journey_permissions: JourneyPermissions,
    // 透传的未识别 serverconfig 行（config.toml 维护）
    pub extra_config: Vec<String>,
}

impl fmt::Debug for ServerSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerSettings")
            .field("world", &self.world)
            .field("worldpath", &self.worldpath)
            .field("autocreate", &self.autocreate)
            .field("worldname", &self.worldname)
            .field("seed", &self.seed)
            .field("difficulty", &self.difficulty)
            .field("worldrollbackstokeep", &self.worldrollbackstokeep)
            .field("savedirectory", &self.savedirectory)
            .field("tmlsavedirectory", &self.tmlsavedirectory)
            .field("port", &self.port)
            .field("maxplayers", &self.maxplayers)
            .field("ip", &self.ip)
            .field("upnp", &self.upnp)
            .field("secure", &self.secure)
            .field("steam", &self.steam)
            .field("lobby", &self.lobby)
            .field("friendsoffriends", &self.friendsoffriends)
            .field("password", &redacted(&self.password))
            .field("motd", &self.motd)
            .field("language", &self.language)
            .field("banlist", &self.banlist)
            .field("npcstream", &self.npcstream)
            .field("priority", &self.priority)
            .field("forcepriority", &self.forcepriority)
            .field("slowliquids", &self.slowliquids)
            .field("disableannouncementbox", &self.disableannouncementbox)
            .field("announcementboxrange", &self.announcementboxrange)
            .field("journey_permissions", &self.journey_permissions)
            .field("extra_config", &self.extra_config)
            .finish()
    }
}

fn redacted(value: &str) -> &'static str {
    if value.is_empty() {
        "<unset>"
    } else {
        "***"
    }
}

impl Default for ServerSettings {
    fn default() -> Self {
        Self {
            world: String::new(),
            worldpath: String::new(),
            autocreate: None,
            worldname: String::new(),
            seed: String::new(),
            difficulty: None,
            worldrollbackstokeep: None,
            savedirectory: String::new(),
            tmlsavedirectory: String::new(),
            port: 7777,
            maxplayers: 8,
            ip: String::new(),
            upnp: TriState::Unset,
            secure: false,
            steam: TriState::Unset,
            lobby: String::new(),
            friendsoffriends: false,
            password: String::new(),
            motd: String::new(),
            language: String::new(),
            banlist: String::new(),
            npcstream: None,
            priority: None,
            forcepriority: None,
            slowliquids: TriState::Unset,
            disableannouncementbox: false,
            announcementboxrange: None,
            journey_permissions: JourneyPermissions::default(),
            extra_config: Vec::new(),
        }
    }
}

impl ServerSettings {
    /// 规范化文本字段：去除首尾空白，清理透传配置行
    pub fn normalize(&mut self) {
        let fields = [
            &mut self.world,
            &mut self.worldpath,
            &mut self.worldname,
            &mut self.seed,
            &mut self.savedirectory,
            &mut self.tmlsavedirectory,
            &mut self.ip,
            &mut self.lobby,
            &mut self.password,
            &mut self.motd,
            &mut self.language,
            &mut self.banlist,
        ];
        for field in fields {
            *field = field.trim().to_string();
        }
        self.extra_config = self
            .extra_config
            .iter()
            .map(|line| line.trim().to_string())
            .filter(|line| !line.is_empty())
            .collect();
    }
}

/// 密码修改动作
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PasswordAction {
    /// 保持现有密码
    #[default]
    Keep,
    /// 设置新密码
    Set(String),
    /// 清除密码
    Clear,
}

impl fmt::Debug for PasswordAction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keep => f.write_str("Keep"),
            Self::Set(_) => f.write_str("Set(***)"),
            Self::Clear => f.write_str("Clear"),
        }
    }
}

/// 保存服务端配置的请求
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfigInput {
    /// 结构化参数；`password` 与 `extra_config` 字段由服务端按动作与既有值处理
    pub settings: ServerSettings,
    /// 密码修改动作
    pub password_action: PasswordAction,
}

/// 参数分类
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamCategory {
    World,
    Network,
    Server,
    Performance,
    Journey,
}

impl ParamCategory {
    pub const ALL: [Self; 5] =
        [Self::World, Self::Network, Self::Server, Self::Performance, Self::Journey];

    /// 分类标题
    pub fn label(self) -> &'static str {
        match self {
            Self::World => "世界与存档",
            Self::Network => "网络与可见性",
            Self::Server => "服务端信息",
            Self::Performance => "性能与进程",
            Self::Journey => "旅途模式权限",
        }
    }

    /// 分类说明
    pub fn description(self) -> &'static str {
        match self {
            Self::World => "世界文件、自动创建与存档目录",
            Self::Network => "端口、人数、监听地址、Steam 与联动设置",
            Self::Server => "密码、欢迎语、语言与封禁列表",
            Self::Performance => "帧同步、进程优先级与公告盒",
            Self::Journey => "仅世界难度为旅途时生效；未设置时不输出",
        }
    }
}

/// 表单元数据控件类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamKind {
    Text,
    Password,
    Integer {
        min: i64,
        max: i64,
    },
    Enum,
    TriState,
    Bool,
    Directory,
    File,
    Ip,
}

/// 枚举选项
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamOption {
    pub value: String,
    pub label: String,
}

/// 参数元数据规格
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerParamSpec {
    pub key: String,
    pub category: ParamCategory,
    pub label: String,
    pub help: String,
    pub kind: ParamKind,
    pub options: Vec<ParamOption>,
    pub placeholder: String,
}

fn option(value: &str, label: &str) -> ParamOption {
    ParamOption {
        value: value.to_string(),
        label: label.to_string(),
    }
}

fn spec(
    key: &str,
    category: ParamCategory,
    label: &str,
    help: &str,
    kind: ParamKind,
    options: Vec<ParamOption>,
    placeholder: &str,
) -> ServerParamSpec {
    ServerParamSpec {
        key: key.to_string(),
        category,
        label: label.to_string(),
        help: help.to_string(),
        kind,
        options,
        placeholder: placeholder.to_string(),
    }
}

fn text(key: &str, category: ParamCategory, label: &str, help: &str) -> ServerParamSpec {
    spec(key, category, label, help, ParamKind::Text, Vec::new(), "")
}

fn directory(key: &str, category: ParamCategory, label: &str, help: &str) -> ServerParamSpec {
    spec(key, category, label, help, ParamKind::Directory, Vec::new(), "")
}

fn file(key: &str, category: ParamCategory, label: &str, help: &str) -> ServerParamSpec {
    spec(key, category, label, help, ParamKind::File, Vec::new(), "")
}

fn boolean(key: &str, category: ParamCategory, label: &str, help: &str) -> ServerParamSpec {
    spec(key, category, label, help, ParamKind::Bool, Vec::new(), "")
}

fn tri_state(key: &str, category: ParamCategory, label: &str, help: &str) -> ServerParamSpec {
    spec(
        key,
        category,
        label,
        help,
        ParamKind::TriState,
        vec![option("enabled", "启用"), option("disabled", "禁用")],
        "未设置",
    )
}

fn enum_field(
    key: &str,
    category: ParamCategory,
    label: &str,
    help: &str,
    options: &[(&str, &str)],
) -> ServerParamSpec {
    spec(
        key,
        category,
        label,
        help,
        ParamKind::Enum,
        options.iter().map(|(value, label)| option(value, label)).collect(),
        "未设置",
    )
}

/// 语言代码与中文名称
pub const LANGUAGE_CODES: [(&str, &str); 9] = [
    ("en-US", "英语"),
    ("de-DE", "德语"),
    ("it-IT", "意大利语"),
    ("fr-FR", "法语"),
    ("es-ES", "西班牙语"),
    ("ru-RU", "俄语"),
    ("zh-Hans", "中文"),
    ("pt-BR", "葡萄牙语"),
    ("pl-PL", "波兰语"),
];

/// 全部受管参数的表单元数据目录
pub fn server_param_specs() -> Vec<ServerParamSpec> {
    let mut specs = vec![
        file(
            "world",
            ParamCategory::World,
            "世界文件",
            "完整 .wld 路径，不要使用 .twld；相对路径按 server_dir 解析",
        ),
        directory(
            "worldpath",
            ParamCategory::World,
            "世界目录",
            "存放世界文件的目录；用于自动创建世界与路径校验",
        ),
        enum_field(
            "autocreate",
            ParamCategory::World,
            "自动创建世界",
            "目标世界不存在时按指定大小创建新世界",
            &[("1", "小型"), ("2", "中型"), ("3", "大型")],
        ),
        text(
            "worldname",
            ParamCategory::World,
            "自动创建世界名称",
            "仅在启用自动创建世界时生效，最长 128 字符",
        ),
        text("seed", ParamCategory::World, "世界种子", "仅在启用自动创建世界时生效，留空表示随机"),
        enum_field(
            "difficulty",
            ParamCategory::World,
            "世界难度",
            "仅在自动创建世界时生效",
            &[("0", "普通"), ("1", "专家"), ("2", "大师"), ("3", "旅途")],
        ),
        spec(
            "worldrollbackstokeep",
            ParamCategory::World,
            "世界回滚备份保留数量",
            "目标版本存在的键；留空表示不设置",
            ParamKind::Integer {
                min: 0,
                max: u32::MAX as i64,
            },
            Vec::new(),
            "未设置",
        ),
        directory(
            "savedirectory",
            ParamCategory::World,
            "存档基础目录（-savedirectory）",
            "仅命令行参数；tModLoader 会在末尾追加 /tModLoader；与精确存档目录二选一",
        ),
        directory(
            "tmlsavedirectory",
            ParamCategory::World,
            "精确存档目录（-tmlsavedirectory）",
            "仅命令行参数；直接指定存档根目录；与存档基础目录二选一",
        ),
        spec(
            "port",
            ParamCategory::Network,
            "监听端口",
            "范围 1 到 65535，默认 7777",
            ParamKind::Integer {
                min: 1,
                max: 65535,
            },
            Vec::new(),
            "",
        ),
        spec(
            "maxplayers",
            ParamCategory::Network,
            "最大玩家数",
            "范围 1 到 255，默认 8",
            ParamKind::Integer {
                min: 1,
                max: 255,
            },
            Vec::new(),
            "",
        ),
        spec(
            "ip",
            ParamCategory::Network,
            "监听 IP 地址",
            "仅命令行参数；留空使用默认监听地址",
            ParamKind::Ip,
            Vec::new(),
            "留空使用默认地址",
        ),
        tri_state(
            "upnp",
            ParamCategory::Network,
            "自动端口转发（UPnP）",
            "启用输出 upnp=1，禁用输出 -noupnp；未设置可能进入交互提示",
        ),
        boolean("secure", ParamCategory::Network, "作弊防护", "启用额外作弊防护（secure=1）"),
        tri_state(
            "steam",
            ParamCategory::Network,
            "Steam 与大厅模式",
            "仅命令行；禁用会禁用 Steam 创意工坊内容并可能重写 Mods/enabled.json",
        ),
        enum_field(
            "lobby",
            ParamCategory::Network,
            "Steam 大厅类型",
            "需要启用 Steam；friends 允许好友加入，private 表示仅邀请加入",
            &[("friends", "friends（好友）"), ("private", "private（仅邀请）")],
        ),
        boolean(
            "friendsoffriends",
            ParamCategory::Network,
            "允许好友的好友加入",
            "仅启用 Steam 且大厅为 friends 时生效",
        ),
        spec(
            "password",
            ParamCategory::Server,
            "服务器密码",
            "敏感字段；最长 64 字符，不会回显到接口、日志或预览",
            ParamKind::Password,
            Vec::new(),
            "",
        ),
        text(
            "motd",
            ParamCategory::Server,
            "欢迎语（MOTD）",
            "玩家进入服务器时看到的消息，最长 256 字符",
        ),
        enum_field(
            "language",
            ParamCategory::Server,
            "服务端语言",
            "tModLoader 控制台与提示使用的语言",
            &LANGUAGE_CODES,
        ),
        file(
            "banlist",
            ParamCategory::Server,
            "封禁列表文件",
            "留空使用默认 banlist.txt；相对路径按 server_dir 解析",
        ),
        spec(
            "npcstream",
            ParamCategory::Performance,
            "NPC 同步距离（npcstream）",
            "0 表示关闭；数值越大带宽越高、敌人跳跃越少，留空表示不设置",
            ParamKind::Integer {
                min: 0,
                max: 10000,
            },
            Vec::new(),
            "未设置",
        ),
        enum_field(
            "priority",
            ParamCategory::Performance,
            "进程优先级（priority）",
            "配置文件优先级",
            &[
                ("0", "0 Realtime"),
                ("1", "1 High"),
                ("2", "2 AboveNormal"),
                ("3", "3 Normal"),
                ("4", "4 BelowNormal"),
                ("5", "5 Idle"),
            ],
        ),
        enum_field(
            "forcepriority",
            ParamCategory::Performance,
            "强制进程优先级（-forcepriority）",
            "仅命令行；覆盖 priority；仅在 Windows 生效",
            &[
                ("0", "0 Realtime"),
                ("1", "1 High"),
                ("2", "2 AboveNormal"),
                ("3", "3 Normal"),
                ("4", "4 BelowNormal"),
                ("5", "5 Idle"),
            ],
        ),
        tri_state(
            "slowliquids",
            ParamCategory::Performance,
            "慢速液体更新（slowliquids）",
            "版本相关配置键，未设置时不输出",
        ),
        boolean(
            "disableannouncementbox",
            ParamCategory::Performance,
            "禁用公告盒线路触发",
            "命令行标志；禁用公告盒被脉冲时发出的文本",
        ),
        spec(
            "announcementboxrange",
            ParamCategory::Performance,
            "公告盒生效范围（像素）",
            "命令行参数；-1 表示全服范围，留空表示不设置",
            ParamKind::Integer {
                min: -1,
                max: i32::MAX as i64,
            },
            Vec::new(),
            "未设置",
        ),
    ];

    let journey_labels = [
        ("time_setfrozen", "时间冻结权限"),
        ("time_setdawn", "设置黎明权限"),
        ("time_setnoon", "设置正午权限"),
        ("time_setdusk", "设置黄昏权限"),
        ("time_setmidnight", "设置午夜权限"),
        ("godmode", "上帝模式权限"),
        ("wind_setstrength", "风力强度权限"),
        ("rain_setstrength", "降雨强度权限"),
        ("time_setspeed", "时间流速权限"),
        ("rain_setfrozen", "降雨冻结权限"),
        ("wind_setfrozen", "风力冻结权限"),
        ("increaseplacementrange", "增加放置范围权限"),
        ("setdifficulty", "设置难度权限"),
        ("biomespread_setfrozen", "生物群落蔓延冻结权限"),
        ("setspawnrate", "刷怪速率权限"),
    ];
    for (suffix, label) in journey_labels {
        specs.push(enum_field(
            &format!("journey_permissions.{suffix}"),
            ParamCategory::Journey,
            label,
            "0 锁定 / 1 仅房主可改 / 2 所有人可改；仅旅途世界生效",
            &[("0", "0 锁定"), ("1", "1 仅房主可改"), ("2", "2 所有人可改")],
        ));
    }

    specs
}

/// 将结构化设置转换为表单键值映射（不包含密码值）
pub fn settings_to_field_map(settings: &ServerSettings) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    put_field(&mut map, "world", settings.world.clone());
    put_field(&mut map, "worldpath", settings.worldpath.clone());
    put_field(
        &mut map,
        "autocreate",
        settings.autocreate.map(|value| value.to_string()).unwrap_or_default(),
    );
    put_field(&mut map, "worldname", settings.worldname.clone());
    put_field(&mut map, "seed", settings.seed.clone());
    put_field(
        &mut map,
        "difficulty",
        settings.difficulty.map(|value| value.to_string()).unwrap_or_default(),
    );
    put_field(
        &mut map,
        "worldrollbackstokeep",
        settings.worldrollbackstokeep.map(|value| value.to_string()).unwrap_or_default(),
    );
    put_field(&mut map, "savedirectory", settings.savedirectory.clone());
    put_field(&mut map, "tmlsavedirectory", settings.tmlsavedirectory.clone());
    put_field(&mut map, "port", settings.port.to_string());
    put_field(&mut map, "maxplayers", settings.maxplayers.to_string());
    put_field(&mut map, "ip", settings.ip.clone());
    put_field(&mut map, "upnp", settings.upnp.as_str().to_string());
    put_field(&mut map, "secure", bool_text(settings.secure));
    put_field(&mut map, "steam", settings.steam.as_str().to_string());
    put_field(&mut map, "lobby", settings.lobby.clone());
    put_field(&mut map, "friendsoffriends", bool_text(settings.friendsoffriends));
    put_field(&mut map, "password", String::new());
    put_field(&mut map, "motd", settings.motd.clone());
    put_field(&mut map, "language", settings.language.clone());
    put_field(&mut map, "banlist", settings.banlist.clone());
    put_field(
        &mut map,
        "npcstream",
        settings.npcstream.map(|value| value.to_string()).unwrap_or_default(),
    );
    put_field(
        &mut map,
        "priority",
        settings.priority.map(|value| value.to_string()).unwrap_or_default(),
    );
    put_field(
        &mut map,
        "forcepriority",
        settings.forcepriority.map(|value| value.to_string()).unwrap_or_default(),
    );
    put_field(&mut map, "slowliquids", settings.slowliquids.as_str().to_string());
    put_field(&mut map, "disableannouncementbox", bool_text(settings.disableannouncementbox));
    put_field(
        &mut map,
        "announcementboxrange",
        settings.announcementboxrange.map(|value| value.to_string()).unwrap_or_default(),
    );
    for (suffix, value) in settings.journey_permissions.values() {
        put_field(
            &mut map,
            &format!("journey_permissions.{suffix}"),
            value.map(|number| number.to_string()).unwrap_or_default(),
        );
    }
    map
}

fn put_field(map: &mut BTreeMap<String, String>, key: &str, value: String) {
    map.insert(key.to_string(), value);
}

fn bool_text(value: bool) -> String {
    if value {
        "true".to_string()
    } else {
        "false".to_string()
    }
}

/// 将表单键值映射转换为结构化设置；保留基线的密码与透传配置
pub fn field_map_to_settings(
    fields: &BTreeMap<String, String>,
    base: &ServerSettings,
) -> (ServerSettings, Vec<ValidationIssue>) {
    let mut settings = base.clone();
    let mut issues = Vec::new();

    for spec in server_param_specs() {
        if spec.key == "password" {
            continue;
        }
        let raw = fields.get(&spec.key).map(|value| value.trim().to_string()).unwrap_or_default();
        let key = spec.key.as_str();

        match key {
            "world" => settings.world = raw,
            "worldpath" => settings.worldpath = raw,
            "autocreate" => {
                if raw.is_empty() {
                    settings.autocreate = None;
                } else {
                    match raw.parse::<u8>() {
                        Ok(value) if (1..=3).contains(&value) => settings.autocreate = Some(value),
                        Ok(_) => {
                            issues.push(ValidationIssue::error(key, "必须是 1、2 或 3"));
                        }
                        Err(_) => issues.push(ValidationIssue::error(key, "必须是整数")),
                    }
                }
            }
            "worldname" => settings.worldname = raw,
            "seed" => settings.seed = raw,
            "difficulty" => {
                if raw.is_empty() {
                    settings.difficulty = None;
                } else {
                    match raw.parse::<u8>() {
                        Ok(value) if value <= 3 => settings.difficulty = Some(value),
                        Ok(_) => issues.push(ValidationIssue::error(key, "必须是 0 到 3")),
                        Err(_) => issues.push(ValidationIssue::error(key, "必须是整数")),
                    }
                }
            }
            "worldrollbackstokeep" => {
                if raw.is_empty() {
                    settings.worldrollbackstokeep = None;
                } else {
                    match raw.parse::<u32>() {
                        Ok(value) => settings.worldrollbackstokeep = Some(value),
                        Err(_) => issues.push(ValidationIssue::error(key, "必须是非负整数")),
                    }
                }
            }
            "savedirectory" => settings.savedirectory = raw,
            "tmlsavedirectory" => settings.tmlsavedirectory = raw,
            "port" => match raw.parse::<u16>() {
                Ok(value) => settings.port = value,
                Err(_) => issues.push(ValidationIssue::error(key, "必须是 1 到 65535 的整数")),
            },
            "maxplayers" => match raw.parse::<u16>() {
                Ok(value) => settings.maxplayers = value,
                Err(_) => issues.push(ValidationIssue::error(key, "必须是 1 到 255 的整数")),
            },
            "ip" => settings.ip = raw,
            "upnp" => match TriState::parse(&raw) {
                Some(value) => settings.upnp = value,
                None => issues.push(ValidationIssue::error(key, "无效的三态选项")),
            },
            "secure" => match parse_bool(&raw) {
                Some(value) => settings.secure = value,
                None => issues.push(ValidationIssue::error(key, "必须是布尔值")),
            },
            "steam" => match TriState::parse(&raw) {
                Some(value) => settings.steam = value,
                None => issues.push(ValidationIssue::error(key, "无效的三态选项")),
            },
            "lobby" => settings.lobby = raw,
            "friendsoffriends" => match parse_bool(&raw) {
                Some(value) => settings.friendsoffriends = value,
                None => issues.push(ValidationIssue::error(key, "必须是布尔值")),
            },
            "motd" => settings.motd = raw,
            "language" => settings.language = raw,
            "banlist" => settings.banlist = raw,
            "npcstream" => match parse_optional_u32(key, &raw, &mut issues, 0, 10000) {
                Some(value) => settings.npcstream = value,
                None => settings.npcstream = None,
            },
            "priority" => match parse_optional_u8(key, &raw, &mut issues, 0, 5) {
                Some(value) => settings.priority = value,
                None => settings.priority = None,
            },
            "forcepriority" => match parse_optional_u8(key, &raw, &mut issues, 0, 5) {
                Some(value) => settings.forcepriority = value,
                None => settings.forcepriority = None,
            },
            "slowliquids" => match TriState::parse(&raw) {
                Some(value) => settings.slowliquids = value,
                None => issues.push(ValidationIssue::error(key, "无效的三态选项")),
            },
            "disableannouncementbox" => match parse_bool(&raw) {
                Some(value) => settings.disableannouncementbox = value,
                None => issues.push(ValidationIssue::error(key, "必须是布尔值")),
            },
            "announcementboxrange" => {
                if raw.is_empty() {
                    settings.announcementboxrange = None;
                } else {
                    match raw.parse::<i32>() {
                        Ok(value) if value >= -1 => settings.announcementboxrange = Some(value),
                        Ok(_) => issues.push(ValidationIssue::error(key, "必须是不小于 -1 的整数")),
                        Err(_) => issues.push(ValidationIssue::error(key, "必须是整数")),
                    }
                }
            }
            _ => {
                if let Some(suffix) = key.strip_prefix("journey_permissions.") {
                    if raw.is_empty() {
                        settings.journey_permissions.set(suffix, None);
                    } else {
                        match raw.parse::<u8>() {
                            Ok(value) if value <= 2 => {
                                settings.journey_permissions.set(suffix, Some(value));
                            }
                            Ok(_) => issues.push(ValidationIssue::error(key, "必须是 0、1 或 2")),
                            Err(_) => issues.push(ValidationIssue::error(key, "必须是 0、1 或 2")),
                        }
                    }
                }
            }
        }
    }

    settings.password = base.password.clone();
    settings.extra_config = base.extra_config.clone();
    settings.normalize();
    (settings, issues)
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_optional_u8(
    key: &str,
    raw: &str,
    issues: &mut Vec<ValidationIssue>,
    min: u8,
    max: u8,
) -> Option<Option<u8>> {
    if raw.is_empty() {
        return Some(None);
    }
    match raw.parse::<u8>() {
        Ok(value) if (min..=max).contains(&value) => Some(Some(value)),
        Ok(_) => {
            issues.push(ValidationIssue::error(key, format!("必须在 {min} 到 {max} 之间")));
            None
        }
        Err(_) => {
            issues.push(ValidationIssue::error(key, "必须是整数"));
            None
        }
    }
}

fn parse_optional_u32(
    key: &str,
    raw: &str,
    issues: &mut Vec<ValidationIssue>,
    min: u32,
    max: u32,
) -> Option<Option<u32>> {
    if raw.is_empty() {
        return Some(None);
    }
    match raw.parse::<u32>() {
        Ok(value) if (min..=max).contains(&value) => Some(Some(value)),
        Ok(_) => {
            issues.push(ValidationIssue::error(key, format!("必须在 {min} 到 {max} 之间")));
            None
        }
        Err(_) => {
            issues.push(ValidationIssue::error(key, "必须是整数"));
            None
        }
    }
}

/// 根据世界目录与世界名称推导新世界文件路径
pub fn derive_world_path(world_dir: &str, worldname: &str) -> Option<String> {
    let dir = world_dir.trim().trim_end_matches(['/', '\\']);
    let name = worldname.trim();
    if dir.is_empty() || name.is_empty() || name.contains(['/', '\\']) {
        return None;
    }
    Some(format!("{dir}/{name}.wld"))
}

/// 世界列表查询条件（空值表示未设置或使用默认位置）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WorldQuery {
    pub worldpath: String,
    pub savedirectory: String,
    pub tmlsavedirectory: String,
    pub current_world: String,
}

/// 发现到的世界文件
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldEntry {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: i64,
    pub in_world_dir: bool,
}

/// 世界发现结果
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldListing {
    pub world_dir: String,
    pub world_dir_exists: bool,
    pub worlds: Vec<WorldEntry>,
}

/// 目录/文件浏览条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathEntry {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: i64,
}

/// 目录/文件浏览结果
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathListing {
    pub path: String,
    pub parent: Option<String>,
    pub directories: Vec<PathEntry>,
    pub files: Vec<PathEntry>,
    pub truncated: bool,
}

/// 校验问题级别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueSeverity {
    Error,
    Warning,
}

/// 校验问题
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    /// 字段键（表单字段键或配置路径）
    pub field: String,
    /// 问题描述
    pub message: String,
    /// 级别
    pub severity: IssueSeverity,
}

impl ValidationIssue {
    pub fn error(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
            severity: IssueSeverity::Error,
        }
    }

    pub fn warning(field: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            field: field.into(),
            message: message.into(),
            severity: IssueSeverity::Warning,
        }
    }
}

/// 服务端配置视图
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfigView {
    /// 当前已保存配置的修订号
    pub revision: u64,
    /// 运行中进程使用的配置修订号
    pub applied_revision: u64,
    /// 服务端处于活动状态且存在未应用修改
    pub pending_restart: bool,
    /// 是否已配置服务器目录与启动程序
    pub configured: bool,
    /// tModLoader 安装目录
    pub server_dir: String,
    /// 启动程序或脚本
    pub executable: String,
    /// 启动器参数
    pub launcher_args: Vec<String>,
    /// 高级附加命令行参数
    pub extra_args: Vec<String>,
    /// 生成的运行期服务端配置文件路径
    pub config_path: String,
    /// 当前保存的结构化设置（密码字段始终为空）
    pub settings: ServerSettings,
    /// 是否已设置密码
    pub password_set: bool,
    /// 当前设置生成的命令行参数（不含密码）
    pub effective_argv: Vec<String>,
    /// 当前设置生成的配置文件行（密码已脱敏）
    pub effective_config_lines: Vec<String>,
    /// 校验与启动告警
    pub issues: Vec<ValidationIssue>,
}

fn has_control_char(value: &str) -> bool {
    value.chars().any(char::is_control)
}

fn language_codes() -> Vec<&'static str> {
    LANGUAGE_CODES.iter().map(|(code, _)| *code).collect()
}

/// 是否为受管命令行标志
pub fn is_managed_cli_flag(token: &str) -> bool {
    let flag = token.split('=').next().unwrap_or(token).trim().to_ascii_lowercase();
    matches!(
        flag.as_str(),
        "-config"
            | "-port"
            | "-players"
            | "-maxplayers"
            | "-pass"
            | "-password"
            | "-motd"
            | "-world"
            | "-autocreate"
            | "-banlist"
            | "-worldname"
            | "-secure"
            | "-noupnp"
            | "-steam"
            | "-nosteam"
            | "-lobby"
            | "-friendsoffriends"
            | "-ip"
            | "-forcepriority"
            | "-disableannouncementbox"
            | "-announcementboxrange"
            | "-seed"
            | "-savedirectory"
            | "-tmlsavedirectory"
            | "-lang"
            | "-language"
            | "-worldrollbackstokeep"
    )
}

/// 是否为已知的旅途权限键后缀
pub fn is_journey_permission_suffix(suffix: &str) -> bool {
    matches!(
        suffix,
        "time_setfrozen"
            | "time_setdawn"
            | "time_setnoon"
            | "time_setdusk"
            | "time_setmidnight"
            | "godmode"
            | "wind_setstrength"
            | "rain_setstrength"
            | "time_setspeed"
            | "rain_setfrozen"
            | "wind_setfrozen"
            | "increaseplacementrange"
            | "setdifficulty"
            | "biomespread_setfrozen"
            | "setspawnrate"
    )
}

/// 是否为受管的 serverconfig 配置键
pub fn is_managed_config_key(key: &str) -> bool {
    let key = key.trim().to_ascii_lowercase();
    if let Some(suffix) = key.strip_prefix("journeypermission_") {
        return is_journey_permission_suffix(suffix);
    }
    matches!(
        key.as_str(),
        "world"
            | "port"
            | "worldrollbackstokeep"
            | "maxplayers"
            | "priority"
            | "password"
            | "motd"
            | "lang"
            | "language"
            | "worldpath"
            | "worldname"
            | "seed"
            | "banlist"
            | "difficulty"
            | "autocreate"
            | "secure"
            | "upnp"
            | "slowliquids"
            | "npcstream"
    )
}

/// 校验结构化服务端设置（纯规则，不访问文件系统）
pub fn validate_server_settings(settings: &ServerSettings) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();

    let check_text =
        |field: &str, value: &str, max_len: Option<usize>, issues: &mut Vec<ValidationIssue>| {
            if has_control_char(value) {
                issues.push(ValidationIssue::error(field, "不能包含控制字符或换行"));
            } else if let Some(max_len) = max_len
                && value.chars().count() > max_len
            {
                issues
                    .push(ValidationIssue::error(field, format!("长度不能超过 {max_len} 个字符")));
            }
        };

    check_text("world", &settings.world, Some(1024), &mut issues);
    check_text("worldpath", &settings.worldpath, Some(1024), &mut issues);
    check_text("worldname", &settings.worldname, Some(128), &mut issues);
    if settings.worldname.contains(['/', '\\']) {
        issues.push(ValidationIssue::error("worldname", "世界名称不能包含路径分隔符"));
    }
    check_text("seed", &settings.seed, Some(128), &mut issues);
    check_text("savedirectory", &settings.savedirectory, Some(1024), &mut issues);
    check_text("tmlsavedirectory", &settings.tmlsavedirectory, Some(1024), &mut issues);
    check_text("ip", &settings.ip, Some(128), &mut issues);
    check_text("password", &settings.password, Some(64), &mut issues);
    check_text("motd", &settings.motd, Some(256), &mut issues);
    check_text("language", &settings.language, Some(16), &mut issues);
    check_text("banlist", &settings.banlist, Some(1024), &mut issues);

    if !settings.world.is_empty() && !settings.world.to_ascii_lowercase().ends_with(".wld") {
        issues.push(ValidationIssue::error("world", "世界文件必须以 .wld 结尾，不要使用 .twld"));
    }

    if let Some(value) = settings.autocreate
        && !(1..=3).contains(&value)
    {
        issues.push(ValidationIssue::error(
            "autocreate",
            "世界大小必须是 1（小）、2（中）或 3（大）",
        ));
    }

    if let Some(value) = settings.difficulty
        && value > 3
    {
        issues.push(ValidationIssue::error("difficulty", "难度必须是 0 到 3"));
    }

    if !settings.savedirectory.is_empty() && !settings.tmlsavedirectory.is_empty() {
        issues.push(ValidationIssue::error(
            "tmlsavedirectory",
            "存档基础目录与精确存档目录不能同时设置",
        ));
    }

    if settings.port == 0 {
        issues.push(ValidationIssue::error("port", "监听端口必须在 1 到 65535 之间"));
    }

    if settings.maxplayers == 0 || settings.maxplayers > 255 {
        issues.push(ValidationIssue::error("maxplayers", "最大玩家数必须在 1 到 255 之间"));
    }

    if !settings.ip.is_empty() && settings.ip.parse::<IpAddr>().is_err() {
        issues.push(ValidationIssue::error("ip", "监听地址必须是合法的 IP 地址"));
    }

    if !settings.lobby.is_empty() && !matches!(settings.lobby.as_str(), "friends" | "private") {
        issues.push(ValidationIssue::error("lobby", "大厅类型只能是 friends 或 private"));
    }
    if (!settings.lobby.is_empty() || settings.friendsoffriends)
        && settings.steam != TriState::Enabled
    {
        issues.push(ValidationIssue::error("steam", "设置 Steam 大厅或好友选项时必须启用 Steam"));
    }
    if settings.friendsoffriends
        && settings.steam == TriState::Enabled
        && !settings.lobby.is_empty()
        && settings.lobby != "friends"
    {
        issues.push(ValidationIssue::warning(
            "friendsoffriends",
            "允许好友的好友加入仅在 Steam 大厅为 friends 时生效",
        ));
    }

    if !settings.language.is_empty() && !language_codes().contains(&settings.language.as_str()) {
        issues.push(ValidationIssue::error("language", "不支持的服务端语言代码"));
    }

    if let Some(value) = settings.npcstream
        && value > 10_000
    {
        issues.push(ValidationIssue::error("npcstream", "npcstream 不能超过 10000"));
    }

    if let Some(value) = settings.priority
        && value > 5
    {
        issues.push(ValidationIssue::error("priority", "进程优先级必须是 0 到 5"));
    }
    if let Some(value) = settings.forcepriority
        && value > 5
    {
        issues.push(ValidationIssue::error("forcepriority", "强制进程优先级必须是 0 到 5"));
    }

    if let Some(value) = settings.announcementboxrange
        && value < -1
    {
        issues.push(ValidationIssue::error(
            "announcementboxrange",
            "公告盒范围必须是不小于 -1 的整数",
        ));
    }

    for (suffix, value) in settings.journey_permissions.values() {
        if let Some(value) = value
            && value > 2
        {
            issues.push(ValidationIssue::error(
                format!("journey_permissions.{suffix}"),
                "旅途权限必须是 0、1 或 2",
            ));
        }
    }

    for token in &settings.extra_config {
        if token.chars().any(char::is_control) {
            issues.push(ValidationIssue::error("extra_config", "透传配置行不能包含控制字符"));
            continue;
        }
        if token.trim().is_empty() {
            issues.push(ValidationIssue::error("extra_config", "透传配置行不能为空"));
            continue;
        }
        let Some((key, _)) = token.split_once('=') else {
            issues.push(ValidationIssue::error("extra_config", "透传配置行必须为 key=value 格式"));
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            issues.push(ValidationIssue::error("extra_config", "透传配置行的键不能为空"));
        } else if is_managed_config_key(key) {
            issues.push(ValidationIssue::error(
                "extra_config",
                format!("透传配置行不能包含受管配置键：{key}"),
            ));
        }
    }

    // 启动告警
    if settings.world.is_empty() && settings.autocreate.is_none() {
        issues.push(ValidationIssue::warning(
            "world",
            "未指定世界且未启用自动创建，服务端启动后会在控制台请求选择世界",
        ));
    }
    if settings.world.is_empty() && settings.autocreate.is_some() {
        issues.push(ValidationIssue::warning("world", "启用自动创建世界时建议填写世界文件路径"));
    }
    if settings.upnp == TriState::Unset {
        issues.push(ValidationIssue::warning(
            "upnp",
            "未设置自动端口转发，服务端可能进入交互提示或使用默认行为",
        ));
    }
    if settings.steam == TriState::Disabled {
        issues.push(ValidationIssue::warning(
            "steam",
            "禁用 Steam 会禁用创意工坊内容并可能重写 Mods/enabled.json",
        ));
    }
    if settings.forcepriority.is_some() && settings.priority.is_some() {
        issues
            .push(ValidationIssue::warning("forcepriority", "forcepriority 会覆盖 priority 设置"));
    }
    if settings.difficulty != Some(3) && settings.journey_permissions.any_set() {
        issues.push(ValidationIssue::warning(
            "journey_permissions",
            "旅途模式权限仅在难度为旅途时生效",
        ));
    }

    issues
}

/// 校验附加命令行参数（用于配置层校验）
pub fn validate_extra_args_tokens(extra_args: &[String]) -> Vec<String> {
    let mut issues = Vec::new();
    for token in extra_args {
        if token.chars().any(char::is_control) {
            issues.push("附加命令行参数不能包含控制字符".to_string());
        } else if token.trim().is_empty() {
            issues.push("附加命令行参数不能为空".to_string());
        } else if token.starts_with('-') && is_managed_cli_flag(token) {
            issues.push(format!(
                "附加命令行参数不能包含受管标志：{}",
                token.split('=').next().unwrap_or(token)
            ));
        }
    }
    issues
}

/// 渲染 serverconfig 行；`mask_password` 为真时密码输出为 `***`
pub fn render_server_config_lines(settings: &ServerSettings, mask_password: bool) -> Vec<String> {
    let mut lines = Vec::new();

    push_kv(&mut lines, "world", &settings.world);
    push_kv(&mut lines, "worldpath", &settings.worldpath);
    if let Some(value) = settings.autocreate {
        push_kv(&mut lines, "autocreate", &value.to_string());
    }
    push_kv(&mut lines, "worldname", &settings.worldname);
    push_kv(&mut lines, "seed", &settings.seed);
    if let Some(value) = settings.difficulty {
        push_kv(&mut lines, "difficulty", &value.to_string());
    }
    if let Some(value) = settings.worldrollbackstokeep {
        push_kv(&mut lines, "worldrollbackstokeep", &value.to_string());
    }
    push_kv(&mut lines, "port", &settings.port.to_string());
    push_kv(&mut lines, "maxplayers", &settings.maxplayers.to_string());
    if !settings.password.is_empty() {
        if mask_password {
            lines.push("password=***".to_string());
        } else {
            lines.push(format!("password={}", settings.password));
        }
    }
    push_kv(&mut lines, "motd", &settings.motd);
    push_kv(&mut lines, "language", &settings.language);
    push_kv(&mut lines, "banlist", &settings.banlist);
    if settings.secure {
        lines.push("secure=1".to_string());
    }
    if settings.upnp == TriState::Enabled {
        lines.push("upnp=1".to_string());
    }
    match settings.slowliquids {
        TriState::Enabled => lines.push("slowliquids=1".to_string()),
        TriState::Disabled => lines.push("slowliquids=0".to_string()),
        TriState::Unset => {}
    }
    if let Some(value) = settings.npcstream {
        push_kv(&mut lines, "npcstream", &value.to_string());
    }
    if let Some(value) = settings.priority {
        push_kv(&mut lines, "priority", &value.to_string());
    }
    for (suffix, value) in settings.journey_permissions.values() {
        if let Some(value) = value {
            lines.push(format!("journeypermission_{suffix}={value}"));
        }
    }
    for line in &settings.extra_config {
        let line = line.trim();
        if !line.is_empty() {
            lines.push(line.to_string());
        }
    }

    lines
}

fn push_kv(lines: &mut Vec<String>, key: &str, value: &str) {
    let value = value.trim();
    if !value.is_empty() {
        lines.push(format!("{key}={value}"));
    }
}

/// 启动计划
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    /// 生成的 serverconfig 文本
    pub config_content: String,
    /// 传给启动程序的完整 argv
    pub argv: Vec<String>,
}

/// 根据当前设置构造启动计划
pub fn build_launch_plan(
    settings: &ServerSettings,
    launcher_args: &[String],
    extra_args: &[String],
    config_path: &Path,
) -> Result<LaunchPlan, DomainError> {
    let mut issues = validate_server_settings(settings);
    for message in validate_extra_args_tokens(extra_args) {
        issues.push(ValidationIssue::error("extra_args", message));
    }
    let errors: Vec<String> = issues
        .into_iter()
        .filter(|issue| issue.severity == IssueSeverity::Error)
        .map(|issue| issue.message)
        .collect();
    if !errors.is_empty() {
        return Err(DomainError::InvalidInput(errors.join("；")));
    }

    let lines = render_server_config_lines(settings, false);
    let mut config_content = String::from("# Generated by Tmodix; do not edit\n");
    for line in &lines {
        config_content.push_str(line);
        config_content.push('\n');
    }

    let mut argv: Vec<String> = launcher_args.to_vec();
    match settings.steam {
        TriState::Enabled => argv.push("-steam".to_string()),
        TriState::Disabled => argv.push("-nosteam".to_string()),
        TriState::Unset => {}
    }
    let lobby = settings.lobby.trim();
    if !lobby.is_empty() {
        argv.push("-lobby".to_string());
        argv.push(lobby.to_string());
    }
    if settings.friendsoffriends {
        argv.push("-friendsoffriends".to_string());
    }
    if !settings.savedirectory.trim().is_empty() {
        argv.push("-savedirectory".to_string());
        argv.push(settings.savedirectory.trim().to_string());
    }
    if !settings.tmlsavedirectory.trim().is_empty() {
        argv.push("-tmlsavedirectory".to_string());
        argv.push(settings.tmlsavedirectory.trim().to_string());
    }
    if !settings.ip.trim().is_empty() {
        argv.push("-ip".to_string());
        argv.push(settings.ip.trim().to_string());
    }
    if let Some(value) = settings.forcepriority {
        argv.push("-forcepriority".to_string());
        argv.push(value.to_string());
    }
    if settings.disableannouncementbox {
        argv.push("-disableannouncementbox".to_string());
    }
    if let Some(value) = settings.announcementboxrange {
        argv.push("-announcementboxrange".to_string());
        argv.push(value.to_string());
    }
    if settings.upnp == TriState::Disabled {
        argv.push("-noupnp".to_string());
    }
    argv.push("-config".to_string());
    argv.push(config_path.to_string_lossy().into_owned());
    argv.extend(extra_args.iter().cloned());

    Ok(LaunchPlan {
        config_content,
        argv,
    })
}

/// 旧版参数迁移的中间结果
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LegacyMigration {
    /// 启动器参数
    pub launcher_args: Vec<String>,
    /// 未识别的附加命令行参数
    pub extra_args: Vec<String>,
    /// 迁移后的结构化设置
    pub settings: ServerSettings,
    /// 旧 `-config` 指定的配置文件路径
    pub config_file: Option<String>,
    /// 是否发生过迁移
    pub migrated: bool,
}

/// 解析旧版命令行参数（不读取配置文件），返回迁移结果与显式设置过的字段集合
pub fn parse_legacy_cli_args(
    tokens: &[String],
    base: &ServerSettings,
) -> (LegacyMigration, BTreeSet<String>) {
    let mut migration = LegacyMigration {
        settings: base.clone(),
        migrated: !tokens.is_empty(),
        ..LegacyMigration::default()
    };
    let mut touched = BTreeSet::new();
    let mut index = 0;

    while index < tokens.len() {
        let token = tokens[index].clone();
        index += 1;

        if !token.starts_with('-') {
            migration.launcher_args.push(token);
            continue;
        }

        let (flag, inline_value) = match token.split_once('=') {
            Some((flag, value)) => (flag.to_ascii_lowercase(), Some(value.to_string())),
            None => (token.to_ascii_lowercase(), None),
        };

        if matches!(
            flag.as_str(),
            "-server"
                | "-secure"
                | "-noupnp"
                | "-steam"
                | "-nosteam"
                | "-friendsoffriends"
                | "-disableannouncementbox"
        ) {
            match flag.as_str() {
                "-server" => migration.launcher_args.push(token.clone()),
                "-secure" => {
                    migration.settings.secure = true;
                    touched.insert("secure".to_string());
                }
                "-noupnp" => {
                    migration.settings.upnp = TriState::Disabled;
                    touched.insert("upnp".to_string());
                }
                "-steam" => {
                    migration.settings.steam = TriState::Enabled;
                    touched.insert("steam".to_string());
                }
                "-nosteam" => {
                    migration.settings.steam = TriState::Disabled;
                    touched.insert("steam".to_string());
                }
                "-friendsoffriends" => {
                    migration.settings.friendsoffriends = true;
                    touched.insert("friendsoffriends".to_string());
                }
                "-disableannouncementbox" => {
                    migration.settings.disableannouncementbox = true;
                    touched.insert("disableannouncementbox".to_string());
                }
                _ => {}
            }
            continue;
        }

        let value = match inline_value {
            Some(value) => Some(value),
            None if index < tokens.len() && !tokens[index].starts_with('-') => {
                let value = tokens[index].clone();
                index += 1;
                Some(value)
            }
            None => None,
        };

        let Some(value) = value else {
            migration.extra_args.push(token.clone());
            continue;
        };

        match flag.as_str() {
            "-config" => migration.config_file = Some(value),
            "-port" => match value.parse::<u16>() {
                Ok(parsed) => {
                    migration.settings.port = parsed;
                    touched.insert("port".to_string());
                }
                Err(_) => {
                    migration.extra_args.push(token.clone());
                    migration.extra_args.push(value);
                }
            },
            "-players" | "-maxplayers" => match value.parse::<u16>() {
                Ok(parsed) => {
                    migration.settings.maxplayers = parsed;
                    touched.insert("maxplayers".to_string());
                }
                Err(_) => {
                    migration.extra_args.push(token.clone());
                    migration.extra_args.push(value);
                }
            },
            "-pass" | "-password" => {
                migration.settings.password = value;
                touched.insert("password".to_string());
            }
            "-motd" => {
                migration.settings.motd = value;
                touched.insert("motd".to_string());
            }
            "-world" => {
                migration.settings.world = value;
                touched.insert("world".to_string());
            }
            "-autocreate" => match value.parse::<u8>() {
                Ok(parsed) => {
                    migration.settings.autocreate = Some(parsed);
                    touched.insert("autocreate".to_string());
                }
                Err(_) => {
                    migration.extra_args.push(token.clone());
                    migration.extra_args.push(value);
                }
            },
            "-banlist" => {
                migration.settings.banlist = value;
                touched.insert("banlist".to_string());
            }
            "-worldname" => {
                migration.settings.worldname = value;
                touched.insert("worldname".to_string());
            }
            "-seed" => {
                migration.settings.seed = value;
                touched.insert("seed".to_string());
            }
            "-lobby" => {
                migration.settings.lobby = value;
                touched.insert("lobby".to_string());
            }
            "-ip" => {
                migration.settings.ip = value;
                touched.insert("ip".to_string());
            }
            "-forcepriority" => match value.parse::<u8>() {
                Ok(parsed) => {
                    migration.settings.forcepriority = Some(parsed);
                    touched.insert("forcepriority".to_string());
                }
                Err(_) => {
                    migration.extra_args.push(token.clone());
                    migration.extra_args.push(value);
                }
            },
            "-announcementboxrange" => match value.parse::<i32>() {
                Ok(parsed) => {
                    migration.settings.announcementboxrange = Some(parsed);
                    touched.insert("announcementboxrange".to_string());
                }
                Err(_) => {
                    migration.extra_args.push(token.clone());
                    migration.extra_args.push(value);
                }
            },
            "-savedirectory" => {
                migration.settings.savedirectory = value;
                touched.insert("savedirectory".to_string());
            }
            "-tmlsavedirectory" => {
                migration.settings.tmlsavedirectory = value;
                touched.insert("tmlsavedirectory".to_string());
            }
            "-lang" | "-language" => {
                migration.settings.language = value;
                touched.insert("language".to_string());
            }
            "-worldrollbackstokeep" => match value.parse::<u32>() {
                Ok(parsed) => {
                    migration.settings.worldrollbackstokeep = Some(parsed);
                    touched.insert("worldrollbackstokeep".to_string());
                }
                Err(_) => {
                    migration.extra_args.push(token.clone());
                    migration.extra_args.push(value);
                }
            },
            _ => {
                migration.extra_args.push(token.clone());
                migration.extra_args.push(value);
            }
        }
    }

    migration.settings.normalize();
    (migration, touched)
}

/// 将旧版 serverconfig 文件内容导入迁移结果；未识别键与 MOD 键保留到 `extra_config`
pub fn import_legacy_server_config(
    content: &str,
    migration: &mut LegacyMigration,
    touched: &BTreeSet<String>,
) {
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key_raw, value_raw)) = line.split_once('=') else {
            migration.settings.extra_config.push(line.to_string());
            continue;
        };
        let key = key_raw.trim().to_ascii_lowercase();
        let value = value_raw.trim().to_string();
        let field = match key.as_str() {
            "lang" => "language",
            other => other,
        };

        if touched.contains(field) {
            continue;
        }

        let mut handled = true;
        match field {
            "world" => migration.settings.world = value,
            "worldpath" => migration.settings.worldpath = value,
            "worldname" => migration.settings.worldname = value,
            "seed" => migration.settings.seed = value,
            "banlist" => migration.settings.banlist = value,
            "password" => migration.settings.password = value,
            "motd" => migration.settings.motd = value,
            "language" => migration.settings.language = value,
            "autocreate" => match value.parse::<u8>() {
                Ok(parsed) => migration.settings.autocreate = Some(parsed),
                Err(_) => handled = false,
            },
            "difficulty" => match value.parse::<u8>() {
                Ok(parsed) => migration.settings.difficulty = Some(parsed),
                Err(_) => handled = false,
            },
            "worldrollbackstokeep" => match value.parse::<u32>() {
                Ok(parsed) => migration.settings.worldrollbackstokeep = Some(parsed),
                Err(_) => handled = false,
            },
            "port" => match value.parse::<u16>() {
                Ok(parsed) => migration.settings.port = parsed,
                Err(_) => handled = false,
            },
            "maxplayers" => match value.parse::<u16>() {
                Ok(parsed) => migration.settings.maxplayers = parsed,
                Err(_) => handled = false,
            },
            "npcstream" => match value.parse::<u32>() {
                Ok(parsed) => migration.settings.npcstream = Some(parsed),
                Err(_) => handled = false,
            },
            "priority" => match value.parse::<u8>() {
                Ok(parsed) => migration.settings.priority = Some(parsed),
                Err(_) => handled = false,
            },
            "secure" => migration.settings.secure = parse_flag_int(&value),
            "upnp" => {
                migration.settings.upnp = if parse_flag_int(&value) {
                    TriState::Enabled
                } else {
                    TriState::Disabled
                };
            }
            "slowliquids" => {
                migration.settings.slowliquids = if parse_flag_int(&value) {
                    TriState::Enabled
                } else {
                    TriState::Disabled
                };
            }
            _ if field.starts_with("journeypermission_") => {
                let suffix = &field["journeypermission_".len()..];
                match value.parse::<u8>() {
                    Ok(parsed) if parsed <= 2 => {
                        if !migration.settings.journey_permissions.set(suffix, Some(parsed)) {
                            handled = false;
                        }
                    }
                    _ => handled = false,
                }
            }
            _ => handled = false,
        }

        if !handled {
            migration.settings.extra_config.push(format!("{key_raw}={value_raw}"));
        }
    }
}

fn parse_flag_int(value: &str) -> bool {
    !matches!(value.trim().to_ascii_lowercase().as_str(), "0" | "false" | "no" | "off")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_keys_are_unique_and_cover_defaults() {
        let specs = server_param_specs();
        let mut keys = BTreeSet::new();
        for spec in &specs {
            assert!(keys.insert(spec.key.clone()), "重复参数键：{}", spec.key);
        }
        let map = settings_to_field_map(&ServerSettings::default());
        for spec in &specs {
            assert!(map.contains_key(&spec.key), "默认表单缺少键：{}", spec.key);
        }
        assert!(keys.contains("journey_permissions.godmode"));
        assert_eq!(
            specs.iter().filter(|spec| spec.key.starts_with("journey_permissions.")).count(),
            15
        );
    }

    #[test]
    fn validates_ranges_conflicts_and_injection() {
        let mut settings = ServerSettings {
            world: "world.twld".to_string(),
            port: 0,
            maxplayers: 300,
            savedirectory: "a".to_string(),
            tmlsavedirectory: "b".to_string(),
            language: "xx-XX".to_string(),
            ip: "not-an-ip".to_string(),
            ..ServerSettings::default()
        };
        let issues = validate_server_settings(&settings);
        let fields: BTreeSet<&str> = issues
            .iter()
            .filter(|issue| issue.severity == IssueSeverity::Error)
            .map(|issue| issue.field.as_str())
            .collect();
        assert!(fields.contains("world"));
        assert!(fields.contains("port"));
        assert!(fields.contains("maxplayers"));
        assert!(fields.contains("tmlsavedirectory"));
        assert!(fields.contains("language"));
        assert!(fields.contains("ip"));

        settings = ServerSettings {
            motd: "hi\ninjected".to_string(),
            password: "p".repeat(65),
            ..ServerSettings::default()
        };
        let issues = validate_server_settings(&settings);
        assert!(issues.iter().any(|issue| issue.field == "motd"));
        assert!(issues.iter().any(|issue| issue.field == "password"));
    }

    #[test]
    fn steam_lobby_dependencies_and_extra_conflicts() {
        let settings = ServerSettings {
            lobby: "friends".to_string(),
            ..ServerSettings::default()
        };
        assert!(validate_server_settings(&settings).iter().any(|issue| issue.field == "steam"));

        let settings = ServerSettings {
            steam: TriState::Enabled,
            extra_config: vec!["port=1234".to_string()],
            tmlsavedirectory: "x".to_string(),
            ..ServerSettings::default()
        };
        let issues = validate_server_settings(&settings);
        assert!(issues.iter().any(|issue| issue.field == "extra_config"));

        let token_issues = validate_extra_args_tokens(&["-port".to_string(), "1234".to_string()]);
        assert!(!token_issues.is_empty());
    }

    #[test]
    fn renders_config_and_argv_with_password_in_config_only() {
        let settings = ServerSettings {
            world: "C:/Worlds/test.wld".to_string(),
            port: 7777,
            maxplayers: 8,
            password: "secret".to_string(),
            secure: true,
            upnp: TriState::Disabled,
            steam: TriState::Enabled,
            lobby: "friends".to_string(),
            friendsoffriends: true,
            difficulty: Some(3),
            language: "zh-Hans".to_string(),
            priority: Some(1),
            forcepriority: Some(2),
            disableannouncementbox: true,
            announcementboxrange: Some(-1),
            tmlsavedirectory: "C:/Saves".to_string(),
            journey_permissions: JourneyPermissions {
                godmode: Some(2),
                ..JourneyPermissions::default()
            },
            ..ServerSettings::default()
        };

        let plan = build_launch_plan(
            &settings,
            &["tModLoader.dll".to_string(), "-server".to_string()],
            &["-unknown".to_string()],
            Path::new("C:/Tmodix/runtime/serverconfig.txt"),
        )
        .unwrap();

        assert!(plan.config_content.contains("world=C:/Worlds/test.wld"));
        assert!(plan.config_content.contains("password=secret"));
        assert!(plan.config_content.contains("secure=1"));
        assert!(!plan.config_content.contains("upnp=1"));
        assert!(plan.config_content.contains("difficulty=3"));
        assert!(plan.config_content.contains("journeypermission_godmode=2"));
        assert!(plan.argv.contains(&"-steam".to_string()));
        assert!(plan.argv.contains(&"-lobby".to_string()));
        assert!(plan.argv.contains(&"friends".to_string()));
        assert!(plan.argv.contains(&"-friendsoffriends".to_string()));
        assert!(plan.argv.contains(&"-noupnp".to_string()));
        assert!(plan.argv.contains(&"-forcepriority".to_string()));
        assert!(plan.argv.contains(&"-disableannouncementbox".to_string()));
        assert!(plan.argv.contains(&"-announcementboxrange".to_string()));
        assert!(plan.argv.contains(&"-tmlsavedirectory".to_string()));
        assert!(plan.argv.contains(&"-config".to_string()));
        assert!(!plan.argv.iter().any(|arg| arg.contains("secret")));

        let masked = render_server_config_lines(&settings, true);
        assert!(masked.contains(&"password=***".to_string()));
        let plain = render_server_config_lines(&settings, false);
        assert!(plain.contains(&"password=secret".to_string()));
    }

    #[test]
    fn field_map_round_trip_and_invalid_numbers() {
        let base = ServerSettings {
            password: "keep".to_string(),
            extra_config: vec!["custom=1".to_string()],
            ..ServerSettings::default()
        };
        let mut settings = base.clone();
        settings.world = "C:/World/Test.wld".to_string();
        settings.autocreate = Some(2);
        settings.difficulty = Some(1);
        settings.steam = TriState::Enabled;
        settings.lobby = "private".to_string();
        settings.journey_permissions.godmode = Some(2);
        let map = settings_to_field_map(&settings);
        let (parsed, issues) = field_map_to_settings(&map, &base);
        assert!(issues.is_empty());
        assert_eq!(parsed.world, settings.world);
        assert_eq!(parsed.autocreate, Some(2));
        assert_eq!(parsed.steam, TriState::Enabled);
        assert_eq!(parsed.journey_permissions.godmode, Some(2));
        assert_eq!(parsed.password, "keep");
        assert_eq!(parsed.extra_config, vec!["custom=1".to_string()]);

        let mut bad = map.clone();
        bad.insert("port".to_string(), "abc".to_string());
        bad.insert("journey_permissions.godmode".to_string(), "9".to_string());
        let (_, issues) = field_map_to_settings(&bad, &base);
        assert!(issues.iter().any(|issue| issue.field == "port"));
        assert!(issues.iter().any(|issue| issue.field == "journey_permissions.godmode"));
    }

    #[test]
    fn derives_new_world_path_safely() {
        assert_eq!(
            derive_world_path("C:/Saves/Worlds/", "MyWorld"),
            Some("C:/Saves/Worlds/MyWorld.wld".to_string())
        );
        assert_eq!(derive_world_path("", "MyWorld"), None);
        assert_eq!(derive_world_path("C:/Saves/Worlds", ""), None);
        assert_eq!(derive_world_path("C:/Saves/Worlds", "a/b"), None);

        let settings = ServerSettings {
            worldname: "bad/name".to_string(),
            ..ServerSettings::default()
        };
        assert!(
            validate_server_settings(&settings)
                .iter()
                .any(|issue| issue.field == "worldname" && issue.severity == IssueSeverity::Error)
        );
    }

    #[test]
    fn unknown_journey_permission_key_is_passthrough() {
        assert!(!is_managed_config_key("journeypermission_future"));
        assert!(is_managed_config_key("journeypermission_godmode"));

        let mut migration = LegacyMigration::default();
        import_legacy_server_config(
            "journeypermission_future=2\n",
            &mut migration,
            &BTreeSet::new(),
        );
        assert_eq!(migration.settings.extra_config, vec!["journeypermission_future=2".to_string()]);
        assert!(
            validate_server_settings(&migration.settings)
                .iter()
                .all(|issue| issue.field != "extra_config")
        );
    }

    #[test]
    fn legacy_cli_and_config_import_preserves_unknown_and_attributes() {
        let tokens = vec![
            "tModLoader.dll".to_string(),
            "-server".to_string(),
            "-config".to_string(),
            "serverconfig.txt".to_string(),
            "-world".to_string(),
            "C:/Worlds/A.wld".to_string(),
            "-port".to_string(),
            "7000".to_string(),
            "-secure".to_string(),
        ];
        let (mut migration, touched) = parse_legacy_cli_args(&tokens, &ServerSettings::default());
        assert_eq!(
            migration.launcher_args,
            vec!["tModLoader.dll".to_string(), "-server".to_string()]
        );
        assert_eq!(migration.settings.world, "C:/Worlds/A.wld");
        assert_eq!(migration.settings.port, 7000);
        assert!(migration.settings.secure);
        assert_eq!(migration.config_file.as_deref(), Some("serverconfig.txt"));

        import_legacy_server_config(
            "priority=1\nport=9999\nmodpath=C:/Mods\ncustom=future\n# comment\n",
            &mut migration,
            &touched,
        );
        assert_eq!(migration.settings.priority, Some(1));
        assert_eq!(migration.settings.port, 7000);
        assert_eq!(
            migration.settings.extra_config,
            vec!["modpath=C:/Mods".to_string(), "custom=future".to_string()]
        );
    }
}
