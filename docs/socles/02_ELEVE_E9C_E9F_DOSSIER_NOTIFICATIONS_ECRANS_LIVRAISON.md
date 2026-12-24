# Écrans web : scolarité (E9c), « Informations de mon enfant » (E9f), « Mes coordonnées », notifications reçues — livraison

Fil 42, suite de `02_ELEVE_E9D_E9E_ET_MESSAGERIE_ECRANS_LIVRAISON.md`. Niveau : **implémenté, testé en natif** (clippy natif et wasm32 sans avertissement) ; tests contre le vrai backend lancés par la CI ; ni validé par Florian, ni parcours navigateur, ni lecteur d'écran.

| Écran | Adresse | Routes d'`ent-api` | Qui |
|---|---|---|---|
| Onglet « Scolarité » de la fiche (E9c) | `/web/eleves/{id}?onglet=scolarite` | `GET /eleves/{id}/scolarite`, `POST /eleves/{id}/scolarite/classe` | lecture : secrétariat, direction (le serveur refuse les autres, l'écran le dit) ; écriture : `eleves.scolarite.gerer` |
| Informations de mon enfant (E9f) | `/web/mes-informations` (menu famille) | `GET /famille/enfants`, `GET /eleves/{id}/propositions/champs`, `GET` et `POST /eleves/{id}/propositions`, `POST /eleves/propositions/{id}/retrait` | responsables, élève majeur |
| Mes coordonnées (dossier administratif, A2) | `/web/mes-coordonnees` (menu famille) | `GET` et `POST /dossier/moi/coordonnees`, `PUT …/{id}`, `POST …/{id}/retirer`, `POST …/{id}/usages`, `GET …/historique` | la personne connectée |
| Notifications reçues | `/web/mes-notifications` | `GET /notifications` | tous |

## Choix
- E9c : la tuile « scolarité » de la synthèse mène désormais à l'onglet. Le statut est dérivé par le serveur ; la date de sortie est le premier jour hors de l'établissement (le dernier jour de présence est affiché). Seul le changement de classe est écrit ; régime et site ne le sont pas (leurs valeurs ne sont pas dans une liste fermée du serveur lisible côté écran).
- E9f : la valeur actuelle de la fiche n'est jamais montrée. Les champs qui exigent une pièce ne sont **pas proposés** (le dépôt de pièce n'est pas branché) : l'écran renvoie au secrétariat. Libellés de champs et valeurs partagés avec l'écran du secrétariat par `composants_metier/champs_fiche`.
- Mes coordonnées : valeurs normalisées et doublons jugés par le serveur ; l'historique ne porte jamais les valeurs ; la vérification de possession par code n'est pas encore dans l'écran (une coordonnée « déclarée » est dite telle). Retrait par boîte de confirmation.
- Notifications : lecture seule (aucune route « marquer comme lue »). Lien vers la fiche élève pour le personnel seulement.
- Menu : deux entrées pour les familles et élèves (« Mes informations », « Mes coordonnées ») ; listes attendues des tests de menu mises à jour. Le lien « Voir les propositions » du portail du secrétariat (`ent-db/src/portail.rs`) mène à `/web/fiches/propositions` au lieu de la liste des élèves.

## Pas fait
Régime, site, options, capacités, mobilités et modalités de la scolarité ; dépôt de pièce justificative ; vérification des coordonnées par code ; coordonnées d'un autre (personnel) ; conflits d'intérêts, divergences de compte, fusions de personnes, interdictions (routes du dossier sans écran) ; préférences de contact `/dossier/moi/preferences` ; détail d'une campagne de notifications.
