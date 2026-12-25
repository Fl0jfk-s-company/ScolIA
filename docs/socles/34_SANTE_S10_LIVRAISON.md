# Socle 34 santé, lot S10 « Messagerie de l'infirmerie » : livraison

**Conception de référence :** `34_SANTE.md` §10.15 ; SAN-271 ; R-S34 ; point ouvert Q-M21 (avis du DPO).
**Migration :** aucune. La boîte « infirmerie » (C3, jamais déclassable) existe déjà dans la messagerie (socle 16, lot M3, migration 485) ; le lot ne stocke aucun contenu de santé.

| Besoin | Ce que fait ScolIA |
|---|---|
| Membres = cercle de soins (R-S34) | `POST /sante/messagerie/aligner` (direction, gestion du cercle) : crée la boîte si besoin (accueil = avertissement) et désigne, aux dates du cercle, infirmier, remplaçante et médecin qui n'y sont pas. Rejouable. `GET /sante/messagerie/etat` (direction ou cercle) : cercle, manquants, membres hors cercle (signalés, jamais retirés en silence). |
| Avertissement permanent | `GET /sante/messagerie/avertissement` : « Pas de détail médical ici… », en N-0 et N-1. |
| Lint doux | `POST /sante/messagerie/verifier` : un mot de santé donne un rappel, **jamais un refus** ; le texte n'est ni stocké ni tracé. |
| Invisible de la vie scolaire, de la direction et des parents (fils) | Hérité de la boîte C3 du socle 16 (membres seulement) ; le lot n'ajoute aucune lecture de fil. |

## Défauts prudents (D-069)
- **Pas de nouvelle action de droits** : alignement et état par `sante.cercle.gerer` (direction) ; l'état est lu aussi par le cercle.
- **Hors lot** : stockage des fils au cabinet en N-2 (S5, hébergement HDS absent) ; rendez-vous par créneau sans motif (socle 19, absent) ; l'écriture discrète de l'élève (SAN-271) passe par la messagerie du socle 16 ; le lint s'y branchera quand son éditeur appellera `/sante/messagerie/verifier`.
- Q-M21 : le stockage des messages en base principale reste **soumis à l'avis du DPO**.
