# Socle 26, mobile famille : bourses et aides (livraison)

**Android** (`core/Bourses.kt`, `app/ecrans/Bourses.kt`) et **iOS** (`ScolIACore/Bourses.swift`, `ScolIAUI/Bourses.swift`) : module « Bourses » de la famille, lecture seule. Il lit `GET /moi/bourses` (décision, échelon, montant annuel, trois versements, motif codé d'un refus) et `GET /moi/aides` (primes et aides locales dont le règlement est publié, PR des lots B6 et B7). Montants en centimes entiers, affichés sans flottant. Le serveur décide qui voit quoi ; rien ne passe par le cache hors ligne. Aucune route serveur ajoutée.

**Vérifié** : tests du cœur Kotlin (`gradle -Pscolia.coreSeulement=true :core:test`, tous verts). **Non vérifié ici** : compilation de l'écran Compose (pas de SDK Android) et de tout le code Swift (pas de Xcode) : à confirmer par la CI mobile.

**Pas fait** : saisie, recours et dépôt de dossier par la famille (restent sur le web, Q2 de la conception) ; pastille d'attente ; entrée élève majeur.
