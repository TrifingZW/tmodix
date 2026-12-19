# Tmodix 设计方案

- 状态：最终定稿（已完成多轮交叉核对）
- 日期：2026-12-19
- 项目：Tmodix（Rust Leptos Axum SSR Workspace，Material Design 3）

## 1. 目标与范围

Tmodix 是 tModLoader 服务器的后台管理工具，通过单页应用管理由 Tmodix 启动并托管的 tModLoader 服务端进程。

### 1.1 本期范围

- 管理员登录、会话保持、路由保护、注销。
- 在 `config.toml` 中配置 tModLoader 服务器目录、启动程序与参数；Tmodix 不下载、不更新、不修改 tModLoader 应用文件。
- 启动、停止、重启、崩溃自动拉起、实时状态与日志流。
- 控制台实时输出与原始命令输入。
- 将常用服务端命令翻译成结构化表单与操作界面。
- 在线玩家列表、刷新机制以及基于能力目录的玩家操作。

### 1.2 明确不做

- MOD 管理：不提供导航入口、页面、接口或数据表，也不做占位页面。能力目录保持可扩展，后续可接入 MOD 命令，但本期不实现。

### 1.3 核心假设

- tModLoader 服务端通过标准输入输出控制台交互，Tmodix 通过 stdin 写入命令并读取 stdout/stderr。
- 只管理由 Tmodix 启动的子进程，不接管用户手动启动的外部进程。
- 单一管理员账户沿用现有 `user` 表与 JWT 会话机制。
- 界面语言为中文，遵循 Material Design 3。

### 1.4 已确认策略

- `[tmodloader]` 的路径与策略仅通过 `config.toml` 修改，设置页只读展示，不提供在线修改配置。
- 启动方式采用显式 `executable` + `args`，不做自动探测可执行文件。
- 默认 `auto_start = false`、`restart_on_crash = true`。
- Tmodix 退出时优雅停止其管理的 tModLoader 进程，不接管外部启动的服务器。
- 本期不提供管理员用户管理或改密页面，继续使用现有 `admin` 账户与迁移初始化机制。

## 2. 总体架构

沿用现有工作区七个 crate 的依赖方向，不新增 crate：

| Crate | 新增职责 |
| --- | --- |
| `domain` | 纯领域模型：进程状态、命令能力规格与参数校验、命令构造、玩家模型、日志模型、领域错误 |
| `infra` | `TmodloaderConfig` 解析校验；进程监管器、控制台解析、玩家解析、事件广播、日志持久化 |
| `api` | 面向 SPA 的 Server Functions：状态、启停、命令执行、能力目录、玩家查询 |
| `server` | 启动监管器、注册 SSE 路由 `/api/events`、优雅关闭时停止子进程 |
| `ui` | Material3 基础组件库与统一视觉规范 |
| `app` | 页面、应用外壳、路由守卫、前端实时状态存储与业务组件 |
| `frontend` | 保持为 wasm 水合入口 |

### 2.1 运行时数据流

```text
浏览器 SPA（Leptos）
  ├─ Server Functions（POST）  ──> api ──> infra Supervisor Actor ──> tModLoader stdin
  └─ SSE GET /api/events       ──> server ── Supervisor 广播通道     <── tModLoader stdout/stderr
```

- 所有写操作进入监管器 actor 串行执行，避免并发启停、重复写入 stdin 和状态竞争。
- 日志、状态、玩家快照通过 `tokio::sync::broadcast` 推送至 SSE。
- 新连接先订阅再获取快照，事件携带递增 `seq`，客户端按 `seq` 去重，避免快照与实时事件之间的竞态和漏事件。
- 服务端只保留有界环形缓冲，日志同步按日写入文件并限制保留量，避免长期运行内存和磁盘无限增长。

### 2.2 新增依赖

- `tokio` 补充特性：`process`、`io-util`、`time`、`sync`、`signal`。
- SSE 流适配依赖（`tokio-stream` / `futures-util` 或等价实现）。
- 浏览器 `EventSource` 所需的 wasm 绑定（为 `web-sys` 启用对应特性或封装组件）。
- 按平台补充最小进程组/进程树清理所需系统调用适配。
- 不引入额外 Web 框架、CSS 框架或外部图标字体。

