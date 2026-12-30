use crate::appel_repo::{Appel, AppelLigne, AppelStatut, LigneEtat, PgAppelRepo};
use crate::auth_repo::{
    AssuranceSession, AuthUser, ClientSession, OptionsSession, PgAuthRepo, PorteeSession,
    SessionInfo, StaffMember,
};
use crate::bank_repo::BankRapprochementRow;
use crate::competence_repo::EvaluationLue;
use crate::edt_repo::{jour_semaine_iso, EdtCreneau, PgEdtRepo};
use crate::eleve_compte_repo::EleveCompte;
use crate::eleve_repo::PgEleveRepo;
use crate::event_store::PgEventStore;
use crate::fac_repo::PgFacRepo;
use crate::facturation_service::{Acte, Chemin};
use crate::foyer_repo::{CreateLien, DroitLien, EleveLien, LienDossierFoyer, UpdateLien};
use crate::infirmerie_repo::PgInfirmerieRepo;
use crate::mail_repo::{InsertMailOutbox, MailOutboxRow};
use crate::matiere_repo::{CreateMatiere, Matiere};
use crate::messagerie_m0b::{
    FilOuvert, MessageEnvoye, OptionsEnvoiMessage, PageFils, ParamsListeFils,
};
use crate::motif_repo::AbsenceMotif;
use crate::msg_repo::PorteeFil;
use crate::oidc_repo::{OidcProviderPublic, OidcProviderRow, OidcProviderUpsert, OidcStateInsert};
use crate::passkey_repo::{ChallengeRow, CounterOutcome, InsertPasskey, PasskeyRow};
use crate::push_repo::{InsertPushOutbox, PushDevice, RegisterPushDevice};
use crate::tenant_tx::TenantTx;

/// Titre des push de messagerie : jamais le sujet du fil (M0a, D4).
pub(crate) const TITRE_PUSH_MESSAGE: &str = "Nouveau message";
use crate::copilote::{self, ReponseCopilote};
use crate::eleve_repo::BadgeResolu;
use crate::iban_histo_repo::IbanHisto;
use crate::note_repo::{Note, SaisirNote};
use crate::objets::cle_reprise;
use crate::outbox::{Causalite, ConfigDistribution, Distributeur, Publier};
use crate::periode_repo::PgPeriodeRepo;
use crate::reactions::{consommateurs_standard, NotificationInterne};
use crate::restauration_r0::{refus_repas, ConsignesPassage};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::Annonce;
use domain_eleve::{
    age_ans_au, annee_relative, annee_scolaire_de, annees_continuum, appliquer_modele,
    appliquer_regle_niveau_parent, appliquer_regle_regime_parent, assert_vanne_acompte,
    assert_vannes_documents, bourse_deductible_facture, candidats_lot_montee,
    codes_documents_manquants, compter_jours_facturables, corps_notif_carnet, couvrir_echeances,
    creneau_actif_semaine, debut_annee_scolaire, detect_conflits_edt, dispense_vs_couvre,
    enrichir_messages_lues, grille_edt_defaut, inscrit_activite_kind_au_jour_avec_dispenses,
    jour_est_ferme, niveau_depuis_classe_ou_mef, normalize_niveau, parse_edt_import_csv,
    parse_edt_pronote_csv, plan_accepter_justificatif, plan_accuser_lecture, plan_affecter_bourse,
    plan_affecter_edt_creneau, plan_ajouter_dispositif, plan_ajouter_dossier_conseil,
    plan_ajouter_option, plan_annuler_dispense_repas, plan_annuler_doc_a_signer,
    plan_annuler_soumission_justificatif, plan_annuler_vers_present, plan_archiver_fil,
    plan_attacher_ordonnance_pai, plan_attacher_piece, plan_bulletin_eleve, plan_candidats_rappel,
    plan_change_status, plan_changer_statut_rdv_psy, plan_choisir_option_n1, plan_classer_fil,
    plan_clore_affectation_internat, plan_clore_dispense_vs, plan_clore_signal_absence,
    plan_configurer_acompte_campagne, plan_configurer_edt_calendrier_ab,
    plan_confirmer_reinscription_parent, plan_controle_sortie_avec_contexte,
    plan_courrier_orientation_psy, plan_create, plan_creer_bourse_type, plan_creer_cahier_texte,
    plan_creer_carnet_entree, plan_creer_chambre_internat, plan_creer_conseil_classe,
    plan_creer_convention_stage, plan_creer_devoir, plan_creer_edt_contrainte,
    plan_creer_entreprise, plan_creer_entretien_psy, plan_creer_facture, plan_creer_filiere,
    plan_creer_info_comp_champ, plan_creer_mandat_sepa, plan_creer_msg_modele,
    plan_creer_note_periode, plan_creer_passage_infirmerie, plan_creer_periode_vacances,
    plan_creer_rappel, plan_creer_rdv_psy, plan_creer_repas_activite, plan_creer_salle,
    plan_creer_suivi_internat, plan_creer_tarif_conso, plan_creer_taux_tva, plan_cutover,
    plan_decider_bourse, plan_decider_demande_sortie, plan_decider_dossier_conseil,
    plan_decider_grant, plan_declare_absence, plan_demander_grant,
    plan_demander_sortie_exceptionnelle, plan_deposer_document, plan_echeancier_parts_egales,
    plan_emettre_facture, plan_enregistrer_journal, plan_enregistrer_passage_badge,
    plan_enregistrer_scolarite_annee, plan_exporter_lsl, plan_exporter_lsun, plan_exporter_notanet,
    plan_exporter_ogec, plan_exporter_onde, plan_exporter_parcoursup, plan_exporter_volumes_repas,
    plan_inviter_compte_eleve, plan_justifier_absence, plan_ligne_cantine_depuis_passages,
    plan_marquer_exporte, plan_montee_rapide, plan_ouvrir_campagne, plan_ouvrir_fil,
    plan_planifier_prelevement, plan_pointer_presence_internat, plan_poser_dispense_repas,
    plan_poser_dispense_vs, plan_poser_echeancier, plan_poser_edt_exception,
    plan_poser_exigence_doc, plan_poser_grille_repas, plan_poser_voeu,
    plan_prendre_en_charge_signal, plan_publier_doc_a_signer, plan_rechercher_homonymes,
    plan_refuser_justificatif, plan_rejeter_prelevement, plan_repondre_fil,
    plan_resume_fiche_sante, plan_revoquer_mandat, plan_saisir_appreciation,
    plan_signer_carnet_entree, plan_signer_doc_a_signer, plan_sortir, plan_update_identite,
    plan_upsert_autorisation_sortie, plan_upsert_dossier_psy, plan_upsert_fiche_sante,
    plan_upsert_info_comp_valeur, plan_upsert_inscription_suivi, plan_upsert_menu_cantine,
    plan_upsert_param_etab, plan_upsert_quotient_foyer, plan_upsert_sortie_param,
    plan_upsert_sortie_regle_niveau, plan_upsert_sortie_regle_regime, render_bulletin_pdf,
    render_courrier_orientation_pdf, render_lsl_csv, render_lsun_csv, render_notanet_csv,
    render_ogec_csv, render_onde_csv, render_parcoursup_csv, render_resume_fiche_sante_pdf,
    render_sepa_csv, render_sepa_pain008, render_volumes_cuisine_csv, reste_a_payer,
    score_homonyme, semaine_ab_au_jour, solve_edt_greedy_soft, sujet_notif_carnet, sujet_rappel,
    today_utc, total_deductions_lignes, ttc_depuis_ht, ventiler_bourse_sur_echeances,
    vue_dossier_famille, vue_entretien_psy_famille, vue_fiche_sante_famille, vue_pai_famille,
    vue_rdv_famille, Absence, AbsenceStatut, AccuserLecture, AffectationInternat, AffecterBourse,
    AffecterEdtCreneau, AffecterEleveInternat, AjouterDispositif, AjouterDossierConseil,
    AjouterOption, Appreciation, ArchiverFil, AttacherOrdonnancePai, AttacherPiece, AttributKind,
    AutorisationSortie, BourseType, CahierTexteEntree, CarnetEntree, ChambreInternat,
    ChangeAttribut, ChangeClasse, ChangeMef, ChangeRegime, ChangeSite, ChangeStatus,
    ChangerStatutRdvPsy, ChoisirOptionN1, ClasserFil, CloreSignalAbsence,
    ConfigurerAcompteCampagne, ConfigurerEdtCalendrierAb, ConfirmerReinscription, ConseilClasse,
    ConseilClasseDossier, ContexteModele, ControleSortie, ControleSortieContexteSite,
    ConventionStage, CreateEleve, CreerBourseType, CreerCahierTexte, CreerCarnetEntree,
    CreerChambreInternat, CreerConseilClasse, CreerConventionStage, CreerDevoir,
    CreerEdtContrainte, CreerEntreprise, CreerEntretienPsy, CreerFacture, CreerFiliere,
    CreerInfoCompChamp, CreerMandatSepa, CreerMsgModele, CreerNotePeriode, CreerPassageInfirmerie,
    CreerPeriodeVacances, CreerRdvPsy, CreerRepasActivite, CreerSalle, CreerSuiviInternat,
    CreerTarifConso, CreerTauxTva, DeciderBourse, DeciderDemandeSortie, DeciderDossierConseil,
    DeciderGrant, DecisionAbsence, DeclareAbsence, DemandeSortieExceptionnelle, DemanderGrant,
    DemanderSortieExceptionnelle, DeposerDocument, Devoir, DispenseSource, DispenseVs, DocASigner,
    DocConfidentialite, DocTiroir, DocumentGrant, DomainError, DossierEleve, DossierPsy,
    DossierSections, Echeance, EcheanceVue, EdtCalendrierAb, EdtContrainte, EdtContrainteSoft,
    EdtDemande, EdtException, EdtExceptionKind, EdtImportLigne, EdtImportParseError,
    EdtImportReport, EdtSemaineAb, EdtSolveReport, Eleve, EleveBourse, EleveDispenseRepas,
    EleveDispositif, EleveDocument, EleveGrilleRepas, EleveInvitation, EleveOption, ElevePeriode,
    EleveStatus, Encaissement, EncaisserFacture, EnregistrerJournal, EnregistrerPassageBadge,
    EnregistrerScolariteAnnee, Entreprise, EntretienPsy, ExigenceDocReinscription, ExporterLsl,
    ExporterLsun, ExporterNotanet, ExporterOgec, ExporterOnde, ExporterParcoursup,
    ExporterVolumesRepas, Facture, FactureLigne, FactureStatut, FicheSante, Filiere,
    GenererCourrierOrientationPsy, GenererResumeFicheSante, HomonymeCandidat, InfoCompChamp,
    InfoCompValeur, InscriptionSuivi, InviterCompteEleve, JournalEntree, JustifierAbsence,
    LigneLsl, LigneLsun, LigneNotanet, LigneOnde, LigneParcoursup, LotMonteeIgnore,
    LotMonteeResultat, MandatSepa, MenuCantineJour, Message, MessageLue, MonteeLot, MonteeRapide,
    MoyenneMatiere, MsgFil, MsgModele, MsgPieceMeta, NoteLue, NotePeriode, NotePeriodeStatut,
    OptionAnnee, OptionNature, OuvrirCampagneReinscription, OuvrirFil, Pai, PaiPiece, PaiPieceMeta,
    ParamEtab, PassageInfirmerie, PassageRepas, PassageSource, PeriodeVacances,
    PlanifierPrelevement, PointerPresenceInternat, PoserDispenseRepas, PoserDispenseVs,
    PoserEcheancier, PoserEdtException, PoserExigenceDoc, PoserGrilleRepas, PoserVoeu,
    PrelevementSepa, PrendreEnChargeSignal, PresenceInternat, PublierDocASigner, Quittance,
    QuotientFoyer, RappelCanal, RappelFacture, RdvPsy, RecapInternatEleve, RecapSortieEleve,
    RechercherHomonymes, ReinscriptionCampagne, RepasActivite, RepasActiviteKind, RepondreFil,
    SaisirAppreciation, Salle, ScolariteAnnee, ScolariteAnneeStatut, ScolariteSource,
    SignalAbsence, SignalAbsenceStatut, SignerCarnetEntree, SignerDocASigner, SignerPaiFamille,
    SortieCreneau, SortieEdtApercu, SortieParamEtab, SortieRegleNiveau, SortieRegleRegime,
    SortirEleve, SuiviInternat, TarifConso, TauxTva, TrombiEntree, UpdateIdentite,
    UpsertAutorisationSortie, UpsertDossierPsy, UpsertFicheSante, UpsertInfoCompValeur,
    UpsertInscriptionSuivi, UpsertMenuCantine, UpsertPai, UpsertParamEtab, UpsertQuotientFoyer,
    UpsertSortieParamEtab, UpsertSortieRegleNiveau, UpsertSortieRegleRegime, VoeuInscription,
    VolumeRepasJour, NATURE_CANTINE_BADGE, SEUIL_ABSENCES_DEFAUT,
};
use domain_eleve::{
    controle_jour_dispense_regle, controle_jour_passage, empreinte_badge, heure_limite_defaut,
    CausePassage, RefusRepas, SaisiePosteriori,
};
use domain_eleve::{
    plan_creer_competence_item, plan_evaluer_competence, render_livret_competences_pdf,
    CompetenceItem, CreerCompetenceItem, EvaluationCompetence, EvaluerCompetence,
    LigneLivretCompetence, LivretCompetences,
};
use domain_eleve::{plan_declarer_retard, DeclarerRetard, NiveauIdentite, Retard};
use domain_eleve::{MSG_PIECES_MAX_PAR_MESSAGE, MSG_PIECE_MAX_OCTETS};
use ent_auth::{
    generate_challenge_token, generate_reset_token, generate_temp_password, hash_token, Action,
    AuthError, Passkey, PasskeyAuthentication, PasskeyEngine, PasskeyError, PasskeyRegistration,
    Portee, PublicKeyCredential, RegisterPublicKeyCredential, Role, SecretBox, SecretBoxError,
};
use ent_bank::{plan_action_ligne, BankMatchAction};
use ent_events::{types, AggregateKind, EventHandler, MetierEvent, MetierEventDraft};
use ent_mail::{MailAttachment, MailReceipt, MailSendStatus, OutgoingMail};
use ent_object::presign::{Disposition, LinkSpec, PresignError};
use ent_object::upload::{ErreurFichier, UsageFichier};
use ent_object::{ObjectStore, ObjectStoreError};
use ent_oidc::{
    build_authorization_url, discover, exchange_authorization_code, generate_pkce, random_token,
    valider_url, OidcDiscovery, OidcError, OidcProviderConfig, OidcTransport, UrlPolicy,
};
use ent_push::{OutgoingPush, PushPlatform};
use serde_json::json;
use sqlx::{PgPool, Row};
use std::sync::Arc;
#[allow(unused_imports)] // utilisé seulement par les tests (`tests_reglage_pool`)
use std::time::Duration;
use uuid::Uuid;

/// Commande de provisionnement d'un compte personnel (staff).
#[derive(Debug, Clone)]
pub struct ProvisionnerPersonnel {
    pub email: String,
    pub display_name: Option<String>,
    pub role: String,
}
/// Issue d'une réinitialisation de mot de passe par un tiers habilité.
///
/// Socle 6, lot P0 : plus aucun mot de passe temporaire n'est produit ni renvoyé, quel que soit le
/// profil de la cible. Un lien à usage unique est envoyé à l'adresse du compte.
#[derive(Clone)]
pub enum ReinitialisationMdp {
    /// Un lien a été envoyé, aucun secret n'est renvoyé.
    LienEnvoye,
}

/// Famille d'opérations de gestion de compte par un tiers (hiérarchies distinctes).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OperationCompte {
    Email,
    Identifiants,
    /// Fermer, suspendre, rouvrir un accès ou en programmer la fin (socle 6, lot P0).
    Acces,
}

/// Empreinte SHA-256 tronquée d'une adresse (pseudonymisation pour le journal).
fn empreinte_email(email: &str) -> String {
    use sha2::{Digest, Sha256};
    let norm = email.trim().to_ascii_lowercase();
    Sha256::digest(norm.as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Catégories Unicode Cf (format : bidi U+202A-202E/2066-2069, largeur nulle
/// U+200B-200F, U+2060-2064, BOM U+FEFF, tags…) et séparateurs de ligne /
/// paragraphe Zl/Zp : invisibles ou trompeurs dans un libellé affiché.
fn est_format_unicode(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x0600..=0x0605 | 0x061C | 0x06DD | 0x070F | 0x0890..=0x0891 | 0x08E2
        | 0x180E | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2064 | 0x2066..=0x206F
        | 0xFEFF | 0xFFF9..=0xFFFB | 0x110BD | 0x110CD | 0x13430..=0x1343F
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0001 | 0xE0020..=0xE007F)
}

/// Nom de passkey : trim, 64 caractères maximum, pas de caractère de contrôle
/// ni de format Unicode (Cf).
fn nettoyer_nom_passkey(name: Option<String>) -> Result<Option<String>, EntDbError> {
    let Some(n) = name else { return Ok(None) };
    let n = n.trim();
    if n.is_empty() {
        return Ok(None);
    }
    if n.chars().count() > 64 || n.chars().any(|c| c.is_control() || est_format_unicode(c)) {
        return Err(EntDbError::PasskeyNomInvalide);
    }
    Ok(Some(n.to_string()))
}

/// Résultat d'un provisionnement staff. Aucun secret : la personne reçoit une invitation par
/// e-mail (lien à usage unique) et choisit elle-même son mot de passe / enrôle sa passkey.
#[derive(Clone)]
pub struct PersonnelProvisionne {
    pub user_id: Uuid,
    pub email: String,
    pub role: String,
    pub invitation_envoyee: bool,
}

/// Durée de vie d'un challenge passkey (minutes). Court : c'est une fenêtre
/// d'authentification, pas une session. Configurable via
/// `ENT_PASSKEY_CHALLENGE_MINUTES` (5 par défaut).
fn passkey_challenge_minutes() -> i64 {
    std::env::var("ENT_PASSKEY_CHALLENGE_MINUTES")
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|m| *m > 0)
        .unwrap_or(5)
}

/// Durée de vie d'un parcours SSO (minutes). Assez large pour une saisie de
/// mot de passe chez l'IdP, assez court pour limiter le rejeu.
/// `ENT_OIDC_STATE_MINUTES` (10 par défaut).
fn oidc_state_minutes() -> i64 {
    std::env::var("ENT_OIDC_STATE_MINUTES")
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|m| *m > 0)
        .unwrap_or(10)
}

/// URL de retour enregistrée chez l'IdP. Dérivée de l'URL publique de l'ENT
/// (`ENT_PUBLIC_BASE_URL`, la même que celle des liens e-mail ; repli
/// `http://localhost:8088` en dev). Surchargeable par fournisseur (colonne
/// `ent_oidc_provider.redirect_uri`) quand l'IdP impose une URL enregistrée.
fn oidc_default_redirect_uri() -> String {
    let base = std::env::var("ENT_PUBLIC_BASE_URL")
        .ok()
        .map(|v| v.trim().trim_end_matches('/').to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "http://localhost:8088".to_string());
    format!("{base}/auth/oidc/callback")
}

/// Lien court d'accès à un fichier privé (réponse des routes `…/lien`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LienFichier {
    pub url: String,
    /// Expiration, secondes Unix (UTC).
    pub expires_at: i64,
}

/// Nom de fichier affiché et type MIME d'un document (partagé téléchargement / lien).
pub fn nom_fichier_document(doc: &EleveDocument) -> (String, String) {
    let mime = doc
        .mime_type
        .as_deref()
        .unwrap_or("application/octet-stream");
    let base = doc.titre.replace(['/', '\\'], "_");
    let ext = match ent_object::upload::TypeFichier::depuis_mime(mime) {
        Some(t) => format!(".{}", t.extension()),
        None => String::new(),
    };
    let nom = if base.contains('.') {
        base
    } else {
        format!("{base}{ext}")
    };
    (nom, mime.to_string())
}
/// Compte élève provisionné (A-01) : jamais de secret ; `lien_envoye` dit si le lien
/// d'activation est parti.
#[derive(Debug, Clone)]
pub struct CompteEleveProvisionne {
    pub invitation: EleveInvitation,
    pub email: String,
    pub lien_envoye: bool,
}

/// Contexte (AAD) du chiffrement du secret client OIDC.
const OIDC_SECRET_AAD: &[u8] = b"ent_oidc_provider.client_secret";

pub use ent_db_noyau::erreurs::{CauseRefusEcriture, EntDbError, RefusMetier};
pub use ent_db_noyau::{PgEntCore, ReglagePool};

/// Issue d'une tentative de connexion par mot de passe : soit une session est
/// ouverte, soit un 2ᵉ facteur (passkey) est exigé avant toute session.
pub enum LoginOutcome {
    Session(SessionInfo),
    PasskeyRequired {
        token: String,
        options: serde_json::Value,
        expires_at: DateTime<Utc>,
    },
}

/// Une sonde chiffrée prête à être publiée en jauge (`/metrics`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SondeMetrique {
    pub nom: String,
    pub etiquettes: Vec<(String, String)>,
    pub valeur: i64,
}

impl SondeMetrique {
    pub fn jauge(nom: &str, etiquettes: &[(&str, &str)], valeur: i64) -> Self {
        Self {
            nom: nom.to_string(),
            etiquettes: etiquettes
                .iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
            valeur,
        }
    }
}

pub use ent_types::sso::SsoReglage;

/// Paramètres de création / mise à jour d'un fournisseur OIDC d'établissement.
#[derive(Clone)]
pub struct OidcProviderParams {
    pub slug: String,
    pub libelle: String,
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    /// `None` → `openid email profile`.
    pub scopes: Option<String>,
    /// `None` → `{ENT_PUBLIC_BASE_URL}/auth/oidc/callback`.
    pub redirect_uri: Option<String>,
}

/// Résumé d'un ingest relevé bancaire (rapprochement SEPA).
#[derive(Debug, Clone, Default)]
pub struct BankRapprochementSummary {
    pub lines: usize,
    pub executed: usize,
    pub rejected: usize,
    pub unmatched: usize,
    pub errors: usize,
}

/// Écran qui demande la liste des enfants et garde une règle propre sous interdiction (D-342).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UsageEnfants {
    Messagerie,
    Discipline,
}

/// Enfant vu depuis le portail famille (lien + flags).
#[derive(Debug, Clone)]
pub struct EnfantFamille {
    pub eleve: Eleve,
    pub lien: String,
    pub peut_voir_notes: bool,
    pub peut_voir_vs: bool,
    pub peut_justifier_absence: bool,
    pub peut_autoriser_sorties: bool,
    /// Rubriques ouvertes à ce responsable (`dossier_personnes::RUBRIQUES_PARENT`) : les écrans n'en montrent pas d'autre.
    pub rubriques: Vec<String>,
}

/// Vrai si `key` est un segment « simple » (alphanumérique, `-`, `_`), non vide.
fn is_simple_segment(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Clé objet d'une pièce de la forme `{etab}/{ns}/{id}.{ext}` appartenant bien à (etab, id).
pub(crate) fn object_key_is_owned(etab: Uuid, ns: &str, id: Uuid, key: &str) -> bool {
    let segs: Vec<&str> = key.split('/').collect();
    let [e, n, file] = segs.as_slice() else {
        return false;
    };
    let Some((fid, ext)) = file.split_once('.') else {
        return false;
    };
    *e == etab.to_string() && *n == ns && fid == id.to_string() && is_simple_segment(ext)
}

/// Photo d'élève : `{etab}/trombi/{eleve_id}[/{uuid}].{ext}` uniquement.
pub fn photo_storage_key_is_owned(eleve: &Eleve, key: &str) -> bool {
    // Forme historique `{etab}/trombi/{eleve_id}.{ext}` ou forme immuable
    // `{etab}/trombi/{eleve_id}/{uuid}.{ext}`.
    if object_key_is_owned(eleve.etablissement_id, "trombi", eleve.id, key) {
        return true;
    }
    let segs: Vec<&str> = key.split('/').collect();
    let [e, "trombi", el, file] = segs.as_slice() else {
        return false;
    };
    let Some((id, ext)) = file.split_once('.') else {
        return false;
    };
    *e == eleve.etablissement_id.to_string()
        && *el == eleve.id.to_string()
        && Uuid::parse_str(id).is_ok()
        && is_simple_segment(ext)
}

/// Pièce PAI : `{etab}/pai/{piece.id}.{ext}` uniquement.
pub fn pai_storage_key_is_owned(piece: &PaiPiece, key: &str) -> bool {
    object_key_is_owned(piece.etablissement_id, "pai", piece.id, key)
}

/// Extension canonique d'un dépôt : alignée sur `TypeFichier::extension` (source unique).
fn extension_depot_connue(ext: &str) -> bool {
    use ent_object::upload::TypeFichier as T;
    [
        T::Pdf,
        T::Png,
        T::Jpeg,
        T::Gif,
        T::Webp,
        T::Texte,
        T::Docx,
        T::Xlsx,
        T::Pptx,
        T::Odt,
        T::Ods,
        T::Odp,
    ]
    .iter()
    .any(|t| t.extension() == ext)
}

/// Vérifie que la clé objet stockée APPARTIENT bien à ce document (même établissement,
/// même document/élève). Toute autre forme n'est jamais lue dans le magasin d'objets.
///
/// Formes acceptées :
/// - `{etab}/documents/{doc.id}.{ext}` (dépôt avec contenu ; `ext` = `TypeFichier::extension` ou `bin`) ;
/// - `{etab}/bulletins/{uuid}.pdf` (bulletin publié) ;
/// - `{etab}/bulletin|livret-competences/{uuid}.pdf-{doc.eleve_id}` (bulletins, livrets) ;
/// - `reinscription/{etab}/{doc.eleve_id}/{CODE}.pdf` (réinscription sans contenu) ;
/// - `lab/{8 premiers hex de l'établissement}/{nom}.pdf` (seeds de labo).
pub fn document_storage_key_is_owned(doc: &EleveDocument, key: &str) -> bool {
    let etab = doc.etablissement_id;
    let segs: Vec<&str> = key.split('/').collect();
    match segs.as_slice() {
        [e, "documents", file] => {
            let Some((id, ext)) = file.split_once('.') else {
                return false;
            };
            *e == etab.to_string()
                && id == doc.id.to_string()
                && (ext == "bin" || extension_depot_connue(ext))
        }
        // Bulletin publié (EVA-10) : `{etab}/bulletins/{bulletin.id}.pdf`.
        [e, "bulletins", file] => {
            let Some(id) = file.strip_suffix(".pdf") else {
                return false;
            };
            *e == etab.to_string() && Uuid::parse_str(id).is_ok()
        }
        [e, ns @ ("bulletin" | "livret-competences"), file] => {
            let _ = ns;
            let Some((periode, eleve)) = file.split_once(".pdf-") else {
                return false;
            };
            *e == etab.to_string()
                && Uuid::parse_str(periode).is_ok()
                && eleve == doc.eleve_id.to_string()
        }
        ["reinscription", e, el, file] => {
            let Some(code) = file.strip_suffix(".pdf") else {
                return false;
            };
            *e == etab.to_string() && *el == doc.eleve_id.to_string() && is_simple_segment(code)
        }
        ["lab", short, file] => {
            let Some(name) = file.strip_suffix(".pdf") else {
                return false;
            };
            let expected = etab.simple().to_string();
            *short == &expected[..8] && is_simple_segment(name)
        }
        _ => false,
    }
}

/// Façade async Postgres — auth + noyau élève (+ périodes + absences) + events + Brain.
/// Droits d'appel d'un acteur (moteur D-017) : voir `PgEnt::droits_appel`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct DroitsAppel {
    pub faire: bool,
    pub tout: bool,
}

#[cfg(all(test, feature = "labo"))]
thread_local! {
    static ETABS_DU_TEST: std::cell::RefCell<Vec<Uuid>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Tests : la base est commune et les tâches de fond (file des messages d'inscription, publication
/// des décisions échues) traitent tous les établissements ; sans cette borne, un test fait le travail
/// d'un test lancé en parallèle. Chaque test tourne sur son fil : `labo()` y inscrit ses établissements.
#[cfg(all(test, feature = "labo"))]
pub(crate) fn borner_au_test(etab: Uuid) {
    ETABS_DU_TEST.with(|e| e.borrow_mut().push(etab));
}

pub(crate) fn etablissements_du_test() -> Option<Vec<Uuid>> {
    #[cfg(all(test, feature = "labo"))]
    {
        let l = ETABS_DU_TEST.with(|e| e.borrow().clone());
        if !l.is_empty() {
            return Some(l);
        }
    }
    None
}

/// Ce que la famille demande sur un repas : l'annuler, ou le remettre après l'avoir annulé.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GesteRepas {
    Annuler,
    Remettre,
}

/// Façade métier : l'état partagé (`PgEntCore`, dans `ent-db-noyau`) plus les dépôts qui dépendent
/// encore du code resté dans `ent-db`. Elle se déréférence vers le noyau : `pg.pool`, `pg.eleves`,
/// `pg.mailer()`… s'écrivent comme avant.
pub struct PgEnt {
    core: PgEntCore,
    pub(crate) facturation: PgFacRepo,
    infirmerie: PgInfirmerieRepo,
    /// Lecteur de scans isolé (`ENT_OCR_COMMANDE`), absent par défaut : le scan se saisit alors à la main.
    lecteur_scans: Option<crate::comptabilite_ocr::LecteurScans>,
    /// Passages de tâches de fond en cours : chacun garde une connexion (son verrou) pendant qu'il travaille avec
    /// d'autres. Sans plafond, des passages simultanés prennent toute la réserve et plus personne n'avance.
    pub(crate) places_taches: std::sync::Arc<tokio::sync::Semaphore>,
}

impl std::ops::Deref for PgEnt {
    type Target = PgEntCore;
    fn deref(&self) -> &PgEntCore {
        &self.core
    }
}

impl std::ops::DerefMut for PgEnt {
    fn deref_mut(&mut self) -> &mut PgEntCore {
        &mut self.core
    }
}

impl PgEnt {
    /// Connexion **uniquement** si l'URL est localhost / 127.0.0.1 (voir `PgEntCore::connect`).
    pub async fn connect(database_url: &str) -> Result<Self, EntDbError> {
        Ok(Self::depuis_noyau(PgEntCore::connect(database_url).await?))
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self::depuis_noyau(PgEntCore::from_pool(pool))
    }

    fn depuis_noyau(core: PgEntCore) -> Self {
        let pool = core.pool.clone();
        // Un quart de la réserve : chaque passage occupe au moins deux connexions, les requêtes gardent la moitié.
        let places = (pool.options().get_max_connections() / 4).clamp(1, 8) as usize;
        Self {
            places_taches: std::sync::Arc::new(tokio::sync::Semaphore::new(places)),
            facturation: PgFacRepo::new(pool.clone()),
            infirmerie: PgInfirmerieRepo::new(pool),
            lecteur_scans: crate::comptabilite_ocr::LecteurScans::depuis_env(),
            core,
        }
    }

    /// Remplace le lecteur de scans (démarrage explicite, tests).
    pub fn installer_lecteur_scans(
        &mut self,
        lecteur: Option<crate::comptabilite_ocr::LecteurScans>,
    ) {
        self.lecteur_scans = lecteur;
    }

    pub(crate) fn lecteur_scans(&self) -> Option<&crate::comptabilite_ocr::LecteurScans> {
        self.lecteur_scans.as_ref()
    }

    /// Expédie les messages d'inscription en file (après validation des transactions
    /// métier). Appelée par la tâche de fond de l'API ; les tests l'appellent à la main.
    pub async fn expedier_envois_inscriptions(&self, limite: i64) -> Result<usize, EntDbError> {
        Ok(crate::inscriptions_reactions::expedier_envois(
            &self.pool,
            &self.mailer,
            self.mail_dry_run_accepte,
            limite,
            etablissements_du_test(),
        )
        .await?)
    }

    pub async fn set_user_telephone(
        &self,
        user_id: Uuid,
        telephone: &str,
    ) -> Result<(), EntDbError> {
        Ok(self.auth.set_telephone(user_id, telephone).await?)
    }

    pub async fn set_user_email(&self, user_id: Uuid, email: &str) -> Result<(), EntDbError> {
        Ok(self.auth.set_email(user_id, email).await?)
    }

    /// Sonde de disponibilité (readiness) : la base répond.
    pub async fn ping(&self) -> Result<(), EntDbError> {
        sqlx::query("SELECT 1").execute(&self.pool).await?;
        Ok(())
    }

    /// Pool sous-jacent (usage interne au crate : PRA, sondes, migrateurs).
    pub(crate) fn auth_repo(&self) -> &PgAuthRepo {
        &self.auth
    }

    pub(crate) fn events_bus(&self) -> &PgEventStore {
        &self.events
    }

    pub(crate) fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// Tests : pool des **vérifications** (propriétaire en mode strict, sinon le pool normal).
    #[cfg(test)]
    pub(crate) fn pool_verif(&self) -> &PgPool {
        self.pool_verif.as_ref().unwrap_or(&self.pool)
    }

    /// Après commit : informe les observateurs locaux des événements publiés par outbox.
    pub(crate) fn diffuser_apres_commit(&self, events: &[ent_events::MetierEvent]) {
        self.events.diffuser_locaux(events);
    }

    /// Limiteur de débit (seaux en base, partagés entre instances).
    pub fn limiteur_debit(&self) -> crate::RateLimiter {
        crate::RateLimiter::new(self.pool.clone())
    }

    /// Sondes chiffrées exposées par `/metrics` (jauges). Une seule requête par
    /// famille : volontairement peu coûteuses pour un scrape toutes les 15 s.
    ///
    /// Aucune donnée nominative : ce sont des **compteurs d'exploitation**
    /// (pool, sessions actives, volumétrie du outbox, passkeys enrôlées).
    pub async fn sondes_metriques(&self) -> Result<Vec<SondeMetrique>, EntDbError> {
        let mut sondes = vec![
            SondeMetrique::jauge(
                "ent_db_pool_connexions",
                &[("etat", "total")],
                self.pool.size() as i64,
            ),
            SondeMetrique::jauge(
                "ent_db_pool_connexions",
                &[("etat", "inactives")],
                self.pool.num_idle() as i64,
            ),
            SondeMetrique::jauge(
                "ent_db_pool_connexions",
                &[("etat", "maximum")],
                self.pool.options().get_max_connections() as i64,
            ),
        ];

        let sessions = sqlx::query(
            "SELECT count(*)::bigint AS n FROM ent_session
             WHERE revoked_at IS NULL AND expires_at > now()",
        )
        .fetch_one(&self.pool)
        .await?
        .get::<i64, _>("n");
        sondes.push(SondeMetrique::jauge("ent_sessions_actives", &[], sessions));

        let passkeys = sqlx::query("SELECT count(*)::bigint AS n FROM ent_passkey_credential")
            .fetch_one(&self.pool)
            .await?
            .get::<i64, _>("n");
        sondes.push(SondeMetrique::jauge("ent_passkeys_total", &[], passkeys));

        // Comptes de plateforme sur des tables sous RLS : un établissement à la fois, dans son contexte
        // (contexte système nommé, docs/securite/RLS_STRICTE.md §4).
        let etabs_sondes = crate::tenant_tx::etablissements_systeme(
            &self.pool,
            crate::tenant_tx::ContexteSysteme::JobPlanifie("sondes_metriques"),
        )
        .await?;
        let mut eleves = 0i64;
        for e in &etabs_sondes {
            eleves += sqlx::query(
                "SELECT count(*)::bigint AS n FROM ent_eleve WHERE etablissement_id = $1",
            )
            .bind(e)
            .fetch_one(&mut *TenantTx::begin(&self.pool, *e).await?)
            .await?
            .get::<i64, _>("n");
        }
        sondes.push(SondeMetrique::jauge("ent_eleves_total", &[], eleves));

        let etablissements =
            sqlx::query("SELECT count(DISTINCT etablissement_id)::bigint AS n FROM ent_membership")
                .fetch_one(&self.pool)
                .await?
                .get::<i64, _>("n");
        sondes.push(SondeMetrique::jauge(
            "ent_etablissements_total",
            &[],
            etablissements,
        ));

        // Outbox courrier par statut : `dry_run` = jamais parti (pas de SMTP
        // configuré ou envoi désactivé) — c'est la jauge d'alerte principale.
        let mut par_statut: std::collections::BTreeMap<String, i64> = Default::default();
        for e in &etabs_sondes {
            for ligne in sqlx::query(
                "SELECT status AS statut, count(*)::bigint AS n
                 FROM ent_mail_outbox WHERE etablissement_id = $1 GROUP BY status",
            )
            .bind(e)
            .fetch_all(&mut *TenantTx::begin(&self.pool, *e).await?)
            .await?
            {
                *par_statut.entry(ligne.get("statut")).or_default() += ligne.get::<i64, _>("n");
            }
        }
        for (statut, n) in &par_statut {
            sondes.push(SondeMetrique::jauge(
                "ent_mails_outbox",
                &[("statut", statut.as_str())],
                *n,
            ));
        }

        Ok(sondes)
    }

    /// Distributeur de l'outbox (socle 2, S2-0) avec les consommateurs standard
    /// (réactions entre domaines). Le lancer avec `Arc::new(d).lancer()`.
    pub fn distributeur(&self, config: ConfigDistribution) -> Distributeur {
        let mut d = Distributeur::new(self.pool.clone(), config);
        for c in consommateurs_standard() {
            d.enregistrer(c)
                .expect("consommateurs standard aux noms uniques");
        }
        // S2-3 : réactions à `inscription.validee` (envois par la messagerie de l'ENT).
        for c in crate::inscriptions_reactions::consommateurs_inscriptions(
            self.mailer.clone(),
            self.mail_dry_run_accepte,
        ) {
            d.enregistrer(c)
                .expect("consommateurs d'inscription aux noms uniques");
        }
        // Socle 47 (§24.2) : un événement marque les indicateurs à recalculer.
        for c in crate::pilotage_reactions::consommateurs_pilotage() {
            d.enregistrer(c)
                .expect("consommateur de pilotage au nom unique");
        }
        // S2-9 : facturation par événements (inscription, régime, sortie, absence).
        for c in crate::finances_reactions::consommateurs_finances() {
            d.enregistrer(c)
                .expect("consommateur de facturation au nom unique");
        }
        // Socle 41 : séjours d'internat et affectations suivent le régime (R-IT1, RI-05).
        for c in crate::internat_reactions::consommateurs_internat() {
            d.enregistrer(c)
                .expect("consommateur d'internat au nom unique");
        }
        // Socle 44 : une demande d'intervention de l'internat entre dans la file du matériel.
        for c in crate::materiel_reactions::consommateurs_materiel() {
            d.enregistrer(c)
                .expect("consommateur du matériel au nom unique");
        }
        // Socle 43 : non récupérés et absents d'une activité signalés.
        d.enregistrer(crate::periscolaire_depart::consommateur_periscolaire())
            .expect("consommateur périscolaire au nom unique");
        // Socle 14, lot AC1 : avis à la personne visitée.
        for c in crate::accueil_ac1::consommateurs_accueil() {
            d.enregistrer(c)
                .expect("consommateur d'accueil au nom unique");
        }
        // Socle 2, lot E8 : projection des pastilles de l'élève (consommateur D0).
        for c in crate::eleve_indicateurs::consommateurs_indicateurs() {
            d.enregistrer(c)
                .expect("consommateur d'indicateurs au nom unique");
        }
        d
    }

    /// Notifications internes de l'utilisateur connecté (plus récentes d'abord),
    /// strictement dans son établissement.
    pub async fn mes_notifications(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        limite: i64,
    ) -> Result<Vec<NotificationInterne>, EntDbError> {
        Ok(
            crate::reactions::notifications_de(&self.pool, etablissement_id, user_id, limite)
                .await?,
        )
    }

    pub fn register_handler(&self, handler: Arc<dyn EventHandler>) {
        self.events.register_handler(handler);
    }

    /// Socle 8, lot N11 : prévenir la famille d'un fait par la brique (préférences, heures calmes, preuve, droits relus à la
    /// remise). L'avis est idempotent sur le fait (`source`) ; rien ne part ici, l'expéditeur remet ensuite. Un refus attendu
    /// (nature coupée, élève sorti ou décédé) ou une erreur ne fait jamais échouer le geste métier : il est journalisé.
    pub(crate) async fn aviser_famille(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        nature: &'static crate::ntf::contrat::NatureAvisDecl,
        source: Uuid,
    ) {
        let r: Result<(), String> = async {
            let mut tx = TenantTx::begin(self.pool(), etablissement_id)
                .await
                .map_err(|e| e.to_string())?;
            crate::ntf::service::aviser(
                &mut tx,
                crate::ntf::service::DemandeAvis {
                    etablissement_id,
                    nature,
                    eleve_id: Some(eleve_id),
                    cle: format!("{}:{source}", nature.code),
                    parametres: Vec::new(),
                    emetteur_brique: Some(nature.brique),
                    source_type: "service".into(),
                    source_id: Some(source),
                    cause_event_id: None,
                    effet_le: chrono::Utc::now(),
                    urgence_plus: None,
                    delai_min: None,
                },
            )
            .await
            .map_err(|e| e.to_string())?;
            tx.commit().await.map_err(|e| e.to_string())
        }
        .await;
        if let Err(e) = r {
            tracing::warn!(nature = nature.code, error = %e, "avis à la famille non créé");
        }
    }

    /// Facture, quittance : seulement les **payeurs du foyer concerné** (D-014, RP1-11),
    /// jamais les responsables d'un autre foyer du même élève.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn notify_payeurs_foyer_mail(
        &self,
        etablissement_id: Uuid,
        foyer_id: Uuid,
        eleve_id: Uuid,
        kind: &str,
        subject: &str,
        body_text: &str,
        source_aggregate: &str,
        source_id: Uuid,
        actor_user_id: Option<Uuid>,
        attachments: Vec<MailAttachment>,
    ) -> Result<usize, EntDbError> {
        if !self.mailer.is_ready() {
            return Ok(0);
        }
        if self
            .mail_outbox
            .count_by_source_kind(etablissement_id, source_id, kind)
            .await?
            > 0
        {
            return Ok(0);
        }
        let emails = self
            .foyers
            .emails_payeurs_foyer(etablissement_id, foyer_id)
            .await?;
        self.envoyer_mail_parents(
            etablissement_id,
            eleve_id,
            kind,
            subject,
            body_text,
            source_aggregate,
            source_id,
            actor_user_id,
            attachments,
            Some(emails),
        )
        .await
    }

    async fn diffusion_coupee(
        &self,
        etab: Uuid,
        eleve: Uuid,
        kind: &str,
        compte: Option<Uuid>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = crate::conservation_ports_ent::diffusion_coupee(&mut tx, etab, eleve, kind, compte)
            .await?;
        tx.commit().await?;
        Ok(r)
    }

    /// N11 : un courriel direct à une famille suit les réglages de la personne quand l'adresse est celle d'un compte.
    /// `true` : à envoyer. `false` : la personne a coupé l'e-mail pour ce sujet, l'information lui est portée dans l'ENT
    /// (et en push si elle le veut). Une adresse sans compte n'a aucun réglage : le courriel part.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn courriel_voulu(
        &self,
        etablissement_id: Uuid,
        adresse: &str,
        kind: &str,
        eleve_id: Option<Uuid>,
        titre: &str,
        corps: &str,
        source_id: Uuid,
    ) -> Result<bool, EntDbError> {
        use crate::notification_reglages::Consigne;
        // Pré-notification d'un prélèvement : obligation envers le débiteur, elle ne se coupe pas.
        if kind == "paiements.prenotification" {
            return Ok(true);
        }
        let maintenant = chrono::Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let Some(user_id) =
            crate::notification_reglages::compte_de_l_adresse(&mut tx, etablissement_id, adresse)
                .await?
        else {
            return Ok(true);
        };
        let consigne = crate::notification_reglages::consigne(
            &mut tx,
            etablissement_id,
            user_id,
            kind,
            "email",
            maintenant,
        )
        .await?;
        if !matches!(consigne, Consigne::Coupe) {
            return Ok(true);
        }
        crate::notifications::notifier_personne(
            &mut tx,
            crate::notifications::EnvoiAPlanifier {
                etablissement_id,
                user_id,
                kind,
                titre,
                corps,
                eleve_id,
                notification_id: None,
                source_type: "systeme",
                source_id,
                cle_dedup: format!("courriel:{kind}:{source_id}"),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["push"],
            },
            source_id,
            maintenant,
        )
        .await?;
        tx.commit().await?;
        Ok(false)
    }

    /// Corps commun : envoie à tous les responsables liés à l'élève et journalise.
    #[allow(clippy::too_many_arguments)]
    async fn envoyer_mail_parents(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        kind: &str,
        subject: &str,
        body_text: &str,
        source_aggregate: &str,
        source_id: Uuid,
        actor_user_id: Option<Uuid>,
        attachments: Vec<MailAttachment>,
        destinataires: Option<Vec<String>>,
    ) -> Result<usize, EntDbError> {
        let emails = match destinataires {
            Some(d) => d,
            // Élève sorti : l'établissement n'écrit plus de lui-même sur la vie quotidienne.
            None if self
                .diffusion_coupee(etablissement_id, eleve_id, kind, None)
                .await? =>
            {
                Vec::new()
            }
            None => {
                self.foyers
                    .emails_parents_eleve_avec_droit(
                        etablissement_id,
                        eleve_id,
                        DroitLien::pour_kind(kind),
                    )
                    .await?
            }
        };
        let mut n = 0usize;
        for to in emails {
            if !self
                .courriel_voulu(
                    etablissement_id,
                    &to,
                    kind,
                    Some(eleve_id),
                    subject,
                    body_text,
                    source_id,
                )
                .await?
            {
                continue;
            }
            let receipt = match self
                .mailer
                .send(OutgoingMail {
                    to: to.clone(),
                    subject: subject.to_string(),
                    body_text: body_text.to_string(),
                    attachments: attachments.clone(),
                })
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    tracing::error!(canal = "mail", kind = %kind, error = %e, "envoi échoué");
                    continue;
                }
            };
            let row = self
                .mail_outbox
                .insert(InsertMailOutbox {
                    etablissement_id,
                    eleve_id: Some(eleve_id),
                    kind: kind.to_string(),
                    to_email: to,
                    subject: subject.to_string(),
                    body_text: body_text.to_string(),
                    status: receipt.status,
                    error: receipt.error.clone(),
                    source_aggregate: Some(source_aggregate.to_string()),
                    source_id: Some(source_id),
                    message_id: receipt.message_id.clone(),
                })
                .await?;
            let _ = self
                .events
                .publish(MetierEventDraft {
                    etablissement_id,
                    type_name: types::MAIL_ENVOYE.to_string(),
                    aggregate: AggregateKind::Mail,
                    aggregate_id: row.id,
                    eleve_id: Some(eleve_id),
                    payload: json!({
                        "kind": kind,
                        "status": row.status,
                        "source_aggregate": source_aggregate,
                        "source_id": source_id,
                    }),
                    actor_user_id: actor_user_id.map(|u| u.to_string()),
                })
                .await;
            n += 1;
        }
        Ok(n)
    }

    pub async fn count_mails_kind(
        &self,
        etablissement_id: Uuid,
        kind: &str,
    ) -> Result<i64, EntDbError> {
        Ok(self
            .mail_outbox
            .count_by_kind(etablissement_id, kind)
            .await?)
    }

    pub async fn list_mails_recents(
        &self,
        etablissement_id: Uuid,
        limit: i64,
    ) -> Result<Vec<MailOutboxRow>, EntDbError> {
        Ok(self
            .mail_outbox
            .list_recent(etablissement_id, limit)
            .await?)
    }

    pub async fn list_mails_recents_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        limit: i64,
    ) -> Result<Vec<MailOutboxRow>, EntDbError> {
        // Revue finale socle 1 : l'historique des envois (adresses des familles, sujets
        // nominatifs) est réservé à `audit.lire` ; avant, tout personnel (professeur,
        // comptable, infirmerie…) le lisait.
        // Socle 8 N0a (RP1-06) : `notifications.gerer` (direction), plus l'accueil.
        Self::exiger_etablissement(role, Action::NotificationsGerer)?;
        let lim = limit.clamp(1, 200);
        Ok(self.mail_outbox.list_recent(etablissement_id, lim).await?)
    }

    pub async fn list_sms_recents_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        limit: i64,
    ) -> Result<Vec<crate::sms_repo::SmsOutboxRow>, EntDbError> {
        // Revue finale socle 1 : téléphones des familles et corps nominatifs des SMS
        // (sanctions, absences) → `audit.lire`, ou la vie scolaire (CPE) qui les envoie.
        // Socle 8 N0a (RP1-06) : `notifications.gerer` seulement (plus d'accès CPE ni accueil).
        Self::exiger_etablissement(role, Action::NotificationsGerer)?;
        let lim = limit.clamp(1, 200);
        Ok(self.sms_outbox.list_recent(etablissement_id, lim).await?)
    }

    /// Avis de la brique créés pour une nature (essais de bout en bout).
    pub async fn count_avis_nature(
        &self,
        etablissement_id: Uuid,
        nature: &str,
    ) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_ntf_avis WHERE etablissement_id = $1 AND nature = $2",
        )
        .bind(etablissement_id)
        .bind(nature)
        .fetch_one(&mut *tx)
        .await
        .map_err(crate::notifications::db)?;
        tx.commit().await.map_err(crate::notifications::db)?;
        Ok(n)
    }

    pub async fn count_sms_kind(
        &self,
        etablissement_id: Uuid,
        kind: &str,
    ) -> Result<i64, EntDbError> {
        Ok(self
            .sms_outbox
            .count_by_kind(etablissement_id, kind)
            .await?)
    }

    /// Inscription d'un appareil : la session qui inscrit est **obligatoire** (DS1) ; elle doit être
    /// vivante (sinon `AuthError::InvalidSession`, 401).
    pub async fn register_push_device_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        platform: &str,
        token: &str,
        app_id: Option<String>,
        session_id: Uuid,
    ) -> Result<PushDevice, EntDbError> {
        self.inscrire_push_device(
            etablissement_id,
            user_id,
            platform,
            token,
            app_id,
            Some(session_id),
        )
        .await
    }

    /// Variante explicite **labo et tests** : inscription sans session (l'appareil n'est alors
    /// éligible à l'envoi que 30 jours après sa dernière inscription). Absente des binaires de
    /// production (F-2) : seuls les tests et la feature `labo` la compilent.
    #[cfg(any(test, feature = "labo"))]
    pub async fn register_push_device_sans_session(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        platform: &str,
        token: &str,
        app_id: Option<String>,
    ) -> Result<PushDevice, EntDbError> {
        self.inscrire_push_device(etablissement_id, user_id, platform, token, app_id, None)
            .await
    }

    async fn inscrire_push_device(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        platform: &str,
        token: &str,
        app_id: Option<String>,
        session_id: Option<Uuid>,
    ) -> Result<PushDevice, EntDbError> {
        let (device, anciens_titulaires) = self
            .push_devices
            .upsert_device(RegisterPushDevice {
                etablissement_id,
                user_id,
                platform: platform.to_string(),
                token: token.to_string(),
                app_id,
                session_id,
            })
            .await
            .map_err(|e| match e {
                crate::push_repo::PushRepoError::SessionMorte => {
                    EntDbError::Auth(AuthError::InvalidSession)
                }
                crate::push_repo::PushRepoError::PlateformeInconnue => EntDbError::Forbidden,
                crate::push_repo::PushRepoError::Conflit => EntDbError::Refus(
                    RefusMetier::Conflit,
                    "ce jeton de notification est déjà utilisé par une autre personne",
                ),
                crate::push_repo::PushRepoError::Domain(d) => EntDbError::Domain(d),
            })?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::PUSH_DEVICE_REGISTERED.to_string(),
                aggregate: AggregateKind::Push,
                aggregate_id: device.id,
                eleve_id: None,
                payload: json!({
                    "platform": device.platform,
                    "user_id": user_id,
                    // DS3 : trace de la réaffectation, sans le jeton. Règle 2 : seulement les anciens
                    // titulaires de CET établissement (ceux des autres ne traversent pas la frontière).
                    "reaffecte_depuis": anciens_titulaires,
                }),
                actor_user_id: Some(user_id.to_string()),
            })
            .await?;
        Ok(device)
    }

    /// DS4 : désinscrit un appareil de notification (la déconnexion le fait déjà par la révocation
    /// de la session ; ceci couvre le retrait explicite sans fermer la session).
    pub async fn desinscrire_push_device(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .push_devices
            .desinscrire_device(etablissement_id, user_id, id)
            .await?)
    }

    /// Notification d'un fil de messagerie : un fil privé ou de foyer (D-014, RP1-11)
    /// ne notifie que ses destinataires, jamais les autres responsables de l'élève.
    #[allow(clippy::too_many_arguments)]
    async fn notify_parents_push_fil(
        &self,
        fil: &MsgFil,
        kind: &str,
        title: &str,
        body: &str,
        source_aggregate: &str,
        source_id: Uuid,
        actor_user_id: Option<Uuid>,
    ) -> Result<usize, EntDbError> {
        if !self.push.is_ready() {
            return Ok(0);
        }
        if self
            .push_devices
            .count_by_source_kind(fil.etablissement_id, source_id, kind)
            .await?
            > 0
        {
            return Ok(0);
        }
        let seulement = self
            .messages
            .destinataires_famille_fil(fil.etablissement_id, fil.id)
            .await?;
        // « Ne pas solliciter » (D6) : on ne répond que dans un fil ouvert par la personne.
        let sollicitables_seulement = !seulement
            .as_ref()
            .is_some_and(|s| s.len() == 1 && s[0] == fil.created_by_user_id);
        // Liens communicants seulement : une interdiction de communication ferme la messagerie (M0a, D1) ; pour un
        // contact ouvert par l'établissement, jamais une personne « ne pas solliciter » (D6).
        let user_ids: Vec<Uuid> = self
            .foyers
            .list_liens_eleve_actifs(fil.etablissement_id, fil.eleve_id, sollicitables_seulement)
            .await?
            .iter()
            .map(|l| l.user_id)
            .filter(|u| seulement.as_ref().is_none_or(|s| s.contains(u)))
            .collect();
        self.envoyer_push_parents_vers(
            fil.etablissement_id,
            fil.eleve_id,
            kind,
            title,
            body,
            source_aggregate,
            source_id,
            actor_user_id,
            user_ids,
        )
        .await
    }

    /// N11 : un push direct suit les réglages de la personne. `true` : à envoyer maintenant ; sinon il est tu (push
    /// coupé) ou planifié à la fin des heures calmes par la chaîne d'envoi, qui relit le droit au départ.
    #[allow(clippy::too_many_arguments)]
    async fn push_a_envoyer_maintenant(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        kind: &str,
        title: &str,
        body: &str,
        eleve_id: Option<Uuid>,
        source_id: Uuid,
        droit_requis: Option<&'static str>,
    ) -> Result<bool, EntDbError> {
        use crate::notification_reglages::Consigne;
        let maintenant = chrono::Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let consigne = crate::notification_reglages::consigne(
            &mut tx,
            etablissement_id,
            user_id,
            kind,
            "push",
            maintenant,
        )
        .await?;
        if matches!(consigne, Consigne::PlusTard) {
            crate::notifications::planifier_envois(
                &mut tx,
                &crate::notifications::EnvoiAPlanifier {
                    etablissement_id,
                    user_id,
                    kind,
                    titre: title,
                    corps: body,
                    eleve_id,
                    notification_id: None,
                    source_type: "systeme",
                    source_id,
                    cle_dedup: format!("push:{kind}:{source_id}"),
                    droit_requis,
                    regroupable: false,
                    canaux_voulus: &["push"],
                },
                maintenant,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(matches!(consigne, Consigne::Maintenant))
    }

    #[allow(clippy::too_many_arguments)]
    async fn envoyer_push_parents_vers(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        kind: &str,
        title: &str,
        body: &str,
        source_aggregate: &str,
        source_id: Uuid,
        actor_user_id: Option<Uuid>,
        user_ids: Vec<Uuid>,
    ) -> Result<usize, EntDbError> {
        let devices = self
            .push_devices
            .list_active_for_users(etablissement_id, &user_ids)
            .await?;
        let mut n = 0usize;
        for device in devices {
            // Ne pas notifier l'auteur du geste (ex. parent qui ouvre un fil).
            if actor_user_id == Some(device.user_id) {
                continue;
            }
            if self
                .diffusion_coupee(etablissement_id, eleve_id, kind, Some(device.user_id))
                .await?
            {
                continue;
            }
            if !self
                .push_a_envoyer_maintenant(
                    etablissement_id,
                    device.user_id,
                    kind,
                    title,
                    body,
                    Some(eleve_id),
                    source_id,
                    Some("lien"),
                )
                .await?
            {
                continue;
            }
            // Règle 1/3 : le jeton est relu sur la ligne active au moment de l'envoi ; révoquée entre-temps : rien.
            let Some(token) = self
                .push_devices
                .relire_jeton(etablissement_id, device.id)
                .await?
            else {
                continue;
            };
            let platform = PushPlatform::parse(&device.platform).unwrap_or(PushPlatform::Ios);
            let receipt = match self
                .push
                .send(OutgoingPush {
                    token,
                    platform,
                    title: title.to_string(),
                    body: body.to_string(),
                    web: crate::msg_col::cles_web_de(&self.pool, etablissement_id, device.id)
                        .await?,
                    data_json: Some(format!(
                        "{{\"kind\":\"{kind}\",\"eleve_id\":\"{eleve_id}\"}}"
                    )),
                })
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    // M0b (D14) : une panne du fournisseur n'est plus invisible : la ligne
                    // d'envoi en échec est conservée (le texte de l'erreur, sans jeton).
                    tracing::error!(canal = "push", kind = %kind, error = %e, "envoi échoué");
                    if let Err(e2) = self
                        .push_devices
                        .insert_outbox(InsertPushOutbox {
                            etablissement_id,
                            eleve_id: Some(eleve_id),
                            user_id: Some(device.user_id),
                            kind: kind.to_string(),
                            title: title.to_string(),
                            body: body.to_string(),
                            platform: Some(device.platform.clone()),
                            device_id: Some(device.id),
                            status: ent_push::PushSendStatus::Failed,
                            error: Some(e.to_string()),
                            source_aggregate: Some(source_aggregate.to_string()),
                            source_id: Some(source_id),
                            message_id: None,
                        })
                        .await
                    {
                        tracing::error!(canal = "push", error = %e2, "trace de l'échec d'envoi impossible");
                    }
                    continue;
                }
            };
            let outbox_id = self
                .push_devices
                .insert_outbox(InsertPushOutbox {
                    etablissement_id,
                    eleve_id: Some(eleve_id),
                    user_id: Some(device.user_id),
                    kind: kind.to_string(),
                    title: title.to_string(),
                    body: body.to_string(),
                    platform: Some(device.platform.clone()),
                    device_id: Some(device.id),
                    status: receipt.status,
                    error: receipt.error.clone(),
                    source_aggregate: Some(source_aggregate.to_string()),
                    source_id: Some(source_id),
                    message_id: receipt.message_id.clone(),
                })
                .await?;
            let _ = self
                .events
                .publish(MetierEventDraft {
                    etablissement_id,
                    type_name: types::PUSH_ENVOYE.to_string(),
                    aggregate: AggregateKind::Push,
                    aggregate_id: outbox_id,
                    eleve_id: Some(eleve_id),
                    payload: json!({
                        "kind": kind,
                        "status": match receipt.status {
                            ent_push::PushSendStatus::DryRun => "dry_run",
                            ent_push::PushSendStatus::Sent => "sent",
                            ent_push::PushSendStatus::SkippedNoConfig => "skipped_no_config",
                            ent_push::PushSendStatus::Failed => "failed",
                        },
                        "platform": device.platform,
                        "source_id": source_id,
                    }),
                    actor_user_id: actor_user_id.map(|u| u.to_string()),
                })
                .await;
            n += 1;
        }
        Ok(n)
    }

    /// Push aux membres staff (CPE / direction / admin) avec device enregistré. Best-effort.
    async fn notify_staff_push(
        &self,
        etablissement_id: Uuid,
        eleve_id: Option<Uuid>,
        kind: &str,
        title: &str,
        body: &str,
        source_aggregate: &str,
        source_id: Uuid,
        actor_user_id: Option<Uuid>,
    ) -> Result<usize, EntDbError> {
        if !self.push.is_ready() {
            return Ok(0);
        }
        if self
            .push_devices
            .count_by_source_kind(etablissement_id, source_id, kind)
            .await?
            > 0
        {
            return Ok(0);
        }
        let user_ids = self
            .auth
            .list_user_ids_with_roles(
                etablissement_id,
                &["cpe", "direction", "admin", "administratif"],
            )
            .await?;
        let devices = self
            .push_devices
            .list_active_for_users(etablissement_id, &user_ids)
            .await?;
        let mut n = 0usize;
        for device in devices {
            if actor_user_id == Some(device.user_id) {
                continue;
            }
            if !self
                .push_a_envoyer_maintenant(
                    etablissement_id,
                    device.user_id,
                    kind,
                    title,
                    body,
                    eleve_id,
                    source_id,
                    None,
                )
                .await?
            {
                continue;
            }
            // Règle 1/3 : le jeton est relu sur la ligne active au moment de l'envoi ; révoquée entre-temps : rien.
            let Some(token) = self
                .push_devices
                .relire_jeton(etablissement_id, device.id)
                .await?
            else {
                continue;
            };
            let platform = PushPlatform::parse(&device.platform).unwrap_or(PushPlatform::Ios);
            let data_json = match eleve_id {
                Some(eid) => Some(format!("{{\"kind\":\"{kind}\",\"eleve_id\":\"{eid}\"}}")),
                None => Some(format!("{{\"kind\":\"{kind}\"}}")),
            };
            let receipt = match self
                .push
                .send(OutgoingPush {
                    token,
                    platform,
                    title: title.to_string(),
                    body: body.to_string(),
                    data_json,
                    web: crate::msg_col::cles_web_de(&self.pool, etablissement_id, device.id)
                        .await?,
                })
                .await
            {
                Ok(r) => r,
                Err(e) => {
                    tracing::error!(canal = "push staff", kind = %kind, error = %e, "envoi échoué");
                    continue;
                }
            };
            let outbox_id = self
                .push_devices
                .insert_outbox(InsertPushOutbox {
                    etablissement_id,
                    eleve_id,
                    user_id: Some(device.user_id),
                    kind: kind.to_string(),
                    title: title.to_string(),
                    body: body.to_string(),
                    platform: Some(device.platform.clone()),
                    device_id: Some(device.id),
                    status: receipt.status,
                    error: receipt.error.clone(),
                    source_aggregate: Some(source_aggregate.to_string()),
                    source_id: Some(source_id),
                    message_id: receipt.message_id.clone(),
                })
                .await?;
            let _ = self
                .events
                .publish(MetierEventDraft {
                    etablissement_id,
                    type_name: types::PUSH_ENVOYE.to_string(),
                    aggregate: AggregateKind::Push,
                    aggregate_id: outbox_id,
                    eleve_id,
                    payload: json!({
                        "kind": kind,
                        "status": match receipt.status {
                            ent_push::PushSendStatus::DryRun => "dry_run",
                            ent_push::PushSendStatus::Sent => "sent",
                            ent_push::PushSendStatus::SkippedNoConfig => "skipped_no_config",
                            ent_push::PushSendStatus::Failed => "failed",
                        },
                        "platform": device.platform,
                        "source_id": source_id,
                        "audience": "staff",
                    }),
                    actor_user_id: actor_user_id.map(|u| u.to_string()),
                })
                .await;
            n += 1;
        }
        Ok(n)
    }

    pub async fn count_push_kind(
        &self,
        etablissement_id: Uuid,
        kind: &str,
    ) -> Result<i64, EntDbError> {
        Ok(self
            .push_devices
            .count_by_kind(etablissement_id, kind)
            .await?)
    }

    pub async fn register_user(
        &self,
        email: &str,
        password: &str,
        display_name: Option<&str>,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<AuthUser, EntDbError> {
        Ok(self
            .auth
            .register(email, password, display_name, etablissement_id, role)
            .await?)
    }

    /// Inscrit plusieurs comptes d'un coup (hachages en parallèle) : même résultat que [`Self::register_user`] pour
    /// chacun, dans l'ordre d'entrée. `(courriel, mot de passe, nom affiché, établissement, rôle)`.
    pub async fn register_users(
        &self,
        items: &[(String, String, Option<String>, Uuid, String)],
    ) -> Vec<Result<AuthUser, EntDbError>> {
        self.auth
            .register_many(items)
            .await
            .into_iter()
            .map(|r| r.map_err(EntDbError::from))
            .collect()
    }

    pub async fn login(
        &self,
        email: &str,
        password: &str,
        etablissement_id: Uuid,
    ) -> Result<SessionInfo, EntDbError> {
        self.login_with_ip(email, password, etablissement_id, None)
            .await
    }

    /// Connexion avec l'IP cliente (garde anti-force brute par IP, en plus du
    /// verrou par compte). `client_ip` ne vient que d'un proxy de confiance.
    ///
    /// **Ne contourne pas** le 2ᵉ facteur : pour un compte doté de passkeys,
    /// cette méthode échoue avec [`EntDbError::PasskeyRequis`] — utilisez
    /// [`PgEnt::login_start_with_ip`]. Les appelants internes (seed, tests) ne
    /// manipulent que des comptes sans passkey.
    pub async fn login_with_ip(
        &self,
        email: &str,
        password: &str,
        etablissement_id: Uuid,
        client_ip: Option<&str>,
    ) -> Result<SessionInfo, EntDbError> {
        match self
            .login_start_with_ip(email, password, etablissement_id, client_ip)
            .await?
        {
            LoginOutcome::Session(session) => Ok(session),
            LoginOutcome::PasskeyRequired { .. } => Err(EntDbError::PasskeyRequis),
        }
    }

    /// Connexion *complète* par mot de passe : émet une session **ou** signale
    /// qu'une passkey est exigée (2ᵉ facteur) pour ce compte.
    pub async fn login_start_with_ip(
        &self,
        email: &str,
        password: &str,
        etablissement_id: Uuid,
        client_ip: Option<&str>,
    ) -> Result<LoginOutcome, EntDbError> {
        self.login_start_client(
            email,
            password,
            etablissement_id,
            client_ip,
            ClientSession::Web,
            None,
        )
        .await
    }

    /// Connexion par mot de passe pour un type de client (D-011 : web / mobile).
    /// Sans passkey : session complète, ou « enrôlement seulement » si la
    /// politique de l'établissement impose la passkey à ce rôle (D-009).
    pub async fn login_start_client(
        &self,
        email: &str,
        password: &str,
        etablissement_id: Uuid,
        client_ip: Option<&str>,
        client: ClientSession,
        appareil: Option<String>,
    ) -> Result<LoginOutcome, EntDbError> {
        let identity = match self
            .auth
            .verify_credentials(email, password, etablissement_id, client_ip)
            .await
        {
            Ok(identity) => identity,
            Err(e) => {
                self.tracer_echec_connexion(etablissement_id, email, client_ip.is_some(), &e)
                    .await;
                // C2 : un non-membre reçoit la même réponse que de mauvais
                // identifiants (pas d'énumération) ; le journal garde la cause.
                let e = match e {
                    AuthError::NotMember => AuthError::InvalidCredentials,
                    autre => autre,
                };
                return Err(e.into());
            }
        };
        let passkeys = self.passkeys.list_passkeys(identity.user_id).await?;
        if passkeys.is_empty() {
            let portee = if self
                .passkey_obligatoire_compte(etablissement_id, identity.user_id, &identity.role)
                .await?
            {
                PorteeSession::Enrolement
            } else {
                PorteeSession::Complete
            };
            let session = self
                .auth
                .issue_session(
                    identity.user_id,
                    etablissement_id,
                    &identity.email,
                    &identity.role,
                    &OptionsSession {
                        client,
                        assurance: AssuranceSession::MotDePasse,
                        portee,
                        appareil: appareil.clone(),
                        ip: client_ip.map(str::to_string),
                    },
                )
                .await?;
            self.audit_acces(
                etablissement_id,
                Some(identity.user_id),
                &identity.email,
                &identity.role,
                "connexion",
                "Connexion à l'ENT",
            )
            .await;
            self.noter_appareil(identity.user_id, appareil.as_deref(), true)
                .await;
            return Ok(LoginOutcome::Session(session));
        }

        // 2ᵉ facteur : on n'ouvre pas de session tant que la passkey n'a pas été
        // vérifiée. Le challenge est à usage unique et expire vite.
        let (token, options, expires_at) = self
            .open_authentication_challenge(etablissement_id, identity.user_id, &passkeys, client)
            .await?;
        self.audit_acces(
            etablissement_id,
            Some(identity.user_id),
            &identity.email,
            &identity.role,
            "connexion_2fa",
            "Mot de passe validé — passkey exigée",
        )
        .await;
        Ok(LoginOutcome::PasskeyRequired {
            token,
            options,
            expires_at,
        })
    }

    /// Moteur WebAuthn du déploiement (RP ID / origine). Absent seulement si la
    /// configuration est invalide : l'inscription comme la connexion par
    /// passkey échouent alors explicitement (fail closed).
    pub(crate) fn passkey_engine(&self) -> Result<&PasskeyEngine, EntDbError> {
        self.passkey_engine
            .as_ref()
            .ok_or(EntDbError::Passkey(PasskeyError::Config))
    }

    /// Coffre des secrets au repos : absent seulement hors labo/test sans clé valide.
    pub(crate) fn secrets(&self) -> Result<&SecretBox, EntDbError> {
        self.secrets
            .as_ref()
            .ok_or(EntDbError::Secrets(SecretBoxError::KeyMissing))
    }

    /// Nombre de passkeys d'un compte (information de sécurité pour l'UI).
    pub async fn count_passkeys_for_user(&self, user_id: Uuid) -> Result<i64, EntDbError> {
        Ok(self.passkeys.count_for_user(user_id).await?)
    }

    /// Ouvre (et persiste) un challenge d'authentification pour les passkeys
    /// fournies. Renvoie le token opaque remis au client, les options WebAuthn
    /// et l'expiration.
    async fn open_authentication_challenge(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        passkeys: &[Passkey],
        client: ClientSession,
    ) -> Result<(String, serde_json::Value, DateTime<Utc>), EntDbError> {
        let engine = self.passkey_engine()?;
        let (rcr, state) = engine.start_authentication(passkeys)?;
        let state_json = serde_json::to_value(&state)
            .map_err(|_| EntDbError::Passkey(PasskeyError::BadState))?;
        let options = serde_json::to_value(&rcr).unwrap_or(serde_json::Value::Null);
        let (raw_token, token_hash) = generate_challenge_token();
        let expires_at = Utc::now() + chrono::Duration::minutes(passkey_challenge_minutes());
        self.passkeys.prune_expired_challenges().await?;
        self.passkeys
            .insert_challenge(
                etablissement_id,
                user_id,
                "authenticate",
                &state_json,
                &token_hash,
                expires_at,
                client.as_str(),
            )
            .await?;
        Ok((raw_token, options, expires_at))
    }

    /// Démarre l'enrôlement d'une passkey pour l'acteur connecté. Renvoie le
    /// token de corrélation et les options à passer au navigateur.
    pub async fn passkey_register_start_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
    ) -> Result<(String, serde_json::Value), EntDbError> {
        if !self.auth.is_member(etablissement_id, user_id).await? {
            return Err(EntDbError::Forbidden);
        }
        let (email, display_name) = self
            .auth
            .user_profile(user_id)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        let display = display_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| email.clone());
        self.verifier_plafond_passkeys(user_id).await?;
        let exclude = self.passkeys.list_credential_ids(user_id).await?;
        let engine = self.passkey_engine()?;
        let (ccr, state) = engine.start_registration(user_id, &email, &display, exclude)?;
        let state_json = serde_json::to_value(&state)
            .map_err(|_| EntDbError::Passkey(PasskeyError::BadState))?;
        let options = serde_json::to_value(&ccr).unwrap_or(serde_json::Value::Null);
        let (raw_token, token_hash) = generate_challenge_token();
        let expires_at = Utc::now() + chrono::Duration::minutes(passkey_challenge_minutes());
        self.passkeys.prune_expired_challenges().await?;
        self.passkeys
            .insert_challenge(
                etablissement_id,
                user_id,
                "register",
                &state_json,
                &token_hash,
                expires_at,
                ClientSession::Web.as_str(),
            )
            .await?;
        Ok((raw_token, options))
    }

    /// Finalise l'enrôlement : vérifie l'attestation puis persiste la passkey.
    pub async fn passkey_register_finish_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        token: &str,
        credential: &RegisterPublicKeyCredential,
        name: Option<String>,
    ) -> Result<PasskeyRow, EntDbError> {
        let name = nettoyer_nom_passkey(name)?;
        self.verifier_plafond_passkeys(user_id).await?;
        let token_hash = hash_token(token);
        let challenge = self
            .passkeys
            .take_challenge(&token_hash, "register")
            .await?
            .ok_or(EntDbError::Passkey(PasskeyError::RegisterStart))?;
        // Le challenge doit appartenir au même compte / établissement : un
        // token volé ne peut pas enrôler une passkey sur un autre compte.
        if challenge.user_id != user_id || challenge.etablissement_id != etablissement_id {
            return Err(EntDbError::Forbidden);
        }
        let state: PasskeyRegistration = serde_json::from_value(challenge.state.clone())
            .map_err(|_| EntDbError::Passkey(PasskeyError::BadState))?;
        let engine = self.passkey_engine()?;
        let passkey = engine.finish_registration(credential, &state)?;
        match self
            .passkeys
            .insert_credential_plafonne(
                etablissement_id,
                user_id,
                &passkey,
                name.as_deref(),
                Self::PASSKEYS_MAX,
            )
            .await?
        {
            InsertPasskey::Stored => {}
            // Plafond vérifié sous verrou : les enrôlements concurrents ne le dépassent pas.
            InsertPasskey::Plafond => return Err(EntDbError::PasskeyPlafond(Self::PASSKEYS_MAX)),
            // Même appareil déjà enrôlé (identifiant de credential connu).
            InsertPasskey::Duplicate => {
                return Err(EntDbError::Passkey(PasskeyError::RegisterFinish))
            }
        }
        let email = self
            .auth
            .resolve_user_email(user_id)
            .await
            .unwrap_or_default();
        self.audit_acces(
            etablissement_id,
            Some(user_id),
            &email,
            "",
            "passkey_enrolement",
            "Enrôlement d'une passkey",
        )
        .await;
        // Prévenir la personne (best-effort) : une passkey inconnue d'elle est
        // un signe de compromission.
        if self.mailer.is_ready() && !email.is_empty() {
            let _ = self
                .mailer
                .send(OutgoingMail {
                    to: email.clone(),
                    subject: "Une passkey a été ajoutée à votre compte ENT".into(),
                    body_text: "Bonjour,\n\nUne nouvelle passkey vient d'être ajoutée à votre compte ENT. Si vous n'êtes pas à l'origine de cet ajout, contactez immédiatement l'établissement : elle permet de se connecter à votre place.\n".into(),
                    attachments: vec![],
                })
                .await;
        }
        let rows = self.passkeys.list_rows(user_id).await?;
        rows.into_iter()
            .last()
            .ok_or(EntDbError::Passkey(PasskeyError::RegisterFinish))
    }

    /// Passkeys d'un compte (métadonnées, jamais la matière cryptographique).
    pub async fn list_passkeys_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<PasskeyRow>, EntDbError> {
        if !self.auth.is_member(etablissement_id, user_id).await? {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.passkeys.list_rows(user_id).await?)
    }

    /// Plafond de passkeys par compte.
    pub const PASSKEYS_MAX: i64 = 10;

    async fn verifier_plafond_passkeys(&self, user_id: Uuid) -> Result<(), EntDbError> {
        if self.passkeys.count_for_user(user_id).await? >= Self::PASSKEYS_MAX {
            return Err(EntDbError::PasskeyPlafond(Self::PASSKEYS_MAX));
        }
        Ok(())
    }

    /// Re-vérifie le mot de passe actuel d'un utilisateur déjà authentifié
    /// (action sensible). **Ne touche jamais au compteur de connexion** : un
    /// mauvais mot de passe n'incrémente que le compteur dédié de
    /// ré-authentification (`reauth:<user>`, 5 échecs / 15 min par défaut →
    /// `TooManyAttempts`/429 sur ces seules routes). Une session volée ne
    /// permet donc ni la force brute ni le verrouillage du login du propriétaire.
    pub async fn verifier_mot_de_passe_actuel(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        password: &str,
    ) -> Result<(), EntDbError> {
        if password.is_empty() {
            return Err(EntDbError::MotDePasseActuelInvalide);
        }
        if !self.auth.is_member(etablissement_id, user_id).await? {
            return Err(EntDbError::Forbidden);
        }
        self.refuser_pendant_un_secours(etablissement_id, user_id)
            .await?;
        // Lot A9 : une passkey vérifiée à l'instant vaut le mot de passe (preuve à usage unique).
        if let Some(valable) = self
            .preuve_passkey(etablissement_id, user_id, password)
            .await?
        {
            return if valable {
                Ok(())
            } else {
                Err(EntDbError::MotDePasseActuelInvalide)
            };
        }
        if self.auth.verify_current_password(user_id, password).await? {
            Ok(())
        } else {
            Err(EntDbError::MotDePasseActuelInvalide)
        }
    }

    /// Enrôlement passkey (point d'entrée HTTP) : exige le mot de passe actuel,
    /// puis révoque les **autres** sessions du compte (la session courante est
    /// conservée).
    ///
    /// Session « enrôlement » (obligation D-009) : elle vient d'être ouverte par
    /// une authentification complète (mot de passe ou SSO) et ne sert qu'à cela ;
    /// le mot de passe actuel n'est alors pas redemandé (compte SSO sans mot de
    /// passe). La session est ensuite élevée en session complète.
    #[allow(clippy::too_many_arguments)]
    pub async fn passkey_register_finish_session(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        keep_session_id: Uuid,
        portee: PorteeSession,
        assurance: AssuranceSession,
        current_password: &str,
        token: &str,
        credential: &RegisterPublicKeyCredential,
        name: Option<String>,
    ) -> Result<PasskeyRow, EntDbError> {
        // Revue socle 1 (E2) : seul un compte entré par SSO (souvent sans mot de
        // passe) enrôle sans le redemander. Après une connexion par mot de passe,
        // on le redemande : un jeton d'enrôlement volé ne suffit pas à poser une
        // passkey de l'attaquant.
        //
        // Audit Fable 1, S-01 : la passkey vaut pour la personne entière (D-013) ;
        // un fournisseur SSO, lui, ne fait foi que pour son établissement. Sans mot
        // de passe, l'enrôlement n'est permis que si l'identité n'appartient qu'à
        // cet établissement ; sinon le mot de passe actuel est exigé (la personne
        // en choisit un par « mot de passe oublié » si besoin).
        if portee == PorteeSession::Enrolement
            && assurance == AssuranceSession::Sso
            && current_password.is_empty()
        {
            if !self.auth.is_member(etablissement_id, user_id).await? {
                return Err(EntDbError::Forbidden);
            }
            if !self
                .identite_propre_a_l_etablissement(etablissement_id, user_id)
                .await?
            {
                return Err(EntDbError::MotDePasseActuelInvalide);
            }
        } else {
            self.verifier_mot_de_passe_actuel(etablissement_id, user_id, current_password)
                .await?;
        }
        let row = self
            .passkey_register_finish_for_actor(etablissement_id, user_id, token, credential, name)
            .await?;
        if portee == PorteeSession::Enrolement {
            self.auth
                .completer_session_apres_enrolement(keep_session_id)
                .await?;
        }
        let _ = self
            .auth
            .revoke_other_sessions_for_user(user_id, Some(keep_session_id))
            .await?;
        Ok(row)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn passkey_register_finish_verified(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        keep_session_id: Uuid,
        current_password: &str,
        token: &str,
        credential: &RegisterPublicKeyCredential,
        name: Option<String>,
    ) -> Result<PasskeyRow, EntDbError> {
        self.verifier_mot_de_passe_actuel(etablissement_id, user_id, current_password)
            .await?;
        let row = self
            .passkey_register_finish_for_actor(etablissement_id, user_id, token, credential, name)
            .await?;
        let _ = self
            .auth
            .revoke_other_sessions_for_user(user_id, Some(keep_session_id))
            .await?;
        Ok(row)
    }

    /// Retire une passkey du compte connecté (peut désactiver son 2ᵉ facteur).
    /// Exige le mot de passe actuel ; révoque ensuite les autres sessions.
    pub async fn delete_passkey_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        keep_session_id: Uuid,
        current_password: &str,
        passkey_id: Uuid,
    ) -> Result<bool, EntDbError> {
        self.verifier_mot_de_passe_actuel(etablissement_id, user_id, current_password)
            .await?;
        let removed = self.passkeys.delete_credential(user_id, passkey_id).await?;
        if removed {
            let _ = self
                .auth
                .revoke_other_sessions_for_user(user_id, Some(keep_session_id))
                .await?;
            let email = self
                .auth
                .resolve_user_email(user_id)
                .await
                .unwrap_or_default();
            self.audit_acces(
                etablissement_id,
                Some(user_id),
                &email,
                "",
                "passkey_suppression",
                "Suppression d'une passkey",
            )
            .await;
        }
        Ok(removed)
    }

    /// Démarre une connexion **sans mot de passe** par passkey à partir de
    /// l'e-mail. `None` si l'utilisateur n'existe pas, n'appartient pas à
    /// l'établissement ou n'a aucune passkey : la réponse HTTP reste générique
    /// pour ne pas révéler l'existence d'un compte.
    pub async fn passkey_login_start(
        &self,
        etablissement_id: Uuid,
        email: &str,
    ) -> Result<Option<(String, serde_json::Value, DateTime<Utc>)>, EntDbError> {
        self.passkey_login_start_client(etablissement_id, email, ClientSession::Web)
            .await
    }

    /// Variante avec type de client (web / mobile, D-011).
    pub async fn passkey_login_start_client(
        &self,
        etablissement_id: Uuid,
        email: &str,
        client: ClientSession,
    ) -> Result<Option<(String, serde_json::Value, DateTime<Utc>)>, EntDbError> {
        let Some(user_id) = self.auth.find_user_id_by_email(email).await? else {
            return Ok(None);
        };
        if !self.auth.is_member(etablissement_id, user_id).await? {
            return Ok(None);
        }
        let passkeys = self.passkeys.list_passkeys(user_id).await?;
        if passkeys.is_empty() {
            return Ok(None);
        }
        let (token, options, expires_at) = self
            .open_authentication_challenge(etablissement_id, user_id, &passkeys, client)
            .await?;
        Ok(Some((token, options, expires_at)))
    }

    /// Challenge **factice** de même forme qu'un vrai (jeton opaque, options
    /// WebAuthn, expiration) pour répondre à `passkey_login_start` quand le
    /// compte n'existe pas, n'est pas membre ou n'a pas de passkey : la réponse
    /// HTTP est ainsi indiscernable (anti-énumération). Rien n'est persisté : le
    /// jeton renvoyé est refusé comme n'importe quel jeton inconnu à l'étape
    /// `finish`.
    pub fn passkey_challenge_factice(
        &self,
        email: &str,
    ) -> (String, serde_json::Value, DateTime<Utc>) {
        fn b64url(octets: &[u8]) -> String {
            const A: &[u8; 64] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
            let mut s = String::with_capacity(octets.len() * 4 / 3 + 2);
            for bloc in octets.chunks(3) {
                let n = bloc
                    .iter()
                    .enumerate()
                    .fold(0u32, |a, (i, b)| a | (u32::from(*b) << (16 - 8 * i)));
                for i in 0..=bloc.len() {
                    s.push(A[((n >> (18 - 6 * i)) & 63) as usize] as char);
                }
            }
            s
        }
        fn aleatoire_32() -> [u8; 32] {
            let mut o = [0u8; 32];
            o[..16].copy_from_slice(Uuid::new_v4().as_bytes());
            o[16..].copy_from_slice(Uuid::new_v4().as_bytes());
            o
        }
        let (jeton, _) = generate_challenge_token();
        let (rp_id, _, _) = ent_auth::rp_config_from_env();
        // RF-07 : le nombre d'`allowCredentials` d'un vrai défi est le nombre de passkeys
        // du compte (stable). Le factice en annonce 1 à 3, fixé par l'adresse via un secret
        // de processus : stable d'un appel à l'autre, sans lien avec l'existence du compte.
        static SEL: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
        let sel = SEL.get_or_init(aleatoire_32);
        let empreinte = {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(sel);
            h.update(email.trim().to_ascii_lowercase().as_bytes());
            h.finalize()
        };
        let nb = match empreinte[0] {
            0..=203 => 1,
            204..=243 => 2,
            _ => 3,
        };
        let identifiants: Vec<serde_json::Value> = (0..nb)
            .map(|_| json!({ "type": "public-key", "id": b64url(&aleatoire_32()) }))
            .collect();
        let options = json!({
            "publicKey": {
                "challenge": b64url(&aleatoire_32()),
                "timeout": 300000,
                "rpId": rp_id,
                "allowCredentials": identifiants,
                // Revue finale socle 1 : même valeur que le vrai défi (webauthn-rs exige
                // la vérification de l'utilisateur) ; « preferred » trahissait le factice.
                "userVerification": "required",
            }
        });
        let expires_at = Utc::now() + chrono::Duration::minutes(passkey_challenge_minutes());
        (jeton, options, expires_at)
    }

    /// Finalise une connexion par passkey (2ᵉ facteur **ou** sans mot de passe) :
    /// vérifie l'assertion, met à jour le compteur d'usage, ouvre la session.
    pub async fn passkey_login_finish(
        &self,
        token: &str,
        credential: &PublicKeyCredential,
    ) -> Result<SessionInfo, EntDbError> {
        self.passkey_login_finish_avec(token, credential, None, None)
            .await
    }

    /// Même parcours, avec l'appareil et l'adresse qui ouvrent la session (« appareils connectés »).
    pub(crate) async fn passkey_login_finish_avec(
        &self,
        token: &str,
        credential: &PublicKeyCredential,
        appareil: Option<String>,
        ip: Option<String>,
    ) -> Result<SessionInfo, EntDbError> {
        let token_hash = hash_token(token);
        let challenge = self
            .passkeys
            .take_challenge(&token_hash, "authenticate")
            .await?
            .ok_or(EntDbError::Passkey(PasskeyError::AuthStart))?;
        let state: PasskeyAuthentication = serde_json::from_value(challenge.state.clone())
            .map_err(|_| EntDbError::Passkey(PasskeyError::BadState))?;
        let passkeys = self.passkeys.list_passkeys(challenge.user_id).await?;
        if passkeys.is_empty() {
            return Err(EntDbError::Passkey(PasskeyError::AuthFinish));
        }
        let engine = self.passkey_engine()?;
        let result = match engine.finish_authentication(credential, &state) {
            Ok(r) => r,
            Err(PasskeyError::PossibleCompromise) => {
                self.signaler_compteur_regresse(&challenge, "refusé par la vérification WebAuthn")
                    .await;
                return Err(EntDbError::Passkey(PasskeyError::PossibleCompromise));
            }
            Err(e) => return Err(e.into()),
        };
        // Compteur d'usage : mise à jour atomique (verrou de ligne) du seul
        // credential utilisé ; un compteur qui ne progresse pas est refusé.
        match self.passkeys.apply_authentication(&result).await? {
            CounterOutcome::Regressed { stored, received } => {
                self.signaler_compteur_regresse(
                    &challenge,
                    &format!("compteur reçu {received} ≤ compteur enregistré {stored}"),
                )
                .await;
                return Err(EntDbError::Passkey(PasskeyError::PossibleCompromise));
            }
            CounterOutcome::Unknown => {
                return Err(EntDbError::Passkey(PasskeyError::AuthFinish));
            }
            CounterOutcome::Updated | CounterOutcome::Unchanged => {}
        }
        let identity = self
            .auth
            .user_profile(challenge.user_id)
            .await?
            .ok_or(EntDbError::Passkey(PasskeyError::AuthFinish))?;
        let role = self
            .auth
            .role_in(challenge.etablissement_id, challenge.user_id)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        let session = self
            .auth
            .issue_session(
                challenge.user_id,
                challenge.etablissement_id,
                &identity.0,
                &role,
                &OptionsSession {
                    client: ClientSession::parse_client(Some(&challenge.client)),
                    assurance: AssuranceSession::Passkey,
                    portee: PorteeSession::Complete,
                    appareil,
                    ip,
                },
            )
            .await?;
        self.audit_acces(
            challenge.etablissement_id,
            Some(challenge.user_id),
            &identity.0,
            &role,
            "connexion_passkey",
            "Connexion par passkey",
        )
        .await;
        // D-018 : une connexion réussie par passkey pendant le délai de
        // sécurité annule toute récupération en cours.
        self.annuler_recuperation_passkey_si_active(
            challenge.user_id,
            &identity.0,
            "connexion_passkey",
        )
        .await;
        Ok(session)
    }

    /// Journalise (journal d'accès + traces) un compteur de signature régressé :
    /// la clé a peut-être été clonée. Aucun secret dans le message.
    async fn signaler_compteur_regresse(&self, challenge: &ChallengeRow, detail: &str) {
        tracing::warn!(
            user_id = %challenge.user_id,
            etablissement_id = %challenge.etablissement_id,
            detail,
            "passkey : compteur de signature régressé (clonage possible), connexion refusée"
        );
        let email = self
            .auth
            .user_profile(challenge.user_id)
            .await
            .ok()
            .flatten()
            .map(|p| p.0)
            .unwrap_or_default();
        let role = self
            .auth
            .role_in(challenge.etablissement_id, challenge.user_id)
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        self.audit_acces(
            challenge.etablissement_id,
            Some(challenge.user_id),
            &email,
            &role,
            "passkey_compteur_regresse",
            &format!("Connexion passkey refusée : {detail} (clonage possible)"),
        )
        .await;
    }

    /// Récupération après perte d'appareil : Direction / Admin retire toutes
    /// les passkeys d'un membre de **son** établissement. Même hiérarchie que
    /// la réinitialisation de mot de passe (pas soi-même ; la Direction ne
    /// touche ni un Admin ni une autre Direction). Le compte retombe en simple
    /// mot de passe, **toutes ses sessions sont révoquées**, puis la personne
    /// réenrôle une passkey. Le journal porte l'acteur réel et la cible.
    pub async fn reset_passkeys_admin_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        target_user_id: Uuid,
    ) -> Result<u64, EntDbError> {
        let target = self
            .cible_compte_autorisee(
                etablissement_id,
                actor_user_id,
                actor_role,
                target_user_id,
                OperationCompte::Identifiants,
            )
            .await?;
        let removed = self.passkeys.delete_all_for_user(target_user_id).await?;
        let sessions = self.auth.revoke_all_for_user(target_user_id).await?;
        self.auth.invalidate_pending_resets(target_user_id).await?;
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            actor_role,
            "passkey_reset_admin",
            "Réinitialisation des passkeys (récupération)",
            json!({
                "cible_user_id": target_user_id.to_string(),
                "cible_role": target.as_str(),
                "passkeys_retirees": removed,
                "sessions_revoquees": sessions,
            }),
        )
        .await;
        Ok(removed)
    }

    // ---- Récupération de passkey en libre-service (D-018) -------------------

    /// Journalise un événement de récupération **dans chaque établissement** de
    /// la personne. Le payload ne contient ni e-mail en clair (empreinte) ni
    /// aucune information sur les autres établissements (D-013).
    async fn audit_recuperation_passkey(
        &self,
        user_id: Uuid,
        email: &str,
        action: &str,
        libelle: &str,
        extra: serde_json::Value,
    ) {
        for (etab, role) in self
            .auth
            .list_memberships_for_user(user_id)
            .await
            .unwrap_or_default()
        {
            let mut payload = json!({ "empreinte": empreinte_email(email) });
            if let (Some(o), Some(e)) = (payload.as_object_mut(), extra.as_object()) {
                for (k, v) in e {
                    o.insert(k.clone(), v.clone());
                }
            }
            self.audit_compte(etab, user_id, &role, action, libelle, payload)
                .await;
        }
    }

    /// Annule une éventuelle récupération active (connexion par passkey réussie).
    /// Best-effort : n'échoue jamais la connexion.
    async fn annuler_recuperation_passkey_si_active(
        &self,
        user_id: Uuid,
        email: &str,
        motif: &str,
    ) {
        match self.recup.annuler_pour_user(user_id).await {
            Ok(n) if n > 0 => {
                self.audit_recuperation_passkey(
                    user_id,
                    email,
                    "passkey_recuperation_annulee",
                    "Récupération de passkey annulée",
                    json!({ "motif": motif }),
                )
                .await;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("annulation de récupération de passkey : {e}"),
        }
    }

    /// Étape 1 — demande publique. Crée une demande et envoie le lien de
    /// confirmation **seulement si** le compte existe, appartient à
    /// l'établissement et a au moins une passkey. Renvoie `true` si un e-mail
    /// a été envoyé (tests) ; l'appelant HTTP répond 202 quoi qu'il arrive.
    pub async fn demander_recuperation_passkey(
        &self,
        email: &str,
        etablissement_id: Uuid,
        public_base_url: &str,
    ) -> Result<bool, EntDbError> {
        let Ok(Some(user_id)) = self.auth.find_user_id_by_email(email).await else {
            return Ok(false);
        };
        if !self
            .auth
            .is_member(etablissement_id, user_id)
            .await
            .unwrap_or(false)
            || self.passkeys.count_for_user(user_id).await? == 0
            || self.email_change.est_gele(user_id).await?
        {
            return Ok(false);
        }
        if public_base_url.trim().is_empty() || !self.mailer.is_ready() {
            tracing::warn!("récupération de passkey : messagerie ou URL publique absente");
            return Ok(false);
        }
        let (raw, hashed) = generate_reset_token();
        let Some(id) = self.recup.creer(user_id, etablissement_id, &hashed).await? else {
            return Ok(false); // déjà une récupération en attente : on ne l'écrase pas
        };
        let to = self.auth.resolve_user_email(user_id).await?;
        let lien = format!(
            "{}/recuperation-passkey/confirmer?token={raw}",
            public_base_url.trim_end_matches('/')
        );
        let envoi = self
            .mailer
            .send(OutgoingMail {
                to,
                subject: "Récupération de votre passkey ENT".into(),
                body_text: format!(
                    "Bonjour,\n\nVous avez demandé à récupérer l'accès à votre compte après la perte de votre passkey. \
Pour confirmer (lien valable {} minutes), ouvrez :\n{lien}\n\n\
Un délai de sécurité de {} h s'appliquera ensuite avant tout changement : vous pourrez annuler pendant ce délai.\n\n\
Si vous n'êtes pas à l'origine de cette demande, ignorez ce message : rien ne sera modifié.\n",
                    crate::recuperation_repo::CONFIRMATION_TTL_MINUTES,
                    crate::recuperation_repo::delai_securite_heures(),
                ),
                attachments: vec![],
            })
            .await;
        match envoi {
            Ok(r) if self.envoi_reussi(&r) => Ok(true),
            _ => {
                let _ = self.recup.abandonner(id).await;
                tracing::warn!("récupération de passkey : lien non envoyé");
                Ok(false)
            }
        }
    }

    /// Étape 2 — confirmation par le lien : démarre le délai de sécurité,
    /// envoie à la personne l'alerte (lien d'annulation + lien de finalisation)
    /// et journalise dans chaque établissement. Renvoie la fin du délai.
    pub async fn confirmer_recuperation_passkey(
        &self,
        token: &str,
        public_base_url: &str,
    ) -> Result<DateTime<Utc>, EntDbError> {
        self.demarrer_recuperation_passkey(
            token,
            public_base_url,
            crate::recuperation_repo::delai_securite_heures(),
        )
        .await
    }

    /// Démarre le délai (libre-service, ou demande de la direction : lot A8) et envoie les deux liens à la personne.
    pub(crate) async fn demarrer_recuperation_passkey(
        &self,
        token: &str,
        public_base_url: &str,
        delai: i64,
    ) -> Result<DateTime<Utc>, EntDbError> {
        if public_base_url.trim().is_empty() || !self.mailer.is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let (annul_raw, annul_hash) = generate_reset_token();
        let (final_raw, final_hash) = generate_reset_token();
        let demande = self
            .recup
            .confirmer(&hash_token(token.trim()), &annul_hash, &final_hash, delai)
            .await?
            .ok_or(EntDbError::RecuperationLienInvalide)?;
        let to = self.auth.resolve_user_email(demande.user_id).await?;
        let base = public_base_url.trim_end_matches('/');
        let quand = demande.effective_at.format("%d/%m/%Y à %H:%M UTC");
        let envoi = self
            .mailer
            .send(OutgoingMail {
                to: to.clone(),
                subject: "Récupération de passkey en cours — annulez si ce n'est pas vous".into(),
                body_text: format!(
                    "Bonjour,\n\nUne récupération de votre passkey est en cours. Ce n'est pas vous ? \
Annulez-la immédiatement :\n{base}/recuperation-passkey/annuler?token={annul_raw}\n\n\
Si c'est bien vous : à partir du {quand}, ouvrez ce lien pour supprimer vos passkeys et vous reconnecter \
par mot de passe (toutes vos sessions seront fermées ; si vous n'avez pas de mot de passe connu, utilisez \
« mot de passe oublié » ensuite) :\n{base}/recuperation-passkey/finaliser?token={final_raw}\n\n\
Ce dernier lien reste valable {} h après cette date. Une connexion réussie par passkey annule aussi la récupération.\n",
                    crate::recuperation_repo::FINALISATION_FENETRE_HEURES,
                ),
                attachments: vec![],
            })
            .await;
        if !matches!(&envoi, Ok(r) if self.envoi_reussi(r)) {
            let _ = self.recup.abandonner(demande.id).await;
            return Err(EntDbError::EnvoiImpossible);
        }
        self.audit_recuperation_passkey(
            demande.user_id,
            &to,
            "passkey_recuperation_en_attente",
            "Récupération de passkey demandée (délai de sécurité en cours)",
            json!({ "demande_id": demande.id.to_string(), "effective_at": demande.effective_at.to_rfc3339() }),
        )
        .await;
        Ok(demande.effective_at)
    }

    /// Annulation par le lien d'annulation (jeton distinct, usage unique).
    pub async fn annuler_recuperation_passkey(&self, token: &str) -> Result<(), EntDbError> {
        let user_id = self
            .recup
            .annuler_par_jeton(&hash_token(token.trim()))
            .await?
            .ok_or(EntDbError::RecuperationLienInvalide)?;
        let email = self
            .auth
            .resolve_user_email(user_id)
            .await
            .unwrap_or_default();
        self.audit_recuperation_passkey(
            user_id,
            &email,
            "passkey_recuperation_annulee",
            "Récupération de passkey annulée",
            json!({ "motif": "lien_annulation" }),
        )
        .await;
        Ok(())
    }

    /// Étape finale (vérifiée paresseusement) : si le délai est écoulé, supprime
    /// les passkeys de la personne et révoque toutes ses sessions. Avant la fin
    /// du délai : `RecuperationDelaiEnCours` (le jeton n'est pas consommé).
    pub async fn finaliser_recuperation_passkey(&self, token: &str) -> Result<(), EntDbError> {
        match self.recup.finaliser(&hash_token(token.trim())).await? {
            crate::recuperation_repo::Finalisation::Invalide => {
                Err(EntDbError::RecuperationLienInvalide)
            }
            crate::recuperation_repo::Finalisation::DelaiEnCours(t) => {
                Err(EntDbError::RecuperationDelaiEnCours(t))
            }
            crate::recuperation_repo::Finalisation::Terminee {
                user_id,
                passkeys,
                sessions,
            } => {
                let email = self
                    .auth
                    .resolve_user_email(user_id)
                    .await
                    .unwrap_or_default();
                self.audit_recuperation_passkey(
                    user_id,
                    &email,
                    "passkey_recuperation_finalisee",
                    "Passkeys supprimées par récupération en libre-service",
                    json!({ "passkeys_retirees": passkeys, "sessions_revoquees": sessions }),
                )
                .await;
                Ok(())
            }
        }
    }

    /// Purge les demandes de récupération closes/périmées (maintenance boot).
    pub async fn purger_recuperations_passkey(&self) -> Result<u64, EntDbError> {
        Ok(self.recup.purger().await?)
    }

    /// Autorise (ou refuse) la gestion des identifiants d'un compte par un
    /// tiers et renvoie le rôle de la cible dans l'établissement de l'acteur.
    ///
    /// L'identité (e-mail, mot de passe, passkeys) est **globale** : si la
    /// cible a une appartenance dans un autre établissement (tout rôle),
    /// l'acteur n'a aucun droit dessus (cloisonnement) → refus.
    pub(crate) async fn cible_compte_autorisee(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        target_user_id: Uuid,
        op: OperationCompte,
    ) -> Result<Role, EntDbError> {
        let actor = Role::parse(actor_role).ok_or(EntDbError::Forbidden)?;
        let permis_acteur = match op {
            OperationCompte::Email => {
                matches!(actor, Role::Admin | Role::Direction | Role::Administratif)
            }
            // Socle 6 : l'ancien contrôle de profil (Admin, Direction) est l'action
            // `personnels.acces.gerer` (même modèle par défaut) ; la hiérarchie ci-dessous reste.
            OperationCompte::Identifiants | OperationCompte::Acces => {
                self.a_action_etablissement(
                    etablissement_id,
                    actor_user_id,
                    actor_role,
                    Action::PersonnelsAccesGerer,
                )
                .await?
            }
        };
        if !permis_acteur {
            return Err(EntDbError::Forbidden);
        }
        if op != OperationCompte::Email && target_user_id == actor_user_id {
            return Err(EntDbError::Forbidden);
        }
        let memberships = self.auth.list_memberships_for_user(target_user_id).await?;
        // 403 uniforme (jamais de 404 : on ne révèle pas l'appartenance).
        let Some(role_ici) = memberships
            .iter()
            .find(|(etab, _)| *etab == etablissement_id)
            .map(|(_, r)| r.clone())
        else {
            return Err(EntDbError::Forbidden);
        };
        let target = Role::parse(&role_ici).ok_or(EntDbError::Forbidden)?;
        // Identité globale : dès que la cible appartient à un AUTRE
        // établissement (quel que soit son rôle), aucun tiers n'a de droit
        // dessus ; seul le propriétaire agit sur son compte.
        // Exception : l'état d'un accès ne concerne que SON établissement (fermer l'accès ici ne
        // touche ni l'identité ni les autres établissements de la personne), et seulement un
        // personnel (les familles et les élèves relèvent des socles 3 et 4).
        if op == OperationCompte::Acces {
            if !target.is_staff() {
                return Err(EntDbError::Forbidden);
            }
        } else if memberships
            .iter()
            .any(|(etab, _)| *etab != etablissement_id)
        {
            return Err(EntDbError::Forbidden);
        }
        let ok = match (op, actor) {
            // RF-01 : jamais d'un pair ; un niveau strictement inférieur seulement.
            // L'Administratif ne touche qu'aux comptes famille / élève (aucun compte de
            // personnel : c'est la voie de prise de compte décrite par la revue).
            (OperationCompte::Email, Role::Admin) => target != Role::Admin,
            (OperationCompte::Email, Role::Direction) => {
                !matches!(target, Role::Admin | Role::Direction)
            }
            (OperationCompte::Email, Role::Administratif) => {
                matches!(target, Role::Parent | Role::Eleve)
            }
            (_, Role::Admin) => true,
            // Tout autre détenteur de l'action (Direction, ou rôle paramétré) : jamais sur un pair
            // ni sur un niveau supérieur (anti-escalade).
            (OperationCompte::Identifiants | OperationCompte::Acces, _) => {
                !matches!(target, Role::Admin | Role::Direction)
            }
            _ => false,
        };
        if !ok {
            return Err(EntDbError::Forbidden);
        }
        Ok(target)
    }

    /// Journal d'une action de gestion de compte : **acteur réel**, jamais
    /// d'adresse en clair (le payload ne contient que des identifiants et des
    /// empreintes). Best-effort comme `audit_acces`.
    pub(crate) async fn audit_compte(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        action: &str,
        libelle: &str,
        mut payload: serde_json::Value,
    ) {
        if let Some(o) = payload.as_object_mut() {
            o.insert("role".into(), json!(actor_role));
        }
        if let Err(e) = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id,
                eleve_id: None,
                domaine: "auth".into(),
                action: action.into(),
                libelle: libelle.into(),
                payload,
                visible_famille: false,
                actor_user_id: Some(actor_user_id),
            })
            .await
        {
            tracing::error!(action, error = %e, "échec d'écriture du journal d'audit");
        }
    }

    // ---- SSO OIDC ----------------------------------------------------------

    /// `true` si l'identité n'a **aucune** appartenance hors de cet établissement
    /// (toutes les lignes, quel que soit leur état : une appartenance fermée ou
    /// suspendue ailleurs compte, par prudence) et en a une ici.
    pub(crate) async fn identite_propre_a_l_etablissement(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let appartenances = self.auth.list_memberships_for_user(user_id).await?;
        Ok(!appartenances.is_empty()
            && appartenances
                .iter()
                .all(|(etab, _)| *etab == etablissement_id))
    }

    /// Ce compte peut-il se lier (`liaison`) ou se connecter par un fournisseur externe de cet établissement ?
    ///
    /// La direction déclare elle-même le fournisseur, qui affirme ce qu'il veut. Un compte qui a une passkey peut
    /// l'utiliser : elle reste demandée après le fournisseur. Sans passkey, sont refusés : direction, administration,
    /// santé, psychologue et tout porteur d'un secret professionnel ; sauf réglage contraire de l'établissement, tout
    /// le personnel ; et, à la liaison, un compte qui existe aussi ailleurs.
    async fn sso_permis(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        liaison: bool,
    ) -> Result<bool, EntDbError> {
        if !self.auth.is_member(etablissement_id, user_id).await? {
            return Ok(false);
        }
        if self.passkeys.count_for_user(user_id).await? > 0 {
            return Ok(true);
        }
        let Some(r) = self
            .auth
            .role_in(etablissement_id, user_id)
            .await?
            .as_deref()
            .and_then(Role::parse)
        else {
            return Ok(false);
        };
        if matches!(
            r,
            Role::Admin | Role::Direction | Role::Psy | Role::Infirmerie
        ) || self
            .porte_un_secret_professionnel(etablissement_id, user_id)
            .await?
            || (liaison
                && !self
                    .identite_propre_a_l_etablissement(etablissement_id, user_id)
                    .await?)
        {
            return Ok(false);
        }
        Ok(!(r.is_staff()
            && self
                .sso_reglage_lu(etablissement_id)
                .await?
                .passkey_personnel))
    }

    /// Un rôle paramétrable en cours donne-t-il à ce compte un droit de santé, de psychologue ou de protection ?
    async fn porte_un_secret_professionnel(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<bool, EntDbError> {
        let actions: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT d.action FROM ent_role_attribution a
               JOIN ent_role_droit d ON d.etablissement_id = a.etablissement_id AND d.role_id = a.role_id
              WHERE a.etablissement_id = $1 AND a.user_id = $2 AND a.clos_le IS NULL",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await?;
        Ok(actions
            .iter()
            .filter_map(|a| Action::parse(a))
            .any(Action::est_secret_professionnel))
    }

    /// Transport SSO courant (HTTP en production, simulé dans les tests).
    fn oidc_transport(&self) -> Arc<dyn OidcTransport> {
        self.oidc_transport
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Remplace le transport SSO (tests / labo). Prend `&self` : le PgEnt est
    /// partagé derrière un `Arc` par l'API.
    pub fn set_oidc_transport(&self, transport: Arc<dyn OidcTransport>) {
        *self
            .oidc_transport
            .write()
            .unwrap_or_else(|e| e.into_inner()) = transport;
    }

    /// Analyse antivirus d'un fichier d'échange avant de le lire (socle 7) : refusé s'il n'est pas déclaré sain.
    pub fn analyser_echange(&self, nom: &str, octets: &[u8]) -> Result<(), EntDbError> {
        if self.politique_fichiers().sain(nom, octets) {
            Ok(())
        } else {
            Err(EntDbError::SaisieInvalide(
                "fichier refusé par l'analyse antivirus, ou analyse indisponible : rien n'a été lu",
            ))
        }
    }

    /// Déclare (ou met à jour) un fournisseur SSO pour l'établissement.
    ///
    /// La configuration est **validée par découverte réelle** de l'IdP avant
    /// d'être enregistrée : issuer injoignable ou document incomplet → refus
    /// explicite, pas de fournisseur à moitié configuré. Réservé à
    /// Direction / Admin.
    pub async fn upsert_oidc_provider_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        params: OidcProviderParams,
    ) -> Result<OidcProviderRow, EntDbError> {
        let actor = Role::parse(actor_role).ok_or(EntDbError::Forbidden)?;
        if !matches!(actor, Role::Admin | Role::Direction) {
            return Err(EntDbError::Forbidden);
        }
        let slug = params.slug.trim().to_lowercase();
        if slug.is_empty()
            || params.libelle.trim().is_empty()
            || params.issuer.trim().is_empty()
            || params.client_id.trim().is_empty()
            || params.client_secret.is_empty()
        {
            return Err(EntDbError::Oidc(OidcError::Discovery(
                "slug, libellé, issuer, client_id et client_secret sont requis".into(),
            )));
        }
        // Le slug sert de segment d'adresse ; « Mon annuaire » donnerait un bouton de connexion inutilisable.
        if !slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(EntDbError::Oidc(OidcError::Discovery(
                "identifiant du fournisseur : lettres sans accent, chiffres et tirets".into(),
            )));
        }
        let issuer = params.issuer.trim().trim_end_matches('/').to_string();
        // Garde SSRF (A7) : https obligatoire hors labo/test, cibles internes refusées.
        // Le transport HTTP réel revalide chaque requête (DNS résolu, redirections).
        let policy = UrlPolicy::from_env();
        valider_url(&issuer, policy)?;
        let transport = self.oidc_transport();
        let discovery = discover(transport.as_ref(), &issuer).await?;
        for endpoint in [
            &discovery.authorization_endpoint,
            &discovery.token_endpoint,
            &discovery.jwks_uri,
        ] {
            valider_url(endpoint, policy)?;
        }
        let redirect_uri = params
            .redirect_uri
            .map(|r| r.trim().to_string())
            .filter(|r| !r.is_empty())
            .unwrap_or_else(oidc_default_redirect_uri);
        if policy.require_https && !redirect_uri.starts_with("https://") {
            return Err(EntDbError::Oidc(OidcError::Discovery(
                "redirect_uri : https obligatoire hors labo/test".into(),
            )));
        }
        let secret_chiffre = self
            .secrets()?
            .seal(&params.client_secret, OIDC_SECRET_AAD)?;
        let scopes = params
            .scopes
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "openid email profile".to_string());
        self.oidc
            .upsert_provider(OidcProviderUpsert {
                etablissement_id,
                slug: &slug,
                libelle: params.libelle.trim(),
                issuer: &discovery.issuer,
                client_id: params.client_id.trim(),
                client_secret: &secret_chiffre,
                scopes: &scopes,
                redirect_uri: &redirect_uri,
                authorization_endpoint: &discovery.authorization_endpoint,
                token_endpoint: &discovery.token_endpoint,
                jwks_uri: &discovery.jwks_uri,
            })
            .await?;
        self.audit_acces(
            etablissement_id,
            Some(actor_user_id),
            "",
            actor_role,
            "oidc_provider_config",
            &format!("Configuration SSO « {slug} » ({issuer})"),
        )
        .await;
        self.oidc
            .get_provider(etablissement_id, &slug)
            .await?
            .ok_or(EntDbError::OidcProviderInconnu)
    }

    /// Fournisseurs configurés (staff — la direction voit client_id et issuer).
    pub async fn list_oidc_providers_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_role: &str,
    ) -> Result<Vec<OidcProviderRow>, EntDbError> {
        let actor = Role::parse(actor_role).ok_or(EntDbError::Forbidden)?;
        if !actor.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.oidc.list_providers(etablissement_id).await?)
    }

    /// Fournisseurs actifs exposés à la page de connexion (aucune donnée
    /// sensible : slug + libellé seulement).
    pub async fn list_oidc_providers_public(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<OidcProviderPublic>, EntDbError> {
        if !self.sso_reglage_lu(etablissement_id).await?.actif {
            return Ok(Vec::new());
        }
        Ok(self.oidc.list_public(etablissement_id).await?)
    }

    pub async fn delete_oidc_provider_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_role: &str,
        slug: &str,
    ) -> Result<bool, EntDbError> {
        let actor = Role::parse(actor_role).ok_or(EntDbError::Forbidden)?;
        if !matches!(actor, Role::Admin | Role::Direction) {
            return Err(EntDbError::Forbidden);
        }
        let removed = self
            .oidc
            .delete_provider(etablissement_id, &slug.trim().to_lowercase())
            .await?;
        if removed {
            self.audit_acces(
                etablissement_id,
                None,
                "",
                actor_role,
                "oidc_provider_suppression",
                &format!("Suppression du fournisseur SSO « {slug} »"),
            )
            .await;
        }
        Ok(removed)
    }

    /// Secret client en clair (mémoire seulement). Un secret hérité en clair est lu
    /// tel quel puis rechiffré aussitôt (au mieux : l'échec n'empêche pas la connexion).
    async fn oidc_secret_clair(&self, provider: &OidcProviderRow) -> Result<String, EntDbError> {
        let secrets = self.secrets()?;
        let clair = secrets.open(&provider.client_secret, OIDC_SECRET_AAD)?;
        if !ent_auth::is_sealed(&provider.client_secret) {
            if let Ok(sealed) = secrets.seal(&clair, OIDC_SECRET_AAD) {
                if self
                    .oidc
                    .set_client_secret_raw(provider.id, &sealed)
                    .await
                    .is_ok()
                {
                    tracing::info!(provider = %provider.slug, "secret client OIDC hérité rechiffré");
                }
            }
        }
        Ok(clair)
    }

    /// D3 : rechiffre toutes les valeurs encore en clair des champs sensibles
    /// (IBAN/BIC/titulaire, fiche santé, dossier psy) — idempotent, reprenable.
    /// Appelé au démarrage ; relançable à la main (voir `docs/ent-rust-prod-runbook.md`).
    pub async fn rechiffrer_champs_sensibles(
        &self,
    ) -> Result<crate::champs_chiffres::RapportRechiffrement, EntDbError> {
        // Fail-closed : sans clé valide, aucune opération.
        self.secrets()?;
        Ok(crate::champs_chiffres::rechiffrer_champs_sensibles(
            &self.pool,
            &crate::champs_chiffres::ChampsSensibles::depuis_env(),
        )
        .await?)
    }

    /// Rechiffre tous les secrets clients OIDC encore en clair (appel au démarrage).
    /// Renvoie le nombre de secrets rechiffrés.
    pub async fn rechiffrer_secrets_oidc(&self) -> Result<u64, EntDbError> {
        let secrets = self.secrets()?;
        let mut n = 0;
        for (id, stored) in self.oidc.list_plaintext_secret_ids().await? {
            let sealed = secrets.seal(&stored, OIDC_SECRET_AAD)?;
            self.oidc.set_client_secret_raw(id, &sealed).await?;
            n += 1;
        }
        Ok(n)
    }

    async fn sso_reglage_lu(&self, etab: Uuid) -> Result<SsoReglage, EntDbError> {
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etab).await?;
        let r: Option<(bool, bool)> = sqlx::query_as(
            "SELECT actif, passkey_personnel FROM ent_sso_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await?;
        let (actif, passkey_personnel) = r.unwrap_or((false, true));
        Ok(SsoReglage {
            actif,
            passkey_personnel,
        })
    }

    pub async fn sso_reglage_a(
        &self,
        etab: Uuid,
        actor_role: &str,
    ) -> Result<SsoReglage, EntDbError> {
        if !matches!(Role::parse(actor_role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        self.sso_reglage_lu(etab).await
    }

    pub async fn sso_reglage_definir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        actor_role: &str,
        reglage: SsoReglage,
    ) -> Result<SsoReglage, EntDbError> {
        if !matches!(Role::parse(actor_role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_sso_reglage (etablissement_id, actif, passkey_personnel, modifie_par) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id) DO UPDATE SET actif = excluded.actif, \
             passkey_personnel = excluded.passkey_personnel, modifie_par = excluded.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(reglage.actif)
        .bind(reglage.passkey_personnel)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        self.audit_acces(
            etab,
            Some(actor),
            "",
            actor_role,
            "sso_reglage",
            &format!(
                "Connexion externe : active={}, passkey du personnel={}",
                reglage.actif, reglage.passkey_personnel
            ),
        )
        .await;
        Ok(reglage)
    }

    pub async fn sso_mes_liens_a(&self, etab: Uuid, user: Uuid) -> Result<Vec<String>, EntDbError> {
        Ok(self.oidc.liens_de(etab, user).await?)
    }

    pub async fn sso_delier_a(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        slug: &str,
    ) -> Result<bool, EntDbError> {
        let fait = self.oidc.delier(etab, user, slug).await?;
        if fait {
            self.audit_acces(
                etab,
                Some(user),
                "",
                role,
                "sso_deliaison",
                &format!("Compte externe « {slug} » délié par son titulaire"),
            )
            .await;
        }
        Ok(fait)
    }

    /// Démarre un parcours SSO : renvoie l'URL d'autorisation de l'IdP (le
    /// `state` OIDC est notre jeton opaque, consommé au retour).
    ///
    /// Aucune écriture de session ici : l'utilisateur n'est pas encore
    /// authentifié. Renvoie `(url, secret_de_liaison)` : l'appelant HTTP pose le
    /// secret dans un cookie `__Host-` court ; seul son hash est stocké avec le
    /// `state`, et `oidc_complete` l'exige (anti login-CSRF).
    pub async fn oidc_start(
        &self,
        etablissement_id: Uuid,
        slug: &str,
    ) -> Result<(String, String), EntDbError> {
        self.oidc_ouvrir_parcours(etablissement_id, slug, None)
            .await
    }

    /// La personne connectée ouvre un parcours pour lier son compte au compte externe.
    pub async fn oidc_lier_start(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        slug: &str,
    ) -> Result<(String, String), EntDbError> {
        if !self.sso_permis(etablissement_id, user_id, true).await? {
            return Err(EntDbError::Forbidden);
        }
        self.oidc_ouvrir_parcours(etablissement_id, slug, Some(user_id))
            .await
    }

    async fn oidc_ouvrir_parcours(
        &self,
        etablissement_id: Uuid,
        slug: &str,
        lier_user_id: Option<Uuid>,
    ) -> Result<(String, String), EntDbError> {
        if !self.sso_reglage_lu(etablissement_id).await?.actif {
            return Err(EntDbError::OidcProviderInconnu);
        }
        let provider = self
            .oidc
            .get_provider(etablissement_id, &slug.trim().to_lowercase())
            .await?
            .filter(|p| p.actif)
            .ok_or(EntDbError::OidcProviderInconnu)?;

        let discovery = OidcDiscovery {
            issuer: provider.issuer.clone(),
            authorization_endpoint: provider.authorization_endpoint.clone(),
            token_endpoint: provider.token_endpoint.clone(),
            jwks_uri: provider.jwks_uri.clone(),
            id_token_signing_alg_values_supported: vec!["RS256".to_string()],
        };
        let config = OidcProviderConfig {
            issuer: provider.issuer.clone(),
            client_id: provider.client_id.clone(),
            // Inutile pour l'URL d'autorisation : jamais déchiffré au `start`.
            client_secret: String::new(),
            scopes: provider
                .scopes
                .split_whitespace()
                .map(str::to_string)
                .collect(),
            redirect_uri: provider.redirect_uri.clone(),
        };

        // Le préfixe dit à la page de retour quoi appeler ; le serveur, lui, ne se fie qu'à la base.
        let state_token = match lier_user_id {
            Some(_) => format!("lier.{}", random_token()),
            None => random_token(),
        };
        let binding_secret = random_token();
        let (code_verifier, code_challenge) = generate_pkce();
        let nonce = random_token();
        let url =
            build_authorization_url(&discovery, &config, &state_token, &nonce, &code_challenge);

        let expires_at = Utc::now() + chrono::Duration::minutes(oidc_state_minutes());
        self.oidc.prune_expired_states().await?;
        self.oidc
            .insert_state(OidcStateInsert {
                token_hash: &hash_token(&state_token),
                provider_id: provider.id,
                etablissement_id,
                code_verifier: &code_verifier,
                nonce: &nonce,
                redirect_uri: &provider.redirect_uri,
                binding_hash: &hash_token(&binding_secret),
                expires_at,
                lier_user_id,
            })
            .await?;
        Ok((url, binding_secret))
    }

    /// Termine une liaison : la personne toujours connectée doit être celle qui l'a lancée.
    pub async fn oidc_lier_terminer(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        code: &str,
        state_token: &str,
        browser_binding: &str,
    ) -> Result<(), EntDbError> {
        let (state, provider, subject) = self
            .oidc_verifier_retour(code, state_token, browser_binding, Some(user_id))
            .await?;
        if state.etablissement_id != etablissement_id
            || !self.sso_permis(etablissement_id, user_id, true).await?
        {
            return Err(EntDbError::Forbidden);
        }
        // Un rattachement suspendu ne se contourne pas en liant un autre compte du même fournisseur.
        if self.oidc.est_suspendu(provider.id, user_id).await? {
            return Err(EntDbError::Forbidden);
        }
        if !self
            .oidc
            .link_identity(provider.id, &subject, user_id)
            .await?
        {
            return Err(EntDbError::OidcCompteInconnu);
        }
        self.audit_acces(
            etablissement_id,
            Some(user_id),
            "",
            role,
            "sso_liaison",
            &format!("Compte externe « {} » lié par son titulaire", provider.slug),
        )
        .await;
        Ok(())
    }

    /// Consomme le `state`, contrôle la liaison au navigateur et vérifie le jeton du fournisseur.
    async fn oidc_verifier_retour(
        &self,
        code: &str,
        state_token: &str,
        browser_binding: &str,
        lieur: Option<Uuid>,
    ) -> Result<(crate::oidc_repo::OidcStateRow, OidcProviderRow, String), EntDbError> {
        // Le state est consommé d'abord (usage unique, même en cas de refus ensuite).
        let state = self
            .oidc
            .take_state(&hash_token(state_token))
            .await?
            .ok_or(EntDbError::OidcStateInvalide)?;
        // Liaison au navigateur qui a démarré le parcours (cookie `__Host-`) : un
        // `code` + `state` rejoués depuis un autre navigateur sont refusés avant
        // tout échange réseau. Comparaison en temps constant.
        let lie = match (state.binding_hash.as_deref(), browser_binding.trim()) {
            (Some(attendu), fourni) if !fourni.is_empty() => {
                ent_auth::ct_eq(&hash_token(fourni), attendu)
            }
            _ => false,
        };
        if !lie {
            tracing::warn!("SSO : retour refusé, state non lié à ce navigateur");
            return Err(EntDbError::OidcStateInvalide);
        }
        // Un parcours de liaison ne connecte personne, et un parcours de connexion ne lie rien.
        if state.lier_user_id != lieur || !self.sso_reglage_lu(state.etablissement_id).await?.actif
        {
            return Err(EntDbError::OidcStateInvalide);
        }
        let provider = self
            .oidc
            .get_provider_by_id(state.provider_id)
            .await?
            .ok_or(EntDbError::OidcProviderInconnu)?;

        let discovery = OidcDiscovery {
            issuer: provider.issuer.clone(),
            authorization_endpoint: provider.authorization_endpoint.clone(),
            token_endpoint: provider.token_endpoint.clone(),
            jwks_uri: provider.jwks_uri.clone(),
            id_token_signing_alg_values_supported: vec!["RS256".to_string()],
        };
        let config = OidcProviderConfig {
            issuer: provider.issuer.clone(),
            client_id: provider.client_id.clone(),
            client_secret: self.oidc_secret_clair(&provider).await?,
            scopes: provider
                .scopes
                .split_whitespace()
                .map(str::to_string)
                .collect(),
            redirect_uri: state.redirect_uri.clone(),
        };
        let echange = exchange_authorization_code(
            self.oidc_transport().as_ref(),
            &discovery,
            &config,
            code,
            &state.code_verifier,
            &state.nonce,
            Utc::now().timestamp(),
        )
        .await;
        let identity = match echange {
            Ok(i) => i,
            Err(e) => {
                self.sso_noter_refus(
                    state.etablissement_id,
                    &provider.slug,
                    "reponse_invalide",
                    lieur,
                )
                .await;
                return Err(e.into());
            }
        };

        Ok((state, provider, identity.subject))
    }

    /// Termine une connexion externe : vérifie l'`id_token` puis retrouve le compte que la personne a lié elle-même.
    /// Aucune création de compte, et **aucun rattachement sur l'adresse électronique**.
    ///
    /// Le SSO ne contourne pas un 2ᵉ facteur : si le compte a ≥ 1 passkey, une assertion est exigée après le
    /// fournisseur (`PasskeyRequired`).
    pub async fn oidc_complete(
        &self,
        code: &str,
        state_token: &str,
        browser_binding: &str,
    ) -> Result<LoginOutcome, EntDbError> {
        let (state, provider, subject) = self
            .oidc_verifier_retour(code, state_token, browser_binding, None)
            .await?;
        let Some(user_id) = self.oidc.find_identity(provider.id, &subject).await? else {
            self.sso_noter_refus(state.etablissement_id, &provider.slug, "inconnu", None)
                .await;
            return Err(EntDbError::OidcCompteInconnu);
        };
        if self.oidc.est_suspendu(provider.id, user_id).await? {
            self.sso_noter_refus(
                state.etablissement_id,
                &provider.slug,
                "suspendu",
                Some(user_id),
            )
            .await;
            return Err(EntDbError::OidcCompteInconnu);
        }
        // Les droits ont pu changer depuis la liaison : on les relit. Même réponse que « compte inconnu » (pas
        // d'oracle d'appartenance entre établissements, C1/D-013).
        if !self
            .sso_permis(state.etablissement_id, user_id, false)
            .await?
        {
            self.sso_noter_refus(
                state.etablissement_id,
                &provider.slug,
                "non_permis",
                Some(user_id),
            )
            .await;
            return Err(EntDbError::OidcCompteInconnu);
        }
        let role = self
            .auth
            .role_in(state.etablissement_id, user_id)
            .await?
            .ok_or(EntDbError::OidcCompteInconnu)?;
        let email = self
            .auth
            .resolve_user_email(user_id)
            .await
            .unwrap_or_default();

        // Un 2ᵉ facteur déjà enrôlé reste obligatoire après le SSO : on ne
        // laisse pas un compte à passkey esquiver sa clé en passant par l'IdP.
        let passkeys = self.passkeys.list_passkeys(user_id).await?;
        if !passkeys.is_empty() {
            let (token, options, expires_at) = self
                .open_authentication_challenge(
                    state.etablissement_id,
                    user_id,
                    &passkeys,
                    ClientSession::Web,
                )
                .await?;
            self.audit_acces(
                state.etablissement_id,
                Some(user_id),
                &email,
                &role,
                "connexion_sso_2fa",
                &format!("SSO « {} » validé — passkey exigée", provider.slug),
            )
            .await;
            return Ok(LoginOutcome::PasskeyRequired {
                token,
                options,
                expires_at,
            });
        }

        let portee = if self
            .passkey_obligatoire_compte(state.etablissement_id, user_id, &role)
            .await?
        {
            PorteeSession::Enrolement
        } else {
            PorteeSession::Complete
        };
        let session = self
            .auth
            .issue_session(
                user_id,
                state.etablissement_id,
                &email,
                &role,
                &OptionsSession {
                    client: ClientSession::Web,
                    assurance: AssuranceSession::Sso,
                    portee,
                    appareil: None,
                    ip: None,
                },
            )
            .await?;
        self.audit_acces(
            state.etablissement_id,
            Some(user_id),
            &email,
            &role,
            "connexion_sso",
            &format!("Connexion SSO via « {} »", provider.slug),
        )
        .await;
        Ok(LoginOutcome::Session(session))
    }

    /// Provisionne un compte **personnel** (staff) dans l'établissement de la
    /// session. La création libre étant fermée en prod, c'est le chemin
    /// d'ouverture de comptes staff — réservé à Direction / Admin. Seul un
    /// Admin peut créer un Admin / une Direction.
    ///
    /// Socle 6, lot P0 : **plus de mot de passe temporaire**. Le compte est créé avec un secret
    /// aléatoire que personne ne connaît (ni renvoyé, ni journalisé), et la personne reçoit une
    /// invitation par e-mail : un lien à usage unique (7 jours) pour choisir son mot de passe, puis
    /// la politique « passkey obligatoire » (D-009) l'enrôle à la première connexion. Messagerie
    /// non prête ou URL publique absente → `EnvoiImpossible` **avant** toute création de compte.
    pub async fn provisionner_personnel_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        cmd: ProvisionnerPersonnel,
        public_base_url: &str,
    ) -> Result<PersonnelProvisionne, EntDbError> {
        let actor = Role::parse(actor_role).ok_or(EntDbError::Forbidden)?;
        // Socle 6 : l'ancien contrôle de profil (Admin, Direction) est l'action `personnels.gerer`
        // (même modèle par défaut, test d'oracle) : un rôle paramétré peut l'accorder à d'autres.
        if !self
            .a_action_etablissement(
                etablissement_id,
                actor_user_id,
                actor_role,
                Action::PersonnelsGerer,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let target = Role::parse(&cmd.role).ok_or(EntDbError::Forbidden)?;
        if !target.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        if matches!(target, Role::Admin | Role::Direction) && actor != Role::Admin {
            return Err(EntDbError::Forbidden);
        }
        // Conflit dans CET établissement : explicite (409), même messagerie à l'arrêt.
        if self
            .auth
            .email_membre_de(etablissement_id, &cmd.email)
            .await?
        {
            return Err(AuthError::EmailTaken.into());
        }
        if public_base_url.trim().is_empty() || !self.mailer.is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }

        // Secret aléatoire jamais divulgué : il ne sert qu'à satisfaire le schéma (colonne non
        // nulle) ; la personne définit le sien par le lien d'invitation.
        let secret_inconnu = generate_temp_password();
        let user = match self
            .auth
            .register(
                &cmd.email,
                &secret_inconnu,
                cmd.display_name.as_deref(),
                etablissement_id,
                target.as_str(),
            )
            .await
        {
            Ok(u) => u,
            Err(AuthError::EmailTaken) => {
                // Adresse déjà connue. Membre de CET établissement : le
                // conflit est légitime (409). Connue ailleurs : réponse
                // **indiscernable d'un succès** (C1/D-013, pas d'oracle
                // d'existence inter-établissements) ; aucun compte n'est
                // créé ni modifié et aucun message n'est envoyé. Le rattachement
                // passera par une invitation acceptée par la personne (lot P2).
                if self
                    .auth
                    .email_membre_de(etablissement_id, &cmd.email)
                    .await?
                {
                    return Err(AuthError::EmailTaken.into());
                }
                // Même coût CPU qu'une création (Argon2id).
                let _ = ent_auth::hash_password(&secret_inconnu);
                let email = ent_auth::normalize_email(&cmd.email)?;
                let _ = self
                    .enregistrer_journal_interne(EnregistrerJournal {
                        etablissement_id,
                        eleve_id: None,
                        domaine: "etablissement".into(),
                        action: "personnel_provisionne_adresse_connue".into(),
                        libelle: "Provisionnement d'une adresse déjà utilisée ailleurs : \
                                  aucun compte créé (invitation à concevoir)"
                            .into(),
                        payload: json!({
                            "role": target.as_str(),
                            "par": actor_user_id.to_string(),
                        }),
                        visible_famille: false,
                        actor_user_id: Some(actor_user_id),
                    })
                    .await;
                return Ok(PersonnelProvisionne {
                    user_id: Uuid::new_v4(),
                    email,
                    role: target.as_str().to_string(),
                    invitation_envoyee: true,
                });
            }
            Err(e) => return Err(e.into()),
        };

        self.auth.marquer_activation_attendue(user.id).await?;

        let _ = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id,
                eleve_id: None,
                domaine: "etablissement".into(),
                action: "personnel_provisionne".into(),
                libelle: format!(
                    "Compte personnel provisionné : {} ({})",
                    user.email,
                    target.as_str()
                ),
                payload: json!({
                    "email": user.email,
                    "role": target.as_str(),
                    "par": actor_user_id.to_string(),
                }),
                visible_famille: false,
                actor_user_id: Some(actor_user_id),
            })
            .await;

        // Invitation : lien à usage unique, 7 jours. Si l'envoi échoue malgré le contrôle
        // préalable, le compte existe sans que personne n'en connaisse le secret : l'acteur
        // renvoie l'invitation par la réinitialisation du mot de passe.
        self.envoyer_lien_reinitialisation(
            user.id,
            public_base_url,
            7 * 24 * 60,
            "Invitation à rejoindre l'ENT",
            "Un compte vient de vous être ouvert sur l'ENT de votre établissement.\nPour choisir votre mot de passe et activer votre accès, ouvrez ce lien (valable 7 jours)",
        )
        .await?;
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            actor_role,
            "invitation_personnel_envoyee",
            "Invitation par e-mail envoyée à un nouveau membre du personnel",
            json!({ "cible_user_id": user.id.to_string(), "cible_role": target.as_str() }),
        )
        .await;

        Ok(PersonnelProvisionne {
            user_id: user.id,
            email: user.email,
            role: target.as_str().to_string(),
            invitation_envoyee: true,
        })
    }

    /// Réinitialisation du mot de passe d'un compte par un tiers habilité
    /// (Direction / Admin, hiérarchie : la Direction ne touche ni un Admin ni
    /// une autre Direction ; jamais soi-même, voir `POST /auth/password`).
    ///
    /// Socle 6, lot P0 : **aucun secret n'est produit ni renvoyé**, pour aucun profil. Un lien de
    /// réinitialisation à usage unique (30 minutes) est envoyé à l'adresse du compte. Pour un
    /// personnel, les sessions de la cible sont en plus révoquées (mesure conservatoire). Messagerie
    /// non prête → `EnvoiImpossible`.
    pub async fn reinitialiser_mot_de_passe_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        actor_role: &str,
        target_user_id: Uuid,
        public_base_url: &str,
    ) -> Result<ReinitialisationMdp, EntDbError> {
        let target = self
            .cible_compte_autorisee(
                etablissement_id,
                actor_user_id,
                actor_role,
                target_user_id,
                OperationCompte::Identifiants,
            )
            .await?;

        // Le lien serait refusé pendant le gel qui suit un changement d'e-mail par un tiers : on
        // le dit à l'acteur plutôt que d'envoyer un lien inopérant.
        if self.email_change.est_gele(target_user_id).await? {
            return Err(EntDbError::Forbidden);
        }
        let sessions = if target.is_staff() {
            self.auth.revoke_all_for_user(target_user_id).await?
        } else {
            0
        };
        self.envoyer_lien_reinitialisation(
            target_user_id,
            public_base_url,
            30,
            "Réinitialisation de votre mot de passe ENT",
            "Un membre de l'établissement a demandé la réinitialisation de votre mot de passe.\nPour en choisir un nouveau, ouvrez ce lien (valable 30 minutes)",
        )
        .await?;
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            actor_role,
            "lien_reinitialisation_envoye",
            "Lien de réinitialisation envoyé",
            json!({
                "cible_user_id": target_user_id.to_string(),
                "cible_role": target.as_str(),
                "sessions_revoquees": sessions,
            }),
        )
        .await;
        Ok(ReinitialisationMdp::LienEnvoye)
    }

    /// Un reçu vaut « envoyé » seulement si le statut est `Sent` ; `DryRun`
    /// n'est accepté qu'en build `labo` ou après `install_mail_dry_run` (tests),
    /// jamais en production : sinon un échec / une config absente produirait un
    /// faux « lien envoyé ».
    /// Même règle pour un SMS (lot A2 : code de vérification d'un mobile).
    pub(crate) fn sms_envoi_reussi(&self, receipt: &ent_sms::SmsReceipt) -> bool {
        match receipt.status {
            ent_sms::SmsSendStatus::Sent => true,
            ent_sms::SmsSendStatus::DryRun => self.mail_dry_run_accepte,
            ent_sms::SmsSendStatus::SkippedNoConfig | ent_sms::SmsSendStatus::Failed => false,
        }
    }

    pub(crate) fn envoi_reussi(&self, receipt: &MailReceipt) -> bool {
        match receipt.status {
            MailSendStatus::Sent => true,
            MailSendStatus::DryRun => self.mail_dry_run_accepte,
            MailSendStatus::SkippedNoConfig | MailSendStatus::Failed => false,
        }
    }

    /// Crée un jeton de réinitialisation à usage unique et envoie le lien.
    /// Strict : URL publique absente (`public_base_url` vide), messagerie non
    /// prête ou envoi non confirmé → `EnvoiImpossible`. Dans le dernier cas le
    /// jeton créé est invalidé (aucun lien orphelin actif).
    pub(crate) async fn envoyer_lien_reinitialisation(
        &self,
        user_id: Uuid,
        public_base_url: &str,
        ttl_minutes: i64,
        sujet: &str,
        intro: &str,
    ) -> Result<(), EntDbError> {
        if public_base_url.trim().is_empty() || !self.mailer.is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let to = self.auth.resolve_user_email(user_id).await?;
        let (raw, hashed) = generate_reset_token();
        let expires_at = Utc::now() + chrono::Duration::minutes(ttl_minutes);
        self.auth
            .create_password_reset(user_id, &hashed, expires_at)
            .await?;
        let lien = format!(
            "{}/reset-mot-de-passe?token={}",
            public_base_url.trim_end_matches('/'),
            raw
        );
        // MSE-249 : chaque message d'activation renvoie vers l'aide, lisible sans compte.
        let aide = format!(
            "{}/web/aide-activation",
            public_base_url.trim_end_matches('/')
        );
        let envoi = self
            .mailer
            .send(OutgoingMail {
                to,
                subject: sujet.into(),
                body_text: format!(
                    "Bonjour,\n\n{intro} :\n{lien}\n\nBesoin d'aide : {aide}\n\nSi vous n'êtes pas concerné(e), ignorez ce message.\n"
                ),
                attachments: vec![],
            })
            .await;
        match envoi {
            Ok(r) if self.envoi_reussi(&r) => Ok(()),
            _ => {
                let _ = self.auth.invalidate_pending_resets(user_id).await;
                Err(EntDbError::EnvoiImpossible)
            }
        }
    }

    /// Purge les sessions expirées (maintenance au démarrage du conteneur).
    pub async fn purge_expired_sessions(&self) -> Result<u64, EntDbError> {
        Ok(self.auth.purge_expired_sessions().await?)
    }

    pub async fn resolve_session(&self, authorization: &str) -> Result<SessionInfo, EntDbError> {
        match self.auth.resolve_bearer(authorization).await {
            Ok(s) => Ok(s),
            Err(AuthError::InvalidSession) => {
                // `auth_repo` ramène aussi une panne base à « session invalide » :
                // on sonde la base pour ne pas déconnecter tout le monde pendant
                // une panne (500 au lieu de 401).
                self.ping().await?;
                Err(AuthError::InvalidSession.into())
            }
            Err(e) => Err(e.into()),
        }
    }

    pub async fn logout(&self, authorization: &str) -> Result<(), EntDbError> {
        // Résoudre avant révocation pour pouvoir tracer l'accès.
        let session = self.auth.resolve_bearer(authorization).await.ok();
        self.auth.revoke_bearer(authorization).await?;
        if let Some(s) = session {
            self.audit_acces(
                s.etablissement_id,
                Some(s.user_id),
                &s.email,
                &s.role,
                "deconnexion",
                "Déconnexion de l'ENT",
            )
            .await;
        }
        Ok(())
    }

    /// Changement de mot de passe par l'utilisateur lui-même. Les autres
    /// sessions de cet utilisateur sont révoquées (l'appelant garde la sienne).
    pub async fn change_password(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        keep_session_id: Uuid,
        current_password: &str,
        new_password: &str,
    ) -> Result<(), EntDbError> {
        self.refuser_pendant_un_secours(etablissement_id, user_id)
            .await?;
        self.auth
            .change_password(user_id, current_password, new_password)
            .await?;
        let revoked = self
            .auth
            .revoke_other_sessions_for_user(user_id, Some(keep_session_id))
            .await?;
        let email = self
            .auth
            .resolve_user_email(user_id)
            .await
            .unwrap_or_default();
        self.audit_acces(
            etablissement_id,
            Some(user_id),
            &email,
            "",
            "mot_de_passe_change",
            "Mot de passe modifié",
        )
        .await;
        let _ = revoked;
        Ok(())
    }

    /// Purge les jetons de réinitialisation expirés / consommés (maintenance boot).
    pub async fn purge_expired_password_resets(&self) -> Result<u64, EntDbError> {
        Ok(self.auth.prune_password_resets().await?)
    }

    /// Demande de réinitialisation de mot de passe : génère un jeton à usage
    /// unique (TTL 30 min) et envoie un lien par e-mail (dry-run ou SMTP live).
    ///
    /// Renvoie `true` si un compte correspondait (utile aux tests), mais
    /// **l'appelant HTTP ne doit pas divulguer ce booléen** : un e-mail inconnu
    /// ne produit ni jeton ni erreur (anti-énumération).
    pub async fn demander_reinitialisation_mot_de_passe(
        &self,
        email: &str,
        public_base_url: &str,
    ) -> Result<bool, EntDbError> {
        let Ok(Some(user_id)) = self.auth.find_user_id_by_email(email).await else {
            return Ok(false);
        };
        // RF-01 : gel de 72 h après un changement d'e-mail par un tiers (réponse neutre).
        if self.email_change.est_gele(user_id).await? {
            return Ok(false);
        }
        // S-569 : invitation restée sans suite et fermée. Réponse neutre ; l'établissement renvoie une invitation.
        if self.activation_est_fermee(user_id).await? {
            return Ok(false);
        }
        // Réponse HTTP neutre (202) quoi qu'il arrive : si l'URL publique est
        // absente, la messagerie non prête ou l'envoi non confirmé, aucun jeton
        // ne reste actif ; on journalise seulement (côté serveur).
        if let Err(e) = self
            .envoyer_lien_reinitialisation(
                user_id,
                public_base_url,
                30,
                "Réinitialisation de votre mot de passe ENT",
                "Pour choisir un nouveau mot de passe, ouvrez ce lien (valable 30 minutes)",
            )
            .await
        {
            tracing::warn!("mot de passe oublié : lien non envoyé ({e})");
        }

        // Audit best-effort pour chaque établissement de l'utilisateur.
        for (etab, role) in self
            .auth
            .list_memberships_for_user(user_id)
            .await
            .unwrap_or_default()
        {
            self.audit_acces(
                etab,
                Some(user_id),
                email,
                &role,
                "reset_demande",
                "Réinitialisation de mot de passe demandée",
            )
            .await;
        }
        Ok(true)
    }

    /// Applique une réinitialisation par jeton : vérifie le jeton (usage unique,
    /// non expiré), change le mot de passe et **révoque toutes les sessions**.
    pub async fn reinitialiser_mot_de_passe_par_token(
        &self,
        token: &str,
        new_password: &str,
    ) -> Result<(), EntDbError> {
        let hashed = hash_token(token.trim());
        let user_id = self
            .auth
            .consume_password_reset(&hashed, new_password)
            .await?;
        let email = self
            .auth
            .resolve_user_email(user_id)
            .await
            .unwrap_or_default();
        for (etab, role) in self
            .auth
            .list_memberships_for_user(user_id)
            .await
            .unwrap_or_default()
        {
            self.audit_acces(
                etab,
                Some(user_id),
                &email,
                &role,
                "mot_de_passe_reinitialise_token",
                "Mot de passe réinitialisé par lien",
            )
            .await;
        }
        Ok(())
    }

    /// Test-only : crée un jeton de réinitialisation et renvoie le jeton **brut**
    /// (jamais exposé par l'API HTTP). Réservé aux tests L1.
    #[cfg(all(test, feature = "labo"))]
    pub(crate) async fn reset_token_for_test(
        &self,
        email: &str,
    ) -> Result<Option<String>, EntDbError> {
        let Some(user_id) = self.auth.find_user_id_by_email(email).await? else {
            return Ok(None);
        };
        let (raw, hashed) = generate_reset_token();
        let expires_at = Utc::now() + chrono::Duration::minutes(30);
        self.auth
            .create_password_reset(user_id, &hashed, expires_at)
            .await?;
        Ok(Some(raw))
    }

    /// Trace un accès dans le journal (`domaine = auth`). Best-effort : un échec
    /// d'audit ne doit jamais faire échouer l'action métier.
    pub(crate) async fn audit_acces(
        &self,
        etablissement_id: Uuid,
        user_id: Option<Uuid>,
        email: &str,
        role: &str,
        action: &str,
        libelle: &str,
    ) {
        if let Err(e) = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id,
                eleve_id: None,
                domaine: "auth".into(),
                action: action.into(),
                libelle: libelle.into(),
                payload: json!({ "email": email, "role": role }),
                visible_famille: false,
                actor_user_id: user_id,
            })
            .await
        {
            // Ne fait jamais échouer l'action métier, mais ne se tait plus.
            tracing::error!(action, error = %e, "échec d'écriture du journal d'audit");
        }
    }

    /// Trace un accès sensible (consultation, téléchargement, export) dans
    /// `ent_journal_modif`. Contenu minimal : acteur, rôle, action, cible —
    /// **jamais** le contenu consulté.
    ///
    /// **Bloquante** (socle 27, RG-D01, R-RG8) : une erreur d'écriture est
    /// renvoyée. L'appelant l'écrit **avant** de rendre la donnée et propage
    /// l'erreur avec `?` : une lecture sensible dont la trace échoue n'est pas
    /// servie. La trace est validée dans sa propre transaction avant la réponse
    /// (une trace sans lecture servie reste possible, jamais l'inverse).
    pub async fn tracer_acces_sensible(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        domaine: &str,
        action: &str,
        libelle: &str,
    ) -> Result<(), EntDbError> {
        self.enregistrer_journal_interne(EnregistrerJournal {
            etablissement_id,
            eleve_id,
            domaine: domaine.into(),
            action: action.into(),
            libelle: libelle.into(),
            payload: json!({ "role": role }),
            visible_famille: false,
            actor_user_id: Some(actor_user_id),
        })
        .await
        .map(|_| ())
        .inspect_err(|e| {
            tracing::error!(domaine, action, error = %e, "échec d'écriture de la trace d'accès sensible : accès refusé");
        })
    }

    /// Trace un échec de connexion ou un verrouillage. L'e-mail n'est **pas**
    /// écrit en clair : empreinte SHA-256 tronquée (pseudonymisation — permet de
    /// corréler les tentatives sur un même compte sans exposer l'adresse ni la
    /// frappe d'un mot de passe saisi par erreur dans le champ e-mail). Les
    /// verrous sont dédupliqués de façon atomique (un par compte et par 5 min)
    /// et limités aux membres de l'établissement, pour qu'un client anonyme ne puisse
    /// pas inonder le journal (ajout seul). SHA-256 sans secret serveur : l'empreinte
    /// est une pseudonymisation, pas une protection contre une attaque par dictionnaire
    /// sur des adresses connues.
    pub(crate) async fn tracer_echec_connexion(
        &self,
        etablissement_id: Uuid,
        email: &str,
        client_ip_connue: bool,
        err: &AuthError,
    ) {
        use sha2::{Digest, Sha256};
        let (action, libelle) = match err {
            AuthError::TooManyAttempts => (
                "connexion_verrou",
                "Connexion refusée : compte ou IP verrouillé",
            ),
            AuthError::InvalidCredentials | AuthError::NotMember => {
                ("connexion_echec", "Échec de connexion")
            }
            _ => return,
        };
        if etablissement_id.is_nil() {
            return;
        }
        let email_norm = email.trim().to_ascii_lowercase();
        let digest = Sha256::digest(email_norm.as_bytes());
        let empreinte: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
        let payload = json!({ "empreinte": empreinte, "ip_connue": client_ip_connue });
        // Une seule transaction : verrou advisory par (établissement, action,
        // empreinte) puis INSERT … SELECT gardé. L'établissement n'a pas de table
        // dédiée : il « existe » s'il a au moins un membership, et l'identité doit
        // y être membre. Un client anonyme ne peut donc écrire que pour de vrais
        // comptes d'un vrai établissement, au plus une ligne par 5 minutes chacun.
        let res: Result<(), sqlx::Error> = async {
            let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
            let cle = format!("{etablissement_id}:{action}:{empreinte}");
            sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
                .bind(&cle)
                .execute(&mut *tx)
                .await?;
            sqlx::query(
                r#"
                INSERT INTO ent_journal_modif (
                    id, etablissement_id, eleve_id, domaine, action, libelle,
                    payload, visible_famille, actor_user_id, created_at
                )
                SELECT $1, $2, NULL, 'auth', $3, $4, $5, false, NULL, now()
                WHERE EXISTS (
                    SELECT 1 FROM ent_membership m
                    JOIN ent_user u ON u.id = m.user_id
                    WHERE m.etablissement_id = $2 AND u.email = $6
                )
                AND NOT EXISTS (
                    SELECT 1 FROM ent_journal_modif j
                    WHERE j.etablissement_id = $2 AND j.domaine = 'auth' AND j.action = $3
                      AND j.payload->>'empreinte' = $7
                      AND j.created_at > now() - interval '5 minutes'
                )
                "#,
            )
            .bind(Uuid::new_v4())
            .bind(etablissement_id)
            .bind(action)
            .bind(libelle)
            .bind(&payload)
            .bind(&email_norm)
            .bind(&empreinte)
            .execute(&mut *tx)
            .await?;
            tx.commit().await
        }
        .await;
        if let Err(e) = res {
            tracing::warn!(action, error = %e, "échec d'écriture de la trace de connexion");
        }
    }

    // --- Consultations sensibles tracées (domaine `consultation`) -----------
    // Chaque lecture autorisée de données de santé / psy laisse une ligne :
    // qui (acteur, rôle), quoi (action), sur quel élève. Pas de contenu.

    pub async fn get_fiche_sante_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<FicheSante>, EntDbError> {
        let r = self
            .get_fiche_sante_for_actor_sans_trace(etablissement_id, actor_user_id, role, eleve_id)
            .await?;
        self.tracer_acces_sante(
            etablissement_id,
            actor_user_id,
            role,
            Some(eleve_id),
            "fiche",
        )
        .await?;
        Ok(r)
    }

    pub async fn get_pai_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<Pai>, EntDbError> {
        let r = self
            .get_pai_for_actor_sans_trace(etablissement_id, actor_user_id, role, eleve_id)
            .await?;
        self.tracer_acces_sante(etablissement_id, actor_user_id, role, Some(eleve_id), "pai")
            .await?;
        Ok(r)
    }

    pub async fn telecharger_pai_piece_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        piece_id: Uuid,
    ) -> Result<PaiPiece, EntDbError> {
        let piece = self
            .telecharger_pai_piece_for_actor_sans_trace(
                etablissement_id,
                actor_user_id,
                role,
                piece_id,
            )
            .await?;
        self.tracer_acces_sante(
            etablissement_id,
            actor_user_id,
            role,
            Some(piece.eleve_id),
            "pai_piece",
        )
        .await?;
        Ok(piece)
    }

    pub async fn list_passages_infirmerie_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<PassageInfirmerie>, EntDbError> {
        let r = self
            .list_passages_infirmerie_for_actor_sans_trace(
                etablissement_id,
                actor_user_id,
                role,
                eleve_id,
                jour,
            )
            .await?;
        self.tracer_acces_sante(etablissement_id, actor_user_id, role, eleve_id, "passages")
            .await?;
        Ok(r)
    }

    pub async fn list_entretiens_psy_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<EntretienPsy>, EntDbError> {
        let r = self
            .list_entretiens_psy_for_actor_sans_trace(
                etablissement_id,
                actor_user_id,
                role,
                eleve_id,
                jour,
            )
            .await?;
        self.tracer_acces_sensible(
            etablissement_id,
            actor_user_id,
            role,
            eleve_id,
            "consultation",
            "entretiens_psy",
            "Consultation des entretiens psychologue",
        )
        .await?;
        Ok(r)
    }

    pub async fn get_dossier_psy_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<DossierPsy>, EntDbError> {
        let r = self
            .get_dossier_psy_for_actor_sans_trace(etablissement_id, actor_user_id, role, eleve_id)
            .await?;
        self.tracer_acces_sensible(
            etablissement_id,
            actor_user_id,
            role,
            Some(eleve_id),
            "consultation",
            "dossier_psy",
            "Consultation du dossier psychologue",
        )
        .await?;
        Ok(r)
    }

    /// Crée un élève : fait + périodes initiales + journal + événement dans UNE
    /// transaction (E0). Une erreur à n'importe quelle étape défait tout ; aucun
    /// `let _ =` sur le journal. Aucun état civil dans l'événement ni le journal.
    pub async fn create_eleve(&self, cmd: CreateEleve) -> Result<Eleve, EntDbError> {
        let actor = cmd.actor_user_id.clone();
        let planned = plan_create(cmd)?;
        let etab = planned.eleve.etablissement_id;
        let mut tx = TenantTx::begin(&self.pool, etab).await?;
        // Auteur de la version d'identité initiale (écrite par la base à l'insertion).
        if let Some(a) = actor.as_deref().filter(|a| Uuid::parse_str(a).is_ok()) {
            sqlx::query("SELECT set_config('ent.acteur_id', $1, true)")
                .bind(a)
                .execute(&mut *tx)
                .await?;
        }
        PgEleveRepo::upsert_sur(&mut tx, &planned.eleve).await?;
        for p in &planned.periodes_initiales {
            PgPeriodeRepo::ouvrir_premiere_sur(&mut tx, p).await?;
        }
        journal_eleve_tx(
            &mut tx,
            etab,
            planned.eleve.id,
            "eleve_cree",
            "Dossier élève créé",
            json!({ "eleve_id": planned.eleve.id }),
            &actor,
        )
        .await?;
        if let Some(event) = planned.event {
            tx.publier(event).await?;
        }
        tx.commit().await?;
        Ok(planned.eleve)
    }

    pub async fn change_classe(&self, cmd: ChangeClasse) -> Result<Eleve, EntDbError> {
        let (etab, eleve_id, date_effet) = (cmd.etablissement_id, cmd.eleve_id, cmd.date_effet);
        let classe = cmd.nouvelle_classe.clone();
        let eleve = self
            .change_attribut(ChangeAttribut {
                etablissement_id: cmd.etablissement_id,
                eleve_id: cmd.eleve_id,
                kind: AttributKind::Classe,
                nouvelle_valeur: cmd.nouvelle_classe,
                date_effet: cmd.date_effet,
                actor_user_id: cmd.actor_user_id,
            })
            .await?;
        // Référentiel scolaire (domaine propriétaire) : le champ texte reste la
        // compatibilité, l'affectation le suit. Un échec de synchronisation ne défait
        // pas un changement de classe déjà enregistré : il est journalisé, et
        // l'amorçage (idempotent) le signalera comme divergence.
        if let Err(e) = self
            .sync_affectation_classe(etab, eleve_id, &classe, date_effet)
            .await
        {
            tracing::warn!(error = %e, "synchronisation du référentiel après changement de classe");
        }
        Ok(eleve)
    }

    pub async fn change_regime(&self, cmd: ChangeRegime) -> Result<Eleve, EntDbError> {
        self.change_attribut(ChangeAttribut {
            etablissement_id: cmd.etablissement_id,
            eleve_id: cmd.eleve_id,
            kind: AttributKind::Regime,
            nouvelle_valeur: cmd.nouveau_regime,
            date_effet: cmd.date_effet,
            actor_user_id: cmd.actor_user_id,
        })
        .await
    }

    pub async fn change_mef(&self, cmd: ChangeMef) -> Result<Eleve, EntDbError> {
        self.change_attribut(ChangeAttribut {
            etablissement_id: cmd.etablissement_id,
            eleve_id: cmd.eleve_id,
            kind: AttributKind::Mef,
            nouvelle_valeur: cmd.nouveau_mef,
            date_effet: cmd.date_effet,
            actor_user_id: cmd.actor_user_id,
        })
        .await
    }

    pub async fn change_site(&self, cmd: ChangeSite) -> Result<Eleve, EntDbError> {
        self.change_attribut(ChangeAttribut {
            etablissement_id: cmd.etablissement_id,
            eleve_id: cmd.eleve_id,
            kind: AttributKind::Site,
            nouvelle_valeur: cmd.nouveau_site,
            date_effet: cmd.date_effet,
            actor_user_id: cmd.actor_user_id,
        })
        .await
    }

    /// Modifie l'identité : lecture verrouillée + écriture + journal + événement
    /// dans UNE transaction (E0). L'événement et le journal ne portent que les
    /// NOMS des champs modifiés, jamais leurs valeurs (minimisation).
    pub async fn update_identite(&self, cmd: UpdateIdentite) -> Result<Eleve, EntDbError> {
        let etab = cmd.etablissement_id;
        let actor = cmd.actor_user_id.clone();
        let mut tx = TenantTx::begin(&self.pool, etab).await?;
        let current = PgEleveRepo::get_pour_maj(&mut tx, etab, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let (eleve, changed) = plan_update_identite(&current, cmd)?;
        if !changed {
            return Ok(eleve);
        }
        let acteur = actor.as_deref().and_then(|s| Uuid::parse_str(s).ok());
        // Nom, prénom, sexe, date de naissance : version d'identité (correction), pas de
        // colonne écrasée. Elle publie et journalise elle-même (noms de champs seulement).
        PgEnt::correction_heritee(&mut tx, &current, &eleve, acteur).await?;
        let champs: Vec<&'static str> = champs_identite_modifies(&current, &eleve)
            .into_iter()
            .filter(|c| !matches!(*c, "nom" | "prenom" | "sexe" | "date_naissance"))
            .collect();
        PgEleveRepo::upsert_sur(&mut tx, &eleve).await?;
        if !champs.is_empty() {
            tx.publier(MetierEventDraft {
                etablissement_id: eleve.etablissement_id,
                type_name: types::ELEVE_IDENTITY_CHANGED.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: eleve.id,
                eleve_id: Some(eleve.id),
                payload: json!({ "champs": champs }),
                actor_user_id: actor.clone(),
            })
            .await?;
            journal_eleve_tx(
                &mut tx,
                eleve.etablissement_id,
                eleve.id,
                "identite_modifiee",
                "Identité de l'élève modifiée",
                json!({ "champs": champs }),
                &actor,
            )
            .await?;
        }
        tx.commit().await?;
        Ok(eleve)
    }

    pub async fn ajouter_option(&self, cmd: AjouterOption) -> Result<EleveOption, EntDbError> {
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id.clone();
        let opt = plan_ajouter_option(cmd)?;
        self.options.upsert(&opt).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: opt.etablissement_id,
                type_name: types::ELEVE_OPTION_ADDED.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: opt.eleve_id,
                eleve_id: Some(opt.eleve_id),
                payload: json!({
                    "nature": opt.nature.as_str(),
                    "code": opt.code,
                    "libelle": opt.libelle,
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(opt)
    }

    pub async fn search_eleves(
        &self,
        etablissement_id: Uuid,
        q: &str,
        limit: i64,
        niveau: NiveauIdentite,
    ) -> Result<Vec<Eleve>, EntDbError> {
        // Le badge n'est interrogeable que si le niveau l'expose (pas d'oracle).
        self.search_eleves_brut(etablissement_id, q, limit, niveau.voit_badge())
            .await
    }

    pub(crate) async fn search_eleves_brut(
        &self,
        etablissement_id: Uuid,
        q: &str,
        limit: i64,
        avec_badge: bool,
    ) -> Result<Vec<Eleve>, EntDbError> {
        Ok(self
            .eleves
            .search(etablissement_id, q, limit, avec_badge)
            .await?)
    }

    /// D-022 : libellés d'élèves ; un professeur n'obtient que ceux de son périmètre.
    pub async fn eleve_labels_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, String>, EntDbError> {
        let mut ids = ids.to_vec();
        if Role::parse(role) == Some(Role::Prof) {
            if let Some(ok) = self
                .eleves_autorises(etablissement_id, actor_user_id, role, Action::DossierLire)
                .await?
            {
                ids.retain(|i| ok.contains(i));
            }
        }
        Ok(self
            .eleve_labels(etablissement_id, &ids)
            .await?
            .into_iter()
            .collect())
    }

    /// D-022 : pour un professeur, ne garde que les élèves qu'il suit (groupes compris).
    pub async fn restreindre_eleves_du_professeur(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleves: Vec<Eleve>,
    ) -> Result<Vec<Eleve>, EntDbError> {
        if Role::parse(role) != Some(Role::Prof) {
            return Ok(eleves);
        }
        match self
            .eleves_autorises(etablissement_id, actor_user_id, role, Action::DossierLire)
            .await?
        {
            None => Ok(eleves),
            Some(ok) => Ok(eleves.into_iter().filter(|e| ok.contains(&e.id)).collect()),
        }
    }

    pub async fn search_staff(
        &self,
        etablissement_id: Uuid,
        q: &str,
        limit: i64,
    ) -> Result<Vec<StaffMember>, EntDbError> {
        Ok(self.auth.search_staff(etablissement_id, q, limit).await?)
    }

    pub async fn get_staff_member(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<StaffMember>, EntDbError> {
        Ok(self
            .auth
            .get_staff_member(etablissement_id, user_id)
            .await?)
    }

    /// Libellés des utilisateurs **membres de l'établissement** (D-013) : un
    /// identifiant d'un autre établissement n'a aucun libellé.
    pub async fn user_labels(
        &self,
        etablissement_id: Uuid,
        user_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, String>, EntDbError> {
        Ok(self.auth.user_labels(etablissement_id, user_ids).await?)
    }

    pub async fn document_labels(
        &self,
        etablissement_id: Uuid,
        document_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, String>, EntDbError> {
        Ok(self
            .documents
            .document_labels(etablissement_id, document_ids)
            .await?)
    }

    pub async fn edt_creneau_labels(
        &self,
        etablissement_id: Uuid,
        creneau_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, String>, EntDbError> {
        Ok(self
            .edt
            .creneau_labels(etablissement_id, creneau_ids)
            .await?)
    }

    pub async fn eleve_labels(
        &self,
        etablissement_id: Uuid,
        eleve_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, String>, EntDbError> {
        Ok(self.eleves.labels(etablissement_id, eleve_ids).await?)
    }

    pub async fn entreprise_labels(
        &self,
        etablissement_id: Uuid,
        entreprise_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, String>, EntDbError> {
        Ok(self
            .stages
            .entreprise_labels(etablissement_id, entreprise_ids)
            .await?)
    }

    /// Vue dossier complète filtrée selon le rôle (module monté avant le lab).
    pub async fn get_dossier_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<DossierEleve>, EntDbError> {
        let Some(eleve) = self
            .get_eleve_for_actor(etablissement_id, actor_user_id, role, eleve_id)
            .await?
        else {
            return Ok(None);
        };
        let sections = self
            .dossier_sections_for_actor(etablissement_id, actor_user_id, role, eleve_id)
            .await?;

        let periodes = if sections.scolarite {
            self.periodes.list(etablissement_id, eleve_id).await?
        } else {
            Vec::new()
        };
        let options = if sections.options {
            self.options
                .list_for_eleve(etablissement_id, eleve_id)
                .await?
        } else {
            Vec::new()
        };
        let liens = if sections.famille {
            let brut = self
                .foyers
                .list_liens_dossier(etablissement_id, eleve_id)
                .await?;
            // RP2-01 : même vue A1 que `GET /dossier/eleves/{id}/responsables` (aucune seconde règle).
            let admin = self
                .lecture_dossier_admin(etablissement_id, actor_user_id, role, eleve_id)
                .await?;
            crate::dossier_personnes::minimiser_liens_dossier(brut, &admin.responsables)
        } else {
            Vec::new()
        };
        let documents = if sections.documents {
            self.documents_visibles_for_actor(etablissement_id, actor_user_id, role, eleve_id)
                .await?
        } else {
            Vec::new()
        };
        // Socle 34 S0 (SD-03, SD-21) et socle 35 IN0 (DINC-04), intersection des deux lots : la nature du dispositif
        // (PAP, PPS, PAI, ULIS) est une donnée de santé ou de handicap, servie à la direction (accompagnement) et à
        // l'infirmerie seulement, jamais quand le module santé est inactif (verrou « pas de santé sans HDS ») ; la fiche
        // ne sert jamais le libellé libre (« PPS — … » peut nommer un trouble).
        let dispositifs_permis = sections.dispositifs
            && matches!(Role::parse(role), Some(Role::Direction | Role::Infirmerie))
            && self.module_sante_actif(etablissement_id).await?;
        let dispositifs = if dispositifs_permis {
            let mut l = self
                .documents
                .list_dispositifs(etablissement_id, eleve_id)
                .await?;
            for d in &mut l {
                d.libelle = None;
            }
            l
        } else {
            Vec::new()
        };
        let grille_repas = if sections.repas {
            self.repas
                .list_grilles_eleve(etablissement_id, eleve_id)
                .await?
        } else {
            Vec::new()
        };
        let dispenses_repas = if sections.repas {
            self.repas
                .list_dispenses_eleve(etablissement_id, eleve_id, true)
                .await?
        } else {
            Vec::new()
        };
        let bourses = if sections.bourses {
            self.repas
                .list_bourses_eleve(etablissement_id, eleve_id)
                .await?
        } else {
            Vec::new()
        };
        let (continuum, options_continuum) = if sections.continuum {
            let (nm1, n, np1) = annees_continuum(jour);
            let annees = [nm1.as_str(), n.as_str(), np1.as_str()];
            let cont = self
                .continuum
                .list_scolarites_continuum(etablissement_id, eleve_id, &annees)
                .await?;
            let opts = self
                .continuum
                .list_options_continuum(etablissement_id, eleve_id, &annees)
                .await?;
            (cont, opts)
        } else {
            (Vec::new(), Vec::new())
        };
        let carnet = if sections.vs {
            let famille_only = Role::parse(role)
                .map(|r| matches!(r, Role::Parent | Role::Eleve))
                .unwrap_or(false);
            self.carnet
                .list_for_eleve(etablissement_id, eleve_id, famille_only)
                .await?
        } else {
            Vec::new()
        };
        let notes = if sections.notes {
            let matieres = self.matieres.list(etablissement_id).await?;
            let mat_by_id: std::collections::HashMap<Uuid, String> =
                matieres.into_iter().map(|m| (m.id, m.libelle)).collect();
            self.notes
                .list_for_eleve(etablissement_id, eleve_id)
                .await?
                .into_iter()
                .map(|n| NoteLue {
                    id: n.id,
                    matiere_id: n.matiere_id,
                    matiere_libelle: mat_by_id.get(&n.matiere_id).cloned(),
                    valeur: n.valeur,
                    sur: n.sur,
                    date_note: n.date_note,
                    libelle: n.libelle,
                    devoir_id: n.devoir_id,
                    periode_id: n.periode_id,
                })
                .collect()
        } else {
            Vec::new()
        };
        let age_ans = eleve.date_naissance.map(|dn| age_ans_au(dn, jour));

        Ok(Some(DossierEleve {
            eleve,
            age_ans,
            periodes,
            options,
            liens,
            documents,
            dispositifs,
            grille_repas,
            dispenses_repas,
            bourses,
            continuum,
            options_continuum,
            carnet,
            notes,
            sections,
        }))
    }

    pub(crate) async fn dossier_sections_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<DossierSections, EntDbError> {
        let none = DossierSections {
            identite: false,
            scolarite: false,
            famille: false,
            options: false,
            notes: false,
            vs: false,
            documents: false,
            dispositifs: false,
            repas: false,
            bourses: false,
            continuum: false,
        };
        let Some(parsed) = Role::parse(role) else {
            return Ok(none);
        };
        if Self::role_can_manage_eleves(role) || parsed == Role::Admin || parsed == Role::Direction
        {
            return Ok(DossierSections {
                identite: true,
                scolarite: true,
                famille: true,
                options: true,
                notes: true,
                vs: true,
                documents: true,
                // Socle 35, IN0 (DINC-04, matrice §8.1) : la nature du dispositif (PAP, PPS, ULIS…) est une donnée de
                // santé indirecte ; ni l'administrateur technique ni le secrétariat ne la lisent, la direction oui.
                dispositifs: parsed == Role::Direction,
                repas: true,
                // Socle 26, BA0 (BD-01) : la section « bourses » exige le droit `bourses.gerer` (circulaire : discrétion) ;
                // le secrétariat (`eleves.gerer`) et l'administrateur technique ne la reçoivent plus par défaut.
                bourses: Self::role_can_manage_bourses(role),
                continuum: true,
            });
        }
        if parsed == Role::Compta {
            // Minimisation (L2) : gestion/facturation uniquement — ni notes, ni vie
            // scolaire (sanctions, incidents, carnet), ni documents, dispositifs, options.
            return Ok(DossierSections {
                identite: true,
                scolarite: true,
                famille: true,
                options: false,
                notes: false,
                vs: false,
                documents: false,
                dispositifs: false,
                repas: true,
                bourses: true,
                continuum: false,
            });
        }
        // Socle 1 (B1) : hors de ses élèves, un professeur ne voit que l'identité
        // réduite et la scolarité (pas de notes, vie scolaire, famille, dispositifs).
        // D-017 : le droit « dossier.lire » (et sa portée) décide pour tout personnel.
        if parsed.is_staff()
            && !self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::DossierLire,
                    eleve_id,
                )
                .await?
        {
            return Ok(DossierSections {
                identite: true,
                scolarite: true,
                famille: false,
                options: true,
                notes: false,
                vs: false,
                documents: false,
                dispositifs: false,
                repas: false,
                bourses: false,
                continuum: false,
            });
        }
        if parsed.can_read_all_eleves() {
            let notes = self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::NotesLire,
                    eleve_id,
                )
                .await?;
            let vs = self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::AbsencesLire,
                    eleve_id,
                )
                .await?;
            // Prof / CPE / infirmière : docs filtrés (grants) ; bourses = finance → non.
            return Ok(DossierSections {
                identite: true,
                scolarite: true,
                famille: matches!(parsed, Role::Cpe | Role::Administratif | Role::Prof),
                options: true,
                notes,
                vs,
                documents: true,
                // RP1-20 : un professeur lit les aménagements (S2-11), jamais le type de
                // dispositif (PAP, PPS, PPRE, ULIS : donnée de santé / handicap).
                // Socle 35, IN0 (DINC-04, matrice §8.1) : hors direction, seule l'infirmerie (avis du médecin) lit la
                // nature du dispositif ; le CPE, le psychologue et la comptabilité non.
                dispositifs: parsed == Role::Infirmerie,
                repas: true,
                bourses: false,
                continuum: true,
            });
        }
        if parsed == Role::Parent {
            // Sous interdiction (`libre` faux), il ne reste que les rubriques rouvertes par la direction.
            let libre = self
                .lien_parent_eleve(etablissement_id, actor_user_id, eleve_id)
                .await?
                .is_some();
            // Chaque section suit la rubrique ouverte à ce responsable (`ent_eleve_lien_rubrique`, interdictions comprises).
            let (notes, vs, documents) = (
                self.foyers
                    .parent_lit_notes(etablissement_id, actor_user_id, eleve_id)
                    .await?,
                self.foyers
                    .rubrique_ouverte(etablissement_id, actor_user_id, eleve_id, "vie_scolaire")
                    .await?,
                self.foyers
                    .rubrique_ouverte(etablissement_id, actor_user_id, eleve_id, "documents")
                    .await?,
            );
            return Ok(DossierSections {
                identite: libre,
                scolarite: libre,
                famille: libre,
                options: notes,
                notes,
                vs,
                documents,
                dispositifs: false,
                repas: libre,
                // Socle 26, BA0 (BD-02) : fermée aux parents ; la famille verra sa bourse dans son compte financier
                // (seul le payeur bénéficiaire, FAC-259 du socle 24), pas dans le dossier de l'élève.
                bourses: false,
                continuum: libre,
            });
        }
        if parsed == Role::Eleve {
            return Ok(DossierSections {
                identite: true,
                scolarite: true,
                famille: false,
                options: true,
                notes: true,
                vs: false,
                documents: true,
                dispositifs: false,
                repas: true,
                bourses: false,
                continuum: true,
            });
        }
        Ok(none)
    }

    pub async fn change_attribut(&self, cmd: ChangeAttribut) -> Result<Eleve, EntDbError> {
        let current = self
            .eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        {
            let mut tx = self
                .ouvrir_tx_eleve(cmd.etablissement_id, cmd.eleve_id)
                .await?;
            Self::refuser_apres_depart(&mut tx, cmd.etablissement_id, cmd.eleve_id, cmd.date_effet)
                .await?;
        }
        if cmd.kind == AttributKind::Regime {
            let mut tx = TenantTx::begin(&self.pool, cmd.etablissement_id).await?;
            crate::bascule_regime::abandonner_apres_tx(
                &mut tx,
                cmd.etablissement_id,
                cmd.eleve_id,
                cmd.date_effet,
            )
            .await?;
            tx.commit().await?;
        }
        let open = self
            .periodes
            .open(cmd.etablissement_id, cmd.eleve_id, cmd.kind)
            .await?;
        let kind = cmd.kind.as_str();
        let kind_enum = cmd.kind;
        let nouvelle_valeur = cmd.nouvelle_valeur.clone();
        let date_effet = cmd.date_effet;
        let actor = cmd.actor_user_id.clone();
        let etab = cmd.etablissement_id;
        let eleve_id = cmd.eleve_id;
        let planned = plan_cutover(&current, open.as_ref(), cmd, today_utc())?;
        let changed = match kind_enum {
            AttributKind::Classe => current.classe != planned.eleve.classe,
            AttributKind::Regime => current.regime != planned.eleve.regime,
            AttributKind::Mef => current.mef != planned.eleve.mef,
            AttributKind::Site => current.site != planned.eleve.site,
        };
        self.periodes.apply_cutover(etab, &planned.op).await?;
        self.eleves.upsert(&planned.eleve).await?;
        if let Some(event) = planned.event {
            self.events.publish(event).await?;
        }
        // Traçabilité : toute bascule d'attribut daté laisse une entrée journal.
        if changed {
            let _ = self
                .enregistrer_journal_interne(EnregistrerJournal {
                    etablissement_id: etab,
                    eleve_id: Some(eleve_id),
                    domaine: "scolarite".into(),
                    action: format!("{kind}_change"),
                    libelle: format!("Changement {kind} → {nouvelle_valeur} au {date_effet}"),
                    payload: json!({
                        "kind": kind,
                        "nouvelle_valeur": nouvelle_valeur,
                        "date_effet": date_effet.to_string(),
                    }),
                    visible_famille: true,
                    actor_user_id: actor.and_then(|s| Uuid::parse_str(&s).ok()),
                })
                .await;
        }
        Ok(planned.eleve)
    }

    pub async fn change_status(&self, cmd: ChangeStatus) -> Result<Eleve, EntDbError> {
        let current = self
            .eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let nouveau = cmd.nouveau_status.as_str().to_string();
        let actor = cmd.actor_user_id.clone();
        let etab = cmd.etablissement_id;
        let eleve_id = cmd.eleve_id;
        let planned = plan_change_status(&current, cmd)?;
        self.eleves.upsert(&planned.eleve).await?;
        if let Some(event) = planned.event {
            self.events.publish(event).await?;
        }
        let _ = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id: etab,
                eleve_id: Some(eleve_id),
                domaine: "scolarite".into(),
                action: "statut_change".into(),
                libelle: format!("Statut élève → {nouveau}"),
                payload: json!({ "statut": nouveau }),
                visible_famille: true,
                actor_user_id: actor.as_deref().and_then(|s| Uuid::parse_str(s).ok()),
            })
            .await;
        // Une bascule de statut vers `Sorti` est une sortie : mêmes répercussions
        // transverses que le geste dédié `sortir` (une seule vérité pour l'état).
        if current.status != EleveStatus::Sorti && planned.eleve.status == EleveStatus::Sorti {
            let date_sortie = planned.eleve.date_sortie.unwrap_or_else(today_utc);
            self.appliquer_repercussions_sortie(etab, eleve_id, date_sortie, actor)
                .await?;
        }
        Ok(planned.eleve)
    }

    pub async fn sortir(&self, cmd: SortirEleve) -> Result<Eleve, EntDbError> {
        let current = self
            .eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // Un élève déjà sorti garde sa date et son motif : ils ne se réécrivent pas par une seconde sortie.
        if current.status == EleveStatus::Sorti {
            return Err(EntDbError::ConflitDossier(
                "cet élève est déjà sorti : la date et le motif de son départ sont conservés",
            ));
        }
        let planned = plan_sortir(&current, cmd.clone(), today_utc())?;
        let etab = planned.eleve.etablissement_id;
        let eleve_id = planned.eleve.id;
        let actor_user_id = cmd.actor_user_id.clone();
        if let Some(date_sortie) = planned.eleve.date_sortie {
            let mut tx = self.ouvrir_tx_eleve(etab, eleve_id).await?;
            Self::refuser_sortie_avant_entree(&mut tx, etab, eleve_id, date_sortie).await?;
        }
        if let Some(fin) = planned.close_periodes_au {
            self.periodes
                .close_open_periodes(planned.eleve.etablissement_id, planned.eleve.id, fin)
                .await?;
        }
        self.eleves.upsert(&planned.eleve).await?;
        if let Some(date_sortie) = planned.eleve.date_sortie {
            let par = actor_user_id
                .as_deref()
                .and_then(|s| Uuid::parse_str(s).ok());
            let mut tx = self.ouvrir_tx_eleve(etab, eleve_id).await?;
            Self::fermer_scolarite_sortie(&mut tx, etab, eleve_id, date_sortie, par).await?;
            tx.commit().await?;
        }
        self.events.publish(planned.event).await?;

        // Sortie effective : répercussions transverses (cantine, internat, accès, docs).
        if planned.eleve.status == EleveStatus::Sorti {
            let date_sortie = planned.eleve.date_sortie.unwrap_or_else(today_utc);
            self.appliquer_repercussions_sortie(etab, eleve_id, date_sortie, actor_user_id.clone())
                .await?;
        }
        // Traçabilité : la sortie est un acte administratif journalisé.
        let _ = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id: etab,
                eleve_id: Some(eleve_id),
                domaine: "administratif".into(),
                action: "eleve_sorti".into(),
                libelle: match planned.eleve.date_sortie {
                    Some(d) => format!("Sortie élève au {d}"),
                    None => "Sortie élève".to_string(),
                },
                payload: json!({
                    "date_sortie": planned.eleve.date_sortie.map(|d| d.to_string()),
                    "motif_sortie": planned.eleve.motif_sortie,
                    "statut": planned.eleve.status.as_str(),
                }),
                visible_famille: true,
                actor_user_id: actor_user_id.and_then(|s| Uuid::parse_str(&s).ok()),
            })
            .await;
        Ok(planned.eleve)
    }

    /// Répercussions transverses d'une **sortie effective** (statut `Sorti`).
    ///
    /// Un élève qui quitte l'établissement doit être retiré de tous les flux
    /// vivants, **quel que soit le geste** qui a produit la sortie (`sortir` daté
    /// ou bascule de statut) :
    /// - cantine : grille repas fermée la veille de la sortie ;
    /// - internat : affectation de chambre close la veille de la sortie ;
    /// - accès : fermeture du compte de l'élève et de l'espace famille au terme du délai réglé, avis à la famille ;
    /// - documents à signer en attente annulés.
    ///
    /// Chaque étape est idempotente (les dépôts renvoient `0` / `None` quand il n'y
    /// a rien à fermer), mais l'appelant ne déclenche la cascade que sur une
    /// **transition** vers `Sorti`, pour ne pas republier d'événements à chaque
    /// écriture ultérieure.
    pub(crate) async fn appliquer_repercussions_sortie(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
        date_sortie: NaiveDate,
        actor_user_id: Option<String>,
    ) -> Result<(), EntDbError> {
        let veille = date_sortie - chrono::Duration::days(1);

        // Scolarité : les périodes ouvertes sont closes la veille de la sortie
        // (historique + effectif daté conservés). Idempotent (ne touche que les
        // périodes encore ouvertes).
        self.periodes
            .close_open_periodes(etab, eleve_id, veille)
            .await?;

        // Cantine : plus de consommable après la veille de la sortie.
        let grilles_closes = self
            .repas
            .close_grilles_eleve(etab, eleve_id, veille)
            .await?;
        if grilles_closes > 0 {
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: etab,
                    type_name: types::ELEVE_GRILLE_REPAS_CLOSE.to_string(),
                    aggregate: AggregateKind::Eleve,
                    aggregate_id: eleve_id,
                    eleve_id: Some(eleve_id),
                    payload: json!({
                        "date_fin": veille.to_string(),
                        "grilles_closes": grilles_closes,
                    }),
                    actor_user_id: actor_user_id.clone(),
                })
                .await?;
        }

        // Internat : l'hébergement s'arrête la veille de la sortie (au plus tôt
        // le premier jour d'affectation, si celle-ci démarre le jour même).
        if let Some(affectation) = self
            .internat
            .get_affectation_active(etab, eleve_id, date_sortie)
            .await?
        {
            let fin_internat = veille.max(affectation.debut);
            let closed = plan_clore_affectation_internat(affectation, etab, fin_internat)?;
            self.internat.update_affectation_fin(&closed).await?;
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: etab,
                    type_name: types::INTERNAT_AFFECTATION.to_string(),
                    aggregate: AggregateKind::Internat,
                    aggregate_id: closed.id,
                    eleve_id: Some(eleve_id),
                    payload: json!({
                        "fin": fin_internat.to_string(),
                        "cloture": true,
                        "motif": "sortie_eleve",
                    }),
                    actor_user_id: actor_user_id.clone(),
                })
                .await?;
        }
        // Séjours d'hébergement : fin datée à la sortie (R-IT3, jamais de suppression).
        self.clore_sejours_internat_depart(etab, eleve_id, veille)
            .await?;

        // Accès de l'élève et de sa famille (socle 27) : fermés au terme du délai réglé, avis à la famille, diffusions
        // quotidiennes arrêtées. Un retour les rouvre.
        self.sortie_declarer_acces(etab, eleve_id, date_sortie)
            .await?;

        // Documents à signer en attente : plus de sens une fois l'élève parti.
        let docs_annules = self
            .docs_signer
            .annuler_pending_eleve(etab, eleve_id)
            .await?;
        if docs_annules > 0 {
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: etab,
                    type_name: types::DOC_A_SIGNER.to_string(),
                    aggregate: AggregateKind::Eleve,
                    aggregate_id: eleve_id,
                    eleve_id: Some(eleve_id),
                    payload: json!({
                        "action": "annule_sortie",
                        "docs_annules": docs_annules,
                    }),
                    actor_user_id: actor_user_id.clone(),
                })
                .await?;
        }

        Ok(())
    }

    pub async fn get_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Option<Eleve>, EntDbError> {
        Ok(self.eleves.get(etablissement_id, eleve_id).await?)
    }

    pub async fn list_periodes(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<ElevePeriode>, EntDbError> {
        Ok(self.periodes.list(etablissement_id, eleve_id).await?)
    }

    /// Effectif = SELECT daté sur `ent_eleve` + `ent_eleve_periode` (zéro doublon).
    pub async fn eleves_en_classe_au(
        &self,
        etablissement_id: Uuid,
        classe: &str,
        jour: NaiveDate,
    ) -> Result<Vec<Eleve>, EntDbError> {
        Ok(self
            .eleves
            .list_en_classe_au(etablissement_id, classe, jour)
            .await?)
    }

    pub async fn declare_absence(&self, cmd: DeclareAbsence) -> Result<Absence, EntDbError> {
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !self
            .motifs
            .est_connu(cmd.etablissement_id, cmd.motif.trim())
            .await?
        {
            return Err(EntDbError::MotifInconnu);
        }
        let planned = plan_declare_absence(cmd)?;
        self.absences.upsert(&planned.absence).await?;
        if let Some(event) = planned.event {
            self.events.publish(event).await?;
        }
        self.apres_absence_ecrite(
            planned.absence.etablissement_id,
            planned.absence.eleve_id,
            planned.absence.debut,
        )
        .await?;
        Ok(planned.absence)
    }

    pub async fn justifier_absence(&self, cmd: JustifierAbsence) -> Result<Absence, EntDbError> {
        let current = self
            .absences
            .get(cmd.etablissement_id, cmd.absence_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor_user_id = cmd.actor_user_id;
        let planned = plan_justifier_absence(&current, cmd)?;
        self.absences.upsert(&planned.absence).await?;
        if let Some(event) = planned.event {
            self.events.publish(event).await?;
        }
        let absence = planned.absence;
        let eleve = self
            .eleves
            .get(absence.etablissement_id, absence.eleve_id)
            .await?;
        let (prenom, nom) = eleve
            .as_ref()
            .map(|e| (e.prenom.as_str(), e.nom.as_str()))
            .unwrap_or(("Élève", ""));
        let sujet = format!("Justificatif d'absence — {prenom} {nom}");
        // Texte neutre : le motif écrit par la famille ne s'affiche pas sur un écran verrouillé.
        let corps = format!(
            "{prenom} {nom} : un justificatif d'absence a été déposé. À traiter dans la file VS."
        );
        let _ = self
            .notify_staff_push(
                absence.etablissement_id,
                Some(absence.eleve_id),
                "absence_justif_soumise",
                &sujet,
                &corps,
                "absence",
                absence.id,
                Some(actor_user_id),
            )
            .await;
        Ok(absence)
    }

    pub async fn annuler_soumission_justificatif(
        &self,
        cmd: JustifierAbsence,
    ) -> Result<Absence, EntDbError> {
        let current = self
            .absences
            .get(cmd.etablissement_id, cmd.absence_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_annuler_soumission_justificatif(&current, cmd)?;
        self.absences.upsert(&planned.absence).await?;
        if let Some(event) = planned.event {
            self.events.publish(event).await?;
        }
        Ok(planned.absence)
    }

    /// Authz + justif : charge l'absence, vérifie le droit sur l'élève, applique.
    pub async fn justifier_absence_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        absence_id: Uuid,
        motif_justif: String,
    ) -> Result<Absence, EntDbError> {
        let current = self
            .absences
            .get(etablissement_id, absence_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let allowed = self
            .actor_can_justifier_absence(etablissement_id, actor_user_id, role, current.eleve_id)
            .await?;
        if !allowed {
            // Constat PM-01 (socle 11, parité MB2) : l'absence d'un enfant d'une autre famille, ou d'un camarade, est
            // hors de la portée de la personne : même réponse qu'un identifiant inexistant (pas d'oracle d'existence).
            // Le refus reste un 403 quand l'élève est le sien (lien sans droit de justifier, élève mineur).
            if self
                .absence_hors_portee_famille(
                    etablissement_id,
                    actor_user_id,
                    role,
                    current.eleve_id,
                )
                .await?
            {
                return Err(DomainError::NotFound.into());
            }
            return Err(EntDbError::Forbidden);
        }
        self.justifier_absence(JustifierAbsence {
            etablissement_id,
            absence_id,
            motif_justif,
            actor_user_id,
        })
        .await
    }

    pub async fn annuler_soumission_justificatif_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        absence_id: Uuid,
    ) -> Result<Absence, EntDbError> {
        let current = self
            .absences
            .get(etablissement_id, absence_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let allowed = self
            .actor_can_justifier_absence(etablissement_id, actor_user_id, role, current.eleve_id)
            .await?;
        if !allowed {
            return Err(EntDbError::Forbidden);
        }
        self.annuler_soumission_justificatif(JustifierAbsence {
            etablissement_id,
            absence_id,
            motif_justif: String::new(),
            actor_user_id,
        })
        .await
    }

    /// Le texte écrit par la famille se lit de la vie scolaire (`absences.lire_motif`) ; le reste du personnel ne le lit que si
    /// l'établissement l'a choisi (`absences.professeur_lit_motif`), et la famille passe par la règle de l'auteur.
    pub async fn lit_motif_famille(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        if !Role::parse(role).is_some_and(Role::is_staff) {
            return Ok(false);
        }
        if self
            .a_action_etablissement(
                etablissement_id,
                actor_user_id,
                role,
                Action::AbsencesLireMotif,
            )
            .await?
        {
            return Ok(true);
        }
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
        crate::structure_etab::structure::booleen(
            &mut tx,
            etablissement_id,
            "absences.professeur_lit_motif",
        )
        .await
    }

    pub async fn list_absences_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<Absence>, EntDbError> {
        Ok(self
            .absences
            .list_for_eleve(etablissement_id, eleve_id)
            .await?)
    }

    pub async fn list_absences_a_traiter(
        &self,
        etablissement_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Absence>, EntDbError> {
        Ok(self
            .absences
            .list_a_traiter_jour(etablissement_id, jour)
            .await?)
    }

    /// Justifier une absence (socle 1, B3) : droit `absences.justifier`,
    /// responsable lié avec le droit de justifier, ou l'élève **majeur** lui-même.
    /// Un professeur constate l'absence (appel) mais ne la justifie pas.
    /// Constat PM-01 : une famille (parent ou élève) vise-t-elle un élève qui n'est pas le sien ? Le personnel n'est
    /// jamais « hors portée » ici (son refus reste un 403).
    async fn absence_hors_portee_famille(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        Ok(match Role::parse(role) {
            Some(Role::Parent) => self
                .lien_parent_eleve(etablissement_id, actor_user_id, eleve_id)
                .await?
                .is_none(),
            Some(Role::Eleve) => {
                self.eleve_comptes
                    .eleve_id_for_user(etablissement_id, actor_user_id)
                    .await?
                    != Some(eleve_id)
            }
            _ => false,
        })
    }

    pub async fn actor_can_justifier_absence(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        if self
            .peut_trancher_justificatif(etablissement_id, actor_user_id, role)
            .await?
        {
            return Ok(true);
        }
        if parsed == Role::Parent {
            let lien = self
                .lien_parent_eleve(etablissement_id, actor_user_id, eleve_id)
                .await?;
            return Ok(lien.map(|l| l.peut_justifier_absence).unwrap_or(false));
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            return Ok(linked == Some(eleve_id)
                && self
                    .eleve_est_majeur(etablissement_id, eleve_id, today_utc())
                    .await?);
        }
        Ok(false)
    }

    pub async fn actor_can_read_absences(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        // D-017 : « absences.lire » et sa portée (professeur : ses classes par défaut).
        if parsed.is_staff() {
            return self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::AbsencesLire,
                    eleve_id,
                )
                .await;
        }
        if parsed == Role::Parent {
            return Ok(self
                .foyers
                .rubrique_ouverte(etablissement_id, actor_user_id, eleve_id, "vie_scolaire")
                .await?);
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            return Ok(linked == Some(eleve_id));
        }
        Ok(false)
    }

    /// Socle 1 (B1) : garde unique du périmètre professeur. Pour un professeur,
    /// l'élève doit être l'un des siens ([`Self::prof_suit_eleve`]) ; sans effet
    /// pour les autres rôles (leur propre contrôle s'applique ensuite).
    pub async fn exiger_perimetre_prof(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<(), EntDbError> {
        if Role::parse(role).is_some_and(|r| r.is_staff())
            && !self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::SuiviEleve,
                    eleve_id,
                )
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// D-022 : les exports officiels (LSL, LSU/LSUN, Notanet, Parcoursup, ONDE) sont
    /// réservés aux administratifs. Action `exports.officiels` à l'établissement entier ;
    /// absente du modèle « professeur » (un rôle libre peut l'accorder).
    pub async fn exiger_export_officiel(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(
                etablissement_id,
                actor_user_id,
                role,
                Action::ExportsOfficiels,
            )
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// RP1-03 / RP1-07 (D-022) : élèves qu'un personnel peut **suivre** (`suivi_eleve`).
    /// `None` = aucune restriction (rôles « établissement ») ; `Some(ids)` = seulement ceux-là
    /// (professeur : ses classes et ses groupes ; comptabilité : aucun). Listes de classe,
    /// effectif et trombinoscope s'y bornent. Non-personnel : `None` (leurs routes ont leur règle).
    pub async fn eleves_suivis_restreints(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Option<std::collections::HashSet<Uuid>>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(None);
        }
        self.eleves_autorises(etablissement_id, actor_user_id, role, Action::SuiviEleve)
            .await
    }

    /// RF-04 (d à g) : le périmètre « mes classes » appliqué à une CLASSE entière. Un
    /// professeur (ou tout rôle dont `suivi_eleve` est borné) n'agit que sur les classes
    /// où il suit au moins un élève ; direction et rôles « établissement » gardent leur
    /// portée. `Ok(None)` = aucune restriction ; sinon l'ensemble des classes autorisées.
    pub async fn classes_dans_perimetre(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Option<std::collections::HashSet<String>>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(None);
        }
        let Some(eleves) = self
            .eleves_autorises(etablissement_id, actor_user_id, role, Action::SuiviEleve)
            .await?
        else {
            return Ok(None);
        };
        let ids: Vec<Uuid> = eleves.into_iter().collect();
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT DISTINCT classe FROM ent_eleve
              WHERE etablissement_id = $1 AND id = ANY($2) AND classe IS NOT NULL",
        )
        .bind(etablissement_id)
        .bind(&ids)
        .fetch_all(&mut *TenantTx::begin(&self.pool, etablissement_id).await?)
        .await?;
        Ok(Some(rows.into_iter().map(|(c,)| c).collect()))
    }

    /// Refuse si `classe` est hors du périmètre de l'acteur (voir `classes_dans_perimetre`).
    pub async fn exiger_classe_dans_perimetre(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        classe: &str,
    ) -> Result<(), EntDbError> {
        match self
            .classes_dans_perimetre(etablissement_id, actor_user_id, role)
            .await?
        {
            None => Ok(()),
            Some(cl) if cl.contains(classe.trim()) => Ok(()),
            Some(_) => Err(EntDbError::Forbidden),
        }
    }

    /// Peut savoir si l'élève est absent un jour donné : personnel, parent lié
    /// (statut seul, sans motif), élève lui-même.
    pub async fn actor_can_know_absent(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        if parsed == Role::Prof {
            return self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::AbsencesLire,
                    eleve_id,
                )
                .await;
        }
        if parsed.is_staff() {
            return Ok(true);
        }
        if parsed == Role::Parent {
            return Ok(self
                .lien_parent_eleve(etablissement_id, actor_user_id, eleve_id)
                .await?
                .is_some());
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            return Ok(linked == Some(eleve_id));
        }
        Ok(false)
    }

    /// Lecture partagée (module absences, cantine, …) — même `ent_absence`.
    pub async fn eleve_est_absent(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .absences
            .est_absent(etablissement_id, eleve_id, jour)
            .await?)
    }

    pub async fn events_for_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<MetierEvent>, EntDbError> {
        Ok(self
            .events
            .events_for_eleve(etablissement_id, eleve_id)
            .await?)
    }

    pub async fn create_foyer(
        &self,
        etablissement_id: Uuid,
        libelle: Option<&str>,
    ) -> Result<Uuid, EntDbError> {
        Ok(self.foyers.create_foyer(etablissement_id, libelle).await?)
    }

    pub async fn create_foyer_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        libelle: Option<&str>,
    ) -> Result<Uuid, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        self.create_foyer(etablissement_id, libelle).await
    }

    pub async fn set_user_telephone_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        user_id: Uuid,
        telephone: &str,
    ) -> Result<(), EntDbError> {
        // Profil inconnu : refus même pour sa propre fiche.
        Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let self_edit = actor_user_id == user_id;
        if !Self::role_can_manage_eleves(role) && !self_edit {
            return Err(EntDbError::Forbidden);
        }
        if !self.auth.is_member(etablissement_id, user_id).await? {
            return Err(DomainError::NotFound.into());
        }
        // Revue finale socle 1 (D-013) : le téléphone est porté par l'identité globale ;
        // un tiers d'un établissement ne le modifie pas pour une personne aussi membre
        // d'un autre établissement (ses SMS y partiraient vers le numéro choisi). Même
        // règle que `cible_compte_autorisee` pour l'e-mail.
        if !self_edit
            && self
                .auth
                .list_memberships_for_user(user_id)
                .await?
                .iter()
                .any(|(etab, _)| *etab != etablissement_id)
        {
            return Err(EntDbError::Forbidden);
        }
        self.set_user_telephone(user_id, telephone).await
    }

    /// Changement d'adresse e-mail (identité globale, donc strictement encadré) — RF-01.
    ///
    /// * soi-même : uniquement avec le mot de passe actuel (`current_password`) ;
    /// * tiers, **niveau strictement inférieur** (jamais un pair) : Admin → tout sauf
    ///   Admin ; Direction → tout sauf Admin et Direction ; Administratif → Parent, Élève.
    ///
    /// Le changement n'est **pas immédiat** : un lien de confirmation part vers la NOUVELLE
    /// adresse, l'ANCIENNE reçoit une alerte avec un lien d'annulation (qui rétablit
    /// l'ancienne adresse jusqu'à 72 h après la confirmation). Messagerie ou URL publique
    /// absente → `EnvoiImpossible`, rien n'est modifié. Un changement demandé par un tiers
    /// annule les récupérations de passkey en cours et gèle 72 h la réinitialisation de
    /// mot de passe et la récupération de passkey.
    pub async fn set_user_email_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        user_id: Uuid,
        email: &str,
        current_password: Option<&str>,
        public_base_url: &str,
    ) -> Result<(), EntDbError> {
        let tiers = actor_user_id != user_id;
        let target_role = if !tiers {
            if !self.auth.is_member(etablissement_id, user_id).await? {
                return Err(EntDbError::Forbidden);
            }
            self.verifier_mot_de_passe_actuel(
                etablissement_id,
                user_id,
                current_password.unwrap_or(""),
            )
            .await?;
            role.to_string()
        } else {
            self.cible_compte_autorisee(
                etablissement_id,
                actor_user_id,
                role,
                user_id,
                OperationCompte::Email,
            )
            .await?
            .as_str()
            .to_string()
        };
        if public_base_url.trim().is_empty() || !self.mailer.is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }
        // Plafond : pas de rafale de demandes (gel prolongé, courriels vers une adresse
        // arbitraire) sur une même cible.
        if self.email_change.demandes_recentes(user_id).await? >= 3 {
            return Err(AuthError::TooManyAttempts.into());
        }

        let ancien = self.auth.resolve_user_email(user_id).await?;
        let nouveau = ent_auth::normalize_email(email)?;
        if self.auth.find_user_id_by_email(&nouveau).await?.is_some() {
            return Err(AuthError::EmailTaken.into());
        }
        let (confirm_raw, confirm_hash) = generate_reset_token();
        let (annul_raw, annul_hash) = generate_reset_token();
        let id = self
            .email_change
            .creer(
                user_id,
                etablissement_id,
                actor_user_id,
                tiers,
                &ancien,
                &nouveau,
                &confirm_hash,
                &annul_hash,
            )
            .await?;
        let base = public_base_url.trim_end_matches('/');
        let envoi = self
            .mailer
            .send(OutgoingMail {
                to: nouveau.clone(),
                subject: "Confirmez votre nouvelle adresse e-mail ENT".into(),
                body_text: format!(
                    "Bonjour,\n\nCette adresse a été indiquée comme nouvelle adresse de connexion d'un compte ENT. \
Pour confirmer (lien valable {} minutes), ouvrez :\n{base}/email/confirmer?token={confirm_raw}\n\n\
Sans confirmation, rien ne sera modifié. Si vous n'êtes pas concerné(e), ignorez ce message.\n",
                    crate::email_change_repo::CONFIRMATION_TTL_MINUTES,
                ),
                attachments: vec![],
            })
            .await;
        if !matches!(&envoi, Ok(r) if self.envoi_reussi(r)) {
            let _ = self.email_change.abandonner(id).await;
            return Err(EntDbError::EnvoiImpossible);
        }
        if tiers {
            // Dès la demande : plus aucune récupération en cours ni lien de mot de passe actif.
            self.email_change
                .geler_et_annuler_recuperations(user_id)
                .await?;
        }
        // Alerte de l'ancienne adresse avec lien d'annulation (best-effort).
        if ancien != nouveau {
            let _ = self
                .mailer
                .send(OutgoingMail {
                    to: ancien,
                    subject: "Changement d'adresse e-mail demandé sur votre compte ENT".into(),
                    body_text: format!(
                        "Bonjour,\n\nUn changement de l'adresse e-mail de votre compte ENT a été demandé. \
Ce n'est pas vous ? Annulez-le immédiatement (le lien reste actif {} h, y compris si le changement a déjà \
été confirmé : l'ancienne adresse sera alors rétablie) :\n{base}/email/annuler?token={annul_raw}\n\n\
Sans action de votre part, l'adresse changera dès que la nouvelle aura été confirmée.\n",
                        crate::email_change_repo::GEL_HEURES,
                    ),
                    attachments: vec![],
                })
                .await;
        }
        self.audit_compte(
            etablissement_id,
            actor_user_id,
            role,
            "email_changement_demande",
            "Changement d'adresse e-mail d'un compte demandé (confirmation en attente)",
            json!({
                "cible_user_id": user_id.to_string(),
                "cible_role": target_role,
                "tiers": tiers,
                "ancienne_empreinte": empreinte_email(&self.auth.resolve_user_email(user_id).await?),
                "nouvelle_empreinte": empreinte_email(&nouveau),
            }),
        )
        .await;
        Ok(())
    }

    /// Confirmation par le lien reçu à la nouvelle adresse (public, le jeton fait foi) :
    /// applique le changement, révoque les sessions, annule récupérations et liens de mot
    /// de passe ; gel de 72 h si le changement vient d'un tiers.
    pub async fn confirmer_changement_email(&self, token: &str) -> Result<(), EntDbError> {
        let c = self
            .email_change
            .confirmer(&hash_token(token.trim()))
            .await?
            .ok_or(EntDbError::EmailLienInvalide)?;
        self.audit_compte(
            c.etablissement_id,
            c.actor_user_id,
            "",
            "email_modifie",
            "Adresse e-mail d'un compte modifiée (confirmée par la nouvelle adresse)",
            json!({
                "cible_user_id": c.user_id.to_string(),
                "tiers": c.tiers,
                "ancienne_empreinte": empreinte_email(&c.ancien_email),
                "nouvelle_empreinte": empreinte_email(&c.nouveau_email),
                "sessions_revoquees": c.sessions_revoquees,
            }),
        )
        .await;
        if self.mailer.is_ready() && c.ancien_email != c.nouveau_email {
            let _ = self
                .mailer
                .send(OutgoingMail {
                    to: c.ancien_email,
                    subject: "L'adresse e-mail de votre compte ENT a changé".into(),
                    body_text: "Bonjour,\n\nL'adresse e-mail de votre compte ENT vient d'être modifiée et toutes vos sessions ont été fermées. Si vous n'êtes pas à l'origine de ce changement, utilisez le lien d'annulation du message précédent ou contactez immédiatement l'établissement.\n".into(),
                    attachments: vec![],
                })
                .await;
        }
        Ok(())
    }

    /// Annulation par le lien reçu à l'ancienne adresse (public, le jeton fait foi) :
    /// annule la demande, ou rétablit l'ancienne adresse (gel de 72 h maintenu).
    pub async fn annuler_changement_email(&self, token: &str) -> Result<(), EntDbError> {
        let c = self
            .email_change
            .annuler(&hash_token(token.trim()))
            .await?
            .ok_or(EntDbError::EmailLienInvalide)?;
        self.audit_compte(
            c.etablissement_id,
            c.actor_user_id,
            "",
            if c.retabli {
                "email_retabli"
            } else {
                "email_changement_annule"
            },
            "Changement d'adresse e-mail annulé par l'ancienne adresse",
            json!({
                "cible_user_id": c.user_id.to_string(),
                "retabli": c.retabli,
                "sessions_revoquees": c.sessions_revoquees,
            }),
        )
        .await;
        Ok(())
    }

    /// Purge les demandes de changement d'e-mail anciennes (maintenance boot).
    pub async fn purger_changements_email(&self) -> Result<u64, EntDbError> {
        Ok(self.email_change.purger().await?)
    }

    /// Crée (ou retrouve) un compte parent et le rattache à un élève sur ce foyer.
    pub async fn rattacher_responsable_foyer_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        foyer_id: Uuid,
        eleve_id: Uuid,
        email: &str,
        display_name: Option<&str>,
        telephone: Option<&str>,
        public_base_url: &str,
        lien: &str,
        peut_voir_notes: bool,
        peut_voir_vs: bool,
        peut_justifier_absence: bool,
        peut_autoriser_sorties: bool,
        est_payeur: bool,
        part_paiement: Option<i16>,
    ) -> Result<(EleveLien, Option<bool>), EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        if self
            .foyers
            .get_foyer(etablissement_id, foyer_id)
            .await?
            .is_none()
        {
            return Err(DomainError::NotFound.into());
        }
        let Some(eleve) = self.eleves.get(etablissement_id, eleve_id).await? else {
            return Err(DomainError::NotFound.into());
        };
        let _ = eleve;

        // RP2-03 : une personne déjà connue pour cet e-mail est réutilisée (jamais de seconde fiche)
        // et sa marque « ne pas solliciter » est respectée : ni compte ouvert, ni activation.
        let existante = self.personne_par_email(etablissement_id, email).await?;
        if existante.is_some_and(|p| p.ne_pas_solliciter) {
            return Err(EntDbError::ConflitDossier(
                "cette personne ne doit pas être sollicitée : aucun compte n'est ouvert par ce chemin ; \
                 utiliser l'ajout de responsable du dossier (lien sans compte)",
            ));
        }
        let mut compte_cree = false;
        let user_id = if let Some(uid) = self
            .auth
            .find_member_id_by_email(etablissement_id, email)
            .await?
        {
            uid
        } else if let Some(uid) = existante.and_then(|p| p.user_id) {
            uid
        } else {
            // Jamais de mot de passe choisi par un tiers : le compte reçoit un
            // secret aléatoire que personne ne connaît ; le responsable définit
            // le sien via le lien d'activation (flux « mot de passe oublié »).
            let pwd_alea = ent_auth::generate_temp_password();
            let created = self
                .register_user(
                    email,
                    pwd_alea.as_str(),
                    display_name,
                    etablissement_id,
                    Role::Parent.as_str(),
                )
                .await?;
            self.auth.marquer_activation_attendue(created.id).await?;
            compte_cree = true;
            created.id
        };

        if let Some(tel) = telephone {
            let t = tel.trim();
            if !t.is_empty() {
                self.set_user_telephone(user_id, t).await?;
            }
        }
        if let Some(p) = existante.filter(|p| p.user_id.is_none()) {
            self.rattacher_compte_a_la_fiche(etablissement_id, p.id, user_id)
                .await?;
        }

        let saved = self
            .foyers
            .link_parent(CreateLien {
                etablissement_id,
                eleve_id,
                user_id,
                foyer_id: Some(foyer_id),
                lien: lien.to_string(),
                peut_voir_notes,
                peut_voir_vs,
                peut_justifier_absence,
                peut_autoriser_sorties,
                est_payeur,
                part_paiement,
            })
            .await?;

        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_LIEN_UPDATED.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: eleve_id,
                eleve_id: Some(eleve_id),
                payload: serde_json::json!({
                    "created": true,
                    "lien_id": saved.id,
                    "user_id": saved.user_id,
                    "foyer_id": foyer_id,
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        // Nouveau compte : lien d'activation tenté automatiquement. Jamais
        // d'erreur ici (le rattachement est déjà fait) ; l'issue est renvoyée :
        // `Some(true)` envoyé, `Some(false)` non envoyé (URL publique absente,
        // messagerie indisponible ou en échec : jeton invalidé, le parent
        // utilisera « mot de passe oublié »), `None` si aucun compte créé.
        let activation = if compte_cree {
            Some(
                self.envoyer_lien_reinitialisation(
                    user_id,
                    public_base_url,
                    72 * 60,
                    "Activation de votre compte ENT",
                    "Un compte ENT vient d'être créé pour vous. Pour choisir votre mot de passe, ouvrez ce lien (valable 72 heures)",
                )
                .await
                .is_ok(),
            )
        } else {
            None
        };
        Ok((saved, activation))
    }

    pub async fn get_foyer_detail_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        foyer_id: Uuid,
    ) -> Result<Option<(Uuid, Option<String>, Vec<LienDossierFoyer>)>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_manage_eleves(role) || matches!(parsed, Role::Compta | Role::Cpe)) {
            return Err(EntDbError::Forbidden);
        }
        let Some((id, libelle)) = self.foyers.get_foyer(etablissement_id, foyer_id).await? else {
            return Ok(None);
        };
        let liens = self
            .foyers
            .list_liens_foyer(etablissement_id, foyer_id)
            .await?;
        Ok(Some((id, libelle, liens)))
    }

    pub async fn list_foyers_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        q: Option<&str>,
        limit: i64,
    ) -> Result<Vec<(Uuid, Option<String>, i64)>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_manage_eleves(role) || matches!(parsed, Role::Compta | Role::Cpe)) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .foyers
            .list_foyers(etablissement_id, q, limit.clamp(1, 200))
            .await?)
    }

    pub async fn update_lien_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        lien_id: Uuid,
        cmd: UpdateLien,
        actor_user_id: Uuid,
    ) -> Result<EleveLien, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let saved = self
            .foyers
            .update_lien(etablissement_id, lien_id, cmd)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_LIEN_UPDATED.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: saved.eleve_id,
                eleve_id: Some(saved.eleve_id),
                payload: serde_json::json!({
                    "lien_id": saved.id,
                    "user_id": saved.user_id,
                    "est_payeur": saved.est_payeur,
                    "part_paiement": saved.part_paiement,
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    /// À appeler avant d'écrire un lien désigné par le chemin d'un élève : `NotFound` s'il n'est pas le sien.
    pub async fn exiger_lien_de_eleve(
        &self,
        role: &str,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        lien_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        match self.foyers.get_lien(etablissement_id, lien_id).await? {
            Some(l) if l.eleve_id == eleve_id => Ok(()),
            _ => Err(domain_eleve::DomainError::NotFound.into()),
        }
    }

    pub async fn update_liens_eleve_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        cmds: Vec<(Uuid, UpdateLien)>,
        actor_user_id: Uuid,
    ) -> Result<Vec<EleveLien>, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let saved = self
            .foyers
            .update_liens_eleve(etablissement_id, eleve_id, cmds)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_LIEN_UPDATED.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: eleve_id,
                eleve_id: Some(eleve_id),
                payload: serde_json::json!({
                    "batch": true,
                    "liens": saved.iter().map(|l| serde_json::json!({
                        "lien_id": l.id,
                        "user_id": l.user_id,
                        "est_payeur": l.est_payeur,
                        "part_paiement": l.part_paiement,
                    })).collect::<Vec<_>>(),
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn delete_lien_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        lien_id: Uuid,
        actor_user_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.delete_lien_eleve_for_actor(role, etablissement_id, None, lien_id, actor_user_id)
            .await
    }

    pub async fn delete_lien_eleve_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        eleve_id: Option<Uuid>,
        lien_id: Uuid,
        actor_user_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let before = self
            .foyers
            .get_lien(etablissement_id, lien_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if let Some(eid) = eleve_id {
            if before.eleve_id != eid {
                return Err(DomainError::NotFound.into());
            }
        }
        // Un lien suspendu ne s'efface pas : le recréer rendrait l'accès sans trace de la décision. Un lien sans
        // autorité parentale non plus, sauf par qui peut suspendre : le recréer donnerait l'autorité par défaut.
        let (suspendu, autorite): (bool, bool) = sqlx::query_as(
            "SELECT suspendu_le IS NOT NULL, autorite_parentale FROM ent_eleve_lien WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(lien_id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await?
        .ok_or(DomainError::NotFound)?;
        if suspendu {
            return Err(EntDbError::ConflitDossier(
                "ce lien est suspendu : la direction le rétablit ou le clôt depuis le dossier de l'élève",
            ));
        }
        if !autorite {
            self.exiger_action_quelconque(
                etablissement_id,
                actor_user_id,
                role,
                Action::LiensSuspendre,
            )
            .await?;
        }
        // Même garde pour les droits de parent et le payeur : le lien recréé les rouvrirait tous, sans trace.
        let (regle,): (bool,) = sqlx::query_as(
            "SELECT (NOT l.peut_voir_notes OR NOT l.peut_voir_vs)
                    AND EXISTS (SELECT 1 FROM ent_eleve_lien_droit d WHERE d.etablissement_id = l.etablissement_id AND d.lien_id = l.id
                                  AND d.motif <> $3)
                 OR EXISTS (SELECT 1 FROM ent_eleve_lien_droit d
                             WHERE d.etablissement_id = l.etablissement_id AND d.lien_id = l.id AND NOT d.accorde
                               AND d.motif <> $3)
                 OR EXISTS (SELECT 1 FROM ent_eleve_lien_finance f WHERE f.etablissement_id = l.etablissement_id AND f.lien_id = l.id)
                 OR EXISTS (SELECT 1 FROM ent_fin_payeur_compte pc
                             WHERE pc.etablissement_id = l.etablissement_id AND pc.lien_id = l.id AND pc.ancien)
               FROM ent_eleve_lien l WHERE l.etablissement_id = $1 AND l.id = $2",
        )
        .bind(etablissement_id)
        .bind(lien_id)
        .bind(crate::dossier_personnes::MOTIF_DROITS_FERMES_IMPORT)
        .fetch_one(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await?;
        if regle {
            return Err(EntDbError::ConflitDossier(
                "ce lien porte un réglage (rubrique fermée, « paie seul », partage) ou des factures à régler : le retirer d'abord \
                 depuis le dossier de l'élève, ou suspendre le lien",
            ));
        }
        self.foyers.delete_lien(etablissement_id, lien_id).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_LIEN_UPDATED.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: before.eleve_id,
                eleve_id: Some(before.eleve_id),
                payload: serde_json::json!({
                    "deleted": true,
                    "lien_id": lien_id,
                    "user_id": before.user_id,
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(())
    }

    pub async fn link_parent(&self, cmd: CreateLien) -> Result<EleveLien, EntDbError> {
        self.foyers.link_parent(cmd).await
    }

    pub(crate) fn edt_repo(&self) -> &PgEdtRepo {
        &self.edt
    }

    pub(crate) fn infirmerie_repo(&self) -> &PgInfirmerieRepo {
        &self.infirmerie
    }

    pub async fn lien_parent_eleve(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Option<EleveLien>, EntDbError> {
        Ok(self
            .foyers
            .lien_parent_eleve(etablissement_id, user_id, eleve_id)
            .await?)
    }

    /// Titulaire de l'autorité parentale, sans interdiction en cours : exigé pour agir au nom de la famille.
    pub async fn est_titulaire_autorise(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .foyers
            .est_titulaire_autorise(etablissement_id, user_id, eleve_id)
            .await?)
    }

    /// Socle 36, SO0 (DSOC-03, R-SOC14) : seule règle d'accès d'une famille au suivi psychologique d'un élève : lien
    /// actif **avec autorité parentale**, personne non visée par une interdiction en cours, élève **mineur**. Même
    /// source de vérité que la santé (`ent_san_famille_autorisee`) ; un lien « actif » seul ne suffit plus.
    pub(crate) async fn famille_autorisee_psy(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
        let ok: bool = sqlx::query_scalar("SELECT ent_sui_famille_autorisee($1, $2, $3)")
            .bind(etablissement_id)
            .bind(user_id)
            .bind(eleve_id)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(ok)
    }

    pub async fn eleves_lies(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        Ok(self.foyers.eleves_lies(etablissement_id, user_id).await?)
    }

    /// Portail famille : enfants liés au responsable + flags du lien.
    pub async fn mes_enfants_for_parent(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
        role: &str,
    ) -> Result<Vec<EnfantFamille>, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Err(EntDbError::Forbidden);
        };
        if parsed != Role::Parent {
            return Err(EntDbError::Forbidden);
        }
        let liens = self
            .foyers
            .liens_espace_famille(etablissement_id, parent_user_id)
            .await?;
        let mut ouvertes = self
            .foyers
            .rubriques_ouvertes(etablissement_id, parent_user_id)
            .await?;
        let libres = self
            .foyers
            .eleves_de("ent_eleve_lien_famille", etablissement_id, parent_user_id)
            .await?;
        let mut out = Vec::with_capacity(liens.len());
        for lien in liens {
            let Some(mut eleve) = self.eleves.get(etablissement_id, lien.eleve_id).await? else {
                continue;
            };
            let rubriques = ouvertes.remove(&lien.eleve_id).unwrap_or_default();
            // Sous interdiction, la classe (donc où se trouve l'enfant) n'est dite qu'avec une rubrique qui la montre déjà.
            if !libres.contains(&lien.eleve_id)
                && !rubriques
                    .iter()
                    .any(|r| matches!(r.as_str(), "notes" | "emploi_du_temps" | "cahier"))
            {
                eleve.classe = None;
                eleve.status = EleveStatus::Actif;
            }
            out.push(EnfantFamille {
                rubriques,
                eleve,
                lien: lien.lien,
                peut_voir_notes: lien.peut_voir_notes,
                peut_voir_vs: lien.peut_voir_vs,
                peut_justifier_absence: lien.peut_justifier_absence,
                peut_autoriser_sorties: lien.peut_autoriser_sorties,
            });
        }
        Ok(out)
    }

    /// `mes_enfants_for_parent`, complété des enfants qu'une interdiction retire de l'espace famille mais que cet usage laisse
    /// ouverts (D-342) : nom et prénom seulement, aucun droit, classe et statut d'inscription tus.
    pub async fn mes_enfants_pour(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
        role: &str,
        usage: UsageEnfants,
    ) -> Result<Vec<EnfantFamille>, EntDbError> {
        let mut out = self
            .mes_enfants_for_parent(etablissement_id, parent_user_id, role)
            .await?;
        let mut autres = match usage {
            UsageEnfants::Messagerie => {
                self.foyers
                    .eleves_de(
                        "ent_eleve_lien_messagerie",
                        etablissement_id,
                        parent_user_id,
                    )
                    .await?
            }
            UsageEnfants::Discipline => {
                let convoque = self
                    .eleves_en_procedure(etablissement_id, parent_user_id)
                    .await?;
                let mut l = self
                    .foyers
                    .eleves_de("ent_eleve_lien_defense", etablissement_id, parent_user_id)
                    .await?;
                l.retain(|e| convoque.contains(e));
                l
            }
        };
        autres.retain(|id| !out.iter().any(|e| e.eleve.id == *id));
        for id in autres {
            let Some(mut eleve) = self.eleves.get(etablissement_id, id).await? else {
                continue;
            };
            eleve.classe = None;
            eleve.status = EleveStatus::Actif;
            out.push(EnfantFamille {
                eleve,
                lien: "autre".into(),
                peut_voir_notes: false,
                peut_voir_vs: false,
                peut_justifier_absence: false,
                peut_autoriser_sorties: false,
                rubriques: Vec::new(),
            });
        }
        Ok(out)
    }

    /// Absences d'un enfant encore sans motif parent (statut à traiter).
    pub async fn absences_a_justifier_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<Absence>, EntDbError> {
        let all = self
            .absences
            .list_for_eleve(etablissement_id, eleve_id)
            .await?;
        Ok(all
            .into_iter()
            .filter(|a| a.statut == AbsenceStatut::ATraiter && a.motif_justif.is_none())
            .collect())
    }

    /// Entrées carnet visibles famille non encore signées.
    pub async fn carnet_a_signer_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<CarnetEntree>, EntDbError> {
        let list = self
            .carnet
            .list_for_eleve(etablissement_id, eleve_id, true)
            .await?;
        Ok(list.into_iter().filter(|e| e.signe_at.is_none()).collect())
    }

    /// Lecture élève selon le rôle (staff large vs parent lié uniquement).
    pub async fn get_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<Eleve>, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Err(EntDbError::Forbidden);
        };
        if parsed.is_staff() {
            // E6 (§7.10) : une fiche absorbée par une fusion redirige vers la fiche conservée ;
            // les droits sont évalués sur la fiche qui répond.
            let eleve_id = self.eleve_effectif(etablissement_id, eleve_id).await?;
            // E1 : l'annuaire (désignation) est une action du catalogue, avec sa portée.
            if !self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::ElevesAnnuaire,
                    eleve_id,
                )
                .await?
            {
                return Ok(None);
            }
            // E7 (§7.6) : un élève en confidentialité renforcée est invisible d'un tiers (ni G6 ni
            // lien direct) : la réponse est celle d'un élève absent.
            if self
                .eleve_cache_au_tiers(etablissement_id, actor_user_id, role, eleve_id)
                .await?
            {
                return Ok(None);
            }
            return self.get_eleve(etablissement_id, eleve_id).await;
        }
        if parsed == Role::Parent {
            let lien = self
                .lien_parent_eleve(etablissement_id, actor_user_id, eleve_id)
                .await?;
            if lien.is_none() {
                return Ok(None);
            }
            return self.get_eleve(etablissement_id, eleve_id).await;
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Ok(None);
            }
            return self.get_eleve(etablissement_id, eleve_id).await;
        }
        Err(EntDbError::Forbidden)
    }

    pub fn role_can_manage_eleves(role: &str) -> bool {
        Self::peut_etablissement(role, Action::ElevesGerer)
    }

    /// Sauvegardes / PRA : seule la Direction (ou un admin plateforme) peut
    /// lire un inventaire d'intégrité ou vérifier une restauration.
    pub fn role_can_sauvegarde(role: &str) -> bool {
        matches!(Role::parse(role), Some(Role::Admin) | Some(Role::Direction))
    }

    pub fn role_can_declare_absence_staff(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_declare_absence_staff())
            .unwrap_or(false)
    }

    pub fn role_can_read_effectif(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_read_effectif())
            .unwrap_or(false)
    }

    pub fn role_can_manage_matieres(role: &str) -> bool {
        Self::peut_etablissement(role, Action::MatieresGerer)
    }

    pub fn role_can_saisir_notes(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_saisir_notes())
            .unwrap_or(false)
    }

    /// Parent lié avec flag justif, ou staff absences.
    pub async fn actor_can_declare_absence(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        if parsed.can_declare_absence_staff() {
            return Ok(true);
        }
        if parsed == Role::Parent {
            let lien = self
                .lien_parent_eleve(etablissement_id, actor_user_id, eleve_id)
                .await?;
            return Ok(lien.map(|l| l.peut_justifier_absence).unwrap_or(false));
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Ok(false);
            }
            // RF-22 : un élève mineur ne déclare pas sa propre absence (cf. B3).
            return self
                .eleve_est_majeur(etablissement_id, eleve_id, today_utc())
                .await;
        }
        Ok(false)
    }

    /// Périodes dont les résultats sont **publiés à la famille** pour cet élève (V0, D3, R-V7) :
    /// un bulletin publié (`ent_bulletin`) ou, pour les données historiques, un document
    /// « bulletin » ou « livret » (`BULLETIN_<code>`, `LIVRET_<code>`) déposé au tiroir famille.
    pub(crate) async fn periodes_publiees_famille(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<std::collections::HashSet<Uuid>, EntDbError> {
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT b.periode_id FROM ent_bulletin b
              WHERE b.etablissement_id = $1 AND b.eleve_id = $2 AND b.statut = 'publie'
             UNION
             SELECT p.id FROM ent_note_periode p
               JOIN ent_eleve_document d
                 ON d.etablissement_id = p.etablissement_id
                AND upper(d.code) IN (upper('BULLETIN_' || p.code), upper('LIVRET_' || p.code))
              WHERE p.etablissement_id = $1 AND d.eleve_id = $2
                AND d.tiroir = 'famille' AND d.confidentialite = 'standard'",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .fetch_all(&mut *TenantTx::begin(&self.pool, etablissement_id).await?)
        .await?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }

    /// Vrai si l'acteur est de la famille ou l'élève (lecture soumise à publication).
    fn role_famille_ou_eleve(role: &str) -> bool {
        matches!(Role::parse(role), Some(Role::Parent | Role::Eleve))
    }

    pub async fn actor_can_read_notes(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        // D-017 : « notes.lire » et sa portée (professeur : ses classes par défaut).
        if parsed.is_staff() {
            return self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::NotesLire,
                    eleve_id,
                )
                .await;
        }
        if parsed == Role::Parent {
            return Ok(self
                .foyers
                .parent_lit_notes(etablissement_id, actor_user_id, eleve_id)
                .await?);
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            return Ok(linked == Some(eleve_id));
        }
        Ok(false)
    }

    pub async fn create_matiere(
        &self,
        cmd: CreateMatiere,
        actor_user_id: Option<String>,
    ) -> Result<Matiere, EntDbError> {
        let code = cmd.code.trim().to_string();
        let libelle = cmd.libelle.trim().to_string();
        if code.is_empty() || libelle.is_empty() {
            return Err(EntDbError::MatiereInvalide);
        }
        let matiere = Matiere {
            id: Uuid::new_v4(),
            etablissement_id: cmd.etablissement_id,
            code,
            libelle,
            source_nomenclature: cmd.source_nomenclature,
        };
        self.matieres.insert(&matiere).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: matiere.etablissement_id,
                type_name: types::MATIERE_CREATED.to_string(),
                aggregate: AggregateKind::Matiere,
                aggregate_id: matiere.id,
                eleve_id: None,
                payload: json!({
                    "code": matiere.code,
                    "libelle": matiere.libelle,
                    "source_nomenclature": matiere.source_nomenclature,
                }),
                actor_user_id,
            })
            .await?;
        Ok(matiere)
    }

    pub async fn update_matiere_libelle(
        &self,
        etablissement_id: Uuid,
        matiere_id: Uuid,
        libelle: String,
        actor_user_id: Option<String>,
    ) -> Result<Matiere, EntDbError> {
        let libelle = libelle.trim().to_string();
        if libelle.is_empty() {
            return Err(EntDbError::MatiereInvalide);
        }
        let updated = self
            .matieres
            .update_libelle(etablissement_id, matiere_id, &libelle)
            .await?;
        let matiere = updated.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: matiere.etablissement_id,
                type_name: types::MATIERE_CREATED.to_string(),
                aggregate: AggregateKind::Matiere,
                aggregate_id: matiere.id,
                eleve_id: None,
                payload: json!({
                    "code": matiere.code,
                    "libelle": matiere.libelle,
                    "updated": true,
                }),
                actor_user_id,
            })
            .await?;
        Ok(matiere)
    }

    pub async fn list_matieres(&self, etablissement_id: Uuid) -> Result<Vec<Matiere>, EntDbError> {
        Ok(self.matieres.list(etablissement_id).await?)
    }

    pub async fn creer_note_periode(
        &self,
        cmd: CreerNotePeriode,
    ) -> Result<NotePeriode, EntDbError> {
        let periode = plan_creer_note_periode(cmd)?;
        self.notes.insert_periode(&periode).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: periode.etablissement_id,
                type_name: types::NOTE_PERIODE_CREATED.to_string(),
                aggregate: AggregateKind::NotePeriode,
                aggregate_id: periode.id,
                eleve_id: None,
                payload: json!({
                    "code": periode.code,
                    "libelle": periode.libelle,
                    "date_debut": periode.date_debut.to_string(),
                    "date_fin": periode.date_fin.to_string(),
                    "statut": periode.statut.as_str(),
                }),
                actor_user_id: None,
            })
            .await?;
        Ok(periode)
    }

    /// Change le statut d'une période de notes en faisant avancer la machine d'états de CHAQUE classe de la
    /// période (V3b : `ent_note_periode.statut` est gelé, la source est `eva_periode_etat`). **Voie d'amorçage du
    /// labo et des tests** : aucun contrôle de droit ici (aucune route de production ne l'appelle ; les gestes de
    /// la direction passent par `changer_statut_periode_for_actor`, qui contrôle `periodes.verrouiller`).
    pub async fn set_note_periode_statut(
        &self,
        etablissement_id: Uuid,
        periode_id: Uuid,
        statut: NotePeriodeStatut,
        actor_user_id: Option<String>,
    ) -> Result<NotePeriode, EntDbError> {
        let acteur = actor_user_id
            .as_deref()
            .and_then(|a| Uuid::parse_str(a).ok())
            .unwrap_or_else(Uuid::nil);
        let rang = match statut {
            NotePeriodeStatut::Ouverte => 0usize,
            NotePeriodeStatut::PartielleAppreciations => 1,
            NotePeriodeStatut::Fermee => 2,
        };
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
        let classes: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT c.id, ent_periode_de_note_pour_classe(np.etablissement_id, np.id, c.id)
               FROM ent_note_periode np
               JOIN ent_annee_scolaire y ON y.etablissement_id = np.etablissement_id
                                        AND y.date_debut <= np.date_fin AND y.date_fin >= np.date_debut
               JOIN ent_classe c ON c.etablissement_id = np.etablissement_id AND c.annee_id = y.id
              WHERE np.etablissement_id = $1 AND np.id = $2
              ORDER BY c.id",
        )
        .bind(etablissement_id)
        .bind(periode_id)
        .fetch_all(&mut *tx)
        .await?;
        for (classe, pe) in classes {
            let Some(pe) = pe else { continue };
            Self::aligner_classe_sur_statut_tx(
                &mut tx,
                etablissement_id,
                acteur,
                pe,
                classe,
                rang,
                Some("changement de statut (amorçage)"),
            )
            .await?;
        }
        tx.commit().await?;
        let periode = self
            .notes
            .get_periode(etablissement_id, periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::NOTE_PERIODE_STATUT.to_string(),
                aggregate: AggregateKind::NotePeriode,
                aggregate_id: periode_id,
                eleve_id: None,
                payload: json!({ "statut": statut.as_str() }),
                actor_user_id,
            })
            .await?;
        Ok(periode)
    }

    pub async fn list_note_periodes(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<NotePeriode>, EntDbError> {
        Ok(self.notes.list_periodes(etablissement_id).await?)
    }

    pub async fn saisir_appreciation_for_actor(
        &self,
        role: &str,
        cmd: SaisirAppreciation,
    ) -> Result<Appreciation, EntDbError> {
        if !Self::role_can_saisir_notes(role) {
            return Err(EntDbError::Forbidden);
        }
        // Revue finale socle 1 : même portée que la saisie de note (`notes.saisir`,
        // professeur : ses élèves) ; avant, tout professeur écrivait l'appréciation de
        // n'importe quel élève de l'établissement.
        if !self
            .autoriser_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::NotesSaisir,
                cmd.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if let Some(mid) = cmd.matiere_id {
            self.matieres
                .get(cmd.etablissement_id, mid)
                .await?
                .ok_or(DomainError::NotFound)?;
        }
        let periode = self
            .notes
            .get_periode(cmd.etablissement_id, cmd.periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_saisir_appreciation(&periode, cmd)?;
        let saved = self.notes.upsert_appreciation(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::NOTE_APPRECIATION.to_string(),
                aggregate: AggregateKind::Note,
                aggregate_id: saved.id,
                eleve_id: Some(saved.eleve_id),
                payload: json!({
                    "periode_id": saved.periode_id,
                    "matiere_id": saved.matiere_id,
                    "generale": saved.matiere_id.is_none(),
                }),
                actor_user_id: Some(saved.auteur_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn list_appreciations_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        periode_id: Option<Uuid>,
    ) -> Result<Vec<Appreciation>, EntDbError> {
        if !self
            .actor_can_read_notes(etablissement_id, actor_user_id, role, eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut list = self
            .notes
            .list_appreciations_eleve(etablissement_id, eleve_id, periode_id)
            .await?;
        // V0 (D3a, R-V7/R-V8) : la famille et l'élève ne lisent une appréciation qu'avec le
        // bulletin publié de la période ; avant, seul le personnel habilité la voit.
        if Self::role_famille_ou_eleve(role) {
            self.exiger_lecture_bulletins_famille(etablissement_id, actor_user_id, role, eleve_id)
                .await?;
            let publiees = self
                .periodes_publiees_famille(etablissement_id, eleve_id)
                .await?;
            list.retain(|a| publiees.contains(&a.periode_id));
            // BD3 : avec un bulletin publié, la famille lit la version figée, jamais les tables vivantes (une
            // période rouverte puis corrigée ne se voit qu'après la publication d'une nouvelle version).
            self.figer_appreciations_publiees(etablissement_id, eleve_id, periode_id, &mut list)
                .await?;
        }
        Ok(list)
    }

    /// V15 : même refus que la lecture des bulletins (responsable sous interdiction ou gel, ancien élève au-delà
    /// d'un an), pour que les anciennes routes ne rouvrent pas ce que le bulletin ferme.
    async fn exiger_lecture_bulletins_famille(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<(), EntDbError> {
        if let Some(r) = Role::parse(role) {
            let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
            let permis = crate::evaluations_v15::famille_peut_lire_bulletins(
                &mut tx,
                etablissement_id,
                actor_user_id,
                r,
                eleve_id,
                Utc::now(),
            )
            .await?;
            if !permis {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(())
    }

    /// Remplace les appréciations vivantes des périodes à bulletin publié par celles du contenu figé.
    async fn figer_appreciations_publiees(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        periode_id: Option<Uuid>,
        list: &mut Vec<Appreciation>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
        let bulletins: Vec<(Uuid, serde_json::Value, Uuid)> = sqlx::query_as(
            "SELECT periode_id, contenu, COALESCE(publie_par_user_id, genere_par_user_id) FROM ent_bulletin
              WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'publie'
                AND ($3::uuid IS NULL OR periode_id = $3)",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(periode_id)
        .fetch_all(&mut *tx)
        .await?;
        if bulletins.is_empty() {
            return Ok(());
        }
        let matieres: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_matiere WHERE etablissement_id = $1 ORDER BY id",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await?;
        for (periode, contenu, publie_par) in bulletins {
            let vivantes: Vec<Appreciation> = list
                .iter()
                .filter(|a| a.periode_id == periode)
                .cloned()
                .collect();
            list.retain(|a| a.periode_id != periode);
            let generale = contenu["appreciation_generale"]
                .as_str()
                .map(|t| (None, t.to_string()));
            let lignes = contenu["lignes"]
                .as_array()
                .map(|l| l.as_slice())
                .unwrap_or_default();
            let par_matiere = lignes.iter().filter_map(|l| {
                let texte = l["appreciation"].as_str()?;
                let libelle = l["matiere"].as_str()?;
                // Plusieurs matières de même libellé : celle qui porte déjà une appréciation de l'élève.
                let memes: Vec<Uuid> = matieres
                    .iter()
                    .filter(|m| m.1 == libelle)
                    .map(|m| m.0)
                    .collect();
                let id = memes
                    .iter()
                    .copied()
                    .find(|m| vivantes.iter().any(|a| a.matiere_id == Some(*m)))
                    .or_else(|| memes.first().copied())?;
                Some((Some(id), texte.to_string()))
            });
            for (matiere_id, texte) in generale.into_iter().chain(par_matiere) {
                let vivante = vivantes.iter().find(|a| a.matiere_id == matiere_id);
                list.push(Appreciation {
                    id: vivante.map(|a| a.id).unwrap_or_else(Uuid::new_v4),
                    etablissement_id,
                    periode_id: periode,
                    eleve_id,
                    matiere_id,
                    texte,
                    auteur_user_id: vivante.map(|a| a.auteur_user_id).unwrap_or(publie_par),
                });
            }
        }
        list.sort_by_key(|a| (a.periode_id, a.matiere_id));
        Ok(())
    }

    /// Évaluations de compétences telles qu'elles étaient à la publication du bulletin de leur période : une valeur
    /// remplacée depuis est reprise du journal, une évaluation créée depuis est tue.
    async fn figer_competences_publiees(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        list: &mut Vec<(Uuid, EvaluationLue)>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
        let bulletins: Vec<(Uuid, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT periode_id, publie_le FROM ent_bulletin
              WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'publie' AND publie_le IS NOT NULL",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await?;
        let mut figee = Vec::with_capacity(list.len());
        for (periode, mut e) in std::mem::take(list) {
            let Some((_, publie_le)) = bulletins.iter().find(|b| b.0 == periode) else {
                figee.push((periode, e));
                continue;
            };
            if e.maj_at <= *publie_le {
                figee.push((periode, e));
                continue;
            }
            let ancienne: Option<(String, Option<String>, chrono::DateTime<chrono::Utc>)> =
                sqlx::query_as(
                    "SELECT niveau, commentaire, saisi_le FROM ent_competence_evaluation_journal
                  WHERE etablissement_id = $1 AND evaluation_id = $2 AND remplace_le > $3
                  ORDER BY remplace_le LIMIT 1",
                )
                .bind(etablissement_id)
                .bind(e.evaluation_id)
                .bind(publie_le)
                .fetch_optional(&mut *tx)
                .await?;
            if let Some((niveau, commentaire, saisi_le)) = ancienne.filter(|a| a.2 <= *publie_le) {
                let Some(niveau) = domain_eleve::NiveauMaitrise::parse(&niveau) else {
                    continue;
                };
                e.niveau = niveau;
                e.commentaire = commentaire;
                e.maj_at = saisi_le;
                figee.push((periode, e));
            }
        }
        *list = figee;
        Ok(())
    }

    /// Période fermée → PDF bulletin → dépôt document famille (un cerveau).
    pub async fn publier_bulletin_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        periode_id: Uuid,
        actor_user_id: Uuid,
    ) -> Result<EleveDocument, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_manage_eleves(role) || parsed.can_saisir_notes() || parsed == Role::Cpe)
        {
            return Err(EntDbError::Forbidden);
        }
        // RF-04 (e) : un professeur ne publie que le bulletin d'un élève qu'il suit.
        self.exiger_perimetre_prof(etablissement_id, actor_user_id, role, eleve_id)
            .await?;
        let periode = self
            .notes
            .get_periode(etablissement_id, periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let moyennes = self
            .moyennes_eleve_periode(etablissement_id, eleve_id, periode_id)
            .await?;
        let matieres = self.list_matieres(etablissement_id).await?;
        let labels: std::collections::HashMap<Uuid, String> =
            matieres.into_iter().map(|m| (m.id, m.libelle)).collect();
        let moyennes_l: Vec<(MoyenneMatiere, String)> = moyennes
            .into_iter()
            .map(|m| {
                let lib = labels
                    .get(&m.matiere_id)
                    .cloned()
                    .unwrap_or_else(|| m.matiere_id.to_string());
                (m, lib)
            })
            .collect();
        let apps = self
            .notes
            .list_appreciations_eleve(etablissement_id, eleve_id, Some(periode_id))
            .await?;
        let bulletin = plan_bulletin_eleve(
            &periode,
            &eleve.prenom,
            &eleve.nom,
            eleve.classe.as_deref(),
            &moyennes_l,
            &apps,
            today_utc(),
        )?;
        let bytes = render_bulletin_pdf(
            &self.habillage_documents(etablissement_id).await?,
            &bulletin,
        );
        // Objet immuable : identifiant neuf à chaque génération (jamais de réécriture) ;
        // le suffixe élève conserve le contrôle d'appartenance (`document_storage_key_is_owned`).
        let key = ObjectStore::key_for(etablissement_id, "bulletin", Uuid::new_v4(), "pdf");
        let key = format!("{key}-{eleve_id}");
        self.stocker_objet(etablissement_id, &key, Some("application/pdf"), &bytes)
            .await?;
        let doc = self
            .deposer_document(DeposerDocument {
                etablissement_id,
                eleve_id,
                // Publication famille / Lite — même règle docs standard tiroir famille.
                tiroir: DocTiroir::Famille,
                titre: format!(
                    "Bulletin {} — {} {}",
                    periode.libelle, eleve.prenom, eleve.nom
                ),
                code: Some(format!("BULLETIN_{}", periode.code)),
                mime_type: Some("application/pdf".into()),
                storage_key: Some(key.clone()),
                confidentialite: DocConfidentialite::Standard,
                actor_user_id,
            })
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::NOTE_BULLETIN_PUBLIE.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: eleve_id,
                eleve_id: Some(eleve_id),
                payload: json!({
                    "periode_id": periode_id,
                    "document_id": doc.id,
                    "storage_key": key,
                    "octets": bytes.len(),
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;

        // Répercussion famille : un bulletin publié est communiqué aux responsables.
        self.aviser_famille(
            etablissement_id,
            eleve_id,
            &crate::ntf::catalogue::BULLETIN_PUBLIE,
            doc.id,
        )
        .await;
        Ok(doc)
    }

    // ---- Compétences / LSU ---------------------------------------------------

    /// Seed le référentiel de compétences (socle commun) + évaluations T1 d'un élève.
    /// Défaut **éditable** (données établissement), pas une règle nationale figée.
    ///
    /// **Labo seulement** (socle 22, lot C0, CD5) : feature `labo`, absente d'un binaire de production. Le référentiel
    /// et les niveaux sont fabriqués ; un établissement réel ne doit jamais en recevoir.
    #[cfg(feature = "labo")]
    pub async fn seed_competences_socle(
        &self,
        etablissement_id: Uuid,
        periode_id: Uuid,
        eleve_id: Uuid,
        actor_user_id: Uuid,
    ) -> Result<(), EntDbError> {
        const SOCLE: &[(&str, &str, &str)] = &[
            ("D1", "D1.1", "Comprendre et s'exprimer à l'oral"),
            ("D1", "D1.2", "Comprendre et s'exprimer à l'écrit"),
            ("D2", "D2.1", "Organiser son travail personnel"),
            ("D2", "D2.2", "Chercher et traiter l'information"),
            (
                "D3",
                "D3.1",
                "Faire preuve de responsabilité et d'initiative",
            ),
            (
                "D3",
                "D3.2",
                "Respecter autrui et les règles de la vie commune",
            ),
            ("D4", "D4.1", "Démarrer une démarche scientifique"),
            ("D4", "D4.2", "Comprendre les systèmes techniques"),
            ("D5", "D5.1", "Se repérer dans le temps et l'espace"),
            ("D5", "D5.2", "Formuler une opinion argumentée"),
        ];
        for (ordre, (domaine, code, libelle)) in SOCLE.iter().enumerate() {
            let item = plan_creer_competence_item(CreerCompetenceItem {
                etablissement_id,
                domaine: (*domaine).to_string(),
                code: (*code).to_string(),
                libelle: (*libelle).to_string(),
                ordre: Some(ordre as i32),
            })?;
            self.competences.upsert_item(&item).await?;
        }
        let items = self.competences.list_items(etablissement_id, false).await?;
        for (i, item) in items.iter().enumerate() {
            let niveau = match i % 4 {
                0 => domain_eleve::NiveauMaitrise::TresBonne,
                1 | 2 => domain_eleve::NiveauMaitrise::Satisfaisante,
                _ => domain_eleve::NiveauMaitrise::Fragile,
            };
            let evaluation = EvaluationCompetence {
                id: Uuid::new_v4(),
                etablissement_id,
                eleve_id,
                item_id: item.id,
                periode_id,
                niveau,
                commentaire: (i == 0)
                    .then(|| "Participation orale remarquée en Potions.".to_string()),
                auteur_user_id: actor_user_id,
            };
            self.competences.upsert_evaluation(&evaluation).await?;
        }
        Ok(())
    }

    /// Crée / met à jour un item du référentiel de compétences (staff pédagogique).
    pub async fn creer_competence_item_for_actor(
        &self,
        role: &str,
        cmd: CreerCompetenceItem,
    ) -> Result<CompetenceItem, EntDbError> {
        // Socle 22, lot C0 (CD4) : action dédiée du catalogue (direction, administrateur). Un libellé modifié
        // change la lecture de tout l'historique des positionnements ; ni `matieres.gerer` ni `eleves.gerer` n'y suffisent.
        if !Self::peut_etablissement(role, Action::CompetencesReferentielsGerer) {
            return Err(EntDbError::Forbidden);
        }
        let item = plan_creer_competence_item(cmd)?;
        self.competences.upsert_item(&item).await?;
        Ok(item)
    }

    /// Référentiel de compétences de l'établissement (staff notes).
    pub async fn list_competences_items_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        inclure_inactifs: bool,
    ) -> Result<Vec<CompetenceItem>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.can_read_notes_staff()) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .competences
            .list_items(etablissement_id, inclure_inactifs)
            .await?)
    }

    /// Évalue (ou ré-évalue) un item du socle pour un élève sur une période.
    pub async fn evaluer_competence_for_actor(
        &self,
        role: &str,
        cmd: EvaluerCompetence,
    ) -> Result<EvaluationCompetence, EntDbError> {
        // D-017 : « competences.evaluer » et sa portée.
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !self
                .autoriser_eleve(
                    cmd.etablissement_id,
                    cmd.actor_user_id,
                    role,
                    Action::CompetencesEvaluer,
                    cmd.eleve_id,
                )
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let periode = self
            .notes
            .get_periode(cmd.etablissement_id, cmd.periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !periode.statut.autorise_appreciations() {
            return Err(DomainError::NoteAppreciationPeriodeFermee.into());
        }
        if self
            .competences
            .get_item(cmd.etablissement_id, cmd.item_id)
            .await?
            .is_none()
        {
            return Err(DomainError::CompetenceInvalide.into());
        }
        let planned = plan_evaluer_competence(cmd)?;
        self.competences.upsert_evaluation(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::COMPETENCE_EVALUEE.to_string(),
                aggregate: AggregateKind::Competence,
                aggregate_id: planned.item_id,
                eleve_id: Some(planned.eleve_id),
                payload: json!({
                    "periode_id": planned.periode_id,
                    "niveau": planned.niveau.as_str(),
                    "code_lsu": planned.niveau.code_lsu(),
                }),
                actor_user_id: Some(planned.auteur_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    /// Évaluations de compétences d'un élève (staff ou famille liée).
    pub async fn list_evaluations_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        periode_id: Option<Uuid>,
    ) -> Result<Vec<EvaluationLue>, EntDbError> {
        if !self
            .actor_can_read_notes(etablissement_id, user_id, role, eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        // Isolation tenant : un staff d'un autre établissement ne lit pas cet élève.
        self.eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let mut list = self
            .competences
            .list_evaluations_eleve_avec_periode(etablissement_id, eleve_id, periode_id)
            .await?;
        // V0 (D3b) : compétences visibles de la famille et de l'élève après publication seulement.
        if Self::role_famille_ou_eleve(role) {
            self.exiger_lecture_bulletins_famille(etablissement_id, user_id, role, eleve_id)
                .await?;
            let publiees = self
                .periodes_publiees_famille(etablissement_id, eleve_id)
                .await?;
            list.retain(|(p, _)| publiees.contains(p));
            self.figer_competences_publiees(etablissement_id, eleve_id, &mut list)
                .await?;
        }
        Ok(list.into_iter().map(|(_, e)| e).collect())
    }

    /// Publie le **livret de compétences** (PDF) — déposé côté famille + notifié.
    /// Refuse un livret vide : on n'officialise pas un document sans évaluation.
    ///
    /// **Plus exposé** (socle 22, lot C0, CD3) : la route `POST /eleves/{id}/livret-competences` répond 410. Cette
    /// fonction ne contrôle ni la période, ni la version, ni le droit du lien et notifie « tous les liens » à
    /// chaque appel : elle ne sert plus qu'au labo et aux scénarios de reprise, jamais à un geste d'utilisateur.
    /// Le livret revient avec le bilan périodique publié du socle 22 (lots C3 et C6).
    pub async fn publier_livret_competences_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        periode_id: Uuid,
        actor_user_id: Uuid,
    ) -> Result<EleveDocument, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let gestion = Self::role_can_manage_eleves(role) || parsed == Role::Cpe;
        if !gestion
            && !(parsed.is_staff()
                && self
                    .autoriser_eleve(
                        etablissement_id,
                        actor_user_id,
                        role,
                        Action::CompetencesEvaluer,
                        eleve_id,
                    )
                    .await?)
        {
            return Err(EntDbError::Forbidden);
        }
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let periode = self
            .notes
            .get_periode(etablissement_id, periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let evals = self
            .competences
            .list_evaluations_eleve(etablissement_id, eleve_id, Some(periode_id))
            .await?;
        if evals.is_empty() {
            return Err(DomainError::CompetenceInvalide.into());
        }
        let lignes: Vec<LigneLivretCompetence> = evals
            .iter()
            .map(|e| LigneLivretCompetence {
                domaine: e.domaine.clone(),
                item: e.item_libelle.clone(),
                niveau: Some(e.niveau),
                commentaire: e.commentaire.clone(),
            })
            .collect();
        let livret = LivretCompetences {
            eleve_prenom: eleve.prenom.clone(),
            eleve_nom: eleve.nom.clone(),
            classe: eleve.classe.clone(),
            periode_libelle: periode.libelle.clone(),
            periode_code: periode.code.clone(),
            date_document: today_utc(),
            lignes,
        };
        let bytes = render_livret_competences_pdf(
            &self.habillage_documents(etablissement_id).await?,
            &livret,
        );
        let key = format!(
            "{}-{eleve_id}",
            ObjectStore::key_for(
                etablissement_id,
                "livret-competences",
                Uuid::new_v4(),
                "pdf"
            )
        );
        self.stocker_objet(etablissement_id, &key, Some("application/pdf"), &bytes)
            .await?;
        let doc = self
            .deposer_document(DeposerDocument {
                etablissement_id,
                eleve_id,
                tiroir: DocTiroir::Famille,
                titre: format!(
                    "Livret de compétences {} — {} {}",
                    periode.libelle, eleve.prenom, eleve.nom
                ),
                code: Some(format!("LIVRET_{}", periode.code)),
                mime_type: Some("application/pdf".into()),
                storage_key: Some(key.clone()),
                confidentialite: DocConfidentialite::Standard,
                actor_user_id,
            })
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::COMPETENCE_EVALUEE.to_string(),
                aggregate: AggregateKind::Competence,
                aggregate_id: periode_id,
                eleve_id: Some(eleve_id),
                payload: json!({
                    "document_id": doc.id,
                    "storage_key": key,
                    "octets": bytes.len(),
                    "publication": "livret",
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        self.aviser_famille(
            etablissement_id,
            eleve_id,
            &crate::ntf::catalogue::LIVRET_PUBLIE,
            doc.id,
        )
        .await;
        Ok(doc)
    }

    /// Création d'un devoir par un acteur : rôle de saisie de notes et classe dans son
    /// périmètre (RF-04 g).
    pub async fn creer_devoir_for_actor(
        &self,
        role: &str,
        cmd: CreerDevoir,
    ) -> Result<Devoir, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !parsed.can_saisir_notes() {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_classe_dans_perimetre(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            &cmd.classe,
        )
        .await?;
        self.creer_devoir(cmd).await
    }

    pub async fn creer_devoir(&self, cmd: CreerDevoir) -> Result<Devoir, EntDbError> {
        let periode = self
            .notes
            .get_periode(cmd.etablissement_id, cmd.periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !periode.statut.autorise_saisie_notes() {
            return Err(DomainError::NotePeriodeFermee.into());
        }
        self.matieres
            .get(cmd.etablissement_id, cmd.matiere_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let devoir = plan_creer_devoir(cmd)?;
        self.notes.insert_devoir(&devoir).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: devoir.etablissement_id,
                type_name: types::DEVOIR_CREATED.to_string(),
                aggregate: AggregateKind::Devoir,
                aggregate_id: devoir.id,
                eleve_id: None,
                payload: json!({
                    "periode_id": devoir.periode_id,
                    "matiere_id": devoir.matiere_id,
                    "classe": devoir.classe,
                    "titre": devoir.titre,
                    "coef": devoir.coef,
                    "sur": devoir.sur,
                }),
                actor_user_id: devoir.created_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        Ok(devoir)
    }

    pub async fn get_devoir(
        &self,
        etablissement_id: Uuid,
        devoir_id: Uuid,
    ) -> Result<Option<Devoir>, EntDbError> {
        Ok(self.notes.get_devoir(etablissement_id, devoir_id).await?)
    }

    /// Liste des devoirs bornée au périmètre de l'acteur (RF-04 g) : un professeur ne
    /// voit que les devoirs de ses classes. Les routes utilisent cette variante.
    pub async fn list_devoirs_pour_acteur(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        periode_id: Uuid,
        classe: Option<&str>,
    ) -> Result<Vec<Devoir>, EntDbError> {
        let mut devoirs = self
            .list_devoirs_for_actor(etablissement_id, role, periode_id, classe)
            .await?;
        if let Some(cl) = self
            .classes_dans_perimetre(etablissement_id, actor_user_id, role)
            .await?
        {
            devoirs.retain(|d| cl.contains(d.classe.trim()));
        }
        Ok(devoirs)
    }

    pub async fn list_devoirs_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        periode_id: Uuid,
        classe: Option<&str>,
    ) -> Result<Vec<Devoir>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(parsed.can_saisir_notes()
            || Self::role_can_manage_eleves(role)
            || parsed.can_read_all_eleves())
        {
            return Err(EntDbError::Forbidden);
        }
        self.notes
            .get_periode(etablissement_id, periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        Ok(self
            .notes
            .list_devoirs_periode(etablissement_id, periode_id, classe)
            .await?)
    }

    /// Devoirs de la classe de l'élève (lecture famille / face élève).
    pub async fn list_devoirs_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        periode_id: Uuid,
    ) -> Result<Vec<Devoir>, EntDbError> {
        if !self
            .actor_can_read_notes(etablissement_id, actor_user_id, role, eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.notes
            .get_periode(etablissement_id, periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let Some(classe) = eleve
            .classe
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return Ok(Vec::new());
        };
        Ok(self
            .notes
            .list_devoirs_periode(etablissement_id, periode_id, Some(classe))
            .await?)
    }

    /// Saisie d'une note par un acteur (socle 1, B1) : un professeur ne note que
    /// ses élèves ; les autres rôles autorisés à saisir gardent l'établissement.
    pub async fn saisir_note_for_actor(
        &self,
        role: &str,
        cmd: SaisirNote,
    ) -> Result<Note, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        // D-017 : « notes.saisir » et sa portée (professeur : ses classes par défaut).
        if !parsed.is_staff()
            || !self
                .autoriser_eleve(
                    cmd.etablissement_id,
                    cmd.auteur_user_id,
                    role,
                    Action::NotesSaisir,
                    cmd.eleve_id,
                )
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.saisir_note(cmd).await
    }

    /// **Voie d'amorçage** (labo, tests) : une note saisie à l'ancienne mode est écrite dans l'archive
    /// `ent_note_archive` ; `eva_reprendre_existant` la verse ensuite dans `eva_*`, seule source des lectures (V3b).
    /// Aucune route de production ne l'appelle. Une note « libre » (sans devoir) reçoit son propre devoir d'archive,
    /// afin d'être reprise et lue comme une évaluation à un seul résultat.
    pub async fn saisir_note(&self, cmd: SaisirNote) -> Result<Note, EntDbError> {
        if cmd.sur <= 0.0 || cmd.valeur < 0.0 || cmd.valeur > cmd.sur {
            return Err(EntDbError::NoteInvalide);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.matieres
            .get(cmd.etablissement_id, cmd.matiere_id)
            .await?
            .ok_or(DomainError::NotFound)?;

        let mut periode_id = cmd.periode_id;
        let mut matiere_id = cmd.matiere_id;
        let mut sur = cmd.sur;
        let mut libelle = cmd.libelle.clone();

        if let Some(devoir_id) = cmd.devoir_id {
            let devoir = self
                .notes
                .get_devoir_archive(cmd.etablissement_id, devoir_id)
                .await?
                .ok_or(DomainError::DevoirIntrouvable)?;
            // S2-7 : un devoir de grille (rattaché à un service) se saisit par la grille,
            // qui contrôle le service, l'effectif et le verrou.
            let (grille,): (bool,) = sqlx::query_as(
                "SELECT service_id IS NOT NULL FROM ent_devoir_archive WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(cmd.etablissement_id)
            .bind(devoir_id)
            .fetch_one(&mut *TenantTx::begin(&self.pool, cmd.etablissement_id).await?)
            .await?;
            if grille {
                return Err(EntDbError::ConflitDossier(
                    "devoir de grille : saisir depuis la grille",
                ));
            }
            periode_id = Some(devoir.periode_id);
            matiere_id = devoir.matiere_id;
            sur = devoir.sur;
            if libelle.is_none() {
                libelle = Some(devoir.titre.clone());
            }
        }

        if let Some(pid) = periode_id {
            let periode = self
                .notes
                .get_periode(cmd.etablissement_id, pid)
                .await?
                .ok_or(DomainError::NotFound)?;
            if !periode.statut.autorise_saisie_notes() {
                return Err(DomainError::NotePeriodeFermee.into());
            }
        }

        let mut devoir_id = cmd.devoir_id;
        if devoir_id.is_none() {
            // Note libre : un devoir d'archive à un résultat (classe de l'élève, période et matière connues).
            let classe: Option<String> = sqlx::query_scalar(
                "SELECT classe FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(cmd.etablissement_id)
            .bind(cmd.eleve_id)
            .fetch_optional(&mut *TenantTx::begin(&self.pool, cmd.etablissement_id).await?)
            .await?
            .flatten();
            if let (Some(classe), Some(pid)) = (classe.filter(|c| !c.trim().is_empty()), periode_id)
            {
                let libre = Devoir {
                    id: Uuid::new_v4(),
                    etablissement_id: cmd.etablissement_id,
                    periode_id: pid,
                    matiere_id,
                    classe,
                    titre: libelle.clone().unwrap_or_else(|| "Note".to_string()),
                    date_devoir: cmd.date_note,
                    coef: 1.0,
                    sur,
                    created_by_user_id: Some(cmd.auteur_user_id),
                };
                self.notes.insert_devoir(&libre).await?;
                devoir_id = Some(libre.id);
            }
        }
        let note = Note {
            id: Uuid::new_v4(),
            etablissement_id: cmd.etablissement_id,
            eleve_id: cmd.eleve_id,
            matiere_id,
            valeur: cmd.valeur,
            sur,
            date_note: cmd.date_note,
            auteur_user_id: cmd.auteur_user_id,
            libelle,
            devoir_id,
            periode_id,
        };
        self.notes.insert(&note).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: note.etablissement_id,
                type_name: types::NOTE_SAISIE.to_string(),
                aggregate: AggregateKind::Note,
                aggregate_id: note.id,
                eleve_id: Some(note.eleve_id),
                // V0 (D1, R-V17) : jamais la valeur de la note dans un événement.
                payload: json!({
                    "matiere_id": note.matiere_id,
                    "date_note": note.date_note.to_string(),
                    "devoir_id": note.devoir_id,
                    "periode_id": note.periode_id,
                }),
                actor_user_id: Some(note.auteur_user_id.to_string()),
            })
            .await?;
        Ok(note)
    }

    pub async fn notes_for_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<Note>, EntDbError> {
        Ok(self
            .notes
            .list_for_eleve(etablissement_id, eleve_id)
            .await?)
    }

    /// Moyenne d'une matière pour un élève sur une période de notes : **moteur unique** (V2), évaluations
    /// publiées seulement (lecture destinée à une famille, à un élève ou à l'application mobile).
    pub async fn moyenne_matiere(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        periode_id: Uuid,
        matiere_id: Uuid,
    ) -> Result<Option<MoyenneMatiere>, EntDbError> {
        Ok(self
            .moyennes_eleve_periode(etablissement_id, eleve_id, periode_id)
            .await?
            .into_iter()
            .find(|m| m.matiere_id == matiere_id))
    }

    /// Moyennes par matière d'un élève sur une période de notes (V3b : calculées par le moteur unique de V2, la
    /// même valeur que la grille, le relevé, le bulletin et le conseil ; seules les évaluations PUBLIÉES comptent).
    pub async fn moyennes_eleve_periode(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        periode_id: Uuid,
    ) -> Result<Vec<MoyenneMatiere>, EntDbError> {
        let periode = self.eva_periode(etablissement_id, periode_id).await?;
        // La période du référentiel est celle de la périodisation de la classe de l'élève.
        let Some(classe) = self
            .eva_classe_eleve(
                etablissement_id,
                eleve_id,
                periode.date_debut,
                periode.date_fin,
            )
            .await?
        else {
            return Ok(Vec::new());
        };
        let Some(periode_eva) = self
            .eva_periode_pour_classe(etablissement_id, periode_id, classe)
            .await?
        else {
            return Ok(Vec::new());
        };
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
        let r = crate::evaluations_v1::moyennes_tx(
            &mut tx,
            etablissement_id,
            eleve_id,
            periode_eva,
            true,
        )
        .await?;
        tx.commit().await?;
        Ok(r.matieres
            .iter()
            .filter(|m| !m.sans_matiere)
            .filter_map(|m| {
                m.moyenne.affichee_m.map(|a| MoyenneMatiere {
                    matiere_id: m.matiere_id,
                    periode_id,
                    moyenne_sur_20: a as f64 / 1000.0,
                })
            })
            .collect())
    }

    pub fn role_can_faire_appel(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_faire_appel())
            .unwrap_or(false)
    }

    pub(crate) fn repo_appels(&self) -> &PgAppelRepo {
        &self.appels
    }

    pub(crate) fn repo_edt(&self) -> &PgEdtRepo {
        &self.edt
    }

    pub(crate) fn repo_auth(&self) -> &PgAuthRepo {
        &self.auth
    }

    /// Droits d'appel de l'acteur selon le moteur D-017 (socle 12, AS1, DA-18) : `faire` =
    /// `appel.faire` (qu'`appel.faire_tout` inclut) ; `tout` = `appel.faire_tout` (supervision :
    /// remplacement, CPE, direction). Plus aucun rôle codé en dur : un rôle libre « AED » peut
    /// recevoir `appel.faire` pour ses permanences.
    pub(crate) async fn droits_appel(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<DroitsAppel, EntDbError> {
        let droits = self
            .droits_effectifs(etablissement_id, acteur, role)
            .await?;
        let a = |x: Action| {
            droits
                .iter()
                .any(|d| d.action == x && d.portee == ent_auth::Portee::Etablissement)
        };
        let tout = a(Action::AppelFaireTout);
        Ok(DroitsAppel {
            faire: tout || a(Action::AppelFaire),
            tout,
        })
    }

    /// Règle d'accès à un appel de cours : titulaire du créneau (sans remplaçant ce jour),
    /// remplaçant désigné par l'exception du jour, ou supervision (`appel.faire_tout`).
    pub(crate) fn autoriser_acteur_appel(
        creneau: &EdtCreneau,
        exception: Option<&EdtException>,
        acteur_user_id: Uuid,
        supervision: bool,
    ) -> Result<(), EntDbError> {
        let remplacant = exception.and_then(|e| e.remplacant_user_id);
        let est_remplacant = remplacant.is_some_and(|r| r == acteur_user_id);
        let est_titulaire = creneau.prof_user_id == acteur_user_id && remplacant.is_none();
        if est_titulaire || est_remplacant || supervision {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Contrôle d'accès à un appel **existant** (ouverture, lecture, pointage, validation) :
    /// supervision, délégué de la séance (AS-105), intervenant du créneau ou, pour une activité sans
    /// créneau (permanence, étude…), l'auteur de l'appel.
    pub(crate) async fn autoriser_acces_appel(
        &self,
        appel: &Appel,
        acteur_user_id: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        let d = self
            .droits_appel(appel.etablissement_id, acteur_user_id, role)
            .await?;
        if !d.faire {
            return Err(EntDbError::Forbidden);
        }
        if d.tout {
            return Ok(());
        }
        let delegue: Option<(Option<Uuid>,)> = sqlx::query_as(
            "SELECT delegue_a FROM ent_appel WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(appel.etablissement_id)
        .bind(appel.id)
        .fetch_optional(&mut *TenantTx::begin(&self.pool, appel.etablissement_id).await?)
        .await?;
        if delegue.and_then(|(d,)| d) == Some(acteur_user_id) {
            return Ok(());
        }
        let Some(creneau_id) = appel.creneau_id else {
            return if appel.auteur_user_id == acteur_user_id {
                Ok(())
            } else {
                Err(EntDbError::Forbidden)
            };
        };
        let Some(creneau) = self.edt.get(appel.etablissement_id, creneau_id).await? else {
            return Err(EntDbError::Forbidden);
        };
        let exception = self
            .edt
            .get_exception(appel.etablissement_id, creneau_id, appel.jour)
            .await?;
        Self::autoriser_acteur_appel(&creneau, exception.as_ref(), acteur_user_id, false)
    }

    pub async fn creer_edt_creneau(&self, c: EdtCreneau) -> Result<EdtCreneau, EntDbError> {
        if c.classe.trim().is_empty() || c.matiere_libelle.trim().is_empty() {
            return Err(EntDbError::AppelInvalide);
        }
        if !(1..=7).contains(&c.jour_semaine) || c.heure_fin <= c.heure_debut {
            return Err(EntDbError::AppelInvalide);
        }
        self.edt.insert(&c).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: c.etablissement_id,
                type_name: types::EDT_CRENEAU_CREATED.to_string(),
                aggregate: AggregateKind::Edt,
                aggregate_id: c.id,
                eleve_id: None,
                payload: json!({
                    "classe": c.classe,
                    "matiere": c.matiere_libelle,
                    "prof_user_id": c.prof_user_id.to_string(),
                    "jour_semaine": c.jour_semaine,
                    "semaine_ab": c.semaine_ab.as_str(),
                }),
                actor_user_id: None,
            })
            .await?;
        Ok(c)
    }

    /// Filtre A/B : sans calendrier, seuls les créneaux `toutes` restent visibles.
    pub(crate) async fn filtrer_creneaux_semaine_ab(
        &self,
        etablissement_id: Uuid,
        jour: NaiveDate,
        list: Vec<EdtCreneau>,
    ) -> Result<Vec<EdtCreneau>, EntDbError> {
        let cal = self.edt.get_calendrier_ab(etablissement_id).await?;
        let Some(cal) = cal else {
            return Ok(list
                .into_iter()
                .filter(|c| c.semaine_ab == EdtSemaineAb::Toutes)
                .collect());
        };
        let ab = semaine_ab_au_jour(cal.reference_lundi, jour);
        Ok(list
            .into_iter()
            .filter(|c| creneau_actif_semaine(c.semaine_ab, ab))
            .collect())
    }

    pub async fn list_edt_creneaux_jour(
        &self,
        etablissement_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<EdtCreneau>, EntDbError> {
        // Vacances, férié, pont, fermeture : aucun cours, donc aucun appel attendu ni compté comme manquant.
        if self.jour_sans_cours(etablissement_id, jour).await? {
            return Ok(Vec::new());
        }
        let list = self.edt.list_pour_jour(etablissement_id, jour).await?;
        self.filtrer_creneaux_semaine_ab(etablissement_id, jour, list)
            .await
    }

    /// Jour fermé par une période de vacances ou un événement du calendrier. Les week-ends et les jours hors
    /// année ne sont pas jugés ici : la grille de l'emploi du temps s'en charge.
    async fn jour_sans_cours(&self, etab: Uuid, jour: NaiveDate) -> Result<bool, EntDbError> {
        use crate::structure_calendrier::{calendrier, Cible};
        if jour_est_ferme(&self.vacances.list_couvrant(etab, jour).await?, jour) {
            return Ok(true);
        }
        let mut tx = crate::TenantTx::begin(self.pool(), etab).await?;
        let cible = Cible {
            site_id: None,
            niveau_id: None,
            classe_id: None,
            groupe_id: None,
        };
        let j = calendrier::jour(&mut tx, etab, jour, &cible).await?;
        Ok(!j.ouvre && !matches!(j.type_jour.as_str(), "non_travaille" | "hors_annee"))
    }

    /// EDT de l'élève au jour J (classe entière et ses groupes) — staff, parent lié ou élève.
    /// Jour fermé : aucun cours (jugé par `list_edt_creneaux_jour`), comme dans la vue semaine.
    pub async fn list_edt_eleve_jour_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<EdtCreneau>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = parsed.is_staff();
        if !staff && !matches!(parsed, Role::Parent | Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        if matches!(parsed, Role::Parent)
            && !self
                .foyers
                .rubrique_ouverte(etablissement_id, actor_user_id, eleve_id, "emploi_du_temps")
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        // D2 (socle 10 T0, D-022) : un professeur ne lit que l'EDT des élèves qu'il suit.
        if matches!(parsed, Role::Prof)
            && !self
                .prof_suit_eleve(etablissement_id, actor_user_id, eleve_id)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if matches!(parsed, Role::Eleve) {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // Sans classe (étudiant de prépa, élève pas encore affecté) : ses seuls groupes, pas une erreur.
        let classe = eleve.classe;
        // Un créneau de groupe (spécialité, LV2…) suit l'appartenance au groupe, qui peut réunir
        // plusieurs classes ; un créneau sans groupe suit la classe.
        let (_, groupes) = self
            .edt_cibles_eleve(etablissement_id, eleve_id, jour)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let groupes_creneaux: std::collections::HashMap<Uuid, Uuid> =
            sqlx::query_as::<_, (Uuid, Uuid)>(
                "SELECT id, groupe_id FROM ent_edt_creneau
                  WHERE etablissement_id = $1 AND groupe_id IS NOT NULL",
            )
            .bind(etablissement_id)
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .collect();
        // Socle 39, ST7 : en stage, l'élève n'a pas cours.
        let en_stage: bool = sqlx::query_scalar("SELECT ent_eleve_en_stage($1, $2, $3)")
            .bind(etablissement_id)
            .bind(eleve_id)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await?;
        // STG-159 : accueilli au lycée faute de lieu, il suit la classe d'accueil (ou rien).
        let accueil: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT c.code FROM ent_stage_accueil_interne a
               LEFT JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
              WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.retire_le IS NULL AND $3 BETWEEN a.du AND a.au",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        if en_stage {
            return Ok(Vec::new());
        }
        let (classe, groupes) = match accueil {
            Some((hote,)) => (hote, Default::default()),
            None => (classe, groupes),
        };
        let list = self
            .list_edt_creneaux_jour(etablissement_id, jour)
            .await?
            .into_iter()
            .filter(|c| match groupes_creneaux.get(&c.id) {
                Some(g) => groupes.contains(g),
                None => classe
                    .as_deref()
                    .is_some_and(|k| c.classe.eq_ignore_ascii_case(k)),
            })
            .collect();
        Ok(list)
    }

    pub async fn configurer_edt_calendrier_ab_for_actor(
        &self,
        role: &str,
        cmd: ConfigurerEdtCalendrierAb,
    ) -> Result<EdtCalendrierAb, EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        let cal = plan_configurer_edt_calendrier_ab(cmd)?;
        self.edt.upsert_calendrier_ab(&cal).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: cal.etablissement_id,
                type_name: types::EDT_CALENDRIER_AB.to_string(),
                aggregate: AggregateKind::Edt,
                aggregate_id: cal.etablissement_id,
                eleve_id: None,
                payload: json!({
                    "reference_lundi": cal.reference_lundi.to_string(),
                }),
                actor_user_id: Some(cal.created_by_user_id.to_string()),
            })
            .await?;
        Ok(cal)
    }

    pub async fn get_edt_calendrier_ab(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Option<EdtCalendrierAb>, EntDbError> {
        if !Self::role_can_manage_edt(role) && !Self::role_can_faire_appel(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.edt.get_calendrier_ab(etablissement_id).await?)
    }

    pub fn role_can_manage_edt(role: &str) -> bool {
        Self::peut_etablissement(role, Action::EdtGerer)
    }

    /// D3 (socle 10) : motif interne d'une absence ou d'une exception d'EDT (souvent médical) — lu
    /// par la direction et l'administrateur seulement ; jamais par un professeur, un CPE ou le
    /// secrétariat, même s'ils gèrent l'emploi du temps.
    pub fn role_voit_motifs_edt(role: &str) -> bool {
        matches!(Role::parse(role), Some(Role::Admin | Role::Direction))
    }

    /// Route historique `POST /edt/exceptions` (AR-08, AR-14, AR-18). **Aucune écriture propre** :
    /// elle ne fait que valider la forme de la demande puis appelle les commandes de
    /// `edt_remplacement.rs`, qui contrôlent la disponibilité du remplaçant (rôle, absence,
    /// chevauchement, indisponibilité) dans la transaction, posent la délégation d'un jour, révoquent
    /// celle d'un remplaçant précédent, synchronisent la séance et gardent le lien absence → séance.
    /// Le motif libre n'est plus conservé : il n'est ni recopié ni relu (AR-02, R-AP1).
    pub async fn poser_edt_exception_for_actor(
        &self,
        role: &str,
        cmd: PoserEdtException,
    ) -> Result<EdtException, EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        let creneau = self
            .edt
            .get(cmd.etablissement_id, cmd.creneau_id)
            .await?
            .ok_or(EntDbError::AppelInvalide)?;
        if creneau.jour_semaine != jour_semaine_iso(cmd.jour) {
            return Err(DomainError::EdtExceptionInvalide.into());
        }
        if cmd.kind == EdtExceptionKind::Remplacement {
            if let Some(rid) = cmd.remplacant_user_id {
                if rid == creneau.prof_user_id {
                    return Err(DomainError::EdtExceptionInvalide.into());
                }
            }
        }
        // Valide la forme (type, remplaçant requis, salle) comme avant.
        let (etab, creneau_id, jour, actor) = (
            cmd.etablissement_id,
            cmd.creneau_id,
            cmd.jour,
            cmd.actor_user_id,
        );
        let ex = plan_poser_edt_exception(cmd)?;
        let acteur = crate::ref_commun::Acteur {
            etablissement_id: etab,
            user_id: actor,
            role,
        };
        match ex.kind {
            EdtExceptionKind::Remplacement => {
                let remplacant = ex
                    .remplacant_user_id
                    .ok_or(DomainError::EdtExceptionInvalide)?;
                self.edt_organiser_remplacement(
                    &acteur,
                    &crate::edt_remplacement::CmdRemplacement {
                        creneau_id,
                        jour,
                        remplacant_user_id: remplacant,
                        absence_rh_id: None,
                        nouvelle_salle: None,
                    },
                )
                .await?;
            }
            EdtExceptionKind::Annulation => {
                self.edt_annuler_seance(&acteur, creneau_id, jour, None)
                    .await?;
            }
            EdtExceptionKind::ChangementSalle => {
                let salle = ex.nouvelle_salle.clone().unwrap_or_default();
                self.edt_changer_salle(&acteur, creneau_id, jour, &salle)
                    .await?;
            }
        }
        let mut pose = self
            .edt
            .get_exception(etab, creneau_id, jour)
            .await?
            .ok_or(EntDbError::AppelInvalide)?;
        pose.motif = String::new();
        // Socle 12 (DA-09, R-AS12) : une séance annulée APRÈS son appel neutralise les constats
        // (absences retirées, démenti), au lieu de continuer à compter.
        if ex.kind == EdtExceptionKind::Annulation {
            self.neutraliser_appel_seance(etab, creneau_id, jour, "annulation_seance", Some(actor))
                .await?;
        }
        Ok(pose)
    }

    /// Import CSV EDT — `format` = `native` (UUID prof) ou `pronote` (e-mail enseignant).
    /// dry_run = détection conflits sans écriture ; apply = crée les créneaux.
    pub async fn importer_edt_csv_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        csv: &str,
        dry_run: bool,
    ) -> Result<EdtImportReport, EntDbError> {
        self.importer_edt_csv_format_for_actor(
            etablissement_id,
            role,
            actor_user_id,
            csv,
            dry_run,
            "native",
        )
        .await
    }

    /// D9 : tous les identifiants sont membres de l'établissement, sinon « prof_user_id invalide »
    /// (même message qu'un identifiant mal formé : aucune fuite d'existence d'un compte étranger).
    async fn exiger_membres_etablissement(
        &self,
        etablissement_id: Uuid,
        ids: &[Uuid],
    ) -> Result<(), EntDbError> {
        let mut uniques: Vec<Uuid> = ids.to_vec();
        uniques.sort();
        uniques.dedup();
        if uniques.is_empty() {
            return Ok(());
        }
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(DISTINCT user_id) FROM ent_membership
              WHERE etablissement_id = $1 AND user_id = ANY($2)",
        )
        .bind(etablissement_id)
        .bind(&uniques)
        .fetch_one(&mut *crate::tenant_tx::TenantTx::begin(self.pool(), etablissement_id).await?)
        .await
        .map_err(|e| EntDbError::Domain(crate::pg_err::map_sqlx("edt_import", e)))?;
        if n as usize != uniques.len() {
            return Err(EdtImportParseError::Prof.into());
        }
        Ok(())
    }

    pub async fn importer_edt_csv_format_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        csv: &str,
        dry_run: bool,
        format: &str,
    ) -> Result<EdtImportReport, EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        let format = format.trim().to_ascii_lowercase();
        let lines = if matches!(
            format.as_str(),
            "pronote" | "pronote_csv" | "export_pronote"
        ) {
            let raw = parse_edt_pronote_csv(csv)?;
            let mut cache: std::collections::HashMap<String, Option<Uuid>> =
                std::collections::HashMap::new();
            let mut resolved = Vec::with_capacity(raw.len());
            for line in &raw {
                let uid = if let Some(cached) = cache.get(&line.prof_email) {
                    *cached
                } else {
                    let found = self
                        .auth
                        .find_member_id_by_email(etablissement_id, &line.prof_email)
                        .await
                        .map_err(EntDbError::Auth)?;
                    cache.insert(line.prof_email.clone(), found);
                    found
                };
                let Some(prof_user_id) = uid else {
                    continue;
                };
                resolved.push(EdtImportLigne {
                    index: line.index,
                    classe: line.classe.clone(),
                    matiere_libelle: line.matiere_libelle.clone(),
                    prof_user_id,
                    jour_semaine: line.jour_semaine,
                    heure_debut: line.heure_debut,
                    heure_fin: line.heure_fin,
                    salle: line.salle.clone(),
                    semaine_ab: line.semaine_ab,
                });
            }
            let inconnus = raw
                .iter()
                .map(|l| l.prof_email.as_str())
                .filter(|e| cache.get(*e) == Some(&None));
            if let Some(liste) = domain_eleve::liste_courte(inconnus) {
                return Err(EdtImportParseError::ProfInconnu(liste).into());
            }
            resolved
        } else {
            parse_edt_import_csv(csv)?
        };
        // Une classe inconnue serait créée sans bruit par la base (« 6 A » à côté de « 6A ») :
        // refusée dès que l'année courante a ses classes.
        let classes: Vec<String> = sqlx::query_scalar(
            "SELECT c.code FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND a.courante AND c.archivee_le IS NULL",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await?;
        if !classes.is_empty() {
            let inconnues = lines
                .iter()
                .map(|l| l.classe.as_str())
                .filter(|c| !classes.iter().any(|k| k == c));
            if let Some(liste) = domain_eleve::liste_courte(inconnues) {
                return Err(EdtImportParseError::ClasseInconnue(liste).into());
            }
        }
        // D9 (socle 10 T0) : chaque professeur importé est membre de CET établissement.
        let profs: Vec<Uuid> = lines.iter().map(|l| l.prof_user_id).collect();
        self.exiger_membres_etablissement(etablissement_id, &profs)
            .await?;
        let existing_creneaux = self.edt.list_all(etablissement_id).await?;
        let existing: Vec<EdtImportLigne> = existing_creneaux
            .iter()
            .map(|c| EdtImportLigne {
                index: usize::MAX,
                classe: c.classe.clone(),
                matiere_libelle: c.matiere_libelle.clone(),
                prof_user_id: c.prof_user_id,
                jour_semaine: c.jour_semaine,
                heure_debut: c.heure_debut,
                heure_fin: c.heure_fin,
                salle: c.salle.clone(),
                semaine_ab: c.semaine_ab,
            })
            .collect();
        let (lines, deja_presents) = domain_eleve::lignes_nouvelles(lines, &existing);
        let mut report = detect_conflits_edt(&lines, &existing);
        report.messages = domain_eleve::decrire_conflits(&report, &lines);
        report.lines += deja_presents;
        report.deja_presents = deja_presents;
        let mut applied = 0usize;
        if !dry_run {
            if !report.conflicts.is_empty() {
                return Err(EntDbError::EdtImportConflicts);
            }
            for line in &lines {
                let c = EdtCreneau {
                    id: Uuid::new_v4(),
                    etablissement_id,
                    classe: line.classe.clone(),
                    matiere_id: None,
                    matiere_libelle: line.matiere_libelle.clone(),
                    prof_user_id: line.prof_user_id,
                    jour_semaine: line.jour_semaine,
                    heure_debut: line.heure_debut,
                    heure_fin: line.heure_fin,
                    salle: line.salle.clone(),
                    site: String::new(),
                    semaine_ab: line.semaine_ab,
                };
                self.edt.insert(&c).await?;
                applied += 1;
            }
            let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
            crate::edt_versions::lier_creneaux_aux_cours(&mut tx, etablissement_id).await?;
            tx.commit().await?;
        }
        let import_id = Uuid::new_v4();
        let report_json = json!({
            "lines": report.lines,
            "ok_count": if dry_run { report.ok_count } else { applied },
            "conflicts": report.conflicts.iter().map(|c| json!({
                "kind": match c.kind {
                    domain_eleve::EdtConflictKind::ProfDouble => "prof_double",
                    domain_eleve::EdtConflictKind::SalleDouble => "salle_double",
                    domain_eleve::EdtConflictKind::ClasseDouble => "classe_double",
                },
                "ligne_a": c.ligne_a,
                "ligne_b": c.ligne_b,
                "detail": c.detail,
            })).collect::<Vec<_>>(),
            "dry_run": dry_run,
            "applied": applied,
            "format": format,
        });
        self.edt
            .insert_import_journal(
                import_id,
                etablissement_id,
                dry_run,
                report.lines as i32,
                applied as i32,
                report.conflicts.len() as i32,
                report_json,
                actor_user_id,
            )
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::EDT_IMPORT.to_string(),
                aggregate: AggregateKind::Edt,
                aggregate_id: import_id,
                eleve_id: None,
                payload: json!({
                    "dry_run": dry_run,
                    "lines": report.lines,
                    "conflicts": report.conflicts.len(),
                    "applied": applied,
                    "format": format,
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        let mut out = report;
        if !dry_run {
            out.ok_count = applied;
        }
        Ok(out)
    }

    pub async fn count_edt_imports(&self, etablissement_id: Uuid) -> Result<i64, EntDbError> {
        Ok(self.edt.count_imports(etablissement_id).await?)
    }

    /// Mini-solveur greedy : place des demandes sur la grille défaut (ou slots fournis).
    /// `apply=true` crée les créneaux placés (refuse s'il reste des unplaced).
    pub async fn resoudre_edt_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        demandes: Vec<EdtDemande>,
        dry_run: bool,
    ) -> Result<EdtSolveReport, EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        if demandes.is_empty() {
            return Err(EdtImportParseError::Empty.into());
        }
        // D9 (socle 10 T0) : chaque professeur demandé est membre de CET établissement.
        let profs: Vec<Uuid> = demandes.iter().map(|d| d.prof_user_id).collect();
        self.exiger_membres_etablissement(etablissement_id, &profs)
            .await?;
        let existing_creneaux = self.edt.list_all(etablissement_id).await?;
        let existing: Vec<EdtImportLigne> = existing_creneaux
            .iter()
            .map(|c| EdtImportLigne {
                index: usize::MAX,
                classe: c.classe.clone(),
                matiere_libelle: c.matiere_libelle.clone(),
                prof_user_id: c.prof_user_id,
                jour_semaine: c.jour_semaine,
                heure_debut: c.heure_debut,
                heure_fin: c.heure_fin,
                salle: c.salle.clone(),
                semaine_ab: c.semaine_ab,
            })
            .collect();
        let slots = grille_edt_defaut();
        let soft: Vec<EdtContrainteSoft> = self
            .edt_contraintes
            .list(etablissement_id)
            .await?
            .into_iter()
            .map(|c| EdtContrainteSoft {
                kind: c.kind.as_str(),
                prof_user_id: c.prof_user_id,
                salle_code: c.salle_code,
                jour_semaine: c.jour_semaine,
                heure_debut: c.heure_debut,
                heure_fin: c.heure_fin,
            })
            .collect();
        let report = solve_edt_greedy_soft(&demandes, &slots, &existing, &soft);
        if !dry_run {
            if !report.unplaced.is_empty() {
                return Err(EntDbError::EdtImportConflicts);
            }
            for line in &report.placed {
                let c = EdtCreneau {
                    id: Uuid::new_v4(),
                    etablissement_id,
                    classe: line.classe.clone(),
                    matiere_id: None,
                    matiere_libelle: line.matiere_libelle.clone(),
                    prof_user_id: line.prof_user_id,
                    jour_semaine: line.jour_semaine,
                    heure_debut: line.heure_debut,
                    heure_fin: line.heure_fin,
                    salle: line.salle.clone(),
                    site: String::new(),
                    semaine_ab: line.semaine_ab,
                };
                self.edt.insert(&c).await?;
            }
        }
        let import_id = Uuid::new_v4();
        let report_json = json!({
            "placed": report.placed.len(),
            "unplaced": report.unplaced.len(),
            "dry_run": dry_run,
            "format": "solver_greedy",
        });
        self.edt
            .insert_import_journal(
                import_id,
                etablissement_id,
                dry_run,
                demandes.len() as i32,
                if dry_run {
                    0
                } else {
                    report.placed.len() as i32
                },
                report.unplaced.len() as i32,
                report_json,
                actor_user_id,
            )
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::EDT_IMPORT.to_string(),
                aggregate: AggregateKind::Edt,
                aggregate_id: import_id,
                eleve_id: None,
                payload: json!({
                    "format": "solver_greedy",
                    "dry_run": dry_run,
                    "placed": report.placed.len(),
                    "unplaced": report.unplaced.len(),
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(report)
    }

    pub async fn list_edt_exceptions_jour(
        &self,
        etablissement_id: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<EdtException>, EntDbError> {
        let gere = Self::role_can_manage_edt(role);
        if !gere && !Self::role_can_faire_appel(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut liste = self
            .edt
            .list_exceptions_jour(etablissement_id, jour)
            .await?;
        // AR-02 / D3 (socle 10) : le motif libre d'une exception (« maladie »…) est interne ; il n'est lu
        // que par le cercle habilité (direction, administrateur). Un professeur qui fait l'appel, un CPE ou
        // le secrétariat apprennent l'exception, jamais son motif. Une seule règle pour les deux défauts.
        if !Self::role_voit_motifs_edt(role) {
            for e in &mut liste {
                e.motif = String::new();
            }
        }
        Ok(liste)
    }

    /// Créneaux du jour en tenant compte des exceptions (annulation filtrée).
    pub async fn list_mes_creneaux(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<EdtCreneau>, EntDbError> {
        // Élève : même surface « mon EDT du jour » que /eleves/{id}/edt (pas l’appel).
        if Role::parse(role) == Some(Role::Eleve) {
            let Some(eleve_id) = self.eleve_id_for_compte(etablissement_id, user_id).await? else {
                return Err(EntDbError::Forbidden);
            };
            if self.jour_sans_cours(etablissement_id, jour).await? {
                return Ok(Vec::new());
            }
            return self
                .list_edt_eleve_jour_for_actor(etablissement_id, role, user_id, eleve_id, jour)
                .await;
        }
        if !Self::role_can_faire_appel(role) {
            return Err(EntDbError::Forbidden);
        }
        // Vacances, fériés, journées banalisées : la grille hebdomadaire ne s'applique pas.
        if self.jour_sans_cours(etablissement_id, jour).await? {
            return Ok(Vec::new());
        }
        let exceptions = self
            .edt
            .list_exceptions_jour(etablissement_id, jour)
            .await?;
        let annules: std::collections::HashSet<Uuid> = exceptions
            .iter()
            .filter(|e| e.kind == EdtExceptionKind::Annulation)
            .map(|e| e.creneau_id)
            .collect();
        let remplacements: std::collections::HashMap<Uuid, Uuid> = exceptions
            .iter()
            .filter(|e| e.kind == EdtExceptionKind::Remplacement)
            .filter_map(|e| e.remplacant_user_id.map(|r| (e.creneau_id, r)))
            .collect();

        let parsed = Role::parse(role);
        let mut list = if parsed == Some(Role::Prof) {
            let mut own = self
                .edt
                .list_pour_prof_jour(etablissement_id, user_id, jour)
                .await?;
            // Titulaire remplacé ce jour → créneau retiré de sa liste.
            own.retain(|c| !matches!(remplacements.get(&c.id), Some(r) if *r != user_id));
            // Remplaçant nominatif → créneau ajouté.
            let tous = self.edt.list_pour_jour(etablissement_id, jour).await?;
            for c in tous {
                if remplacements.get(&c.id) == Some(&user_id) && !own.iter().any(|x| x.id == c.id) {
                    own.push(c);
                }
            }
            own
        } else {
            self.edt.list_pour_jour(etablissement_id, jour).await?
        };
        list.retain(|c| !annules.contains(&c.id));
        // Appliquer salle effective
        for c in &mut list {
            if let Some(ex) = exceptions
                .iter()
                .find(|e| e.creneau_id == c.id && e.kind == EdtExceptionKind::ChangementSalle)
            {
                if let Some(ref s) = ex.nouvelle_salle {
                    c.salle = Some(s.clone());
                }
            }
        }
        self.filtrer_creneaux_semaine_ab(etablissement_id, jour, list)
            .await
    }

    /// Ouvre l'appel d'un **créneau** au jour J (effectif = dates d'effet).
    /// Titulaire, remplaçant nominatif, ou staff VS.
    /// D-022 : élèves d'un appel. Créneau rattaché à un groupe (LV2, option…) → les
    /// membres du groupe ; sinon la classe. Un professeur (ni supervision) ne fait l'appel
    /// que des élèves qu'il suit (`eleves_suivis_par_prof`) : une classe mixte ne lui
    /// livre jamais les élèves de l'autre groupe.
    pub(crate) async fn effectif_appel(
        &self,
        creneau: &EdtCreneau,
        jour: NaiveDate,
        acteur_user_id: Uuid,
        supervision: bool,
    ) -> Result<Vec<Eleve>, EntDbError> {
        // Cours d'un groupe sans classe (spécialité, langue vivante) : le créneau n'en porte qu'une, choisie parmi
        // celles des membres ; s'en tenir à elle laisserait les autres membres hors de l'appel.
        let (groupe, plusieurs_classes): (Option<Uuid>, bool) = sqlx::query_as(
            "SELECT c.groupe_id, co.id IS NOT NULL FROM ent_edt_creneau c
               LEFT JOIN ent_cours co ON co.etablissement_id = c.etablissement_id AND co.id = c.cours_id
                                     AND co.groupe_id = c.groupe_id AND co.classe_id IS NULL
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(creneau.etablissement_id)
        .bind(creneau.id)
        .fetch_one(&mut *TenantTx::begin(&self.pool, creneau.etablissement_id).await?)
        .await?;
        let mut classes = vec![creneau.classe.clone()];
        if let (Some(g), true) = (groupe, plusieurs_classes) {
            let autres: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT cl.code
                   FROM ent_affectation ga
                   JOIN ent_affectation a ON a.etablissement_id = ga.etablissement_id AND a.eleve_id = ga.eleve_id
                    AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                   JOIN ent_classe cl ON cl.etablissement_id = a.etablissement_id AND cl.id = a.classe_id
                  WHERE ga.etablissement_id = $1 AND ga.groupe_id = $2 AND cl.code <> $4
                    AND ga.date_debut <= $3 AND (ga.date_fin IS NULL OR ga.date_fin >= $3)",
            )
            .bind(creneau.etablissement_id)
            .bind(g)
            .bind(jour)
            .bind(&creneau.classe)
            .fetch_all(&mut *TenantTx::begin(&self.pool, creneau.etablissement_id).await?)
            .await?;
            classes.extend(autres);
        }
        let mut effectif = Vec::new();
        for classe in &classes {
            effectif.extend(
                self.eleves
                    .list_en_classe_au(creneau.etablissement_id, classe, jour)
                    .await?,
            );
        }
        if classes.len() > 1 {
            effectif.sort_by(|a, b| (&a.nom, &a.prenom, a.id).cmp(&(&b.nom, &b.prenom, b.id)));
            effectif.dedup_by_key(|e| e.id);
        }
        if let Some(g) = groupe {
            let membres: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT a.eleve_id FROM ent_affectation a
                  WHERE a.etablissement_id = $1 AND a.groupe_id = $2
                    AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)",
            )
            .bind(creneau.etablissement_id)
            .bind(g)
            .bind(jour)
            .fetch_all(&mut *TenantTx::begin(&self.pool, creneau.etablissement_id).await?)
            .await?;
            let membres: std::collections::HashSet<Uuid> =
                membres.into_iter().map(|(i,)| i).collect();
            effectif.retain(|e| membres.contains(&e.id));
        }
        // Emploi du temps importé sans cours ni service : aucun lien ne dit quels élèves le professeur « suit ». Le créneau
        // qui lui est attribué (ou dont il assure le remplacement ce jour-là) fait alors foi : sans cela, appel vide.
        let sans_structure: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_edt_creneau c
              WHERE c.etablissement_id = $1 AND c.id = $2 AND c.service_id IS NULL AND c.cours_id IS NULL
                AND (c.prof_user_id = $3 OR EXISTS (SELECT 1 FROM ent_edt_exception x
                      WHERE x.etablissement_id = c.etablissement_id AND x.creneau_id = c.id
                        AND x.remplacant_user_id = $3 AND x.jour = $4)))",
        )
        .bind(creneau.etablissement_id)
        .bind(creneau.id)
        .bind(acteur_user_id)
        .bind(jour)
        .fetch_one(&mut *TenantTx::begin(&self.pool, creneau.etablissement_id).await?)
        .await?;
        if !supervision && !sans_structure {
            let suivis: std::collections::HashSet<Uuid> = self
                .eleves_suivis_par_prof(creneau.etablissement_id, acteur_user_id, jour)
                .await?
                .into_iter()
                .collect();
            effectif.retain(|e| suivis.contains(&e.id));
        }
        Ok(effectif)
    }

    /// D-022 : rattache (ou détache, `None`) un créneau à un groupe du référentiel.
    pub async fn rattacher_creneau_groupe_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        creneau_id: Uuid,
        groupe_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        if let Some(g) = groupe_id {
            let (ok,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_groupe WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etablissement_id)
            .bind(g)
            .fetch_one(&mut *TenantTx::begin(&self.pool, etablissement_id).await?)
            .await?;
            if !ok {
                return Err(DomainError::NotFound.into());
            }
        }
        let mut txw = TenantTx::begin(&self.pool, etablissement_id).await?;
        let r = sqlx::query(
            "UPDATE ent_edt_creneau SET groupe_id = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(creneau_id)
        .bind(groupe_id)
        .execute(&mut *txw)
        .await?;
        if r.rows_affected() > 0 {
            txw.commit().await?;
        }
        if r.rows_affected() == 0 {
            return Err(DomainError::NotFound.into());
        }
        Ok(())
    }

    /// Élèves attendus à l'appel d'un cours à une date (D-022) : élèves de la classe à la date, bornés
    /// au groupe du créneau quand il en a un ; hors supervision, bornés aux élèves que l'intervenant
    /// suit. Sert à l'ouverture et à l'actualisation de l'effectif (AS2, DA-19).
    pub(crate) async fn effectif_cours(
        &self,
        creneau: &EdtCreneau,
        jour: NaiveDate,
        acteur_user_id: Uuid,
        supervision: bool,
    ) -> Result<Vec<Eleve>, EntDbError> {
        let etablissement_id = creneau.etablissement_id;
        let mut effectif = self
            .effectif_appel(creneau, jour, acteur_user_id, supervision)
            .await?;
        // D-022 (recette personas 1, RP1-24) : l'appel d'un cours de groupe ne porte que sur
        // les élèves affectés au groupe à la date, jamais sur toute la classe.
        let groupe: Option<Uuid> = sqlx::query_scalar(
            "SELECT groupe_id FROM ent_edt_creneau WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(creneau.id)
        .fetch_optional(&mut *TenantTx::begin(&self.pool, etablissement_id).await?)
        .await?
        .flatten();
        if let Some(groupe_id) = groupe {
            let membres: Vec<Uuid> = sqlx::query_scalar(
                "SELECT eleve_id FROM ent_affectation
                  WHERE etablissement_id = $1 AND groupe_id = $2
                    AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3)",
            )
            .bind(etablissement_id)
            .bind(groupe_id)
            .bind(jour)
            .fetch_all(&mut *TenantTx::begin(&self.pool, etablissement_id).await?)
            .await?;
            effectif.retain(|e| membres.contains(&e.id));
        } else {
            // STG-159 : l'élève sans lieu de stage, accueilli dans cette classe, est à l'appel de ses cours.
            let accueillis: Vec<Uuid> = sqlx::query_scalar(
                "SELECT a.eleve_id FROM ent_stage_accueil_interne a
                   JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                  WHERE a.etablissement_id = $1 AND lower(c.code) = lower($2) AND a.retire_le IS NULL
                    AND $3 BETWEEN a.du AND a.au AND NOT ent_eleve_en_stage($1, a.eleve_id, $3)",
            )
            .bind(etablissement_id)
            .bind(&creneau.classe)
            .bind(jour)
            .fetch_all(&mut *TenantTx::begin(&self.pool, etablissement_id).await?)
            .await?;
            let nouveaux: Vec<Uuid> = accueillis
                .into_iter()
                .filter(|id| !effectif.iter().any(|e| e.id == *id))
                .collect();
            if !nouveaux.is_empty() {
                effectif.extend(self.eleves.list_by_ids(etablissement_id, &nouveaux).await?);
                effectif.sort_by(|a, b| (&a.nom, &a.prenom, a.id).cmp(&(&b.nom, &b.prenom, b.id)));
            }
        }
        Ok(effectif)
    }

    /// Ouvre l'appel d'un **créneau** au jour J (effectif = dates d'effet). Titulaire, remplaçant
    /// nominatif, ou supervision (`appel.faire_tout`). **Atomique et idempotent** (AS2, DA-08) :
    /// l'appel, ses lignes et l'événement entrent ensemble ; deux ouvertures simultanées renvoient le
    /// même appel. Les situations connues (déclarations, localisations, sorties…) pré-remplissent les
    /// lignes (§9.3) sans jamais créer d'absence.
    pub async fn ouvrir_appel(
        &self,
        etablissement_id: Uuid,
        creneau_id: Uuid,
        jour: NaiveDate,
        auteur_user_id: Uuid,
        role: &str,
    ) -> Result<(Appel, Vec<AppelLigne>), EntDbError> {
        let d = self
            .droits_appel(etablissement_id, auteur_user_id, role)
            .await?;
        if !d.faire {
            return Err(EntDbError::Forbidden);
        }
        let creneau = self
            .edt
            .get(etablissement_id, creneau_id)
            .await?
            .ok_or(EntDbError::AppelInvalide)?;
        if creneau.jour_semaine != jour_semaine_iso(jour) {
            return Err(EntDbError::AppelInvalide);
        }
        // Créneau hors semaine A/B → pas d'appel.
        let filtered = self
            .filtrer_creneaux_semaine_ab(etablissement_id, jour, vec![creneau.clone()])
            .await?;
        if filtered.is_empty() {
            return Err(EntDbError::AppelInvalide);
        }
        let exception = self
            .edt
            .get_exception(etablissement_id, creneau_id, jour)
            .await?;
        if exception
            .as_ref()
            .is_some_and(|e| e.kind == EdtExceptionKind::Annulation)
        {
            return Err(EntDbError::AppelInvalide);
        }
        Self::autoriser_acteur_appel(&creneau, exception.as_ref(), auteur_user_id, d.tout)?;

        if let Some(existing) = self
            .appels
            .get_by_creneau_jour(etablissement_id, creneau_id, jour)
            .await?
        {
            self.rafraichir_appel_ouvert(&existing).await?;
            let lignes = self
                .appels
                .list_lignes(etablissement_id, existing.id)
                .await?;
            return Ok((existing, lignes));
        }

        let effectif = self
            .effectif_cours(&creneau, jour, auteur_user_id, d.tout)
            .await?;
        let appel = Appel {
            id: Uuid::new_v4(),
            etablissement_id,
            classe: creneau.classe.clone(),
            jour,
            auteur_user_id,
            statut: AppelStatut::Ouvert,
            creneau_id: Some(creneau.id),
            matiere_libelle: Some(creneau.matiere_libelle.clone()),
        };
        let lignes: Vec<AppelLigne> = effectif
            .iter()
            .map(|e| AppelLigne::nouvelle(etablissement_id, appel.id, e.id, LigneEtat::Present))
            .collect();
        let ext =
            crate::appel_repo::AppelExt::cours(creneau.heure_debut, creneau.heure_fin, d.tout);

        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
        let cree = self
            .appels
            .inserer_atomique_tx(&mut tx, &appel, &ext, &lignes)
            .await?;
        if !cree {
            // Une autre ouverture a gagné : on relit son appel (déjà validé avec toutes ses lignes).
            drop(tx);
            let existing = self
                .appels
                .get_by_creneau_jour(etablissement_id, creneau_id, jour)
                .await?
                .ok_or(EntDbError::AppelInvalide)?;
            let lignes = self
                .appels
                .list_lignes(etablissement_id, existing.id)
                .await?;
            return Ok((existing, lignes));
        }
        let ev = tx
            .publier(MetierEventDraft {
                etablissement_id,
                type_name: types::APPEL_OPENED.to_string(),
                aggregate: AggregateKind::Appel,
                aggregate_id: appel.id,
                eleve_id: None,
                payload: json!({
                    "classe": appel.classe,
                    "jour": jour.to_string(),
                    "creneau_id": creneau.id.to_string(),
                    "matiere": creneau.matiere_libelle,
                    "effectif": lignes.len(),
                }),
                actor_user_id: Some(auteur_user_id.to_string()),
            })
            .await?;
        self.preremplir_appel_tx(&mut tx, etablissement_id, appel.id)
            .await?;
        tx.commit().await?;
        self.events.diffuser_locaux(&[ev]);
        let lignes = self.appels.list_lignes(etablissement_id, appel.id).await?;
        Ok((appel, lignes))
    }

    /// Helper seed / tests : crée un créneau du jour courant pour un prof.
    pub async fn seed_creneau_du_jour(
        &self,
        etablissement_id: Uuid,
        classe: &str,
        matiere_libelle: &str,
        prof_user_id: Uuid,
        jour: NaiveDate,
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
        salle: Option<&str>,
    ) -> Result<EdtCreneau, EntDbError> {
        self.creer_edt_creneau(EdtCreneau {
            id: Uuid::new_v4(),
            etablissement_id,
            classe: classe.into(),
            matiere_id: None,
            matiere_libelle: matiere_libelle.into(),
            prof_user_id,
            jour_semaine: jour_semaine_iso(jour),
            heure_debut,
            heure_fin,
            salle: salle.map(|s| s.into()),
            site: String::new(),
            semaine_ab: EdtSemaineAb::Toutes,
        })
        .await
    }

    pub async fn marquer_appel_ligne(
        &self,
        etablissement_id: Uuid,
        appel_id: Uuid,
        acteur_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        etat: LigneEtat,
    ) -> Result<(), EntDbError> {
        let appel = self
            .appels
            .get(etablissement_id, appel_id)
            .await?
            .ok_or(EntDbError::AppelInvalide)?;
        self.autoriser_acces_appel(&appel, acteur_user_id, role)
            .await?;
        if appel.statut != AppelStatut::Ouvert {
            return Err(EntDbError::AppelInvalide);
        }
        // Contrôle du statut + écriture sous verrou de ligne (sérialisé avec la clôture).
        // Seul « appel absent / non ouvert / ligne inexistante » devient `AppelInvalide` ;
        // une panne base ou un deadlock reste une erreur serveur (`EntDbError::Sqlx`).
        let ecrit = self
            .appels
            .set_etat_si_ouvert(etablissement_id, appel_id, eleve_id, &etat, acteur_user_id)
            .await?;
        if !ecrit {
            return Err(EntDbError::AppelInvalide);
        }
        Ok(())
    }

    /// Clôture → Brain `EnsureAbsence` pour chaque absent → `ent_absence` (VS / cantine).
    pub async fn clore_appel(
        &self,
        etablissement_id: Uuid,
        appel_id: Uuid,
        acteur_user_id: Uuid,
        role: &str,
        actor_user_id: Option<String>,
    ) -> Result<Appel, EntDbError> {
        self.clore_appel_canal(
            etablissement_id,
            appel_id,
            acteur_user_id,
            role,
            actor_user_id,
            "web",
        )
        .await
    }

    /// Effets d'un élève **absent** dans la transaction de l'appelant (validation ou correction) :
    /// rattachement à l'absence du jour (DA-05, R-AS3), absence à la séance, rapprochement des
    /// déclarations, événement d'avis (sauf séance déjà annoncée ou déjà avisée).
    pub(crate) async fn appliquer_absent_tx(
        &self,
        tx: &mut sqlx::PgConnection,
        appel: &Appel,
        eleve_id: Uuid,
        actor_user_id: &Option<String>,
        suite: Causalite,
        publies: &mut Vec<ent_events::MetierEvent>,
    ) -> Result<(), EntDbError> {
        let etablissement_id = appel.etablissement_id;
        // DA-05 / R-AS3 : une journée d'absence = une absence. Si l'élève a déjà une
        // absence `a_traiter` couvrant ce jour (appel précédent, déclaration), la séance
        // y est rattachée : pas de nouvelle ligne, pas de nouvel avis immédiat.
        let existante = self
            .absences
            .trouver_a_traiter_jour_tx(tx, etablissement_id, eleve_id, appel.jour)
            .await?;
        let regroupee = existante.is_some();
        let absence = Absence {
            id: existante.unwrap_or_else(Uuid::new_v4),
            etablissement_id,
            eleve_id,
            debut: appel.jour,
            fin: appel.jour,
            motif: "appel".into(),
            statut: AbsenceStatut::ATraiter,
            motif_justif: None,
            justifie_par_user_id: None,
            decision_note: None,
            decision_par_user_id: None,
        };
        if !regroupee {
            self.absences.upsert_tx(tx, &absence).await?;
        }
        // Un avis a-t-il déjà été émis pour cette absence (séance non annoncée) ?
        let deja_avis: bool = if regroupee {
            let (b,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_absence_seance
                  WHERE etablissement_id = $1 AND absence_id = $2 AND NOT prevenue)",
            )
            .bind(etablissement_id)
            .bind(absence.id)
            .fetch_one(&mut *tx)
            .await?;
            b
        } else {
            false
        };
        // S2-4 (D-020) : l'absence est aussi enregistrée à la séance et rapprochée
        // des déclarations (accueil, famille) — même transaction.
        let prevenue = self
            .enregistrer_absence_seance_tx(
                tx,
                etablissement_id,
                eleve_id,
                absence.id,
                appel.id,
                appel.creneau_id,
                appel.jour,
            )
            .await?;
        // AS3 (§8.3) : la séance est aussi rattachée à un épisode (contiguïté, déclarations rapprochées),
        // dans la même transaction que l'ancien circuit.
        self.episode_rattacher_seance_tx(
            tx,
            etablissement_id,
            appel.id,
            appel.jour,
            eleve_id,
            absence.id,
            actor_user_id,
            publies,
        )
        .await?;
        // AS5 (§14.1) : une absence est constatée à cette séance. Le consommateur `assiduite.familles` décide de
        // l'avis **par demi-journée** (un seul avis vivant par élève et demi-journée) ; l'événement n'est donc
        // émis pour chaque séance, même quand l'absence ancienne couvre déjà le jour (DA-05).
        publies.push(
            tx.publier_avec(
                MetierEventDraft {
                    etablissement_id,
                    type_name: crate::assiduite_as5::types_as5::ABSENCE_OUVERTE.to_string(),
                    aggregate: AggregateKind::Absence,
                    aggregate_id: absence.id,
                    eleve_id: Some(eleve_id),
                    payload: json!({
                        "appel_id": appel.id,
                        "jour": appel.jour.to_string(),
                        "source": "appel",
                        "prevenue": prevenue,
                    }),
                    actor_user_id: actor_user_id.clone(),
                },
                suite,
            )
            .await?,
        );
        if regroupee && (prevenue || deja_avis) {
            return Ok(());
        }
        publies.push(
            tx.publier_avec(
                MetierEventDraft {
                    etablissement_id,
                    type_name: types::ELEVE_ABSENCE_DECLARED.to_string(),
                    aggregate: AggregateKind::Absence,
                    aggregate_id: absence.id,
                    eleve_id: Some(eleve_id),
                    payload: json!({
                        "debut": absence.debut.to_string(),
                        "fin": absence.fin.to_string(),
                        "statut": absence.statut.as_str(),
                        "source": "appel",
                        "appel_id": appel.id,
                        "prevenue": prevenue,
                        // L'avis d'absence est décidé par demi-journée (AS5) quand la brique le sert.
                        "avis_demi_journee": true,
                    }),
                    actor_user_id: actor_user_id.clone(),
                },
                suite,
            )
            .await?,
        );
        Ok(())
    }

    /// Effets d'un élève **en retard** : fait VS canonique (persistant, distinct de l'absence).
    pub(crate) async fn appliquer_retard_tx(
        &self,
        tx: &mut sqlx::PgConnection,
        appel: &Appel,
        eleve_id: Uuid,
        minutes: Option<i32>,
        actor_user_id: &Option<String>,
        suite: Causalite,
        publies: &mut Vec<ent_events::MetierEvent>,
    ) -> Result<(), EntDbError> {
        let r = plan_declarer_retard(DeclarerRetard {
            etablissement_id: appel.etablissement_id,
            eleve_id,
            jour: appel.jour,
            minutes,
            motif: None,
            source_appel_id: Some(appel.id),
            actor_user_id: actor_user_id
                .as_deref()
                .and_then(|s| Uuid::parse_str(s).ok()),
        })?;
        self.retards.insert_tx(tx, &r).await?;
        publies.push(
            tx.publier_avec(
                MetierEventDraft {
                    etablissement_id: r.etablissement_id,
                    type_name: types::RETARD_DECLARE.to_string(),
                    aggregate: AggregateKind::Retard,
                    aggregate_id: r.id,
                    eleve_id: Some(r.eleve_id),
                    payload: json!({
                        "jour": r.jour.to_string(),
                        "minutes": r.minutes,
                        "motif": r.motif,
                        "source_appel_id": r.source_appel_id,
                    }),
                    actor_user_id: r.auteur_user_id.map(|u| u.to_string()),
                },
                suite,
            )
            .await?,
        );
        Ok(())
    }

    /// Validation d'un appel (clôture) avec le canal de saisie (web, mobile, hors ligne).
    pub(crate) async fn clore_appel_canal(
        &self,
        etablissement_id: Uuid,
        appel_id: Uuid,
        acteur_user_id: Uuid,
        role: &str,
        actor_user_id: Option<String>,
        canal: &str,
    ) -> Result<Appel, EntDbError> {
        let appel = self
            .appels
            .get(etablissement_id, appel_id)
            .await?
            .ok_or(EntDbError::AppelInvalide)?;
        self.autoriser_acces_appel(&appel, acteur_user_id, role)
            .await?;
        if appel.statut != AppelStatut::Ouvert {
            return Err(EntDbError::AppelInvalide);
        }
        // Socle 2 (S2-0) : une seule transaction pour le fait et ses événements.
        // Clôture (lignes lues sous verrou), absences, retards, `appel.closed` et
        // `eleve.absence_declared` / `vs.retard` dans l'outbox : tout est validé
        // ensemble, ou rien (aucun événement pour un fait annulé, aucun fait sans
        // son événement). Les réactions des autres domaines (notification des
        // responsables…) passent par le distributeur de l'outbox.
        let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
        let lignes = self
            .appels
            .clore_avec_lignes_tx(&mut tx, etablissement_id, appel_id, acteur_user_id, canal)
            .await?
            .ok_or(EntDbError::AppelInvalide)?;
        let absents: Vec<Uuid> = lignes
            .iter()
            .filter(|l| l.etat == LigneEtat::Absent)
            .map(|l| l.eleve_id)
            .collect();
        let retards: Vec<(Uuid, Option<i32>)> = lignes
            .iter()
            .filter(|l| l.etat == LigneEtat::Retard)
            .map(|l| (l.eleve_id, l.minutes_retard))
            .collect();

        let evt_appel = tx
            .publier(MetierEventDraft {
                etablissement_id,
                type_name: types::APPEL_CLOSED.to_string(),
                aggregate: AggregateKind::Appel,
                aggregate_id: appel_id,
                eleve_id: None,
                payload: json!({
                    "classe": appel.classe,
                    "jour": appel.jour.to_string(),
                    "absents": absents.iter().map(|id| id.to_string()).collect::<Vec<_>>(),
                    "retards": retards.iter().map(|(id, _)| id.to_string()).collect::<Vec<_>>(),
                    "canal": canal,
                }),
                actor_user_id: actor_user_id.clone(),
            })
            .await?;
        let suite = Causalite::suite_de(&evt_appel, Causalite::default());
        let mut publies = vec![evt_appel];

        // Intra-domaine (D5) : les absents deviennent des absences canoniques
        // (`ent_absence`, une vérité pour VS / cantine / famille).
        for &eleve_id in &absents {
            self.appliquer_absent_tx(
                &mut tx,
                &appel,
                eleve_id,
                &actor_user_id,
                suite,
                &mut publies,
            )
            .await?;
        }
        for (eleve_id, minutes) in retards {
            self.appliquer_retard_tx(
                &mut tx,
                &appel,
                eleve_id,
                minutes,
                &actor_user_id,
                suite,
                &mut publies,
            )
            .await?;
        }
        tx.commit().await?;
        self.events.diffuser_locaux(&publies);

        // Encore hors transaction (migration progressive, cf. SOCLE2_DOMAINES §6 S2-0) :
        // compteur annuel → signal de seuil → fil d'alerte et mail famille.
        for &eleve_id in &absents {
            self.apres_absence_ecrite(etablissement_id, eleve_id, appel.jour)
                .await?;
        }

        Ok(Appel {
            statut: AppelStatut::Clos,
            ..appel
        })
    }

    pub async fn get_appel(
        &self,
        etablissement_id: Uuid,
        appel_id: Uuid,
        acteur_user_id: Uuid,
        role: &str,
    ) -> Result<Option<(Appel, Vec<AppelLigne>)>, EntDbError> {
        let Some(appel) = self.appels.get(etablissement_id, appel_id).await? else {
            return Ok(None);
        };
        self.autoriser_acces_appel(&appel, acteur_user_id, role)
            .await?;
        self.rafraichir_appel_ouvert(&appel).await?;
        let lignes = self.appels.list_lignes(etablissement_id, appel_id).await?;
        Ok(Some((appel, lignes)))
    }

    /// Tant que l'appel est ouvert, les lignes que personne n'a touchées suivent les situations connues
    /// (sortie confirmée ou annulée depuis l'ouverture, par exemple), comme sur l'écran v2.
    async fn rafraichir_appel_ouvert(&self, appel: &Appel) -> Result<(), EntDbError> {
        if appel.statut != AppelStatut::Ouvert {
            return Ok(());
        }
        let mut tx = TenantTx::begin(&self.pool, appel.etablissement_id).await?;
        self.preremplir_appel_tx(&mut tx, appel.etablissement_id, appel.id)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Charge un élève **si** l'acteur est autorisé à lire son dossier : staff,
    /// parent lié, ou l'élève lui-même. Refus sinon (isolation tenant + liens).
    async fn charger_eleve_si_autorise(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Eleve, EntDbError> {
        self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = parsed.can_read_all_eleves() || Self::role_can_publier_annonces(role);
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && self
                .lien_parent_eleve(etablissement_id, user_id, eleve_id)
                .await?
                .is_none()
        {
            return Err(EntDbError::Forbidden);
        }
        if eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        self.eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound.into())
    }

    /// Déclare un retard (fait VS **canonique**, distinct de l'absence).
    /// Persistant : contrairement au simple état d'appel, il reste dans
    /// `ent_retard` (historique, compteur, famille).
    pub async fn declarer_retard_for_actor(
        &self,
        role: &str,
        cmd: DeclarerRetard,
    ) -> Result<Retard, EntDbError> {
        if !Self::role_can_faire_appel(role) {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // DA-03 / R-AS24 : jamais de retard à une date future ; un professeur ne pose un
        // retard que pour un élève qu'il suit, le jour même (jour de l'établissement).
        let aujourdhui = self.aujourdhui_etablissement(cmd.etablissement_id).await?;
        if cmd.jour > aujourdhui {
            return Err(EntDbError::Forbidden);
        }
        if Role::parse(role) == Some(Role::Prof) {
            let acteur = cmd.actor_user_id.ok_or(EntDbError::Forbidden)?;
            if cmd.jour != aujourdhui
                || !self
                    .prof_suit_eleve(cmd.etablissement_id, acteur, cmd.eleve_id)
                    .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        let planned = plan_declarer_retard(cmd)?;
        self.enregistrer_retard(&planned).await?;
        Ok(planned)
    }

    /// Écrit un retard + publie `vs.retard` (idempotent côté table).
    async fn enregistrer_retard(&self, r: &Retard) -> Result<(), EntDbError> {
        self.retards.insert(r).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: r.etablissement_id,
                type_name: types::RETARD_DECLARE.to_string(),
                aggregate: AggregateKind::Retard,
                aggregate_id: r.id,
                eleve_id: Some(r.eleve_id),
                payload: json!({
                    "jour": r.jour.to_string(),
                    "minutes": r.minutes,
                    "motif": r.motif,
                    "source_appel_id": r.source_appel_id,
                }),
                actor_user_id: r.auteur_user_id.map(|u| u.to_string()),
            })
            .await?;
        Ok(())
    }

    /// Historique des retards d'un élève (staff ou famille liée).
    pub async fn list_retards_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        limit: i64,
    ) -> Result<Vec<Retard>, EntDbError> {
        self.charger_eleve_si_autorise(etablissement_id, user_id, role, eleve_id)
            .await?;
        Ok(self
            .retards
            .list_eleve(etablissement_id, eleve_id, limit)
            .await?)
    }

    /// Nombre de retards d'un élève depuis une date (compteur vie scolaire).
    pub async fn count_retards_eleve_depuis(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        depuis: NaiveDate,
    ) -> Result<i64, EntDbError> {
        Ok(self
            .retards
            .count_eleve_depuis(etablissement_id, eleve_id, depuis)
            .await?)
    }

    /// Après toute écriture d'absence active : compteur année scolaire → signal VS si seuil.
    pub(crate) async fn apres_absence_ecrite(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        let depuis = debut_annee_scolaire(jour);
        let annee = annee_scolaire_de(jour);
        let n = self
            .absences
            .count_actives_depuis(etablissement_id, eleve_id, depuis)
            .await?;
        let seuil = SEUIL_ABSENCES_DEFAUT;
        if n < seuil {
            return Ok(());
        }
        let signal = self
            .signaux
            .upsert_ouvert(etablissement_id, eleve_id, &annee, seuil as i32, n as i32)
            .await?;
        if !signal.statut.est_actif() {
            return Ok(());
        }

        // DA-07 / R-AS18 : aucun courrier ni fil ni notification vers la famille n'est
        // émis par ce seuil codé en dur (sans fondement réglementaire) ; le signal reste une
        // alerte interne à la vie scolaire, qui décide d'un contact (AS9 le remplace).
        let fil_alerte_id = signal.fil_alerte_id;

        if signal.statut == SignalAbsenceStatut::Ouvert {
            self.events
                .publish(MetierEventDraft {
                    etablissement_id,
                    type_name: types::ELEVE_ABSENCE_SEUIL_ATTEINT.to_string(),
                    aggregate: AggregateKind::Absence,
                    aggregate_id: signal.id,
                    eleve_id: Some(eleve_id),
                    payload: json!({
                        "annee_scolaire": annee,
                        "seuil": seuil,
                        "compteur": n,
                        "fil_alerte_id": fil_alerte_id,
                    }),
                    actor_user_id: None,
                })
                .await?;
        }
        Ok(())
    }

    /// Accepter ou refuser un justificatif : le droit « traiter les justificatifs » (`absences.justifier`) pour tout
    /// l'établissement, qu'il vienne du profil ou d'un rôle que l'établissement a créé.
    pub async fn peut_trancher_justificatif(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        if Role::parse(role).is_none_or(|r| !r.is_staff()) {
            return Ok(false);
        }
        self.a_action_etablissement(
            etablissement_id,
            actor_user_id,
            role,
            Action::AbsencesJustifier,
        )
        .await
    }

    pub fn role_can_annuler_vers_present(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_annuler_absence_vers_present())
            .unwrap_or(false)
    }

    pub async fn accepter_justificatif(&self, cmd: DecisionAbsence) -> Result<Absence, EntDbError> {
        let current = self
            .absences
            .get(cmd.etablissement_id, cmd.absence_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_accepter_justificatif(&current, cmd)?;
        // Socle 2 (S2-0) : décision et événement dans la même transaction (outbox).
        let mut tx = TenantTx::begin(&self.pool, current.etablissement_id).await?;
        self.absences.upsert_tx(&mut tx, &planned.absence).await?;
        let mut publies = Vec::new();
        if let Some(event) = planned.event {
            publies.push(tx.publier(event).await?);
        }
        tx.commit().await?;
        self.events.diffuser_locaux(&publies);
        Ok(planned.absence)
    }

    pub async fn refuser_justificatif(&self, cmd: DecisionAbsence) -> Result<Absence, EntDbError> {
        let current = self
            .absences
            .get(cmd.etablissement_id, cmd.absence_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_refuser_justificatif(&current, cmd)?;
        // Socle 2 (S2-0) : décision et événement dans la même transaction (outbox).
        let mut tx = TenantTx::begin(&self.pool, current.etablissement_id).await?;
        self.absences.upsert_tx(&mut tx, &planned.absence).await?;
        let mut publies = Vec::new();
        if let Some(event) = planned.event {
            publies.push(tx.publier(event).await?);
        }
        tx.commit().await?;
        self.events.diffuser_locaux(&publies);
        Ok(planned.absence)
    }

    pub async fn annuler_absence_vers_present(
        &self,
        cmd: DecisionAbsence,
    ) -> Result<Absence, EntDbError> {
        let current = self
            .absences
            .get(cmd.etablissement_id, cmd.absence_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_annuler_vers_present(&current, cmd)?;
        self.absences.upsert(&planned.absence).await?;
        if let Some(event) = planned.event {
            self.events.publish(event).await?;
        }
        Ok(planned.absence)
    }

    /// La vie scolaire traite les absences de tous les élèves. Un autre profil qui a reçu le droit de trancher ne
    /// l'exerce pas sur un élève protégé dont la fiche lui est cachée.
    async fn exiger_absence_du_perimetre(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<(), EntDbError> {
        if Role::parse(role).is_some_and(Role::can_trancher_justificatif) {
            return Ok(());
        }
        self.exiger_eleve_visible(etablissement_id, actor_user_id, role, eleve_id)
            .await
    }

    async fn exiger_absence_visible(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        absence_id: Uuid,
    ) -> Result<(), EntDbError> {
        let absence = self
            .absences
            .get(etablissement_id, absence_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.exiger_absence_du_perimetre(etablissement_id, actor_user_id, role, absence.eleve_id)
            .await
    }

    pub async fn accepter_justificatif_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        absence_id: Uuid,
        note: Option<String>,
    ) -> Result<Absence, EntDbError> {
        if !self
            .peut_trancher_justificatif(etablissement_id, actor_user_id, role)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_absence_visible(etablissement_id, actor_user_id, role, absence_id)
            .await?;
        self.accepter_justificatif(DecisionAbsence {
            etablissement_id,
            absence_id,
            actor_user_id,
            note,
        })
        .await
    }

    pub async fn refuser_justificatif_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        absence_id: Uuid,
        note: Option<String>,
    ) -> Result<Absence, EntDbError> {
        if !self
            .peut_trancher_justificatif(etablissement_id, actor_user_id, role)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_absence_visible(etablissement_id, actor_user_id, role, absence_id)
            .await?;
        self.refuser_justificatif(DecisionAbsence {
            etablissement_id,
            absence_id,
            actor_user_id,
            note,
        })
        .await
    }

    pub async fn annuler_absence_vers_present_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        absence_id: Uuid,
        note: Option<String>,
    ) -> Result<Absence, EntDbError> {
        if !Self::role_can_annuler_vers_present(role) {
            return Err(EntDbError::Forbidden);
        }
        self.annuler_absence_vers_present(DecisionAbsence {
            etablissement_id,
            absence_id,
            actor_user_id,
            note,
        })
        .await
    }

    pub async fn count_absences_depuis(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        depuis: NaiveDate,
    ) -> Result<i64, EntDbError> {
        Ok(self
            .absences
            .count_actives_depuis(etablissement_id, eleve_id, depuis)
            .await?)
    }

    pub async fn list_signaux_absences_ouverts(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<SignalAbsence>, EntDbError> {
        Ok(self.signaux.list_actifs(etablissement_id).await?)
    }

    pub async fn signal_absence_ouvert(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<SignalAbsence>, EntDbError> {
        Ok(self
            .signaux
            .get_ouvert(etablissement_id, eleve_id, &annee_scolaire_de(jour))
            .await?)
    }

    pub async fn prendre_en_charge_signal_for_actor(
        &self,
        etablissement_id: Uuid,
        signal_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<SignalAbsence, EntDbError> {
        if !self
            .peut_trancher_justificatif(etablissement_id, actor_user_id, role)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .signaux
            .get(etablissement_id, signal_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.exiger_absence_du_perimetre(etablissement_id, actor_user_id, role, current.eleve_id)
            .await?;
        let updated = plan_prendre_en_charge_signal(
            &current,
            &PrendreEnChargeSignal {
                etablissement_id,
                signal_id,
                actor_user_id,
            },
        )?;
        self.signaux.update_workflow(&updated).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_ABSENCE_SIGNAL_EN_COURS.to_string(),
                aggregate: AggregateKind::Absence,
                aggregate_id: updated.id,
                eleve_id: Some(updated.eleve_id),
                payload: json!({
                    "compteur": updated.compteur,
                    "seuil": updated.seuil,
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(updated)
    }

    pub async fn clore_signal_absence_for_actor(
        &self,
        etablissement_id: Uuid,
        signal_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        note: String,
    ) -> Result<SignalAbsence, EntDbError> {
        if !self
            .peut_trancher_justificatif(etablissement_id, actor_user_id, role)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .signaux
            .get(etablissement_id, signal_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.exiger_absence_du_perimetre(etablissement_id, actor_user_id, role, current.eleve_id)
            .await?;
        let updated = plan_clore_signal_absence(
            &current,
            &CloreSignalAbsence {
                etablissement_id,
                signal_id,
                note,
                actor_user_id,
            },
        )?;
        self.signaux.update_workflow(&updated).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_ABSENCE_SIGNAL_CLOS.to_string(),
                aggregate: AggregateKind::Absence,
                aggregate_id: updated.id,
                eleve_id: Some(updated.eleve_id),
                payload: json!({
                    "compteur": updated.compteur,
                    "note_vs": updated.note_vs,
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(updated)
    }

    pub async fn list_motifs_absence(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<AbsenceMotif>, EntDbError> {
        Ok(self.motifs.list_disponibles(etablissement_id).await?)
    }

    pub async fn list_motifs_absence_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<AbsenceMotif>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        // Libellés seuls ; l'élève majeur en a besoin pour prévenir (la déclaration, elle, vérifie la majorité).
        if !parsed.is_staff() && !matches!(parsed, Role::Parent | Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        self.list_motifs_absence(etablissement_id).await
    }

    pub async fn create_motif_absence_etab(
        &self,
        etablissement_id: Uuid,
        code: &str,
        libelle: &str,
        actor_user_id: Option<String>,
    ) -> Result<AbsenceMotif, EntDbError> {
        let code = code.trim().to_ascii_lowercase();
        let libelle = libelle.trim().to_string();
        if code.len() < 2
            || code.len() > 40
            || !code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            || libelle.is_empty()
        {
            return Err(EntDbError::MotifInvalide);
        }
        let motif = self
            .motifs
            .create_etab(etablissement_id, &code, &libelle)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ABSENCE_MOTIF_ETAB_CREATED.to_string(),
                aggregate: AggregateKind::Absence,
                aggregate_id: etablissement_id,
                eleve_id: None,
                payload: json!({ "code": motif.code, "libelle": motif.libelle }),
                actor_user_id,
            })
            .await?;
        Ok(motif)
    }

    pub async fn create_motif_absence_etab_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        code: &str,
        libelle: &str,
        actor_user_id: Uuid,
    ) -> Result<AbsenceMotif, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !Self::role_can_manage_eleves(role)
            && !matches!(
                parsed,
                Role::Admin | Role::Direction | Role::Administratif | Role::Cpe
            )
        {
            return Err(EntDbError::Forbidden);
        }
        self.create_motif_absence_etab(
            etablissement_id,
            code,
            libelle,
            Some(actor_user_id.to_string()),
        )
        .await
    }

    pub async fn link_eleve_compte(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        user_id: Uuid,
    ) -> Result<EleveCompte, EntDbError> {
        self.eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let compte = self
            .eleve_comptes
            .link(etablissement_id, eleve_id, user_id)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_COMPTE_LIE.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: eleve_id,
                eleve_id: Some(eleve_id),
                payload: json!({ "user_id": user_id.to_string() }),
                actor_user_id: Some(user_id.to_string()),
            })
            .await?;
        Ok(compte)
    }

    /// Provisionne le compte d'un élève (audit A-01). **Aucun mot de passe n'est produit ni
    /// renvoyé** : le compte naît avec un secret aléatoire que personne ne connaît, et l'élève
    /// reçoit à son adresse un lien d'activation à usage unique (7 jours) pour choisir le sien
    /// (même mécanisme que le personnel, socle 6 P0). Hors labo, l'adresse est obligatoire
    /// (plus d'`@ent.lab` inventé). Messagerie non prête → `EnvoiImpossible` **avant** toute
    /// création. Un échec d'envoi après création n'annule pas le compte : `lien_envoye = false`,
    /// à renvoyer par la réinitialisation du mot de passe.
    pub async fn inviter_compte_eleve_for_actor(
        &self,
        role: &str,
        cmd: InviterCompteEleve,
        public_base_url: &str,
    ) -> Result<CompteEleveProvisionne, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        // E7 : l'invitation d'un élève protégé n'existe pas pour un tiers (aucun e-mail n'part).
        self.exiger_eleve_visible(cmd.etablissement_id, cmd.actor_user_id, role, cmd.eleve_id)
            .await?;
        if public_base_url.trim().is_empty() || !self.mailer.is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let eleve = self
            .eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let deja = self
            .eleve_comptes
            .has_compte(cmd.etablissement_id, cmd.eleve_id)
            .await?;
        let mut plan = plan_inviter_compte_eleve(&eleve, deja, cmd, ent_auth::env_non_prod())?;
        let user = self
            .register_user(
                &plan.email,
                &plan.mot_de_passe_temporaire,
                Some(&plan.display_name),
                plan.invitation.etablissement_id,
                Role::Eleve.as_str(),
            )
            .await?;
        self.auth.marquer_activation_attendue(user.id).await?;
        self.link_eleve_compte(
            plan.invitation.etablissement_id,
            plan.invitation.eleve_id,
            user.id,
        )
        .await?;
        plan.invitation.activated_user_id = Some(user.id);
        self.eleve_comptes
            .insert_invitation(&plan.invitation)
            .await?;
        // Pas d'adresse e-mail dans la charge utile de l'événement (minimisation).
        self.events
            .publish(MetierEventDraft {
                etablissement_id: plan.invitation.etablissement_id,
                type_name: types::ELEVE_COMPTE_INVITE.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: plan.invitation.eleve_id,
                eleve_id: Some(plan.invitation.eleve_id),
                payload: json!({
                    "invitation_id": plan.invitation.id,
                    "user_id": user.id,
                }),
                actor_user_id: Some(plan.invitation.invited_by_user_id.to_string()),
            })
            .await?;
        let lien_envoye = self
            .envoyer_lien_reinitialisation(
                user.id,
                public_base_url,
                7 * 24 * 60,
                "Activation de votre compte ENT",
                "Un compte vient de vous être ouvert sur l'ENT de votre établissement.\nPour choisir votre mot de passe et activer votre accès, ouvrez ce lien (valable 7 jours)",
            )
            .await
            .is_ok();
        Ok(CompteEleveProvisionne {
            invitation: plan.invitation,
            email: plan.email,
            lien_envoye,
        })
    }

    /// Élèves actifs sans compte. Les élèves en confidentialité renforcée n'y figurent que pour qui
    /// détient G6 (filtre SQL **avant** la limite : un tiers n'en voit ni la fiche ni la place).
    pub async fn list_eleves_sans_compte_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Vec<Eleve>, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let profil = self
            .profil_champs(etablissement_id, actor_user_id, role)
            .await?;
        Ok(self
            .eleve_comptes
            .list_eleves_sans_compte(
                etablissement_id,
                100,
                profil.ouvert_partout(domain_eleve::GroupeChamps::Sensible),
            )
            .await?)
    }

    /// Provisionne tous les élèves actifs sans compte (lot).
    pub async fn provisionner_comptes_manquants_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        public_base_url: &str,
    ) -> Result<Vec<CompteEleveProvisionne>, EntDbError> {
        let sans = self
            .list_eleves_sans_compte_for_actor(etablissement_id, actor_user_id, role)
            .await?;
        let mut out = Vec::new();
        for e in sans {
            let res = self
                .inviter_compte_eleve_for_actor(
                    role,
                    InviterCompteEleve {
                        etablissement_id,
                        eleve_id: e.id,
                        email: None,
                        actor_user_id,
                    },
                    public_base_url,
                )
                .await?;
            out.push(res);
        }
        Ok(out)
    }

    pub async fn list_invitations_compte_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<EleveInvitation>, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .eleve_comptes
            .list_invitations(etablissement_id, 50)
            .await?)
    }

    pub async fn eleve_id_for_compte(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        Ok(self
            .eleve_comptes
            .eleve_id_for_user(etablissement_id, user_id)
            .await?)
    }

    // ───── R2 (D-017) : domaines sensibles, droits via le moteur ─────

    /// Le personnel `role` a-t-il `action` sur cet élève ? Familles et élèves :
    /// jamais (garde-fou 1) — leurs règles relationnelles restent à l'appelant.
    pub(crate) async fn staff_eleve(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        action: Action,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(false);
        }
        self.autoriser_eleve(etablissement_id, user_id, role, action, eleve_id)
            .await
    }

    /// Le personnel a-t-il `action` avec au moins une portée (pré-filtre des
    /// routes et des listes ; le contrôle par élève reste à `autoriser_eleve`) ?
    pub async fn a_action_quelconque(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        action: Action,
    ) -> Result<bool, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(false);
        }
        Ok(self
            .droits_effectifs(etablissement_id, user_id, role)
            .await?
            .iter()
            .any(|d| d.action == action))
    }

    /// Variante d'`a_action_quelconque` qui échoue en `Forbidden`.
    pub async fn exiger_action_quelconque(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_quelconque(etablissement_id, user_id, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Droit d'établissement du seul profil de base (sans rôle paramétré) :
    /// utilisé par les anciens points d'entrée sans identité d'acteur (seed, lab).
    fn modele_a_etablissement(role: &str, action: Action) -> bool {
        Role::parse(role).is_some_and(|r| {
            ent_auth::modele_par_defaut(r)
                .iter()
                .any(|(a, p)| *a == action && *p == Portee::Etablissement)
        })
    }

    pub async fn deposer_document(
        &self,
        cmd: DeposerDocument,
    ) -> Result<EleveDocument, EntDbError> {
        self.deposer_document_with_contenu(cmd, None).await
    }

    /// Dépose un document ; si `contenu` est fourni, écrit l’objet et pose `storage_key`.
    pub async fn deposer_document_with_contenu(
        &self,
        cmd: DeposerDocument,
        contenu: Option<&[u8]>,
    ) -> Result<EleveDocument, EntDbError> {
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id;
        let declare = cmd.mime_type.clone();
        let titre = cmd.titre.clone();
        let mut doc = plan_deposer_document(cmd)?;
        if let Some(bytes) = contenu {
            // D2 : le type retenu est celui des octets, jamais celui du client.
            let valide = self
                .uploads
                .valider(UsageFichier::Document, &titre, declare.as_deref(), bytes)
                .map_err(EntDbError::Fichier)?;
            doc.mime_type = Some(valide.mime.to_string());
            let ext = valide.extension;
            let key = ObjectStore::key_for(doc.etablissement_id, "documents", doc.id, ext);
            self.stocker_objet(doc.etablissement_id, &key, Some(valide.mime), bytes)
                .await?;
            doc.storage_key = Some(key);
        }
        self.documents.upsert_document(&doc).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: doc.etablissement_id,
                type_name: types::ELEVE_DOCUMENT_UPLOADED.to_string(),
                aggregate: AggregateKind::Document,
                aggregate_id: doc.id,
                eleve_id: Some(doc.eleve_id),
                payload: json!({
                    "tiroir": doc.tiroir.as_str(),
                    "titre": doc.titre,
                    "confidentialite": doc.confidentialite.as_str(),
                    "storage_key": doc.storage_key,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(doc)
    }

    pub async fn deposer_document_for_actor(
        &self,
        role: &str,
        mut cmd: DeposerDocument,
        contenu: Option<&[u8]>,
    ) -> Result<EleveDocument, EntDbError> {
        // Chemin public : un client ne choisit jamais la clé objet. Elle n'est posée
        // que par le serveur, si du contenu est écrit (voir `deposer_document_with_contenu`).
        cmd.storage_key = None;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::DocumentsDeposer,
                cmd.eleve_id,
            )
            .await?
        {
            return self.deposer_document_with_contenu(cmd, contenu).await;
        }
        if matches!(parsed, Role::Parent) {
            if self
                .lien_parent_eleve(cmd.etablissement_id, cmd.actor_user_id, cmd.eleve_id)
                .await?
                .is_none()
            {
                return Err(EntDbError::Forbidden);
            }
            // Famille : dépôt limité au tiroir famille, confidentialité standard.
            cmd.tiroir = DocTiroir::Famille;
            cmd.confidentialite = DocConfidentialite::Standard;
            return self.deposer_document_with_contenu(cmd, contenu).await;
        }
        if matches!(parsed, Role::Eleve) {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(cmd.etablissement_id, cmd.actor_user_id)
                .await?;
            if linked != Some(cmd.eleve_id) {
                return Err(EntDbError::Forbidden);
            }
            cmd.tiroir = DocTiroir::Famille;
            cmd.confidentialite = DocConfidentialite::Standard;
            return self.deposer_document_with_contenu(cmd, contenu).await;
        }
        Err(EntDbError::Forbidden)
    }

    /// Contrôle d'accès commun au téléchargement ET à l'émission d'un lien :
    /// le document existe dans l'établissement et l'acteur peut le lire.
    async fn document_lisible_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        document_id: Uuid,
    ) -> Result<EleveDocument, EntDbError> {
        let doc = self
            .documents
            .get_document(etablissement_id, document_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !self
            .actor_can_read_document(etablissement_id, actor_user_id, role, &doc)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(doc)
    }

    /// Télécharge le fichier d’un document si l’acteur peut le lire.
    pub async fn telecharger_document_bytes_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        document_id: Uuid,
    ) -> Result<(EleveDocument, Vec<u8>), EntDbError> {
        let doc = self
            .document_lisible_for_actor(etablissement_id, actor_user_id, role, document_id)
            .await?;
        // B6 : ouvrir le bulletin rangé au dossier compte comme une ouverture.
        let id = doc.id;
        let rendu = self.octets_du_document(role, doc).await?;
        self.v15_noter_ouverture_document(etablissement_id, actor_user_id, id)
            .await?;
        Ok(rendu)
    }

    /// Le fichier d'un document dont l'appelant a **déjà** contrôlé la lecture (droit propre à son module).
    pub(crate) async fn octets_du_document(
        &self,
        role: &str,
        doc: EleveDocument,
    ) -> Result<(EleveDocument, Vec<u8>), EntDbError> {
        let Some(key) = doc.storage_key.as_ref() else {
            return Err(EntDbError::FichierAbsent);
        };
        let stub = |doc: &EleveDocument| {
            // Lab : métadonnée sans octets (ancien dépôt) → stub lisible
            // (uniquement les métadonnées du document lui-même, déjà autorisées).
            format!(
                "Document ENT (lab) — {}\nTiroir: {}\nCode: {}\n",
                doc.titre,
                doc.tiroir.as_str(),
                doc.code.as_deref().unwrap_or("—")
            )
            .into_bytes()
        };
        // La clé stockée doit appartenir à CE document ; sinon le magasin n'est pas lu.
        if !document_storage_key_is_owned(&doc, key) {
            tracing::warn!(
                document_id = %doc.id,
                etablissement_id = %doc.etablissement_id,
                key_len = key.len(),
                "storage_key non conforme : lecture du magasin refusée (stub)"
            );
            let bytes = stub(&doc);
            return Ok((doc, bytes));
        }
        if let Some(bytes) = self
            .bulletin_du_document_sans_accompagnements(doc.etablissement_id, role, doc.id)
            .await?
        {
            return Ok((doc, bytes));
        }
        match self.lire_objet(doc.etablissement_id, key).await {
            Ok(bytes) => Ok((doc, bytes)),
            Err(EntDbError::Object(ObjectStoreError::NotFound(_))) => {
                let bytes = stub(&doc);
                Ok((doc, bytes))
            }
            Err(e) => Err(e),
        }
    }

    pub async fn demander_grant_document(
        &self,
        cmd: DemanderGrant,
    ) -> Result<DocumentGrant, EntDbError> {
        self.documents
            .get_document(cmd.etablissement_id, cmd.document_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let grant = plan_demander_grant(cmd)?;
        self.documents.upsert_grant(&grant).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: grant.etablissement_id,
                type_name: types::ELEVE_DOCUMENT_GRANT_REQUESTED.to_string(),
                aggregate: AggregateKind::Document,
                aggregate_id: grant.document_id,
                eleve_id: None,
                payload: json!({
                    "grant_id": grant.id.to_string(),
                    "grantee_user_id": grant.grantee_user_id.to_string(),
                    "duration_days": grant.duration_days,
                }),
                actor_user_id: Some(grant.grantee_user_id.to_string()),
            })
            .await?;
        Ok(grant)
    }

    /// Staff / parent / élève : demande un accès pour soi-même sur un document verrouillé.
    pub async fn demander_grant_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        document_id: Uuid,
        actor_user_id: Uuid,
        duration_days: i32,
        note: Option<String>,
    ) -> Result<DocumentGrant, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let doc = self
            .documents
            .get_document(etablissement_id, document_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        match parsed {
            r if r.is_staff() => {}
            Role::Parent => {
                if !self
                    .foyers
                    .rubrique_ouverte(etablissement_id, actor_user_id, doc.eleve_id, "documents")
                    .await?
                {
                    return Err(EntDbError::Forbidden);
                }
            }
            Role::Eleve => {
                let linked = self
                    .eleve_comptes
                    .eleve_id_for_user(etablissement_id, actor_user_id)
                    .await?;
                if linked != Some(doc.eleve_id) {
                    return Err(EntDbError::Forbidden);
                }
            }
            _ => return Err(EntDbError::Forbidden),
        }
        self.demander_grant_document(DemanderGrant {
            etablissement_id,
            document_id,
            grantee_user_id: actor_user_id,
            duration_days,
            note,
        })
        .await
    }

    /// Demandes d'accès en attente, limitées aux élèves sur lesquels l'acteur a
    /// `documents.gerer_droits` (D-017, R2).
    pub async fn list_grants_pending_pour_acteur(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Vec<DocumentGrant>, EntDbError> {
        self.exiger_action_quelconque(
            etablissement_id,
            actor_user_id,
            role,
            Action::DocumentsGererDroits,
        )
        .await?;
        let autorises = self
            .eleves_autorises(
                etablissement_id,
                actor_user_id,
                role,
                Action::DocumentsGererDroits,
            )
            .await?;
        let tous = self.documents.list_grants_pending(etablissement_id).await?;
        let Some(autorises) = autorises else {
            return Ok(tous);
        };
        let mut out = Vec::new();
        for g in tous {
            if let Some(doc) = self
                .documents
                .get_document(etablissement_id, g.document_id)
                .await?
            {
                if autorises.contains(&doc.eleve_id) {
                    out.push(g);
                }
            }
        }
        Ok(out)
    }

    /// Ancien point d'entrée sans identité d'acteur : profil de base seulement
    /// (seed et labo). Les routes utilisent `list_grants_pending_pour_acteur`.
    pub async fn list_grants_pending_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<DocumentGrant>, EntDbError> {
        if !Self::modele_a_etablissement(role, Action::DocumentsGererDroits) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.documents.list_grants_pending(etablissement_id).await?)
    }

    pub async fn latest_grant_etat_for_actor_doc(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        document_id: Uuid,
    ) -> Result<Option<String>, EntDbError> {
        Ok(self
            .documents
            .latest_grant_status_for_user_doc(etablissement_id, document_id, actor_user_id)
            .await?)
    }

    /// Métadonnées documents : tous les docs du dossier + flag `accessible` (staff / parent / élève).
    pub async fn list_documents_meta_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<(EleveDocument, bool)>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if parsed.is_staff() {
            self.eleves
                .get(etablissement_id, eleve_id)
                .await?
                .ok_or(DomainError::NotFound)?;
            // RF-15 (D-017) : le droit « dossier.lire » et sa portée décident ;
            // un professeur ne liste que les documents de ses élèves.
            if !self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::DossierLire,
                    eleve_id,
                )
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        } else if matches!(parsed, Role::Parent) {
            if !self
                .foyers
                .rubrique_ouverte(etablissement_id, actor_user_id, eleve_id, "documents")
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        } else if matches!(parsed, Role::Eleve) {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        } else {
            return Err(EntDbError::Forbidden);
        }
        let all = self
            .documents
            .list_documents_eleve(etablissement_id, eleve_id)
            .await?;
        let mut out = Vec::new();
        for mut doc in all {
            let accessible = self
                .actor_can_read_document(etablissement_id, actor_user_id, role, &doc)
                .await?;
            // V15 : pour un responsable sous restriction (ou un ancien élève hors délai), le bulletin n'est pas
            // listé verrouillé : son existence même n'est pas révélée.
            if !accessible
                && matches!(parsed, Role::Parent | Role::Eleve)
                && Self::document_de_notes(&doc)
                && self
                    .v15_bulletins_fermes_a_la_famille(
                        etablissement_id,
                        actor_user_id,
                        parsed,
                        doc.eleve_id,
                    )
                    .await?
            {
                continue;
            }
            // D-014 : le document famille d'un autre foyer n'apparaît même pas.
            if !accessible
                && parsed == Role::Parent
                && doc.tiroir == DocTiroir::Famille
                && !self
                    .foyers
                    .document_famille_lisible(
                        etablissement_id,
                        doc.eleve_id,
                        doc.created_by_user_id,
                        actor_user_id,
                    )
                    .await?
            {
                continue;
            }
            // Audit A-03 : une famille ou un élève ne voit que ce qu'il peut lire — l'existence
            // même d'une pièce restreinte (ou d'une note interne) n'est pas révélée. Seule
            // exception voulue (V0 D3c) : un document standard du tiroir famille (typiquement un
            // bulletin, verrouillé pour un responsable privé de l'accès aux notes) reste listé,
            // verrouillé.
            let verrou_famille = doc.tiroir == DocTiroir::Famille
                && doc.confidentialite == DocConfidentialite::Standard;
            if !accessible && matches!(parsed, Role::Parent | Role::Eleve) && !verrou_famille {
                continue;
            }
            if !accessible {
                doc.storage_key = None;
                doc.mime_type = None;
                // Le personnel sans droit voit qu'une pièce existe (circuit de demande d'accès),
                // mais ni son code ni son origine, qui trahissent sa nature.
                if !verrou_famille {
                    doc.code = None;
                    doc.source = String::new();
                }
                // RF-15 : le titre d'un document restreint/santé n'est pas révélé.
                if doc.confidentialite != DocConfidentialite::Standard {
                    doc.titre = "Document à accès restreint".to_string();
                }
            }
            out.push((doc, accessible));
        }
        Ok(out)
    }

    pub async fn decider_grant_document(
        &self,
        cmd: DeciderGrant,
    ) -> Result<DocumentGrant, EntDbError> {
        let current = self
            .documents
            .get_grant(cmd.etablissement_id, cmd.grant_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id;
        let accepter = cmd.accepter;
        let decided = plan_decider_grant(&current, cmd)?;
        self.documents.upsert_grant(&decided).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: decided.etablissement_id,
                type_name: types::ELEVE_DOCUMENT_GRANT_DECIDED.to_string(),
                aggregate: AggregateKind::Document,
                aggregate_id: decided.document_id,
                eleve_id: None,
                payload: json!({
                    "grant_id": decided.id.to_string(),
                    "status": decided.status.as_str(),
                    "accepter": accepter,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(decided)
    }

    pub async fn decider_grant_for_actor(
        &self,
        role: &str,
        cmd: DeciderGrant,
    ) -> Result<DocumentGrant, EntDbError> {
        self.exiger_action_quelconque(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            Action::DocumentsGererDroits,
        )
        .await?;
        let grant = self
            .documents
            .get_grant(cmd.etablissement_id, cmd.grant_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let doc = self
            .documents
            .get_document(cmd.etablissement_id, grant.document_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::DocumentsGererDroits,
                doc.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        // Personne n'accepte sa propre demande ; un accès à une pièce de santé se décide par qui peut la lire (SD-05).
        if cmd.accepter && grant.grantee_user_id == cmd.actor_user_id {
            return Err(EntDbError::Forbidden);
        }
        if cmd.accepter && doc.confidentialite == DocConfidentialite::Sante {
            self.exiger_action_quelconque(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::DocumentsLireSante,
            )
            .await?;
        }
        self.decider_grant_document(cmd).await
    }

    pub async fn ajouter_dispositif(
        &self,
        cmd: AjouterDispositif,
    ) -> Result<EleveDispositif, EntDbError> {
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if let Some(doc_id) = cmd.document_id {
            let doc = self
                .documents
                .get_document(cmd.etablissement_id, doc_id)
                .await?
                .ok_or(DomainError::NotFound)?;
            if doc.eleve_id != cmd.eleve_id {
                return Err(EntDbError::Domain(DomainError::NotFound));
            }
        }
        let actor = cmd.actor_user_id.clone();
        let d = plan_ajouter_dispositif(cmd)?;
        // Socle 35, IN0 (MIG-2) : le libellé libre est scellé au repos.
        let mut scelle = d.clone();
        scelle.libelle = self.infirmerie.champs().sceller_opt(
            "ent_eleve_dispositif",
            "libelle",
            d.id,
            d.libelle.as_deref(),
        )?;
        self.documents.upsert_dispositif(&scelle).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: d.etablissement_id,
                type_name: types::ELEVE_DISPOSITIF_AJOUTE.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: d.eleve_id,
                eleve_id: Some(d.eleve_id),
                payload: json!({
                    "kind": d.kind.as_str(),
                    "document_id": d.document_id.map(|id| id.to_string()),
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(d)
    }

    /// Document qui porte des résultats scolaires (bulletin, livret de compétences).
    pub(crate) fn document_de_notes(doc: &EleveDocument) -> bool {
        doc.source == "bulletin"
            || doc
                .code
                .as_deref()
                .is_some_and(|c| c.starts_with("BULLETIN_") || c.starts_with("LIVRET_"))
    }

    pub async fn actor_can_read_document(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        doc: &EleveDocument,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        if parsed.is_staff() {
            // Audit A-02 : `documents.lire` n'ouvre que les documents `standard`. `sante` demande
            // `documents.lire_sante` (ci-dessous). `restreint` demande en plus
            // `documents.gerer_droits` (qui traite les demandes d'accès à ces pièces) ; sinon
            // seul un accès accordé (circuit des grants, plus bas) l'ouvre. Les profils par défaut
            // (admin, direction, administratif) cumulent les deux droits : rien ne change pour eux.
            // Un droit dédié `documents.lire_restreint` reste une évolution possible (D-017).
            if self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::DocumentsLire,
                    doc.eleve_id,
                )
                .await?
            {
                match doc.confidentialite {
                    DocConfidentialite::Standard => return Ok(true),
                    DocConfidentialite::Restreint => {
                        if self
                            .autoriser_eleve(
                                etablissement_id,
                                actor_user_id,
                                role,
                                Action::DocumentsGererDroits,
                                doc.eleve_id,
                            )
                            .await?
                        {
                            return Ok(true);
                        }
                    }
                    DocConfidentialite::Sante => {}
                }
            }
            if doc.confidentialite == DocConfidentialite::Sante
                && self
                    .autoriser_eleve(
                        etablissement_id,
                        actor_user_id,
                        role,
                        Action::DocumentsLireSante,
                        doc.eleve_id,
                    )
                    .await?
            {
                return Ok(true);
            }
        }
        // Parent : tiroir famille + standard seulement (sans grant).
        if parsed == Role::Parent
            && doc.tiroir == DocTiroir::Famille
            && doc.confidentialite == DocConfidentialite::Standard
        {
            // V0 (D3c) : un bulletin ou un livret de compétences est une donnée de notes ; tout autre document suit la
            // rubrique « documents ».
            let rubrique = if Self::document_de_notes(doc) {
                "notes"
            } else {
                "documents"
            };
            if !self
                .foyers
                .rubrique_ouverte(etablissement_id, actor_user_id, doc.eleve_id, rubrique)
                .await?
            {
                return Ok(false);
            }
            // V15 : un responsable sous restriction (interdiction, ordonnance, gel) ne lit plus les bulletins, ni par
            // `/bulletins/*` ni par le dossier documentaire (même PDF au tiroir famille).
            if Self::document_de_notes(doc)
                && self
                    .v15_bulletins_fermes_a_la_famille(
                        etablissement_id,
                        actor_user_id,
                        parsed,
                        doc.eleve_id,
                    )
                    .await?
            {
                return Ok(false);
            }
            // D-014 (RP1-11) : seulement les documents de son propre foyer.
            return Ok(self
                .foyers
                .document_famille_lisible(
                    etablissement_id,
                    doc.eleve_id,
                    doc.created_by_user_id,
                    actor_user_id,
                )
                .await?);
        }
        // Élève : docs famille standard sur soi.
        if parsed == Role::Eleve
            && doc.tiroir == DocTiroir::Famille
            && doc.confidentialite == DocConfidentialite::Standard
        {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            if linked != Some(doc.eleve_id) {
                return Ok(false);
            }
            // V15 (Q-EV22) : un ancien élève lit ses bulletins un an après son départ, pas au-delà.
            return Ok(!(Self::document_de_notes(doc)
                && self
                    .v15_bulletins_fermes_a_la_famille(
                        etablissement_id,
                        actor_user_id,
                        parsed,
                        doc.eleve_id,
                    )
                    .await?));
        }
        // Sinon : grant actif obligatoire (prof / CPE / etc. — circuit PAP).
        let actifs = self
            .documents
            .list_grants_actifs_user_doc(etablissement_id, doc.id, actor_user_id, Utc::now())
            .await?;
        Ok(!actifs.is_empty())
    }

    async fn documents_visibles_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<EleveDocument>, EntDbError> {
        let all = self
            .documents
            .list_documents_eleve(etablissement_id, eleve_id)
            .await?;
        let mut out = Vec::new();
        for doc in all {
            if self
                .actor_can_read_document(etablissement_id, actor_user_id, role, &doc)
                .await?
            {
                out.push(doc);
            }
        }
        Ok(out)
    }

    pub fn role_can_manage_repas(role: &str) -> bool {
        Self::peut_etablissement(role, Action::RepasGerer)
    }

    pub fn role_can_manage_bourses(role: &str) -> bool {
        Self::peut_etablissement(role, Action::BoursesGerer)
    }

    pub async fn creer_repas_activite(
        &self,
        cmd: CreerRepasActivite,
    ) -> Result<RepasActivite, EntDbError> {
        let actor = cmd.actor_user_id.clone();
        let act = plan_creer_repas_activite(cmd)?;
        self.repas.upsert_activite(&act).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: act.etablissement_id,
                type_name: types::REPAS_ACTIVITE_CREATED.to_string(),
                aggregate: AggregateKind::Repas,
                aggregate_id: act.id,
                eleve_id: None,
                payload: json!({
                    "code": act.code,
                    "kind": act.kind.as_str(),
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(act)
    }

    pub async fn creer_repas_activite_for_actor(
        &self,
        role: &str,
        cmd: CreerRepasActivite,
    ) -> Result<RepasActivite, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        self.creer_repas_activite(cmd).await
    }

    pub async fn list_repas_activites(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<RepasActivite>, EntDbError> {
        Ok(self.repas.list_activites(etablissement_id).await?)
    }

    pub async fn poser_grille_repas(
        &self,
        cmd: PoserGrilleRepas,
    ) -> Result<EleveGrilleRepas, EntDbError> {
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.repas
            .get_activite(cmd.etablissement_id, cmd.activite_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id.clone();
        let grille = plan_poser_grille_repas(cmd)?;
        {
            let mut tx = self
                .ouvrir_tx_eleve(grille.etablissement_id, grille.eleve_id)
                .await?;
            Self::refuser_apres_depart(
                &mut tx,
                grille.etablissement_id,
                grille.eleve_id,
                grille.date_debut,
            )
            .await?;
        }
        // R0 (RR-06) : la grille précédente du même service est close la veille ; jamais de chevauchement.
        let grille = self.repas.poser_grille_sans_chevauchement(&grille).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: grille.etablissement_id,
                type_name: types::ELEVE_GRILLE_REPAS_POSED.to_string(),
                aggregate: AggregateKind::Repas,
                aggregate_id: grille.id,
                eleve_id: Some(grille.eleve_id),
                payload: json!({
                    "activite_id": grille.activite_id.to_string(),
                    "date_debut": grille.date_debut.to_string(),
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(grille)
    }

    pub async fn poser_grille_repas_for_actor(
        &self,
        role: &str,
        cmd: PoserGrilleRepas,
    ) -> Result<EleveGrilleRepas, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        self.poser_grille_repas(cmd).await
    }

    /// Cantine : inscrit midi ce jour, sans dispense, ET pas absent (fait partagé `ent_absence`).
    pub async fn eleve_inscrit_midi_present(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let grilles = self
            .repas
            .list_grilles_eleve(etablissement_id, eleve_id)
            .await?;
        let activites = self.repas.list_activites(etablissement_id).await?;
        let dispenses = self
            .repas
            .list_dispenses_periode(etablissement_id, eleve_id, jour, jour)
            .await?;
        if !inscrit_activite_kind_au_jour_avec_dispenses(
            &grilles,
            &activites,
            &dispenses,
            RepasActiviteKind::Midi,
            jour,
        ) {
            return Ok(false);
        }
        let (retires, fermetures) = self
            .non_repas_et_fermetures(etablissement_id, jour, jour)
            .await?;
        let midis: Vec<Uuid> = activites
            .iter()
            .filter(|a| a.actif && a.kind == RepasActiviteKind::Midi)
            .map(|a| a.id)
            .collect();
        if fermetures.contains(&jour)
            || midis
                .iter()
                .all(|a| retires.contains(&(eleve_id, *a, jour)))
        {
            return Ok(false);
        }
        let absent = self
            .eleve_est_absent(etablissement_id, eleve_id, jour)
            .await?;
        Ok(!absent)
    }

    pub async fn poser_dispense_repas(
        &self,
        cmd: PoserDispenseRepas,
        maintenant: DateTime<Utc>,
    ) -> Result<EleveDispenseRepas, EntDbError> {
        // R-RS8 : ni jour passé pour une famille, ni après l'heure limite du jour même.
        self.controler_delai_dispense(
            cmd.etablissement_id,
            cmd.activite_id,
            cmd.source,
            cmd.jour,
            maintenant,
            GesteRepas::Annuler,
        )
        .await?;
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let act = self
            .repas
            .get_activite(cmd.etablissement_id, cmd.activite_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !act.actif {
            return Err(DomainError::DispenseRepasInvalide.into());
        }
        let grilles = self
            .repas
            .list_grilles_eleve(cmd.etablissement_id, cmd.eleve_id)
            .await?;
        let covered = grilles.iter().any(|g| {
            g.activite_id == cmd.activite_id && domain_eleve::grille_couvre_jour(g, cmd.jour)
        });
        if !covered {
            return Err(DomainError::DispenseRepasInvalide.into());
        }
        let actor = cmd.actor_user_id.clone();
        let pose_par = actor.as_deref().and_then(|a| Uuid::parse_str(a).ok());
        let dispense = plan_poser_dispense_repas(cmd)?;
        self.repas.insert_dispense(&dispense, pose_par).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: dispense.etablissement_id,
                type_name: types::ELEVE_DISPENSE_REPAS_POSED.to_string(),
                aggregate: AggregateKind::Repas,
                aggregate_id: dispense.id,
                eleve_id: Some(dispense.eleve_id),
                payload: json!({
                    "activite_id": dispense.activite_id.to_string(),
                    "jour": dispense.jour.to_string(),
                    "source": dispense.source.as_str(),
                    // R0 (RR-09) : la cause est un code ; aucun texte libre ne circule.
                    "cause": dispense.cause.as_str(),
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(dispense)
    }

    /// R-RS8 avec la règle enregistrée dans la formule de l'élève. Une dispense suppose une inscription au
    /// service : c'est la formule au forfait ; la formule à réservation ne sert que si l'établissement
    /// n'a pas saisi de forfait. Les règles ne se mélangent pas. « Annulation non permise » interdit
    /// d'annuler un repas, pas de le remettre. Sans formule : le jour même avant 9 h 30.
    #[allow(clippy::too_many_arguments)]
    async fn controler_delai_dispense(
        &self,
        etab: Uuid,
        activite: Uuid,
        source: DispenseSource,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
        geste: GesteRepas,
    ) -> Result<(), EntDbError> {
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etab).await?;
        let regle: Option<(String, Option<chrono::NaiveTime>, bool, bool)> = sqlx::query_as(
            "SELECT code, heure_limite_annulation, veille, annulation_forfait_permise
               FROM ent_repas_formule
              WHERE etablissement_id = $1 AND activite_id = $2 AND code IN ('forfait', 'reservation')
              ORDER BY (code = 'forfait') DESC LIMIT 1",
        )
        .bind(etab)
        .bind(activite)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        if source == DispenseSource::Parent
            && geste == GesteRepas::Annuler
            && regle
                .as_ref()
                .is_some_and(|(code, _, _, permise)| code == "forfait" && !permise)
        {
            return Err(refus_repas(RefusRepas::AnnulationNonPermise));
        }
        let limite = regle
            .as_ref()
            .and_then(|r| r.1)
            .unwrap_or_else(heure_limite_defaut);
        let veille = regle.as_ref().is_some_and(|r| r.2);
        controle_jour_dispense_regle(source, jour, maintenant, limite, veille).map_err(refus_repas)
    }

    /// SE02 : l'établissement dit si l'élève majeur, et l'élève mineur, gèrent eux-mêmes leurs repas.
    pub(crate) async fn exiger_eleve_gere_ses_repas(
        &self,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let majeur = self.eleve_est_majeur(etab, eleve, today_utc()).await?;
        let cle = if majeur {
            "repas.annulation_eleve_majeur"
        } else {
            "repas.annulation_eleve_mineur"
        };
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etab).await?;
        let permis = crate::structure_etab::structure::booleen(&mut tx, etab, cle).await?;
        tx.commit().await?;
        if permis {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Parent (prévenance) ou staff repas / admini.
    pub async fn poser_dispense_repas_for_actor(
        &self,
        role: &str,
        cmd: PoserDispenseRepas,
        maintenant: DateTime<Utc>,
    ) -> Result<EleveDispenseRepas, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let actor_id = cmd
            .actor_user_id
            .as_ref()
            .and_then(|s| Uuid::parse_str(s).ok())
            .ok_or(EntDbError::Forbidden)?;
        match parsed {
            Role::Parent => {
                if cmd.source != DispenseSource::Parent {
                    return Err(EntDbError::Forbidden);
                }
                let lien = self
                    .lien_parent_eleve(cmd.etablissement_id, actor_id, cmd.eleve_id)
                    .await?;
                if lien.is_none() {
                    return Err(EntDbError::Forbidden);
                }
            }
            Role::Eleve => {
                // Portail élève : prévenance cantine sur son propre dossier (même source « parent » facturation).
                if cmd.source != DispenseSource::Parent {
                    return Err(EntDbError::Forbidden);
                }
                let linked = self
                    .eleve_comptes
                    .eleve_id_for_user(cmd.etablissement_id, actor_id)
                    .await?;
                if linked != Some(cmd.eleve_id) {
                    return Err(EntDbError::Forbidden);
                }
                self.exiger_eleve_gere_ses_repas(cmd.etablissement_id, cmd.eleve_id)
                    .await?;
            }
            _ if Self::role_can_manage_repas(role) => {
                if cmd.source != DispenseSource::Staff {
                    return Err(EntDbError::Forbidden);
                }
            }
            _ => return Err(EntDbError::Forbidden),
        }
        self.poser_dispense_repas(cmd, maintenant).await
    }

    pub async fn annuler_dispense_repas_for_actor(
        &self,
        etablissement_id: Uuid,
        dispense_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<EleveDispenseRepas, EntDbError> {
        let current = self
            .repas
            .get_dispense(etablissement_id, dispense_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        match parsed {
            Role::Parent => {
                if current.source != DispenseSource::Parent {
                    return Err(EntDbError::Forbidden);
                }
                let lien = self
                    .lien_parent_eleve(etablissement_id, actor_user_id, current.eleve_id)
                    .await?;
                if lien.is_none() {
                    return Err(EntDbError::Forbidden);
                }
            }
            Role::Eleve => {
                if current.source != DispenseSource::Parent {
                    return Err(EntDbError::Forbidden);
                }
                let linked = self
                    .eleve_comptes
                    .eleve_id_for_user(etablissement_id, actor_user_id)
                    .await?;
                if linked != Some(current.eleve_id) {
                    return Err(EntDbError::Forbidden);
                }
                self.exiger_eleve_gere_ses_repas(etablissement_id, current.eleve_id)
                    .await?;
            }
            _ if Self::role_can_manage_repas(role) => {}
            _ => return Err(EntDbError::Forbidden),
        }
        // R-RS8 : une famille ne rend pas un repas passé ou après l'heure limite ; le personnel a le délai a posteriori.
        let source_agissante = if matches!(parsed, Role::Parent | Role::Eleve) {
            DispenseSource::Parent
        } else {
            DispenseSource::Staff
        };
        self.controler_delai_dispense(
            etablissement_id,
            current.activite_id,
            source_agissante,
            current.jour,
            maintenant,
            GesteRepas::Remettre,
        )
        .await?;
        let annulee = plan_annuler_dispense_repas(&current, etablissement_id, dispense_id)?;
        self.repas
            .update_dispense_annulee(&annulee, Some(actor_user_id))
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_DISPENSE_REPAS_ANNULEE.to_string(),
                aggregate: AggregateKind::Repas,
                aggregate_id: annulee.id,
                eleve_id: Some(annulee.eleve_id),
                payload: json!({
                    "activite_id": annulee.activite_id.to_string(),
                    "jour": annulee.jour.to_string(),
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(annulee)
    }

    /// Volume cantine facturable (jours grille − dispenses) sur une période.
    pub async fn compter_repas_facturables_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        kind: RepasActiviteKind,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<u32, EntDbError> {
        let grilles = self
            .repas
            .list_grilles_eleve(etablissement_id, eleve_id)
            .await?;
        let activites = self.repas.list_activites(etablissement_id).await?;
        let dispenses = self
            .repas
            .list_dispenses_periode(etablissement_id, eleve_id, debut, fin)
            .await?;
        // EQ018 : un jour de fermeture n'est jamais facturé ; les autres retraits restent à valider en comptabilité.
        let (_, fermetures) = self
            .non_repas_et_fermetures(etablissement_id, debut, fin)
            .await?;
        let mut n = compter_jours_facturables(&grilles, &activites, &dispenses, kind, debut, fin)?;
        for jour in fermetures.iter().collect::<std::collections::BTreeSet<_>>() {
            n -= compter_jours_facturables(&grilles, &activites, &dispenses, kind, *jour, *jour)?
                .min(n);
        }
        Ok(n)
    }

    pub async fn list_dispenses_repas_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<EleveDispenseRepas>, EntDbError> {
        Ok(self
            .repas
            .list_dispenses_eleve(etablissement_id, eleve_id, true)
            .await?)
    }

    /// Effectifs cuisine prévus (grille − prévenances) par jour × activité.
    pub async fn volumes_repas_periode(
        &self,
        cmd: ExporterVolumesRepas,
    ) -> Result<Vec<VolumeRepasJour>, EntDbError> {
        plan_exporter_volumes_repas(&cmd)?;
        let grilles = self.repas.list_grilles_etab(cmd.etablissement_id).await?;
        let activites = self.repas.list_activites(cmd.etablissement_id).await?;
        let dispenses = self
            .repas
            .list_dispenses_etab_periode(cmd.etablissement_id, cmd.debut, cmd.fin)
            .await?;
        // EQ018 : la prévision écarte aussi les fermetures et les repas retirés (voyage, stage, exclusion…).
        let (retires, fermetures) = self
            .non_repas_et_fermetures(cmd.etablissement_id, cmd.debut, cmd.fin)
            .await?;
        let mut lignes = domain_eleve::agreger_volumes_repas_hors(
            &grilles,
            &activites,
            &dispenses,
            cmd.debut,
            cmd.fin,
            cmd.kind,
            &|eleve, act, jour| fermetures.contains(&jour) || retires.contains(&(eleve, act, jour)),
        )?;
        // R4 : les repas réservés s'ajoutent aux inscrits au forfait (jamais un jour de fermeture).
        for (activite_id, jour, nb) in self
            .repas_reservations_par_jour(cmd.etablissement_id, cmd.debut, cmd.fin)
            .await?
        {
            let Some(activite) = activites.iter().find(|a| a.id == activite_id) else {
                continue;
            };
            if fermetures.contains(&jour) || cmd.kind.is_some_and(|k| k != activite.kind) {
                continue;
            }
            let nb = u32::try_from(nb).unwrap_or(u32::MAX);
            match lignes
                .iter_mut()
                .find(|l| l.jour == jour && l.activite_id == activite_id)
            {
                Some(l) => l.nb_prevus = l.nb_prevus.saturating_add(nb),
                None => lignes.push(VolumeRepasJour {
                    jour,
                    activite_id,
                    activite_code: activite.code.clone(),
                    kind: activite.kind,
                    nb_prevus: nb,
                }),
            }
        }
        lignes.sort_by(|a, b| (a.jour, &a.activite_code).cmp(&(b.jour, &b.activite_code)));
        Ok(lignes)
    }

    pub async fn export_volumes_cuisine_for_actor(
        &self,
        role: &str,
        cmd: ExporterVolumesRepas,
    ) -> Result<(Vec<VolumeRepasJour>, Vec<u8>), EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_manage_facturation(role) {
            return Err(EntDbError::Forbidden);
        }
        let lignes = self.volumes_repas_periode(cmd).await?;
        let csv = render_volumes_cuisine_csv(&lignes);
        Ok((lignes, csv))
    }

    pub fn role_can_scan_repas(role: &str) -> bool {
        Self::peut_etablissement(role, Action::RepasScanner)
    }

    /// Pointage badge cantine : résout l'élève, contrôle grille/dispense, enregistre le passage.
    ///
    /// Lot R0 : le jour est celui d'aujourd'hui (Paris) ; un jour passé exige une saisie a posteriori du personnel
    /// de gestion (cause codée, délai) ; le badge est résolu sur l'identifiant ACTIF (un badge contesté ne passe
    /// pas) ; l'élève doit être scolarisé ce jour-là ; seule l'EMPREINTE du badge est conservée ; les consignes
    /// alimentaires publiées (audience restauration) sont rendues avec le passage et leur lecture est journalisée.
    #[allow(clippy::too_many_arguments)]
    pub async fn scan_badge_repas_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        badge: &str,
        kind: RepasActiviteKind,
        jour: NaiveDate,
        actor_user_id: Uuid,
        maintenant: DateTime<Utc>,
        a_posteriori: Option<CausePassage>,
    ) -> Result<(PassageRepas, domain_eleve::Eleve, ConsignesPassage), EntDbError> {
        let a_posteriori = Self::controle_saisie_passage(role, jour, maintenant, a_posteriori)?;
        let eleve = match self.eleves.resoudre_badge(etablissement_id, badge).await? {
            BadgeResolu::Eleve(e) => *e,
            BadgeResolu::Conteste => return Err(refus_repas(RefusRepas::BadgeConteste)),
            // Socle 40, R2 : la carte de restauration (`ent_repas_badge`), inconnue du dossier.
            BadgeResolu::Inconnu => match self.badge_resoudre(etablissement_id, badge).await? {
                Some(id) => self
                    .eleves
                    .get(etablissement_id, id)
                    .await?
                    .ok_or(DomainError::NotFound)?,
                None => return Err(DomainError::BadgeRepasInconnu.into()),
            },
        };
        let passage = self
            .enregistrer_passage_self(
                etablissement_id,
                role,
                &eleve,
                empreinte_badge(etablissement_id, badge),
                PassageSource::Badge,
                kind,
                jour,
                actor_user_id,
                a_posteriori,
            )
            .await?;
        Ok((passage.0, eleve, passage.1))
    }

    /// Passage au self d'un élève **choisi par son nom** (badge oublié, pas de lecteur) : mêmes droits, mêmes contrôles
    /// de jour, de droit au repas et de doublon qu'avec le badge. Une fiche protégée cachée à ce tiers est introuvable.
    /// L'empreinte enregistrée ne vient d'aucun badge ; la source est « manuel ».
    #[allow(clippy::too_many_arguments)]
    pub async fn passage_repas_nominatif_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        kind: RepasActiviteKind,
        jour: NaiveDate,
        actor_user_id: Uuid,
        maintenant: DateTime<Utc>,
        a_posteriori: Option<CausePassage>,
    ) -> Result<(PassageRepas, domain_eleve::Eleve, ConsignesPassage), EntDbError> {
        let a_posteriori = Self::controle_saisie_passage(role, jour, maintenant, a_posteriori)?;
        self.exiger_eleve_visible(etablissement_id, actor_user_id, role, eleve_id)
            .await?;
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let (passage, consignes) = self
            .enregistrer_passage_self(
                etablissement_id,
                role,
                &eleve,
                empreinte_badge(etablissement_id, &format!("manuel:{eleve_id}")),
                PassageSource::Manuel,
                kind,
                jour,
                actor_user_id,
                a_posteriori,
            )
            .await?;
        Ok((passage, eleve, consignes))
    }

    /// Droit de saisir un passage ce jour-là (lot R0) ; rend la cause « a posteriori » à graver.
    fn controle_saisie_passage(
        role: &str,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
        a_posteriori: Option<CausePassage>,
    ) -> Result<Option<CausePassage>, EntDbError> {
        if !Self::role_can_scan_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        if a_posteriori.is_some() && !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        controle_jour_passage(
            jour,
            maintenant,
            a_posteriori.map(|cause| SaisiePosteriori { cause }),
        )
        .map_err(refus_repas)?;
        // La cause « a posteriori » ne se grave que sur un jour réellement passé.
        Ok(a_posteriori.filter(|_| jour < domain_eleve::horloge::date_paris(maintenant)))
    }

    #[allow(clippy::too_many_arguments)]
    async fn enregistrer_passage_self(
        &self,
        etablissement_id: Uuid,
        role: &str,
        eleve: &domain_eleve::Eleve,
        badge_empreinte: String,
        source: PassageSource,
        kind: RepasActiviteKind,
        jour: NaiveDate,
        actor_user_id: Uuid,
        a_posteriori: Option<CausePassage>,
    ) -> Result<(PassageRepas, ConsignesPassage), EntDbError> {
        if eleve.status != domain_eleve::EleveStatus::Actif
            || eleve.date_sortie.is_some_and(|d| d < jour)
            || eleve.date_entree.is_some_and(|d| d > jour)
        {
            return Err(refus_repas(RefusRepas::EleveNonScolarise));
        }
        let activites = self.repas.list_activites(etablissement_id).await?;
        let act = activites
            .iter()
            .find(|a| a.actif && a.kind == kind)
            .ok_or(DomainError::NotFound)?;
        let grilles = self
            .repas
            .list_grilles_eleve(etablissement_id, eleve.id)
            .await?;
        let dispenses = self
            .repas
            .list_dispenses_periode(etablissement_id, eleve.id, jour, jour)
            .await?;
        let deja = self
            .repas
            .has_passage_actif(etablissement_id, eleve.id, act.id, jour)
            .await?;
        let passage = plan_enregistrer_passage_badge(
            EnregistrerPassageBadge {
                etablissement_id,
                eleve_id: eleve.id,
                activite_id: act.id,
                jour,
                badge_empreinte,
                source,
                a_posteriori,
                actor_user_id: Some(actor_user_id.to_string()),
            },
            &grilles,
            &dispenses,
            deja,
        )?;
        self.repas
            .insert_passage(&passage, Some(actor_user_id))
            .await?;
        // Socle 25, P9 : débit du porte-monnaie, **au mieux** : un échec ne bloque jamais le repas (R-F20).
        if let Err(e) = self
            .porte_monnaie_debiter_passage(
                etablissement_id,
                eleve.id,
                passage.id,
                kind.as_str(),
                jour,
            )
            .await
        {
            tracing::warn!(error = %e, "débit du porte-monnaie impossible : le repas est servi quand même");
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::ELEVE_REPAS_PASSAGE.to_string(),
                aggregate: AggregateKind::Repas,
                aggregate_id: passage.id,
                eleve_id: Some(eleve.id),
                // RR-07 : ni le numéro ni l'empreinte du badge dans l'événement.
                payload: json!({
                    "activite_id": act.id.to_string(),
                    "kind": kind.as_str(),
                    "jour": jour.to_string(),
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        let consignes = self
            .consignes_pour_passage(etablissement_id, role, actor_user_id, eleve.id)
            .await;
        Ok((passage, consignes))
    }

    pub async fn list_passages_repas_jour_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<PassageRepas>, EntDbError> {
        if !Self::role_can_scan_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .repas
            .list_passages_jour(etablissement_id, jour)
            .await?)
    }

    /// Historique passages badge d'un élève (staff cantine / parent lié).
    pub async fn list_passages_repas_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        eleve_id: Uuid,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<PassageRepas>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_scan_repas(role) || Self::role_can_manage_eleves(role);
        if !staff {
            if matches!(parsed, Role::Parent) {
                if self
                    .lien_parent_eleve(etablissement_id, actor_user_id, eleve_id)
                    .await?
                    .is_none()
                {
                    return Err(EntDbError::Forbidden);
                }
            } else if matches!(parsed, Role::Eleve) {
                let linked = self
                    .eleve_comptes
                    .eleve_id_for_user(etablissement_id, actor_user_id)
                    .await?;
                if linked != Some(eleve_id) {
                    return Err(EntDbError::Forbidden);
                }
            } else {
                return Err(EntDbError::Forbidden);
            }
        }
        if fin < debut {
            return Err(DomainError::NotFound.into());
        }
        Ok(self
            .repas
            .list_passages_eleve_periode(etablissement_id, eleve_id, debut, fin)
            .await?)
    }

    /// Aperçu + création facture cantine basée sur les passages badge d'un élève.
    pub async fn apercu_cantine_badge(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        debut: NaiveDate,
        fin: NaiveDate,
        kind: RepasActiviteKind,
    ) -> Result<(u32, Option<Uuid>), EntDbError> {
        let activites = self.repas.list_activites(etablissement_id).await?;
        let act_id = activites
            .iter()
            .find(|a| a.actif && a.kind == kind)
            .map(|a| a.id);
        let n = self
            .repas
            .count_passages_eleve_periode(etablissement_id, eleve_id, debut, fin, act_id)
            .await?;
        Ok((n, act_id))
    }

    pub async fn creer_facture_cantine_badge_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        foyer_id: Uuid,
        eleve_id: Uuid,
        debut: NaiveDate,
        fin: NaiveDate,
        prix_unitaire_centimes: i64,
        numero: String,
        actor_user_id: Uuid,
        kind: RepasActiviteKind,
    ) -> Result<(Facture, Vec<FactureLigne>, u32), EntDbError> {
        if !Self::role_can_manage_facturation(role) {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let (nb, _) = self
            .apercu_cantine_badge(etablissement_id, eleve_id, debut, fin, kind)
            .await?;
        let ligne = plan_ligne_cantine_depuis_passages(
            eleve_id,
            nb,
            prix_unitaire_centimes,
            Some(format!(
                "Cantine {}→{} ({} passage(s) badge)",
                debut.format("%d/%m"),
                fin.format("%d/%m"),
                nb
            )),
        )?;
        let (facture, lignes) = self
            .creer_facture_for_actor(
                role,
                CreerFacture {
                    etablissement_id,
                    foyer_id,
                    numero,
                    libelle: format!("Cantine badge {} → {}", debut, fin),
                    nature: Some(NATURE_CANTINE_BADGE.into()),
                    annee_scolaire: Some(annee_scolaire_de(debut)),
                    lignes: vec![ligne],
                    actor_user_id,
                },
            )
            .await?;
        Ok((facture, lignes, nb))
    }

    /// Preview public pour l'UI (authz facturation).
    pub async fn apercu_cantine_badge_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        debut: NaiveDate,
        fin: NaiveDate,
        kind: RepasActiviteKind,
    ) -> Result<u32, EntDbError> {
        if !Self::role_can_lire_facturation(role) {
            return Err(EntDbError::Forbidden);
        }
        let (n, _) = self
            .apercu_cantine_badge(etablissement_id, eleve_id, debut, fin, kind)
            .await?;
        Ok(n)
    }

    pub async fn list_bourse_types(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<BourseType>, EntDbError> {
        Ok(self.repas.list_bourse_types(etablissement_id).await?)
    }

    pub async fn list_bourse_types_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<BourseType>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_manage_bourses(role)
            || Self::role_can_lire_facturation(role)
            || Self::role_can_manage_eleves(role)
            || parsed.can_read_all_eleves())
        {
            return Err(EntDbError::Forbidden);
        }
        self.list_bourse_types(etablissement_id).await
    }

    pub async fn creer_bourse_type(&self, cmd: CreerBourseType) -> Result<BourseType, EntDbError> {
        let actor = cmd.actor_user_id.clone();
        let t = plan_creer_bourse_type(cmd)?;
        self.repas.upsert_bourse_type(&t).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: t.etablissement_id,
                type_name: types::BOURSE_TYPE_CREATED.to_string(),
                aggregate: AggregateKind::Bourse,
                aggregate_id: t.id,
                eleve_id: None,
                payload: json!({ "code": t.code, "libelle": t.libelle }),
                actor_user_id: actor,
            })
            .await?;
        Ok(t)
    }

    pub async fn creer_bourse_type_for_actor(
        &self,
        role: &str,
        cmd: CreerBourseType,
    ) -> Result<BourseType, EntDbError> {
        if !Self::role_can_manage_bourses(role) {
            return Err(EntDbError::Forbidden);
        }
        self.creer_bourse_type(cmd).await
    }

    pub async fn affecter_bourse(&self, cmd: AffecterBourse) -> Result<EleveBourse, EntDbError> {
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.repas
            .get_bourse_type(cmd.etablissement_id, cmd.bourse_type_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id.clone();
        let b = plan_affecter_bourse(cmd)?;
        self.repas.upsert_bourse(&b).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: b.etablissement_id,
                type_name: types::ELEVE_BOURSE_AFFECTEE.to_string(),
                aggregate: AggregateKind::Bourse,
                aggregate_id: b.id,
                eleve_id: Some(b.eleve_id),
                // Socle 26, BA0 (BD-09) : ni échelon (indice de revenus) ni procuration dans la chronologie.
                payload: json!({ "status": b.status.as_str() }),
                actor_user_id: actor,
            })
            .await?;
        Ok(b)
    }

    pub async fn affecter_bourse_for_actor(
        &self,
        role: &str,
        cmd: AffecterBourse,
    ) -> Result<EleveBourse, EntDbError> {
        if !Self::role_can_manage_bourses(role) {
            return Err(EntDbError::Forbidden);
        }
        self.affecter_bourse(cmd).await
    }

    pub async fn decider_bourse(&self, cmd: DeciderBourse) -> Result<EleveBourse, EntDbError> {
        let current = self
            .repas
            .get_bourse(cmd.etablissement_id, cmd.bourse_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id.clone();
        let b = plan_decider_bourse(&current, cmd)?;
        self.repas.upsert_bourse(&b).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: b.etablissement_id,
                type_name: types::ELEVE_BOURSE_DECIDEE.to_string(),
                aggregate: AggregateKind::Bourse,
                aggregate_id: b.id,
                eleve_id: Some(b.eleve_id),
                payload: json!({ "status": b.status.as_str() }),
                actor_user_id: actor,
            })
            .await?;

        // Socle 26, BA0 (BD-03) : plus aucun courriel ni push aux responsables (fuite à l'autre parent, au tiers lié,
        // sur un écran verrouillé) ; l'information du bénéficiaire passera par la nature `aide.decision` du socle 8,
        // adressée au seul bénéficiaire (lot BA2). D'ici là, l'événement ci-dessus suffit à la comptabilité.
        Ok(b)
    }

    pub async fn decider_bourse_for_actor(
        &self,
        role: &str,
        cmd: DeciderBourse,
    ) -> Result<EleveBourse, EntDbError> {
        if !Self::role_can_manage_bourses(role) {
            return Err(EntDbError::Forbidden);
        }
        self.decider_bourse(cmd).await
    }

    pub async fn bourses_deductibles_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<EleveBourse>, EntDbError> {
        let all = self
            .repas
            .list_bourses_eleve(etablissement_id, eleve_id)
            .await?;
        Ok(all
            .into_iter()
            .filter(|b| bourse_deductible_facture(b, jour))
            .collect())
    }

    pub fn role_can_manage_continuum(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_manage_continuum())
            .unwrap_or(false)
    }

    pub async fn ouvrir_campagne_reinscription(
        &self,
        cmd: OuvrirCampagneReinscription,
    ) -> Result<ReinscriptionCampagne, EntDbError> {
        let actor = cmd.actor_user_id.clone();
        let planned = plan_ouvrir_campagne(cmd)?;
        // Upsert : si campagne déjà connue, on la réouvre avec le même id métier.
        let campagne = if let Some(existing) = self
            .continuum
            .get_campagne(planned.etablissement_id, &planned.annee_cible)
            .await?
        {
            ReinscriptionCampagne {
                id: existing.id,
                etablissement_id: planned.etablissement_id,
                annee_cible: planned.annee_cible,
                ouverte: true,
                acompte_centimes: existing.acompte_centimes,
            }
        } else {
            planned
        };
        self.continuum.upsert_campagne(&campagne).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: campagne.etablissement_id,
                type_name: types::REINSCRIPTION_CAMPAGNE_OUVERTE.to_string(),
                aggregate: AggregateKind::Continuum,
                aggregate_id: campagne.id,
                eleve_id: None,
                payload: json!({ "annee_cible": campagne.annee_cible }),
                actor_user_id: actor,
            })
            .await?;
        Ok(campagne)
    }

    pub async fn ouvrir_campagne_reinscription_for_actor(
        &self,
        role: &str,
        cmd: OuvrirCampagneReinscription,
    ) -> Result<ReinscriptionCampagne, EntDbError> {
        if !Self::role_can_manage_continuum(role) {
            return Err(EntDbError::Forbidden);
        }
        self.ouvrir_campagne_reinscription(cmd).await
    }

    pub async fn configurer_acompte_campagne(
        &self,
        cmd: ConfigurerAcompteCampagne,
    ) -> Result<ReinscriptionCampagne, EntDbError> {
        let actor = cmd.actor_user_id.clone();
        let existing = self
            .continuum
            .get_campagne(cmd.etablissement_id, &cmd.annee_cible)
            .await?
            .ok_or(DomainError::NotFound)?;
        let updated = plan_configurer_acompte_campagne(&existing, cmd)?;
        self.continuum.upsert_campagne(&updated).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: updated.etablissement_id,
                type_name: types::REINSCRIPTION_ACOMPTE_CONFIG.to_string(),
                aggregate: AggregateKind::Continuum,
                aggregate_id: updated.id,
                eleve_id: None,
                payload: json!({
                    "annee_cible": updated.annee_cible,
                    "acompte_centimes": updated.acompte_centimes,
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(updated)
    }

    pub async fn configurer_acompte_campagne_for_actor(
        &self,
        role: &str,
        cmd: ConfigurerAcompteCampagne,
    ) -> Result<ReinscriptionCampagne, EntDbError> {
        if !Self::role_can_manage_continuum(role) {
            return Err(EntDbError::Forbidden);
        }
        self.configurer_acompte_campagne(cmd).await
    }

    pub async fn encaisse_acompte_reinscription(
        &self,
        etablissement_id: Uuid,
        foyer_id: Uuid,
        annee_scolaire: &str,
    ) -> Result<i64, EntDbError> {
        Ok(self
            .facturation
            .sum_encaisse_acompte_reinscription(etablissement_id, foyer_id, annee_scolaire)
            .await?)
    }

    /// Foyer payeur principal de l'élève (premier lien avec foyer_id).
    pub async fn foyer_principal_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        let liens = self
            .foyers
            .list_liens_eleve(etablissement_id, eleve_id)
            .await?;
        let Some((lien, foyer)) = liens
            .into_iter()
            .find_map(|l| l.foyer_id.map(|f| (l.id, f)))
        else {
            return Ok(None);
        };
        Ok(Some(
            self.foyers
                .foyer_debiteur(etablissement_id, lien, foyer)
                .await?,
        ))
    }

    pub async fn enregistrer_scolarite_annee(
        &self,
        cmd: EnregistrerScolariteAnnee,
    ) -> Result<ScolariteAnnee, EntDbError> {
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id.clone();
        let mut s = plan_enregistrer_scolarite_annee(cmd)?;
        if let Some(existing) = self
            .continuum
            .get_scolarite(s.etablissement_id, s.eleve_id, &s.annee_scolaire)
            .await?
        {
            s.id = existing.id;
        }
        self.continuum.upsert_scolarite(&s).await?;
        // Relire pour id stable si conflit.
        let saved = self
            .continuum
            .get_scolarite(s.etablissement_id, s.eleve_id, &s.annee_scolaire)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::ELEVE_SCOLARITE_ANNEE_ENREGISTREE.to_string(),
                aggregate: AggregateKind::Continuum,
                aggregate_id: saved.id,
                eleve_id: Some(saved.eleve_id),
                payload: json!({
                    "annee_scolaire": saved.annee_scolaire,
                    "statut": saved.statut.as_str(),
                    "niveau": saved.niveau,
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(saved)
    }

    /// Synchronise la scolarité « courante » depuis la projection élève (continuité fiche).
    pub async fn sync_scolarite_courante(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
        actor_user_id: Option<String>,
    ) -> Result<ScolariteAnnee, EntDbError> {
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let annee = annee_scolaire_de(jour);
        let niveau = niveau_depuis_classe_ou_mef(eleve.classe.as_deref(), eleve.mef.as_deref());
        self.enregistrer_scolarite_annee(EnregistrerScolariteAnnee {
            etablissement_id,
            eleve_id,
            annee_scolaire: annee,
            niveau,
            mef: eleve.mef.clone(),
            classe: eleve.classe.clone(),
            regime: eleve.regime.clone(),
            statut: ScolariteAnneeStatut::Courante,
            source: ScolariteSource::SyncCourante,
            passage_juridique: true,
            redoublement_possible: false,
            actor_user_id,
        })
        .await
    }

    pub async fn montee_rapide(
        &self,
        cmd: MonteeRapide,
        jour: NaiveDate,
        exiger_campagne: bool,
    ) -> Result<ScolariteAnnee, EntDbError> {
        let annee_n1 = annee_relative(&cmd.annee_courante, 1)?;
        if exiger_campagne {
            let camp = self
                .continuum
                .get_campagne(cmd.etablissement_id, &annee_n1)
                .await?;
            if !camp.map(|c| c.ouverte).unwrap_or(false) {
                return Err(DomainError::CampagneFermee.into());
            }
        }
        let courante = self
            .continuum
            .get_scolarite(cmd.etablissement_id, cmd.eleve_id, &cmd.annee_courante)
            .await?
            .ok_or(DomainError::NotFound)?;
        let opts_n = self
            .options
            .list_for_eleve(cmd.etablissement_id, cmd.eleve_id)
            .await?;
        let tuples: Vec<(OptionNature, String, String)> = opts_n
            .into_iter()
            .map(|o| (o.nature, o.code, o.libelle))
            .collect();
        let actor = cmd.actor_user_id.clone();
        let planned = plan_montee_rapide(&courante, &tuples, cmd, jour)?;
        let mut scolarite = planned.scolarite_n1;
        if let Some(existing) = self
            .continuum
            .get_scolarite(
                scolarite.etablissement_id,
                scolarite.eleve_id,
                &scolarite.annee_scolaire,
            )
            .await?
        {
            scolarite.id = existing.id;
        }
        self.continuum.upsert_scolarite(&scolarite).await?;
        for opt in &planned.options_proposees {
            self.continuum.upsert_option_annee(opt).await?;
        }
        let saved = self
            .continuum
            .get_scolarite(
                scolarite.etablissement_id,
                scolarite.eleve_id,
                &scolarite.annee_scolaire,
            )
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::ELEVE_MONTEE_RAPIDE.to_string(),
                aggregate: AggregateKind::Continuum,
                aggregate_id: saved.id,
                eleve_id: Some(saved.eleve_id),
                payload: json!({
                    "annee_scolaire": saved.annee_scolaire,
                    "niveau": saved.niveau,
                    "passage_juridique": saved.passage_juridique,
                    "redoublement_possible": saved.redoublement_possible,
                    "options_proposees": planned.options_proposees.len(),
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(saved)
    }

    pub async fn montee_rapide_for_actor(
        &self,
        role: &str,
        cmd: MonteeRapide,
        jour: NaiveDate,
    ) -> Result<ScolariteAnnee, EntDbError> {
        if !Self::role_can_manage_continuum(role) {
            return Err(EntDbError::Forbidden);
        }
        self.montee_rapide(cmd, jour, true).await
    }

    /// Lot montée N→N+1 : toutes les scolarités courantes du niveau source.
    /// Idempotent : déjà projeté / réinscrit → ignoré (pas de double geste).
    pub async fn montee_lot(
        &self,
        cmd: MonteeLot,
        jour: NaiveDate,
        exiger_campagne: bool,
    ) -> Result<LotMonteeResultat, EntDbError> {
        let niveau_want = normalize_niveau(&cmd.niveau_source);
        if niveau_want.is_empty() {
            return Err(DomainError::NiveauInconnu.into());
        }
        let annee_n1 = annee_relative(&cmd.annee_courante, 1)?;
        if exiger_campagne {
            let camp = self
                .continuum
                .get_campagne(cmd.etablissement_id, &annee_n1)
                .await?;
            if !camp.map(|c| c.ouverte).unwrap_or(false) {
                return Err(DomainError::CampagneFermee.into());
            }
        }

        // Assure une scolarité courante pour chaque élève du niveau (classe / MEF).
        let eleves = self
            .eleves
            .search(cmd.etablissement_id, "", 2000, true)
            .await?;
        for e in &eleves {
            let niv = niveau_depuis_classe_ou_mef(e.classe.as_deref(), e.mef.as_deref())
                .map(|n| normalize_niveau(&n));
            if niv.as_deref() != Some(niveau_want.as_str()) {
                continue;
            }
            let existing = self
                .continuum
                .get_scolarite(cmd.etablissement_id, e.id, &cmd.annee_courante)
                .await?;
            if existing.is_none() {
                self.sync_scolarite_courante(
                    cmd.etablissement_id,
                    e.id,
                    jour,
                    cmd.actor_user_id.clone(),
                )
                .await?;
            }
        }

        let courantes = self
            .continuum
            .list_scolarites_annee(cmd.etablissement_id, &cmd.annee_courante)
            .await?;
        let (niveau_source, niveau_cible, candidats) =
            candidats_lot_montee(&courantes, &niveau_want)?;

        let actor = cmd.actor_user_id.clone();
        let mut montes = Vec::new();
        let mut ignores = Vec::new();

        for c in candidats {
            if let Some(proj) = self
                .continuum
                .get_scolarite(cmd.etablissement_id, c.eleve_id, &annee_n1)
                .await?
            {
                if matches!(
                    proj.statut,
                    ScolariteAnneeStatut::Projetee | ScolariteAnneeStatut::Reinscription
                ) {
                    ignores.push(LotMonteeIgnore {
                        eleve_id: c.eleve_id,
                        motif: "deja_projetee".into(),
                    });
                    continue;
                }
            }
            match self
                .montee_rapide(
                    MonteeRapide {
                        etablissement_id: cmd.etablissement_id,
                        eleve_id: c.eleve_id,
                        annee_courante: cmd.annee_courante.clone(),
                        actor_user_id: actor.clone(),
                    },
                    jour,
                    false, // campagne déjà vérifiée pour le lot
                )
                .await
            {
                Ok(s) => montes.push(s.eleve_id),
                Err(EntDbError::Domain(DomainError::NiveauSansSuite)) => {
                    ignores.push(LotMonteeIgnore {
                        eleve_id: c.eleve_id,
                        motif: "niveau_sans_suite".into(),
                    });
                }
                Err(EntDbError::Domain(DomainError::NiveauInconnu)) => {
                    ignores.push(LotMonteeIgnore {
                        eleve_id: c.eleve_id,
                        motif: "niveau_inconnu".into(),
                    });
                }
                Err(e) => {
                    ignores.push(LotMonteeIgnore {
                        eleve_id: c.eleve_id,
                        motif: format!("erreur:{e}"),
                    });
                }
            }
        }

        let resultat = LotMonteeResultat {
            niveau_source,
            niveau_cible,
            annee_courante: cmd.annee_courante.clone(),
            annee_cible: annee_n1,
            montes,
            ignores,
        };

        self.events
            .publish(MetierEventDraft {
                etablissement_id: cmd.etablissement_id,
                type_name: types::ELEVE_MONTEE_LOT.to_string(),
                aggregate: AggregateKind::Continuum,
                aggregate_id: cmd.etablissement_id,
                eleve_id: None,
                payload: json!({
                    "niveau_source": resultat.niveau_source,
                    "niveau_cible": resultat.niveau_cible,
                    "annee_courante": resultat.annee_courante,
                    "annee_cible": resultat.annee_cible,
                    "montes": resultat.montes.len(),
                    "ignores": resultat.ignores.len(),
                }),
                actor_user_id: actor,
            })
            .await?;

        Ok(resultat)
    }

    pub async fn montee_lot_for_actor(
        &self,
        role: &str,
        cmd: MonteeLot,
        jour: NaiveDate,
    ) -> Result<LotMonteeResultat, EntDbError> {
        if !Self::role_can_manage_continuum(role) {
            return Err(EntDbError::Forbidden);
        }
        self.montee_lot(cmd, jour, true).await
    }

    /// Aperçu des candidats d'un lot (sans écrire).
    pub async fn candidats_montee_lot(
        &self,
        etablissement_id: Uuid,
        annee_courante: &str,
        niveau_source: &str,
        jour: NaiveDate,
    ) -> Result<(String, String, Vec<ScolariteAnnee>), EntDbError> {
        let niveau_want = normalize_niveau(niveau_source);
        if niveau_want.is_empty() {
            return Err(DomainError::NiveauInconnu.into());
        }
        let eleves = self.eleves.search(etablissement_id, "", 2000, true).await?;
        for e in &eleves {
            let niv = niveau_depuis_classe_ou_mef(e.classe.as_deref(), e.mef.as_deref())
                .map(|n| normalize_niveau(&n));
            if niv.as_deref() != Some(niveau_want.as_str()) {
                continue;
            }
            if self
                .continuum
                .get_scolarite(etablissement_id, e.id, annee_courante)
                .await?
                .is_none()
            {
                self.sync_scolarite_courante(etablissement_id, e.id, jour, None)
                    .await?;
            }
        }
        let courantes = self
            .continuum
            .list_scolarites_annee(etablissement_id, annee_courante)
            .await?;
        let (src, cible, refs) = candidats_lot_montee(&courantes, &niveau_want)?;
        Ok((src, cible, refs.into_iter().cloned().collect()))
    }

    pub async fn choisir_option_n1(
        &self,
        cmd: ChoisirOptionN1,
        exiger_campagne: bool,
    ) -> Result<OptionAnnee, EntDbError> {
        if exiger_campagne {
            let camp = self
                .continuum
                .get_campagne(cmd.etablissement_id, &cmd.annee_scolaire)
                .await?;
            if !camp.map(|c| c.ouverte).unwrap_or(false) {
                return Err(DomainError::CampagneFermee.into());
            }
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id.clone();
        let opt = plan_choisir_option_n1(cmd)?;
        self.continuum.upsert_option_annee(&opt).await?;
        let saved = self
            .continuum
            .list_options_annee(opt.etablissement_id, opt.eleve_id, &opt.annee_scolaire)
            .await?
            .into_iter()
            .find(|o| o.code == opt.code && o.nature == opt.nature)
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::ELEVE_OPTION_N1_CHOISIE.to_string(),
                aggregate: AggregateKind::Continuum,
                aggregate_id: saved.id,
                eleve_id: Some(saved.eleve_id),
                payload: json!({
                    "annee_scolaire": saved.annee_scolaire,
                    "code": saved.code,
                    "statut": saved.statut.as_str(),
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(saved)
    }

    /// Parent lié : choisir / retenir une option académique N+1 si campagne ouverte.
    pub async fn choisir_option_n1_for_parent(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
        cmd: ChoisirOptionN1,
    ) -> Result<OptionAnnee, EntDbError> {
        if cmd.etablissement_id != etablissement_id {
            return Err(DomainError::TenantMismatch.into());
        }
        if !self
            .est_titulaire_autorise(etablissement_id, parent_user_id, cmd.eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.choisir_option_n1(cmd, true).await
    }

    pub async fn get_campagne_reinscription(
        &self,
        etablissement_id: Uuid,
        annee_cible: &str,
    ) -> Result<Option<ReinscriptionCampagne>, EntDbError> {
        Ok(self
            .continuum
            .get_campagne(etablissement_id, annee_cible)
            .await?)
    }

    pub async fn options_continuum_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        annee_scolaire: &str,
    ) -> Result<Vec<OptionAnnee>, EntDbError> {
        Ok(self
            .continuum
            .list_options_annee(etablissement_id, eleve_id, annee_scolaire)
            .await?)
    }

    pub async fn scolarite_eleve_annee(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        annee_scolaire: &str,
    ) -> Result<Option<ScolariteAnnee>, EntDbError> {
        Ok(self
            .continuum
            .get_scolarite(etablissement_id, eleve_id, annee_scolaire)
            .await?)
    }

    pub async fn poser_exigence_doc(
        &self,
        cmd: PoserExigenceDoc,
    ) -> Result<ExigenceDocReinscription, EntDbError> {
        let actor = cmd.actor_user_id.clone();
        let ex = plan_poser_exigence_doc(cmd)?;
        self.continuum.upsert_exigence_doc(&ex).await?;
        let saved = self
            .continuum
            .list_exigences_doc(ex.etablissement_id, &ex.annee_cible)
            .await?
            .into_iter()
            .find(|e| e.code == ex.code)
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::REINSCRIPTION_EXIGENCE_DOC.to_string(),
                aggregate: AggregateKind::Continuum,
                aggregate_id: saved.id,
                eleve_id: None,
                payload: json!({
                    "annee_cible": saved.annee_cible,
                    "code": saved.code,
                    "obligatoire": saved.obligatoire,
                }),
                actor_user_id: actor,
            })
            .await?;
        Ok(saved)
    }

    pub async fn poser_exigence_doc_for_actor(
        &self,
        role: &str,
        cmd: PoserExigenceDoc,
    ) -> Result<ExigenceDocReinscription, EntDbError> {
        if !Self::role_can_manage_continuum(role) {
            return Err(EntDbError::Forbidden);
        }
        self.poser_exigence_doc(cmd).await
    }

    pub async fn list_exigences_doc(
        &self,
        etablissement_id: Uuid,
        annee_cible: &str,
    ) -> Result<Vec<ExigenceDocReinscription>, EntDbError> {
        Ok(self
            .continuum
            .list_exigences_doc(etablissement_id, annee_cible)
            .await?)
    }

    /// Parent dépose un document famille pour satisfaire une vanne réinscription.
    pub async fn deposer_doc_reinscription_for_parent(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
        eleve_id: Uuid,
        annee_cible: &str,
        code: &str,
        titre: &str,
        mime_type: Option<&str>,
        contenu: Option<&[u8]>,
    ) -> Result<EleveDocument, EntDbError> {
        if !self
            .est_titulaire_autorise(etablissement_id, parent_user_id, eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let camp = self
            .continuum
            .get_campagne(etablissement_id, annee_cible)
            .await?;
        if !camp.map(|c| c.ouverte).unwrap_or(false) {
            return Err(DomainError::CampagneFermee.into());
        }
        let code_norm = code.trim().to_ascii_uppercase();
        let exigences = self
            .continuum
            .list_exigences_doc(etablissement_id, annee_cible)
            .await?;
        let exigence = exigences
            .iter()
            .find(|e| e.code == code_norm)
            .ok_or(DomainError::ExigenceDocInvalide)?;
        let mime = mime_type
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("application/pdf");
        let cmd = DeposerDocument {
            etablissement_id,
            eleve_id,
            tiroir: exigence.tiroir,
            titre: if titre.trim().is_empty() {
                exigence.libelle.clone()
            } else {
                titre.to_string()
            },
            code: Some(code_norm),
            mime_type: Some(mime.into()),
            storage_key: if contenu.is_some() {
                None
            } else {
                Some(format!(
                    "reinscription/{etablissement_id}/{eleve_id}/{}.pdf",
                    exigence.code
                ))
            },
            confidentialite: DocConfidentialite::Standard,
            actor_user_id: parent_user_id,
        };
        if contenu.is_some() {
            self.deposer_document_with_contenu(cmd, contenu).await
        } else {
            self.deposer_document(cmd).await
        }
    }

    /// Parent confirme la réinscription N+1 (statut → reinscription).
    pub async fn confirmer_reinscription_for_parent(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
        cmd: ConfirmerReinscription,
    ) -> Result<ScolariteAnnee, EntDbError> {
        if cmd.etablissement_id != etablissement_id {
            return Err(DomainError::TenantMismatch.into());
        }
        if !self
            .est_titulaire_autorise(etablissement_id, parent_user_id, cmd.eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let camp = self
            .continuum
            .get_campagne(etablissement_id, &cmd.annee_scolaire)
            .await?
            .ok_or(DomainError::CampagneFermee)?;
        if !camp.ouverte {
            return Err(DomainError::CampagneFermee.into());
        }
        let projection = self
            .continuum
            .get_scolarite(etablissement_id, cmd.eleve_id, &cmd.annee_scolaire)
            .await?
            .ok_or(DomainError::ReinscriptionNonPrete)?;
        let exigences = self
            .continuum
            .list_exigences_doc(etablissement_id, &cmd.annee_scolaire)
            .await?;
        let docs = self
            .documents
            .list_documents_eleve(etablissement_id, cmd.eleve_id)
            .await?;
        assert_vannes_documents(&exigences, &docs)?;
        let foyer_id = self
            .foyer_principal_eleve(etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let encaisse_acompte = self
            .encaisse_acompte_reinscription(etablissement_id, foyer_id, &cmd.annee_scolaire)
            .await?;
        assert_vanne_acompte(camp.acompte_centimes, encaisse_acompte)?;
        let actor = cmd.actor_user_id.clone();
        let updated = plan_confirmer_reinscription_parent(&projection, cmd)?;
        self.continuum.upsert_scolarite(&updated).await?;
        let saved = self
            .continuum
            .get_scolarite(etablissement_id, updated.eleve_id, &updated.annee_scolaire)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::ELEVE_REINSCRIPTION_CONFIRMEE.to_string(),
                aggregate: AggregateKind::Continuum,
                aggregate_id: saved.id,
                eleve_id: Some(saved.eleve_id),
                payload: json!({
                    "annee_scolaire": saved.annee_scolaire,
                    "niveau": saved.niveau,
                    "statut": saved.statut.as_str(),
                }),
                actor_user_id: actor.clone(),
            })
            .await?;

        // Accusé à la famille.
        self.aviser_famille(
            etablissement_id,
            saved.eleve_id,
            &crate::ntf::catalogue::REINSCRIPTION_CONFIRMEE,
            saved.id,
        )
        .await;
        // Accusé push (inclut le parent qui confirme — pas de skip actor).

        Ok(saved)
    }

    /// État des vannes docs pour un élève / année cible.
    pub async fn vannes_docs_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        annee_cible: &str,
    ) -> Result<(Vec<ExigenceDocReinscription>, Vec<String>), EntDbError> {
        let exigences = self
            .continuum
            .list_exigences_doc(etablissement_id, annee_cible)
            .await?;
        let docs = self
            .documents
            .list_documents_eleve(etablissement_id, eleve_id)
            .await?;
        let manquants = codes_documents_manquants(&exigences, &docs);
        Ok((exigences, manquants))
    }

    pub fn role_can_manage_vs_referentiels(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_manage_vs_referentiels())
            .unwrap_or(false)
    }

    pub fn role_can_gerer_sorties(role: &str) -> bool {
        Self::peut_etablissement(role, Action::SortiesGerer)
    }

    pub fn role_can_controle_sortie(role: &str) -> bool {
        Self::peut_etablissement(role, Action::SortiesControler)
    }

    /// Consentement permanent parent, ou forbid établissement (staff).
    pub async fn upsert_autorisation_sortie_for_actor(
        &self,
        role: &str,
        cmd: UpsertAutorisationSortie,
    ) -> Result<AutorisationSortie, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let is_staff = Self::role_can_gerer_sorties(role);
        // AS2 : l'élève majeur choisit lui-même, dans les mêmes limites qu'un responsable.
        let majeur = parsed == Role::Eleve
            && self
                .eleve_comptes
                .eleve_id_for_user(cmd.etablissement_id, cmd.actor_user_id)
                .await?
                == Some(cmd.eleve_id)
            && {
                let jour = self.horloge_sortie(cmd.etablissement_id).await?.0;
                self.eleve_est_majeur(cmd.etablissement_id, cmd.eleve_id, jour)
                    .await?
            };
        let is_parent = matches!(parsed, Role::Parent) || majeur;
        if !is_parent && !is_staff {
            return Err(EntDbError::Forbidden);
        }
        if is_parent {
            if cmd.interdit_etablissement {
                return Err(EntDbError::Forbidden);
            }
            // Revue finale socle 1 : le droit coché « autoriser les sorties » du lien
            // est exigé (il n'était lu que par l'ancienne UI).
            if !majeur
                && !self
                    .lien_parent_eleve(cmd.etablissement_id, cmd.actor_user_id, cmd.eleve_id)
                    .await?
                    .is_some_and(|l| l.peut_autoriser_sorties)
            {
                return Err(EntDbError::Forbidden);
            }
            // Parent ne peut pas lever un forbid déjà posé.
            if let Some(cur) = self
                .sorties
                .get_autorisation(cmd.etablissement_id, cmd.eleve_id)
                .await?
            {
                if cur.interdit_etablissement {
                    return Err(EntDbError::Forbidden);
                }
            }
        }
        let mut planned = plan_upsert_autorisation_sortie(cmd)?;
        if is_parent && !planned.interdit_etablissement {
            let eleve = self
                .eleves
                .get(planned.etablissement_id, planned.eleve_id)
                .await?
                .ok_or(DomainError::NotFound)?;
            let (niveau, regime) = self
                .regles_eleve(
                    planned.etablissement_id,
                    eleve.classe.as_deref(),
                    eleve.mef.as_deref(),
                    eleve.regime.as_deref(),
                )
                .await?;
            planned = appliquer_regle_niveau_parent(planned, niveau.as_ref())?;
            planned = appliquer_regle_regime_parent(planned, regime.as_ref())?;
        }
        self.sorties.upsert_autorisation(&planned).await?;
        if is_parent {
            self.oublier_ecart_sortie(planned.etablissement_id, planned.eleve_id)
                .await?;
        }
        let saved = self
            .sorties
            .get_autorisation(planned.etablissement_id, planned.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::SORTIE_AUTORISATION.to_string(),
                aggregate: AggregateKind::Sortie,
                aggregate_id: saved.id,
                eleve_id: Some(saved.eleve_id),
                payload: json!({
                    "matin": saved.matin,
                    "midi": saved.midi,
                    "soir": saved.soir,
                    "interdit_etablissement": saved.interdit_etablissement,
                }),
                actor_user_id: Some(saved.updated_by_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn upsert_sortie_regle_niveau_for_actor(
        &self,
        role: &str,
        cmd: UpsertSortieRegleNiveau,
    ) -> Result<SortieRegleNiveau, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_upsert_sortie_regle_niveau(cmd)?;
        self.sorties.upsert_regle_niveau(&planned).await?;
        let saved = self
            .sorties
            .get_regle_niveau(planned.etablissement_id, &planned.niveau)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::SORTIE_AUTORISATION.to_string(),
                aggregate: AggregateKind::Sortie,
                aggregate_id: saved.id,
                eleve_id: None,
                payload: json!({
                    "regle_niveau": saved.niveau,
                    "choix_parent_interdit": saved.choix_parent_interdit,
                    "matin": saved.matin_autorise,
                    "midi": saved.midi_autorise,
                    "soir": saved.soir_autorise,
                }),
                actor_user_id: Some(saved.updated_by_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn list_sortie_regles_niveau_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<SortieRegleNiveau>, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.sorties.list_regles_niveau(etablissement_id).await?)
    }

    pub async fn upsert_sortie_regle_regime_for_actor(
        &self,
        role: &str,
        cmd: UpsertSortieRegleRegime,
    ) -> Result<SortieRegleRegime, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_upsert_sortie_regle_regime(cmd)?;
        self.sorties.upsert_regle_regime(&planned).await?;
        let saved = self
            .sorties
            .get_regle_regime(planned.etablissement_id, planned.regime.as_str())
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::SORTIE_AUTORISATION.to_string(),
                aggregate: AggregateKind::Sortie,
                aggregate_id: saved.id,
                eleve_id: None,
                payload: json!({
                    "regle_regime": saved.regime.as_str(),
                    "choix_parent_interdit": saved.choix_parent_interdit,
                    "matin": saved.matin_autorise,
                    "midi": saved.midi_autorise,
                    "soir": saved.soir_autorise,
                }),
                actor_user_id: Some(saved.updated_by_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn list_sortie_regles_regime_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<SortieRegleRegime>, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.sorties.list_regles_regime(etablissement_id).await?)
    }

    pub async fn get_recap_sortie_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<RecapSortieEleve, EntDbError> {
        self.exiger_perimetre_prof(etablissement_id, actor_user_id, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        match parsed {
            Role::Parent => {
                if self
                    .lien_parent_eleve(etablissement_id, actor_user_id, eleve_id)
                    .await?
                    .is_none()
                {
                    return Err(EntDbError::Forbidden);
                }
            }
            Role::Eleve => {
                let linked = self
                    .eleve_comptes
                    .eleve_id_for_user(etablissement_id, actor_user_id)
                    .await?;
                if linked != Some(eleve_id) {
                    return Err(EntDbError::Forbidden);
                }
            }
            r if Self::role_can_gerer_sorties(role) || r.can_read_all_eleves() => {}
            _ => return Err(EntDbError::Forbidden),
        }
        let autorisation = self
            .sorties
            .get_autorisation(etablissement_id, eleve_id)
            .await?;
        let autorisation = self
            .accord_affiche(etablissement_id, eleve_id, autorisation)
            .await?;
        let demandes_ouvertes = self
            .sorties
            .list_demandes_eleve(etablissement_id, eleve_id, true)
            .await?;
        Ok(RecapSortieEleve {
            eleve_id,
            autorisation,
            demandes_ouvertes,
        })
    }

    pub async fn demander_sortie_exceptionnelle_for_actor(
        &self,
        role: &str,
        cmd: DemanderSortieExceptionnelle,
    ) -> Result<DemandeSortieExceptionnelle, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        match parsed {
            Role::Parent => {
                // Revue finale socle 1 : droit coché « autoriser les sorties » exigé.
                if !self
                    .lien_parent_eleve(cmd.etablissement_id, cmd.actor_user_id, cmd.eleve_id)
                    .await?
                    .is_some_and(|l| l.peut_autoriser_sorties)
                {
                    return Err(EntDbError::Forbidden);
                }
            }
            Role::Eleve => {
                let linked = self
                    .eleve_comptes
                    .eleve_id_for_user(cmd.etablissement_id, cmd.actor_user_id)
                    .await?;
                if linked != Some(cmd.eleve_id) {
                    return Err(EntDbError::Forbidden);
                }
                // Un élève mineur ne demande pas lui-même à sortir : un responsable le fait.
                let jour = self.horloge_sortie(cmd.etablissement_id).await?.0;
                if !self
                    .eleve_est_majeur(cmd.etablissement_id, cmd.eleve_id, jour)
                    .await?
                {
                    return Err(EntDbError::Forbidden);
                }
            }
            _ if Self::role_can_gerer_sorties(role) => {}
            _ => return Err(EntDbError::Forbidden),
        }
        if let Some(auth) = self
            .sorties
            .get_autorisation(cmd.etablissement_id, cmd.eleve_id)
            .await?
        {
            if auth.interdit_etablissement {
                return Err(EntDbError::Domain(DomainError::SortieDemandeInvalide));
            }
        }
        // Famille : pas de demande pour un jour passé, motif borné.
        if matches!(parsed, Role::Parent | Role::Eleve) {
            let jour = self.horloge_sortie(cmd.etablissement_id).await?.0;
            if cmd.jour < jour.min(today_utc()) || cmd.motif.chars().count() > 500 {
                return Err(EntDbError::Domain(DomainError::SortieDemandeInvalide));
            }
        }
        let dem = plan_demander_sortie_exceptionnelle(cmd)?;
        self.sorties.insert_demande(&dem).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: dem.etablissement_id,
                type_name: types::SORTIE_DEMANDE.to_string(),
                aggregate: AggregateKind::Sortie,
                aggregate_id: dem.id,
                eleve_id: Some(dem.eleve_id),
                payload: json!({
                    "jour": dem.jour.to_string(),
                    "creneau": dem.creneau.as_str(),
                    "motif": dem.motif,
                    "statut": dem.statut.as_str(),
                }),
                actor_user_id: Some(dem.demande_par_user_id.to_string()),
            })
            .await?;
        Ok(dem)
    }

    pub async fn decider_demande_sortie_for_actor(
        &self,
        role: &str,
        cmd: DeciderDemandeSortie,
    ) -> Result<DemandeSortieExceptionnelle, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .sorties
            .get_demande(cmd.etablissement_id, cmd.demande_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let decided = plan_decider_demande_sortie(&current, cmd)?;
        self.sorties.update_demande(&decided).await?;
        let mut tx = TenantTx::begin(self.pool(), decided.etablissement_id).await?;
        crate::sorties_suivi::aviser_sortie(
            &mut tx,
            decided.etablissement_id,
            decided.eleve_id,
            decided.id,
            format!(
                "sorties.decision:{}:{}",
                decided.id,
                decided.statut.as_str()
            ),
            "Réponse à votre demande de sortie",
            "La vie scolaire a répondu à une demande de sortie : ouvrez ScolIA.",
        )
        .await?;
        tx.commit().await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: decided.etablissement_id,
                type_name: types::SORTIE_DECISION.to_string(),
                aggregate: AggregateKind::Sortie,
                aggregate_id: decided.id,
                eleve_id: Some(decided.eleve_id),
                payload: json!({
                    "statut": decided.statut.as_str(),
                    "creneau": decided.creneau.as_str(),
                    "jour": decided.jour.to_string(),
                }),
                actor_user_id: decided.decided_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        Ok(decided)
    }

    pub async fn list_demandes_sortie_en_attente_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeSortieExceptionnelle>, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .sorties
            .list_demandes_en_attente(etablissement_id)
            .await?)
    }

    pub async fn upsert_sortie_param_for_actor(
        &self,
        role: &str,
        cmd: UpsertSortieParamEtab,
    ) -> Result<SortieParamEtab, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_upsert_sortie_param(cmd)?;
        self.sorties.upsert_param(&planned).await?;
        Ok(self
            .sorties
            .get_param(planned.etablissement_id)
            .await?
            .ok_or(DomainError::NotFound)?)
    }

    pub async fn get_sortie_param_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Option<SortieParamEtab>, EntDbError> {
        if !Self::role_can_gerer_sorties(role) && !Self::role_can_controle_sortie(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.sorties.get_param(etablissement_id).await?)
    }

    /// Contrôle badge portail : évalue + journalise (permanent / exception / autre site EDT).
    pub async fn controle_sortie_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
        creneau: SortieCreneau,
        site_portail: Option<String>,
        maintenant: Option<NaiveTime>,
    ) -> Result<ControleSortie, EntDbError> {
        if !Self::role_can_controle_sortie(role) {
            return Err(EntDbError::Forbidden);
        }
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let auth = self
            .sorties
            .get_autorisation(etablissement_id, eleve_id)
            .await?;
        let auth = self
            .autorisation_du_jour(etablissement_id, &eleve, auth, jour)
            .await?;
        let demandes = self
            .sorties
            .list_demandes_jour(etablissement_id, eleve_id, jour)
            .await?;
        let param = self.sorties.get_param(etablissement_id).await?;
        let mut ctx = ControleSortieContexteSite {
            autoriser_changement_site: param
                .as_ref()
                .map(|p| p.autoriser_changement_site)
                .unwrap_or(false),
            site_portail: site_portail.filter(|s| !s.trim().is_empty()),
            maintenant,
            creneaux_apres: Vec::new(),
        };
        if ctx.autoriser_changement_site {
            if let Some(classe) = eleve.classe.as_deref() {
                let tous = self.edt.list_pour_jour(etablissement_id, jour).await?;
                ctx.creneaux_apres = tous
                    .into_iter()
                    .filter(|c| c.classe == classe && !c.site.trim().is_empty())
                    .map(|c| SortieEdtApercu {
                        heure_debut: c.heure_debut,
                        site: c.site,
                    })
                    .collect();
            }
        }
        let mut ctrl = plan_controle_sortie_avec_contexte(
            etablissement_id,
            eleve_id,
            jour,
            creneau,
            auth.as_ref(),
            &demandes,
            actor_user_id,
            &ctx,
        )?;
        // AS3 : une restriction en cours l'emporte sur l'accord et sur la demande acceptée.
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        let restriction =
            crate::sorties_suivi::restriction_du_jour(&mut tx, etablissement_id, eleve_id, jour)
                .await?;
        tx.commit().await?;
        if let Some(au) = restriction {
            ctrl.verdict = domain_eleve::ControleSortieVerdict::Refusee;
            ctrl.source = domain_eleve::ControleSortieSource::Interdit;
            ctrl.motif = format!("Sortie restreinte jusqu'au {}", au.format("%d/%m/%Y"));
        }
        self.sorties.insert_controle(&ctrl).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::SORTIE_CONTROLE.to_string(),
                aggregate: AggregateKind::Sortie,
                aggregate_id: ctrl.id,
                eleve_id: Some(eleve_id),
                payload: json!({
                    "verdict": ctrl.verdict.as_str(),
                    "source": ctrl.source.as_str(),
                    "creneau": ctrl.creneau.as_str(),
                    "motif": ctrl.motif,
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(ctrl)
    }

    pub async fn list_controles_sortie_jour_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<ControleSortie>, EntDbError> {
        if !Self::role_can_controle_sortie(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .sorties
            .list_controles_jour(etablissement_id, jour)
            .await?)
    }

    /// Ferme les séjours d'internat d'un élève à son départ de l'établissement.
    pub(crate) async fn clore_sejours_internat_depart(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
        au: NaiveDate,
    ) -> Result<(), EntDbError> {
        let mut tx = crate::tenant_tx::TenantTx::begin(&self.pool, etab)
            .await
            .map_err(|e| EntDbError::Domain(crate::pg_err::map_sqlx("internat", e)))?;
        crate::internat_hebergement::clore_sejours_depart_tx(&mut tx, etab, eleve_id, au).await?;
        tx.commit()
            .await
            .map_err(|e| EntDbError::Domain(crate::pg_err::map_sqlx("internat", e)))?;
        Ok(())
    }

    pub fn role_can_gerer_internat(role: &str) -> bool {
        Self::peut_etablissement(role, Action::InternatGerer)
    }

    pub async fn creer_chambre_internat_for_actor(
        &self,
        role: &str,
        cmd: CreerChambreInternat,
    ) -> Result<ChambreInternat, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_chambre_internat(cmd)?;
        self.internat.insert_chambre(&planned).await?;
        let saved = self
            .internat
            .get_chambre(planned.etablissement_id, planned.id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::INTERNAT_CHAMBRE.to_string(),
                aggregate: AggregateKind::Internat,
                aggregate_id: saved.id,
                eleve_id: None,
                payload: json!({
                    "code": saved.code,
                    "batiment": saved.batiment,
                    "capacite": saved.capacite,
                    "genre": saved.genre.as_str(),
                }),
                actor_user_id: Some(saved.created_by_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn list_chambres_internat_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<ChambreInternat>, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.internat.list_chambres(etablissement_id, true).await?)
    }

    /// Affectation d'un interne à une chambre (INT-116). Toutes les règles (régime daté du socle 2,
    /// public de la chambre, interdiction de contact, capacité sous verrou, un lit par élève et par
    /// date) sont appliquées dans UNE transaction par `internat_hebergement` (R-IT1, R-IT10 à R-IT12).
    pub async fn affecter_eleve_internat_for_actor(
        &self,
        role: &str,
        cmd: AffecterEleveInternat,
    ) -> Result<AffectationInternat, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        self.affecter_internat(crate::internat_hebergement::DemandeAffectation::depuis_cmd(
            cmd,
        ))
        .await
    }

    pub async fn clore_affectation_internat_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        affectation_id: Uuid,
        fin: NaiveDate,
        actor_user_id: Uuid,
    ) -> Result<AffectationInternat, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .internat
            .get_affectation(etablissement_id, affectation_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let closed = plan_clore_affectation_internat(current, etablissement_id, fin)?;
        self.internat.update_affectation_fin(&closed).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::INTERNAT_AFFECTATION.to_string(),
                aggregate: AggregateKind::Internat,
                aggregate_id: closed.id,
                eleve_id: Some(closed.eleve_id),
                payload: json!({
                    "fin": fin.to_string(),
                    "cloture": true,
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(closed)
    }

    /// Pointage d'une nuit (INT, R-IT13) : AJOUTE un fait horodaté, n'écrase jamais l'existant.
    /// Nuit future refusée ; nuit passée avec motif codé ; élève non hébergé cette nuit-là refusé.
    pub async fn pointer_presence_internat_for_actor(
        &self,
        role: &str,
        cmd: PointerPresenceInternat,
    ) -> Result<PresenceInternat, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        let aff = self
            .internat
            .get_affectation_active(cmd.etablissement_id, cmd.eleve_id, cmd.jour)
            .await?
            .ok_or(DomainError::InternatAffectationInvalide)?;
        let nuit = self.internat.nuit_courante(cmd.etablissement_id).await?;
        let motif_texte = cmd
            .motif_correction_texte
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string);
        let planned = plan_pointer_presence_internat(cmd, &aff, nuit)?;
        self.internat
            .insert_presence_fait(&planned, motif_texte.as_deref())
            .await?;
        let saved = self
            .internat
            .get_presence(planned.etablissement_id, planned.eleve_id, planned.jour)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::INTERNAT_PRESENCE.to_string(),
                aggregate: AggregateKind::Internat,
                aggregate_id: planned.id,
                eleve_id: Some(saved.eleve_id),
                payload: json!({
                    "jour": saved.jour.to_string(),
                    "statut": planned.statut.as_str(),
                    "correction": planned.motif_correction_code.is_some(),
                }),
                actor_user_id: Some(planned.actor_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    /// Historique des faits d'un élève pour une nuit (le plus ancien d'abord) : rien n'est effacé.
    pub async fn historique_presence_internat_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<PresenceInternat>, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .internat
            .list_presence_faits(etablissement_id, eleve_id, jour)
            .await?)
    }

    pub async fn list_presences_internat_jour_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<PresenceInternat>, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .internat
            .list_presences_jour(etablissement_id, jour)
            .await?)
    }

    pub async fn list_affectations_internat_jour_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<AffectationInternat>, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .internat
            .list_affectations_actives(etablissement_id, jour)
            .await?)
    }

    pub async fn count_msg_non_lus_par_fils(
        &self,
        etablissement_id: Uuid,
        lecteur_user_id: Uuid,
        fil_ids: &[Uuid],
    ) -> Result<std::collections::HashMap<Uuid, i64>, EntDbError> {
        Ok(self
            .messages
            .count_non_lus_par_fils(etablissement_id, lecteur_user_id, fil_ids)
            .await?)
    }

    pub async fn creer_suivi_internat_for_actor(
        &self,
        role: &str,
        cmd: CreerSuiviInternat,
    ) -> Result<SuiviInternat, EntDbError> {
        if !Self::role_can_gerer_internat(role) {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_creer_suivi_internat(cmd)?;
        self.internat.insert_suivi(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::INTERNAT_SUIVI.to_string(),
                aggregate: AggregateKind::Internat,
                aggregate_id: planned.id,
                eleve_id: Some(planned.eleve_id),
                payload: json!({
                    "jour": planned.jour.to_string(),
                    "visible_famille": planned.visible_famille,
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    /// Fiche d'internat d'un élève. **Seuls** les rôles `internat.gerer` (équipe d'internat, CPE,
    /// direction, administration) lisent l'hébergement, la présence et les suivis privés (RI-03,
    /// NJ-16, NJ-21) ; la lecture des suivis privés est journalisée (R-IT38, E7). Professeur,
    /// infirmerie, psychologue, comptabilité, accueil et personnel de base n'ont aucun accès ; une
    /// famille ne voit que les suivis publiés dans le bilan, pour son enfant.
    pub async fn get_recap_internat_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<RecapInternatEleve, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_gerer_internat(role);
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        if staff {
            self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
                .await?;
        }
        if parent
            && !self
                .est_titulaire_autorise(etablissement_id, user_id, eleve_id)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        self.eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let affectation = self
            .internat
            .get_affectation_active(etablissement_id, eleve_id, jour)
            .await?;
        let chambre = if let Some(ref a) = affectation {
            self.internat
                .get_chambre(etablissement_id, a.chambre_id)
                .await?
        } else {
            None
        };
        let presence_du_jour = self
            .internat
            .get_presence(etablissement_id, eleve_id, jour)
            .await?;
        // Les suivis privés ne sortent que pour l'équipe habilitée, et la lecture laisse une trace.
        let suivis_famille = self
            .internat
            .list_suivis_eleve(etablissement_id, eleve_id, !staff)
            .await?;
        if staff {
            self.journaliser_lecture_internat(
                etablissement_id,
                user_id,
                Some(eleve_id),
                "lecture_suivis_prives",
                "Lecture de la fiche d'internat (suivis privés compris)",
            )
            .await?;
        }
        Ok(RecapInternatEleve {
            affectation,
            chambre,
            presence_du_jour,
            suivis_famille,
        })
    }

    pub fn role_can_gerer_dispenses_vs(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_gerer_dispenses_vs())
            .unwrap_or(false)
    }

    /// Dispense posée directement : réservée au personnel habilité. Une famille ou un élève passe par la
    /// demande (`/assiduite/...`), qui attend la décision de l'établissement.
    pub async fn poser_dispense_vs_for_actor(
        &self,
        role: &str,
        cmd: PoserDispenseVs,
    ) -> Result<DispenseVs, EntDbError> {
        Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !Self::role_can_gerer_dispenses_vs(role) {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_poser_dispense_vs(cmd)?;
        self.dispenses_vs.insert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::DISPENSE_VS.to_string(),
                aggregate: AggregateKind::DispenseVs,
                aggregate_id: planned.id,
                eleve_id: Some(planned.eleve_id),
                payload: json!({
                    "motif": planned.motif.as_str(),
                    "debut": planned.debut.to_string(),
                    "fin": planned.fin.to_string(),
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        let _ = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id: planned.etablissement_id,
                eleve_id: Some(planned.eleve_id),
                domaine: "vs".into(),
                action: "dispense_posee".into(),
                libelle: format!(
                    "Dispense {} du {} au {}",
                    planned.motif.as_str(),
                    planned.debut,
                    planned.fin
                ),
                payload: json!({ "dispense_id": planned.id, "motif": planned.motif.as_str() }),
                visible_famille: true,
                actor_user_id: Some(planned.created_by_user_id),
            })
            .await;
        Ok(planned)
    }

    pub async fn clore_dispense_vs_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        dispense_id: Uuid,
        actor_user_id: Uuid,
    ) -> Result<DispenseVs, EntDbError> {
        if !Self::role_can_gerer_dispenses_vs(role) {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .dispenses_vs
            .get(etablissement_id, dispense_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let closed = plan_clore_dispense_vs(current, etablissement_id, actor_user_id)?;
        self.dispenses_vs.update_cloture(&closed).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::DISPENSE_VS_CLOTURE.to_string(),
                aggregate: AggregateKind::DispenseVs,
                aggregate_id: closed.id,
                eleve_id: Some(closed.eleve_id),
                payload: json!({ "statut": closed.statut.as_str() }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        let _ = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id,
                eleve_id: Some(closed.eleve_id),
                domaine: "vs".into(),
                action: "dispense_cloturee".into(),
                libelle: format!("Clôture dispense {}", closed.motif.as_str()),
                payload: json!({ "dispense_id": closed.id }),
                visible_famille: true,
                actor_user_id: Some(actor_user_id),
            })
            .await;
        Ok(closed)
    }

    pub(crate) async fn enregistrer_journal_interne(
        &self,
        cmd: EnregistrerJournal,
    ) -> Result<JournalEntree, EntDbError> {
        let planned = plan_enregistrer_journal(cmd)?;
        if !self.journal.insert(&planned).await? {
            // Élève d'un autre établissement : ni trace ni événement.
            return Ok(planned);
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::JOURNAL_ENTREE.to_string(),
                aggregate: AggregateKind::Journal,
                aggregate_id: planned.id,
                eleve_id: planned.eleve_id,
                payload: json!({
                    "domaine": planned.domaine,
                    "action": planned.action,
                    "libelle": planned.libelle,
                }),
                actor_user_id: planned.actor_user_id.map(|u| u.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_journal_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        limit: i64,
    ) -> Result<Vec<JournalEntree>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = parsed.can_read_all_eleves() || Self::role_can_manage_eleves(role);
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        if parsed.is_staff() {
            if !self
                .autoriser_eleve(
                    etablissement_id,
                    user_id,
                    role,
                    Action::JournalLire,
                    eleve_id,
                )
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            // E7 : un élève protégé est invisible d'un tiers, journal compris.
            self.exiger_eleve_visible(etablissement_id, user_id, role, eleve_id)
                .await?;
        }
        if parent
            && !self
                .foyers
                .rubrique_ouverte(etablissement_id, user_id, eleve_id, "vie_scolaire")
                .await?
        {
            // Le journal expose des faits de vie scolaire.
            return Err(EntDbError::Forbidden);
        }
        if eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        // Parent / élève : uniquement les entrées `visible_famille`.
        let famille_only = parent || eleve;
        let lim = if limit <= 0 { 50 } else { limit.min(200) };
        let mut entrees = self
            .journal
            .list_eleve(etablissement_id, eleve_id, famille_only, lim)
            .await?;
        // A1 : conflits d'intérêts et interdictions ne se lisent pas dans le journal d'un élève
        // (ils décrivent des données F3/F4) ; la direction les voit dans ses tableaux dédiés.
        if !famille_only
            && !self
                .a_action_etablissement(
                    etablissement_id,
                    user_id,
                    role,
                    Action::ResponsablesProtegeLire,
                )
                .await?
        {
            entrees.retain(|e| {
                e.domaine != "conflit_interet"
                    && !e.action.starts_with("conflit_interet")
                    && !e.action.starts_with("interdiction_")
            });
        }
        // RP1-20 : les traces de consultation sensible (« Consultation du PAI », « …dossier
        // psychologue ») sont du journal d'audit : `audit.lire` seulement, pas le personnel
        // qui lit simplement le journal de vie scolaire.
        if parsed.is_staff()
            && !self
                .a_action_etablissement(etablissement_id, user_id, role, Action::AuditLire)
                .await?
        {
            entrees.retain(|e| e.domaine != "consultation");
        }
        // Socle 34 S0 (contre-revue M3) : les consultations de santé et du psychologue ne se lisent que du cercle concerné.
        if parsed.is_staff() {
            let lecteur = self
                .lecteur_traces_sante(etablissement_id, user_id, role)
                .await?;
            entrees
                .retain(|e| !crate::sante_acc::trace_sante_cachee(&e.domaine, &e.action, lecteur));
        }
        // E7 : les faits de confidentialité, de photo et de coordonnées (`eleve_*`) ne se lisent
        // qu'avec G6 (mesure posée ou levée, dates, auteur : autant de données sensibles).
        if parsed.is_staff()
            && !self
                .autoriser_eleve(
                    etablissement_id,
                    user_id,
                    role,
                    Action::ElevesConfidentielGerer,
                    eleve_id,
                )
                .await?
        {
            entrees.retain(|e| !e.domaine.starts_with("eleve_"));
        }
        Ok(entrees)
    }

    /// Journal d'audit filtrable par domaine (ex. `auth`) — staff habilité.
    pub async fn list_journal_domaine_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        domaine: &str,
        limit: i64,
    ) -> Result<Vec<JournalEntree>, EntDbError> {
        // D-017 R2 : journal d'audit (dont les consultations sensibles) = `audit.lire`.
        if !self
            .a_action_etablissement(etablissement_id, actor_user_id, role, Action::AuditLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let lim = if limit <= 0 { 50 } else { limit.min(500) };
        let mut entrees = self
            .journal
            .list_domaine(etablissement_id, domaine, lim)
            .await?;
        // E7 : les lignes qui visent un élève protégé, et les faits `eleve_*`, ne se lisent qu'avec G6.
        let profil = self
            .profil_champs(etablissement_id, actor_user_id, role)
            .await?;
        if !profil.ouvert_partout(domain_eleve::GroupeChamps::Sensible) {
            let ids: Vec<Uuid> = entrees.iter().filter_map(|e| e.eleve_id).collect();
            let caches = self
                .proteges_caches(etablissement_id, role, &profil, &ids)
                .await?;
            let proteges = self.eleves_proteges_parmi(etablissement_id, &ids).await?;
            entrees.retain(|e| {
                !e.domaine.starts_with("eleve_")
                    && e.eleve_id
                        .is_none_or(|i| !caches.contains(&i) && !proteges.contains(&i))
            });
        }
        // Socle 34 S0 (contre-revue M3) : les consultations de santé et du psychologue ne se lisent que du cercle concerné.
        let lecteur = self
            .lecteur_traces_sante(etablissement_id, actor_user_id, role)
            .await?;
        entrees.retain(|e| !crate::sante_acc::trace_sante_cachee(&e.domaine, &e.action, lecteur));
        Ok(entrees)
    }

    pub async fn list_repas_activites_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<RepasActivite>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_manage_repas(role)
            || parsed.can_read_all_eleves()
            || Self::role_can_manage_eleves(role)
            || matches!(parsed, Role::Parent | Role::Eleve))
        {
            return Err(EntDbError::Forbidden);
        }
        self.list_repas_activites(etablissement_id).await
    }

    pub async fn list_grilles_repas_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<EleveGrilleRepas>, EntDbError> {
        let dossier = self
            .get_dossier_for_actor(etablissement_id, actor_user_id, role, eleve_id, today_utc())
            .await?
            .ok_or(EntDbError::Forbidden)?;
        if !dossier.sections.repas {
            return Err(EntDbError::Forbidden);
        }
        Ok(dossier.grille_repas)
    }

    pub fn role_can_gerer_alertes_cpe(role: &str) -> bool {
        Role::parse(role)
            .map(|r| r.can_gerer_alertes_cpe())
            .unwrap_or(false)
    }

    pub fn role_can_publier_docs_a_signer(role: &str) -> bool {
        Self::peut_etablissement(role, Action::DocsSignerPublier)
    }

    pub fn role_can_publier_annonces(role: &str) -> bool {
        Self::peut_etablissement(role, Action::AnnoncesPublier)
    }

    /// Annonces de l'établissement (vue staff / communication).
    pub async fn list_annonces_for_actor(
        &self,
        etablissement_id: Uuid,
        lecteur_user_id: Uuid,
        role: &str,
        limit: i64,
    ) -> Result<Vec<Annonce>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if matches!(parsed, Role::Parent | Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        // PD-04 : les aperçus ne sont visibles que de leur auteur.
        Ok(self
            .annonces
            .list(etablissement_id, lecteur_user_id, limit)
            .await?)
    }

    /// Annonces visibles par la famille d'un élève (ciblage classe respecté).
    /// Le lien à l'élève est vérifié (parent) comme pour les autres vues famille.
    pub async fn list_annonces_famille_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<Annonce>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let eleve = if matches!(parsed, Role::Parent) {
            // PD-03, D-342 : rubrique « annonces ». Fermée, la liste est vide ; sans lien, l'accès est refusé.
            let communicant: Option<bool> = sqlx::query_scalar(
                "SELECT bool_or(EXISTS (SELECT 1 FROM ent_eleve_lien_annonces c WHERE c.etablissement_id = l.etablissement_id AND c.id = l.id))
                   FROM ent_eleve_lien_actif l
                  WHERE l.etablissement_id = $1 AND l.user_id = $2 AND l.eleve_id = $3",
            )
            .bind(etablissement_id)
            .bind(user_id)
            .bind(eleve_id)
            .fetch_one(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
            .await?;
            match communicant {
                None => return Err(EntDbError::Forbidden),
                Some(false) => return Ok(Vec::new()),
                Some(true) => self
                    .eleves
                    .get(etablissement_id, eleve_id)
                    .await?
                    .ok_or(DomainError::NotFound)?,
            }
        } else {
            self.charger_eleve_si_autorise(etablissement_id, user_id, role, eleve_id)
                .await?
        };
        let eleve_majeur = if matches!(parsed, Role::Eleve) {
            let jour = self.aujourdhui_etablissement(etablissement_id).await?;
            let mut c = TenantTx::begin(self.pool(), etablissement_id).await?;
            crate::documents_coffre::majeurs_parmi(&mut c, etablissement_id, &[eleve_id], jour)
                .await?
                .contains(&eleve_id)
        } else {
            false
        };
        // M0b (D18) : par identifiant de classe (affectations du jour), pas par libellé.
        let classes = self.classes_de_eleve(etablissement_id, eleve_id).await?;
        Ok(self
            .annonces
            .list_visibles_famille(
                etablissement_id,
                &classes,
                eleve.classe.as_deref(),
                100,
                // PD-02 : un compte élève mineur ne lit que les annonces « tous » ; un majeur (PD-07)
                // lit celles qui lui sont adressées.
                matches!(parsed, Role::Eleve) && !eleve_majeur,
            )
            .await?)
    }

    pub async fn publier_doc_a_signer_for_actor(
        &self,
        role: &str,
        cmd: PublierDocASigner,
    ) -> Result<DocASigner, EntDbError> {
        if !Self::role_can_publier_docs_a_signer(role) {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_publier_doc_a_signer(cmd)?;
        self.docs_signer.insert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::DOC_A_SIGNER.to_string(),
                aggregate: AggregateKind::DocASigner,
                aggregate_id: planned.id,
                eleve_id: Some(planned.eleve_id),
                payload: json!({ "code": planned.code, "titre": planned.titre }),
                actor_user_id: Some(planned.publie_par_user_id.to_string()),
            })
            .await?;
        let _ = self
            .enregistrer_journal_interne(EnregistrerJournal {
                etablissement_id: planned.etablissement_id,
                eleve_id: Some(planned.eleve_id),
                domaine: "docs".into(),
                action: "doc_publie".into(),
                libelle: format!("Document à signer : {}", planned.titre),
                payload: json!({ "doc_id": planned.id, "code": planned.code }),
                visible_famille: true,
                actor_user_id: Some(planned.publie_par_user_id),
            })
            .await;

        // Répercussion famille : un document à signer est une action requise → notifier.
        self.aviser_famille(
            planned.etablissement_id,
            planned.eleve_id,
            &crate::ntf::catalogue::DOCUMENT_A_SIGNER,
            planned.id,
        )
        .await;
        Ok(planned)
    }

    pub async fn signer_doc_a_signer_for_actor(
        &self,
        role: &str,
        cmd: SignerDocASigner,
    ) -> Result<DocASigner, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !matches!(parsed, Role::Parent | Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .docs_signer
            .get(cmd.etablissement_id, cmd.doc_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if matches!(parsed, Role::Parent) {
            if self
                .lien_parent_eleve(cmd.etablissement_id, cmd.actor_user_id, current.eleve_id)
                .await?
                .is_none()
            {
                return Err(EntDbError::Forbidden);
            }
        } else if matches!(parsed, Role::Eleve) {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(cmd.etablissement_id, cmd.actor_user_id)
                .await?;
            if linked != Some(current.eleve_id) {
                return Err(EntDbError::Forbidden);
            }
            // Recette personas 1 (RP1-10) : un élève mineur ne signe pas à la place de ses
            // responsables ; seul l'élève majeur signe lui-même.
            if !self
                .eleve_est_majeur(cmd.etablissement_id, current.eleve_id, today_utc())
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        let signed = plan_signer_doc_a_signer(current, cmd)?;
        self.docs_signer.update_signature(&signed).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: signed.etablissement_id,
                type_name: types::DOC_SIGNE.to_string(),
                aggregate: AggregateKind::DocASigner,
                aggregate_id: signed.id,
                eleve_id: Some(signed.eleve_id),
                payload: json!({ "code": signed.code }),
                actor_user_id: signed.signe_par_user_id.map(|u| u.to_string()),
            })
            .await?;
        Ok(signed)
    }

    pub async fn annuler_doc_a_signer_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        doc_id: Uuid,
        actor_user_id: Uuid,
    ) -> Result<DocASigner, EntDbError> {
        if !Self::role_can_publier_docs_a_signer(role) {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .docs_signer
            .get(etablissement_id, doc_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let cancelled = plan_annuler_doc_a_signer(current, etablissement_id)?;
        self.docs_signer.update_statut(&cancelled).await?;
        let _ = actor_user_id;
        Ok(cancelled)
    }

    pub async fn list_docs_a_signer_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        a_signer_seulement: bool,
    ) -> Result<Vec<DocASigner>, EntDbError> {
        self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_publier_docs_a_signer(role) || parsed.can_read_all_eleves();
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && self
                .lien_parent_eleve(etablissement_id, user_id, eleve_id)
                .await?
                .is_none()
        {
            return Err(EntDbError::Forbidden);
        }
        if eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(self
            .docs_signer
            .list_eleve(etablissement_id, eleve_id, a_signer_seulement)
            .await?)
    }

    pub async fn list_docs_a_signer_etab_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<DocASigner>, EntDbError> {
        if !Self::role_can_publier_docs_a_signer(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .docs_signer
            .list_a_signer_etab(etablissement_id)
            .await?)
    }

    pub fn role_can_gerer_conseil_classe(role: &str) -> bool {
        Self::peut_etablissement(role, Action::ConseilsGerer)
    }

    pub async fn creer_conseil_classe_for_actor(
        &self,
        role: &str,
        cmd: CreerConseilClasse,
    ) -> Result<ConseilClasse, EntDbError> {
        if !Self::role_can_gerer_conseil_classe(role) {
            return Err(EntDbError::Forbidden);
        }
        // RF-04 (f) : un professeur n'agit que sur les classes qu'il enseigne.
        self.exiger_classe_dans_perimetre(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            &cmd.classe,
        )
        .await?;
        let planned = plan_creer_conseil_classe(cmd)?;
        self.conseils.insert_conseil(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::CONSEIL_CLASSE.to_string(),
                aggregate: AggregateKind::ConseilClasse,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({
                    "classe": planned.classe,
                    "periode": planned.periode_libelle,
                    "jour": planned.jour.to_string(),
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn tenir_conseil_classe_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        conseil_id: Uuid,
        actor_user_id: Uuid,
    ) -> Result<ConseilClasse, EntDbError> {
        // Tenir fige les décisions : même droit et même commande que la route EVA, jamais `conseils.gerer` seul.
        self.tenir_conseil(etablissement_id, actor_user_id, role, conseil_id, None)
            .await?;
        Ok(self
            .conseils
            .get_conseil(etablissement_id, conseil_id)
            .await?
            .ok_or(DomainError::NotFound)?)
    }

    pub async fn ajouter_dossier_conseil_for_actor(
        &self,
        role: &str,
        cmd: AjouterDossierConseil,
    ) -> Result<ConseilClasseDossier, EntDbError> {
        if !Self::role_can_gerer_conseil_classe(role) {
            return Err(EntDbError::Forbidden);
        }
        let conseil = self
            .conseils
            .get_conseil(cmd.etablissement_id, cmd.conseil_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.exiger_classe_dans_perimetre(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            &conseil.classe,
        )
        .await?;
        self.exiger_perimetre_prof(cmd.etablissement_id, cmd.actor_user_id, role, cmd.eleve_id)
            .await?;
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_ajouter_dossier_conseil(cmd)?;
        self.conseils.insert_dossier(&planned).await?;
        Ok(planned)
    }

    pub async fn decider_dossier_conseil_for_actor(
        &self,
        role: &str,
        cmd: DeciderDossierConseil,
    ) -> Result<ConseilClasseDossier, EntDbError> {
        if !Self::role_can_gerer_conseil_classe(role) {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .conseils
            .get_dossier(cmd.etablissement_id, cmd.dossier_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // RF-04 (f) : mention et envoi aux familles seulement pour un élève suivi.
        self.exiger_perimetre_prof(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            current.eleve_id,
        )
        .await?;
        let decided = plan_decider_dossier_conseil(current, cmd)?;
        self.conseils.update_dossier(&decided).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: decided.etablissement_id,
                type_name: types::CONSEIL_DOSSIER.to_string(),
                aggregate: AggregateKind::ConseilClasse,
                aggregate_id: decided.id,
                eleve_id: Some(decided.eleve_id),
                payload: json!({
                    "mention": decided.mention.map(|m| m.as_str()),
                    "visible_famille": decided.visible_famille,
                }),
                actor_user_id: decided.decided_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        if decided.visible_famille {
            let _ = self
                .enregistrer_journal_interne(EnregistrerJournal {
                    etablissement_id: decided.etablissement_id,
                    eleve_id: Some(decided.eleve_id),
                    domaine: "notes".into(),
                    action: "conseil_decision".into(),
                    libelle: format!(
                        "Conseil de classe — mention {}",
                        decided.mention.map(|m| m.as_str()).unwrap_or("aucune")
                    ),
                    payload: json!({ "dossier_id": decided.id }),
                    visible_famille: true,
                    actor_user_id: decided.decided_by_user_id,
                })
                .await;

            // Répercussion famille : une décision de conseil de classe publiée
            // (visible_famille) est communiquée aux responsables.
            self.aviser_famille(
                decided.etablissement_id,
                decided.eleve_id,
                &crate::ntf::catalogue::CONSEIL_DECISION,
                decided.id,
            )
            .await;
        }
        Ok(decided)
    }

    pub async fn list_conseils_classe_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        classe: Option<&str>,
    ) -> Result<Vec<ConseilClasse>, EntDbError> {
        if !Self::role_can_gerer_conseil_classe(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut conseils = self
            .conseils
            .list_conseils(etablissement_id, classe)
            .await?;
        if let Some(cl) = self
            .classes_dans_perimetre(etablissement_id, actor_user_id, role)
            .await?
        {
            conseils.retain(|c| cl.contains(c.classe.trim()));
        }
        Ok(conseils)
    }

    pub async fn list_dossiers_conseil_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        conseil_id: Uuid,
    ) -> Result<Vec<ConseilClasseDossier>, EntDbError> {
        if !Self::role_can_gerer_conseil_classe(role) {
            return Err(EntDbError::Forbidden);
        }
        let conseil = self
            .conseils
            .get_conseil(etablissement_id, conseil_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.exiger_classe_dans_perimetre(etablissement_id, actor_user_id, role, &conseil.classe)
            .await?;
        let dossiers = self
            .conseils
            .list_dossiers_conseil(etablissement_id, conseil_id)
            .await?;
        // D-022 : un professeur de groupe ne voit que les dossiers des élèves de son groupe.
        // Pour tout rôle (délégations, rôles libres à portée limitée compris).
        if let Some(ok) = self
            .eleves_autorises(etablissement_id, actor_user_id, role, Action::SuiviEleve)
            .await?
        {
            return Ok(dossiers
                .into_iter()
                .filter(|d| ok.contains(&d.eleve_id))
                .collect());
        }
        Ok(dossiers)
    }

    pub async fn list_conseils_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<ConseilClasseDossier>, EntDbError> {
        self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_gerer_conseil_classe(role) || parsed.can_read_all_eleves();
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        if parent {
            // V0 (D3d) : les décisions du conseil sont des données de notes (droit du lien).
            if !self
                .foyers
                .parent_lit_notes(etablissement_id, user_id, eleve_id)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        if eleve {
            let own = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, user_id)
                .await?;
            if own != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        let famille_seulement = parent || eleve;
        Ok(self
            .conseils
            .list_dossiers_eleve(etablissement_id, eleve_id, famille_seulement)
            .await?)
    }

    pub async fn creer_info_comp_champ_for_actor(
        &self,
        role: &str,
        cmd: CreerInfoCompChamp,
    ) -> Result<InfoCompChamp, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_info_comp_champ(cmd)?;
        self.info_comp.insert_champ(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::INFO_COMP_CHAMP.to_string(),
                aggregate: AggregateKind::InfoComp,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({ "code": planned.code, "type": planned.type_valeur.as_str() }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_info_comp_champs_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<InfoCompChamp>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_manage_eleves(role) || parsed.can_read_all_eleves()) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.info_comp.list_champs(etablissement_id, true).await?)
    }

    pub async fn upsert_info_comp_valeur_for_actor(
        &self,
        role: &str,
        cmd: UpsertInfoCompValeur,
    ) -> Result<InfoCompValeur, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_manage_eleves(role) || Self::role_can_gerer_alertes_cpe(role);
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        let champ = self
            .info_comp
            .get_champ(cmd.etablissement_id, cmd.champ_id)
            .await?
            .ok_or(DomainError::InfoCompInvalide)?;
        if (parent || eleve) && !champ.visible_famille {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && self
                .lien_parent_eleve(cmd.etablissement_id, cmd.actor_user_id, cmd.eleve_id)
                .await?
                .is_none()
        {
            return Err(EntDbError::Forbidden);
        }
        if eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(cmd.etablissement_id, cmd.actor_user_id)
                .await?;
            if linked != Some(cmd.eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_upsert_info_comp_valeur(cmd, &champ)?;
        self.info_comp.upsert_valeur(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::INFO_COMP_VALEUR.to_string(),
                aggregate: AggregateKind::InfoComp,
                aggregate_id: planned.id,
                eleve_id: Some(planned.eleve_id),
                payload: json!({ "champ_id": planned.champ_id }),
                actor_user_id: Some(planned.updated_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_info_comp_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<(Vec<InfoCompChamp>, Vec<InfoCompValeur>), EntDbError> {
        self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_manage_eleves(role) || parsed.can_read_all_eleves();
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && self
                .lien_parent_eleve(etablissement_id, user_id, eleve_id)
                .await?
                .is_none()
        {
            return Err(EntDbError::Forbidden);
        }
        if eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        let mut champs = self.info_comp.list_champs(etablissement_id, true).await?;
        if parent || eleve {
            champs.retain(|c| c.visible_famille);
        }
        let valeurs = self
            .info_comp
            .list_valeurs_eleve(etablissement_id, eleve_id)
            .await?;
        let valeurs = if parent || eleve {
            let ids: std::collections::HashSet<_> = champs.iter().map(|c| c.id).collect();
            valeurs
                .into_iter()
                .filter(|v| ids.contains(&v.champ_id))
                .collect()
        } else {
            valeurs
        };
        Ok((champs, valeurs))
    }

    pub async fn creer_periode_vacances_for_actor(
        &self,
        role: &str,
        cmd: CreerPeriodeVacances,
    ) -> Result<PeriodeVacances, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_periode_vacances(cmd)?;
        self.vacances.insert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::VACANCES.to_string(),
                aggregate: AggregateKind::Vacances,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({
                    "libelle": planned.libelle,
                    "kind": planned.kind.as_str(),
                    "debut": planned.debut.to_string(),
                    "fin": planned.fin.to_string(),
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_periodes_vacances_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<PeriodeVacances>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(parsed.is_staff() || matches!(parsed, Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.vacances.list(etablissement_id).await?)
    }

    pub async fn jour_ferme_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(parsed.is_staff() || matches!(parsed, Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let periodes = self.vacances.list_couvrant(etablissement_id, jour).await?;
        Ok(jour_est_ferme(&periodes, jour))
    }

    pub async fn supprimer_periode_vacances_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        periode_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        if !self.vacances.delete(etablissement_id, periode_id).await? {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        Ok(())
    }

    pub async fn rechercher_homonymes_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        cmd: RechercherHomonymes,
    ) -> Result<Vec<HomonymeCandidat>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !Self::role_can_manage_eleves(role) && !parsed.can_read_all_eleves() {
            return Err(EntDbError::Forbidden);
        }
        // E0/E1 : minimisation par groupes. Un lecteur qui ne voit pas l'état civil
        // d'un candidat ne reçoit pas sa date de naissance, et la date qu'il fournirait
        // n'entre pas dans le score de ce candidat (sinon le score serait un oracle de
        // la date de naissance des élèves).
        let profil = self
            .profil_champs(etablissement_id, actor_user_id, role)
            .await?;
        let voit_naissance = |id: Uuid| {
            profil
                .pour(id)
                .ouvert(domain_eleve::GroupeChamps::EtatCivil)
        };
        let date_naissance = cmd.date_naissance;
        let (nom, prenom) = plan_rechercher_homonymes(RechercherHomonymes {
            etablissement_id,
            nom: cmd.nom,
            prenom: cmd.prenom,
            date_naissance,
        })?;
        // Le badge n'est interrogeable que s'il est visible (pas d'oracle).
        let candidats = self
            .eleves
            .search(etablissement_id, &nom, 50, profil.badge_interrogeable())
            .await?;
        let mut out: Vec<HomonymeCandidat> = candidats
            .into_iter()
            .filter(|e| profil.voit_designation(e.id))
            .filter_map(|e| {
                let voit = voit_naissance(e.id);
                let score = score_homonyme(
                    &nom,
                    &prenom,
                    if voit { date_naissance } else { None },
                    &e.nom,
                    &e.prenom,
                    e.date_naissance,
                );
                if score < 50 {
                    return None;
                }
                Some(HomonymeCandidat {
                    eleve_id: e.id,
                    nom: e.nom,
                    prenom: e.prenom,
                    date_naissance: if voit { e.date_naissance } else { None },
                    classe: e.classe,
                    score,
                })
            })
            .collect();
        out.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.nom.cmp(&b.nom)));
        Ok(out)
    }

    pub async fn upsert_menu_cantine_for_actor(
        &self,
        role: &str,
        cmd: UpsertMenuCantine,
    ) -> Result<MenuCantineJour, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut planned = plan_upsert_menu_cantine(cmd)?;
        // R0 (RR-05) : l'identifiant de l'événement est celui de la ligne en base (pas un nouvel UUID à chaque mise à jour).
        planned.id = self.menus.upsert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::MENU_CANTINE.to_string(),
                aggregate: AggregateKind::MenuCantine,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({
                    "jour": planned.jour.to_string(),
                    "plat": planned.plat,
                    "publie": planned.publie,
                }),
                actor_user_id: Some(planned.updated_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_menus_cantine_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<MenuCantineJour>, EntDbError> {
        let _ = user_id;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_manage_repas(role) || parsed.can_read_all_eleves();
        let famille = matches!(parsed, Role::Parent | Role::Eleve);
        if !staff && !famille {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .menus
            .list_periode(etablissement_id, debut, fin, famille)
            .await?)
    }

    pub async fn upsert_quotient_foyer_for_actor(
        &self,
        role: &str,
        cmd: UpsertQuotientFoyer,
    ) -> Result<QuotientFoyer, EntDbError> {
        if !Self::role_can_manage_facturation(role) && !Self::role_can_manage_bourses(role) {
            return Err(EntDbError::Forbidden);
        }
        if !self
            .facturation
            .foyer_exists(cmd.etablissement_id, cmd.foyer_id)
            .await?
        {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let planned = plan_upsert_quotient_foyer(cmd)?;
        let saved = self.quotients.upsert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::FACTURATION_QUOTIENT_DEFINI.to_string(),
                aggregate: AggregateKind::Quotient,
                aggregate_id: saved.id,
                eleve_id: None,
                payload: json!({
                    "foyer_id": saved.foyer_id,
                    "annee_scolaire": saved.annee_scolaire,
                    "quotient_centimes": saved.quotient_centimes,
                    "parts_x100": saved.parts_x100,
                }),
                actor_user_id: Some(saved.updated_by_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn get_quotient_foyer_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        foyer_id: Uuid,
        annee_scolaire: &str,
    ) -> Result<Option<QuotientFoyer>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_lire_facturation(role) || Self::role_can_manage_bourses(role);
        let parent = matches!(parsed, Role::Parent);
        if !staff && !parent {
            return Err(EntDbError::Forbidden);
        }
        if parent {
            let foyers = self.foyer_ids_parent(etablissement_id, user_id).await?;
            if !foyers.contains(&foyer_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(self
            .quotients
            .get(etablissement_id, foyer_id, annee_scolaire)
            .await?)
    }

    pub async fn creer_taux_tva_for_actor(
        &self,
        role: &str,
        cmd: CreerTauxTva,
    ) -> Result<TauxTva, EntDbError> {
        if !Self::role_can_manage_facturation(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_taux_tva(cmd)?;
        self.tva.insert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::FACTURATION_TAUX_TVA_DEFINI.to_string(),
                aggregate: AggregateKind::Tva,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({
                    "code": planned.code,
                    "taux_bps": planned.taux_bps,
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_taux_tva_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<TauxTva>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_lire_facturation(role) || parsed.can_read_all_eleves()) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.tva.list(etablissement_id, true).await?)
    }

    pub async fn calculer_ttc_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        ht_centimes: i64,
        taux_bps: i32,
    ) -> Result<i64, EntDbError> {
        let _ = etablissement_id;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_lire_facturation(role) || parsed.can_read_all_eleves()) {
            return Err(EntDbError::Forbidden);
        }
        if !(0..=10000).contains(&taux_bps) {
            return Err(EntDbError::Domain(DomainError::TvaInvalide));
        }
        Ok(ttc_depuis_ht(ht_centimes, taux_bps))
    }

    /// Dépôt d'une photo par la route héritée `POST /eleves/{id}/photo` : passe désormais par le
    /// circuit du lot E7 (`proposer_photo`) — le personnel qui détient `eleves.photo.gerer` dépose
    /// et valide du même geste, la famille et l'élève **proposent** (la fiche ne change qu'à la
    /// validation), un élève protégé est invisible d'un tiers (404). Renvoie la fiche telle
    /// qu'elle est après le geste.
    pub async fn poser_photo_eleve_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        actor_user_id: Uuid,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<Eleve, EntDbError> {
        self.proposer_photo(
            role,
            crate::eleve_photo::ProposerPhoto {
                etablissement_id,
                eleve_id,
                acteur: actor_user_id,
                content_type: content_type.to_string(),
                octets: bytes.to_vec(),
                prise_le: None,
                valider_aussitot: true,
                photographe: false,
            },
        )
        .await?;
        Ok(self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?)
    }

    pub async fn list_trombi_classe_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        classe: &str,
        jour: NaiveDate,
    ) -> Result<Vec<TrombiEntree>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_manage_eleves(role)
            || parsed.can_read_all_eleves()
            || parsed.can_faire_appel())
        {
            return Err(EntDbError::Forbidden);
        }
        let eleves = self
            .eleves
            .list_en_classe_au(etablissement_id, classe, jour)
            .await?;
        // D-022 : un professeur ne voit que les élèves de ses groupes dans une classe mixte.
        let eleves = self
            .restreindre_eleves_du_professeur(etablissement_id, actor_user_id, role, eleves)
            .await?;
        // E7 : un élève protégé n'apparaît pas pour un tiers ; un refus de la photo administrative
        // (ELV-42) donne la silhouette.
        let profil = self
            .profil_champs(etablissement_id, actor_user_id, role)
            .await?;
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.id).collect();
        let caches = self
            .proteges_caches(etablissement_id, role, &profil, &ids)
            .await?;
        let eleves: Vec<Eleve> = eleves
            .into_iter()
            .filter(|e| !caches.contains(&e.id))
            .collect();
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.id).collect();
        let mut masques = self
            .eleves_ayant_refuse(
                etablissement_id,
                &ids,
                crate::formulaires::OBJET_DROIT_IMAGE,
            )
            .await?;
        masques.extend(self.eleves_refus_photo(etablissement_id, &ids).await?);
        // E7 (`masquer_photo`) : silhouette pour les protégés visibles d'un non-G6 (lien direct).
        if !profil.ouvert_partout(domain_eleve::GroupeChamps::Sensible) {
            masques.extend(self.eleves_proteges_parmi(etablissement_id, &ids).await?);
        }
        Ok(eleves
            .into_iter()
            .map(|mut e| {
                if masques.contains(&e.id) {
                    e.photo_key = None;
                }
                e
            })
            .map(|e| TrombiEntree {
                eleve_id: e.id,
                nom: e.nom,
                prenom: e.prenom,
                classe: e.classe,
                photo_key: e.photo_key,
            })
            .collect())
    }

    pub async fn get_photo_eleve_bytes_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<Vec<u8>>, EntDbError> {
        let Some(key) = self
            .photo_cle_for_actor(etablissement_id, user_id, role, eleve_id)
            .await?
        else {
            return Ok(None);
        };
        Ok(Some(self.lire_objet(etablissement_id, &key).await?))
    }

    /// Contrôle d'accès commun au téléchargement ET à l'émission d'un lien de photo :
    /// retourne la clé objet **vérifiée comme appartenant à cet élève**, ou `None`.
    pub(crate) async fn photo_cle_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<String>, EntDbError> {
        // RP1-04 : la photo d'un élève n'est lue que par le personnel qui le suit.
        self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
            .await?;
        let eleve = self
            .get_eleve_for_actor(etablissement_id, user_id, role, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let Some(key) = eleve.photo_key.as_ref() else {
            return Ok(None);
        };
        // E7 (`masquer_photo`) : la photo d'un élève protégé n'est servie qu'à G6, même à qui a un lien
        // direct avec lui (il le voit, pas sa photo).
        if Role::parse(role).is_some_and(Role::is_staff)
            && !self
                .profil_champs(etablissement_id, user_id, role)
                .await?
                .ouvert_partout(domain_eleve::GroupeChamps::Sensible)
            && !self
                .eleves_proteges_parmi(etablissement_id, &[eleve.id])
                .await?
                .is_empty()
        {
            return Ok(None);
        }
        // E7 (ELV-42) : refus de la photo administrative = silhouette, jamais de fichier servi.
        if !self
            .eleves_refus_photo(etablissement_id, &[eleve.id])
            .await?
            .is_empty()
        {
            return Ok(None);
        }
        // S2-8 (D24) : photo masquée si le droit à l'image est refusé.
        if !self
            .eleves_ayant_refuse(
                etablissement_id,
                &[eleve.id],
                crate::formulaires::OBJET_DROIT_IMAGE,
            )
            .await?
            .is_empty()
        {
            return Ok(None);
        }
        // Clé non conforme (autre élève / établissement) : jamais lue, comme « absente ».
        if !photo_storage_key_is_owned(&eleve, key) {
            tracing::warn!(
                eleve_id = %eleve.id,
                etablissement_id = %eleve.etablissement_id,
                key_len = key.len(),
                "photo_key non conforme : lecture du magasin refusée"
            );
            return Ok(None);
        }
        Ok(Some(key.clone()))
    }

    pub async fn upsert_param_etab_for_actor(
        &self,
        role: &str,
        cmd: UpsertParamEtab,
    ) -> Result<ParamEtab, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_upsert_param_etab(cmd)?;
        let saved = self.params.upsert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::PARAM_ETAB.to_string(),
                aggregate: AggregateKind::ParamEtab,
                aggregate_id: saved.id,
                eleve_id: None,
                payload: json!({ "cle": saved.cle, "valeur": saved.valeur }),
                actor_user_id: Some(saved.updated_by_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn list_params_etab_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<ParamEtab>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !parsed.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.params.list(etablissement_id).await?)
    }

    pub async fn get_param_etab_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        cle: &str,
    ) -> Result<Option<ParamEtab>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !parsed.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        let cle = cle.trim().to_ascii_lowercase();
        Ok(self.params.get(etablissement_id, &cle).await?)
    }

    pub async fn creer_salle_for_actor(
        &self,
        role: &str,
        cmd: CreerSalle,
    ) -> Result<Salle, EntDbError> {
        if !Self::role_can_manage_edt(role) && !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_salle(cmd)?;
        self.salles.insert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::SALLE.to_string(),
                aggregate: AggregateKind::Salle,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({
                    "code": planned.code,
                    "libelle": planned.libelle,
                    "site": planned.site,
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_salles_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<Salle>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !parsed.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.salles.list(etablissement_id, true).await?)
    }

    pub async fn creer_filiere_for_actor(
        &self,
        role: &str,
        cmd: CreerFiliere,
    ) -> Result<Filiere, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_filiere(cmd)?;
        self.filieres.insert_filiere(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::FILIERE.to_string(),
                aggregate: AggregateKind::Filiere,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({
                    "code": planned.code,
                    "libelle": planned.libelle,
                    "mef": planned.mef,
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_filieres_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<Filiere>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(parsed.is_staff() || matches!(parsed, Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.filieres.list_filieres(etablissement_id, true).await?)
    }

    pub async fn poser_voeu_for_actor(
        &self,
        role: &str,
        cmd: PoserVoeu,
    ) -> Result<VoeuInscription, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_manage_eleves(role) || parsed.can_manage_continuum();
        if !staff {
            return Err(refus_voeux_famille(parsed));
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.filieres
            .get_filiere(cmd.etablissement_id, cmd.filiere_id)
            .await?
            .ok_or(DomainError::FiliereInvalide)?;
        let planned = plan_poser_voeu(cmd)?;
        // OD2 : l'écriture, le journal et l'événement partent dans une seule transaction.
        let mut tx = TenantTx::begin(self.pool(), planned.etablissement_id)
            .await
            .map_err(crate::ref_commun::db)?;
        let saved = crate::filiere_repo::PgFiliereRepo::upsert_voeu_conn(&mut tx, &planned).await?;
        journal_voeu(&mut tx, &saved, "voeu_pose", "Vœu posé").await?;
        tx.publier(MetierEventDraft {
            etablissement_id: saved.etablissement_id,
            type_name: types::VOEU.to_string(),
            aggregate: AggregateKind::Voeu,
            aggregate_id: saved.id,
            eleve_id: Some(saved.eleve_id),
            payload: json!({
                "filiere_id": saved.filiere_id,
                "rang": saved.rang,
                "annee_scolaire": saved.annee_scolaire,
            }),
            actor_user_id: Some(saved.created_by_user_id.to_string()),
        })
        .await?;
        tx.commit().await.map_err(crate::ref_commun::db)?;
        Ok(saved)
    }

    pub async fn list_voeux_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        annee_scolaire: &str,
    ) -> Result<Vec<VoeuInscription>, EntDbError> {
        self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_manage_eleves(role) || parsed.can_read_all_eleves();
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && self
                .lien_parent_eleve(etablissement_id, user_id, eleve_id)
                .await?
                .is_none()
        {
            return Err(EntDbError::Forbidden);
        }
        if eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(self
            .filieres
            .list_voeux_eleve(etablissement_id, eleve_id, annee_scolaire)
            .await?)
    }

    pub async fn retirer_voeu_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        eleve_id: Uuid,
        voeu_id: Uuid,
    ) -> Result<(), EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_manage_eleves(role) || parsed.can_manage_continuum();
        if !staff {
            return Err(refus_voeux_famille(parsed));
        }
        self.eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(crate::ref_commun::db)?;
        let ligne: Option<(Uuid, i16, String)> = sqlx::query_as(
            "DELETE FROM ent_voeu_inscription WHERE etablissement_id = $1 AND eleve_id = $2 AND id = $3 RETURNING filiere_id, rang, annee_scolaire",
        )
        .bind(etablissement_id).bind(eleve_id).bind(voeu_id)
        .fetch_optional(&mut *tx).await.map_err(crate::ref_commun::db)?
        .map(|(f, r, a): (Uuid, i16, String)| (f, r, a));
        let (filiere_id, rang, annee) = ligne.ok_or(DomainError::NotFound)?;
        sqlx::query(
            "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at)
             VALUES ($1,$2,$3,'voeux','voeu_retire','Vœu retiré',$4,false,$5, now())",
        )
        .bind(Uuid::new_v4()).bind(etablissement_id).bind(eleve_id)
        .bind(json!({ "voeu_id": voeu_id, "filiere_id": filiere_id, "rang": rang, "annee_scolaire": annee }))
        .bind(actor_user_id)
        .execute(&mut *tx).await.map_err(crate::ref_commun::db)?;
        tx.commit().await.map_err(crate::ref_commun::db)?;
        Ok(())
    }

    pub async fn upsert_inscription_suivi_for_actor(
        &self,
        role: &str,
        cmd: UpsertInscriptionSuivi,
    ) -> Result<InscriptionSuivi, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !Self::role_can_manage_eleves(role) && !parsed.can_manage_continuum() {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_upsert_inscription_suivi(cmd)?;
        let saved = self.inscriptions.upsert_suivi(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: saved.etablissement_id,
                type_name: types::INSCRIPTION_SUIVI.to_string(),
                aggregate: AggregateKind::InscriptionSuivi,
                aggregate_id: saved.id,
                eleve_id: Some(saved.eleve_id),
                payload: json!({
                    "etape": saved.etape.as_str(),
                    "motif_code": saved.motif_code,
                    "annee_scolaire": saved.annee_scolaire,
                }),
                actor_user_id: Some(saved.updated_by_user_id.to_string()),
            })
            .await?;
        Ok(saved)
    }

    pub async fn get_inscription_suivi_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        annee_scolaire: &str,
    ) -> Result<Option<InscriptionSuivi>, EntDbError> {
        self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_manage_eleves(role) || parsed.can_read_all_eleves();
        let parent = matches!(parsed, Role::Parent);
        if !staff && !parent {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && self
                .lien_parent_eleve(etablissement_id, user_id, eleve_id)
                .await?
                .is_none()
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .inscriptions
            .get_suivi(etablissement_id, eleve_id, annee_scolaire)
            .await?)
    }

    pub async fn list_inscriptions_par_etape_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        annee_scolaire: &str,
        etape: &str,
    ) -> Result<Vec<InscriptionSuivi>, EntDbError> {
        if !Self::role_can_manage_eleves(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .inscriptions
            .list_par_etape(etablissement_id, annee_scolaire, etape)
            .await?)
    }

    pub async fn exporter_lsl_csv_for_actor(
        &self,
        role: &str,
        actor_user_id: Uuid,
        cmd: ExporterLsl,
    ) -> Result<String, EntDbError> {
        let cmd = plan_exporter_lsl(cmd)?;
        self.exiger_export_officiel(cmd.etablissement_id, actor_user_id, role)
            .await?;
        let periode = self
            .notes
            .get_periode(cmd.etablissement_id, cmd.periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let classe = cmd
            .classe
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or(DomainError::NotFound)?;
        // RF-04 (d) : un professeur n'exporte que les classes qu'il enseigne.
        self.exiger_classe_dans_perimetre(cmd.etablissement_id, actor_user_id, role, classe)
            .await?;
        let eleves = self
            .eleves
            .list_en_classe_au(cmd.etablissement_id, classe, cmd.jour_reference)
            .await?;
        let matieres = self.matieres.list(cmd.etablissement_id).await?;
        let matiere_code = |id: Uuid| -> String {
            matieres
                .iter()
                .find(|m| m.id == id)
                .map(|m| m.code.clone())
                .unwrap_or_else(|| id.to_string())
        };
        let mut lignes = Vec::new();
        for e in &eleves {
            let apps = self
                .notes
                .list_appreciations_eleve(cmd.etablissement_id, e.id, Some(cmd.periode_id))
                .await?;
            if apps.is_empty() {
                lignes.push(LigneLsl {
                    ine: e.ine.clone().unwrap_or_default(),
                    nom: e.nom.clone(),
                    prenom: e.prenom.clone(),
                    classe: e.classe.clone().unwrap_or_default(),
                    matiere_code: String::new(),
                    note_sur_20: None,
                    appreciation: String::new(),
                    periode: periode.code.clone(),
                });
            } else {
                for a in apps {
                    lignes.push(LigneLsl {
                        ine: e.ine.clone().unwrap_or_default(),
                        nom: e.nom.clone(),
                        prenom: e.prenom.clone(),
                        classe: e.classe.clone().unwrap_or_default(),
                        matiere_code: a
                            .matiere_id
                            .map(matiere_code)
                            .unwrap_or_else(|| "GENERALE".into()),
                        note_sur_20: None,
                        appreciation: a.texte,
                        periode: periode.code.clone(),
                    });
                }
            }
        }
        Ok(render_lsl_csv(&lignes))
    }

    pub async fn exporter_onde_csv_for_actor(
        &self,
        role: &str,
        actor_user_id: Uuid,
        cmd: ExporterOnde,
    ) -> Result<String, EntDbError> {
        let cmd = plan_exporter_onde(cmd)?;
        self.exiger_export_officiel(cmd.etablissement_id, actor_user_id, role)
            .await?;
        let eleves = if let Some(ref classe) = cmd.classe {
            self.eleves
                .list_en_classe_au(cmd.etablissement_id, classe, cmd.jour_reference)
                .await?
        } else {
            // Sans filtre classe : tous les élèves actifs au jour (via search large).
            self.eleves
                .search(cmd.etablissement_id, "", 500, true)
                .await?
        };
        let lignes: Vec<LigneOnde> = eleves
            .into_iter()
            .map(|e| LigneOnde {
                ine: e.ine.unwrap_or_default(),
                nom: e.nom,
                prenom: e.prenom,
                date_naissance: e.date_naissance.map(|d| d.to_string()).unwrap_or_default(),
                sexe: e.sexe.unwrap_or_default(),
                classe: e.classe.unwrap_or_default(),
                mef: e.mef.unwrap_or_default(),
            })
            .collect();
        Ok(render_onde_csv(&lignes))
    }

    pub async fn creer_tarif_conso_for_actor(
        &self,
        role: &str,
        cmd: CreerTarifConso,
    ) -> Result<TarifConso, EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_manage_facturation(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_tarif_conso(cmd)?;
        self.tarifs.insert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::TARIF_CONSO.to_string(),
                aggregate: AggregateKind::TarifConso,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({
                    "code": planned.code,
                    "montant_centimes": planned.montant_centimes,
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_tarifs_conso_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<TarifConso>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if !(Self::role_can_manage_repas(role)
            || Self::role_can_lire_facturation(role)
            || parsed.is_staff())
        {
            return Err(EntDbError::Forbidden);
        }
        if let Some(j) = jour {
            Ok(self.tarifs.list_au_jour(etablissement_id, j).await?)
        } else {
            Ok(self.tarifs.list(etablissement_id, true).await?)
        }
    }

    pub async fn exporter_notanet_csv_for_actor(
        &self,
        role: &str,
        actor_user_id: Uuid,
        cmd: ExporterNotanet,
        jour: NaiveDate,
    ) -> Result<String, EntDbError> {
        let cmd = plan_exporter_notanet(cmd)?;
        self.exiger_export_officiel(cmd.etablissement_id, actor_user_id, role)
            .await?;
        // RF-04 (d) : un professeur n'exporte que les classes qu'il enseigne.
        self.exiger_classe_dans_perimetre(cmd.etablissement_id, actor_user_id, role, &cmd.classe)
            .await?;
        self.notes
            .get_periode(cmd.etablissement_id, cmd.periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let eleves = self
            .eleves
            .list_en_classe_au(cmd.etablissement_id, &cmd.classe, jour)
            .await?;
        let matieres = self.matieres.list(cmd.etablissement_id).await?;
        let mut lignes = Vec::new();
        for e in &eleves {
            let notes = self
                .notes
                .list_for_eleve(cmd.etablissement_id, e.id)
                .await?;
            for n in notes
                .into_iter()
                .filter(|n| n.periode_id == Some(cmd.periode_id))
            {
                let matiere = matieres
                    .iter()
                    .find(|m| m.id == n.matiere_id)
                    .map(|m| m.code.clone())
                    .unwrap_or_else(|| "?".into());
                // EX0 (XD2, XD3) : seules les notes publiées sont lues (`list_for_eleve`) et
                // elles sortent telles quelles, avec leur barème, sans recalcul sur 20.
                lignes.push(LigneNotanet {
                    ine: e.ine.clone().unwrap_or_default(),
                    nom: e.nom.clone(),
                    prenom: e.prenom.clone(),
                    matiere,
                    note: n.valeur,
                    sur: n.sur,
                });
            }
        }
        Ok(render_notanet_csv(&lignes))
    }

    pub async fn exporter_parcoursup_csv_for_actor(
        &self,
        role: &str,
        actor_user_id: Uuid,
        cmd: ExporterParcoursup,
        jour: NaiveDate,
    ) -> Result<String, EntDbError> {
        let cmd = plan_exporter_parcoursup(cmd)?;
        self.exiger_export_officiel(cmd.etablissement_id, actor_user_id, role)
            .await?;
        // RF-04 (d) : un professeur n'exporte que les classes qu'il enseigne.
        self.exiger_classe_dans_perimetre(cmd.etablissement_id, actor_user_id, role, &cmd.classe)
            .await?;
        let eleves = self
            .eleves
            .list_en_classe_au(cmd.etablissement_id, &cmd.classe, jour)
            .await?;
        let filieres = self
            .filieres
            .list_filieres(cmd.etablissement_id, true)
            .await?;
        let filiere_lib = |id: Uuid| -> String {
            filieres
                .iter()
                .find(|f| f.id == id)
                .map(|f| f.libelle.clone())
                .unwrap_or_else(|| id.to_string())
        };
        let mut lignes = Vec::new();
        for e in &eleves {
            let voeux = self
                .filieres
                .list_voeux_eleve(cmd.etablissement_id, e.id, &cmd.annee_scolaire)
                .await?;
            if voeux.is_empty() {
                lignes.push(LigneParcoursup {
                    ine: e.ine.clone().unwrap_or_default(),
                    nom: e.nom.clone(),
                    prenom: e.prenom.clone(),
                    classe: e.classe.clone().unwrap_or_default(),
                    formation_souhaitee: String::new(),
                    rang_voeu: 0,
                    moyenne_generale: None,
                });
            } else {
                for v in voeux {
                    lignes.push(LigneParcoursup {
                        ine: e.ine.clone().unwrap_or_default(),
                        nom: e.nom.clone(),
                        prenom: e.prenom.clone(),
                        classe: e.classe.clone().unwrap_or_default(),
                        formation_souhaitee: filiere_lib(v.filiere_id),
                        rang_voeu: i32::from(v.rang),
                        moyenne_generale: None,
                    });
                }
            }
        }
        Ok(render_parcoursup_csv(&lignes))
    }

    /// Affecte prof et/ou salle sur un créneau (conflits prof/salle/classe refusés).
    pub async fn affecter_edt_creneau_for_actor(
        &self,
        role: &str,
        cmd: AffecterEdtCreneau,
        salle_id: Option<Uuid>,
    ) -> Result<EdtCreneau, EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        let current = self
            .edt
            .get(cmd.etablissement_id, cmd.creneau_id)
            .await?
            .ok_or(DomainError::NotFound)?;

        let actor = cmd.actor_user_id;
        let mut salle_override = cmd.salle.clone();
        if let Some(sid) = salle_id {
            let salle = self
                .salles
                .get(cmd.etablissement_id, sid)
                .await?
                .ok_or(DomainError::SalleInvalide)?;
            if !salle.actif {
                return Err(DomainError::SalleInvalide.into());
            }
            salle_override = Some(salle.code);
        } else if let Some(code) = salle_override
            .as_ref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            // Si le code existe au référentiel, normaliser (casse / libellé code).
            if let Some(salle) = self.salles.get_by_code(cmd.etablissement_id, &code).await? {
                if !salle.actif {
                    return Err(DomainError::SalleInvalide.into());
                }
                salle_override = Some(salle.code);
            }
        }

        // Le professeur affecté est fourni par le client : il doit être membre
        // de CET établissement (C6, D-013).
        if let Some(prof) = cmd.prof_user_id {
            if !self.auth.is_member(cmd.etablissement_id, prof).await? {
                return Err(DomainError::NotFound.into());
            }
        }
        let planned = plan_affecter_edt_creneau(
            current.prof_user_id,
            current.salle.as_deref(),
            AffecterEdtCreneau {
                salle: salle_override,
                ..cmd
            },
        )?;

        let candidate = EdtImportLigne {
            index: 0,
            classe: current.classe.clone(),
            matiere_libelle: current.matiere_libelle.clone(),
            prof_user_id: planned.prof_user_id,
            jour_semaine: current.jour_semaine,
            heure_debut: current.heure_debut,
            heure_fin: current.heure_fin,
            salle: planned.salle.clone(),
            semaine_ab: current.semaine_ab,
        };
        let others: Vec<EdtImportLigne> = self
            .edt
            .list_all(planned.etablissement_id)
            .await?
            .into_iter()
            .filter(|c| c.id != planned.creneau_id)
            .map(|c| EdtImportLigne {
                index: usize::MAX,
                classe: c.classe,
                matiere_libelle: c.matiere_libelle,
                prof_user_id: c.prof_user_id,
                jour_semaine: c.jour_semaine,
                heure_debut: c.heure_debut,
                heure_fin: c.heure_fin,
                salle: c.salle,
                semaine_ab: c.semaine_ab,
            })
            .collect();
        let report = detect_conflits_edt(&[candidate], &others);
        if !report.conflicts.is_empty() {
            return Err(DomainError::EdtConflit.into());
        }

        self.edt
            .update_affectation(
                planned.etablissement_id,
                planned.creneau_id,
                planned.prof_user_id,
                planned.salle.as_deref(),
            )
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::EDT_AFFECTATION.to_string(),
                aggregate: AggregateKind::Edt,
                aggregate_id: planned.creneau_id,
                eleve_id: None,
                payload: json!({
                    "prof_user_id": planned.prof_user_id,
                    "salle": planned.salle,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        self.edt
            .get(planned.etablissement_id, planned.creneau_id)
            .await?
            .ok_or(DomainError::NotFound.into())
    }

    pub async fn creer_edt_contrainte_for_actor(
        &self,
        role: &str,
        cmd: CreerEdtContrainte,
    ) -> Result<EdtContrainte, EntDbError> {
        if !Self::role_can_manage_edt(role) {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_edt_contrainte(cmd)?;
        self.edt_contraintes.insert(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: planned.etablissement_id,
                type_name: types::EDT_CONTRAINTE.to_string(),
                aggregate: AggregateKind::EdtContrainte,
                aggregate_id: planned.id,
                eleve_id: None,
                payload: json!({
                    "kind": planned.kind.as_str(),
                    "prof_user_id": planned.prof_user_id,
                    "salle_code": planned.salle_code,
                    "detail": planned.detail,
                }),
                actor_user_id: Some(planned.created_by_user_id.to_string()),
            })
            .await?;
        Ok(planned)
    }

    pub async fn list_edt_contraintes_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<EdtContrainte>, EntDbError> {
        if !Self::role_can_manage_edt(role) && !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.edt_contraintes.list(etablissement_id).await?)
    }

    // -----------------------------------------------------------------------
    // Stages (socle 39, lot ST0) : actions D-017 `stages.*`, lecture famille par le lien, refus
    // typés, événement dans la transaction de l'écriture.
    // -----------------------------------------------------------------------

    /// Carnet d'organismes : création. Action `stages.organismes.gerer` (RS-02).
    pub async fn creer_entreprise_for_actor(
        &self,
        role: &str,
        cmd: CreerEntreprise,
    ) -> Result<Entreprise, EntDbError> {
        if !self
            .a_action_etablissement(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::StagesOrganismesGerer,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let planned = plan_creer_entreprise(cmd)?;
        // Le fait et son événement s'écrivent dans la même transaction (RS-04).
        self.stages.insert_entreprise(&planned).await?;
        Ok(planned)
    }

    /// Carnet d'organismes : lecture. `stages.organismes.gerer`, ou `stages.lire` à
    /// l'établissement entier. Le professeur (stages de ses élèves seulement) et le CPE ne voient
    /// pas le carnet : ni organisme ni adresse (`39_STAGES.md` §21.2).
    pub async fn list_entreprises_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Vec<Entreprise>, EntDbError> {
        let peut = self
            .a_action_etablissement(
                etablissement_id,
                actor_user_id,
                role,
                Action::StagesOrganismesGerer,
            )
            .await?
            || self
                .a_action_etablissement(etablissement_id, actor_user_id, role, Action::StagesLire)
                .await?;
        if !peut {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.stages.list_entreprises(etablissement_id).await?)
    }

    /// Déclare un stage (statut `declaree` : **pas** une convention signée, RS-01). Action
    /// `stages.preparer` sur l'élève (RS-02). Dates, chevauchement et événement : une transaction.
    pub async fn creer_convention_stage_for_actor(
        &self,
        role: &str,
        cmd: CreerConventionStage,
    ) -> Result<ConventionStage, EntDbError> {
        if !self
            .autoriser_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::StagesPreparer,
                cmd.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.stages
            .get_entreprise(cmd.etablissement_id, cmd.entreprise_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let planned = plan_creer_convention_stage(cmd)?;
        self.stages.insert_convention(&planned).await?;
        Ok(planned)
    }

    /// Clôture ou annule un stage déclaré, avec la version lue (verrou optimiste, RS-07).
    pub async fn changer_statut_convention_stage_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        id: Uuid,
        version: i32,
        nouveau_statut: &str,
    ) -> Result<ConventionStage, EntDbError> {
        let existante = self
            .stages
            .get_convention(etablissement_id, id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !self
            .autoriser_eleve(
                etablissement_id,
                actor_user_id,
                role,
                Action::StagesPreparer,
                existante.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.stages
            .changer_statut(etablissement_id, id, version, nouveau_statut, actor_user_id)
            .await
    }

    /// Lecture des stages d'un élève.
    /// * Personnel : `stages.lire` sur cet élève (le CPE et l'accueil n'ont pas cette action :
    ///   projection « en stage » au lot ST1).
    /// * Élève : les siens.
    /// * Responsable (RS-03) : lien **actif à la date** (suspension, dates), droit du lien
    ///   « voir la vie scolaire » (futur `voir_scolarite`), aucune **interdiction** de
    ///   communication visant cette personne, et élève **non majeur** (un élève majeur décide du
    ///   partage ; sans consentement enregistré, ses parents ne voient rien).
    pub async fn list_conventions_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<ConventionStage>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let autorise = if parsed.is_staff() {
            self.autoriser_eleve(
                etablissement_id,
                actor_user_id,
                role,
                Action::StagesLire,
                eleve_id,
            )
            .await?
        } else if parsed == Role::Parent {
            self.parent_peut_lire_stages(etablissement_id, actor_user_id, eleve_id)
                .await?
        } else if parsed == Role::Eleve {
            self.eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?
                == Some(eleve_id)
        } else {
            false
        };
        if !autorise {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .stages
            .list_conventions_eleve(etablissement_id, eleve_id)
            .await?)
    }

    /// Règle de lecture famille des stages (RS-03) : voir [`Self::list_conventions_eleve_for_actor`].
    pub(crate) async fn parent_peut_lire_stages(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        if self
            .eleve_est_majeur(etablissement_id, eleve_id, today_utc())
            .await?
        {
            return Ok(false);
        }
        Ok(self
            .foyers
            .rubrique_ouverte(etablissement_id, parent_user_id, eleve_id, "vie_scolaire")
            .await?)
    }

    pub async fn exporter_lsun_csv_for_actor(
        &self,
        role: &str,
        actor_user_id: Uuid,
        cmd: ExporterLsun,
    ) -> Result<String, EntDbError> {
        let cmd = plan_exporter_lsun(cmd)?;
        self.exiger_export_officiel(cmd.etablissement_id, actor_user_id, role)
            .await?;
        let periode = self
            .notes
            .get_periode(cmd.etablissement_id, cmd.periode_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let classe = cmd
            .classe
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or(DomainError::NotFound)?;
        // RF-04 (d) : un professeur n'exporte que les classes qu'il enseigne.
        self.exiger_classe_dans_perimetre(cmd.etablissement_id, actor_user_id, role, classe)
            .await?;
        let eleves = self
            .eleves
            .list_en_classe_au(cmd.etablissement_id, classe, cmd.jour_reference)
            .await?;
        let eleve_ids: Vec<Uuid> = eleves.iter().map(|e| e.id).collect();
        // Le LSU ne se devine plus depuis une appréciation : on lit les évaluations
        // de compétences réellement saisies. Un élève sans évaluation sort une ligne
        // « non évalué » (domaine/item/niveau vides) — on n'invente aucun niveau.
        let evals = self
            .competences
            .list_evaluations_classe(cmd.etablissement_id, &eleve_ids, cmd.periode_id)
            .await?;
        let mut lignes = Vec::new();
        for e in &eleves {
            let mine: Vec<&EvaluationLue> = evals
                .iter()
                .filter(|(eid, _)| *eid == e.id)
                .map(|(_, l)| l)
                .collect();
            if mine.is_empty() {
                lignes.push(LigneLsun {
                    ine: e.ine.clone().unwrap_or_default(),
                    nom: e.nom.clone(),
                    prenom: e.prenom.clone(),
                    classe: e.classe.clone().unwrap_or_default(),
                    domaine: String::new(),
                    item: String::new(),
                    niveau: String::new(),
                    periode: periode.code.clone(),
                });
                continue;
            }
            for l in mine {
                lignes.push(LigneLsun {
                    ine: e.ine.clone().unwrap_or_default(),
                    nom: e.nom.clone(),
                    prenom: e.prenom.clone(),
                    classe: e.classe.clone().unwrap_or_default(),
                    domaine: l.domaine.clone(),
                    item: l.item_libelle.clone(),
                    niveau: l.niveau.code_lsu().to_string(),
                    periode: periode.code.clone(),
                });
            }
        }
        Ok(render_lsun_csv(&lignes))
    }

    pub async fn list_dispenses_vs_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        actives_seulement: bool,
    ) -> Result<Vec<DispenseVs>, EntDbError> {
        self.exiger_perimetre_prof(etablissement_id, user_id, role, eleve_id)
            .await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = Self::role_can_gerer_dispenses_vs(role)
            || parsed.can_read_all_eleves()
            || parsed.can_faire_appel();
        let parent = matches!(parsed, Role::Parent);
        let eleve = matches!(parsed, Role::Eleve);
        if !staff && !parent && !eleve {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && !self
                .foyers
                .rubrique_ouverte(etablissement_id, user_id, eleve_id, "vie_scolaire")
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
        }
        // Socle 34 S0 (contre-revue M2) : le commentaire et le motif « médical » d'une dispense sont des données de
        // santé ; un responsable qui n'a pas accès à la santé de l'élève (sans autorité, visé par une interdiction,
        // parent d'un majeur) voit la dispense comme le personnel non soignant.
        let masquer_famille = parent
            && !self
                .famille_sante_autorisee(etablissement_id, user_id, eleve_id)
                .await?;
        Ok(self
            .dispenses_vs
            .list_eleve(etablissement_id, eleve_id, actives_seulement)
            .await?)
        .map(|mut l: Vec<DispenseVs>| {
            crate::sante_acc::masquer_dispenses_vs(parsed, &mut l);
            if masquer_famille {
                crate::sante_acc::masquer_dispenses_vs(Role::Prof, &mut l);
            }
            l
        })
    }

    pub async fn list_dispenses_vs_jour_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<DispenseVs>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if Self::role_can_gerer_dispenses_vs(role) {
            let mut l = self
                .dispenses_vs
                .list_actives_au_jour(etablissement_id, jour)
                .await?;
            crate::sante_acc::masquer_dispenses_vs(parsed, &mut l);
            return Ok(l);
        }
        if !(parsed.can_faire_appel() || parsed.can_lire_vs_absences()) {
            return Err(EntDbError::Forbidden);
        }
        // Revue finale socle 1 : hors gestionnaires des dispenses, la liste (motif
        // médical, commentaire) est bornée aux élèves suivis (comme la route par élève).
        let toutes = self
            .dispenses_vs
            .list_actives_au_jour(etablissement_id, jour)
            .await?;
        let mut l: Vec<DispenseVs> = match self
            .eleves_autorises(etablissement_id, actor_user_id, role, Action::SuiviEleve)
            .await?
        {
            None => toutes,
            Some(ids) => toutes
                .into_iter()
                .filter(|d| ids.contains(&d.eleve_id))
                .collect(),
        };
        // Socle 34 S0 (SD-04) : la liste du jour suit la même minimisation que la liste par élève.
        crate::sante_acc::masquer_dispenses_vs(parsed, &mut l);
        Ok(l)
    }

    /// Helper appel / EDT : dispense active couvrant la matière ce jour.
    pub async fn dispense_vs_pour_appel(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
        matiere_libelle: Option<&str>,
    ) -> Result<Option<DispenseVs>, EntDbError> {
        let list = self
            .dispenses_vs
            .list_eleve(etablissement_id, eleve_id, true)
            .await?;
        Ok(dispense_vs_couvre(&list, jour, matiere_libelle).cloned())
    }

    pub fn role_can_ecrire_carnet(role: &str) -> bool {
        Role::parse(role)
            .map(|r| {
                matches!(
                    r,
                    Role::Admin | Role::Direction | Role::Administratif | Role::Cpe | Role::Prof
                )
            })
            .unwrap_or(false)
    }

    pub async fn creer_passage_infirmerie_for_actor(
        &self,
        role: &str,
        cmd: CreerPassageInfirmerie,
    ) -> Result<PassageInfirmerie, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        if !self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::SanteSaisir,
                cmd.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id;
        let mut passage = plan_creer_passage_infirmerie(cmd)?;
        // Socle 34 S0 (SD-08) : aucun passage n'est servi à la famille tant que le cabinet (S5) n'existe pas ; la
        // famille est informée par l'avis neutre (SAN-03), jamais par la lecture du registre.
        passage.visible_famille = false;
        self.infirmerie.insert(&passage).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: passage.etablissement_id,
                type_name: types::INFIRMERIE_PASSAGE.to_string(),
                aggregate: AggregateKind::Infirmerie,
                aggregate_id: passage.id,
                eleve_id: Some(passage.eleve_id),
                // Minimisation (S2-11) : ni motif, ni soins dans l'événement.
                payload: json!({
                    "jour": passage.jour.to_string(),
                    "visible_famille": passage.visible_famille,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(passage)
    }

    async fn list_passages_infirmerie_for_actor_sans_trace(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<PassageInfirmerie>, EntDbError> {
        self.exiger_module_sante(etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff_saisie = match eleve_id {
            Some(eid) => {
                self.staff_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::SanteLire,
                    eid,
                )
                .await?
            }
            None => {
                self.a_action_quelconque(etablissement_id, actor_user_id, role, Action::SanteLire)
                    .await?
            }
        };
        let is_parent = parsed == Role::Parent;
        let is_eleve = parsed == Role::Eleve;

        let mut list = if let Some(eid) = eleve_id {
            if staff_saisie {
                // ok
            } else if is_parent {
                if !self
                    .famille_sante_autorisee(etablissement_id, actor_user_id, eid)
                    .await?
                {
                    return Err(EntDbError::Forbidden);
                }
            } else if is_eleve {
                let linked = self
                    .eleve_comptes
                    .eleve_id_for_user(etablissement_id, actor_user_id)
                    .await?;
                if linked != Some(eid) {
                    return Err(EntDbError::Forbidden);
                }
            } else {
                return Err(EntDbError::Forbidden);
            }
            self.infirmerie
                .list_eleve(etablissement_id, eid, 50)
                .await?
        } else if let Some(j) = jour {
            if !staff_saisie {
                return Err(EntDbError::Forbidden);
            }
            self.infirmerie.list_jour(etablissement_id, j, 100).await?
        } else if staff_saisie {
            self.infirmerie
                .list_jour(etablissement_id, today_utc(), 100)
                .await?
        } else {
            return Err(EntDbError::Forbidden);
        };

        // Listes du jour : limitées aux élèves couverts par la portée de `sante.lire`.
        if eleve_id.is_none() && staff_saisie {
            if let Some(ens) = self
                .eleves_autorises(etablissement_id, actor_user_id, role, Action::SanteLire)
                .await?
            {
                list.retain(|p| ens.contains(&p.eleve_id));
            }
        }
        if is_parent || is_eleve {
            // Socle 34 S0 (SD-08) : aucun passage servi à la famille ni à l'élève tant que le cabinet (S5) n'existe
            // pas (`visible_famille` forcé à faux, y compris pour les lignes héritées qui le portaient).
            list.clear();
        }
        Ok(list)
    }

    pub async fn upsert_fiche_sante_for_actor(
        &self,
        role: &str,
        cmd: UpsertFicheSante,
    ) -> Result<FicheSante, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::SanteSaisir,
                cmd.eleve_id,
            )
            .await?;
        let parent = matches!(parsed, Role::Parent);
        if !staff && !parent {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && !self
                .famille_sante_autorisee(cmd.etablissement_id, cmd.actor_user_id, cmd.eleve_id)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let mut cmd = cmd;
        if parent {
            // Famille : ne touche pas note confidentielle / PAI clinique.
            let existing = self
                .infirmerie
                .get_fiche(cmd.etablissement_id, cmd.eleve_id)
                .await?;
            cmd.note_confidentielle = existing
                .as_ref()
                .map(|f| f.note_confidentielle.clone())
                .unwrap_or_default();
            cmd.pai_actif = existing.map(|f| f.pai_actif).unwrap_or(false);
        }
        let actor = cmd.actor_user_id;
        let planned = plan_upsert_fiche_sante(cmd)?;
        let fiche = self.infirmerie.upsert_fiche(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: fiche.etablissement_id,
                type_name: types::INFIRMERIE_FICHE_SANTE.to_string(),
                aggregate: AggregateKind::Infirmerie,
                aggregate_id: fiche.id,
                eleve_id: Some(fiche.eleve_id),
                // Minimisation (S2-11) : aucune donnée de santé dans l'événement.
                payload: json!({
                    "pai_actif": fiche.pai_actif,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        // Audit D-01 : la famille ne reçoit jamais la note confidentielle de l'infirmière, pas
        // même en retour d'écriture (même vue qu'en lecture).
        if parent {
            return Ok(vue_fiche_sante_famille(&fiche));
        }
        Ok(fiche)
    }

    async fn get_fiche_sante_for_actor_sans_trace(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<FicheSante>, EntDbError> {
        self.exiger_module_sante(etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = self
            .staff_eleve(
                etablissement_id,
                actor_user_id,
                role,
                Action::SanteLire,
                eleve_id,
            )
            .await?;
        if staff {
            return Ok(self
                .infirmerie
                .get_fiche(etablissement_id, eleve_id)
                .await?);
        }
        if parsed == Role::Parent {
            if !self
                .famille_sante_autorisee(etablissement_id, actor_user_id, eleve_id)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            return Ok(self
                .infirmerie
                .get_fiche(etablissement_id, eleve_id)
                .await?
                .map(|f| vue_fiche_sante_famille(&f)));
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
            return Ok(self
                .infirmerie
                .get_fiche(etablissement_id, eleve_id)
                .await?
                .map(|f| vue_fiche_sante_famille(&f)));
        }
        Err(EntDbError::Forbidden)
    }

    /// PAI (création ou mise à jour). Délègue au module santé (S2-11) : une seule
    /// transaction (PAI chiffré, version, contraintes dérivées, événement minimal).
    pub async fn upsert_pai_for_actor(
        &self,
        role: &str,
        cmd: UpsertPai,
    ) -> Result<Pai, EntDbError> {
        self.enregistrer_pai_for_actor(role, cmd, None).await
    }

    pub(crate) async fn get_pai_for_actor_sans_trace(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<Pai>, EntDbError> {
        self.exiger_module_sante(etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = self
            .staff_eleve(
                etablissement_id,
                actor_user_id,
                role,
                Action::SanteLire,
                eleve_id,
            )
            .await?;
        if staff {
            return Ok(self.infirmerie.get_pai(etablissement_id, eleve_id).await?);
        }
        if parsed == Role::Parent {
            if !self
                .famille_sante_autorisee(etablissement_id, actor_user_id, eleve_id)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            return Ok(self
                .infirmerie
                .get_pai(etablissement_id, eleve_id)
                .await?
                .filter(|p| p.actif)
                .map(|p| vue_pai_famille(&p)));
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            if linked != Some(eleve_id) {
                return Err(EntDbError::Forbidden);
            }
            return Ok(self
                .infirmerie
                .get_pai(etablissement_id, eleve_id)
                .await?
                .filter(|p| p.actif)
                .map(|p| vue_pai_famille(&p)));
        }
        Err(EntDbError::Forbidden)
    }

    /// Signature du PAI par la famille (version courante). Délègue au module santé.
    pub async fn signer_pai_famille_for_actor(
        &self,
        role: &str,
        cmd: SignerPaiFamille,
    ) -> Result<Pai, EntDbError> {
        let complet = self
            .signer_pai_for_actor(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                cmd.eleve_id,
                "famille",
                None,
            )
            .await?;
        Ok(vue_pai_famille(&complet.pai))
    }

    pub async fn attacher_ordonnance_pai_for_actor(
        &self,
        role: &str,
        cmd: AttacherOrdonnancePai,
    ) -> Result<PaiPiece, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::SanteSaisir,
                cmd.eleve_id,
            )
            .await?;
        let parent = matches!(parsed, Role::Parent);
        if !staff && !parent {
            return Err(EntDbError::Forbidden);
        }
        if parent
            && !self
                .famille_sante_autorisee(cmd.etablissement_id, cmd.actor_user_id, cmd.eleve_id)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let pai = self
            .infirmerie
            .get_pai(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id;
        // D2 : signature binaire + liste blanche PAI (PDF, PNG, JPEG) + nom assaini.
        let mut cmd = cmd;
        let valide = self
            .uploads
            .valider(
                UsageFichier::PiecePai,
                &cmd.nom,
                Some(&cmd.mime_type),
                &cmd.contenu,
            )
            .map_err(EntDbError::Fichier)?;
        cmd.nom = valide.nom.clone();
        cmd.mime_type = valide.mime.to_string();
        let mut piece = plan_attacher_ordonnance_pai(&pai, cmd)?;
        let ext = valide.extension;
        let key = ObjectStore::key_for(piece.etablissement_id, "pai", piece.id, ext);
        let info = self
            .stocker_objet(
                piece.etablissement_id,
                &key,
                Some(valide.mime),
                &piece.contenu,
            )
            .await?;
        piece.storage_key = Some(key.clone());
        piece.sha256 = Some(info.sha256);
        // Contenu hors base — récupéré via object store au téléchargement.
        piece.contenu = Vec::new();
        self.infirmerie.insert_pai_piece(&piece).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: piece.etablissement_id,
                type_name: types::INFIRMERIE_PAI_PIECE.to_string(),
                aggregate: AggregateKind::Infirmerie,
                aggregate_id: piece.id,
                eleve_id: Some(piece.eleve_id),
                payload: json!({
                    "pai_id": piece.pai_id,
                    "mime_type": piece.mime_type,
                    "taille_octets": piece.taille_octets,
                    "storage_key": key,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: piece.etablissement_id,
                type_name: types::OBJECT_STORED.to_string(),
                aggregate: AggregateKind::Object,
                aggregate_id: piece.id,
                eleve_id: Some(piece.eleve_id),
                payload: json!({
                    "namespace": "pai",
                    "storage_key": key,
                    "taille_octets": piece.taille_octets,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(piece)
    }

    pub async fn list_pai_pieces_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<PaiPieceMeta>, EntDbError> {
        let pai = self
            .get_pai_for_actor(etablissement_id, actor_user_id, role, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let pieces = self
            .infirmerie
            .list_pai_pieces(etablissement_id, pai.id)
            .await?;
        Ok(pieces.iter().map(PaiPieceMeta::from).collect())
    }

    /// Contrôle d'accès commun au téléchargement ET à l'émission d'un lien de pièce PAI
    /// (sans lire le contenu) : staff / parent lié + PAI actif.
    async fn pai_piece_autorisee_sans_trace(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        piece_id: Uuid,
    ) -> Result<PaiPiece, EntDbError> {
        let piece = self
            .infirmerie
            .get_pai_piece(etablissement_id, piece_id)
            .await?
            .ok_or(DomainError::PaiPieceIntrouvable)?;
        // Réutilise le contrôle d'accès get_pai (staff / parent lié + actif).
        let _ = self
            .get_pai_for_actor_sans_trace(etablissement_id, actor_user_id, role, piece.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        Ok(piece)
    }

    async fn telecharger_pai_piece_for_actor_sans_trace(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        piece_id: Uuid,
    ) -> Result<PaiPiece, EntDbError> {
        let mut piece = self
            .pai_piece_autorisee_sans_trace(etablissement_id, actor_user_id, role, piece_id)
            .await?;
        if let Some(ref key) = piece.storage_key {
            // Clé non conforme : jamais lue dans le magasin (traité comme sans contenu).
            if pai_storage_key_is_owned(&piece, key) {
                piece.contenu = self
                    .lire_objet_empreinte(piece.etablissement_id, key, piece.sha256.as_deref())
                    .await?;
            }
        }
        Ok(piece)
    }

    /// PDF résumé santé — staff infirmerie / direction ; parent lié (sans note).
    pub async fn resume_fiche_sante_pdf_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        // Socle 34 S0 (SD-03, SD-11) : verrou du module dans le service (la route n'était gardée que par son chemin)
        // et consultation tracée, fermée en cas d'échec de la trace.
        self.exiger_module_sante(etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff = self
            .staff_eleve(
                etablissement_id,
                actor_user_id,
                role,
                Action::SanteLire,
                eleve_id,
            )
            .await?;
        if !staff {
            if parsed == Role::Eleve {
                let linked = self
                    .eleve_comptes
                    .eleve_id_for_user(etablissement_id, actor_user_id)
                    .await?;
                if linked != Some(eleve_id) {
                    return Err(EntDbError::Forbidden);
                }
            } else if parsed == Role::Parent {
                if !self
                    .famille_sante_autorisee(etablissement_id, actor_user_id, eleve_id)
                    .await?
                {
                    return Err(EntDbError::Forbidden);
                }
            } else {
                return Err(EntDbError::Forbidden);
            }
        }
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let fiche = self
            .infirmerie
            .get_fiche(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let resume = plan_resume_fiche_sante(
            &fiche,
            GenererResumeFicheSante {
                eleve_nom: eleve.nom.clone(),
                eleve_prenom: eleve.prenom.clone(),
                classe: eleve.classe.clone(),
                date_document: today_utc(),
            },
        )?;
        let bytes = render_resume_fiche_sante_pdf(
            &self.habillage_documents(etablissement_id).await?,
            &resume,
        );
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::INFIRMERIE_FICHE_SANTE_PDF.to_string(),
                aggregate: AggregateKind::Infirmerie,
                aggregate_id: fiche.id,
                eleve_id: Some(eleve_id),
                payload: json!({
                    "octets": bytes.len(),
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        self.tracer_acces_sante(
            etablissement_id,
            actor_user_id,
            role,
            Some(eleve_id),
            "fiche_pdf",
        )
        .await?;
        Ok(bytes)
    }

    pub async fn creer_entretien_psy_for_actor(
        &self,
        role: &str,
        cmd: CreerEntretienPsy,
    ) -> Result<EntretienPsy, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        if !self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::PsySaisir,
                cmd.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id;
        let entretien = plan_creer_entretien_psy(cmd)?;
        self.psy.insert(&entretien).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: entretien.etablissement_id,
                type_name: types::PSY_ENTRETIEN.to_string(),
                aggregate: AggregateKind::Psy,
                aggregate_id: entretien.id,
                eleve_id: Some(entretien.eleve_id),
                // Socle 36, SO0 (DSOC-04, R-SOC16) : événement muet, ni nature, ni jour, ni durée.
                payload: json!({}),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(entretien)
    }

    async fn list_entretiens_psy_for_actor_sans_trace(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<EntretienPsy>, EntDbError> {
        self.exiger_module_sante(etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff_psy = match eleve_id {
            Some(eid) => {
                self.staff_eleve(etablissement_id, actor_user_id, role, Action::PsyLire, eid)
                    .await?
            }
            None => {
                self.a_action_quelconque(etablissement_id, actor_user_id, role, Action::PsyLire)
                    .await?
            }
        };
        let is_parent = parsed == Role::Parent;

        let mut list = if let Some(eid) = eleve_id {
            if staff_psy {
                // ok
            } else if is_parent {
                if !self
                    .famille_autorisee_psy(etablissement_id, actor_user_id, eid)
                    .await?
                {
                    return Err(EntDbError::Forbidden);
                }
            } else {
                // CPE / prof / infirmière : pas d'accès aux notes psy
                return Err(EntDbError::Forbidden);
            }
            self.psy.list_eleve(etablissement_id, eid, 50).await?
        } else if let Some(j) = jour {
            if !staff_psy {
                return Err(EntDbError::Forbidden);
            }
            self.psy.list_jour(etablissement_id, j, 100).await?
        } else if staff_psy {
            self.psy
                .list_jour(etablissement_id, today_utc(), 100)
                .await?
        } else {
            return Err(EntDbError::Forbidden);
        };

        // Listes du jour : limitées aux élèves couverts par la portée de `psy.lire`.
        if eleve_id.is_none() && staff_psy {
            if let Some(ens) = self
                .eleves_autorises(etablissement_id, actor_user_id, role, Action::PsyLire)
                .await?
            {
                list.retain(|x| ens.contains(&x.eleve_id));
            }
        }
        if is_parent {
            list = list
                .into_iter()
                .filter(|e| e.signale_famille)
                .map(|e| vue_entretien_psy_famille(&e))
                .collect();
        }
        Ok(list)
    }

    pub async fn upsert_dossier_psy_for_actor(
        &self,
        role: &str,
        cmd: UpsertDossierPsy,
    ) -> Result<DossierPsy, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        if !self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::PsySaisir,
                cmd.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id;
        let planned = plan_upsert_dossier_psy(cmd)?;
        let dossier = self.psy.upsert_dossier(&planned).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: dossier.etablissement_id,
                type_name: types::PSY_DOSSIER.to_string(),
                aggregate: AggregateKind::Psy,
                aggregate_id: dossier.id,
                eleve_id: Some(dossier.eleve_id),
                payload: json!({}),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(dossier)
    }

    async fn get_dossier_psy_for_actor_sans_trace(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<DossierPsy>, EntDbError> {
        self.exiger_module_sante(etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if self
            .staff_eleve(
                etablissement_id,
                actor_user_id,
                role,
                Action::PsyLire,
                eleve_id,
            )
            .await?
        {
            return Ok(self.psy.get_dossier(etablissement_id, eleve_id).await?);
        }
        if parsed == Role::Parent {
            if !self
                .famille_autorisee_psy(etablissement_id, actor_user_id, eleve_id)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            return Ok(self
                .psy
                .get_dossier(etablissement_id, eleve_id)
                .await?
                .filter(|d| d.signale_famille)
                .map(|d| vue_dossier_famille(&d)));
        }
        Err(EntDbError::Forbidden)
    }

    async fn build_courrier_orientation_psy_pdf(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<(Vec<u8>, String, String), EntDbError> {
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let dossier = self
            .psy
            .get_dossier(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let courrier = plan_courrier_orientation_psy(
            &dossier,
            GenererCourrierOrientationPsy {
                eleve_nom: eleve.nom.clone(),
                eleve_prenom: eleve.prenom.clone(),
                classe: eleve.classe.clone(),
                date_courrier: today_utc(),
            },
        )?;
        let bytes = render_courrier_orientation_pdf(
            &self.habillage_documents(etablissement_id).await?,
            &courrier,
        );
        let sujet = format!("Courrier d'orientation — {} {}", eleve.prenom, eleve.nom);
        let corps = format!(
            "Bonjour,\n\nUn courrier d'orientation concernant {} {} ({}) est disponible. \
             Pour des raisons de confidentialité il n'est pas joint à ce message : connectez-vous à \
             ScolIA et ouvrez la rubrique Documents de votre enfant pour le télécharger \
             (accès après authentification).\n\nCet envoi est généré par l'établissement.",
            eleve.prenom, eleve.nom, eleve.classe.as_deref().unwrap_or("classe")
        );
        Ok((bytes, sujet, corps))
    }

    /// PDF courrier orientation — staff psy toujours ; parent si dossier signalé.
    pub async fn courrier_orientation_psy_pdf_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_module_sante(etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff_psy = self
            .staff_eleve(
                etablissement_id,
                actor_user_id,
                role,
                Action::PsyLire,
                eleve_id,
            )
            .await?;
        if !staff_psy {
            if parsed != Role::Parent {
                return Err(EntDbError::Forbidden);
            }
            if !self
                .famille_autorisee_psy(etablissement_id, actor_user_id, eleve_id)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        let dossier = self
            .psy
            .get_dossier(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !staff_psy && !dossier.signale_famille {
            return Err(EntDbError::Forbidden);
        }
        let (bytes, _, _) = self
            .build_courrier_orientation_psy_pdf(etablissement_id, eleve_id)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::PSY_COURRIER.to_string(),
                aggregate: AggregateKind::Psy,
                aggregate_id: dossier.id,
                eleve_id: Some(eleve_id),
                payload: json!({}),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(bytes)
    }

    pub async fn creer_rdv_psy_for_actor(
        &self,
        role: &str,
        cmd: CreerRdvPsy,
    ) -> Result<RdvPsy, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        if !self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::PsySaisir,
                cmd.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id;
        let rdv = plan_creer_rdv_psy(cmd)?;
        self.psy.insert_rdv(&rdv).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: rdv.etablissement_id,
                type_name: types::PSY_RDV.to_string(),
                aggregate: AggregateKind::Psy,
                aggregate_id: rdv.id,
                eleve_id: Some(rdv.eleve_id),
                payload: json!({}),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(rdv)
    }

    pub async fn changer_statut_rdv_psy_for_actor(
        &self,
        role: &str,
        cmd: ChangerStatutRdvPsy,
    ) -> Result<RdvPsy, EntDbError> {
        self.exiger_module_sante(cmd.etablissement_id).await?;
        self.exiger_action_quelconque(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            Action::PsySaisir,
        )
        .await?;
        let current = self
            .psy
            .get_rdv(cmd.etablissement_id, cmd.rdv_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !self
            .staff_eleve(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                Action::PsySaisir,
                current.eleve_id,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let actor = cmd.actor_user_id;
        let updated = plan_changer_statut_rdv_psy(&current, &cmd)?;
        self.psy.update_rdv_statut(&updated).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: updated.etablissement_id,
                type_name: types::PSY_RDV.to_string(),
                aggregate: AggregateKind::Psy,
                aggregate_id: updated.id,
                eleve_id: Some(updated.eleve_id),
                payload: json!({}),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(updated)
    }

    pub async fn list_rdvs_psy_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<RdvPsy>, EntDbError> {
        self.exiger_module_sante(etablissement_id).await?;
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let staff_psy = match eleve_id {
            Some(eid) => {
                self.staff_eleve(etablissement_id, actor_user_id, role, Action::PsyLire, eid)
                    .await?
            }
            None => {
                self.a_action_quelconque(etablissement_id, actor_user_id, role, Action::PsyLire)
                    .await?
            }
        };
        let is_parent = parsed == Role::Parent;

        let mut list = if let Some(eid) = eleve_id {
            if staff_psy {
                // ok
            } else if is_parent {
                if !self
                    .famille_autorisee_psy(etablissement_id, actor_user_id, eid)
                    .await?
                {
                    return Err(EntDbError::Forbidden);
                }
            } else {
                return Err(EntDbError::Forbidden);
            }
            self.psy.list_rdv_eleve(etablissement_id, eid, 50).await?
        } else if let Some(j) = jour {
            if !staff_psy {
                return Err(EntDbError::Forbidden);
            }
            self.psy.list_rdv_jour(etablissement_id, j, 100).await?
        } else if staff_psy {
            self.psy
                .list_rdv_jour(etablissement_id, today_utc(), 100)
                .await?
        } else {
            return Err(EntDbError::Forbidden);
        };

        // Listes du jour : limitées aux élèves couverts par la portée de `psy.lire`.
        if eleve_id.is_none() && staff_psy {
            if let Some(ens) = self
                .eleves_autorises(etablissement_id, actor_user_id, role, Action::PsyLire)
                .await?
            {
                list.retain(|x| ens.contains(&x.eleve_id));
            }
        }
        if is_parent {
            list = list
                .into_iter()
                .filter(|r| r.signale_famille)
                .map(|r| vue_rdv_famille(&r))
                .collect();
        }
        Ok(list)
    }

    pub async fn creer_carnet_entree(
        &self,
        cmd: CreerCarnetEntree,
    ) -> Result<CarnetEntree, EntDbError> {
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let actor = cmd.actor_user_id;
        let mut entree = plan_creer_carnet_entree(cmd)?;
        self.carnet.insert(&entree).await?;

        // Notif famille via messagerie si entrée visible.
        if entree.visible_famille {
            let (fil, msg) = plan_ouvrir_fil(OuvrirFil {
                etablissement_id: entree.etablissement_id,
                eleve_id: entree.eleve_id,
                sujet: sujet_notif_carnet(&entree.titre),
                premier_message: corps_notif_carnet(
                    entree.categorie.as_str(),
                    &entree.titre,
                    &entree.corps,
                ),
                actor_user_id: actor,
            })?;
            self.messages
                .insert_fil_portee(&fil, PorteeFil::vie_scolaire())
                .await?;
            self.messages.insert_message(&msg).await?;
            if self
                .carnet
                .set_fil_notif(entree.etablissement_id, entree.id, fil.id)
                .await?
            {
                entree.fil_notif_id = Some(fil.id);
                self.events
                    .publish(MetierEventDraft {
                        etablissement_id: entree.etablissement_id,
                        type_name: types::MSG_FIL_OUVERT.to_string(),
                        aggregate: AggregateKind::MsgFil,
                        aggregate_id: fil.id,
                        eleve_id: Some(entree.eleve_id),
                        payload: json!({
                            "source": "carnet",
                            "carnet_entree_id": entree.id,
                        }),
                        actor_user_id: Some(actor.to_string()),
                    })
                    .await?;
            }

            // La brique porte ENT, push et courriel, sans titre ni contenu hors de l'ENT (M0a D4).
            self.aviser_famille(
                entree.etablissement_id,
                entree.eleve_id,
                &crate::ntf::catalogue::CARNET_ENTREE,
                entree.id,
            )
            .await;
        }

        self.events
            .publish(MetierEventDraft {
                etablissement_id: entree.etablissement_id,
                type_name: types::ELEVE_CARNET_ENTREE.to_string(),
                aggregate: AggregateKind::Carnet,
                aggregate_id: entree.id,
                eleve_id: Some(entree.eleve_id),
                payload: json!({
                    "categorie": entree.categorie.as_str(),
                    "visible_famille": entree.visible_famille,
                    "fil_notif_id": entree.fil_notif_id,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(entree)
    }

    pub fn role_can_ecrire_cahier_texte(role: &str) -> bool {
        Role::parse(role)
            .map(|r| {
                matches!(
                    r,
                    Role::Admin | Role::Direction | Role::Administratif | Role::Cpe | Role::Prof
                )
            })
            .unwrap_or(false)
    }

    pub async fn creer_cahier_texte_for_actor(
        &self,
        role: &str,
        cmd: CreerCahierTexte,
    ) -> Result<CahierTexteEntree, EntDbError> {
        // C-D7 : plus de rôle codé en dur ni de « classe texte » libre. Même contrôle que la commande
        // `cahier` : droit `cahier.ecrire` et **intervention en saisie à la date** sur un cours de la classe
        // (un professeur de groupe n'écrit pas pour toute la classe ; un ancien professeur n'écrit plus).
        let acteur = crate::ref_commun::Acteur {
            etablissement_id: cmd.etablissement_id,
            user_id: cmd.actor_user_id,
            role,
        };
        self.exiger_classe_texte(&acteur, &cmd.classe, Action::CahierEcrire)
            .await?;
        let entree = plan_creer_cahier_texte(cmd)?;
        self.cahier_texte.insert(&entree).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: entree.etablissement_id,
                type_name: types::CAHIER_TEXTE.to_string(),
                aggregate: AggregateKind::CahierTexte,
                aggregate_id: entree.id,
                eleve_id: None,
                payload: json!({
                    "classe": entree.classe,
                    "matiere": entree.matiere_libelle,
                    "titre": entree.titre,
                    "pour_le": entree.pour_le.to_string(),
                }),
                actor_user_id: Some(entree.created_by_user_id.to_string()),
            })
            .await?;
        Ok(entree)
    }

    /// Staff : filtre classe. Parent / élève : classe de l'élève (accès vérifié).
    pub async fn list_cahier_texte_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        classe: Option<String>,
        eleve_id: Option<Uuid>,
        from: Option<NaiveDate>,
        to: Option<NaiveDate>,
    ) -> Result<Vec<CahierTexteEntree>, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Err(EntDbError::Forbidden);
        };
        let classe_cible = if parsed.is_staff() {
            // C-D7 : la lecture du personnel est bornée par le périmètre (à la date), comme l'écriture.
            let classe = classe
                .map(|c| c.trim().to_string())
                .filter(|c| !c.is_empty())
                .ok_or(EntDbError::Forbidden)?;
            let acteur = crate::ref_commun::Acteur {
                etablissement_id,
                user_id: actor_user_id,
                role,
            };
            self.exiger_classe_texte(&acteur, &classe, Action::CahierLire)
                .await?;
            classe
        } else if parsed == Role::Parent || parsed == Role::Eleve {
            let eid = if let Some(eid) = eleve_id {
                eid
            } else if parsed == Role::Eleve {
                self.eleve_comptes
                    .eleve_id_for_user(etablissement_id, actor_user_id)
                    .await?
                    .ok_or(EntDbError::Forbidden)?
            } else {
                return Err(EntDbError::Forbidden);
            };
            let eleve = self
                .get_eleve_for_actor(etablissement_id, actor_user_id, role, eid)
                .await?
                .ok_or(EntDbError::Forbidden)?;
            if parsed == Role::Parent {
                // C-D4 : lien actif ET exercice de l'autorité parentale (suivre la scolarité).
                let acteur = crate::ref_commun::Acteur {
                    etablissement_id,
                    user_id: actor_user_id,
                    role,
                };
                if !self.parent_suit_scolarite(&acteur, eid).await? {
                    return Err(EntDbError::Forbidden);
                }
            }
            eleve.classe.ok_or(DomainError::CahierTexteInvalide)?
        } else {
            return Err(EntDbError::Forbidden);
        };
        Ok(self
            .cahier_texte
            .list_classe(etablissement_id, &classe_cible, from, to)
            .await?)
    }

    pub async fn creer_carnet_entree_for_actor(
        &self,
        role: &str,
        cmd: CreerCarnetEntree,
    ) -> Result<CarnetEntree, EntDbError> {
        // M0a (D7, D9) : droit effectif « suivi.eleve » (D-017) sur CET élève ; un professeur
        // n'écrit pas au carnet d'un élève hors de ses classes ou groupes.
        if !Role::parse(role).is_some_and(|r| r.is_staff())
            || !self
                .autoriser_eleve(
                    cmd.etablissement_id,
                    cmd.actor_user_id,
                    role,
                    Action::SuiviEleve,
                    cmd.eleve_id,
                )
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.creer_carnet_entree(cmd).await
    }

    pub async fn list_carnet_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<CarnetEntree>, EntDbError> {
        let allowed = self
            .actor_can_read_absences(etablissement_id, actor_user_id, role, eleve_id)
            .await?;
        if !allowed {
            return Err(EntDbError::Forbidden);
        }
        let famille_only = Role::parse(role)
            .map(|r| matches!(r, Role::Parent | Role::Eleve))
            .unwrap_or(false);
        Ok(self
            .carnet
            .list_for_eleve(etablissement_id, eleve_id, famille_only)
            .await?)
    }

    pub async fn signer_carnet_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        entree_id: Uuid,
    ) -> Result<CarnetEntree, EntDbError> {
        let current = self
            .carnet
            .get(etablissement_id, entree_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let can = self
            .actor_can_read_absences(etablissement_id, actor_user_id, role, current.eleve_id)
            .await?;
        if !can
            || !Role::parse(role)
                .map(|r| r == Role::Parent)
                .unwrap_or(false)
        {
            return Err(EntDbError::Forbidden);
        }
        // M0a (D1, D7), D-342 : seul un titulaire de l'autorité parentale signe, sans aucune interdiction en cours. Une
        // rubrique « vie scolaire » rouverte sous interdiction donne la lecture, jamais la signature.
        if !self
            .foyers
            .est_titulaire_autorise(etablissement_id, actor_user_id, current.eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let signed = plan_signer_carnet_entree(
            &current,
            SignerCarnetEntree {
                etablissement_id,
                entree_id,
                actor_user_id,
            },
        )?;
        self.carnet.update_signature(&signed).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: signed.etablissement_id,
                type_name: types::ELEVE_CARNET_SIGNEE.to_string(),
                aggregate: AggregateKind::Carnet,
                aggregate_id: signed.id,
                eleve_id: Some(signed.eleve_id),
                payload: json!({ "signe_par": actor_user_id.to_string() }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(signed)
    }

    /// D9 : le personnel de messagerie est celui qui détient le droit effectif
    /// « messagerie.eleve » (D-017) — rôle de base ou rôle paramétré —, pas un rôle codé en dur.
    async fn exiger_messagerie_staff(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        let staff = Role::parse(role).is_some_and(|r| r.is_staff());
        if staff
            && self
                .a_action_quelconque(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::MessagerieEleve,
                )
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub fn role_can_messagerie_staff(role: &str) -> bool {
        Role::parse(role)
            .map(|r| {
                matches!(
                    r,
                    Role::Admin | Role::Direction | Role::Administratif | Role::Cpe | Role::Prof
                )
            })
            .unwrap_or(false)
    }

    pub async fn actor_can_access_msg_fil(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        // D-017 : « messagerie.eleve » et sa portée (professeur : ses classes).
        if parsed.is_staff() {
            // E7 (F4) : un élève protégé est absent pour un personnel tiers (ni G6 ni lien direct) : ni fil, ni pièce,
            // ni carte, ni état de lecture.
            if self
                .eleve_cache_au_tiers(etablissement_id, actor_user_id, role, eleve_id)
                .await?
            {
                return Ok(false);
            }
            return self
                .autoriser_eleve(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::MessagerieEleve,
                    eleve_id,
                )
                .await;
        }
        if parsed == Role::Parent {
            // M0a (D1) : un lien visé par une interdiction de communication n'ouvre rien.
            return Ok(self
                .foyers
                .rubrique_ouverte(etablissement_id, actor_user_id, eleve_id, "messagerie")
                .await?);
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?;
            return Ok(linked == Some(eleve_id));
        }
        Ok(false)
    }

    /// Droits de lecture des fils réservés d'un personnel.
    ///
    /// - `reserve` : le droit D-017 `messagerie.fils_reserves.lire` (M0b, D26) ouvre les fils
    ///   privés des parents et des élèves et les fils du personnel aux responsables ; il remplace
    ///   la liste de rôles de base de M0a (D2) et peut être donné à un rôle paramétré (un AED).
    /// - `foyer` : les relances de facture restent à la direction, au secrétariat et à la
    ///   comptabilité (inchangé).
    ///
    /// Dans les deux cas, aussi le personnel qui a écrit dans le fil.
    async fn lit_fils_reserves(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        role: &str,
    ) -> Result<(Option<bool>, bool), EntDbError> {
        // La direction et l'administration ne lisent que les fils dont elles sont membres : le reste passe par la
        // supervision motivée et journalisée (M10, R-M11). `None` ferme tout le pont des rôles réservés.
        if matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Ok((None, false));
        }
        let reserve = self
            .a_action_etablissement(
                etablissement_id,
                user_id,
                role,
                Action::MessagerieFilsReserves,
            )
            .await?;
        let foyer = matches!(Role::parse(role), Some(Role::Administratif | Role::Compta));
        Ok((Some(reserve), foyer))
    }

    /// Accès à un fil existant (socle 1, B2) : règle de l'élève du fil. Pour un
    /// professeur, l'élève doit être **encore** l'un des siens : avoir participé
    /// au fil ne suffit pas (revue E6 : changement de classe, fin de remplacement).
    pub async fn actor_can_access_fil(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        fil: &MsgFil,
    ) -> Result<bool, EntDbError> {
        let parsed = Role::parse(role);
        // M3 : un fil de boîte n'est lu, côté établissement, que par la participation (membres de la
        // boîte à la date, ou auteur d'un fil interne) : ni le droit « messagerie.eleve » sur l'élève, ni le
        // pont des rôles réservés, ni la direction (supervision motivée : M10). R-M1, R-M11.
        if parsed.is_some_and(|r| r.is_staff()) {
            if let Some(acces) = self
                .acces_personnel_fil_boite(etablissement_id, actor_user_id, fil.id)
                .await?
            {
                return Ok(acces);
            }
        }
        if !self
            .actor_can_access_msg_fil(etablissement_id, actor_user_id, role, fil.eleve_id)
            .await?
        {
            return Ok(false);
        }
        // D-014 (RP1-11) : un compte famille ne lit que les fils auxquels il participe.
        if matches!(parsed, Some(Role::Parent | Role::Eleve)) {
            return Ok(self
                .messages
                .fils_lisibles_famille(
                    etablissement_id,
                    actor_user_id,
                    parsed == Some(Role::Parent),
                    &[fil.id],
                )
                .await?
                .contains(&fil.id));
        }
        // M0a (D2), M0b (D21, D22) : le personnel ne lit pas tout fil de l'élève qu'il suit.
        let (reserve_ok, foyer_ok) = self
            .lit_fils_reserves(etablissement_id, actor_user_id, role)
            .await?;
        Ok(self
            .messages
            .fils_lisibles_personnel(
                etablissement_id,
                actor_user_id,
                reserve_ok,
                foyer_ok,
                &[fil.id],
            )
            .await?
            .contains(&fil.id))
    }

    /// Jugement de lecture **groupé** (F-6) : les identifiants de `fils` que `actor_can_access_fil` autoriserait, avec
    /// un nombre de requêtes qui ne dépend plus du nombre de fils (les droits de l'acteur sont calculés une fois ;
    /// la lecture des fils, des boîtes, des élèves protégés et de la participation est groupée). Même résultat que la
    /// boucle sur `actor_can_access_fil` (test d'équivalence).
    pub(crate) async fn actor_can_access_fils_lot(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        fils: &[MsgFil],
    ) -> Result<std::collections::HashSet<Uuid>, EntDbError> {
        use std::collections::{HashMap, HashSet};
        let mut ok: HashSet<Uuid> = HashSet::new();
        let Some(parsed) = Role::parse(role) else {
            return Ok(ok);
        };
        if fils.is_empty() {
            return Ok(ok);
        }
        let mut restants: Vec<&MsgFil> = fils.iter().collect();
        if parsed.is_staff() {
            // Fils de boîte : décidés par la seule participation.
            let ids: Vec<Uuid> = restants.iter().map(|f| f.id).collect();
            let boites = self
                .acces_personnel_fils_boite_lot(etablissement_id, actor_user_id, &ids)
                .await?;
            restants.retain(|f| match boites.get(&f.id) {
                Some(acces) => {
                    if *acces {
                        ok.insert(f.id);
                    }
                    false
                }
                None => true,
            });
        }
        if restants.is_empty() {
            return Ok(ok);
        }
        // Droit sur l'élève du fil (une fois par élève distinct pour la famille ; groupé pour le personnel).
        let eleves: Vec<Uuid> = {
            let mut v: Vec<Uuid> = restants.iter().map(|f| f.eleve_id).collect();
            v.sort();
            v.dedup();
            v
        };
        let mut eleve_ok: HashMap<Uuid, bool> = HashMap::new();
        if parsed.is_staff() {
            let profil = self
                .profil_champs(etablissement_id, actor_user_id, role)
                .await?;
            let caches = self
                .proteges_caches(etablissement_id, role, &profil, &eleves)
                .await?;
            let perimetre = self
                .eleves_autorises(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::MessagerieEleve,
                )
                .await?;
            for e in &eleves {
                let dans = perimetre.as_ref().is_none_or(|s| s.contains(e));
                eleve_ok.insert(*e, dans && !caches.contains(e));
            }
        } else {
            for e in &eleves {
                let r = self
                    .actor_can_access_msg_fil(etablissement_id, actor_user_id, role, *e)
                    .await?;
                eleve_ok.insert(*e, r);
            }
        }
        restants.retain(|f| eleve_ok.get(&f.eleve_id).copied().unwrap_or(false));
        if restants.is_empty() {
            return Ok(ok);
        }
        let ids: Vec<Uuid> = restants.iter().map(|f| f.id).collect();
        let lisibles = if matches!(parsed, Role::Parent | Role::Eleve) {
            self.messages
                .fils_lisibles_famille(
                    etablissement_id,
                    actor_user_id,
                    parsed == Role::Parent,
                    &ids,
                )
                .await?
        } else {
            let (reserve_ok, foyer_ok) = self
                .lit_fils_reserves(etablissement_id, actor_user_id, role)
                .await?;
            self.messages
                .fils_lisibles_personnel(
                    etablissement_id,
                    actor_user_id,
                    reserve_ok,
                    foyer_ok,
                    &ids,
                )
                .await?
        };
        ok.extend(lisibles);
        Ok(ok)
    }

    /// Ne garde que les fils lisibles par un compte famille (D-014, RP1-11).
    async fn filtrer_fils_famille(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        est_parent: bool,
        fils: Vec<MsgFil>,
    ) -> Result<Vec<MsgFil>, EntDbError> {
        let ids: Vec<Uuid> = fils.iter().map(|f| f.id).collect();
        let ok = self
            .messages
            .fils_lisibles_famille(etablissement_id, user_id, est_parent, &ids)
            .await?;
        Ok(fils.into_iter().filter(|f| ok.contains(&f.id)).collect())
    }

    /// Ouvre un fil (compatibilité) : retourne le premier fil créé. Pour un personnel qui écrit
    /// « aux responsables » d'un élève à plusieurs foyers, plusieurs fils sont créés (un par
    /// foyer, M0b D22) : voir [`Self::ouvrir_fils_for_actor`].
    pub async fn ouvrir_fil_for_actor(
        &self,
        role: &str,
        cmd: OuvrirFil,
    ) -> Result<(MsgFil, Message), EntDbError> {
        let mut fils = self
            .ouvrir_fils_for_actor(role, cmd, OptionsEnvoiMessage::default())
            .await?;
        let premier = fils.remove(0);
        Ok((premier.fil, premier.message))
    }

    /// Ouvre un ou plusieurs fils (M0b) :
    /// - parent : un fil privé entre lui et l'établissement (D-014) ;
    /// - élève : un fil privé à l'élève et au personnel qui y écrit, jamais un parent (M0a D3) ;
    /// - personnel, élève **mineur** : **un fil par foyer** de liens communicants (D22), chacun
    ///   lu des seuls responsables de ce foyer ; un responsable sans foyer a son fil privé ;
    /// - personnel, élève **majeur** : un fil adressé à l'élève, jamais à ses parents (D23).
    pub async fn ouvrir_fils_for_actor(
        &self,
        role: &str,
        cmd: OuvrirFil,
        options: OptionsEnvoiMessage,
    ) -> Result<Vec<FilOuvert>, EntDbError> {
        self.ouvrir_fils_a(role, cmd, options, None, Utc::now())
            .await
    }

    pub(crate) async fn ouvrir_fils_a(
        &self,
        role: &str,
        cmd: OuvrirFil,
        options: OptionsEnvoiMessage,
        modele_id: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<FilOuvert>, EntDbError> {
        let can = self
            .actor_can_access_msg_fil(cmd.etablissement_id, cmd.actor_user_id, role, cmd.eleve_id)
            .await?;
        // Parent peut aussi ouvrir un fil (écrit à l'école).
        if !can {
            return Err(EntDbError::Forbidden);
        }
        self.eleves
            .get(cmd.etablissement_id, cmd.eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // Validation (vide, longueurs) avant toute écriture.
        let (modele, _) = plan_ouvrir_fil(cmd.clone())?;
        drop(modele);
        self.refuser_si_restreint(cmd.etablissement_id, cmd.actor_user_id, None, false)
            .await?;
        let portees = self.portees_ouverture(role, &cmd).await?;
        let (remise, derogation) = self
            .remise_et_derogation(
                cmd.etablissement_id,
                cmd.actor_user_id,
                role,
                options.urgence_motif.as_deref(),
                maintenant,
                None,
            )
            .await?;
        let auteur_famille = matches!(Role::parse(role), Some(Role::Parent | Role::Eleve));
        let mut ouverts: Vec<FilOuvert> = Vec::with_capacity(portees.len());
        for portee in portees {
            let (mut fil, msg) = plan_ouvrir_fil(cmd.clone())?;
            fil.modele_id = modele_id;
            self.messages.insert_fil_portee(&fil, portee).await?;
            // R-M3 : un fil par foyer pour un même envoi ; les suivants sont les jumeaux du premier.
            if let Some(premier) = ouverts.first() {
                self.messages
                    .marquer_jumeau(fil.etablissement_id, fil.id, premier.fil.id)
                    .await?;
            }
            self.messages
                .insert_message_remise(
                    &msg,
                    remise,
                    derogation.as_ref().map(|(m, u)| (m.as_str(), *u)),
                )
                .await?;
            let mut payload = json!({ "message_id": msg.id });
            if let Some(m) = modele_id {
                payload["modele_id"] = json!(m);
            }
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: fil.etablissement_id,
                    type_name: types::MSG_FIL_OUVERT.to_string(),
                    aggregate: AggregateKind::MsgFil,
                    aggregate_id: fil.id,
                    eleve_id: Some(fil.eleve_id),
                    // M0a (D4) : jamais le sujet dans un événement immuable.
                    payload,
                    actor_user_id: Some(fil.created_by_user_id.to_string()),
                })
                .await?;
            self.publier_ouverture_fil(&fil, msg.id).await?;
            if let Some((motif_len, _)) = derogation.as_ref().map(|(m, u)| (m.len(), *u)) {
                // Dérogation tracée (le motif est dans la ligne du message, pas dans l'événement).
                self.events
                    .publish(MetierEventDraft {
                        etablissement_id: fil.etablissement_id,
                        type_name: types::MSG_DEROGATION_PLAGE.to_string(),
                        aggregate: AggregateKind::MsgFil,
                        aggregate_id: fil.id,
                        eleve_id: Some(fil.eleve_id),
                        payload: json!({ "message_id": msg.id, "motif_caracteres": motif_len }),
                        actor_user_id: Some(fil.created_by_user_id.to_string()),
                    })
                    .await?;
            }
            if auteur_famille {
                self.prevenir_personnels_famille(&fil, &msg, maintenant)
                    .await;
            } else {
                self.avertir_famille_message(
                    &fil,
                    msg.id,
                    "messagerie",
                    "Nouveau message — ouvrez le portail famille.",
                    remise,
                    fil.created_by_user_id,
                )
                .await;
            }
            ouverts.push(FilOuvert {
                fil,
                message: msg,
                remise_prevue_le: remise,
            });
        }
        Ok(ouverts)
    }

    /// Portées des fils à créer (M0b D22, D23) : voir [`Self::ouvrir_fils_for_actor`].
    pub(crate) async fn portees_ouverture(
        &self,
        role: &str,
        cmd: &OuvrirFil,
    ) -> Result<Vec<PorteeFil>, EntDbError> {
        // D-014 (RP1-11) : un fil ouvert par un responsable reste privé entre lui et
        // l'établissement. M0a (D3) : un fil ouvert par un élève est privé à l'élève (et au
        // personnel), jamais lu d'un parent.
        match Role::parse(role) {
            Some(Role::Parent) => return Ok(vec![PorteeFil::prive_parent(cmd.actor_user_id)]),
            Some(Role::Eleve) => return Ok(vec![PorteeFil::eleve(cmd.actor_user_id)]),
            _ => {}
        }
        let jour = self.aujourdhui_etablissement(cmd.etablissement_id).await?;
        if self
            .eleve_est_majeur(cmd.etablissement_id, cmd.eleve_id, jour)
            .await?
        {
            // D23 : adressé à l'élève majeur ; les parents n'y entrent que selon les droits
            // conservés du socle 4 (aucun droit de ce type n'existe encore : jamais).
            // M2 (§8.2) : le secrétariat n'écrit à un élève majeur que si l'établissement l'a permis.
            if Self::acteur_matrice(role, true) == Some(crate::msg_matrice::Acteur::Secretariat)
                && !self
                    .peut_ecrire_for_actor(
                        cmd.etablissement_id,
                        cmd.actor_user_id,
                        role,
                        crate::msg_matrice::Cible::Eleve,
                        cmd.eleve_id,
                        None,
                        true,
                    )
                    .await?
                    .est_permis()
            {
                return Err(EntDbError::Forbidden);
            }
            return Ok(vec![PorteeFil::eleve_majeur()]);
        }
        // M2 (R-M7) : l'établissement n'ouvre aucun fil vers une personne « à ne pas solliciter ».
        let groupes = self
            .messages
            .groupes_communicants(cmd.etablissement_id, cmd.eleve_id, true)
            .await?;
        if groupes.is_empty() {
            // Aucun responsable joignable : fil du personnel seul, lu de personne d'autre.
            return Ok(vec![PorteeFil::responsables()]);
        }
        let mut portees = Vec::new();
        for (foyer, users) in groupes {
            match foyer {
                Some(f) => portees.push(PorteeFil::responsables_du_foyer(f)),
                // Sans foyer, rien ne dit que deux liens se connaissent : un fil par responsable.
                None => portees.extend(users.into_iter().map(PorteeFil::prive_parent)),
            }
        }
        Ok(portees)
    }

    /// Instant de remise différée par la plage calme et dérogation éventuelle (M0b, D24).
    ///
    /// Seul le message d'un **personnel** est différé (vers une famille ou un élève) ; la
    /// famille qui écrit est enregistrée tout de suite. La direction (`messagerie.urgence_hors_plage`)
    /// remet immédiatement avec un motif, tracé dans la ligne du message.
    pub(crate) async fn remise_et_derogation(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        urgence_motif: Option<&str>,
        maintenant: DateTime<Utc>,
        programme_le: Option<DateTime<Utc>>,
    ) -> Result<(Option<DateTime<Utc>>, Option<(String, Uuid)>), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok((None, None));
        }
        let (remise, derogation) = self
            .remise_calme_et_derogation(
                etablissement_id,
                actor_user_id,
                role,
                urgence_motif,
                maintenant,
            )
            .await?;
        // M4 : la programmation ne raccourcit jamais la plage calme ; elle ne fait que retarder.
        let remise = match (remise, programme_le.filter(|p| *p > maintenant)) {
            (r, None) => r,
            (None, Some(p)) => Some(p),
            (Some(r), Some(p)) => Some(r.max(p)),
        };
        Ok((remise, derogation))
    }

    async fn remise_calme_et_derogation(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        urgence_motif: Option<&str>,
        maintenant: DateTime<Utc>,
    ) -> Result<(Option<DateTime<Utc>>, Option<(String, Uuid)>), EntDbError> {
        let (remise,): (Option<DateTime<Utc>>,) =
            sqlx::query_as("SELECT ent_msg_remise_calme($1, $2)")
                .bind(etablissement_id)
                .bind(maintenant)
                .fetch_one(&mut *TenantTx::begin(&self.pool, etablissement_id).await?)
                .await?;
        let Some(remise) = remise else {
            return Ok((None, None));
        };
        let motif = urgence_motif.map(str::trim).filter(|m| !m.is_empty());
        let Some(motif) = motif else {
            return Ok((Some(remise), None));
        };
        if !self
            .a_action_etablissement(
                etablissement_id,
                actor_user_id,
                role,
                Action::MessagerieUrgenceHorsPlage,
            )
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let motif: String = motif
            .chars()
            .filter(|c| !c.is_control())
            .take(300)
            .collect();
        Ok((None, Some((motif, actor_user_id))))
    }

    /// Avis au responsable (M0b D24, D14) : immédiat, ou différé à la fin de la plage calme par
    /// la chaîne S2-8 (retries, statut, relecture du droit à l'envoi). Jamais bloquant ; les
    /// erreurs sont journalisées.
    pub(crate) async fn avertir_famille_message(
        &self,
        fil: &MsgFil,
        message_id: Uuid,
        kind: &str,
        corps: &str,
        remise: Option<DateTime<Utc>>,
        auteur: Uuid,
    ) {
        // R-M52 : silence pendant une intrusion ou un confinement.
        if self
            .messagerie_en_crise(fil.etablissement_id)
            .await
            .unwrap_or(false)
        {
            return;
        }
        let r = match remise {
            None => self
                .notify_parents_push_fil(
                    fil,
                    kind,
                    TITRE_PUSH_MESSAGE,
                    corps,
                    "msg_message",
                    message_id,
                    Some(auteur),
                )
                .await
                .map(|_| ()),
            Some(quand) => self
                .planifier_avis_differe(fil, message_id, corps, quand, auteur)
                .await
                .map(|_| ()),
        };
        if let Err(e) = r {
            tracing::error!(canal = "messagerie", fil = %fil.id, error = %e, "avis de message non émis");
        }
    }

    /// E-mail de secours des messages restés non lus après le délai réglé (tâche planifiée). Décidé à l'échéance sur
    /// l'état réel du fil : un message annulé, retiré, pas encore remis ou déjà lu n'envoie rien. Texte neutre, un
    /// seul par fil, personne et série de non lus ; préférences et heures calmes du destinataire respectées.
    pub async fn msg_courriels_secours(
        &self,
        etablissement_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let Some(delai) = self.msg_delai_courriel(etablissement_id).await? else {
            return Ok(0);
        };
        let echeance = maintenant - chrono::Duration::minutes(delai);
        let mut crees = 0usize;
        for c in self
            .messages
            .candidats_courriel_secours(etablissement_id, echeance)
            .await?
        {
            // Une famille a écrit : les personnels du fil ; sinon : les responsables de l'élève.
            let destinataires = if c.auteur_famille {
                match self
                    .personnels_a_prevenir_fil_boite(etablissement_id, c.fil_id, c.auteur_user_id)
                    .await?
                {
                    Some(membres) => membres,
                    None => {
                        self.messages
                            .personnels_a_prevenir(
                                etablissement_id,
                                c.fil_id,
                                c.auteur_user_id,
                                &["admin", "direction", "administratif", "cpe"],
                            )
                            .await?
                    }
                }
            } else {
                self.responsables_a_prevenir(
                    etablissement_id,
                    c.fil_id,
                    c.eleve_id,
                    c.cree_par_user_id,
                    c.auteur_user_id,
                )
                .await?
            };
            for u in destinataires {
                let Some(lu) = self
                    .messages
                    .courriel_secours_utile(etablissement_id, c.fil_id, u)
                    .await?
                else {
                    continue;
                };
                let mut tx = TenantTx::begin(&self.pool, etablissement_id).await?;
                crees += crate::notifications::planifier_envois(
                    &mut tx,
                    &crate::notifications::EnvoiAPlanifier {
                        etablissement_id,
                        user_id: u,
                        kind: "messagerie_courriel",
                        titre: TITRE_PUSH_MESSAGE,
                        corps: "Un nouveau message vous attend dans la messagerie ScolIA.",
                        eleve_id: Some(c.eleve_id),
                        notification_id: None,
                        source_type: "systeme",
                        source_id: c.fil_id,
                        cle_dedup: format!("msgcourriel:{}:{lu}", c.fil_id),
                        droit_requis: (!c.auteur_famille).then_some("lien"),
                        regroupable: false,
                        canaux_voulus: &["email"],
                    },
                    maintenant,
                )
                .await?;
                tx.commit().await?;
            }
        }
        Ok(crees)
    }

    /// Tâche planifiée : les e-mails de secours de tous les établissements.
    pub async fn msg_courriels_secours_tache(&self) -> Result<usize, EntDbError> {
        let mut n = 0;
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            &self.pool,
            crate::tenant_tx::ContexteSysteme::JobPlanifie("messagerie_courriel_secours"),
            "SELECT DISTINCT etablissement_id FROM ent_membership",
        )
        .await?;
        for (etab,) in etabs {
            match self.msg_courriels_secours(etab, Utc::now()).await {
                Ok(x) => n += x,
                Err(e) => {
                    tracing::warn!(etablissement = %etab, error = %e, "e-mails de secours en échec")
                }
            }
        }
        Ok(n)
    }

    /// Comptes famille à prévenir d'un message de l'établissement dans ce fil (hors auteur).
    pub(crate) async fn responsables_a_prevenir(
        &self,
        etablissement_id: Uuid,
        fil_id: Uuid,
        eleve_id: Uuid,
        cree_par: Uuid,
        auteur: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let seulement = self
            .messages
            .destinataires_famille_fil(etablissement_id, fil_id)
            .await?;
        let sollicitables_seulement = !seulement
            .as_ref()
            .is_some_and(|s| s.len() == 1 && s[0] == cree_par);
        let liens = self
            .foyers
            .list_liens_eleve_actifs(etablissement_id, eleve_id, sollicitables_seulement)
            .await?;
        let mut users: Vec<Uuid> = liens
            .iter()
            .map(|l| l.user_id)
            .filter(|u| *u != auteur && seulement.as_ref().is_none_or(|s| s.contains(u)))
            .collect();
        users.sort();
        users.dedup();
        Ok(users)
    }

    /// Planifie, dans la file S2-8, l'avis push d'un message différé : un envoi par responsable
    /// destinataire, à `quand`, dédoublonné par message.
    async fn planifier_avis_differe(
        &self,
        fil: &MsgFil,
        message_id: Uuid,
        corps: &str,
        quand: DateTime<Utc>,
        auteur: Uuid,
    ) -> Result<usize, EntDbError> {
        let users = self
            .responsables_a_prevenir(
                fil.etablissement_id,
                fil.id,
                fil.eleve_id,
                fil.created_by_user_id,
                auteur,
            )
            .await?;
        let mut crees = 0usize;
        for u in users {
            let mut txw = TenantTx::begin(&self.pool, fil.etablissement_id).await?;
            // N11 : push coupé ou heures calmes de la personne respectés ; l'instant demandé reste le plus tôt.
            crees += crate::notifications::planifier_envois(
                &mut txw,
                &crate::notifications::EnvoiAPlanifier {
                    etablissement_id: fil.etablissement_id,
                    user_id: u,
                    kind: "messagerie",
                    titre: TITRE_PUSH_MESSAGE,
                    corps,
                    eleve_id: Some(fil.eleve_id),
                    notification_id: None,
                    source_type: "systeme",
                    source_id: message_id,
                    cle_dedup: format!("msg-avis:{message_id}"),
                    droit_requis: Some("lien"),
                    regroupable: false,
                    canaux_voulus: &["push"],
                },
                quand,
            )
            .await?;
            txw.commit().await?;
        }
        Ok(crees)
    }

    /// Prévient les personnels qu'une famille a écrit (M0b, D13) : dans l'ENT, et selon leurs
    /// préférences par la chaîne S2-8 (texte neutre, jamais le sujet ni le contenu). Jamais
    /// bloquant ; les erreurs sont journalisées.
    pub(crate) async fn prevenir_personnels_famille(
        &self,
        fil: &MsgFil,
        msg: &Message,
        maintenant: DateTime<Utc>,
    ) {
        if self
            .messagerie_en_crise(fil.etablissement_id)
            .await
            .unwrap_or(false)
        {
            return;
        }
        let r: Result<(), EntDbError> = async {
            // M3 : un fil de boîte prévient les membres de la boîte et personne d'autre (ni le pont des
            // rôles réservés, ni la direction) ; rien d'autre n'est dit de l'enfant ni de la boîte.
            let destinataires = match self
                .personnels_a_prevenir_fil_boite(fil.etablissement_id, fil.id, msg.auteur_user_id)
                .await?
            {
                Some(membres) => membres,
                None => {
                    self.messages
                        .personnels_a_prevenir(
                            fil.etablissement_id,
                            fil.id,
                            msg.auteur_user_id,
                            &["admin", "direction", "administratif", "cpe"],
                        )
                        .await?
                }
            };
            let mut c = TenantTx::begin(&self.pool, fil.etablissement_id).await?;
            for u in destinataires {
                crate::notifications::notifier_personne(
                    &mut c,
                    crate::notifications::EnvoiAPlanifier {
                        etablissement_id: fil.etablissement_id,
                        user_id: u,
                        kind: "messagerie_famille",
                        titre: "Nouveau message d'une famille",
                        corps: "Un message de famille attend une réponse dans la messagerie.",
                        eleve_id: Some(fil.eleve_id),
                        notification_id: None,
                        source_type: "systeme",
                        source_id: msg.id,
                        cle_dedup: format!("msgfam:{}", msg.id),
                        droit_requis: None,
                        regroupable: true,
                        canaux_voulus: &["push"],
                    },
                    msg.id,
                    maintenant,
                )
                .await?;
            }
            c.commit().await?;
            Ok(())
        }
        .await;
        if let Err(e) = r {
            tracing::error!(canal = "messagerie", fil = %fil.id, error = %e, "avis aux personnels non émis");
        }
    }

    /// `peut_lire_fil` (R-M2) : point d'entrée unique du contrôle de lecture d'un fil (voir
    /// [`Self::actor_can_access_fil`]). Toute route qui touche un fil, un message, une pièce ou un
    /// accusé passe par là ; la garde `garde_messagerie_lecture` interdit toute lecture SQL qui
    /// l'éviterait.
    pub async fn peut_lire_fil(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        fil: &MsgFil,
    ) -> Result<bool, EntDbError> {
        self.actor_can_access_fil(etablissement_id, actor_user_id, role, fil)
            .await
    }

    /// `peut_ecrire_fil` (R-M2) : lecture permise, fil ouvert, participation qui autorise l'écriture.
    pub async fn peut_ecrire_fil(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        fil: &MsgFil,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .peut_lire_fil(etablissement_id, actor_user_id, role, fil)
            .await?
            && self
                .messages
                .peut_ecrire_fil(etablissement_id, actor_user_id, fil.id)
                .await?)
    }

    /// Événements `messagerie.*` de l'ouverture d'un fil (R-M14) : jamais de sujet, de corps ni de
    /// nom, que des identifiants, la nature, la sensibilité et le nombre de participants par côté.
    async fn publier_ouverture_fil(
        &self,
        fil: &MsgFil,
        message_id: Uuid,
    ) -> Result<(), EntDbError> {
        let (famille, personnel, eleve) = self
            .messages
            .compter_participants(fil.etablissement_id, fil.id)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: fil.etablissement_id,
                type_name: types::MESSAGERIE_FIL_OUVERT.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: fil.id,
                eleve_id: Some(fil.eleve_id),
                payload: json!({
                    "message_id": message_id,
                    "eleves": [fil.eleve_id],
                    "participants": { "famille": famille, "etablissement": personnel, "eleve": eleve },
                }),
                actor_user_id: Some(fil.created_by_user_id.to_string()),
            })
            .await?;
        Ok(())
    }

    /// Événements `messagerie.message_envoye` et, si l'auteur vient d'entrer dans le fil,
    /// `messagerie.participant_ajoute` (raison codée `a_ecrit`).
    async fn publier_message_envoye(
        &self,
        fil: &MsgFil,
        msg: &Message,
        participant_ajoute: bool,
        role: &str,
    ) -> Result<(), EntDbError> {
        let eleve_evt = self.eleve_pour_evenement(fil).await?;
        let cote = match Role::parse(role) {
            Some(Role::Parent) => "famille",
            Some(Role::Eleve) => "eleve",
            _ => "etablissement",
        };
        self.events
            .publish(MetierEventDraft {
                etablissement_id: msg.etablissement_id,
                type_name: types::MESSAGERIE_MESSAGE_ENVOYE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: msg.fil_id,
                eleve_id: eleve_evt,
                payload: json!({ "message_id": msg.id, "cote_auteur": cote }),
                actor_user_id: Some(msg.auteur_user_id.to_string()),
            })
            .await?;
        if participant_ajoute {
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: msg.etablissement_id,
                    type_name: types::MESSAGERIE_PARTICIPANT_AJOUTE.to_string(),
                    aggregate: AggregateKind::MsgFil,
                    aggregate_id: msg.fil_id,
                    eleve_id: eleve_evt,
                    payload: json!({ "compte": msg.auteur_user_id, "raison": "a_ecrit" }),
                    actor_user_id: Some(msg.auteur_user_id.to_string()),
                })
                .await?;
        }
        Ok(())
    }

    pub async fn repondre_fil_for_actor(
        &self,
        role: &str,
        cmd: RepondreFil,
    ) -> Result<Message, EntDbError> {
        Ok(self
            .repondre_fil_avec_options(role, cmd, OptionsEnvoiMessage::default())
            .await?
            .message)
    }

    /// Répond dans un fil (M0b) : une réponse **désarchive** le fil (D11) ; un message du
    /// personnel écrit pendant la plage calme est remis à sa fin (D24) ; le message d'une famille
    /// prévient les personnels (D13).
    pub async fn repondre_fil_avec_options(
        &self,
        role: &str,
        cmd: RepondreFil,
        options: OptionsEnvoiMessage,
    ) -> Result<MessageEnvoye, EntDbError> {
        self.repondre_fil_a(role, cmd, options, Utc::now()).await
    }

    pub(crate) async fn repondre_fil_a(
        &self,
        role: &str,
        cmd: RepondreFil,
        options: OptionsEnvoiMessage,
        maintenant: DateTime<Utc>,
    ) -> Result<MessageEnvoye, EntDbError> {
        self.repondre_fil_programme_a(role, cmd, options, maintenant, None)
            .await
    }

    /// Réponse avec une programmation éventuelle (M4) : la remise est le plus tardif de la programmation et
    /// de la fin de la plage calme (la programmation ne contourne jamais la plage).
    pub(crate) async fn repondre_fil_programme_a(
        &self,
        role: &str,
        cmd: RepondreFil,
        options: OptionsEnvoiMessage,
        maintenant: DateTime<Utc>,
        programme_le: Option<DateTime<Utc>>,
    ) -> Result<MessageEnvoye, EntDbError> {
        let fil = self
            .messages
            .get_fil(cmd.etablissement_id, cmd.fil_id)
            .await?
            .ok_or(DomainError::MsgFilIntrouvable)?;
        let eleve_evt = self.eleve_pour_evenement(&fil).await?;
        let can = self
            .actor_can_access_fil(cmd.etablissement_id, cmd.actor_user_id, role, &fil)
            .await?;
        if !can {
            return Err(EntDbError::Forbidden);
        }
        // M1 (R-M2) : `peut_ecrire_fil` — fil ouvert et participation qui permet d'écrire.
        if !self
            .messages
            .peut_ecrire_fil(cmd.etablissement_id, cmd.actor_user_id, fil.id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.refuser_si_restreint(cmd.etablissement_id, cmd.actor_user_id, Some(fil.id), false)
            .await?;
        let (msg, at) = plan_repondre_fil(&fil, cmd)?;
        let (remise, derogation) = self
            .remise_et_derogation(
                msg.etablissement_id,
                msg.auteur_user_id,
                role,
                options.urgence_motif.as_deref(),
                maintenant,
                programme_le,
            )
            .await?;
        let participant_ajoute = self
            .messages
            .insert_message_remise(
                &msg,
                remise,
                derogation.as_ref().map(|(m, u)| (m.as_str(), *u)),
            )
            .await?;
        self.messages
            .touch_fil_last(msg.etablissement_id, msg.fil_id, at)
            .await?;
        self.publier_message_envoye(&fil, &msg, participant_ajoute, role)
            .await?;
        if fil.archive {
            // D11 : la réponse d'un parent ne disparaît plus dans l'archive du personnel.
            self.messages
                .set_fil_archive(msg.etablissement_id, fil.id, false, None)
                .await?;
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: msg.etablissement_id,
                    type_name: types::MSG_FIL_ARCHIVE.to_string(),
                    aggregate: AggregateKind::MsgFil,
                    aggregate_id: fil.id,
                    eleve_id: eleve_evt,
                    payload: json!({ "archive": false, "cause": "reponse" }),
                    actor_user_id: Some(msg.auteur_user_id.to_string()),
                })
                .await?;
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id: msg.etablissement_id,
                type_name: types::MSG_ENVOYE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: msg.fil_id,
                eleve_id: eleve_evt,
                payload: json!({
                    "message_id": msg.id,
                    "auteur_user_id": msg.auteur_user_id,
                }),
                actor_user_id: Some(msg.auteur_user_id.to_string()),
            })
            .await?;
        if let Some((motif, _)) = derogation.as_ref() {
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: msg.etablissement_id,
                    type_name: types::MSG_DEROGATION_PLAGE.to_string(),
                    aggregate: AggregateKind::MsgFil,
                    aggregate_id: msg.fil_id,
                    eleve_id: eleve_evt,
                    payload: json!({ "message_id": msg.id, "motif_caracteres": motif.len() }),
                    actor_user_id: Some(msg.auteur_user_id.to_string()),
                })
                .await?;
        }
        if matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            // M3 : la réponse d'une famille rouvre le traitement d'une boîte (« nouveau »).
            self.rouvrir_traitement_apres_reponse(msg.etablissement_id, fil.id)
                .await;
            self.prevenir_personnels_famille(&fil, &msg, maintenant)
                .await;
        } else {
            // Push famille si le personnel répond (pas si le parent se répond à lui-même).
            self.avertir_famille_message(
                &fil,
                msg.id,
                "messagerie_reponse",
                "Nouvelle réponse — ouvrez la messagerie.",
                remise,
                msg.auteur_user_id,
            )
            .await;
        }
        Ok(MessageEnvoye {
            message: msg,
            remise_prevue_le: remise,
        })
    }

    /// Rouvre un fil archivé (D11) : route de désarchivage du personnel.
    pub async fn desarchiver_fil_for_actor(
        &self,
        role: &str,
        cmd: ArchiverFil,
    ) -> Result<MsgFil, EntDbError> {
        self.exiger_messagerie_staff(cmd.etablissement_id, cmd.actor_user_id, role)
            .await?;
        let fil = self
            .messages
            .get_fil(cmd.etablissement_id, cmd.fil_id)
            .await?
            .ok_or(DomainError::MsgFilIntrouvable)?;
        if !self
            .actor_can_access_fil(cmd.etablissement_id, cmd.actor_user_id, role, &fil)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if fil.archive {
            self.messages
                .set_fil_archive(cmd.etablissement_id, fil.id, false, None)
                .await?;
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: cmd.etablissement_id,
                    type_name: types::MSG_FIL_ARCHIVE.to_string(),
                    aggregate: AggregateKind::MsgFil,
                    aggregate_id: fil.id,
                    eleve_id: Some(fil.eleve_id),
                    payload: json!({ "archive": false, "cause": "desarchivage" }),
                    actor_user_id: Some(cmd.actor_user_id.to_string()),
                })
                .await?;
        }
        Ok(MsgFil {
            archive: false,
            ..fil
        })
    }

    /// Annule un message différé par la plage calme, avant sa remise (R-M48) : son auteur seul.
    pub async fn annuler_message_differe_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        message_id: Uuid,
    ) -> Result<(), EntDbError> {
        let msg = self
            .messages
            .get_message(etablissement_id, message_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // Règle 3 : un différé d'autrui est un 404, identique à un identifiant inconnu, avant tout jugement d'auteur.
        if self
            .messages
            .message_differe_d_autrui(etablissement_id, message_id, actor_user_id)
            .await?
        {
            return Err(DomainError::NotFound.into());
        }
        let fil = self
            .messages
            .get_fil(etablissement_id, msg.fil_id)
            .await?
            .ok_or(DomainError::MsgFilIntrouvable)?;
        // F6 : même ordre que `message_de_l_auteur` : d'abord la lisibilité du fil (un message d'un fil que l'acteur ne
        // lit pas est un 404, comme un identifiant inconnu), ensuite seulement l'auteur.
        if !self
            .actor_can_access_fil(etablissement_id, actor_user_id, role, &fil)
            .await?
        {
            return Err(DomainError::NotFound.into());
        }
        if msg.auteur_user_id != actor_user_id {
            return Err(EntDbError::Forbidden);
        }
        let cles = match self
            .messages
            .annuler_message_differe(etablissement_id, message_id, actor_user_id)
            .await?
        {
            crate::msg_repo::AnnulationDiffere::Annule(cles) => cles,
            // E1 : refus explicite et exploitable (409), jamais une erreur technique opaque.
            crate::msg_repo::AnnulationDiffere::DejaRemis => {
                return Err(EntDbError::ConflitDossier("message déjà remis : retire-le"));
            }
            crate::msg_repo::AnnulationDiffere::Refusee => {
                return Err(EntDbError::ConflitDossier(
                    "annulation refusée : le message n'a pas été annulé et sera remis normalement",
                ));
            }
        };
        // Les pièces d'un message jamais remis n'ont plus d'objet à garder : on détruit l'original et le fichier servi.
        self.detruire_objets_messagerie(etablissement_id, &cles)
            .await;
        // L'avis différé (planifié ou déjà pris) a été annulé dans la transaction de l'annulation (M-1).
        Ok(())
    }

    pub async fn list_fils_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        include_archives: bool,
        dossier: Option<&str>,
    ) -> Result<Vec<MsgFil>, EntDbError> {
        Ok(self
            .list_fils_page_for_actor(
                etablissement_id,
                actor_user_id,
                role,
                ParamsListeFils {
                    eleve_id,
                    include_archives,
                    dossier: dossier.map(str::to_string),
                    ..ParamsListeFils::default()
                },
            )
            .await?
            .fils)
    }

    /// Une page de la liste des fils (M0b, D12) : boîte du personnel paginée par curseur, avec
    /// recherche sur le sujet côté serveur. Les comptes famille et élève reçoivent leurs fils
    /// sans pagination (quelques fils par élève).
    pub async fn list_fils_page_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        params: ParamsListeFils,
    ) -> Result<PageFils, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Err(EntDbError::Forbidden);
        };
        let ParamsListeFils {
            eleve_id,
            include_archives,
            dossier,
            recherche,
            apres,
            limite,
        } = params;
        // D9 : le droit effectif « messagerie.eleve » (D-017), pas le rôle de base. Socle 1 (B2) :
        // un professeur ne voit que les fils de ses élèves (revue E6), jamais toute la boîte.
        if parsed.is_staff() {
            if !self
                .a_action_quelconque(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::MessagerieEleve,
                )
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            let perimetre: Option<Vec<Uuid>> = self
                .eleves_autorises(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::MessagerieEleve,
                )
                .await?
                .map(|s| s.into_iter().collect());
            if let (Some(suivis), Some(eid)) = (&perimetre, eleve_id) {
                if !suivis.contains(&eid) {
                    return Ok(PageFils::default());
                }
            }
            let (reserve_ok, foyer_ok) = self
                .lit_fils_reserves(etablissement_id, actor_user_id, role)
                .await?;
            let limite = limite.unwrap_or(50).clamp(1, 200);
            let apres = match apres.as_deref() {
                None => None,
                Some(c) => Some(
                    crate::msg_repo::CurseurFils::decoder(c)
                        .ok_or(EntDbError::SaisieInvalide("curseur de page invalide"))?,
                ),
            };
            let mut fils = self
                .messages
                .page_fils_personnel(
                    etablissement_id,
                    actor_user_id,
                    reserve_ok,
                    foyer_ok,
                    &crate::msg_repo::FiltreFils {
                        eleve_id,
                        eleves: perimetre.as_deref(),
                        avec_archives: include_archives,
                        dossier: dossier.as_deref(),
                        recherche: recherche.as_deref(),
                        apres,
                        limite,
                    },
                )
                .await?;
            let suivant = if fils.len() as i64 > limite {
                fils.truncate(limite as usize);
                fils.last()
                    .map(|f| crate::msg_repo::CurseurFils::de_fil(f).encoder())
            } else {
                None
            };
            return Ok(PageFils { fils, suivant });
        }
        if parsed == Role::Parent {
            let lies = self
                .foyers
                .eleves_de("ent_eleve_lien_messagerie", etablissement_id, actor_user_id)
                .await?;
            if let Some(eid) = eleve_id {
                if !lies.contains(&eid) {
                    return Err(EntDbError::Forbidden);
                }
                let fils = self.messages.list_fils_eleve(etablissement_id, eid).await?;
                return Ok(PageFils {
                    fils: self
                        .filtrer_fils_famille(etablissement_id, actor_user_id, true, fils)
                        .await?,
                    suivant: None,
                });
            }
            let fils = self
                .messages
                .list_fils_eleves(etablissement_id, &lies)
                .await?;
            return Ok(PageFils {
                fils: self
                    .filtrer_fils_famille(etablissement_id, actor_user_id, true, fils)
                    .await?,
                suivant: None,
            });
        }
        if parsed == Role::Eleve {
            let linked = self
                .eleve_comptes
                .eleve_id_for_user(etablissement_id, actor_user_id)
                .await?
                .ok_or(EntDbError::Forbidden)?;
            if let Some(eid) = eleve_id {
                if eid != linked {
                    return Err(EntDbError::Forbidden);
                }
            }
            let fils = self
                .messages
                .list_fils_eleve(etablissement_id, linked)
                .await?;
            return Ok(PageFils {
                fils: self
                    .filtrer_fils_famille(etablissement_id, actor_user_id, false, fils)
                    .await?,
                suivant: None,
            });
        }
        Err(EntDbError::Forbidden)
    }

    /// File « messages des familles non traités » (MSG-329, M0b-1) : les fils où la famille a
    /// écrit en dernier, du plus ancien au plus récent. Réservée à qui lit les fils réservés
    /// (`messagerie.fils_reserves.lire`), dans son périmètre `messagerie.eleve`.
    pub async fn list_fils_non_traites_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        limite: i64,
    ) -> Result<Vec<crate::msg_repo::FilNonTraite>, EntDbError> {
        let reserve_ok = self
            .a_action_etablissement(
                etablissement_id,
                actor_user_id,
                role,
                Action::MessagerieFilsReserves,
            )
            .await?;
        if !reserve_ok
            || !self
                .a_action_quelconque(
                    etablissement_id,
                    actor_user_id,
                    role,
                    Action::MessagerieEleve,
                )
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let perimetre: Option<Vec<Uuid>> = self
            .eleves_autorises(
                etablissement_id,
                actor_user_id,
                role,
                Action::MessagerieEleve,
            )
            .await?
            .map(|s| s.into_iter().collect());
        let mut file = self
            .messages
            .fils_non_traites(etablissement_id, perimetre.as_deref(), limite)
            .await?;
        // La file ne montre à la direction que les fils qu'elle peut lire (les siens).
        let (pont, foyer_ok) = self
            .lit_fils_reserves(etablissement_id, actor_user_id, role)
            .await?;
        if pont.is_none() {
            let ids: Vec<Uuid> = file.iter().map(|f| f.fil.id).collect();
            let lisibles = self
                .messages
                .fils_lisibles_personnel(etablissement_id, actor_user_id, pont, foyer_ok, &ids)
                .await?;
            file.retain(|f| lisibles.contains(&f.fil.id));
        }
        Ok(file)
    }

    /// Messages sur lesquels `lecteur` peut poser un accusé de lecture (M0b, D15) : ceux écrits
    /// par l'**autre côté** (famille ↔ personnel), et, pour un personnel, seulement s'il
    /// participe au fil (auteur ou ayant écrit). Une lecture de supervision, par un autre membre
    /// de l'équipe ou par l'auteur du message ne pose rien.
    async fn messages_a_accuser(
        &self,
        fil: &MsgFil,
        msgs: &[Message],
        etablissement_id: Uuid,
        lecteur: Uuid,
        role: &str,
    ) -> Result<Vec<Message>, EntDbError> {
        let lecteur_famille = matches!(Role::parse(role), Some(Role::Parent | Role::Eleve));
        if !lecteur_famille {
            let participe = fil.created_by_user_id == lecteur
                || msgs.iter().any(|m| m.auteur_user_id == lecteur);
            if !participe {
                return Ok(Vec::new());
            }
        }
        let auteurs: Vec<Uuid> = msgs.iter().map(|m| m.auteur_user_id).collect();
        let roles = self.messages.roles_de(etablissement_id, &auteurs).await?;
        Ok(msgs
            .iter()
            .filter(|m| {
                let auteur_famille = roles
                    .get(&m.auteur_user_id)
                    .is_some_and(|r| matches!(Role::parse(r), Some(Role::Parent | Role::Eleve)));
                auteur_famille != lecteur_famille
            })
            .cloned()
            .collect())
    }

    pub async fn list_messages_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<(MsgFil, Vec<MessageLue>), EntDbError> {
        let fil = self
            .messages
            .get_fil(etablissement_id, fil_id)
            .await?
            .ok_or(DomainError::MsgFilIntrouvable)?;
        let can = self
            .actor_can_access_fil(etablissement_id, actor_user_id, role, &fil)
            .await?;
        if !can {
            // M2 (404 uniforme) : un tiers ne distingue pas un fil existant d'un fil absent.
            return Err(DomainError::MsgFilIntrouvable.into());
        }
        let msgs = self
            .messages
            .list_messages(etablissement_id, fil_id, actor_user_id)
            .await?;
        // M0b (D15) : l'accusé n'est posé que par le côté destinataire. Un directeur, un
        // supérieur ou un collègue qui ouvre le fil ne fait pas croire à la famille que le
        // professeur l'a lu.
        let a_accuser = self
            .messages_a_accuser(&fil, &msgs, etablissement_id, actor_user_id, role)
            .await?;
        let nouveaux = plan_accuser_lecture(
            &fil,
            &a_accuser,
            &AccuserLecture {
                etablissement_id,
                fil_id,
                actor_user_id,
            },
        )?;
        let inserted = self.messages.upsert_accuses(&nouveaux).await?;
        // M6 (R-M19) : « lu jusqu'à » par participant. Seule une participation active le pose ; une supervision ou un
        // compte hors participation ne pose rien. Au mieux : la lecture du fil ne dépend jamais de cet avis.
        if let Err(e) = self
            .poser_lu_jusqua(etablissement_id, actor_user_id, fil_id, &msgs, None)
            .await
        {
            tracing::error!(canal = "messagerie", fil = %fil_id, error = %e, "« lu jusqu'à » non posé");
        }
        if inserted > 0 {
            // R-M22 : ni lecteur dans la charge utile ; fil C3 : ni élève ni acteur (M1).
            let c3 = self.fil_est_c3(etablissement_id, fil_id).await?;
            self.events
                .publish(MetierEventDraft {
                    etablissement_id,
                    type_name: types::MSG_ACCUSE.to_string(),
                    aggregate: AggregateKind::MsgFil,
                    aggregate_id: fil_id,
                    eleve_id: if c3 { None } else { Some(fil.eleve_id) },
                    payload: json!({ "nb_nouveaux": inserted }),
                    actor_user_id: if c3 {
                        None
                    } else {
                        Some(actor_user_id.to_string())
                    },
                })
                .await?;
        }
        let accuses = self
            .messages
            .list_accuses_fil(etablissement_id, fil_id)
            .await?;
        let pieces = self
            .messages
            .list_pieces_meta_fil(etablissement_id, fil_id)
            .await?;
        let lues = enrichir_messages_lues(&msgs, &accuses, &pieces, actor_user_id);
        Ok((fil, lues))
    }

    /// Dépose une pièce jointe (M5) : validation de forme, original **scellé** dans le magasin d'objets, état
    /// `en_quarantaine` (jamais servie avant l'analyse). Voir [`Self::attacher_piece_nature_for_actor`].
    pub async fn attacher_piece_for_actor(
        &self,
        role: &str,
        cmd: AttacherPiece,
    ) -> Result<MsgPieceMeta, EntDbError> {
        self.attacher_piece_nature_for_actor(role, cmd, None).await
    }

    /// Comme [`Self::attacher_piece_for_actor`], avec la **nature documentaire** que l'appelant déclare pour le fichier
    /// (CM-60) : un personnel qui déclare une nature du coffre (bulletin, certificat, compte rendu…) est refusé, il
    /// joint une **carte document** du socle 7 (R-M33) dont les droits sont relus à la lecture.
    pub async fn attacher_piece_nature_for_actor(
        &self,
        role: &str,
        cmd: AttacherPiece,
        nature_declaree: Option<&str>,
    ) -> Result<MsgPieceMeta, EntDbError> {
        let msg = self
            .messages
            .get_message(cmd.etablissement_id, cmd.message_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // Un message différé d'autrui n'existe pas encore : 404 comme un identifiant inconnu (aucune fuite
        // d'existence ; seul l'auteur le voit).
        if self
            .messages
            .message_differe_d_autrui(cmd.etablissement_id, cmd.message_id, cmd.actor_user_id)
            .await?
        {
            return Err(DomainError::NotFound.into());
        }
        let fil = self
            .messages
            .get_fil(cmd.etablissement_id, msg.fil_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let can = self
            .actor_can_access_fil(cmd.etablissement_id, cmd.actor_user_id, role, &fil)
            .await?;
        if !can {
            // M5 : 404 uniforme, comme pour un message inexistant (aucun indice sur le fil d'un autre).
            return Err(DomainError::NotFound.into());
        }
        if nature_declaree.is_some_and(|n| !n.trim().is_empty())
            && crate::msg_m5::est_personnel(role)
        {
            return Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "un document du coffre se joint par carte document, jamais par fichier",
            ));
        }
        // M2 (§8.3) : l'établissement peut fermer les pièces jointes des familles et des élèves.
        if matches!(Role::parse(role), Some(Role::Parent | Role::Eleve))
            && !self
                .reglages_matrice(cmd.etablissement_id)
                .await?
                .pieces_familles
        {
            return Err(EntDbError::Forbidden);
        }
        // D16 (M5) : 20 Mio par pièce (stockage objet), borné aussi par `ENT_UPLOAD_MAX_MESSAGE` et par le `CHECK`.
        if cmd.contenu.len() > MSG_PIECE_MAX_OCTETS {
            return Err(EntDbError::Fichier(ErreurFichier::TropGros {
                max: MSG_PIECE_MAX_OCTETS,
            }));
        }
        if self
            .messages
            .count_pieces_message(cmd.etablissement_id, cmd.message_id)
            .await?
            >= MSG_PIECES_MAX_PAR_MESSAGE
        {
            return Err(EntDbError::SaisieInvalide(
                "5 pièces jointes au plus par message",
            ));
        }
        // D2 : signature binaire + liste blanche + nom assaini (exécutables, archives, macros, SVG actif : refusés).
        let mut cmd = cmd;
        let valide = self
            .uploads
            .valider(
                UsageFichier::PieceMessage,
                &cmd.nom,
                Some(&cmd.mime_type),
                &cmd.contenu,
            )
            .map_err(EntDbError::Fichier)?;
        cmd.nom = valide.nom;
        cmd.mime_type = valide.mime.to_string();
        let mut piece = plan_attacher_piece(&msg, cmd)?;
        // L'original va dans le magasin d'objets (clé opaque, empreinte vérifiée), jamais en BYTEA : un échec de
        // stockage remonte et aucune ligne n'est créée. La ligne naît `en_quarantaine` (R-M31).
        let key = ObjectStore::key_for(
            piece.etablissement_id,
            "messages",
            piece.id,
            valide.extension,
        );
        let info = self
            .stocker_objet(
                piece.etablissement_id,
                &key,
                Some(valide.mime),
                &piece.contenu,
            )
            .await?;
        piece.storage_key = Some(key);
        piece.sha256 = Some(info.sha256);
        piece.contenu = Vec::new();
        match self
            .messages
            .insert_piece(&piece, MSG_PIECES_MAX_PAR_MESSAGE)
            .await
        {
            Ok(crate::msg_repo::InsertionPiece::Inseree) => {}
            refus => {
                // Rien n'est gardé : l'objet déjà écrit est détruit (pas d'orphelin).
                if let Some(k) = piece.storage_key.clone() {
                    self.detruire_objets_messagerie(piece.etablissement_id, &[k])
                        .await;
                }
                return Err(match refus? {
                    crate::msg_repo::InsertionPiece::Plein => {
                        EntDbError::SaisieInvalide("5 pièces jointes au plus par message")
                    }
                    crate::msg_repo::InsertionPiece::MessageRetire => EntDbError::Refus(
                        RefusMetier::Conflit,
                        "message retiré : aucune pièce ne peut y être jointe",
                    ),
                    _ => EntDbError::Refus(
                        RefusMetier::Conflit,
                        "message différé : aucune pièce ne peut y être jointe avant sa remise",
                    ),
                });
            }
        }
        let c3 = self
            .fil_est_c3(piece.etablissement_id, piece.fil_id)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: piece.etablissement_id,
                type_name: types::MSG_PIECE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: piece.fil_id,
                eleve_id: if c3 { None } else { Some(fil.eleve_id) },
                // M5 (R-M14) : ni le nom du fichier ni son contenu dans un événement immuable.
                payload: json!({
                    "piece_id": piece.id,
                    "message_id": piece.message_id,
                    "taille_octets": piece.taille_octets,
                }),
                actor_user_id: Some(piece.created_by_user_id.to_string()),
            })
            .await?;
        Ok(MsgPieceMeta::from(&piece))
    }

    // ───────────── Liens courts d'accès aux fichiers (URL pré-signées) ─────────────
    //
    // Chaque émission passe par EXACTEMENT le même contrôle d'accès que le
    // téléchargement correspondant (fonctions partagées ci-dessus) ; le client ne
    // fournit jamais de clé de stockage.

    pub(crate) fn emettre_lien(
        &self,
        key: &str,
        user_id: Uuid,
        etablissement_id: Uuid,
        disposition: Disposition,
        filename: &str,
        mime: &str,
    ) -> Result<LienFichier, EntDbError> {
        let link = self
            .presigner
            .issue(
                &LinkSpec {
                    key: key.to_string(),
                    user_id,
                    etablissement_id,
                    disposition,
                    filename: filename.to_string(),
                    mime: mime.to_string(),
                },
                ent_object::presign::now_unix(),
            )
            .map_err(|e| match e {
                PresignError::Disabled => EntDbError::LiensIndisponibles,
                // Clé hors établissement / hostile : traitée comme fichier absent.
                _ => EntDbError::FichierAbsent,
            })?;
        Ok(LienFichier {
            url: link.url,
            expires_at: link.expires_at,
        })
    }

    /// Lien **servi par l'application** (jamais une URL SigV4 directe, même en mode S3), de **60 s au plus** quelle que
    /// soit `ENT_OBJECT_LINK_TTL_SECS` : pièces de messagerie (M8).
    pub(crate) fn emettre_lien_application_borne(
        &self,
        key: &str,
        user_id: Uuid,
        etablissement_id: Uuid,
        disposition: Disposition,
        filename: &str,
        mime: &str,
        ttl_max_secs: u64,
    ) -> Result<LienFichier, EntDbError> {
        let link = self
            .presigner
            .issue_application(
                &LinkSpec {
                    key: key.to_string(),
                    user_id,
                    etablissement_id,
                    disposition,
                    filename: filename.to_string(),
                    mime: mime.to_string(),
                },
                ent_object::presign::now_unix(),
                ttl_max_secs,
            )
            .map_err(|e| match e {
                PresignError::Disabled => EntDbError::LiensIndisponibles,
                _ => EntDbError::FichierAbsent,
            })?;
        Ok(LienFichier {
            url: link.url,
            expires_at: link.expires_at,
        })
    }

    /// Copie dans le magasin d'objets un contenu stocké en base (pièces de messagerie,
    /// pièces PAI historiques) pour pouvoir le servir par lien court. Idempotent.
    async fn refleter_dans_magasin(
        &self,
        etablissement_id: Uuid,
        key: &str,
        mime: &str,
        bytes: &[u8],
    ) -> Result<(), EntDbError> {
        self.stocker_objet_si_absent(etablissement_id, key, Some(mime), bytes)
            .await
    }

    /// Lien court vers le fichier d'un document (mêmes droits que le téléchargement).
    pub async fn lien_document_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        document_id: Uuid,
    ) -> Result<LienFichier, EntDbError> {
        if !self.presigner.is_enabled() {
            return Err(EntDbError::LiensIndisponibles);
        }
        let doc = self
            .document_lisible_for_actor(etablissement_id, actor_user_id, role, document_id)
            .await?;
        let key = doc
            .storage_key
            .as_deref()
            .filter(|k| document_storage_key_is_owned(&doc, k))
            .ok_or(EntDbError::FichierAbsent)?;
        if !self.objet_existe(key).await? {
            return Err(EntDbError::FichierAbsent);
        }
        let (nom, mime) = nom_fichier_document(&doc);
        self.v15_noter_ouverture_document(etablissement_id, actor_user_id, doc.id)
            .await?;
        // Bulletin dont ce lecteur ne doit pas lire la rubrique « accompagnements » : le lien vise une copie sans elle,
        // détruite par le passage quotidien (`passages_quotidiens::COPIES_DOCUMENTS`).
        let sans_rubrique = self
            .bulletin_du_document_sans_accompagnements(etablissement_id, role, doc.id)
            .await?;
        let copie = match &sans_rubrique {
            Some(octets) => {
                let copie = ent_object::ObjectStore::key_for(
                    etablissement_id,
                    "documents-copies",
                    Uuid::new_v4(),
                    "pdf",
                );
                self.refleter_dans_magasin(etablissement_id, &copie, &mime, octets)
                    .await?;
                Some(copie)
            }
            None => None,
        };
        let key = copie.as_deref().unwrap_or(key);
        let lien = self.emettre_lien(
            key,
            actor_user_id,
            etablissement_id,
            Disposition::Inline,
            &nom,
            &mime,
        )?;
        self.tracer_acces_sensible(
            etablissement_id,
            actor_user_id,
            role,
            Some(doc.eleve_id),
            "telechargement",
            "lien_document",
            &format!("Lien court vers le document {document_id}"),
        )
        .await?;
        Ok(lien)
    }

    /// Lien court vers la photo d'un élève (mêmes droits que `GET /eleves/{id}/photo`).
    /// `None` : pas de photo.
    pub async fn lien_photo_eleve_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<LienFichier>, EntDbError> {
        if !self.presigner.is_enabled() {
            return Err(EntDbError::LiensIndisponibles);
        }
        let Some(key) = self
            .photo_cle_for_actor(etablissement_id, actor_user_id, role, eleve_id)
            .await?
        else {
            return Ok(None);
        };
        if !self.objet_existe(&key).await? {
            return Ok(None);
        }
        // La route de téléchargement sert toujours « image/jpeg ».
        Ok(Some(self.emettre_lien(
            &key,
            actor_user_id,
            etablissement_id,
            Disposition::Inline,
            "photo.jpg",
            "image/jpeg",
        )?))
    }

    /// Lien court vers une pièce du PAI (mêmes droits que le téléchargement ; trace d'accès).
    pub async fn lien_pai_piece_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        piece_id: Uuid,
    ) -> Result<LienFichier, EntDbError> {
        if !self.presigner.is_enabled() {
            return Err(EntDbError::LiensIndisponibles);
        }
        let piece = self
            .pai_piece_autorisee_sans_trace(etablissement_id, actor_user_id, role, piece_id)
            .await?;
        let key = match piece.storage_key.as_deref() {
            Some(k) if pai_storage_key_is_owned(&piece, k) => k.to_string(),
            // Pièce historique stockée en base : recopiée sous une clé conforme.
            _ if !piece.contenu.is_empty() => {
                let k = cle_reprise(piece.etablissement_id, "pai", piece.id, &piece.nom);
                self.refleter_dans_magasin(
                    piece.etablissement_id,
                    &k,
                    &piece.mime_type,
                    &piece.contenu,
                )
                .await?;
                k
            }
            _ => return Err(EntDbError::FichierAbsent),
        };
        if !self.objet_existe(&key).await? {
            return Err(EntDbError::FichierAbsent);
        }
        let lien = self.emettre_lien(
            &key,
            actor_user_id,
            etablissement_id,
            Disposition::Attachment,
            &piece.nom,
            &piece.mime_type,
        )?;
        self.tracer_acces_sante(
            etablissement_id,
            actor_user_id,
            role,
            Some(piece.eleve_id),
            "pai_piece",
        )
        .await?;
        Ok(lien)
    }

    pub async fn creer_msg_modele_for_actor(
        &self,
        role: &str,
        cmd: CreerMsgModele,
    ) -> Result<MsgModele, EntDbError> {
        self.exiger_messagerie_staff(cmd.etablissement_id, cmd.actor_user_id, role)
            .await?;
        let modele = plan_creer_msg_modele(cmd)?;
        self.messages.insert_modele(&modele).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: modele.etablissement_id,
                type_name: types::MSG_MODELE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: modele.id,
                eleve_id: None,
                payload: json!({
                    "titre": modele.titre,
                    "sujet": modele.sujet,
                }),
                actor_user_id: Some(modele.created_by_user_id.to_string()),
            })
            .await?;
        Ok(modele)
    }

    pub async fn list_msg_modeles_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        actifs_seulement: bool,
    ) -> Result<Vec<MsgModele>, EntDbError> {
        self.exiger_messagerie_staff(etablissement_id, actor_user_id, role)
            .await?;
        Ok(self
            .messages
            .list_modeles(etablissement_id, actifs_seulement)
            .await?)
    }

    /// Ouvre un fil depuis un modèle staff — placeholders `{prenom|nom|classe}`.
    pub async fn ouvrir_fil_depuis_modele_for_actor(
        &self,
        role: &str,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        modele_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<(MsgFil, Message), EntDbError> {
        self.exiger_messagerie_staff(etablissement_id, actor_user_id, role)
            .await?;
        if !self
            .actor_can_access_msg_fil(etablissement_id, actor_user_id, role, eleve_id)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let modele = self
            .messages
            .get_modele(etablissement_id, modele_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if !modele.actif {
            return Err(DomainError::MsgModeleInvalide.into());
        }
        let eleve = self
            .eleves
            .get(etablissement_id, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let (sujet, corps) = appliquer_modele(
            &modele,
            &ContexteModele {
                prenom: eleve.prenom.clone(),
                nom: eleve.nom.clone(),
                classe: eleve.classe.clone().unwrap_or_default(),
            },
        );
        // M0b (D17, D22) : même chemin que l'ouverture ordinaire (un fil par foyer, plage calme,
        // avis aux responsables) ; le modèle est conservé sur chaque fil.
        let mut ouverts = self
            .ouvrir_fils_a(
                role,
                OuvrirFil {
                    etablissement_id,
                    eleve_id,
                    sujet,
                    premier_message: corps,
                    actor_user_id,
                },
                OptionsEnvoiMessage::default(),
                Some(modele.id),
                Utc::now(),
            )
            .await?;
        let premier = ouverts.remove(0);
        Ok((premier.fil, premier.message))
    }

    pub async fn archiver_fil_for_actor(
        &self,
        role: &str,
        cmd: ArchiverFil,
    ) -> Result<MsgFil, EntDbError> {
        self.exiger_messagerie_staff(cmd.etablissement_id, cmd.actor_user_id, role)
            .await?;
        let fil = self
            .messages
            .get_fil(cmd.etablissement_id, cmd.fil_id)
            .await?
            .ok_or(DomainError::MsgFilIntrouvable)?;
        if !self
            .actor_can_access_fil(cmd.etablissement_id, cmd.actor_user_id, role, &fil)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let archived = plan_archiver_fil(&fil, &cmd)?;
        if !fil.archive {
            self.messages
                .set_fil_archive(
                    archived.etablissement_id,
                    archived.id,
                    true,
                    Some(Utc::now()),
                )
                .await?;
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: archived.etablissement_id,
                    type_name: types::MSG_FIL_ARCHIVE.to_string(),
                    aggregate: AggregateKind::MsgFil,
                    aggregate_id: archived.id,
                    eleve_id: Some(archived.eleve_id),
                    payload: json!({ "archive": true }),
                    actor_user_id: Some(cmd.actor_user_id.to_string()),
                })
                .await?;
        }
        Ok(archived)
    }

    pub async fn classer_fil_for_actor(
        &self,
        role: &str,
        cmd: ClasserFil,
    ) -> Result<MsgFil, EntDbError> {
        self.exiger_messagerie_staff(cmd.etablissement_id, cmd.actor_user_id, role)
            .await?;
        let fil = self
            .messages
            .get_fil(cmd.etablissement_id, cmd.fil_id)
            .await?
            .ok_or(DomainError::MsgFilIntrouvable)?;
        if !self
            .actor_can_access_fil(cmd.etablissement_id, cmd.actor_user_id, role, &fil)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let actor = cmd.actor_user_id;
        let classed = plan_classer_fil(&fil, &cmd)?;
        self.messages
            .set_fil_boite(
                classed.etablissement_id,
                classed.id,
                classed.priorite,
                classed.dossier.as_deref(),
            )
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: classed.etablissement_id,
                type_name: types::MSG_FIL_CLASSER.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: classed.id,
                eleve_id: Some(classed.eleve_id),
                payload: json!({
                    "priorite": classed.priorite.as_str(),
                    "dossier": classed.dossier,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(classed)
    }

    pub fn role_can_manage_facturation(role: &str) -> bool {
        Self::peut_etablissement(role, Action::FacturationGerer)
    }

    /// Consulter la facturation : `facturation.lire`, ou `facturation.gerer` qui l'inclut.
    pub fn role_can_lire_facturation(role: &str) -> bool {
        Self::peut_etablissement(role, Action::FacturationLire)
    }

    /// Foyers d'un parent pour la **facturation** : seuls les foyers dont il est
    /// **payeur** (`ent_eleve_lien.est_payeur`). Un responsable sans charge de
    /// paiement (parent séparé non payeur, tiers lié) ne voit ni les factures,
    /// ni l'historique bancaire, ni les mandats SEPA, et ne peut ni créer ni
    /// révoquer de mandat (RS3-01 : le chemin historique `/facturation/*` ne
    /// filtrait pas `est_payeur`, contrairement au chemin `/finances/*`).
    pub(crate) async fn foyer_ids_parent(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.foyers_finances(etablissement_id, parent_user_id, false)
            .await
    }

    /// Foyers dont le compte connecté **voit** les factures : ceux qu'il paie, et celui du payeur de son foyer quand la direction
    /// lui a accordé le partage des données financières (migration 6456). Lecture seulement.
    pub(crate) async fn foyer_ids_finances(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.foyers_finances(etablissement_id, parent_user_id, true)
            .await
    }

    async fn foyers_finances(
        &self,
        etablissement_id: Uuid,
        parent_user_id: Uuid,
        avec_partage: bool,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut ids = self
            .foyers
            .foyers_finances(etablissement_id, parent_user_id, avec_partage)
            .await?;
        // F2 (FD-15) : un élève majeur payeur retrouve le compte de sa fiche « personne ».
        {
            let mut tx = TenantTx::begin(self.pool(), etablissement_id)
                .await
                .map_err(|e| EntDbError::Domain(crate::pg_err::map_sqlx("service", e)))?;
            ids.extend(
                crate::facturation_comptes::foyers_eleve_majeur_payeur(
                    &mut tx,
                    etablissement_id,
                    parent_user_id,
                )
                .await?,
            );
        }
        ids.sort();
        ids.dedup();
        Ok(ids)
    }

    pub async fn actor_can_access_facture(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        facture: &Facture,
    ) -> Result<bool, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Ok(false);
        };
        if Self::role_can_lire_facturation(role) {
            return Ok(true);
        }
        if matches!(parsed, Role::Parent | Role::Eleve) {
            // Parents (et élève majeur payeur, FD-15) ne voient que les factures émises / soldées de leurs foyers.
            if facture.statut == FactureStatut::Brouillon {
                return Ok(false);
            }
            let lisibles = self
                .factures_lisibles_famille(
                    etablissement_id,
                    actor_user_id,
                    &[(facture.id, facture.foyer_id)],
                )
                .await?;
            return Ok(lisibles.contains(&facture.id));
        }
        Ok(false)
    }

    pub async fn creer_facture_for_actor(
        &self,
        role: &str,
        cmd: CreerFacture,
    ) -> Result<(Facture, Vec<FactureLigne>), EntDbError> {
        self.fin_exiger(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        if !self
            .facturation
            .foyer_exists(cmd.etablissement_id, cmd.foyer_id)
            .await?
        {
            return Err(DomainError::NotFound.into());
        }
        let cmd_actor = cmd.actor_user_id;
        let (facture, lignes) = plan_creer_facture(cmd)?;
        // Une ligne ne peut viser qu'un élève de l'établissement (C6, D-013).
        for l in &lignes {
            if let Some(eid) = l.eleve_id {
                self.eleves
                    .get(facture.etablissement_id, eid)
                    .await?
                    .ok_or(DomainError::NotFound)?;
            }
        }
        let acte = Acte::new(
            facture.etablissement_id,
            Some(cmd_actor),
            role,
            Chemin::Historique,
            "facture.creer",
            "facture",
        )
        .objet(facture.id)
        .foyer(facture.foyer_id)
        .montant(facture.total_centimes)
        .detail("brouillon créé (chemin historique)");
        self.facturation
            .insert_facture(&facture, &lignes, &acte)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: facture.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_FACTURE_CREEE).to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: facture.id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_FACTURE_CREEE,
                    json!({
                        "foyer_id": facture.foyer_id,
                        "numero": facture.numero,
                        "total_centimes": facture.total_centimes,
                        "lignes": lignes.len(),
                    }),
                ),
                actor_user_id: facture.created_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        Ok((facture, lignes))
    }

    pub async fn emettre_facture_for_actor(
        &self,
        etablissement_id: Uuid,
        facture_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Facture, EntDbError> {
        self.fin_exiger(
            etablissement_id,
            actor_user_id,
            role,
            Action::FacturationEmettre,
        )
        .await?;
        let current = self
            .facturation
            .get_facture(etablissement_id, facture_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let mut emise = plan_emettre_facture(&current)?;
        // F0 (FD-05, R-F3) : le numéro définitif est attribué ici, par le serveur,
        // dans la série continue de l'établissement.
        let acte = Acte::new(
            emise.etablissement_id,
            Some(actor_user_id),
            role,
            Chemin::Historique,
            "facture.emettre",
            "facture",
        )
        .objet(emise.id)
        .foyer(emise.foyer_id)
        .montant(emise.total_centimes);
        emise.numero = self.facturation.update_facture_emise(&emise, &acte).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: emise.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_FACTURE_EMISE).to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: emise.id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_FACTURE_EMISE,
                    json!({
                        "foyer_id": emise.foyer_id,
                        "numero": emise.numero,
                        "total_centimes": emise.total_centimes,
                    }),
                ),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;

        // Répercussion famille : une facture émise est notifiée aux responsables.
        if let Some(eleve_id) = self
            .facturation
            .first_eleve_id_foyer(emise.etablissement_id, emise.foyer_id)
            .await?
        {
            let _ = self
                .notify_payeurs_foyer_mail(
                    emise.etablissement_id,
                    emise.foyer_id,
                    eleve_id,
                    "facture",
                    &format!("Facture {}", emise.numero),
                    &format!(
                        "Votre facture {} d'un montant de {} est disponible dans le portail famille (rubrique Facturation).",
                        emise.numero,
                        domain_eleve::euros_centimes(emise.total_centimes)
                    ),
                    "facture",
                    emise.id,
                    Some(actor_user_id),
                    Vec::new(),
                )
                .await;
        }
        Ok(emise)
    }

    pub async fn list_factures_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Vec<Facture>, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Err(EntDbError::Forbidden);
        };
        if Self::role_can_lire_facturation(role) {
            return Ok(self
                .facturation
                .list_factures_etab(etablissement_id, 80)
                .await?);
        }
        if matches!(parsed, Role::Parent | Role::Eleve) {
            let foyers = self
                .foyer_ids_finances(etablissement_id, actor_user_id)
                .await?;
            if parsed == Role::Eleve && foyers.is_empty() {
                // Un élève qui n'est pas payeur n'a aucune route financière (R-F8, FD-15).
                return Err(EntDbError::Forbidden);
            }
            let factures = self
                .facturation
                .list_factures_foyers(etablissement_id, &foyers, true)
                .await?;
            let pieces: Vec<(Uuid, Uuid)> = factures.iter().map(|f| (f.id, f.foyer_id)).collect();
            let lisibles = self
                .factures_lisibles_famille(etablissement_id, actor_user_id, &pieces)
                .await?;
            return Ok(factures
                .into_iter()
                .filter(|f| lisibles.contains(&f.id))
                .collect());
        }
        Err(EntDbError::Forbidden)
    }

    pub async fn list_factures_famille_enriched(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Vec<(Facture, i64, i64)>, EntDbError> {
        let list = self
            .list_factures_for_actor(etablissement_id, actor_user_id, role)
            .await?;
        let mut out = Vec::with_capacity(list.len());
        for f in list {
            let encaisse = self
                .facturation
                .sum_encaissements(etablissement_id, f.id)
                .await?;
            // F0 (FD-26) : le reste à payer compte les avoirs imputés (la famille ne voit
            // pas « à payer » une somme déjà couverte par un avoir).
            let avoirs = self.facturation.sum_avoirs(etablissement_id, f.id).await?;
            let reste = reste_a_payer(f.total_centimes, encaisse.saturating_add(avoirs));
            out.push((f, encaisse, reste));
        }
        Ok(out)
    }

    pub async fn get_facture_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        facture_id: Uuid,
    ) -> Result<
        (
            Facture,
            Vec<FactureLigne>,
            Vec<Encaissement>,
            i64,
            Vec<EcheanceVue>,
            Vec<Quittance>,
            Vec<PrelevementSepa>,
        ),
        EntDbError,
    > {
        let facture = self
            .facturation
            .get_facture(etablissement_id, facture_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let can = self
            .actor_can_access_facture(etablissement_id, actor_user_id, role, &facture)
            .await?;
        if !can {
            return Err(EntDbError::Forbidden);
        }
        let lignes = self
            .facturation
            .list_lignes(etablissement_id, facture_id)
            .await?;
        let encaissements = self
            .facturation
            .list_encaissements(etablissement_id, facture_id)
            .await?;
        let encaisse = self
            .facturation
            .sum_encaissements(etablissement_id, facture_id)
            .await?;
        let echeances = self
            .facturation
            .list_echeances(etablissement_id, facture_id)
            .await?;
        let echeances_vues = couvrir_echeances(&echeances, encaisse, today_utc());
        let quittances = self
            .facturation
            .list_quittances_facture(etablissement_id, facture_id)
            .await?;
        let prelevements = self
            .facturation
            .list_sepa_prelevements_facture(etablissement_id, facture_id)
            .await?;
        Ok((
            facture,
            lignes,
            encaissements,
            encaisse,
            echeances_vues,
            quittances,
            prelevements,
        ))
    }

    pub async fn list_quittances_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Vec<Quittance>, EntDbError> {
        let Some(parsed) = Role::parse(role) else {
            return Err(EntDbError::Forbidden);
        };
        if Self::role_can_lire_facturation(role) {
            // Staff : via détail facture ; listing global = tous foyers non exposé ici.
            return Err(EntDbError::Forbidden);
        }
        if matches!(parsed, Role::Parent | Role::Eleve) {
            let foyers = self
                .foyer_ids_finances(etablissement_id, actor_user_id)
                .await?;
            if parsed == Role::Eleve && foyers.is_empty() {
                // Un élève qui n'est pas payeur n'a aucune route financière (R-F8, FD-15).
                return Err(EntDbError::Forbidden);
            }
            let quittances = self
                .facturation
                .list_quittances_foyers(etablissement_id, &foyers)
                .await?;
            let pieces: Vec<(Uuid, Uuid)> = quittances
                .iter()
                .map(|q| (q.facture_id, q.foyer_id))
                .collect();
            let lisibles = self
                .factures_lisibles_famille(etablissement_id, actor_user_id, &pieces)
                .await?;
            return Ok(quittances
                .into_iter()
                .filter(|q| lisibles.contains(&q.facture_id))
                .collect());
        }
        Err(EntDbError::Forbidden)
    }

    pub async fn get_quittance_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        quittance_id: Uuid,
    ) -> Result<Quittance, EntDbError> {
        let q = self
            .facturation
            .get_quittance(etablissement_id, quittance_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let facture = self
            .facturation
            .get_facture(etablissement_id, q.facture_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let can = self
            .actor_can_access_facture(etablissement_id, actor_user_id, role, &facture)
            .await?;
        if !can {
            return Err(EntDbError::Forbidden);
        }
        Ok(q)
    }

    pub async fn poser_echeancier_for_actor(
        &self,
        role: &str,
        actor_user_id: Uuid,
        cmd: PoserEcheancier,
    ) -> Result<Vec<Echeance>, EntDbError> {
        self.fin_exiger(
            cmd.etablissement_id,
            actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        let facture = self
            .facturation
            .get_facture(cmd.etablissement_id, cmd.facture_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let existing = self
            .facturation
            .count_echeances(cmd.etablissement_id, cmd.facture_id)
            .await?;
        if existing > 0 {
            return Err(DomainError::EcheancierDejaPose.into());
        }
        let mut echeances = plan_poser_echeancier(&facture, cmd)?;
        let lignes = self
            .facturation
            .list_lignes(facture.etablissement_id, facture.id)
            .await?;
        let bourse = total_deductions_lignes(&lignes);
        ventiler_bourse_sur_echeances(&mut echeances, bourse)?;
        let acte = Acte::new(
            facture.etablissement_id,
            Some(actor_user_id),
            role,
            Chemin::Historique,
            "echeancier.poser",
            "facture",
        )
        .objet(facture.id)
        .foyer(facture.foyer_id)
        .detail(&format!("{} échéances (libre)", echeances.len()));
        self.facturation.insert_echeances(&echeances, &acte).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: facture.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_ECHEANCIER_POSE)
                    .to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: facture.id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_ECHEANCIER_POSE,
                    json!({
                        "numero": facture.numero,
                        "nb": echeances.len(),
                        "total_centimes": facture.total_centimes,
                        "bourse_ventilee_centimes": bourse,
                    }),
                ),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(echeances)
    }

    pub async fn poser_echeancier_parts_for_actor(
        &self,
        etablissement_id: Uuid,
        facture_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        dates: Vec<NaiveDate>,
    ) -> Result<Vec<Echeance>, EntDbError> {
        self.fin_exiger(
            etablissement_id,
            actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        let facture = self
            .facturation
            .get_facture(etablissement_id, facture_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let existing = self
            .facturation
            .count_echeances(etablissement_id, facture_id)
            .await?;
        if existing > 0 {
            return Err(DomainError::EcheancierDejaPose.into());
        }
        let mut echeances = plan_echeancier_parts_egales(&facture, dates)?;
        let lignes = self
            .facturation
            .list_lignes(etablissement_id, facture_id)
            .await?;
        let bourse = total_deductions_lignes(&lignes);
        ventiler_bourse_sur_echeances(&mut echeances, bourse)?;
        let acte = Acte::new(
            etablissement_id,
            Some(actor_user_id),
            role,
            Chemin::Historique,
            "echeancier.poser",
            "facture",
        )
        .objet(facture.id)
        .foyer(facture.foyer_id)
        .detail(&format!("{} échéances (parts égales)", echeances.len()));
        self.facturation.insert_echeances(&echeances, &acte).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: facture.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_ECHEANCIER_POSE)
                    .to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: facture.id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_ECHEANCIER_POSE,
                    json!({
                        "numero": facture.numero,
                        "nb": echeances.len(),
                        "mode": "parts_egales",
                        "bourse_ventilee_centimes": bourse,
                    }),
                ),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(echeances)
    }

    pub async fn encaisser_facture_for_actor(
        &self,
        role: &str,
        cmd: EncaisserFacture,
    ) -> Result<(Encaissement, Facture, Quittance), EntDbError> {
        self.fin_exiger(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        // F0 (FD-04/06/07) : un seul chemin d'encaissement, atomique et verrouillé
        // (foyer + facture), qui compte l'encaissé réel et les avoirs, pas les
        // prélèvements ouverts ; encaissement, imputation et quittance ensemble.
        let acte = Acte::new(
            cmd.etablissement_id,
            Some(cmd.actor_user_id),
            role,
            Chemin::Historique,
            "facture.encaisser",
            "encaissement",
        )
        .objet(cmd.facture_id)
        .montant(cmd.montant_centimes);
        let (enc, facture, quittance, deja) =
            self.facturation.encaisser_atomique(cmd, &acte).await?;
        self.effets_encaissement(&enc, &facture, &quittance, deja)
            .await?;
        Ok((enc, facture, quittance))
    }

    /// Événements, notification et quittance PDF d'un encaissement déjà validé
    /// (appelé après la transaction d'écriture).
    async fn effets_encaissement(
        &self,
        enc: &Encaissement,
        facture: &Facture,
        quittance: &Quittance,
        deja: i64,
    ) -> Result<(), EntDbError> {
        self.events
            .publish(MetierEventDraft {
                etablissement_id: enc.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_ENCAISSEMENT).to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: enc.facture_id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_ENCAISSEMENT,
                    json!({
                        "encaissement_id": enc.id,
                        "montant_centimes": enc.montant_centimes,
                        "moyen": enc.moyen.as_str(),
                        "deja_plus_ce": deja.saturating_add(enc.montant_centimes),
                        "reste": reste_a_payer(
                            facture.total_centimes,
                            deja.saturating_add(enc.montant_centimes)
                        ),
                        "quittance_id": quittance.id,
                        "quittance_numero": quittance.numero,
                    }),
                ),
                actor_user_id: enc.created_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: quittance.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_QUITTANCE_EMISE)
                    .to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: quittance.facture_id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_QUITTANCE_EMISE,
                    json!({
                        "quittance_id": quittance.id,
                        "numero": quittance.numero,
                        "montant_centimes": quittance.montant_centimes,
                        "encaissement_id": quittance.encaissement_id,
                    }),
                ),
                actor_user_id: quittance.created_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        if facture.statut == FactureStatut::Soldee {
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: facture.etablissement_id,
                    type_name: ent_events::canonique_facturation(types::FAC_FACTURE_SOLDEE)
                        .to_string(),
                    aggregate: AggregateKind::Facture,
                    aggregate_id: facture.id,
                    eleve_id: None,
                    payload: crate::facturation_service::payload_neutre_pour(
                        types::FAC_FACTURE_SOLDEE,
                        json!({
                            "numero": facture.numero,
                            "total_centimes": facture.total_centimes,
                        }),
                    ),
                    actor_user_id: enc.created_by_user_id.map(|u| u.to_string()),
                })
                .await?;
        }
        // Répercussion famille : le paiement est confirmé aux responsables, avec
        // la quittance PDF en pièce jointe.
        if let Some(eleve_id) = self
            .facturation
            .first_eleve_id_foyer(facture.etablissement_id, facture.foyer_id)
            .await?
        {
            let habillage = self.habillage_finances(facture.etablissement_id).await?;
            let pdf = domain_eleve::render_quittance_pdf(&habillage, quittance, &facture.numero);
            let _ = self
                .notify_payeurs_foyer_mail(
                    facture.etablissement_id,
                    facture.foyer_id,
                    eleve_id,
                    "quittance",
                    &format!(
                        "Quittance {} — facture {}",
                        quittance.numero, facture.numero
                    ),
                    &format!(
                        "Nous avons reçu votre paiement de {} (facture {}). Quittance ci-jointe.",
                        domain_eleve::euros_centimes(quittance.montant_centimes),
                        facture.numero
                    ),
                    "quittance",
                    quittance.id,
                    enc.created_by_user_id,
                    vec![MailAttachment {
                        filename: format!("quittance-{}.pdf", quittance.numero),
                        mime: "application/pdf".into(),
                        bytes: pdf,
                    }],
                )
                .await;
        }
        Ok(())
    }

    /// Export journal recettes OGEC (CSV `;`, UTF-8 BOM) — rôles compta uniquement.
    pub async fn export_ogec_for_actor(
        &self,
        role: &str,
        cmd: ExporterOgec,
    ) -> Result<Vec<u8>, EntDbError> {
        let actor = cmd
            .actor_user_id
            .as_deref()
            .and_then(|a| Uuid::parse_str(a).ok())
            .ok_or(EntDbError::Forbidden)?;
        self.fin_exiger(
            cmd.etablissement_id,
            actor,
            role,
            Action::FacturationExporter,
        )
        .await?;
        plan_exporter_ogec(&cmd)?;
        let lignes = self
            .facturation
            .list_encaissements_periode(cmd.etablissement_id, cmd.debut, cmd.fin)
            .await?;
        Ok(render_ogec_csv(&lignes))
    }

    pub async fn creer_mandat_sepa_for_actor(
        &self,
        role: &str,
        actor_user_id: Uuid,
        cmd: CreerMandatSepa,
    ) -> Result<MandatSepa, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if self
            .a_action_etablissement(
                cmd.etablissement_id,
                actor_user_id,
                role,
                Action::FacturationGerer,
            )
            .await?
        {
            // personnel de facturation
        } else if matches!(parsed, Role::Parent | Role::Eleve) {
            let foyers = self
                .foyer_ids_parent(cmd.etablissement_id, actor_user_id)
                .await?;
            if !foyers.contains(&cmd.foyer_id) {
                return Err(EntDbError::Forbidden);
            }
        } else {
            return Err(EntDbError::Forbidden);
        }
        if !self
            .facturation
            .foyer_exists(cmd.etablissement_id, cmd.foyer_id)
            .await?
        {
            return Err(DomainError::NotFound.into());
        }
        if self
            .facturation
            .get_sepa_mandat_actif_foyer(cmd.etablissement_id, cmd.foyer_id)
            .await?
            .is_some()
        {
            return Err(DomainError::SepaMandatInvalide.into());
        }
        // F0 (RS3-08, R-P5) : la RUM est attribuée par le serveur, jamais choisie par le client.
        let mut cmd = cmd;
        cmd.rum = domain_eleve::generer_rum();
        let mandat = plan_creer_mandat_sepa(cmd)?;
        let acte = Acte::new(
            mandat.etablissement_id,
            Some(actor_user_id),
            role,
            Chemin::Historique,
            "mandat.creer",
            "mandat",
        )
        .objet(mandat.id)
        .foyer(mandat.foyer_id)
        .detail("mandat créé (coordonnées bancaires non journalisées)");
        self.facturation.insert_sepa_mandat(&mandat, &acte).await?;
        let histo = IbanHisto {
            id: Uuid::new_v4(),
            etablissement_id: mandat.etablissement_id,
            foyer_id: mandat.foyer_id,
            iban: mandat.iban.clone(),
            bic: mandat.bic.clone(),
            titulaire: mandat.titulaire.clone(),
            mandat_id: Some(mandat.id),
            created_by_user_id: mandat.created_by_user_id,
            created_at: Utc::now(),
        };
        self.iban_histo.insert(&histo).await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: mandat.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_SEPA_MANDAT).to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: mandat.id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_SEPA_MANDAT,
                    json!({
                        "foyer_id": mandat.foyer_id,
                        "rum": mandat.rum,
                        "statut": mandat.statut.as_str(),
                    }),
                ),
                actor_user_id: mandat.created_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: histo.etablissement_id,
                type_name: types::FACTURATION_IBAN_HISTORISE.to_string(),
                aggregate: AggregateKind::IbanHisto,
                aggregate_id: histo.id,
                eleve_id: None,
                payload: json!({
                    "foyer_id": histo.foyer_id,
                    // D3 : le journal d'événements ne porte jamais l'IBAN complet.
                    "iban": domain_eleve::masquer_iban(&histo.iban),
                    "mandat_id": histo.mandat_id,
                }),
                actor_user_id: histo.created_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        Ok(mandat)
    }

    pub async fn list_iban_histo_foyer_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        foyer_id: Uuid,
        limit: i64,
    ) -> Result<Vec<IbanHisto>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if Self::role_can_lire_facturation(role) {
            // ok
        } else if matches!(parsed, Role::Parent | Role::Eleve) {
            let foyers = self
                .foyer_ids_parent(etablissement_id, actor_user_id)
                .await?;
            if !foyers.contains(&foyer_id) {
                return Err(EntDbError::Forbidden);
            }
        } else {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .iban_histo
            .list_foyer(etablissement_id, foyer_id, limit.clamp(1, 100))
            .await?)
    }

    pub async fn list_mandats_sepa_for_actor(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
    ) -> Result<Vec<MandatSepa>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        if Self::role_can_lire_facturation(role) {
            return Ok(self
                .facturation
                .list_sepa_mandats_etab(etablissement_id, 500)
                .await?);
        }
        if matches!(parsed, Role::Parent) {
            // F0 (FD-23) : filtre **en SQL** sur les foyers dont le parent est payeur
            // (plus de 80 derniers mandats de l'établissement filtrés en mémoire).
            let foyers = self
                .foyer_ids_parent(etablissement_id, actor_user_id)
                .await?;
            return Ok(self
                .facturation
                .list_sepa_mandats_foyers(etablissement_id, &foyers, 100)
                .await?);
        }
        Err(EntDbError::Forbidden)
    }

    pub async fn revoquer_mandat_sepa_for_actor(
        &self,
        etablissement_id: Uuid,
        mandat_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
    ) -> Result<MandatSepa, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let current = self
            .facturation
            .get_sepa_mandat(etablissement_id, mandat_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        if self
            .a_action_etablissement(
                etablissement_id,
                actor_user_id,
                role,
                Action::FacturationGerer,
            )
            .await?
        {
            // personnel de facturation
        } else if matches!(parsed, Role::Parent | Role::Eleve) {
            let foyers = self
                .foyer_ids_parent(etablissement_id, actor_user_id)
                .await?;
            if !foyers.contains(&current.foyer_id) {
                return Err(EntDbError::Forbidden);
            }
        } else {
            return Err(EntDbError::Forbidden);
        }
        let revoke = plan_revoquer_mandat(&current)?;
        let acte = Acte::new(
            etablissement_id,
            Some(actor_user_id),
            role,
            Chemin::Historique,
            "mandat.revoquer",
            "mandat",
        )
        .objet(revoke.id)
        .foyer(revoke.foyer_id);
        self.facturation
            .update_sepa_mandat_statut(&revoke, &acte)
            .await?;
        // F0 (FD-10, R-P9) : la révocation annule les prélèvements encore prévus ;
        // ceux déjà exportés sont signalés pour traitement humain.
        let (annules, deja_exportes) = self
            .facturation
            .annuler_prelevements_prevus_mandat(
                etablissement_id,
                mandat_id,
                &Acte {
                    action: "prelevements.annuler_mandat_revoque".into(),
                    objet_type: "prelevement".into(),
                    objet_id: None,
                    detail: Some("prélèvements prévus annulés par la révocation du mandat".into()),
                    ..acte.clone()
                },
            )
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: revoke.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_SEPA_MANDAT).to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: revoke.id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_SEPA_MANDAT,
                    json!({
                        "foyer_id": revoke.foyer_id,
                        "rum": revoke.rum,
                        "statut": revoke.statut.as_str(),
                        "prelevements_annules": annules,
                        "prelevements_deja_exportes": deja_exportes,
                    }),
                ),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(revoke)
    }

    pub async fn planifier_prelevement_for_actor(
        &self,
        role: &str,
        cmd: PlanifierPrelevement,
    ) -> Result<PrelevementSepa, EntDbError> {
        self.fin_exiger(
            cmd.etablissement_id,
            cmd.actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        let facture = self
            .facturation
            .get_facture(cmd.etablissement_id, cmd.facture_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // RS3-03 : même règle que le chemin /finances/* — pas de prélèvement
        // pour un foyer passé en paiement manuel.
        if self
            .facturation
            .foyer_en_paiement_manuel(cmd.etablissement_id, facture.foyer_id)
            .await?
        {
            return Err(DomainError::SepaPrelevementInvalide.into());
        }
        let mandat = self
            .facturation
            .get_sepa_mandat(cmd.etablissement_id, cmd.mandat_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        // F0 (FD-04) : une facture qui a des échéances se prélève par échéance
        // (`/finances/prelevements/*`), jamais par ce chemin : double prélèvement.
        if self
            .facturation
            .count_echeances(cmd.etablissement_id, cmd.facture_id)
            .await?
            > 0
        {
            return Err(DomainError::SepaPrelevementInvalide.into());
        }
        // F0 (FD-03/14, R-P6) : délai de pré-notification et payeur joignable, avant tout.
        self.verifier_prenotifiable(cmd.etablissement_id, facture.foyer_id, cmd.date_execution)
            .await?;
        let deja = self
            .facturation
            .sum_encaissements(cmd.etablissement_id, cmd.facture_id)
            .await?
            .saturating_add(
                self.facturation
                    .sum_avoirs(cmd.etablissement_id, cmd.facture_id)
                    .await?,
            );
        let ouvert = self
            .facturation
            .sum_prelevements_ouverts(cmd.etablissement_id, cmd.facture_id)
            .await?;
        let prev = plan_planifier_prelevement(&facture, &mandat, deja, ouvert, cmd)?;
        let acte = Acte::new(
            prev.etablissement_id,
            Some(prev.created_by_user_id.unwrap_or_default()),
            role,
            Chemin::Historique,
            "prelevement.planifier",
            "prelevement",
        )
        .objet(prev.id)
        .foyer(facture.foyer_id)
        .montant(prev.montant_centimes)
        .detail(&format!(
            "prélèvement par pièce, exécution le {}",
            prev.date_execution
        ));
        self.facturation
            .insert_sepa_prelevement(&prev, &acte)
            .await?;
        if let Err(e) = self
            .prenotifier_prelevement_historique(
                prev.etablissement_id,
                prev.created_by_user_id.unwrap_or_default(),
                prev.id,
            )
            .await
        {
            self.facturation
                .annuler_prelevement_prevu(
                    prev.etablissement_id,
                    prev.id,
                    &Acte {
                        action: "prelevement.annuler".into(),
                        detail: Some("annulé : pré-notification impossible".into()),
                        ..acte.clone()
                    },
                )
                .await?;
            return Err(e);
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id: prev.etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_SEPA_PRELEVEMENT)
                    .to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: prev.facture_id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_SEPA_PRELEVEMENT,
                    json!({
                        "prelevement_id": prev.id,
                        "montant_centimes": prev.montant_centimes,
                        "date_execution": prev.date_execution,
                        "end_to_end_id": prev.end_to_end_id,
                    }),
                ),
                actor_user_id: prev.created_by_user_id.map(|u| u.to_string()),
            })
            .await?;
        Ok(prev)
    }

    /// Export SEPA du chemin historique (F0, FD-03, FD-10, R-P2, R-P6).
    ///
    /// Les coordonnées du **créancier** sont lues côté serveur dans les paramètres
    /// de l'établissement (jamais en paramètre de requête, donc jamais dans un
    /// journal de proxy). N'exporte que les prélèvements pré-notifiés, sur mandat
    /// actif, du chemin historique ; le fichier est construit **avant** de marquer
    /// les lignes exportées.
    pub async fn export_sepa_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        debut: NaiveDate,
        fin: NaiveDate,
        actor_user_id: Uuid,
        format: &str,
    ) -> Result<(Vec<u8>, &'static str), EntDbError> {
        self.fin_exiger(
            etablissement_id,
            actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        if fin < debut || (fin - debut).num_days() > 366 {
            return Err(DomainError::SepaPrelevementInvalide.into());
        }
        let format = format.trim().to_ascii_lowercase();
        let is_pain = matches!(format.as_str(), "pain008" | "pain.008" | "xml");
        let crediteur = if is_pain {
            let c = self.crediteur_sepa(etablissement_id).await?;
            Some(c)
        } else {
            None
        };
        let mut tx = self.fin_tx(etablissement_id).await?;
        crate::paiements_creancier::exiger_creancier_valide(
            &mut tx,
            etablissement_id,
            crediteur.as_ref().map(|c| c.iban.as_str()),
        )
        .await?;
        drop(tx);
        let lignes = self
            .facturation
            .list_sepa_prelevements_a_exporter(etablissement_id, debut, fin)
            .await?;
        if lignes.is_empty() {
            return Err(DomainError::SepaPrelevementInvalide.into());
        }

        let mut seq_map = std::collections::HashMap::new();
        if is_pain {
            for l in &lignes {
                if seq_map.contains_key(&l.prelevement.mandat_id) {
                    continue;
                }
                let hist = self
                    .facturation
                    .count_sepa_historique_mandat(etablissement_id, l.prelevement.mandat_id)
                    .await?;
                seq_map.insert(
                    l.prelevement.mandat_id,
                    if hist == 0 { "FRST" } else { "RCUR" },
                );
            }
        }

        let (bytes, content_kind) = if let Some(cdtr) = crediteur {
            let msg_id = format!("SDD-{}", &Uuid::new_v4().simple().to_string()[..16]);
            let xml = render_sepa_pain008(&cdtr, &lignes, &msg_id, Utc::now(), &seq_map)?;
            (xml, "pain008")
        } else {
            (render_sepa_csv(&lignes), "csv")
        };

        for ligne in &lignes {
            let marked = plan_marquer_exporte(&ligne.prelevement)?;
            let acte = Acte::new(
                etablissement_id,
                Some(actor_user_id),
                role,
                Chemin::Historique,
                "prelevement.exporter",
                "prelevement",
            )
            .objet(marked.id)
            .foyer(marked.foyer_id)
            .montant(marked.montant_centimes)
            .detail(&format!("export {content_kind}"));
            self.facturation
                .update_sepa_prelevement(&marked, &acte)
                .await?;
        }

        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_SEPA_EXPORT).to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: etablissement_id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_SEPA_EXPORT,
                    json!({
                        "debut": debut,
                        "fin": fin,
                        "nb": lignes.len(),
                        "format": content_kind,
                    }),
                ),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok((bytes, content_kind))
    }

    pub async fn rejeter_prelevement_for_actor(
        &self,
        etablissement_id: Uuid,
        prelevement_id: Uuid,
        role: &str,
        motif: &str,
        actor_user_id: Uuid,
    ) -> Result<PrelevementSepa, EntDbError> {
        self.fin_exiger(
            etablissement_id,
            actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        let current = self
            .facturation
            .get_sepa_prelevement(etablissement_id, prelevement_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let rejected = plan_rejeter_prelevement(&current, motif)?;
        // Transmis à la banque : le rejet est une R-transaction (échéance rouverte, motif du référentiel, famille prévenue, mandat
        // protégé), quel que soit le chemin (relevé, ancien rapprochement CSV, saisie). Le reste ci-dessous ne vaut que pour un
        // prélèvement encore prévu, que la banque n'a jamais vu.
        if current.statut == domain_eleve::PrelevementStatut::Exporte {
            let connu = crate::paiements_rtransactions::motif_du_referentiel(motif);
            let (code, nature) = match connu {
                Some(m) if m.types.contains(&"reject") => (m.code, "reject"),
                Some(m) if m.types.contains(&"refund") => (m.code, "refund"),
                _ => ("MS03", "reject"),
            };
            self.enregistrer_rtransaction_for_actor(
                etablissement_id,
                actor_user_id,
                role,
                &ent_types::paiements_rtransactions::EnregistrerRtransactionBody {
                    type_rtransaction: nature.into(),
                    prelevement_id,
                    code: code.into(),
                    recue_le: None,
                    motif: (code == "MS03" && connu.is_none()).then(|| motif.trim().to_string()),
                },
            )
            .await?;
            return Ok(self
                .facturation
                .get_sepa_prelevement(etablissement_id, prelevement_id)
                .await?
                .ok_or(DomainError::NotFound)?);
        }
        let acte = Acte::new(
            etablissement_id,
            Some(actor_user_id),
            role,
            Chemin::Historique,
            "prelevement.rejeter",
            "prelevement",
        )
        .objet(rejected.id)
        .foyer(rejected.foyer_id)
        .montant(rejected.montant_centimes)
        .detail("prélèvement rejeté (motif au dossier du prélèvement)");
        self.facturation
            .update_sepa_prelevement(&rejected, &acte)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_SEPA_REJET).to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: rejected.facture_id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_SEPA_REJET,
                    json!({
                        "prelevement_id": rejected.id,
                        "statut": rejected.statut.as_str(),
                        "motif_rejet": rejected.motif_rejet,
                    }),
                ),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(rejected)
    }

    /// Ingest relevé bancaire CSV → rapproche + exécute / rejette les prélèvements SEPA.
    /// Dry-run banque = pas d'API PSD2 ; les écritures métier s'appliquent quand même.
    pub async fn rapprocher_releve_banque_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        csv: &str,
    ) -> Result<BankRapprochementSummary, EntDbError> {
        self.fin_exiger(
            etablissement_id,
            actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        if !self.bank.is_ready() {
            return Err(EntDbError::Forbidden);
        }
        let lines = self.bank.ingest_csv(csv)?;
        let mut summary = BankRapprochementSummary {
            lines: lines.len(),
            ..Default::default()
        };
        for line in &lines {
            let planned = plan_action_ligne(line);
            let prev = self
                .facturation
                .get_sepa_prelevement_by_e2e(etablissement_id, &line.end_to_end_id)
                .await?;
            let Some(prev) = prev else {
                let row = BankRapprochementRow {
                    id: Uuid::new_v4(),
                    etablissement_id,
                    end_to_end_id: line.end_to_end_id.clone(),
                    montant_centimes: line.montant_centimes,
                    result: line.result.as_str().to_string(),
                    motif: line.motif.clone(),
                    prelevement_id: None,
                    action: "skip".into(),
                    status: "unmatched".into(),
                    error: Some("prelevement introuvable".into()),
                    created_at: Utc::now(),
                };
                self.bank_repo.insert_rapprochement(&row).await?;
                summary.unmatched += 1;
                continue;
            };
            if prev.montant_centimes != line.montant_centimes {
                let row = BankRapprochementRow {
                    id: Uuid::new_v4(),
                    etablissement_id,
                    end_to_end_id: line.end_to_end_id.clone(),
                    montant_centimes: line.montant_centimes,
                    result: line.result.as_str().to_string(),
                    motif: line.motif.clone(),
                    prelevement_id: Some(prev.id),
                    action: "skip".into(),
                    status: "error".into(),
                    error: Some(format!(
                        "montant mismatch: banque={} sepa={}",
                        line.montant_centimes, prev.montant_centimes
                    )),
                    created_at: Utc::now(),
                };
                self.bank_repo.insert_rapprochement(&row).await?;
                summary.errors += 1;
                continue;
            }
            let mut rejoue = false;
            let apply_result = match planned.action {
                BankMatchAction::Execute => {
                    self.executer_prelevement_for_actor(
                        etablissement_id,
                        prev.id,
                        role,
                        actor_user_id,
                    )
                    .await
                    .map(|(_, effet)| {
                        // RS3-02 : relevé rejoué → prélèvement déjà exécuté, aucun effet.
                        rejoue = effet.is_none();
                    })
                }
                BankMatchAction::Reject => {
                    let motif = line.motif.clone().unwrap_or_else(|| "REJET_BANQUE".into());
                    self.rejeter_prelevement_for_actor(
                        etablissement_id,
                        prev.id,
                        role,
                        &motif,
                        actor_user_id,
                    )
                    .await
                    .map(|_| ())
                }
            };
            let (action, status, error) = match apply_result {
                Ok(()) => {
                    match planned.action {
                        BankMatchAction::Execute if rejoue => {}
                        BankMatchAction::Execute => summary.executed += 1,
                        BankMatchAction::Reject => summary.rejected += 1,
                    }
                    (
                        match planned.action {
                            BankMatchAction::Execute if rejoue => "skip",
                            BankMatchAction::Execute => "execute",
                            BankMatchAction::Reject => "reject",
                        }
                        .to_string(),
                        "applied".to_string(),
                        None,
                    )
                }
                Err(e) => {
                    summary.errors += 1;
                    (
                        match planned.action {
                            BankMatchAction::Execute => "execute",
                            BankMatchAction::Reject => "reject",
                        }
                        .to_string(),
                        "error".to_string(),
                        Some(e.to_string()),
                    )
                }
            };
            let row = BankRapprochementRow {
                id: Uuid::new_v4(),
                etablissement_id,
                end_to_end_id: line.end_to_end_id.clone(),
                montant_centimes: line.montant_centimes,
                result: line.result.as_str().to_string(),
                motif: line.motif.clone(),
                prelevement_id: Some(prev.id),
                action,
                status,
                error,
                created_at: Utc::now(),
            };
            self.bank_repo.insert_rapprochement(&row).await?;
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: types::BANK_RAPPROCHEMENT.to_string(),
                aggregate: AggregateKind::Bank,
                aggregate_id: etablissement_id,
                eleve_id: None,
                payload: json!({
                    "lines": summary.lines,
                    "executed": summary.executed,
                    "rejected": summary.rejected,
                    "unmatched": summary.unmatched,
                    "errors": summary.errors,
                    "bank_live": self.bank.is_live(),
                }),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok(summary)
    }

    pub async fn count_bank_rapprochements(
        &self,
        etablissement_id: Uuid,
    ) -> Result<i64, EntDbError> {
        Ok(self
            .bank_repo
            .count_rapprochements(etablissement_id)
            .await?)
    }

    pub async fn count_bank_rapprochements_status(
        &self,
        etablissement_id: Uuid,
        status: &str,
    ) -> Result<i64, EntDbError> {
        Ok(self
            .bank_repo
            .count_by_status(etablissement_id, status)
            .await?)
    }

    /// RS3-02 : exécute un prélèvement SEPA de façon atomique et idempotente.
    /// Retourne `(prélèvement, Some((encaissement, facture, quittance)))` à la
    /// première exécution, `(prélèvement, None)` si le prélèvement était déjà
    /// exécuté (rejeu : aucun effet, aucun second encaissement).
    pub async fn executer_prelevement_for_actor(
        &self,
        etablissement_id: Uuid,
        prelevement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
    ) -> Result<(PrelevementSepa, Option<(Encaissement, Facture, Quittance)>), EntDbError> {
        self.fin_exiger(
            etablissement_id,
            actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        let (executed, effet) = self
            .facturation
            .executer_sepa_atomique(
                etablissement_id,
                prelevement_id,
                actor_user_id,
                &Acte::new(
                    etablissement_id,
                    Some(actor_user_id),
                    role,
                    Chemin::Historique,
                    "prelevement.executer",
                    "prelevement",
                )
                .objet(prelevement_id),
            )
            .await?;
        let Some((enc, facture, quittance)) = effet else {
            return Ok((executed, None));
        };
        // Effets de bord après la validation de la transaction (journal, e-mail).
        let deja_avant = self
            .facturation
            .sum_encaissements(etablissement_id, facture.id)
            .await?
            .saturating_sub(enc.montant_centimes);
        self.effets_encaissement(&enc, &facture, &quittance, deja_avant)
            .await?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id,
                type_name: ent_events::canonique_facturation(types::FAC_SEPA_EXECUTE).to_string(),
                aggregate: AggregateKind::Facture,
                aggregate_id: executed.facture_id,
                eleve_id: None,
                payload: crate::facturation_service::payload_neutre_pour(
                    types::FAC_SEPA_EXECUTE,
                    json!({
                        "prelevement_id": executed.id,
                        "encaissement_id": enc.id,
                        "quittance_id": quittance.id,
                        "montant_centimes": executed.montant_centimes,
                    }),
                ),
                actor_user_id: Some(actor_user_id.to_string()),
            })
            .await?;
        Ok((executed, Some((enc, facture, quittance))))
    }

    /// Lance les rappels J-3 / en retard pour les factures émises (idempotent).
    pub async fn lancer_rappels_echeances_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        today: NaiveDate,
    ) -> Result<Vec<RappelFacture>, EntDbError> {
        self.fin_exiger(
            etablissement_id,
            actor_user_id,
            role,
            Action::FacturationGerer,
        )
        .await?;
        let factures = self
            .facturation
            .list_factures_emises(etablissement_id, 200)
            .await?;
        let mut envoyes = Vec::new();
        for facture in factures {
            let echeances = self
                .facturation
                .list_echeances(etablissement_id, facture.id)
                .await?;
            if echeances.is_empty() {
                continue;
            }
            let encaisse = self
                .facturation
                .sum_encaissements(etablissement_id, facture.id)
                .await?;
            let candidats = plan_candidats_rappel(&facture, &echeances, encaisse, today);
            for cand in candidats {
                let mut rappel =
                    plan_creer_rappel(&cand, RappelCanal::Interne, actor_user_id, None)?;
                let acte = Acte::new(
                    etablissement_id,
                    Some(actor_user_id),
                    role,
                    Chemin::Historique,
                    "rappel.envoyer",
                    "rappel",
                )
                .objet(rappel.id)
                .foyer(cand.foyer_id)
                .detail("rappel d'échéance sur une pièce historique");
                let inserted = self.facturation.insert_rappel(&rappel, &acte).await?;
                if !inserted {
                    continue;
                }
                let eleve_id = self
                    .facturation
                    .first_eleve_id_foyer(etablissement_id, cand.foyer_id)
                    .await?;
                if let Some(eleve_id) = eleve_id {
                    let (fil, msg) = plan_ouvrir_fil(OuvrirFil {
                        etablissement_id,
                        eleve_id,
                        sujet: sujet_rappel(&cand),
                        premier_message: cand_corps(&cand),
                        actor_user_id,
                    })?;
                    // D-014 (RP1-11) : la relance n'est lisible que des payeurs du foyer.
                    self.messages
                        .insert_fil_portee(&fil, PorteeFil::foyer(cand.foyer_id))
                        .await?;
                    self.messages.insert_message(&msg).await?;
                    self.facturation
                        .update_rappel_fil(
                            etablissement_id,
                            rappel.id,
                            fil.id,
                            RappelCanal::Message,
                        )
                        .await?;
                    rappel.fil_id = Some(fil.id);
                    rappel.canal = RappelCanal::Message;
                    self.events
                        .publish(MetierEventDraft {
                            etablissement_id,
                            type_name: types::MSG_FIL_OUVERT.to_string(),
                            aggregate: AggregateKind::MsgFil,
                            aggregate_id: fil.id,
                            eleve_id: Some(eleve_id),
                            payload: json!({
                                "source": "fac_rappel",
                                "echeance_id": cand.echeance_id,
                            }),
                            actor_user_id: Some(actor_user_id.to_string()),
                        })
                        .await?;
                }
                self.events
                    .publish(MetierEventDraft {
                        etablissement_id,
                        type_name: ent_events::canonique_facturation(types::FAC_RAPPEL_ENVOYE)
                            .to_string(),
                        aggregate: AggregateKind::Facture,
                        aggregate_id: rappel.facture_id,
                        eleve_id,
                        payload: crate::facturation_service::payload_neutre_pour(
                            types::FAC_RAPPEL_ENVOYE,
                            json!({
                                "rappel_id": rappel.id,
                                "echeance_id": rappel.echeance_id,
                                "kind": rappel.kind.as_str(),
                                "canal": rappel.canal.as_str(),
                                "fil_id": rappel.fil_id,
                            }),
                        ),
                        actor_user_id: Some(actor_user_id.to_string()),
                    })
                    .await?;
                envoyes.push(rappel);
            }
        }
        Ok(envoyes)
    }

    pub async fn list_rappels_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<RappelFacture>, EntDbError> {
        if !Self::role_can_lire_facturation(role) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self
            .facturation
            .list_rappels_etab(etablissement_id, 80)
            .await?)
    }

    /// Copilote — répond à une question du personnel en **lecture seule**.
    ///
    /// Déterministe : intention → requête sur les tables centrales, toujours
    /// filtrée par `etablissement_id`. Socle 30, lot CH0 : **un seul moteur de droits** (D-017 :
    /// `a_action_etablissement` et `eleves_autorises`, rôles attribués et délégations compris), une classe
    /// résolue **par identifiant**, des listes plafonnées et un journal sans contenu. Le refus est
    /// signalé par `refusee = true` (le routeur répond alors 403, corps inchangé).
    pub async fn copilote_repondre(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        question: &str,
    ) -> Result<ReponseCopilote, EntDbError> {
        // Socle 47, PI0 : le jour est celui de l'établissement (RD-01), les droits viennent des actions du catalogue (RD-03) et un
        // rôle inconnu est refusé (RD-04) : plus de repli sur « parent ».
        let jour = self.aujourdhui_etablissement(etablissement_id).await?;
        // CH4c : une question qui lit des données passe par l'orchestrateur du cœur IA (tâche sans modèle restreinte à la capacité de
        // l'intention) ; l'aide, l'inconnu et le refus des besoins particuliers ne lisent rien et se calculent directement.
        let (mut reponse, volume) =
            match crate::copilote_garde::capacite_de(&copilote::analyser(question)) {
                Some(capacite) => {
                    self.copilote_via_orchestrateur(
                        etablissement_id,
                        actor_user_id,
                        role,
                        question,
                        jour,
                        capacite,
                    )
                    .await?
                }
                None => {
                    self.copilote_calculer(etablissement_id, actor_user_id, role, question, jour)
                        .await?
                }
            };
        self.copilote_journaliser(
            etablissement_id,
            actor_user_id,
            &reponse.intention,
            volume,
            reponse.refusee,
        )
        .await;
        self.copilote_tracer_pi0(etablissement_id, actor_user_id, &reponse)
            .await?;
        // CH4c : une question fréquente est une tâche **sans modèle** du registre ; le journal de l'IA la trace à chaque question
        // (acteur, tâche, mode, issue : jamais le texte). Elle ne dépend ni de l'activation de l'assistant ni du modèle (R-CH25).
        // Le journal dit ce qui a réellement été lu : la capacité de l'intention, sa classe de données et le volume.
        let mut entree = crate::ia_journal::EntreeJournal::simple(
            actor_user_id,
            ent_ia::Profil::Personnel,
            crate::copilote_garde::TACHE_QUESTION_FREQUENTE,
            if reponse.refusee {
                crate::ia_journal::DecisionJournal::RefuseSensibilite
            } else {
                crate::ia_journal::DecisionJournal::Autorise
            },
        );
        if let Some(c) = crate::copilote_garde::capacite_de(&copilote::analyser(question))
            .and_then(ent_ia::capacite)
        {
            let n = u32::try_from(volume.max(0)).unwrap_or(u32::MAX);
            entree.capacites = vec![crate::ia_journal::CapaciteJournal {
                capacite_id: c.id,
                decision: if reponse.refusee {
                    crate::ia_journal::DecisionJournal::RefuseDroit
                } else {
                    crate::ia_journal::DecisionJournal::Autorise
                },
                nb_resultats: n,
                cible: None,
            }];
            if !reponse.refusee && c.sensibilite <= ent_ia::Sensibilite::C2 {
                entree.donnees = vec![(c.sensibilite, n)];
            }
        }
        match self.ia_tracer_entree(etablissement_id, &entree).await {
            Ok(id) => reponse.journal_id = Some(id),
            // Le journal est une trace, pas une condition de la réponse : la panne est signalée à l'exploitation, jamais à la personne.
            Err(e) => tracing::warn!(erreur = %e, "copilote : journal de l'IA non écrit"),
        }
        Ok(reponse)
    }

    /// Socle 47, PI0 (RD-05) : toute question est tracée, sans le texte ni les noms.
    async fn copilote_tracer_pi0(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        reponse: &ReponseCopilote,
    ) -> Result<(), EntDbError> {
        let nb_nommes = reponse
            .donnees
            .get("eleves")
            .and_then(|e| e.as_array())
            .map_or(0, |e| e.len()) as i32;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(crate::internat_nuit::db)?;
        sqlx::query(
            "INSERT INTO ent_pil_consultation (id, etablissement_id, user_id, intention, refusee, nb_eleves_nommes) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(actor_user_id)
        .bind(&reponse.intention)
        .bind(reponse.refusee)
        .bind(nb_nommes)
        .execute(&mut *tx)
        .await
        .map_err(crate::internat_nuit::db)?;
        tx.commit().await.map_err(crate::internat_nuit::db)?;
        Ok(())
    }

    /// Réponse du copilote et volume servi (nombre de lignes nominatives ou de comptages), sans journal.
    pub(crate) async fn copilote_calculer(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        role: &str,
        question: &str,
        jour: NaiveDate,
    ) -> Result<(ReponseCopilote, i64), EntDbError> {
        let mut volume = 0i64;
        let reponse = match copilote::analyser(question) {
            copilote::Intention::Capacites => ReponseCopilote::new(
                "capacites",
                question,
                "Je peux répondre à :",
                json!({ "capacites": self.copilote_exemples(etablissement_id, actor_user_id, role).await? }),
            ),
            // Socle 35, IN0 (R-INC19) : refus sans aucune lecture, quel que soit le rôle.
            copilote::Intention::BesoinsParticuliers => ReponseCopilote {
                reponse: copilote::REPONSE_BESOINS_PARTICULIERS.to_string(),
                ..ReponseCopilote::refus("besoins_particuliers", question)
            },
            copilote::Intention::Sante => ReponseCopilote {
                reponse: copilote::REPONSE_SANTE.to_string(),
                ..ReponseCopilote::refus("sante", question)
            },
            copilote::Intention::CourrierFamilles => ReponseCopilote::new(
                "courrier_familles",
                question,
                copilote::REPONSE_COURRIER,
                json!({ "lien": "/web/assistant/message" }),
            ),
            copilote::Intention::Coordonnees => ReponseCopilote::new(
                "coordonnees",
                question,
                "Je ne donne ni adresse ni téléphone ici. Ouvrez la fiche de l'élève depuis « Élèves » : vous y verrez ce que vos droits permettent.",
                json!({ "lien": "/web/eleves" }),
            ),
            copilote::Intention::Inconnu => ReponseCopilote::new(
                "inconnu",
                question,
                "Je ne comprends pas encore cette question. Essayez par exemple :",
                json!({ "capacites": self.copilote_exemples(etablissement_id, actor_user_id, role).await? }),
            ),
            // Questions qui portent sur un périmètre (classe, niveau, cycle, établissement) : module dédié.
            i @ (copilote::Intention::Effectif { .. }
            | copilote::Intention::AbsencesNonJustifiees { .. }
            | copilote::Intention::Retards { .. }
            | copilote::Intention::Moyennes { .. }
            | copilote::Intention::ElevesEnDifficulte { .. }
            | copilote::Intention::Impayes { .. }
            | copilote::Intention::AppelsManquants
            | copilote::Intention::EmploiDuTemps { .. }
            | copilote::Intention::SallesLibres { .. }
            | copilote::Intention::MenuCantine { .. }
            | copilote::Intention::Absents { .. }
            | copilote::Intention::ListeEleves { .. }
            | copilote::Intention::Professeurs { .. }
            | copilote::Intention::ProgrammeSemaine { .. }) => {
                let (reponse, v) = self
                    .copilote_agreger(etablissement_id, actor_user_id, role, question, jour, i)
                    .await?;
                volume = v;
                reponse
            }
            copilote::Intention::SansCompte => {
                if !self
                    .copilote_capacite_autorisee(etablissement_id, actor_user_id, role, crate::copilote_garde::CAP_SANS_COMPTE, false)
                    .await?
                {
                    ReponseCopilote::refus("sans_compte", question)
                } else {
                    let n = self
                        .list_eleves_sans_compte_for_actor(etablissement_id, actor_user_id, role)
                        .await?
                        .len();
                    volume = 1;
                    ReponseCopilote::new(
                        "sans_compte",
                        question,
                        // La liste des élèves sans compte s'arrête à 100 : ne pas l'annoncer comme un total.
                        format!("{}{n} élève(s) actif(s) sans compte ENT.", if n >= 100 { "Au moins " } else { "" }),
                        json!({ "sans_compte": n }),
                    )
                }
            }
            // Socle 13, lot D14 : les anciennes alertes CPE sont retirées ; la question lit les alertes de vigilance
            // non closes (lot D10, `discipline.alertes.lire`), avec les droits de l'acteur.
            copilote::Intention::AlertesCpe => {
                if !self
                    .copilote_capacite_autorisee(etablissement_id, actor_user_id, role, crate::copilote_garde::CAP_ALERTES_CPE, true)
                    .await?
                {
                    ReponseCopilote::refus("alertes_cpe", question)
                } else {
                match self
                    .discipline_alertes_for_actor(etablissement_id, actor_user_id, role, false, None)
                    .await
                {
                    Err(EntDbError::Forbidden) => ReponseCopilote::refus("alertes_cpe", question),
                    Err(e) => return Err(e),
                    Ok(v) => {
                        let n = v.len();
                        volume = 1;
                        ReponseCopilote::new(
                            "alertes_cpe",
                            question,
                            format!("{n} alerte(s) de vigilance ouverte(s)."),
                            json!({ "alertes_cpe": n }),
                        )
                    }
                }
                }
            }
        };
        Ok((reponse, volume))
    }
}

fn cand_corps(c: &domain_eleve::RappelCandidat) -> String {
    domain_eleve::corps_rappel(c)
}

impl std::fmt::Debug for PersonnelProvisionne {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersonnelProvisionne")
            .field("user_id", &self.user_id)
            .field("role", &self.role)
            .field("email", &"[masqué]")
            .field("invitation_envoyee", &self.invitation_envoyee)
            .finish()
    }
}

impl std::fmt::Debug for OidcProviderParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcProviderParams")
            .field("slug", &self.slug)
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field("client_secret", &"[masqué]")
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for LoginOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LoginOutcome::Session(s) => f.debug_tuple("Session").field(s).finish(),
            LoginOutcome::PasskeyRequired { expires_at, .. } => f
                .debug_struct("PasskeyRequired")
                .field("token", &"[masqué]")
                .field("options", &"[masqué]")
                .field("expires_at", expires_at)
                .finish(),
        }
    }
}

#[cfg(test)]
mod tests_cles_objet_photo_pai {
    use super::*;

    fn eleve(etab: Uuid, id: Uuid) -> Eleve {
        Eleve {
            id,
            etablissement_id: etab,
            nom: "N".into(),
            prenom: "P".into(),
            ine: None,
            sexe: None,
            date_naissance: None,
            numero_badge: None,
            redoublant: false,
            photo_key: None,
            status: domain_eleve::EleveStatus::Actif,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: None,
            date_sortie: None,
            motif_sortie: None,
        }
    }

    #[test]
    fn photo_cle_conforme_seulement() {
        let (etab, id) = (Uuid::new_v4(), Uuid::new_v4());
        let e = eleve(etab, id);
        assert!(photo_storage_key_is_owned(
            &e,
            &format!("{etab}/trombi/{id}.jpg")
        ));
        assert!(!photo_storage_key_is_owned(
            &e,
            &format!("{etab}/trombi/{}.jpg", Uuid::new_v4())
        ));
        assert!(!photo_storage_key_is_owned(
            &e,
            &format!("{}/trombi/{id}.jpg", Uuid::new_v4())
        ));
        assert!(!photo_storage_key_is_owned(
            &e,
            &format!("{etab}/documents/{id}.jpg")
        ));
        assert!(!photo_storage_key_is_owned(
            &e,
            &format!("{etab}/trombi/../{id}.jpg")
        ));
        assert!(!photo_storage_key_is_owned(&e, "autre/secret.pdf"));
    }

    #[test]
    fn pai_cle_conforme_seulement() {
        let (etab, id) = (Uuid::new_v4(), Uuid::new_v4());
        let piece = PaiPiece {
            id,
            etablissement_id: etab,
            eleve_id: Uuid::new_v4(),
            pai_id: Uuid::new_v4(),
            nom: "x".into(),
            mime_type: "application/pdf".into(),
            taille_octets: 1,
            contenu: Vec::new(),
            storage_key: None,
            sha256: None,
            created_by_user_id: Uuid::new_v4(),
            created_at: Utc::now(),
        };
        assert!(pai_storage_key_is_owned(
            &piece,
            &format!("{etab}/pai/{id}.pdf")
        ));
        assert!(!pai_storage_key_is_owned(
            &piece,
            &format!("{etab}/pai/{}.pdf", Uuid::new_v4())
        ));
        assert!(!pai_storage_key_is_owned(
            &piece,
            &format!("{etab}/documents/{id}.pdf")
        ));
        assert!(!pai_storage_key_is_owned(&piece, "lab/abcd1234/x.pdf"));
    }
}

/// Noms (jamais les valeurs) des champs d'identité qui diffèrent.
fn champs_identite_modifies(avant: &Eleve, apres: &Eleve) -> Vec<&'static str> {
    let mut c = Vec::new();
    if avant.nom != apres.nom {
        c.push("nom");
    }
    if avant.prenom != apres.prenom {
        c.push("prenom");
    }
    if avant.ine != apres.ine {
        c.push("ine");
    }
    if avant.sexe != apres.sexe {
        c.push("sexe");
    }
    if avant.date_naissance != apres.date_naissance {
        c.push("date_naissance");
    }
    if avant.numero_badge != apres.numero_badge {
        c.push("numero_badge");
    }
    if avant.redoublant != apres.redoublant {
        c.push("redoublant");
    }
    if avant.photo_key != apres.photo_key {
        c.push("photo");
    }
    if avant.date_entree != apres.date_entree {
        c.push("date_entree");
    }
    c
}

/// Entrée de journal (domaine « administratif ») écrite dans la transaction du
/// fait métier : une erreur remonte et défait la transaction.
async fn journal_eleve_tx(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    action: &str,
    libelle: &str,
    payload: serde_json::Value,
    actor: &Option<String>,
) -> Result<(), EntDbError> {
    let acteur = actor.as_deref().and_then(|s| Uuid::parse_str(s).ok());
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle,
                                         payload, visible_famille, actor_user_id, created_at)
         VALUES ($1,$2,$3,'administratif',$4,$5,$6,true,$7, now())",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve_id)
    .bind(action)
    .bind(libelle)
    .bind(payload)
    .bind(acteur)
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests_reglage_pool {
    use super::*;

    fn env(paires: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |n| {
            paires
                .iter()
                .find(|(k, _)| *k == n)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn defauts_et_bornes_du_pool_r05() {
        let d = ReglagePool::depuis(env(&[])).unwrap();
        assert_eq!(d.max_connexions, 20, "plus le pool figé à 5");
        assert_eq!(d.delai_acquisition, Duration::from_secs(5));
        assert_eq!(d.delai_requete_ms, 30_000);
        let r = ReglagePool::depuis(env(&[
            ("ENT_DB_POOL_MAX", "50"),
            ("ENT_DB_STATEMENT_TIMEOUT_MS", "0"),
        ]))
        .unwrap();
        assert_eq!((r.max_connexions, r.delai_requete_ms), (50, 0));
        assert!(ReglagePool::depuis(env(&[("ENT_DB_POOL_MAX", "0")])).is_err());
        assert!(ReglagePool::depuis(env(&[("ENT_DB_POOL_MAX", "beaucoup")])).is_err());
        assert!(ReglagePool::depuis(env(&[("ENT_DB_ACQUIRE_TIMEOUT_SECS", "0")])).is_err());
    }
}

/// OD1 (socle 37) : la famille et l'élève n'écrivent plus de vœux hors du circuit du conseil (fiche de dialogue, socle 23).
fn refus_voeux_famille(role: Role) -> EntDbError {
    if matches!(role, Role::Parent | Role::Eleve) {
        EntDbError::Refus(
            RefusMetier::Interdit,
            "La saisie des vœux passe par la fiche de dialogue.",
        )
    } else {
        EntDbError::Forbidden
    }
}

async fn journal_voeu(
    conn: &mut sqlx::PgConnection,
    v: &VoeuInscription,
    action: &str,
    libelle: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at)
         VALUES ($1,$2,$3,'voeux',$4,$5,$6,false,$7, now())",
    )
    .bind(Uuid::new_v4()).bind(v.etablissement_id).bind(v.eleve_id).bind(action).bind(libelle)
    .bind(json!({ "voeu_id": v.id, "filiere_id": v.filiere_id, "rang": v.rang, "annee_scolaire": v.annee_scolaire }))
    .bind(v.created_by_user_id)
    .execute(conn).await.map_err(crate::ref_commun::db)?;
    Ok(())
}
