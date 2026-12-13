# Socle 38, lot EX2 : sessions, épreuves, publics, candidats — livraison

Partie d'`origin/ENT` après EX1 (PR 277), le 2026-12-04. Conception : `38_EXAMENS.md` §7, §20.2, §24 ; R-EX4, R-EX5.

## Ce qui est fait
**Migration 2761** : `ent_exa_session`, `ent_exa_epreuve`, `ent_exa_epreuve_public`, `ent_exa_candidat` (RLS, gardes SQL).
- **Sessions** (EXA-120) : nature (interne, nationale locale, centre d'examen, certification), période dans l'année scolaire, règle de notes (préréglage « évaluation commune comptée », Q-EX6), titre unique par année parmi les sessions non annulées. **Planification** : au moins une épreuve prévue, toutes dans la période, version optimiste. **Duplication** (EXA-121) : brouillon, dates décalées (364 jours par défaut, mêmes jours de semaine), épreuves reprises, ni public ni candidat. **Annulation** (direction ★, motif) : épreuves annulées, candidats retirés, rien de supprimé.
- **Épreuves** (EXA-122) : matière, nature, début, durée de base (5 min à 12 h), matériel, anonymat (défaut de l'établissement). Modifiable tant qu'elle est prévue (version optimiste) ; **annulable** par la direction avec motif (EXA-130).
- **Public** (EXA-123) : niveaux, classes, groupes, élèves ; **candidats recalculés à la date de l'épreuve** (R-EX4) à chaque changement de public ou de date (élèves actifs, non fusionnés, non sortis à cette date) ; un candidat sorti du public est **retiré**, jamais supprimé. Recalcul à la demande.
- **Exemption** (EXA-124, direction ★) : motif obligatoire, une fois, figée en base.
- Les élèves sous confidentialité renforcée n'existent pas pour un tiers dans les listes de candidats.
- Événements `examens.session_creee`, `.session_planifiee`, `.session_annulee`, `.epreuve_maj`, `.epreuve_annulee`, `.exemption`.

**Droits** : `examens.session_gerer` pour tout ; l'annulation et l'exemption exigent `examens.parametrer` (direction).
**Routes** : 13 sous `/examens/sessions`, `/examens/epreuves`, `/examens/candidats`.

## Choix par défaut (D-069)
1. Une session planifiée accepte encore des épreuves et des reports (la publication des convocations, qui figera le plan, vient avec EX6).
2. Les états `organisee`, `publiee`, `en_cours`… viendront avec les lots qui les produisent (EX3, EX6) : le CHECK ne les connaît pas encore.
3. Les séances touchées (neutralisation, EXA-126/127) et les conflits (EXA-132) viennent avec l'intégration au socle 10 (EX2 suite).
4. Les candidats extérieurs et les variantes de sujet viennent avec EX7 et EX16.
