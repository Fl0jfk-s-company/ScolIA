# Socles 41 et 42 : vœux de cohabitation et autorisations de sortie sur mobile (famille)

Suite de `41_INTERNAT_INSTALLATION_MOBILE_LIVRAISON.md` (PR 716) et du parcours « engagement des familles » des voyages (PR 712 et 718).
Une seule appli par plateforme (D-003) : deux modules famille de plus, Android et iOS (cœur et écran), et **une route serveur**.
La branche est empilée sur les PR 716 et 718 (qui contient la 712) ; elle ne se verse qu'après elles.

## Livré
- **Serveur : `GET /internat/rentree/voeux/famille/annees`** (`ent-api/src/internat_rentree.rs`, `ent-db::voeux_annees_famille_a`,
  `VoeuxAnneeFamilleDto`). Le trou : `GET`/`PUT /internat/rentree/voeux/famille` exigent l'identifiant de l'année de répartition,
  que l'API famille ne donnait pas. La route rend, pour chaque enfant interne du compte (titulaire) ou pour l'élève lui-même, les
  années non terminées ni clôturées où il est hébergé à la rentrée : `annee_id`, `libelle`, `rentree`, `eleve_id`, `prenom`. Mêmes
  garde-fous que la saisie (`exiger_famille_voeux`) : un enfant que le compte ne peut pas représenter n'apparaît pas, le personnel
  reçoit 403, aucune donnée d'un autre élève. Test d'intégration `annees_de_voeux_de_la_famille_par_enfant_interne` et ligne dans
  le test d'authentification des routes (`tests_internat.rs`).
- **Internat : vœux de cohabitation** (famille, ordre 176 ; `InternatVoeux.kt` / `.swift`) : par enfant et par année, les camarades
  proposés par le serveur (prénom et nom seulement), choix actuels, ajout, retrait, ordre de préférence (trois au plus), enregistrement
  avec confirmation (`PUT`, clé d'idempotence par intention). L'appli ne reprend jamais un identifiant que le serveur n'a pas proposé.
- **Sorties : autorisations** (famille, ordre 177 ; `SortiesAutorisation.kt` / `.swift`) : invitations des enfants du compte
  (`GET /voyages-engagements`, à signer d'abord), détail de la sortie (ouvre l'invitation, tracée par le serveur, puis lignes de
  `GET /voyages/famille/{id}`), **J'accepte / Je refuse** (`POST …/signer`, confirmation, décision unique) et **opposition** au
  désaccord avec l'autre responsable (`POST …/opposition`, 204, la direction tranche). L'appli ne montre jamais la position de l'autre
  responsable (le serveur ne la dit pas).
- Contrat : `routes.d/internat_voeux.txt`, `routes.d/sorties_autorisation.txt`, fixtures `internat_voeux/` (3) et
  `sorties_autorisation/` (4), décodées par `InternatVoeuxTest`, `SortiesAutorisationTest` (Kotlin) et leurs miroirs Swift. Les fixtures
  sont écrites à la main d'après les DTO (pas produites par un banc serveur) : à régénérer si le banc de contrat les couvre un jour.

## Règles
Le serveur juge tout : lien parent-enfant, camarades de la même classe et internes, élèves protégés exclus, maximum de trois vœux,
campagne de signature ouverte, une seule décision par titulaire. Rien en cache hors ligne. Les ordres d'affichage (176, 177) sont
choisis sous « Mes notifications » (210), que les tests de profil exigent en dernier avant « Mon compte », et libres dans le dépôt et les PR ouvertes.

## Non couvert (reste sur le web)
Demandes de séparation, répartition proposée et acceptation de chambre ; ajout au calendrier (`…/calendrier`, .ics) ; paiements et
pièces de la sortie ; côté organisateur : aperçu, envoi, suivi et révocation des invitations, décision de la direction sur les désaccords.

## Vérifié localement
`./gradlew -Pscolia.coreSeulement=true :core:test` ciblé : `InternatVoeuxTest` (4), `SortiesAutorisationTest` (4), `RegistreModulesTest`,
`InternatInstallationTest` verts. `cargo check -p ent-db -p ent-api` vert. Les écrans Compose et tout le côté iOS (cœur Swift, SwiftUI)
sont écrits sans SDK Android ni chaîne Swift dans cet environnement : ils sont rejoués par la CI (`mobile-android`, `mobile-ios-coeur`)
et la passe Mac. Le test d'intégration serveur nécessite PostgreSQL (rejoué par la CI).
