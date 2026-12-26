# Socle 50, paquet L35 : premier degré (livraison)

**Date :** 2026-12-26. **Branche :** `claude/premier-degre-l35` (sur `claude/paie-c1-suite`). **Migration :** 7620 (plage 7620 à 7649).

## Ce qui change
| Sujet | Livré |
|---|---|
| Jours sans classe | L'appel est refusé un jour férié, de vacances ou de fermeture (calendrier de l'établissement, ou du site). |
| Tableau de l'école | `GET /ecoles/tableau` : par classe, l'appel du matin et de l'après-midi (fait, en cours, à faire, en retard), et les élèves dont les absences sans motif légitime atteignent le seuil. Le professeur n'y voit que ses classes. Web, Android, iOS. |
| Heure limite | Réglable par école (défaut 9 h 30 et 14 h 30) sur l'écran « Écoles ». |
| Livret | Période « Bilan de fin de cycle » ; livret en PDF (famille : périodes visées ; équipe : une période visée). |
| Cahier journal | « Reprendre la semaine précédente » (web, Android, iOS). |
| Commune | Écran de la convention, sans laquelle la liste communale est refusée. |

## Ce qui n'est pas fait (et pourquoi)
- Alerte envoyée à l'enseignant quand l'appel est en retard : le retard se lit au tableau, aucune notification n'est envoyée.
- Passage de niveau dans ONDE : le niveau de chaque élève n'est pas enregistré (seulement celui de la classe).
- Mot aux familles et photo de classe, rôle ATSEM (liste de classe sans dossier), mission « directeur d'école ».
- Les applications Android et iOS ne sont pas compilées dans cet environnement (le cœur Android est essayé, iOS ne l'est pas).
