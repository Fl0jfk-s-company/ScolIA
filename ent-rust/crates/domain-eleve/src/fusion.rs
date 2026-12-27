//! Socle 2 (l'élève), lot E6 — registre `TABLES_ELEVE` : TOUTE table qui porte `eleve_id`
//! et ce que devient chacune de ses lignes quand deux fiches d'élèves sont fusionnées (§7.10
//! de `docs/socles/02_ELEVE.md`).
//!
//! Même esprit que `TABLES_CLASSE` (référentiel) et que la garde SQL statique : un **test de
//! garde** (`ent-db`, `tests_eleve_fusion`) lit `information_schema` et **échoue** si une
//! table qui porte `eleve_id` n'est pas déclarée ici (ou si une table déclarée n'existe plus,
//! ou si la clé primaire déclarée n'est pas la vraie). Aucune table nouvelle n'échappe donc à
//! la fusion : l'auteur d'une migration doit choisir une stratégie.
//!
//! Deux stratégies seulement, volontairement :
//! * [`Strategie::Deplacer`] — toutes les lignes passent à l'élève conservé. Si une ligne de
//!   l'absorbé entre en conflit d'unicité avec une ligne du conservé (même année d'inscription,
//!   même INE, scolarisations qui se chevauchent…), la ligne **du conservé l'emporte** et celle
//!   de l'absorbé reste sur l'absorbé, listée dans l'aperçu et dans le registre de la fusion.
//! * [`Strategie::Reste`] — la table est un **historique** ou un **état propre à la fiche** :
//!   ses lignes restent attachées à l'élève absorbé (lisibles via la fusion, jamais perdues).
//!
//! Ce module est pur (aucune base de données) : le déplacement est dans `ent-db::eleve_fusion`.

/// Délai pendant lequel une fusion s'annule (Q-E16 : 30 jours, comme les personnes).
pub const DELAI_DEFUSION_JOURS: i64 = 30;

/// Ce que devient une table lors d'une fusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strategie {
    /// Les lignes passent à l'élève conservé ; en cas de conflit d'unicité, le conservé l'emporte.
    Deplacer,
    /// Les lignes restent sur l'élève absorbé (historique ou état propre à la fiche).
    Reste,
}

/// Une table qui porte `eleve_id`.
#[derive(Debug, Clone, Copy)]
pub struct TableEleve {
    pub table: &'static str,
    /// Colonnes de la clé primaire réelle (vérifiée contre la base par le test de garde).
    pub cle: &'static [&'static str],
    pub strategie: Strategie,
    /// Pourquoi la table reste sur l'absorbé (vide pour `Deplacer`).
    pub raison: &'static str,
    /// Condition SQL (alias `t`) : seules les lignes qui la vérifient passent à l'élève conservé ; les autres (historique)
    /// restent sur l'absorbé. Vide : toutes les lignes (cas général). Réservé aux tables dont seule la partie « vivante »
    /// doit suivre l'élève (vigilance active, inscription en cours, participation à une sortie non close).
    pub condition: &'static str,
}

impl TableEleve {
    /// Colonnes qui identifient une ligne **indépendamment de l'élève** (la clé sans `eleve_id`).
    pub fn cle_hors_eleve(&self) -> Vec<&'static str> {
        self.cle.iter().copied().filter(|c| *c != "eleve_id").collect()
    }
}

