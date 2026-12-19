# Socle 23 — lot B0 « correctifs urgents du conseil et du bulletin » : livraison (première partie)

**Date :** 2026-12-04 — **Branche :** `claude/bulletins-b0` (empilée sur C3a, PR 268) — **PR vers `ENT`**.
**Niveau :** *implémenté + testé en local* ; CI : voir la PR ; non validé par Florian ; non prêt pilote. Migration **2460** (plage 2460–2479 du socle 23).

## 1. Corrigé dans cette partie
| Défaut | Correction |
|---|---|
| **BD1** décision du conseil écrasée sans trace | journal `ent_conseil_classe_dossier_journal` en ajout seul, alimenté par déclencheur à chaque changement réel (appréciation, mention, décision, avis d'orientation) ; une décision identique redéposée ne crée rien |
| **BD1** aucun verrou | une décision **déjà prise** d'un conseil `tenu` ne se modifie plus, ni par le service ni par la base ; une décision ne se supprime jamais |
| **BD2** bulletin qui imprime des décisions provisoires | la génération ne lit que les décisions d'un conseil **tenu** ; sinon bulletin sans rubrique du conseil (CB-31) |
| **BD5** `ON DELETE CASCADE` du vœu vers l'avis | `RESTRICT` : supprimer un vœu portant un avis du conseil est refusé (conflit) |

## 2. Décisions prises sans question
1. Le verrou ne porte que sur une décision **déjà prise** (`decided_at`) : la voie historique « tenir puis décider » (dossier ouvert après la tenue) reste possible, le scénario existant `decision_conseil_classe_publiee_notifie_la_famille` en dépend. Le verrou complet avec réouverture motivée vient avec B1 (états du conseil).
2. L'élève d'un dossier peut changer (fusion de deux fiches), pas le conseil.

## 3. Reste du lot B0
BD3 (la famille lit la version publiée figée), BD4 (commande et bouton « tenir » côté EVA), BD6 (décider réservé à la présidence), BD9 (applis mobiles), et les autres défauts BD7 à BD14.
