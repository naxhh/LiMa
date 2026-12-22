//! Passwords set outside the login flow: the admin's first one at startup, and the
//! `reset-password` command.

use lima_db::queries::users;
use sqlx::{Pool, Sqlite};

use super::password;

/// A password that was set for a user at startup.
#[derive(Debug)]
pub struct FirstPassword {
    pub username: String,
    /// The password, when it was generated (and so must be shown). `None` when it came from
    /// `LIMA_ADMIN_PASSWORD`, which is never logged.
    pub generated: Option<String>,
}

/// Gives every user that has no password yet (the seeded admin) one, and makes them change
/// it at first login. `configured` is `LIMA_ADMIN_PASSWORD`; without it a random one is
/// generated. Users who already have a password are left alone, so this only acts once.
pub async fn ensure_first_passwords(
    pool: &Pool<Sqlite>,
    configured: Option<&str>,
) -> Result<Vec<FirstPassword>, String> {
    let pending = users::awaiting_first_password(pool)
        .await
        .map_err(|e| e.to_string())?;
    let mut done = Vec::new();
    for user in pending {
        let (plain, generated) = match configured {
            Some(p) => {
                password::validate(p)
                    .map_err(|e| format!("LIMA_ADMIN_PASSWORD is not usable: {e}"))?;
                (p.to_string(), false)
            }
            None => (password::generate(), true),
        };
        let hash = password::hash_async(plain.clone()).await?;
        let set = users::set_first_password(pool, &user.id, &hash, &crate::backups::now())
            .await
            .map_err(|e| e.to_string())?;
        if set {
            done.push(FirstPassword {
                username: user.username,
                generated: generated.then_some(plain),
            });
        }
    }
    Ok(done)
}

/// Logs what [`ensure_first_passwords`] did. The generated password is shown here, once,
/// and nowhere else.
pub fn log_first_passwords(done: &[FirstPassword]) {
    for p in done {
        match &p.generated {
            Some(plain) => tracing::warn!(
                "\n\
                 ============================================================\n\
                 LiMa created the account \"{}\".\n\
                 \n\
                 \x20 password: {plain}\n\
                 \n\
                 You will be asked to change it when you sign in. It is shown\n\
                 only this once. If you lose it, run: lima-server reset-password {}\n\
                 ============================================================",
                p.username,
                p.username,
            ),
            None => tracing::info!(
                "Set the password of \"{}\" from LIMA_ADMIN_PASSWORD. You will be asked to change it when you sign in.",
                p.username
            ),
        }
    }
}

#[derive(Debug)]
pub enum ResetError {
    UnknownUser,
    Other(String),
}

/// `lima-server reset-password <username>`: a new random password, shown once by the
/// caller. The user must change it at next login and is signed out everywhere.
pub async fn reset_password(pool: &Pool<Sqlite>, username: &str) -> Result<String, ResetError> {
    let user = users::find_by_username(pool, username.trim())
        .await
        .map_err(|e| ResetError::Other(e.to_string()))?
        .ok_or(ResetError::UnknownUser)?;
    let plain = password::generate();
    let hash = password::hash_async(plain.clone())
        .await
        .map_err(ResetError::Other)?;
    users::set_password(pool, &user.id, &hash, true, &crate::backups::now())
        .await
        .map_err(|e| ResetError::Other(e.to_string()))?;
    lima_db::queries::sessions::delete_for_user(pool, &user.id, None)
        .await
        .map_err(|e| ResetError::Other(e.to_string()))?;
    Ok(plain)
}
