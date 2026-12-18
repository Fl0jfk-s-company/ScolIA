use sqlx::PgPool;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MigrateError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// Une migration déjà appliquée a changé : son empreinte ne correspond plus à celle du registre.
    #[error("migration « {nom} » modifiée depuis son application (empreinte en base {en_base}, dans le fichier {fichier}) : une migration appliquée ne se modifie plus, ajouter une nouvelle migration")]
    FichierModifie { nom: String, en_base: String, fichier: String },
}

/// Une migration : (nom du fichier sans extension, texte). Le nom est la clé du registre des migrations
/// appliquées (`ent_migration_appliquee`).
macro_rules! m {
    ($nom:literal) => {
        ($nom, include_str!(concat!("../../../migrations/", $nom, ".sql")))
    };
}

pub const MIGRATIONS: &[(&str, &str)] = &[
    m!("001_ent_socle"),
    m!("002_drop_effectif_doublon"),
    m!("003_ent_absence"),
    m!("004_absence_reshape"),
    m!("005_ent_auth"),
    m!("006_ent_eleve_periodes"),
    m!("007_ent_foyer_liens"),
    m!("008_ent_matiere_note"),
    m!("009_ent_appel"),
    m!("010_absence_justif"),
    m!("011_absence_decisions"),
    m!("012_absence_signal"),
    m!("013_absence_motif_etab"),
    m!("014_eleve_compte"),
    m!("015_dossier_eleve"),
    m!("016_eleve_documents"),
    m!("017_eleve_repas_bourses"),
    m!("018_eleve_continuum"),
    m!("019_vs_sanctions"),
    m!("020_vs_carnet"),
    m!("021_edt_creneau_appel"),
    m!("022_note_periode_devoir"),
    m!("023_messagerie"),
    m!("024_facturation"),
    m!("025_encaissements"),
    m!("026_echeances"),
    m!("027_quittances"),
    m!("028_reinscription_doc_exigences"),
    m!("029_reinscription_acompte"),
    m!("030_sepa"),
    m!("031_sepa_rejet_motif"),
    m!("032_fac_rappels"),
    m!("033_echeance_bourse"),
    m!("034_repas_dispense"),
    m!("035_absence_signal_workflow"),
    m!("036_repas_passage_badge"),
    m!("037_msg_accuse"),
    m!("038_msg_piece"),
    m!("039_eleve_invitation"),
    m!("040_infirmerie_passage"),
    m!("041_psy_entretien"),
    m!("042_edt_exception"),
    m!("043_absence_signal_alerte_famille"),
    m!("044_carnet_notif_famille"),
    m!("045_fiche_sante"),
    m!("046_psy_rdv"),
    m!("047_msg_modele_archive"),
    m!("048_edt_semaine_ab"),
    m!("049_cahier_texte"),
    m!("050_msg_priorite_dossier"),
    m!("051_psy_dossier"),
    m!("052_pai"),
    m!("053_pai_piece"),
    m!("054_vs_commission"),
    m!("055_mail_outbox"),
    m!("056_note_appreciation"),
    m!("057_sms_telephone"),
    m!("058_push_devices"),
    m!("059_bank_object"),
    m!("060_edt_import"),
    m!("061_signal_commission"),
    m!("062_sortie_autorisation"),
    m!("063_sortie_regle_niveau"),
    m!("064_sortie_regle_regime"),
    m!("065_sortie_site_edt"),
    m!("066_internat"),
    m!("067_dispense_vs"),
    m!("068_journal_modif"),
    m!("069_alerte_cpe"),
    m!("070_doc_a_signer"),
    m!("071_conseil_classe"),
    m!("072_info_comp"),
    m!("073_vacances"),
    m!("074_menu_cantine"),
    m!("075_quotient_tva"),
    m!("076_param_salle"),
    m!("077_filiere_voeu"),
    m!("078_inscription_iban"),
    m!("079_tarif_conso"),
    m!("080_absence_rh"),
    m!("081_edition_vs"),
    m!("082_stage"),
    m!("083_edt_contrainte"),
    m!("084_auth_guard"),
    m!("085_auth_reset"),
    m!("086_annonce"),
    m!("087_retard"),
    m!("088_competence"),
    m!("089_passkey"),
    m!("090_oidc"),
    m!("091_journal_ajout_seul"),
    m!("092_referentiel_scolaire"),
    m!("093_passkey_par_personne"),
    m!("094_limitation_debit"),
    m!("095_session_assurance"),
    m!("096_etablissement_domaines"),
    m!("097_recuperation_passkey"),
    m!("098_roles_parametrables"),
    m!("099_oidc_securite"),
    m!("100_rls_pilote"),
    m!("102_outbox"),
    m!("110_referentiel_structure"),
    m!("111_classe_id"),
    m!("112_classe_id_rattachement"),
    m!("120_personne"),
    m!("121_lien_autorite"),
    m!("122_contact_urgence"),
    m!("123_personne_fusion"),
    m!("130_vs_absence_seance"),
    m!("131_vs_declaration"),
    m!("132_vs_verification_appel"),
    m!("133_vs_punition"),
    m!("134_vs_discipline"),
    m!("140_inscription_campagne"),
    m!("141_inscription_dossier"),
    m!("142_preinscription_verification"),
    m!("143_mandat_sepa_demande"),
    m!("144_import_lot"),
    m!("145_inscription_invitation"),
    m!("150_cahier_textes"),
    m!("170_edt_admin"),
    m!("171_edt_remplacement"),
    m!("172_delegation"),
    m!("180_eva_grille"),
    m!("181_eva_conseil"),
    m!("182_eva_bulletin"),
    m!("190_notifications"),
    m!("191_campagnes"),
    m!("192_rencontres"),
    m!("193_formulaires"),
    m!("200_fin_parametres_tarifs"),
    m!("201_fin_sources"),
    m!("202_fin_sepa"),
    m!("203_fin_reglements_lettrage"),
    m!("204_fin_relances"),
    m!("205_fin_export_comptable"),
    m!("206_fin_rls"),
    m!("210_sante_pai_complet"),
    m!("211_sante_contrainte"),
    m!("212_accompagnement"),
    m!("213_infirmerie_passage_suite"),
    m!("214_sante_protocole"),
    m!("215_sante_rls"),
    m!("216_module_sante"),
    m!("240_eleve_cles_composees"),
    m!("250_inscriptions_i0"),
    m!("255_email_confirmation"),
    m!("260_administratif_a0"),
    m!("265_etablissement_fuseau"),
    m!("266_personne_reserve"),
    m!("267_adresse_protegee"),
    m!("268_lien_confirmation_voie"),
    m!("269_inscription_responsable_reserve"),
    m!("270_conflit_interet"),
    m!("271_eleve_interdiction"),
    m!("272_contact_declarant"),
    m!("273_personne_coordonnee"),
    m!("274_personne_coordonnee_projection"),
    m!("275_personne_verification_preferences"),
    m!("276_personne_version_divergence"),
    m!("280_eleve_identite_versionnee"),
    m!("281_eleve_identifiants"),
    m!("282_eleve_numero"),
    m!("283_eleve_scolarisation"),
    m!("284_eleve_inscription"),
    m!("285_eleve_capacite_majorite"),
    m!("286_eleve_options"),
    m!("287_eleve_param_champ"),
    m!("288_eleve_proposition"),
    m!("289_eleve_proposition_garde"),
    m!("290_eleve_recherche"),
    m!("291_eleve_doublon"),
    m!("292_eleve_fusion"),
    m!("293_eleve_fusion_gardes"),
    m!("294_eleve_fusion_securite"),
    m!("295_eleve_identite_jour_etablissement"),
    m!("296_eleve_jour_etablissement"),
    m!("297_eleve_horodatage_jour_etablissement"),
    m!("298_eleve_protection_photo_coordonnees"),
    m!("299_eleve_indicateurs"),
    m!("300_inscription_annuelle_prevue"),
    m!("301_inscriptions_i1_dossier"),
    m!("302_inscription_campagne_modele"),
    m!("303_inscription_offre"),
    m!("304_inscription_demarche_dossier"),
    m!("305_inscription_declaration_responsable"),
    m!("306_inscription_offre_reprise_places"),
    m!("307_inscription_fermeture_prolongation"),
    m!("308_inscription_validation_annulee"),
    m!("309_inscription_envoi_information"),
    m!("330_structure_garde_fous"),
    m!("331_cours_membres"),
    m!("332_structure_profil_parametres"),
    m!("333_structure_calendrier"),
    m!("334_structure_fermeture"),
    m!("335_structure_periodes"),
    m!("336_structure_grilles"),
    m!("337_structure_lieux"),
    m!("338_structure_offre"),
    m!("340_eleve_enseignement"),
    m!("341_cours"),
    m!("342_eleve_enseignement_jour_etablissement"),
    m!("343_eleve_enseignement_horodatage_jour_etablissement"),
    // 339 (socle 5, S6) est appliquée ICI, après 341 : elle repose la liste des objets du journal de structure.
    m!("339_structure_groupes"),
    m!("350_acces_etat"),
    m!("351_attributions_datees"),
    m!("352_agents"),
    m!("353_agents_fonctions"),
    m!("354_services_interventions"),
    m!("355_missions"),
    m!("356_groupes_responsables_dates"),
    m!("357_casquettes_invitations"),
    m!("358_equipes"),
    m!("359_delegations_signature"),
    m!("361_agent_identifiants"),
    m!("362_agent_sujet"),
    m!("370_edt_creneau_groupe"),
    m!("375_msg_fil_prive"),
    m!("376_sepa_unicite_encaissement"),
    m!("377_edt_exception_absence_etab"),
    m!("440_edt_t0_correctifs"),
    m!("441_edt_t1_versions"),
    m!("442_edt_t1_placements"),
    m!("443_edt_t2_seance_enrichie"),
    m!("444_edt_t2_seance_lieux_intervenants"),
    m!("445_edt_t3_modifications"),
    m!("447_edt_t4_localisation_journal"),
    m!("448_edt_t5a_materialisation"),
    m!("449_edt_t5_publication"),
    m!("460_eva_v0_correctifs"),
    m!("480_msg_m0a_fuites"),
    m!("481_msg_m0b_securite_fiabilite"),
    m!("482_msg_m1_participants"),
    m!("483_msg_m1_reprise"),
    m!("484_msg_m2_matrice"),
    m!("485_msg_m3_boites"),
    m!("486_msg_m3_traitement"),
    m!("487_msg_m4_ecrire_mieux"),
    m!("500_objet_registre"),
    m!("520_finances_f0_immuabilite"),
    // Socle 24, lot F1 (plage de repli 520–539) : journal financier en ajout seul.
    m!("521_finances_f1_journal"),
    // Lot F2 : comptes débiteurs, désignations datées, prises en charge, tâches, reprise MIG-4. Référence
    // `ent_personne` (120, 260), `ent_foyer` (007, 260), `ent_eleve` (482) : placée après eux, avant les lots RLS 58x.
    m!("522_finances_f2_comptes_payeurs"),
    m!("523_finances_f3_catalogue_grilles"),
    m!("560_delegation_droits_normalises"),
    m!("561_inscription_resolution"),
    m!("562_inscription_scolarite_actuelle"),
    m!("563_signalement_assiduite_detail"),
    m!("580_rls_eleves_responsables"),
    m!("581_rls_sante_assiduite"),
    m!("582_rls_finances"),
    m!("583_rls_communication"),
    m!("584_rls_vie_scolaire_discipline"),
    m!("585_rls_evaluations_pedagogie"),
    m!("586_rls_inscriptions"),
    m!("587_rls_structure_acces_divers"),
    m!("452_edt_rls_permissive"),
    m!("453_edt_t3_rls_permissive"),
    m!("454_edt_t4_rls_permissive"),
    m!("455_edt_t5_rls_permissive"),
    m!("600_rls_stricte_adhesion_contexte"),
    m!("601_pieces_vers_objets"),
    m!("640_sortie_coeur"),
    m!("641_sortie_participants"),
    m!("642_sortie_encadrants"),
    m!("643_sortie_budget"),
    m!("644_sortie_prestataires"),
    m!("645_sortie_restauration"),
    m!("646_sortie_journal_voyage"),
    m!("647_sortie_reprise"),
    m!("648_sortie_exigences"),
    m!("649_sortie_transmission"),
    m!("650_sortie_argent_suivi"),
    m!("651_sortie_argent_bordereaux"),
    m!("652_sortie_contournement_devis_code"),
    m!("653_sortie_argent_aides_reports"),
    m!("661_d036_corrections_lot1"),
    m!("662_d036_profil_jours_ouvres"),
    m!("663_d036_parametre_type"),
    m!("664_d036_import_ligne_typee"),
    m!("665_d036_personne_plage_joignable"),
    m!("666_d036_eleve_fusion_normalisee"),
    m!("667_d036_personne_fusion_normalisee"),
    m!("668_d036_retrait_colonnes_lot1"),
    m!("669_d036_retrait_colonnes_lot2"),
    m!("2240_assiduite_as0"),
    m!("2241_assiduite_as1_referentiels"),
    m!("2242_assiduite_as2_appel_v2"),
    m!("2243_assiduite_as2_situations"),
    m!("2244_assiduite_as3_episodes"),
    m!("2245_assiduite_as3_justificatifs_demandes"),
    m!("2246_assiduite_as4_decompte"),
    m!("2300_absp_a0_correctifs"),
    m!("446_edt_t3_reprise"),
    m!("2301_absp_referentiel"),
    m!("2302_absp_absence"),
    m!("2303_absp_pieces_fil"),
    m!("2304_absp_impact"),
    m!("2305_absp_sollicitation"),
    m!("2306_absp_suppleance"),
    m!("2307_absp_rcd"),
    m!("2308_absp_heures"),
    m!("2309_absp_rattrapage"),
    m!("2310_absp_paie_dsn"),
    m!("2312_absp_personas_circuit_arrets"),
    m!("2315_absp_parametres"),
    // Socle 18 (formulaires, autorisations, consentements), plage 2360–2379 : lots FO0 (2360) et FO1.
    m!("2360_formulaires_fo0_correctifs"),
    m!("2361_acc_objets_catalogue_usages"),
    m!("2362_acc_versions_decisions"),
    m!("2363_acc_journal"),
    // Lots FO2 et FO3 : formulaires (2364), cibles et soumissions (2365), désaccords et objets par source (2366).
    m!("2364_frm_formulaires"),
    m!("2365_frm_cibles_soumissions"),
    m!("2366_acc_desaccords_sources"),
    m!("2380_agenda_ag0_rencontres"),
    m!("2381_agenda_evenement"),
    m!("2386_agenda_reservation_lieu"),
    m!("2400_cdt_c0_correctifs"),
    m!("2401_cdt_reglages_natures"),
    m!("2402_cdt_entrees"),
    m!("2403_cdt_travaux"),
    m!("2404_cdt_pieces_liens"),
    m!("2405_cdt_remises"),
    m!("2406_cdt_retours"),
    m!("2409_cdt_reports_continuites"),
    m!("2410_cdt_visas_charge"),
    m!("2411_cdt_archives"),
    m!("2412_cdt_reprise"),
    m!("2413_cdt_c2_saisie_publication"),
    m!("2414_cdt_c3_agenda_cahier_famille"),
    m!("2415_cdt_c4_charge"),
    m!("2416_cdt_c5_rendu_retour"),
    m!("2417_cdt_c6_continuite"),
    m!("2418_cdt_c7_adaptations"),
    // Socle 20, C8 et C9 : premiers numéros libres de la plage 2400–2419 (2407 et 2408, jamais utilisés) ; placés après 2418
    // car elles s'appuient sur 2410 (visa) et 2411 (archive). Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2407_cdt_c8_visa_inspection_archive"),
    m!("2408_cdt_c9_progressions"),
    // Socle 27, G0 : TRUNCATE interdit sur le journal en ajout seul (RG-D02).
    m!("2540_rgpd_g0_journal_truncate"),
    // Socle 27, G1 : règles de conservation par établissement, DPO (peut être absent), journal en ajout seul.
    m!("2541_rgpd_g1_conservation"),
    // Socle 27, G2 : registre généré, écarts, mentions, documents ; sous-traitants.
    m!("2542_rgpd_g2_registre"),
    m!("2543_rgpd_g2_soustraitants"),
    // Socle 28, lot MS0 : annulation réelle des lots d'import prévisualisés.
    m!("2560_ms0_import_annulation"),
    // Socle 28, lot R2 (MS4 c) : exécutions de reprise, correspondance des identifiants, zone de transit.
    m!("2564_ms4_reprise_executions"),
    m!("2565_ms4_reprise_correspondance"),
    m!("2566_ms4_zone_reprise"),
    // Socle 28, lot R3 (MS4 d) : rapprochement, file « à décider », décisions tracées, synonymes validés.
    m!("2567_ms4_reprise_rapprochement"),
    // Socle 29 (portails, à-faire unifié), plage 2580–2599 : lot P2. 2587 (actions D-017) et 2588
    // (reprise initiale) sont libérées : actions dans le code, reprise par le rapprochement.
    m!("2580_afaire_index"),
    m!("2581_afaire_journal_prises"),
    m!("2582_afaire_reglages"),
    // Lot P5 : compteur de recherches (volatile, aucun texte de requête).
    m!("2585_recherche_compteur"),
    m!("2780_stage_st0_correctifs"),
    m!("2781_stage_st1a_parametres_organismes"),
    m!("2782_stage_st1a_periodes"),
    m!("2820_internat_i0_presence_faits"),
    m!("2821_internat_i0_regime_parametres"),
    m!("2822_internat_i1_zones_chambres_lits"),
    m!("2823_internat_i1_sejours_affectations"),
    // Socle 41, lot I2 (la nuit) : attendu calculé, appels, cas et procédures, transmission, rappels,
    // journal des lectures. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2824_internat_i2_la_nuit"),
    // Suites du lot I2 (contre-revue de sécurité) : date de sortie, sorties scolaires, note de clôture d'un cas.
    m!("2825_internat_i2_suites"),
    // Socle 41, lot I3 (absences et sorties) : absences annoncées, sorties typées, correspondants, appel
    // « soir » complémentaire, attendu qui lit les absences et les sorties. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2826_internat_i3_absences_sorties"),
    m!("2827_internat_i3_suites"),
    // Socle 42, lot V3 : lien séjour ↔ internat ; référence `ent_internat_retrait` (2824), d'où l'ordre APRÈS le socle 41 (I3).
    // Elle redéfinit `ent_internat_attendu_calcule` : la version de 2829 (I4) en reprend le texte et y ajoute sa branche, d'où
    // l'ordre 654 AVANT 2828-2829 (sans quoi 654 écraserait la branche des sorties de groupe).
    m!("654_sortie_internat_lien"),
    // Socle 41, lot I4 (vie quotidienne) : sorties de groupe (2828) ; liaison codée, événements de nuit, temps du soir,
    // préoccupation (2829, qui reprend l'attendu de 654). Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2828_internat_i4_sorties_groupe"),
    m!("2829_internat_i4_vie_quotidienne"),
    // Socle N1 (demandes et flux de travail), plage 3040–3059 : lot N1-0 (cœur, projections).
    m!("3040_demandes_n1_0_coeur"),
    m!("3041_demandes_n1_0_droits"),
    // Lot N1-1 : files, membres calculés, routage, repli RH.
    m!("3042_demandes_n1_1_files"),
    m!("3043_demandes_n1_1_routage"),
    // Lot N1-2 : échanges, pièces (références au socle 7), abonnés ; consultations, liens, personnes visées.
    m!("3044_demandes_n1_2_echanges"),
    m!("3045_demandes_n1_2_consultations_liens"),
    // Lot N1-3 : HSE (en heures, validées par la direction, D-061) et reprographie (file par site).
    m!("3046_demandes_n1_3_hse"),
    m!("3047_demandes_n1_3_reprographie"),
    // Lot N1-5 : reprise des données du Next.js (R9), puis gardes de la bascule (guichet, rapprochement, HSE hors ScolIA).
    m!("3048_demandes_n1_5_reprise"),
    m!("3049_demandes_n1_5_bascule"),
    m!("3700_documents_identite_natures"),
    m!("3701_documents_documents_versions"),
    m!("3702_documents_compteurs"),
    m!("3703_documents_mises_a_disposition"),
    m!("3704_documents_pieces"),
    m!("3705_documents_signatures"),
    // Socle 8 (notifications), plage 3800–3899 : lot N1 (brique et contrat).
    m!("3800_ntf_parametres"),
    m!("3801_ntf_avis"),
    m!("3802_ntf_remises"),
    // Lot N3 (préférences et temps).
    m!("3803_ntf_preferences"),
    // Lot N2 (destinataires = personnes).
    m!("3808_ntf_gels_liens_a_prevenir"),
    // Socle 12, lot AS5 (plage 2247–2255) : ces migrations référencent `ent_ntf_avis` (socle 8, 3801) ; elles sont
    // donc appliquées APRÈS les migrations 38xx (l'ordre d'application est celui de ce tableau, pas le numéro).
    // Leur numéro reste sous 3808 : `MIGRATION_TAG` (plus haut numéro du répertoire) est inchangé.
    m!("2247_assiduite_as5_relance_contact"),
    m!("2248_assiduite_as5_avis_demi_journee"),
    m!("2249_assiduite_as5_courrier"),
    // Socle 12, lot AS6 (plage 2250–2255) : 2250 à 2252 ne dépendent pas du socle 8 ; 2253 référence `ent_ntf_avis` et
    // modifie le registre d'AS5 (2248). Tous restent sous 3808 : `MIGRATION_TAG` est inchangé (règle 28).
    m!("2250_assiduite_as6_alerte"),
    m!("2251_assiduite_as6_relance_appel"),
    m!("2252_assiduite_as6_substitution"),
    m!("2253_assiduite_as6_prevenir_maintenant"),
    // Socle 12, lot AS14b-bis (2254, 2255) : réglage de l'heure de bascule et disposition du tableau de bord ; sous 3808.
    m!("2254_assiduite_as14b_bis_reglage_bascule"),
    m!("2255_assiduite_as14b_bis_preference"),
    // Socle 3, lots I3 et I4 (plage 310–329) : règles de pièces, fichier des pièces (sujet « dossier » du socle 7,
    // d'où l'ordre APRÈS 3704), accords des responsables. Sous 3808 : `MIGRATION_TAG` est inchangé.
    m!("310_inscription_piece_regle"),
    m!("311_inscription_piece_fichier"),
    m!("312_inscription_accord"),
    // Socle 3, lot I5 (plage 313–329) : décisions en ajout seul, avis, commissions, liste d'attente, propositions, conditions.
    m!("313_inscription_decision_i5"),
    // Passe 3 du lot I5 (314) : décision caduque, séquence de l'ordre d'attente, réparation de la chaîne, gardes à
    // `search_path` fixé. 313 est versée et ne change pas (règle 25). Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("314_inscription_decision_i5_passe3"),
    // Socle 32 (espaces de travail), lots ET0 et ET1 (plage 2640–2643) : ces migrations référencent `ent_personne`
    // (120), `ent_objet` (500, index unique de 2402) et `ent_rls_poser` (580) ; elles sont appliquées après eux.
    // Leur numéro reste sous 3808 : `MIGRATION_TAG` (plus haut numéro du répertoire) est inchangé.
    m!("2640_esp_et0_quotas"),
    m!("2641_esp_espaces_membres"),
    m!("2642_esp_dossiers_elements_versions"),
    m!("2643_esp_partages_journal"),
    // Socle 18, lot FO3 (2367) : dossier de preuve par la brique de signature (tables du socle 7, 3705) ; appliquée après
    // elles, numéro sous 3808 donc `MIGRATION_TAG` inchangé (règle 28).
    m!("2367_acc_dossier_preuve"),
    // Socle 2, lot E9 (plage 3200–3219) : pastilles R-E9, statut jamais NULL (F3), contraintes validées (F5). Appliquée
    // en dernier (elle remplace des fonctions de 299 et lit des tables de plusieurs socles) ; sous 3808, donc
    // `MIGRATION_TAG` inchangé (règle 28).
    m!("3200_eleve_e9_pastilles_statut_contraintes"),
    // Socle 11, lot MB0 (plage 2220–2239) : appareils push liés à la session, révocation en cascade (DS1, DS3) ; sous 3808.
    m!("2220_mob_mb0_appareils_push"),
    // Messagerie, lots M5 et M6 (plage 488–493 du repli 480–499) : 488 référence `ent_doc_document` (socle 7, 3701) et
    // modifie `ent_msg_piece` (038, 601) ; appliquées donc APRÈS 3701. Sous 3808 : `MIGRATION_TAG` est inchangé (règle 28).
    m!("488_msg_m5_pieces"),
    m!("489_msg_m6_lecture"),
    // Correctifs de la revue de sécurité de M5-M6 (490 : annulation d'un message différé, journal d'ouverture des liens).
    m!("490_msg_correctifs_revue"),
    // Correctifs de la revue des suites M12 (491) : annulation d'un différé corrigé (versions), curseur du flux en `xid8`.
    // Sous 3808 : `MIGRATION_TAG` est inchangé (règle 28).
    m!("491_msg_annulation_versions_flux_xid"),
    // Passe 2 de la contre-revue E1 (492) : garde d'annulation à jeton de transaction et `search_path` fixé. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("492_msg_garde_annulation_jeton"),
    // Socle 2 (3201) : un seul jour de l'établissement (réglage officiel du fuseau d'abord) ; sous 3808.
    m!("3201_jour_etablissement_unique"),
    // Socle 21 (évaluations), lot V1 « modèle et reprise » (plage 461–479 ; 460 = V0) : règles de calcul, évaluations,
    // résultats (historique en ajout seul, aucune suppression), états de période (machine d'états), appréciations,
    // demandes, enseignements externes, reprise M2 et vues de compatibilité. Elles référencent `ent_cours` (341),
    // `ent_periodisation_pour_classe` (335), `ent_jour_etablissement` (3201) et `ent_rls_poser` (580) : appliquées en
    // dernier. Sous 3808 : `MIGRATION_TAG` est inchangé (règle 28). 469 exécute la reprise (une fois par établissement).
    m!("461_eva_v1_reglages_coefficients"),
    m!("462_eva_v1_evaluations"),
    m!("463_eva_v1_periodes"),
    m!("464_eva_v1_resultats"),
    m!("465_eva_v1_appreciations"),
    m!("466_eva_v1_demandes_externes"),
    m!("467_eva_v1_reprise"),
    m!("468_eva_v1_vues_compat"),
    m!("469_eva_v1_reprise_executee"),
    // Correctifs de la revue du lot V1 (F9) : les cours « de reprise » ne figurent plus dans les publics.
    m!("470_eva_v1_cours_reprise_hors_publics"),
    // Lot V3 « grille et saisie » : correctifs F7/F8 de la reprise, retrait de publication, journaux.
    m!("471_eva_v3_grille_saisie"),
    // Lot V3b « les lecteurs passent sur eva_* » (M2-M3 du plan) : `ent_devoir` et `ent_note` deviennent des vues en lecture
    // seule alimentées par `eva_*` (anciennes tables renommées en archives), reprise corrigée (M2), statut de période gelé.
    m!("472_eva_v3b_lecteurs_sur_eva"),
    // Correctifs de la revue de sécurité de V3 qui touchent la base : attestation du droit de correction (F2), première
    // publication d'une évaluation (F4).
    m!("473_eva_v3b_revue_securite"),
    // Lot V3c : revue de sécurité de V3b (auteur obligatoire sur un résultat, vue `ent_note` sans 0 de substitution).
    m!("474_eva_v3c_revue_securite"),
    // Lot V4 « absences, dispenses, aménagements, rattrapages » : ports 12 (lecture), 34 et AESH (simulation), 35 (lecture),
    // convocations de rattrapage et de remplacement, marque « aménagé » posée par la base.
    m!("475_eva_v4_absences_dispenses_rattrapages"),
    // Lot V3d : revue de sécurité de V4 (F-1) : TRUNCATE de `eva_dispense_port`, table AESH en ajout seul.
    m!("476_eva_v3d_revue_securite_v4"),
    // Lots V3e + V5 « parcours » : motif conservé, fonction unique de période, prolongation d'échéance tracée, résultats
    // externes (décision de compter, publication, retrait) et moyennes externes gardés en base.
    m!("477_eva_v3e_v5_parcours"),
    // Contre-revue de V5 : une correction d'une moyenne externe publiée la remet en « non publiée », retrait de publication
    // tracé, seule une moyenne se publie (en base).
    m!("478_eva_v5_contre_revue_publication"),
    // Chantier transverse T1 (plage 690–699, sécurité transverse) : `search_path` fixé sur toutes les fonctions de `public`
    // (une table temporaire homonyme ne trompe plus aucune garde). **Règle des lots suivants** : toute migration nouvelle
    // s'ajoute APRÈS 690 (jamais avant : une base déjà migrée ne rejouerait pas 690 après elle), et chacun de ses
    // `CREATE OR REPLACE FUNCTION` porte `SET search_path = pg_catalog, public, pg_temp` (la garde `garde_search_path`
    // l'exige sur base neuve et après `rejouer_tout`). Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("690_t1_search_path_fonctions"),
    // Suites d'I4 (passe 3) : contraintes nommées (motif du participant, acte des faits) ; 2828-2829 sont versées.
    // Règle 38 : APRÈS 690 (aucune fonction créée ici). `MIGRATION_TAG` inchangé (3808).
    m!("2830_internat_i4_suites"),
    // Socle 21, suites V5 passe 3 (plage d'extension 700–719) : compteur `version` des moyennes externes (jeton de
    // compare-et-écrit de la publication et du retrait). APRÈS 690 (règle 38) ; sa fonction porte son `search_path`.
    m!("700_eva_v5_suites_jeton_version"),
    // Passe 4 du lot I5 (315) : rang d'attente calculé en lecture (`rang_attente` en lecture seule), clé du verrou
    // consultatif par offre, origine d'un vœu. 313 et 314 sont versées et ne changent pas (règle 25). Règle 38 : en fin
    // de tableau, après toutes les migrations versées ; ses fonctions portent leur `search_path`. Sous 3808 :
    // `MIGRATION_TAG` inchangé.
    m!("315_inscription_decision_i5_passe4"),
    // Suites E1 (493, plage 482–499 du socle 16, **après 690**, règle 38) : un fil dont le seul message est annulé n'est plus
    // lisible de la famille (F-6) ; `ent_msg_annulation_ouvrir` reçoit l'auteur, devient `SECURITY DEFINER`, et la table de
    // garde n'est plus inscriptible que par le propriétaire. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("493_msg_fil_vide_et_garde_proprietaire"),
    // Suites I5 (316) : sentinelle en base de l'ordre des verrous (déclencheur qui exige le verrou consultatif de l'offre),
    // source unique du rang (liste ordonnée d'une offre). Règle 38 : en fin de tableau ; chaque fonction porte son
    // `search_path`. 313 à 315 sont versées et ne changent pas. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("316_inscription_i5_suites_sentinelle"),
    // Socle 42, V3 suites (plage 640–659) : instant d'annulation d'une sortie, retrait « séjour » à source unique (M-1),
    // règle « jamais pour son propre enfant » étendue à tout pouvoir sur l'argent (M-3), cohérences de base (F-d).
    // 653 et 654 sont versées et ne changent pas (règle 25). Règle 38 : en fin de tableau ; ses fonctions portent leur
    // `search_path` (la fonction d'attendu, SQL inlinée, a ses relations qualifiées `public.`). `MIGRATION_TAG` inchangé.
    m!("655_sortie_voyages_v3_suites"),
    // Socle 24, suites du lot F3 (contre-revue, D-069 ; réserve 531–537 de la plage 520–539) : égalité de date de
    // vigueur refusée, contributeurs du second regard, publication d'une version close, année d'un tarif versionné
    // figée, historique des calculs supprimé seulement avec sa simulation. 520 à 523 sont versées et ne changent pas.
    // Règle 38 : en fin de tableau ; ses fonctions portent leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("531_finances_f3_suites"),
    // Suites E1 (passe 4, 494, plage 482–499 du socle 16, **fin de tableau**, règle 38) : `ent_msg_annulation_ouvrir` n'est plus
    // exécutable par `PUBLIC` (M1) ; aucune fonction recréée. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("494_msg_garde_jeton_droit_execution"),
    // Socle 20, suites C8/C9 : dernier numéro libre de la plage 2400–2419. `REVOKE EXECUTE` sur `ent_cdt_reprise`, gel d'année
    // qui échoue fermé (F3), tables filles du cahier classées au gel (F2). Règle 38 : en fin de tableau ; ses fonctions
    // portent leur `search_path`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2419_cdt_suites_gel_filles"),
    // Suites I5 (passe 6, 317, **fin de tableau**, règle 38) : sentinelle de 316 par instruction (une vérification par offre
    // distincte) et `ENABLE ALWAYS TRIGGER` ; liste d'attente sans appel de fonction par dossier de l'établissement. 313 à 316
    // sont versées et ne changent pas (règle 25) ; ses fonctions portent leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("317_inscription_i5_suites_passe6"),
    // Socle 42, V3b suites (656, plage 640–659) : instant de passage en « rentrée » (`rentree_le`), contournement tracé de
    // la règle « sortie entière » par une seconde personne libre, auteur de l'annulation d'un acompte, attendu de l'internat
    // sans branche directe redondante. 640–655 sont versées et ne changent pas (règle 25). Règle 38 : en fin de tableau ;
    // ses fonctions portent leur `search_path` (l'attendu, SQL inlinée, a ses relations qualifiées `public.`).
    // `MIGRATION_TAG` inchangé.
    m!("656_sortie_voyages_v3b_suites"),
    // Suites I5 (passe 7, 318, **fin de tableau**, règle 38) : la sentinelle par instruction lit l'offre de la liste d'un dossier
    // par jointure (plus d'appel de fonction par ligne). 313 à 317 sont versées et ne changent pas (règle 25) ; sa fonction
    // porte son `search_path`. `MIGRATION_TAG` inchangé.
    m!("318_inscription_i5_suites_passe7"),
    // Socle 42, V3b suites 2 (657, plage 640–659) : révocation d'une autorisation de contournement par son autrice (fait
    // « revoque », ajout seul), borne de l'annulation collective d'avoirs (argent net versé) et garde étendue au participant
    // et au payeur de la ligne. 640–656 sont versées et ne changent pas (règle 25). Règle 38 : en fin de tableau ; ses
    // fonctions portent leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("657_sortie_voyages_v3b_suites_2"),
    // Socle 24, suites 3 du lot F3 (D-069 ; réserve 532–537 de la plage 520–539) : nature de tâche « régularisation de
    // changement de régime non facturée » (liée à l'événement : `evenement_id`, index d'unicité recréé) et fin de tarif
    // datée d'un article. 520 à 523 et 531 sont versées et ne
    // changent pas (règle 25). Règle 38 : en fin de tableau ; aucune fonction. `MIGRATION_TAG` inchangé.
    m!("532_finances_f3_suites3"),
    // Socle 20, suites 2 C8/C9 (2420, première de la plage d'extension 2420–2429 ; **fin de tableau**, règle 38) : `REVOKE` de la
    // reprise pour tout rôle autre que le propriétaire (sans nom codé en dur) ; prolongations individuelles et demandes de délai
    // rejoignent le gel des années closes (D-069). 2419 est versée et ne change pas (règle 25) ; sa fonction recréée porte son
    // `search_path`, ses relations sont qualifiées `public.`. `MIGRATION_TAG` inchangé.
    m!("2420_cdt_suites2_gel_echeances"),
    // Socle 11, lot MB1 (2227, plage 2220–2239) : registre d'idempotence générique (`Idempotency-Key`), cloisonné par
    // établissement et par session, purgé à 24 h. Règle 38 : en fin de tableau ; aucune fonction. Sous 3808 :
    // `MIGRATION_TAG` inchangé.
    m!("2227_mob_mb1_idempotence"),
    // Socle 27, lot G3a (2544, plage 2540–2559) : guichet des demandes de droits (demande, droits demandés,
    // vérification d'identité, journal des transitions, compteur de numéros par établissement). 2540 à 2543
    // sont versées et ne changent pas (règle 25). Règle 38 : **après** 2420, qui est versée, et en fin de
    // tableau ; chacune de ses fonctions porte `SET search_path = pg_catalog, public, pg_temp` et qualifie
    // ses relations `public.`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2544_rgpd_g3_demandes"),
    // Palier des faibles regroupés, lot 2 (658, plage 640–659 du socle 42 ; **fin de tableau**, règle 38) : la garde des
    // faits de contournement (657) prend le verrou consultatif de la sortie (M-2 de la contre-revue V3b suites 2). 640 à
    // 657 sont versées et ne changent pas (règle 25) ; sa fonction porte son `search_path`. `MIGRATION_TAG` inchangé.
    m!("658_sortie_voyages_faibles_verrou_faits"),
    // Palier des faibles regroupés, lot 3 (495, plage 482–499 du socle 16 ; **fin de tableau**, règle 38) : instant du premier
    // échec du contrôle d'existence d'un avis (faible 3 de la contre-revue E1 passe 5). 482 à 494 sont versées et ne changent
    // pas (règle 25). Aucune fonction. `MIGRATION_TAG` inchangé.
    m!("495_msg_controle_echec_depuis"),
    // Socle 21, lot V14 « cohabitation de l'an 1 » (701, plage d'extension 701–719 du socle 21 ; **fin de tableau**,
    // règle 38) : dépôt et rapprochement des bulletins du logiciel tiers, distribution par les droits des liens,
    // destinataires figés, journaux en ajout seul, exports d'assiduité, bandeau « où sont les notes » ; 6 tables
    // avec RLS. 700 est versée et ne change pas (règle 25) ; ses fonctions portent leur `search_path` et ne lisent
    // aucune relation. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("701_eva_v14_cohabitation"),
    // Socle 21, lot V6 « appréciations » (702, plage d'extension 701–719 du socle 21 ; **fin de tableau**, règle 38) :
    // mots interdits de l'établissement (S-117), remarques de relecture adressées aux auteurs (EVA-204), journal des
    // corrections de la direction après la fenêtre ; 3 tables avec RLS. 465 et 700 sont versées et ne changent pas
    // (règle 25) ; ses fonctions portent leur `search_path`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("702_eva_v6_appreciations"),
    // Socle 21, lot V7 « famille et élève » (703, plage d'extension 701–719 du socle 21 ; **fin de tableau**, règle 38) :
    // demandes de révision tenues (rôle du demandeur, auteur de la réponse, retrait, une demande ouverte par résultat et
    // par demandeur, garde d'immuabilité). 466 est versée et ne change pas (règle 25) ; sa fonction porte son
    // `search_path`. Aucune table. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("703_eva_v7_famille_eleve"),
    // Socle 21, lot V8 « fin de période » (704, plage d'extension 701–719 du socle 21 ; **fin de tableau**, règle 38) :
    // appréciations retenues par l'instantané, demandes de correction complétées (proposition, décision, effet, garde),
    // journal des réouvertures et des relances ; 3 tables avec RLS. 463 et 466 sont versées et ne changent pas
    // (règle 25) ; ses fonctions portent leur `search_path`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("704_eva_v8_fin_de_periode"),
    // Socle 21, lot V10 « pilotage et statistiques » (705, plage d'extension 700–719 du socle 21 ; **fin de tableau**,
    // règle 38) : marque « examen blanc » de l'évaluation commune, une évaluation par cours et par commune, journal des
    // consultations de statistiques (R-V44, ajout seul, RLS). 462 est versée et ne change pas (règle 25). Aucune
    // fonction. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("705_eva_v10_pilotage"),
    // Socle 21, lot V11 « alertes précoces », partie déterministe (706, plage d'extension 700–719 du socle 21 ; **fin de
    // tableau**, règle 38) : suites humaines des alertes et journal de leurs consultations (ajout seul, RLS). Aucune
    // fonction. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("706_eva_v11_alertes"),
    // Socle 21, lot V3f « barème détaillé, conversion des notes, duplication » (707, plage d'extension 700–719 du socle
    // 21 ; **fin de tableau**, règle 38) : choix « détail montré à l'élève », trace de l'exercice annulé, version de la
    // note que compose un détail, gardes en base des exercices et des points (aucune suppression physique). 462 et 464
    // sont versées et ne changent pas (règle 25). Ses fonctions portent leur `search_path`. Sous 3808 : `MIGRATION_TAG`
    // inchangé.
    m!("707_eva_v3f_bareme_detaille"),
    // Socle 21, lot V4b « séances de rattrapage, sujets adaptés, partage avec l'AESH » (708, plage d'extension 700–719 du
    // socle 21 ; **fin de tableau**, règle 38) : séances collectives et inscriptions des convocations de V4, constat du
    // surveillant, sujets (commun, adapté, de rattrapage) hors base, partage d'un sujet avec l'AESH ; gardes en base (aucune
    // suppression physique). 475 est versée et ne change pas (règle 25). Ses fonctions portent leur `search_path`. Sous
    // 3808 : `MIGRATION_TAG` inchangé.
    m!("708_eva_v4b_seances_sujets_accompagnement"),
    // Socle 21, lot V16 « enseignements externes et contrôle du baccalauréat » (709, plage d'extension 700–719 du
    // socle 21 ; **fin de tableau**, règle 38) : relances des organismes externes (trace d'un geste, ajout seul), journal
    // des évolutions d'un enseignement externe, élèves d'une classe pour une période. 466 et 477 sont versées et ne
    // changent pas (règle 25). Ses fonctions portent leur `search_path`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("709_eva_v16_externes_bac"),
    // Socle 41, palier I5 « Sécurité de nuit » (710, plage 710–719 confiée par le coordinateur ; **fin de tableau**, règle 38) :
    // exercices d'évacuation et de confinement en ajout seul, rappels émis. Référence `ent_internat_appel` (2824) et
    // `ent_batiment`, d'où sa place après le socle 41. Aucune fonction nouvelle. `MIGRATION_TAG` inchangé (sous 3808).
    m!("710_internat_i5_securite"),
    // Socle 27, palier G9 (715, numéro attribué par le coordinateur ; **fin de tableau**, règle 38) : questionnaire
    // pré-rempli, AIPD assistée (versions, critères, fiches liées), revue annuelle. 2540 à 2544 sont versées et ne
    // changent pas (règle 25) ; ses fonctions portent leur `search_path` et qualifient leurs relations `public.`.
    // `MIGRATION_TAG` inchangé.
    m!("715_rgpd_g9_aipd_questionnaire"),
    // Socle 41, palier I8 « Rentrée et installation » (711–712, numéros confiés par le coordinateur ; **fin de tableau**,
    // règle 38) : campagne d'installation et réservations (711), vœux de cohabitation, séparations demandées, clôture
    // d'année (712). Référencent `ent_annee_scolaire (etablissement_id, id)` (3040) et `ent_eleve`. Aucune fonction
    // nouvelle. `MIGRATION_TAG` inchangé (sous 3808).
    m!("711_internat_i8_installation"),
    m!("712_internat_i8_rentree"),
    // Socle 21, lot V15 « secrétariat des bulletins » (717-718, plage d'extension 701–719 du socle 21 ; **fin de tableau**,
    // règle 38) : contrôle avant publication, publication programmée, destinataires figés à la publication, lots
    // d'impression, duplicata, recherche journalisée dans les archives, registre annuel, dossier de transfert (11 tables
    // avec RLS), puis leurs gardes (ajout seul, transitions de la programmation). Aucune migration versée ne change
    // (règle 25) ; les fonctions de 718 portent leur `search_path`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("717_eva_v15_secretariat"),
    m!("718_eva_v15_gardes"),
    // Socle 27, palier G3b + G4, lot 1 (2545) : extrait assemblé (sections, empreintes, relecture du DPO), sujets d'une
    // demande (fratrie, RGP-302) et réglages RGPD de l'établissement. **Après** 2544, en fin de tableau (règle 38) ;
    // fonctions avec `search_path` et relations qualifiées. `MIGRATION_TAG` inchangé (sous 3808).
    m!("2545_rgpd_g3b_extrait"),
    // Socle 27, palier G3b + G4, lot 4 (2546) : traces d'accès séparées du journal métier (`acc_trace`, première table
    // partitionnée de ScolIA : par mois, RLS posée sur chaque partition), contrôles internes, alertes, registre des
    // purges, réglages S-541/S-542/S-543/S-554, reprise par copie des consultations de `ent_journal_modif`. En fin de
    // tableau (règle 38) ; fonctions avec `search_path` et relations qualifiées. `MIGRATION_TAG` inchangé (sous 3808).
    m!("2546_rgpd_g4_traces_acces"),
    // Socle 27, palier G5 (2547, plage 2540–2559) : registre des violations de données (violation, catégories,
    // mesures, notifications CNIL, personnes concernées, chronologie en ajout seul, violation de plateforme et sa
    // propagation). Règle 38 : en fin de tableau ; chacune de ses fonctions porte
    // `SET search_path = pg_catalog, public, pg_temp` et qualifie ses relations `public.`. Sous 3808 :
    // `MIGRATION_TAG` inchangé.
    m!("2547_rgpd_g5_violations"),
    // Transverse « la deuxième personne fondée sur la personne physique », lot 1 (279, dernière de la plage 260–279 du
    // socle 4 ; **fin de tableau**, règle 38) : liens d'individu entre fiches, déclarations en deux temps, propositions
    // écartées, fonctions `ent_individu_*` et `ent_meme_individu` (docs/socles/TRANSVERSE_INDIVIDU.md). Aucune migration
    // versée modifiée ; ses fonctions portent leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("279_personne_individu"),
    // Même transverse, lot 2 (659, dernière de la plage 640–659 du socle 42 ; **après 279**, fin de tableau) : la règle 3,
    // la seconde validation et le contournement des voyages jugent l'individu, plus le compte. 640 à 658 sont versées et
    // ne changent pas (règle 25) ; ses fonctions portent leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("659_sortie_regle3_individu"),
    // Même transverse, lot 3 (2421, plage d'extension 2420–2429 du socle 20 ; **après 279**, fin de tableau) : la réouverture
    // du cahier et l'accès d'inspection jugent l'individu. 2407 est versée et ne change pas (règle 25) ; sa fonction recréée
    // porte son `search_path`. `MIGRATION_TAG` inchangé.
    m!("2421_cdt_individu"),
    // Même transverse, lot 3 (2316, plage du socle 15 ; **après 279**, fin de tableau) : R-AP10 juge l'individu (projection
    // `ent_absence_rh`, valideur du circuit, décisions). 2300 et 2302 sont versées et ne changent pas (règle 25).
    m!("2316_absp_individu"),
    // Socle 13, lot D0 « correctifs urgents » (714 et 719, numéros attribués par le coordinateur à la place de 2260–2261 ;
    // **fin de tableau**, règle 38) : catégorie obligatoire des types de sanction, délais de la procédure (information,
    // convocation), durée en jours, purge des corps de SMS de sanction, gel des décisions « sanction » de la commission ;
    // puis registre des effacements (ajout seul, RLS). Leurs fonctions portent leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("714_dis_d0_correctifs_urgents"),
    m!("719_dis_d0_registre_effacements"),
    // Socle 20, lot C10 (713, numéro attribué par le coordinateur : la plage 2400–2419 est pleine ; **fin de tableau**,
    // règle 38) : exercices à correction automatique, versions figées, tentatives, journal des corrections du corrigé.
    // Ses fonctions portent leur `search_path`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("713_cdt_c10_exercices"),
    // Socle 34 santé, lot S0 (720, plage d'extension 720–721) : accès des familles à la santé (autorité parentale,
    // interdiction, majorité), passage clôturé une seule fois et corrections tracées, versions figées du PAI. Règle 38 :
    // en fin de tableau ; ses fonctions portent leur `search_path`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("720_sante_s0_correctifs"),
    // Socle 35 (inclusion), lot IN0 « correctifs urgents » (722, plage 722–723 attribuée par le coordinateur ; **fin de
    // tableau**, règle 38) : clés composées et RESTRICT sur les tables 212 (DINC-08), gel des types `pai` et `gevasco`
    // (DINC-05). Elle s'appuie sur 016, 212 et 240 (versées, inchangées, règle 25) ; sa fonction porte son
    // `search_path`. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("722_inc_in0_correctifs"),
    // Socle 13, lot D1 « brique et incidents » (2262 et 2263, plage 2260–2279 du socle ; **fin de tableau**, règle 38) :
    // profil, catégories de faits, compteurs, journal (commandes et accès, ajout seul), observations ; puis incidents à
    // plusieurs personnes, rôles, suites par élève, pièces, rapports demandés, textes famille. Fonctions avec leur
    // `search_path`. Numéros sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2262_dis_d1_brique"),
    m!("2263_dis_d1_incidents"),
    // Socle 13, lot D2 « punitions et retenues » (2264, plage 2260–2279 ; **fin de tableau**, règle 38) : catalogue des
    // punitions (interdits R-DS2), punitions par élève, gabarits et séances de retenue, affectations, exclusions de cours,
    // confiscations, contestations. Fonctions avec leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("2264_dis_d2_punitions_retenues"),
    // Socle 13, lot D3 « procédure du chef d'établissement et sanctions » (2265 et 2275, plage 2260–2279 ; **fin de
    // tableau**, règle 38) : procédures, incidents rattachés, destinataires, pièces et exemplaires, défense, mesures
    // conservatoires, sanctions structurées, demandes d'engagement ; puis preuves de notification (bordereau,
    // authentification forte, refus avec témoin), notification protégée, interprète, PPS, version occultée, choix de
    // l'élève majeur, demandes écrites de saisine. Fonctions avec leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("2265_dis_d3_procedures_sanctions"),
    m!("2275_dis_d3_preuves_protections"),
    // Socle 13, lot D4 « exécution » (2266 et 2276, plage 2260–2279 ; **fin de tableau**, règle 38) : structures
    // partenaires, responsabilisation, mesures alternatives, révocations de sursis, états attendus (port vers les
    // socles 12, 14, 20, 40, 41 ; situation d'assiduité `exclusion_temporaire`) ; puis jours d'exclusion exécutés,
    // suspension de l'accès (R421-12-1), portée de la mesure conservatoire, accueil des exclus de la classe, remise
    // contrôlée d'un élève et retour anticipé. Fonctions avec leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("2266_dis_d4_execution"),
    m!("2276_dis_d4_jours_acces_remises"),
    // Socle 13, lot D7 « effacement, gel, archives, droits » (2269, plage 2260–2279 ; **fin de tableau**, règle 38) :
    // gel d'un dossier, demandes d'effacement (deux mois, silence = acceptation), terme de la scolarité, archive
    // chiffrée des textes effacés, contestation des faits, purge à durée des observations et des punitions (gardes
    // de 2262 et 2264 recréées). Fonctions avec leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("2269_dis_d7_effacement_gel_droits"),
    // Socle 13, lot D5 « conseil de discipline » (2267, plage 2260–2279 ; **fin de tableau**, règle 38, après 2269) :
    // membres du conseil, séances, procédures inscrites, sièges et déports, auditions, votes (comptes seulement),
    // procès-verbal, recours ; listes de D3 et D7 élargies (`NOT VALID`) ; une seule sanction non annulée par procédure.
    m!("2267_dis_d5_conseil_discipline"),
    // Socle 13, lot D6 « conseil du privé » (2268, plage 2260–2279 ; **fin de tableau**, règle 38, après 2267) :
    // issue « avis » d'une procédure inscrite (vote ou motif), décision du chef après avis (`chef_apres_avis`,
    // séance de l'avis, écart) figée. Listes élargies `NOT VALID`. `MIGRATION_TAG` inchangé.
    m!("2268_dis_d6_prive"),
    // Socle 13, lot D8 « suivi éducatif et commission éducative » (2270, plage 2260–2279 ; **fin de tableau**,
    // règle 38, après 2268) : catalogue des mesures, suivis (équipe, entrées par visibilité, engagements), mesures
    // éducatives, commission éducative (membres, séances, cas, requalification de l'ancienne commission) ; huit
    // tables sous RLS ; listes du compteur et du journal élargies (`NOT VALID`). `MIGRATION_TAG` inchangé.
    m!("2270_dis_d8_suivi_commission"),
    m!("2271_dis_d9_harcelement"),
    m!("2272_dis_d10_vigilance_pilotage"),
    m!("2273_dis_d13_reprise"),
    // Socle 13, lot D14 : retrait des anciennes tables de la discipline (019, 054, 061, 069, 081, 133, 134, 714) et de la
    // correspondance de reprise (2273), colonne `repris_de` des cas de commission (2270). Seule migration destructrice
    // du socle, décidée par Florian le 2026-11-30 (pas de production). Règle 38 : en fin de tableau, après 2273 ; sa
    // fonction porte son `search_path`. `MIGRATION_TAG` inchangé (3808).
    m!("2279_dis_d14_retrait_anciennes_tables"),
    // Socle 34 santé, lot S1 (721, plage d'extension 720–721) : niveaux N-0 / N-1 / N-2 et attestations du DPO, journal de
    // configuration, cercle de soins, journal des accès santé, accès rouverts par l'élève majeur. Règle 38 : en fin de
    // tableau ; fonctions à `search_path` fixé. `MIGRATION_TAG` inchangé.
    m!("721_sante_s1_niveaux_cercle"),
    // Socle 34 santé, lot S2a (6410, plage « 3000 + 100 × socle » du socle 34, réserve 6410–6489 : 720–721 épuisées ;
    // numéros contigus 6410–6412 pris au-dessus du plus haut numéro utilisé, à la demande du coordinateur) : fermetures
    // de l'infirmerie, registre des mouvements (sans motif ni soin), corrections en ajout seul, mesures de premiers
    // secours, catégories du journal des accès. Règle 38 : en fin de tableau ; fonctions à `search_path` fixé.
    // **`MIGRATION_TAG` passe à 6410** (plus haut numéro du répertoire).
    m!("6410_sante_s2a_mouvements"),
    // Socle 34 santé, lot S2b (6411, plage 6410–6412 du lot S2) : appels à la famille, remises contrôlées, présentations
    // refusées, garde « issue de remise seulement avec sa remise ». Règle 38 : en fin de tableau ; fonction à
    // `search_path` fixé. **`MIGRATION_TAG` passe à 6411**.
    m!("6411_sante_s2b_famille_remise"),
    // Socle 34 santé, lot S2c (6412, dernière de la plage 6410–6412 du lot S2) : consignes v2 et audiences, trousses,
    // journal et inventaires, protocoles génériques versionnés et validés, catégories du journal des accès. Règle 38 :
    // en fin de tableau ; fonctions à `search_path` fixé. **`MIGRATION_TAG` passe à 6412**.
    m!("6412_sante_s2c_consignes_trousses"),
    // Socle 34 santé, lot S3a (6413, réserve 6410–6489 du socle 34) : registre des PAI v2, versions figées, signatures
    // par partie et par titulaire, oppositions, ordonnances ; reprise de `ent_pai` (rejouable). Règle 38 : en fin de
    // tableau ; fonctions à `search_path` fixé. **`MIGRATION_TAG` passe à 6413**.
    m!("6413_sante_s3a_pai_registre"),
    // Socle 34 santé, lot S3b (6414, réserve 6410–6489 du socle 34) : reconductions provisoires, adultes formés,
    // couverture du volet soins. Règle 38 : en fin de tableau ; fonctions à `search_path` fixé. **`MIGRATION_TAG`
    // passe à 6414**.
    m!("6414_sante_s3b_renouvellement_formation"),
    // Socle 34 santé, lot S4 (6415, réserve 6410–6489 du socle 34) : inaptitudes à l'EPS (incapacités fonctionnelles,
    // non rétroactives, avis du médecin au-delà de 3 mois), reprise des dispenses médicales. Ajoutée **à la fin** ;
    // `MIGRATION_TAG` **passe à 6415**.
    m!("6415_sante_s4_inaptitudes"),
    // Socle 34 santé, lot S7-min (6416, réserve 6410–6489 du socle 34) : trousses emportées et rendues, fiches
    // d'urgence hors ligne, clôture du volet santé d'une sortie. Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6416**.
    m!("6416_sante_s7min_sorties"),
    // Socle 35 inclusion, lot IN1 (6417) : paramètres, référents, invités extérieurs, journal des accès. Ajoutée **à la
    // fin** ; `MIGRATION_TAG` **passe à 6417**.
    m!("6417_inclusion_in1_cercles_journal"),
    // Socle 35 inclusion, lot IN2a (6418) : besoins signalés, dossiers en préparation, avis du médecin. Ajoutée **à la
    // fin** ; `MIGRATION_TAG` **passe à 6418**.
    m!("6418_inclusion_in2a_dossiers"),
    // Socle 35 inclusion, lot IN2b (6419) : versions figées, mesures de version, signatures. Ajoutée **à la fin** ;
    // `MIGRATION_TAG` **passe à 6419**.
    m!("6419_inclusion_in2b_versions_signatures"),
    // Socle 35 inclusion, lot IN3a (6420) : diffusion des mesures de la version en vigueur (`ent_amenagement.inc_version_id`).
    // Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6420**.
    m!("6420_inclusion_in3a_diffusion_mesures"),
    // Socle 35 inclusion, lot IN3b (6421) : lecture, application et non-application des mesures. Ajoutée **à la fin** ;
    // `MIGRATION_TAG` **passe à 6421**.
    m!("6421_inclusion_in3b_application_signalements"),
    // Socle 35 inclusion, lot IN4a (6422) : accompagnement humain (affectation, plages, notes). Ajoutée **à la fin** ;
    // `MIGRATION_TAG` **passe à 6422**.
    m!("6422_inclusion_in4a_accompagnement"),
    // Socle 35 inclusion, lot IN5a (6423) : réunions (équipe éducative, ESS, suivi). Ajoutée **à la fin** ;
    // `MIGRATION_TAG` **passe à 6423**.
    m!("6423_inclusion_in5a_reunions"),
    // Socle 35 inclusion, lot IN5b (6424) : bilans des professeurs avant la réunion. Ajoutée **à la fin** ;
    // `MIGRATION_TAG` **passe à 6424**.
    m!("6424_inclusion_in5b_bilans"),
    // Socle 35 inclusion, lot IN7a (6425) : PPRE (objectifs, bilan). Ajoutée **à la fin** ;
    // `MIGRATION_TAG` **passe à 6425**.
    m!("6425_inclusion_in7a_ppre"),
    // Socle 35 inclusion, lot IN7b (6426) : tutorat. Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6426**.
    m!("6426_inclusion_in7b_tutorat"),
    // Socle 35 inclusion, lot IN8a (6427) : ULIS, UPE2A, SEGPA. Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6427**.
    m!("6427_inclusion_in8a_collectifs"),
    // Socle 35 inclusion, lot IN11b (6428) : retour de l'élève sur ses mesures. Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6428**.
    m!("6428_inclusion_in11b_retours"),
    // Socle 35 inclusion, lot IN6 (6429) : aménagements d'examens. Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6429**.
    m!("6429_inclusion_in6_examens"),
    // Socle 35 inclusion, lot IN9 (6430) : dossier de liaison. Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6430**.
    m!("6430_inclusion_in9_liaisons"),
    // Socle 35 inclusion, IN8b suite (6431) : classe d'accueil (INC-232). Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6431**.
    m!("6431_inclusion_in8b_classe_accueil"),
    // Socle 6, lot P10 (6432) : revue des accès. Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6432**.
    m!("6432_personnels_p10_revue_acces"),
    // Socle 6, lot P7 (6433) : départ guidé. Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6433**.
    m!("6433_personnels_p7_depart"),
    // Socle 35 inclusion, IN8b suite (6434) : modèles de documents traduits (INC-237). Ajoutée **à la fin** ; `MIGRATION_TAG` **passe à 6434**.
    m!("6434_inclusion_in8b_modeles_traduits"),
    // Socle 42 voyages, lot V7a (730, répercussions du cœur sur les séjours : journal avec source, tâches à décider ; **fin de
    // tableau**, règle 38). Sa fonction porte son `search_path`. Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("730_sortie_repercussions"),
    // Socle 22, lot C0 (2440, correctifs urgents : journal en ajout seul des écrasements de positionnements, CD1 ;
    // **fin de tableau**, règle 38). Ses fonctions portent leur `search_path`. Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2440_competences_c0_journal"),
    // Socle 40 (restauration), lot R0 (plage 2800–2819) : intégrité (clés composites, grilles sans chevauchement),
    // cause codée des dispenses (motif libre gelé), passages (empreinte de badge, annulation motivée, journal des
    // lectures de consignes). Règle 38 : en fin de tableau. Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2800_resto_r0_integrite"),
    m!("2801_resto_r0_dispense_cause"),
    m!("2802_resto_r0_passages"),
    // Socle 22, lot C1 (2441 : référentiel national, 2442 : paramètres de l'année, 2443 : référentiels versionnés de l'établissement ;
    // **fin de tableau**, règle 38). Leurs fonctions portent leur `search_path`. Numéros sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2441_competences_c1_national"),
    m!("2442_competences_c1_parametres"),
    m!("2443_competences_c1_referentiels"),
    // Socle 22, lot C2, première partie (2444 : positionnements historisés, source « observation » ; **fin de tableau**, règle 38).
    // Ses fonctions portent leur `search_path`. Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2444_competences_c2_positionnements"),
    // Socle 25, lot P2 (5504, plage 5500–5599 du socle 25) : mandats électroniques et papier, versions, preuves, défis
    // (**fin de tableau**, règle 38). Ses fonctions portent leur `search_path`. Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("5504_paiements_p2_mandats"),
    // Socle 25, lots P3a et P3b (5505 créancier versionné et pré-notification prouvée ; 5506 lots, lignes, écartés, remise ; **fin de
    // tableau**, règle 38). Fonctions avec `search_path`. Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("5505_paiements_p3a_creancier_prenotification"),
    m!("5506_paiements_p3b_lots"),
    // Socle 25, lot P4 (5507 : R-transactions, enquête de remboursement, contre-passation des encaissements ; **fin de tableau**, règle 38).
    m!("5507_paiements_p4_rtransactions"),
    // Socle 25, lots P6a (5509 : situations, suspension des relances) et P7 (5510 : crédits, remboursements ; **fin de tableau**, règle 38).
    m!("5509_paiements_p6a_situations"),
    m!("5510_paiements_p7_credits_remboursements"),
    // Socle 25, lots P6b et P6c (5511 : plans d'apurement signés, dossiers de recouvrement ; **fin de tableau**, règle 38).
    m!("5511_paiements_p6bc_plans_dossiers"),
    // Socle 22, lot C3a (2446 : synthèses de période et leur historique ; **fin de tableau**, règle 38 ; 2445 réservé à la suite de C2).
    m!("2446_competences_c3_syntheses"),
    // Socle 40 (restauration), lot R1 (plage 2800–2819) : services (horaires, jours d'ouverture), points de service,
    // formules (2803) ; non-repas idempotents à cause codée et vue unique des non-repas (2804). **Fin de tableau**,
    // règle 38. Leurs fonctions portent leur `search_path`. Numéros sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2803_resto_r1_services_formules"),
    m!("2804_resto_r1_non_repas"),
    // Socle 40, lot R5 (menus), première tranche : plats, 14 allergènes, labels (2808). Fin de tableau, règle 38.
    m!("2808_resto_r5_plats_allergenes"),
    // Socle 40, lot R5, deuxième tranche : menus par jour et service, versions (brouillon, publié, remplacé), options, lignes (2809).
    m!("2809_resto_r5_menus"),
    // Socle 14, lot AC0 (2280 : registre des visiteurs ; **fin de tableau**, règle 38). Fonctions avec leur `search_path`.
    m!("2280_accueil_ac0_visiteurs"),
    // Socle 23, lot B1 (2461 : conseils de classe, modèle et planification ; **fin de tableau**, règle 38). Fonctions avec leur `search_path`.
    m!("2461_conseils_b1_modele"),
    // Socle 23, lot B2 (2462 : préparation du conseil, avis, notes au président, élèves à discuter ; **fin de tableau**, règle 38).
    m!("2462_conseils_b2_preparation"),
    // Socle 23, lot B3 (2463 : séance, examens, historique, délégués sortis ; **fin de tableau**, règle 38).
    m!("2463_conseils_b3_seance"),
    // Socle 23, lot B4 (2464 : procès-verbal et synthèse des délégués ; **fin de tableau**, règle 38).
    m!("2464_conseils_b4_pv"),
    // Socle 49 (paie), lot RH1a (plage 2980–2999 : employeur, salariés à NIR et IBAN scellés, demandes d'IBAN, journal en ajout seul ; **fin de tableau**,
    // règle 38). Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("2981_paie_rh1_salaries"),
    m!("2982_paie_rh1b_dossier"),
    m!("2984_paie_rh2a_contrats"),
    m!("2985_paie_rh2b_essai_ruptures"),
    m!("2986_paie_rh3a_compteurs_regime"),
    m!("2987_paie_rh3b_acquisition_heures"),
    m!("2988_paie_rh4a_periode_variables"),
    m!("2989_paie_rh4bc_decisions_arret"),
    // Socle 49 (paie), lot RH11 (2980 : référentiels datés et sourcés ; **fin de tableau**, règle 38). Sa fonction porte son `search_path`.
    m!("2980_paie_rh11_referentiels"),
    // Socle 49 (paie), lot RH12b (2996 : profils de cotisation, calculs, bulletins rejouables, cumuls ; **fin de tableau**, règle 38).
    // Ses fonctions portent leur `search_path` ; sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2996_paie_rh12b_calculs"),
    // Socle 49 (paie), lots RH5 et RH22 (2998 : comparaison avec le résultat officiel, écarts expliqués, import en ajout seul).
    m!("2998_paie_rh22_recette_parallele"),
    // Socle 49 (paie), valeurs légales du temps de travail au référentiel daté, en attente de validation (2999).
    m!("2999_paie_parametres_legaux"),
    // Valeurs publiques 2026 du SMIC, du plafond de la Sécurité sociale et des taux de cotisations, en attente de validation (3066).
    m!("3066_paie_parametres_publics_2026"),
    // Socle 49 (paie), RH12c : liaison des natures d'absence avec le traitement de paie (3067).
    m!("3067_paie_rh12c_liaison_absences"),
    // Socle 49 (paie), RH13a : méthode de retenue par nature, relevés d'IJSS, valeurs légales du maintien (3068).
    m!("3068_paie_rh13a_absences_maintien"),
    // Socle 49 (paie), RH13b : indemnité de congés payés et provision (3069).
    m!("3069_paie_rh13b_conges_provision"),
    // Socle 49 (paie), RH13c : arrêts déclarés, base du maintien légal au bulletin (3070).
    m!("3070_paie_rh13c_arrets"),
    // Socle 49 (paie), RH19b : taxe sur les salaires (3071).
    m!("3071_paie_rh19b_taxe_salaires"),
    // Socle 49 (paie), RH13d : maintien de salaire conventionnel (3072).
    m!("3072_paie_rh13d_maintien_conventionnel"),
    // Socle 49 (paie), RH13e : annualisation et régularisation (3073).
    m!("3073_paie_rh13e_annualisation"),
    m!("2993_paie_rh7_sst"),
    m!("2994_paie_rh21_campagne"),
    m!("2995_paie_rh6b_echeances"),
    // Socle 33 (visio), lot VI1 (plage 2660–2679) : salles, sessions, participations, invités, journal en ajout seul,
    // réglages (2660). **Fin de tableau**, règle 38. Sa fonction porte son `search_path`. Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2660_visio_vi1_salles"),
    // Socle 7, lot D10 (3708 : registre du courrier ; fin de tableau, règle 38). Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("3708_documents_courrier"),
    // Socle 14, lot AC2 (2281 : remises d'élèves et refus ; après 2280, dont il réutilise la fonction d'ajout seul).
    m!("2281_accueil_ac2_remises"),
    // Socle 14, lot AC4 (2282 : alertes de mise en sûreté et pointages ; après 2280, dont il réutilise la fonction d'ajout seul).
    m!("2282_accueil_ac4_alertes"),
    // Socle 51 (post-bac), lot PBA5 (3026 : boursiers, dispenses, demandes de justificatif, liste CROUS figée à la signature ; **fin de
    // tableau**, règle 38). Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("3026_postbac_pba5_crous"),
    // Socle 51 (post-bac), lots PBA0 et PBA1 (plage 3020–3039 : statut d'apprenant daté, journal en ajout seul, colonne annuelle
    // réduite à une projection ; **fin de tableau**, règle 38). Sous 3808 : `MIGRATION_TAG` inchangé.
    m!("3020_postbac_pba1_statut_date"),
    m!("3021_postbac_pba0_statut_inscription"),
    // Socle 47, lot PI0 (2940 : journal des lectures du copilote ; **fin de tableau**, règle 38).
    m!("2940_pil_consultation"),
    // Socle 47, lot PI1 (2941 : catalogue des indicateurs en référence globale ; 2942 : paramètres, périodes, modalités ; **fin de tableau**, règle 38).
    m!("2941_pil_catalogue"),
    m!("2942_pil_parametres_periodes"),
    // Socle 47, lot PI1 (2945 : journal en ajout seul des changements de paramètre ; **fin de tableau**, règle 38).
    m!("2945_pil_parametre_journal"),
    // Socle 51, lot PBA6 (3027 : calendriers d'alternance versionnés et figés à la publication, exceptions individuelles ; **fin de tableau**, règle 38).
    m!("3027_postbac_pba6_alternance"),
    // Socle 51, PBA6 (correctif) : trace en ajout seul des exceptions individuelles (3029) ; PBA7 : contrats d'apprentissage en lecture, maîtres, liens (3030 ; **fin de tableau**, règle 38).
    m!("3029_postbac_pba6_exception_trace"),
    m!("3030_postbac_pba7_contrats"),
    // Socle 51, lots PBA9 (3031 : visites, livret, entretiens tripartites, alertes) et PBA10 (3032 : dérogations, avis d'aptitude, référents ; **fin de tableau**, règle 38).
    m!("3031_postbac_pba9_suivi_livret"),
    m!("3032_postbac_pba10_mineurs_referents"),
    // Socle 51, lot PBA8 (3037 : échanges CFA, exports figés, imports en proposition ; **fin de tableau**, règle 38).
    m!("3037_postbac_pba8_echanges_cfa"),
    // Socle 51, lots PBA14 (3036 : zone de reprise transitoire) et PBA13 (3038 : indicateurs publiés en ajout seul ; **fin de tableau**, règle 38).
    m!("3036_postbac_pba14_reprise"),
    m!("3038_postbac_pba13_indicateurs"),
    m!("3039_postbac_pba8_evaluations"),
    // Socle 47, lot PI3 (2943 : calculs, valeurs, file à recalculer ; 2944 : instantanés figés ; **fin de tableau**, règle 38).
    m!("2943_pil_calcul_valeurs"),
    m!("2944_pil_instantane"),
    // Socle 47, lot PI2 (2946 : modèles de tableau de bord par profil et épingles ; **fin de tableau**, règle 38).
    m!("2946_pil_tableaux"),
    // Socle 44 (matériel), lot M1 (4400 : inventaire, prêts, demandes d'intervention ; **fin de tableau**, règle 38). Numéro sous 6434 : `MIGRATION_TAG` inchangé.
    m!("4400_materiel_m1"),
    // Socle 44, lot M3 (4401 : réservation de matériel mobile, prêt à une classe ; **fin de tableau**, règle 38).
    m!("4401_materiel_m3"),
    // Socle 44, lot M4 (4402 : inventaire par pointage ; actions du journal élargies ; **fin de tableau**, règle 38).
    m!("4402_materiel_m4"),
    // Socle 48, lot CG0 (2960 : correctifs de l'export comptable ; **fin de tableau**, règle 38). Sous 6434 : `MIGRATION_TAG`
    // inchangé. Ses fonctions portent leur `search_path`.
    m!("2960_cg0_export_comptable"),
    // Socle 48, lot CG1 (2961 : entité, exercices, périodes ; 2962 : plan, journaux, tiers, compteurs ; 2963 : schémas ; 2964 : écritures et
    // gardes d'immuabilité ; **fin de tableau**, règle 38). Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2961_cg1_entite_exercices"),
    m!("2962_cg1_plan_journaux_tiers"),
    m!("2963_cg1_schemas"),
    m!("2964_cg1_ecritures"),
    // Socle 48, lot CG1 (suite) : 2965 analytique à axes fixes (axes, sections, répartition des lignes) .
    m!("2965_cg1_analytique"),
    // Socle 48, lot CG2 : 2966 budget en versions (brouillon, proposé, voté ; lignes par compte de charge ou de produit).
    m!("2966_cg2_budget"),
    // Socle 48, lot CG5 : 2967 fournisseurs (fiches, contacts, catégories d'achat, IBAN scellés à double validation, vigilance, réglages).
    m!("2967_cg5_fournisseurs"),
    m!("2968_cg3_demandes"),
    m!("2969_cg4_commandes"),
    m!("2970_cg4_receptions"),
    m!("2971_cg6_factures"),
    m!("2972_cg7a_paiements"),
    // Socle 49 (paie), lot RH16 (3060 : journal de lecture des bulletins par le salarié, en ajout seul ; sous 6434 : `MIGRATION_TAG` inchangé).
    m!("3060_paie_rh16_lecture"),
    // Socle 26, lot B0 (2610 : campagnes, dossiers de bourse, historique en ajout seul ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2610_bourses_b0_campagnes_dossiers"),
    // Socle 26, lot B1 (2611 : motif codé des refus et annulations ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2611_bourses_b1_motif_code"),
    // Socle 26, lot B2 (2612 : pièces justificatives d'un dossier de bourse ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2612_bourses_b2_pieces"),
    // Socle 25, lots P5a et P5b (5508, plage 5500–5599 du socle 25) : profils d'import, relevés bancaires et leurs lignes (ajout seul),
    // rapprochements. Ses fonctions portent leur `search_path`. Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("5508_paiements_p5_releves"),
    // Socle 26, lot B5 (2520 : fonds social et fonds des cantines, demandes, historique en ajout seul ; **fin de tableau**, règle 38). Plage 2520–2539 du socle 26. Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2520_bourses_b5_fonds_social"),
    // Socle 26, lots B6, B7 et B7b (2521 : aides locales et quotient familial ; 2522 : primes et recours ; **fin de tableau**, règle 38). Plage 2520–2539. Numéros sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2521_bourses_b6_aides_locales_quotient"),
    m!("2522_bourses_b7_primes_recours"),
    // Socle 9 (interopérabilité), plage 3900–3999 : lot X1b (moteur d'échanges : paramétrage, réception et lots,
    // enregistrements). **Fin de tableau**, règle 38. Numéros sous 6434 : `MIGRATION_TAG` inchangé.
    m!("3900_echanges_parametres"),
    m!("3901_echanges_reception_lot"),
    m!("3902_echanges_enregistrements"),
    // Socle 11, lot MB4b (2221, plage 2220–2239) : appareils mobiles liés à un compte (clé publique, révocation). Règle 38 :
    // **fin de tableau** ; numéro sous le tag : `MIGRATION_TAG` inchangé.
    m!("2221_mob_mb4_appareils"),
    // Socle 22, lot C7a (2451 : échelles propres à un élément, motif interne d'un « non évaluable » ; **fin de tableau**, règle 38).
    m!("2451_competences_c7a_echelles_motifs"),
    // Socle 38 examens, lot EX1 (2760, référentiels, calendrier daté, règles ; **fin de tableau**, règle 38). Plage 2760–2779
    // du socle 38. Ses fonctions portent leur `search_path`. Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2760_examens_ex1_referentiels"),
    // Socle 38 examens, lot EX2 (2761, sessions, épreuves, publics, candidats ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2761_examens_ex2_sessions_epreuves"),
    // Socle 38 examens, lot EX3 (2762, salles d'épreuve, places, voisins séparés ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2762_examens_ex3_salles_places"),
    // Socle 38 examens, lot EX5 (2764, décisions d'aménagement et mesures appliquées ; **fin de tableau**, règle 38).
    m!("2764_examens_ex5_amenagements"),
    // Socle 38 examens, lot EX4 (2763, surveillances, indisponibilités ; **fin de tableau**, règle 38).
    m!("2763_examens_ex4_surveillances"),
    // Socle 37 orientation, lot OR1 (2740, paramètres, calendrier daté, types d'activité, catalogue, fiche Avenir ; **fin de tableau**, règle 38).
    m!("2740_orientation_or1_referentiels"),
    // Socle 37 orientation, lot OR2 (2742, plan par niveau, activités, public, encadrants, participations ; **fin de tableau**, règle 38).
    m!("2742_orientation_or2_plan_activites"),
    m!("2744_orientation_or3_entretiens_rencontres"),
    m!("2745_orientation_or4_carnet"),
    m!("2746_orientation_or5_affelnet"),
    m!("2748_orientation_or7_parcoursup"),
    m!("2750_orientation_or8_admission_suivi"),
    m!("2752_orientation_or9_devenir"),
    // Socle 38 examens, lot EX6 (2765, émargement, incidents ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2765_examens_ex6_jour_j"),
    // Socle 38 examens, lot EX7 (2766, sujets confidentiels, auteurs, journal d'accès, impressions ; **fin de tableau**, règle 38).
    m!("2766_examens_ex7_sujets"),
    // Socle 30, lot CH3a (2602 : brouillons d'action, paramètres, éléments, événements en ajout seul ; **fin de tableau**, règle 38).
    m!("2602_brouillons_action"),
    // Socle 30 (assistant IA), lot CH1 (plage 2600–2619) : réglages de l'IA de l'établissement, désactivée par défaut (2600). **Fin de
    // tableau**, règle 38. Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2600_ia_reglages"),
    // Socle 26, lot B4 (2613 : échéances de versement d'une bourse à la famille ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2613_bourses_b4_echeances"),
    // Socle 25, lot P1a (5500, plage 5500–5599 du socle 25) : caisses, sessions, mouvements, comptages (**fin de tableau**,
    // règle 38). Ses fonctions portent leur `search_path`. Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("5500_paiements_p1a_caisses"),
    // Socle 25, lot P1b (5501) : enveloppes de l'accueil (**fin de tableau**, règle 38). Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("5501_paiements_p1b_enveloppes"),
    // Socle 25, lot P1c (5502) : bordereaux de remise de chèques (**fin de tableau**, règle 38). `MIGRATION_TAG` inchangé.
    m!("5502_paiements_p1c_remises"),
    // Socle 25, lot P1d (5503) : contre-passation des encaissements, reçus et quittances stockés, annulation des règlements (**fin de
    // tableau**, règle 38). Ses fonctions portent leur `search_path`. `MIGRATION_TAG` inchangé.
    m!("5503_paiements_p1d_reglements"),
    // Socle 25, lots P9 (5512) et P10 (5513) : porte-monnaie de cantine, attestations (**fin de tableau**, règle 38).
    // Fonctions à `search_path` fixé. `MIGRATION_TAG` inchangé.
    m!("5512_paiements_p9_porte_monnaie"),
    m!("5513_paiements_p10_attestations"),
    // Socle 25, lot P13 (5514) : procédures de surendettement, relances gelées (**fin de tableau**, règle 38). `MIGRATION_TAG` inchangé.
    m!("5514_paiements_p13_surendettement"),
    // Socle 25 (5515) : clés d'idempotence des règlements et des recharges (**fin de tableau**, règle 38). `MIGRATION_TAG` inchangé.
    m!("5515_paiements_idempotence"),
    // Socle 25, lot P14 (5516) : régie d'EPLE, transmission à l'agent comptable, organismes payeurs (**fin de tableau**, règle 38). `MIGRATION_TAG` inchangé.
    m!("5516_paiements_p14_public_regie"),
    // Socle 12, lot AS7a (2290 : retards, billets d'entrée numérotés, retards en lot ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2290_assiduite_as7_retards"),
    // Socle 38 examens, lot EX8 (2767, copies, répartition, anonymat ; **fin de tableau**, règle 38).
    m!("2767_examens_ex8_copies"),
    // Socle 38 examens, lot EX9 (2768 ; **fin de tableau**, règle 38).
    m!("2768_examens_ex9_fraude"),
    // Socle 38 examens, lot EX10 (2769 ; **fin de tableau**, règle 38).
    m!("2769_examens_ex10_oraux"),
    // Socle 38 examens, lot EX11 (2770 ; **fin de tableau**, règle 38).
    m!("2770_examens_ex11_ccf"),
    // Socle 38 examens, lot EX12 (2771, inscriptions nationales, confirmations signées, corrections ; **fin de tableau**, règle 38).
    m!("2771_examens_ex12_inscriptions"),
    // Socle 51, lot PBA2 (3022 : unités post-bac, CFA partenaires, sous-publics, périodisation, unité du contrat ; **fin de tableau**, règle 38).
    m!("3022_postbac_pba2_unites"),
    // Socle 51, lot PBA4 (3024 : convention avec l'université, inscription parallèle ; 3025 : trinômes, colloscope, colles, notes, heures, crédits ; **fin de tableau**, règle 38).
    m!("3024_postbac_pba4_cpge_inscription"),
    m!("3025_postbac_pba4_cpge_colles"),
    // Socle 36 (suivi social, psychologique, protection de l'enfance), lot SO0 (plage 2720–2739) : règle d'accès des
    // familles, gel des notes cliniques, instantanés du dossier psychologue, clés composites. **Fin de tableau**,
    // règle 38. Numéro sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2720_suivi_so0_correctifs"),
    // Socle 36, lot SO1 (2721 : niveaux, cercles, cellule protection, empêchements, paramètres, journal des accès ; **fin de tableau**, règle 38).
    m!("2721_suivi_so1_niveaux_cercles"),
    // Socle 36, lot SO2 (2722 : dossiers, rédacteurs, versions scellées, validations ; 2723 : information des titulaires, transmissions, retours, pièces ; **fin de tableau**, règle 38).
    m!("2722_suivi_so2_ip_dossiers"),
    m!("2723_suivi_so2_ip_transmission"),
    // Socle 36, lot SO3 (2724 : préoccupations entrantes, prises, orientations, ajouts ; 2732 : escalade ; **fin de tableau**, règle 38).
    m!("2724_suivi_so3_preoccupations"),
    m!("2732_suivi_so3_escalade"),
    m!("2725_suivi_so4_demandes_rdv"),
    m!("2729_suivi_so11_conservation"),
    // Socle 36, lot SO5 (2726 : psychologue, coordination ; derrière l'attestation du DPO ; **fin de tableau**, règle 38).
    m!("2726_suivi_so5_psychologue"),
    // Socle 36, lot SO6 (2727 : fonds social ; **fin de tableau**, règle 38).
    m!("2727_suivi_so6_fonds_social"),
    // Socle 36, lot SO7 (2728 : cellule de veille et GPDS ; **fin de tableau**, règle 38).
    m!("2728_suivi_so7_cellule_veille"),
    // Socle 12, lot AS9a (2291 : dossier annuel d'assiduité, chronologie, trace de transmission d'un signalement ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2291_assiduite_as9_dossier"),
    // Socle 12, lot AS9b (2292 : alertes de suivi ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2292_assiduite_as9b_alertes_suivi"),
    // Socle 12, lot AS10 (2293 : journal des opérations d'appel hors ligne ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2293_assiduite_as10_operations_hors_ligne"),
    // Socle 12, lot AS8 (2294 : dispenses de présence et demandes de dispense ; **fin de tableau**, règle 38). Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2294_assiduite_as8_dispenses"),
    // Socle 38 examens, lot EX14 (2773, certifications : passages et attestations ; **fin de tableau**, règle 38).
    m!("2773_examens_ex14_certifications"),
    // Socle 38 examens, lot EX15 (2774, cérémonie de remise : invités, accord, opposition ; **fin de tableau**, règle 38).
    m!("2774_examens_ex15_ceremonie"),
    // Socle 42 voyages (731 : date limite d'inscription et modalités de paiement ; **fin de tableau**, règle 38). Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("731_sortie_inscription_paiement"),
    // Socle 23, lot B12 (2465 : demande d'explication sur un bulletin publié ; **fin de tableau**, règle 38). Fonction avec son `search_path`.
    m!("2465_bulletins_demandes_explication"),
    // Socle 17 (annonces), lot AN0 (plage 2340–2359) : aperçu à échéance, longueurs en caractères, RESTRICT sur les
    // destinataires. Règle 38 : fin de tableau. Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2340_annonces_an0"),
    m!("2341_annonces_an0_campagne_retrait"),
    // Socle 17, lot AN1a : brique `publications` (2341 ayant servi au retrait de campagne en AN0, les numéros du §27
    // sont décalés d'un cran). Fin de tableau (règle 38), sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2342_publications_an1a_socle"),
    // Socle 17, lot AN2a : validation à quatre yeux, programmation, expiration, épingle, corrections par version.
    m!("2343_publications_an2a_cycle"),
    // Socle 38 examens, lot EX16 (2775, centre d'examen : listes reçues, chaîne des sujets nationaux, purge, journal de lecture des aménagements ; **fin de tableau**, règle 38).
    m!("2775_examens_ex16_centre"),
    // Socle 49 (paie), RH19c : écritures comptables de la paie en brouillard (3074) et comptes de paie au plan (3075).
    // Elles lisent la comptabilité générale (`ent_cg_*`, 2961 à 2966) : fin de tableau (règle 38), sous 6434, `MIGRATION_TAG` inchangé.
    m!("3074_paie_rh19c_ecritures"),
    m!("3075_paie_comptes_plan"),
    // Socle 45 (CDI), lot BIB0–BIB1 (plage 2900–2919) : paramètres, autorités, sujets, séries, notices (2900) ;
    // localisations, compteur, exemplaires et faits (2901). **Fin de tableau**, règle 38. Numéros sous 6434 :
    // `MIGRATION_TAG` inchangé. Leurs fonctions portent leur `search_path`.
    m!("2900_cdi_catalogue"),
    m!("2901_cdi_exemplaires"),
    // Socle 45, lot BIB2 : catégories, règles et cartes à jeton (2902) ; prêts et faits de prêt (2903). **Fin de tableau**.
    m!("2902_cdi_emprunteurs"),
    m!("2903_cdi_prets"),
    // Socle 45, lot BIB3 : réservations de notices (2913, réserve 2913–2918). **Fin de tableau**, règle 38. Sous 6434 :
    // `MIGRATION_TAG` inchangé. Sa fonction porte son `search_path`.
    m!("2913_cdi_reservations"),
    // Socle 45, lot BIB4 : séries de classe et attributions (2914). **Fin de tableau**, règle 38. Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("2914_cdi_series"),
    // Audit 2026-12-11, constat R1 : six vues passent en `security_invoker`. **Fin de tableau**, règle 38 ;
    // `MIGRATION_TAG` **passe à 6435**.
    m!("6435_audit_vues_security_invoker"),
    // Audit 2026-12-11 (passe 2), P2-1 : majorité (précision de la date, 29 février). **Fin de tableau**, règle 38 ;
    // `MIGRATION_TAG` **passe à 6436**.
    m!("6436_audit_majorite_precision_29_fevrier"),
    // Socle 9, lot X2a : correspondances confirmées, mémoire de la source (empreintes). **Fin de tableau**, règle 38.
    m!("3903_echanges_correspondance"),
    // Socle 22, lot C7b (2452 : éléments adaptés d'un dispositif, rattachés à l'élément ordinaire ; **fin de tableau**, règle 38).
    m!("2452_competences_c7b_elements_adaptes"),
    // Socle 8, lot N12 (3811 : suivi d'un élève par un personnel ; **fin de tableau**, règle 38). Sous 6434 : `MIGRATION_TAG` inchangé.
    m!("3811_ntf_personnels"),
    // Socle 41, lot I7a (2831 : bilan de la semaine, brouillon puis publié, lignes figées à la publication ; **fin de
    // tableau**, règle 38). Ses deux fonctions portent leur `search_path`. `MIGRATION_TAG` inchangé (sous 6434).
    m!("2831_internat_i7_bilan"),
    // Socle 4, lot A3a (plage 4000–4099 : adresses structurées, foyers datés, résidence de l'élève ; **fin de tableau**, règle 38).
    m!("4000_foyer_adresse"),
    m!("4001_eleve_residence"),
    // Lot A4a (qualité juridique du lien, décisions sur l'autorité ; **fin de tableau**, règle 38).
    m!("4002_lien_decision_autorite"),
    // Socle 41, lot I9a (2833 : nuits du mois transmises au 24, versions en ajout seul et causes codées ; **fin de
    // tableau**, règle 38). Aucune fonction nouvelle. `MIGRATION_TAG` inchangé (sous 6434).
    m!("2833_internat_i9_nuits_mois"),
    // Socle 19, lot AG4 (2384 : rendez-vous individuels ; **fin de tableau**, règle 38).
    m!("2384_agenda_rdv"),
    m!("2385_agenda_campagne"),
    m!("2387_agenda_campagne_attente"),
    // Socle 26, lot B2b (2523 : barème par campagne, cycle de l'accord, relances sur dossiers incomplets ; **fin de tableau**, règle 38). Plage 2520–2539. Numéro sous 6429 : `MIGRATION_TAG` inchangé.
    m!("2523_bourses_b2b_bareme_cycle_relances"),
];

