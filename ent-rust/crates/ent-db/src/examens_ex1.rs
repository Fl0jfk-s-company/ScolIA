//! Socle 38 examens, lot EX1 : référentiels, calendrier daté, règles d'établissement (`38_EXAMENS.md` §20.1, §26.3 ;
//! EXA-101, 102, 104, 106). Migration 2760.
//!
//! - **Mesures d'aménagement** (EXA-102) : préréglages tirés du catalogue d'accompagnement du socle 35 (mêmes codes),
//!   chargés une fois par établissement, archivables, jamais supprimés. Aucun diagnostic (R-EX11).
//! - **Calendrier** (EXA-101, R-EX2) : toute date nationale est un paramètre **daté et sourcé** ; une date corrigée est une
//!   nouvelle ligne, l'ancienne est retirée (aucun écrasement silencieux, R-EX5).
//! - **Règles** (EXA-104) : une ligne par établissement, préréglages S38-01 à S38-07, version optimiste.
//! - **Certifications** (EXA-106) : Pix, ASSR, ASNS, PSC1 et libres.
//!
//! Droits : `examens.session_gerer` (direction, secrétariat) pour les mesures et le calendrier ;
//! `examens.parametrer` (direction) pour les règles et les certifications. Lecture : les mêmes titulaires.

use chrono::{NaiveDate, NaiveTime};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CALENDRIER_MAJ: &str = "examens.calendrier_maj";
    pub const REGLES_MAJ: &str = "examens.regles_maj";
    pub const REFERENTIEL_MAJ: &str = "examens.referentiel_maj";
}

/// Préréglages : (code, libellé, famille, unité). Les codes sont ceux du catalogue d'accompagnement (socle 35).
pub const MESURES_PREREGLEES: &[(&str, &str, &str, &str)] = &[
    ("tiers_temps", "Majoration du temps", "temps", "fraction"),
    (
        "pauses_surveillees",
        "Pauses surveillées",
        "temps",
        "minutes",
    ),
    ("salle_separee", "Salle séparée", "salle", "aucun"),
    (
        "place_premier_rang",
        "Place au premier rang",
        "salle",
        "aucun",
    ),
    ("secretaire", "Secrétaire d'examen", "personne", "aucun"),
    (
        "lecteur",
        "Consignes lues à voix haute",
        "personne",
        "aucun",
    ),
    ("ordinateur", "Ordinateur pour écrire", "materiel", "aucun"),
    (
        "calculatrice",
        "Calculatrice autorisée",
        "materiel",
        "aucun",
    ),
    ("agrandissement_sujets", "Sujets agrandis", "sujet", "aucun"),
    (
        "police_adaptee",
        "Police de caractères adaptée",
        "sujet",
        "aucun",
    ),
    (
        "consignes_reformulees",
        "Consignes reformulées",
        "autre",
        "aucun",
    ),
];

pub const CERTIFICATIONS_PREREGLEES: &[(&str, &str, &str)] = &[
    ("pix", "Pix", "pix"),
    (
        "assr1",
        "Attestation scolaire de sécurité routière, premier niveau",
        "assr1",
    ),
    (
        "assr2",
        "Attestation scolaire de sécurité routière, second niveau",
        "assr2",
    ),
    ("asns", "Attestation de savoir nager scolaire", "asns"),
    ("psc1", "Prévention et secours civiques de niveau 1", "psc1"),
];

pub(crate) const FAMILLES: [&str; 6] = ["temps", "salle", "personne", "materiel", "sujet", "autre"];
pub(crate) const UNITES: [&str; 3] = ["minutes", "fraction", "aucun"];
pub(crate) const NATURES_DATE: [&str; 9] = [
    "inscription_limite",
    "confirmation_limite",
    "amenagement_limite",
    "convocations_dispo",
    "resultats_dnb",
    "resultats_bac",
    "lsl_limite",
    "eam",
    "autre",
];
pub(crate) const NATURES_CERT: [&str; 6] = ["pix", "assr1", "assr2", "asns", "psc1", "libre"];

