# Socle 12 : « Appels du jour » sur mobile (Android et iOS)

**Aucune migration, aucune route serveur nouvelle.** Routes consommées : `GET /vs/verification-appels`, `POST /vs/appels/relancer` (droit `appel.verifier`, établissement).

## Livré (implémenté, tests écrits ; **non compilé ni exécuté ici**)
* Module « Appels du jour » (ordre 236) pour le personnel qui a `appel.verifier` : séances sans appel complet (non fait ou non clos, depuis combien de minutes, nombre de relances), incohérences de présence (absent puis présent, présent malgré une déclaration), résumé.
* **Relancer le professeur** : après une confirmation explicite (le message part à un tiers), une seule fois par geste (clé d'idempotence Android ; le serveur compte les relances).
* Aucun cache hors ligne. Fichiers : `VerificationAppels.kt` (core et app), `VerificationAppels.swift` (core et UI), tests `VerificationAppelsTest.kt` et `VerificationAppelsTests.swift`, contrat `contrat/mobile/routes.d/verification_appels.txt`.

## Hors du lot (reste sur le web, D-003)
Tableau du jour, déclaration d'absence à l'accueil (saisie longue avec déclarant et pièce), décompte, règle d'assiduité, signalements, registre des effacements. Premier verdict : CI `mobile-android` et `mobile-ios-coeur`.
