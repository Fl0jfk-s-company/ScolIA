# Socle 5 — écrans web « Matières et offre d'enseignements » (S5) : livraison

**Niveau :** *implémenté + testé en natif* (modèle d'écran, alignement JSON avec le serveur) ; **non validé par Florian ; non prêt pilote** ; parcours navigateur (clavier, 375 px, axe-core) et test contre le vrai backend **non faits** dans ce lot.
**Écran :** `/web/referentiel/offre` (sixième section du référentiel, `SECTIONS`). Routes serveur déjà versées (`structure_offre.rs`), inchangées.

## Ce qui est fait
- **Matières** : liste (filtre texte sans accents, famille, archivées), création (code non modifiable ensuite), modification (seuls les champs changés partent ; vider un champ facultatif l'efface), archivage et restauration.
- **Offre de l'année** : choix de l'année (courante par défaut), liste triée (ordre puis code), modalité, admission, public, effectifs suivis / en attente / capacité, « Complète », état, motif de fermeture.
- **Fermer une offre** en deux temps : aperçu (rien n'est écrit) puis confirmation ; toute modification du motif ou de la date invalide l'aperçu. L'aperçu ne montre que des nombres : la liste d'élèves renvoyée au gestionnaire par le serveur n'est pas reprise dans le type du frontend. **Rouvrir** une offre fermée.
- Boutons d'écriture selon `referentiel.gerer` (moteur) ; le serveur reste juge (403 affiché).
- Types partagés `ent-types::structure_offre` ; test d'alignement dans `ent-api/src/structure_offre.rs`.

## Hors de ce lot (écrans à venir)
Création et modification d'une offre (cibles niveaux / MEF, groupes), prérequis, règles de choix, incompatibilités, enseignements suivis par un élève (décisions, historique, incohérences, reprise), cours (`structure_cours`), groupes (`structure_groupes`), calendrier (`structure_calendrier`), grilles et périodes (`structure_periodes`).
