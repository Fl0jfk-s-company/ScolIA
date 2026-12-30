//! Socle 13, lot D7 « effacement, gel, archives, droits » : dépôt de la brique `discipline` (`13_DISCIPLINE.md` §9.3,
//! §17.3 CD-44 à CD-53, §19.7 DIS-222 à DIS-228, §19.10 DIS-265, DIS-275, §21.3, §25, §32.5 DIS-316, DIS-317 ;
//! migration 2269). Règles pures : `ent_discipline::effacement`.
//!
//! Ce que porte ce module :
//! - **gel** d'un dossier (recours, contentieux, réquisition ; DIS-225) : tant qu'il tient, aucune sanction de l'élève
//!   ne s'efface et aucun texte n'est purgé ; revue datée, levée motivée ;
//! - **demande d'effacement** au changement d'établissement (DIS-223, R511-13 IV) : par l'élève majeur ou un titulaire
//!   de l'autorité parentale (en ligne, ou saisie par la direction), réponse sous deux mois, **le silence vaut
//!   acceptation** (tâche quotidienne), refus motivé, exclusion définitive jamais visée ;
//! - **terme de la scolarité** dans le second degré (DIS-222) : toutes les sanctions s'effacent ;
//! - **archive chiffrée** des textes effacés (§25) : scellés à l'effacement, lus par la direction ou le DPO sur motif
//!   tracé, éliminés au sort final (dix ans) ;
//! - **effacements à venir et faits** (preuve sans contenu, DIS-224), **attestation d'effacement** (DIS-228) ;
//! - **extraction du dossier** pour un droit d'accès, sans les tiers (DIS-265, RGPD 15 §4) et **journal des accès**
//!   au dossier (DIS-275) ;
//! - **contestation des faits** jointe par la famille ou l'élève majeur (DIS-316) ;
//! - **purge à durée** des observations et des punitions (DIS-227, §21.3).
//!
//! Tout accès passe par `TenantTx` (RLS de l'établissement) ; journal du socle et événements dans la transaction du
//! fait. Aucun contrôle de rôle codé en dur hors du profil direction exigé pour décider (comme D0 à D4).

use crate::champs_chiffres::ChampsSensibles;
use crate::discipline_d1::{journaliser, publier, refus as refus_d1};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_discipline::effacement as rx;
use ent_discipline::evenements as ev;
use ent_discipline::regles::Refus;
use ent_discipline::{
    CategorieSanction, DecisionDemande, MotifConsultation, MotifEffacement, MotifGel, Origine,
    QualiteDemandeur,
};
use serde::Serialize;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

/// Table et colonne de l'archive dans le coffre des champs sensibles (AAD liée à la ligne).
pub(crate) const TABLE_ARCHIVE: &str = "ent_dis_archive_texte";
const COLONNE_ARCHIVE: &str = "texte";
/// Purges par passage de la tâche (effacement étalé, DIS-320) : le reste attend la passe suivante.
const PURGES_PAR_PASSAGE: i64 = 500;

// ---------------------------------------------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------------------------------------------

fn refus(r: Refus) -> EntDbError {
    use Refus::*;
    match r {
        GelLeve
        | DemandeEnCours
        | DemandeDejaDecidee
        | ReponseEchue
        | RienAEffacer
        | FinScolariteDejaConstatee
        | PasEffacee
        | ArchiveEliminee => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        DemandeurNonQualifie => EntDbError::Refus(RefusMetier::Interdit, r.message()),
        _ => refus_d1(r),
    }
}

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

async fn aujourdhui(conn: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

async fn exiger_eleve(conn: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<(), EntDbError> {
    let existe: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if existe {
        Ok(())
    } else {
        Err(introuvable())
    }
}

/// Contre-revue M3 : un parent sous interdiction de communication ou ordonnance de protection n'accède à rien de la
/// discipline de l'enfant, même s'il reste destinataire d'une procédure engagée avant (`ent_eleve_lien_defense`).
async fn exiger_communicant(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    if Role::parse(role) != Some(Role::Parent) {
        return Ok(());
    }
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_defense WHERE etablissement_id = $1 AND eleve_id = $2
                          AND user_id = $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(acteur)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(interdit())
    }
}

async fn eleve_gele(conn: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<bool, EntDbError> {
    sqlx::query_scalar("SELECT public.ent_dis_eleve_gele($1, $2)")
        .bind(etab)
        .bind(eleve)
        .fetch_one(conn)
        .await
        .map_err(db)
}

// ---------------------------------------------------------------------------------------------------------------
// Commandes et vues
// ---------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct GelerDossier {
    pub eleve_id: Uuid,
    pub motif: MotifGel,
    pub reference: Option<String>,
    pub motivation: String,
    pub debut: Option<NaiveDate>,
    pub revue_le: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub enum GesteGel {
    /// Revue faite : la prochaine revue est reportée (au plus douze mois).
    Revoir { revue_le: NaiveDate },
    /// Levée motivée : l'effacement reprend à la prochaine passe de la tâche.
    Lever { motif: String },
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct GelVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub motif_code: String,
    pub reference: Option<String>,
    pub motivation: String,
    pub debut: NaiveDate,
    pub revue_le: NaiveDate,
    pub pose_le: DateTime<Utc>,
    pub leve_le: Option<DateTime<Utc>>,
    pub levee_motif: Option<String>,
}

const COLONNES_GEL: &str = "id, eleve_id, motif_code, reference, motivation, debut, revue_le, pose_le, leve_le, levee_motif";

#[derive(Debug, Clone)]
pub struct DemanderEffacement {
    /// Exigé d'un parent et de la direction ; ignoré pour l'élève (son propre dossier).
    pub eleve_id: Option<Uuid>,
    /// Saisie par la direction : qualité du demandeur et date de réception de l'écrit.
    pub qualite: Option<QualiteDemandeur>,
    pub demandee_le: Option<NaiveDate>,
    pub nouvel_etablissement: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DemandeVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub qualite: String,
    pub demandee_le: NaiveDate,
    pub nouvel_etablissement: Option<String>,
    pub reponse_due_le: NaiveDate,
    pub decision: Option<String>,
    pub decision_motif: Option<String>,
    pub decidee_le: Option<DateTime<Utc>>,
    pub executee_le: Option<DateTime<Utc>>,
    pub sanctions_effacees: Option<i16>,
}

const COLONNES_DEMANDE: &str =
    "id, eleve_id, qualite, demandee_le, nouvel_etablissement, reponse_due_le, decision, \
                                decision_motif, decidee_le, executee_le, sanctions_effacees";

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct FinScolariteVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub terme_le: NaiveDate,
    pub constatee_le: DateTime<Utc>,
    pub executee_le: Option<DateTime<Utc>>,
    pub sanctions_effacees: Option<i16>,
}

/// Sanction dont l'effacement approche : identifiants, catégorie et date, jamais un texte.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EffacementAVenir {
    pub sanction_id: Uuid,
    pub eleve_id: Uuid,
    pub categorie: String,
    pub decision_le: NaiveDate,
    pub efface_prevu_le: Option<NaiveDate>,
    pub gele: bool,
}

