# Socle 38 — écrans web EX-W1 (calendrier, sessions, règles)

Empilé sur la PR 516 (EX9 à EX11), elle-même sur 365, 356 et 277. Aucune migration, aucune route serveur ajoutée.

## Livré
- `ent-types::examens` : DTO partagés (EX1, EX2). Parité serveur/web testée sans base : `ent-db/src/tests_examens_web_parite.rs` (JSON relu dans les deux sens, listes fermées identiques).
- `ent-web-api::examens` : client des routes `/examens/mesures`, `calendrier`, `regles`, `certifications`, `sessions`, `epreuves`, `candidats`.
- Module web `modules/examens/` : tableau `/web/examens` (tuiles, sessions, prochaines échéances, création), session `/web/examens/sessions/:id` (épreuves, public, candidats, exemption, planification, duplication, annulation), calendrier national `/web/examens/calendrier` (ajout, correction qui remplace, retrait, source obligatoire), règles et référentiels `/web/examens/reglages` (règles à version lue, mesures, certifications, archivage).
- Entrée de menu « Examens » pour qui a `examens.session_gerer` ou `examens.parametrer` (moteur de droits).

## Choix d'écran
- Le serveur décide : droits, états, versions, dates. L'écran masque les boutons d'écriture sans droit du moteur, dit ce qui reste à régler avant de planifier, et traduit les refus.
- Jour et heure d'une épreuve saisis en heure de Paris, envoyés en UTC (aller-retour testé, hiver et été).
- Annulation et exemption : motif obligatoire dans une boîte à motif, jamais d'action en un clic.
- Aucun lien vers un écran qui n'existe pas encore.

## Limites connues
- Le public par groupe n'est pas proposé (niveau, classe et élève seulement) ; un groupe déjà ajouté s'affiche « Un groupe ».
- La matière d'une épreuve n'est pas liée au référentiel (intitulé libre).
- Pas de parcours navigateur (Playwright, axe-core) dans ce lot.

## Suite (EX-W2 à EX-W6)
Convocations et placement (EX3), surveillances (EX4), aménagements (EX5), jour J et sujets (EX6, EX7), copies (EX8), puis fraude, oraux, CCF, résultats et cérémonie.

## Lot 2 (même PR) : organisation des épreuves, convocations, surveillances
- `/web/examens/epreuves/:id` : salles (capacité d'examen, responsable, retrait), placement (proposition sans écriture, application, déplacement à la main qui verrouille, libération), surveillances (affectation, retrait, répartition équitable prévisualisée puis appliquée), contrôle du plan (« prêt » seulement sans aucun problème listé).
- `/web/examens/mes-convocations` (élève et responsables : jour, heure, salle, table, matériel, aménagements, mention « modifiée ») et `/web/examens/mes-surveillances` (personnel : salle, créneau, rôle, jamais les candidats). Entrées de menu ajoutées au profil (listes de test mises à jour).
- Les noms de personnes viennent de l'annuaire du personnel ; sans droit sur l'annuaire, l'écran le dit et les sélecteurs restent vides.
- Hors lot : indisponibilités (client prêt, écran à venir), voisins séparés (client non écrit), aménagements EX5.
