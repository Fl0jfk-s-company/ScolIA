# Socle 38, lot EX6 (version allégée) : le jour de l'épreuve — livraison

Conception : `38_EXAMENS.md` §11.1, §11.2, §11.5 ; EXA-220 à 227 ; R-EX17, R-EX18.

## Ce qui est fait
**Migration 2765** : `ent_exa_emargement`, `ent_exa_incident` (RLS, gardes SQL, aucune colonne JSON).
- **Appel de salle** : la liste des candidats placés (nom, table, pointage, mesures par code) pour la gestion (`examens.session_gerer`) **et** pour les personnes affectées à la salle (surveillant, responsable) ; jamais le motif d'une mesure (R-EX12).
- **Émargement** : présent, retard (heure obligatoire), absent ; rejouable, un absent se corrige. **Sortie définitive** avec heure et copie rendue, **abandon**. Le pointage ne se supprime jamais (garde SQL) ; il n'existe que sur une épreuve prévue, pour un candidat inscrit et placé.
- **Absent signalé** (R-EX18) : `examens.absent_epreuve` est émis dans la même transaction que le pointage, rattaché à l'élève, pour la vie scolaire.
- **Incidents** : malaise, sortie, matériel, sujet erroné, alerte, autre. Signalés par la gestion ou une personne de la salle visée, lus et clos (une fois) par la gestion. Les faits ne se modifient pas ; aucun diagnostic (R-EX11). La fraude reste au lot EX9.
- **Mes convocations** (EXA-220) : l'élève et ses titulaires voient épreuve, heure, durée, salle, table, matériel et **leurs** mesures ; `modifiee` vaut vrai dès que l'épreuve a changé depuis sa création (R-EX17).
- Événements `examens.emargement`, `examens.absent_epreuve`, `examens.incident`.

**Routes** : 6 (`/examens/salles/{id}/appel`, `/examens/candidats/{id}/emargement`, `.../sortie`, `/examens/epreuves/{id}/incidents` (GET, POST), `/examens/incidents/{id}/cloture`, `/examens/mes-convocations`).

## Choix par défaut (D-069)
1. Pas encore de document de convocation (7) ni d'avis ciblé (8) : la convocation est une lecture dérivée du plan ; le marquage « modifiée le … » se limite à l'indicateur `modifiee`.
2. Un candidat sans place n'a pas de convocation ; la publication formelle d'un plan arrive avec le contrôle bloquant (R-EX8) et le document.
3. Le signalement de l'absent est immédiat, la relance aux familles par le 12 et le 8 reste à brancher avec ces socles.
4. La saisie hors ligne sur mobile, les retardataires hors règle d'admission et les interruptions (PPMS) sont des lots suivants.

## Vérifications locales
Test `ent-db` EX6 (droits, gardes, absent signalé et corrigé, sortie, abandon, suppression refusée, incidents, convocations avant et après modification), EX4, registre des données et RLS verts sur PostgreSQL 16 ; clippy `-D warnings` propre sur `ent-db` et `ent-api`.
