# Socle 37, lot OR2 : plan par niveau, activités, public, inscriptions, pointage — livraison

Conception : `37_ORIENTATION.md` §7, §24.1 ; ORI-101, 104, 120 à 129.

## Ce qui est fait
**Migration 2742** : 5 tables `ent_ori_*` (RLS, gardes SQL, aucune colonne JSON).
- **Plan par niveau** (ORI-101, 104) : objectifs et demi-journées prévues (0 à 40, préréglage des paramètres de l'année) ; version optimiste ; **trous signalés** (niveau sans activité) ; reprise du plan d'une année sur l'autre sans rien écraser.
- **Activité** : brouillon → publiée → tenue ou annulée ; titre, description, horaires, lieu, capacité ; compte ou non comme demi-journée (défaut du type) ; une activité tenue ou annulée ne se réécrit plus (garde SQL).
- **Public** : niveau, classe, groupe ou élève. Pour une activité **imposée**, les participants sont **calculés à la date de l'activité** (affectation du jour, élève actif, non sorti) à la publication et recalculés à chaque changement de public ou d'horaire ; ceux qui sortent du public sont retirés sans être supprimés, jamais si leur présence est déjà pointée.
- **Volontaires** : capacité obligatoire, **liste d'attente**, le premier en attente prend la place à une désinscription.
- **Encadrants** : ajout et retrait ; ils pointent la présence (présent, absent, excusé) ; jamais pour un élève en attente.
- **Élèves sans activité** (ORI-128) : élèves d'un niveau sans aucune présence pointée dans l'année.
- Événements `orientation.plan_maj`, `.activite_creee`, `.activite_publiee`, `.activite_tenue`, `.activite_annulee`, `.participation` (identifiants seulement).

**Droits** : `orientation.gerer` (direction, secrétariat). Le pointage est ouvert en plus aux encadrants de l'activité. **Routes** : 16 sous `/orientation/plan`, `/orientation/activites/…`, `/orientation/niveaux/{id}/sans-activite`.

## Choix par défaut (D-069)
1. Pas de réservation de salle (socle 19) ni de lien avec les séances touchées (socle 10) : ports à ajouter quand ces socles existent.
2. Pas d'intervenants extérieurs ni d'inscription par l'élève ou la famille lui-même : inscription faite par les gestionnaires.
3. Notification des familles à la publication : hors lot, portée par le lot de communication.