### 2.3 模块规划

```text
domain/src/
  process.rs      # 进程状态、事件、退出原因
  command.rs      # CommandSpec、ArgSpec、参数校验、命令构造
  player.rs       # Player、PlayerSnapshot
  error.rs        # 补充冲突/未配置/解析等领域错误

infra/src/
  config.rs       # 新增 TmodloaderConfig 与路径解析校验
  auth/           # 增加不依赖 Leptos 上下文的 authorize_admin 辅助
  tmodloader/
    mod.rs
    supervisor.rs # actor 与状态机
    process.rs    # 平台启动、进程树清理
    console.rs    # 控制台缓冲、日志、ANSI 处理
    players.rs    # playing 输出解析与刷新
    events.rs     # 广播事件与快照

api/src/
  tmodloader.rs   # Server Functions

server/src/
  routes/events.rs # SSE 路由
  transport.rs     # 优雅关闭接入
  main.rs          # 监管器初始化与装配

app/src/
  pages/          # login、dashboard、console、players、commands、settings、not_found
  components/     # app_shell、route_guard、log_view、command_form、player_actions 等
  state/          # 实时事件与操作状态存储

style/
  tokens/         # Material3 令牌
  base/           # 重置与排版
  components/     # 组件样式

ui/src/
  ...             # 基础组件与 Icon
```

## 3. 配置设计

在 `config.toml` 增加 `[tmodloader]`，作为路径与运行策略的唯一数据源：

```toml
[tmodloader]
server_dir = ""              # tModLoader 服务器安装目录，留空表示未配置
executable = ""              # 启动程序或脚本，绝对路径或相对 server_dir
args = []                    # 启动参数，逐项传递，不经过 shell 拼接
auto_start = false           # Tmodix 启动后是否自动启动服务器
restart_on_crash = true      # 异常退出后是否自动拉起
max_restart_attempts = 3     # 连续失败重试上限，0 表示不限制
restart_backoff_seconds = 5  # 重试退避基数，按指数递增并设上限
stop_timeout_seconds = 15    # 优雅退出等待时间，超时后强制结束
startup_timeout_seconds = 30 # 等待启动完成的兜底时间
players_refresh_seconds = 10 # 在线玩家轮询间隔
console_buffer_lines = 2000  # 服务端保留的控制台历史行数
```

### 3.1 配置语义与边界

- `server_dir` 和 `executable` 都为空时允许启动 Tmodix，页面显示“未配置”，启停按钮禁用并给出配置指引。
- 非空时校验目录存在、可执行文件存在；启动期配置校验失败直接拒绝启动并输出明确路径提示。
- 相对路径在 `AppConfig::load_from` 中解析为绝对路径后再校验与保存到运行时状态：`server_dir` 相对 `config.toml` 所在目录解析，`executable` 相对 `server_dir` 解析，避免服务工作目录变化导致路径漂移。
- 运行期间目录被删除或程序丢失时，在每次启动前重新检查并通过界面错误返回。
- `stop_timeout_seconds`、`players_refresh_seconds` 等数值拒绝 0 或不合理上限。
- `args`、目录读取均只读，Tmodix 不写入 `server_dir` 内的任何文件；子进程工作目录设为 `server_dir`，由 tModLoader 自行读写世界与配置。
- Tmodix 自身日志、数据库与 TLS 材料均位于 Tmodix 自身目录。
- 启动适配：
  - Windows 普通 `.bat` / `.cmd` 经系统命令行解释器同步启动，同时使用进程树终止避免孤儿进程；tModLoader 自带的 `start-tModLoaderServer.bat` 内部通过 `start` 脱离进程，无法被监管，应直接配置 `dotnet/dotnet.exe` + `tModLoader.dll`。
  - Unix 可执行文件或 `.sh` 根据情况直接执行或通过 shell 启动，使用进程组清理。
  - 所有参数以独立 argv 传递，不做 shell 字符串拼接；配置路径由管理员控制，仍拒绝控制字符。
