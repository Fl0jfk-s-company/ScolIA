# Livraison : salles et matériel (socle 44, paquet 27)

Migrations 7859 et 7861.

## Fait
- RM4 : un signalement peut désigner la salle par son code (`SALLE:<code>`), lu par les applications ou saisi sur le web.
  Le gestionnaire du matériel ferme la salle depuis la demande (indisponibilité de 90 jours au plus) et la rouvre avec un
  constat. Planche PDF des codes à afficher.
- RM0 (RRM-02) : `POST /salles` et la modification depuis l'emploi du temps demandent le droit du référentiel ; la saisie
  courte passe par le référentiel (site, journal).
- RM1 : sous-catégories propres à l'établissement, rangées dans les familles fournies (barèmes et durées inchangés).
- RM5 : badges d'accès, désactivation demandée puis notée faite ; un badge perdu attend sa désactivation.

## Reste
- RM1 : modèles (prix, durée d'usage, fournisseur), lots en quantité.
- RM4 : photo, envoi à la collectivité, liste du jour de l'agent au mobile.
- RM5 : états des lieux, rappel des badges au départ d'un agent.
- RRM-03 : le port de disponibilité des salles n'est toujours pas consulté au changement de salle.
- Application Android (module `app`) et iOS non compilées ici ; seul le cœur Android est testé.
