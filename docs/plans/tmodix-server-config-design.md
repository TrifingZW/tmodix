# Tmodix 服务端启动参数配置设计方案

- 状态：已实现（2026-12-19）
- 日期：2026-12-19
- 范围：配置除 MOD 管理外的全部 tModLoader / Terraria 服务端启动参数

## 1. 目标与边界

### 1.1 目标

- 新增独立主导航项“服务器配置”（路由 `/server-config`）与页面，以结构化表单配置 tModLoader 服务端的全部启动参数，替代手写 `[tmodloader].args` 与安装目录内的 `serverconfig.txt`。
- 由 Tmodix 统一生成服务端配置文件和命令行参数，保证无交互启动（headless），同时保留高级透传能力。
- 配置持久化、服务端校验、修改后明确提示生效时机（重启服务端进程后生效），展示生效命令预览与启动告警。
- 不修改 tModLoader 安装目录内的任何文件；所有生成物位于 Tmodix 自有目录。

### 1.2 明确不做

- 不配置 MOD / 创意工坊：`modpath`、`modpack`、发布、构建、`steamworkshopfolder` 等不进入结构化表单与能力目录。
- 不修改 `[tmodloader]` 中 `server_dir`、`executable` 与运行策略的只读语义（仍通过 `config.toml` 维护）。
- 不实现运行中参数热更新；除现有控制台命令外，启动参数变更在下次启动 / 重启时生效。
- 不提供在线修改 `jwt_secret`、数据库、监听地址等 Tmodix 自身引导配置。

### 1.3 参数来源与版本依据

参数清单以官方文档与目标安装版本实测为准：

- tModLoader Wiki `Command-Line`、`Starting a modded server`（Terraria Server 参数与配置键）。
- Terraria Wiki `Server`（服务端配置项、难度、旅途权限、控制台命令）。
- 当前安装目录 `serverconfig.txt` 与 `tModLoader.dll` 字符串中实际存在的配置键：`world`、`port`、`worldrollbackstokeep`、`maxplayers`、`priority`、`password`、`motd`、`lang`/`language`、`worldpath`、`worldname`、`seed`、`banlist`、`difficulty`、`autocreate`、`secure`、`upnp`、`slowliquids`、`npcstream`、15 项 `journeypermission_*`。
- 现有 `TmodloaderConfig.args` 与设置页实现。

版本差异项（如 `slowliquids`、`worldrollbackstokeep`）在 UI 中标注为“版本相关”，并在实施时以目标版本实测夹具确认取值范围。

## 2. 参数目录（单一事实来源）

在 `domain` 新增 `server_config` 模块，维护与 `CommandSpec` 类似的参数元数据目录 `ServerParamSpec`：

```text
ServerParamSpec {
  key: 规范字段名（与 TOML 序列化键一致）
  category: 世界 | 网络 | 服务端 | 性能与进程 | 旅途权限
  label, description, help
  kind: Text { max_len } | Password | Integer { min, max } |
        Enum { options } | TriState | Boolean | Path { file_kind } | IpAddress
  default: 默认值或“未设置”
  channel: ConfigFile | Cli | CliFlag | TriStateSplit
  tml_key / cli_flag: 对应 tModLoader 键或命令行标志
  version_note: 可选，标注版本相关参数
}
```

规则：

- 同一个参数只在一种通道输出，避免 CLI 与配置文件互相覆盖。
- 支持配置文件键的参数统一写入 Tmodix 生成的配置文件（包括共享参数与密码），CLI 只输出只能由命令行提供的参数。
- 密码走配置文件而不是命令行，避免出现在进程命令行与系统进程列表中。
- 参数校验、配置渲染、命令构造、能力目录与 UI 元数据都来自同一目录，不在页面硬编码字段。

### 2.1 世界参数

