# Socle 4 : « Mes coordonnées » sur mobile (livraison)

Module mobile « Mes coordonnées » (famille et élève, Android et iOS), ordre d'affichage 151. Aucune route serveur ajoutée : le
mobile se branche sur les routes A2 déjà utilisées par le web (`ent-api/src/dossier.rs`).

## Statut

| Étape | État |
|---|---|
| Découvert | oui : écart web/mobile relevé le 2026-12-25 |
| Implémenté | oui : cœur Kotlin et Swift, écrans Compose et SwiftUI |
| Testé | cœur Kotlin (`MesCoordonneesTest`) en local ; Swift et Compose en CI |
| Validé / prêt pilote | non |

## Ce que l'appli permet

- Lire ses coordonnées en vigueur (type, valeur, état de vérification, usages).
- Ajouter une coordonnée (e-mail, mobile, fixe, professionnel, adresse) avec libellé et usages.
- Remplacer la valeur (ou corriger une faute de frappe), choisir les usages (notifications, urgence, facturation), retirer.

## Routes (contrat `routes.d/mes_coordonnees.txt`)

`GET`, `POST /dossier/moi/coordonnees`, `PUT /dossier/moi/coordonnees/{cid}`, `POST …/{cid}/usages`, `POST …/{cid}/retirer` (204).

## Règles

Le serveur décide de tout (normalisation E.164, vérification de possession, droits, élève mineur refusé, historique). L'appli ne
copie que les listes fermées et les bornes de saisie. L'usage « connexion » (le compte) n'est jamais modifiable depuis l'appli.
Rien en cache hors ligne.

## Reste sur le web

Vérification par code d'une coordonnée et historique des changements.
