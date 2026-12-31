# Socle 14 : livraison AS6, AS7, AS14 et début d'AS1 (accès, main courante, bilan, appelant)

**Codé et testé avec base** (`recette_surete_as10`, 7 cas, base neuve). Web. Pas de mobile.

- **AS6** (migration 2286) : accès refusés (la direction saisit, l'accueil ne voit que la consigne ; un visiteur au même
  nom déclenche une alerte à la direction, jamais un refus automatique), accès temporaires des prestataires avec
  pointage des intervenants, posture de vigilance.
- **AS7** (migration 7842 (après 7830 qui crée la main courante)) : la direction qualifie un fait (proposition, rien n'est créé ailleurs), prépare le
  récapitulatif « Faits établissement » et exporte la main courante (rôles sans noms, lecture journalisée).
- **AS14** : bilan des douze derniers mois, en nombres seulement, pour la direction (`GET /accueil/pilotage`).

- **AS1** (ACS-331, migration 7841) : « Qui appelle ? » retrouve une personne du dossier par son numéro, sans afficher
  de coordonnées ; les élèves protégés ne sont pas nommés ; lecture journalisée.

## Non fait
- AS1 : déclaration à confirmer et rappel, fratrie, professeurs absents et séances annulées pour l'accueil, relève de
  poste, message à transmettre.
- AS4 (liste du jour, correction de remise), AS11 (exercices planifiés), carte d'élève (14 AS5 / 11 MB10).
- Fiche 11 : codes de rattachement famille et élève (socle 9, à concevoir), traductions, contrastes sur appareil.
- AS6 : rattachement à une personne connue, alerte du soir, livraisons, badges.
- AS7 : faits concernant un élève (la main courante ne désigne pas d'élève), entrée depuis un autre socle.
- AS14 : purge complète, droit d'accès, détection de localisations répétées, AIPD (requise avant usage réel).
- AS8 : l'escalade automatique reste simulée (R-AC32 de la conception).