| 字段 | 控件 | 取值 / 默认 | 输出到 tModLoader | 说明 |
| --- | --- | --- | --- | --- |
| `world` | 路径文本 | 空 = 未指定 | `world=<path>` | 必须是 `.wld` 文件；相对路径按 `server_dir` 解析；文件不存在且未设置 `autocreate` 时给出启动警告 |
| `worldpath` | 路径文本 | 空 = 默认 | `worldpath=<path>` | 世界目录；用于校验与 autocreate，不自动创建目录 |
| `autocreate` | 可选枚举 | 未设置 / 1 小 / 2 中 / 3 大 | `autocreate=<n>` | 仅在目标世界不存在时创建新世界 |
| `worldname` | 文本 | 空 = 不设置 | `worldname=<name>` | 最长 128 字符，禁止控制字符 |
| `seed` | 文本 | 空 = 随机 | `seed=<seed>` | 最长 128 字符，禁止控制字符 |
| `difficulty` | 可选枚举 | 未设置 / 0 普通 / 1 专家 / 2 大师 / 3 旅途 | `difficulty=<n>` | 仅 `autocreate` 时生效；选择旅途时提示配置旅途权限 |
| `worldrollbackstokeep` | 可选整数 | 未设置 / ≥ 0 | `worldrollbackstokeep=<n>` | 世界回滚备份保留数量；DLL 实测存在的键 |
| `savedirectory` | 路径文本（CLI） | 空 = 默认 | `-savedirectory <path>` | 仅命令行参数；tModLoader 会在末尾追加 `/tModLoader`；与 `tmlsavedirectory` 二选一 |
| `tmlsavedirectory` | 路径文本（CLI） | 空 = 默认 | `-tmlsavedirectory <path>` | 仅命令行参数；直接指定存档根目录；与 `savedirectory` 二选一 |

### 2.2 网络与连接参数

| 字段 | 控件 | 取值 / 默认 | 输出到 tModLoader | 说明 |
| --- | --- | --- | --- | --- |
| `port` | 整数 | 默认 7777，范围 1–65535 | `port=<n>` | 监听端口 |
| `maxplayers` | 整数 | 默认 8，范围 1–255 | `maxplayers=<n>` | 最大同时在线人数 |
| `ip` | IP 文本（CLI） | 空 = 默认监听地址 | `-ip <addr>` | 用 `IpAddr` 解析校验 |
| `upnp` | 三态 | 未设置 / 启用 / 禁用 | 启用 `upnp=1`；禁用 `-noupnp` | 禁用通过文档化命令行标志表达；未设置时提示可能进入交互或默认行为 |
| `secure` | 布尔 | 默认关 | `secure=1` | 开启额外作弊防护 |
| `steam` | 三态 | 未设置 / 启用 / 禁用 | 启用 `-steam`；禁用 `-nosteam` | 仅命令行；`-nosteam` 会禁用 Steam 创意工坊内容并可能重写 `Mods/enabled.json`，UI 明确警告，默认不传 |
| `lobby` | 可选枚举 | 未设置 / `friends` / `private` | `-lobby <value>` | 仅在启用 Steam 时有效 |
| `friendsoffriends` | 布尔 | 默认关 | `-friendsoffriends` | 仅启用 Steam 且 `lobby = friends` 时有效 |

### 2.3 服务端信息与行为参数

| 字段 | 控件 | 取值 / 默认 | 输出到 tModLoader | 说明 |
| --- | --- | --- | --- | --- |
| `password` | 密码输入（脱敏） | 空 = 无密码 | `password=<pw>` | 敏感字段；API 只返回“是否已设置”，支持保留 / 设置 / 清除；不写入日志、事件与响应明文；最长 64 字符，禁止控制字符 |
| `motd` | 文本 | 空 = 不设置 | `motd=<text>` | 最长 256 字符，禁止换行与控制字符 |
| `language` | 可选枚举 | 未设置 / `en-US` `de-DE` `it-IT` `fr-FR` `es-ES` `ru-RU` `zh-Hans` `pt-BR` `pl-PL` | `language=<code>` | 配置文件同时存在 `lang=` 别名，统一输出 `language=` |
| `banlist` | 路径文本 | 空 = 默认 `banlist.txt` | `banlist=<path>` | 相对路径按 `server_dir` 解析；文件可暂不存在，不做存在性强校验 |
| `npcstream` | 可选整数 | 未设置 / 0–10000 | `npcstream=<n>` | 0 关闭；越大带宽越高、敌人跳跃越少 |
| `priority` | 可选枚举 | 0 Realtime / 1 High / 2 AboveNormal / 3 Normal / 4 BelowNormal / 5 Idle | `priority=<n>` | 配置文件优先级 |
| `forcepriority` | 可选枚举（CLI） | 0–5 | `-forcepriority <n>` | 覆盖 `priority`；仅在 Windows 生效，其他平台 tModLoader 会告警 |
| `slowliquids` | 三态布尔 | 未设置 / 启用 / 禁用 | `slowliquids=1` / `slowliquids=0` | 版本相关配置键，按 DLL 实测存在 |
| `disableannouncementbox` | 布尔（CLI） | 默认关 | `-disableannouncementbox` | 关闭线路触发的公告盒文本 |
| `announcementboxrange` | 可选整数（CLI） | ≥ -1 | `-announcementboxrange <n>` | `-1` 表示全服范围 |

