# Socle 41 : internat sur mobile (famille et surveillant)

Une seule appli par plateforme (D-003). Deux modules, Android (`Internat.kt`) et iOS (`Internat.swift`), sans route serveur nouvelle.

- **Internat de mon enfant** (famille, ordre 208) : annoncer une absence en deux gestes (départ : cette nuit, demain soir, après-demain ; durée : 1 à 3 nuits ; puis confirmation), liste des absences avec statut, motif d'un refus, mention d'annonce tardive ou d'opposition (jamais l'identité du titulaire). `POST /internat/absences` avec clé d'idempotence rejouée tant que l'issue est incertaine. Le serveur juge le lien parent-enfant, l'heure limite et la qualité du titulaire.
- **Internat : la nuit** (personnel avec `internat.lire`, ordre 209) : attendu de la nuit (`GET /internat/nuits/{nuit}/attendu`), par chambre et lit, avec le statut ; un élève protégé n'est jamais nommé. Lecture seule : l'appel de la nuit hors ligne est l'écran d'appel existant.

Rien en cache hors ligne. Les sorties, accords, correspondants, vœux de cohabitation et gestes de rentrée restent sur le web (écrans de la PR 579).

Non couvert : appel de la nuit hors ligne chiffré et synchronisation (lot I10), alerte, cas, fiche de nuit, liaison, demandes de sortie depuis le mobile.

Vérifié localement : relecture seule (pas de Gradle ni de Xcode dans l'environnement) ; tests unitaires `InternatTest.kt` et `InternatTests.swift` pour la CI.
