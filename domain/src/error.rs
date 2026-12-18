/// 领域错误：表达业务规则校验失败
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DomainError {
    #[error("用户名和密码不能为空")]
    MissingCredentials,
    #[error("用户名或密码错误")]
    WrongCredentials,
    #[error("未提供授权令牌")]
    MissingToken,
    #[error("无效的授权令牌")]
    InvalidToken,
    #[error("无权执行该操作")]
    Forbidden,
    #[error("{0}")]
    InvalidInput(String),
    #[error("资源不存在：{0}")]
    NotFound(&'static str),
    #[error("状态冲突：{0}")]
    Conflict(String),
    #[error("尚未配置 tModLoader 服务器路径，请编辑 config.toml")]
    NotConfigured,
    #[error("服务器未在运行")]
    ServerNotRunning,
    #[error("登录尝试过于频繁，请稍后再试")]
    RateLimited,
}