### 2.4 旅途模式权限（配置文件）

以下 15 项均采用三态枚举：未设置 / `0` 锁定 / `1` 仅房主可改 / `2` 所有人可改。未设置时不输出该行；非未设置时输出 `journeypermission_<name>=<0|1|2>`。UI 归入独立分组并提示“仅世界难度为旅途时生效”。

- `time_setfrozen`、`time_setdawn`、`time_setnoon`、`time_setdusk`、`time_setmidnight`
- `godmode`
- `wind_setstrength`、`rain_setstrength`
- `time_setspeed`
- `rain_setfrozen`、`wind_setfrozen`
- `increaseplacementrange`
- `setdifficulty`
- `biomespread_setfrozen`
- `setspawnrate`

### 2.5 启动器与 Tmodix 运行策略（仍由 config.toml 维护，只读展示）

- 启动器：`[tmodloader]` 的 `server_dir`、`executable`、`launcher_args`（如 `["tModLoader.dll", "-server"]`）、`extra_args`（高级 CLI 透传）。
- 运行策略：`auto_start`、`restart_on_crash`、`max_restart_attempts`、`restart_backoff_seconds`、`stop_timeout_seconds`、`startup_timeout_seconds`、`players_refresh_seconds`、`console_buffer_lines`。
- 设置页与“服务器配置”页只读区展示这些字段的当前生效值与“修改 config.toml 后需重启 Tmodix”提示。

### 2.6 交互式启动提示与参数映射

| 交互提示 | 对应参数 | 无交互要求 |
| --- | --- | --- |
| Steam 服务器 / 大厅类型（启动脚本产生） | `steam`、`lobby`、`friendsoffriends` | 直接以 `dotnet tModLoader.dll -server` 启动时默认不询问；使用脚本时需明确选择 |
| 选择世界 | `world`、`worldpath`、`autocreate`、`worldname`、`seed` | 指定 `world` 或启用 `autocreate` |
| 最大玩家数 / 端口 / 密码 | `maxplayers`、`port`、`password` | 生成的配置文件全部显式输出 |
| 自动端口转发 | `upnp` | 明确启用或禁用 |

### 2.7 明确排除项

- MOD / 创意工坊：`modpath`、`modpack`、`-publish`、`-publishtags`、`-publicity`、`-publishedmodfiles`、`-uploadfolder`、`-build`、`-install`、`-ciprep`、`-testservermodloading`、`-forceupdatemetadata`、`-steamworkshopfolder`、`-loadlib`、`-experimental`。
- 客户端 / 本地宿主 / 开发参数：`-join`、`-plr`、`-player`、`-host`、`-cloud`、`-cloudworld`、`-skipselect`、`-autoshutdown`、`-showserverconsole`、`-eac`、`-gldevice`、`-audiodriver`、`-videodriver`、`-terrariasteamclient`、`-dumpasm`、`-define`、`-console` 等。

## 3. 数据模型与持久化

### 3.1 配置结构（SSOT）

把结构化服务端参数写入 `config.toml` 的 `[tmodloader.server]`，作为唯一事实来源；`config.toml` 仍是所有 Tmodix 配置的统一入口。

```toml
[tmodloader]
server_dir = "C:/Program Files (x86)/Steam/steamapps/common/tModLoader"
executable = "dotnet/dotnet.exe"
launcher_args = ["tModLoader.dll", "-server"]   # 启动器参数，config.toml 维护
extra_args = []                                # 高级原始 CLI 附加参数，config.toml 维护
auto_start = false
restart_on_crash = true
# 其余运行策略保持不变

[tmodloader.server]
world = ""
worldpath = ""
# autocreate 缺省表示未设置
# difficulty 缺省表示未设置
worldname = ""
seed = ""
port = 7777
maxplayers = 8
ip = ""
upnp = "unset"          # unset | enabled | disabled
secure = false
steam = "unset"         # unset | enabled | disabled
lobby = ""              # 空表示未设置；friends | private
friendsoffriends = false
password = ""
motd = ""
language = ""           # 空表示未设置
banlist = ""
npcstream = 60
priority = 3
extra_config = []       # 透传的未识别 serverconfig 行，config.toml 维护

[tmodloader.server.journey_permissions]
# 仅设置需要覆盖的项，缺省表示不输出
```

