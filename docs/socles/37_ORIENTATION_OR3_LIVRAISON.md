# Socle 37, lot OR3 : entretiens d'orientation et rencontres obligatoires — livraison

Conception : `37_ORIENTATION.md` §8 ; ORI-150 à 158, R-OR20.

## Ce qui est fait
**Migration 2744** : 3 tables `ent_ori_*` (RLS, gardes SQL, aucune colonne JSON).
- **Entretien** (ORI-150 à 153) : demandé par la **famille** (pour son enfant, autorité parentale) ou un personnel habilité (direction, secrétariat, professeur principal de l'élève) ; un seul entretien en cours par demandeur et par élève ; planifié avec un **responsable** (personnel de l'établissement), une date et un lieu ; tenu avec un **compte rendu minimal** (points abordés, suites convenues, 1 500 caractères) par le responsable ou un gestionnaire ; annulable avant d'être tenu, par le demandeur ou un gestionnaire.
- **R-OR20** : la famille ne lit **jamais les points abordés** ; elle ne lit les **suites convenues** qu'une fois **publiées** (publication unique, irrévocable : la garde SQL l'interdit). La vie scolaire n'a aucun accès. File « à traiter » pour les gestionnaires.
- **Rencontres obligatoires** (ORI-154 à 158) : une **campagne par niveau et par année** (période) crée une rencontre attendue par élève actif du niveau à la date du jour ; rejouable pour les arrivées tardives. Le PP (ou la direction) **propose** une date ; la famille **confirme** ou **décline avec un motif** ; la rencontre est close **faite** (date), **refusée** ou **impossible** (motif obligatoire) ; une rencontre close ne se rouvre pas. Tableau par classe ; le professeur principal ne voit que les élèves de **ses** classes ; effectifs par état par campagne.
- Événements `orientation.entretien_demande`, `.entretien_planifie`, `.entretien_tenu`, `.entretien_annule`, `.rencontres_ouvertes`, `.rencontre_proposee`, `.rencontre_repondue`, `.rencontre_close` (identifiants seulement).

**Droits** : `orientation.gerer` (direction, secrétariat), professeur principal de l'élève, responsable légal pour ses enfants. **Routes** : 14 sous `/orientation/entretiens`, `/orientation/rencontres`, `/orientation/eleves/{id}/…`.

## Choix par défaut (D-069)
1. Pas de créneau du socle 19 : date et lieu saisis à la main.
2. Entretien avec la psychologue (ORI-160, 161) : dépend du socle 36, non codé ; le fil de parcours n'affichera rien d'elle par défaut (R-OR21).
3. Réunion collective par classe (ORI-159) et délégation d'un PP absent (ORI-162) : lots suivants.
4. Demande par l'élève lui-même : non ouverte (famille et personnel seulement) ; à ouvrir avec le carnet (OR4).
5. Notification des familles (proposition de rencontre, suites publiées) : portée par le lot de communication.
