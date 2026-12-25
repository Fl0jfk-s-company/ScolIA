# Socle 5 — lot S12b, écran des sites, bâtiments et salles (livraison)

Écran `/web/structure/salles` (module `ent-web-app/src/modules/structure_lieux/`, client `ent-web-api/src/structure_lieux.rs`, types `ent-types::structure`). Routes `/structure/sites`, `/structure/batiments`, `/structure/salles*` d'`ent-api` inchangées.

## Ce qui est fait
- Sites : liste (code, adresse, UAI, nombre de salles ouvertes), modification (seuls les champs changés partent), fermeture avec date, réouverture. La fermeture est désactivée avec son motif tant qu'une salle est ouverte (le serveur refuse de toute façon).
- Bâtiments : liste par site, ajout, fermeture.
- Salles : liste filtrable par site, avec les salles fermées en option ; création et modification (type, capacité, étage, équipements, accessibilité PMR, réservable) ; fermeture avec date et rappel qu'elle ne se rouvre pas ; salle historique sans site signalée « À rattacher ».
- Import CSV : aperçu sans écriture, rejets listés ligne à ligne, import possible seulement après un aperçu sans rejet du même texte.
- Entrée de menu « Sites et salles » selon `referentiel.gerer` ; lecture par adresse avec `referentiel.lire` ; le serveur reste juge de chaque route.

## Non fait
- Lieux extérieurs (`/structure/lieux`), disponibilités et indisponibilités de salles (`/structure/salles/{id}/disponibilites`, `/indisponibilites`, lots), fermeture exceptionnelle : écrans suivants (S12b suite).
- Création d'un site et rattachement d'une salle historique par la route `rattacher` : la modification de la salle choisit le site.
- Pas de test contre le backend ni navigateur (clavier, 375 px, axe-core).
