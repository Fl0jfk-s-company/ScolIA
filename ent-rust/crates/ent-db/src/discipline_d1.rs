//! Socle 13, lot D1 « brique et incidents » : dépôt de la brique `discipline` (`13_DISCIPLINE.md` §8.1, §8.2, §19.1,
//! §19.2, §21, §22, §25 ; migrations 2262 et 2263). Les règles pures sont dans la crate `ent-discipline` (D-026).
//!
//! Ce que porte ce module :
//! - **profil** de procédure et **catégories de faits** (DIS-100, DIS-101), par action et non par rôle (DV-23) ;
//! - **observations** (DIS-120, DIS-121) ;
//! - **incident à plusieurs personnes** (DIS-122 à DIS-135) : rôles qui se closent, prise en charge, **suite par
//!   élève**, pièces, rapports demandés, fusion, clôture ou classement, **file de traitement** ;
//! - **deux textes** (R-DS5) : faits internes (avertissement de contenu) et **texte famille** (contrôle bloquant,
//!   DIS-137), qui remplace le champ vidé par D0 dans la vue des familles ;
//! - **retour au déclarant** (R-DS21) et **vue famille** (§15) ;
//! - **journal** du socle en ajout seul, commandes **et** lectures du détail (R-DS30, §32.8), et **événements** de la
//!   brique publiés dans la transaction du fait (R-DS31, DV-15).
//!
//! Tout accès passe par `TenantTx` (RLS de l'établissement) ; une référence d'un autre établissement est introuvable.

use crate::notif_modules::{notifier_comptes, Avis};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_discipline::contenu::{self, Alerte, NomProtege};
use ent_discipline::evenements as ev;
use ent_discipline::projections::{self, FaitFamille, RetourDeclarant};
use ent_discipline::regles::{self, bornes, Cible, Geste};
use ent_discipline::{
    CadreProcedure, CodeFait, EtatIncident, Gravite, LieuType, NaturePiece, NatureSuite, Origine,
    Precision, RoleImplique, SensObservation,
};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

// ---------------------------------------------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------------------------------------------

/// Refus d'une règle de la brique : 422 pour une saisie invalide, 409 pour un état incompatible (message sans donnée
/// personnelle).
pub(crate) fn refus(r: regles::Refus) -> EntDbError {
    use regles::Refus::*;
    let nature = match r {
        TransitionInterdite | SuitesManquantes | FusionImpossible | PersonneEnDouble => {
            RefusMetier::Conflit
        }
        SuiteReserveeDirection => RefusMetier::Interdit,
        _ => RefusMetier::Invalide,
    };
    EntDbError::Refus(nature, r.message())
}

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

// ---------------------------------------------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ProfilDiscipline {
    pub cadre: String,
    pub delai_defense_jours: i16,
    pub jours_mode: String,
    pub delai_convocation_jours: i16,
    pub conseil_consultatif: bool,
    pub recours_interne: bool,
    pub exclusion_cours_alerte_minutes: i16,
}

impl Default for ProfilDiscipline {
    /// Préréglage : les garanties du public (R-DS32), quel que soit le cadre.
    fn default() -> Self {
        Self {
            cadre: CadreProcedure::Eple.code().into(),
            delai_defense_jours: 2,
            jours_mode: "ouvrables".into(),
            delai_convocation_jours: 5,
            conseil_consultatif: false,
            recours_interne: false,
            exclusion_cours_alerte_minutes: 10,
        }
    }
}

/// Cadre appliqué tant que la page « Réglages de la discipline » n'a rien enregistré : le secteur de la
/// fiche établissement (DI01), et le public si la fiche n'est pas remplie.
pub(crate) async fn cadre_de_la_fiche(conn: &mut PgConnection, etab: Uuid) -> Result<String, EntDbError> {
    let secteur: Option<String> =
        sqlx::query_scalar("SELECT secteur FROM ent_etablissement_profil WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    Ok(match secteur.as_deref() {
        Some("prive_sous_contrat") => CadreProcedure::PriveSousContrat,
        Some("prive_hors_contrat") => CadreProcedure::PriveHorsContrat,
        _ => CadreProcedure::Eple,
    }
    .code()
    .into())
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CategorieFait {
    pub id: Uuid,
    pub code_scolia: String,
    pub libelle: String,
    pub actif: bool,
    pub ordre: i16,
    /// Drapeaux légaux DÉDUITS du code (R-DS11), jamais stockés.
    #[sqlx(skip)]
    pub engagement_obligatoire: bool,
    #[sqlx(skip)]
    pub saisine_conseil_obligatoire: bool,
}