/// Tag de la **dernière** migration du socle — exposé par `/health` pour qu'un
/// appelant (orchestrateur, PRA, support) sache quel schéma tourne réellement.
/// Le test `migration_tag_suit_la_derniere_migration` échoue si on ajoute un
/// fichier sans mettre à jour cette constante.
pub const MIGRATION_TAG: &str = "6436_audit_majorite_precision_29_fevrier";

/// Clé advisory dédiée au chantier ENT (évite les courses CREATE TABLE en tests parallèles).
const ENT_MIGRATE_LOCK: i64 = 0x454E_545F_4D49_4752; // "ENT_MIGR"

pub async fn apply_socle_migrations(pool: &PgPool) -> Result<(), MigrateError> {
    // Le verrou advisory est lié à la *session* Postgres : lock + unlock
    // doivent passer sur la même connexion (sinon le pool laisse un ExclusiveLock
    // orphelin et bloque le prochain migrate — lab / ent-api concurrent).
    let mut lock_conn = pool.acquire().await?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(ENT_MIGRATE_LOCK)
        .execute(&mut *lock_conn)
        .await?;

    let result = apply_all(pool).await;
    if result.is_ok() {
        // Un signal visible, pas un simple avertissement de migration : une contrainte que la reprise n'a pas pu
        // valider reste NOT VALID tant que les données ne sont pas corrigées.
        let _ = contraintes_non_validees(pool).await;
        // Idem pour la sentinelle des verrous d'offre (I5) : une restauration `pg_restore --disable-triggers` la remet à
        // l'état « origine » et lui fait perdre `ENABLE ALWAYS`.
        let _ = sentinelles_non_toujours_actives(pool).await;
    }

    let unlock = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(ENT_MIGRATE_LOCK)
        .execute(&mut *lock_conn)
        .await;
    drop(lock_conn);
    result?;
    unlock?;
    Ok(())
}

