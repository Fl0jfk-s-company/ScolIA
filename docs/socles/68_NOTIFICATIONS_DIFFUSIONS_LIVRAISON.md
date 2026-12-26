# Socle 8, paquet L6, morceau (c2) : diffusions (lot N9) et alerte sur l'accueil mobile

Empilé sur la PR 765. Conception : `08_NOTIFICATIONS.md` §8.4, §13, §17.5 (NTF-45 à 57). **Remise simulée** : aucun push, SMS ni e-mail ne part ; chaque personne reçoit une ligne de suivi lisible dans l'ENT, comptée, lue ou non, relançable. Le jour où un fournisseur est branché, l'exécution consomme les lignes `a_envoyer` sans changer le parcours.

| Étape | État |
|---|---|
| Implémenté | migration 3804, règles pures (`ntf/diffusion.rs`), base (`ntf/diffusion_db.rs`), 10 routes, exécution dans le planificateur, cœur et écrans mobiles « Messages de l'établissement », bandeau d'alerte en cours sur l'accueil |
| Testé | règles pures (tests unitaires) ; scénarios de base (`tests_notifications_l6c2.rs`) et écrans Compose / SwiftUI en CI ; cœur Kotlin en local |
| Validé / prêt pilote | non : remise simulée, passkey de confirmation absente, revue de sécurité à faire (N9) |

## Parcours (droit `notifications.diffuser` : administration, direction, vie scolaire)
1. **Aperçu** (`POST /notifications/diffusions/apercu`) : audience = tout l'établissement (familles, personnels ou les deux) ou une classe (ses familles). Le serveur compte les personnes jointes, les **exclues** par une mesure de protection (comptées, sans la raison), les sans moyen de les joindre, les segments SMS et le coût estimé, applique les contrôles du texte et rend le texte réel des canaux externes. L'aperçu porte une **empreinte** et vaut 30 minutes.
2. **Minimisation** : un texte est classé C2 par défaut, il ne part en externe que sous forme d'enveloppe (« Nouveau message de l'établissement : à lire dans l'ENT ScolIA »). L'auteur peut le déclarer sans donnée sensible (C0) : il part alors en entier, après le lint (numéro de téléphone, montant, mot de santé, mot de discipline), **bloquant sur SMS et push**, simple avertissement sur e-mail. SMS limité à 2 segments.
3. **Confirmer** (`/{id}/confirmer`) : l'auteur renvoie l'empreinte vue ; si les destinataires ont changé depuis, la confirmation est refusée (« recalculez l'aperçu »).
4. **Quatre yeux** : établissement entier, ou plus de 500 personnes, ou plus de 200 segments SMS → `en_attente_validation` ; un **second** responsable (`notifications.diffusion.valider`, direction et administration), jamais l'auteur (refus aussi par contrainte en base), valide (`/{id}/valider`).
5. **Délai d'annulation de 10 minutes** (`/{id}/annuler`, auteur ou valideur) : une annulation ne laisse **aucune trace** chez les destinataires (leurs lignes ne naissent qu'à l'exécution). Tant que l'exécution n'a pas eu lieu, l'annulation reste possible, même si le planificateur a pris du retard.
6. **Exécution** (planificateur d'expédition, une fois le délai écoulé) : audience **recalculée à cet instant** ; si elle a changé de plus de 5 % (ou est vide), la diffusion revient à l'aperçu pour une nouvelle confirmation (NTF-51). Sinon une ligne par personne, puis `terminee`.
7. **Suivi** (`/{id}/suivi`, auteur ; tout pour qui valide) : transmis, lus, non lus, exclus, sans canal. Jamais d'adresse, de numéro ni de nom. **Arrêter** (`/{id}/arreter`) annule les remises non transmises d'une diffusion en cours.
8. **Relancer les non-lecteurs** (`/{id}/relancer`) : nouvelle diffusion **liée**, même texte, audience restreinte aux non-lecteurs (protections posées depuis relues), nouvel aperçu, nouvelle confirmation ; une seule relance en préparation à la fois (un aperçu périmé ne compte pas). Si des personnes lisent entre l'aperçu et le départ, la relance part à celles qui restent, sans nouvelle confirmation. Lire un message ou l'une de ses relances vaut lecture de tous.
9. **Côté destinataire** (tous les rôles) : `GET /notifications/diffusions/recues` et `POST /notifications/diffusions/{id}/lire`.

## Mobile
- Section **« Messages de l'établissement »** dans « Mes notifications » (non lus d'abord, bouton **Marquer comme lu**), pour tous les rôles. Composer, valider, annuler, suivre et relancer restent sur le web (tâche de bureau), et les écrans web ne sont pas dans ce morceau.
- **Alerte en cours sur l'accueil** (reprend le manque relevé sur le lot précédent) : à l'ouverture de l'appli, une alerte en cours s'affiche **avant tout le reste** de l'accueil, avec le geste « J'ai pris connaissance », relue chaque minute tant que l'accueil est ouvert. Silencieux hors ligne ou en erreur : le bandeau ne gêne jamais l'accueil.

## Données (D-036, règle 28)
Deux tables sans JSON ni tableau : `ent_ntf_diffusion`, `ent_ntf_diffusion_cible` (portent des personnes : registre des données, règle de fusion d'élèves).

## Reste à faire (non couvert)
- Écran web : prévenir l'auteur quand le départ est suspendu parce que l'audience a changé (retour à l'aperçu), et le second responsable quand une diffusion attend sa validation ; aujourd'hui seule la liste le montre.
- Seuils « quatre yeux » (établissement entier, 500 personnes, 200 SMS) réglables par établissement : une école dont le chef est seul ne peut pas valider ses propres messages.
- Suivi : distinguer les personnes sans compte (elles ne peuvent pas marquer « lu ») ; destinataires élèves, dont les majeurs.
- Passkey de confirmation (N3) avant tout envoi réel ; lectures et écritures groupées pour les gros établissements ; revue de sécurité de N9.
- Programmation à une date (NTF-51), fenêtre « veille jusqu'à 22 h 30, matin dès 6 h » (R-N50), traduction (NTF-48), coupon-réponse et document joint (NTF-133, 134), modèles de messages (NTF-131), nature `exercice_information` (NTF-143), audiences par niveau, cours ou groupe, bilan par classe, dupliquer, correctif aux seuls remis (NTF-54).
- Pilotage et purge (N13) : morceau suivant.
