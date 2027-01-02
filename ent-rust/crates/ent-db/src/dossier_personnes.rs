//! Dossier élève et personnes (socle 2, lot S2-1 ; D-020, socle 1 B7).
//!
//! * **Personne** (`ent_personne`) : responsable, contact ou élève majeur, avec ou
//!   sans compte de connexion, propre à l'établissement (D-013 / D-014).
//! * **Lien de responsabilité** (`ent_eleve_lien`) : personne ↔ élève, autorité
//!   parentale, garde, dates, suspension, droits fins existants.
//! * **Point unique des contrôles famille** : la vue `ent_eleve_lien_actif`
//!   (migration 121), lue par `PgFoyerRepo::lien_parent_eleve`
//!   (donc par `PgEnt::lien_parent_eleve`, utilisé par tous les
//!   contrôles famille du service), par les envois aux familles et par le
//!   consommateur de notifications. Un lien suspendu ou hors de ses dates
//!   n'ouvre plus rien, partout, dès la requête suivante.
//! * Contacts d'urgence, payeurs, fusion réversible de doublons, fiche 360° et
//!   chronologie de l'élève.
//!
//! Toute écriture : une transaction = fait + journal (`ent_journal_modif`) +
//! événement dans l'outbox (`Publier`, lot S2-0).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::{assert_parts_paiement, today_utc, DomainError, DossierSections};
use ent_auth::{Action, Masquage, Role};
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::outbox::Publier;
use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn db(err: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("dossier_personnes", err))
}

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(msg)
}

/// Délai pendant lequel une fusion de personnes peut être annulée.
pub const DELAI_DEFUSION_JOURS: i64 = 30;

/// Valeurs admises pour la garde (`NULL` = non renseignée).
pub const GARDES: [&str; 3] = ["exclusive", "alternee", "aucune"];

/// Lien réservé à l'élève majeur représenté comme personne (payeur, contact).
pub const LIEN_ELEVE_MAJEUR: &str = "eleve_majeur";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Personne (responsable, contact, élève majeur), distincte du compte.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Personne {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub civilite: Option<String>,
    pub email: Option<String>,
    pub telephone: Option<String>,
    pub telephone_2: Option<String>,
    pub adresse: Option<String>,
    pub user_id: Option<Uuid>,
    pub eleve_id: Option<Uuid>,
    pub fusionnee_dans: Option<Uuid>,
    pub source: String,
}

impl Personne {
    /// Libellé « Prénom NOM » (ou nom seul).
    pub fn libelle(&self) -> String {
        match self.prenom.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
            Some(p) => format!("{p} {}", self.nom),
            None => self.nom.clone(),
        }
    }

    /// Retire les coordonnées (lecture par un autre responsable : minimisation).
    pub fn sans_coordonnees(mut self) -> Self {
        self.email = None;
        self.telephone = None;
        self.telephone_2 = None;
        self.adresse = None;
        self
    }
}

/// Saisie d'une personne (création ou modification de l'identité / coordonnées).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersonneSaisie {
    pub nom: String,
    pub prenom: Option<String>,
    pub civilite: Option<String>,
    pub email: Option<String>,
    pub telephone: Option<String>,
    pub telephone_2: Option<String>,
    pub adresse: Option<String>,
}

fn opt(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

impl PersonneSaisie {
    /// Normalise et valide (règles simples ; la base garde les bornes).
    pub fn normaliser(&self) -> Result<PersonneSaisie, EntDbError> {
        let nom = self.nom.trim().to_string();
        if nom.is_empty() || nom.chars().count() > 120 {
            return Err(invalide("nom de la personne obligatoire (120 caractères au plus)"));
        }
        let civilite = opt(&self.civilite);
        if let Some(c) = &civilite {
            if !["mme", "m", "autre"].contains(&c.as_str()) {
                return Err(invalide("civilité inconnue"));
            }
        }
        let email = opt(&self.email).map(|e| e.to_lowercase());
        if let Some(e) = &email {
            let ok = e.len() <= 254
                && e.split_once('@')
                    .map(|(a, d)| !a.is_empty() && d.contains('.') && !d.starts_with('.'))
                    .unwrap_or(false)
                && !e.chars().any(char::is_whitespace);
            if !ok {
                return Err(invalide("adresse e-mail mal formée"));
            }
        }
        for t in [&self.telephone, &self.telephone_2] {
            if let Some(t) = opt(t) {
                if t.len() > 40
                    || !t
                        .chars()
                        .all(|c| c.is_ascii_digit() || " +.-()".contains(c))
                {
                    return Err(invalide("numéro de téléphone mal formé"));
                }
            }
        }
        let prenom = opt(&self.prenom);
        if prenom.as_ref().is_some_and(|p| p.chars().count() > 120) {
            return Err(invalide("prénom trop long"));
        }
        let adresse = opt(&self.adresse);
        if adresse.as_ref().is_some_and(|a| a.chars().count() > 500) {
            return Err(invalide("adresse trop longue"));
        }
        Ok(PersonneSaisie {
            nom,
            prenom,
            civilite,
            email,
            telephone: opt(&self.telephone),
            telephone_2: opt(&self.telephone_2),
            adresse,
        })
    }
}

/// Lien de responsabilité tel qu'affiché sur la fiche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Responsable {
    pub lien_id: Uuid,
    pub eleve_id: Uuid,
    pub personne: Personne,
    pub foyer_id: Option<Uuid>,
    pub foyer_libelle: Option<String>,
    pub lien: String,
    pub autorite_parentale: bool,
    pub garde: Option<String>,
    pub date_debut: Option<NaiveDate>,
    pub date_fin: Option<NaiveDate>,
    pub suspendu_le: Option<DateTime<Utc>>,
    pub suspension_motif: Option<String>,
    pub suspension_reference: Option<String>,
    /// Actif aujourd'hui (lu dans `ent_eleve_lien_actif`).
    pub actif: bool,
    pub peut_voir_notes: bool,
    pub peut_voir_vs: bool,
    pub peut_justifier_absence: bool,
    pub peut_autoriser_sorties: bool,
    pub est_payeur: bool,
    pub part_paiement: Option<i16>,
    /// Payeur avec son propre compte, à part de son foyer (`ent_eleve_lien_finance`).
    pub paie_seul: bool,
    /// Non-payeur qui voit les factures du payeur de son foyer.
    pub partage_finances: bool,
    /// Groupes fermés pour ce lecteur sur cette personne, avec la raison (A1) : un champ vide
    /// n'est jamais ambigu (absent ≠ masqué).
    pub masque: Vec<Masquage>,
}

/// Saisie d'un lien de responsabilité (création : `personne_id` requis).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LienSaisie {
    pub personne_id: Option<Uuid>,
    pub foyer_id: Option<Uuid>,
    pub lien: String,
    pub autorite_parentale: bool,
    pub garde: Option<String>,
    pub date_debut: Option<NaiveDate>,
    pub date_fin: Option<NaiveDate>,
    pub peut_voir_notes: bool,
    pub peut_voir_vs: bool,
    pub peut_justifier_absence: bool,
    pub peut_autoriser_sorties: bool,
}

impl LienSaisie {
    fn valider(&self) -> Result<(String, Option<String>), EntDbError> {
        let lien = self.lien.trim();
        if lien.is_empty() || lien.chars().count() > 40 {
            return Err(invalide("nature du lien obligatoire (40 caractères au plus)"));
        }
        let garde = opt(&self.garde);
        if let Some(g) = &garde {
            if !GARDES.contains(&g.as_str()) {
                return Err(invalide("garde inconnue"));
            }
        }
        if let (Some(d), Some(f)) = (self.date_debut, self.date_fin) {
            if f < d {
                return Err(invalide("date de fin du lien antérieure à son début"));
            }
        }
        Ok((lien.to_string(), garde))
    }
}

/// Contact d'urgence / personne autorisée à récupérer l'élève.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactUrgence {
    pub id: Uuid,
    pub personne: Personne,
    pub relation: String,
    pub ordre: i16,
    pub peut_recuperer: bool,
    /// Jours (1 = lundi … 7 = dimanche) ; vide : tous les jours.
    pub jours_recuperation: Vec<i16>,
    pub statut: String,
    pub commentaire: Option<String>,
    /// Titulaire qui l'a déclaré (`None` : saisi par l'établissement ou repris de l'existant).
    pub declare_par_personne_id: Option<Uuid>,
}

/// Saisie d'un contact : personne existante, ou nouvelle personne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactSaisie {
    pub personne_id: Option<Uuid>,
    pub nouvelle_personne: Option<PersonneSaisie>,
    pub relation: String,
    pub ordre: i16,
    pub peut_recuperer: bool,
    pub jours_recuperation: Vec<i16>,
    pub commentaire: Option<String>,
}

/// Action métier proposée depuis la fiche (catalogue `ent_auth::Action`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionFiche {
    pub code: &'static str,
    pub libelle: &'static str,
}

/// Résumé du contenu des sections existantes visibles par l'acteur.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumeSections {
    pub notes: usize,
    pub carnet: usize,
    pub documents: usize,
    pub options: usize,
    pub dispositifs: usize,
    pub bourses: usize,
}

/// Fiche élève 360° (en-tête + personnes + accès aux sections + actions).
#[derive(Debug, Clone)]
pub struct FicheEleve {
    pub eleve: domain_eleve::Eleve,
    pub age_ans: Option<u32>,
    pub majeur: bool,
    pub sections: DossierSections,
    pub resume: ResumeSections,
    pub responsables: Vec<Responsable>,
    pub contacts: Vec<ContactUrgence>,
    pub actions: Vec<ActionFiche>,
    pub alertes: Vec<String>,
    /// Groupes de champs masqués pour ce lecteur, avec la raison (E1).
    pub masques: Vec<domain_eleve::MasqueChamps>,
    /// Groupes de champs fermés pour ce lecteur, avec la raison (A1).
    pub masquages: Vec<Masquage>,
    /// Interdictions actives visibles (groupe R) ; jamais pour une famille.
    pub interdictions: Vec<InterdictionVue>,
    /// Mentions « ne pas solliciter » des responsables (démo P1 n° 4) : personnel qui lit les
    /// responsables seulement, jamais une famille, jamais la référence ni l'adresse.
    pub protections: Vec<ProtectionFiche>,
}

/// Une mention « ne pas solliciter » affichée comme alerte sur la fiche du personnel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectionFiche {
    pub personne_id: Uuid,
    pub designation: String,
    /// `true` : confirmée par la direction ; `false` : déclarée, à confirmer.
    pub confirmee: bool,
}

/// Entrée de la chronologie de l'élève (titre neutre, jamais de texte libre
/// d'un événement ; santé/psy réservés à leur métier).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntreeChronologie {
    pub quand: DateTime<Utc>,
    pub source: &'static str,
    pub domaine: &'static str,
    pub titre: String,
}

/// Personne trouvée par la recherche (sélection, détection de doublons).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonneTrouvee {
    pub personne: Personne,
    pub nb_liens: i64,
}

/// Fusion de personnes (réversible).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct FusionPersonne {
    pub id: Uuid,
    pub source_id: Uuid,
    pub cible_id: Uuid,
    pub motif: String,
    pub fusionne_le: DateTime<Utc>,
    pub annule_le: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// Chronologie : classement pur des événements (testé sans base)
// ---------------------------------------------------------------------------

/// Domaine d'une entrée de chronologie, décide de sa visibilité.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DomaineChrono {
    Dossier,
    Scolarite,
    VieScolaire,
    Notes,
    Documents,
    Accompagnement,
    Repas,
    Finances,
    Sante,
    Psy,
}

