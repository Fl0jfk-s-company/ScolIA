# Socle 37, lot OR10 : tableaux de pilotage et fil de parcours — livraison

Conception : `37_ORIENTATION.md` §14 ; ORI-350 à 352. **Aucune migration** : lecture seule des tables des lots OR2 à OR9.

## Ce qui est fait
- **Tableau du professeur principal** (ORI-351) : par élève de ses classes (tout l'établissement pour un gestionnaire) : rencontre obligatoire, activités manquées (absences non excusées aux activités tenues), carnet partagé récent (30 jours ; **jamais le carnet privé**), vœux et saisie Affelnet, admission, fiche Avenir, sans-solution, réorientation en cours ; filtre **« à relancer »** (rencontre attendue ou proposée, saisie Affelnet à faire, suivi sans solution ouvert).
- **Tableau de la direction** (ORI-350) : par niveau, élèves, demi-journées prévues et tenues, rencontres attendues et faites, saisies Affelnet, fiches Avenir validées et reportées, avis du chef à donner, sans-solution ouverts. Direction seule (`orientation.parametrer`) ; agrégats par niveau, aucun détail par élève.
- **Fil de parcours** (ORI-352) : chronologie de toutes les années (activités, entretiens tenus, rencontres faites, carnet, résultats d'affectation, admission, réorientation, devenir), **titres neutres**. Élève : tout le sien ; équipe : le carnet partagé avec l'équipe ; famille d'un mineur : le carnet partagé avec elle ; **la fiche Avenir n'y figure pas** (R-OR18). Jamais de carnet privé pour l'équipe ou la famille.

**Routes** : 3 sous `/orientation/tableau/…` et `/orientation/fil`.

## Choix par défaut (D-069)
1. Vœux et décisions (socle 23), stages (39), résultats d'examen (38) : absents du fil tant que leurs ports n'existent pas.
2. Calendrier personnel (ORI-353), mobile, IA (ORI-354 à 359) : lots OR11 et suivants.
3. « Demi-journées tenues » compte les activités tenues qui comptent comme demi-journée et ciblent le niveau ; le décompte par élève viendra avec le socle des absences.
