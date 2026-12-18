# Socle 11 — lot MB4a « Signature d'appareil » : livraison

Conception : `11_APPLICATIONS_MOBILES.md` §5.2 (`X-ScolIA-Signature`, « format proche de DPoP, fixé au lot MB4 »), R-MO48, MEN-03, MEN-10, MEN-14. Statut : **implémenté et testé** (module pur, 9 tests) ; **aucune route, aucune migration, aucun effet sur les requêtes existantes**. Pas prêt pilote.

## Fait
Module `ent-api/src/mobile_signature.rs` : vérification d'une signature d'appareil, que les lots suivants appellent.

- **En-tête** `X-ScolIA-Signature: v1; t=<secondes Unix>; p=<0|1>; s=<signature>` ; champs en ordre libre, chacun une seule fois ; toute autre forme est refusée (taille bornée à 256 octets).
- **Message signé** : `SCOLIA-SIG-1`, méthode, chemin et requête, SHA-256 du corps, `Idempotency-Key` (ou `-`), `t`, `p`, séparés par `\n`. Le drapeau de présence est **dans le message signé** : un intermédiaire ne peut pas le passer de 0 à 1.
- **Algorithme** : ECDSA P-256 / SHA-256, signature ASN.1 DER (celle d'Android Keystore et de Secure Enclave) ; clé publique = point non compressé de 65 octets en base64url. Vérification par `ring` (déjà dans le graphe, maintenant dépendance directe d'`ent-api` ; `Cargo.lock` et `web/Cargo.lock` : une ligne).
- **Fraîcheur** : ±120 s autour de l'horloge serveur (injectée, jamais lue dans le module).
- **Erreurs** : en interne cinq causes ; à l'extérieur seulement `appareil.non_lie` ou, signature juste mais sans présence sur un geste ★, `presence.requise` (aucun indice sur ce qui manque).

## Tests (9, `cargo test -p ent-api --lib mobile_signature`)
Requête acceptée avec et sans présence ; geste ★ sans présence refusé ; drapeau de présence falsifié refusé ; méthode, chemin, corps, clé d'idempotence modifiés refusés ; autre appareil refusé ; fraîcheur bornée des deux côtés ; clés publiques invalides ; 12 en-têtes mal formés ; **vecteur figé** du message signé (contrat avec les deux applis). Clippy et rustfmt propres.

## Suite de MB4
1. Migration 2221 (`ent_mob_appareil` : clé publique, nom, plateforme, dates, révocation ; RLS, registre des données), routes `POST/GET/DELETE /mobile/appareils`, enrôlement avec preuve de possession de la clé.
2. Couche d'application : signature exigée sur les écritures et lots, `presence.requise` sur les gestes ★, durée mobile conditionnée à la passkey et à la clé d'appareil.
3. Clients Android (Keystore, `setUserAuthenticationParameters`) et iOS (Secure Enclave, `userPresence`) qui produisent l'en-tête ; écran « Mes appareils ».
