# Socle 49 (paie) — livraison du lot RH12b : calcul du mois, bulletins enregistrés, validation

S'appuie sur RH12 (moteur pur, `ent-paie`) et RH11 (référentiels datés, double validation). Ajoute la **persistance** et le **service** : rien de nouveau dans le moteur.

## Ce qui est livré
- **Migration 2996** (fin de `migrate.rs`) : `ent_paie_profil` (population et classification d'un contrat, datées, sans chevauchement), `ent_paie_calcul` (un calcul vivant par employeur et par mois ; états `calcule` → `valide` ou `annule` seulement, garde en base ; le validateur n'est jamais celui qui a lancé), `ent_paie_bulletin`, `_ligne`, `_variable`, `_reference` (**ajout seul**), `ent_paie_cumul`. Colonnes typées, aucun JSON. RLS posée sur les 7 tables.
- **Droits** : `paie.calculer` (profils, pré-contrôle, simulation, calcul, annulation) et `paie.valider` ; aucun profil historique ne les détient (D-017). Lecture d'un calcul et rejeu : `paie.bulletins.lire`.
- **Service** (`paie_rh12.rs`) : affecter un profil (contrat signé, ferme le profil en cours la veille) ; pré-contrôle (salariés au dossier incomplet, valeurs de référentiel absentes) ; simulation sans écriture ; calcul du mois **tout ou rien** (refusé si le mois précédent est calculé mais pas validé) ; validation (autre personne, aucune anomalie bloquante, chaque bulletin **rejoué** à l'identique avec les versions de référentiel conservées, cumuls vérifiés puis mis à jour) ; annulation motivée d'un calcul non validé ; lecture ; rejeu.
- **Référentiel à date** : valeurs valides à la fin du mois, version de chaque valeur lue conservée par bulletin ; une nouvelle version publiée plus tard ne change pas le rejeu d'un bulletin déjà enregistré (testé).
- **Entrées du contrat** : durée, quotité (avenant signé), rémunération à la date, prorata de présence au jour près, heures mensuelles ; variables du mois fournies par l'appelant (RH4 les produira).

## Tests
`tests_paie_rh12` : `profil_regles`, `calcul_validation_cumuls` (pré-contrôle, simulation identique au calcul, prorata d'entrée en cours de mois, un seul calcul vivant, validation par une autre personne, cumuls, intangibilité par déclencheur, chaînage octobre → novembre, rejeu après nouvelle version du référentiel), `anomalie_bloquante` (validation refusée, annulation motivée, recalcul). Compteurs relus : `Action::TOUTES` 381, `tests_rls.rs` +7, registre +7.

## Limites assumées
- Les valeurs de référentiel des tests sont des **valeurs d'essai** ; le critère « jeu de référence validé par un expert paie » (K-RH10, Q-RH5) n'est **pas atteint**.
- Les messages de refus sont statiques : le détail (qui, quel paramètre) passe par `paie_precontrole_a`.
- Hors lot : routes HTTP et écrans, journalisation de lecture des bulletins et PDF (RH16), levée motivée d'une anomalie (RHP-287), variables (RH4), DSN (RH17), paiements (RH19).