impl DomaineChrono {
    pub fn code(self) -> &'static str {
        match self {
            Self::Dossier => "dossier",
            Self::Scolarite => "scolarite",
            Self::VieScolaire => "vie_scolaire",
            Self::Notes => "notes",
            Self::Documents => "documents",
            Self::Accompagnement => "accompagnement",
            Self::Repas => "repas",
            Self::Finances => "finances",
            Self::Sante => "sante",
            Self::Psy => "psy",
        }
    }
}

/// Événement → (domaine, titre neutre). Liste blanche : un type absent n'apparaît pas.
pub fn classer_evenement(type_name: &str) -> Option<(DomaineChrono, &'static str)> {
    use DomaineChrono::*;
    let r = match type_name {
        types::ELEVE_CREATED => (Dossier, "Dossier créé"),
        types::ELEVE_STATUS_CHANGED => (Dossier, "Statut du dossier modifié"),
        types::ELEVE_IDENTITY_CHANGED => (Dossier, "Identité modifiée"),
        types::PHOTO_ELEVE => (Dossier, "Photo mise à jour"),
        types::ELEVE_LIEN_UPDATED => (Dossier, "Responsable lié ou modifié"),
        types::LIEN_SUSPENDU => (Dossier, "Lien d'un responsable suspendu"),
        types::LIEN_RETABLI => (Dossier, "Lien d'un responsable rétabli"),
        types::ELEVE_CONTACTS_URGENCE_CHANGES => (Dossier, "Contacts d'urgence modifiés"),
        types::ELEVE_COMPTE_LIE => (Dossier, "Compte élève rattaché"),
        types::ELEVE_COMPTE_INVITE => (Dossier, "Invitation au compte envoyée"),
        types::ELEVE_COMPTE_REVOQUE => (Dossier, "Compte élève révoqué"),
        types::SCOLARITE_CLASSE_CHANGED => (Scolarite, "Changement de classe"),
        types::SCOLARITE_MEF_CHANGED => (Scolarite, "Changement de formation"),
        types::SCOLARITE_SITE_CHANGED => (Scolarite, "Changement de site"),
        types::ELEVE_REGIME_CHANGED => (Scolarite, "Changement de régime"),
        types::ELEVE_SORTIE => (Scolarite, "Sortie de l'établissement"),
        types::ELEVE_OPTION_ADDED => (Scolarite, "Option ajoutée"),
        types::ELEVE_SCOLARITE_ANNEE_ENREGISTREE => (Scolarite, "Année de scolarité enregistrée"),
        types::ELEVE_MONTEE_RAPIDE | types::ELEVE_MONTEE_LOT => (Scolarite, "Passage dans l'année suivante"),
        types::ELEVE_REINSCRIPTION_CONFIRMEE => (Scolarite, "Réinscription confirmée"),
        types::INSCRIPTION_VALIDEE => (Scolarite, "Inscription validée"),
        types::SCOLARITE_DEPART_ANNONCE => (Scolarite, "Départ annoncé par la famille"),
        types::ELEVE_OPTION_N1_CHOISIE => (Scolarite, "Option choisie pour l'année suivante"),
        types::ELEVE_ABSENCE_DECLARED => (VieScolaire, "Absence enregistrée"),
        types::ELEVE_ABSENCE_JUSTIF_SOUMIS => (VieScolaire, "Justificatif d'absence déposé"),
        types::ELEVE_ABSENCE_JUSTIFIED => (VieScolaire, "Absence justifiée"),
        types::ELEVE_ABSENCE_REFUSED => (VieScolaire, "Justificatif d'absence refusé"),
        types::ELEVE_ABSENCE_ANNULEE_PRESENT => (VieScolaire, "Absence annulée (élève présent)"),
        types::ELEVE_ABSENCE_SEUIL_ATTEINT => (VieScolaire, "Seuil d'absences atteint"),
        types::RETARD_DECLARE => (VieScolaire, "Retard"),
        types::ELEVE_INCIDENT_DECLARED => (VieScolaire, "Incident"),
        types::ELEVE_SANCTION_PRONONCEE => (VieScolaire, "Sanction prononcée"),
        types::ELEVE_SANCTION_ANNULEE => (VieScolaire, "Sanction annulée"),
        types::ELEVE_CARNET_ENTREE => (VieScolaire, "Mot dans le carnet"),
        types::ELEVE_CARNET_SIGNEE => (VieScolaire, "Mot du carnet signé"),
        types::DISPENSE_VS => (VieScolaire, "Dispense"),
        types::DISPENSE_VS_CLOTURE => (VieScolaire, "Fin de dispense"),
        types::NOTE_SAISIE => (Notes, "Note saisie"),
        types::NOTE_BULLETIN_PUBLIE => (Notes, "Bulletin publié"),
        types::COMPETENCE_EVALUEE => (Notes, "Compétence évaluée"),
        types::ELEVE_DOCUMENT_UPLOADED => (Documents, "Document ajouté au dossier"),
        types::DOC_A_SIGNER => (Documents, "Document à signer"),
        types::DOC_SIGNE => (Documents, "Document signé"),
        types::ELEVE_DISPOSITIF_AJOUTE => (Accompagnement, "Dispositif d'accompagnement"),
        types::ELEVE_GRILLE_REPAS_POSED => (Repas, "Inscription à la restauration"),
        types::ELEVE_GRILLE_REPAS_CLOSE => (Repas, "Fin d'inscription à la restauration"),
        types::ELEVE_DISPENSE_REPAS_POSED => (Repas, "Dispense de repas"),
        types::ELEVE_BOURSE_AFFECTEE | types::ELEVE_BOURSE_DECIDEE => (Finances, "Bourse"),
        types::FOYER_PAYEUR_DEFINI => (Finances, "Payeurs définis"),
        types::INFIRMERIE_PASSAGE => (Sante, "Passage à l'infirmerie"),
        types::INFIRMERIE_PAI => (Sante, "Projet d'accueil individualisé"),
        types::PSY_ENTRETIEN | types::PSY_RDV => (Psy, "Suivi psychologique"),
        // Socle 13, lot D1 (DV-21) : titres neutres déclarés par la brique discipline (même titre pour tous les
        // rôles ; témoin et signalant n'ont pas d'événement rattaché à leur dossier).
        autre => (VieScolaire, ent_discipline::evenements::titre_chronologie(autre)?),
    };
    Some(r)
}

/// Domaine d'une entrée du journal (`ent_journal_modif.domaine`).
pub fn classer_journal(domaine: &str) -> Option<DomaineChrono> {
    Some(match domaine {
        "dossier" | "administratif" => DomaineChrono::Dossier,
        "scolarite" => DomaineChrono::Scolarite,
        "vs" => DomaineChrono::VieScolaire,
        "notes" => DomaineChrono::Notes,
        "docs" => DomaineChrono::Documents,
        _ => return None,
    })
}

/// Visibilité d'un domaine pour un lecteur (sections déjà calculées).
/// Familles : scolarité, vie scolaire et notes seulement (selon leurs droits).
/// Santé / psy : jamais hors de leur métier, titre neutre seulement.
pub fn domaine_visible(d: DomaineChrono, s: &DossierSections, role: Role) -> bool {
    let famille = matches!(role, Role::Parent | Role::Eleve);
    match d {
        DomaineChrono::Scolarite => s.scolarite,
        DomaineChrono::VieScolaire => s.vs,
        DomaineChrono::Notes => s.notes,
        _ if famille => false,
        DomaineChrono::Dossier => s.famille,
        DomaineChrono::Documents => s.documents,
        DomaineChrono::Accompagnement => s.dispositifs,
        DomaineChrono::Repas => s.repas,
        DomaineChrono::Finances => s.bourses,
        DomaineChrono::Sante => role == Role::Infirmerie,
        DomaineChrono::Psy => role == Role::Psy,
    }
}

/// Alertes de cohérence de la fiche (D-014) : calcul pur.
pub fn alertes_fiche(responsables: &[Responsable]) -> Vec<String> {
    let mut a = Vec::new();
    let actifs: Vec<&Responsable> = responsables
        .iter()
        .filter(|r| r.actif && r.lien != LIEN_ELEVE_MAJEUR)
        .collect();
    let mut foyers: Vec<Uuid> = actifs.iter().filter_map(|r| r.foyer_id).collect();
    foyers.sort();
    foyers.dedup();
    if foyers.len() > 1 {
        for r in &actifs {
            if r.autorite_parentale && r.personne.email.is_none() {
                a.push(format!(
                    "Parents séparés : {} n'a pas d'adresse e-mail (une adresse par parent est requise).",
                    r.personne.libelle()
                ));
            }
        }
    }
    let payeurs: Vec<&Responsable> = responsables.iter().filter(|r| r.est_payeur).collect();
    if payeurs.iter().any(|r| r.foyer_id.is_none()) {
        a.push("Un payeur n'est rattaché à aucun foyer (facturation impossible).".into());
    }
    if payeurs.iter().any(|r| r.suspendu_le.is_some()) {
        a.push("Un payeur a un lien suspendu : vérifier la facturation.".into());
    }
    if !actifs.iter().any(|r| r.autorite_parentale) && !responsables.is_empty() {
        a.push("Aucun responsable actif n'exerce l'autorité parentale.".into());
    }
    a
}

// ---------------------------------------------------------------------------
// Lectures SQL communes
// ---------------------------------------------------------------------------

const COLS_PERSONNE: &str = "p.id, p.nom, p.prenom, p.civilite, p.email, p.telephone, \
     p.telephone_2, p.adresse, p.user_id, p.eleve_id, p.fusionnee_dans, p.source";

#[derive(sqlx::FromRow)]
struct ResponsableRow {
    lien_id: Uuid,
    lien_eleve_id: Uuid,
    foyer_id: Option<Uuid>,
    foyer_libelle: Option<String>,
    lien: String,
    autorite_parentale: bool,
    garde: Option<String>,
    date_debut: Option<NaiveDate>,
    date_fin: Option<NaiveDate>,
    suspendu_le: Option<DateTime<Utc>>,
    suspension_motif: Option<String>,
    suspension_reference: Option<String>,
    actif: bool,
    peut_voir_notes: bool,
    peut_voir_vs: bool,
    peut_justifier_absence: bool,
    peut_autoriser_sorties: bool,
    est_payeur: bool,
    part_paiement: Option<i16>,
    paie_seul: bool,
    partage_finances: bool,
    #[sqlx(flatten)]
    personne: Personne,
}

impl From<ResponsableRow> for Responsable {
    fn from(r: ResponsableRow) -> Self {
        Responsable {
            lien_id: r.lien_id,
            eleve_id: r.lien_eleve_id,
            personne: r.personne,
            foyer_id: r.foyer_id,
            foyer_libelle: r.foyer_libelle,
            lien: r.lien,
            autorite_parentale: r.autorite_parentale,
            garde: r.garde,
            date_debut: r.date_debut,
            date_fin: r.date_fin,
            suspendu_le: r.suspendu_le,
            suspension_motif: r.suspension_motif,
            suspension_reference: r.suspension_reference,
            actif: r.actif,
            peut_voir_notes: r.peut_voir_notes,
            peut_voir_vs: r.peut_voir_vs,
            peut_justifier_absence: r.peut_justifier_absence,
            peut_autoriser_sorties: r.peut_autoriser_sorties,
            est_payeur: r.est_payeur,
            part_paiement: r.part_paiement,
            paie_seul: r.paie_seul,
            partage_finances: r.partage_finances,
            masque: Vec::new(),
        }
    }
}

#[derive(sqlx::FromRow)]
struct ContactRow {
    contact_id: Uuid,
    relation: String,
    ordre: i16,
    peut_recuperer: bool,
    jours_recuperation: Vec<i16>,
    statut: String,
    commentaire: Option<String>,
    declare_par_personne_id: Option<Uuid>,
    #[sqlx(flatten)]
    personne: Personne,
}

