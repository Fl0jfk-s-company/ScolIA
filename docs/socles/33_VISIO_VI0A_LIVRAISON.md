# Socle 33 (visio), lot VI0a : brique pure `ent-visio` (livraison)

**Date :** 2026-12-06. **Branche :** `claude/project-thread-gb2pp3`. **Conception :** `docs/socles/33_VISIO.md` et `PERSONAS_33.md` (reprises ici depuis la branche `ent-socle-32-33-conception`, sans changement). **Migrations :** aucune (2660 au lot suivant).

Premier code du socle 33. Il pose la partie **pure** de la brique, sans base, sans réseau et sans choix de serveur média (Q-VI1 reste ouverte).

## Contenu de la crate `ent-visio`

- `vocab` : contextes, rôles, états de salle, qualités des personnes, causes de fermeture, statuts de présence (codes des futurs `CHECK`).
- `cadres` : tableau §8.2 (salle d'attente, élèves admis, chat, enregistrement possible, E2EE, titre neutre) par contexte.
- `regles` : fenêtre d'ouverture (−10 / +15 min), contrôle d'entrée (R-VI1, R-VI3, R-VI4), salle d'attente (R-VI8, entrée tardive), micro et caméra coupés pour l'élève (R-VI6, R-VI7), rôles permis, composition des salles (R-VI11, R-VI12, R-VI18), fermeture (R-VI10, VIS-274), modération « éteindre, jamais activer » (R-VI16), chat privé de l'élève vers l'hôte seulement (R-VI14), invité vérifié par code (R-VI40), enregistrement (R-VI22, R-VI23), résumé de présence proposé (R-VI20, R-VI21), purge à 30 jours (R-VI41), nom de salle opaque (R-VI31), titre neutre des permanences (R-VI34).
- `port` : trait `ServeurMedia` (jeton de 2 min, retrait, fermeture) ; aucun STUN ni TURN tiers (R-VI30). Adaptateur LiveKit au lot VI0 après la décision de Florian.

## Tests

13 tests unitaires (`cargo test -p ent-visio`), sans PostgreSQL. Le crate est ajouté aux membres et membres par défaut du workspace ; aucune autre crate n'en dépend encore.

## Suite

1. VI1 : migration 2660 (salles, sessions, participations, invités, journal, réglages), dépôt `ent-db`, RLS, registre des données, enregistrement dans `migrate.rs`.
2. Routes et page d'entrée, salle d'attente, rendez-vous et fils de la messagerie.
3. Adaptateur LiveKit (VI0) quand Q-VI1 et Q-VI2 sont tranchées.
