//! Socle 35 inclusion, lot IN2a : besoins signalés, dossiers en préparation, avis du médecin
//! (`35_INCLUSION.md` §9.1, §9.2, §13.2 ; INC-110, 113, 115, 116, 118, 119 ; R-INC1, R-INC3, R-INC4). Migration 6418.
//!
//! - **Signaler un besoin** (INC-110) : texte court, sans diagnostic (refus des mots de trouble), scellé au repos ; lu
//!   des seuls gestionnaires (direction, référents) ; le signaleur ne relit rien.
//! - **Dossier** (INC-113, 118) : piste PPRE, PAP ou MDPH ; étapes datées en ajout seul ; clôture motivée.
//! - **Avis du médecin** (INC-115, 116) : demandé pour un PAP, rendu par le médecin du cercle de soins, **favorable ou
//!   défavorable, sans motif** ; un avis favorable ouvre la rédaction (R-INC4). Exige le niveau santé N-1.
//! - La signature, la version figée et la mise en vigueur sont l'objet d'IN2b.
//!
//! Aucune donnée médicale ni diagnostic. Événements à enveloppe neutre (identifiants seulement).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inclusion_in1::{evenement, inc_tracer, inc_tracer_lecture};
use crate::inclusion_in2b::VersionResume;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2::exiger_n1;
use crate::sante_s2c::{jour_etab, soignant_du_cercle};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const BESOIN_SIGNALE: &str = "inclusion.besoin_signale";
    pub const DOSSIER_OUVERT: &str = "inclusion.dossier_ouvert";
    pub const AVIS_DEMANDE: &str = "inclusion.avis_demande";
    pub const AVIS_RECU: &str = "inclusion.avis_recu";
    pub const DOSSIER_CLOS: &str = "inclusion.dossier_clos";
}

const T_BESOIN: &str = "ent_inc_besoin_signale";
pub const TEXTE_MAX: usize = 300;
const PISTES: [&str; 3] = ["ppre", "pap", "mdph"];
const MOTIFS_FIN: [&str; 5] = [
    "besoin_couvert",
    "depart",
    "passage_pps",
    "refus",
    "sans_suite",
];
/// Débuts de mots qui nomment un trouble ou un diagnostic : refusés dans un besoin signalé (R-INC1).
const MOTS_DIAGNOSTIC: [&str; 25] = [
    "dys",
    "tdah",
    "tda",
    "autis",
    "trouble",
    "handicap",
    "épilep",
    "epilep",
    "diagnostic",
    "maladi",
    "tsa",
    "hpi",
    "asperger",
    "hyperacti",
    "dépress",
    "depress",
    "anxi",
    "toc",
    "tnd",
    "bipolaire",
    "surdit",
    "malvoyan",
    "trisomie",
    "orthophon",
    "ritaline",
];

