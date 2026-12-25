# Socle 14, lot AC7 (partie mobile) — registre des visiteurs sur Android et iOS (2026-12-11)

Conception : `docs/socles/14_ACCUEIL_SURETE.md` (§2 AC7, règles R-AC1 à R-AC5). Base : lots AC0 à AC3 (versés). Le serveur existait ; ce lot ne change aucune règle.

## Livré

### Contrat mobile (socle 11)
- `routes.txt` : 3 routes ajoutées (`GET /accueil/visites/presents`, `POST /accueil/visites`, `POST /accueil/visites/{id}/depart`). Fixtures dorées `accueil_arrivee`, `accueil_presents`, `accueil_depart`, **générées par le banc serveur** (`tests_contrat_mobile.rs` : le secrétariat enregistre une arrivée, relit les présents puis note le départ).
- Banc de parité : lecture `/accueil/visites/presents` pour les neuf personas (même statut et même corps avec et sans l'en-tête de l'appli) ; refus 403 ou 404 codé de l'arrivée, du départ et de la lecture pour le professeur, le parent, l'élève et le personnel d'un autre établissement, et preuve qu'aucun visiteur n'est enregistré sans droit. Les 3 routes figurent dans la liste d'exclusions de `parite_mobile.rs`, avec la raison.
- Les deux cœurs décodent ces fixtures (`ContratMb2Test`, `ContratClesTest`, `ContratMb2Tests`, `ContratClesTests`).

### Applis
- Module **Visiteurs**, proposé au personnel qui a `accueil.visiteurs` à la portée établissement (accueil, secrétariat, vie scolaire, direction). Le droit de relire le registre (`accueil.registre`) n'ouvre pas ce module.
- Cœurs `Visiteurs.kt` / `Visiteurs.swift` : bornes identiques au serveur (nom et prénom 1 à 100, organisme 120, personne ou service visité 1 à 80, badge 20 caractères : lettres, chiffres, espace, tiret, accompagnants 0 à 50), corps (champs facultatifs vides non envoyés), intention d'écriture (clé d'idempotence gardée après un échec incertain), libellés des 9 motifs, heure d'arrivée dans le fuseau de l'appareil.
- Écrans Compose et SwiftUI : nombre de personnes dans l'établissement, liste des présents avec « Départ », formulaire d'arrivée (motif, personne ou service visité, pièce vue oui ou non, accompagnants, badge), **confirmation avant chaque écriture**, section « Départ non enregistré » (visites ouvertes depuis plus de 18 h, à régulariser sur le web).
- Données d'adultes : lecture directe, aucune copie hors ligne ; aucun numéro de pièce d'identité n'est saisi (R-AC2).

## Testé
- Tests purs des deux cœurs (droits d'affichage, bornes, corps, intention, affichage, routes appelées, clé d'idempotence, corps `{}` du départ).
- Banc de contrat serveur (`contrat_mobile_fixtures_dorees`, `contrat_mobile_banc_de_parite`) exécuté sur Postgres 16 local : vert. Cœur Kotlin : `:core:test` vert en mode « cœur seul ».

## Limites
- Les interfaces Compose et SwiftUI ne sont pas compilées dans cet environnement (pas d'accès au dépôt Google Maven, pas de chaîne Swift) ; le cœur Swift n'a pas été exécuté ici : la CI iOS le fera.
- Rien n'est validé sur appareil (TalkBack, VoiceOver, tablette d'accueil).
- Pas de choix de la personne visitée dans l'annuaire du personnel (le service ou le nom se saisit en texte, `service_visite`) ; pas d'heure de départ régularisée, ni de relecture du registre, ni d'export : web.
- Remise d'un élève (AC2) et alerte de mise en sûreté (AC4a) : lots suivants du mobile.

## Portage sur le registre de modules (2026-12-17)
Le brouillon d'origine ajoutait ses routes à `routes.txt`, ses fixtures à `contrat/mobile/` et un cas dans les tables communes (`ContratMb2*`, `ContratCles*`), et modifiait `Capacites` et `Ecrans`. Il est repris sur l'architecture D1-D3 : routes dans `contrat/mobile/routes.d/<module>.txt`, fixtures dans `contrat/mobile/<module>/` (celles produites par le banc serveur de la PR d'origine, conservées telles quelles), un test de contrat **propre au module** (`ContratModule.verifier`, Kotlin et Swift) qui joue chaque fixture avec le vrai client et vérifie la route, déclaration de visibilité dans le fichier du module et une ligne dans `RegistreModules` / `RegistreEcrans`. Les cas ajoutés au banc serveur (`tests_contrat_mobile.rs`, `parite_mobile.rs`) ne sont pas repris : ils ne couvrent que `routes.txt`. Les routes de ce module sont donc vérifiées côté applis (fixtures figées) mais pas rejouées par le serveur ; à rejouer si le DTO serveur change.
