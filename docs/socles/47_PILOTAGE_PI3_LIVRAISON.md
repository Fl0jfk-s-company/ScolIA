# Socle 47 (pilotage), lot PI3 — calcul, valeurs et porte unique : livraison

**Date :** 2026-12-08. **Branche :** `claude/project-thread-ogx09k-pi3`, **empilée sur la PR 410** (PI1 : catalogue, paramètres, périodes). **Migrations :** **2943** (calculs, valeurs, file à recalculer) et **2944** (instantanés figés), en fin de `MIGRATIONS` (règle 38) ; compte RLS : +5. Aucun droit nouveau (`pilotage.lire`, `pilotage.parametrer` de PI1). Serveur seulement, pas prêt pilote.
**Conception :** `47_PILOTAGE.md` §8.1, §24, §27.3, §27.4 ; R-PI4, R-PI5, R-PI7, R-PI8, R-PI18.

## Livré
* `pilotage_ecrire_calcul` (appelé par le worker, jamais par un utilisateur) : applique le seuil primaire, le complément, puis le **masquage secondaire** quand les cellules forment un tableau à deux axes (une ligne ou colonne non protégeable voit toutes ses cases publiables masquées), **stocke l'état de diffusion** ; refuse une période plus fine que celle de l'indicateur, un indicateur réservé au service (S2), une cellule en double. Idempotent : une cellule recalculée remplace l'ancienne ; la période sort de la file « à recalculer ».
* **Porte unique** `pilotage_valeur` (droit `pilotage.lire`) : seule lecture de `pil_valeur` (test d'architecture `aucune_autre_lecture_de_pil_valeur`). L'état stocké est **revérifié avec le seuil actuel** (un k relevé après le calcul masque aussitôt) ; jamais un nombre ni un effectif pour une cellule masquée, incomplète ou sans objet ; un taux est arrondi selon l'effectif ; chaque valeur porte la date de son calcul (R-PI7). Un indicateur masqué par l'établissement est introuvable.
* **Source incomplète** : état `incomplet`, jamais de lissage silencieux (R-PI8). Effectif nul : `sans_objet`.
* File « à recalculer » : `pilotage_marquer_a_recalculer`, `pilotage_a_recalculer` (idempotente, ordre d'arrivée).
* **Instantanés figés** `pilotage_instantane_figer` (droit `pilotage.parametrer`) : copie en lignes de ce que rend la porte unique, **sans valeur pour une cellule masquée** (contrainte de base) ; ni modification ni suppression (déclencheurs, TRUNCATE compris) ; un nouveau calcul ne les touche pas (R-PI18). Refuse une période sans valeur.
* Registre : valeurs, calculs et file sont reconstructibles (purge à la restauration puis recalcul) ; instantanés conservés.

## Hors du lot
Ports des socles (PI4) qui fournissent les cellules, worker de nuit et consommateur d'événements (§24.1 et §24.2), comparaison N-1, mois arrêtés branchés sur le socle 12, **journal des consultations de tableaux** (PI2 ; le journal du copilote est en PI0), journalisation en ajout seul des changements de paramètres (réserve de contre-revue de PI1, à faire en PI2), mesures `ent-obs`, événement `pilotage.instantane_fige`, routes et écrans.