/// Contraintes dont la validation est attendue (posées NOT VALID par une migration, validées après reprise).
pub const CONTRAINTES_A_VALIDER: [&str; 9] = [
    "ent_eleve_confidentialite_regles_chk",
    "ent_eleve_statut_chk",
    // 478 : posée NOT VALID, validée dans la même migration après dépublication des lignes publiées hors « moyenne ».
    "eva_moyenne_externe_publication_statut_chk",
    // 722 (socle 35, IN0) : clés composées des tables d'accompagnement, validées si aucune ligne ne les contredit.
    "ent_aesh_affectation_dispositif_etab_fkey",
    "ent_aesh_affectation_eleve_etab_fkey",
    "ent_amenagement_dispositif_etab_fkey",
    "ent_amenagement_eleve_etab_fkey",
    "ent_equipe_reunion_dispositif_etab_fkey",
    "ent_equipe_reunion_eleve_etab_fkey",
];

/// Noms des contraintes de `CONTRAINTES_A_VALIDER` qui sont encore NOT VALID ; chacune est **journalisée en
/// erreur** (au démarrage) avec son nom : les écritures futures sont contrôlées, mais des lignes existantes
/// restent hors règle et demandent une correction.
pub async fn contraintes_non_validees(pool: &PgPool) -> Result<Vec<String>, MigrateError> {
    let noms: Vec<(String,)> = sqlx::query_as(
        "SELECT conname::text FROM pg_constraint WHERE NOT convalidated AND conname = ANY($1) ORDER BY conname",
    )
    .bind(&CONTRAINTES_A_VALIDER[..])
    .fetch_all(pool)
    .await?;
    let noms: Vec<String> = noms.into_iter().map(|(n,)| n).collect();
    for n in &noms {
        tracing::error!(contrainte = %n, "contrainte NOT VALID : des lignes existantes sont hors règle, à corriger puis à valider");
    }
    Ok(noms)
}

