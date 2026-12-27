# Socle 50, paquet L35 : premier degré (livraison)

**Date :** 2026-12-26. **Branche :** `claude/premier-degre-l35` (sur `claude/paie-c1-suite`). **Migrations :** 7620 et 7621 (plage 7620 à 7649).

## Ce qui change
| Sujet | Livré |
|---|---|
| Jours sans classe | L'appel est refusé un jour férié, de vacances ou de fermeture (calendrier de l'établissement, ou du site). |
| Tableau de l'école | `GET /ecoles/tableau` : par classe, l'appel du matin et de l'après-midi (fait, en cours, à faire, en retard), et les élèves dont les absences sans motif légitime atteignent le seuil. Le professeur n'y voit que ses classes. Web, Android, iOS. |
| Heure limite | Réglable par école (défaut 9 h 30 et 14 h 30) sur l'écran « Écoles ». |
| Livret | Période « Bilan de fin de cycle » ; livret en PDF (famille : périodes visées ; équipe : une période visée). |
| Cahier journal | « Reprendre la semaine précédente » (web, Android, iOS). |
| Commune | Écran de la convention, sans laquelle la liste communale est refusée. |
| Alerte d'appel en retard | Passé l'heure limite, les enseignants de la classe reçoivent un avis (ENT et push), puis le directeur 30 minutes après. Une seule fois par demi-journée. Réglable par école (coché par défaut). Contrôle toutes les 10 minutes. |
| Mot aux familles | Depuis le tableau de l'école, avec le mot de classe de la messagerie. Web, Android, iOS. |
| Photos de classe | Publiées par qui tient la classe, vues des seules familles de la classe. Un élève désigné doit avoir une autorisation d'image valide (usage « fil de classe »), et la personne atteste qu'aucun autre enfant n'est reconnaissable. Métadonnées retirées. Accord retiré : la photo disparaît côté familles. Retrait : fichier effacé. 200 par classe. Web, Android, iOS. |
| ATSEM | Écran « Ma classe » : prénoms et noms de ses élèves, rien d'autre. Web seulement. |

## Ce qui n'est pas fait (et pourquoi)
- Passage de niveau dans ONDE : le niveau de chaque élève n'est pas enregistré (seulement celui de la classe).
- Écran ATSEM sur mobile (les applis ne connaissent pas cette fonction), mission « directeur d'école ».
- Les élèves reconnaissables d'une photo sont déclarés par la personne : aucune reconnaissance automatique.
- Les applications Android et iOS ne sont pas compilées dans cet environnement (le cœur Android est essayé, iOS ne l'est pas).
