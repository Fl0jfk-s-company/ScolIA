# Socle 14, lot AC1 « avis à la personne visitée et export du registre » : livraison

**Date :** 2026-12-05. **Empilé sur AC0 (PR 287).** **Statut :** implémenté ; 2 tests de base exécutés en local (Postgres 16) ; ni validé, ni prêt pilote. **Migration :** aucune. Frontend non touché.

* **R-AC7 Avis d'arrivée** : consommateur `ac1.accueil_avis` sur `accueil.visite_arrivee`. La personne visitée reçoit un avis push au texte fixe selon le motif, **sans nom de visiteur**. Rien n'est envoyé pour une visite d'un service sans personne, ni pour une visite déjà repartie, ni pour un événement de plus de 2 h. Rejouable (clé unique par événement).
* **R-AC8 Export CSV** : `GET /accueil/visites/csv?du=&au=`, droit `accueil.registre`, 31 jours, lecture journalisée, formules de tableur neutralisées, heures en UTC, `Cache-Control: no-store`.

Tests `tests_accueil_ac1` : avis (texte sans nom, service et départ précoce sans avis, rejeu sans doublon) ; CSV (droit refusé à l'accueil, formule neutralisée, guillemets doublés, journal). Le test de séparation des routes inclut la nouvelle route. Compteurs : aucune table, aucun droit nouveau, consommateur +1.

**Reste (AC2 et suivants)** : remise d'un élève, régimes de sortie, PPMS, écrans.