- 设置页只读展示当前生效的 `server_dir`、`executable`、`args` 与策略，并提示修改 `config.toml` 后需重启 Tmodix 生效，不做热重载。

## 4. 进程守护设计

### 4.1 状态机

状态集合：

```text
Stopped | Starting | Running | Stopping | Restarting | Crashed | Failed
```

状态对象包含：`state`、`pid`、`started_at`、`exit_code`、最近错误原因、连续重启次数、下次重试时间、`readiness`（`Confirmed` 或 `TimedOut` 警告）。

### 4.2 操作迁移矩阵

| 操作 | Stopped | Starting | Running | Stopping | Restarting | Crashed | Failed |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `start` | `Starting` | 返回当前状态 | 返回当前状态 | `409 Conflict` | `409 Conflict` | `Starting`（重置重试计数） | `Starting`（重置重试计数） |
| `stop` | 返回当前状态 | `Stopping` | `Stopping` | 返回当前状态 | 取消重启并转 `Stopping` | `Stopped` | `Stopped` |
| `restart` | `Starting` | `Restarting` | `Restarting` | `409 Conflict` | 返回当前状态 | `Starting` | `Starting` |

内部迁移：

- `Starting` 期间检测到就绪标记 → `Running`（`readiness = Confirmed`）。
- `Starting` 达到 `startup_timeout_seconds` 且子进程仍存活 → `Running`（`readiness = TimedOut`，界面显示警告但仍允许控制台交互）。
- `Starting` 期间子进程提前退出 → 若存在主动停止意图则 `Stopped`，否则 `Crashed` 并按策略重启。
- `Running` 期间子进程异常退出 → `Crashed`；主动停止导致的退出 → `Stopped`。
- `Stopping` 期间子进程退出 → `Stopped`。
- `Restarting` 停止完成后 → `Starting`；期间收到 `stop` 则取消后续启动转 `Stopping`。
- 启动失败或不可恢复错误 → `Failed`。
- 仅当子进程存活时允许写入 stdin；原始控制台输入在 `Starting` 阶段也允许，以兼容首次启动交互提示；能力表单操作要求 `Running`。

### 4.3 幂等与并发

- `start`、`stop`、`restart` 按上表保持幂等或明确冲突，不重复拉起进程、不重复发送停止序列。
- 所有操作通过 actor 串行执行，接口返回操作后状态快照。
- 命令提交不自动重试；客户端在收到确认前禁用重复提交，服务端记录 `request_id` 用于操作关联。重复提交同一命令不承诺业务幂等，因此禁止传输层自动重试。

### 4.4 停止与重启流程

1. 写入 `save`。
2. 短暂等待（匹配保存反馈或短超时，不假设连续写入立即生效）。
3. 写入 `exit`。
4. 等待 `stop_timeout_seconds`。
5. 超时后强制结束进程树（Windows 进程树 / Unix 进程组）。

主动停止不触发自动重启，通过内部停止意图区分。

### 4.5 崩溃自动拉起

- 仅 `restart_on_crash = true` 且非主动停止时触发。
- 指数退避：初始 `restart_backoff_seconds`，每次翻倍，上限 300 秒。
- `max_restart_attempts = 0` 表示不限制；否则达到上限后进入 `Failed` 等待管理员手动处理。
- 稳定运行一段时间（60 秒）后重置连续重试计数。
- 手动 `start`/`restart` 从 `Crashed`/`Failed` 发起时重置计数。

### 4.6 输出、编码与日志

- 按字节流读取 stdout/stderr 并按行切分；UTF-8 有损解码，不因非法字节崩溃。
- Windows 上 tModLoader 将控制台输入编码设为 UTF-16LE，stdin 命令按 UTF-16LE + CRLF 写入；其他平台使用 UTF-8 + LF。
- 剥离 ANSI 转义与控制字符后供显示与解析，保留最后不完整行的暂存；单行长度设上限防止异常输入。
- 每条日志包含 `seq`、时间戳、来源（`stdout` / `stderr` / `system`）与文本，写入有界环形缓冲（`console_buffer_lines`）。
- 日志文件按日写入并设置保留期限/数量上限，写入失败仅记录告警，不影响服务端监管。
- SSE 广播容量有界，慢客户端落后时断线重连并重新获取 `snapshot`，不阻塞监管器。

