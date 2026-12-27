# Socle 33, visio : livraison serveur des lots VI6, VI7, VI8 et VI12

Périmètre : `ent-db`, `ent-api` (aucun écran web ni mobile). Conception : `33_VISIO.md` (§12, §13, §15, §17, §27, §30).
Migrations 7600 à 7603. Statut : implémenté, compilé et testé en partie sur base locale (détail plus bas) ;
**non validé, non prêt pour la production**.

## Fait
- **VI6** plan de continuité : brouillon reconduit (ou trame), cellule, scénarios et repères par niveau, sections,
  validation par le chef d'établissement (rôle `direction`), publication, contrôles de préparation en nombres.
- **VI7** aperçu, activation confirmée, fermeture en un geste, prolongation, désactivation, séances proposées (le geste
  reste au socle 10), « vos séances à distance », demi-groupes, projet d'annonce (non envoyé), tableau, contacts,
  non joints, liste prioritaire sans motif, équipement manquant et accueil, prêts ouverts, bilan, vue famille et élève.
- **VI8** autorisation de l'établissement, accords du socle 18, liste d'admission de captation, publication au public du
  cours, masquage au retrait d'un accord, retrait, expiration à la fin de la période. **Service simulé seulement.**
- **VI12** usage agrégé, journal, mes connexions, capacité réservée, purge (30 jours pour le détail des élèves, un an
  pour le reste, contacts, enregistrements expirés) : à la demande et une fois par jour.

## Non fait
- Aucune captation réelle, aucun fichier, aucun lien de lecture ; pas de dépôt dans les espaces de cours (socle 32).
- VIS-206 (séances d'essai), VIS-213 (dossiers de continuité du 32), VIS-220 (charge de travail), VIS-243 et VIS-245
  (supervision et mise à jour de la brique), VIS-269 (décalage des horaires).
- Avis et notifications (socle 8), événements `continuite.*` dans la boîte d'envoi, séances réellement passées en
  `distance`, envoi de l'annonce (socle 17), campagne d'équipement (socle 18).
- Tableau de suivi par classe : un élève sans classe n'y figure pas (il reste dans les non joints et le bilan).
- Élève majeur : le verdict vient du socle 18 tel quel ; aucun cas dédié n'est testé.
- Une personne qui entre pendant un enregistrement n'est jamais captée (liste d'admission figée au démarrage).

## Garde-fou du service simulé
1. Module compilé seulement pour les tests et la feature `labo` ; le binaire de production n'en contient pas le code.
2. Même en labo : `ENT_ENV` non productif **et** `ENT_VISIO_ENREGISTREMENT=simule`, sinon 503.
3. Le `Dockerfile` refuse un binaire contenant `SERVICE_ENREGISTREMENT_SIMULE`.
4. La purge planifiée tourne sans service : les fichiers à effacer sont signalés au journal technique.

## Vérifié (PostgreSQL 16 local, 2026-12-27)
- 17 tests `visio` de `ent-db` (dont les 5 de ce lot), en mode ordinaire puis `ENT_RLS_MODE=strict` ; cloisonnement
  RLS (`tests_rls*`, `tests_d036`), fusion d'élèves, `tests_rgpd_g3a`, `tests_passe_rgpd`.
- Registre des données et migrations (`ent-db-noyau`), registre de fusion (`domain-eleve`), gardes statiques
  d'`ent-db` (cloisonnement SQL, jour UTC, majorité).
- `cargo check` d'`ent-api` (bibliothèque et tests, feature `labo`).
- Binaire `ent-api` (profil de développement) : la marque du service simulé est **absente** sans `labo`, présente avec.

## Non vérifié
- Les tests unitaires d'`ent-api` (dont `visio_enregistrement::tests`) ne se compilent pas sur cette machine (mémoire) ;
  leurs assertions sur les sources ont été rejouées à la main. Aucune route n'est testée par HTTP.
- La suite complète d'`ent-db` (mémoire : seuls les modules ci-dessus ont été compilés), la suite complète d'`ent-api`,
  Clippy, rustfmt 1.99.0 (non installé), l'image Docker de production, PostgreSQL 18, la CI.
- `tests_eleve_fusion::conflits_a_acquitter_puis_defusion_a_l_identique` a échoué deux fois (lignes
  `ent_absence_seance`, hors visio) puis réussi : instabilité à surveiller, cause non recherchée.
- La tâche de purge quotidienne n'a pas été exécutée en situation (seule la fonction de purge est testée).

## Fusion d'élèves
Contacts, demi-groupes, liste prioritaire ouverte, équipement manquant et présence dans une captation suivent l'élève
conservé ; l'historique clos de la liste prioritaire reste sur l'ancienne fiche.

## À fournir pour un enregistrement réel
- LiveKit auto-hébergé (lot VI0) et **LiveKit Egress** isolé (bac à sable Chrome, Redis partagé).
- Un stockage objet privé S3 (Scaleway) avec clés dédiées, chiffrement et effacement.
- Une implémentation de `ent_visio::enregistrement::ServiceEnregistrement` qui respecte la liste d'admission
  (pistes et noms des seuls élèves avec accord), la captation « écran et voix de l'hôte », et l'effacement idempotent.
- L'émission d'URL de lecture courtes après le contrôle de `visio_enregistrement_voir_a`, sans téléchargement.
- Le branchement de l'arrêt automatique à la fermeture de la session (aujourd'hui : geste de l'hôte).
- Décision du DPO sur la base légale et les durées (Q-VI6).
