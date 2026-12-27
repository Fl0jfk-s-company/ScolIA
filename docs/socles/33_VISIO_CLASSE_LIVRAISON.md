# Socle 33 : classe virtuelle côté serveur (VI0 à VI5, VI10 données), livraison

Branche `vi-classe`. Conception : `33_VISIO.md` §17 à §27 et §30. État : **implémenté et testé en local avec le service média simulé**. Jamais essayé contre un vrai serveur LiveKit : pas « prêt pilote ».

## Ce qui est livré

- Salles issues d'un contexte (séance, rendez-vous, réunion, conseil, instance, appel entre personnels, permanence, essai), sans lien public.
- Salle d'attente, admission, rôles, modération, verrouillage, exclusion, transfert, mise à part.
- Chat éphémère, signalement, sous-groupes, sondage, support de l'espace montré à l'écran, main levée.
- Appels entre personnels (sonnerie, réponse) ; invités sans compte par lien et code (cinq essais, débit limité).
- Présence proposée (jamais écrite dans l'appel), dispositif « suit à distance » sans motif.
- Réglages d'établissement, préférences d'accessibilité, charte, rappel de rendez-vous, fermeture automatique des salles.
- Routes `ent-api` : `visio.rs` et `visio_classe.rs`. Migrations 7590 à 7593.

## Ce qu'il faudra fournir pour l'activer

| Élément | Détail |
|---|---|
| Serveur LiveKit auto-hébergé | Q-VI1. D'abord sur la machine de l'ENT, processus séparé. Version à figer et à recetter. |
| TURN | TURN intégré à LiveKit (pas de coturn, aucun STUN/TURN tiers, R-VI30) : nom de domaine dédié, certificat TLS, TCP 443 ou 5349, UDP 443, plage UDP média (50000 à 60000 par défaut). La configuration de LiveKit n'est **pas** écrite dans ce dépôt. |
| Clés | Paire clé / secret LiveKit, propre à chaque environnement, hors dépôt. |
| `ENT_LIVEKIT_URL` | Adresse du serveur (`wss://…` ou `https://…`, l'autre forme est déduite). |
| `ENT_LIVEKIT_CLE_API`, `ENT_LIVEKIT_SECRET_API` | La paire ci-dessus. |
| `ENT_PUBLIC_BASE_URL` | Sans elle, les invitations répondent 503. |
| Envoi de courriel | Le lien et le code d'un invité partent par le service de courriel de l'ENT. |

Sans les trois variables LiveKit, les routes qui parlent au serveur média répondent 503.

## Service simulé : impossible en production

`ENT_VISIO_SERVICE=simule` exige à la fois la feature `labo` compilée (absente de l'image et des features par défaut) et un `ENT_ENV` explicitement non productif (absent, vide ou inconnu valent production). Sinon le serveur refuse de démarrer, et chaque usage répond 503. Tests : `ent-visio/src/service.rs` et `ent-api/src/visio_classe_media.rs` (dont le contrôle du `Dockerfile`).

## Non fait

- Essai de charge VI0 (capacité, coût) et essai contre un vrai LiveKit.
- Retour du serveur média (webhooks) : une coupure sans « quitter » n'est pas détectée, les minutes de présence peuvent être surestimées jusqu'à la fin de la session.
- Client média du navigateur et écrans web (autre lot), dont la page `/visio/invitation` visée par le courriel ; mobile (VI9).
- Code de l'invité envoyé dans le **même courriel** que le lien, pas par un second moyen (SMS) : R-VI40 n'est tenue qu'en partie.
- Continuité (VI6, VI7) et enregistrement (VI8) : autre lot. IA et sous-titres (VI11).
- Exploitation (VI12) : purge des entrées détaillées à 30 jours (R-VI41, VIS-267), export du droit d'accès (VIS-266), usage agrégé, journal consultable.
- Incident de séance transmis à la vie scolaire (VIS-130).
- VI10 : seules les préférences (données) existent ; audit RGAA et raccourcis avec les écrans.

## Vérifications

Sur PostgreSQL 16 local : `tests_visio_vi1`, `tests_visio_classe`, `tests_rls`, `tests_d036` (32 sur 32) ; matrice de séparation (74 sur 74) ; registre des données et migrations (20 sur 20) ; gardes « jour UTC » et « écritures financières » ; `ent-visio` (21 sur 21). Clippy passe sur `ent-visio`, `ent-db` et `ent-api` (labo), hors deux alertes d'un Clippy plus récent que celui de la CI sur des fichiers non touchés.

Non vérifié ici : les tests unitaires de la bibliothèque `ent-api` (dont le garde-fou de `visio_classe_media.rs`) n'ont pas pu être compilés, faute de mémoire ; la suite complète, PostgreSQL 18 et le formatage avec Rust 1.99.0 restent à la CI.