/// Déclencheurs de la sentinelle des verrous d'offre (317, fonctions de 318) attendus en `ENABLE ALWAYS`.
pub const SENTINELLES_ATTENDUES: [&str; 7] = [
    "ent_inscription_sentinelle_decision_del_trg",
    "ent_inscription_sentinelle_decision_ins_trg",
    "ent_inscription_sentinelle_decision_upd_trg",
    "ent_inscription_sentinelle_offre_upd_trg",
    "ent_inscription_sentinelle_proposition_del_trg",
    "ent_inscription_sentinelle_proposition_ins_trg",
    "ent_inscription_sentinelle_proposition_upd_trg",
];

/// Vérification de santé au démarrage (I5, passe 7, moyen A) : déclencheurs `ent_inscription_sentinelle_*` dont l'état n'est pas
/// `ENABLE ALWAYS` (`tgenabled <> 'A'`) : suspendus (`DISABLE`) ou remis à « origine » par une restauration
/// (`pg_restore --disable-triggers` finit par `ENABLE TRIGGER ALL`). Chacun est **journalisé en erreur**, sans bloquer le démarrage
/// (la sentinelle est un filet, pas un contrôle de sécurité). Procédure : `docs/socles/03_INSCRIPTIONS_I5_LIVRAISON.md`.
pub async fn sentinelles_non_toujours_actives<'e, E: sqlx::PgExecutor<'e>>(ex: E) -> Result<Vec<String>, MigrateError> {
    // Contre-revue du pilote (passe 7) : la liste ATTENDUE est explicite, un déclencheur absent (supprimé, omis par une
    // restauration) est signalé (`absent`) comme un déclencheur non ALWAYS.
    let noms: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.nom, COALESCE(t.tgenabled::text, 'absent')
           FROM unnest($1::text[]) AS a(nom)
           LEFT JOIN pg_catalog.pg_trigger t ON t.tgname = a.nom AND NOT t.tgisinternal
          WHERE t.tgenabled IS DISTINCT FROM 'A'
          ORDER BY 1",
    )
    .bind(&SENTINELLES_ATTENDUES[..])
    .fetch_all(ex)
    .await?;
    for (n, etat) in &noms {
        tracing::error!(
            declencheur = %n, etat = %etat,
            "sentinelle des verrous d'offre absente ou non ENABLE ALWAYS : la recréer ou rétablir `ALTER TABLE … ENABLE ALWAYS TRIGGER …` (voir la procédure de restauration)"
        );
    }
    Ok(noms.into_iter().map(|(n, _)| n).collect())
}

