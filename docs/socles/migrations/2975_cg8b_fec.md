**2975** `cg8b_fec` (exports FEC conservés : numéro continu par exercice, contenu et empreinte SHA-256 figés, annulation tracée ; gestes `fec_enregistre`, `fec_retelecharge`, `fec_annule` ajoutés à la liste fermée du journal, relue dans la contrainte courante). Précède 2980 dans le tableau de `migrate.rs` (règle 38). Compteur RLS (règle 28) : +1 (`ent_cg_fec`). Additive et rejouable.

**2976** `cg13a_cloture` (aucune table : gestes `a_nouveaux_generes` et `exercice_cloture` ajoutés à la liste fermée du journal, relue dans la contrainte courante). Précède 2980 dans le tableau de `migrate.rs` (règle 38). Compteur RLS (règle 28) : inchangé. Additive et rejouable.

**2977** `cg13b_etats_annuels` (comptes annuels : `ent_cg_etat_annuel` en versions de travail puis figés, `ent_cg_etat_annuel_ligne` avec colonne N-1 ; déclencheurs d'immuabilité ; gestes `etats_annuels_generes`, `etats_annuels_figes`). Précède 2980 dans le tableau de `migrate.rs` (règle 38). Compteur RLS (règle 28) : +2. Additive et rejouable.

**2978** `cg11_cles_unites` (clés de répartition `ent_cg_cle_repartition` et `ent_cg_cle_part`, unités d'œuvre `ent_cg_unite_oeuvre` ; gestes `cle_repartition_definie`, `cle_repartition_appliquee`, `unite_oeuvre_saisie`). Précède 2980 dans le tableau de `migrate.rs` (règle 38). Compteur RLS (règle 28) : +3. Additive et rejouable.

**2979** `cg16a_sceaux` (sceaux d'inaltérabilité `ent_cg_sceau` et `ent_cg_sceau_tete`, ajout seul par déclencheur ; gestes `sceau_pose`, `sceaux_controles`). **Dernière migration de la plage du socle 48 (2960–2979)** : 2976 a servi à CG13a faute de CG14 (bloqué). Précède 2980 dans le tableau de `migrate.rs` (règle 38). Compteur RLS (règle 28) : +2. Additive et rejouable.