序列化细节：

- 可选值使用 `Option<T>` 或显式三态枚举；未设置与默认值区分，避免误覆盖服务端默认行为。
- `[tmodloader.server]` 由“服务器配置”页保存；`launcher_args`、`extra_args`、`extra_config` 与运行策略仅由 `config.toml` 维护，在“服务器配置”页只读区展示。
- 保存设置时使用 `toml_edit`（新增依赖）只更新 `[tmodloader.server]` 表，保留注释与其他段；原子写入（同目录临时文件后替换），写入前保留 `config.toml.bak`。
- 密码在配置文件中为明文（与 `jwt_secret` 同等运维要求），但 API、SSE、日志、错误信息均不回显；结构体不派生可泄露密码的 `Debug`，改为手写脱敏实现。

### 3.2 旧版 `args` 与现有 `serverconfig.txt` 的迁移

现有配置包含 `args = ["tModLoader.dll", "-server", "-config", "serverconfig.txt", "-world", ...]`，且安装目录 `serverconfig.txt` 中存在 `priority=1` 等生效项，必须无损迁移：

1. 加载时若检测到旧版 `args` 且不存在新结构，在内存中执行迁移：
   - 识别受管 CLI 标志（支持 `-flag value` 与 `-flag=value`）并映射为结构化字段；移除 `-config`，提取其指向的配置文件。
   - 仅指向 `.dll` 等启动器入口的 token 与 `-server` 归入 `launcher_args`；未知 CLI 标志归入 `extra_args`。
   - 只读解析原 `-config` 指向的 `serverconfig.txt`：已知非 MOD 键映射到结构化字段（CLI 显式值优先于文件值）；未识别键以及历史存在的 MOD 相关键原样保留到 `extra_config`，避免破坏既有服务器行为，但不进入 UI 表单。
2. 首次加载不立即改写 `config.toml`；管理端首次保存时写回新结构并移除旧 `args`，同时生成 `config.toml.bak`。迁移结果通过启动日志与“服务器配置”页横幅提示。
3. 若旧配置仅有 `args` 无 `-config`，直接按 CLI 标志迁移；未识别的非标志参数保留在 `launcher_args` 前部。

### 3.3 生成物（派生产物，非事实来源）

- 生成的服务端配置文件路径：Tmodix 配置目录下的运行时目录，例如 `<config_dir>/runtime/serverconfig.generated.txt`，使用绝对路径传给 `-config`。
- 每次服务端开始启动（包括崩溃自动重启）时，根据当前结构化配置原子重写该文件；文件头写 `# Generated by Tmodix, do not edit`。
- Unix 下将文件权限设为仅属主可读写（`0600`）；Windows 下依赖部署目录权限，不做 ACL 改写但文档提示。
- 生成路径不得位于 `server_dir`、`site-root` 或任何静态资源目录中；Tmodix 绝不写入 tModLoader 安装目录。

## 4. 启动装配与监管器集成

### 4.1 启动计划构造

在 `domain` 提供纯函数，输入 `LaunchSpec`，输出 `LaunchPlan`：

```text
LaunchPlan {
  config_path,
  config_content,       // 生成的 serverconfig 文本
  argv: Vec<String>,    // launcher_args + 受管 CLI 参数 + -config <path> + extra_args
  display_argv,         // 脱敏后的展示用命令
}
```

- 配置文件内容：按参数目录固定顺序输出 `key=value`，跳过未设置项；密码明文写入文件；所有文本值已通过禁止 `\r`、`\n`、NUL 与控制字符校验。
- CLI 参数：`launcher_args` 原样在前；受管 CLI 参数（Steam/大厅、存档目录、IP、强制优先级、公告盒、`-noupnp`、`-config <path>`）以独立 argv 项追加；最后追加 `extra_args`。不做 shell 字符串拼接。
- 冲突保护：`extra_args` 中出现受管标志，或 `extra_config` 中出现受管配置键时，配置加载/保存直接拒绝并报错，避免与结构化值冲突。
- 结构化的 `world` 通过配置文件 `world=` 输出；若目标版本实测存在行为差异，可切换到 `-world` 命令行通道，但同一时刻只保留一种输出。

