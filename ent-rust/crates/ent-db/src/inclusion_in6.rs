//! Socle 35 inclusion, lot IN6 : aménagements d'examens (`35_INCLUSION.md` §5.6, §9.8, §13.9 ; INC-215 à 224). Migration 6429.
//!
//! - **Campagne** (INC-215) : la gestion (direction, référent) ouvre une campagne par examen (DNB, bac, CAP, BTS, autre)
//!   avec sa date limite d'inscription ; elle la ferme quand toutes les demandes sont décidées ou abandonnées.
//! - **Candidats** (INC-216) : élèves actifs ayant déjà des aménagements d'examen en place (portée examen ou cours et
//!   examen) et pas encore de demande dans la campagne.
//! - **Demande** (INC-217, 224) : préparée par la gestion, **pré-remplie des mesures de la scolarité** en place ce jour, ou
//!   reconduite depuis la décision d'un examen antérieur. Procédure simplifiée si toutes les mesures viennent d'une
//!   version signée, complète sinon. Le contenu est figé par une **empreinte SHA-256**.
//! - **Signature** (INC-218) : le titulaire de l'autorité parentale pour un mineur, l'élève pour un majeur, sur l'empreinte lue.
//! - **Dépôt** (INC-219) : la gestion marque la demande « déposée » sur la plateforme académique (aucune interface).
//! - **Décision** (INC-220) : la gestion enregistre, mesure par mesure, ce qui est accordé.
//! - **Port vers le socle 38** (INC-221) : les mesures accordées par élève, pour une campagne.
//! - **Alerte** (INC-222) : liste « à faire » des campagnes à 15 jours ou moins de leur date limite.
//!
//! Aucun texte libre, aucun diagnostic : des codes du catalogue d'aménagements. Tout est cloisonné par établissement (RLS) ;
//! les élèves sous confidentialité renforcée n'existent pas pour un tiers ; l'IA ne lit rien de ce lot (R-INC19).

use chrono::{NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inclusion_in1::{evenement, inc_tracer};
use crate::inclusion_in2::eleve_actif;
use crate::inclusion_in2b::empreinte;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::sante_s3::{eleve_majeur, est_titulaire};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CAMPAGNE: &str = "inclusion.campagne_examens";
    pub const DEMANDE_PREPAREE: &str = "inclusion.demande_examen_preparee";
    pub const DEMANDE_SIGNEE: &str = "inclusion.demande_examen_signee";
    pub const DEMANDE_DEPOSEE: &str = "inclusion.demande_examen_deposee";
    pub const DECISION: &str = "inclusion.decision_examen";
}

