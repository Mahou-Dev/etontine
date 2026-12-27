use crate::error::{AppError, AppResult};
use argon2::{password_hash::phc::PasswordHash, Argon2, PasswordHasher, PasswordVerifier};
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};

/// Normalise un numéro mobile sénégalais au format `+221XXXXXXXXX`.
pub fn normalize_phone(raw: &str) -> AppResult<String> {
    let compact: String = raw.chars().filter(|c| !matches!(c, ' ' | '-' | '.' | '(' | ')')).collect();
    let national = compact
        .strip_prefix("+221")
        .or_else(|| compact.strip_prefix("00221"))
        .unwrap_or(&compact);
    let valid = national.len() == 9
        && national.bytes().all(|b| b.is_ascii_digit())
        && ["70", "71", "75", "76", "77", "78"].iter().any(|p| national.starts_with(p));
    if !valid {
        return Err(AppError::invalid("Numéro sénégalais invalide (exemple : 77 123 45 67)."));
    }
    Ok(format!("+221{national}"))
}

pub fn mask_phone(phone: &str) -> String {
    if phone.len() != 13 {
        return "•••".into();
    }
    format!("{} {} ••• •• {}", &phone[..4], &phone[4..6], &phone[11..])
}

pub fn check_pin_strength(pin: &str) -> AppResult<()> {
    let digits: Vec<i16> = pin.chars().filter_map(|c| c.to_digit(10).map(|d| d as i16)).collect();
    if pin.len() != 6 || digits.len() != 6 {
        return Err(AppError::invalid("Le code secret doit contenir 6 chiffres."));
    }
    let steps: Vec<i16> = digits.windows(2).map(|w| w[1] - w[0]).collect();
    let trivial = [0, 1, -1].iter().any(|s| steps.iter().all(|x| x == s));
    if trivial {
        return Err(AppError::invalid("Ce code est trop facile à deviner."));
    }
    Ok(())
}

pub async fn hash_pin(pin: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default().hash_password(pin.as_bytes()).map(|h| h.to_string())
    })
    .await
    .map_err(AppError::internal)?
    .map_err(AppError::internal)
}

pub async fn verify_pin(pin: String, hash: String) -> AppResult<bool> {
    tokio::task::spawn_blocking(move || {
        PasswordHash::new(&hash)
            .is_ok_and(|parsed| Argon2::default().verify_password(pin.as_bytes(), &parsed).is_ok())
    })
    .await
    .map_err(AppError::internal)
}

pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes);
    hex::encode(bytes)
}

pub fn sha256_hex(data: impl AsRef<[u8]>) -> String {
    hex::encode(Sha256::digest(data.as_ref()))
}

fn mac(key: &str, message: &[u8]) -> Hmac<Sha256> {
    // HMAC accepte une clé de toute longueur : cet appel ne peut pas échouer.
    let mut m = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("clé HMAC");
    m.update(message);
    m
}

pub fn hmac_hex(key: &str, message: &[u8]) -> String {
    hex::encode(mac(key, message).finalize().into_bytes())
}

/// Comparaison à temps constant d'une signature hexadécimale.
pub fn hmac_verify(key: &str, message: &[u8], signature_hex: &str) -> bool {
    hex::decode(signature_hex).is_ok_and(|sig| mac(key, message).verify_slice(&sig).is_ok())
}

pub fn format_xof(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    format!("{}{out}\u{a0}F\u{a0}CFA", if amount < 0 { "-" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones() {
        assert_eq!(normalize_phone("77 123 45 67").unwrap(), "+221771234567");
        assert_eq!(normalize_phone("+221 70-123-45-67").unwrap(), "+221701234567");
        for bad in ["33 800 00 00", "77123456", "+33612345678", "77123456a"] {
            assert!(normalize_phone(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pins() {
        for bad in ["000000", "123456", "654321", "12345", "abcdef"] {
            assert!(check_pin_strength(bad).is_err(), "{bad}");
        }
        assert!(check_pin_strength("274913").is_ok());
    }

    #[test]
    fn money_format() {
        assert_eq!(format_xof(1_250_000), "1\u{202f}250\u{202f}000\u{a0}F\u{a0}CFA");
        assert_eq!(format_xof(500), "500\u{a0}F\u{a0}CFA");
    }
}