### 4.7 所有权与关闭

- 子进程工作目录固定为 `server_dir`；Tmodix 只读取 `server_dir` 校验启动文件，不修改其内容。
- 不接管用户手动启动的外部 tModLoader 进程。
- Tmodix 优雅关闭时先停止其托管的子进程并刷盘日志，再退出；Tmodix 异常消失时子进程随进程树清理，不留下孤儿进程。
- 支持 `Ctrl-C` 与 Unix `SIGTERM`；关闭有总超时，避免 SSE 长连接阻塞退出。

## 5. 指令能力翻译为用户界面

核心是共享的 `CommandSpec` 能力目录，UI 根据规格动态生成表单，不按命令硬编码页面。

```text
CommandSpec {
  id, category, title, description,
  command,               // 命令名或模板
  args: Vec<ArgSpec>,    // 参数定义
  confirm: None | Dialog,
  danger: Safe | Mutating | Destructive,
  availability: Always | Running,
  sensitive: bool,       // 参数脱敏，不写入日志与历史
}

ArgSpec {
  key, label, help,
  kind: Text | Integer { min, max } | Enum { options } | Boolean { style } | Player,
  required, default
}
```

- `Boolean { style }` 明确两种语义：标志参数（参数存在/省略）和字面量参数（`true`/`false` 字符串），由规格声明，避免生成错误命令。
- `Player` 参数值从在线玩家列表取值；玩家名作为操作标识。

### 5.1 内置目录

- 按分类组织：服务器、世界、玩家、管理。
- 首期录入目标 tModLoader 版本 `help` 实测确认的命令（`save`、`help`、`playing`、`kick`、`ban`、`password`、`motd`、`maxplayers`、`port`、`say`、`version`、`time`、`seed`、`settle`、`dawn`、`noon`、`dusk`、`midnight`），实际命令名、参数与输出以目标 tModLoader 版本的实测夹具为准，命令清单以数据定义维护，不在文档或 UI 中假定时效性。
- 目录可扩展；后续可接入 MOD 命令，但本期不实现 MOD 管理。
- 未列入目录的命令及任意 MOD 命令通过原始控制台输入执行。

### 5.2 校验与构造

- 服务端使用同一套 `CommandSpec` 做参数校验并构造单行命令；客户端只提交 `command_id + 参数值`，不信任客户端拼接出的原始命令。
- 参数校验包含必填、整数范围、枚举合法性、玩家在线校验、文本长度、禁止控制字符、禁止换行注入。
- 原始控制台输入同样执行去除首尾空白、拒绝空命令、拒绝 `\r`/`\n`/NUL/控制字符与长度上限校验。
- 写入 stdin 统一通过监管器 actor 序列化，命令以单行加换行写入。

### 5.3 敏感命令脱敏

- 带 `sensitive = true` 的命令（如修改服务器密码）在界面使用密码输入框。
- 服务端对敏感命令的参数值进行脱敏，广播事件、系统回显、日志文件均替换为 `***`。
- 原始控制台输入识别敏感命令前缀后不记录完整参数值，也不进入浏览器命令历史；无法安全判定时不保存该条历史。
- 配置摘要不返回 `jwt_secret`、Cookie Token 与敏感参数。

### 5.4 反馈与确认

- 破坏性操作（踢出、封禁、停止、重启）统一使用 Material3 确认对话框，动作摘要明确，确认按钮使用错误色角色。
- 表单提交返回 `request_id` 与“已发送”确认，执行结果通过控制台日志流体现；`playing` 等需要解析结果的命令走解析器并通过玩家快照推送。
- 原始控制台输入支持命令历史、发送状态提示与基础补全（来自能力目录命令名）。

## 6. 玩家列表设计

### 6.1 数据模型

```text
PlayerSnapshot {
  players: Vec<Player { name }>,
  updated_at,
  source: Polled | CommandResult | ManualRefresh,
  parse_status: Ok | Failed | Stale,
}
```