const EXAMENS: [&str; 5] = ["dnb", "bac", "cap", "bts", "autre"];
const LIBELLE_MAX: usize = 120;
/// Délai d'alerte « demande non faite » (INC-222).
pub const ALERTE_JOURS: i64 = 15;
const LISTE_MAX: i64 = 400;

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleSession {
    pub examen: String,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub date_examen: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionVue {
    pub id: Uuid,
    pub examen: String,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub date_examen: Option<NaiveDate>,
    pub ferme_le: Option<NaiveDate>,
    pub demandes_vivantes: i64,
    pub jours_avant_limite: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidatVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub mesures: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PreparerDemande {
    pub eleve_id: Uuid,
    /// Reconduction (INC-224) : demande décidée d'un examen antérieur du même élève.
    pub reconduire_de: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesureVue {
    pub code: String,
    /// Libellé du catalogue : ce que la famille lit avant de signer.
    pub libelle: String,
    /// `None` tant que la décision n'est pas enregistrée.
    pub accordee: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DemandeVue {
    pub id: Uuid,
    pub session_id: Uuid,
    pub examen: String,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub procedure: String,
    pub statut: String,
    pub reconduite: bool,
    pub empreinte: String,
    pub mesures: Vec<MesureVue>,
    pub signee_partie: Option<String>,
    pub depose_le: Option<NaiveDate>,
    pub decision_le: Option<NaiveDate>,
    /// Famille et élève : cette demande attend leur signature.
    pub a_signer: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SignerDemande {
    pub empreinte: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionMesure {
    pub code: String,
    pub accordee: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionDemande {
    pub mesures: Vec<DecisionMesure>,
}

/// Port vers le socle 38 (épreuves, salles, surveillances) : ce qui est accordé à un élève pour une campagne.
#[derive(Debug, Clone, Serialize)]
pub struct AccordeVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub codes_accordes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AFaireVue {
    pub session_id: Uuid,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub jours_avant_limite: i64,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// `sans_demande`, `a_signer` ou `a_deposer`.
    pub motif: String,
}

fn canonique(
    demande: Uuid,
    eleve: Uuid,
    session: Uuid,
    procedure: &str,
    codes_tries: &[String],
) -> String {
    format!(
        "inc-ex-v1|{demande}|{eleve}|{session}|{procedure}|{}",
        codes_tries.join(",")
    )
}

/// Mesures de la scolarité à porter à l'examen au jour donné, triées ; vrai si toutes viennent d'une version signée.
async fn mesures_en_place(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<(Vec<String>, bool), EntDbError> {
    let l: Vec<(String, bool)> = sqlx::query_as(
        "SELECT code, inc_version_id IS NOT NULL FROM ent_amenagement
          WHERE etablissement_id = $1 AND eleve_id = $2 AND actif AND retire_at IS NULL
            AND portee IN ('examen', 'les_deux') AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3)
          ORDER BY code LIMIT 60")
        .bind(etab).bind(eleve).bind(jour).fetch_all(conn).await.map_err(db)?;
    let toutes = !l.is_empty() && l.iter().all(|(_, v)| *v);
    Ok((l.into_iter().map(|(c, _)| c).collect(), toutes))
}

async fn session_ouverte(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<(NaiveDate, bool), EntDbError> {
    let v = if verrou { "FOR SHARE" } else { "" };
    sqlx::query_as(&format!("SELECT date_limite, ferme_le IS NOT NULL FROM ent_inc_session_examen WHERE etablissement_id = $1 AND id = $2 {v}"))
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

type LigneDemande = (
    Uuid,
    Uuid,
    String,
    String,
    NaiveDate,
    Uuid,
    String,
    String,
    String,
    String,
    Option<Uuid>,
    String,
    Option<String>,
    Option<NaiveDate>,
    Option<NaiveDate>,
);

const SELECT_DEMANDE: &str =
    "SELECT d.id, d.session_id, s.examen, s.libelle, s.date_limite, d.eleve_id, e.nom, e.prenom, d.procedure, d.statut,
            d.reconduite_de, d.empreinte, d.signee_partie, d.depose_le, d.decision_le
       FROM ent_inc_demande_examen d
       JOIN ent_inc_session_examen s ON s.etablissement_id = d.etablissement_id AND s.id = d.session_id
       JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id";

async fn vue_de(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneDemande,
    a_signer: bool,
) -> Result<DemandeVue, EntDbError> {
    let m: Vec<(String, Option<bool>)> = sqlx::query_as(
        "SELECT code, accordee FROM ent_inc_demande_examen_mesure WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY code")
        .bind(etab).bind(l.0).fetch_all(conn).await.map_err(db)?;
    Ok(DemandeVue {
        id: l.0,
        session_id: l.1,
        examen: l.2,
        libelle: l.3,
        date_limite: l.4,
        eleve_id: l.5,
        nom: l.6,
        prenom: l.7,
        procedure: l.8,
        statut: l.9.clone(),
        reconduite: l.10.is_some(),
        empreinte: l.11,
        signee_partie: l.12,
        depose_le: l.13,
        decision_le: l.14,
        mesures: m
            .into_iter()
            .map(|(code, accordee)| MesureVue {
                libelle: crate::accompagnement::amenagement_du_catalogue(&code)
                    .map_or_else(|| code.clone(), |a| a.libelle.to_string()),
                code,
                accordee,
            })
            .collect(),
        a_signer: a_signer && l.9 == "preparee",
    })
}

async fn charger(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<DemandeVue, EntDbError> {
    let l: LigneDemande = sqlx::query_as(&format!(
        "{SELECT_DEMANDE} WHERE d.etablissement_id = $1 AND d.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    vue_de(conn, etab, l, false).await
}

impl PgEnt {
    async fn in6_gestion(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.in1_gestionnaire(conn, etab, acteur, role)
            .await
            .map(|_| ())
    }

    /// Campagne ouverte (INC-215).
    pub async fn inclusion_session_examen_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleSession,
    ) -> Result<Uuid, EntDbError> {
        let libelle = n.libelle.trim().to_string();
        if !EXAMENS.contains(&n.examen.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'examen est DNB, bac, CAP, BTS ou autre.",
            ));
        }
        if libelle.is_empty() || libelle.chars().count() > LIBELLE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Le libellé tient en 120 caractères au plus.",
            ));
        }
        if n.date_examen.is_some_and(|d| d < n.date_limite) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'examen ne peut pas précéder la date limite d'inscription.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in6_gestion(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if n.date_limite < jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La date limite est déjà passée.",
            ));
        }
        let id = Uuid::new_v4();
        let ins = sqlx::query("INSERT INTO ent_inc_session_examen (id, etablissement_id, examen, libelle, date_limite, date_examen, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(&n.examen).bind(&libelle).bind(n.date_limite).bind(n.date_examen).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Une campagne ouverte porte déjà ce libellé pour cet examen.",
                ));
            }
        }
        ins.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "examen", "creer").await?;
        evenement(&mut tx, etab, types::CAMPAGNE, id, None, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les campagnes, les ouvertes d'abord.
    pub async fn inclusion_sessions_examen_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SessionVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in6_gestion(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let vivantes: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT session_id, eleve_id FROM ent_inc_demande_examen WHERE etablissement_id = $1 AND statut IN ('preparee', 'signee', 'deposee') LIMIT 5000")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let mut visibles: std::collections::HashMap<Uuid, i64> = std::collections::HashMap::new();
        for (sid, eleve) in vivantes {
            if !self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve)
                .await?
            {
                *visibles.entry(sid).or_default() += 1;
            }
        }
        let l: Vec<(
            Uuid,
            String,
            String,
            NaiveDate,
            Option<NaiveDate>,
            Option<NaiveDate>,
            i64,
        )> = sqlx::query_as(
            "SELECT s.id, s.examen, s.libelle, s.date_limite, s.date_examen, s.ferme_le, 0::bigint
               FROM ent_inc_session_examen s WHERE s.etablissement_id = $1
              ORDER BY s.ferme_le IS NOT NULL, s.date_limite DESC, s.libelle LIMIT 100",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "examen", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, examen, libelle, date_limite, date_examen, ferme_le, demandes_vivantes)| {
                    SessionVue {
                        id,
                        examen,
                        libelle,
                        date_limite,
                        date_examen,
                        ferme_le,
                        demandes_vivantes: visibles.get(&id).copied().unwrap_or(0)
                            + demandes_vivantes,
                        jours_avant_limite: (date_limite - jour).num_days(),
                    }
                },
            )
            .collect())
    }

    /// Ferme une campagne dont toutes les demandes sont décidées ou abandonnées.
    pub async fn inclusion_session_examen_fermer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in6_gestion(&mut tx, etab, acteur, role).await?;
        let (_, ferme) = sqlx::query_as::<_, (NaiveDate, bool)>(
            "SELECT date_limite, ferme_le IS NOT NULL FROM ent_inc_session_examen WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if ferme {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette campagne est déjà fermée.",
            ));
        }
        let vivantes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_inc_demande_examen WHERE etablissement_id = $1 AND session_id = $2 AND statut IN ('preparee', 'signee', 'deposee')")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        let mut cachee = false;
        for e in &vivantes {
            if self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, *e)
                .await?
            {
                cachee = true;
            }
        }
        if cachee {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette campagne ne peut pas être fermée pour l'instant.",
            ));
        }
        if !vivantes.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "Des demandes ne sont pas encore décidées : décidez-les ou abandonnez-les d'abord.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_inc_session_examen SET ferme_le = $3 WHERE etablissement_id = $1 AND id = $2 AND ferme_le IS NULL")
            .bind(etab).bind(id).bind(jour).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(&mut tx, etab, acteur, role, None, "examen", "modifier").await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Candidats éligibles (INC-216) : aménagements d'examen en place, pas de demande vivante dans la campagne.
    pub async fn inclusion_examen_candidats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<Vec<CandidatVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in6_gestion(&mut tx, etab, acteur, role).await?;
        session_ouverte(&mut tx, etab, session, false).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l = candidats(&mut tx, etab, session, jour).await?;
        let mut v = Vec::with_capacity(l.len());
        for c in l {
            if !self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, c.eleve_id)
                .await?
            {
                v.push(c);
            }
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "examen", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Prépare la demande d'un élève (INC-217), ou la reconduit (INC-224).
    pub async fn inclusion_demande_examen_preparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
        p: PreparerDemande,
    ) -> Result<DemandeVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in6_gestion(&mut tx, etab, acteur, role).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, p.eleve_id)
            .await?;
        let (limite, ferme) = session_ouverte(&mut tx, etab, session, true).await?;
        if ferme {
            return Err(refus(RefusMetier::Conflit, "Cette campagne est fermée."));
        }
        eleve_actif(&mut tx, etab, p.eleve_id).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if limite < jour {
            return Err(refus(
                RefusMetier::Conflit,
                "La date limite de cette campagne est passée.",
            ));
        }
        // Une demande à la fois par élève (deux préparations simultanées ne passent pas ensemble).
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 38))")
            .bind(format!("{etab}:{session}:{}", p.eleve_id))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (codes, procedure) = if let Some(src) = p.reconduire_de {
            let (eleve_src, statut): (Uuid, String) = sqlx::query_as("SELECT eleve_id, statut FROM ent_inc_demande_examen WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(src).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
            if eleve_src != p.eleve_id {
                return Err(introuvable());
            }
            if statut != "decidee" {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Seule une demande décidée se reconduit.",
                ));
            }
            let c: Vec<String> = sqlx::query_scalar(
                "SELECT code FROM ent_inc_demande_examen_mesure WHERE etablissement_id = $1 AND demande_id = $2 AND accordee ORDER BY code")
                .bind(etab).bind(src).fetch_all(&mut *tx).await.map_err(db)?;
            // Seules les mesures encore en place à la scolarité se reconduisent.
            let (en_place, _) = mesures_en_place(&mut tx, etab, p.eleve_id, jour).await?;
            let c: Vec<String> = c.into_iter().filter(|x| en_place.contains(x)).collect();
            if c.is_empty() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Aucune mesure accordée n'est encore en place pour cet élève.",
                ));
            }
            (c, "simplifiee")
        } else {
            let (c, signees) = mesures_en_place(&mut tx, etab, p.eleve_id, jour).await?;
            if c.is_empty() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Aucun aménagement d'examen n'est en place pour cet élève.",
                ));
            }
            (c, if signees { "simplifiee" } else { "complete" })
        };
        let id = Uuid::new_v4();
        let emp = empreinte(&canonique(id, p.eleve_id, session, procedure, &codes));
        let ins = sqlx::query("INSERT INTO ent_inc_demande_examen (id, etablissement_id, session_id, eleve_id, procedure, empreinte, reconduite_de, prepare_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id).bind(etab).bind(session).bind(p.eleve_id).bind(procedure).bind(&emp).bind(p.reconduire_de).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &ins {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cet élève a déjà une demande dans cette campagne.",
                ));
            }
        }
        ins.map_err(db)?;
        for c in &codes {
            sqlx::query("INSERT INTO ent_inc_demande_examen_mesure (id, etablissement_id, demande_id, code) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(c).execute(&mut *tx).await.map_err(db)?;
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(p.eleve_id),
            "examen",
            "creer",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::DEMANDE_PREPAREE,
            id,
            Some(p.eleve_id),
            acteur,
        )
        .await?;
        let v = charger(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Les demandes d'une campagne (gestion).
    pub async fn inclusion_demandes_examen_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<Vec<DemandeVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in6_gestion(&mut tx, etab, acteur, role).await?;
        session_ouverte(&mut tx, etab, session, false).await?;
        let l: Vec<LigneDemande> = sqlx::query_as(&format!(
            "{SELECT_DEMANDE} WHERE d.etablissement_id = $1 AND d.session_id = $2 AND d.statut <> 'abandonnee' ORDER BY e.nom, e.prenom LIMIT {LISTE_MAX}"))
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for ligne in l {
            if self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, ligne.5)
                .await?
            {
                continue;
            }
            v.push(vue_de(&mut tx, etab, ligne, false).await?);
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "examen", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Charge une demande pour la gestion, verrouillée si on l'écrit ; renvoie (élève, statut).
    async fn in6_demande_gestion(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(Uuid, String), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        self.in6_gestion(conn, etab, acteur, role)
            .await
            .map_err(|e| match e {
                EntDbError::Forbidden => introuvable(),
                e => e,
            })?;
        let (eleve, statut): (Uuid, String) = sqlx::query_as("SELECT eleve_id, statut FROM ent_inc_demande_examen WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(conn, etab, acteur, role, eleve)
            .await?;
        Ok((eleve, statut))
    }

    /// Abandonne une demande avant son dépôt (elle se refait ensuite).
    pub async fn inclusion_demande_examen_abandonner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, statut) = self
            .in6_demande_gestion(&mut tx, etab, acteur, role, id)
            .await?;
        if !matches!(statut.as_str(), "preparee" | "signee") {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette demande est déjà déposée ou décidée.",
            ));
        }
        sqlx::query("UPDATE ent_inc_demande_examen SET statut = 'abandonnee', abandonnee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "examen",
            "modifier",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Marque la demande déposée sur la plateforme académique (INC-219) : elle doit être signée.
    pub async fn inclusion_demande_examen_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DemandeVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, statut) = self
            .in6_demande_gestion(&mut tx, etab, acteur, role, id)
            .await?;
        match statut.as_str() {
            "signee" => {}
            "preparee" => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "La famille (ou l'élève majeur) doit d'abord signer la demande.",
                ))
            }
            _ => {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cette demande est déjà déposée, décidée ou abandonnée.",
                ))
            }
        }
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_inc_demande_examen SET statut = 'deposee', depose_le = $3, depose_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(jour).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "examen",
            "modifier",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::DEMANDE_DEPOSEE,
            id,
            Some(eleve),
            acteur,
        )
        .await?;
        let v = charger(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre la décision (INC-220) : une réponse par mesure demandée, ni plus ni moins.
    pub async fn inclusion_demande_examen_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DecisionDemande,
    ) -> Result<DemandeVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, statut) = self
            .in6_demande_gestion(&mut tx, etab, acteur, role, id)
            .await?;
        if statut != "deposee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seule une demande déposée reçoit une décision.",
            ));
        }
        let demandees: Vec<String> = sqlx::query_scalar("SELECT code FROM ent_inc_demande_examen_mesure WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY code")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        let mut recues: Vec<&str> = d.mesures.iter().map(|m| m.code.as_str()).collect();
        recues.sort_unstable();
        if recues.len() != demandees.len()
            || recues.iter().zip(&demandees).any(|(a, b)| *a != b.as_str())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "La décision doit répondre à chacune des mesures demandées, une seule fois.",
            ));
        }
        for m in &d.mesures {
            sqlx::query("UPDATE ent_inc_demande_examen_mesure SET accordee = $4 WHERE etablissement_id = $1 AND demande_id = $2 AND code = $3 AND accordee IS NULL")
                .bind(etab).bind(id).bind(&m.code).bind(m.accordee).execute(&mut *tx).await.map_err(db)?;
        }
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_inc_demande_examen SET statut = 'decidee', decision_le = $3, decision_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(jour).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "examen",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::DECISION, id, Some(eleve), acteur).await?;
        let v = charger(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Port vers le socle 38 (INC-221) : mesures accordées par élève pour une campagne.
    pub async fn inclusion_examen_accordes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        session: Uuid,
    ) -> Result<Vec<AccordeVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in6_gestion(&mut tx, etab, acteur, role).await?;
        session_ouverte(&mut tx, etab, session, false).await?;
        let l: Vec<(Uuid, String, String, Vec<String>)> = sqlx::query_as(
            "SELECT d.eleve_id, e.nom, e.prenom,
                    coalesce((SELECT array_agg(m.code ORDER BY m.code) FROM ent_inc_demande_examen_mesure m
                               WHERE m.etablissement_id = d.etablissement_id AND m.demande_id = d.id AND m.accordee), ARRAY[]::text[])
               FROM ent_inc_demande_examen d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.session_id = $2 AND d.statut = 'decidee' ORDER BY e.nom, e.prenom LIMIT $3")
            .bind(etab).bind(session).bind(LISTE_MAX).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (eleve_id, nom, prenom, codes_accordes) in l {
            if !self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve_id)
                .await?
            {
                v.push(AccordeVue {
                    eleve_id,
                    nom,
                    prenom,
                    codes_accordes,
                });
            }
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "examen", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Alerte « demande non faite » (INC-222) : campagnes ouvertes à 15 jours ou moins de leur date limite.
    pub async fn inclusion_examens_a_faire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AFaireVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in6_gestion(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let sessions: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, libelle, date_limite FROM ent_inc_session_examen
              WHERE etablissement_id = $1 AND ferme_le IS NULL AND date_limite <= $2 + $3::int
              ORDER BY date_limite, libelle LIMIT 20",
        )
        .bind(etab)
        .bind(jour)
        .bind(ALERTE_JOURS as i32)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for (sid, libelle, limite) in sessions {
            let jours = (limite - jour).num_days();
            let mut lignes: Vec<(Uuid, String, String, String)> =
                candidats(&mut tx, etab, sid, jour)
                    .await?
                    .into_iter()
                    .map(|c| (c.eleve_id, c.nom, c.prenom, "sans_demande".to_string()))
                    .collect();
            let en_cours: Vec<(Uuid, String, String, String)> = sqlx::query_as(
                "SELECT d.eleve_id, e.nom, e.prenom, CASE d.statut WHEN 'preparee' THEN 'a_signer' ELSE 'a_deposer' END
                   FROM ent_inc_demande_examen d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
                  WHERE d.etablissement_id = $1 AND d.session_id = $2 AND d.statut IN ('preparee', 'signee') ORDER BY e.nom, e.prenom LIMIT 200")
                .bind(etab).bind(sid).fetch_all(&mut *tx).await.map_err(db)?;
            lignes.extend(en_cours);
            for (eleve_id, nom, prenom, motif) in lignes {
                if !self
                    .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve_id)
                    .await?
                {
                    v.push(AFaireVue {
                        session_id: sid,
                        libelle: libelle.clone(),
                        date_limite: limite,
                        jours_avant_limite: jours,
                        eleve_id,
                        nom,
                        prenom,
                        motif,
                    });
                }
            }
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "examen", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Famille ou élève : qui regarde quoi. Un parent doit être titulaire (mineur) ; un élève ne voit que lui.
    async fn in6_famille(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<&'static str, EntDbError> {
        match Role::parse(role) {
            Some(Role::Parent)
                if self
                    .parent_titulaire_eleve_mineur(etab, acteur, eleve)
                    .await? =>
            {
                Ok("titulaire")
            }
            Some(Role::Eleve) if self.eleve_id_for_compte(etab, acteur).await? == Some(eleve) => {
                Ok("eleve")
            }
            _ => Err(EntDbError::Forbidden),
        }
    }

    /// Les demandes de l'élève, vues de sa famille (mineur) ou de lui-même (majeur) : jamais les demandes abandonnées.
    pub async fn inclusion_mes_demandes_examen_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<DemandeVue>, EntDbError> {
        let partie = self.in6_famille(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_etab(&mut tx, etab).await?;
        let majeur = eleve_majeur(&mut tx, etab, eleve, jour).await?;
        let peut_signer = (partie == "eleve") == majeur;
        let l: Vec<LigneDemande> = sqlx::query_as(&format!(
            "{SELECT_DEMANDE} WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.statut <> 'abandonnee' ORDER BY s.date_limite DESC, d.cree_le DESC LIMIT 50"))
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for ligne in l {
            v.push(vue_de(&mut tx, etab, ligne, peut_signer).await?);
        }
        inc_tracer(&mut tx, etab, acteur, role, Some(eleve), "examen", "lire").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Signature (INC-218) : le titulaire pour un mineur, l'élève pour un majeur, sur l'empreinte qu'il a lue.
    pub async fn inclusion_demande_examen_signer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: SignerDemande,
    ) -> Result<DemandeVue, EntDbError> {
        let eleve: Uuid = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let r: Result<Uuid, EntDbError> = sqlx::query_scalar("SELECT eleve_id FROM ent_inc_demande_examen WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db).and_then(|o| o.ok_or_else(|| {
                    if matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) { EntDbError::Forbidden } else { introuvable() }
                }));
            tx.commit().await.map_err(db)?;
            // Personnel : « introuvable » que la demande existe ou non (aucun oracle d'existence).
            let r = match r {
                Ok(_) if Role::parse(role).is_some_and(|x| x.is_staff()) => Err(introuvable()),
                r => r,
            };
            r?
        };
        let partie = self.in6_famille(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (statut, emp, session, procedure): (String, String, Uuid, String) = sqlx::query_as(
            "SELECT statut, empreinte, session_id, procedure FROM ent_inc_demande_examen WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or(EntDbError::Forbidden)?;
        if statut != "preparee" {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette demande n'est plus à signer : lisez-la de nouveau.",
            ));
        }
        if emp != s.empreinte.trim().to_ascii_lowercase() {
            return Err(refus(
                RefusMetier::Conflit,
                "La demande a changé depuis votre lecture : relisez-la avant de signer.",
            ));
        }
        // Défense en profondeur : l'empreinte stockée doit être celle des mesures stockées.
        let codes: Vec<String> = sqlx::query_scalar("SELECT code FROM ent_inc_demande_examen_mesure WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY code")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        if empreinte(&canonique(id, eleve, session, &procedure, &codes)) != emp {
            return Err(refus(
                RefusMetier::Conflit,
                "L'empreinte de la demande ne correspond plus à son contenu : signature refusée.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let majeur = eleve_majeur(&mut tx, etab, eleve, jour).await?;
        if (partie == "eleve") != majeur {
            // Mineur : seul un titulaire signe ; majeur : lui seul (ses parents n'ont plus la main).
            return Err(EntDbError::Forbidden);
        }
        if partie == "titulaire" {
            let p: Option<Uuid> = sqlx::query_scalar(
                "SELECT personne_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3 AND autorite_parentale
                  ORDER BY personne_id LIMIT 1")
                .bind(etab).bind(eleve).bind(acteur).fetch_optional(&mut *tx).await.map_err(db)?;
            let p = p.ok_or(EntDbError::Forbidden)?;
            if !est_titulaire(&mut tx, etab, eleve, p).await? {
                return Err(EntDbError::Forbidden);
            }
        }
        sqlx::query("UPDATE ent_inc_demande_examen SET statut = 'signee', signee_le = $3, signee_par = $4, signee_partie = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(Utc::now()).bind(acteur).bind(partie).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "examen",
            "modifier",
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            types::DEMANDE_SIGNEE,
            id,
            Some(eleve),
            acteur,
        )
        .await?;
        let l: LigneDemande = sqlx::query_as(&format!(
            "{SELECT_DEMANDE} WHERE d.etablissement_id = $1 AND d.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let v = vue_de(&mut tx, etab, l, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}

async fn candidats(
    conn: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
    jour: NaiveDate,
) -> Result<Vec<CandidatVue>, EntDbError> {
    let l: Vec<(Uuid, String, String, i64)> = sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom, count(a.id)
           FROM ent_eleve e
           JOIN ent_amenagement a ON a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id AND a.actif AND a.retire_at IS NULL
                AND a.portee IN ('examen', 'les_deux') AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
          WHERE e.etablissement_id = $1 AND e.status = 'actif'
            AND NOT EXISTS (SELECT 1 FROM ent_inc_demande_examen d WHERE d.etablissement_id = e.etablissement_id AND d.session_id = $2
                               AND d.eleve_id = e.id AND d.statut <> 'abandonnee')
          GROUP BY e.id, e.nom, e.prenom ORDER BY e.nom, e.prenom LIMIT $4")
        .bind(etab).bind(session).bind(jour).bind(LISTE_MAX).fetch_all(conn).await.map_err(db)?;
    Ok(l.into_iter()
        .map(|(eleve_id, nom, prenom, mesures)| CandidatVue {
            eleve_id,
            nom,
            prenom,
            mesures,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_empreinte_depend_de_la_demande_et_des_mesures() {
        let (d, e, s) = (Uuid::nil(), Uuid::nil(), Uuid::nil());
        let a = empreinte(&canonique(
            d,
            e,
            s,
            "simplifiee",
            &["calculatrice".into(), "tiers_temps".into()],
        ));
        assert_eq!(a.len(), 64);
        assert_ne!(
            a,
            empreinte(&canonique(
                d,
                e,
                s,
                "complete",
                &["calculatrice".into(), "tiers_temps".into()]
            ))
        );
        assert_ne!(
            a,
            empreinte(&canonique(d, e, s, "simplifiee", &["tiers_temps".into()]))
        );
        assert_ne!(
            a,
            empreinte(&canonique(
                Uuid::from_u128(1),
                e,
                s,
                "simplifiee",
                &["calculatrice".into(), "tiers_temps".into()]
            ))
        );
    }
}
