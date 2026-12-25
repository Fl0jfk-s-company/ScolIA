# Socle 29 — accueil de la direction : tuiles de pilotage des modules récents (livraison)

Date : 2026-12-19. Branche de travail : `claude/project-thread-4cdwhi` (vers `ENT`).

## Constat (fait)
L'accueil « Aujourd'hui » de la direction (`ent-db/src/portail.rs`) ne portait, côté pilotage, que les protections à
confirmer et les personnels absents. Aucun des modules récents n'y remontait : comptabilité et achats, paiements,
paie et RH, bourses, examens, post-bac. Le premier degré n'a **pas de module serveur Rust** (aucune table, aucun
service) : il n'a donc pas de tuile ; c'est un manque de module, pas un manque d'agrégation.

## Livré (implémenté, compilé ; tests de la CI à lire)
Huit tuiles, dans `ent-db/src/portail_direction.rs`, composées par le serveur pour les profils direction, comptabilité
et secrétariat. Chacune n'existe que si l'acteur a le **droit d'établissement** du module (D-017) ; sinon elle est
absente, jamais en erreur 403 (DP-06). Comptes seulement, aucun nom, montant individuel ni motif ; lecture seule,
cloisonnée par `TenantTx` et `etablissement_id = $1`.

| Code | Contenu | Droit |
|---|---|---|
| `compta.achats` | demandes d'achat soumises, étape responsable / direction | `achats.valider`, `budget.voter` |
| `compta.factures` | factures bloquées, en litige, en attente du bon à payer | gérer / valider les factures, `budget.voter` |
| `paiements.lots` | lots de virements fournisseurs à valider | `paiements_fournisseurs.valider` |
| `paiements.recouvrement` | relances proposées, prélèvements rejetés sur 30 jours | `facturation.lire` |
| `paie.suivi` | échéances RH dépassées ou à 30 jours, contestations de variables ouvertes | `rh.echeances.lire`, `paie.variables.gerer`, `paie.arreter` |
| `bourses.instruction` | dossiers déposés et en instruction (campagnes non closes) | `bourses.gerer` |
| `examens.suivi` | sessions planifiées pas prêtes, incidents ouverts (tableau EXA-430) | `examens.session.gerer` |
| `postbac.alertes` | alertes de suivi d'apprentissage non traitées (rupture, difficulté) | `apprentissage.livret` |

Le web n'a rien à ajouter : l'accueil affiche toute tuile du serveur (`TuileServeur`), liens compris.

## Non fait (à décider)
- Premier degré : à ajouter avec son module serveur.
- Socle 47 (pilotage PI4) : les ports de calcul des indicateurs par socle ne sont pas codés ; ces tuiles sont des comptes
  d'action directs, pas des indicateurs du catalogue (secret statistique) : elles ne s'y substituent pas.
- Évaluations (V10 pilotage) et alertes précoces (V11) : leurs vues restent sur leurs écrans (droits propres,
  anonymat des comparaisons, revues 21_V10 et 21_V11) ; non remontées sur l'accueil.
- Mobile : non touché dans cette PR.

## Vérifié
- `cargo check -p ent-db` sans avertissement ; clippy `-D warnings` voir la PR.
- Les neuf requêtes ont été exécutées sur un Postgres local migré (682 migrations) : colonnes et états valides.
- Les tests d'accueil sur base (`tests_portail_p1`, dont `les_tuiles_de_pilotage_suivent_le_droit_de_chaque_module`)
  n'ont pas pu être compilés en local (mémoire du conteneur) : **la CI fait foi**.
