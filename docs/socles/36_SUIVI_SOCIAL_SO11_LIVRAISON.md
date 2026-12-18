# Socle 36 (suivi social), lot SO11 — conservation : livraison

**Date :** 2026-12-13. **Branche :** `claude/project-thread-2qenw1-so36-so2`. **Migration :** **2729**, en fin de `migrate.rs` (règle 38).

## Livré
* **Durées de conservation** (§18) : proposées par la conception (préoccupation sans suite 12 mois après l'orientation, demande d'élève 12 mois après la clôture, rendez-vous soldé 12 mois, journal des accès 36 mois) ; l'établissement peut les fixer (1 à 240 mois). **Ce sont des propositions à valider par le DPO et un juriste.**
* **Échéances** (SOC-242) : le serveur liste les objets échus ; **rien ne se détruit seul**. Un humain (droit `suivi.conservation.gerer`, sans rôle par défaut) détruit objet par objet ; l'objet doit être échu à l'instant de l'appel. Le journal des accès se détruit par période.
* **Journal des destructions** : catégorie, identifiant, échéance, auteur, date ; **aucun contenu**, ajout seul, hors rétention.
* **Rejeu après restauration** (SOC-243, CSOC-24) : `conservation_rejouer(etab)` (worker) détruit de nouveau tout objet du journal revenu avec une sauvegarde.
* **Garde** : les tables du socle 36 restent en ajout seul ; seule une suppression dans une transaction ayant posé `ent.sui_destruction = 'on'` passe (vérifié en SQL : refusée sans, acceptée avec ; mise à jour et TRUNCATE toujours interdits).
* Routes `/suivi/conservation/{durees,echeances,destruction,journal}` ; écran web `/web/suivi/conservation` (sans entrée de menu).

## Vérifié, non vérifié
Vérifié : clippy `-D warnings`, tests `migrat`, `registre_donnees`, `ent-auth`, 6 tests web du module, migration rejouée deux fois, garde de suppression en SQL réel, `cargo fmt` du frontend. Non vérifié localement : le scénario labo (`tests_suivi_so11.rs`) ; l'enchaînement complet « échu puis détruit » exige de vieillir des lignes en ajout seul, à faire en CI du cluster.

## Hors du lot (décisions en attente)
Copies d'IP et de signalement (majorité + 1 an, sauf procédure judiciaire connue), dossiers de niveaux 1 et 2, réquisition judiciaire (SOC-244), export particulier (SOC-253), fuite et lecture massive (SOC-245, SOC-246), statistiques (SOC-247).
