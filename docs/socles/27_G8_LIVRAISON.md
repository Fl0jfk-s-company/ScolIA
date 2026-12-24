# Socle 27 — lot G8 : exécution des lots (livraison)

État : **implémenté, testé en local** (1 test sur base + garde-fous), non validé par Florian, non prêt pilote. Empilé sur G7. **Aucune migration** : les colonnes de résultat de `cons_lot_objet` et les gardes de `cons_lot` (2550) suffisent ; la migration 2551 réservée par la conception reste libre.

| RGP | Contenu | Où |
|---|---|---|
| 267 | Exécuter un lot validé (et visé si exigé) par le port `ExecuteurSortFinal`, **un objet à la fois**, résultat par objet (`detruit`, `anonymise`, `verse`, `refuse` + raison courte) ; reprenable ; un objet **gelé après la validation** est refusé (`gele`) sans appeler l'exécuteur et retourne en intermédiaire | `conservation_execution.rs` |
| 268 (données) | Certificat : nombres par résultat, dates des faits, référence et date du visa, règle appliquée ; aucun nom. Le PDF signé vient du socle 7 | idem |
| 283 | Rejeu après restauration (R-RG22) des objets détruits ou anonymisés après l'instant restauré ; un échec interdit la réouverture | idem |
| 284 | Registre : `cons_lot`, `cons_lot_objet`, `cons_execution` (nature `lot`, `rejeu`) | existant |
| 286 | Contrôle J+1 : combien d'objets exécutés ont encore une donnée chez leur socle (une erreur de l'exécuteur compte comme « subsiste ») | idem |

## Limites
- **Non fait** : anonymisation avec seuil de cinq personnes (RGP-271, R-RG20) — c'est un exécuteur de socle ; purge des fichiers orphelins (RGP-287, socle 7) ; PDF du certificat ; planification de l'exécution et du contrôle J+1 ; aucun socle n'implémente encore `ExecuteurSortFinal`.
- La destruction dans les sauvegardes suit la rétention des sauvegardes (§8.4 point 7) : rien à coder ici.

## Correctifs de revue
- Relu dans la transaction de l'élimination : gel (`gele`), demande ouverte (`demande_ouverte`), retour à l'utilité courante (`rendu`). Une réintégration ou un retour sort l'objet des lots non exécutés (tracé). Deux exécutions concurrentes ne traitent un objet qu'une fois.
