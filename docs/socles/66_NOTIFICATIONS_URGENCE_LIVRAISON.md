# Socle 8, paquet L6, morceau (c1) : urgence et crise (lot N10) — livraison serveur

Empilé sur la PR 763. Reprend le lot **N10** de `08_NOTIFICATIONS.md` §14 (NTF-85, 87, 90, 139, 143 ; NTF-140, 141, 142, 144 en partie, voir « Reste à faire »).

| Étape | État |
|---|---|
| Découvert | l'urgence (U3) n'existait que comme urgence d'un avis par élève : aucune alerte d'établissement, aucun exercice, aucun suivi des accusés |
| Implémenté | migration 3805, règles pures (`ntf/urgence.rs`), base et droits (`ntf/urgence_db.rs`), routes (`ntf_routes.rs`), 2 actions |
| Testé | règles pures (tests unitaires) ; scénarios base (`tests_notifications_l6c1.rs`, feature `labo`) en CI |
| Écrans mobiles et web | non faits : prochain lot (déclencher, suivre, accuser) |
| Validé / prêt pilote | non : remise **simulée** (aucun compte fournisseur), revue de sécurité (Opus) à faire |

## Ce que fait la direction (deux gestes)
1. **Préparer** : choisir le modèle (confinement, évacuation, fermeture exceptionnelle, sortie retardée, transport annulé, intempéries), ajouter au besoin une phrase de 200 caractères, voir le texte exact et le **nombre de personnes jointes** (personnels, familles, exclus par une mesure de protection, non joignables).
2. **Confirmer** : le geste de confirmation est à usage unique, réservé à son auteur, valable 3 minutes. Aucun délai d'annulation ; « envoyée par erreur » envoie tout de suite un correctif et annule l'alerte.

Puis : **point de situation** (même audience, une phrase obligatoire), **fin d'alerte** (l'alerte est levée), **correction**. Une suite rejoint les personnes déjà jointes : elle n'élargit jamais l'audience, et une famille mise sous protection depuis l'alerte est exclue et comptée. Le texte qui part est celui de l'aperçu, même si le modèle change entre les deux gestes. Une suite n'a pas d'état propre : elle suit l'alerte d'origine.

## Règles
- Textes validés à froid, consignes officielles intégrées (« Ne venez pas chercher vos enfants, suivez les consignes des autorités », « N'appelez pas l'établissement : les lignes doivent rester libres »). L'établissement peut adapter le texte d'un modèle ou le désactiver (sauf point de situation, fin d'alerte et correction, nécessaires pour clore) ; la revue annuelle est rappelée (`revision_due`).
- **Phrase ajoutée** : refusée si elle contient une adresse, un lien, un numéro de téléphone ou une information sur des victimes (blessé, décès, otage…). ScolIA ne diffuse pas d'information sur des victimes.
- **Exercice** : mode distinct, préfixe « EXERCICE » et mention explicite dans le texte, personnels seuls par défaut (familles si la direction le demande), jamais de réserve d'urgence consommée. Le mot « exercice » est refusé dans un modèle ou une phrase ajoutée : ScolIA seule le pose.
- **Protections** : une personne sous interdiction de communication ou « ne pas solliciter » est exclue et comptée, **dès qu'un de ses liens est concerné** (même si un autre lien est ouvert) ; la direction voit le nombre et décide d'un contact individuel. Le dossier gelé d'un élève (décès) n'appelle plus sa famille pour lui, mais elle reste jointe pour un autre enfant présent. Une famille n'est jointe qu'une fois quel que soit le nombre d'enfants ; un personnel parent est joint avec les personnels. Un agent dont l'accès est fermé, suspendu ou arrivé à terme ne reçoit rien.
- **Ordre** : personnels d'abord, familles ensuite (5 secondes d'écart, Q-N18).
- **Suivi** : accusés personnels et familles, personnels sans accusé après 2 minutes (avec leur nom), familles non joignables, exclus, suites de l'alerte.