const fn d(table: &'static str, cle: &'static [&'static str]) -> TableEleve {
    TableEleve { table, cle, strategie: Strategie::Deplacer, raison: "", condition: "" }
}

/// Déplace seulement les lignes qui vérifient `condition` (SQL, alias `t`) ; le reste demeure sur l'absorbé.
const fn dc(table: &'static str, cle: &'static [&'static str], condition: &'static str) -> TableEleve {
    TableEleve { table, cle, strategie: Strategie::Deplacer, raison: "", condition }
}

const fn r(table: &'static str, cle: &'static [&'static str], raison: &'static str) -> TableEleve {
    TableEleve { table, cle, strategie: Strategie::Reste, raison, condition: "" }
}

/// Registre de toutes les tables qui portent `eleve_id` (ordre alphabétique).
pub const TABLES_ELEVE: &[TableEleve] = &[
    r("brs_aide_attribution", &["id"], "aide locale attribuée à un élève (socle 26, B6) : élève immuable (garde de la base), annulation motivée, jamais de suppression ; reste sur la fiche concernée, lisible via la fusion"),
    r("brs_dossier", &["id"], "dossier de bourse (socle 26, B0) : l'élève d'un dossier ne change pas (garde de la base) ; le dossier reste sur la fiche où il a été ouvert, lisible via la fusion"),
    r("brs_echeance", &["id"], "échéance de versement d'une bourse (socle 26, B4) : élève immuable (garde de la base), versement définitif ; reste sur la fiche du dossier, lisible via la fusion"),
    r("brs_fonds_demande", &["id"], "demande au fonds social (socle 26, B5) : élève immuable (garde de la base), ajout seul d'historique, décision définitive ; reste sur la fiche où elle a été déposée, lisible via la fusion"),
    r("brs_piece", &["id"], "pièce justificative d'un dossier de bourse (socle 26, B2) : élève immuable (garde de la base), ajout seul avec retrait daté ; reste sur la fiche du dossier, lisible via la fusion"),
    r("brs_prime", &["id"], "prime attachée à une bourse (socle 26, B7) : élève immuable (garde de la base), annulation motivée ; reste sur la fiche du dossier, lisible via la fusion"),
    r("brs_quotient", &["id"], "quotient familial en ajout seul (socle 26, B6) : une ligne par version, jamais modifiée ni supprimée ; reste sur la fiche où il a été saisi, lisible via la fusion"),
    r("brs_recours", &["id"], "recours après refus de bourse (socle 26, B7b) : élève immuable (garde de la base), décision définitive ; reste sur la fiche du dossier, lisible via la fusion"),
    r("brs_relance", &["id"], "relance d'un dossier de bourse incomplet (socle 26, B2b) : élève immuable (garde de l'ajout seul), journal sans modification ni suppression ; reste sur la fiche du dossier, lisible via la fusion"),
    r("cmp_attestation", &["id"], "fait daté et historisé (socle 22, C5) : l'élève d'une attestation ne change pas (garde de la base), le secrétariat l'annule et la saisit à nouveau sur la fiche conservée"),
    r("cmp_positionnement", &["id"], "positionnement de compétence (socle 22 C2) : élève immuable (déclencheur de 2444), historique en ajout seul ; reste sur la fiche où il a été saisi, lisible via la fusion ; la synthèse par élève conservé est une suite du lot C3"),
    r("cmp_projet_eleve", &["id"], "rattachement d'un élève à un projet (socle 22 C3c) : élève immuable (déclencheur de 2453), jamais supprimé ; reste sur la fiche où il a été posé, lisible via la fusion"),
    r("cmp_synthese", &["id"], "synthèse de période (socle 22 C3a) : élève immuable (déclencheur de 2446), historique en ajout seul ; reste sur la fiche où elle a été validée, lisible via la fusion"),
    r("cns_avis_professeur", &["id"], "avis et notes au président d'un conseil de classe (socle 23, B2) : l'élève et l'auteur ne changent pas (déclencheur), écriture fermée à l'ouverture de la séance ; reste sur la fiche concernée"),
    r("cns_delegues_sortie", &["id"], "trace des délégués sortis d'un conseil (socle 23, B3, CE-87) : ajout seul ; reste sur la fiche concernée"),
    r("cns_examen", &["id"], "examen d'un élève par un conseil de classe (socle 23, B3) : l'élève ne change pas (déclencheur), versionné avec historique en ajout seul, verrouillé à la tenue ; reste sur la fiche concernée"),
    r("cns_marquage", &["id"], "marquage « à discuter » d'un conseil de classe (socle 23, B2) : l'élève ne change pas (déclencheur), écriture fermée à l'ouverture de la séance ; reste sur la fiche concernée"),
    r("cons_echeance", &["id"], "échéance de conservation : suit l'objet et la fiche d'origine, dont elle garde le fait générateur"),
    r("cons_sortie", &["id"], "sortie déclarée pour cette fiche (socle 27, G6b) : ses échéances de conservation portent sur la fiche d'origine, elle y reste"),
    r("eleve_acces_famille_ferme", &["etablissement_id", "eleve_id"], "espace famille fermé par la sortie de cette fiche : ne doit pas fermer celui de la fiche conservée"),
    r("eleve_compte_suspendu", &["etablissement_id", "eleve_id"], "lien de compte mis de côté par la sortie de cette fiche : état propre à la fiche, rétabli par sa seule réintégration"),
    r("eleve_diffusion_coupee", &["etablissement_id", "eleve_id"], "coupure des diffusions posée par la sortie de cette fiche : ne doit pas museler la fiche conservée"),
    d("ent_absence", &["id"]),
    d("ent_absence_declaration", &["id"]),
    d("ent_absence_seance", &["id"]),
    d("ent_absence_signal", &["id"]),
    r("ent_accueil_alerte_pointage", &["id"], "pointage d'un élève pendant une alerte de mise en sûreté : preuve datée en ajout seul, qui reste sur la fiche concernée"),
    r("ent_accueil_remise", &["id"], "remise d'un élève à une personne : preuve datée en ajout seul (qui l'a emmené, qui l'a vérifié), qui reste sur la fiche concernée"),
    d("ent_aesh_affectation", &["id"]),
    r("ent_afaire", &["id"], "index des tâches du socle 29 : projection reconstructible, jamais une source de vérité ; le rapprochement ré-attache chaque tâche à l'élève conservé à partir de son propriétaire"),
    d("ent_affectation", &["id"]),
    r("ent_affectation_supprimee", &["archive_id"], "archive des affectations supprimées : trace en ajout seul, reste sur la fiche où la suppression a eu lieu"),
    r("ent_agenda_campagne_attente", &["id"], "inscription en liste d'attente d'une campagne : état éphémère propre à la fiche (garde d'unicité par hôte et par enfant), jamais rejoué pour l'élève conservé"),
    dc("ent_agenda_rdv", &["id"], "t.statut IN ('demande', 'propose', 'confirme', 'a_revoir')"),
    d("ent_agenda_session_inscription", &["id"]),
    r("ent_alternance_exception", &["id"], "exception individuelle au calendrier d'alternance (socle 51, PBA6) : motivée et datée, reste sur la fiche concernée"),
    r("ent_alternance_exception_journal", &["id"], "trace en ajout seul des exceptions d'alternance (socle 51, PBA6, 3029) : reste sur la fiche concernée"),
    d("ent_amenagement", &["id"]),
    d("ent_anniversaire_retrait", &["id"]),
    d("ent_appel_ligne", &["id"]),
    r("ent_appel_ligne_histo", &["id"], "historique des lignes d'appel en ajout seul (déclencheur) : trace du geste, reste sur la fiche où il a eu lieu"),
    r("ent_appel_operation", &["etablissement_id", "operation_id"], "journal des opérations d'appel hors ligne (socle 12, AS10), ajout seul : trace datée du résultat, reste sur la fiche concernée"),
    r("ent_apprentissage_contrat", &["id"], "contrat d'apprentissage (socle 51, PBA7) : copie de lecture dont l'élève ne se réécrit pas (déclencheur de 3030), il reste sur la fiche où il a été enregistré, lisible via la fusion"),
    r("ent_apprentissage_export_evaluation", &["id"], "ligne d'évaluation d'un export figé vers le CFA (socle 51, PBA8) : figée par déclencheur de 3039, reste sur la fiche concernée"),
    r("ent_apprentissage_export_ligne", &["id"], "ligne d'un export figé vers le CFA (socle 51, PBA8) : figée par déclencheur de 3037, reste sur la fiche concernée"),
    r("ent_as_adhesion", &["id"], "adhésion à l'association sportive (socle 43, PS4) : autorisation donnée pour cette fiche, élève immuable (garde de la base), elle reste sur la fiche concernée"),
    r("ent_as_convocation", &["id"], "convocation d'un élève à une rencontre sportive (socle 43, PS4) : élève immuable (garde de la base), fait daté qui reste sur la fiche concernée"),
    r("ent_as_membre", &["id"], "appartenance d'un élève à une équipe sportive (socle 43, PS4) : liée à l'adhésion de la même fiche, elle reste sur la fiche concernée"),
    d("ent_asd_absence", &["id"]),
    d("ent_asd_absence_seance", &["id"]),
    d("ent_asd_alerte", &["id"]),
    r("ent_asd_alerte_suivi", &["id"], "alerte de suivi recalculable (socle 12, AS9b) : une par élève, nature et mois ; reste sur la fiche d'origine, le recalcul la rend caduque si les faits changent"),
    r("ent_asd_avis_demi_journee", &["id"], "registre des avis d'absence par demi-journée : l'avis (socle 8) et son sort restent sur la fiche pour laquelle ils ont été émis"),
    r("ent_asd_contact", &["id"], "contact tracé avec la famille, en ajout seul (déclencheur) : reste sur la fiche concernée"),
    r("ent_asd_courrier", &["id"], "courrier postal préparé, décidé puis posté : champs d'origine figés (déclencheur), reste sur la fiche concernée"),
    d("ent_asd_demande", &["id"]),
    r("ent_asd_demi_journee", &["etablissement_id", "eleve_id", "jour", "periode"], "matérialisation recalculable du décompte : les épisodes suivent l'élève conservé, le recalcul reconstruit ses lignes"),
    d("ent_asd_dispense", &["id"]),
    r("ent_asd_dossier", &["id"], "dossier annuel d'assiduité (socle 12, AS9a) : un par élève et par année, référent désigné ; reste sur la fiche d'origine, lisible via la fusion"),
    r("ent_asd_dossier_evenement", &["id"], "chronologie du dossier annuel : ajout seul (déclencheur), élève immuable ; reste sur la fiche d'origine"),
    r("ent_asd_mois_arrete", &["etablissement_id", "eleve_id", "mois"], "décompte figé d'un mois arrêté, en ajout seul : reste sur la fiche pour laquelle il a été arrêté"),
    r("ent_asd_prevenir", &["id"], "décision « prévenir maintenant » en ajout seul (déclencheur) : trace datée de l'alerte, reste sur la fiche concernée"),
    r("ent_asd_rectification", &["id"], "rectification postérieure à l'arrêt, en ajout seul (déclencheur) : trace datée, reste sur la fiche concernée"),
    d("ent_asd_relance", &["id"]),
    d("ent_asd_relance_pause", &["id"]),
    r("ent_asd_retard", &["id"], "retard et billet d'entrée d'un élève (socle 12, AS7a) : ajout seul (déclencheur), élève immuable ; reste sur la fiche où il a été saisi, lisible via la fusion"),
    r("ent_asd_signalement_transmission", &["id"], "trace de la transmission d'un signalement d'assiduité : immuable (déclencheur) ; reste sur la fiche d'origine"),
    d("ent_asd_situation", &["id"]),
    r("ent_asd_vigilance", &["id"], "drapeau de vigilance posé par une personne (un seul vivant par élève, déclencheur) : décision sur la fiche, ne suit pas la fusion"),
    d("ent_auto_regle_exclusion", &["id"]),
    d("ent_bilan_cycle", &["id"]),
    r("ent_bts_attestation", &["id"], "attestation descriptive de BTS (socle 51, PBA3) : document délivré en ajout seul, reste sur la fiche concernée"),
    r("ent_bts_benefice", &["id"], "bénéfice de note de BTS (socle 51, PBA3) : seule la renonciation s'écrit, reste sur la fiche concernée"),
    r("ent_bts_candidat", &["id"], "candidature d'un étudiant à une session de BTS (socle 51, PBA3) : élève et forme immuables, reste sur la fiche concernée"),
    r("ent_bts_credit", &["id"], "crédits attribués à une épreuve de BTS (socle 51, PBA3) : versions en ajout seul, restent sur la fiche concernée"),
    r("ent_bul_demande", &["id"], "demande d'explication sur un bulletin publié (socle 23, BUL-260) : élève immuable (déclencheur), rien ne se supprime, seule la réponse s'ajoute une fois ; reste sur la fiche concernée, lisible via la fusion"),
    r("ent_bulletin", &["id"], "bulletin émis : document figé (contenu et élève immuables)"),
    d("ent_campagne_destinataire", &["campagne_id", "user_id"]),
    d("ent_carnet_entree", &["id"]),
    r("ent_carte_retrait", &["id"], "carte de retrait émise pour une personne : nominative et vérifiée sur la fiche pour laquelle elle a été remise, à réémettre après fusion"),
    d("ent_cdi_projet_inscrit", &["id"]),
    d("ent_cdi_venue", &["id"]),
    d("ent_cdt_abonnement", &["id"]),
    r("ent_cdt_affichage", &["eleve_id"], "réglages d'affichage de l'élève (une ligne par élève) : outil personnel, reste sur la fiche conservée"),
    d("ent_cdt_amenagement_simule", &["id"]),
    d("ent_cdt_coche", &["travail_id", "eleve_id"]),
    d("ent_cdt_continuite", &["id"]),
    d("ent_cdt_continuite_refus", &["etablissement_id", "eleve_id", "du"]),
    // Suites 2 (faible 8, D-069) : comme les notes d'accompagnement, seules les demandes de délai d'une année NON figée suivent
    // l'élève conservé (le gel de 2420 refuserait le déplacement d'une année close et ferait échouer toute la fusion).
    // Contre-revue du pilote (moyen 1, D-069) : seules les demandes encore OUVERTES suivent ; une demande décidée reste avec
    // la prolongation qu'elle a produite (`ent_cdt_echeance_eleve`, ajout seul, reste sur l'absorbé).
    dc("ent_cdt_delai_demande", &["id"], "t.etat = 'ouverte' AND NOT public.ent_cdt_annee_gelee(t.etablissement_id, public.ent_cdt_annee_de_travail(t.etablissement_id, t.travail_id))"),
    d("ent_cdt_depot_signalement", &["id"]),
    r("ent_cdt_echeance_eleve", &["id"], "prolongation individuelle en ajout seul (R-C9) : la ligne ne se réécrit pas, elle reste sur la fiche où elle a été accordée"),
    r("ent_cdt_groupe_membre", &["groupe_id", "eleve_id", "depuis"], "appartenance datée à un groupe de remise : historique propre à la fiche (garde d'unicité du groupe actif)"),
    // Contre-revue du pilote (suites cahier, Moyen 1) : seules les lignes d'une année NON figée suivent l'élève conservé ;
    // celles d'une année close restent sur l'absorbé (le gel refuserait le déplacement et ferait échouer toute la fusion).
    dc("ent_cdt_note_accompagnement", &["id"], "NOT public.ent_cdt_annee_gelee(t.etablissement_id, CASE WHEN t.entree_id IS NOT NULL THEN public.ent_cdt_annee_de_entree(t.etablissement_id, t.entree_id) ELSE public.ent_cdt_annee_de_travail(t.etablissement_id, t.travail_id) END)"),
    d("ent_cdt_relance", &["id"]),
    r("ent_cdt_remise", &["id"], "remise et dépôts immuables d'un élève (R-C9, une remise par élève et par travail) : l'œuvre reste sur la fiche de son auteur"),
    r("ent_cdt_resume_envoi", &["eleve_id", "semaine_debut"], "trace d'envoi du résumé hebdomadaire (un seul par élève et par semaine) : état propre à la fiche, jamais rejoué pour l'élève conservé"),
    r("ent_cdt_statut", &["id"], "constat du professeur en ajout seul (R-C12) : reste sur la fiche concernée"),
    r("ent_cdt_tentative", &["id"], "passation d'un exercice en ajout seul (réponses gelées à la remise) : la tentative reste sur la fiche où elle a été faite"),
    dc("ent_cdt_travail_cible", &["travail_id", "eleve_id"], "NOT public.ent_cdt_annee_gelee(t.etablissement_id, public.ent_cdt_annee_de_travail(t.etablissement_id, t.travail_id))"),
    dc("ent_cdt_variante_eleve", &["variante_id", "eleve_id"], "NOT public.ent_cdt_annee_gelee(t.etablissement_id, (SELECT public.ent_cdt_annee_de_travail(v.etablissement_id, v.travail_id) FROM public.ent_cdt_variante v WHERE v.etablissement_id = t.etablissement_id AND v.id = t.variante_id))"),
    d("ent_competence_evaluation", &["id"]),
    r("ent_competence_evaluation_journal", &["id"], "journal en ajout seul des positionnements remplacés (socle 22, CD1) : preuve datée, reste sur la fiche concernée"),
    d("ent_conflit_interet", &["id"]),
    d("ent_conseil_classe_dossier", &["id"]),
    r("ent_conseil_classe_dossier_journal", &["id"], "journal en ajout seul (2460) des décisions du conseil remplacées : preuve de ce qui a été décidé pour cette fiche ; reste sur la fiche d'origine, lisible via la fusion"),
    d("ent_contrainte_publiee", &["id"]),
    d("ent_convention_stage", &["id"]),
    r("ent_cours_membre", &["id"], "inclusion ou exclusion datée d'un cours : ligne immuable (seule l'annulation est permise), elle reste sur la fiche pour laquelle elle a été décidée"),
    r("ent_cpge_attestation", &["id"], "attestation descriptive de CPGE (socle 51, PBA-142) : document délivré et figé, reste sur la fiche concernée"),
    r("ent_cpge_colle_note", &["id"], "note de colle d'un étudiant (socle 51, PBA4) : versions en ajout seul (CPB-27), reste sur la fiche concernée"),
    r("ent_cpge_concours", &["id"], "résultat de concours déclaré (socle 51, PBA-143) : versions en ajout seul, reste sur la fiche concernée"),
    r("ent_cpge_credit_annuel", &["id"], "crédits annuels de CPGE (socle 51, PBA4) : décisions d'instance en ajout seul, restent sur la fiche concernée"),
    r("ent_cpge_inscription_parallele", &["id"], "inscription parallèle à l'université d'un étudiant de CPGE (socle 51, PBA4) : une par étudiant et par année, reste sur la fiche concernée"),
    r("ent_cpge_transmission_ligne", &["id"], "étudiant figurant sur une liste transmise à l'université (socle 51, PBA-133) : trace en ajout seul, reste sur la fiche concernée"),
    r("ent_cpge_trinome_membre", &["id"], "appartenance datée d'un étudiant à un trinôme de colle (socle 51, PBA4) : sans chevauchement, reste sur la fiche concernée"),
    d("ent_creneau_rdv", &["id"]),
    r("ent_dem_demande", &["id"], "demande du socle N1 : preuve en ajout seul (faits chaînés), identité et version gardées par la base ; la demande reste rattachée à la fiche sur laquelle elle a été déposée"),
    r("ent_depart", &["id"], "fiche de départ : état propre à la fiche (une seule en attente par élève), reste sur la fiche concernée, lisible via la fusion"),
    d("ent_dis_accueil_exclusion", &["id"]),
    d("ent_dis_alerte", &["id"]),
    d("ent_dis_alternative", &["id"]),
    d("ent_dis_archive_texte", &["id"]),
    d("ent_dis_choix_parents_majeur", &["id"]),
    d("ent_dis_commission_cas", &["id"]),
    d("ent_dis_confiscation", &["id"]),
    d("ent_dis_contestation_faits", &["id"]),
    d("ent_dis_demande_effacement", &["id"]),
    d("ent_dis_demande_saisine", &["id"]),
    d("ent_dis_eleve_suivi_adulte", &["id"]),
    d("ent_dis_etat_attendu", &["id"]),
    d("ent_dis_exclusion_cours", &["punition_id"]),
    d("ent_dis_fin_scolarite", &["id"]),
    d("ent_dis_gel", &["id"]),
    d("ent_dis_implique", &["id"]),
    d("ent_dis_mesure", &["id"]),
    d("ent_dis_mesure_conservatoire", &["id"]),
    d("ent_dis_observation", &["id"]),
    d("ent_dis_procedure", &["id"]),
    d("ent_dis_procedure_demande", &["id"]),
    d("ent_dis_procedure_incident", &["etablissement_id", "procedure_id", "incident_id"]),
    d("ent_dis_punition", &["id"]),
    d("ent_dis_recours", &["id"]),
    d("ent_dis_remise_eleve", &["id"]),
    d("ent_dis_responsabilisation", &["id"]),
    d("ent_dis_sanction", &["id"]),
    d("ent_dis_signalement", &["id"]),
    d("ent_dis_situation_lien", &["id"]),
    d("ent_dis_situation_mesure", &["id"]),
    d("ent_dis_situation_personne", &["id"]),
    d("ent_dis_suivi", &["id"]),
    d("ent_dis_sursis_revocation", &["id"]),
    d("ent_dis_suspension_acces", &["id"]),
    d("ent_dispense_vs", &["id"]),
    d("ent_doc_a_signer", &["id"]),
    r("ent_doc_document", &["id"], "document émis du socle 7 : identité, numéro et sujet immuables (déclencheur), le document reste rattaché à la fiche pour laquelle il a été émis ; le rattachement à la fiche conservée est une commande de classement tracée (documents.classer), jamais une réécriture"),
    r("ent_doc_lot_element", &["etablissement_id", "lot_id", "rang"], "élève d'un envoi de documents par lot : trace de ce qui a été préparé et émis pour cette fiche (le document émis y reste rattaché) ; un élément pas encore traité d'une fiche fusionnée est écarté à l'envoi"),
    r("ent_doc_mise_a_disposition", &["id"], "mise à disposition d'un exemplaire : titulaire figé par la base (seuls les accusés et le retrait s'ajoutent), elle reste sur la fiche d'origine ; le coffre de l'élève conservé se reconstruit par le classement des documents"),
    r("ent_doc_piece", &["id"], "pièce justificative du socle 7 : élève, déposant, original et empreinte immuables (déclencheur) et décisions en ajout seul, la pièce reste rattachée à la fiche pour laquelle elle a été déposée ; l'élève conservé redemande ou réutilise la pièce par la démarche (réutilisation confirmée), jamais par une réécriture"),
    r("ent_doc_piece_demande", &["id"], "demande de pièce du socle 7 : sujet immuable (déclencheur), la demande reste sur la fiche pour laquelle elle a été ouverte ; l'élève conservé reçoit ses propres demandes"),
    r("ent_doc_signataire", &["id"], "signataire d'un circuit de signature du socle 7 : identité, rôle et élève immuables (déclencheur), la signature chaînée est en ajout seul ; la ligne reste sur la fiche de l'élève pour laquelle le circuit a été lancé, jamais réécrite (la preuve garde ce qui a été signé, par qui)"),
    d("ent_dossier_proposition", &["id"]),
    d("ent_ecole_appel_ligne", &["etablissement_id", "appel_id", "eleve_id"]),
    d("ent_ecole_livret_periode", &["etablissement_id", "annee_id", "eleve_id", "periode"]),
    d("ent_ecole_livret_position", &["etablissement_id", "annee_id", "eleve_id", "periode", "domaine"]),
    d("ent_edt_abonnement", &["id"]),
    d("ent_edt_choix", &["campagne_id", "eleve_id", "rang"]),
    d("ent_edt_choix_affectation", &["campagne_id", "eleve_id"]),
    r("ent_edt_individuelle", &["id"], "version individuelle d'emploi du temps (socle 10, T5) : fait daté de la décision, dont l'effet est porté par `ent_cours_membre` (lui aussi immuable et laissé sur la fiche) ; elle reste sur la fiche pour laquelle elle a été décidée"),
    r("ent_edt_localisation_journal", &["id"], "journal en ajout seul (déclencheur) des lectures « où est cet élève » : trace de qui a regardé, reste sur la fiche consultée"),
    d("ent_eleve_assurance", &["id"]),
    d("ent_eleve_bourse", &["id"]),
    d("ent_eleve_capacite", &["id"]),
    d("ent_eleve_compte", &["etablissement_id", "eleve_id"]),
    d("ent_eleve_confidentialite", &["id"]),
    d("ent_eleve_contact_urgence", &["id"]),
    r("ent_eleve_coordonnee", &["id"], "coordonnées propres de l'élève (E7) : lignes à états gardés par la base (valeur immuable, retrait daté), personnelles à la fiche — l'élève conservé garde et vérifie les siennes ; celles de l'absorbé restent sur sa fiche"),
    r("ent_eleve_coordonnee_verification", &["id"], "code de vérification d'une coordonnée (empreinte seule, quinze minutes) : état éphémère propre à la coordonnée, jamais déplacé"),
    d("ent_eleve_dispense_repas", &["id"]),
    d("ent_eleve_dispositif", &["id"]),
    d("ent_eleve_document", &["id"]),
    d("ent_eleve_enseignement", &["id"]),
    r("ent_eleve_enseignement_a_traiter", &["id"], "diagnostic de la reprise des options en enseignements suivis"),
    d("ent_eleve_grille_repas", &["id"]),
    d("ent_eleve_identifiant", &["id"]),
    r("ent_eleve_identite", &["id"], "versions d'identité immuables : l'historique d'état civil reste sur la fiche absorbée"),
    r("ent_eleve_identite_a_traiter", &["id"], "diagnostic de la reprise des identités"),
    r("ent_eleve_identite_scellee", &["id"], "valeurs scellées des versions d'identité sensibles (E7, ajout seul) : suivent leur version, qui reste sur la fiche absorbée"),
    r("ent_eleve_indicateur", &["etablissement_id", "eleve_id", "code"], "pastilles de l'élève (E8) : projection recalculable depuis les tables sources, reconstruite pour la fiche conservée par l'événement `eleve.fusionne`"),
    d("ent_eleve_inscription", &["id"]),
    r("ent_eleve_inscription_a_traiter", &["id"], "diagnostic de la reprise des inscriptions"),
    d("ent_eleve_interdiction", &["id"]),
    d("ent_eleve_invitation", &["id"]),
    d("ent_eleve_lien", &["id"]),
    r("ent_eleve_lien_decision", &["id"], "décisions sur l'autorité (socle 4, A4a) : journal en ajout seul, propre au lien où elles ont été prises ; elles restent sur la fiche absorbée, lisibles via la fusion"),
    r("ent_eleve_majorite_evenement", &["eleve_id", "sorte"], "marqueurs de la tâche nocturne, propres à chaque fiche"),
    d("ent_eleve_mobilite", &["id"]),
    d("ent_eleve_modalite", &["id"]),
    d("ent_eleve_opposition_sortie", &["id"]),
    d("ent_eleve_option", &["id"]),
    r("ent_eleve_option_a_traiter", &["id"], "diagnostic de la reprise des options"),
    d("ent_eleve_option_annee", &["id"]),
    d("ent_eleve_option_groupe", &["source", "option_id"]),
    r("ent_eleve_orphelin", &["id"], "diagnostic des clés composées"),
    d("ent_eleve_periode", &["id"]),
    r("ent_eleve_photo", &["id"], "photos de l'élève (E7) : objets immuables du stockage, une photo validée au plus par fiche (index unique) ; la photo de l'absorbé reste sur sa fiche, l'élève conservé garde la sienne"),
    r("ent_eleve_photo_refus", &["id"], "refus de la photo administrative (E7) : décision de la famille propre à la fiche, jamais transposée à l'autre fiche"),
    r("ent_eleve_proposition", &["id"], "propositions déposées sur la fiche absorbée (immuables une fois décidées)"),
    r("ent_eleve_residence", &["id"], "résidence de l'élève (socle 4, A3a) : périodes sans chevauchement (exclusion de 4001), à reprendre pour la fiche conservée après revue ; elle reste sur la fiche où elle a été définie, lisible via la fusion"),
    r("ent_eleve_residence_exception", &["id"], "échange ponctuel de garde (socle 4, A3a) : propre à la fiche où il a été déclaré, sans chevauchement (exclusion de 4001)"),
    d("ent_eleve_scolarisation", &["id"]),
    d("ent_eleve_scolarite_annee", &["id"]),
    r("ent_eleve_scolarite_ecart", &["id"], "diagnostic du statut dérivé"),
    r("ent_eleve_statut", &["id"], "période de statut d'apprenant (socle 51, PBA1) : sans chevauchement et immuable (exclusion et déclencheur de 3020), elle reste sur la fiche où elle a été ouverte, lisible via la fusion"),
    r("ent_eleve_statut_journal", &["id"], "journal du statut d'apprenant (socle 51, PBA1) : ajout seul, reste sur la fiche concernée"),
    d("ent_equipe_reunion", &["id"]),
    r("ent_exa_amenagement_decision", &["id"], "décision d'aménagement d'examen : jamais déplacée automatiquement (décision nominative, la direction revoit après une fusion)"),
    r("ent_exa_candidat", &["id"], "candidat à une épreuve d'examen : jamais déplacé automatiquement (la fiche conservée et la fiche absorbée peuvent porter le même candidat), la direction revoit après une fusion"),
    r("ent_exa_ceremonie_invite", &["id"], "invité à une cérémonie de remise de diplômes (socle 38, EX15) : accord et opposition tracés pour la personne concernée, jamais déplacés automatiquement ; la direction revoit après une fusion"),
    r("ent_exa_ceremonie_opposition", &["id"], "opposition d'un diplômé à la publication de son nom (socle 38, EX15) : décision personnelle, reste sur la fiche concernée"),
    r("ent_exa_certification_passage", &["id"], "passage d'un élève à une certification (socle 38, EX14) : jamais déplacé automatiquement, la direction revoit après une fusion"),
    r("ent_exa_epreuve_public", &["id"], "cible individuelle du public d'une épreuve : jamais déplacée automatiquement, la direction revoit après une fusion"),
    r("ent_exa_inscription", &["id"], "inscription d'un candidat à une épreuve d'examen : jamais déplacée automatiquement, la direction revoit après une fusion"),
    d("ent_exa_resultat_officiel", &["id"]),
    r("ent_fac_ligne", &["id"], "ligne de facture : pièce comptable immuable une fois émise (déclencheur de la migration 520) et écriture réservée au service de facturation (R-F1, socle 24) ; elle reste sur la fiche facturée, la fusion ne réécrit jamais une pièce"),
    r("ent_fiche_rentree_enfant", &["fiche_id", "eleve_id"], "enfant couvert par la fiche de rentrée d'un titulaire (socle 4, A8) : la fiche est celle du titulaire et de la campagne ; la ligne reste sur la fiche élève concernée, lisible via la fusion (à rouvrir pour l'élève conservé)"),
    d("ent_fiche_sante", &["id"]),
    r("ent_fin_attestation", &["id"], "attestation de paiement scellée (socle 25, P10) : pièce datée et numérotée pour un élève et une période, jamais déplacée ni réécrite ; écriture réservée au service de facturation (R-F1)"),
    r("ent_fin_attestation_ligne", &["etablissement_id", "attestation_id", "rang"], "ligne de détail d'une attestation scellée (ajout seul) : elle suit son attestation, qui reste sur la fiche concernée"),
    r("ent_fin_consequence", &["id"], "conséquence d'un changement de payeur : historique financier proposé puis décidé par la comptabilité, il reste daté sur la fiche où il a été calculé"),
    r("ent_fin_controle_normal", &["etablissement_id", "annee_scolaire", "eleve_id", "code"], "contrôle de facturation déclaré normal par la comptabilité pour cette fiche : le contrôle repasse sur l'élève conservé"),
    r("ent_fin_designation", &["id"], "désignation de payeur datée : historique de qui a payé quoi et quand (R-F4), jamais déplacée ni réécrite ; la fusion reprend les payeurs de l'élève conservé par une nouvelle désignation, pas par une copie"),
    r("ent_fin_exception", &["id"], "geste ou aide accordé à un élève : décision datée de la comptabilité ou de la direction, non transférée à un autre élève sans décision"),
    r("ent_fin_journal", &["id"], "journal financier en ajout seul (R-F27) : trace des gestes, conservée telle quelle"),
    r("ent_fin_porte_monnaie", &["id"], "porte-monnaie de cantine d'un élève (un par élève et catégorie, contrainte d'unicité) : le solde est la somme des mouvements ajout seul ; il reste sur la fiche et la comptabilité transfère un reliquat par un mouvement daté, pas par une fusion"),
    r("ent_fin_prise_en_charge", &["id"], "prise en charge d'un organisme : engagement daté et référencé, il reste sur la fiche pour laquelle il a été accordé"),
    r("ent_fin_reduction_eleve", &["id"], "réduction accordée à un élève : décision datée de la comptabilité, non transférée à un autre élève sans décision ; écriture réservée au service de facturation (R-F1)"),
    r("ent_fin_tache", &["id"], "tâche du secrétariat ou de la comptabilité : trace de travail, elle reste sur la fiche concernée"),
    r("ent_fin_tarif_force", &["id"], "tarif corrigé à la main pour un élève : décision datée avec son motif, non transférée à un autre élève sans décision"),
    d("ent_formulaire_reponse", &["id"]),
    r("ent_frm_cible", &["id"], "cible résolue d'un formulaire du socle 18 (audience figée à la publication) : une ligne par élève, jamais réécrite, elle reste datée sur la fiche d'origine ; l'élève conservé garde ses propres cibles"),
    r("ent_frm_soumission", &["id"], "réponse envoyée à un formulaire du socle 18 : ajout seul (déclencheur), preuve de ce qu'un répondant a envoyé pour cet élève, elle reste sur la fiche pour laquelle elle a été donnée"),
    r("ent_fs_demande", &["id"], "demande d'aide du fonds social (socle 36 SO6), en ajout seul : la trace de la demande reste sur la fiche concernée"),
    r("ent_ia_conversation", &["id"], "conversation de l'assistant IA rattachée à un élève : propre à son propriétaire, effacée à échéance (effacer_apres), jamais déplacée automatiquement"),
    dc("ent_ia_exclusion", &["id"], "t.levee_le IS NULL"),
    d("ent_import_ligne", &["id"]),
    r("ent_inc_acces", &["id"], "journal des accès du socle 35 en ajout seul, sans contenu (R-INC11) : reste sur la fiche lue"),
    r("ent_inc_accompagnement", &["id"], "accompagnement humain d'un élève : jamais déplacé automatiquement (R-INC18), le référent revoit l'affectation après une fusion"),
    r("ent_inc_application", &["id"], "application d'une mesure notée par un professeur en ajout seul (R-INC23) : preuve datée, reste sur la fiche concernée, le référent revoit après une fusion"),
    r("ent_inc_besoin_signale", &["id"], "besoin signalé sur un élève, texte scellé : jamais déplacé automatiquement (CINC-27, R-INC18), le référent revoit après une fusion"),
    r("ent_inc_collectif_eleve", &["id"], "appartenance d'un élève à un dispositif collectif (ULIS, UPE2A, SEGPA) : jamais déplacée automatiquement (R-INC18), le coordonnateur revoit après une fusion"),
    r("ent_inc_demande_examen", &["id"], "demande d'aménagements d'examen d'un élève : jamais déplacée automatiquement (R-INC18), le référent revoit après une fusion"),
    r("ent_inc_dossier", &["id"], "dossier d'inclusion en préparation : jamais fusionné automatiquement (CINC-27, R-INC18), le référent revoit après une fusion"),
    r("ent_inc_invite_eleve", &["id"], "élève désigné à un invité extérieur : jamais déplacé automatiquement (CINC-27, R-INC18), le référent revoit l'invitation après une fusion"),
    r("ent_inc_liaison", &["id"], "dossier de liaison (départ ou arrivée) d'un élève : jamais déplacé automatiquement (R-INC17, R-INC18), le référent revoit après une fusion"),
    r("ent_inc_retour_eleve", &["id"], "avis de l'élève sur une mesure (aide, gêne) : jamais déplacé automatiquement (R-INC18), le référent revoit après une fusion"),
    r("ent_inc_reunion", &["id"], "réunion d'équipe autour d'un élève : jamais déplacée automatiquement (R-INC18), le référent revoit après une fusion"),
    r("ent_inc_signalement", &["id"], "non-application d'une mesure signalée par la famille ou l'élève : jamais déplacée automatiquement (CINC-27, R-INC18), le référent revoit après une fusion"),
    r("ent_inc_tutorat", &["id"], "tutorat d'un élève (tuteur adulte ou pair) : jamais déplacé automatiquement (R-INC18), le référent revoit après une fusion"),
    d("ent_infirmerie_passage", &["id"]),
    r("ent_infirmerie_passage_correction", &["id"], "correction d'un passage à l'infirmerie en ajout seul (socle 34 S0) : trace de preuve, reste sur la fiche où la correction a eu lieu"),
    d("ent_info_comp_valeur", &["id"]),
    d("ent_inscription_dossier", &["id"]),
    d("ent_inscription_lien_attente", &["id"]),
    d("ent_inscription_resolution", &["id"]),
    d("ent_inscription_suivi", &["id"]),
    r("ent_internat_absence", &["id"], "absence d'internat annoncée par la famille (statut, décision, régularisation) : engagement daté et tracé, jamais supprimé, il reste sur la fiche concernée"),
    d("ent_internat_affectation", &["id"]),
    r("ent_internat_appel_attendu", &["appel_id", "eleve_id"], "liste figée d'un appel de nuit (ajout seul) : ce qu'on croyait à l'heure de l'appel, elle reste sur la fiche pour laquelle elle a été figée"),
    r("ent_internat_bilan", &["id"], "bilan hebdomadaire de l'internat (brouillon, puis publié et figé par une personne) : il reste sur la fiche pour laquelle il a été relu et publié"),
    r("ent_internat_cas", &["id"], "cas de nuit (non retrouvé, retour tardif) : procédure, étapes et issue datées, jamais supprimés, ils restent sur la fiche concernée"),
    r("ent_internat_correspondant", &["id"], "correspondant d'internat désigné par la famille (personne, jours, suspension) : désignation datée qui reste sur la fiche pour laquelle elle a été faite"),
    r("ent_internat_derogation", &["id"], "dérogation de la direction en ajout seul : décision datée qui reste sur la fiche pour laquelle elle a été prise"),
    r("ent_internat_evenement_participant", &["id"], "élève participant à un événement de nuit (auteur présumé, victime, témoin) : fait daté en ajout seul, il reste sur la fiche concernée"),
    r("ent_internat_i3_fait", &["id"], "faits d'absence, de sortie, de correspondant et de requalification de contact en ajout seul : historique daté qui reste sur la fiche concernée"),
    r("ent_internat_installation_reservation", &["id"], "réservation d'un créneau d'installation (une confirmée par élève et par campagne, annulation datée) : rendez-vous pris pour cette fiche, il y reste ; la famille réserve à nouveau pour la fiche gardée"),
    r("ent_internat_lecture_sensible", &["id"], "journal des lectures sensibles de l'internat en ajout seul : trace d'accès, elle reste sur la fiche lue"),
    r("ent_internat_liaison", &["id"], "fait de liaison jour / nuit codé (jamais supprimé, masquage tracé) : il reste sur la fiche concernée"),
    r("ent_internat_nuit_exceptionnelle", &["id"], "nuit exceptionnelle datée (élève accueilli une nuit de plus) : décision qui reste sur la fiche pour laquelle elle a été prise"),
    r("ent_internat_nuit_mois", &["id"], "quantités mensuelles transmises à la facturation (versions en ajout seul) : calcul daté qui reste sur la fiche pour laquelle il a été fait"),
    r("ent_internat_perte_droit_fait", &["id"], "faits de perte de droit sur un lien en ajout seul : date immuable de la perte, elle reste sur la fiche concernée"),
    r("ent_internat_preoccupation", &["id"], "ouverture du circuit de préoccupation sans aucun contenu (adulte, élève, instant) en ajout seul : trace qui reste sur la fiche concernée"),
    d("ent_internat_presence", &["id"]),
    r("ent_internat_presence_fait", &["id"], "faits de présence en ajout seul (R-IT13) : l'historique de la nuit reste sur la fiche où il a été écrit"),
    r("ent_internat_registre_ligne", &["id"], "ligne du registre des internes produit à une date (R. 442-1), figée : elle reste sur la fiche pour laquelle il a été produit"),
    r("ent_internat_retrait", &["id"], "retrait de l'attendu de nuit, motif codé, annulable seulement : historique qui reste sur la fiche concernée"),
    r("ent_internat_sejour", &["id"], "séjour d'hébergement daté, sans chevauchement par élève : reste sur la fiche absorbée (le séjour de la fiche gardée se resynchronise sur le régime)"),
    r("ent_internat_sortie", &["id"], "sortie individuelle de l'internat (week-end, mercredi, soirée, correspondant) : engagement daté, départ et retour contrôlés, jamais supprimé, il reste sur la fiche concernée"),
    r("ent_internat_sortie_groupe_accord_hors_ligne", &["id"], "accord reçu hors ligne avec son auteur et sa date (R-IT24), en ajout seul : preuve qui reste sur la fiche pour laquelle elle a été donnée"),
    r("ent_internat_sortie_groupe_fait", &["id"], "journal des faits d'une sortie de groupe en ajout seul : historique daté qui reste sur la fiche concernée"),
    // M5 : une participation à une sortie NON CLOSE (brouillon, soumise, acceptée) suit l'élève conservé ; l'historique (sorties
    // closes, annulées, refusées) reste sur la fiche concernée. En cas de doublon, la ligne du conservé l'emporte.
    dc("ent_internat_sortie_groupe_participant", &["id"], "EXISTS (SELECT 1 FROM ent_internat_sortie_groupe g WHERE g.etablissement_id = t.etablissement_id AND g.id = t.sortie_groupe_id AND g.statut IN ('brouillon', 'soumise', 'acceptee'))"),
    d("ent_internat_suivi", &["id"]),
    // M5 : une inscription EN COURS (non retirée, temps prévu et non terminé) suit l'élève conservé ; le reste est de l'historique.
    dc("ent_internat_temps_participant", &["id"], "t.retire_le IS NULL AND EXISTS (SELECT 1 FROM ent_internat_temps x WHERE x.etablissement_id = t.etablissement_id AND x.id = t.temps_id AND x.statut = 'prevu' AND x.fin > now())"),
    r("ent_internat_tiers_autorise", &["id"], "tiers autorisé à récupérer l'élève (posé par le personnel à la demande écrite d'un titulaire, daté, révocable) : décision tracée qui reste sur la fiche pour laquelle elle a été prise"),
    // M5 : une vigilance ACTIVE (non levée, non échue) suit l'élève conservé ; les vigilances terminées restent sur la fiche concernée.
    dc("ent_internat_vigilance", &["id"], "t.au IS NULL OR t.au >= (now() AT TIME ZONE ent_internat_fuseau(t.etablissement_id))::date"),
    r("ent_internat_voeu_cohabitation", &["id"], "vœu de cohabitation d'une année (retrait daté) : saisi pour cette fiche, il y reste ; le responsable le ressaisit pour la fiche gardée"),
    r("ent_inv_invite", &["id"], "liste d'un événement daté : les noms y sont figés et l'ensemble est effacé après la durée de conservation de l'événement"),
    r("ent_ip_dossier", &["id"], "dossier d'information préoccupante ou de signalement (socle 36 SO2) : états tenus par déclencheur, versions figées et transmissions en ajout seul ; la preuve reste sur la fiche où elle a été écrite"),
    r("ent_jeune_aptitude", &["id"], "avis d'aptitude d'un mineur (socle 51, PBA10) : fait daté sans contenu médical, immuable (déclencheur de 3032), il reste sur la fiche concernée"),
    r("ent_journal_modif", &["id"], "journal d'audit en ajout seul : l'historique reste sur la fiche où il a été écrit"),
    d("ent_lien_attente", &["id"]),
    r("ent_mail_outbox", &["id"], "file d'envoi : messages déjà adressés"),
    d("ent_manuel_remise", &["id"]),
    d("ent_materiel_cles_attribution", &["id"]),
    d("ent_materiel_pret", &["id"]),
    r("ent_metier_event", &["id"], "événements déjà publiés : historique immuable"),
    d("ent_msg_brouillon", &["id"]),
    d("ent_msg_fil", &["id"]),
    d("ent_msg_fil_eleve", &["fil_id", "eleve_id"]),
    d("ent_msg_lot_eleve", &["lot_id", "eleve_id"]),
    d("ent_msg_mot", &["message_id"]),
    d("ent_msg_participant", &["id"]),
    d("ent_note_appreciation", &["id"]),
    d("ent_note_archive", &["id"]),
    d("ent_note_correction", &["id"]),
    d("ent_note_doublon_archive", &["id"]),
    d("ent_notification", &["id"]),
    d("ent_notification_envoi", &["id"]),
    d("ent_ntf_avis", &["id"]),
    r("ent_ntf_diffusion_cible", &["id"], "personne jointe par une diffusion (socle 8, N9) : trace d'envoi datée, jamais déplacée ; reste sur la diffusion concernée"),
    r("ent_ntf_suivi_eleve", &["id"], "suivi d'un élève par un agent (socle 8, N12) : fenêtre datée de 93 jours au plus, close jamais supprimée ; reste sur la fiche concernée"),
    r("ent_ntf_urgence_cible", &["id"], "personne jointe lors d'une alerte (socle 8, N10) : trace de crise datée, jamais déplacée ; reste sur l'alerte concernée"),
    r("ent_ori_activite_public", &["id"], "cible individuelle du public d'une activité d'orientation : jamais déplacée automatiquement, la direction revoit après une fusion"),
    r("ent_ori_admission", &["etablissement_id", "eleve_id", "annee_id"], "admission déclarée par l'élève pour l'année : jamais déplacée automatiquement, la direction revoit après une fusion"),
    r("ent_ori_aff_resultat", &["id"], "résultat d'affectation par tour (le dernier fait foi, l'historique reste) : jamais déplacé automatiquement, la direction revoit après une fusion"),
    r("ent_ori_aff_suivi", &["etablissement_id", "campagne_id", "eleve_id"], "suivi de la saisie Affelnet d'un élève : propre à la fiche, jamais déplacé automatiquement"),
    r("ent_ori_aff_trace", &["id"], "trace en ajout seul de la saisie Affelnet : historique propre à la fiche, jamais déplacé"),
    r("ent_ori_aff_voeu", &["id"], "vœu d'affectation d'un élève : jamais déplacé automatiquement, la direction revoit après une fusion"),
    r("ent_ori_avis_chef", &["id"], "avis du chef d'établissement sur un vœu Parcoursup : jamais déplacé automatiquement, la direction revoit après une fusion"),
    r("ent_ori_carnet_entree", &["id"], "entrée du carnet de parcours, qui appartient à l'élève : jamais déplacée automatiquement (une fiche absorbée garde son carnet), la direction revoit après une fusion"),
    r("ent_ori_consentement_ancien", &["id"], "consentement d'ancien élève (recontact, questionnaire) : jamais déplacé automatiquement, la direction revoit après une fusion"),
    r("ent_ori_devenir", &["id"], "devenir de l'ancien élève pour l'année de référence : jamais déplacé automatiquement, la direction revoit après une fusion"),
    r("ent_ori_entretien", &["id"], "entretien d'orientation (demande, compte rendu minimal) : jamais déplacé automatiquement, la direction revoit après une fusion"),
    r("ent_ori_fiche_avenir", &["id"], "fiche Avenir préparée d'un élève (une par année) : jamais déplacée automatiquement, la direction revoit après une fusion"),
    r("ent_ori_participation", &["id"], "participation d'un élève à une activité d'orientation (présence pointée) : jamais déplacée automatiquement, la direction revoit après une fusion"),
    r("ent_ori_psup_voeu", &["id"], "vœu Parcoursup déclaré par l'élève : jamais déplacé automatiquement, la direction revoit après une fusion"),
    r("ent_ori_rencontre", &["id"], "rencontre obligatoire d'orientation (une par élève et par campagne) : jamais déplacée automatiquement, la direction revoit après une fusion"),
    r("ent_ori_reorientation", &["id"], "demande de réorientation en cours d'année : jamais déplacée automatiquement, la direction revoit après une fusion"),
    r("ent_ori_suivi", &["id"], "suivi d'un élève sans solution (journal d'actions rattaché) : jamais déplacé automatiquement, la direction revoit après une fusion"),
    d("ent_orientation_avis", &["id"]),
    d("ent_pai", &["id"]),
    d("ent_pai_piece", &["id"]),
    d("ent_pai_signature", &["id"]),
    r("ent_pai_version_instantane", &["id"], "version figée d'un PAI en ajout seul (socle 34 S0) : preuve de ce qui a été signé, reste sur la fiche où elle a été écrite"),
    r("ent_parcours_attribution", &["etablissement_id", "id"], "attestation de parcours délivrée ou en préparation : unique par parcours et par élève, preuve de ce qui a été remis, elle reste sur la fiche concernée"),
    r("ent_part_inscription", &["id"], "inscription à une offre partenaire : datée, avec engagement et signature donnés pour cette fiche ; reste sur la fiche concernée, une nouvelle inscription se fait sur la fiche gardée"),
    r("ent_per_a_facturer", &["id"], "ligne à facturer d'une inscription périscolaire (socle 43) : liée à l'inscription, dont l'élève ne change pas ; reste sur la fiche où elle est née"),
    r("ent_per_inscription", &["id"], "inscription à une activité (socle 43) : élève immuable (garde de la base) ; reste sur la fiche concernée, une nouvelle inscription se fait sur la fiche gardée"),
    r("ent_per_ponctuel", &["id"], "exception d'un jour (étude, garderie) : fait daté d'une séance, reste sur la fiche concernée"),
    r("ent_per_presence", &["id"], "présence à une séance d'activité : fait daté, reste sur la fiche concernée"),
    r("ent_per_remise", &["id"], "remise de l'élève en fin d'activité : preuve datée figée (garde de la base), reste sur la fiche concernée"),
    d("ent_personne", &["id"]),
    r("ent_personne_fusion_contact_supprime", &["fusion_id", "id"], "copie d'un contact d'urgence supprimé par une fusion de personnes : trace de restauration, reste sur la fiche où la fusion a eu lieu"),
    r("ent_personne_fusion_lien_supprime", &["fusion_id", "id"], "copie d'un lien supprimé par une fusion de personnes : trace de restauration, reste sur la fiche où la fusion a eu lieu"),
    r("ent_postbac_boursier", &["id"], "déclaration de boursier (socle 51, PBA5) : sans échelon, propre à la fiche où elle a été faite ; lisible via la fusion"),
    r("ent_postbac_designation", &["id"], "destinataire désigné par un étudiant majeur (socle 51, PBA5) : choix personnel daté et révocable, reste sur la fiche concernée"),
    r("ent_postbac_dispense_assiduite", &["id"], "dispense d'assiduité d'un étudiant (socle 51, PBA5) : décision de la direction, reste sur la fiche concernée"),
    r("ent_postbac_info_crous", &["id"], "information préalable de l'étudiant porté sur une liste CROUS (socle 51, PBA5) : trace de la procédure contradictoire, reste sur la fiche concernée"),
    r("ent_postbac_justificatif_demande", &["id"], "demande de justificatif d'assiduité (socle 51, PBA5) : procédure contradictoire tracée, immuable une fois conclue ; reste sur la fiche concernée"),
    r("ent_postbac_liste_crous_ligne", &["id"], "ligne d'une liste CROUS (socle 51, PBA5) : figée à la signature de la direction ; reste sur la fiche concernée"),
    r("ent_pret_serie_attribution", &["id"], "attribution d'un exemplaire de série de classe à un élève (socle 45, BIB4) : historique de prêt en ajout seul, reste sur la fiche concernée"),
    d("ent_prev_entretien", &["id"]),
    d("ent_prev_opposition", &["id"]),
    r("ent_procuration", &["id"], "procuration demandée par un titulaire et validée par le secrétariat : décision datée qui reste sur la fiche pour laquelle elle a été prise"),
    d("ent_psy_dossier", &["id"]),
    r("ent_psy_dossier_instantane", &["id"], "version figée du dossier psychologue en ajout seul (socle 36 SO0) : preuve de ce qui a été écrit, reste sur la fiche où elle a été écrite"),
    d("ent_psy_entretien", &["id"]),
    d("ent_psy_rdv", &["id"]),
    r("ent_pub_destinataire", &["id"], "audience résolue d'une publication : preuve de ce qui a été adressé, reste sur la fiche où la publication a eu lieu"),
    r("ent_push_outbox", &["id"], "file d'envoi : notifications déjà adressées"),
    r("ent_rdv_fait", &["id"], "fil de faits d'un rendez-vous en ajout seul : reste sur la fiche où le fait a eu lieu"),
    r("ent_rep_eleve", &["etablissement_id", "campagne_id", "eleve_id"], "avis et classe proposée d'une campagne de répartition : propre à la fiche, la direction relance le calcul après une fusion"),
    r("ent_rep_journal", &["id"], "trace en ajout seul des décisions sur les spécialités et la répartition : reste sur la fiche concernée"),
    r("ent_rep_lien", &["etablissement_id", "campagne_id", "eleve_id", "autre_id", "genre", "cree_par"], "camarades à séparer ou souhaités pour une campagne de répartition : propre à la fiche, à ressaisir après une fusion"),
    d("ent_repas_badge", &["id"]),
    r("ent_repas_consigne_lecture", &["id"], "journal des lectures de consignes alimentaires en ajout seul (R-RS15) : reste sur la fiche lue"),
    d("ent_repas_demande_remise", &["id"]),
    d("ent_repas_fin_inscription", &["id"]),
    d("ent_repas_mois_ligne", &["id"]),
    d("ent_repas_non_repas", &["id"]),
    d("ent_repas_panier_remis", &["id"]),
    d("ent_repas_passage", &["id"]),
    d("ent_repas_preference", &["id"]),
    d("ent_repas_repassage", &["id"]),
    d("ent_repas_reservation", &["id"]),
    d("ent_retard", &["id"]),
    r("ent_rh_aesh_eleve", &["id"], "élève accompagné par un AESH sur une période (socle 49, RH25) : suivi de service daté, sans chevauchement par AESH et par élève (exclusion) ; il reste sur la fiche concernée, lisible via la fusion"),
    r("ent_san_acces", &["id"], "journal des accès santé en ajout seul (R-S8) : reste sur la fiche lue"),
    r("ent_san_acces_majeur", &["id"], "accès rouvert par l'élève majeur (R-S13) : à rouvrir par lui sur la fiche conservée"),
    r("ent_san_accident", &["id"], "fiche d'accident (registre), ajout seul : un fait daté, il reste sur la fiche où il a eu lieu"),
    r("ent_san_consigne", &["id"], "consigne de santé publiée par le cercle de soins, sans réécriture : la santé ne suit pas une fusion (SD-16), le cercle republie sur la fiche conservée"),
    r("ent_san_crise_cas", &["id"], "cas nominatif d'une situation de crise ouverte par le cercle de soins, en ajout seul : la santé ne suit pas une fusion (SD-16), il reste sur la fiche où le cas a été ouvert"),
    r("ent_san_eviction", &["id"], "éviction scolaire décidée par l'infirmerie, datée et journalisée : la santé ne suit pas une fusion (SD-16), elle reste sur la fiche où elle a été décidée"),
    r("ent_san_inaptitude", &["id"], "inaptitude à l'EPS d'après certificat, sans réécriture : la santé ne suit pas une fusion (SD-16), l'infirmerie la reprend sur la fiche conservée"),
    r("ent_san_mouvement", &["id"], "registre des mouvements de l'infirmerie en ajout seul (R-S9) : un fait daté, il reste sur la fiche où le passage a eu lieu"),
    r("ent_san_pai", &["id"], "PAI v2 du registre de l'infirmerie, versions figées et signées : la santé ne suit pas une fusion (SD-16), l'infirmerie le reprend sur la fiche conservée"),
    r("ent_san_remise", &["id"], "remise contrôlée d'un élève par l'infirmerie, en ajout seul : un fait daté, il reste sur la fiche où il a eu lieu"),
    r("ent_san_sortie_pai_decision", &["id"], "décision de participation sous PAI pour une sortie (VOY-196), ajout seul : un fait daté, il reste sur la fiche où il a été pris ; la santé ne suit pas une fusion (SD-16)"),
    r("ent_san_sortie_secours", &["id"], "premier secours saisi pendant une sortie (VOY-193), ajout seul : un fait daté, il reste sur la fiche où il a eu lieu"),
    r("ent_san_trousse", &["id"], "trousse d'élève tenue par l'infirmerie, journalisée : la santé ne suit pas une fusion (SD-16), l'infirmerie la réenregistre sur la fiche conservée"),
    r("ent_san_vaccination_admission", &["id"], "contrôle vaccinal à l'admission, constaté par l'infirmerie : la santé ne suit pas une fusion (SD-16), il reste sur la fiche où il a été constaté"),
    d("ent_signalement_assiduite", &["id"]),
    r("ent_sms_outbox", &["id"], "file d'envoi : SMS déjà adressés"),
    d("ent_sortie_autorisation", &["id"]),
    d("ent_sortie_autorisation_detail", &["etablissement_id", "eleve_id"]),
    d("ent_sortie_bilan_piece_eleve", &["id"]),
    d("ent_sortie_controle", &["id"]),
    d("ent_sortie_demande", &["id"]),
    d("ent_sortie_participant", &["id"]),
    d("ent_sortie_publication_photo_eleve", &["id"]),
    r("ent_sortie_repercussion", &["id"], "journal des répercussions du cœur sur un séjour (source, effet, décision), historique daté qui reste sur la fiche concernée"),
    d("ent_sortie_reprise_participant", &["id"]),
    r("ent_spe_choix", &["etablissement_id", "campagne_id", "eleve_id", "creneau_id"], "créneaux choisis pour la découverte des spécialités : propres à la fiche (places et non-doublon), à reprendre à la main après une fusion"),
    r("ent_spe_validation", &["etablissement_id", "campagne_id", "eleve_id"], "validation des choix de spécialités : porte sur les choix restés sur la fiche"),
    d("ent_stage", &["id"]),
    d("ent_stage_periode_public", &["id"]),
    r("ent_sui_acces_majeur", &["id"], "accès ouvert par l'élève majeur à un titulaire (socle 36 SO5), révoqué une fois au plus : historique qui reste sur la fiche concernée"),
    r("ent_sui_communication", &["id"], "communication d'un professionnel à un titulaire (socle 36 SO5), texte scellé, en ajout seul : la trace reste sur la fiche concernée"),
    r("ent_sui_consentement", &["id"], "accord d'un titulaire à un bilan ou à un suivi (socle 36 SO5), retiré une fois au plus : preuve qui reste sur la fiche concernée"),
    r("ent_sui_demande", &["id"], "demande d'un élève à parler à quelqu'un (socle 36 SO4), message scellé, en ajout seul : la trace de la demande reste sur la fiche où elle a été faite"),
    r("ent_sui_entretien", &["id"], "entretien tenu avec un professionnel, sans note (socle 36 SO5), en ajout seul : historique qui reste sur la fiche concernée"),
    r("ent_sui_opposition_eleve", &["id"], "opposition de l'élève à une communication à ses parents (socle 36 SO5), levée une fois au plus : preuve qui reste sur la fiche concernée"),
    r("ent_sui_preoccupation", &["id"], "préoccupation transmise par un adulte (socle 36 SO3), texte scellé, en ajout seul : la trace de ce qui a été dit reste sur la fiche concernée"),
    r("ent_sui_preoccupation_ajout", &["id"], "complément, élève corrigé ou regroupement d'une préoccupation (socle 36 SO3), en ajout seul : historique qui reste sur la fiche d'origine"),
    r("ent_sui_rdv", &["id"], "rendez-vous de suivi avec un professionnel (socle 36 SO4), états tenus par déclencheur, jamais supprimé : historique qui reste sur la fiche concernée"),
    r("ent_sui_suivi", &["id"], "suivi ouvert puis clos par un professionnel (socle 36 SO5) : historique qui reste sur la fiche concernée"),
    r("ent_sui_veille_situation", &["id"], "situation suivie par la cellule de veille (socle 36 SO7), motif codé, en ajout seul : historique qui reste sur la fiche concernée"),
    r("ent_transport_abonnement", &["id"], "abonnement de transport (socle 43) : élève immuable (garde de la base) ; reste sur la fiche concernée, un nouvel abonnement se saisit sur la fiche gardée"),
    r("ent_transport_adapte", &["id"], "transport adapté (socle 43) : droit daté attaché à la décision ; reste sur la fiche concernée, à ressaisir sur la fiche gardée"),
    r("ent_transport_alerte", &["id"], "alerte « dernier car » envoyée (socle 43) : fait daté, reste sur la fiche concernée"),
    d("ent_travail_eleve", &["travail_id", "eleve_id"]),
    d("ent_travail_remise", &["id"]),
    r("ent_vigilance_vu", &["id"], "mention « vu avec l'élève » (socle 31) : une par élève, s'éteint seule après quatre semaines ; reste sur la fiche concernée"),
    d("ent_voeu_inscription", &["id"]),
    r("eva_alerte_consultation", &["id"], "journal en ajout seul des consultations d'alertes (socle 21 V11) : trace de qui a regardé, reste sur la fiche consultée"),
    r("eva_alerte_suite", &["id"], "suite humaine donnée à une alerte (socle 21 V11), en ajout seul : trace datée d'un geste d'une personne, reste sur la fiche où elle a été posée"),
    r("eva_appreciation", &["id"], "appréciation versionnée du socle 21 : élève immuable (déclencheur de 465) ; les appréciations restent sur la fiche où elles ont été saisies (lisibles via la fusion) ; le rapprochement pédagogique vers l'élève conservé est une suite du lot V3"),
    r("eva_consultation", &["id"], "journal en ajout seul des consultations de résultats : trace de qui a regardé, reste sur la fiche consultée"),
    d("eva_dispense_port", &["id"]),
    r("eva_enseignement_externe", &["id"], "enseignement suivi hors de l'établissement (socle 21) : déclaré pour cette fiche, il suit ses résultats externes, qui restent sur la fiche où ils ont été saisis (lisibles via la fusion) ; le rapprochement pédagogique vers l'élève conservé est une suite du lot V3"),
    r("eva_evaluation_restriction", &["evaluation_id", "eleve_id"], "public restreint d'une évaluation : cohérent avec les résultats de la fiche, qui restent sur la fiche où ils ont été saisis (lisibles via la fusion) ; le rapprochement pédagogique vers l'élève conservé est une suite du lot V3"),
    r("eva_instantane_ligne", &["id"], "ligne d'un instantané de période figé (socle 21) : document gelé, jamais réécrit"),
    r("eva_moyenne_statut", &["id"], "statut de moyenne (non évalué, dispensé…) attaché aux résultats de la fiche, qui restent sur la fiche où ils ont été saisis (lisibles via la fusion) ; le rapprochement pédagogique vers l'élève conservé est une suite du lot V3"),
    r("eva_rattrapage", &["id"], "convocation de rattrapage ou de remplacement (socle 21 V4) : élève immuable (déclencheur de 475), états en machine à états ; les convocations restent sur la fiche où elles ont été faites (lisibles via la fusion) ; le rapprochement pédagogique vers l'élève conservé est une suite du lot V3"),
    r("eva_rattrapage_autorise", &["id"], "autorisation de rattrapage versionnée, liée aux résultats de la fiche, qui restent sur la fiche où ils ont été saisis (lisibles via la fusion) ; le rapprochement pédagogique vers l'élève conservé est une suite du lot V3"),
    r("eva_rattrapage_historique", &["id"], "historique en ajout seul des convocations de rattrapage : trace, reste sur la fiche d'origine"),
    r("eva_resultat", &["id"], "résultat d'évaluation du socle 21 : élève immuable (déclencheur de 464), historique en ajout seul ; les résultats restent sur la fiche où ils ont été saisis, mais le moteur de moyennes les rattache à l'élève conservé (`eva_fiches_de_l_eleve`, contre-revue de V5) : la note suit l'élève ; le rapprochement des autres lectures pédagogiques est une suite du lot V3"),
    r("eva_resultat_externe", &["id"], "résultat obtenu hors de l'établissement : déclaré pour cette fiche, les résultats restent sur la fiche où ils ont été saisis (lisibles via la fusion) ; le rapprochement pédagogique vers l'élève conservé est une suite du lot V3"),
    r("eva_resultat_historique", &["id"], "historique en ajout seul des corrections de résultats : trace, reste sur la fiche d'origine"),
    r("eva_sujet_eleve", &["sujet_id", "eleve_id"], "destinataire d'un sujet adapté (socle 21 V4b), en ajout seul : lié à l'évaluation de la fiche, dont les résultats restent sur la fiche où ils ont été saisis (lisibles via la fusion)"),
    r("eva_sujet_partage", &["id"], "partage d'un sujet avec l'AESH d'un élève (socle 21 V4b) : seul le retrait modifie la ligne (déclencheur de 708) ; l'accès suit l'accompagnement de la fiche, à repartager pour l'élève conservé"),
    r("eva_tiers_bulletin", &["id"], "bulletin du logiciel tiers (socle 21 V14) : rapproché d'une fiche puis distribué, figé par sa garde (migration 701) ; la ligne reste sur la fiche où elle a été rapprochée ; le document du coffre, lui, suit l'élève conservé (`ent_eleve_document` déplacé) ; la liste V14 lit les fiches absorbées par `eva_fiches_de_l_eleve`, et un bulletin encore « rapproché » d'une fiche absorbée n'est pas distribué (à rapprocher de nouveau vers la fiche conservée)"),
    r("eva_tiers_journal", &["id"], "journal en ajout seul des bulletins du logiciel tiers : trace, reste sur la fiche d'origine"),
    r("eva_v15_controle_ligne", &["id"], "journal V15 en ajout seul (718) : preuve de ce qui a été contrôlé avant publication pour cette fiche ; reste sur la fiche d'origine, lisible via la fusion"),
    r("eva_v15_destinataire", &["id"], "journal V15 en ajout seul (718) : preuve de ce qui a été destiné à chaque personne à la publication pour cette fiche ; reste sur la fiche d'origine, lisible via la fusion"),
    r("eva_v15_duplicata", &["id"], "journal V15 en ajout seul (718) : preuve de ce qui a été délivré en duplicata pour cette fiche ; reste sur la fiche d'origine, lisible via la fusion"),
    r("eva_v15_transfert", &["id"], "journal V15 en ajout seul (718) : preuve de ce qui a été transféré pour cette fiche ; reste sur la fiche d'origine, lisible via la fusion"),
    r("lsl_appreciation_annuelle", &["id"], "appréciation annuelle du livret, rattachée au cours suivi par cette fiche, avec son historique en ajout seul : reste sur la fiche concernée"),
    r("lsl_demande_explication", &["id"], "demande d'explication sur l'avis visé de cette fiche et sa réponse : reste sur la fiche concernée"),
    d("lsl_engagement", &["id"]),
    r("lsl_visa", &["id"], "visa du chef d'établissement sur l'avis de cette fiche (un par élève et par année) : jamais déplacé, à refaire sur la fiche conservée"),
    r("orn_fiche", &["id"], "fiche de dialogue d'orientation (une par élève et par campagne), signée par la famille : jamais déplacée automatiquement, la direction revoit après une fusion"),
];

/// Domaine métier d'une table, pour l'aperçu (libellé que le lecteur comprend, pas le nom
/// technique) ; les domaines protégés sont regroupés pour ne rien révéler de plus que ce que
/// l'acteur a le droit de savoir (voir [`domaine_protege`]).
pub fn domaine_fusion(table: &str) -> &'static str {
    const REGLES: &[(&str, &str)] = &[
        ("ent_dossier_proposition", "Démarches à faire"),
        ("ent_eleve_assurance", "Scolarité"),
        ("ent_psy_", "Suivi et santé (protégé)"),
        ("ent_ip_", "Suivi et santé (protégé)"),
        ("ent_sui_", "Suivi et santé (protégé)"),
        ("ent_fs_", "Suivi et santé (protégé)"),
        ("ent_fiche_sante", "Suivi et santé (protégé)"),
        ("ent_pai", "Suivi et santé (protégé)"),
        ("ent_san_", "Suivi et santé (protégé)"),
        ("ent_infirmerie", "Suivi et santé (protégé)"),
        ("ent_amenagement", "Suivi et santé (protégé)"),
        ("ent_aesh", "Suivi et santé (protégé)"),
        ("ent_rh_aesh", "Suivi et santé (protégé)"),
        ("ent_inc_", "Suivi et santé (protégé)"),
        ("ent_eleve_dispositif", "Suivi et santé (protégé)"),
        ("ent_ia_", "Assistant IA"),
        ("ent_absence", "Absences et retards"),
        ("ent_appel", "Absences et retards"),
        ("ent_asd_", "Absences et retards"),
        ("ent_retard", "Absences et retards"),
        ("ent_signalement_assiduite", "Absences et retards"),
        ("ent_sortie", "Sorties"),
        ("ent_eleve_opposition_sortie", "Sorties"),
        ("ent_accueil_remise", "Sorties"),
        ("ent_carte_retrait", "Sorties"),
        ("ent_procuration", "Sorties"),
        ("ent_per_", "Activités et transports"),
        ("ent_as_", "Activités et transports"),
        ("ent_transport_", "Activités et transports"),
        ("ent_accueil_alerte_pointage", "Sorties"),
        ("ent_afaire", "Démarches à faire"),
        ("ent_auto_regle", "Démarches à faire"),
        ("ent_fiche_rentree", "Démarches à faire"),
        ("ent_stage", "Scolarité"),
        ("ent_note", "Évaluations"),
        ("eva_", "Évaluations"),
        ("brs_", "Finances et restauration"),
        ("cmp_", "Évaluations"),
        ("cns_", "Évaluations"),
        ("ent_competence", "Évaluations"),
        ("ent_bulletin", "Évaluations"),
        ("ent_bul_", "Évaluations"),
        ("ent_bilan", "Évaluations"),
        ("ent_orientation", "Évaluations"),
        ("ent_rep_", "Scolarité"),
        ("ent_spe_", "Scolarité"),
        ("ent_ori_", "Évaluations"),
        ("lsl_", "Évaluations"),
        ("orn_", "Évaluations"),
        ("ent_conseil", "Évaluations"),
        ("ent_exa_", "Évaluations"),
        ("ent_travail", "Travail à faire"),
        ("ent_cdt_", "Travail à faire"),
        ("ent_dispense_vs", "Discipline"),
        ("ent_dis_", "Discipline"),
        ("ent_carnet", "Carnet de liaison"),
        ("ent_cdi_", "Vie scolaire"),
        ("ent_manuel_", "Vie scolaire"),
        ("ent_vs_", "Vie scolaire"),
        ("ent_vigilance_vu", "Vie scolaire"),
        ("ent_prev_", "Vie scolaire"),
        ("ent_fac_", "Finances et restauration"),
        ("ent_fin_", "Finances et restauration"),
        ("ent_eleve_bourse", "Finances et restauration"),
        ("ent_eleve_grille_repas", "Finances et restauration"),
        ("ent_eleve_dispense_repas", "Finances et restauration"),
        ("ent_repas", "Finances et restauration"),
        ("ent_ecole_appel", "Vie scolaire"),
        ("ent_ecole_livret", "Évaluations"),
        ("ent_internat", "Internat"),
        ("ent_inv_", "Invitations"),
        ("ent_part_", "Partenariats"),
        ("ent_materiel", "Matériel et prêts"),
        ("ent_pret_", "Matériel et prêts"),
        ("ent_msg", "Messages et notifications"),
        ("ent_notification", "Messages et notifications"),
        ("ent_ntf_avis", "Messages et notifications"),
        ("ent_ntf_diffusion", "Messages et notifications"),
        ("ent_ntf_suivi", "Messages et notifications"),
        ("ent_ntf_urgence", "Messages et notifications"),
        ("ent_mail", "Messages et notifications"),
        ("ent_push", "Messages et notifications"),
        ("ent_pub_", "Messages et notifications"),
        ("ent_sms", "Messages et notifications"),
        ("ent_campagne", "Messages et notifications"),
        ("ent_formulaire", "Messages et notifications"),
        ("ent_frm_cible", "Messages et notifications"),
        ("ent_frm_soumission", "Messages et notifications"),
        ("ent_creneau_rdv", "Rencontres"),
        ("ent_agenda_rdv", "Rencontres"),
        ("ent_agenda_campagne_attente", "Rencontres"),
        ("ent_agenda_session_inscription", "Rencontres"),
        ("ent_rdv_fait", "Rencontres"),
        ("ent_equipe_reunion", "Rencontres"),
        ("ent_inscription", "Inscriptions"),
        ("ent_voeu", "Inscriptions"),
        ("ent_lien_attente", "Inscriptions"),
        ("ent_import", "Inscriptions"),
        ("ent_convention_stage", "Stages"),
        ("ent_stage_periode_public", "Stages"),
        ("ent_sortie_participant", "Sorties et voyages"),
        ("ent_dem_demande", "Demandes"),
        ("ent_doc_a_signer", "Documents"),
        ("ent_doc_document", "Documents"),
        ("ent_doc_lot_element", "Documents"),
        ("ent_doc_mise_a_disposition", "Documents"),
        ("ent_doc_piece", "Documents"),
        ("ent_doc_signataire", "Documents"),
        ("ent_eleve_document", "Documents"),
        ("ent_eleve_identite", "Identité"),
        ("ent_eleve_identifiant", "Identité"),
        ("ent_eleve_proposition", "Identité"),
        ("ent_eleve_confidentialite", "Identité"),
        ("ent_eleve_coordonnee", "Identité"),
        ("ent_eleve_photo", "Identité"),
        ("ent_eleve_indicateur", "Identité"),
        ("ent_anniversaire_retrait", "Identité"),
        ("ent_eleve_lien", "Responsables et contacts"),
        ("ent_eleve_contact", "Responsables et contacts"),
        ("ent_eleve_interdiction", "Responsables et contacts"),
        ("ent_eleve_residence", "Responsables et contacts"),
        ("ent_eleve_lien_decision", "Responsables et contacts"),
        ("ent_personne", "Responsables et contacts"),
        ("ent_conflit_interet", "Responsables et contacts"),
        ("ent_eleve_scolar", "Scolarité"),
        ("ent_alternance", "Scolarité"),
        ("ent_parcours_attribution", "Scolarité"),
        ("ent_postbac", "Scolarité"),
        ("ent_cpge", "Scolarité"),
        ("ent_bts_", "Scolarité"),
        ("ent_jeune_", "Scolarité"),
        ("ent_apprentissage", "Scolarité"),
        ("ent_eleve_statut", "Scolarité"),
        ("ent_depart", "Scolarité"),
        ("ent_eleve_inscription", "Scolarité"),
        ("ent_eleve_option", "Scolarité"),
        ("ent_eleve_enseignement", "Scolarité"),
        ("ent_eleve_periode", "Scolarité"),
        ("ent_eleve_mobilite", "Scolarité"),
        ("ent_eleve_modalite", "Scolarité"),
        ("ent_eleve_capacite", "Scolarité"),
        ("ent_eleve_majorite", "Scolarité"),
        ("ent_affectation", "Scolarité"),
        ("ent_cours_membre", "Scolarité"),
        ("ent_eleve_compte", "Compte de l'élève"),
        ("eleve_acces_famille_ferme", "Compte de l'élève"),
        ("eleve_compte_suspendu", "Compte de l'élève"),
        ("eleve_diffusion_coupee", "Compte de l'élève"),
        ("cons_echeance", "Scolarité"),
        ("cons_sortie", "Scolarité"),
        ("ent_eleve_invitation", "Compte de l'élève"),
        ("ent_info_comp", "Informations complémentaires"),
        ("ent_eleve_orphelin", "Journal et événements"),
        ("ent_journal", "Journal et événements"),
        ("ent_metier_event", "Journal et événements"),
        ("ent_contrainte", "Emploi du temps"),
        ("ent_edt_abonnement", "Emploi du temps"),
        ("ent_edt_choix", "Emploi du temps"),
        ("ent_edt_choix_affectation", "Emploi du temps"),
        ("ent_edt_individuelle", "Emploi du temps"),
        ("ent_edt_localisation", "Emploi du temps"),
        ("ent_cours_membre", "Emploi du temps"),
    ];
    REGLES
        .iter()
        .find(|(prefixe, _)| table.starts_with(prefixe))
        .map(|(_, d)| *d)
        .unwrap_or("Autres données")
}

/// Domaine dont le détail ne se montre pas (santé, suivi) : l'aperçu n'en donne qu'un total.
pub fn domaine_protege(table: &str) -> bool {
    domaine_fusion(table) == "Suivi et santé (protégé)"
}

/// La déclaration d'une table du registre.
pub fn table_eleve(nom: &str) -> Option<&'static TableEleve> {
    TABLES_ELEVE.iter().find(|t| t.table == nom)
}

/// Tables dont les lignes passent à l'élève conservé, dans l'ordre du registre.
pub fn tables_a_deplacer() -> impl Iterator<Item = &'static TableEleve> {
    TABLES_ELEVE.iter().filter(|t| t.strategie == Strategie::Deplacer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn registre_sans_doublon_et_trie() {
        let noms: Vec<_> = TABLES_ELEVE.iter().map(|t| t.table).collect();
        let uniques: HashSet<_> = noms.iter().collect();
        assert_eq!(noms.len(), uniques.len(), "une table déclarée deux fois");
        let mut tri = noms.clone();
        tri.sort_unstable();
        assert_eq!(noms, tri, "registre à garder en ordre alphabétique");
    }

    #[test]
    fn chaque_table_a_une_cle_et_les_reste_une_raison() {
        for t in TABLES_ELEVE {
            assert!(!t.cle.is_empty(), "{} : clé primaire vide", t.table);
            assert_eq!(
                t.strategie == Strategie::Reste,
                !t.raison.is_empty(),
                "{} : une table qui reste sur l'absorbé doit dire pourquoi (et seulement celles-là)",
                t.table
            );
        }
    }

    #[test]
    fn historiques_immuables_restent_sur_l_absorbe() {
        for t in ["ent_journal_modif", "ent_metier_event", "ent_eleve_identite", "ent_bulletin"] {
            assert_eq!(table_eleve(t).unwrap().strategie, Strategie::Reste, "{t}");
        }
        for t in ["ent_note_archive", "ent_absence", "ent_eleve_inscription", "ent_eleve_identifiant"] {
            assert_eq!(table_eleve(t).unwrap().strategie, Strategie::Deplacer, "{t}");
        }
    }

    #[test]
    fn domaines_lisibles_et_proteges() {
        assert_eq!(domaine_fusion("ent_note_archive"), "Évaluations");
        assert_eq!(domaine_fusion("ent_eleve_inscription"), "Scolarité");
        // Les tables d'admission (campagnes, voeux) sont « Inscriptions » ; l'inscription annuelle de l'élève fait partie de sa scolarité.
        assert_eq!(domaine_fusion("ent_voeu"), "Inscriptions");
        assert!(domaine_protege("ent_psy_entretien"));
        assert!(domaine_protege("ent_pai_signature"));
        assert!(domaine_protege("ent_fiche_sante"));
        assert!(!domaine_protege("ent_absence"));
        // Toute table du registre a un domaine nommé (pas de « Autres données » par oubli).
        let sans: Vec<_> = TABLES_ELEVE.iter().filter(|t| domaine_fusion(t.table) == "Autres données").map(|t| t.table).collect();
        assert!(sans.is_empty(), "tables sans domaine : {sans:?}");
    }

    #[test]
    fn cle_hors_eleve() {
        assert_eq!(table_eleve("ent_travail_eleve").unwrap().cle_hors_eleve(), vec!["travail_id"]);
        assert_eq!(table_eleve("ent_note_archive").unwrap().cle_hors_eleve(), vec!["id"]);
        assert_eq!(
            table_eleve("ent_eleve_compte").unwrap().cle_hors_eleve(),
            vec!["etablissement_id"]
        );
    }
}
