# Écrans web : qualité des fiches élèves (E9d, E9e) et suivi de la messagerie — livraison

Fil 42. Niveau : **implémenté, testé en natif** (modèles d'écran, clients, clippy natif et wasm32) ; tests contre le vrai backend écrits, lancés par la CI. Ni validé par Florian, ni prêt pilote, ni testé avec un lecteur d'écran.

## 1. Ce qui est livré

| Écran | Adresse | Routes d'`ent-api` | Qui |
|---|---|---|---|
| Propositions de modification (E9d) | `/web/fiches/propositions` | `GET /eleves/propositions`, `POST /eleves/propositions/{id}/decision` | secrétariat (`eleves.propositions.traiter`) |
| Doublons probables (E9e) | `/web/fiches/doublons` | `GET /eleves/doublons`, `POST /eleves/doublons/detecter`, `POST /eleves/doublons/non-doublon` | secrétariat, direction |
| Messages sans réponse (MSG-329) | `/web/messages/non-traites` | `GET /messages/non-traites` | personnel de la messagerie |
| Plage calme (D24) | `/web/parametres/messagerie` | `GET` et `PUT /messagerie/reglage` | lecture : tous ; réglage : `notifications.gerer` |
| Liens à vérifier (D25) | `/web/messages/liens-a-verifier` | `GET /messagerie/liens-a-verifier`, `POST /messagerie/liens/{id}/verification` | `remise.interdire` |

Aucune entrée de menu nouvelle (les listes de menu par profil restent inchangées) : la liste des élèves renvoie vers les deux écrans de qualité, la boîte de messages vers les trois écrans de suivi, selon les droits du moteur. Chemins disjoints de `/web/eleves` et `/web/messages` pour le menu (`lien_actif` par préfixe).

## 2. Choix d'écran
- **Le serveur décide de tout** : l'écran ne calcule aucun droit ; le message du serveur est affiché tel quel en cas de refus (fiche modifiée depuis le dépôt, champ verrouillé, motif manquant).
- **Décision d'une proposition** : un champ par case (tout coché par défaut, décocher = refuser) ; si un champ d'état civil est accepté, nature (correction ou changement) et motif codé sont demandés ; un changement d'état civil reprend la pièce du dépôt et se bloque localement s'il n'y en a pas ; si un champ est refusé, motif codé (liste du serveur) et précision (obligatoire pour « autre »). Les listes fermées sont **copiées** de `domain-eleve` ; un code inconnu serait refusé par le serveur.
- **Doublons** : aucune fusion proposée (les routes de fusion existent, l'écran n'est pas fait : dit à l'écran). Date de naissance et INE n'apparaissent que si le serveur les renvoie.
- **Plage calme** : la saisie suit les bornes du serveur (début 12 à 23 h, fin 0 à 11 h) ; un motif est demandé avant l'envoi dès que le réglage protège moins que le défaut national.
- **Liens à vérifier** : seul l'élève est nommé (jamais de nom de parent ni d'adresse) ; deux décisions explicites avec motif obligatoire.
- Accessibilité : éléments natifs, une boîte de dialogue par action au titre statique, annonces `aria-live`, ancienneté dite en mots, cartes empilées sous 640 px, aucun style en ligne.

## 3. Pas fait (hors lot, à reprendre)
- Écrans de M7 à M11 (muet, sortie de fil, vigilance, départs, gel, signalements, conservation) : **leurs routes ne sont pas encore sur `ENT`** (PR 308 en brouillon). Fil de conversation : désarchivage, état de lecture et cartes document, routes déjà versées, non branchés.
- E9c (scolarité) et E9f (portails famille et élève) ; fusion de fiches ; paramétrage des champs (`/eleves/parametrage`) ; dossier administratif et notifications (autres lots d'écrans).
- Parcours navigateur (clavier, 375 px, axe-core) et lecteur d'écran.

## 4. Tests
Natif : modèles `eleves_qualite` (11) et `messagerie_suivi` (8), clients (4). Clippy `-D warnings` natif (ssr) et wasm32 : 0 avertissement. Contre le vrai backend : `ent-web-server/tests/qualite_messagerie.rs` (rendu des cinq pages, secrétariat accepté, famille refusée sur les cinq routes sensibles).