### 6.2 解析与刷新

- 解析器采用容错状态机，按官方输出格式先收集 `玩家名 (远端地址)` 行，再匹配汇总行 `No players connected.`、`1 player connected.` 或 `N players connected.`；兼容 ANSI/颜色文本、命令提示符前缀、中文或特殊字符玩家名。
- 同一时间只允许一个待处理的 `playing` 查询：发送后捕获输出直到汇总行与已收集玩家行数匹配或短超时结束，避免轮询堆积。
- 解析失败时不丢弃原输出：保留旧快照并标记 `Failed`，界面提示“解析失败”，控制台仍可查看原始输出。
- 刷新时机：服务器进入 `Running` 后按 `players_refresh_seconds` 轮询、玩家操作完成后刷新、手动刷新、可选的加入/退出日志提示触发加速刷新。
- 服务器停止或 SSE 断开时将玩家快照标记为过期，不停留误导性的实时数据。

### 6.3 玩家操作界面

- 从能力目录筛选带 `Player` 参数的规格，为选中玩家自动绑定目标参数并生成表单或确认对话框。
- 首期覆盖踢出、封禁以及目录中可绑定玩家参数的其他命令；不硬编码每个玩家按钮的逻辑。
- 玩家名在界面中完整转义显示，仅作为已验证参数值写入单行 stdin, 不参与 shell 或字符串拼接。
- 桌面使用数据表，窄屏自动转为列表卡片。

## 7. API、实时通信与安全

### 7.1 Server Functions（全部要求管理员权限）

- `get_server_status`、`start_server`、`stop_server`、`restart_server`
- `get_console_snapshot`、`send_raw_command`、`execute_capability`
- `get_command_catalog`、`get_player_snapshot`、`refresh_players`
- `get_settings_summary`（只读展示配置路径、启动程序与参数）
- 现有 `login`、`logout`、`get_current_user` 继续使用，并新增登录页面、受保护布局与注销入口。

### 7.2 SSE `/api/events`

- 事件类型：`snapshot`、`log`、`status`、`players`。
- 每条事件带 `seq` 与时间戳；连接建立时发送包含当前状态、最近日志、玩家快照的 `snapshot`。
- 心跳保活；客户端重连后先应用 `snapshot`，再按 `seq` 去重并应用后续事件。
- 客户端使用 `requestAnimationFrame` 将有界队列中的日志按帧合并提交到响应式状态；标签页后台时停止入队之外的 UI 提交，避免恢复前台时集中重渲染。
- 路由必须在 `.with_state(state)` 之前注册为普通 Axum 路由；避免与 Server Function 路由冲突；`/api/*` 未命中返回 JSON 404。
- **鉴权**：现有 `Claims` 提取器依赖 Leptos 请求上下文（`context::state()`），不能直接用于普通 Axum 路由。定稿在 `infra::auth` 增加不依赖 Leptos 上下文的辅助函数 `authorize_admin(parts, &Keys)`，`Claims` 的 `FromRequestParts` 与 SSE 路由共用令牌解析逻辑；SSE 路由通过 `State<AppState>` 获取 `state.keys` 并校验 `role == "admin"`。未认证返回 401，非管理员返回 403。

### 7.3 优雅关闭与服务装配

- 修改 `server/src/transport.rs`：`serve` 接收关闭信号；HTTP 使用 `axum::serve(...).with_graceful_shutdown(...)`，HTTPS 使用 `axum_server::Handle::graceful_shutdown`，HTTP 重定向服务同步关闭。
- 监听退出后调用监管器优雅停止并设置关闭超时，避免 SSE 长连接阻塞进程退出。
- `[tmodloader].auto_start = true` 时在状态装配后启动监管器，启动日志保留在环形缓冲中，供后续界面快照读取；启动失败不阻止 Web 管理界面运行。

### 7.4 安全与异常

