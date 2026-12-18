# Socle 34 santé, écrans SW5 « consignes de santé » : livraison (2026-12-07)

Serveur : lot S2c (`34_SANTE_S2C_LIVRAISON.md`), inchangé. Écran : `/web/sante/consignes`.

## Ce que fait l'écran
- **Consignes du jour** par audience (restauration, professeurs, sorties, internat de nuit, AESH « mes élèves ») : élèves, consignes (instructions du catalogue fermé), trousses (lieu, état, conservation). Les élèves à fiche protégée ne sont que **comptés** (« N autre(s) élève(s) : voir l'infirmerie »). Une audience refusée est dite, sans page d'erreur.
- **Consignes d'un élève** : recherche puis lecture ; le cercle de soins voit aussi la source, le motif et l'historique, et peut **retirer** (confirmation, daté, une fois).
- **Publier une consigne sans PAI** (cercle) : élève, consigne du catalogue, audiences permises pour cette consigne (les autres sont grisées), motif codé, dates ; trois mois au plus, fin obligatoire, pas dans le passé. Le serveur reste juge.

## Choix
- Types lus en JSON (`ent-web-api/src/sante_consignes.rs`) : les DTO de S2c vivent dans `ent-db`.
- Aucun texte libre ni nom de maladie à l'écran : libellés du serveur et listes fermées copiées (test sans nom de maladie).
- Hors périmètre, pour un lot ultérieur : consignes tirées d'un PAI (version signée, S3), trousses (inventaire, péremption), protocoles, fiche d'urgence v2, export CSV de la restauration.
- Entrée de menu « Consignes de santé » avec celle des inaptitudes (mêmes droits).

## Tests
Modèle d'écran natif (10 tests : publication, audiences non prévues, motif et fin de trois mois, passé, retrait, échéance des trousses, libellés). Format, Clippy `-D warnings` (SSR et wasm32) et tests unitaires verts en local ; pas de test contre le backend ni de parcours navigateur.
