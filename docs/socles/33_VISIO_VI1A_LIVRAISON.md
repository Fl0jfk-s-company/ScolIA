# Socle 33 (visio), lot VI1a : schéma des salles (livraison)

**Date :** 2026-12-06. **Branche :** `claude/project-thread-gb2pp3` (empilée sur la PR #349, VI0a). **Migration :** 2660 (plage 2660–2679). `MIGRATION_TAG` inchangé (6434).

**Décision de Florian (2026-12-06) :** Q-VI1 tranchée, **LiveKit auto-hébergé**, d'abord sur la même machine Scaleway que l'ENT, dans un processus séparé. Notée au §28.2 de la conception. L'adaptateur `ServeurMedia` pour LiveKit (crate `livekit-api`) vient aux paliers suivants.

## Ce qui change
Tables `ent_visio_reglage`, `_salle`, `_session`, `_invite`, `_participation`, `_journal` avec RLS (`ent_rls_poser`), clés composites `(etablissement_id, id)`, aucune colonne JSON, tableau ni BYTEA.

Écart assumé par rapport au §24 : la salle porte `contexte` + `contexte_id` (une seule référence, unique par établissement, R-VI1) au lieu d'une colonne par contexte, car les contextes 16, 23, 46 et la continuité n'ont pas encore de table sur ENT ; les clés étrangères viendront avec eux.

Garde-fous en base : contexte du vocabulaire fermé ; une salle par contexte ; chat conservé ⇒ chat ouvert (R-VI17) ; enregistrement permis seulement en séance et réunion (R-VI22) ; une seule session ouverte par salle ; horaire cohérent ; participation = une personne **ou** un invité ; invité intervenant ou observateur, adresse et code conservés **en empreinte** (R-VI40) ; journal en ajout seul, actions codées.

## Vérifications
- Migration appliquée deux fois sur PostgreSQL 16 local (idempotente) et 13 situations d'insertion vérifiées à la main (acceptées ou refusées comme attendu).
- `tests_visio_vi1` (4 tests, feature `labo`) reprend ces situations ; **non exécutés en local** (la compilation de la crate de tests d'`ent-db` dépasse la mémoire), ils tournent en CI. `cargo check -p ent-db` passe.
- Registre des données : 6 tables classées (domaine `messagerie`) ; liste de `migrate.rs` + 1 (fin de tableau, règle 38).

## Suite
Dépôt Rust (création de salle depuis un contexte, session, entrée avec jeton), adaptateur LiveKit, routes, page d'entrée.
