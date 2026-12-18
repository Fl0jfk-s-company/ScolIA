# Socle 14, lot AC4a (partie mobile) — alerte de mise en sûreté sur Android et iOS (2026-12-18)

**Statut : implémenté ; cœur Kotlin testé, écrans Compose et SwiftUI et cœur Swift vérifiés par la CI seulement ; rien validé sur appareil.**

## Ce qui est livré
- Module **Mise en sûreté** (`MISE_EN_SURETE` / `miseEnSurete`, ordre 122), visible pour le personnel qui a le droit `accueil.alerte` sur l'établissement ; le serveur juge tout (droit, une seule alerte ouverte par établissement, heures, pas de réouverture d'une alerte levée).
- Sans alerte : choix de la nature (incendie, intrusion, confinement, évacuation, autre) et interrupteur **Exercice**. Déclencher passe par une confirmation qui dit « alerte réelle » ou « exercice », jamais confondus, et rappelle que le bouton ne prévient pas les secours.
- Avec une alerte ouverte : nature et heure, compteurs (élèves en classe, internes, visiteurs, pointés en sécurité), liste « à chercher » avec pointage **En sécurité** / **Manquant**, et **Lever l'alerte** (confirmation).
- Routes : `GET /accueil/alerte`, `POST /accueil/alerte`, `POST /accueil/alerte/{id}/lever`, `GET /accueil/alerte/presents`, `POST /accueil/alerte/pointages` (`contrat/mobile/routes.d/mise_en_surete.txt`). Fixtures dorées produites par un test Rust (`accueil::tests_contrat_mobile`) à partir des types serveur ; le pointage (201 sans corps) est testé par un faux serveur.

## Sécurité et données
- « Qui est là » ne rend que des compteurs et des identifiants. Les noms des élèves à chercher se lisent un par un (`GET /eleves/{id}`) avec les droits de la personne ; sans droit, une référence courte s'affiche. Rien n'est gardé sur l'appareil, aucune lecture ne passe par le cache hors ligne, écran masqué en capture sur iOS.
- Écritures avec clé d'idempotence ; après une coupure, le message invite à relire l'état avant de renvoyer (et à appeler le numéro d'urgence).

## Non fait
- Remise d'un élève (AC2) : lot suivant. Appel d'urgence par adulte, comptes rendus d'exercice (AC5), main courante (AC6).
- Pointage hors ligne : une alerte exige le réseau ; à reprendre avec la file d'écritures différées (MB7).
- Au-delà de 40 élèves à chercher, le reste se lit sur le web.
