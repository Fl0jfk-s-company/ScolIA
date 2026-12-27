# Socle 9 : lot X8, connexion avec un compte externe

- **Date :** 2026-12-27.
- **Statut :** codé, essayé contre un fournisseur simulé, sans clé réelle. **Relecture de sécurité faite le 2026-12-27** (voir plus bas).

## Ce que ça fait
- Éteinte par défaut ; la direction ou l'administration l'ouvre (`/web/direction/connexion-externe`), déclare ses fournisseurs OpenID Connect et l'adresse de retour `/web/connexion/externe`.
- **Aucun compte créé, aucun rattachement sur l'adresse électronique** (l'ancien rattachement automatique par e-mail vérifié est supprimé). La personne connectée lie elle-même son compte depuis « Sécurité du compte », et peut le délier.
- Une passkey enrôlée reste demandée après le fournisseur.
- Sans passkey, sont refusés : direction, administration, santé, psychologue, porteurs d'un secret professionnel, et (réglage, coché par défaut) tout le personnel. Familles et élèves : autorisés.

## Relecture de sécurité (2026-12-27)
**Corrigé :**
- Lier un compte redemande le **mot de passe actuel**, comme pour ajouter une passkey : une session laissée ouverte ne suffit plus à poser une porte d'entrée durable (point 3).
- Un seul compte externe par personne et par fournisseur : lier le nouveau retire l'ancien. L'écran ne montrait pas les liaisons supplémentaires.
- La migration 7655 laisse ouverte la connexion des établissements dont des personnes s'en servent **déjà** ; tous les autres sont éteints. Rejouée, elle ne rallume rien. Leurs liaisons existantes sont gardées ; leur personnel sans passkey entre encore, sauf direction, administration, santé et porteurs d'un secret professionnel, qui passent par leur mot de passe (« mot de passe oublié » s'ils n'en ont pas).
- Délier est journalisé ; l'identifiant d'un fournisseur n'accepte que lettres sans accent, chiffres et tirets.

**Vérifié, conforme :** (1) un rôle paramétrable ne se confie qu'au personnel, et la liste est relue à chaque connexion ; (2) aucune route ne change d'établissement sans nouvelle connexion ; (4, 5) `state` à usage unique et lié au navigateur, un parcours de connexion ne lie rien et inversement ; (6) changer d'émetteur ou de client efface les liaisons ; (7) lectures filtrées ; (9) compte fermé, expiré ou suspendu refusé ; changer d'adresse électronique efface aussi les liaisons.

**Accepté :** éteindre la connexion ne ferme pas les sessions ouvertes (point 8) ; la direction, qui déclare le fournisseur, reste digne de confiance pour les comptes liés sans passkey de son seul établissement.

## Points signalés par l'auteur
1. `sso_permis` (`ent-db/src/service.rs`) : la liste des comptes refusés sans passkey est-elle complète (rôles paramétrables, casquettes, comptes multi-établissement) ? Elle est relue à chaque connexion.
2. Un compte lié puis devenu membre d'un autre établissement peut encore se connecter **dans l'établissement du fournisseur** (comportement conservé ; l'enrôlement d'une passkey y exige le mot de passe). Changer d'établissement depuis cette session est-il impossible sans nouvelle preuve ?
3. Liaison : la route exige une session qui ne vient pas elle-même d'un fournisseur externe, le même navigateur (cookie `__Host-ent_oidc`) et le même compte au retour. Faut-il exiger en plus une authentification récente ?
4. Le `state` est à usage unique, préfixé `lier.` pour la page de retour ; le serveur ne se fie qu'à `ent_oidc_state.lier_user_id`.
5. Relais web : `/auth/oidc/` reste interdit au relais ; `/web/session/sso/*` contrôle l'en-tête anti-CSRF, ne fait suivre que le cookie de liaison, et retire le jeton du corps.
6. Garde SSRF sur l'émetteur et les points de terminaison (inchangée), secret client chiffré (inchangé).
7. Les tables `ent_oidc_*` sont sans RLS (résolues avant authentification) : chaque lecture est bien filtrée par établissement ou par identifiant issu du `state`.
8. Retirer le droit : éteindre la connexion ne ferme pas les sessions déjà ouvertes.
9. Compte fermé, expiré ou suspendu : refusé par `is_member` (appartenance ouverte, non expirée, accès non suspendu). À confirmer par la relecture.
10. Les applis mobiles n'utilisent pas la connexion externe.

## Non fait
- Fédérations nationales (ÉduConnect, SAML) et X11 (ScolIA fournisseur d'identité) : **dépendent d'un tiers** (contrat GAR, démarche D-6).
- Essai avec un vrai fournisseur (Google, Microsoft) : nécessite des identifiants réels.
