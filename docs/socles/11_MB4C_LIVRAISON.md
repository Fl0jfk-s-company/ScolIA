# Socle 11 — lot MB4c « Session liée à l'appareil » : livraison (serveur)

Conception : `11_APPLICATIONS_MOBILES.md` §5.2 et §8.4, `11_MOBILE.md` §9.4, §14, §26.1, R-MO3, R-MO5, R-MO9, R-MO48. Ce lot **remplace** la PR 434 (MB4 d'origine), réécrite sur la table `ent_mob_appareil` du lot MB4b déjà dans ENT (arbitrage du coordinateur, 2026-12-18) : plus de seconde définition de la table, aucune modification de la migration 2221.

## Réglage : inactif par défaut

`ENT_MOBILE_SESSION_LIEE=1` active tout ce qui suit. **Sans ce réglage** (défaut), rien ne change pour les applis : session mobile passkey de 90 jours glissants (D-011), aucune session traitée comme liée, aucune signature exigée par cette couche (les gestes ★ de `mobile_gestes` restent signés en production). Motif (contre-revue du 2026-12-22) : les applis signent l'enrôlement et les gestes ★, pas les autres écritures ni les lectures, et n'envoient pas `verrou_configure` ; activer maintenant couperait leurs sessions. **Avant d'activer** : les applis Android et iOS signent toute écriture (avec `Idempotency-Key`), les lectures hors de la fenêtre de 15 minutes, et envoient `verrou_configure`.

## Ce que le serveur garantit maintenant (réglage actif)

| Garantie | Où |
|---|---|
| Enrôler un appareil depuis une session **mobile** la **lie** à l'appareil (`ent_session.appareil_id`). Une session web, ou mobile pas encore liée, n'est pas touchée. | `mob_appareil_enroler` |
| **Écriture** d'une session liée : `X-ScolIA-Signature` valide (clé de l'appareil) **et** `Idempotency-Key`, sinon `403 appareil.non_lie` ou `400 idempotence.requise`. Un jeton copié sans la clé n'écrit jamais. | `mobile_appareils::signature_appareil` |
| **Lecture** d'une session liée : signature valide, ou à défaut une requête signée il y a moins de 15 minutes (R-MO5). L'instant signé doit être **strictement croissant** pour rouvrir la fenêtre : une signature rejouée ne la rouvre pas. | `mob_noter_signature` |
| Un appareil révoqué, ou d'une autre personne, n'écrit ni ne lit. | `mob_appareil_actif` |
| **Présence du titulaire** (R-MO48) : un geste ★ exige `p=1` dans la signature (le drapeau est signé). Branché sur la révocation d'un appareil. | extracteur `PresenceTitulaire` |
| **Durée mobile** (90 jours glissants, 365 au plus) accordée **seulement** à l'enrôlement, pour une session ouverte par passkey depuis moins de 15 minutes et un téléphone déclaré verrouillé (`verrou_configure`). Sinon durée du web. | `mob_appareil_enroler`, `auth_repo` |
| Politique mobile de l'établissement (verrouillage, aperçus, postes partagés, pause des élèves, délai de grâce de la présence) ; valeurs par défaut sans ligne. | migration 2223, `GET /mobile/politique` |

## Migrations (plage 2220–2239)

- **2222** `mob_mb4c_session_liee` : colonnes `appareil_id` (FK vers `ent_mob_appareil`, `SET NULL`), `derniere_signature_le` et `derniere_signature_t` sur `ent_session`. Ajoutée en fin de `migrate.rs`.
- **2223** `mob_mb4c_politique` : `ent_mob_politique` (RLS). Registre des données mis à jour.

## Choix et limites (à relire)

1. **Reprise de la signature d'ENT** : la vérification est celle de `mobile_signature` (MB4a, en-tête `v1; t; p; s`, sans identifiant de clé). Le module `ent-auth/appareil_signature` de la PR 434 n'est pas repris.
2. **Un appareil, une session** : une session liée ne peut pas enrôler un autre appareil (la requête doit être signée par la clé liée) ; remplacer son téléphone passe par une nouvelle connexion.
3. **Déclarations de l'appli** (`verrou_configure`, présence) : sans attestation (Q-MO4), elles ne prouvent rien ; la parade est la fraîcheur de la passkey exigée pour la durée longue.
4. **Hors lot** : révocation par la direction (MOB-197) et inventaire des baux (MB14), ordres de purge (MB7), clients Kotlin/Swift (Keystore, Secure Enclave) et écran « Mes appareils ».

## Tests

`cargo test -p ent-api --features labo --lib mb4` (Postgres local) : 10 tests dont 6 de MB4c (écriture signée et présence, fenêtre de lecture de 15 minutes, web et mobile non lié inchangés, révocation par la session liée, politique, lien d'enrôlement). `cargo test -p ent-db --features labo --lib mobile_mb0` : durée mobile conditionnée à l'enrôlement.
