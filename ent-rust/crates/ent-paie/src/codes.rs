//! Les paramètres que le moteur lit. **Aucune valeur** : seulement les codes, leur unité et leur dimension (`cle`).
//! Les valeurs sont celles du référentiel de RH11 (R-RH53). `ent-db` vérifie que son catalogue contient tous ces codes.
//!
//! Unités : `centimes`, `millioniemes` (1 000 000 = 100 %, ou coefficient 1), `nombre`.

/// (code, unité, dimension `cle` attendue : vide si le paramètre n'en a pas).
pub const NATIONAUX: &[(&str, &str, &str)] = &[
    ("plafond_ss_mensuel", "centimes", ""),
    ("plafond_ss_horaire", "centimes", ""),
    ("smic_horaire", "centimes", ""),
    ("heures_temps_plein_mensuelles", "nombre", ""),
    ("pss_multiple_t2", "millioniemes", ""),
    ("pss_multiple_chomage", "millioniemes", ""),
    ("pss_multiple_csg", "millioniemes", ""),
    ("rgdu_tmin", "millioniemes", ""),
    ("rgdu_tdelta_moins_50", "millioniemes", ""),
    ("rgdu_tdelta_50_et_plus", "millioniemes", ""),
    ("rgdu_puissance", "millioniemes", ""),
    ("rgdu_seuil_smic", "millioniemes", ""),
    // SMIC retenu par la réduction générale (celui du 1er janvier, toute l'année), distinct du SMIC en vigueur.
    ("rgdu_smic_horaire", "centimes", ""),
    // Part maximale de la cotisation AT/MP sur laquelle la réduction s'impute (CSS, art. D241-2-4).
    ("rgdu_at_mp_max", "millioniemes", ""),
    // Coefficient maximal de la réduction imputable sur la retraite complémentaire (6,01 %).
    ("rgdu_retraite_compl_max", "millioniemes", ""),
    // Apprentis sous contrat antérieur au 1er mars 2025.
    ("apprenti_seuil_smic_anterieur", "millioniemes", ""),
    // Exonération annuelle d'impôt des apprentis et stagiaires (SMIC annuel).
    ("exoneration_ir_apprenti_plafond", "centimes", ""),
    ("taux_csg_deductible", "millioniemes", ""),
    ("taux_csg_non_deductible", "millioniemes", ""),
    ("taux_crds", "millioniemes", ""),
    ("abattement_csg_crds", "millioniemes", ""),
    ("taux_vieillesse_plafonnee_sal", "millioniemes", ""),
    ("taux_vieillesse_plafonnee_pat", "millioniemes", ""),
    ("taux_vieillesse_deplafonnee_sal", "millioniemes", ""),
    ("taux_vieillesse_deplafonnee_pat", "millioniemes", ""),
    ("taux_maladie_pat", "millioniemes", ""),
    ("taux_maladie_pat_haut", "millioniemes", ""),
    ("seuil_maladie_pat_smic", "millioniemes", ""),
    ("taux_allocations_familiales_pat", "millioniemes", ""),
    ("taux_allocations_familiales_pat_haut", "millioniemes", ""),
    ("seuil_allocations_familiales_smic", "millioniemes", ""),
    ("taux_chomage_pat", "millioniemes", ""),
    ("taux_ags_pat", "millioniemes", ""),
    // cle : t1, t2, ceg_t1, ceg_t2, cet
    (
        "taux_retraite_compl_sal",
        "millioniemes",
        "t1 t2 ceg_t1 ceg_t2 cet",
    ),
    (
        "taux_retraite_compl_pat",
        "millioniemes",
        "t1 t2 ceg_t1 ceg_t2 cet",
    ),
    ("taux_apec_sal", "millioniemes", ""),
    ("taux_apec_pat", "millioniemes", ""),
    ("taux_fnal_moins_50", "millioniemes", ""),
    ("taux_fnal_50_et_plus", "millioniemes", ""),
    ("taux_csa", "millioniemes", ""),
    ("taux_formation_moins_11", "millioniemes", ""),
    ("taux_formation_11_et_plus", "millioniemes", ""),
    ("taux_dialogue_social", "millioniemes", ""),
    ("taux_cpf_cdd", "millioniemes", ""),
    ("seuil_effectif_11", "nombre", ""),
    ("seuil_effectif_50", "nombre", ""),
    ("apprenti_seuil_smic", "millioniemes", ""),
    ("stagiaire_taux_franchise", "millioniemes", ""),
    ("hs_reduction_sal_taux", "millioniemes", ""),
    ("hs_exoneration_ir_plafond", "centimes", ""),
    ("contingent_heures_sup", "nombre", ""),
    // Solde de tout compte : lu seulement quand le bulletin porte une assiette de contribution sur une rupture.
    ("contribution_rupture_taux", "millioniemes", ""),
    // cle : borne basse en euros de la base mensuelle (0, 1591, …)
    ("grille_neutre_pas", "millioniemes", "borne basse en euros"),
    // cle : code de classification
    ("ccn_minimum_hierarchique", "centimes", "classification"),
    // cle : ancienneté en années à partir de laquelle le taux s'applique (3, 6, …)
    (
        "ccn_prime_anciennete",
        "millioniemes",
        "ancienneté en années",
    ),
];

/// Paramètres propres à l'employeur : (code, unité). `prevoyance_*` : cle `cadre` ou `non_cadre`.
pub const EMPLOYEUR: &[(&str, &str)] = &[
    ("taux_at_mp", "millioniemes"),
    ("versement_mobilite_taux", "millioniemes"),
    ("effectif_moyen", "nombre"),
    ("prevoyance_taux_sal", "millioniemes"),
    ("prevoyance_taux_pat", "millioniemes"),
    ("mutuelle_part_pat", "centimes"),
    ("mutuelle_montant_sal", "centimes"),
];