### 4.2 监管器行为

- `TmodloaderHandle` 持有当前启动所需配置快照与运行策略。新增 `UpdateServerSettings` actor 命令，在设置保存成功后更新快照；运行中的子进程不重启。
- `launch()` 在启动子进程前调用启动计划构造并原子写入生成配置文件：
  - 写入或渲染失败：进入 `Failed`，记录不含敏感值的系统日志与明确错误提示。
  - 成功：使用 `LaunchPlan.argv` 启动，系统日志记录脱敏后的展示命令与生成配置文件路径。
- 崩溃自动重启沿用生成流程，自动使用最新已保存配置。
- 运行中的进程保留其启动时的配置版本；状态快照记录 `applied_revision`，“服务器配置”页据此显示“有未应用的修改，重启后生效”。
- 保存设置先持久化 `config.toml` 成功后再通知监管器；持久化失败时运行态不变。
- 控制台能力命令（如 `password`、`motd`）只影响当前运行进程，不反向修改已保存的启动配置；UI 提示二者关系。

## 5. API、校验与安全

### 5.1 新增 / 调整的 Server Functions

全部要求管理员权限并复用现有同源校验与错误映射：

- `get_server_config() -> ServerConfigView`
  - 返回 `revision`、`applied_revision`、结构化字段值（密码仅返回 `password_set` 与 `password_action` 所需状态）、校验告警、脱敏后的生效命令与配置预览、`configured` 状态。
- `save_server_config(input: ServerConfigInput, expected_revision: u64) -> ServerConfigView`
  - `input` 包含全部结构化字段与 `password_action: Keep | Set(String) | Clear`。
  - 校验失败返回 400 与按字段聚合的中文错误；`expected_revision` 不匹配返回 409，防止多标签页覆盖；内部 IO 失败返回 500 并写服务端日志。
  - 保存成功后递增 revision、更新监管器快照、返回最新视图。
- 调整 `get_settings_summary`：不再返回密码明文；展示 `launcher_args`、`extra_args`、生成配置路径与运行策略；删除或保留旧 `args` 字段时同步修改调用方。

### 5.2 统一校验规则

校验实现为 `domain` 纯函数，客户端仅做即时提示，服务端权威校验：

- 字段级：必填条件、整数范围、枚举合法值、文本长度、密码长度、IP 解析、禁止控制字符与 NUL、路径字段禁止换行。
- 组合级：
  - `savedirectory` 与 `tmlsavedirectory` 不可同时设置。
  - `lobby`、`friendsoffriends` 依赖 `steam = enabled`（否则报错或警告，实施时定为阻断错误并给出修正提示）。
  - `autocreate`、`worldname`、`seed`、`difficulty` 仅在创建世界时有意义，UI 显示提示；`autocreate` 且未提供 `world` 时给出警告或按 `worldpath` + `worldname` 规则校验。
  - `forcepriority` 与 `priority` 同时设置时提示 `forcepriority` 覆盖前者。
  - `world` 扩展名必须为 `.wld`（拒绝 `.twld`）；相对路径按 `server_dir` 解析检查存在性，不存在且未启用 `autocreate` 时告警。
  - `worldpath` 若存在必须是目录；`banlist` 允许不存在。
- 告警（不阻断保存）：未指定世界且未启用自动创建（会进入交互选择世界）；`upnp` 未设置；`steam = disabled` 的工坊影响提示；设置旅途权限但难度非旅途。

### 5.3 敏感信息处理

- 密码只在 `save_server_config` 请求体与生成配置文件中出现，不进入响应、SSE、tracing、系统日志、错误详情与命令预览（预览显示 `***`）。
- 请求体走 POST Server Function，不进入 URL；日志仅记录配置已变更的字段名集合，不记录值。
- “服务器配置”页密码输入为 `InputKind::Password`；已设置时占位提示“已设置，留空保持不变”，提供“清除密码”操作。
- `extra_args` 禁止受管标志也间接阻止通过透传把密码放进命令行。

## 6. 服务器配置页交互设计

新增独立路由 `/server-config` 与主导航项“服务器配置”：

