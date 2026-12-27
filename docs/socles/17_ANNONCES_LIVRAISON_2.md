# Socle 17 (annonces) : livraison du 27/12/2026 — AN2b, AN4 à AN8, AN10, AN12

Branche `claude/project-thread-267bo7`. AN9 est livré à part (`17_ANNONCES_AN9_LIVRAISON.md`).

## Livré
- **AN2b, AN6** : validation par délégation et second regard réglables, retrait avec avis, résumé, lettre d'information, épinglage (7 à 30 jours). Migrations 7561 et 7566.
- **AN4** : invitations aux événements de l'agenda (places, accompagnants, liste d'attente, émargement, invités extérieurs saisis à la main). Migration 7562.
- **AN5, AN7** : images avec accords de droit à l'image revérifiés à chaque affichage, signalement, traductions, lots papier. Migrations 7565 et 7567.
- **AN8, AN12** : publications des représentants et associations (mandat tenu par la direction), partenaires, écran du hall (jeton d'appareil haché, route publique `POST /affichage/flux`). Migrations 7568 et 7569.
- **AN10** : « Mes invitations » et notes de service sur Android et iOS.

## Ajout du 27/12 : invitations publiques par lien personnel
La page publique `/web/evenement/{nom}` n'identifie plus personne par son nom ni sa date de naissance. Chaque invité reçoit un lien (empreinte seule en base, valable jusqu'à la fin de l'événement, remplacé ou annulé à la demande de l'équipe), envoyé aux responsables d'un élève ou à l'adresse saisie pour un extérieur, avec renvoi possible à une adresse connue (réponse identique si elle ne l'est pas) et débit limité. La réponse libre reste possible quand la liste n'est pas obligatoire, sans rattachement à un invité. Migration 7570.

## Vérifié
- Base neuve : 231 essais `ent-db` (publications, invitations, registre, RLS, communication, notifications, fusion, tâches).
- Routes : séparation 74, routes publiques 2, parité mobile 4 ; `domain-eleve`, `ent-types` ; clippy `-D warnings`.
- Web : 2072 essais, clippy `ssr` et `hydrate`, format.
- Navigateur (labo) : note de service (publication, lecture, prise de connaissance, suivi, preuve CSV), invitation (réglage, ouverture, réponse avec accompagnant, invités extérieurs) ; pages représentants et écrans affichées.

## Non vérifié
- Applications Android et iOS non compilées ici (la CI le fera).
- Rejoués au navigateur le 27/12 : images (ajout, lecture par la famille, signalement), traduction relue puis lue par la famille, publication d'un représentant, lien d'invitation. Corrigés à la suite : mandat en double refusé, aperçu répété sans nouveau brouillon (le plafond hebdomadaire ne compte que les publications parties), adresse connue d'un invité extérieur proposée.
- Papier et écran allumé non joués au navigateur.

## Restes connus
- Invitations : pas de lien public nominatif, d'entrée « À faire », de rappel J-2 ni de cérémonies. Accès par les liens des pages Publications, Invitations et Informations (pas d'entrée de menu).
- Une personne peut relire sa propre traduction.
