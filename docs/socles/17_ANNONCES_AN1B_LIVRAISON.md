# Socle 17, lot AN1b : écrans Leptos des publications (livraison)

**Date :** 2026-12-06. **Conception :** `docs/socles/17_ANNONCES.md` (§29 lot AN1). **Statut :** implémenté, compilé (SSR et wasm), Clippy `-D warnings` propre, tests de modèle natifs verts ; **non testé dans un navigateur, ni contre le backend, ni avec un lecteur d'écran** ; pas prêt pilote. **Empilé sur AN2a** (PR 357).

## Ce que le lot apporte

- **`/web/publications`** (droit `annonces.publier`, quelle que soit la portée) : composer, voir les destinataires (aperçu chiffré), publier après confirmation, **soumettre à validation**, **programmer** (jour et heure de Paris), annuler la programmation, modifier le texte d'un brouillon ou d'une publication renvoyée, **épingler**, régler la **période d'affichage**, **corriger** (forme ou fond, motif), **historique** (versions et journal), retirer ou abandonner (motif obligatoire).
- **Second regard** : section « À valider » (autres auteurs, portée établissement ; absente sans bruit pour les autres). Le valideur lit le texte et l'aperçu, puis **valide** (empreinte de l'aperçu vu) ou **renvoie** avec un commentaire obligatoire. L'auteur voit le commentaire sur la ligne renvoyée.
- **`/web/informations`** (familles, élèves) : fil avec étiquettes « Important », « Épinglée », « Corrigée », lecture marquée.
- Les actions proposées dépendent de l'état (`actions_auteur`, testé) ; le serveur revérifie droit, portée et état et son refus est traduit à l'écran. Une publication validée ne propose pas « Corriger » (elle se retire et se republie).
- Une programmée dont les destinataires ont changé le dit et propose de confirmer un nouvel aperçu (reconfirmation).

## Changements hors écran (additifs)

`PublicationVue` (ent-db) et `PublicationDto` (ent-types) gagnent : `programmee_le`, `reconfirmation_requise`, `renvoi_commentaire`, `epinglee_jusqu_au`, `affichage_jusqu_au`, `validee`. Aucune migration (colonnes de 2342/2343). Le DTO du fil gagne `version` et `epinglee`.

## Limites assumées

- Heures de programmation en **heure de Paris** (`paris_vers_utc`), comme les écrans plus anciens ; l'heure propre à l'établissement viendra avec un champ serveur.
- Bornes (5 minutes à un an, épingle 30 jours, affichage 2 ans) recopiées de `domain-eleve::publication` pour un message immédiat ; le serveur juge.
- Hors lot : valider avec modification, délégation, critères avancés, reprise de l'ancien module (AN1c), choix d'élèves, tests contre le vrai backend et parcours navigateur (à faire avant « prêt pilote »).

## Tests

`modules/publications/modele.rs` : 15 tests (actions par état, correction interdite après validation, reconfirmation, renvoi, programmation en heure de Paris hiver/été, bornes d'épingle et d'affichage, correction, étiquettes du fil, libellés d'actes).
