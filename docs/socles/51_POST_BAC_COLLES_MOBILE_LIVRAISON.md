# Socle 51, lot PBA4 : « Mes colles » sur mobile (Android et iOS)

**Aucune migration.** Un petit ajout serveur : `GET /postbac/cpge/colles` rend aussi `matiere_libelle` (jointure sur `ent_matiere`, `ColleJourVue`). L'appli consomme sinon les routes PBA4 déjà sur ENT (`GET /postbac/cpge/colles`, `.../colles/{id}/membres`, `GET|POST .../colles/{id}/notes`).

## Livré (implémenté ; tests écrits ; **non compilé ni exécuté ici**)
* Module « Mes colles » (ordre 243), pour le personnel qui a le droit `cpge.colles` (colleur) ou `postbac.cpge` (coordination) à la portée de l'établissement. Le serveur filtre : un colleur ne voit que ses colles, la coordination toutes.
* Colles du jour dans l'ordre de la journée ; pour une colle, les élèves du trinôme, leur note courante (dernière version), la saisie d'une note sur 20 (virgule ou point) ou « absent », et une appréciation facultative.
* Aucun cache hors ligne : une coupure le dit. Sur Android, le geste rejoué ne crée pas deux versions (clé d'idempotence) ; sur iOS, comme pour la surveillance d'examen, aucune clé n'est envoyée dans ce lot.
* Fichiers : `android/core/.../ColleCpge.kt`, `android/app/.../ecrans/ColleCpge.kt`, `ios/Sources/ScolIACore/ColleCpge.swift`, `ios/Sources/ScolIAUI/ColleCpge.swift`, tests `ColleCpgeTest.kt` et `ColleCpgeTests.swift`, contrat `contrat/mobile/routes.d/colles.txt`. L'empreinte `espaces_fnv.txt` ne doit pas changer (module neuf), à confirmer par la CI.

## Limites (recommandations, non faites)
* La route ne rend toujours pas le nom des élèves du trinôme avant d'ouvrir la colle (ils viennent de `/membres`).
* Le report d'une colle, le colloscope et les heures de colle restent sur le web (D-003).
* Premier verdict : CI `mobile-android` et `mobile-ios-coeur`.
