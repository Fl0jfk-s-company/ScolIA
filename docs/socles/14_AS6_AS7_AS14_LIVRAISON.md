# Socle 14 : livraison AS6, AS7, AS14 (accès, main courante, bilan)

**Codé et testé avec base** (`recette_surete_as10`, 6 cas). Web. Pas de mobile.

- **AS6** (migration 2286) : accès refusés (la direction saisit, l'accueil ne voit que la consigne ; un visiteur au même
  nom déclenche une alerte à la direction, jamais un refus automatique), accès temporaires des prestataires avec
  pointage des intervenants, posture de vigilance.
- **AS7** (migration 2287) : la direction qualifie un fait (proposition, rien n'est créé ailleurs), prépare le
  récapitulatif « Faits établissement » et exporte la main courante (rôles sans noms, lecture journalisée).
- **AS14** : bilan des douze derniers mois, en nombres seulement, pour la direction (`GET /accueil/pilotage`).

## Non fait
- AS6 : rattachement à une personne connue, alerte du soir, livraisons, badges.
- AS7 : faits concernant un élève (la main courante ne désigne pas d'élève), entrée depuis un autre socle.
- AS14 : purge complète, droit d'accès, détection de localisations répétées, AIPD (requise avant usage réel).
- AS8 : l'escalade automatique reste simulée (R-AC32 de la conception).
