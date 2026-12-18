# Socle 49 (paie) — livraison du lot RH2b : essai, fins de contrat, échéances

Migration 2985. Renouvellement de l'essai (une fois, avant le terme), fin de contrat (`termine` à l'arrivée du terme d'un CDD, `rompu` sinon, motif fermé, rémunération close à la date de fin), échéances à surveiller (essai à 15 jours, terme de CDD à 30 jours, `rh.echeances.lire`).

Durcissements de RH2a issus de sa contre-revue : le signataire n'est jamais le préparateur (contrat et avenant), dates de signature bornées (ni futures, ni antérieures de plus d'un an au début), rémunération bornée par le terme, suppression d'un contrat ou avenant signé interdite, avenant de durée appliqué au terme à sa signature (seul chemin que le déclencheur accepte).

Tests : `tests_paie_rh2` (7). Hors lot : requalification (CRH-08), titres de séjour, registre unique, modèles de rupture (juriste, Q-RH5).

## Corrections de contre-revue (fil 60)

- **Préavis** : une fin à venir est *annoncée* (`fin_annoncee`), le contrat reste en cours jusqu'à `fin_le` ; un nouveau contrat peut suivre (l'exclusion de chevauchement s'arrête à la fin annoncée) ; `rh_actualiser_contrats_a` constate les fins échues. Une fin antidatée de plus de 31 jours est refusée.
- **Avenant de durée** : appliqué à sa date d'effet (à la signature si elle est échue, sinon à l'actualisation), une seule fois (`applique_le`).
- **Rémunérations** : close à la fin, celles qui commenceraient après sont retirées.
- Mineurs renvoyés à RH3 : CDD imprécis terminable, renouvellement d'essai avant la fin initiale et verrouillé, essai au-delà du terme.

## Points de droit du travail à valider avec un juriste (Q-RH5), non tranchés par le code

Durées maximales de l'essai et de son renouvellement selon le type de contrat et la convention EPNL ; délais de préavis selon le motif de rupture ; conditions du CDD à terme imprécis (remplacement, objet défini) et délais de carence entre CDD ; seuils de requalification ; mentions obligatoires du contrat écrit ; règle de l'antidatage d'une fin de contrat.

## Rejeu des migrations (correctif)

Le test de rejeu (`la_reprise_est_rejouable…`) rejoue toutes les migrations sur une base déjà peuplée : une contrainte `CHECK` recréée avec une liste plus étroite que les lignes existantes échoue (`ent_rh_journal_action_check`, recréée par 2982, 2984 et 2985). Les migrations ne sont **pas** modifiées (règle 25, contrôle d'empreinte) : trois gardes de rejeu sont ajoutées à `GARDES_DE_REJEU` (`migrate.rs`), qui retirent juste avant chaque fichier les lignes de test portant un geste plus récent que la liste de ce fichier (journal en ajout seul : déclencheur suspendu le temps du DELETE). **Règle pour les lots suivants** : un lot qui élargit la liste des gestes du journal RH ajoute sa garde et met à jour celles de ses prédécesseurs.