/// Ligne du registre des effacements (preuve sans contenu).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EffacementFait {
    pub sanction_id: Uuid,
    pub echeance: NaiveDate,
    pub motif: String,
    pub efface_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableauEffacements {
    pub a_venir: Vec<EffacementAVenir>,
    pub faits: Vec<EffacementFait>,
    pub demandes_ouvertes: Vec<DemandeVue>,
    pub gels_actifs: Vec<GelVue>,
    /// Gels dont la date de revue est passée (DIS-225 : motif et revue).
    pub gels_a_revoir: usize,
}

/// Attestation d'effacement (DIS-228) : la trace d'existence (catégorie, dates), jamais un texte.
#[derive(Debug, Clone, Serialize)]
pub struct AttestationEffacement {
    pub sanction_id: Uuid,
    pub eleve_id: Uuid,
    pub categorie: String,
    pub libelle: &'static str,
    pub decision_le: NaiveDate,
    pub efface_le: DateTime<Utc>,
    pub motif: String,
    pub motif_libelle: &'static str,
    pub texte: String,
}

/// Texte de l'archive, ouvert pour la direction ou le DPO ; `None` une fois éliminé au sort final.
#[derive(Debug, Clone, Serialize)]
pub struct TexteArchive {
    pub sanction_id: Uuid,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub colonne: String,
    pub texte: Option<String>,
    pub archive_le: DateTime<Utc>,
    pub sort_final_le: NaiveDate,
    pub elimine_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AccesDossier {
    pub cree_le: DateTime<Utc>,
    pub objet_type: String,
    pub action: String,
    pub acteur_user_id: Option<Uuid>,
    pub origine: String,
    pub motif_code: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ContestationVue {
    pub id: Uuid,
    pub procedure_id: Uuid,
    pub texte: String,
    pub deposee_le: DateTime<Utc>,
}

// ── Extraction pour un droit d'accès (DIS-265) : uniquement l'élève, jamais les tiers ─────────────────────────

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ExtraitObservation {
    pub cree_le: DateTime<Utc>,
    pub sens: String,
    pub texte: String,
    pub etat: String,
}

/// Un incident vu par l'élève : son rôle et le texte validé pour sa famille, jamais les faits internes, les autres
/// personnes ni les témoins.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ExtraitIncident {
    pub incident_id: Uuid,
    pub numero: String,
    pub survenu_le: DateTime<Utc>,
    pub lieu_type: String,
    pub role: String,
    pub texte_famille: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ExtraitPunition {
    pub numero: String,
    pub nature: String,
    pub motif_famille: String,
    pub etat: String,
    pub donnee_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ExtraitSanction {
    pub sanction_id: Uuid,
    pub categorie: String,
    pub decision_le: NaiveDate,
    pub etat: String,
    /// Faits reprochés de la procédure et motivation : vides (remplacés) si la sanction est effacée.
    pub faits_reproches: String,
    pub motivation: Option<String>,
    pub efface_prevu_le: Option<NaiveDate>,
    pub efface_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExtraitDossier {
    pub eleve_id: Uuid,
    pub extrait_le: DateTime<Utc>,
    pub observations: Vec<ExtraitObservation>,
    pub incidents: Vec<ExtraitIncident>,
    pub punitions: Vec<ExtraitPunition>,
    pub sanctions: Vec<ExtraitSanction>,
    pub contestations: Vec<ContestationVue>,
    pub gels: Vec<(String, NaiveDate, bool)>,
    pub demandes_effacement: Vec<DemandeVue>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RapportD7 {
    pub demandes_acceptees_silence: usize,
    pub demandes_executees: usize,
    pub fins_scolarite_executees: usize,
    pub archives_eliminees: u64,
    pub observations_purgees: u64,
    pub punitions_purgees: u64,
    /// Exécutions reportées par un gel.
    pub gelees: usize,
}

// ---------------------------------------------------------------------------------------------------------------
// Archive chiffrée (appelée par l'effacement de D3, dans sa transaction)
// ---------------------------------------------------------------------------------------------------------------

/// Déplace dans l'archive chiffrée chaque texte qui va être retiré par l'effacement de la sanction : motivation,
/// faits reprochés, pièces, défense, contestations, textes de l'exécution (D4). Idempotent (une ligne par objet et
/// colonne : un rejeu après restauration garde l'archive déjà scellée). Sans clé, échoue (fail-closed) : la sanction
/// n'est pas effacée et la tâche réessaiera, plutôt que de perdre un texte qui doit être archivé.
pub(crate) async fn archiver_textes_tx(
    tx: &mut TenantTx<'_>,
    champs: &ChampsSensibles,
    etab: Uuid,
    sanction_id: Uuid,
) -> Result<(), EntDbError> {
    let efface: String = sqlx::query_scalar("SELECT public.ent_dis_texte_efface()")
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
    let textes: Vec<(String, Uuid, String, Option<String>)> = sqlx::query_as(
        "WITH s AS (SELECT id, procedure_id, motivation, annulee_motif FROM ent_dis_sanction
                     WHERE etablissement_id = $1 AND id = $2)
         SELECT 'sanction', s.id, 'motivation', s.motivation FROM s
         UNION ALL SELECT 'sanction', s.id, 'annulee_motif', s.annulee_motif FROM s
         UNION ALL SELECT 'procedure', p.id, 'faits_reproches', p.faits_reproches
           FROM ent_dis_procedure p JOIN s ON p.id = s.procedure_id WHERE p.etablissement_id = $1 AND p.efface_le IS NULL
         UNION ALL SELECT 'piece', x.id, 'contenu', x.contenu
           FROM ent_dis_piece x JOIN s ON x.procedure_id = s.procedure_id WHERE x.etablissement_id = $1 AND x.efface_le IS NULL
         UNION ALL SELECT 'defense', d.id, 'texte', d.texte
           FROM ent_dis_defense d JOIN s ON d.procedure_id = s.procedure_id WHERE d.etablissement_id = $1 AND d.efface_le IS NULL
         UNION ALL SELECT 'contestation_faits', c.id, 'texte', c.texte
           FROM ent_dis_contestation_faits c JOIN s ON c.procedure_id = s.procedure_id
          WHERE c.etablissement_id = $1 AND c.efface_le IS NULL
         UNION ALL SELECT 'revocation', r.id, 'motivation', r.motivation
           FROM ent_dis_sursis_revocation r JOIN s ON r.sanction_id = s.id OR r.nouvelle_sanction_id = s.id
          WHERE r.etablissement_id = $1
         UNION ALL SELECT 'responsabilisation', m.id, 'activite', m.activite
           FROM ent_dis_responsabilisation m JOIN s ON m.sanction_id = s.id WHERE m.etablissement_id = $1
         UNION ALL SELECT 'responsabilisation', m.id, 'etat_motif', m.etat_motif
           FROM ent_dis_responsabilisation m JOIN s ON m.sanction_id = s.id WHERE m.etablissement_id = $1
         UNION ALL SELECT 'alternative', a.id, 'issue_motif', a.issue_motif
           FROM ent_dis_alternative a JOIN s ON a.sanction_id = s.id WHERE a.etablissement_id = $1
         UNION ALL SELECT 'audition', u.id, 'resume', u.resume
           FROM ent_dis_audition u JOIN s ON u.procedure_id = s.procedure_id
          WHERE u.etablissement_id = $1 AND u.efface_le IS NULL",
    )
    .bind(etab)
    .bind(sanction_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let Some(eleve): Option<Uuid> = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_dis_sanction WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(sanction_id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?
    else {
        return Ok(());
    };
    let jour = aujourdhui(tx, etab).await?;
    let sort_final = rx::sort_final(jour);
    for (objet_type, objet_id, colonne, texte) in textes {
        let Some(texte) = texte.filter(|t| !t.trim().is_empty() && *t != efface) else {
            continue;
        };
        let id = Uuid::new_v4();
        let scelle = champs
            .sceller(TABLE_ARCHIVE, COLONNE_ARCHIVE, id, &texte)
            .map_err(EntDbError::Domain)?;
        sqlx::query(
            "INSERT INTO ent_dis_archive_texte (id, etablissement_id, eleve_id, sanction_id, objet_type, objet_id, colonne,
                                                texte, sort_final_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (etablissement_id, objet_type, objet_id, colonne) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(sanction_id)
        .bind(&objet_type)
        .bind(objet_id)
        .bind(&colonne)
        .bind(scelle)
        .bind(sort_final)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------------------------------------------

impl PgEnt {
    async fn d7_staff(&self, role: &str) -> Result<(), EntDbError> {
        if Role::parse(role).is_some_and(|r| r.is_staff()) {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    async fn d7_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        self.d7_staff(role).await?;
        self.exiger_action_etab(etab, acteur, role, action).await
    }

    /// Décider (gel, réponse à une demande, terme de la scolarité) : l'action et le profil direction.
    async fn d7_decider(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        self.d7_exiger(etab, acteur, role, Action::DisciplineEffacementGerer)
            .await?;
        crate::discipline_d0::exiger_profil_direction(role)
    }

    // ── Gel (DIS-225) ───────────────────────────────────────────────────────────────────────────────────────

    /// Gèle le dossier d'un élève : l'effacement de ses sanctions et la purge de ses textes sont reportés.
    pub async fn discipline_geler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: GelerDossier,
    ) -> Result<GelVue, EntDbError> {
        self.d7_decider(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        exiger_eleve(&mut tx, etab, cmd.eleve_id).await?;
        let debut = cmd.debut.unwrap_or(jour);
        let revue = rx::revue_gel(cmd.revue_le, debut, jour).map_err(refus)?;
        let motivation = rx::motivation(&cmd.motivation).map_err(refus)?;
        let reference = ent_discipline::regles::texte_facultatif(
            cmd.reference.as_deref(),
            rx::bornes::REFERENCE_GEL,
        )
        .map_err(refus)?;
        let id = Uuid::new_v4();
        let v: GelVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_gel (id, etablissement_id, eleve_id, motif_code, reference, motivation, debut, revue_le,
                                      pose_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING {COLONNES_GEL}"
        ))
        .bind(id)
        .bind(etab)
        .bind(cmd.eleve_id)
        .bind(cmd.motif.code())
        .bind(reference)
        .bind(motivation)
        .bind(debut)
        .bind(revue)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "gel",
            id,
            "gel_pose",
            Some(acteur),
            Origine::Ecran,
            Some(cmd.motif.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::GEL_POSE,
            id,
            Some(cmd.eleve_id),
            json!({ "gel_id": id, "motif": cmd.motif.code() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Revoit (report de la revue) ou lève un gel.
    pub async fn discipline_gel_geste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        geste: GesteGel,
    ) -> Result<GelVue, EntDbError> {
        self.d7_decider(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let leve: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT leve_le FROM ent_dis_gel WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match leve {
            None => return Err(introuvable()),
            Some(Some(_)) => return Err(refus(Refus::GelLeve)),
            Some(None) => {}
        }
        let (v, action, evenement): (GelVue, &str, &str) = match geste {
            GesteGel::Revoir { revue_le } => {
                let revue = rx::revue_reportee(revue_le, jour).map_err(refus)?;
                let v = sqlx::query_as(&format!(
                    "UPDATE ent_dis_gel SET revue_le = $3 WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES_GEL}"
                ))
                .bind(etab)
                .bind(id)
                .bind(revue)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                (v, "gel_revu", ev::GEL_REVU)
            }
            GesteGel::Lever { motif } => {
                let motif = rx::motivation(&motif).map_err(refus)?;
                let v = sqlx::query_as(&format!(
                    "UPDATE ent_dis_gel SET leve_le = now(), leve_par = $3, levee_motif = $4
                      WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES_GEL}"
                ))
                .bind(etab)
                .bind(id)
                .bind(acteur)
                .bind(motif)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                (v, "gel_leve", ev::GEL_LEVE)
            }
        };
        journaliser(
            &mut tx,
            etab,
            "gel",
            id,
            action,
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            evenement,
            id,
            Some(v.eleve_id),
            json!({ "gel_id": id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Demande d'effacement au changement d'établissement (DIS-223) ────────────────────────────────────────

    /// Enregistre une demande d'effacement : en ligne par l'élève majeur ou un titulaire de l'autorité parentale
    /// d'un élève mineur, ou saisie par la direction (écrit reçu, daté du jour de réception, au plus trois jours
    /// avant). Une seule demande ouverte par élève ; il faut au moins une sanction visée non effacée.
    pub async fn discipline_demander_effacement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: DemanderEffacement,
    ) -> Result<DemandeVue, EntDbError> {
        let r = Role::parse(role);
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, qualite, demandeur, demandee_le) = match r {
            Some(Role::Eleve) => {
                let eleve: Uuid =
                    sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2")
                        .bind(etab)
                        .bind(acteur)
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(db)?
                        .ok_or_else(interdit)?;
                if !crate::eleve_photo::majeur_ou_emancipe_tx(&mut tx, etab, eleve, jour).await? {
                    return Err(refus(Refus::DemandeurNonQualifie));
                }
                (eleve, QualiteDemandeur::EleveMajeur, Some(acteur), jour)
            }
            Some(Role::Parent) => {
                let eleve = cmd.eleve_id.ok_or_else(interdit)?;
                let titulaire: bool = sqlx::query_scalar(
                    // Contre-revue M3 : un titulaire sous interdiction de communication ne dépose rien (et n'apprend
                    // pas, par « rien à effacer », si l'enfant a des sanctions).
                    "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2
                                      AND user_id = $3 AND autorite_parentale)",
                )
                .bind(etab)
                .bind(eleve)
                .bind(acteur)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !titulaire {
                    return Err(interdit());
                }
                // L'élève majeur ou émancipé demande lui-même (R511-13 IV) : ses parents ne demandent plus pour lui.
                if crate::eleve_photo::majeur_ou_emancipe_tx(&mut tx, etab, eleve, jour).await? {
                    return Err(refus(Refus::DemandeurNonQualifie));
                }
                (eleve, QualiteDemandeur::Titulaire, Some(acteur), jour)
            }
            _ => {
                drop(tx);
                self.d7_decider(etab, acteur, role).await?;
                tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let eleve = cmd.eleve_id.ok_or_else(introuvable)?;
                exiger_eleve(&mut tx, etab, eleve).await?;
                let qualite = cmd.qualite.ok_or(refus(Refus::DemandeurNonQualifie))?;
                let le = cmd.demandee_le.unwrap_or(jour);
                if le > jour {
                    return Err(refus(Refus::DateFuture));
                }
                if le < jour - Duration::days(3) {
                    return Err(refus(Refus::DatesExecution));
                }
                (eleve, qualite, None, le)
            }
        };
        let nouvel = ent_discipline::regles::texte_facultatif(
            cmd.nouvel_etablissement.as_deref(),
            rx::bornes::NOUVEL_ETABLISSEMENT,
        )
        .map_err(refus)?;
        if visees(&mut tx, etab, eleve, false).await? == 0 {
            return Err(refus(Refus::RienAEffacer));
        }
        let ouverte: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_dis_demande_effacement WHERE etablissement_id = $1 AND eleve_id = $2
                              AND decision IS NULL)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouverte {
            return Err(refus(Refus::DemandeEnCours));
        }
        let id = Uuid::new_v4();
        let v: DemandeVue = sqlx::query_as(&format!(
            "INSERT INTO ent_dis_demande_effacement (id, etablissement_id, eleve_id, qualite, demandeur_user_id, saisie_par,
                                                     demandee_le, nouvel_etablissement, reponse_due_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING {COLONNES_DEMANDE}"
        ))
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(qualite.code())
        .bind(demandeur)
        .bind(acteur)
        .bind(demandee_le)
        .bind(nouvel)
        .bind(rx::reponse_due(demandee_le))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let origine = if demandeur.is_some() {
            "en_ligne"
        } else {
            "saisie_direction"
        };
        journaliser(
            &mut tx,
            etab,
            "demande_effacement",
            id,
            "demande_effacement",
            Some(acteur),
            Origine::Ecran,
            Some(origine),
        )
        .await?;
        publier(&mut tx, etab, ev::DEMANDE_EFFACEMENT, id, Some(eleve),
                json!({ "demande_id": id, "reponse_due_le": v.reponse_due_le.to_string(), "famille": true }), acteur)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Accepte ou refuse (motivé) une demande, avant l'échéance de deux mois. Une acceptation s'exécute aussitôt,
    /// sauf gel (elle attend alors la levée).
    pub async fn discipline_decider_demande_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        accepter: bool,
        motif: Option<String>,
    ) -> Result<DemandeVue, EntDbError> {
        self.d7_decider(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let d: DemandeVue = sqlx::query_as(&format!(
            "SELECT {COLONNES_DEMANDE} FROM ent_dis_demande_effacement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if d.decision.is_some() {
            return Err(refus(Refus::DemandeDejaDecidee));
        }
        rx::controler_decision(d.reponse_due_le, jour).map_err(refus)?;
        let (decision, motif) = if accepter {
            (DecisionDemande::Acceptee, None)
        } else {
            let m = motif.ok_or(refus(Refus::MotivationTropCourte))?;
            (
                DecisionDemande::Refusee,
                Some(rx::motivation(&m).map_err(refus)?),
            )
        };
        sqlx::query(
            "UPDATE ent_dis_demande_effacement SET decision = $3, decision_motif = $4, decidee_par = $5, decidee_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(decision.code())
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "demande_effacement",
            id,
            "demande_decidee",
            Some(acteur),
            Origine::Ecran,
            Some(decision.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::DEMANDE_EFFACEMENT_DECIDEE,
            id,
            Some(d.eleve_id),
            json!({ "demande_id": id, "decision": decision.code(), "famille": true }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        if accepter {
            self.d7_executer_demande(etab, id, Some(acteur)).await?;
        }
        self.d7_demande(etab, id).await
    }

    async fn d7_demande(&self, etab: Uuid, id: Uuid) -> Result<DemandeVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(&format!(
            "SELECT {COLONNES_DEMANDE} FROM ent_dis_demande_effacement WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    /// Demandes de l'élève connecté (élève majeur) ou d'un enfant (titulaire), pour suivre la réponse.
    pub async fn discipline_mes_demandes_effacement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeVue>, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            return Err(interdit());
        }
        let parent = Role::parse(role) == Some(Role::Parent);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Contre-revue M3 : un parent ne suit plus la demande d'un enfant dont il ne reçoit plus les informations.
        sqlx::query_as(&format!(
            "SELECT {COLONNES_DEMANDE} FROM ent_dis_demande_effacement d
              WHERE etablissement_id = $1 AND demandeur_user_id = $2
                AND (NOT $3 OR EXISTS (SELECT 1 FROM ent_eleve_lien_famille l
                                        WHERE l.etablissement_id = d.etablissement_id AND l.eleve_id = d.eleve_id
                                          AND l.user_id = $2))
              ORDER BY demandee_le DESC, id"
        ))
        .bind(etab)
        .bind(acteur)
        .bind(parent)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    // ── Terme de la scolarité dans le second degré (DIS-222) ────────────────────────────────────────────────

    /// Constate le terme de la scolarité dans le second degré : toutes les sanctions s'effacent (sauf gel).
    pub async fn discipline_constater_fin_scolarite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        terme_le: NaiveDate,
    ) -> Result<FinScolariteVue, EntDbError> {
        self.d7_decider(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        exiger_eleve(&mut tx, etab, eleve_id).await?;
        if terme_le > jour {
            return Err(refus(Refus::DateFuture));
        }
        let id = Uuid::new_v4();
        let inseree: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO ent_dis_fin_scolarite (id, etablissement_id, eleve_id, terme_le, constatee_par)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (etablissement_id, eleve_id) DO NOTHING RETURNING id",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve_id)
        .bind(terme_le)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if inseree.is_none() {
            return Err(refus(Refus::FinScolariteDejaConstatee));
        }
        journaliser(
            &mut tx,
            etab,
            "fin_scolarite",
            id,
            "fin_scolarite",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::FIN_SCOLARITE_CONSTATEE,
            id,
            Some(eleve_id),
            json!({ "fin_scolarite_id": id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.d7_executer_fin_scolarite(etab, id, Some(acteur))
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, eleve_id, terme_le, constatee_le, executee_le, sanctions_effacees FROM ent_dis_fin_scolarite
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)
    }

    // ── Exécution des effacements (demande, terme de la scolarité) ─────────────────────────────────────────

    /// Exécute une demande acceptée (sauf gel) : chaque sanction visée est effacée en profondeur, l'exclusion
    /// définitive exceptée. Rend `true` si la demande est exécutée.
    async fn d7_executer_demande(
        &self,
        etab: Uuid,
        id: Uuid,
        acteur: Option<Uuid>,
    ) -> Result<bool, EntDbError> {
        let ligne: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT eleve_id, demandee_le FROM ent_dis_demande_effacement
              WHERE etablissement_id = $1 AND id = $2 AND decision IN ('acceptee', 'acceptee_silence') AND executee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let Some((eleve, le)) = ligne else {
            return Ok(false);
        };
        let Some(n) = self
            .d7_effacer_eleve(etab, eleve, MotifEffacement::Demande, le, acteur)
            .await?
        else {
            return Ok(false);
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_dis_demande_effacement SET executee_le = now(), sanctions_effacees = $3
              WHERE etablissement_id = $1 AND id = $2 AND executee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(n)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "demande_effacement",
            id,
            "demande_executee",
            acteur,
            Origine::Systeme,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(true)
    }

    async fn d7_executer_fin_scolarite(
        &self,
        etab: Uuid,
        id: Uuid,
        acteur: Option<Uuid>,
    ) -> Result<bool, EntDbError> {
        let ligne: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT eleve_id, terme_le FROM ent_dis_fin_scolarite
              WHERE etablissement_id = $1 AND id = $2 AND executee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let Some((eleve, terme)) = ligne else {
            return Ok(false);
        };
        let Some(n) = self
            .d7_effacer_eleve(etab, eleve, MotifEffacement::FinScolarite, terme, acteur)
            .await?
        else {
            return Ok(false);
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_dis_fin_scolarite SET executee_le = now(), sanctions_effacees = $3
              WHERE etablissement_id = $1 AND id = $2 AND executee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(n)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(true)
    }

    /// Efface toutes les sanctions de l'élève visées par le motif (demande : sauf l'exclusion définitive ; terme de la
    /// scolarité : toutes). `None` si un gel
    /// tient : rien n'est effacé. Chaque sanction s'efface dans sa propre transaction (idempotent).
    async fn d7_effacer_eleve(
        &self,
        etab: Uuid,
        eleve: Uuid,
        motif: MotifEffacement,
        echeance: NaiveDate,
        acteur: Option<Uuid>,
    ) -> Result<Option<i16>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if eleve_gele(&mut tx, etab, eleve).await? {
            return Ok(None);
        }
        let toutes = motif == MotifEffacement::FinScolarite;
        let brique: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, categorie FROM ent_dis_sanction
              WHERE etablissement_id = $1 AND eleve_id = $2 AND efface_le IS NULL ORDER BY decision_le, id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let mut n: i16 = 0;
        for (id, categorie) in brique {
            let visee =
                toutes || CategorieSanction::parse(&categorie).is_some_and(rx::visee_par_demande);
            if visee
                && self
                    .d3_effacer(etab, id, echeance, motif.code(), acteur)
                    .await?
            {
                n += 1;
            }
        }
        Ok(Some(n))
    }

    // ── Effacements à venir et faits, attestation (DIS-224, DIS-228) ────────────────────────────────────────

    /// Tableau de l'effacement : sanctions qui s'effacent d'ici `jusqu_au` (gel signalé), registre des effacements
    /// (preuve sans contenu), demandes ouvertes, gels actifs. Jamais un texte.
    pub async fn discipline_effacements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<TableauEffacements, EntDbError> {
        self.d7_exiger(etab, acteur, role, Action::DisciplineEffacementGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let borne = jusqu_au.unwrap_or(jour + Duration::days(90));
        let a_venir: Vec<EffacementAVenir> = sqlx::query_as(
            "SELECT id AS sanction_id, eleve_id, categorie, decision_le, efface_prevu_le,
                    public.ent_dis_eleve_gele(etablissement_id, eleve_id) AS gele
               FROM ent_dis_sanction
              WHERE etablissement_id = $1 AND efface_le IS NULL AND efface_prevu_le <= $2
              ORDER BY efface_prevu_le, id LIMIT 500",
        )
        .bind(etab)
        .bind(borne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let faits: Vec<EffacementFait> = sqlx::query_as(
            "SELECT sanction_id, echeance, motif, created_at AS efface_le FROM ent_dis_effacement
              WHERE etablissement_id = $1 ORDER BY created_at DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let demandes_ouvertes: Vec<DemandeVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_DEMANDE} FROM ent_dis_demande_effacement
              WHERE etablissement_id = $1 AND (decision IS NULL OR (decision <> 'refusee' AND executee_le IS NULL))
              ORDER BY reponse_due_le, id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let gels_actifs: Vec<GelVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_GEL} FROM ent_dis_gel WHERE etablissement_id = $1 AND leve_le IS NULL ORDER BY revue_le, id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let gels_a_revoir = gels_actifs.iter().filter(|g| g.revue_le <= jour).count();
        Ok(TableauEffacements {
            a_venir,
            faits,
            demandes_ouvertes,
            gels_actifs,
            gels_a_revoir,
        })
    }

    /// Attestation d'effacement d'une sanction (à la demande de la famille, DIS-228) : catégorie, dates et motif.
    pub async fn discipline_attestation_effacement_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        sanction_id: Uuid,
    ) -> Result<AttestationEffacement, EntDbError> {
        self.d7_exiger(etab, acteur, role, Action::DisciplineEffacementGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(Uuid, String, NaiveDate, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
            "SELECT s.eleve_id, s.categorie, s.decision_le, s.efface_le, r.motif
               FROM ent_dis_sanction s
               LEFT JOIN ent_dis_effacement r ON r.etablissement_id = s.etablissement_id AND r.sanction_id = s.id
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(sanction_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve, categorie, decision_le, efface_le, motif) = ligne.ok_or_else(introuvable)?;
        let efface_le = efface_le.ok_or(refus(Refus::PasEffacee))?;
        let motif = motif.unwrap_or_else(|| MotifEffacement::DelaiReglementaire.code().to_string());
        let libelle = CategorieSanction::parse(&categorie)
            .map(|c| c.libelle())
            .unwrap_or("Sanction");
        let motif_libelle = MotifEffacement::parse(&motif)
            .map(|m| m.libelle())
            .unwrap_or("Effacement");
        let texte = format!(
            "La sanction « {libelle} » décidée le {} a été effacée du dossier administratif de l'élève le {} ({}), en \
             application de l'article R511-13 IV du code de l'éducation. Elle ne figure plus dans aucun document \
             communiqué par l'établissement.",
            decision_le.format("%d/%m/%Y"),
            efface_le.format("%d/%m/%Y"),
            motif_libelle.to_lowercase(),
        );
        journaliser(
            &mut tx,
            etab,
            "sanction",
            sanction_id,
            "attestation_effacement",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AttestationEffacement {
            sanction_id,
            eleve_id: eleve,
            categorie,
            libelle,
            decision_le,
            efface_le,
            motif,
            motif_libelle,
            texte,
        })
    }

    // ── Archive chiffrée (§25) ──────────────────────────────────────────────────────────────────────────────

    /// Ouvre l'archive des textes effacés d'un élève, sur motif codé tracé au journal (direction, DPO). Un texte
    /// éliminé au sort final est rendu vide.
    pub async fn discipline_consulter_archive_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        motif: MotifConsultation,
    ) -> Result<Vec<TexteArchive>, EntDbError> {
        self.d7_exiger(etab, acteur, role, Action::DisciplineArchivesConsulter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve(&mut tx, etab, eleve_id).await?;
        #[allow(clippy::type_complexity)]
        let lignes: Vec<(Uuid, Uuid, String, Uuid, String, Option<String>, DateTime<Utc>, NaiveDate, Option<DateTime<Utc>>)> =
            sqlx::query_as(
                "SELECT id, sanction_id, objet_type, objet_id, colonne, texte, archive_le, sort_final_le, elimine_le
                   FROM ent_dis_archive_texte WHERE etablissement_id = $1 AND eleve_id = $2
                  ORDER BY archive_le, objet_type, colonne",
            )
            .bind(etab)
            .bind(eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let champs = self.infirmerie_repo().champs();
        let mut out = Vec::with_capacity(lignes.len());
        for (
            id,
            sanction_id,
            objet_type,
            objet_id,
            colonne,
            texte,
            archive_le,
            sort_final_le,
            elimine_le,
        ) in lignes
        {
            let texte = champs
                .ouvrir_opt(TABLE_ARCHIVE, COLONNE_ARCHIVE, id, texte)
                .map_err(EntDbError::Domain)?;
            out.push(TexteArchive {
                sanction_id,
                objet_type,
                objet_id,
                colonne,
                texte,
                archive_le,
                sort_final_le,
                elimine_le,
            });
        }
        journaliser(
            &mut tx,
            etab,
            "eleve",
            eleve_id,
            "archive_consultee",
            Some(acteur),
            Origine::Ecran,
            Some(motif.code()),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::ARCHIVE_CONSULTEE,
            eleve_id,
            None,
            json!({ "eleve_id": eleve_id, "motif": motif.code(), "textes": out.len() }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── Droit d'accès et journal des accès (DIS-265, DIS-275) ───────────────────────────────────────────────

    /// Extrait le dossier disciplinaire d'un élève pour un droit d'accès (RGPD 15) : ses observations, ses rôles
    /// dans les incidents (avec le seul texte validé pour la famille), ses punitions, ses sanctions (les effacées
    /// réduites à leur trace), ses contestations, gels et demandes. **Jamais** un autre élève, un témoin, un
    /// signalant ni un fait interne (RGPD 15 §4). Tracé au journal.
    pub async fn discipline_extraire_dossier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<ExtraitDossier, EntDbError> {
        self.d7_exiger(etab, acteur, role, Action::DisciplineDossierExtraire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve(&mut tx, etab, eleve_id).await?;
        let observations: Vec<ExtraitObservation> = sqlx::query_as(
            "SELECT cree_le, sens, texte, etat FROM ent_dis_observation
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Le rôle de l'élève lui-même, seulement s'il entre à son dossier (auteur présumé, victime, impliqué) ; le
        // texte famille le plus récent qui le concerne (ou commun) : jamais les faits internes.
        let incidents: Vec<ExtraitIncident> = sqlx::query_as(
            "SELECT i.id AS incident_id, i.numero, i.survenu_le, i.lieu_type, m.role,
                    (SELECT tf.texte FROM ent_dis_texte_famille tf
                      WHERE tf.etablissement_id = i.etablissement_id AND tf.incident_id = i.id
                        AND (tf.implique_id IS NULL OR tf.implique_id = m.id)
                      ORDER BY (tf.implique_id IS NULL), tf.version DESC LIMIT 1) AS texte_famille
               FROM ent_dis_implique m
               JOIN ent_dis_incident i ON i.etablissement_id = m.etablissement_id AND i.id = m.incident_id
              WHERE m.etablissement_id = $1 AND m.eleve_id = $2 AND m.role IN ('auteur_presume', 'victime', 'implique')
                AND i.etat <> 'fusionne'
              ORDER BY i.survenu_le, i.id",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let punitions: Vec<ExtraitPunition> = sqlx::query_as(
            "SELECT numero, nature, motif_famille, etat, donnee_le FROM ent_dis_punition
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY donnee_le, id",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let sanctions: Vec<ExtraitSanction> = sqlx::query_as(
            "SELECT s.id AS sanction_id, s.categorie, s.decision_le, s.etat, p.faits_reproches, s.motivation,
                    s.efface_prevu_le, s.efface_le
               FROM ent_dis_sanction s
               JOIN ent_dis_procedure p ON p.etablissement_id = s.etablissement_id AND p.id = s.procedure_id
              WHERE s.etablissement_id = $1 AND s.eleve_id = $2 ORDER BY s.decision_le, s.id",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let contestations: Vec<ContestationVue> = sqlx::query_as(
            "SELECT id, procedure_id, texte, deposee_le FROM ent_dis_contestation_faits
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY deposee_le, id",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let gels: Vec<(String, NaiveDate, bool)> = sqlx::query_as(
            "SELECT motif_code, debut, leve_le IS NULL FROM ent_dis_gel WHERE etablissement_id = $1 AND eleve_id = $2
              ORDER BY debut, id",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let demandes_effacement: Vec<DemandeVue> = sqlx::query_as(&format!(
            "SELECT {COLONNES_DEMANDE} FROM ent_dis_demande_effacement WHERE etablissement_id = $1 AND eleve_id = $2
              ORDER BY demandee_le, id"
        ))
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "eleve",
            eleve_id,
            "dossier_extrait",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::DOSSIER_EXTRAIT,
            eleve_id,
            None,
            json!({ "eleve_id": eleve_id }),
            acteur,
        )
        .await?;
        let extrait_le: DateTime<Utc> = sqlx::query_scalar("SELECT now()")
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ExtraitDossier {
            eleve_id,
            extrait_le,
            observations,
            incidents,
            punitions,
            sanctions,
            contestations,
            gels,
            demandes_effacement,
        })
    }

    /// Journal des accès au dossier disciplinaire d'un élève (DIS-275) : qui a lu ou agi sur l'élève, ses incidents,
    /// ses procédures et ses sanctions ; codes seulement, jamais un texte.
    pub async fn discipline_journal_acces_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<AccesDossier>, EntDbError> {
        self.d7_exiger(etab, acteur, role, Action::DisciplineDossierExtraire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_eleve(&mut tx, etab, eleve_id).await?;
        let lignes: Vec<AccesDossier> = sqlx::query_as(
            "WITH objets AS (
                SELECT 'eleve'::text AS t, $2::uuid AS id
                UNION ALL SELECT 'incident', incident_id FROM ent_dis_implique WHERE etablissement_id = $1 AND eleve_id = $2
                UNION ALL SELECT 'procedure', id FROM ent_dis_procedure WHERE etablissement_id = $1 AND eleve_id = $2
                UNION ALL SELECT 'sanction', id FROM ent_dis_sanction WHERE etablissement_id = $1 AND eleve_id = $2
                UNION ALL SELECT 'gel', id FROM ent_dis_gel WHERE etablissement_id = $1 AND eleve_id = $2
                UNION ALL SELECT 'demande_effacement', id FROM ent_dis_demande_effacement
                           WHERE etablissement_id = $1 AND eleve_id = $2)
             SELECT j.cree_le, j.objet_type, j.action, j.acteur_user_id, j.origine, j.motif_code
               FROM ent_dis_journal j JOIN objets o ON o.t = j.objet_type AND o.id = j.objet_id
              WHERE j.etablissement_id = $1
              ORDER BY j.cree_le DESC, j.id LIMIT 1000",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "eleve",
            eleve_id,
            "journal_acces_lu",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(lignes)
    }

    // ── Contestation des faits (DIS-316) ────────────────────────────────────────────────────────────────────

    /// La famille (titulaire destinataire) ou l'élève majeur joint une contestation des faits à la procédure :
    /// annexée, les faits ne changent pas. Jamais sur une procédure dont la sanction est effacée.
    pub async fn discipline_contester_faits_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
        texte: &str,
    ) -> Result<ContestationVue, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _etat) = crate::discipline_d3::acces_famille_procedure(
            &mut tx,
            etab,
            acteur,
            role,
            procedure_id,
            jour,
        )
        .await?;
        exiger_communicant(&mut tx, etab, acteur, role, eleve).await?;
        let effacee: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_dis_sanction WHERE etablissement_id = $1 AND procedure_id = $2
                              AND etat = 'effacee')",
        )
        .bind(etab)
        .bind(procedure_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if effacee {
            return Err(interdit());
        }
        let texte = rx::contestation(texte).map_err(refus)?;
        let id = Uuid::new_v4();
        let v: ContestationVue = sqlx::query_as(
            "INSERT INTO ent_dis_contestation_faits (id, etablissement_id, eleve_id, procedure_id, auteur_user_id, texte)
             VALUES ($1, $2, $3, $4, $5, $6) RETURNING id, procedure_id, texte, deposee_le",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(procedure_id)
        .bind(acteur)
        .bind(texte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "contestation_faits",
            id,
            "contestation_jointe",
            Some(acteur),
            Origine::Ecran,
            None,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            ev::CONTESTATION_JOINTE,
            id,
            Some(eleve),
            json!({ "contestation_id": id, "procedure_id": procedure_id }),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Contestations jointes à une procédure : la direction qui la conduit, ou la famille qui y accède.
    pub async fn discipline_contestations_faits_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        procedure_id: Uuid,
    ) -> Result<Vec<ContestationVue>, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        if matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let (eleve, _) = crate::discipline_d3::acces_famille_procedure(
                &mut tx,
                etab,
                acteur,
                role,
                procedure_id,
                jour,
            )
            .await?;
            exiger_communicant(&mut tx, etab, acteur, role, eleve).await?;
        } else {
            self.d7_exiger(etab, acteur, role, Action::DisciplineProceduresEngager)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, procedure_id, texte, deposee_le FROM ent_dis_contestation_faits
              WHERE etablissement_id = $1 AND procedure_id = $2 ORDER BY deposee_le, id",
        )
        .bind(etab)
        .bind(procedure_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    // ── Tâche quotidienne (appelée par celle de D0) ─────────────────────────────────────────────────────────

    /// Passe quotidienne du lot D7, idempotente : le silence de deux mois vaut acceptation ; demandes acceptées et
    /// termes de scolarité exécutés (sauf gel) ; textes archivés éliminés au sort final ; observations et punitions
    /// purgées à leur durée (sauf gel), par paquets.
    pub async fn discipline_d7_quotidienne(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<RapportD7, EntDbError> {
        let mut rapport = RapportD7::default();
        // 1. Silence de la direction : acceptation à l'échéance (R511-13 IV).
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let echues: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_dis_demande_effacement SET decision = 'acceptee_silence', decidee_le = now()
              WHERE etablissement_id = $1 AND decision IS NULL AND reponse_due_le < $2
              RETURNING id, eleve_id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id, eleve) in &echues {
            journaliser(
                &mut tx,
                etab,
                "demande_effacement",
                *id,
                "demande_decidee",
                None,
                Origine::Systeme,
                Some(DecisionDemande::AccepteeSilence.code()),
            )
            .await?;
            tx.publier(ent_events::MetierEventDraft {
                etablissement_id: etab,
                type_name: ev::DEMANDE_EFFACEMENT_DECIDEE.into(),
                aggregate: ent_events::AggregateKind::Discipline,
                aggregate_id: *id,
                eleve_id: Some(*eleve),
                payload: json!({ "demande_id": id, "decision": DecisionDemande::AccepteeSilence.code(), "famille": true }),
                actor_user_id: None,
            })
            .await?;
        }
        tx.commit().await.map_err(db)?;
        rapport.demandes_acceptees_silence = echues.len();
        // 2. Exécutions en attente (acceptées, ou retenues par un gel désormais levé).
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let demandes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_dis_demande_effacement
              WHERE etablissement_id = $1 AND decision IN ('acceptee', 'acceptee_silence') AND executee_le IS NULL
              ORDER BY decidee_le, id LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let fins: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_dis_fin_scolarite WHERE etablissement_id = $1 AND executee_le IS NULL
              ORDER BY constatee_le, id LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        for id in demandes {
            if self.d7_executer_demande(etab, id, None).await? {
                rapport.demandes_executees += 1;
            } else {
                rapport.gelees += 1;
            }
        }
        for id in fins {
            if self.d7_executer_fin_scolarite(etab, id, None).await? {
                rapport.fins_scolarite_executees += 1;
            } else {
                rapport.gelees += 1;
            }
        }
        // 3. Sort final de l'archive : le texte est éliminé, la ligne reste comme preuve.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        rapport.archives_eliminees = sqlx::query(
            "UPDATE ent_dis_archive_texte SET texte = NULL, elimine_le = now()
              WHERE etablissement_id = $1 AND elimine_le IS NULL AND sort_final_le <= $2",
        )
        .bind(etab)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        // 4. Purges à durée (§21.3), hors élèves gelés, par paquets (effacement étalé, DIS-320).
        let avant_obs = rx::observations_purgeables_avant(jour);
        rapport.observations_purgees = sqlx::query(
            "UPDATE ent_dis_observation SET texte = public.ent_dis_texte_purge(), purge_le = now()
              WHERE etablissement_id = $1 AND id IN (
                    SELECT id FROM ent_dis_observation
                     WHERE etablissement_id = $1 AND purge_le IS NULL AND cree_le < ($2::date)::timestamptz
                       AND NOT public.ent_dis_eleve_gele(etablissement_id, eleve_id)
                     ORDER BY cree_le, id LIMIT $3)",
        )
        .bind(etab)
        .bind(avant_obs)
        .bind(PURGES_PAR_PASSAGE)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let un_an = rx::punitions_purgeables_avant(jour);
        rapport.punitions_purgees = sqlx::query(
            "UPDATE ent_dis_punition
                SET motif_famille = public.ent_dis_texte_purge(), motif_interne = NULL, travail = NULL,
                    etat_motif = CASE WHEN etat_motif IS NULL THEN NULL ELSE public.ent_dis_texte_purge() END,
                    purge_le = now()
              WHERE etablissement_id = $1 AND id IN (
                    SELECT id FROM ent_dis_punition
                     WHERE etablissement_id = $1 AND purge_le IS NULL AND donnee_le < ($2::date)::timestamptz
                       AND NOT public.ent_dis_eleve_gele(etablissement_id, eleve_id)
                     ORDER BY donnee_le, id LIMIT $3)",
        )
        .bind(etab)
        .bind(un_an)
        .bind(PURGES_PAR_PASSAGE)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let purges =
            rapport.observations_purgees + rapport.punitions_purgees + rapport.archives_eliminees;
        if purges > 0 {
            // Événement agrégé, sans élève (DIS-320) ; le journal garde la trace codée.
            journaliser(
                &mut tx,
                etab,
                "purge",
                etab,
                "purge_effectuee",
                None,
                Origine::Systeme,
                None,
            )
            .await?;
            tx.publier(ent_events::MetierEventDraft {
                etablissement_id: etab,
                type_name: ev::PURGE_EFFECTUEE.into(),
                aggregate: ent_events::AggregateKind::Discipline,
                aggregate_id: etab,
                eleve_id: None,
                payload: json!({ "observations": rapport.observations_purgees, "punitions": rapport.punitions_purgees,
                                 "archives": rapport.archives_eliminees }),
                actor_user_id: None,
            })
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(rapport)
    }
}

/// Nombre de sanctions de l'élève visées par un effacement (`toutes` : terme de la scolarité ; sinon : demande).
async fn visees(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    toutes: bool,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM ent_dis_sanction WHERE etablissement_id = $1 AND eleve_id = $2 AND efface_le IS NULL
                  AND ($3 OR categorie NOT IN ('exclusion_definitive', 'exclusion_definitive_service')))",
    )
    .bind(etab)
    .bind(eleve)
    .bind(toutes)
    .fetch_one(conn)
    .await
    .map_err(db)
}
