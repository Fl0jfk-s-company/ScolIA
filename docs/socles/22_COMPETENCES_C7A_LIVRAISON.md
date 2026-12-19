# Socle 22 — lot C7a « échelles propres à un élément et motif d'un non évaluable » : livraison

**Date :** 2026-12-11 — **Branche :** `claude/project-thread-8sjb90` — **PR vers `ENT`** (non empilée).
**Niveau :** *implémenté + testé en local* ; **CI : voir la PR** ; non validé par Florian ; non prêt pilote. Migration **2451** (réservée à C7 dans la plage 2451–2456).
Conception : `22_COMPETENCES.md` §12.1 (CECRL, échelle LSL), §12.2 (échelle de diplôme), §12.3 et CC-17 (UPE2A, `non_evaluable` avec motif interne).

## 1. Ce qui est fait
- **Échelle propre à un élément** (`cmp_element_echelle`) : `cecrl` (langues vivantes), `lsl` (quatre degrés du lycée) ou `acquis` (référentiel de diplôme). Réglage **sur un brouillon seulement** (R-C3), droit « gérer les référentiels » ; `GET/PUT /competences/elements/{id}/echelle`. Elle **suit l'élément** dans le brouillon suivant. Sans réglage : échelle de l'année du niveau de l'élève (comportement de C2).
- **Positionner** (C2) choisit l'échelle de l'élément : un niveau d'une autre échelle est refusé (b1 sur un élément à maîtrise, `satisfaisante` sur un élément CECRL). La vue d'un positionnement porte maintenant `echelle_code`.
- **Motif interne d'un « non évaluable »** (CC-17, UPE2A) : obligatoire pour `non_evaluable` (`allophone_premiere_annee`, `adaptation_dispositif`, `autre`), interdit sinon ; la **base** l'impose (contrainte posée sans validation des lignes déjà présentes). Visible du personnel, **jamais** de la famille ni de l'élève.
- Les niveaux du CECRL n'ont aucun équivalent de maîtrise : ils n'entrent pas dans la proposition de synthèse (C3). Ceux de l'échelle LSL y entrent (équivalent 1 à 4 du référentiel national).
- Registre des tables : `cmp_element_echelle` (RLS). Événement `competences.echelle_element_definie` (identifiant seulement).

## 2. Tests
`tests_competences_c7.rs` : échelle inconnue ou posée par un professeur refusée ; version publiée figée ; CECRL accepté sur l'élément de langue et refusé sur l'autre ; copie dans le brouillon suivant ; motif requis, interdit, inconnu ; corrections ; la base refuse un non évaluable sans motif ; la famille lit le positionnement publié sans le motif.

## 3. Décisions prises sans question
1. Pas de condition « première année » pour `allophone_premiere_annee` : le motif est déclaratif, la relecture du dispositif (socle 35) viendra avec la suite.
2. Le motif n'est pas copié à l'historique (le statut y est) ; une correction le remplace.

## 4. Reste du lot C7
Éléments adaptés créés par un coordonnateur de dispositif (ULIS, UPE2A), co-rédaction du coordonnateur (R-C24), aménagements lus du socle 35, échelle LSL dans le livret (socle 23 B11), écrans web et mobile.