/// Vrai si le texte nomme un trouble ou un diagnostic. Les accents décomposés, les caractères invisibles et les sigles
/// pointés (« T.D.A.H ») sont normalisés avant la recherche ; « évaluation diagnostique » reste permise.
pub fn nomme_un_diagnostic(texte: &str) -> bool {
    let propre: String = texte
        .chars()
        .filter(|c| !matches!(*c, '\u{0300}'..='\u{036F}' | '\u{200B}'..='\u{200F}' | '\u{00AD}' | '\u{2060}' | '\u{FEFF}'))
        .collect::<String>()
        .to_lowercase();
    let sans_points = propre.replace('.', "");
    [propre.as_str(), sans_points.as_str()].iter().any(|t| {
        t.split(|c: char| !c.is_alphabetic()).any(|m| {
            !m.is_empty()
                && MOTS_DIAGNOSTIC.iter().any(|d| {
                    if d.len() <= 3 && *d != "dys" {
                        m == *d
                    } else {
                        m.starts_with(d)
                    }
                })
        })
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauBesoin {
    pub eleve_id: Uuid,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BesoinVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub signale_le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirDossier {
    pub eleve_id: Uuid,
    pub piste: String,
    pub echeance: Option<NaiveDate>,
    pub besoin_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EtapeVue {
    pub etape: String,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AvisVue {
    pub demande_le: DateTime<Utc>,
    pub sens: Option<String>,
    pub rendu_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DossierVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub piste: String,
    pub etape: String,
    pub echeance: Option<NaiveDate>,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub motif_fin: Option<String>,
    #[sqlx(skip)]
    pub etapes: Vec<EtapeVue>,
    #[sqlx(skip)]
    pub avis: Vec<AvisVue>,
    #[sqlx(skip)]
    pub versions: Vec<VersionResume>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClorePayload {
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RendreAvisInclusion {
    pub sens: String,
}

/// Ce que voit le médecin d'une demande d'avis : l'élève et la date, jamais la piste ni le besoin.
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AvisARendre {
    pub dossier_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub demande_le: DateTime<Utc>,
}

const COLONNES_DOSSIER: &str = "d.id, d.eleve_id, e.nom, e.prenom, d.piste, d.etape, d.echeance, d.ouvert_le, d.clos_le, d.motif_fin";

pub(crate) async fn ajouter_etape(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
    etape: &str,
    par: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_inc_dossier SET etape = $3, version = version + 1 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(dossier).bind(etape).execute(&mut *conn).await.map_err(db)?;
    sqlx::query("INSERT INTO ent_inc_dossier_etape (id, etablissement_id, dossier_id, etape, par, le) VALUES ($1, $2, $3, $4, $5, clock_timestamp())")
        .bind(Uuid::new_v4()).bind(etab).bind(dossier).bind(etape).bind(par).execute(conn).await.map_err(db)?;
    Ok(())
}

/// Dossier verrouillé, non clos : `(eleve_id, piste, etape)`.
pub(crate) async fn dossier_ouvert(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(Uuid, String, String), EntDbError> {
    let d: Option<(Uuid, String, String)> = sqlx::query_as(
        "SELECT eleve_id, piste, etape FROM ent_inc_dossier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?;
    let d = d.ok_or_else(introuvable)?;
    if d.2 == "clos" {
        return Err(refus(RefusMetier::Conflit, "Ce dossier est clos."));
    }
    Ok(d)
}

pub(crate) async fn eleve_actif(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 AND status = 'actif')")
        .bind(etab).bind(eleve).fetch_one(conn).await.map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

impl PgEnt {
    /// Qui peut signaler un besoin pour cet élève : un gestionnaire, le professeur de l'élève, la vie scolaire,
    /// l'infirmerie, le psychologue ou l'AESH qui l'accompagne ce jour.
    async fn in2_peut_signaler(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        if self
            .in1_gestionnaire(&mut *conn, etab, acteur, role)
            .await
            .is_ok()
        {
            return Ok(());
        }
        let ok = match Role::parse(role) {
            Some(Role::Prof) => self.staff_eleve(etab, acteur, role, Action::AmenagementsLire, eleve).await?,
            Some(Role::Cpe | Role::Infirmerie | Role::Psy) => self.staff_eleve(etab, acteur, role, Action::SuiviEleve, eleve).await?,
            Some(Role::Personnel) => sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_aesh_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND aesh_user_id = $3
                                   AND date_debut <= ent_aujourdhui_etab($1) AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)))")
                .bind(etab).bind(eleve).bind(acteur).fetch_one(&mut *conn).await.map_err(db)?,
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ── Besoins (INC-110, INC-119) ──

    pub async fn inclusion_besoin_signaler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauBesoin,
    ) -> Result<Uuid, EntDbError> {
        let texte = n.texte.trim().to_string();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in2_peut_signaler(&mut tx, etab, acteur, role, n.eleve_id)
            .await?;
        let nb = texte.chars().count();
        if nb == 0 || nb > TEXTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Décrivez la difficulté observée en 300 caractères au plus.",
            ));
        }
        if nomme_un_diagnostic(&texte) {
            return Err(refus(
                RefusMetier::Invalide,
                "Décrivez ce que vous observez en classe, sans nommer de trouble ni de diagnostic.",
            ));
        }
        eleve_actif(&mut tx, etab, n.eleve_id).await?;
        let en_attente: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_inc_besoin_signale WHERE etablissement_id = $1 AND signale_par = $2 AND traite_le IS NULL")
            .bind(etab).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
        if en_attente >= 20 {
            return Err(refus(RefusMetier::Conflit, "Vous avez déjà 20 besoins en attente de traitement : le référent doit d'abord les traiter."));
        }
        let id = Uuid::new_v4();
        let scelle = self
            .infirmerie_repo()
            .champs()
            .sceller(T_BESOIN, "texte", id, &texte)?;
        sqlx::query("INSERT INTO ent_inc_besoin_signale (id, etablissement_id, eleve_id, signale_par, texte) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(etab).bind(n.eleve_id).bind(acteur).bind(scelle).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(n.eleve_id),
            "dossier",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::BESOIN_SIGNALE,
            id,
            Some(n.eleve_id),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// File des besoins à traiter (INC-119) : les gestionnaires seulement.
    pub async fn inclusion_besoins_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<BesoinVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let lignes: Vec<(Uuid, Uuid, String, String, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT b.id, b.eleve_id, e.nom, e.prenom, b.signale_le, b.texte FROM ent_inc_besoin_signale b
               JOIN ent_eleve e ON e.etablissement_id = b.etablissement_id AND e.id = b.eleve_id
              WHERE b.etablissement_id = $1 AND b.traite_le IS NULL ORDER BY b.signale_le LIMIT 200")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let champs = self.infirmerie_repo().champs();
        let mut v = Vec::with_capacity(lignes.len());
        for (id, eleve_id, nom, prenom, signale_le, stocke) in lignes {
            v.push(BesoinVue {
                id,
                eleve_id,
                nom,
                prenom,
                signale_le,
                texte: champs.ouvrir(T_BESOIN, "texte", id, &stocke)?,
            });
        }
        let vus: Vec<Uuid> = v.iter().map(|b| b.eleve_id).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Une ligne « lister » par élève dont une liste sert le nom ou un besoin : le journal d'un élève montre ces lectures.
    pub(crate) async fn in2_tracer_lot(
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleves: &[Uuid],
    ) -> Result<(), EntDbError> {
        let mut distincts = eleves.to_vec();
        distincts.sort();
        distincts.dedup();
        if distincts.is_empty() {
            return inc_tracer(conn, etab, acteur, role, None, "dossier", "lister").await;
        }
        for e in distincts {
            inc_tracer(conn, etab, acteur, role, Some(e), "dossier", "lister").await?;
        }
        Ok(())
    }

    /// Classer un besoin sans ouvrir de dossier (piste « aucune »).
    pub async fn inclusion_besoin_sans_suite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        besoin: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_inc_besoin_signale SET traite_le = now(), traite_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND traite_le IS NULL RETURNING eleve_id",
        )
        .bind(etab)
        .bind(besoin)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let eleve = eleve.ok_or_else(introuvable)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Dossiers (INC-113, INC-118) ──

    pub async fn inclusion_dossier_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: OuvrirDossier,
    ) -> Result<DossierVue, EntDbError> {
        if !PISTES.contains(&o.piste.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Piste : ppre, pap ou mdph."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        eleve_actif(&mut tx, etab, o.eleve_id).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 3502))")
            .bind(format!("{etab}:{}", o.eleve_id))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        if o.echeance.is_some_and(|e| e < jour) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'échéance ne peut pas être dans le passé.",
            ));
        }
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inc_dossier WHERE etablissement_id = $1 AND eleve_id = $2 AND piste = $3 AND etape <> 'clos')")
            .bind(etab).bind(o.eleve_id).bind(&o.piste).fetch_one(&mut *tx).await.map_err(db)?;
        if existe {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet élève a déjà un dossier ouvert sur cette piste.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_inc_dossier (id, etablissement_id, eleve_id, piste, echeance, ouvert_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(o.eleve_id).bind(&o.piste).bind(o.echeance).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        if let Some(b) = o.besoin_id {
            // Le besoin traité garde le lien vers le dossier.
            let n = sqlx::query("UPDATE ent_inc_besoin_signale SET traite_le = now(), traite_par = $4, dossier_id = $5
                                  WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND traite_le IS NULL")
                .bind(etab).bind(b).bind(o.eleve_id).bind(acteur).bind(id).execute(&mut *tx).await.map_err(db)?.rows_affected();
            if n == 0 {
                return Err(introuvable());
            }
        }
        sqlx::query("INSERT INTO ent_inc_dossier_etape (id, etablissement_id, dossier_id, etape, par) VALUES ($1, $2, $3, 'preparation', $4)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(o.eleve_id),
            "dossier",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::DOSSIER_OUVERT,
            id,
            Some(o.eleve_id),
            acteur,
        )
        .await?;
        let v = Self::in2_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    async fn in2_vue(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<DossierVue, EntDbError> {
        let mut v = sqlx::query_as::<_, DossierVue>(&format!(
            "SELECT {COLONNES_DOSSIER} FROM ent_inc_dossier d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.id = $2"))
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
        v.etapes = sqlx::query_as("SELECT etape, le FROM ent_inc_dossier_etape WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY le, id")
            .bind(etab).bind(id).fetch_all(&mut *conn).await.map_err(db)?;
        v.avis = sqlx::query_as("SELECT demande_le, sens, rendu_le FROM ent_inc_avis WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY demande_le")
            .bind(etab).bind(id).fetch_all(&mut *conn).await.map_err(db)?;
        v.versions = sqlx::query_as(
            "SELECT id, numero, cree_le, soumise_le, abandonnee_le, en_vigueur_du, en_vigueur_au FROM ent_inc_version
              WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY numero")
            .bind(etab).bind(id).fetch_all(conn).await.map_err(db)?;
        Ok(v)
    }

    pub async fn inclusion_dossiers_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
        avec_clos: bool,
    ) -> Result<Vec<DossierVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        if let Some(e) = eleve {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(e)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
        }
        let l = sqlx::query_as::<_, DossierVue>(&format!(
            "SELECT {COLONNES_DOSSIER} FROM ent_inc_dossier d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND ($2::uuid IS NULL OR d.eleve_id = $2) AND ($3 OR d.etape <> 'clos')
              ORDER BY d.ouvert_le DESC LIMIT 200"))
            .bind(etab).bind(eleve).bind(avec_clos).fetch_all(&mut *tx).await.map_err(db)?;
        let vus: Vec<Uuid> = l.iter().map(|d| d.eleve_id).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Un dossier avec ses étapes et ses avis ; la porte de lecture nominative (R-INC29, R-INC34).
    pub async fn inclusion_dossier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DossierVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let v = Self::in2_vue(&mut tx, etab, id).await?;
        inc_tracer_lecture(&mut tx, etab, acteur, role, v.eleve_id, "dossier").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PPRE ou MDPH : la préparation passe à la rédaction. Le PAP, lui, attend l'avis favorable (R-INC4).
    pub async fn inclusion_dossier_redaction_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DossierVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, piste, etape) = dossier_ouvert(&mut tx, etab, id).await?;
        if piste == "pap" {
            return Err(refus(
                RefusMetier::Conflit,
                "Un PAP se rédige après l'avis favorable du médecin.",
            ));
        }
        if etape != "preparation" {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce dossier n'est plus en préparation.",
            ));
        }
        ajouter_etape(&mut tx, etab, id, "redaction", acteur).await?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        let v = Self::in2_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn inclusion_dossier_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        c: ClorePayload,
    ) -> Result<DossierVue, EntDbError> {
        if !MOTIFS_FIN.contains(&c.motif.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Motif de clôture : besoin_couvert, depart, passage_pps, refus ou sans_suite.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let (eleve, _, _) = dossier_ouvert(&mut tx, etab, id).await?;
        // Les mesures cessent à la date de clôture (INC-128) ; une version non encore en vigueur est abandonnée.
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_inc_version SET en_vigueur_au = $3 WHERE etablissement_id = $1 AND dossier_id = $2
                      AND en_vigueur_du IS NOT NULL AND en_vigueur_au IS NULL")
            .bind(etab).bind(id).bind(jour).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("UPDATE ent_inc_version SET abandonnee_le = now() WHERE etablissement_id = $1 AND dossier_id = $2
                      AND en_vigueur_du IS NULL AND abandonnee_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        crate::inclusion_in2b::diffuser_mesures(&mut tx, etab, eleve).await?;
        sqlx::query("UPDATE ent_inc_dossier SET etape = 'clos', clos_le = now(), clos_par = $3, motif_fin = $4, version = version + 1
                      WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(acteur).bind(&c.motif).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_inc_dossier_etape (id, etablissement_id, dossier_id, etape, par) VALUES ($1, $2, $3, 'clos', $4)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "retirer",
        )
        .await?;
        evenement(&mut tx, etab, types::DOSSIER_CLOS, id, Some(eleve), acteur).await?;
        let v = Self::in2_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Avis du médecin (INC-115, INC-116) ──

    pub async fn inclusion_avis_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DossierVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        exiger_n1(&mut tx, etab).await?;
        let (eleve, piste, etape) = dossier_ouvert(&mut tx, etab, id).await?;
        if piste != "pap" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seul un PAP passe par l'avis du médecin.",
            ));
        }
        if !matches!(etape.as_str(), "preparation" | "avis") {
            return Err(refus(
                RefusMetier::Conflit,
                "L'avis se demande pendant la préparation.",
            ));
        }
        let dernier: Option<Option<String>> = sqlx::query_scalar(
            "SELECT sens FROM ent_inc_avis WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY demande_le DESC LIMIT 1")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        if let Some(d) = dernier {
            if d.as_deref() != Some("defavorable") {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Une demande d'avis est déjà en cours ou l'avis est rendu.",
                ));
            }
        }
        sqlx::query("INSERT INTO ent_inc_avis (id, etablissement_id, dossier_id, demande_par) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        if etape == "preparation" {
            ajouter_etape(&mut tx, etab, id, "avis", acteur).await?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::AVIS_DEMANDE, id, Some(eleve), acteur).await?;
        let v = Self::in2_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Demandes d'avis en attente : le médecin du cercle de soins voit l'élève et la date, rien d'autre.
    pub async fn inclusion_avis_a_rendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AvisARendre>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_n1(&mut tx, etab).await?;
        if !soignant_du_cercle(&mut tx, etab, acteur, &["medecin"]).await? {
            return Err(EntDbError::Forbidden);
        }
        let l = sqlx::query_as::<_, AvisARendre>(
            "SELECT a.dossier_id, d.eleve_id, e.nom, e.prenom, a.demande_le FROM ent_inc_avis a
               JOIN ent_inc_dossier d ON d.etablissement_id = a.etablissement_id AND d.id = a.dossier_id
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE a.etablissement_id = $1 AND a.rendu_le IS NULL AND d.etape = 'avis' ORDER BY a.demande_le")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let vus: Vec<Uuid> = l.iter().map(|a| a.eleve_id).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Le médecin du cercle rend son avis, sans motif ; favorable : la rédaction s'ouvre (R-INC4).
    pub async fn inclusion_avis_rendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: RendreAvisInclusion,
    ) -> Result<(), EntDbError> {
        if !matches!(r.sens.as_str(), "favorable" | "defavorable") {
            return Err(refus(
                RefusMetier::Invalide,
                "Avis : favorable ou defavorable.",
            ));
        }
        if !Role::parse(role).is_some_and(|x| x.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_n1(&mut tx, etab).await?;
        if !soignant_du_cercle(&mut tx, etab, acteur, &["medecin"]).await? {
            return Err(EntDbError::Forbidden);
        }
        let (eleve, _, etape) = dossier_ouvert(&mut tx, etab, id).await?;
        let n = sqlx::query(
            "UPDATE ent_inc_avis SET sens = $3, rendu_le = now(), rendu_par = $4
                              WHERE etablissement_id = $1 AND dossier_id = $2 AND rendu_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(&r.sens)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 || etape != "avis" {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucune demande d'avis en attente pour ce dossier.",
            ));
        }
        if r.sens == "favorable" {
            ajouter_etape(&mut tx, etab, id, "redaction", acteur).await?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "dossier",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::AVIS_RECU, id, Some(eleve), acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::nomme_un_diagnostic;

    #[test]
    fn le_lint_refuse_les_troubles_et_laisse_passer_l_observation() {
        for t in [
            "Léa est dyslexique",
            "suspicion de TDAH",
            "il a des troubles de l'attention",
            "enfant autiste",
            "épilepsie",
            "diagnostic en cours",
            "dysorthographie",
            "T.D.A.H",
            "e\u{0301}pilepsie",
            "td\u{200B}ah",
            "il est hyperactif",
            "dépression",
        ] {
            assert!(nomme_un_diagnostic(t), "{t}");
        }
        for t in [
            "Difficultés durables en lecture à voix haute",
            "Copie très lentement, perd le fil",
            "Lindsay a besoin de plus de temps",
            "Évaluation diagnostique de lecture en septembre",
        ] {
            assert!(!nomme_un_diagnostic(t), "{t}");
        }
    }
}
