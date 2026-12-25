# Socle 27 — lot G7 : lots d'élimination (livraison)

État : **implémenté, testé en local** (3 tests sur base + garde-fous), non validé par Florian, non prêt pilote. **Aucune destruction** : l'exécution est le lot G8. Empilé sur G6 (`claude/rgpd-g6a`).

| RGP | Contenu | Où |
|---|---|---|
| 261 | Proposer un lot par catégorie (système ou personne) : règle **validée** seulement (R-RG1), sort destruction, tri ou conservation définitive, objets en intermédiaire dont le sort est échu, **objets gelés exclus** (gels du 27 et de la discipline), un seul lot ouvert par catégorie | `conservation_lots.rs` |
| 262 | Échantillon tiré par graine notée, reproductible ; ouverture **tracée avant d'être servie** (R-RG8) ; fait passer en relecture | idem |
| 263 | Retirer un objet avec motif, avant toute validation ; l'objet retourne en intermédiaire | idem |
| 264 | Valider : droit `conservation.lots.valider` (DPO par rôle D-017), après échantillon ; **deux personnes distinctes** (fiches) pour détruire des dossiers d'élèves (R-RG7) | idem |
| 266 | Saisir la référence, la date et le service du visa ; lot soumis à visa : pas d'exécution sans visa (R-RG6) | idem |
| 269, 270 | Annuler un lot non exécuté (objets rendus), simuler sans écrire | idem |
| garde G8 | `conservation_lot_executable` ; en base, un trigger refuse tout passage en exécution sans validations suffisantes ni visa, et la suppression d'un lot ; journal des lots en ajout seul | migration 2550 |
| 265 (données) | `conservation_bordereau` : catégorie, source, règle, volumes, dates, **sans nom** | idem |

Droits : `conservation.lots.proposer` et `conservation.visa.saisir` à la direction ; `conservation.lots.valider` à personne par défaut.

## Limites
- **Bordereau PDF et tableur** (RGP-265) non générés : le modèle dépend du service d'archives de l'établissement (point ouvert NX27-02). Les données sont prêtes.
- **Pièce du visa** : `piece_document_id` est un identifiant libre, sans lien vérifié avec le socle 7.
- **Passkeys** : la double validation compare les fiches et les comptes, pas encore les `credential_id` (R-RG7 parle aussi de passkeys) ; à ajouter quand la session expose le credential.
- **Fenêtres de juillet et janvier** (S-544) et notification `conservation.lot_a_relire` : la tâche qui appelle `conservation_proposer_lot_systeme` n'est pas planifiée.
- **Élève revenu** et « donnée référencée par une archive définitive » : la première exclusion passe par la réintégration (échéance remise à zéro) ; la seconde attend G12.
- Migration **2550** posée en fin de tableau (règle 38) bien que hors de l'ordre numérique.

## Correctifs de revue
- Une **demande de droit ouverte** (sujet principal ou secondaire) exclut l'objet de la simulation et de la proposition, sans attendre la synchronisation des gels. La **pièce du visa** est exigée (R-RG6).
- **Non fait** : un gel posé sur un élève ne s'étend pas à ses autres objets (dossier, facture…) : `cons_echeance` ne porte aucun lien vers l'élève.
- Un objet **rendu à l'utilité courante** pendant que son lot était validé sort du circuit (`exclu`) : il ne revient dans un lot qu'après un nouveau fait. Une demande de droit ouverte bloque aussi la **suppression de l'établissement** (G10).

## Préalables au branchement d'un exécuteur ou d'une route
> **G12 (2026-12-24)** : les quatre points sont traités (`27_G12_LIVRAISON.md` §4). La destruction par lots reste débranchée.

1. **Exécuteur** : il est appelé pendant qu'une transaction tient `cons_intermediaire` et `cons_lot_objet`. Il ne touche jamais aux tables `cons_*` et reçoit un délai maximal (à poser par l'appelant).
2. **Retour d'un élève** : la réinscription ordinaire (socles 2 et 5) doit appeler `conservation_reintegrer` ; sans cela, un élève revenu reste destructible.
3. **Retour après destruction** : `conservation_reintegrer` doit refuser, ou avertir que le dossier n'existe plus.
4. **Autres objets de l'élève** : le retour, comme le gel, ne porte que sur l'objet « élève ». Il faut un lien des objets (dossier, facture…) vers l'élève.
