# Socle 41 : internat sur mobile, installation de la rentrée et bilan de la semaine (famille)

Suite de `41_INTERNAT_MOBILE_LIVRAISON.md`. Une seule appli par plateforme (D-003) : un module famille de plus, Android
(`InternatInstallation.kt`, cœur et écran) et iOS (`InternatInstallation.swift`, cœur et écran), **sans route serveur nouvelle**.

## Livré
- **Internat : installation et bilan** (famille, ordre 191) :
  - *Installation* : pour chaque enfant interne, les créneaux de la campagne (`GET /internat/installation/famille`), l'état en une
    phrase (réservé, à réserver, fenêtre fermée, complet), **réserver ou déplacer** (`POST /internat/installation/reservations`, le POST
    vaut confirmation, avec boîte de confirmation) et **annuler** (`POST …/{id}/annuler`, confirmation). Clés d'idempotence par intention
    rejouées en cas de doute. Une réservation faite par l'internat est signalée comme telle.
  - *Bilan de la semaine* : bilans publiés par l'internat pour l'enfant choisi (`GET /internat/bilans/famille?eleve_id=`), les plus
    récents d'abord, lignes par nature (nuits, absences, retards, vie à l'internat, sortie à venir). Aucun identifiant de fait de liaison.
- Contrat : `contrat/mobile/routes.d/internat_installation.txt` et 4 fixtures dans `contrat/mobile/internat_installation/`, décodées par
  `InternatInstallationTest` (Kotlin) et `InternatInstallationTests` (Swift).

## Règles
Le serveur juge tout (lien parent-enfant, fenêtre ouverte, places, créneau passé, un seul créneau par enfant). L'appli ne calcule aucune
règle : elle n'affiche une réservation que si elle est `confirmee`, ne propose que les créneaux avec des places et une fenêtre ouverte, et
laisse le serveur refuser le reste. Rien en cache hors ligne.

## Non couvert (reste sur le web)
Vœux de cohabitation et séparations (`/internat/rentree/voeux/famille` demande l'identifiant de l'année de répartition, que l'API famille
ne porte pas : question serveur ouverte, non codée), répartition et acceptation de chambre.

## Vérifié localement
`./gradlew -Pscolia.coreSeulement=true :core:test` : **vert** (404 tests, dont `InternatInstallationTest`, `RegistreModulesTest` et les tests
de profil). L'écran Compose et tout le côté iOS (cœur Swift, SwiftUI) sont écrits sans SDK Android ni chaîne Swift dans cet environnement :
ils sont rejoués par la CI (`mobile-android`, `mobile-ios-coeur`) et la passe Mac.
