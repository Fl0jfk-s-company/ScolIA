# Socle 22 — lot C2a « positionnements historisés » : livraison

**Date :** 2026-12-04 — **Branche :** `claude/competences-c2` (empilée sur le lot C1, PR 266) — **PR vers `ENT`**.
**Niveau :** *implémenté + testé en local* (PostgreSQL 16, `--locked`, `ENT_ENV=test`) ; **CI : voir la PR** ; **non validé par Florian ; non prêt pilote.**
Migration **2444**. Conception : `22_COMPETENCES.md` §21, §7.2, §18 (R-C1, R-C5, R-C6, R-C7, R-C17).

## 1. Ce qui est fait

| Sujet | Contenu |
|---|---|
| **Saisie** (CMP-125, CMP-128) | un professeur qui peut évaluer l'élève positionne un élève sur un élément publié non retiré ; statut `positionne` (avec niveau de l'échelle de l'année de la classe), `non_evalue` ou `non_evaluable` ; jamais de date future ; un bloc de regroupement ne se positionne pas |
| **Correction** | même auteur, même élève, même élément, même jour : nouvelle **version**, l'ancienne valeur part à l'historique par déclencheur (R-C1) |
| **Annulation** (CMP-129) | motif codé obligatoire (`erreur_saisie`, `mauvais_eleve`, `mauvais_element`, `autre`) ; auteur ou direction ; jamais de suppression (la base refuse `DELETE`) ; on peut ressaisir ensuite |
| **Absent / dispensé** | refusés à la saisie : ils viennent du résultat d'évaluation du socle 21 ; la base impose « un niveau si et seulement si positionné » (R-C5) |
| **Lecture** | personnel : tout, annulés marqués ; famille et élève : seulement ce qui est publié (bulletin publié ou publication explicite), non annulé, libellé famille, droit `voir_notes` (R-C6, R-C7) ; historique des versions pour le personnel |
| **Routes** | `POST /competences/positionnements`, `POST …/{id}/annulation`, `GET …/{id}/historique`, `GET /competences/eleves/{id}/positionnements` ; aucune règle de rôle dans la route, pas de cache |
| **Données** | `cmp_positionnement`, `cmp_positionnement_historique` (RLS, registre RGPD, fusion d'élèves : reste sur la fiche d'origine) |

## 2. Tests
`tests_competences_c2.rs` : correction par version, historique, statuts refusés, date future, famille refusée, annulation (motif, auteur, double), ressaisie, base qui refuse suppression et réécriture d'identité ou d'historique.

## 3. Reste du lot C2
Lien évaluation↔élément (source `evaluation`), correction après arrêt des notes, publication explicite, import et reprise : lots suivants (C3 synthèses).