## Remise simulée
Aucun fournisseur n'est branché (ni OVH, ni Firebase, ni Apple). Chaque personne a une ligne de suivi `simule` avec les canaux qui l'auraient jointe (`inapp`, `push`, `sms`, `email`). L'alerte, le suivi, les accusés et les exercices fonctionnent de bout en bout ; l'envoi réel consommera les lignes au statut `a_envoyer` quand les clés seront posées (guide dans le document 64). L'aperçu et l'alerte portent `remise_simulee = true` : **les écrans doivent dire qu'aucun push, SMS ni e-mail ne part**.

## Droits et routes
Actions : `notifications.urgence.declencher` (déclencher, suivre ; administration et direction), `notifications.urgence.modeles.gerer` (modèles ; administration et direction).

| Route | Droit |
|---|---|
| `GET /notifications/urgence` | déclencher : alertes en cours puis récentes |
| `GET /notifications/urgence/modeles`, `PUT /notifications/urgence/modeles/{code}` | déclencher (lire) ; modèles (régler) |
| `POST /notifications/urgence/preparer`, `POST /notifications/urgence/declencher` | déclencher : les deux gestes |
| `GET /notifications/urgence/{id}/suivi` | déclencher : tableau des accusés (404 si l'alerte n'est pas à l'établissement) |
| `GET /notifications/urgence/mes-alertes`, `POST /notifications/urgence/{id}/accuser` | session seule : chacun ne voit et n'accuse que ses alertes |

Données : migration `3805_ntf_urgence.sql` (`ent_ntf_urgence_modele`, `ent_ntf_urgence_preparation`, `ent_ntf_urgence`, `ent_ntf_urgence_cible` ; RLS posée ; aucune donnée semi-structurée). Compteurs (règle 28) : registre des données **+4**, `TABLES_ELEVE` **+1** (`ent_ntf_urgence_cible`, « reste »), `Action::TOUTES` **+2**.

## À signaler à la revue de sécurité
- **Passkey de confirmation** : aucun mécanisme générique d'élévation d'authentification n'existe aujourd'hui (la passkey n'est exigée que par parcours, comme la signature de convention). Le second geste serveur (à usage unique, auteur, 3 minutes) en tient lieu ; à remplacer par la passkey **avant tout envoi réel** : le défi lié à la demande existe déjà pour le contrôle des accès (`acces_controle_defi_a`) et peut servir de modèle.
- **Confirmation après envoi (2026-12-27)** : une fois l'alerte partie, son auteur peut, dans les 30 minutes, confirmer que c'est bien lui (passkey, ou mot de passe sur le web) par `POST /notifications/urgence/{id}/confirmer` (mise en sûreté : `POST /accueil/alerte/{id}/confirmer`) ; facultatif (« Plus tard »), jamais bloquant, inscrit une seule fois au journal (`urgence_confirmee`, `alerte_confirmee`), et une preuve fausse ne défait rien.
- Audience des personnels : tout compte à l'accès ouvert, hors parents et élèves. À affiner avec les affectations du socle 6 (présents ce jour, contacts personnels déclarés).

## Reste à faire (hors de ce morceau)
- **Écrans** mobiles (déclencher en priorité sur téléphone, accuser, tableau de suivi) et web.
- **Périmètre** par site, bâtiment ou ligne de transport (NTF-140) : refusé tant que l'emploi du temps des sites et le socle 43 ne sont pas reliés ; contacts externes de crise (NTF-141) ; plan B hors ligne (NTF-142) ; fenêtre veille / matin pour les fermetures (R-N50, NTF-144, qui passe par les diffusions : morceau c2).
- **Envoi réel** et **file prioritaire** (les remises U3 passent devant les autres) : à brancher avec les fournisseurs ; réserve d'urgence SMS ; page statique `GET /n/{jeton}` du mode dégradé.
- Information des familles avant ou après un exercice (NTF-143) : nature `exercice_information`, avec les diffusions (c2).
