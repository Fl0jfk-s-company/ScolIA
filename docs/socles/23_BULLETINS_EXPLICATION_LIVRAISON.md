# Socle 23 : demande d'explication sur un bulletin (BUL-260), livraison

## Ce qui est livré
- **Serveur** : migration 2465 (`ent_bul_demande`, RLS, garde SQL), routes `GET/POST /evaluations/bulletins/{id}/demandes`, `GET /evaluations/demandes/a-traiter`, `POST /evaluations/demandes/{id}/reponse`.
- **Règles** : seuls un parent lié à l'élève ou l'élève lui-même peuvent demander ; le bulletin doit être publié et visible pour eux ; au plus 5 demandes ouvertes par demandeur et par bulletin ; message de 1 à 1000 caractères, sans information de santé ; le personnel qui a accès aux bulletins de la classe voit les demandes ouvertes (300 au plus) et répond une seule fois (1500 caractères) ; rien ne se supprime.
- **Web** : formulaire par bulletin dans l'espace famille, page du personnel `/web/evaluations/demandes` (liste et réponse).
- **Mobile** : Android et iOS, dans l'écran du bulletin : mes demandes et leurs réponses, formulaire avec objet, matière facultative, message, confirmation et clé d'idempotence.

## Hors périmètre
Le traitement par le personnel reste sur le web. Les notifications à la réponse relèvent du socle des notifications.

## Vérifications
Tests unitaires web et mobile ; compilation du serveur ; test labo DB `tests_bulletins_demande` (droits, refus pour un autre enfant ou un parent privé des notes, plafond, réponse tracée, gardes SQL), exécuté en CI seulement (pas de PostgreSQL local).
