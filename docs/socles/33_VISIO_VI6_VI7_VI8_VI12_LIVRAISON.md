# Socle 33, visio : livraison serveur des lots VI6, VI7, VI8 et VI12

Périmètre : `ent-db`, `ent-api` (aucun écran web ni mobile). Conception : `33_VISIO.md` (§12, §13, §15, §17, §27, §30).
Migrations 7600 à 7603. Statut : implémenté et testé sur base locale ; **non validé, non prêt pour la production**.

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
- Élève majeur : le verdict vient du socle 18 tel quel ; aucun cas dédié n'est testé.
- Une personne qui entre pendant un enregistrement n'est jamais captée (liste d'admission figée au démarrage).

## Garde-fou du service simulé
1. Module compilé seulement pour les tests et la feature `labo` ; le binaire de production n'en contient pas le code.
2. Même en labo : `ENT_ENV` non productif **et** `ENT_VISIO_ENREGISTREMENT=simule`, sinon 503.
3. Le `Dockerfile` refuse un binaire contenant `SERVICE_ENREGISTREMENT_SIMULE`.
4. La purge planifiée tourne sans service : les fichiers à effacer sont signalés au journal technique.

## À fournir pour un enregistrement réel
- LiveKit auto-hébergé (lot VI0) et **LiveKit Egress** isolé (bac à sable Chrome, Redis partagé).
- Un stockage objet privé S3 (Scaleway) avec clés dédiées, chiffrement et effacement.
- Une implémentation de `ent_visio::enregistrement::ServiceEnregistrement` qui respecte la liste d'admission
  (pistes et noms des seuls élèves avec accord), la captation « écran et voix de l'hôte », et l'effacement idempotent.
- L'émission d'URL de lecture courtes après le contrôle de `visio_enregistrement_voir_a`, sans téléchargement.
- Le branchement de l'arrêt automatique à la fermeture de la session (aujourd'hui : geste de l'hôte).
- Décision du DPO sur la base légale et les durées (Q-VI6).
