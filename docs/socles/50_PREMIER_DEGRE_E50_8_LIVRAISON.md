# Socle 50, lot E50-8 : premier degré sur mobile et écran web « Équipe de classe » (livraison)

**Date :** 2026-12-19. **Branche :** `claude/project-thread-np13v6` (basée sur la PR 667). **Conception :** `docs/socles/50_PREMIER_DEGRE.md` §3 (E50-7, E50-8). Aucune migration, aucune route serveur ajoutée.

## Ce qui change
| Élément | Livré |
|---|---|
| Android `core` | `Ecole.kt` : modèles des routes `/ecoles/*` et du référentiel (classes, élèves), logique d'écran pure (classes du premier degré, demi-journée par défaut, « Tous présents », lignes à envoyer, résumé, validation du cahier et du livret, tri de l'équipe), appels du client. Module `ECOLE` (« École », ordre 191), visible du personnel qui enseigne ou qui détient `appel.faire_tout` ou `cahier.viser`. |
| Android `app` | `ecrans/Ecole.kt` : un écran, quatre sections (**Appel** par demi-journée avec clôture confirmée et réouverture motivée, **Cahier journal** avec navigation de jour, saisie, visa, **Livret** par élève et période, **Équipe** en lecture). |
| iOS | Miroir exact : `ScolIACore/Ecole.swift` et `ScolIAUI/Ecole.swift` (module `ecole`, ordre 191, SwiftUI). |
| Contrat mobile | `contrat/mobile/routes.d/ecole.txt` (16 routes, dont `GET /referentiel/mes-classes` et `/referentiel/classes/{id}` pour les noms). |
| Web | Écran **Équipe de classe** (`/web/equipe-ecole`, menu « Équipe de classe » pour qui a des classes) : équipe avec noms (annuaire du personnel), état « en poste », **affectation avec sélecteur de personnel** (comptes de connexion de l'annuaire, hors agents partis ou à identité restreinte) et **annulation**, ces deux gestes proposés à qui gère le référentiel (le serveur reste juge). `ent-types::ecole` : `MembreEquipeClasseDto`, `MembreEquipeSaisiDto` ; client `equipe_classe_ecole`, `affecter_equipe_ecole`, `annuler_equipe_ecole`. |

## Choix par défaut, à relire
1. **Un seul module « École »** à quatre sections plutôt que quatre entrées de menu : la barre mobile reste lisible pour un enseignant du second degré. Conséquence : un professeur de collège voit aussi « École » ; l'écran ne liste que les classes dont le niveau est PS à CM2 (toutes si aucune n'est reconnue), et le serveur refuse l'appel d'une classe qui n'est pas d'une école.
2. L'ouverture de l'écran d'appel ouvre (ou retrouve) la séance de la demi-journée, comme le web (idempotent côté serveur).
3. Les noms de l'équipe ne sont pas affichés sur mobile (le serveur ne rend que l'identifiant du compte) : fonction, dates et mention « vous ». L'affectation reste sur le web.
4. Visa et réouverture du cahier journal et du livret : proposés dans l'appli, le serveur refuse hors direction (403 affiché). Réouverture d'un livret : web.
5. Les écritures portent une clé d'idempotence conservée tant que l'issue est incertaine (coupure réseau) : un nouvel essai rejoue au lieu d'exécuter deux fois.

## Vérification
- Android `:core:test` (Kotlin) : voir PR ; `EcoleTest` 18 réussis. `:app` (Compose) : **non compilé ici** (plugin Android indisponible dans le conteneur) : CI `mobile-android`.
- iOS : **non compilé ici** (pas de chaîne Swift) : CI `mobile-ios-coeur` pour le cœur ; l'interface SwiftUI relève de la passe Mac (`docs/MOBILE.md` §11).
- Web : `cargo test -p ent-web-app --lib` (navigation et `modele_equipe`), `cargo clippy -p ent-web-app -p ent-web-api --lib --tests -D warnings` et `cargo fmt --check` propres. Build wasm et tests d'intégration : CI.
- Pas de fixtures dorées `contrat/mobile/ecole/` : elles sont produites par le banc serveur contre une base ; à ajouter avec la CI d'intégration. Les cœurs testent le décodage sur des réponses écrites d'après les structures serveur.

## Reste du socle 50 côté mobile
Mot aux familles et photo de classe (E50-8, conception), déclaration d'absence à l'avance par la famille, vue famille de l'appel et du livret : lots suivants (aucune route familiale n'existe encore).

## Mise à jour après le versement de la PR 667

La réouverture d'un appel propose les quatre motifs codés du serveur et n'est montrée qu'au personnel non
professeur. Le visa du livret suit le serveur : un cycle complet suffit pour une classe à deux cycles. Le module
« École » passe à l'ordre d'affichage 212 (191 est pris par « Mon colloscope »).

## Corrections après relecture (2026-12-25)

- **Élève sorti** : l'appel ne l'attend plus (même règle que la liste de la classe) ; côté applis, un attendu sans nom
  garde sa ligne.
- **Visa du livret** : « Viser » n'envoie que le visa et demande d'abord d'enregistrer les changements en cours ;
  « Enregistrer » n'envoie que ce qui a changé.
- **Coupure réseau** : le message dit de réessayer sans quitter l'écran.
- Le niveau TPS compte comme premier degré.

Restent ouverts : « École » est proposé à un professeur du second degré ; les boutons « Viser » et « Rouvrir » sont
montrés aux professeurs (refusés par le serveur) ; la saisie d'appel non envoyée reste en mémoire seulement.
