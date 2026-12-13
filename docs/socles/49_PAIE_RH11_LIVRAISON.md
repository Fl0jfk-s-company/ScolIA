# Socle 49 (paie) — livraison du lot RH11 : référentiels datés et sourcés

Migration 2980 (+1 table RLS : `ent_paie_param_employeur` ; `ent_paie_parametre` est un référentiel de plateforme, sans RLS). Code : `paie_rh11.rs` ; tests : `tests_paie_rh11` (4).

- **Aucune valeur réglementaire dans le code** (R-RH53) : le catalogue ne fixe que les codes, leur unité (centimes, millionièmes, nombre) et leur portée ; une valeur est saisie, datée, sourcée (texte de 5 à 300 caractères, adresse https facultative, R-RH52), puis **validée par une autre personne** que le saisisseur (contrainte en base, casse ignorée).
- **Plateforme** (RHP-280, RHP-281) : paramètres nationaux et de la convention EPNL (3218), dont les minima hiérarchiques par classification (`cle`). Appels système `paie_parametre_saisir`, `_valider`, `_retirer` (console de plateforme à venir, aucune route) ; lecture pour l'établissement par `rh.parametrer`. Aucun nouveau droit : l'équipe paie n'est pas un rôle d'établissement.
- **Employeur** (RHP-282) : taux AT/MP, versement mobilité, effectif, prévoyance, mutuelle ; saisis et validés par deux comptes distincts avec `rh.parametrer`, cloisonnés par établissement.
- **Versions** (R-RH51) : une valeur validée ne se modifie ni ne se supprime (déclencheur). Une nouvelle version ferme la précédente la veille de son début ; une version **rétroactive** (CRH-64) remplace les valeurs qu'elle couvre entièrement (elles restent lisibles par identifiant, état `remplace`) ; une période qui obligerait à scinder une valeur existante est refusée. `rh_versions_referentiels_a` rend les versions en vigueur à une date : ce qu'un bulletin garde pour être rejoué à l'identique.

Écart avec §34.13 : une seule table de plateforme (`ent_paie_parametre`, avec `idcc` et `cle`) tient les paramètres nationaux et les grilles de la convention, au lieu de deux (`ent_paie_ccn_grille`) ; la double validation est portée par des noms de personnes (équipe de plateforme) et par des comptes (employeur). Pas de geste dans le journal RH (les lignes portent saisie et validation), donc aucune garde de rejeu à étendre.

Hors lot : rubriques, formules, profils et moteur (RH12), écrans, importation de paramètres en masse, taux de prévoyance par contrat et par organisme (RH12 à RH19).