- 所有管理接口和 SSE 均校验管理员角色，不能只依赖前端路由守卫。
- 保持 HttpOnly + SameSite=Lax Cookie。
- 状态变更请求增加同源校验：Cookie 鉴权的浏览器请求要求 `Origin` 与 Host 同源（或 `Sec-Fetch-Site: same-origin`）；Bearer 鉴权的非浏览器调用不受跨站表单影响。
- 登录接口增加基础失败节流（固定窗口、内存有界、重启重置），错误信息不区分用户名或密码错误。
- 错误状态映射：
  - 未配置/非法参数：400
  - 未认证：401
  - 非管理员：403
  - 状态冲突：409
  - 未找到：404
  - 内部错误：500，仅向客户端暴露概要，完整细节写入服务端日志

## 8. 数据与持久化

- 沿用 SQLite 与现有 `user` 表及 `migrations`，本期不新增业务表。
- 管理员账户与 JWT 会话沿用现有机制；本期不提供在线改密页面（运维需自行更新数据库或后续迭代提供）。
- 运行日志写入 Tmodix 自身日志目录；tModLoader 目录仅只读校验和作为子进程工作目录，不被 Tmodix 直接修改。

## 9. Material3 设计系统与统一规范

### 9.1 令牌层（唯一样式来源）

```text
style/
  main.scss
  tokens/_color.scss      # Material3 语义色角色
  tokens/_typography.scss # display/headline/title/body/label 尺度
  tokens/_shape.scss      # none/4/8/12/16/28/full
  tokens/_elevation.scss  # 0-5 级阴影与表面着色
  tokens/_spacing.scss    # 4dp 基础栅格与页面边距
  tokens/_motion.scss     # 标准/强调缓动与时长
  base/_reset.scss
  base/_typography.scss
  components/             # 每组件一个文件
  utilities/              # 纯布局辅助类
```

- **颜色**：以 tModLoader 绿色为品牌种子生成 Material3 明暗两套 tonal palette，按 M3 角色命名（`primary`、`on-primary`、`primary-container`、`surface`、`surface-container-*`、`outline`、`error` 等）。默认跟随 `prefers-color-scheme`，预留 `data-theme` 切换能力。除令牌文件外禁止出现任何原始色值。
- **字体**：Material3 字号/行高/字重/字距层级，使用本地系统字体栈支持中文，不依赖外部网络字体；日志区域定义独立等宽代码排版令牌。
- **形状与阴影**：统一使用 shape scale 与 elevation scale，禁止页面自定义圆角与阴影数值。
- **间距**：4dp 基础栅格；页面边距紧凑 16、中等/展开 24；最小可点击目标 48dp。
- **动效**：统一标准缓动与 100/200/300ms 时长令牌，尊重 `prefers-reduced-motion`。

### 9.2 组件库（`ui` crate）

- 基础：`Button`（filled / tonal / outlined / text / error 变体统一尺寸与图标位置）、`IconButton`、`Icon`（内置 SVG 图标集，不使用 Emoji 或外部图标字体）。
- 输入：`TextField`（outlined 风格、浮动标签、辅助文本、错误文本、前后图标）、`Select`、`Switch`、`Slider`、`SegmentedButton`。
- 容器与反馈：`Card`、`Dialog`、`Snackbar`、`Banner`、`ProgressIndicator`、`Tooltip`、`Menu`、`Divider`、`Chip`。
- 导航与数据：`TopAppBar`、`NavigationBar`、`NavigationRail`、`Tabs`、`ListItem`、`DataTable`、`LogView`。
- 现有 `ui::Button` API 更新时同步修改 `app` 页面调用方，不保留双套按钮。
- 每个交互组件必须具备：默认、悬停、聚焦、按下、禁用、加载、错误状态；提供可见聚焦环、ARIA 角色、键盘操作，状态不只依赖颜色表达。

### 9.3 应用外壳与页面

