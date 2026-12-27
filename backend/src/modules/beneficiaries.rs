//! Ordre des bénéficiaires : tirage vérifiable, ancienneté ou ordre manuel publié.
use crate::security::{hmac_hex, sha256_hex};
use uuid::Uuid;

/// Engagement publié avant le démarrage : la graine ne pourra plus être changée.
pub fn commitment(seed: &str) -> String {
    sha256_hex(seed)
}

/// Rang de tirage d'un membre : HMAC-SHA256(graine, identifiant d'adhésion).
pub fn draw_ticket(seed: &str, membership: Uuid) -> String {
    hmac_hex(seed, membership.to_string().as_bytes())
}

/// Tri par ticket croissant. Recalculable par n'importe quel membre avec la graine révélée.
pub fn draw_order(seed: &str, members: &[Uuid]) -> Vec<Uuid> {
    let mut ordered: Vec<(String, Uuid)> = members.iter().map(|m| (draw_ticket(seed, *m), *m)).collect();
    ordered.sort();
    ordered.into_iter().map(|(_, m)| m).collect()
}

/// Vrai si `order` contient exactement les membres attendus, chacun une fois.
pub fn is_permutation(order: &[Uuid], members: &[Uuid]) -> bool {
    let mut a = order.to_vec();
    let mut b = members.to_vec();
    a.sort();
    b.sort();
    a == b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draw_is_deterministic_and_complete() {
        let members: Vec<Uuid> = (0..8).map(|_| Uuid::new_v4()).collect();
        let a = draw_order("graine", &members);
        let mut reversed = members.clone();
        reversed.reverse();
        assert_eq!(a, draw_order("graine", &reversed), "indépendant de l'ordre d'entrée");
        assert!(is_permutation(&a, &members));
        assert_ne!(commitment("graine"), commitment("autre"));
    }

    #[test]
    fn manual_order_must_cover_every_member_once() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        assert!(is_permutation(&[b, a], &[a, b]));
        assert!(!is_permutation(&[a, a], &[a, b]));
        assert!(!is_permutation(&[a], &[a, b]));
    }

    /// Vecteur partagé avec le test Dart de l'application mobile.
    #[test]
    fn cross_platform_vector() {
        let id = Uuid::parse_str("00000000-0000-4000-8000-000000000001").unwrap();
        println!("{} {}", commitment("etontine"), draw_ticket("etontine", id));
    }
}