- 在 `app/src/lib.rs` 的 `Routes` 注册受保护路由 `/server-config`；在 `app/src/shell.rs` 的 `DESTINATIONS` 增加第 6 项（`/server-config`、标签“服务器配置”、独立图标，必要时为 `ui::IconName` 补充如 `Tune` 的图标）。
- `/settings` 保持 Tmodix 自身配置与运行策略的只读展示，不承载可编辑的 tModLoader 服务端参数。
- 窄屏底部导航容纳 6 项时需保证标签不溢出、触控目标不小于 48dp，且仍然只有内容区滚动。

“服务器配置”页作为可编辑的结构化配置工作区：

1. **状态区**
   - 未配置 `server_dir` / `executable` 时保留现有警告与配置指引。
   - 迁移提示、当前 revision 状态、“已保存，重启服务器后生效”/“有未应用修改”提示。
   - 启动告警列表（世界未指定、Steam 禁用影响、IP/路径问题等）。
2. **分类表单区**（卡片或页内 Tabs）
   - 世界与存档、网络与可见性、服务端信息、性能与进程、旅途模式权限。
   - 控件由参数目录元数据驱动：数字/文本用 `TextField`，密码用 `InputKind::Password`，枚举与三态用 `SelectField`，布尔用 `Switch`，路径文本附带解析后的绝对路径与校验提示。
   - 每个字段支持 label、help、错误文本；必填与版本相关说明清晰呈现。
   - 对 `ui::SelectField` 做最小扩展：支持自定义空选项文案（如“未设置 / 使用默认”）、错误文本与禁用态，不新增第二套选择组件。
3. **只读区**
   - 启动器与运行策略：`server_dir`、`executable`、`launcher_args`、`extra_args`、生成配置路径、策略项，提示“修改 config.toml 后需重启 Tmodix”。
   - 透传的 `extra_config` 摘要（若有），提示不支持在线编辑。
4. **生效预览区**
   - 展示脱敏后的命令行与生成的 `serverconfig` 关键内容，便于管理员核对；配置保存后刷新。
5. **操作区**
   - 主按钮“保存配置”：提交中禁用重复提交；成功后更新表单基线与 revision，Snackbar 提示；失败按字段展示错误。
   - 服务端处于活动状态时提供次要操作“保存并重启服务器”，复用现有 Material3 确认对话框（动作摘要明确、确认按钮错误色），避免误重启。
   - 未保存时切换离开或刷新给出提示（可选增强）。

## 7. 测试与验收

### 7.1 自动化测试

- 参数目录：键唯一、每个参数有渲染规则、内置目录覆盖全部非 MOD 已知参数清单。
- 校验：整数边界、枚举、IP、文本长度、控制字符 / 换行注入、路径约束、存档目录互斥、Steam 与大厅依赖、世界扩展名与自动创建组合、密码脱敏。
- 渲染与构造：固定夹具断言生成配置文件内容与 argv 顺序；密码走配置文件不走命令行；未设置项不输出；`extra_args` / `extra_config` 冲突拒绝。
- 迁移：旧 `args` + 现有 `serverconfig.txt`（含 `priority=1`）导入、未知键与 MOD 键保留到 `extra_config`、CLI 优先于文件、写回后原配置行为等价。
- 配置读写：`toml_edit` 保存保留注释与无关段、原子写、revision 冲突 409、保存幂等。
- 监管器：启动前生成文件、每次自动重启重写、生成失败进入 `Failed`、更新设置不影响运行进程且下次重启生效。
- API/SSE：未登录 401、非管理员 403、非法参数 400、revision 冲突 409、响应与日志无密码明文。
- 端到端：主导航可进入“服务器配置”页、表单加载、字段校验、保存、重启提示、密码保留/清除、告警展示。

### 7.2 真实 tModLoader 验收

- 以生成配置无交互启动目标安装版本，核对端口、最大玩家数、密码、MOTD、世界、语言、优先级、旅途权限等生效，无额外提示。
- 验证自动创建世界仅在临时 `worldpath` 下进行，Tmodix 安装目录内不新增或修改任何生成文件。
- 验证 `-nosteam` 警告与工坊影响说明、`-forcepriority` 非 Windows 告警、路径错误与生成失败提示。

## 8. 实施阶段与文件规划

