use std::path::{Path, PathBuf};

use time::OffsetDateTime;
use tokio::{
    fs::{self, OpenOptions},
    io::AsyncWriteExt,
    sync::mpsc,
};

/// tModLoader 控制台日志目录
const LOG_DIR: &str = "logs/tmodloader";
/// 保留的日志文件天数
const KEEP_LOG_FILES: usize = 7;

/// 控制台日志异步写入器
pub(crate) struct ConsoleLog {
    tx: mpsc::UnboundedSender<String>,
}

impl ConsoleLog {
    /// 启动后台日志写入任务
    pub fn new() -> Self {
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();

        tokio::spawn(async move {
            let dir = PathBuf::from(LOG_DIR);
            let mut current_date = String::new();
            let mut file: Option<fs::File> = None;

            while let Some(line) = rx.recv().await {
                let date = current_date_string();
                if date != current_date {
                    match open_log_file(&dir, &date).await {
                        Ok(opened) => {
                            current_date = date;
                            file = Some(opened);
                            cleanup_old_logs(&dir).await;
                        }
                        Err(error) => {
                            tracing::warn!(%error, "创建 tModLoader 控制台日志失败");
                            file = None;
                        }
                    }
                }

                if let Some(writer) = file.as_mut()
                    && writer.write_all(format!("{line}\n").as_bytes()).await.is_err()
                {
                    file = None;
                    current_date.clear();
                }
            }
        });

        Self {
            tx,
        }
    }

    /// 提交一行日志
    pub fn write(&self, line: String) {
        let _ = self.tx.send(line);
    }
}

async fn open_log_file(dir: &Path, date: &str) -> std::io::Result<fs::File> {
    fs::create_dir_all(dir).await?;
    let path = dir.join(format!("console-{date}.log"));
    OpenOptions::new().create(true).append(true).open(path).await
}

async fn cleanup_old_logs(dir: &Path) {
    let Ok(mut entries) = fs::read_dir(dir).await else {
        return;
    };
    let mut files = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("console-") && name.ends_with(".log") {
            files.push(entry.path());
        }
    }
    files.sort();
    if files.len() <= KEEP_LOG_FILES {
        return;
    }
    for path in files.iter().take(files.len() - KEEP_LOG_FILES) {
        let _ = fs::remove_file(path).await;
    }
}

fn current_date_string() -> String {
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    format!("{:04}-{:02}-{:02}", now.year(), u8::from(now.month()), now.day())
}
