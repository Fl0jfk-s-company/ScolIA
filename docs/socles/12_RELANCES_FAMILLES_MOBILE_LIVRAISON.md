# Socle 12, lot AS5 : « Familles à relancer » sur mobile (Android et iOS)

**Aucune migration, aucune route serveur nouvelle.** Routes consommées : `GET /assiduite/relances/sans-reponse`, `POST /assiduite/contacts` (droit `assiduite.suivre`, établissement), et la fiche allégée `GET /eleves/{id}` pour le nom.

## Livré (implémenté, tests écrits ; **non compilé ni exécuté ici**)
* Module « Familles à relancer » (ordre 237) : absences restées sans réponse (période, dernière étape, courrier en cours), les plus anciennes d'abord ; **tracer un contact** avec la famille (téléphone, SMS, courriel, rencontre, courrier ; issue : jointe, message laissé, ne répond pas, numéro faux, envoyé, rencontre faite) et une note interne que ni la famille ni le professeur ne voient (R-AS22).
* Sans droit sur la fiche d'un élève, la ligne s'affiche « Élève » (ni erreur ni fuite). Aucun cache hors ligne ; le geste rejoué ne trace pas deux fois sur Android (clé d'idempotence).
* Fichiers : `RelancesFamilles.kt` (core et app), `RelancesFamilles.swift` (core et UI), tests `RelancesFamillesTest.kt` et `RelancesFamillesTests.swift`, contrat `contrat/mobile/routes.d/relances_familles.txt`.

## Limites
* Un appel à la fiche par épisode (la file est courte par construction : J+5 et J+8). Une route qui rendrait le nom avec l'épisode éviterait ces appels.
* Courriers (préparation, validation, poste), numéros faux et historique des contacts restent sur le web (D-003). Premier verdict : CI mobile.
