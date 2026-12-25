# Socle 15 — écrans des rattrapages dus (A8) et de la grève (A9)

Branche `claude/project-thread-xxf0gq`, base `origin/ENT`. L'API de ces lots était versée sans aucun écran.

| Écran | Chemin | Entrée | Contenu |
|---|---|---|---|
| **Rattrapages** | `/web/personnel/rattrapages` | « Rattrapages » (`absences.valider` ou `lire_nature`) ; « Mes rattrapages » depuis « Mes remplacements » | **Mes rattrapages** : heures dues, assurées, restantes, échéance, créneaux ; proposer 1 à 10 créneaux (heure de Paris, 12 h au plus). **Suivi** : confirmer un créneau, attester qu'il a eu lieu, prolonger l'échéance (motif codé), requalifier en retenue, abandonner (direction, motif obligatoire, case de confirmation) ; retards en tête ; rattrapages clos sur demande |
| **Grève et crise** | `/web/personnel/greves` | « Grève et crise » (`greve.gerer` ou `lire_nature`) ; « Grève : me déclarer » depuis « Mes remplacements » | **Je me déclare gréviste** (après coup, jamais d'avance) ; **cocher les grévistes** d'une demi-journée en une liste, avec confirmation ; **liste du jour** (réservée à qui lit la nature), annulation en lot des séances (confirmation), export CSV des jours de grève du mois ; **tableau de crise** (nombres par heure, classes sans cours) |

## Décisions d'écran

- Aucune règle recalculée : droits, chevauchement avec un cours, plafonds, « personne ne décide de son propre rattrapage » restent au serveur ; un refus est affiché, jamais masqué.
- La liste des grévistes (opinion, art. 9) n'est proposée qu'à qui lit la nature ; le tableau de crise ne porte que des nombres et des classes.
- La requalification en retenue **ne retient rien** : l'écran le dit avant l'action. L'export des jours de grève ne calcule aucune retenue.
- Le jour de grève ne peut pas être futur (contrôle de forme local ; le serveur juge avec le jour de l'établissement).
- Menu : seules les entrées de gestion ont un lien (§17) ; chemins disjoints des écrans existants.

## Vérifications

- `ent-web-app` : tests natifs du modèle pur (`modele_rattrapages`), 774 tests verts ; clippy `-D warnings` sur `ent-web-api` et `ent-web-app` ; formatage par paquet.
- `ent-web-server --features labo` : test de rendu des deux pages (CSP, aucun style ni script en ligne), à jouer avec une base locale de test.
- Non fait ici : compilation wasm32 (cible absente du poste, la CI la couvre), parcours navigateur (clavier, 375 px, axe-core).

## Contre-revue (fil 39, 2026-12-06)

- Corrigé : après « Signaler les grévistes cochés », les cases restaient affichées cochées alors que la liste interne était vidée (le second envoi répondait « Cochez au moins un agent »). La liste se reconstruit après chaque envoi.
- **Limite, non corrigée** : le serveur laisse le CPE attester un créneau (`attester_creneau_a` : CPE ou direction), mais le CPE n'a ni `personnels.absences.valider` ni `lire_nature` (profils de `actions.rs`). L'entrée « Rattrapages » et l'onglet « Suivi » lui sont donc fermés, et le bouton « Attester » exige `valider` : seule la direction atteste à l'écran. À trancher : ouvrir au CPE une vue réduite (créneaux à attester, sans nature), ou retirer le CPE de la règle serveur. Le tableau ci-dessus (« attester (direction, CPE) ») décrit le serveur, pas l'écran.

