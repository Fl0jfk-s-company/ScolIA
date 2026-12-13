# Mobile famille et élève : menus de la cantine (40), sorties et voyages (42), compétences (22)

**Date :** 2026-12-13. **Lot :** MB8/MB10 (écrans famille et élève, `LOTS_MOBILE_ET_ECRANS_A_CONCEVOIR.md` §4), deux modules en lecture seule sur des routes serveur déjà versées. Aucune route, table ni migration neuve.

## Ce qui est livré (Android et iOS, une seule appli par plateforme)

| Module | Route lue | Visible pour | Ordre |
|---|---|---|---|
| Menus de la cantine | `GET /menus-cantine?debut=&fin=` | famille, élève | 201 |
| Sorties et voyages | `GET /voyages/famille` | famille, élève | 202 |
| Compétences (socle 22, positionnements C2) | `GET /competences/eleves/{id}/positionnements` | famille | 203 |

- **Menus** : la semaine du lundi au dimanche, jour par jour (entrée, plat, dessert, remarques), boutons semaine précédente et suivante. Seuls les menus publiés s'affichent (le serveur filtre déjà ; le client aussi). Dates en français calculées sans la langue de l'appareil, jour courant à Paris.
- **Sorties** : une ligne par enfant inscrit (titre, période en heure de Paris, destination, point de rendez-vous, état de la sortie, situation de l'enfant). Les propositions, désistements et retraits ne sont pas rendus par le serveur.
- **Lecture seule** : l'inscription, les autorisations signées et les paiements restent sur le web (D-003). Rien ne passe par le cache hors ligne.
- Le modèle de module est celui d'Examens : une déclaration par module, une ligne alphabétique dans chacun des quatre registres, aucun fichier existant modifié hors registres.

- **Compétences** : positionnements publiés de l'enfant (élément, composante, date, niveau ou situation), du plus récent au plus ancien ; le serveur ne les rend qu'avec le droit de voir les notes. Lecture seule, rien en cache hors ligne.

## Vérification

- Tests de cœur Kotlin (`CantineTest`, `SortiesTest`) et Swift (`CantineTests`, `SortiesTests`) : visibilité par profil, décodage, tri, semaines (dont le passage d'année), heures de Paris, libellés.
- Android : CI `mobile-android` (tests de cœur, tests de l'appli, lint, assemblage). iOS : tests du cœur en CI ; les écrans SwiftUI (`#if os(iOS)`) restent à compiler lors d'une passe Mac.

## Reste

- Menus : allergènes et régimes (non portés par `MenuCantineDto`), réservation des repas et porte-monnaie (PR dédiée au porte-monnaie).
- Sorties : accès au détail, autorisation signée, paiement (web).
