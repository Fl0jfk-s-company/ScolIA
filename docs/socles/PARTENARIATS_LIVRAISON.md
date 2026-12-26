# Partenariats et offres — livraison

Branche `claude/project-thread-gpvgzb`, migration `6822_partenariats.sql`.

## Fait
- Équipe (`periscolaire.gerer`) : offres (fiche, niveaux visés, places, période, questions, engagement, signature,
  adresses prévenues), publication, réunions et créneaux, inscriptions (validation, paiement, créneau, mot à la
  famille), inscription par classes (200 au plus), export tableur sans formule.
- Public : catalogue et fiche des offres publiées, sans donnée personnelle.
- Famille : inscription d'un enfant du compte, choix et changement de créneau, annulation, suivi ; courriels de
  confirmation avec fichier d'agenda.
- Élèves protégés : ni nommés ni exportés à un agent tiers (« N élève(s) non affiché(s) »), pas inscrits par lot.
- Mobile : la famille suit et annule ses inscriptions ; non compilé ici (à vérifier par la CI).

## Écarts voulus avec `main`, à reprendre si Florian le demande
- Lien secret pour que le partenaire consulte ses inscrits.
- Parcours en étapes composables par offre.
- Accès des familles sans compte, par courriel et code.
- Dépôt de pièces par les familles, pièces jointes et logo sur la fiche.
- Paiement en ligne : seul l'état du paiement est suivi.