pub(crate) async fn personne_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<Option<Personne>, EntDbError> {
    let sql = format!(
        "SELECT {COLS_PERSONNE} FROM ent_personne p WHERE p.etablissement_id = $1 AND p.id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, Personne>(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)
}

/// Écrit une entrée de journal dans la transaction (domaine « dossier »).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn journal_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Option<Uuid>,
    action: &str,
    libelle: &str,
    payload: Value,
    visible_famille: bool,
    actor: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle,
                                         payload, visible_famille, actor_user_id, created_at)
         VALUES ($1,$2,$3,'dossier',$4,$5,$6,$7,$8, now())",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve_id)
    .bind(action)
    .bind(libelle)
    .bind(payload)
    .bind(visible_famille)
    .bind(actor)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn publier_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    aggregate: AggregateKind,
    aggregate_id: Uuid,
    eleve_id: Option<Uuid>,
    payload: Value,
    actor: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate,
        aggregate_id,
        eleve_id,
        payload,
        actor_user_id: Some(actor.to_string()),
    })
    .await?;
    Ok(())
}

/// Parts de paiement de TOUS les liens d'un élève (avec ou sans compte).
async fn verifier_parts_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
) -> Result<(), EntDbError> {
    let parts: Vec<(bool, Option<i16>)> = sqlx::query_as(
        "SELECT est_payeur, part_paiement FROM ent_eleve_lien
          WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve_id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    assert_parts_paiement(&parts)?;
    Ok(())
}

/// Écrit l'identité et les coordonnées d'une fiche dans la transaction de l'appelant, qui a contrôlé les droits et
/// verrouillé la fiche (`avant`). `s` est une saisie déjà normalisée.
pub(crate) async fn modifier_personne_tx(
    tx: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    avant: &Personne,
    s: &PersonneSaisie,
) -> Result<(), EntDbError> {
    let mut champs: Vec<&str> = Vec::new();
    // L'identité passe par une version (correction) : la projection ne bouge jamais sans trace.
    let identite = IdentiteSaisie {
        nom: s.nom.clone(),
        prenom: s.prenom.clone(),
        civilite: s.civilite.clone(),
    };
    champs.extend(
        appliquer_identite_tx(
            &mut *tx,
            etab,
            actor,
            "personnel",
            avant,
            &identite,
            "correction",
            false,
            None,
            "Modification de la fiche de la personne",
        )
        .await?,
    );
    // Coordonnées : la base ferme et ouvre les lignes datées (jamais d'écrasement) et trace
    // l'auteur ; les valeurs n'apparaissent ni au journal ni dans l'événement.
    let mut coord_changees = false;
    for (nom, a, b) in [
        ("email", avant.email.clone(), s.email.clone()),
        ("telephone", avant.telephone.clone(), s.telephone.clone()),
        ("telephone_2", avant.telephone_2.clone(), s.telephone_2.clone()),
        ("adresse", avant.adresse.clone(), s.adresse.clone()),
    ] {
        if a != b {
            champs.push(nom);
            coord_changees = true;
        }
    }
    if coord_changees {
        attribuer_acteur_tx(&mut *tx, actor, "personnel", "changement_declare").await?;
        sqlx::query(
            "UPDATE ent_personne SET email = $3, telephone = $4, telephone_2 = $5, adresse = $6,
                    updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(avant.id)
        .bind(&s.email)
        .bind(&s.telephone)
        .bind(&s.telephone_2)
        .bind(&s.adresse)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    }
    if coord_changees {
        // Charge utile minimale : noms des champs, jamais leurs valeurs.
        journal_tx(
            &mut *tx,
            etab,
            None,
            "personne_modifiee",
            "Coordonnées d'une personne modifiées",
            json!({ "personne_id": avant.id, "champs": champs }),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut *tx,
            etab,
            types::PERSONNE_COORDONNEES_MODIFIEES,
            AggregateKind::Personne,
            avant.id,
            None,
            json!({ "personne_id": avant.id, "champs": champs }),
            actor,
        )
        .await?;
    }
    Ok(())
}

/// Jours autorisés : 1 à 7, triés, sans doublon.
fn jours_valides(j: &[i16]) -> Result<Vec<i16>, EntDbError> {
    let mut v = j.to_vec();
    v.sort_unstable();
    v.dedup();
    if v.iter().any(|x| !(1..=7).contains(x)) {
        return Err(invalide("jour de la semaine : 1 (lundi) à 7 (dimanche)"));
    }
    Ok(v)
}

async fn commit(tx: impl crate::tenant_tx::Validable) -> Result<(), EntDbError> {
    tx.valider().await.map_err(db)
}

// Ports du socle 4 (lot A0)
#[path = "dossier_personnes_ports.rs"]
mod ports;
pub use ports::*;

// Lot A1 : droits par groupe de champs, conflit d'intérêts, interdictions
#[path = "dossier_droits.rs"]
mod droits_dossier;
pub use droits_dossier::*;

// Lot A0 bis : champs réservés, « ne pas solliciter », adresse protégée, voies de confirmation
#[path = "dossier_protection.rs"]
mod protection;
pub use protection::*;

// Lot A2 : coordonnées datées, vérification par code, E.164 ; préférences, consentements,
// divergences compte ↔ fiche, identité versionnée, séparation nom / prénom
#[path = "dossier_coordonnees.rs"]
mod coordonnees;
pub use coordonnees::*;
#[path = "dossier_contact.rs"]
mod contact;
pub(crate) use contact::attribuer_acteur_tx;
#[path = "dossier_foyers.rs"]
mod foyers;
pub use foyers::foyer_du_jour_tx;
pub(crate) use foyers::ligne_courrier;
#[path = "dossier_liens_juridiques.rs"]
mod liens_juridiques;
#[path = "dossier_demandes.rs"]
mod demandes_famille;
#[path = "dossier_identifiants.rs"]
mod identifiants_personnes;
#[path = "dossier_joignables.rs"]
mod joignables_appel;
#[path = "dossier_import_identifiants.rs"]
mod import_identifiants;
#[path = "dossier_payeurs.rs"]
mod payeurs;
pub use payeurs::PayeurSaisi;
#[cfg(all(test, feature = "labo"))]
pub(crate) use payeurs::separer_nouveaux_payeurs_tx;
#[path = "dossier_droits_parents.rs"]
mod droits_parents;
#[path = "dossier_majeur_parents.rs"]
mod majeur_parents;
#[path = "dossier_deces.rs"]
mod deces;
pub use droits_parents::RUBRIQUES as RUBRIQUES_PARENT;
pub(crate) use droits_parents::{fermer_rubriques_tx, MOTIF_DROITS_FERMES_IMPORT};
pub use contact::*;

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

impl PgEnt {
    pub(crate) async fn dossier_exiger_action(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, actor, role, action).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn dossier_exiger_eleve(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<domain_eleve::Eleve, EntDbError> {
        // Élève protégé : absent pour un tiers (404), avant toute lecture.
        self.exiger_eleve_visible(etab, actor, role, eleve_id).await?;
        self.get_eleve(etab, eleve_id)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))
    }

    pub(crate) async fn responsables_bruts(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<Responsable>, EntDbError> {
        let sql = format!(
            "SELECT l.id AS lien_id, l.eleve_id AS lien_eleve_id, l.foyer_id, f.libelle AS foyer_libelle, l.lien,
                    l.autorite_parentale, l.garde, l.date_debut, l.date_fin, l.suspendu_le,
                    l.suspension_motif, l.suspension_reference,
                    EXISTS (SELECT 1 FROM ent_eleve_lien_actif a WHERE a.id = l.id) AS actif,
                    l.peut_voir_notes, l.peut_voir_vs, l.peut_justifier_absence,
                    l.peut_autoriser_sorties, l.est_payeur, l.part_paiement,
                    l.est_payeur AND fi.foyer_payeur_id IS NOT NULL AS paie_seul,
                    NOT l.est_payeur AND COALESCE(fi.partage_finances, false) AS partage_finances, {COLS_PERSONNE}
               FROM ent_eleve_lien l
               JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
               LEFT JOIN ent_foyer f ON f.id = l.foyer_id AND f.etablissement_id = l.etablissement_id
               LEFT JOIN ent_eleve_lien_finance fi ON fi.lien_id = l.id AND fi.etablissement_id = l.etablissement_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2
              ORDER BY l.autorite_parentale DESC, l.created_at, l.id"
        );
        let rows = sqlx::query_as::<_, ResponsableRow>(&sql)
            .bind(etab)
            .bind(eleve_id)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
        Ok(rows.into_iter().map(Responsable::from).collect())
    }

    pub(crate) async fn contacts_bruts(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<ContactUrgence>, EntDbError> {
        let sql = format!(
            "SELECT c.id AS contact_id, c.relation, c.ordre, c.peut_recuperer, c.jours_recuperation, c.statut,
                    c.commentaire, c.declare_par_personne_id, {COLS_PERSONNE}
               FROM ent_eleve_contact_urgence c
               JOIN ent_personne p ON p.id = c.personne_id AND p.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND c.eleve_id = $2
              ORDER BY c.ordre, c.created_at, c.id"
        );
        let rows = sqlx::query_as::<_, ContactRow>(&sql)
            .bind(etab)
            .bind(eleve_id)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| ContactUrgence {
                id: r.contact_id,
                personne: r.personne,
                relation: r.relation,
                ordre: r.ordre,
                peut_recuperer: r.peut_recuperer,
                jours_recuperation: r.jours_recuperation,
                statut: r.statut,
                commentaire: r.commentaire,
                declare_par_personne_id: r.declare_par_personne_id,
            })
            .collect())
    }

    /// Responsables d'un élève vus par l'acteur. **Un seul point de minimisation** (A1) : la vue
    /// de groupes (`vue_groupes_eleve`) décide des champs ; chaque responsable porte les groupes
    /// fermés et leur raison. Sans aucun groupe lisible : `Forbidden`.
    pub async fn responsables_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<Responsable>, EntDbError> {
        let lecture = self.lecture_dossier_admin(etab, actor, role, eleve_id).await?;
        if !lecture.vue.f0 {
            return Err(EntDbError::Forbidden);
        }
        self.tracer_lecture_conflit(etab, actor, role, eleve_id, &lecture.vue).await?;
        Ok(lecture.responsables)
    }

    /// Contacts d'urgence (groupe R pour le personnel ; ceux qu'il a déclarés, pour un titulaire).
    pub async fn contacts_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<ContactUrgence>, EntDbError> {
        let lecture = self.lecture_dossier_admin(etab, actor, role, eleve_id).await?;
        if !lecture.vue.r {
            return Err(EntDbError::Forbidden);
        }
        self.tracer_lecture_conflit(etab, actor, role, eleve_id, &lecture.vue).await?;
        Ok(lecture.contacts)
    }

    /// Fiche 360° : identité (minimisée selon le rôle), sections existantes,
    /// personnes, actions possibles et alertes de cohérence.
    pub async fn fiche_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Option<FicheEleve>, EntDbError> {
        let jour = today_utc();
        let Some(mut dossier) = self
            .get_dossier_for_actor(etab, actor, role, eleve_id, jour)
            .await?
        else {
            return Ok(None);
        };
        // E1 : groupes de champs ouverts pour CE lecteur et CET élève (point unique).
        let groupes = self
            .profil_champs(etab, actor, role)
            .await?
            .pour(eleve_id);
        dossier.minimise_groupes(&groupes);
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let lecture = self.lecture_dossier_admin(etab, actor, role, eleve_id).await?;
        let (responsables, contacts) = (
            if lecture.vue.f0 { lecture.responsables } else { Vec::new() },
            if lecture.vue.r { lecture.contacts } else { Vec::new() },
        );
        if lecture.vue.quelque_chose() {
            self.tracer_lecture_conflit(etab, actor, role, eleve_id, &lecture.vue).await?;
        }
        dossier.sections.famille = lecture.vue.f0 || lecture.vue.r;
        let majeur = self.eleve_est_majeur(etab, eleve_id, jour).await?;
        let mut actions = Vec::new();
        if parsed.is_staff() {
            for a in [
                Action::NotesLire,
                Action::NotesSaisir,
                Action::AbsencesLire,
                Action::AbsencesJustifier,
                Action::JournalLire,
                Action::MessagerieEleve,
                Action::SuiviEleve,
            ] {
                if self.autoriser_eleve(etab, actor, role, a, eleve_id).await? {
                    actions.push(ActionFiche {
                        code: a.code(),
                        libelle: a.libelle(),
                    });
                }
            }
            for a in [
                Action::PersonnesGerer,
                Action::PayeursDefinir,
                Action::LiensSuspendre,
                Action::PersonnesFusionner,
            ] {
                if self.a_action_etablissement(etab, actor, role, a).await? {
                    actions.push(ActionFiche {
                        code: a.code(),
                        libelle: a.libelle(),
                    });
                }
            }
        }
        let alertes = if parsed.is_staff() && lecture.vue.f1 && lecture.vue.f2 && lecture.vue.f3 && lecture.vue.payeurs {
            alertes_fiche(&responsables)
        } else {
            Vec::new()
        };
        let protections = if parsed.is_staff() && lecture.vue.f0 {
            let ids: Vec<Uuid> = responsables.iter().map(|r| r.personne.id).collect();
            let lignes: Vec<(Uuid, String, Option<String>, bool)> = sqlx::query_as(
                "SELECT p.id, p.nom, p.prenom, (r.ne_pas_solliciter_confirme_le IS NOT NULL)
                   FROM ent_personne_reserve r
                   JOIN ent_personne p ON p.id = r.personne_id AND p.etablissement_id = r.etablissement_id
                  WHERE r.etablissement_id = $1 AND r.ne_pas_solliciter AND r.personne_id = ANY($2)
                  ORDER BY p.nom, p.prenom",
            )
            .bind(etab)
            .bind(&ids)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await?;
            lignes
                .into_iter()
                .map(|(personne_id, nom, prenom, confirmee)| ProtectionFiche {
                    personne_id,
                    designation: format!("{} {}", prenom.unwrap_or_default(), nom).trim().to_string(),
                    confirmee,
                })
                .collect()
        } else {
            Vec::new()
        };
        let resume = ResumeSections {
            notes: dossier.notes.len(),
            carnet: dossier.carnet.len(),
            documents: dossier.documents.len(),
            options: dossier.options.len(),
            dispositifs: dossier.dispositifs.len(),
            bourses: dossier.bourses.len(),
        };
        Ok(Some(FicheEleve {
            eleve: dossier.eleve,
            age_ans: dossier.age_ans,
            majeur,
            sections: dossier.sections,
            resume,
            responsables,
            contacts,
            actions,
            alertes,
            masques: groupes.masques(),
            masquages: lecture.masquages,
            interdictions: lecture.interdictions,
            protections,
        }))
    }

    /// Chronologie de l'élève (PLT-07) : journal + événements, filtrés par les
    /// droits du lecteur, du plus récent au plus ancien.
    pub async fn chronologie_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
        limite: usize,
    ) -> Result<Vec<EntreeChronologie>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        // RP1-04 : la chronologie n'est lue que par le personnel qui suit l'élève.
        self.exiger_perimetre_prof(etab, actor, role, eleve_id).await?;
        if self
            .get_eleve_for_actor(etab, actor, role, eleve_id)
            .await?
            .is_none()
        {
            return Err(EntDbError::Forbidden);
        }
        let sections = self
            .dossier_sections_for_actor(etab, actor, role, eleve_id)
            .await?;
        let limite = limite.clamp(1, 500);
        let mut out: Vec<EntreeChronologie> = Vec::new();
        let evenements: Vec<(DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT e.created_at, e.type FROM ent_metier_event e
              WHERE e.etablissement_id = $1 AND e.eleve_id = $2
                -- Socle 13, lot D1 (DV-21) : un événement de la brique n'est montré à la famille que s'il le dit ;
                -- une observation retirée disparaît ; un élève retiré d'un incident, ou un incident absorbé par
                -- une fusion, ne laisse pas d'entrée (le fait reste sous l'incident qui l'a absorbé).
                AND NOT (e.aggregate = 'discipline' AND $3
                         AND COALESCE(e.payload->>'famille', 'false') <> 'true')
                AND NOT (e.type = 'discipline.observation_faite' AND EXISTS (
                        SELECT 1 FROM ent_dis_observation o
                         WHERE o.etablissement_id = e.etablissement_id AND o.id = e.aggregate_id
                           AND o.etat = 'retiree'))
                -- Contre-revue D1-D2 (E1) : pour la famille, un élève rattaché à un incident n'entre dans la
                -- chronologie qu'une fois un texte rédigé pour elle (pour l'élève ou pour tout l'incident).
                AND NOT (e.type = 'discipline.eleve_concerne' AND $3 AND NOT EXISTS (
                        SELECT 1 FROM ent_dis_texte_famille t
                         WHERE t.etablissement_id = e.etablissement_id
                           AND t.incident_id::text = e.payload->>'incident_id'
                           AND (t.implique_id IS NULL OR t.implique_id::text = e.payload->>'implique_id')))
                AND NOT (e.type = 'discipline.eleve_concerne' AND EXISTS (
                        SELECT 1 FROM ent_dis_implique i
                          JOIN ent_dis_incident n ON n.etablissement_id = i.etablissement_id AND n.id = i.incident_id
                         WHERE i.etablissement_id = e.etablissement_id
                           AND i.id::text = e.payload->>'implique_id'
                           AND (i.fin_le IS NOT NULL OR n.etat = 'fusionne')))
                -- Socle 13, lot D2 : une punition annulée (erreur) n'a pas existé pour la famille.
                AND NOT (e.aggregate = 'discipline' AND $3 AND EXISTS (
                        SELECT 1 FROM ent_dis_punition p
                         WHERE p.etablissement_id = e.etablissement_id AND p.id = e.aggregate_id
                           AND p.etat = 'annulee'))
                -- Socle 13, lot D3 : une procédure dont la sanction est effacée ne laisse plus de trace dans la
                -- chronologie (R511-13 IV) ; une sanction annulée (retrait, recours) n'a pas existé pour la famille.
                AND NOT (e.aggregate = 'discipline' AND EXISTS (
                        SELECT 1 FROM ent_dis_sanction s
                         WHERE s.etablissement_id = e.etablissement_id
                           AND (s.procedure_id = e.aggregate_id OR s.id = e.aggregate_id
                                OR s.procedure_id::text = e.payload->>'procedure_id'
                                -- Contre-revue D4 : événements de l'exécution (alternative, révocation) portant
                                -- la sanction dans leur charge.
                                OR s.id::text = e.payload->>'sanction_id')
                           AND (s.etat = 'effacee' OR ($3 AND s.etat = 'annulee'))))
              ORDER BY e.created_at DESC
              LIMIT 2000",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(matches!(parsed, Role::Parent | Role::Eleve))
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        for (quand, t) in evenements {
            if let Some((d, titre)) = classer_evenement(&t) {
                if domaine_visible(d, &sections, parsed) {
                    out.push(EntreeChronologie {
                        quand,
                        source: "evenement",
                        domaine: d.code(),
                        titre: titre.to_string(),
                    });
                }
            }
        }
        // Journal : mêmes règles que sa route (droit `journal.lire`, `peut_voir_vs`
        // pour les familles, entrées « visibles famille » seulement).
        match self
            .list_journal_eleve_for_actor(etab, actor, role, eleve_id, 200)
            .await
        {
            Ok(entrees) => {
                for e in entrees {
                    // Les entrées de ce module doublent leurs événements.
                    if e.domaine == "dossier" {
                        continue;
                    }
                    if let Some(d) = classer_journal(&e.domaine) {
                        if domaine_visible(d, &sections, parsed) {
                            out.push(EntreeChronologie {
                                quand: e.created_at,
                                source: "journal",
                                domaine: d.code(),
                                titre: e.libelle.chars().take(160).collect(),
                            });
                        }
                    }
                }
            }
            Err(EntDbError::Forbidden) => {}
            Err(e) => return Err(e),
        }
        out.sort_by_key(|a| std::cmp::Reverse(a.quand));
        out.truncate(limite);
        Ok(out)
    }

    // -- Personnes ---------------------------------------------------------

    /// Recherche de personnes (homonymes, e-mail, téléphone) : personnel habilité.
    pub async fn rechercher_personnes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        q: &str,
    ) -> Result<Vec<PersonneTrouvee>, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let q = q.trim();
        if q.chars().count() < 2 {
            return Ok(Vec::new());
        }
        let motif = format!("%{}%", q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let sql = format!(
            "SELECT {COLS_PERSONNE},
                    (SELECT count(*) FROM ent_eleve_lien l WHERE l.personne_id = p.id) AS nb_liens
               FROM ent_personne p
              WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL
                AND (p.nom ILIKE $2 OR p.prenom ILIKE $2 OR p.email ILIKE $2
                     OR (p.prenom || ' ' || p.nom) ILIKE $2 OR p.telephone ILIKE $2)
              ORDER BY lower(p.nom), lower(coalesce(p.prenom, '')), p.id
              LIMIT 50"
        );
        #[derive(sqlx::FromRow)]
        struct Row {
            #[sqlx(flatten)]
            personne: Personne,
            nb_liens: i64,
        }
        let rows = sqlx::query_as::<_, Row>(&sql)
            .bind(etab)
            .bind(motif)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
        // R-A18 : l'adresse (F2) d'une personne liée à un élève de l'agent est fermée.
        let ids: Vec<Uuid> = rows.iter().map(|r| r.personne.id).collect();
        let en_conflit = self.personnes_en_conflit(etab, actor, role, &ids).await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                let mut personne = r.personne;
                if en_conflit.contains(&personne.id) {
                    personne.adresse = None;
                }
                PersonneTrouvee {
                    personne,
                    nb_liens: r.nb_liens,
                }
            })
            .collect())
    }

    pub async fn get_personne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne_id: Uuid,
    ) -> Result<Personne, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let mut personne = {
            let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            personne_tx(&mut conn, etab, personne_id, false)
                .await?
                .ok_or(EntDbError::Domain(DomainError::NotFound))?
        };
        // R-A18 : adresse (F2) fermée pour un agent en conflit d'intérêts.
        if self
            .personnes_en_conflit(etab, actor, role, &[personne_id])
            .await?
            .contains(&personne_id)
        {
            personne.adresse = None;
        }
        Ok(personne)
    }

    /// DOS-03 : créer une personne (avec ou sans compte, sans e-mail possible).
    pub async fn creer_personne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        saisie: &PersonneSaisie,
    ) -> Result<Personne, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let s = saisie.normaliser()?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self.inserer_personne_tx(&mut tx, etab, &s, actor).await?;
        let p = personne_tx(&mut tx, etab, id, false)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        commit(tx).await?;
        Ok(p)
    }

    async fn inserer_personne_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        s: &PersonneSaisie,
        actor: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let id = Uuid::new_v4();
        // Les coordonnées et la première version de l'identité sont tracées par la base
        // (migrations 274 et 276) : elles portent ici l'auteur et la raison.
        attribuer_acteur_tx(conn, actor, "personnel", "changement_declare").await?;
        sqlx::query(
            "INSERT INTO ent_personne (id, etablissement_id, nom, prenom, civilite, email,
                                       telephone, telephone_2, adresse, source)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,'saisie')",
        )
        .bind(id)
        .bind(etab)
        .bind(&s.nom)
        .bind(&s.prenom)
        .bind(&s.civilite)
        .bind(&s.email)
        .bind(&s.telephone)
        .bind(&s.telephone_2)
        .bind(&s.adresse)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        journal_tx(
            conn,
            etab,
            None,
            "personne_creee",
            "Personne créée",
            json!({ "personne_id": id, "sans_email": s.email.is_none() }),
            false,
            actor,
        )
        .await?;
        publier_tx(
            conn,
            etab,
            types::PERSONNE_CREEE,
            AggregateKind::Personne,
            id,
            None,
            json!({ "personne_id": id }),
            actor,
        )
        .await?;
        Ok(id)
    }

    /// Modifier l'identité / les coordonnées d'une personne.
    pub async fn modifier_personne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne_id: Uuid,
        saisie: &PersonneSaisie,
    ) -> Result<Personne, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.exiger_pas_de_conflit_personne(etab, actor, role, personne_id).await?;
        let s = saisie.normaliser()?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant = personne_tx(&mut tx, etab, personne_id, true)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if avant.fusionnee_dans.is_some() {
            return Err(EntDbError::ConflitDossier("personne fusionnée dans une autre fiche"));
        }
        modifier_personne_tx(&mut tx, etab, actor, &avant, &s).await?;
        let p = personne_tx(&mut tx, etab, personne_id, false)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        commit(tx).await?;
        Ok(p)
    }

    /// Rattacher un compte existant de l'établissement à une personne
    /// (le compte doit être membre de l'établissement, profil parent).
    pub async fn rattacher_compte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne_id: Uuid,
        user_id: Uuid,
    ) -> Result<Personne, EntDbError> {
        self.rattacher_compte_confirme(etab, actor, role, personne_id, user_id, false)
            .await
    }

    /// RP2-04 : rattachement d'un compte, avec la confirmation explicite de la direction exigée
    /// pour une personne « ne pas solliciter ».
    pub async fn rattacher_compte_confirme(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne_id: Uuid,
        user_id: Uuid,
        confirmation_direction: bool,
    ) -> Result<Personne, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.exiger_pas_de_conflit_personne(etab, actor, role, personne_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_confirmation_ne_pas_solliciter(
            &mut tx,
            etab,
            actor,
            role,
            &[personne_id],
            confirmation_direction,
            "rattachement_compte",
            None,
        )
        .await?;
        let p = personne_tx(&mut tx, etab, personne_id, true)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if p.fusionnee_dans.is_some() || p.eleve_id.is_some() {
            return Err(EntDbError::ConflitDossier("cette fiche ne peut pas recevoir de compte"));
        }
        if p.user_id.is_some() {
            return Err(EntDbError::ConflitDossier("la personne a déjà un compte"));
        }
        let membre: Option<(String,)> = sqlx::query_as(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // Compte d'un autre établissement : indiscernable d'un compte inconnu.
        let Some((profil,)) = membre else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        if profil != Role::Parent.as_str() {
            return Err(invalide("seul un compte de responsable peut être rattaché"));
        }
        sqlx::query(
            "UPDATE ent_personne SET user_id = $3, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(personne_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "personne_compte_rattache",
            "Compte rattaché à une personne",
            json!({ "personne_id": personne_id }),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::PERSONNE_COMPTE_RATTACHE,
            AggregateKind::Personne,
            personne_id,
            None,
            json!({ "personne_id": personne_id }),
            actor,
        )
        .await?;
        let p = personne_tx(&mut tx, etab, personne_id, false)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        commit(tx).await?;
        Ok(p)
    }

    /// Fiche « personne » représentant l'élève lui-même (élève majeur : payeur,
    /// signataire). Créée une seule fois ; refusée pour un élève mineur.
    pub async fn personne_eleve_majeur_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Personne, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve_id).await?;
        let eleve = self.dossier_exiger_eleve(etab, actor, role, eleve_id).await?;
        if !self.eleve_est_majeur(etab, eleve_id, today_utc()).await? {
            return Err(invalide("l'élève n'est pas majeur (date de naissance)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existante: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existante {
            Some((id,)) => id,
            None => {
                let id = Uuid::new_v4();
                // Pas de compte sur cette fiche : l'élève agit avec son compte
                // élève ; la fiche ne sert qu'aux rôles « responsable » (payeur).
                sqlx::query(
                    "INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id, source)
                     VALUES ($1,$2,$3,$4,$5,'saisie')",
                )
                .bind(id)
                .bind(etab)
                .bind(&eleve.nom)
                .bind(&eleve.prenom)
                .bind(eleve_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                publier_tx(
                    &mut tx,
                    etab,
                    types::PERSONNE_CREEE,
                    AggregateKind::Personne,
                    id,
                    Some(eleve_id),
                    json!({ "personne_id": id, "eleve_majeur": true }),
                    actor,
                )
                .await?;
                id
            }
        };
        let p = personne_tx(&mut tx, etab, id, false)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        commit(tx).await?;
        Ok(p)
    }

    // -- Liens de responsabilité ------------------------------------------

    async fn exiger_foyer_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        foyer_id: Uuid,
    ) -> Result<(), EntDbError> {
        let ok: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_foyer WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(foyer_id)
                .fetch_optional(conn)
                .await
                .map_err(db)?;
        ok.map(|_| ()).ok_or(EntDbError::Domain(DomainError::ReferenceInconnue))
    }

    async fn responsable_par_lien(&self, etab: Uuid, lien_id: Uuid) -> Result<Responsable, EntDbError> {
        let eleve: Option<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lien_id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let Some((eleve_id,)) = eleve else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        self.responsables_bruts(etab, eleve_id)
            .await?
            .into_iter()
            .find(|r| r.lien_id == lien_id)
            .ok_or(EntDbError::Domain(DomainError::NotFound))
    }

    /// Modifier un lien (nature, autorité, garde, dates, droits fins, foyer).
    pub async fn modifier_lien_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien_id: Uuid,
        saisie: &LienSaisie,
    ) -> Result<Responsable, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let (lien, garde) = saisie.valider()?;
        let avant = self.responsable_par_lien(etab, lien_id).await?;
        self.exiger_pas_de_conflit(etab, actor, role, avant.eleve_id).await?;
        let soi_meme = avant.lien == LIEN_ELEVE_MAJEUR;
        if soi_meme != (lien == LIEN_ELEVE_MAJEUR) {
            return Err(invalide("lien réservé à l'élève majeur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (incoherent,): (bool,) = sqlx::query_as(
            "SELECT COALESCE(bool_or(qualite IS NOT NULL AND autorite_parentale <> $3), false)
               FROM ent_eleve_lien WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lien_id)
        .bind(saisie.autorite_parentale && !soi_meme)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if incoherent {
            return Err(EntDbError::ConflitDossier(
                "l'autorité de ce lien est fixée par une décision juridique : passer par une décision",
            ));
        }
        if let Some(f) = saisie.foyer_id {
            self.exiger_foyer_tx(&mut tx, etab, f).await?;
        }
        sqlx::query(
            "UPDATE ent_eleve_lien SET foyer_id = $3, lien = $4, autorite_parentale = $5,
                    garde = $6, date_debut = $7, date_fin = $8, peut_voir_notes = $9,
                    peut_voir_vs = $10, peut_justifier_absence = $11,
                    peut_autoriser_sorties = $12, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lien_id)
        .bind(saisie.foyer_id)
        .bind(&lien)
        .bind(saisie.autorite_parentale && !soi_meme)
        .bind(&garde)
        .bind(saisie.date_debut)
        .bind(saisie.date_fin)
        .bind(saisie.peut_voir_notes && !soi_meme)
        .bind(saisie.peut_voir_vs && !soi_meme)
        .bind(saisie.peut_justifier_absence && !soi_meme)
        .bind(saisie.peut_autoriser_sorties && !soi_meme)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let payload = json!({
            "lien_id": lien_id, "personne_id": avant.personne.id,
            "autorite_parentale": saisie.autorite_parentale && !soi_meme,
            "date_fin": saisie.date_fin,
            "droits": {
                "notes": saisie.peut_voir_notes && !soi_meme, "vs": saisie.peut_voir_vs && !soi_meme,
                "justifier": saisie.peut_justifier_absence && !soi_meme,
                "sorties": saisie.peut_autoriser_sorties && !soi_meme,
            }
        });
        journal_tx(
            &mut tx,
            etab,
            Some(avant.eleve_id),
            "lien_modifie",
            "Lien d'un responsable modifié",
            payload.clone(),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::ELEVE_LIEN_UPDATED,
            AggregateKind::Eleve,
            avant.eleve_id,
            Some(avant.eleve_id),
            payload,
            actor,
        )
        .await?;
        commit(tx).await?;
        let r = self.responsable_par_lien(etab, lien_id).await?;
        self.minimiser_pour_acteur(etab, actor, role, r).await
    }

    /// DOS-06 ★ : suspendre le lien d'un responsable (décision de justice).
    /// Effet immédiat : tous les contrôles famille lisent les liens actifs.
    pub async fn suspendre_lien_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien_id: Uuid,
        motif: &str,
        reference: Option<&str>,
    ) -> Result<Responsable, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::LiensSuspendre)
            .await?;
        let motif = motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 500 {
            return Err(invalide("motif de suspension obligatoire (3 à 500 caractères)"));
        }
        let reference = reference
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .map(|r| r.chars().take(120).collect::<String>());
        let avant = self.responsable_par_lien(etab, lien_id).await?;
        self.exiger_pas_de_conflit(etab, actor, role, avant.eleve_id).await?;
        if avant.suspendu_le.is_some() {
            return Err(EntDbError::ConflitDossier("lien déjà suspendu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_eleve_lien SET suspendu_le = now(), suspendu_par = $3,
                    suspension_motif = $4, suspension_reference = $5, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2 AND suspendu_le IS NULL",
        )
        .bind(etab)
        .bind(lien_id)
        .bind(actor)
        .bind(motif)
        .bind(&reference)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Le motif reste dans la table (accès restreint) ; ni journal visible
        // famille ni événement ne le recopient (règle 3 de la toile).
        let payload = json!({ "lien_id": lien_id, "personne_id": avant.personne.id });
        journal_tx(
            &mut tx,
            etab,
            Some(avant.eleve_id),
            "lien_suspendu",
            "Lien d'un responsable suspendu",
            json!({ "lien_id": lien_id, "personne_id": avant.personne.id, "reference": reference }),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::LIEN_SUSPENDU,
            AggregateKind::Eleve,
            avant.eleve_id,
            Some(avant.eleve_id),
            payload,
            actor,
        )
        .await?;
        commit(tx).await?;
        let r = self.responsable_par_lien(etab, lien_id).await?;
        self.minimiser_pour_acteur(etab, actor, role, r).await
    }

    /// Rétablir un lien suspendu.
    pub async fn retablir_lien_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lien_id: Uuid,
    ) -> Result<Responsable, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::LiensSuspendre)
            .await?;
        let avant = self.responsable_par_lien(etab, lien_id).await?;
        self.exiger_pas_de_conflit(etab, actor, role, avant.eleve_id).await?;
        if avant.suspendu_le.is_none() {
            return Err(EntDbError::ConflitDossier("lien non suspendu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_eleve_lien SET suspendu_le = NULL, suspendu_par = NULL,
                    suspension_motif = NULL, suspension_reference = NULL, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lien_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let payload = json!({ "lien_id": lien_id, "personne_id": avant.personne.id });
        journal_tx(
            &mut tx,
            etab,
            Some(avant.eleve_id),
            "lien_retabli",
            "Lien d'un responsable rétabli",
            payload.clone(),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::LIEN_RETABLI,
            AggregateKind::Eleve,
            avant.eleve_id,
            Some(avant.eleve_id),
            payload,
            actor,
        )
        .await?;
        commit(tx).await?;
        let r = self.responsable_par_lien(etab, lien_id).await?;
        self.minimiser_pour_acteur(etab, actor, role, r).await
    }

    // -- Contacts d'urgence -------------------------------------------------

    /// DOS-08 : ajouter un contact. Personnel habilité → contact validé ;
    /// responsable actif de l'élève → proposition (nouvelle personne seulement),
    /// à valider par l'établissement.
    pub async fn ajouter_contact_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
        saisie: &ContactSaisie,
    ) -> Result<ContactUrgence, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let mut declarant: Option<Uuid> = None;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let proposition = if parsed == Role::Parent {
            let Some(lien) = self.lien_parent_eleve(etab, actor, eleve_id).await? else {
                return Err(EntDbError::Forbidden);
            };
            if saisie.personne_id.is_some() {
                // Un responsable ne parcourt pas les personnes de l'établissement.
                return Err(EntDbError::Forbidden);
            }
            // A1 : le contact est rattaché à son déclarant (droit d'accès sans les données de l'autre).
            let (pid,): (Uuid,) = sqlx::query_as(
                "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(lien.id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            declarant = Some(pid);
            true
        } else {
            self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
                .await?;
            self.exiger_pas_de_conflit(etab, actor, role, eleve_id).await?;
            false
        };
        self.dossier_exiger_eleve(etab, actor, role, eleve_id).await?;
        let relation = saisie.relation.trim();
        if relation.is_empty() || relation.chars().count() > 60 {
            return Err(invalide("relation avec l'élève obligatoire (60 caractères au plus)"));
        }
        if !(1..=20).contains(&saisie.ordre) {
            return Err(invalide("ordre d'appel entre 1 et 20"));
        }
        let commentaire = opt(&saisie.commentaire);
        if commentaire.as_ref().is_some_and(|c| c.chars().count() > 500) {
            return Err(invalide("commentaire trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let personne_id = match (&saisie.personne_id, &saisie.nouvelle_personne) {
            (Some(id), None) => {
                let p = personne_tx(&mut tx, etab, *id, true)
                    .await?
                    .ok_or(EntDbError::Domain(DomainError::NotFound))?;
                if p.fusionnee_dans.is_some() {
                    return Err(EntDbError::ConflitDossier("personne fusionnée dans une autre fiche"));
                }
                *id
            }
            (None, Some(n)) => {
                let s = n.normaliser()?;
                if s.telephone.is_none() && s.telephone_2.is_none() {
                    return Err(invalide("un contact d'urgence doit avoir un téléphone"));
                }
                self.inserer_personne_tx(&mut tx, etab, &s, actor).await?
            }
            _ => return Err(invalide("indiquer une personne existante ou une nouvelle personne")),
        };
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_eleve_contact_urgence (id, etablissement_id, eleve_id, personne_id,
                    relation, ordre, peut_recuperer, statut, commentaire, declare_par_personne_id, jours_recuperation)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(personne_id)
        .bind(relation)
        .bind(saisie.ordre)
        .bind(saisie.peut_recuperer)
        .bind(if proposition { "propose" } else { "valide" })
        .bind(&commentaire)
        .bind(declarant)
        .bind(jours_valides(&saisie.jours_recuperation)?)
        .execute(&mut *tx)
        .await;
        if let Err(e) = r {
            let d = map_sqlx("dossier_personnes", e);
            return Err(if d == DomainError::Conflit {
                EntDbError::ConflitDossier("cette personne est déjà un contact de l'élève")
            } else {
                EntDbError::Domain(d)
            });
        }
        self.trace_contacts_tx(&mut tx, etab, eleve_id, "contact_ajoute", id, actor)
            .await?;
        commit(tx).await?;
        self.contacts_bruts(etab, eleve_id)
            .await?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or(EntDbError::Domain(DomainError::NotFound))
    }

    async fn trace_contacts_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        eleve_id: Uuid,
        action: &str,
        contact_id: Uuid,
        actor: Uuid,
    ) -> Result<(), EntDbError> {
        let payload = json!({ "contact_id": contact_id, "action": action });
        journal_tx(
            conn,
            etab,
            Some(eleve_id),
            action,
            "Contacts d'urgence modifiés",
            payload.clone(),
            false,
            actor,
        )
        .await?;
        publier_tx(
            conn,
            etab,
            types::ELEVE_CONTACTS_URGENCE_CHANGES,
            AggregateKind::Eleve,
            eleve_id,
            Some(eleve_id),
            payload,
            actor,
        )
        .await
    }

    /// Valider un contact proposé par un responsable.
    pub async fn valider_contact_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contact_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let row: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_eleve_contact_urgence SET statut = 'valide', updated_at = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'propose'
              RETURNING eleve_id",
        )
        .bind(etab)
        .bind(contact_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve_id,)) = row else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        // R-A18 : la transaction est abandonnée (rien n'est écrit) si l'agent est en conflit.
        self.exiger_pas_de_conflit(etab, actor, role, eleve_id).await?;
        self.trace_contacts_tx(&mut tx, etab, eleve_id, "contact_valide", contact_id, actor)
            .await?;
        commit(tx).await
    }

    /// Retirer un contact d'urgence (la personne reste).
    pub async fn retirer_contact_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contact_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let row: Option<(Uuid,)> = sqlx::query_as(
            "DELETE FROM ent_eleve_contact_urgence WHERE etablissement_id = $1 AND id = $2
              RETURNING eleve_id",
        )
        .bind(etab)
        .bind(contact_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve_id,)) = row else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        // R-A18 : la transaction est abandonnée (rien n'est écrit) si l'agent est en conflit.
        self.exiger_pas_de_conflit(etab, actor, role, eleve_id).await?;
        self.trace_contacts_tx(&mut tx, etab, eleve_id, "contact_retire", contact_id, actor)
            .await?;
        commit(tx).await
    }

    // -- Fusion réversible --------------------------------------------------

    /// DOS-15 (personnes) ★ : absorber `source` dans `cible`. Les liens et
    /// contacts de la source passent à la cible ; en cas de doublon (même élève),
    /// celui de la source est retiré et conservé dans l'instantané. Le compte de
    /// la source passe à la cible si celle-ci n'en a pas ; deux comptes
    /// différents → refus (pas de fusion de comptes, D-013).
    pub async fn fusionner_personnes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        source_id: Uuid,
        cible_id: Uuid,
        motif: &str,
    ) -> Result<FusionPersonne, EntDbError> {
        self.fusionner_personnes_confirme(etab, actor, role, source_id, cible_id, motif, false)
            .await
    }

    /// RP2-04 : fusion, avec la confirmation explicite de la direction exigée si l'une des deux
    /// fiches est « ne pas solliciter » (la fusion peut lui ouvrir l'accès aux enfants).
    #[allow(clippy::too_many_arguments)]
    pub async fn fusionner_personnes_confirme(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        source_id: Uuid,
        cible_id: Uuid,
        motif: &str,
        confirmation_direction: bool,
    ) -> Result<FusionPersonne, EntDbError> {
        self.fusionner_personnes_interne(
            etab,
            actor,
            role,
            source_id,
            cible_id,
            motif,
            confirmation_direction,
            false,
        )
        .await
    }

    /// Fusion de personnes. `agents_geres` : l'appelant (fusion d'agents, socle 6) fusionne lui-même
    /// les deux agents ; sinon deux agents refusent la fusion et un seul (côté source) suit la
    /// personne conservée.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn fusionner_personnes_interne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        source_id: Uuid,
        cible_id: Uuid,
        motif: &str,
        confirmation_direction: bool,
        agents_geres: bool,
    ) -> Result<FusionPersonne, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesFusionner)
            .await?;
        let motif = motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 500 {
            return Err(invalide("motif de fusion obligatoire (3 à 500 caractères)"));
        }
        if source_id == cible_id {
            return Err(invalide("une personne ne se fusionne pas avec elle-même"));
        }
        // R-A18 : fusionner des fiches liées à un élève de l'agent modifie son dossier.
        self.exiger_pas_de_conflit_personne(etab, actor, role, source_id).await?;
        self.exiger_pas_de_conflit_personne(etab, actor, role, cible_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_confirmation_ne_pas_solliciter(
            &mut tx,
            etab,
            actor,
            role,
            &[source_id, cible_id],
            confirmation_direction,
            "fusion_personnes",
            None,
        )
        .await?;
        // Verrous dans un ordre stable (pas d'interblocage entre deux fusions croisées).
        let (a, b) = if source_id < cible_id {
            (source_id, cible_id)
        } else {
            (cible_id, source_id)
        };
        let pa = personne_tx(&mut tx, etab, a, true).await?;
        let pb = personne_tx(&mut tx, etab, b, true).await?;
        let (Some(pa), Some(pb)) = (pa, pb) else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        let (source, cible) = if pa.id == source_id { (pa, pb) } else { (pb, pa) };
        if source.fusionnee_dans.is_some() || cible.fusionnee_dans.is_some() {
            return Err(EntDbError::ConflitDossier("une des personnes est déjà fusionnée"));
        }
        if source.eleve_id.is_some() || cible.eleve_id.is_some() {
            return Err(EntDbError::ConflitDossier("la fiche d'un élève ne se fusionne pas"));
        }
        if let (Some(u1), Some(u2)) = (source.user_id, cible.user_id) {
            if u1 != u2 {
                return Err(EntDbError::ConflitDossier(
                    "deux comptes différents : pas de fusion de comptes",
                ));
            }
        }
        // Socle 6 : un agent suit sa personne. Deux agents → fusion des agents (commande dédiée) ;
        // un seul, côté source → rattaché à la personne conservée (défusion : remis en place).
        let agent_source: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_agent WHERE etablissement_id = $1 AND personne_id = $2",
        )
        .bind(etab)
        .bind(source.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let agent_cible: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_agent WHERE etablissement_id = $1 AND personne_id = $2",
        )
        .bind(etab)
        .bind(cible.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if agent_source.is_some() && agent_cible.is_some() && !agents_geres {
            return Err(EntDbError::ConflitDossier(
                "les deux fiches sont des agents : fusionner les agents depuis les personnels",
            ));
        }
        let mut agent_deplace: Option<Uuid> = None;
        if let (Some((a,)), None, false) = (agent_source, agent_cible, agents_geres) {
            sqlx::query(
                "UPDATE ent_agent SET personne_id = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a)
            .bind(cible.id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            agent_deplace = Some(a);
        }
        let compte_transfere = source.user_id.filter(|_| cible.user_id.is_none());
        if let Some(u) = compte_transfere {
            sqlx::query(
                "UPDATE ent_personne SET user_id = NULL, updated_at = now() \
                  WHERE id = $1 AND etablissement_id = $2",
            )
                .bind(source.id)
                .bind(etab)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE ent_personne SET user_id = $2, updated_at = now() \
                  WHERE id = $1 AND etablissement_id = $3",
            )
                .bind(cible.id)
                .bind(u)
                .bind(etab)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        // Liens : doublons (même élève) retirés et copiés tels quels dans la table de fusion
        // (D-036 : copie typée, colonne pour colonne), autres déplacés. La clé étrangère vers la
        // fusion est différée : la ligne de fusion est écrite en fin de transaction.
        // Un lien en doublon qui porte des décisions juridiques (A4a, ajout seul) ne peut pas disparaître : la fusion attend.
        let (decisions,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien l JOIN ent_eleve_lien_decision d
                              ON d.etablissement_id = l.etablissement_id AND d.lien_id = l.id
                             WHERE l.etablissement_id = $1 AND l.personne_id = $2
                               AND EXISTS (SELECT 1 FROM ent_eleve_lien c
                                            WHERE c.etablissement_id = l.etablissement_id
                                              AND c.eleve_id = l.eleve_id AND c.personne_id = $3))",
        )
        .bind(etab)
        .bind(source.id)
        .bind(cible.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if decisions {
            return Err(EntDbError::ConflitDossier(
                "fusion impossible : un lien en doublon porte des décisions juridiques, à traiter d'abord",
            ));
        }
        // Une rubrique fermée sur le lien qui disparaît se rouvrirait par la fusion, ou par son annulation. De même, un compte
        // de payeur propre à la fiche absorbée resterait sans titulaire.
        let (fermees,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien l
                              JOIN ent_eleve_lien_droit d ON d.etablissement_id = l.etablissement_id AND d.lien_id = l.id
                              JOIN ent_eleve_lien c ON c.etablissement_id = l.etablissement_id AND c.eleve_id = l.eleve_id
                                                   AND c.personne_id = $3
                             WHERE l.etablissement_id = $1 AND l.personne_id = $2 AND NOT d.accorde
                               AND d.motif <> $4)
                 OR EXISTS (SELECT 1 FROM ent_eleve_lien l
                              JOIN ent_eleve_lien_finance fi ON fi.etablissement_id = l.etablissement_id AND fi.lien_id = l.id
                             WHERE l.etablissement_id = $1 AND l.personne_id = $2)",
        )
        .bind(etab)
        .bind(source.id)
        .bind(cible.id)
        .bind(MOTIF_DROITS_FERMES_IMPORT)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if fermees {
            return Err(EntDbError::ConflitDossier(
                "fusion impossible : la fiche en double porte un réglage (rubrique fermée, « paie seul » ou partage des données financières) ; \
                 le reporter sur la fiche conservée, puis le retirer ici",
            ));
        }
        // Identifiants officiels et demandes en attente ne suivent pas (encore) la fusion : la refuser
        // plutôt que les laisser orphelins sur la fiche absorbée.
        let orphelins: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_personne_identifiant
                             WHERE etablissement_id = $1 AND personne_id = $2 AND revoque_le IS NULL)
                 OR EXISTS (SELECT 1 FROM ent_dossier_proposition
                             WHERE etablissement_id = $1 AND personne_id = $2 AND statut = 'en_attente')",
        )
        .bind(etab)
        .bind(source.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if orphelins {
            return Err(EntDbError::ConflitDossier(
                "fusion impossible : la fiche en double porte un identifiant officiel ou une demande en attente ; \
                 traiter la demande, ou retirer l'identifiant pour le reporter sur la fiche conservée",
            ));
        }
        let fusion_id = Uuid::new_v4();
        let liens_supprimes: Vec<(Uuid,)> = sqlx::query_as(
            "WITH sup AS (
                 DELETE FROM ent_eleve_lien l
                  WHERE l.etablissement_id = $1 AND l.personne_id = $2
                    AND EXISTS (SELECT 1 FROM ent_eleve_lien c
                                 WHERE c.etablissement_id = l.etablissement_id
                                   AND c.eleve_id = l.eleve_id AND c.personne_id = $3)
                  RETURNING l.*)
             INSERT INTO ent_personne_fusion_lien_supprime
                 (fusion_id, etablissement_id, id, eleve_id, user_id, foyer_id, lien, peut_voir_notes,
                  peut_voir_vs, peut_justifier_absence, created_at, peut_autoriser_sorties, est_payeur,
                  part_paiement, personne_id, autorite_parentale, garde, date_debut, date_fin, suspendu_le,
                  suspendu_par, suspension_motif, suspension_reference, updated_at, qualite)
             SELECT $4, s.etablissement_id, s.id, s.eleve_id, s.user_id, s.foyer_id, s.lien, s.peut_voir_notes,
                    s.peut_voir_vs, s.peut_justifier_absence, s.created_at, s.peut_autoriser_sorties, s.est_payeur,
                    s.part_paiement, s.personne_id, s.autorite_parentale, s.garde, s.date_debut, s.date_fin,
                    s.suspendu_le, s.suspendu_par, s.suspension_motif, s.suspension_reference, s.updated_at, s.qualite
               FROM sup s
             RETURNING eleve_id",
        )
        .bind(etab)
        .bind(source.id)
        .bind(cible.id)
        .bind(fusion_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let liens_deplaces: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_eleve_lien SET personne_id = $3, updated_at = now()
              WHERE etablissement_id = $1 AND personne_id = $2
              RETURNING id, eleve_id",
        )
        .bind(etab)
        .bind(source.id)
        .bind(cible.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let _contacts_supprimes: Vec<(Uuid,)> = sqlx::query_as(
            "WITH sup AS (
                 DELETE FROM ent_eleve_contact_urgence c
                  WHERE c.etablissement_id = $1 AND c.personne_id = $2
                    AND EXISTS (SELECT 1 FROM ent_eleve_contact_urgence d
                                 WHERE d.etablissement_id = c.etablissement_id
                                   AND d.eleve_id = c.eleve_id AND d.personne_id = $3)
                  RETURNING c.*)
             INSERT INTO ent_personne_fusion_contact_supprime
                 (fusion_id, etablissement_id, id, eleve_id, personne_id, relation, ordre, peut_recuperer,
                  statut, commentaire, created_at, updated_at, declare_par_personne_id, jours_recuperation)
             SELECT $4, s.etablissement_id, s.id, s.eleve_id, s.personne_id, s.relation, s.ordre,
                    s.peut_recuperer, s.statut, s.commentaire, s.created_at, s.updated_at,
                    s.declare_par_personne_id, s.jours_recuperation
               FROM sup s
             RETURNING id",
        )
        .bind(etab)
        .bind(source.id)
        .bind(cible.id)
        .bind(fusion_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let contacts_deplaces: Vec<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_eleve_contact_urgence SET personne_id = $3, updated_at = now()
              WHERE etablissement_id = $1 AND personne_id = $2
              RETURNING id",
        )
        .bind(etab)
        .bind(source.id)
        .bind(cible.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // La profession saisie sur la fiche absorbée suit, sauf si la fiche conservée en a déjà une.
        sqlx::query(
            "INSERT INTO ent_personne_pcs (etablissement_id, personne_id, code, profession, saisi_par, saisi_le)
             SELECT etablissement_id, $3, code, profession, saisi_par, saisi_le FROM ent_personne_pcs
              WHERE etablissement_id = $1 AND personne_id = $2
             ON CONFLICT (etablissement_id, personne_id) DO NOTHING",
        )
        .bind(etab)
        .bind(source.id)
        .bind(cible.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_personne SET fusionnee_dans = $2, updated_at = now() \
              WHERE id = $1 AND etablissement_id = $3",
        )
        .bind(source.id)
        .bind(cible.id)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Socle 4, A8 : la fiche de rentrée garde sa personne d'origine, sa tâche suit la personne conservée.
        crate::fiche_rentree::realigner_apres_fusion_tx(
            &mut tx,
            etab,
            source.id,
            actor,
            Utc::now(),
        )
        .await?;
        let mut eleves: Vec<Uuid> = liens_supprimes
            .iter()
            .map(|(e,)| *e)
            .chain(liens_deplaces.iter().map(|(_, e)| *e))
            .collect();
        eleves.sort();
        eleves.dedup();
        for e in &eleves {
            verifier_parts_tx(&mut tx, etab, *e).await?;
        }
        sqlx::query(
            "INSERT INTO ent_personne_fusion (id, etablissement_id, source_id, cible_id,
                    compte_transfere, agent_deplace, agents_fusionnes, detail_normalise, motif, fusionne_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,true,$8,$9)",
        )
        .bind(fusion_id)
        .bind(etab)
        .bind(source.id)
        .bind(cible.id)
        .bind(compte_transfere)
        .bind(agent_deplace)
        .bind(agents_geres)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Liens et contacts déplacés (identifiants) : nécessaires pour les remettre à la source.
        for (nature, ids) in [
            ("lien", liens_deplaces.iter().map(|(id, _)| *id).collect::<Vec<_>>()),
            ("contact_urgence", contacts_deplaces.iter().map(|(id,)| *id).collect::<Vec<_>>()),
        ] {
            for objet_id in ids {
                sqlx::query(
                    "INSERT INTO ent_personne_fusion_objet (id, etablissement_id, fusion_id, nature, objet_id)
                     VALUES ($1,$2,$3,$4,$5)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(fusion_id)
                .bind(nature)
                .bind(objet_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        let payload = json!({ "fusion_id": fusion_id, "source_id": source.id, "cible_id": cible.id });
        journal_tx(
            &mut tx,
            etab,
            None,
            "personnes_fusionnees",
            "Personnes en doublon fusionnées",
            payload.clone(),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::PERSONNE_FUSIONNEE,
            AggregateKind::Personne,
            cible.id,
            None,
            payload,
            actor,
        )
        .await?;
        let f = fusion_tx(&mut tx, etab, fusion_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(f)
    }

    /// Annuler une fusion (≤ 30 jours) : restaure exactement l'état de la source.
    pub async fn defusionner_personnes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fusion_id: Uuid,
    ) -> Result<FusionPersonne, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesFusionner)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let liees: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT source_id, cible_id FROM ent_personne_fusion WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(fusion_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((s, c)) = liees {
            self.exiger_pas_de_conflit_personne(etab, actor, role, s).await?;
            self.exiger_pas_de_conflit_personne(etab, actor, role, c).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type LigneDefusion = (Uuid, Uuid, Option<Uuid>, Option<Uuid>, bool, DateTime<Utc>, Option<DateTime<Utc>>);
        let row: Option<LigneDefusion> =
            sqlx::query_as(
                "SELECT source_id, cible_id, compte_transfere, agent_deplace, agents_fusionnes, fusionne_le, annule_le
                   FROM ent_personne_fusion WHERE etablissement_id = $1 AND id = $2
                  FOR UPDATE",
            )
            .bind(etab)
            .bind(fusion_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let Some((source_id, cible_id, compte_transfere, agent_deplace, agents_fusionnes, fusionne_le, annule_le)) = row else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        if annule_le.is_some() {
            return Err(EntDbError::ConflitDossier("fusion déjà annulée"));
        }
        if agents_fusionnes {
            return Err(EntDbError::ConflitDossier(
                "fusion liée à une fusion d'agents : non annulable depuis les personnes",
            ));
        }
        if Utc::now() - fusionne_le > Duration::days(DELAI_DEFUSION_JOURS) {
            return Err(EntDbError::ConflitDossier("délai d'annulation de la fusion dépassé"));
        }
        let (a, b) = if source_id < cible_id {
            (source_id, cible_id)
        } else {
            (cible_id, source_id)
        };
        personne_tx(&mut tx, etab, a, true).await?;
        personne_tx(&mut tx, etab, b, true).await?;
        let cible = personne_tx(&mut tx, etab, cible_id, false)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let objets = |nature: &'static str| {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT objet_id FROM ent_personne_fusion_objet
                  WHERE etablissement_id = $1 AND fusion_id = $2 AND nature = $3",
            )
            .bind(etab)
            .bind(fusion_id)
            .bind(nature)
        };
        let liens_deplaces: Vec<Uuid> = objets("lien").fetch_all(&mut *tx).await.map_err(db)?;
        let contacts_deplaces: Vec<Uuid> = objets("contact_urgence").fetch_all(&mut *tx).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_personne SET fusionnee_dans = NULL, updated_at = now() \
              WHERE id = $1 AND etablissement_id = $2",
        )
        .bind(source_id)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Socle 6 : l'agent rattaché à la personne conservée à la fusion revient à la source.
        if let Some(a) = agent_deplace {
            sqlx::query(
                "UPDATE ent_agent SET personne_id = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a)
            .bind(source_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if let Some(u) = compte_transfere {
            if cible.user_id != Some(u) {
                return Err(EntDbError::ConflitDossier("le compte de la fiche a changé depuis la fusion"));
            }
            sqlx::query(
                "UPDATE ent_personne SET user_id = NULL, updated_at = now() \
                  WHERE id = $1 AND etablissement_id = $2",
            )
                .bind(cible_id)
                .bind(etab)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE ent_personne SET user_id = $2, updated_at = now() \
                  WHERE id = $1 AND etablissement_id = $3",
            )
                .bind(source_id)
                .bind(u)
                .bind(etab)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let mut eleves: Vec<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_eleve_lien SET personne_id = $3, updated_at = now()
              WHERE etablissement_id = $1 AND personne_id = $2 AND id = ANY($4)
              RETURNING eleve_id",
        )
        .bind(etab)
        .bind(cible_id)
        .bind(source_id)
        .bind(&liens_deplaces)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Liens supprimés à la fusion : recréés à l'identique depuis la copie typée.
        let restaures: Result<Vec<(Uuid,)>, _> = sqlx::query_as(
            "INSERT INTO ent_eleve_lien
                 (id, etablissement_id, eleve_id, user_id, foyer_id, lien, peut_voir_notes, peut_voir_vs,
                  peut_justifier_absence, created_at, peut_autoriser_sorties, est_payeur, part_paiement,
                  personne_id, autorite_parentale, garde, date_debut, date_fin, suspendu_le, suspendu_par,
                  suspension_motif, suspension_reference, updated_at, qualite)
             SELECT s.id, s.etablissement_id, s.eleve_id, s.user_id, s.foyer_id, s.lien, s.peut_voir_notes,
                    s.peut_voir_vs, s.peut_justifier_absence, s.created_at, s.peut_autoriser_sorties,
                    s.est_payeur, s.part_paiement, s.personne_id, s.autorite_parentale, s.garde, s.date_debut,
                    s.date_fin, s.suspendu_le, s.suspendu_par, s.suspension_motif, s.suspension_reference,
                    s.updated_at, s.qualite
               FROM ent_personne_fusion_lien_supprime s
              WHERE s.etablissement_id = $1 AND s.fusion_id = $2
             RETURNING eleve_id",
        )
        .bind(etab)
        .bind(fusion_id)
        .fetch_all(&mut *tx)
        .await;
        match restaures {
            Ok(v) => eleves.extend(v),
            Err(e) => {
                let d = map_sqlx("dossier_personnes", e);
                return Err(if d == DomainError::Conflit {
                    EntDbError::ConflitDossier("un lien restauré existe déjà")
                } else {
                    EntDbError::Domain(d)
                });
            }
        }
        // Fiche de rentrée : après le retour des liens, que la tâche relit.
        crate::fiche_rentree::realigner_apres_fusion_tx(
            &mut tx,
            etab,
            source_id,
            actor,
            Utc::now(),
        )
        .await?;
        sqlx::query(
            "UPDATE ent_eleve_contact_urgence SET personne_id = $3, updated_at = now()
              WHERE etablissement_id = $1 AND personne_id = $2 AND id = ANY($4)",
        )
        .bind(etab)
        .bind(cible_id)
        .bind(source_id)
        .bind(&contacts_deplaces)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Contacts supprimés à la fusion : recréés à l'identique depuis la copie typée.
        sqlx::query(
            "INSERT INTO ent_eleve_contact_urgence
                 (id, etablissement_id, eleve_id, personne_id, relation, ordre, peut_recuperer, statut,
                  commentaire, created_at, updated_at, declare_par_personne_id, jours_recuperation)
             SELECT s.id, s.etablissement_id, s.eleve_id, s.personne_id, s.relation, s.ordre, s.peut_recuperer,
                    s.statut, s.commentaire, s.created_at, s.updated_at, s.declare_par_personne_id,
                    s.jours_recuperation
               FROM ent_personne_fusion_contact_supprime s
              WHERE s.etablissement_id = $1 AND s.fusion_id = $2",
        )
        .bind(etab)
        .bind(fusion_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| match map_sqlx("dossier_personnes", e) {
            DomainError::Conflit => EntDbError::ConflitDossier("un contact restauré existe déjà"),
            d => EntDbError::Domain(d),
        })?;
        eleves.sort();
        eleves.dedup();
        for (e,) in &eleves {
            verifier_parts_tx(&mut tx, etab, *e).await?;
        }
        sqlx::query(
            "UPDATE ent_personne_fusion SET annule_le = now(), annule_par = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(fusion_id)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let payload = json!({ "fusion_id": fusion_id, "source_id": source_id, "cible_id": cible_id });
        journal_tx(
            &mut tx,
            etab,
            None,
            "personnes_defusionnees",
            "Fusion de personnes annulée",
            payload.clone(),
            false,
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::PERSONNE_DEFUSIONNEE,
            AggregateKind::Personne,
            source_id,
            None,
            payload,
            actor,
        )
        .await?;
        let f = fusion_tx(&mut tx, etab, fusion_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(f)
    }

    /// Fusions récentes de l'établissement (annulables ou non).
    pub async fn list_fusions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<FusionPersonne>, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesFusionner)
            .await?;
        sqlx::query_as::<_, FusionPersonne>(
            "SELECT id, source_id, cible_id, motif, fusionne_le, annule_le
               FROM ent_personne_fusion WHERE etablissement_id = $1
              ORDER BY fusionne_le DESC, id LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)
    }
}

async fn fusion_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<FusionPersonne, EntDbError> {
    sqlx::query_as::<_, FusionPersonne>(
        "SELECT id, source_id, cible_id, motif, fusionne_le, annule_le
           FROM ent_personne_fusion WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Relais de communication d'une famille (ADM-85) : une information, jamais un droit.
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct RelaisCommunication {
    pub id: Uuid,
    pub nom: String,
    pub telephone: Option<String>,
    pub langue: Option<String>,
    pub mineur: bool,
}

impl PgEnt {
    /// Lecture : qui lit les contacts de l'élève côté administration (les familles ne le voient pas).
    pub async fn relais_eleve_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, eleve_id: Uuid) -> Result<Vec<RelaisCommunication>, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer).await?;
        self.exiger_eleve_visible(etab, actor, role, eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id, nom, telephone, langue, mineur FROM ent_eleve_relais
              WHERE etablissement_id = $1 AND eleve_id = $2 AND retire_le IS NULL ORDER BY cree_le",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn relais_declarer_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, eleve_id: Uuid, nom: &str,
        telephone: Option<&str>, langue: Option<&str>, mineur: bool) -> Result<Uuid, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer).await?;
        self.exiger_eleve_visible(etab, actor, role, eleve_id).await?;
        let propre = |v: Option<&str>, max: usize| v.map(str::trim).filter(|v| !v.is_empty()).map(|v| v.chars().take(max).collect::<String>());
        let nom = nom.trim();
        if !(2..=120).contains(&nom.chars().count()) {
            return Err(invalide("Le nom du relais est requis."));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_eleve_relais (id, etablissement_id, eleve_id, nom, telephone, langue, mineur, cree_par)
             SELECT $1, $2, e.id, $4, $5, $6, $7, $8 FROM ent_eleve e WHERE e.etablissement_id = $2 AND e.id = $3",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(nom)
        .bind(propre(telephone, 30))
        .bind(propre(langue, 60))
        .bind(mineur)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn relais_retirer_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, eleve_id: Uuid, id: Uuid) -> Result<(), EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer).await?;
        self.exiger_eleve_visible(etab, actor, role, eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_eleve_relais SET retire_le = now() WHERE etablissement_id = $1 AND eleve_id = $2 AND id = $3 AND retire_le IS NULL")
            .bind(etab)
            .bind(eleve_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sections(tout: bool) -> DossierSections {
        DossierSections {
            identite: true,
            scolarite: true,
            famille: tout,
            options: tout,
            notes: tout,
            vs: tout,
            documents: tout,
            dispositifs: tout,
            repas: tout,
            bourses: tout,
            continuum: tout,
        }
    }

    #[test]
    fn chronologie_liste_blanche_et_titres_neutres() {
        assert_eq!(classer_evenement("type.inconnu"), None);
        assert_eq!(classer_evenement(types::MAIL_ENVOYE), None);
        let (d, t) = classer_evenement(types::INFIRMERIE_PASSAGE).unwrap();
        assert_eq!(d, DomaineChrono::Sante);
        assert!(!t.contains('{'));
        assert_eq!(classer_evenement(types::LIEN_SUSPENDU).unwrap().0, DomaineChrono::Dossier);
    }

    #[test]
    fn sante_et_psy_reserves_a_leur_metier() {
        let s = sections(true);
        for r in [Role::Direction, Role::Cpe, Role::Prof, Role::Parent, Role::Admin] {
            assert!(!domaine_visible(DomaineChrono::Sante, &s, r), "{r:?}");
            assert!(!domaine_visible(DomaineChrono::Psy, &s, r), "{r:?}");
        }
        assert!(domaine_visible(DomaineChrono::Sante, &s, Role::Infirmerie));
        assert!(domaine_visible(DomaineChrono::Psy, &s, Role::Psy));
    }

    #[test]
    fn famille_ne_voit_que_scolarite_vs_notes_selon_droits() {
        let mut s = sections(true);
        assert!(!domaine_visible(DomaineChrono::Dossier, &s, Role::Parent));
        assert!(!domaine_visible(DomaineChrono::Finances, &s, Role::Parent));
        assert!(domaine_visible(DomaineChrono::VieScolaire, &s, Role::Parent));
        s.vs = false;
        assert!(!domaine_visible(DomaineChrono::VieScolaire, &s, Role::Parent));
        assert!(domaine_visible(DomaineChrono::Dossier, &s, Role::Direction));
        assert!(!domaine_visible(DomaineChrono::Dossier, &sections(false), Role::Prof));
    }

    fn resp(foyer: u8, email: bool, autorite: bool) -> Responsable {
        Responsable {
            lien_id: Uuid::from_u128(u128::from(foyer) + 100),
            eleve_id: Uuid::nil(),
            personne: Personne {
                id: Uuid::from_u128(u128::from(foyer)),
                nom: "Durand".into(),
                prenom: Some("Alex".into()),
                civilite: None,
                email: email.then(|| "a@exemple.fr".into()),
                telephone: None,
                telephone_2: None,
                adresse: None,
                user_id: None,
                eleve_id: None,
                fusionnee_dans: None,
                source: "saisie".into(),
            },
            foyer_id: Some(Uuid::from_u128(u128::from(foyer) + 1000)),
            foyer_libelle: None,
            lien: "père".into(),
            autorite_parentale: autorite,
            garde: None,
            date_debut: None,
            date_fin: None,
            suspendu_le: None,
            suspension_motif: None,
            suspension_reference: None,
            actif: true,
            peut_voir_notes: true,
            peut_voir_vs: true,
            peut_justifier_absence: true,
            peut_autoriser_sorties: false,
            est_payeur: false,
            part_paiement: None,
            paie_seul: false,
            partage_finances: false,
            masque: Vec::new(),
        }
    }

    #[test]
    fn alertes_parents_separes_sans_email() {
        assert!(alertes_fiche(&[resp(1, false, true)]).is_empty());
        let a = alertes_fiche(&[resp(1, false, true), resp(2, true, true)]);
        assert_eq!(a.len(), 1);
        assert!(a[0].contains("Parents séparés"));
        let a = alertes_fiche(&[resp(1, true, false)]);
        assert!(a[0].contains("autorité parentale"));
    }

    #[test]
    fn saisie_personne_normalisee() {
        let s = PersonneSaisie {
            nom: "  Martin ".into(),
            prenom: Some(" ".into()),
            email: Some(" Paul@Exemple.FR ".into()),
            telephone: Some("+33 6 12 34 56 78".into()),
            ..Default::default()
        }
        .normaliser()
        .unwrap();
        assert_eq!(s.nom, "Martin");
        assert_eq!(s.prenom, None);
        assert_eq!(s.email.as_deref(), Some("paul@exemple.fr"));
        assert!(PersonneSaisie { nom: " ".into(), ..Default::default() }.normaliser().is_err());
        assert!(PersonneSaisie {
            nom: "X".into(),
            email: Some("pas-une-adresse".into()),
            ..Default::default()
        }
        .normaliser()
        .is_err());
        assert!(PersonneSaisie {
            nom: "X".into(),
            telephone: Some("<script>".into()),
            ..Default::default()
        }
        .normaliser()
        .is_err());
    }
}
