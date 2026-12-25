## Mise à jour du 2026-12-05 (socle 16, lot M7a « mots du carnet et prise de connaissance signée », branche `claude/project-thread-whio6w`)

**496** `msg_m7_mots_carnet` prise dans la plage 482–499 (482–495 versées et inchangées, règle 25 ; 497 reste libre pour M7b). **Fin de tableau** dans `migrate.rs` (règle 38). Contenu : `ent_msg_mot` (type, catégorie d'observation, signature demandée, « les deux », « aux responsables seulement ») et `ent_msg_mot_signature` (ajout seul : version et empreinte du texte signé), un déclencheur qui fige le corps d'un mot signé. **+2 tables** : compte RLS de `tests_rls.rs` +2, deux entrées au registre des données, deux tables ajoutées à la garde de lecture de la messagerie. `MIGRATION_TAG` **inchangé**. Aucun JSON, tableau ni BYTEA (D-036).

## Mise à jour du 2026-12-05 (socle 16, lots M7b et M8a, branche `claude/project-thread-whio6w`)

**497** `msg_m7b_mot_famille` (482–496 versées et inchangées ; colonne `ent_msg_mot.objet`, deux CHECK, aucune table). **4612** `msg_m8a_eleves` : 482–499 sont épuisées (498–499 restent à M17), le lot prend la réserve **4612–4689** du §27.2 ; colonne `ent_msg_participant.muet`. Les deux sont en fin de tableau (règle 38). `MIGRATION_TAG` **inchangé** (6434). Aucune table nouvelle depuis 496 : compteurs RLS et registre inchangés.

## 4614 — Socle 16, lot M11a (conservation)
`ent_msg_purge_lot` et `ent_msg_purge_lot_fil` : lots d'élimination (états `propose`, `vise`, `annule`), RLS par établissement, visa du service d'archives obligatoire pour l'état `vise`. Réserve 4612–4689, fin de tableau (règle 38), `MIGRATION_TAG` inchangé. Compteur RLS : +2.

## 4615 — Socle 16, lot M10b (gel)
`ent_msg_gel` : gels de fils (un gel vivant par fil, état d'avant gardé, motifs en codes, levée motivée), RLS par établissement. Réserve 4612–4689, fin de tableau (règle 38), `MIGRATION_TAG` inchangé. Compteur RLS : +1.

## 4616 — Socle 16, lot M10c (signalements)
`ent_msg_signalement` : signalements d'un fil ou d'un message (motif en code, état ouvert ou traité, décision), sans copie de contenu, RLS par établissement. Réserve 4612–4689, fin de tableau (règle 38), `MIGRATION_TAG` inchangé. Compteur RLS : +1.
