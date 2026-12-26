# Socle 8, paquet L6, morceau (a) : routes et écrans « Ce que j'ai reçu » (livraison)

Empilé sur la PR 760 (notifications push). Reprend les lots **N8** (preuves, escalade, explications) et **N14** (parité mobile) du socle 8
(`08_NOTIFICATIONS.md`).

| Étape | État |
|---|---|
| Découvert | oui : la brique `ent-db/src/ntf/` (N1 à N4, N8, N12) n'avait **aucune route HTTP**, donc aucun écran web ou mobile ne la lisait |
| Implémenté | routes (serveur), cœur Kotlin et Swift, section « Ce que j'ai reçu » dans Compose et SwiftUI |
| Testé | cœur Kotlin (`AvisRecusTest`) en local ; Swift, Compose, ent-api en CI |
| Validé / prêt pilote | non |

## Routes (session obligatoire, `ent-api/src/ntf_routes.rs`, enveloppes dans `ent-db/src/ntf/acces.rs`)
| Route | Rôle |
|---|---|
| `GET /notifications/avis` | mes avis remis : libellé de la nature, urgence, état, canaux, accusé attendu ; jamais le contenu ni une coordonnée |
| `POST /notifications/avis/{id}/ouvrir` | NTF-02 : vaut lu, arrête les rappels SMS ou e-mail devenus inutiles (R-N11) ; 404 si l'avis n'est pas à moi |
| `POST /notifications/avis/{id}/accuser` | NTF-03 : « J'ai pris connaissance » (urgence 2 et 3) ; 409 sinon |
| `GET /notifications/avis/{id}/pourquoi` | « Pourquoi ai-je reçu cela ? » : raison et canaux de mes propres remises |
| `POST /notifications/tout-lu` | NTF-06 : affichage seulement, n'arrête jamais une escalade |

Chaque personne n'agit que sur ses avis : un avis inconnu, annulé ou d'un autre compte rend la même réponse (404). Les règles restent dans
`ntf::preuves` (aucune règle nouvelle dans les routes).

## Mobile
« Mes notifications » (tous les profils) montre une section **Ce que j'ai reçu** : avis à confirmer en premier, état en clair (« Non lu »,
« Lu », « À confirmer », « Pris en compte », « Annulé par l'établissement »), canaux utilisés, « J'ai pris connaissance », « Marquer comme lu »,
« Pourquoi ai-je reçu cela ? », « Tout marquer comme lu ». Clés d'idempotence par geste. Rien en cache hors ligne. Contrat : `routes.d/avis_recus.txt`
et fixtures `contrat/mobile/avis_recus/`.

## Ce qui reste du paquet L6
- **Page de preuve par lien nominatif** (N1b, R-N71, `GET /n/{jeton}` page d'attente puis POST) : route **sans session**, avec résolution de
  l'établissement par l'adresse et limitation de débit ; revue de sécurité exigée par la conception, donc pas dans ce morceau.
- **Écrans web** du parcours famille (Leptos) : non faits ici ; les routes sont prêtes.
- **N11** (bascule des émetteurs, dont la vie scolaire dont dépend l'assiduité), **N9** (diffusions), **N10** (urgence), **N13** (pilotage, purge) :
  morceaux suivants.
- **N5** (SMS OVH réel : accusés, STOP entrant, budget) et **N6** (e-mail réel : rebonds, désabonnement) : attendent les comptes de recette OVH
  et e-mail de Florian ; les règles pures sont déjà dans `ntf/sms_garde.rs` et `ntf/courriel.rs`.
