# Socle 33 (visio), lot VI0b : adaptateur LiveKit (livraison)

**Date :** 2026-12-06. **Branche :** `claude/project-thread-gb2pp3` (repartie de ENT après le versement de la PR #349). **Migration :** aucune.

**Décision de Florian (2026-12-06) :** Q-VI1, LiveKit auto-hébergé, d'abord sur la machine Scaleway de l'ENT, dans un processus séparé.

## Contenu
Module `ent_visio::livekit` : implémentation de `ServeurMedia` pour LiveKit **sans SDK ni réseau dans la crate**.
- Jeton de connexion : JWT HS256 (spécification LiveKit), identité opaque, salle opaque, validité de 2 min (R-VI2), droits du rôle (publier, administrer), refus si l'échéance est passée.
- Retrait d'une personne et fermeture de salle (R-VI3) par l'API Twirp interne (`RemoveParticipant`, `DeleteRoom`) avec un jeton d'administration de 60 s ; le transport HTTP est injecté (`TransportHttp`).
- Configuration refusée si l'URL, la clé ou un secret de moins de 32 octets manque ; le secret est masqué dans `Debug` et n'apparaît jamais dans un jeton.
- Dépendances ajoutées à la crate : `hmac`, `sha2`, `base64`, `serde_json` (déjà dans le dépôt).

## Tests
18 tests (`cargo test -p ent-visio`), dont la recomputation de la signature, les droits par rôle, l'expiration, les appels d'administration et le masquage du secret. Clippy sans avertissement.

## Reste à faire (lots suivants)
Transport réel (`ureq`) et lecture de la configuration dans `ent-api`, déploiement du processus LiveKit (hors dépôt, avec ouverture des ports UDP), dépôt `ent-db` des salles, routes et page d'entrée, essai de charge VI0.
