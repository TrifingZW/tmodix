use std::{path::Path, process::Stdio};

use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{ChildStdin, Command},
};

use domain::LogStream;

use crate::{config::TmodloaderConfig, error::AppError};

/// 控制台单行最大字符数
const MAX_LINE_CHARS: usize = 4096;
/// 单行原始字节缓冲上限，超出后丢弃多余字节直到换行
const MAX_LINE_BYTES: usize = 16 * 1024;

/// 子进程事件
pub(crate) enum ProcessEvent {
    /// 输出一行文本
    Output {
        generation: u64,
        stream: LogStream,
        text: String,
    },
    /// 进程退出
    Exited {
        generation: u64,
        code: Option<i32>,
    },
}

/// 启动 tModLoader 子进程
pub(crate) async fn spawn_process(
    config: &TmodloaderConfig,
    argv: &[String],
    generation: u64,
    event_tx: tokio::sync::mpsc::Sender<ProcessEvent>,
) -> Result<(u32, ChildStdin), AppError> {
    let executable = Path::new(&config.executable);
    let extension = executable
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let mut command = build_command(executable, &extension, argv);
    command
        .current_dir(&config.server_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(unix)]
    {
        command.process_group(0);
    }

    let mut child = command
        .spawn()
        .map_err(|error| AppError::Process(format!("启动 tModLoader 失败：{error}")))?;
    let pid =
        child.id().ok_or_else(|| AppError::Process("无法获取 tModLoader 进程 PID".to_string()))?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| AppError::Process("无法获取 tModLoader 标准输入".to_string()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AppError::Process("无法获取 tModLoader 标准输出".to_string()))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| AppError::Process("无法获取 tModLoader 标准错误".to_string()))?;

    tokio::spawn(read_pipe(stdout, LogStream::Stdout, generation, event_tx.clone()));
    tokio::spawn(read_pipe(stderr, LogStream::Stderr, generation, event_tx.clone()));
    tokio::spawn(async move {
        let code = child.wait().await.ok().and_then(|status| status.code());
        let _ = event_tx
            .send(ProcessEvent::Exited {
                generation,
                code,
            })
            .await;
    });

    Ok((pid, stdin))
}

/// 原子写入服务端生成的 serverconfig 文件
pub(crate) async fn write_generated_config(path: &Path, content: &str) -> Result<(), AppError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    tokio::fs::create_dir_all(parent)
        .await
        .map_err(|error| AppError::Process(format!("创建运行期配置目录失败：{error}")))?;

    let temp_path = path.with_extension(format!("tmp-{}", uuid::Uuid::new_v4()));
    let mut file = tokio::fs::File::create(&temp_path)
        .await
        .map_err(|error| AppError::Process(format!("创建服务端配置文件失败：{error}")))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Err(error) =
            tokio::fs::set_permissions(&temp_path, std::fs::Permissions::from_mode(0o600)).await
        {
            drop(file);
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(AppError::Process(format!("设置服务端配置文件权限失败：{error}")));
        }
    }

    if let Err(error) = file.write_all(content.as_bytes()).await {
        drop(file);
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(AppError::Process(format!("写入服务端配置文件失败：{error}")));
    }
    if let Err(error) = file.flush().await {
        drop(file);
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(AppError::Process(format!("刷新服务端配置文件失败：{error}")));
    }
    drop(file);

    if let Err(error) = tokio::fs::rename(&temp_path, path).await {
        let _ = tokio::fs::remove_file(&temp_path).await;
        return Err(AppError::Process(format!("替换服务端配置文件失败：{error}")));
    }

    Ok(())
}

fn build_command(executable: &Path, extension: &str, args: &[String]) -> Command {
    #[cfg(windows)]
    {
        if matches!(extension, "bat" | "cmd") {
            let mut command = Command::new("cmd.exe");
            command.arg("/C").arg(executable).args(args);
            return command;
        }
    }

    #[cfg(unix)]
    {
        if extension == "sh" {
            let mut command = Command::new("sh");
            command.arg(executable).args(args);
            return command;
        }
    }

    let mut command = Command::new(executable);
    command.args(args);
    command
}