/// Registre des migrations appliquées : `(nom, empreinte SHA-256 du fichier, date)`. Créé par le lanceur
/// lui-même (il doit exister avant la première migration) ; classé « Technique » au registre des tables.
const CREER_REGISTRE: &str = "CREATE TABLE IF NOT EXISTS ent_migration_appliquee (
    nom TEXT PRIMARY KEY CHECK (nom ~ '^[0-9]{3,4}_[a-z0-9_]+$' AND length(nom) <= 120),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    appliquee_le TIMESTAMPTZ NOT NULL DEFAULT now())";

/// Empreinte SHA-256 (hexadécimal) du texte d'un fichier de migration.
pub fn empreinte(sql: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(sql.as_bytes()).iter().map(|o| format!("{o:02x}")).collect()
}

/// Applique, dans l'ordre, les migrations **pas encore** enregistrées : une transaction par fichier, un
/// fichier appliqué une seule fois. Avant toute écriture, l'empreinte de chaque fichier déjà appliqué est
/// vérifiée : un fichier modifié est refusé (`MigrateError::FichierModifie`). Une base sans registre
/// (neuve, ou antérieure au registre) applique tout dans l'ordre ; les fichiers sont idempotents.
async fn apply_all(pool: &PgPool) -> Result<(), MigrateError> {
    sqlx::query(CREER_REGISTRE).execute(pool).await?;
    let appliquees: Vec<(String, String)> =
        sqlx::query_as("SELECT nom, empreinte FROM ent_migration_appliquee").fetch_all(pool).await?;
    for (nom, sql) in MIGRATIONS {
        if let Some((_, en_base)) = appliquees.iter().find(|(n, _)| n == nom) {
            let fichier = empreinte(sql);
            if *en_base != fichier {
                return Err(MigrateError::FichierModifie { nom: (*nom).to_string(), en_base: en_base.clone(), fichier });
            }
        }
    }
    for (nom, sql) in MIGRATIONS {
        if appliquees.iter().any(|(n, _)| n == nom) {
            continue;
        }
        appliquer_dans_une_transaction(pool, nom, sql).await?;
        tracing::info!(migration = %nom, "migration appliquée");
    }
    Ok(())
}

