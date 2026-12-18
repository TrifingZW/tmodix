use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use domain::User;
use sqlx::{FromRow, SqlitePool};

use crate::error::AppError;

/// `user` 表行映射
#[derive(FromRow)]
struct UserRow {
    id: i64,
    password: String,
    role: String,
    username: String,
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> Self {
        Self {
            id: row.id,
            password: row.password,
            role: row.role,
            username: row.username,
        }
    }
}

/// 按用户名查询用户
pub async fn find_by_username(pool: &SqlitePool, username: &str) -> Result<Option<User>, AppError> {
    let user = sqlx::query_as::<_, UserRow>(
        "SELECT id, password, role, username FROM user WHERE username = ?",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?
    .map(User::from);

    Ok(user)
}

/// 将历史明文密码升级为 Argon2 哈希
///
/// 迁移中的默认账户以明文写入，首次启动时在此完成一次性升级。
pub async fn upgrade_plaintext_passwords(pool: &SqlitePool) -> Result<(), AppError> {
    let rows =
        sqlx::query_as::<_, (i64, String)>("SELECT id, password FROM user").fetch_all(pool).await?;

    for (id, password) in rows {
        if password.starts_with("$argon2") {
            continue;
        }

        let hash = tokio::task::spawn_blocking(move || hash_password(&password))
            .await
            .map_err(|error| AppError::Internal(format!("密码哈希任务失败：{error}")))??;
        sqlx::query("UPDATE user SET password = ? WHERE id = ?")
            .bind(hash)
            .bind(id)
            .execute(pool)
            .await?;

        tracing::info!(user_id = id, "已将明文密码升级为 Argon2 哈希");
    }

    Ok(())
}

/// 生成 Argon2 密码哈希
pub fn hash_password(password: &str) -> Result<String, AppError> {
    // password-hash 0.6 默认使用系统随机源生成盐。
    Argon2::default()
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|error| AppError::Internal(format!("密码哈希失败：{error}")))
}

/// 校验密码与存储的 Argon2 哈希
pub fn verify_password(password: &str, stored: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored) else {
        return false;
    };

    Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies_password() {
        let hash = hash_password("secret").unwrap();

        assert!(hash.starts_with("$argon2"));
        assert!(verify_password("secret", &hash));
        assert!(!verify_password("wrong", &hash));
    }

    #[test]
    fn rejects_plaintext_storage() {
        assert!(!verify_password("secret", "secret"));
    }
}