async fn read_pipe<R>(
    pipe: R,
    stream: LogStream,
    generation: u64,
    event_tx: tokio::sync::mpsc::Sender<ProcessEvent>,
) where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut reader = BufReader::new(pipe);
    let mut buffer = Vec::with_capacity(256);
    let mut discarding = false;

    loop {
        // 1) 以固定上限缓存单行字节，超长部分丢弃直到下一个换行
        let (used, completed, eof) = {
            let available = match reader.fill_buf().await {
                Ok(available) => available,
                Err(_) => break,
            };
            if available.is_empty() {
                (0, false, true)
            } else {
                let mut used = 0;
                let mut completed = false;
                for &byte in available {
                    used += 1;
                    if byte == b'\n' {
                        completed = true;
                        break;
                    }
                    if !discarding {
                        if buffer.len() < MAX_LINE_BYTES {
                            buffer.push(byte);
                        } else {
                            discarding = true;
                        }
                    }
                }
                (used, completed, false)
            }
        };

        if eof {
            if !buffer.is_empty() {
                emit_output(&buffer, stream, generation, &event_tx).await;
            }
            break;
        }

        reader.consume(used);

        if completed {
            if !emit_output(&buffer, stream, generation, &event_tx).await {
                break;
            }
            buffer.clear();
            discarding = false;
        }
    }
}

async fn emit_output(
    buffer: &[u8],
    stream: LogStream,
    generation: u64,
    event_tx: &tokio::sync::mpsc::Sender<ProcessEvent>,
) -> bool {
    let text = sanitize_output(&String::from_utf8_lossy(buffer));
    event_tx
        .send(ProcessEvent::Output {
            generation,
            stream,
            text,
        })
        .await
        .is_ok()
}

/// 清理 ANSI 与控制字符并截断超长行
fn sanitize_output(input: &str) -> String {
    let stripped = domain::strip_ansi(input);
    stripped.chars().filter(|ch| !ch.is_control()).take(MAX_LINE_CHARS).collect()
}

/// 强制结束进程树
pub(crate) async fn kill_process_tree(pid: u32) {
    #[cfg(windows)]
    {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }

    #[cfg(unix)]
    {
        let Ok(pid) = i32::try_from(pid) else {
            return;
        };

        // 1) 进程组已在启动时创建，优先结束整个进程组
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
            libc::kill(pid, libc::SIGKILL);
        }
    }

    #[cfg(not(any(windows, unix)))]
    {
        let _ = pid;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_ansi_control_and_long_lines() {
        assert_eq!(sanitize_output("\u{1b}[32mhello\u{1b}[0m\tworld"), "helloworld");
        assert_eq!(
            sanitize_output(&"x".repeat(MAX_LINE_CHARS + 10)).chars().count(),
            MAX_LINE_CHARS
        );
    }

    #[tokio::test]
    async fn caps_long_lines_without_newline() {
        use tokio::io::AsyncWriteExt;

        let (mut writer, reader) = tokio::io::duplex(8192);
        let (tx, mut rx) = tokio::sync::mpsc::channel::<ProcessEvent>(8);
        let task = tokio::spawn(read_pipe(reader, LogStream::Stdout, 1, tx));

        let huge = vec![b'x'; MAX_LINE_BYTES * 2 + 16];
        writer.write_all(&huge).await.unwrap();
        writer.write_all(b"\nnext\n").await.unwrap();
        writer.shutdown().await.unwrap();

        let ProcessEvent::Output {
            text,
            ..
        } = rx.recv().await.unwrap()
        else {
            panic!("应输出截断后的长行");
        };
        assert_eq!(text.chars().count(), MAX_LINE_CHARS);

        let ProcessEvent::Output {
            text,
            ..
        } = rx.recv().await.unwrap()
        else {
            panic!("应输出后续日志行");
        };
        assert_eq!(text, "next");

        task.await.unwrap();
    }
}