impl CategorieFait {
    fn avec_drapeaux(mut self) -> Self {
        if let Some(c) = CodeFait::parse(&self.code_scolia) {
            self.engagement_obligatoire = c.engagement_obligatoire();
            self.saisine_conseil_obligatoire = c.saisine_conseil_obligatoire();
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Observation {
    pub id: Uuid,
    pub eleve_id: Uuid,
    /// Absent de la vue famille.
    pub auteur_user_id: Option<Uuid>,
    pub sens: String,
    pub categorie_id: Option<Uuid>,
    pub texte: String,
    pub visible_famille: bool,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
}

/// Une personne citée dans une déclaration ou ajoutée ensuite (DIS-122, DIS-124).
#[derive(Debug, Clone)]
pub struct PersonneDeclaree {
    pub eleve_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    pub externe: Option<String>,
    pub role: RoleImplique,
    /// Témoin anonyme pour les familles : motif de la décision (§12.4, DIS-127).
    pub anonymat_motif: Option<String>,
}

impl PersonneDeclaree {
    fn cible(&self) -> Result<Cible, EntDbError> {
        match (self.eleve_id, self.personne_id, self.externe.as_deref()) {
            (Some(e), None, None) => Ok(Cible::Eleve(e)),
            (None, Some(p), None) => Ok(Cible::Personne(p)),
            (None, None, Some(x)) => Ok(Cible::Externe(x.to_string())),
            _ => Err(refus(regles::Refus::ImpliqueMalForme)),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeclarerIncidentD1 {
    pub etablissement_id: Uuid,
    pub survenu_le: DateTime<Utc>,
    pub precision: Precision,
    pub lieu_type: LieuType,
    pub lieu_texte: Option<String>,
    pub seance_ref: Option<Uuid>,
    pub faits_internes: String,
    pub mesures_immediates: Option<String>,
    pub gravite: Gravite,
    pub categories: Vec<Uuid>,
    pub personnes: Vec<PersonneDeclaree>,
    pub origine: Origine,
}

#[derive(Debug, Clone, Serialize)]
pub struct IncidentDeclare {
    pub id: Uuid,
    pub numero: String,
    pub etat: EtatIncident,
    pub gravite: Gravite,
    /// Un élève au moins est hors des cours du déclarant : il n'en lira que l'état (R-DS20).
    pub fait_constate: bool,
    /// Une catégorie impose l'engagement d'une procédure (R-DS11) : la direction le traitera (lot D3).
    pub engagement_obligatoire: bool,
    /// Avertissements du contrôle de contenu sur le texte interne (R-DS6 : non bloquants).
    pub alertes_texte_interne: Vec<Alerte>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneFile {
    pub id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub lieu_type: String,
    pub gravite: String,
    pub etat: String,
    pub fait_constate: bool,
    pub pris_en_charge_par: Option<Uuid>,
    pub eleves: i64,
    /// Élèves dont le rôle attend une suite et qui n'en ont pas encore.
    pub eleves_sans_suite: i64,
    pub rapports_attendus: i64,
    pub engagement_obligatoire: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiteCourante {
    pub nature: String,
    pub motif: Option<String>,
    pub decidee_par: Uuid,
    pub decidee_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImpliqueVue {
    pub id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub personne_id: Option<Uuid>,
    /// Nom affiché pour le personnel (élève ou adulte de l'établissement) ou description de la personne extérieure.
    pub designation: String,
    pub role: String,
    pub temoin_anonyme_familles: bool,
    pub actif: bool,
    pub debut_le: DateTime<Utc>,
    pub fin_le: Option<DateTime<Utc>>,
    pub pris_en_charge_le: Option<DateTime<Utc>>,
    /// Absente pour le déclarant qui n'a pas à connaître les suites (R-DS21, R-DS27).
    pub suite: Option<SuiteCourante>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PieceVue {
    pub id: Uuid,
    pub document_id: Uuid,
    pub nature: String,
    pub gele: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RapportVue {
    pub id: Uuid,
    pub agent_user_id: Uuid,
    pub echeance: NaiveDate,
    pub rendu_le: Option<DateTime<Utc>>,
    pub texte: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TexteFamilleVue {
    pub id: Uuid,
    pub implique_id: Option<Uuid>,
    pub version: i16,
    pub texte: String,
    pub valide_le: DateTime<Utc>,
}

/// Vue d'un incident pour le personnel. Le déclarant sans droit de traitement en reçoit une version réduite : ses
/// propres saisies, sans suites, ni textes famille, ni rapports des autres (R-DS21, R-DS27).
#[derive(Debug, Clone, Serialize)]
pub struct IncidentVue {
    pub id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub precision: String,
    pub lieu_type: String,
    pub lieu_texte: Option<String>,
    pub seance_ref: Option<Uuid>,
    pub faits_internes: String,
    pub controle_interne: String,
    pub mesures_immediates: Option<String>,
    pub gravite: String,
    pub declare_par_user_id: Uuid,
    pub fait_constate: bool,
    pub etat: String,
    pub pris_en_charge_par: Option<Uuid>,
    pub pris_en_charge_le: Option<DateTime<Utc>>,
    pub termine_le: Option<DateTime<Utc>>,
    pub classement_motif: Option<String>,
    pub fusionne_dans: Option<Uuid>,
    pub cree_le: DateTime<Utc>,
    pub categories: Vec<CategorieFait>,
    pub impliques: Vec<ImpliqueVue>,
    pub pieces: Vec<PieceVue>,
    pub rapports: Vec<RapportVue>,
    pub textes_famille: Vec<TexteFamilleVue>,
    /// Vrai si la vue est réduite (déclarant sans droit de traitement).
    pub vue_declarant: bool,
}

/// Un incident dans la liste d'un élève (personnel).
#[derive(Debug, Clone, Serialize)]
pub struct IncidentDeLEleve {
    pub incident_id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub lieu_type: String,
    pub gravite: String,
    pub etat: String,
    pub role: String,
    pub role_actif: bool,
    pub suite: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RapportAttendu {
    pub id: Uuid,
    pub incident_id: Uuid,
    pub numero: String,
    pub echeance: NaiveDate,
}

#[derive(sqlx::FromRow)]
struct IncidentRow {
    id: Uuid,
    numero: String,
    survenu_le: DateTime<Utc>,
    precision: String,
    lieu_type: String,
    lieu_texte: Option<String>,
    seance_ref: Option<Uuid>,
    faits_internes: String,
    controle_interne: String,
    mesures_immediates: Option<String>,
    gravite: String,
    declare_par_user_id: Uuid,
    fait_constate: bool,
    etat: String,
    pris_en_charge_par: Option<Uuid>,
    pris_en_charge_le: Option<DateTime<Utc>>,
    termine_le: Option<DateTime<Utc>>,
    classement_motif: Option<String>,
    fusionne_dans: Option<Uuid>,
    cree_le: DateTime<Utc>,
}

const COLONNES_INCIDENT: &str = "id, numero, survenu_le, precision, lieu_type, lieu_texte, seance_ref, faits_internes, \
    controle_interne, mesures_immediates, gravite, declare_par_user_id, fait_constate, etat, pris_en_charge_par, \
    pris_en_charge_le, termine_le, classement_motif, fusionne_dans, cree_le";

#[derive(sqlx::FromRow)]
struct ImpliqueRow {
    id: Uuid,
    eleve_id: Option<Uuid>,
    personne_id: Option<Uuid>,
    personne_externe_libelle: Option<String>,
    role: String,
    temoin_anonyme_familles: bool,
    ajoute_par: Uuid,
    debut_le: DateTime<Utc>,
    fin_le: Option<DateTime<Utc>>,
    pris_en_charge_le: Option<DateTime<Utc>>,
    designation: Option<String>,
}

// ---------------------------------------------------------------------------------------------------------------
// Aides internes (sur la connexion de la transaction)
// ---------------------------------------------------------------------------------------------------------------

/// Journal du socle (R-DS30) : commande ou lecture, sans texte (E14).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn journaliser(
    conn: &mut PgConnection,
    etab: Uuid,
    objet_type: &str,
    objet_id: Uuid,
    action: &str,
    acteur: Option<Uuid>,
    origine: Origine,
    motif_code: Option<&str>,
) -> Result<(), EntDbError> {
    // Une commande préparée par l'IA porte l'identifiant de son brouillon (lot D12) : sans lui, elle est « écran ».
    let origine = if origine == Origine::Ia {
        Origine::Ecran
    } else {
        origine
    };
    sqlx::query(
        "INSERT INTO ent_dis_journal (id, etablissement_id, objet_type, objet_id, action, acteur_user_id, origine,
                                      motif_code)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(objet_type)
    .bind(objet_id)
    .bind(action)
    .bind(acteur)
    .bind(origine.code())
    .bind(motif_code)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Événement de la brique, publié dans la transaction (R-DS31). Charge : identifiants et codes seulement.
pub(crate) async fn publier(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    type_name: &str,
    aggregate_id: Uuid,
    eleve_id: Option<Uuid>,
    payload: serde_json::Value,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    tx.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Discipline,
        aggregate_id,
        eleve_id,
        payload,
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

/// Année scolaire (année de la rentrée) d'une date : septembre à août (convention du lot D0).
pub(crate) fn annee_scolaire(jour: NaiveDate) -> i32 {
    if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    }
}

/// Prochain numéro lisible d'une série (E3), sans trou, sous verrou de ligne.
pub(crate) async fn prochain_numero(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: i32,
    serie: &str,
) -> Result<String, EntDbError> {
    let n: i32 = sqlx::query_scalar(
        "INSERT INTO ent_dis_compteur (etablissement_id, annee, serie, dernier) VALUES ($1, $2, $3, 1)
         ON CONFLICT (etablissement_id, annee, serie)
         DO UPDATE SET dernier = ent_dis_compteur.dernier + 1, modifie_le = now()
         RETURNING dernier",
    )
    .bind(etab)
    .bind(annee as i16)
    .bind(serie)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(format!("{serie}-{annee}-{n:04}"))
}

async fn lire_incident(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<IncidentRow, EntDbError> {
    let sql = format!(
        "SELECT {COLONNES_INCIDENT} FROM ent_dis_incident WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, IncidentRow>(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

fn etat_de(row: &IncidentRow) -> EtatIncident {
    EtatIncident::parse(&row.etat).unwrap_or(EtatIncident::Declare)
}

/// Passe l'incident à l'état atteint par le geste (déclaré → pris en charge au premier geste de traitement).
async fn appliquer_geste(
    conn: &mut PgConnection,
    etab: Uuid,
    inc: &IncidentRow,
    geste: Geste,
    acteur: Uuid,
) -> Result<EtatIncident, EntDbError> {
    let avant = etat_de(inc);
    let apres = regles::transition(avant, geste).map_err(refus)?;
    if apres == EtatIncident::PrisEnCharge && avant == EtatIncident::Declare {
        sqlx::query(
            "UPDATE ent_dis_incident SET etat = 'pris_en_charge',
                    pris_en_charge_par = coalesce(pris_en_charge_par, $3), pris_en_charge_le = coalesce(pris_en_charge_le, now())
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inc.id)
        .bind(acteur)
        .execute(conn)
        .await
        .map_err(db)?;
    }
    Ok(apres)
}

/// Élèves à ne pas citer dans un texte destiné à la famille de `pour_eleve` (ou à toutes les familles si `None`) :
/// les élèves et adultes impliqués dans le fait (prénom ou nom seul), et tout élève de l'établissement cité en forme
/// complète.
pub(crate) async fn noms_proteges(
    conn: &mut PgConnection,
    etab: Uuid,
    incident_id: Option<Uuid>,
    pour_eleve: Option<Uuid>,
    autres_eleves: &[Uuid],
) -> Result<Vec<NomProtege>, EntDbError> {
    let mut noms: Vec<NomProtege> = Vec::new();
    let mut impliques: Vec<Uuid> = autres_eleves.to_vec();
    if let Some(inc) = incident_id {
        let rows: Vec<(Option<Uuid>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT i.eleve_id, coalesce(e.prenom, p.prenom), coalesce(e.nom, p.nom)
               FROM ent_dis_implique i
               LEFT JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
               LEFT JOIN ent_personne p ON p.etablissement_id = i.etablissement_id AND p.id = i.personne_id
              WHERE i.etablissement_id = $1 AND i.incident_id = $2",
        )
        .bind(etab)
        .bind(inc)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (eleve, prenom, nom) in rows {
            if eleve.is_some() && eleve == pour_eleve {
                continue;
            }
            if let Some(e) = eleve {
                impliques.push(e);
            }
            if let (Some(prenom), Some(nom)) = (prenom, nom) {
                noms.push(NomProtege {
                    prenom,
                    nom,
                    implique: true,
                });
            }
        }
    }
    if !autres_eleves.is_empty() {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT prenom, nom FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(autres_eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        noms.extend(rows.into_iter().map(|(prenom, nom)| NomProtege {
            prenom,
            nom,
            implique: true,
        }));
    }
    let tous: Vec<(String, String)> = sqlx::query_as(
        "SELECT prenom, nom FROM ent_eleve WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR id <> $2) AND NOT (id = ANY($3))",
    )
    .bind(etab)
    .bind(pour_eleve)
    .bind(&impliques)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    noms.extend(tous.into_iter().map(|(prenom, nom)| NomProtege {
        prenom,
        nom,
        implique: false,
    }));
    Ok(noms)
}

// ---------------------------------------------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    /// Personnel ayant `action` sur au moins une portée.
    async fn dis_exiger_quelconque(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        self.exiger_action_quelconque(etab, acteur, role, action)
            .await
    }

    async fn dis_a_etab(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<bool, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Ok(false);
        }
        self.a_action_etablissement(etab, acteur, role, action)
            .await
    }

    // ── Profil (DIS-100) ────────────────────────────────────────────────────────────────────────────────────

    /// Profil de procédure de l'établissement ; le préréglage (garanties du public) tant qu'il n'est pas défini.
    pub async fn discipline_profil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ProfilDiscipline, EntDbError> {
        self.dis_exiger_quelconque(etab, acteur, role, Action::DisciplineParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<ProfilDiscipline> = sqlx::query_as(
            "SELECT cadre, delai_defense_jours, jours_mode, delai_convocation_jours, conseil_consultatif, recours_interne,
                    exclusion_cours_alerte_minutes
               FROM ent_dis_profil WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let p = match p {
            Some(p) => p,
            None => ProfilDiscipline {
                cadre: cadre_de_la_fiche(&mut tx, etab).await?,
                ..Default::default()
            },
        };
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Définit le profil (DIS-100). Les planchers (2 jours de défense, 5 jours de convocation) sont des contraintes de
    /// la base ; un établissement au profil EPLE n'a pas de conseil consultatif.
    pub async fn discipline_definir_profil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: ProfilDiscipline,
    ) -> Result<ProfilDiscipline, EntDbError> {
        if !self
            .dis_a_etab(etab, acteur, role, Action::DisciplineParametrer)
            .await?
        {
            return Err(interdit());
        }
        let cadre =
            CadreProcedure::parse(&p.cadre).ok_or(refus(regles::Refus::CategorieInconnue))?;
        if !matches!(p.jours_mode.as_str(), "ouvrables" | "ouvres")
            || !(2..=15).contains(&p.delai_defense_jours)
            || !(5..=60).contains(&p.delai_convocation_jours)
            || !(5..=30).contains(&p.exclusion_cours_alerte_minutes)
            || (cadre == CadreProcedure::Eple && p.conseil_consultatif)
        {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "profil de procédure invalide",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_dis_profil (etablissement_id, cadre, delai_defense_jours, jours_mode, delai_convocation_jours,
                                         conseil_consultatif, recours_interne, exclusion_cours_alerte_minutes, modifie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (etablissement_id) DO UPDATE SET cadre = EXCLUDED.cadre,
                 delai_defense_jours = EXCLUDED.delai_defense_jours, jours_mode = EXCLUDED.jours_mode,
                 delai_convocation_jours = EXCLUDED.delai_convocation_jours,
                 conseil_consultatif = EXCLUDED.conseil_consultatif, recours_interne = EXCLUDED.recours_interne,
                 exclusion_cours_alerte_minutes = EXCLUDED.exclusion_cours_alerte_minutes,
                 modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(cadre.code())
        .bind(p.delai_defense_jours)
        .bind(&p.jours_mode)
        .bind(p.delai_convocation_jours)
        .bind(p.conseil_consultatif)
        .bind(p.recours_interne)
        .bind(p.exclusion_cours_alerte_minutes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // L'ancienne valeur est gardée par l'instantané du journal commun (exception D-036 existante).
        journaliser(
            &mut tx,
            etab,
            "profil",
            etab,
            "profil_modifie",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::PROFIL_MODIFIE,
            etab,
            None,
            json!({ "cadre": cadre.code() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    // ── Catégories de faits (DIS-101) ──────────────────────────────────────────────────────────────────────

    /// Catégories de l'établissement, amorcées au premier appel (une par code ScolIA). Lisibles par qui déclare,
    /// observe ou paramètre.
    pub async fn discipline_categories_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CategorieFait>, EntDbError> {
        let mut ok = false;
        for a in [
            Action::IncidentsDeclarer,
            Action::DisciplineObserver,
            Action::DisciplineParametrer,
        ] {
            if self
                .dis_exiger_quelconque(etab, acteur, role, a)
                .await
                .is_ok()
            {
                ok = true;
                break;
            }
        }
        if !ok {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_dis_categorie_fait WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n == 0 {
            for (i, c) in CodeFait::TOUS.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO ent_dis_categorie_fait (id, etablissement_id, code_scolia, libelle, ordre)
                     VALUES ($1, $2, $3, $4, $5) ON CONFLICT (etablissement_id, libelle) DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(c.code())
                .bind(c.libelle())
                .bind((i as i16) * 10)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        let rows: Vec<CategorieFait> = sqlx::query_as(
            "SELECT id, code_scolia, libelle, actif, ordre FROM ent_dis_categorie_fait
              WHERE etablissement_id = $1 ORDER BY ordre, libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(CategorieFait::avec_drapeaux).collect())
    }

    /// Crée une catégorie (sous-catégorie d'un code ScolIA) ou en change le libellé, l'ordre, l'activation.
    #[allow(clippy::too_many_arguments)]
    pub async fn discipline_enregistrer_categorie_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Option<Uuid>,
        code: CodeFait,
        libelle: &str,
        actif: bool,
        ordre: i16,
    ) -> Result<CategorieFait, EntDbError> {
        if !self
            .dis_a_etab(etab, acteur, role, Action::DisciplineParametrer)
            .await?
        {
            return Err(interdit());
        }
        let libelle = regles::texte(libelle, bornes::LIBELLE_CATEGORIE).map_err(refus)?;
        if !(0..=999).contains(&ordre) {
            return Err(refus(regles::Refus::TexteTropLong));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let row: CategorieFait = match id {
            None => sqlx::query_as(
                "INSERT INTO ent_dis_categorie_fait (id, etablissement_id, code_scolia, libelle, actif, ordre)
                 VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, code_scolia, libelle, actif, ordre",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(code.code())
            .bind(&libelle)
            .bind(actif)
            .bind(ordre)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
            Some(id) => sqlx::query_as(
                "UPDATE ent_dis_categorie_fait SET libelle = $4, actif = $5, ordre = $6
                  WHERE etablissement_id = $1 AND id = $2 AND code_scolia = $3
                  RETURNING id, code_scolia, libelle, actif, ordre",
            )
            .bind(etab)
            .bind(id)
            .bind(code.code())
            .bind(&libelle)
            .bind(actif)
            .bind(ordre)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?,
        };
        journaliser(
            &mut tx,
            etab,
            "categorie",
            row.id,
            "categorie_enregistree",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::CATEGORIE_MODIFIEE,
            row.id,
            None,
            json!({ "code": code.code(), "actif": actif }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(row.avec_drapeaux())
    }

    // ── Observations (DIS-120, DIS-121) ────────────────────────────────────────────────────────────────────

    /// Observation sur un ou plusieurs élèves : **une observation par élève** (R-DS1). Chaque élève doit être dans la
    /// portée de l'auteur (`discipline.observer`). Une observation visible de la famille passe le contrôle de contenu
    /// **bloquant** (elle ne cite aucun autre élève). Défaut : visible pour une positive, non pour une négative (S-1308).
    #[allow(clippy::too_many_arguments)]
    pub async fn discipline_observer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleves: &[Uuid],
        sens: SensObservation,
        categorie_id: Option<Uuid>,
        texte: &str,
        visible_famille: Option<bool>,
        seance_ref: Option<Uuid>,
        origine: Origine,
    ) -> Result<Vec<Observation>, EntDbError> {
        self.dis_exiger_quelconque(etab, acteur, role, Action::DisciplineObserver)
            .await?;
        let texte = regles::texte(texte, bornes::OBSERVATION).map_err(refus)?;
        let mut uniques: Vec<Uuid> = eleves.to_vec();
        uniques.sort_unstable();
        uniques.dedup();
        if uniques.is_empty() {
            return Err(refus(regles::Refus::AucunEleve));
        }
        if uniques.len() > bornes::ELEVES_PAR_OBSERVATION {
            return Err(refus(regles::Refus::TropDePersonnes));
        }
        for e in &uniques {
            self.exiger_action_eleve(etab, acteur, role, Action::DisciplineObserver, *e)
                .await?;
        }
        let visible = visible_famille.unwrap_or(sens == SensObservation::Positive);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(c) = categorie_id {
            let ok: Option<bool> = sqlx::query_scalar(
                "SELECT actif FROM ent_dis_categorie_fait WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(c)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if ok != Some(true) {
                return Err(refus(regles::Refus::CategorieInconnue));
            }
        }
        let mut out = Vec::with_capacity(uniques.len());
        for e in &uniques {
            if visible {
                let autres: Vec<Uuid> = uniques.iter().copied().filter(|x| x != e).collect();
                let noms = noms_proteges(&mut tx, etab, None, Some(*e), &autres).await?;
                contenu::exiger_texte_famille(&texte, &noms).map_err(refus)?;
            }
            let o: Observation = sqlx::query_as(
                "INSERT INTO ent_dis_observation (id, etablissement_id, eleve_id, auteur_user_id, seance_ref, sens,
                                                  categorie_id, texte, visible_famille)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                 RETURNING id, eleve_id, auteur_user_id, sens, categorie_id, texte, visible_famille, etat, cree_le",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(e)
            .bind(acteur)
            .bind(seance_ref)
            .bind(sens.code())
            .bind(categorie_id)
            .bind(&texte)
            .bind(visible)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            journaliser(
                &mut tx,
                etab,
                "observation",
                o.id,
                "observation_faite",
                Some(acteur),
                origine,
                None,
            )
            .await?;
            publier(
                &mut tx,
                etab,
                ev::OBSERVATION_FAITE,
                o.id,
                Some(*e),
                json!({ "observation_id": o.id, "sens": sens.code(), "famille": visible }),
                acteur,
            )
            .await?;
            out.push(o);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Retire une observation (DIS-121) : son auteur pendant 24 h, la vie scolaire ensuite (`discipline.incidents.traiter`).
    pub async fn discipline_retirer_observation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        observation_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let traiter = self
            .dis_a_etab(etab, acteur, role, Action::DisciplineIncidentsTraiter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o: Option<(Uuid, Uuid, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT eleve_id, auteur_user_id, etat, cree_le FROM ent_dis_observation
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(observation_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve, auteur, etat, cree_le) = o.ok_or_else(introuvable)?;
        let dans_le_delai =
            Utc::now() - cree_le <= Duration::hours(regles::CORRECTION_AUTEUR_HEURES);
        if !(traiter || (auteur == acteur && dans_le_delai)) {
            return Err(interdit());
        }
        if etat != "active" {
            return Err(refus(regles::Refus::TransitionInterdite));
        }
        sqlx::query(
            "UPDATE ent_dis_observation SET etat = 'retiree', retiree_par = $3, retiree_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(observation_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "observation",
            observation_id,
            "observation_retiree",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::OBSERVATION_RETIREE,
            observation_id,
            Some(eleve),
            json!({ "famille": false }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Observations d'un élève. Personnel avec `discipline.incidents.lire` sur l'établissement : toutes ; professeur
    /// (ses cours) : les siennes (R-DS27) ; parent qui a la vie scolaire (`peut_voir_vs`) : les observations actives
    /// visibles de la famille, sans l'auteur.
    pub async fn discipline_observations_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<Observation>, EntDbError> {
        let parsed = Role::parse(role).ok_or_else(interdit)?;
        enum Vue {
            Tout,
            Siennes,
            Famille,
        }
        let vue = if parsed.is_staff() {
            if self
                .dis_a_etab(etab, acteur, role, Action::DisciplineIncidentsLire)
                .await?
            {
                self.exiger_eleve_existe(etab, eleve_id).await?;
                Vue::Tout
            } else {
                self.exiger_action_eleve(
                    etab,
                    acteur,
                    role,
                    Action::DisciplineIncidentsLire,
                    eleve_id,
                )
                .await?;
                Vue::Siennes
            }
        } else {
            let s = self
                .dossier_sections_for_actor(etab, acteur, role, eleve_id)
                .await?;
            if parsed != Role::Parent || !s.vs {
                return Err(interdit());
            }
            Vue::Famille
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut rows: Vec<Observation> = sqlx::query_as(
            "SELECT id, eleve_id, auteur_user_id, sens, categorie_id, texte, visible_famille, etat, cree_le
               FROM ent_dis_observation
              WHERE etablissement_id = $1 AND eleve_id = $2
                AND ($3 = 'tout' OR ($3 = 'siennes' AND auteur_user_id = $4)
                     OR ($3 = 'famille' AND visible_famille AND etat = 'active'))
              ORDER BY cree_le DESC LIMIT 500",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(match vue {
            Vue::Tout => "tout",
            Vue::Siennes => "siennes",
            Vue::Famille => "famille",
        })
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if matches!(vue, Vue::Famille) {
            for o in &mut rows {
                o.auteur_user_id = None;
            }
        }
        Ok(rows)
    }

    // ── Incidents : déclaration (DIS-122, DIS-123, DIS-131, DIS-135) ───────────────────────────────────────

    /// Déclare un fait, **une seule fois**, avec ses personnes et leurs rôles. Tout personnel qui a
    /// `incidents.declarer` (quelle qu'en soit la portée) déclare ; un élève hors de sa portée fait de la
    /// déclaration un **fait constaté** dont il ne lira que l'état (R-DS20). Le texte interne reçoit des
    /// avertissements de contenu, non bloquants (R-DS6). Événements : déclaration (sans élève), un « élève
    /// concerné » par élève qui entre au dossier (jamais pour un témoin ou un signalant), avis immédiat à la
    /// direction si la gravité est immédiate.
    pub async fn discipline_declarer_incident_for_actor(
        &self,
        acteur: Uuid,
        role: &str,
        cmd: DeclarerIncidentD1,
    ) -> Result<IncidentDeclare, EntDbError> {
        let etab = cmd.etablissement_id;
        self.dis_exiger_quelconque(etab, acteur, role, Action::IncidentsDeclarer)
            .await?;
        regles::date_du_fait(cmd.survenu_le, Utc::now()).map_err(refus)?;
        let faits = regles::texte(&cmd.faits_internes, bornes::FAITS_INTERNES).map_err(refus)?;
        let mesures = regles::texte_facultatif(
            cmd.mesures_immediates.as_deref(),
            bornes::MESURES_IMMEDIATES,
        )
        .map_err(refus)?;
        let lieu_texte = regles::texte_facultatif(cmd.lieu_texte.as_deref(), bornes::LIEU_TEXTE)
            .map_err(refus)?;
        let mut categories = cmd.categories.clone();
        categories.sort_unstable();
        categories.dedup();
        if categories.len() > bornes::CATEGORIES_PAR_INCIDENT {
            return Err(refus(regles::Refus::TropDeCategories));
        }
        let mut cibles = Vec::with_capacity(cmd.personnes.len());
        for p in &cmd.personnes {
            cibles.push((p.cible()?, p.role));
        }
        regles::personnes_declarees(&cibles).map_err(refus)?;
        for p in &cmd.personnes {
            self.dis_valider_anonymat(p)?;
        }
        // Portée : un élève hors des cours du déclarant → fait constaté (aucune lecture ouverte, R-DS20).
        let mut fait_constate = false;
        for (c, _) in &cibles {
            if let Cible::Eleve(e) = c {
                self.exiger_eleve_existe(etab, *e).await?;
                if !self
                    .autoriser_eleve(etab, acteur, role, Action::IncidentsDeclarer, *e)
                    .await?
                {
                    fait_constate = true;
                }
            }
        }
        let alertes = contenu::controler(&faits, &[])
            .into_iter()
            .filter(|a| *a != Alerte::NomEleve)
            .collect::<Vec<_>>();

        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let codes = self
            .dis_codes_categories(&mut tx, etab, &categories)
            .await?;
        let gravite = if codes.iter().any(|c| c.impose_gravite_immediate()) {
            Gravite::Immediate
        } else {
            cmd.gravite
        };
        let engagement_obligatoire = codes.iter().any(|c| c.engagement_obligatoire());
        let annee = annee_scolaire(cmd.survenu_le.date_naive());
        let numero = prochain_numero(&mut tx, etab, annee, "INC").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_incident (id, etablissement_id, numero, survenu_le, precision, lieu_type, lieu_texte,
                                           seance_ref, faits_internes, controle_interne, mesures_immediates, gravite,
                                           declare_par_user_id, fait_constate)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(id)
        .bind(etab)
        .bind(&numero)
        .bind(cmd.survenu_le)
        .bind(cmd.precision.code())
        .bind(cmd.lieu_type.code())
        .bind(&lieu_texte)
        .bind(cmd.seance_ref)
        .bind(&faits)
        .bind(if alertes.is_empty() { "ok" } else { "averti" })
        .bind(&mesures)
        .bind(gravite.code())
        .bind(acteur)
        .bind(fait_constate)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for c in &categories {
            sqlx::query("INSERT INTO ent_dis_incident_categorie (etablissement_id, incident_id, categorie_id) VALUES ($1, $2, $3)")
                .bind(etab)
                .bind(id)
                .bind(c)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser(
            &mut tx,
            etab,
            "incident",
            id,
            "incident_declare",
            Some(acteur),
            cmd.origine,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::INCIDENT_DECLARE,
            id,
            None,
            json!({ "gravite": gravite.code(), "lieu_type": cmd.lieu_type.code(), "fait_constate": fait_constate,
                    "engagement_obligatoire": engagement_obligatoire }),
            acteur,
        )
        .await?;
        for p in &cmd.personnes {
            self.dis_inserer_implique(&mut tx, etab, id, p, acteur, cmd.origine)
                .await?;
        }
        for eleve in cmd.personnes.iter().filter_map(|p| p.eleve_id) {
            crate::discipline_d10::avertir_suiveurs(&mut tx, etab, eleve, id, acteur).await?;
        }
        if gravite == Gravite::Immediate {
            publier(
                &mut tx,
                etab,
                ev::INCIDENT_GRAVE,
                id,
                None,
                json!({ "incident_id": id }),
                acteur,
            )
            .await?;
            // DI04 : la direction et les CPE (ceux qui traitent les incidents) sont prévenus tout de suite.
            let mut equipe = self
                .porteurs_du_droit_conn(&mut tx, etab, Action::DisciplineIncidentsTraiter)
                .await?;
            equipe.retain(|u| *u != acteur);
            let avis = Avis {
                etablissement_id: etab,
                kind: "discipline.incident_grave",
                titre: "Incident grave signalé",
                corps: "Ouvrez la file des incidents dans ScolIA pour le traiter.",
                eleve_id: None,
                objet_id: id,
                cle: format!("discipline:incident:{id}"),
            };
            notifier_comptes(&mut tx, &avis, &equipe).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(IncidentDeclare {
            id,
            numero,
            etat: EtatIncident::Declare,
            gravite,
            fait_constate,
            engagement_obligatoire,
            alertes_texte_interne: alertes,
        })
    }

    fn dis_valider_anonymat(&self, p: &PersonneDeclaree) -> Result<(), EntDbError> {
        if let Some(m) = p.anonymat_motif.as_deref() {
            if p.role != RoleImplique::Temoin {
                return Err(refus(regles::Refus::ImpliqueMalForme));
            }
            regles::texte(m, bornes::ANONYMAT_MOTIF).map_err(refus)?;
        }
        Ok(())
    }

    async fn dis_codes_categories(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        ids: &[Uuid],
    ) -> Result<Vec<CodeFait>, EntDbError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<(String, bool)> = sqlx::query_as(
            "SELECT code_scolia, actif FROM ent_dis_categorie_fait WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(ids)
        .fetch_all(conn)
        .await
        .map_err(db)?;
        if rows.len() != ids.len() || rows.iter().any(|(_, actif)| !actif) {
            return Err(refus(regles::Refus::CategorieInconnue));
        }
        Ok(rows
            .iter()
            .filter_map(|(c, _)| CodeFait::parse(c))
            .collect())
    }

    /// Insère une personne et, si elle entre au dossier de l'élève, l'événement « élève concerné ».
    async fn dis_inserer_implique(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        incident_id: Uuid,
        p: &PersonneDeclaree,
        acteur: Uuid,
        origine: Origine,
    ) -> Result<Uuid, EntDbError> {
        let externe = match p.externe.as_deref() {
            Some(x) => Some(regles::texte(x, bornes::PERSONNE_EXTERNE).map_err(refus)?),
            None => None,
        };
        let anonymat =
            regles::texte_facultatif(p.anonymat_motif.as_deref(), bornes::ANONYMAT_MOTIF)
                .map_err(refus)?;
        let iid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_implique (id, etablissement_id, incident_id, eleve_id, personne_id, personne_externe_libelle,
                                           role, temoin_anonyme_familles, anonymat_motif, ajoute_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(iid)
        .bind(etab)
        .bind(incident_id)
        .bind(p.eleve_id)
        .bind(p.personne_id)
        .bind(&externe)
        .bind(p.role.code())
        .bind(anonymat.is_some())
        .bind(&anonymat)
        .bind(acteur)
        .execute(&mut **tx)
        .await
        .map_err(|e| match db(e) {
            // Personne d'un autre établissement (clé composite) : introuvable ici.
            EntDbError::Domain(domain_eleve::DomainError::ReferenceInconnue) => introuvable(),
            EntDbError::Domain(domain_eleve::DomainError::Conflit) => refus(regles::Refus::PersonneEnDouble),
            autre => autre,
        })?;
        journaliser(
            tx,
            etab,
            "implique",
            iid,
            "implique_ajoute",
            Some(acteur),
            origine,
            None,
        )
        .await?;
        if let Some(e) = p.eleve_id {
            if p.role.visible_dans_le_dossier() {
                publier(
                    tx,
                    etab,
                    ev::ELEVE_CONCERNE,
                    incident_id,
                    Some(e),
                    json!({ "incident_id": incident_id, "implique_id": iid, "famille": true }),
                    acteur,
                )
                .await?;
            }
        }
        Ok(iid)
    }

    // ── Incidents : traitement (DIS-124, DIS-126, DIS-128 à DIS-130, DIS-133, DIS-137) ─────────────────────

    async fn dis_exiger_traiter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .dis_a_etab(etab, acteur, role, Action::DisciplineIncidentsTraiter)
            .await?
        {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    /// File de traitement de la vie scolaire (DIS-128) : incidents ouverts, gravité immédiate d'abord, puis du plus
    /// ancien au plus récent.
    pub async fn discipline_file_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneFile>, EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let rows: Vec<(Uuid, String, DateTime<Utc>, String, String, String, bool, Option<Uuid>, i64, i64, i64, Vec<String>)> =
            sqlx::query_as(
                "SELECT i.id, i.numero, i.survenu_le, i.lieu_type, i.gravite, i.etat, i.fait_constate, i.pris_en_charge_par,
                        (SELECT count(*) FROM ent_dis_implique m
                          WHERE m.etablissement_id = i.etablissement_id AND m.incident_id = i.id
                            AND m.eleve_id IS NOT NULL AND m.fin_le IS NULL),
                        (SELECT count(*) FROM ent_dis_implique m
                          WHERE m.etablissement_id = i.etablissement_id AND m.incident_id = i.id
                            AND m.eleve_id IS NOT NULL AND m.fin_le IS NULL
                            AND m.role IN ('auteur_presume', 'victime', 'implique')
                            AND NOT EXISTS (SELECT 1 FROM ent_dis_suite s
                                             WHERE s.etablissement_id = m.etablissement_id AND s.implique_id = m.id)),
                        (SELECT count(*) FROM ent_dis_rapport_demande r
                          WHERE r.etablissement_id = i.etablissement_id AND r.incident_id = i.id AND r.rendu_le IS NULL),
                        coalesce((SELECT array_agg(c.code_scolia) FROM ent_dis_incident_categorie ic
                                    JOIN ent_dis_categorie_fait c ON c.etablissement_id = ic.etablissement_id AND c.id = ic.categorie_id
                                   WHERE ic.etablissement_id = i.etablissement_id AND ic.incident_id = i.id), ARRAY[]::text[])
                   FROM ent_dis_incident i
                  WHERE i.etablissement_id = $1 AND i.etat IN ('declare', 'pris_en_charge')
                  ORDER BY (i.gravite = 'immediate') DESC, (i.gravite = 'importante') DESC, i.survenu_le
                  LIMIT 500",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| LigneFile {
                id: r.0,
                numero: r.1,
                survenu_le: r.2,
                lieu_type: r.3,
                gravite: r.4,
                etat: r.5,
                fait_constate: r.6,
                pris_en_charge_par: r.7,
                eleves: r.8,
                eleves_sans_suite: r.9,
                rapports_attendus: r.10,
                engagement_obligatoire: r
                    .11
                    .iter()
                    .filter_map(|c| CodeFait::parse(c))
                    .any(|c| c.engagement_obligatoire()),
            })
            .collect())
    }

    /// Prend en charge l'incident (DIS-128) ; avec `implique_id`, prend aussi en charge cet élève.
    pub async fn discipline_prendre_en_charge_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_id: Uuid,
        implique_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        appliquer_geste(&mut tx, etab, &inc, Geste::PrendreEnCharge, acteur).await?;
        if let Some(iid) = implique_id {
            let n = sqlx::query(
                "UPDATE ent_dis_implique SET pris_en_charge_par = $4, pris_en_charge_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND incident_id = $3 AND fin_le IS NULL
                    AND eleve_id IS NOT NULL AND pris_en_charge_le IS NULL",
            )
            .bind(etab)
            .bind(iid)
            .bind(incident_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(introuvable());
            }
        }
        journaliser(
            &mut tx,
            etab,
            "incident",
            incident_id,
            "pris_en_charge",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::INCIDENT_PRIS_EN_CHARGE,
            incident_id,
            None,
            json!({ "implique_id": implique_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ajoute une personne à un incident ouvert (DIS-124, DIS-127).
    pub async fn discipline_ajouter_personne_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_id: Uuid,
        p: PersonneDeclaree,
    ) -> Result<Uuid, EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        regles::personnes_declarees(&[(p.cible()?, p.role)])
            .or_else(|e| {
                // Un adulte ou une personne extérieure s'ajoute seul : la règle « au moins un élève » vaut pour la déclaration.
                if e == regles::Refus::AucunEleve {
                    Ok(())
                } else {
                    Err(e)
                }
            })
            .map_err(refus)?;
        self.dis_valider_anonymat(&p)?;
        if let Some(e) = p.eleve_id {
            self.exiger_eleve_existe(etab, e).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        appliquer_geste(&mut tx, etab, &inc, Geste::ModifierPersonnes, acteur).await?;
        let iid = self
            .dis_inserer_implique(&mut tx, etab, incident_id, &p, acteur, Origine::Ecran)
            .await?;
        publier(
            &mut tx,
            etab,
            ev::IMPLIQUE_MODIFIE,
            incident_id,
            None,
            json!({ "implique_id": iid, "role": p.role.code() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(iid)
    }

    /// Clôt le rôle d'une personne (DIS-124) ; avec `nouveau_role`, la même personne reçoit ce rôle (historique gardé).
    pub async fn discipline_clore_role_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        implique_id: Uuid,
        nouveau_role: Option<RoleImplique>,
    ) -> Result<Option<Uuid>, EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let row: Option<(Uuid, Option<Uuid>, Option<Uuid>, Option<String>, String, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT incident_id, eleve_id, personne_id, personne_externe_libelle, role, fin_le FROM ent_dis_implique
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(implique_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (incident_id, eleve_id, personne_id, externe, ancien, fin) =
            row.ok_or_else(introuvable)?;
        if fin.is_some() || nouveau_role.is_some_and(|r| r.code() == ancien) {
            return Err(refus(regles::Refus::TransitionInterdite));
        }
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        appliquer_geste(&mut tx, etab, &inc, Geste::ModifierPersonnes, acteur).await?;
        sqlx::query("UPDATE ent_dis_implique SET fin_le = now(), fin_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(implique_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "implique",
            implique_id,
            "role_clos",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let nouveau = match nouveau_role {
            None => None,
            Some(r) => {
                let p = PersonneDeclaree {
                    eleve_id,
                    personne_id,
                    externe,
                    role: r,
                    anonymat_motif: None,
                };
                Some(
                    self.dis_inserer_implique(
                        &mut tx,
                        etab,
                        incident_id,
                        &p,
                        acteur,
                        Origine::Ecran,
                    )
                    .await?,
                )
            }
        };
        publier(
            &mut tx,
            etab,
            ev::IMPLIQUE_MODIFIE,
            incident_id,
            None,
            json!({ "implique_id": implique_id, "nouveau_implique_id": nouveau }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(nouveau)
    }

    /// Décide la suite pour **un** élève (DIS-129, R-DS1) : admise pour son rôle ; « procédure » réservée à la
    /// direction (`discipline.gerer`) ; « aucune suite » motivée (R-DS8). Ajout seul : la décision précédente reste.
    #[allow(clippy::too_many_arguments)]
    pub async fn discipline_decider_suite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        implique_id: Uuid,
        nature: NatureSuite,
        motif: Option<&str>,
        objet_id: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        let direction = self
            .dis_a_etab(etab, acteur, role, Action::DisciplineGerer)
            .await?;
        let motif = regles::texte_facultatif(motif, bornes::MOTIF_SUITE).map_err(refus)?;
        if regles::motif_requis(nature) && motif.is_none() {
            return Err(refus(regles::Refus::MotifObligatoire));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let row: Option<(Uuid, Option<Uuid>, String, Option<DateTime<Utc>>)> = sqlx::query_as(
            // Verrou de la ligne (même ordre que la clôture d'un rôle : rôle puis incident) : une suite ne se décide
            // jamais sur un rôle clos en même temps (contre-revue D1-D2, F).
            "SELECT incident_id, eleve_id, role, fin_le FROM ent_dis_implique WHERE etablissement_id = $1 AND id = $2
              FOR UPDATE",
        )
        .bind(etab)
        .bind(implique_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (incident_id, eleve_id, role_code, fin) = row.ok_or_else(introuvable)?;
        let (Some(eleve), None) = (eleve_id, fin) else {
            // Une suite se décide pour un élève dont le rôle est actif (un adulte n'a pas de suite disciplinaire ici).
            return Err(refus(regles::Refus::SuiteNonAdmise));
        };
        let r = RoleImplique::parse(&role_code).ok_or_else(introuvable)?;
        regles::suite_admise(nature, r, direction).map_err(refus)?;
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        appliquer_geste(&mut tx, etab, &inc, Geste::DeciderSuite, acteur).await?;
        let sid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_suite (id, etablissement_id, implique_id, nature, objet_id, decidee_par, motif)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(sid)
        .bind(etab)
        .bind(implique_id)
        .bind(nature.code())
        .bind(objet_id)
        .bind(acteur)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "suite",
            sid,
            "suite_decidee",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::SUITE_DECIDEE,
            incident_id,
            Some(eleve),
            json!({ "incident_id": incident_id, "implique_id": implique_id, "nature": nature.code(), "famille": false }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(sid)
    }

    /// Rédige (nouvelle version) le texte destiné aux familles (DIS-137, R-DS5) : pour tout l'incident, ou pour un
    /// élève impliqué. Contrôle de contenu **bloquant** (R-DS6) : aucun autre élève cité (impliqué : prénom ou nom
    /// seul ; tout élève de l'établissement : forme complète), aucune donnée de santé, aucune injure hors guillemets.
    pub async fn discipline_rediger_texte_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_id: Uuid,
        implique_id: Option<Uuid>,
        texte: &str,
    ) -> Result<TexteFamilleVue, EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        let texte = regles::texte(texte, bornes::TEXTE_FAMILLE).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        if etat_de(&inc) == EtatIncident::Fusionne {
            return Err(refus(regles::Refus::TransitionInterdite));
        }
        let pour_eleve = match implique_id {
            None => None,
            Some(iid) => {
                let e: Option<Option<Uuid>> = sqlx::query_scalar(
                    "SELECT eleve_id FROM ent_dis_implique WHERE etablissement_id = $1 AND id = $2 AND incident_id = $3",
                )
                .bind(etab)
                .bind(iid)
                .bind(incident_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                Some(
                    e.ok_or_else(introuvable)?
                        .ok_or(refus(regles::Refus::ImpliqueMalForme))?,
                )
            }
        };
        let noms = noms_proteges(&mut tx, etab, Some(incident_id), pour_eleve, &[]).await?;
        contenu::exiger_texte_famille(&texte, &noms).map_err(refus)?;
        let version: i16 = sqlx::query_scalar(
            "SELECT (coalesce(max(version), 0) + 1)::smallint FROM ent_dis_texte_famille
              WHERE etablissement_id = $1 AND incident_id = $2 AND implique_id IS NOT DISTINCT FROM $3",
        )
        .bind(etab)
        .bind(incident_id)
        .bind(implique_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let t: (Uuid, DateTime<Utc>) = sqlx::query_as(
            "INSERT INTO ent_dis_texte_famille (id, etablissement_id, incident_id, implique_id, version, texte, redige_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING id, valide_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(incident_id)
        .bind(implique_id)
        .bind(version)
        .bind(&texte)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "texte_famille",
            t.0,
            "texte_famille_valide",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::TEXTE_FAMILLE_VALIDE,
            incident_id,
            None,
            json!({ "texte_id": t.0, "implique_id": implique_id, "version": version }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(TexteFamilleVue {
            id: t.0,
            implique_id,
            version,
            texte,
            valide_le: t.1,
        })
    }

    /// Demande un rapport circonstancié à un adulte (DIS-126), échéance de 0 à 30 jours.
    pub async fn discipline_demander_rapport_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_id: Uuid,
        agent_user_id: Uuid,
        echeance: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        let auj = self.aujourdhui_etablissement(etab).await?;
        if echeance < auj || echeance > auj + Duration::days(30) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "échéance du rapport hors des 30 jours à venir",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // L'adulte sollicité est un personnel de l'établissement (jamais un parent ni un élève).
        let role_agent: Option<String> = sqlx::query_scalar(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(agent_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if !matches!(role_agent.as_deref(), Some(r) if r != "parent" && r != "eleve") {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "le rapport est demandé à un personnel de l'établissement",
            ));
        }
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        appliquer_geste(&mut tx, etab, &inc, Geste::ModifierPersonnes, acteur).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_rapport_demande (id, etablissement_id, incident_id, agent_user_id, demande_par, echeance)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(incident_id)
        .bind(agent_user_id)
        .bind(acteur)
        .bind(echeance)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "rapport",
            id,
            "rapport_demande",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::RAPPORT_DEMANDE,
            incident_id,
            None,
            json!({ "rapport_id": id, "agent_user_id": agent_user_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Rapports que l'acteur doit rendre.
    pub async fn discipline_rapports_a_rendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RapportAttendu>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT r.id, r.incident_id, i.numero, r.echeance FROM ent_dis_rapport_demande r
               JOIN ent_dis_incident i ON i.etablissement_id = r.etablissement_id AND i.id = r.incident_id
              WHERE r.etablissement_id = $1 AND r.agent_user_id = $2 AND r.rendu_le IS NULL
              ORDER BY r.echeance",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(id, incident_id, numero, echeance)| RapportAttendu {
                id,
                incident_id,
                numero,
                echeance,
            })
            .collect())
    }

    /// Rend un rapport demandé : seul l'adulte sollicité, une fois.
    pub async fn discipline_rendre_rapport_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        rapport_id: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let texte = regles::texte(texte, bornes::RAPPORT).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let row: Option<(Uuid, Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT incident_id, agent_user_id, rendu_le FROM ent_dis_rapport_demande
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(rapport_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (incident_id, agent, rendu) = row.ok_or_else(introuvable)?;
        if agent != acteur {
            return Err(introuvable());
        }
        if rendu.is_some() {
            return Err(refus(regles::Refus::TransitionInterdite));
        }
        sqlx::query("UPDATE ent_dis_rapport_demande SET texte = $3, rendu_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(rapport_id)
            .bind(&texte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "rapport",
            rapport_id,
            "rapport_rendu",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::RAPPORT_RENDU,
            incident_id,
            None,
            json!({ "rapport_id": rapport_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Joint une pièce (document du socle 7) à un incident ouvert (DIS-125) : vie scolaire, ou déclarant sur son
    /// propre incident. Une capture d'écran est gelée.
    pub async fn discipline_joindre_piece_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_id: Uuid,
        document_id: Uuid,
        nature: NaturePiece,
    ) -> Result<Uuid, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let traiter = self
            .dis_a_etab(etab, acteur, role, Action::DisciplineIncidentsTraiter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        if !traiter && inc.declare_par_user_id != acteur {
            return Err(introuvable());
        }
        if !etat_de(&inc).ouvert() {
            return Err(refus(regles::Refus::TransitionInterdite));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dis_incident_piece (id, etablissement_id, incident_id, document_id, nature, gele, ajoute_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(incident_id)
        .bind(document_id)
        .bind(nature.code())
        .bind(nature.gelee_au_depot())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match db(e) {
            EntDbError::Domain(domain_eleve::DomainError::ReferenceInconnue) => introuvable(),
            autre => autre,
        })?;
        journaliser(
            &mut tx,
            etab,
            "piece",
            id,
            "piece_jointe",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Clôt l'incident (DIS-130) : chaque élève dont le rôle attend une suite en a une.
    pub async fn discipline_clore_incident_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        regles::transition(etat_de(&inc), Geste::Clore).map_err(refus)?;
        let rows: Vec<(String, bool)> = sqlx::query_as(
            "SELECT m.role, EXISTS (SELECT 1 FROM ent_dis_suite s WHERE s.etablissement_id = m.etablissement_id AND s.implique_id = m.id)
               FROM ent_dis_implique m
              WHERE m.etablissement_id = $1 AND m.incident_id = $2 AND m.eleve_id IS NOT NULL AND m.fin_le IS NULL",
        )
        .bind(etab)
        .bind(incident_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let roles: Vec<(RoleImplique, bool)> = rows
            .into_iter()
            .filter_map(|(r, s)| RoleImplique::parse(&r).map(|r| (r, s)))
            .collect();
        regles::cloture_possible(&roles).map_err(refus)?;
        self.dis_terminer(&mut tx, etab, &inc, "clos", None, None, acteur)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Classe l'incident sans suite (DIS-130), motif obligatoire (R-DS8).
    pub async fn discipline_classer_incident_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        let motif = regles::texte(motif, bornes::MOTIF_SUITE)
            .map_err(|_| refus(regles::Refus::MotifObligatoire))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inc = lire_incident(&mut tx, etab, incident_id, true).await?;
        regles::transition(etat_de(&inc), Geste::ClasserSansSuite).map_err(refus)?;
        self.dis_terminer(
            &mut tx,
            etab,
            &inc,
            "classe_sans_suite",
            Some(&motif),
            None,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn dis_terminer(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        inc: &IncidentRow,
        etat: &str,
        motif: Option<&str>,
        fusionne_dans: Option<Uuid>,
        acteur: Uuid,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "UPDATE ent_dis_incident SET etat = $3, classement_motif = $4, fusionne_dans = $5, termine_par = $6,
                    termine_le = now(), pris_en_charge_par = coalesce(pris_en_charge_par, $6),
                    pris_en_charge_le = coalesce(pris_en_charge_le, now())
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inc.id)
        .bind(etat)
        .bind(motif)
        .bind(fusionne_dans)
        .bind(acteur)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        journaliser(
            tx,
            etab,
            "incident",
            inc.id,
            etat,
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        let type_name = if etat == "fusionne" {
            ev::INCIDENT_FUSIONNE
        } else {
            ev::INCIDENT_CLOS
        };
        publier(
            tx,
            etab,
            type_name,
            inc.id,
            None,
            json!({ "etat": etat, "fusionne_dans": fusionne_dans }),
            acteur,
        )
        .await?;
        Ok(())
    }

    /// Fusionne un incident déclaré en double dans un autre (DIS-133) : les personnes actives de la source qui ne sont
    /// pas déjà dans la cible y sont ajoutées, leurs rôles sont clos dans la source, la source devient « rattachée ».
    /// La chronologie ne montre le fait qu'une fois (l'événement de la source est masqué).
    pub async fn discipline_fusionner_incidents_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        source: Uuid,
        cible: Uuid,
    ) -> Result<(), EntDbError> {
        self.dis_exiger_traiter(etab, acteur, role).await?;
        if source == cible {
            return Err(refus(regles::Refus::FusionImpossible));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrous dans un ordre stable (pas d'interblocage entre deux fusions croisées).
        let (a, b) = if source < cible {
            (source, cible)
        } else {
            (cible, source)
        };
        let ia = lire_incident(&mut tx, etab, a, true).await?;
        let ib = lire_incident(&mut tx, etab, b, true).await?;
        let (src, dst) = if ia.id == source { (ia, ib) } else { (ib, ia) };
        regles::transition(etat_de(&src), Geste::Fusionner).map_err(refus)?;
        regles::transition(etat_de(&dst), Geste::ModifierPersonnes)
            .map_err(|_| refus(regles::Refus::FusionImpossible))?;
        let rows: Vec<(Uuid, Option<Uuid>, Option<Uuid>, Option<String>, String)> = sqlx::query_as(
            "SELECT s.id, s.eleve_id, s.personne_id, s.personne_externe_libelle, s.role FROM ent_dis_implique s
              WHERE s.etablissement_id = $1 AND s.incident_id = $2 AND s.fin_le IS NULL",
        )
        .bind(etab)
        .bind(source)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (sid, eleve_id, personne_id, externe, role_code) in rows {
            sqlx::query("UPDATE ent_dis_implique SET fin_le = now(), fin_par = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(sid)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let deja: Option<i32> = sqlx::query_scalar(
                "SELECT 1 FROM ent_dis_implique WHERE etablissement_id = $1 AND incident_id = $2 AND fin_le IS NULL
                   AND ((eleve_id IS NOT NULL AND eleve_id = $3) OR (personne_id IS NOT NULL AND personne_id = $4))",
            )
            .bind(etab)
            .bind(cible)
            .bind(eleve_id)
            .bind(personne_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if deja.is_none() {
                let role = RoleImplique::parse(&role_code).ok_or_else(introuvable)?;
                let p = PersonneDeclaree {
                    eleve_id,
                    personne_id,
                    externe,
                    role,
                    anonymat_motif: None,
                };
                self.dis_inserer_implique(&mut tx, etab, cible, &p, acteur, Origine::Ecran)
                    .await?;
            }
        }
        sqlx::query(
            "INSERT INTO ent_dis_incident_categorie (etablissement_id, incident_id, categorie_id)
             SELECT etablissement_id, $3, categorie_id FROM ent_dis_incident_categorie
              WHERE etablissement_id = $1 AND incident_id = $2
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(source)
        .bind(cible)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        self.dis_terminer(&mut tx, etab, &src, "fusionne", None, Some(cible), acteur)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Lectures ───────────────────────────────────────────────────────────────────────────────────────────

    /// Détail d'un incident. Vie scolaire et direction (`discipline.incidents.lire` sur l'établissement) : complet.
    /// Déclarant sans ce droit : ses propres saisies (faits, personnes qu'il a citées, ses pièces), sans suites, textes
    /// famille ni rapports d'autrui (R-DS21, R-DS27). Toute lecture est inscrite au journal des accès (§32.8).
    pub async fn discipline_incident_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident_id: Uuid,
    ) -> Result<IncidentVue, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let complet = self
            .dis_a_etab(etab, acteur, role, Action::DisciplineIncidentsLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inc = lire_incident(&mut tx, etab, incident_id, false).await?;
        if !complet && inc.declare_par_user_id != acteur {
            return Err(introuvable());
        }
        let categories: Vec<CategorieFait> = sqlx::query_as(
            "SELECT c.id, c.code_scolia, c.libelle, c.actif, c.ordre FROM ent_dis_incident_categorie ic
               JOIN ent_dis_categorie_fait c ON c.etablissement_id = ic.etablissement_id AND c.id = ic.categorie_id
              WHERE ic.etablissement_id = $1 AND ic.incident_id = $2 ORDER BY c.ordre, c.libelle",
        )
        .bind(etab)
        .bind(incident_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let impliques: Vec<ImpliqueRow> = sqlx::query_as(
            "SELECT m.id, m.eleve_id, m.personne_id, m.personne_externe_libelle, m.role, m.temoin_anonyme_familles,
                    m.ajoute_par, m.debut_le, m.fin_le, m.pris_en_charge_le,
                    coalesce(e.prenom || ' ' || e.nom, p.prenom || ' ' || p.nom, m.personne_externe_libelle) AS designation
               FROM ent_dis_implique m
               LEFT JOIN ent_eleve e ON e.etablissement_id = m.etablissement_id AND e.id = m.eleve_id
               LEFT JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
              WHERE m.etablissement_id = $1 AND m.incident_id = $2
              ORDER BY m.debut_le, m.id",
        )
        .bind(etab)
        .bind(incident_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut suites: HashMap<Uuid, SuiteCourante> = HashMap::new();
        if complet {
            let rows: Vec<(Uuid, String, Option<String>, Uuid, DateTime<Utc>)> = sqlx::query_as(
                "SELECT DISTINCT ON (s.implique_id) s.implique_id, s.nature, s.motif, s.decidee_par, s.decidee_le
                   FROM ent_dis_suite s JOIN ent_dis_implique m ON m.etablissement_id = s.etablissement_id AND m.id = s.implique_id
                  WHERE s.etablissement_id = $1 AND m.incident_id = $2
                  ORDER BY s.implique_id, s.decidee_le DESC, s.cree_le DESC",
            )
            .bind(etab)
            .bind(incident_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (iid, nature, motif, par, le) in rows {
                suites.insert(
                    iid,
                    SuiteCourante {
                        nature,
                        motif,
                        decidee_par: par,
                        decidee_le: le,
                    },
                );
            }
        }
        let impliques = impliques
            .into_iter()
            .filter(|m| complet || m.ajoute_par == acteur)
            .map(|m| ImpliqueVue {
                suite: suites.remove(&m.id),
                id: m.id,
                eleve_id: m.eleve_id,
                personne_id: m.personne_id,
                designation: m
                    .designation
                    .or(m.personne_externe_libelle)
                    .unwrap_or_default(),
                role: m.role,
                temoin_anonyme_familles: m.temoin_anonyme_familles,
                actif: m.fin_le.is_none(),
                debut_le: m.debut_le,
                fin_le: m.fin_le,
                pris_en_charge_le: m.pris_en_charge_le,
            })
            .collect();
        let pieces: Vec<(Uuid, Uuid, String, bool, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, document_id, nature, gele, cree_le FROM ent_dis_incident_piece
              WHERE etablissement_id = $1 AND incident_id = $2 AND ($3 OR ajoute_par = $4) ORDER BY cree_le",
        )
        .bind(etab)
        .bind(incident_id)
        .bind(complet)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let rapports: Vec<(Uuid, Uuid, NaiveDate, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
            "SELECT id, agent_user_id, echeance, rendu_le, texte FROM ent_dis_rapport_demande
              WHERE etablissement_id = $1 AND incident_id = $2 AND ($3 OR agent_user_id = $4) ORDER BY cree_le",
        )
        .bind(etab)
        .bind(incident_id)
        .bind(complet)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let textes: Vec<(Uuid, Option<Uuid>, i16, String, DateTime<Utc>)> = if complet {
            sqlx::query_as(
                "SELECT DISTINCT ON (coalesce(implique_id, '00000000-0000-0000-0000-000000000000'::uuid))
                        id, implique_id, version, texte, valide_le
                   FROM ent_dis_texte_famille WHERE etablissement_id = $1 AND incident_id = $2
                  ORDER BY coalesce(implique_id, '00000000-0000-0000-0000-000000000000'::uuid), version DESC",
            )
            .bind(etab)
            .bind(incident_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        journaliser(
            &mut tx,
            etab,
            "incident",
            incident_id,
            "lecture",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(IncidentVue {
            id: inc.id,
            numero: inc.numero,
            survenu_le: inc.survenu_le,
            precision: inc.precision,
            lieu_type: inc.lieu_type,
            lieu_texte: inc.lieu_texte,
            seance_ref: inc.seance_ref,
            faits_internes: inc.faits_internes,
            controle_interne: inc.controle_interne,
            mesures_immediates: inc.mesures_immediates,
            gravite: inc.gravite,
            declare_par_user_id: inc.declare_par_user_id,
            fait_constate: inc.fait_constate,
            etat: inc.etat,
            pris_en_charge_par: inc.pris_en_charge_par.filter(|_| complet),
            pris_en_charge_le: inc.pris_en_charge_le,
            termine_le: inc.termine_le,
            classement_motif: inc.classement_motif.filter(|_| complet),
            fusionne_dans: inc.fusionne_dans,
            cree_le: inc.cree_le,
            categories: categories
                .into_iter()
                .map(CategorieFait::avec_drapeaux)
                .collect(),
            impliques,
            pieces: pieces
                .into_iter()
                .map(|(id, document_id, nature, gele, cree_le)| PieceVue {
                    id,
                    document_id,
                    nature,
                    gele,
                    cree_le,
                })
                .collect(),
            rapports: rapports
                .into_iter()
                .map(
                    |(id, agent_user_id, echeance, rendu_le, texte)| RapportVue {
                        id,
                        agent_user_id,
                        echeance,
                        rendu_le,
                        texte,
                    },
                )
                .collect(),
            textes_famille: textes
                .into_iter()
                .map(
                    |(id, implique_id, version, texte, valide_le)| TexteFamilleVue {
                        id,
                        implique_id,
                        version,
                        texte,
                        valide_le,
                    },
                )
                .collect(),
            vue_declarant: !complet,
        })
    }

    /// Incidents d'un élève pour le personnel. `discipline.incidents.lire` sur l'établissement : tous ; sur ses cours
    /// (professeur) : ceux qu'il a déclarés lui-même, sans suite (R-DS27).
    pub async fn discipline_incidents_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<IncidentDeLEleve>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let complet = self
            .dis_a_etab(etab, acteur, role, Action::DisciplineIncidentsLire)
            .await?;
        if complet {
            self.exiger_eleve_existe(etab, eleve_id).await?;
        } else {
            self.exiger_action_eleve(
                etab,
                acteur,
                role,
                Action::DisciplineIncidentsLire,
                eleve_id,
            )
            .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let rows: Vec<(Uuid, String, DateTime<Utc>, String, String, String, String, bool, Option<String>)> = sqlx::query_as(
            "SELECT i.id, i.numero, i.survenu_le, i.lieu_type, i.gravite, i.etat, m.role, m.fin_le IS NULL,
                    (SELECT s.nature FROM ent_dis_suite s WHERE s.etablissement_id = m.etablissement_id AND s.implique_id = m.id
                      ORDER BY s.decidee_le DESC, s.cree_le DESC LIMIT 1)
               FROM ent_dis_implique m
               JOIN ent_dis_incident i ON i.etablissement_id = m.etablissement_id AND i.id = m.incident_id
              WHERE m.etablissement_id = $1 AND m.eleve_id = $2 AND i.etat <> 'fusionne'
                AND ($3 OR i.declare_par_user_id = $4)
              ORDER BY i.survenu_le DESC, m.debut_le DESC LIMIT 500",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(complet)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| IncidentDeLEleve {
                incident_id: r.0,
                numero: r.1,
                survenu_le: r.2,
                lieu_type: r.3,
                gravite: r.4,
                etat: r.5,
                role: r.6,
                role_actif: r.7,
                suite: r.8.filter(|_| complet),
            })
            .collect())
    }

    /// Retour au déclarant (DIS-134, R-DS21) : ses déclarations, leur état et la suite **en un mot**.
    pub async fn discipline_mes_declarations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RetourDeclarant>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let rows: Vec<(Uuid, String, DateTime<Utc>, String, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Vec<String>)> = sqlx::query_as(
            "SELECT i.id, i.numero, i.survenu_le, i.etat, i.pris_en_charge_le, i.termine_le,
                    coalesce((SELECT array_agg(DISTINCT s.nature) FROM ent_dis_suite s
                                JOIN ent_dis_implique m ON m.etablissement_id = s.etablissement_id AND m.id = s.implique_id
                               WHERE m.etablissement_id = i.etablissement_id AND m.incident_id = i.id AND m.fin_le IS NULL
                                 AND s.id = (SELECT s2.id FROM ent_dis_suite s2
                                              WHERE s2.etablissement_id = s.etablissement_id AND s2.implique_id = s.implique_id
                                              ORDER BY s2.decidee_le DESC, s2.cree_le DESC LIMIT 1)), ARRAY[]::text[])
               FROM ent_dis_incident i
              WHERE i.etablissement_id = $1 AND i.declare_par_user_id = $2
              ORDER BY i.cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(id, numero, survenu_le, etat, prise, fin, natures)| {
                let natures: Vec<NatureSuite> = natures
                    .iter()
                    .filter_map(|n| NatureSuite::parse(n))
                    .collect();
                projections::retour_declarant(
                    id,
                    numero,
                    survenu_le,
                    EtatIncident::parse(&etat).unwrap_or(EtatIncident::Declare),
                    prise,
                    &natures,
                    fin,
                )
            })
            .collect())
    }

    /// Faits de l'enfant vus par sa famille (§15) : parent dont le lien a la vie scolaire (`peut_voir_vs`). Le texte
    /// rédigé pour la famille seulement (pour l'enfant, sinon pour tout l'incident) ; jamais le texte interne, ni les
    /// autres élèves, ni les témoins ; la suite de **cet** enfant. Aucun fait où l'enfant n'est que témoin ou
    /// signalant. Remplace, pour les incidents de la brique, le champ vidé par D0 (DV-06). Un fait n'est montré
    /// qu'une fois un texte rédigé pour la famille (contre-revue D1-D2, E1 : rien ne part à la déclaration).
    pub async fn discipline_faits_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<FaitFamille>, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(interdit());
        }
        let s = self
            .dossier_sections_for_actor(etab, acteur, role, eleve_id)
            .await?;
        if !s.vs {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let rows: Vec<(Uuid, Uuid, DateTime<Utc>, String, String, String, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT i.id, m.id, i.survenu_le, i.lieu_type, i.etat, m.role,
                    (SELECT s.nature FROM ent_dis_suite s WHERE s.etablissement_id = m.etablissement_id AND s.implique_id = m.id
                      ORDER BY s.decidee_le DESC, s.cree_le DESC LIMIT 1),
                    (SELECT t.texte FROM ent_dis_texte_famille t
                      WHERE t.etablissement_id = m.etablissement_id AND t.incident_id = i.id AND t.implique_id = m.id
                      ORDER BY t.version DESC LIMIT 1),
                    (SELECT t.texte FROM ent_dis_texte_famille t
                      WHERE t.etablissement_id = m.etablissement_id AND t.incident_id = i.id AND t.implique_id IS NULL
                      ORDER BY t.version DESC LIMIT 1)
               FROM ent_dis_implique m
               JOIN ent_dis_incident i ON i.etablissement_id = m.etablissement_id AND i.id = m.incident_id
              WHERE m.etablissement_id = $1 AND m.eleve_id = $2 AND m.fin_le IS NULL
                AND m.role IN ('auteur_presume', 'victime', 'implique') AND i.etat <> 'fusionne'
                -- Contre-revue D1-D2 (E1) : rien ne part vers la famille à la déclaration (§8.1, §15) ; le fait ne
                -- lui est montré qu'une fois qu'un texte lui a été rédigé (pour l'enfant ou pour tout l'incident).
                AND EXISTS (SELECT 1 FROM ent_dis_texte_famille t
                             WHERE t.etablissement_id = m.etablissement_id AND t.incident_id = i.id
                               AND (t.implique_id = m.id OR t.implique_id IS NULL))
              ORDER BY i.survenu_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
        let cats: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT ic.incident_id, c.libelle FROM ent_dis_incident_categorie ic
               JOIN ent_dis_categorie_fait c ON c.etablissement_id = ic.etablissement_id AND c.id = ic.categorie_id
              WHERE ic.etablissement_id = $1 AND ic.incident_id = ANY($2) ORDER BY c.ordre, c.libelle",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut par_incident: BTreeMap<Uuid, Vec<String>> = BTreeMap::new();
        for (i, l) in cats {
            par_incident.entry(i).or_default().push(l);
        }
        Ok(rows
            .into_iter()
            .filter_map(
                |(
                    iid,
                    _,
                    survenu_le,
                    lieu,
                    etat,
                    role_code,
                    suite,
                    texte_eleve,
                    texte_incident,
                )| {
                    projections::fait_famille(
                        iid,
                        survenu_le,
                        LieuType::parse(&lieu)?,
                        par_incident.get(&iid).cloned().unwrap_or_default(),
                        RoleImplique::parse(&role_code)?,
                        texte_eleve.or(texte_incident),
                        suite.as_deref().and_then(NatureSuite::parse),
                        EtatIncident::parse(&etat)?,
                    )
                },
            )
            .collect())
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annee_scolaire_de_septembre_a_aout() {
        assert_eq!(
            annee_scolaire(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()),
            2026
        );
        assert_eq!(
            annee_scolaire(NaiveDate::from_ymd_opt(2027, 8, 31).unwrap()),
            2026
        );
    }

    #[test]
    fn refus_classes() {
        assert!(matches!(
            refus(regles::Refus::TexteVide),
            EntDbError::Refus(RefusMetier::Invalide, _)
        ));
        assert!(matches!(
            refus(regles::Refus::SuitesManquantes),
            EntDbError::Refus(RefusMetier::Conflit, _)
        ));
        assert!(matches!(
            refus(regles::Refus::SuiteReserveeDirection),
            EntDbError::Refus(RefusMetier::Interdit, _)
        ));
    }
}