1. **领域目录与渲染**：`domain/src/server_config.rs`（模型、参数目录、校验、渲染、旧参数导入）、`domain/src/lib.rs` 导出、单元测试。
2. **配置与持久化**：`infra/src/config.rs` 扩展结构与迁移、`toml_edit` 局部写回与备份；新增设置存储（revision、读写锁）并接入 `AppState`。
3. **监管器与启动集成**：`infra/src/tmodloader/process.rs`、`supervisor.rs` 使用启动计划、生成配置文件、接收设置更新与记录 `applied_revision`。
4. **API**：`api/src/tmodloader.rs` 新增 `get_server_config`、`save_server_config`，调整设置摘要与脱敏 DTO。
5. **UI**：`ui/src/field.rs` 扩展 `SelectField`（必要时补充图标）；新增 `app/src/pages/server_config.rs` 与配置表单组件（按目录动态生成字段、告警、预览、保存 / 保存并重启），在 `app/src/lib.rs` 注册 `/server-config` 路由，在 `app/src/shell.rs` 增加独立主导航项；`app/src/pages/settings.rs` 保持只读配置展示并同步字段摘要。
6. **文档与验收**：更新 `README.md` 配置说明与示例、补充设计文档实现状态；执行 `cargo fmt`、`cargo clippy`、`cargo test`、`cargo leptos build` 与真实服务端验收。

## 9. 待确认决策

1. 结构化参数持久化到 `config.toml` 的 `[tmodloader.server]`（推荐），还是使用独立文件 / SQLite 表。
2. `server_dir`、`executable` 与监管策略是否继续保持 `config.toml` 只读维护（推荐）；还是也在“服务器配置”页可编辑。
3. `launcher_args`、`extra_args`、`extra_config` 是否仅由 `config.toml` 维护、“服务器配置”页只读展示（推荐）；还是提供在线编辑入口。
4. 确认纳入 `-steam` / `-nosteam` / `-lobby`、`-savedirectory` / `-tmlsavedirectory` 等与 Steam / 存档目录相关的启动参数并配警告（推荐），而非视为 MOD 配置而排除。
5. 配置保存后默认仅提示“重启生效”，同时提供“保存并重启服务器”（推荐）；还是保存即自动重启。

## 10. 高级抽象升级：世界选择与路径浏览（已实现）

- **世界语义模式**：“服务器配置”页将 `world` / `autocreate` 组合升级为四种来源模式：
  - `existing`：选择已有世界，从服务端发现的世界列表中选择并支持按名称或路径搜索；列表包含世界目录中的 `.wld` 文件以及位于目录外的当前世界。
  - `create`：新建世界，填写世界名称、种子、难度、大小与世界目录后，按 `derive_world_path` 自动推导 `.wld` 路径并写入 `world`，避免手动输入路径。
  - `interactive`：不指定世界与自动创建，启动后由控制台选择。
  - `manual`：高级手动路径，通过文件选择器选择 `.wld` 文件。
- **世界目录解析**：优先 `worldpath`（相对路径按 `server_dir` 解析）；否则若设置 `tmlsavedirectory` 取其 `Worlds`；否则由 `savedirectory`（或系统默认 Terraria 存档根目录）追加 `tModLoader/Worlds` 推导。
- **资源发现 API（均要求管理员权限）**：
  - `list_worlds(WorldQuery) -> WorldListing`：只读扫描世界文件，返回世界目录、目录是否存在及世界名称、路径、大小、修改时间、是否位于世界目录内。
  - `browse_paths(path, include_files, extensions) -> PathListing`：只读浏览目录；返回当前路径、上级路径、子目录与扩展名过滤后的文件，单次最多 2000 项并标记截断。
- **路径选择器**：所有目录字段（`worldpath`、`savedirectory`、`tmlsavedirectory`）使用目录选择对话框，`banlist` 与手动世界路径使用文件选择对话框（分别过滤 `.txt` 与 `.wld`）；选择目录后刷新世界列表。
- **安全边界**：浏览接口只读取文件元数据与目录项，不创建或修改任何文件；拒绝控制字符路径；列表请求同样校验管理员会话与同源策略。
- **验证补充**：`worldname` 禁止路径分隔符；前端在 `existing` / `manual` / `create` 模式下分别校验已选世界、手动路径或世界名称/大小，并自动保持 `world` 与 `autocreate` 组合一致。
