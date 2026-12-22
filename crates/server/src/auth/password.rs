//! Password hashing (argon2id) and the password rules.

use argon2::{
    Algorithm, Argon2, Params, Version,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use password_hash::rand_core::{OsRng, RngCore};

/// argon2id settings from the OWASP Password Storage Cheat Sheet (minimum recommended):
/// 19 MiB of memory, 2 iterations, 1 lane. The only place they are written down; stored
/// hashes carry their own parameters, so changing these only affects new passwords.
const MEMORY_KIB: u32 = 19456;
const ITERATIONS: u32 = 2;
const PARALLELISM: u32 = 1;

pub const MIN_LEN: usize = 10;
/// Longer passwords are refused so hashing one can't be used to burn CPU.
pub const MAX_BYTES: usize = 1024;

fn argon2() -> Argon2<'static> {
    let params =
        Params::new(MEMORY_KIB, ITERATIONS, PARALLELISM, None).expect("valid argon2 parameters");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// A PHC string with a random salt.
pub fn hash(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    argon2()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

pub fn verify(password: &str, phc: &str) -> bool {
    match PasswordHash::new(phc) {
        Ok(parsed) => argon2()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Hashing takes tens of milliseconds: keep it off the async workers.
pub async fn hash_async(password: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || hash(&password))
        .await
        .map_err(|e| e.to_string())?
}

pub async fn verify_async(password: String, phc: String) -> bool {
    tokio::task::spawn_blocking(move || verify(&password, &phc))
        .await
        .unwrap_or(false)
}

#[derive(Debug, PartialEq, Eq)]
pub enum PasswordError {
    TooShort,
    TooLong,
}

impl std::fmt::Display for PasswordError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooShort => write!(f, "passwords need at least {MIN_LEN} characters"),
            Self::TooLong => write!(f, "passwords can't be longer than {MAX_BYTES} bytes"),
        }
    }
}

/// The only rules: a minimum length (and a cap). No complexity requirements.
pub fn validate(password: &str) -> Result<(), PasswordError> {
    if password.chars().count() < MIN_LEN {
        Err(PasswordError::TooShort)
    } else if password.len() > MAX_BYTES {
        Err(PasswordError::TooLong)
    } else {
        Ok(())
    }
}

/// 20 characters from 32 look-alike-free symbols (100 bits).
pub fn generate() -> String {
    const ALPHABET: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 20];
    OsRng.fill_bytes(&mut bytes);
    // 256 is a multiple of 32, so the modulo adds no bias.
    bytes
        .iter()
        .map(|b| ALPHABET[(*b % 32) as usize] as char)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_verify_and_use_the_owasp_parameters() {
        let phc = hash("correct horse battery").unwrap();
        assert!(phc.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{phc}");
        assert!(verify("correct horse battery", &phc));
        assert!(!verify("wrong password!!", &phc));
        assert_ne!(phc, hash("correct horse battery").unwrap(), "salted");
        assert!(!verify("anything", "not a hash"));
    }

    #[test]
    fn rules_are_length_only() {
        assert_eq!(validate("short"), Err(PasswordError::TooShort));
        assert_eq!(validate("123456789"), Err(PasswordError::TooShort));
        assert_eq!(validate("aaaaaaaaaa"), Ok(()));
        assert_eq!(
            validate(&"x".repeat(MAX_BYTES + 1)),
            Err(PasswordError::TooLong)
        );
    }

    #[test]
    fn generated_passwords_are_valid_and_differ() {
        let (a, b) = (generate(), generate());
        assert_eq!(a.len(), 20);
        assert_ne!(a, b);
        assert!(validate(&a).is_ok());
    }
}