#[derive(Debug, Clone, Serialize)]
pub struct MesureRefVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub famille: String,
    pub parametre_unite: String,
    pub archive: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleMesureRef {
    pub code: String,
    pub libelle: String,
    pub famille: String,
    pub parametre_unite: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CertificationVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub archive: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleCertification {
    pub code: String,
    pub libelle: String,
    pub nature: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DateVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub le: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub libelle: String,
    pub source: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleDate {
    /// Absente : l'année courante.
    pub annee_id: Option<Uuid>,
    pub nature: String,
    pub le: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub libelle: String,
    pub source: String,
    /// Date remplacée (corrigée) : retirée dans la même transaction.
    pub remplace: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReglesVue {
    pub retard_admission_minutes: i16,
    pub correction_propres_eleves: bool,
    pub anonymat_defaut: bool,
    pub gel_sujet_jours: i16,
    pub simulation_dnb_familles: bool,
    pub copie_convocation_majeur: bool,
    pub rappel_signature_j1: i16,
    pub rappel_signature_j2: i16,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MajRegles {
    /// Version lue : refus si une autre modification est passée entre-temps.
    pub version: i32,
    pub retard_admission_minutes: i16,
    pub correction_propres_eleves: bool,
    pub anonymat_defaut: bool,
    pub gel_sujet_jours: i16,
    pub simulation_dnb_familles: bool,
    pub copie_convocation_majeur: bool,
    pub rappel_signature_j1: i16,
    pub rappel_signature_j2: i16,
}

fn code_valide(c: &str) -> bool {
    let b = c.as_bytes();
    (2..=40).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || *x == b'_')
}

pub(crate) async fn exa_evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    id: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Examen,
        aggregate_id: id,
        eleve_id: None,
        payload: serde_json::json!({ "id": id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

async fn annee_ou_courante(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Option<Uuid>,
) -> Result<Uuid, EntDbError> {
    let r: Option<Uuid> = match annee {
        Some(a) => {
            sqlx::query_scalar(
                "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a)
            .fetch_optional(conn)
            .await
        }
        None => {
            sqlx::query_scalar(
                "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
            )
            .bind(etab)
            .fetch_optional(conn)
            .await
        }
    }
    .map_err(db)?;
    r.ok_or_else(introuvable)
}

impl PgEnt {
    /// Mesures et calendrier : direction et secrétariat des examens.
    pub(crate) async fn exa_gestion(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::ExamensSessionGerer)
            .await
    }

    /// Règles et certifications : direction.
    pub(crate) async fn exa_parametrage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_action_quelconque(etab, acteur, role, Action::ExamensParametrer)
            .await
    }

    // ── Mesures d'aménagement (EXA-102) ──

    /// Charge les préréglages manquants (idempotent) ; rend le nombre de mesures ajoutées.
    pub async fn examens_mesures_charger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<usize, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut n = 0;
        for (i, (code, lib, fam, unite)) in MESURES_PREREGLEES.iter().enumerate() {
            let r = sqlx::query(
                "INSERT INTO ent_exa_mesure_ref (id, etablissement_id, code, libelle, famille, parametre_unite, ordre, cree_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (etablissement_id, code) DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(code).bind(lib).bind(fam).bind(unite).bind(i as i16).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?;
            n += r.rows_affected() as usize;
        }
        if n > 0 {
            exa_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, etab, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn examens_mesures_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        avec_archivees: bool,
    ) -> Result<Vec<MesureRefVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String, String, bool)> = sqlx::query_as(
            "SELECT id, code, libelle, famille, parametre_unite, archive_le IS NOT NULL FROM ent_exa_mesure_ref
              WHERE etablissement_id = $1 AND ($2 OR archive_le IS NULL) ORDER BY ordre, code LIMIT 200")
            .bind(etab).bind(avec_archivees).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, code, libelle, famille, parametre_unite, archive)| MesureRefVue {
                    id,
                    code,
                    libelle,
                    famille,
                    parametre_unite,
                    archive,
                },
            )
            .collect())
    }

    pub async fn examens_mesure_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleMesureRef,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !code_valide(&n.code) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le code tient en 2 à 40 caractères : minuscules, chiffres et tiret bas.",
            ));
        }
        if !texte_ligne(&n.libelle, 1, 120)
            || !FAMILLES.contains(&n.famille.as_str())
            || !UNITES.contains(&n.parametre_unite.as_str())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Libellé (120 caractères), famille ou unité invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_exa_mesure_ref (id, etablissement_id, code, libelle, famille, parametre_unite, ordre, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, 500, $7)")
            .bind(id).bind(etab).bind(&n.code).bind(n.libelle.trim()).bind(&n.famille).bind(&n.parametre_unite).bind(acteur)
            .execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &r {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ce code de mesure existe déjà.",
                ));
            }
        }
        r.map_err(db)?;
        exa_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Archive (ou rétablit) une mesure : elle ne se supprime jamais.
    pub async fn examens_mesure_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        archiver: bool,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_mesure_ref SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(archiver).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        exa_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Calendrier (EXA-101) ──

    pub async fn examens_calendrier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Option<Uuid>,
    ) -> Result<Vec<DateVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, annee).await?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate, Option<NaiveTime>, String, String)> = sqlx::query_as(
            "SELECT id, annee_id, nature, le, heure, libelle, source FROM ent_exa_calendrier_date
              WHERE etablissement_id = $1 AND annee_id = $2 AND retire_le IS NULL ORDER BY le, heure NULLS FIRST, libelle LIMIT 300")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, annee_id, nature, le, heure, libelle, source)| DateVue {
                    id,
                    annee_id,
                    nature,
                    le,
                    heure,
                    libelle,
                    source,
                },
            )
            .collect())
    }

    /// Ajoute une date nationale (datée et sourcée) ; `remplace` retire l'ancienne dans la même transaction.
    pub async fn examens_date_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleDate,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !NATURES_DATE.contains(&n.nature.as_str()) || !texte_ligne(&n.libelle, 1, 200) {
            return Err(refus(
                RefusMetier::Invalide,
                "Nature ou libellé invalide (200 caractères au plus).",
            ));
        }
        if !texte_ligne(&n.source, 1, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "Toute date nationale cite sa source (R-EX2).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, n.annee_id).await?;
        if let Some(old) = n.remplace {
            let ok = sqlx::query("UPDATE ent_exa_calendrier_date SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND annee_id = $3 AND retire_le IS NULL")
                .bind(etab).bind(old).bind(annee).execute(&mut *tx).await.map_err(db)?.rows_affected();
            if ok == 0 {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_calendrier_date (id, etablissement_id, annee_id, nature, le, heure, libelle, source, saisi_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
            .bind(id).bind(etab).bind(annee).bind(&n.nature).bind(n.le).bind(n.heure).bind(n.libelle.trim()).bind(n.source.trim()).bind(acteur)
            .execute(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::CALENDRIER_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_date_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_calendrier_date SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        exa_evenement(&mut tx, etab, types::CALENDRIER_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Règles de l'établissement (EXA-104) ──

    pub async fn examens_regles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglesVue, EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = regles_ou_defaut(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn examens_regles_maj_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: MajRegles,
    ) -> Result<ReglesVue, EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        if !(0..=240).contains(&m.retard_admission_minutes)
            || !(0..=30).contains(&m.gel_sujet_jours)
            || !(1..=60).contains(&m.rappel_signature_j2)
            || !(1..=60).contains(&m.rappel_signature_j1)
            || m.rappel_signature_j1 <= m.rappel_signature_j2
        {
            return Err(refus(RefusMetier::Invalide, "Valeurs hors limites (retard 0 à 240 minutes, gel 0 à 30 jours, premier rappel avant le second)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        regles_ou_defaut(&mut tx, etab).await?;
        let n = sqlx::query(
            "UPDATE ent_exa_regle SET retard_admission_minutes = $3, correction_propres_eleves = $4, anonymat_defaut = $5, gel_sujet_jours = $6,
                    simulation_dnb_familles = $7, copie_convocation_majeur = $8, rappel_signature_j1 = $9, rappel_signature_j2 = $10,
                    version = version + 1, modifie_par = $11, modifie_le = now()
              WHERE etablissement_id = $1 AND version = $2")
            .bind(etab).bind(m.version).bind(m.retard_admission_minutes).bind(m.correction_propres_eleves).bind(m.anonymat_defaut)
            .bind(m.gel_sujet_jours).bind(m.simulation_dnb_familles).bind(m.copie_convocation_majeur)
            .bind(m.rappel_signature_j1).bind(m.rappel_signature_j2).bind(acteur)
            .execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Les règles ont changé entre-temps : relisez-les.",
            ));
        }
        exa_evenement(&mut tx, etab, types::REGLES_MAJ, etab, acteur).await?;
        let v = regles_ou_defaut(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Certifications (EXA-106) ──

    pub async fn examens_certifications_charger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<usize, EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut n = 0;
        for (code, lib, nature) in CERTIFICATIONS_PREREGLEES {
            n += sqlx::query("INSERT INTO ent_exa_certification_ref (id, etablissement_id, code, libelle, nature, cree_par) VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, code) DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(code).bind(lib).bind(nature).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?.rows_affected() as usize;
        }
        if n > 0 {
            exa_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, etab, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn examens_certifications_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CertificationVue>, EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String, bool)> = sqlx::query_as(
            "SELECT id, code, libelle, nature, archive_le IS NOT NULL FROM ent_exa_certification_ref WHERE etablissement_id = $1 ORDER BY code LIMIT 200")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, code, libelle, nature, archive)| CertificationVue {
                id,
                code,
                libelle,
                nature,
                archive,
            })
            .collect())
    }

    pub async fn examens_certification_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleCertification,
    ) -> Result<Uuid, EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        if !code_valide(&n.code)
            || !texte_ligne(&n.libelle, 1, 120)
            || !NATURES_CERT.contains(&n.nature.as_str())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Code, libellé (120 caractères) ou nature invalide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let r = sqlx::query("INSERT INTO ent_exa_certification_ref (id, etablissement_id, code, libelle, nature, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(&n.code).bind(n.libelle.trim()).bind(&n.nature).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(e)) = &r {
            if e.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ce code de certification existe déjà.",
                ));
            }
        }
        r.map_err(db)?;
        exa_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_certification_archiver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        archiver: bool,
    ) -> Result<(), EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_certification_ref SET archive_le = CASE WHEN $3 THEN COALESCE(archive_le, now()) ELSE NULL END WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(archiver).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        exa_evenement(&mut tx, etab, types::REFERENTIEL_MAJ, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// Lit la ligne de règles de l'établissement, la crée avec les préréglages si elle manque.
pub(crate) async fn regles_ou_defaut(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglesVue, EntDbError> {
    sqlx::query("INSERT INTO ent_exa_regle (etablissement_id) VALUES ($1) ON CONFLICT (etablissement_id) DO NOTHING").bind(etab).execute(&mut *conn).await.map_err(db)?;
    let r: (i16, bool, bool, i16, bool, bool, i16, i16, i32) = sqlx::query_as(
        "SELECT retard_admission_minutes, correction_propres_eleves, anonymat_defaut, gel_sujet_jours, simulation_dnb_familles,
                copie_convocation_majeur, rappel_signature_j1, rappel_signature_j2, version FROM ent_exa_regle WHERE etablissement_id = $1")
        .bind(etab).fetch_one(conn).await.map_err(db)?;
    Ok(ReglesVue {
        retard_admission_minutes: r.0,
        correction_propres_eleves: r.1,
        anonymat_defaut: r.2,
        gel_sujet_jours: r.3,
        simulation_dnb_familles: r.4,
        copie_convocation_majeur: r.5,
        rappel_signature_j1: r.6,
        rappel_signature_j2: r.7,
        version: r.8,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes() {
        assert!(code_valide("tiers_temps"));
        assert!(!code_valide("Tiers"));
        assert!(!code_valide("a"));
        assert!(!code_valide("1ab"));
        assert!(!code_valide("a-b"));
    }

    #[test]
    fn preregles_coherents() {
        for (c, _, f, u) in MESURES_PREREGLEES {
            assert!(
                code_valide(c) && FAMILLES.contains(f) && UNITES.contains(u),
                "{c}"
            );
        }
        for (c, _, n) in CERTIFICATIONS_PREREGLEES {
            assert!(code_valide(c) && NATURES_CERT.contains(n), "{c}");
        }
    }
}
