# Tmodix

Tmodix 是 tModLoader 服务器的后台管理工具，通过单页应用管理员登录后管理由 Tmodix 启动并守护的 tModLoader 服务端进程。

## 功能

- 管理员登录、会话保持与路由保护。
- 在 `config.toml` 中配置 tModLoader 服务器目录、启动程序与参数；不下载、更新或修改 tModLoader 应用文件。
- 启停 tModLoader 服务端进程，支持崩溃自动拉起、指数退避重试、优雅停止与强制结束进程树。
- 实时控制台日志（SSE）、原始控制台命令输入与命令历史。
- 指令能力目录：按规格将常用命令翻译为结构化表单；敏感参数使用密码输入并脱敏日志。
- 在线玩家列表（解析 `playing` 输出）、主动/周期刷新与基于能力目录的玩家操作。
- MOD 管理不在本期范围。

## 界面与布局

- 导航栏与顶部栏固定在单页应用布局中，不随内容区域滚动。
- 单页应用本身不出现文档级滚动条；滚动仅发生在内容区域内部，内容区域是唯一滚动容器。

## 当前工作区结构

| Crate | 职责 | 编译目标 |
| --- | --- | --- |
| `domain` | 纯业务模型与领域错误，不依赖基础设施 | 通用 |
| `infra` | 配置、数据库、认证、tModLoader 进程监管器、SSE 事件与日志 | 服务端 |
| `api` | 客户端与服务端共用的 Server Functions 与 DTO | 通用 |
| `ui` | Material Design 3 基础组件库 | 通用 |
| `app` | 页面、应用外壳、路由守卫、实时状态存储与业务组件 | 通用 |
| `server` | 服务端二进制、中间件、SSE 路由与 HTTP/HTTPS 监听 | 服务端 |
| `frontend` | wasm 水合入口 | 浏览器 |

依赖方向：

- `server` / `frontend` → `app`
- `app` → `ui`、`api`
- `api` → `infra` → `domain`
- `ui` → `leptos`，不依赖 `api`、`infra`、`domain` 或任何业务状态
- `server` 同时直接依赖 `infra`

## 配置

配置文件为 `config.toml`（或 `APP_CONFIG` 指定的路径）。

- `[auth].jwt_secret`：开发构建留空时使用进程内临时密钥，重启会使现有会话失效；release 构建必须配置非空随机字符串，否则拒绝启动。
- `[database]`：SQLite 连接配置，启动时自动执行 `migrations/` 中的迁移。
- `[server]` 的 `host`、`http_port`、`https_port` 仅用于 release 构建：
  - `host` 必须是 IP 字面量。
  - 启用 TLS 时 `http_port` 用于 HTTP → HTTPS 重定向，且不能与 `https_port` 相同。
  - 开发构建的监听地址由 cargo-leptos 注入的 `LEPTOS_SITE_ADDR` 决定（其来源于 `Cargo.toml` 的 `site-addr`）。
- `[server.tls]`：启用 TLS 时证书与私钥文件必须存在。
- `[tmodloader]`：服务端目录与运行策略：
  - `server_dir` 相对 `config.toml` 所在目录解析，`executable` 相对 `server_dir` 解析；两者留空视为未配置。
  - 其余字段控制自动启动、崩溃重启、重试上限、退避基数、停止/启动超时、玩家刷新间隔与控制台历史行数。
  - 设置页只读展示当前生效配置，修改 `config.toml` 后需重启 Tmodix 生效。

### Windows 直接启动说明

Windows 上 `start-tModLoaderServer.bat` 内部通过 `start` 启动并立即脱离进程，Tmodix 无法捕获其输出或管理其进程树；应直接配置 tModLoader 目录内的本地 `dotnet` 与 `tModLoader.dll`：

```toml
[tmodloader]
server_dir = "C:/Program Files (x86)/Steam/steamapps/common/tModLoader"
executable = "dotnet/dotnet.exe"
args = [
    "tModLoader.dll",
    "-server",
    "-config",
    "serverconfig.txt",
    "-world",
    "C:/Users/<用户名>/Documents/My Games/Terraria/tModLoader/Worlds/<世界名>.wld",
]
```

- `-config serverconfig.txt` 使用安装目录内的服务端配置，`-world` 指定完整 `.wld` 路径以实现无交互启动；省略 `-world` 时需在控制台中选择世界。
- 直接启动 `tModLoader.dll` 时不要添加 `-nosteam`：这会禁用 Steam 创意工坊 MOD，并可能重写 `Mods/enabled.json`。
- Windows 下 Tmodix 以 UTF-16LE 写入服务端标准输入，以匹配 tModLoader 的控制台输入编码。

## 安全与缓存

- 所有管理与 SSE 接口校验管理员会话；状态变更请求对 Cookie 鉴权执行同源校验；登录失败按用户名基础节流。
- 静态资源 `/pkg` 独立挂载并支持条件请求与预压缩产物，缓存策略如下：
  - `/api/*`：`no-store`
  - `/pkg/*`：`no-cache`，依赖 `ETag` / `Last-Modified` 在文件变化时重新获取
  - SSR HTML：`private, no-cache`
  - 其他静态资源：`public, max-age=3600`
  - 非成功响应（除 304）：`no-store`
- 未命中的 `/api/*` 返回 JSON 404。

## 数据与密码

- 数据库：SQLite，连接串见 `config.toml` 的 `[database].url`。
- 迁移：`migrations/`，启动时自动执行。
- 启动时会将历史明文密码升级为 Argon2 哈希；生产环境升级前建议备份数据库。
- 默认初始化管理员账户为 `admin` / `admin123`，生产部署前请修改密码。

## 设计文档

最终设计与交叉核对结果见 `docs/plans/tmodix-design.md`。

## 开发校验

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo leptos build
```
