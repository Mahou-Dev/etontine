# Rapport de sécurité

Revue interne et par un second agent d'IA ; **aucun audit par un tiers humain ni test d'intrusion**.

## En place (côté serveur)

- Argon2 pour les codes ; codes triviaux refusés ; blocage après 5 échecs, identique pour un numéro
  inconnu ; appareils de confiance comptés à part pour qu'un tiers ne bloque pas le titulaire.
- OTP : empreinte HMAC, 5 essais, 5 minutes, quotas, jeton de vérification à usage unique.
- Sessions révocables, contrôlées en base à chaque requête ; rafraîchissement tournant.
- Droits vérifiés par ressource (anti-IDOR), rôles en base.
- Paiements idempotents, webhooks signés (HMAC, 5 minutes), événements dédoublonnés.
- Comptabilité équilibrée, en ajout seul ; journal d'audit non modifiable ; rapprochement.
- Validation stricte, requêtes paramétrées, taille de corps limitée, limitation de débit.
- Preuves : type déterminé par le contenu, 5 Mo, accès réservé aux parties.
- Console : CSP stricte, aucun HTML injecté.
- Mobile : session et cache chiffrés, cache vidé à la déconnexion, `allowBackup=false`, HTTPS
  imposé en *release*.

## Défauts trouvés en revue puis corrigés (avec tests)

Encaisser puis annuler ; versement bloqué sans confirmation ; libération réservée au seul
organisateur ; approbation d'un compte désactivé ; litiges bloquant indéfiniment ; acceptation de
règles sans version ; paiement discordant non comptabilisé ; blocage d'un compte ou des codes par un
tiers ; énumération des numéros ; pénalité après remboursement.

## Risques ouverts

| Risque | Recommandation |
|---|---|
| Aucun prestataire de paiement ni SMS réel | Intégrer puis auditer avant tout argent réel |
| Le propriétaire de la base peut désactiver les déclencheurs | Rôle applicatif restreint, distinct des migrations |
| Limitation de débit en mémoire, une seule instance | Magasin partagé ou proxy frontal |
| Versement sans réponse du prestataire | Interrogation périodique du statut |
| Pas de TLS dans l'API | Proxy HTTPS obligatoire ; adapter alors l'identification de l'IP |
| Pièces stockées non chiffrées et sans antivirus | Chiffrement et analyse |
| Réponse de rafraîchissement perdue : reconnexion demandée | Accepté |
| Pas d'épinglage de certificat, ni détection d'appareil compromis | À évaluer |
| `chrono` 0.4.46 signalé non maintenu (RUSTSEC-2026-0543) | Surveiller |
| Dépendances mobiles sans fichier de verrouillage ni audit | Versionner `pubspec.lock` après le premier build |

Données personnelles : déclaration à la CDP (loi sénégalaise 2008-12) à prévoir avant ouverture.