- 自适应导航：`< 600px` 底部导航栏，`600–1239px` 导航轨，`≥ 1240px` 导航轨/固定导航；顶部显示当前页标题、实时连接状态与管理员菜单（含注销）。
- 路由：`/login`、`/` 概览、`/console` 控制台、`/players` 玩家、`/commands` 指令、`/settings` 设置、未匹配 404。
- 页面内容与状态：
  - **登录**：居中卡片、用户名/密码输入、提交中、凭据错误、网络错误；已登录访问 `/login` 重定向到 `/`。
  - **概览**：服务器状态芯片（图标+文字+语义容器色）、启动/停止/重启操作区、运行时长/PID/退出信息、在线人数、未配置或失败时的引导提示。
  - **控制台**：实时日志视口、暂停/自动滚动/搜索过滤、连接状态、原始命令输入框与历史；日志窗口化渲染，视口使用 `role="log"`。
  - **玩家**：在线玩家数据表/卡片列表、最后刷新时间、解析状态、刷新按钮、玩家操作菜单。
  - **指令**：分类能力列表与搜索、选中命令说明与动态参数表单、危险操作确认、执行反馈。
  - **设置**：只读展示 `server_dir`、`executable`、`args`、重启策略与路径诊断，提示修改配置后重启 Tmodix。
- 所有受保护页面统一具备加载、空数据、错误重试、离线/重连与未配置状态。
- 会话过期（任意接口 401/403）统一清理状态、跳转登录页并提示。
- SSR 阶段不存在 `EventSource`，受保护页面初始渲染使用加载骨架/资源获取，水合后建立 SSE；连接在受保护布局卸载时关闭，重连先应用 `snapshot` 再按 `seq` 去重应用后续事件。

### 9.4 强制统一规则

1. 色彩、字体、圆角、阴影、间距、动效只能来自令牌。
2. 页面只组合 `ui` 组件与纯布局类，不自定义按钮、输入框、卡片外观。
3. 组件变体采用固定枚举，同一语义全局使用同一变体。
4. 类名统一 `tm-<component>[-<element>][--<variant>]`，CSS 变量统一 `--tm-*`。
5. 业务状态（运行中、危险操作等）映射到预定义语义角色，不临时取色。
6. 禁止页面级硬编码颜色、字体、圆角、阴影与动效；可增加仅开发构建可见的组件展示页用于核对视觉一致性。

## 10. 测试与验证计划

### 10.1 单元与集成测试

- 参数校验与命令构造：必填、范围、枚举、玩家绑定、标志/字面量布尔、换行注入、超长、控制字符、敏感参数脱敏。
- 玩家解析器：空列表、ANSI/颜色文本、缩进、异常格式、Unicode 玩家名、超时、解析失败保留旧快照。
- 配置校验：默认值、相对路径解析、缺失目录/文件、零值与非零约束、配置序列化往返。
- 状态机与监管器：通过可替换进程后端测试状态迁移、幂等/冲突矩阵、崩溃重启退避、上限、主动停止不重启、关闭清理；另以跨平台 mock 子进程验证真实管道、优雅停止、超时强杀与进程树清理。
- 能力目录：以录制的 tModLoader 对话输出夹具验证命令目录与解析器，不依赖本地安装。
- API/SSE：未登录 401、非管理员 403、非法状态 409、非法参数 400、SSE 快照与事件 `seq` 去重、同源校验、登录节流。
- 端到端 Playwright：登录、概览状态、启动/停止（mock 进程）、控制台命令、玩家列表与操作。

### 10.2 必跑检查

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace --no-fail-fast`
- `cargo leptos build`

### 10.3 风险与人工验收项

- 不同 tModLoader 版本的启动提示、`playing` 输出格式、命令名称与参数可能变化，必须在目标安装版本上实测并更新命令目录与夹具。
- Windows/Linux 下启动脚本派生进程的真实进程树清理需在目标系统上验收。
- 真实 tModLoader 安装由用户管理，自动化测试使用 mock 进程。

## 11. 实施阶段

1. **设计系统与登录骨架**：令牌、核心 `ui` 组件、应用外壳、登录页、路由守卫、注销。
2. **配置与进程守护**：`TmodloaderConfig`、监管器状态机、平台启动适配、日志缓冲与 SSE、启停 API、概览页与控制台页。
3. **能力翻译与玩家**：`CommandSpec` 目录、动态表单、原始命令、玩家解析与快照、玩家操作界面、指令页。
4. **健壮性收尾**：崩溃重启/退避、进程树清理、异常与脱敏、响应式与无障碍检查、设置页、测试补全。
