# Socle 49 (paie) — livraison du lot RH21 : veille annuelle (campagne de fin d'année, notes de version)

Migration **2994** (2 tables, RLS posée dans la migration, +2 au registre des données), dépôt `ent-db/src/paie_rh21.rs`, types `ent-types/src/paie_rh21.rs`, routes `ent-api/src/paie_rh21.rs`, 5 tests `tests_paie_rh21.rs` (+ 3 tests purs). Droit unique `rh.parametrer` (existant) ; aucune action nouvelle.

**Campagne de fin d'année** (RHP-301, RK-RH3) : six étapes (paramètres nationaux, norme DSN, avenants EPNL, jeu de référence, notes de version, revue externe), chacune avec sa date limite en décembre de l'année précédente (repères de pilotage, [NV] à confirmer par l'équipe paie). Une étape faite est mémorisée avec sa **preuve** (3 à 300 caractères), en ajout seul : jamais deux fois, jamais modifiée.

**Alerte** : dès le 1er décembre, la campagne signale les paramètres nationaux du catalogue de RH11 qui n'ont pas de valeur **validée** au 1er janvier suivant ; l'étape « paramètres nationaux » ne se clôt pas tant qu'il en manque.

**Notes de version** (RHP-300) : rédigées par une personne, signées par une **autre** (double regard, garde SQL), texte figé après signature, jamais supprimées. L'étape « notes de version » exige au moins une note signée pour l'année.

**Rejeu à l'identique** (K-RH9) : testé ; une année nouvelle ajoute des versions de paramètres sans modifier celles d'une année passée (c'est RH11 qui l'impose).

**Routes** : `GET /paie/campagne/{annee}`, `POST /paie/campagne/{annee}/etapes/{code}/faite`, `GET|POST /paie/notes-version` (`?annee=`), `POST /paie/notes-version/{id}/signature`. Aucune réponse en cache.

## Hors lot (honnête)
- Écran web et mobile de la campagne : à faire (tableau de bord de l'équipe paie).
- Tâches et notifications (socle 8) : l'alerte se lit via la campagne ; pas encore de tâche automatique.
- Aucune valeur réglementaire dans le code (R-RH53) ; les dates limites sont [NV].
