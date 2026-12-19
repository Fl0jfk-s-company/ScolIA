# Socle 38 : écrans web des examens (EX-W1 à EX-W3, EX-W5) — livraison

**État : implémenté et testé en local (modèle et clippy), pas validé par Florian, pas prêt pilote.**

Cette livraison **reprend sur ENT** les deux commits de la PR 517 (écrans EX-W1 à EX-W3, empilés sur des branches qui ne seront jamais versées telles quelles : la PR 516 est fermée) et y ajoute les écrans des lots EX9 à EX11 (EX-W5) et les liens vers les écrans EX14 et EX15, restés sans entrée de menu.

## Écrans repris de la PR 517 (voir `38_EXAMENS_EXW1_LIVRAISON.md`)
Tableau des examens, session, calendrier national, règles et référentiels, organisation d'une épreuve (salles, placement, surveillances, contrôle), « Mes convocations » (famille, élève), « Mes surveillances » (personnel). Menu « Examens ».

## Nouveau : `/web/examens/epreuves/:id/suivi` (personnel, lien depuis la session)
Trois sections, sur les routes d'`ent-api` inchangées (`examens_ex9.rs`, `examens_ex10.rs`, `examens_ex11.rs`).

- **Fraudes présumées (EX9).** Déclaration de faits (salle, candidat placé dans la salle, constat de 10 caractères au moins, pièces, témoin facultatif) ; rapport : le texte n'est **pas envoyé**, l'écran calcule l'empreinte SHA-256 et n'envoie que la référence et l'empreinte ; contresignature ou refus mentionné avec observation ; déclaration de transmission (direction ; une déclaration, jamais une preuve, R-EX22) ; suite décidée par la direction avec motif. **Aucune suite n'est intitulée « sanction »** (test) : la procédure disciplinaire reste un geste humain du socle 13 (R-EX24). Les témoins ne sont lus que dans le dossier (gestion).
- **Oraux (EX10).** Jurys (deux membres distincts au moins), validation ou refus motivé des sujets, passages (créneau unique ou **proposition de planning** sans écriture puis application explicite), tirage de la question (une fois), absence (le passage reste en trace), notes en **versions** avec appréciation, correction motivée après le verrou, verrou de notation posé par la gestion. **Aucune note n'est suggérée** (R-EX27).
- **CCF et chef-d'œuvre (EX11).** Situations avec grille (un critère par ligne « libellé ; maximum »), évaluation par critère (points contrôlés contre le maximum), absence justifiée ou dispense avec motif (décision seulement, aucune pièce médicale), arrêt du procès-verbal (empreinte), signature par un évaluateur, transmission déclarée, habilitations (direction).

## Serveur
Un seul ajout, additif : `SituationVue.criteres` (identifiant, libellé, maximum) dans `ent-db::examens_ex11`, nécessaire à la saisie par critère (le tableau des situations ne donnait pas les identifiants de la grille). Aucune migration, aucune route nouvelle.

## Web
- `ent-web-api/src/examens_speciales.rs` : client et types.
- `ent-web-app/src/modules/examens_speciales/` : `modele.rs` (logique pure, 11 tests) et `mod.rs` (pages).
- Dépendance directe `sha2` (déjà dans le graphe).
- Menu : le tableau des examens renvoie au tableau de bord, au centre d'examen, aux certifications et aux cérémonies (EX14, EX15), jusque-là joignables par adresse seulement.

## Vérifié en local
`cargo fmt`, `cargo clippy -D warnings` (ent-web-app, ent-web-api, toutes cibles), 1233 tests ent-web-app verts, `cargo clippy -D warnings` sur la bibliothèque d'`ent-db` et d'`ent-api`. **Non vérifié ici** : la cible de tests d'`ent-db` (dépasse la mémoire du conteneur), la compilation wasm32 (cible absente), le parcours navigateur : à voir en CI.

## Hors lot
Écran des résultats officiels (EX13, PR 531 non versée), mobile (déclaration d'incident : le module « Surveillance d'examen » existe déjà), choix des évaluateurs parmi les seuls habilités, liste des situations remplaçables (l'identifiant se saisit).

## Contre-revue (indépendante) et correctifs
Corrigés : bouton « Passage tenu » (sans lui aucune note d'oral n'était saisissable), « Absent » marqué définitif et limité aux passages planifiés, état « planifie », bornes alignées sur le serveur (constat 1500, durée 5 à 120, pause 0 à 60, motif de correction 300, grille 20 critères), lecture des signaux avant l'`async`. Restent : l'écran est réservé à la gestion (pas de mode jury ou évaluateur seul), calcul 50/50 du chef-d'œuvre non affiché, rattrapage d'un absent, plusieurs témoins, filtre des candidats par salle.
