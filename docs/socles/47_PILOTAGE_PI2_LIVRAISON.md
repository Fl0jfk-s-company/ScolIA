# Socle 47 (pilotage), lot PI2 — tableaux de bord par profil : livraison (serveur)

**Date :** 2026-12-08. **Branche :** `claude/project-thread-ogx09k-pi2`, **empilée sur la PR 411** (PI3 : calcul, porte unique). **Migration :** **2946** (modèles de tableau, tuiles, épingles), en fin de `MIGRATIONS` (règle 38) ; compte RLS : +3. Aucun droit nouveau (`pilotage.lire`, `pilotage.parametrer`). Serveur seulement, pas prêt pilote.
**Conception :** `47_PILOTAGE.md` §10, §27.4 ; R-PI1, R-PI7, R-PI26, R-PI31.

## Livré
* **Modèles de tableau par profil** (direction, adjoint, CPE, secrétariat, gestion, professeur, inclusion, DPO) : composition en tuiles (un indicateur du catalogue, largeur 4, 6, 8 ou 12 sur la grille de 12, 20 tuiles au plus, sans doublon). Un profil sans modèle d'établissement prend le **modèle par défaut du code** (indicateurs V1 déjà au catalogue ; un profil dont les indicateurs n'existent pas encore reçoit un tableau vide, jamais une tuile à zéro). `pilotage_modele_definir` / `pilotage_modele_reinitialiser` (droit `pilotage.parametrer` ; seuls les indicateurs visibles sont admis : ni réservés au service, ni masqués).
* **`pilotage_tableau`** (droit `pilotage.lire`) : tuiles du modèle puis épingles de la personne ; valeurs lues **uniquement** par la porte unique `pilotage_valeur` (secret statistique inchangé, date de calcul portée par chaque valeur). Une tuile sans valeur (indicateur masqué, absent, pas encore calculé) est « indisponible » (`valeurs: None`), jamais zéro (R-PI26) ; cases masquées restent signalées comme telles par la porte unique (R-PI31).
* **Épingles personnelles** `pilotage_epingler` / `pilotage_desepingler` : propres à la personne (invisibles des autres), idempotentes, indicateur disponible exigé, 12 au plus.
* **Journal des consultations de tableau** : une ligne `tableau.<profil>` dans `ent_pil_consultation` (PI0, ajout seul), sans valeur ni nom.
* Registre : modèles et tuiles = configuration de l'établissement ; épingles = données personnelles.

## Hors du lot
Droit de voir un profil selon le rôle de la personne (aujourd'hui tout détenteur de `pilotage.lire` peut demander n'importe quel profil : les valeurs restent soumises au secret statistique), abonnement au résumé, commentaires de contexte, comparaison N-1, tuile de synthèse du socle 29, liens « ouvrir dans », mode discret, routes et écrans (Leptos), mesures `ent-obs`.
