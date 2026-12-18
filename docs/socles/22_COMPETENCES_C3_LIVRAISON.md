# Socle 22 — lot C3a « synthèses de période » : livraison

**Date :** 2026-12-04 — **Branche :** `claude/competences-c3` (empilée sur C2a, PR 267) — **PR vers `ENT`**.
**Niveau :** *implémenté + testé en local* ; **CI : voir la PR** ; non validé par Florian ; non prêt pilote. Migration **2446** (2445 réservé à la suite de C2).
Conception : `22_COMPETENCES.md` §7.3, §8.1, §17.3 (CMP-140 à CMP-142, CMP-148).

## 1. Ce qui est fait
- **Règle de proposition** déterministe et expliquée (`competences_c3::proposer`) : « le plus récent prévaut » ou « le meilleur atteint » (méthode de l'année par niveau, C1), médiane des équivalences, égalité arrondie vers le niveau le plus récent ; **moins de 2 éléments : aucune proposition** ; ordre des saisies sans effet ; seuls les positionnements « positionné » non annulés comptent (R-C5). **Test d'or §7.5 (Léa)** en test unitaire.
- **Validation / choix** (CMP-141, 142) : `cmp_synthese` par (élève, enseignement, période), un niveau si et seulement si « validé » ; corriger crée une version, ancienne valeur à l'historique (déclencheur) ; indicateur « différent de la proposition » (non bloquant) ; « non évalué » sans niveau ; « non évalué (professeur absent) » réservé à la direction (CMP-148).
- **Routes** : `GET /competences/eleves/{id}/syntheses?periode_id=`, `GET …/syntheses/proposition?periode_id=&matiere_id=`, `PUT /competences/syntheses`.
- RLS, registre RGPD, fusion d'élèves.

## 2. Décisions prises sans question
1. Droit : `competences.evaluer` sur l'élève ; le droit dédié `competences.syntheses_valider` viendra avec la suite du catalogue (éviter de toucher aux tests de position du catalogue ici).
2. Une synthèse se modifie tant que la période n'est pas `fermee` ; le lien fin avec l'état `eva_periode_etat` par classe (arrêt des notes) est repris au lot C3b.
3. Échelle de synthèse : « maîtrise » (les niveaux de l'échelle « atteinte » viendront avec C3b).

## 3. Reste du lot C3
Éléments du programme travaillés, projets (EPI, AP, parcours), état de préparation, aperçu du bulletin, synthèses dans l'instantané d'arrêt du 21.
