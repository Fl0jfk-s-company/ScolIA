# Socle 17 : informations de l'établissement sur mobile (lecture et accusé), livraison

Mobile seulement, sur les routes AN1a de la PR 582 (`GET /publications/fil`, `POST /publications/{id}/lue`). **À verser après la 582.**

## Livré (Android et iOS)
Module « Informations » (ordre 199, tous les profils) : le fil adressé au compte (épinglées d'abord, puis les plus récentes), phrase de synthèse (non lues), détail (nature, importance, date), lecture d'une information en entier, **accusé de lecture** posé à l'ouverture (clé d'idempotence ; un échec ne bloque pas la lecture). Tests : `AnnoncesTest.kt`, `AnnoncesTests.swift`, tests de navigation mis à jour.

## Règles
L'audience est jugée par le serveur (jamais d'identifiant libre). Aucun cache hors ligne. Rédiger, cibler, valider et publier restent sur le web.

## Non vérifié ici
Pas de Gradle ni de Xcode en session : la CI Android et iOS rejoue les tests.