/// Tous les ordres d'un fichier + l'inscription au registre, dans **une** transaction : un échec n'en
/// laisse aucune trace (ni demi-fichier, ni inscription).
pub async fn appliquer_dans_une_transaction(pool: &PgPool, nom: &str, sql: &str) -> Result<(), MigrateError> {
    let mut tx = pool.begin().await?;
    for stmt in ordres(sql) {
        sqlx::query(&stmt).execute(&mut *tx).await?;
    }
    sqlx::query("INSERT INTO ent_migration_appliquee (nom, empreinte) VALUES ($1, $2)")
        .bind(nom)
        .bind(empreinte(sql))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Tests : applique les migrations dans l'ordre **jusqu'à** `dernier` (inclus), **sans** registre ni
/// transaction — reproduit une base antérieure au registre, migrée jusqu'à une version donnée.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn appliquer_jusqu_a(pool: &PgPool, dernier: &str) -> Result<(), MigrateError> {
    let mut trouve = false;
    for (nom, sql) in MIGRATIONS {
        apply_sql_file(pool, sql).await?;
        if *nom == dernier {
            trouve = true;
            break;
        }
    }
    assert!(trouve, "migration {dernier} inconnue");
    Ok(())
}

/// Gardes de rejeu (test seulement) : ordres exécutés **juste avant** le rejeu d'un fichier, dans `rejouer_tout`.
///
/// Un rejeu rejoue 644 après 648. Or 644 recrée `ent_sortie_document_type_v0c_chk` (6 types) quand elle est
/// absente, et 648 l'a supprimée en posant `ent_sortie_document_type_v1_chk` : sur une base qui contient déjà un
/// document de type V1 (`ordre_mission`, `autorisation_adulte`, `liste_nominative`), l'ADD de 644 échouait. La garde
/// pose une contrainte factice du même nom, la garde de 644 saute alors son bloc, et 648 la supprime ensuite.
/// Les migrations ne sont pas modifiées (règle 25) ; la production n'exécute jamais ce tableau.
///
/// **Tout futur couple « migration qui recrée une contrainte qu'une migration plus récente remplace » doit être
/// ajouté ici** (fichier concerné, ordre SQL idempotent, cause).
/// Retire les déclencheurs de la sentinelle des verrous d'offre sur la table des décisions (gardes de 304, 313 et 314).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const RETIRER_SENTINELLE_DECISIONS: &str = "DO $$
    DECLARE
        t TEXT;
    BEGIN
        IF to_regclass('ent_inscription_decision') IS NOT NULL THEN
            FOR t IN SELECT tgname FROM pg_trigger
                      WHERE tgrelid = 'ent_inscription_decision'::regclass AND NOT tgisinternal
                        AND tgname LIKE 'ent\\_inscription\\_sentinelle\\_%'
            LOOP
                EXECUTE format('DROP TRIGGER %I ON ent_inscription_decision', t);
            END LOOP;
        END IF;
    END $$";

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const GARDES_DE_REJEU: &[(&str, &str)] = &[
    // 304 rejoue sa reprise des décisions (`INSERT INTO ent_inscription_decision … SELECT` pour chaque dossier admis sans
    // décision) ; au rejeu, la sentinelle de 316/317 (verrou de l'offre exigé pour toute écriture de décision) existe déjà et
    // refuserait cet INSERT de reprise, qui ne tient aucun verrou. Comme pour une restauration de données (procédure
    // documentée : suspendre explicitement les déclencheurs de la sentinelle le temps de la reprise), on retire ici les
    // déclencheurs de la sentinelle sur la table des décisions ; 316 puis 317, rejouées plus loin dans le même rejeu, les
    // recréent (316 par ligne, 317 par instruction, `ENABLE ALWAYS`). Une base qui contient un dossier admis sans décision
    // rejoue ainsi 304 sans erreur.
    (
        "304_inscription_demarche_dossier",
        RETIRER_SENTINELLE_DECISIONS,
    ),
    // 313 et 314 rejouent aussi des écritures sur les décisions (reprise de `publiee_le`, chaînage `remplace_decision_id` sur
    // un historique non chaîné) sans verrou d'offre : même garde (passe 7, faible 1). 316, 317 et 318 recréent la sentinelle.
    ("313_inscription_decision_i5", RETIRER_SENTINELLE_DECISIONS),
    ("314_inscription_decision_i5_passe3", RETIRER_SENTINELLE_DECISIONS),
    (
        "644_sortie_prestataires",
        "DO $$ BEGIN
        IF to_regclass('ent_sortie_document') IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v0c_chk') THEN
            ALTER TABLE ent_sortie_document ADD CONSTRAINT ent_sortie_document_type_v0c_chk CHECK (true);
        END IF;
    END $$",
    ),
    // 2824 recrée l'index unique d'appel sans complément que 2826 remplace (un second appel « soir » complémentaire,
    // M-1, est permis) : sur une base qui contient un tel appel, le rejeu de 2824 échouerait (doublon). Un index
    // provisoire de même nom, non unique, fait ignorer la création (`IF NOT EXISTS`) ; 2826 le supprime de nouveau.
    (
        "2824_internat_i2_la_nuit",
        "DO $$ BEGIN
        IF to_regclass('ent_internat_appel') IS NOT NULL
           AND to_regclass('ent_internat_appel_perimetre_uq') IS NULL THEN
            CREATE INDEX ent_internat_appel_perimetre_uq ON ent_internat_appel (etablissement_id, nuit);
        END IF;
    END $$",
    ),
    // 2279 retire la colonne `repris_de` des cas de commission éducative ; au rejeu, 2270 recrée son index partiel sur
    // cette colonne (`CREATE UNIQUE INDEX IF NOT EXISTS … (etablissement_id, repris_de)`) et sa garde la lit : on la
    // repose, vide, juste avant 2270 ; 2279, rejouée plus loin, la retire de nouveau.
    (
        "2270_dis_d8_suivi_commission",
        "DO $$ BEGIN
        IF to_regclass('public.ent_dis_commission_cas') IS NOT NULL THEN
            ALTER TABLE public.ent_dis_commission_cas ADD COLUMN IF NOT EXISTS repris_de UUID;
        END IF;
    END $$",
    ),
    // 6422 recrée le CHECK d'objet du journal des accès sans `reunion` que 6423 élargit : sur une base qui porte déjà des
    // lignes `reunion` (tests des lots d'inclusion), l'ADD de 6422 échouerait au rejeu. On retire ces lignes de test (le
    // journal est en ajout seul : le déclencheur est suspendu le temps du DELETE, 6417 le recrée plus loin dans le rejeu).
    (
        "6422_inclusion_in4a_accompagnement",
        "DO $$ BEGIN
        IF to_regclass('public.ent_inc_acces') IS NOT NULL THEN
            ALTER TABLE public.ent_inc_acces DISABLE TRIGGER ent_inc_acces_ajout_seul_trg;
            DELETE FROM public.ent_inc_acces WHERE objet NOT IN ('parametre', 'referent', 'invite', 'journal', 'dossier', 'mesure', 'accompagnement');
            ALTER TABLE public.ent_inc_acces ENABLE TRIGGER ent_inc_acces_ajout_seul_trg;
        END IF;
    END $$",
    ),
    // Socle 49 (paie) : 2982, 2984 et 2985 recréent chacune `ent_rh_journal_action_check` avec la liste des gestes de leur lot ;
    // au rejeu, le journal contient déjà des gestes plus récents (tests des lots suivants) et l'ADD échouerait. On retire ces lignes
    // de test (journal en ajout seul : le déclencheur est suspendu le temps du DELETE, puis rétabli). **Tout lot qui élargit la
    // liste des gestes du journal RH ajoute ici sa garde et met à jour celle de ses prédécesseurs.**
    // 2982 : gestes du dossier (RH1b).
    (
        "2982_paie_rh1b_dossier",
        "DO $$ BEGIN
        IF to_regclass('public.ent_rh_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
            ALTER TABLE public.ent_rh_journal DISABLE TRIGGER ent_rh_journal_ajout_seul;
            DELETE FROM public.ent_rh_journal WHERE action NOT IN ('employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse', 'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu');
            ALTER TABLE public.ent_rh_journal ENABLE TRIGGER ent_rh_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2984 : gestes des contrats (RH2a).
    (
        "2984_paie_rh2a_contrats",
        "DO $$ BEGIN
        IF to_regclass('public.ent_rh_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
            ALTER TABLE public.ent_rh_journal DISABLE TRIGGER ent_rh_journal_ajout_seul;
            DELETE FROM public.ent_rh_journal WHERE action NOT IN ('employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse', 'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu', 'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee', 'remuneration_lue');
            ALTER TABLE public.ent_rh_journal ENABLE TRIGGER ent_rh_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2985 : gestes de l'essai et des fins de contrat (RH2b).
    (
        "2985_paie_rh2b_essai_ruptures",
        "DO $$ BEGIN
        IF to_regclass('public.ent_rh_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
            ALTER TABLE public.ent_rh_journal DISABLE TRIGGER ent_rh_journal_ajout_seul;
            DELETE FROM public.ent_rh_journal WHERE action NOT IN ('employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse', 'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu', 'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee', 'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee');
            ALTER TABLE public.ent_rh_journal ENABLE TRIGGER ent_rh_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2986 : gestes des compteurs et du régime de temps (RH3a).
    (
        "2986_paie_rh3a_compteurs_regime",
        "DO $$ BEGIN
        IF to_regclass('public.ent_rh_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
            ALTER TABLE public.ent_rh_journal DISABLE TRIGGER ent_rh_journal_ajout_seul;
            DELETE FROM public.ent_rh_journal WHERE action NOT IN ('employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse', 'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu', 'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee', 'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee', 'compteur_declare', 'compteur_mouvement', 'regime_defini');
            ALTER TABLE public.ent_rh_journal ENABLE TRIGGER ent_rh_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2412 rejoue la reprise de l'ancien cahier (`SELECT … FROM ent_cdt_reprise(NULL)`) ; en installation elle passe
    // avant 2407, mais au rejeu le gel des années closes (2407) existe déjà et refuserait, à raison, ses INSERT dans une
    // année figée : le gel n'a AUCUNE exception (une exception par pile d'appel ou par drapeau est contournable). On
    // retire donc ses déclencheurs juste avant 2412 ; 2407, rejouée plus loin dans le même rejeu, les recrée.
    (
        "2412_cdt_reprise",
        "DO $$
    DECLARE
        t TEXT;
    BEGIN
        FOREACH t IN ARRAY ARRAY['ent_cdt_entree', 'ent_cdt_entree_version', 'ent_cdt_entree_notion', 'ent_cdt_travail',
                                 'ent_cdt_travail_version', 'ent_cdt_travail_cible', 'ent_cdt_travail_format', 'ent_cdt_variante',
                                 'ent_cdt_variante_eleve', 'ent_cdt_contribution', 'ent_cdt_contribution_version', 'ent_cdt_lien',
                                 'ent_cdt_piece_jointe', 'ent_cdt_report']
        LOOP
            IF to_regclass(t) IS NOT NULL THEN
                EXECUTE format('DROP TRIGGER IF EXISTS %I ON %I', t || '_annee_figee', t);
            END IF;
        END LOOP;
    END $$",
    ),
];

/// Tests : rejoue **tous** les fichiers (sans passer par le registre) — simule une reprise d'anciennes
/// données (« legacy » insérées après coup) que les fichiers de reprise savent absorber.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn rejouer_tout(pool: &PgPool) -> Result<(), MigrateError> {
    rejouer_liste(pool, MIGRATIONS).await
}

/// Tests : `rejouer_tout` sur une liste donnée (le test d'échec de rejeu y ajoute un fichier qui échoue).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn rejouer_liste(pool: &PgPool, liste: &[(&str, &str)]) -> Result<(), MigrateError> {
    // Ces fichiers (reprises du lot D-036) lisent des colonnes retirées par 668 et 669 : on ne les rejoue
    // pas (il n'y a plus de ligne « héritée » à reprendre, les colonnes n'existent plus).
    const LISENT_UNE_COLONNE_RETIREE: &[&str] = &[
        "560_delegation_droits_normalises",
        "561_inscription_resolution",
        "562_inscription_scolarite_actuelle",
        "563_signalement_assiduite_detail",
        "662_d036_profil_jours_ouvres",
        "663_d036_parametre_type",
        "664_d036_import_ligne_typee",
        "665_d036_personne_plage_joignable",
        "666_d036_eleve_fusion_normalisee",
        "667_d036_personne_fusion_normalisee",
        // 469 appelle `eva_reprendre_tout()` : le rejeu de 467 vient de le REDÉFINIR dans sa version d'origine, qui lit
        // `ent_devoir`/`ent_note` (des vues sur `eva_*` depuis 472) et laisse un curseur ouvert sur `eva_resultat`
        // pendant la reprise (PostgreSQL refuse alors l'`ALTER TABLE` : « being used by active queries »). La reprise
        // est rejouée par le bloc final de 472, avec les fonctions de 472 (qui lisent les archives).
        "469_eva_v1_reprise_executee",
        // 2965 pose la liste fermée du journal comptable (`ent_cg_geste_action_check`) SANS les gestes budgétaires que 2966 y
        // ajoute. Rejoué après un test du budget (CG2), son `ADD CONSTRAINT` est refusé (23514) par les lignes du journal
        // qui portent déjà une action budgétaire (le journal est en ajout seul). 2966, rejoué juste après, repose la liste
        // définitive et complète ; la première pose de 2965 reste couverte par `apply_all` sur base neuve.
        "2965_cg1_analytique",
        // Même cause pour 2966 (CG2) : sa liste fermée ne porte pas les gestes d'achats que 2967 (CG5) y ajoute ; 2967, qui
        // relit la contrainte courante avant d'y ajouter les siens, reste rejouée.
        "2966_cg2_budget",
    ];
    // Connexion détachée : fermée en fin de fonction, ce qui libère le verrou de session même en cas d'erreur.
    let mut verrou = pool.acquire().await?.detach();
    // 7770042 : verrou des préparations de rôles (GRANT sur le catalogue), cf. `tests_rls_stricte`.
    sqlx::query("SELECT pg_advisory_lock(7770042)").execute(&mut verrou).await?;
    sqlx::query("SELECT pg_advisory_lock($1)").bind(CLE_REJEU).execute(&mut verrou).await?;
    let resultat: Result<(), MigrateError> = async {
        for (nom, sql) in liste {
            if LISENT_UNE_COLONNE_RETIREE.contains(nom) {
                continue;
            }
            // Palier des faibles, lot 4 (moyen 2 de la contre-revue cahier suites 2, en file) : un groupe de fichiers qui
            // recréent la même fonction se rejoue d'un bloc, dans une transaction, à la place de son premier membre ;
            // les membres suivants sont alors sautés.
            if let Some(groupe) = REJEUX_GROUPES.iter().find(|g| g.contains(nom)) {
                if groupe[0] != *nom {
                    continue;
                }
                let sqls: Vec<&str> = groupe
                    .iter()
                    .filter_map(|m| liste.iter().find(|(n, _)| n == m).map(|(_, q)| *q))
                    .collect();
                let mut tentative = 0u64;
                loop {
                    match apply_sql_files_rejeu_tx(pool, &sqls).await {
                        Err(MigrateError::Sqlx(sqlx::Error::Database(e)))
                            if tentative < 4 && e.code().is_some_and(|c| c.starts_with("40")) =>
                        {
                            tentative += 1;
                            tokio::time::sleep(std::time::Duration::from_millis(200 * tentative)).await;
                        }
                        r => break r?,
                    }
                }
                continue;
            }
            for (fichier, garde) in GARDES_DE_REJEU {
                if fichier == nom {
                    sqlx::query(garde).execute(&mut verrou).await?;
                }
            }
            // Un test voisin qui travaille sur les mêmes tables pendant le rejeu peut faire de lui la victime d'un
            // verrou mortel (40P01) ou d'un conflit de sérialisation (40001) : les fichiers sont idempotents, on
            // rejoue le fichier (cinq tentatives au plus, attente croissante).
            let mut tentative = 0u64;
            loop {
                match apply_sql_file_rejeu(pool, sql).await {
                    Err(MigrateError::Sqlx(sqlx::Error::Database(e)))
                        if tentative < 4 && e.code().is_some_and(|c| c.starts_with("40")) =>
                    {
                        tentative += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(200 * tentative)).await;
                    }
                    r => break r?,
                }
            }
        }
        Ok(())
    }
    .await;
    // Moyen C (passe 7) : un rejeu qui échoue après une garde (304, 313, 314 retirent la sentinelle) ne laisse **jamais** la
    // sentinelle absente pour les tests suivants : 316, 317 et 318 sont rejouées (elles la recréent), l'erreur d'origine est rendue.
    if resultat.is_err() {
        restaurer_sentinelle(pool).await;
    }
    resultat
}

/// Tests : recrée la sentinelle des verrous d'offre (316, 317, 318 dans l'ordre), appelée quand un rejeu échoue. Un échec ici est
/// journalisé et ne masque pas l'erreur d'origine.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn restaurer_sentinelle(pool: &PgPool) {
    for fichier in ["316_inscription_i5_suites_sentinelle", "317_inscription_i5_suites_passe6", "318_inscription_i5_suites_passe7"] {
        let (_, sql) = MIGRATIONS.iter().find(|(n, _)| *n == fichier).expect("migration de la sentinelle");
        // Contre-revue du pilote (passe 7) : mêmes nouvelles tentatives que le rejeu (40P01, 40001) ; un échec définitif est
        // écrit sur la sortie d'erreur (les tests n'ont pas d'abonné `tracing`).
        let mut tentative = 0u64;
        loop {
            match apply_sql_file_rejeu(pool, sql).await {
                Err(MigrateError::Sqlx(sqlx::Error::Database(e)))
                    if tentative < 4 && e.code().is_some_and(|c| c.starts_with("40")) =>
                {
                    tentative += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(200 * tentative)).await;
                }
                Err(e) => {
                    eprintln!("RESTAURATION DE LA SENTINELLE EN ÉCHEC ({fichier}) : {e}");
                    tracing::error!(migration = fichier, erreur = %e, "restauration de la sentinelle : échec");
                    break;
                }
                Ok(()) => break,
            }
        }
    }
}

/// Tests (chantier T1) : remet les clauses `search_path` en rejouant **690 seule**, sous les verrous des rejeux. D'autres
/// tests rejouent des fichiers de migration isolés dans la base commune, et chaque `CREATE OR REPLACE FUNCTION` efface la
/// clause ; les preuves de T1 (table temporaire homonyme sous le rôle applicatif) veulent l'état d'une installation.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn remettre_search_path(pool: &PgPool) -> Result<(), MigrateError> {
    let (_, sql) = MIGRATIONS
        .iter()
        .find(|(nom, _)| *nom == "690_t1_search_path_fonctions")
        .expect("690 est dans le tableau des migrations");
    let mut verrou = pool.acquire().await?.detach();
    sqlx::query("SELECT pg_advisory_lock(7770042)").execute(&mut verrou).await?;
    sqlx::query("SELECT pg_advisory_lock($1)").bind(CLE_REJEU).execute(&mut verrou).await?;
    let mut tentative = 0u64;
    loop {
        match apply_sql_file_rejeu(pool, sql).await {
            Err(MigrateError::Sqlx(sqlx::Error::Database(e)))
                if tentative < 4 && e.code().is_some_and(|c| c.starts_with("40")) =>
            {
                tentative += 1;
                tokio::time::sleep(std::time::Duration::from_millis(200 * tentative)).await;
            }
            r => break r,
        }
    }
}

/// Verrou consultatif entre les rejeux de migrations (exclusif) et les tests qui vérifient un déclencheur ou une
/// politique recréés par ces rejeux (partagé). Le rejeu est fait instruction par instruction : un `DROP TRIGGER`
/// suivi de son `CREATE` laisse un instant la table sans garde, et un test voisin qui vérifie cette garde
/// (ex. immuabilité de `ent_objet`, migration 500) voyait alors l'écriture acceptée. Deux rejeux en parallèle sont
/// aussi sérialisés.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const CLE_REJEU: i64 = 7770043;

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub struct GardeRejeu(sqlx::PgConnection);

/// Prend le verrou **partagé** : aucun rejeu ne tourne tant que la garde est tenue. À libérer avec `liberer()`.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn garde_rejeu_partagee(pool: &PgPool) -> GardeRejeu {
    let mut c = pool.acquire().await.expect("connexion").detach();
    sqlx::query("SELECT pg_advisory_lock_shared($1)").bind(CLE_REJEU).execute(&mut c).await.expect("verrou");
    GardeRejeu(c)
}

#[cfg(any(test, feature = "test-support"))]
impl GardeRejeu {
    #[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
    pub async fn liberer(mut self) {
        let _ = sqlx::query("SELECT pg_advisory_unlock_shared($1)").bind(CLE_REJEU).execute(&mut self.0).await;
    }
}

/// Ordres d'un fichier : commentaires retirés **avant** le découpage sur `;` (sinon un `;` dans un
/// commentaire deviendrait une « requête »), blocs `$$ … $$` préservés.
pub fn ordres(sql: &str) -> Vec<String> {
    let sans_commentaires: String = sql
        .lines()
        .filter(|l| !l.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join("\n");
    split_statements(&sans_commentaires)
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Applique un fichier ordre par ordre, sans transaction ni registre (tests seulement).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
async fn apply_sql_file(pool: &PgPool, sql: &str) -> Result<(), MigrateError> {
    for stmt in ordres(sql) {
        sqlx::query(&stmt).execute(pool).await?;
    }
    Ok(())
}

/// Groupes de fichiers rejoués **d'un bloc** par `rejouer_liste` (tests seulement). 2420 recrée
/// `ent_cdt_ecriture_gardee_fille()`, déjà recréée par 2419 : rejouées une à une sur une base partagée, la version de 2419
/// servait un instant les déclencheurs des tables posées par 2420 (`record "r" has no field "cours_id"`, rouges locaux de la
/// contre-revue cahier suites 2, moyen 2). Rejouées dans **une** transaction, les autres sessions ne voient que l'état
/// d'avant ou l'état d'après. Le groupe est rejoué à la place de son premier membre (2420 ne dépend d'aucun fichier placé
/// entre les deux dans le tableau).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const REJEUX_GROUPES: &[&[&str]] = &[&["2419_cdt_suites_gel_filles", "2420_cdt_suites2_gel_echeances"]];

/// Rejeu d'un groupe de fichiers dans une seule transaction ; un échec toléré (liste fermée de [`rejeu_tolere`]) est
/// annulé par un point de reprise, sans interrompre la transaction.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
async fn apply_sql_files_rejeu_tx(pool: &PgPool, sqls: &[&str]) -> Result<(), MigrateError> {
    let mut tx = pool.begin().await?;
    for sql in sqls {
        for stmt in ordres(sql) {
            sqlx::query("SAVEPOINT ent_rejeu_groupe").execute(&mut *tx).await?;
            match sqlx::query(&stmt).execute(&mut *tx).await {
                Ok(_) => {
                    sqlx::query("RELEASE SAVEPOINT ent_rejeu_groupe").execute(&mut *tx).await?;
                }
                Err(e) => {
                    let code = match &e {
                        sqlx::Error::Database(d) => d.code().map(|c| c.to_string()).unwrap_or_default(),
                        _ => String::new(),
                    };
                    if !rejeu_tolere(&code, &stmt) {
                        return Err(e.into());
                    }
                    sqlx::query("ROLLBACK TO SAVEPOINT ent_rejeu_groupe").execute(&mut *tx).await?;
                }
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Rejeu : comme `apply_sql_file`, mais un ordre qui vise `ent_note` ou `ent_devoir` comme **table** (colonne, index,
/// contrainte, suppression) est ignoré s'il échoue parce que ce sont désormais des **vues** de compatibilité en
/// lecture seule sur `eva_*` (472 : les anciennes tables sont des archives). Ces ordres appartiennent à des fichiers
/// anciens (008, 022, 111, 180, 460, 2402) dont la reprise ne porte plus sur ces objets ; tout autre échec reste fatal.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
async fn apply_sql_file_rejeu(pool: &PgPool, sql: &str) -> Result<(), MigrateError> {
    for stmt in ordres(sql) {
        if let Err(e) = sqlx::query(&stmt).execute(pool).await {
            let code = match &e {
                sqlx::Error::Database(d) => d.code().map(|c| c.to_string()).unwrap_or_default(),
                _ => String::new(),
            };
            if rejeu_tolere(&code, &stmt) {
                continue;
            }
            return Err(e.into());
        }
    }
    Ok(())
}

/// L'unique ordre de 460 qui échoue au rejeu en `42601` : l'archivage des doublons de notes (`SELECT n.*` face à
/// `ent_note_doublon_archive`, dont la forme ne suit plus celle de la vue). Texte **exact**, espaces normalisés.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const ORDRE_460_DOUBLONS: &str = "WITH classees AS ( SELECT n.id, first_value(n.id) OVER w AS garde FROM ent_note n LEFT JOIN (SELECT DISTINCT note_id FROM ent_note_correction) c ON c.note_id = n.id WHERE n.devoir_id IS NOT NULL WINDOW w AS (PARTITION BY n.etablissement_id, n.devoir_id, n.eleve_id ORDER BY (c.note_id IS NOT NULL) DESC, n.created_at DESC, n.id DESC) ), en_trop AS ( SELECT id, garde FROM classees WHERE id <> garde ), archivees AS ( INSERT INTO ent_note_doublon_archive SELECT n.*, e.garde, now() FROM ent_note n JOIN en_trop e ON e.id = n.id RETURNING id ) DELETE FROM ent_note WHERE id IN (SELECT id FROM archivees)";

/// Le rejeu tolère-t-il cet échec ? **Liste fermée** (V3c, M5) : avant, trois SQLSTATE (42809, 55000, 42601) étaient tolérés
/// pour tout ordre citant `ent_note` ou `ent_devoir`, ce qui aurait masqué une vraie faute de syntaxe dans une migration
/// future qui cite ces noms. Désormais :
/// * `42809` (« n'est pas une table ») : seulement une instruction qui cite `ent_note` ou `ent_devoir` comme identifiant
///   entier (colonne, index, contrainte, déclencheur sur ce qui est devenu une vue) ;
/// * `55000` : seulement l'appel exact `SELECT count(*) FROM ent_rattacher_classes()` (fonction de 112 redéfinie par le rejeu) ;
/// * `42601` : seulement l'ordre exact de 460 (`ORDRE_460_DOUBLONS`) ;
/// * tout autre code, ou tout autre ordre : fatal.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
fn rejeu_tolere(code: &str, stmt: &str) -> bool {
    let normalise = stmt.split_whitespace().collect::<Vec<_>>().join(" ");
    match code {
        "42809" => vise_ent_note_ou_devoir(stmt),
        "55000" => normalise == "SELECT count(*) FROM ent_rattacher_classes()",
        "42601" => normalise == ORDRE_460_DOUBLONS,
        _ => false,
    }
}

/// Vrai si l'ordre cite `ent_note` ou `ent_devoir` comme identifiant entier (pas `ent_note_periode`, `ent_devoir_archive`…).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
fn vise_ent_note_ou_devoir(stmt: &str) -> bool {
    let est_id = |c: char| c.is_ascii_alphanumeric() || c == '_';
    ["ent_note", "ent_devoir"].iter().any(|nom| {
        stmt.match_indices(nom).any(|(i, _)| {
            let avant = stmt[..i].chars().next_back();
            let apres = stmt[i + nom.len()..].chars().next();
            !avant.is_some_and(est_id) && !apres.is_some_and(est_id)
        })
    })
}

/// Découpe sur `;` **hors** blocs `$$ … $$` (corps de fonction plpgsql).
pub fn split_statements(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut dans_dollar = false;
    let mut rest = sql;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("$$") {
            dans_dollar = !dans_dollar;
            cur.push_str("$$");
            rest = &rest[2..];
            continue;
        }
        if c == ';' && !dans_dollar {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    out.push(cur);
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn le_rejeu_ne_tolere_que_les_ordres_exacts_attendus() {
        use super::{rejeu_tolere, ORDRE_460_DOUBLONS};
        // L'ordre exact de 460 est toléré en 42601 (espaces et retours à la ligne indifférents)…
        assert!(rejeu_tolere("42601", ORDRE_460_DOUBLONS));
        assert!(rejeu_tolere("42601", &ORDRE_460_DOUBLONS.replace(' ', "\n  ")));
        // …mais pas une autre faute de syntaxe qui cite `ent_note` (c'était toléré avant V3c).
        assert!(!rejeu_tolere("42601", "SELECT n.* FROM ent_note n WHERE n.etablissement_id = $1 AND"));
        assert!(!rejeu_tolere("42601", &format!("{ORDRE_460_DOUBLONS} -- modifié")));
        assert!(!rejeu_tolere("42601", "INSERT INTO ent_note_doublon_archive SELECT n.* FROM ent_note n WHERE n.etablissement_id = $1"));
        // 55000 : l'appel exact, pas un autre appel ni un ordre qui cite la vue.
        assert!(rejeu_tolere("55000", "SELECT count(*) FROM ent_rattacher_classes()"));
        assert!(!rejeu_tolere("55000", "UPDATE ent_note SET valeur = 1 WHERE etablissement_id = $1"));
        assert!(!rejeu_tolere("55000", "SELECT count(*) FROM ent_autre_fonction()"));
        // 42809 : DDL qui cite la vue comme identifiant entier ; pas `ent_note_periode`, ni un ordre qui ne la cite pas.
        assert!(rejeu_tolere("42809", "CREATE INDEX IF NOT EXISTS ent_note_eleve_idx ON ent_note (etablissement_id)"));
        assert!(rejeu_tolere("42809", "ALTER TABLE ent_devoir ADD COLUMN IF NOT EXISTS x INT"));
        assert!(!rejeu_tolere("42809", "ALTER TABLE ent_note_periode ADD COLUMN x INT"));
        // Tout autre code reste fatal, même pour un ordre qui cite ent_note.
        for code in ["42P01", "23505", "42703", "22P02", ""] {
            assert!(!rejeu_tolere(code, "ALTER TABLE ent_note ADD COLUMN IF NOT EXISTS statut TEXT"));
        }
    }

    use super::*;

    /// Garde anti-dérive : le tag annoncé par `/health` suit le dernier fichier
    /// de `migrations/`. Ajouter `092_xxx.sql` sans bumper `MIGRATION_TAG` fait
    /// échouer ce test (le tag est une preuve de schéma, il ne doit pas mentir).
    #[test]
    fn migration_tag_suit_la_derniere_migration() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/../../../migrations");
        let mut noms: Vec<String> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("lecture {}: {e}", dir.display()))
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".sql"))
            .collect();
        // Tri NUMÉRIQUE sur le préfixe : les plages à quatre chiffres (2820–2839, socle 41)
        // dépassent celles à trois chiffres, ce que le tri alphabétique ne voit pas.
        noms.sort_by_key(|n| {
            (
                n.split('_').next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0),
                n.clone(),
            )
        });
        let dernier = noms.last().expect("au moins une migration");
        let dernier = dernier.trim_end_matches(".sql");
        assert_eq!(
            dernier, MIGRATION_TAG,
            "MIGRATION_TAG doit pointer la dernière migration ({dernier})"
        );

        // Tous les fichiers sont compilés (aucune migration oubliée dans MIGRATIONS).
        assert_eq!(
            MIGRATIONS.len(),
            noms.len(),
            "chaque fichier de migrations/ doit être dans MIGRATIONS"
        );
    }

    /// Règle 38 (T1) : l'ordre des migrations **versées sur `ENT`** est figé. Une base déjà migrée n'applique une migration
    /// nouvelle qu'à la suite de celles qu'elle a déjà : insérée au milieu du tableau, elle passerait après 690 sur une base
    /// migrée mais avant sur une base neuve (fonctions sans `search_path`, ordre de rejeu faux). Toute migration nouvelle
    /// s'ajoute donc À LA FIN du tableau `MIGRATIONS`. La référence est `migrations_versees.txt`, **préfixe obligatoire** du
    /// tableau ; le pilote y ajoute, au versement, les migrations du lot versé (dans l'ordre du tableau).
    #[test]
    fn l_ordre_des_migrations_versees_est_fige_regle_38() {
        let figees: Vec<&str> = include_str!("migrations_versees.txt").lines().filter(|l| !l.trim().is_empty()).collect();
        let tableau: Vec<&str> = MIGRATIONS.iter().map(|(n, _)| *n).collect();
        let regle = "Règle 38 (docs/securite/T1_SEARCH_PATH.md, PILOTAGE) : une migration nouvelle s'ajoute À LA FIN du tableau \
                     MIGRATIONS, après toutes les migrations versées (migrations_versees.txt), jamais au milieu. Une base déjà \
                     migrée l'appliquerait dans un autre ordre qu'une base neuve (et après 690 : fonctions sans `search_path`). ";
        assert!(figees.contains(&"690_t1_search_path_fonctions"), "{regle}la liste de référence doit contenir 690");
        assert!(tableau.len() >= figees.len(), "{regle}des migrations versées ont disparu du tableau");
        for (i, attendue) in figees.iter().enumerate() {
            assert_eq!(
                tableau[i], *attendue,
                "{regle}position {i} : `{}` trouvée là où la migration versée `{attendue}` est attendue (insertion, déplacement ou retrait)",
                tableau[i]
            );
        }
    }

    /// D-036 : colonnes JSON/JSONB déclarées. `(table, colonne, catégorie, justification)`.
    /// Catégories : `exception` (permise par D-036) et `dette` (à normaliser, lot suivant ; voir
    /// `docs/D036_INVENTAIRE_JSON.md`). Les 13 colonnes normalisées (lots 1 et 2) ont été retirées par
    /// les migrations 668 et 669 : le test retranche les `DROP COLUMN` du schéma net, elles ne figurent
    /// donc plus ici. Toute nouvelle colonne JSONB hors de cette liste fait échouer
    /// `aucune_colonne_json_hors_liste_d036`.
    const COLONNES_JSON_D036: &[(&str, &str, &str, &str)] = &[
        ("ent_metier_event", "payload", "exception", "charge utile d'événement (file d'envoi / journal figé)"),
        ("ent_edt_import", "report_json", "exception", "rapport d'import figé, jamais relu comme source"),
        ("ent_journal_modif", "payload", "exception", "journal d'audit en ajout seul"),
        ("ent_passkey_credential", "passkey", "exception", "état opaque webauthn-rs"),
        ("ent_passkey_challenge", "state", "exception", "état opaque webauthn-rs (transitoire)"),
                ("ent_cdt_historique", "instantane", "exception", "instantané d'historique du cahier de textes"),
        ("ent_bulletin", "contenu", "exception", "copie figée d'un bulletin publié"),
        ("ent_eleve_orphelin", "ligne", "exception", "ligne mise en quarantaine, instantané figé"),
        ("ent_inscription_campagne_version", "instantane", "exception", "instantané d'historique de campagne"),
        ("ent_structure_journal", "avant", "exception", "journal de structure en ajout seul (valeur avant)"),
        ("ent_structure_journal", "apres", "exception", "journal de structure en ajout seul (valeur après)"),
        ("ent_eleve_fusion", "resume", "exception", "registre de fusion en ajout seul (résumé figé)"),
        ("ent_inscription_campagne", "regle_relance", "dette", "laissée : refonte prévue au socle finances 24-25 (lot F0 en cours)"),
    ];

    /// Colonnes JSON/JSONB déclarées dans les migrations (`CREATE TABLE` / `ADD COLUMN`).
    fn colonnes_json_des_migrations() -> Vec<(String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/../../../migrations");
        let mut fichiers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("lecture {}: {e}", dir.display()))
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "sql"))
            .collect();
        fichiers.sort();
        let mut trouvees = Vec::new();
        // Colonnes retirées par `ALTER TABLE … DROP COLUMN` (migrations de retrait D-036) : le schéma net
        // ne les contient plus, elles ne doivent donc plus figurer dans la liste déclarée.
        let mut retirees: Vec<(String, String)> = Vec::new();
        for f in fichiers {
            let texte = std::fs::read_to_string(&f).unwrap();
            let mut table: Option<String> = None;
            let mut dans_corps = false;
            for ligne in texte.lines() {
                let l = ligne.split("--").next().unwrap_or("").trim_end().to_lowercase();
                if l.trim().is_empty() {
                    continue;
                }
                // Corps de fonction ou bloc DO (`$$ … $$`) : pas de déclaration de colonne.
                let n = l.matches("$$").count();
                if dans_corps {
                    if n % 2 == 1 {
                        dans_corps = false;
                    }
                    continue;
                }
                if n % 2 == 1 {
                    dans_corps = true;
                    continue;
                }
                let mots: Vec<&str> = l
                    .split(|c: char| c.is_whitespace() || c == '(' || c == ',')
                    .filter(|m| !m.is_empty())
                    .collect();
                if mots.len() >= 3 && (mots[0] == "create" || mots[0] == "alter") && mots[1] == "table" {
                    let mut i = 2;
                    if mots.get(i) == Some(&"if") {
                        i += 3; // if not exists
                    }
                    if mots.get(i) == Some(&"only") {
                        i += 1;
                    }
                    table = mots.get(i).map(|t| t.trim_matches('"').to_string());
                }
                if let Some(t) = &table {
                    if let Some(p) = mots.iter().position(|m| *m == "drop") {
                        if mots.get(p + 1) == Some(&"column") {
                            let mut i = p + 2;
                            if mots.get(i) == Some(&"if") {
                                i += 2; // if exists
                            }
                            if let Some(c) = mots.get(i) {
                                retirees.push((t.clone(), c.trim_end_matches(';').trim_matches('"').to_string()));
                            }
                            if l.trim_end().ends_with(';') {
                                table = None;
                            }
                            continue;
                        }
                    }
                    let type_json = |m: &str| matches!(m.trim_end_matches(';'), "json" | "jsonb");
                    // `col jsonb …` en tête de ligne, ou `add column [if not exists] col jsonb`.
                    let mut candidat: Option<&str> = None;
                    if mots.len() >= 2 && type_json(mots[1]) {
                        candidat = Some(mots[0]);
                    }
                    if let Some(p) = mots.iter().position(|m| *m == "column") {
                        let mut i = p + 1;
                        if mots.get(i) == Some(&"if") {
                            i += 3;
                        }
                        if mots.get(i + 1).is_some_and(|m| type_json(m)) {
                            candidat = Some(mots[i]);
                        }
                    }
                    if let Some(c) = candidat {
                        if !matches!(c, "alter" | "add" | "column" | "returns" | "return") {
                            trouvees.push((t.clone(), c.trim_matches('"').to_string()));
                        }
                    }
                }
                if l.trim_end().ends_with(';') {
                    table = None;
                }
            }
        }
        trouvees.retain(|c| !retirees.contains(c));
        trouvees.sort();
        trouvees.dedup();
        trouvees
    }

    /// D-036 : aucune colonne JSON/JSONB ne peut apparaître sans être déclarée (et justifiée)
    /// dans `COLONNES_JSON_D036` ; la liste ne garde pas non plus d'entrée disparue.
    #[test]
    fn aucune_colonne_json_hors_liste_d036() {
        let trouvees = colonnes_json_des_migrations();
        let declarees: Vec<(String, String)> = COLONNES_JSON_D036
            .iter()
            .map(|(t, c, _, _)| (t.to_string(), c.to_string()))
            .collect();
        let inconnues: Vec<_> = trouvees.iter().filter(|c| !declarees.contains(c)).collect();
        assert!(
            inconnues.is_empty(),
            "colonne(s) JSON/JSONB non déclarée(s) (D-036 : normaliser en tables typées, ou déclarer \
             l'exception dans COLONNES_JSON_D036 et docs/socles/MIGRATIONS.md) : {inconnues:?}"
        );
        let disparues: Vec<_> = declarees.iter().filter(|c| !trouvees.contains(c)).collect();
        assert!(disparues.is_empty(), "entrée(s) obsolète(s) dans COLONNES_JSON_D036 : {disparues:?}");
        for (t, c, cat, just) in COLONNES_JSON_D036 {
            assert!(["exception", "dette"].contains(cat), "{t}.{c} : catégorie {cat}");
            assert!(!just.is_empty(), "{t}.{c} : justification manquante");
        }
    }
}
