# Socle 29 : « À faire » sur mobile (tous profils, files du personnel), livraison

Écran transversal des lots MB6 (professeur), MB10 (élève) et MB11 (vie scolaire et personnels) de `LOTS_MOBILE_ET_ECRANS_A_CONCEVOIR.md`. Aucun changement serveur : routes P2 à P4 existantes.

## Livré (Android et iOS)
- Module « À faire » (ordre 196, tous les profils) : `GET /afaire` (tri, titres neutres et droits décidés par le serveur), phrase de synthèse, détail (priorité, enfant, échéance, nouveau).
- Action en **deux gestes** : `POST /afaire/{id}/apercu` puis confirmation explicite `POST /afaire/{id}/executer` (clé d'idempotence ; choix fermés obligatoires avant de confirmer). Une tâche qui n'est qu'un lien est nommée, à ouvrir sur le web.
- Personnel : « Mes files » (`GET /afaire/files`), contenu d'une file, **prendre en charge** et **relâcher** (`/prendre`, `/relacher`, réponses 204 ; la seconde prise reçoit 409, message du serveur affiché).
- Tests : `AFaireTest.kt`, `AFaireTests.swift` ; tests de navigation mis à jour (le module s'insère avant « Mes notifications »).

## Règles
Aucun cache hors ligne ; jamais d'action sans aperçu ; la réattribution, la supervision et les orphelines restent sur le web.

## Non vérifié ici
Pas de Gradle ni de Xcode en session : la CI Android et iOS rejoue les tests.
