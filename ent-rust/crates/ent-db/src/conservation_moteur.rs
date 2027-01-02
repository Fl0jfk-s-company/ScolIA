//! **Moteur de conservation, première tranche** (socle 27, palier G6a ; `27_RGPD_ARCHIVES.md` §8.3, §17.2).
//!
//! Ce module porte ce qui précède tout sort final :
//!
//! * **gels** (RGP-272 à RGP-274) : un gel bloque tout sort final sur un objet ; posé par une personne
//!   habilitée (`conservation.geler`) ou par le système (demande de droit ouverte, R-RG19, ou socle
//!   propriétaire) ; revue datée ; levée motivée ; journal en ajout seul dans la même transaction (R-RG40) ;
//! * **échéances** (RGP-260) : calculées à partir d'un fait générateur daté, **seulement pour une catégorie
//!   dont une règle est validée** (R-RG1) ; la ligne garde la version de la règle (R-RG39) et ne copie
//!   aucune donnée ;
//! * **conservation intermédiaire** (RGP-177, RGP-178, RGP-275) : passage automatique à l'échéance de
//!   l'utilité courante (restriction d'accès, jamais une destruction, donc aucun lot), retour à l'utilité
//!   courante par une personne habilitée avec motif, lecture tracée **avant** d'être servie (R-RG8) ;
//! * **tableau de bord** (RGP-232 à RGP-234, RGP-288) : compteurs seulement (R-RG32).
//!
//! **Aucune destruction ici** : les lots (G7) et l'exécution (G8) viennent après. Ce module n'expose que la
//! garde [`PgEnt::objet_gele`] que ces lots consulteront (« un objet gelé n'est dans aucun lot »).
//! Cloisonnement : tout passe par `TenantTx` (RLS d'établissement).

use crate::conservation::categorie;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::conservation::IntermediaireDto;
use serde::Serialize;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

/// Une revue de gel ne s'éloigne pas de plus de cinq ans : au-delà, le gel est un oubli, pas une décision.
const REVUE_MAX_MOIS: u32 = 60;

fn type_objet_valide(t: &str) -> bool {
    let mut c = t.chars();
    matches!(c.next(), Some('a'..='z'))
        && (2..=40).contains(&t.len())
        && c.all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_')
}

fn texte_valide(t: &str, min: usize, max: usize) -> bool {
    let n = t.trim().chars().count();
    (min..=max).contains(&n)
}

// ─── Gels ──────────────────────────────────────────────────────────────────────────────────────────

/// Raison d'un gel (la colonne `cons_gel.motif`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MotifGel {
    Contentieux,
    Recours,
    Signalement,
    Requisition,
    Limitation,
    DemandeDroit,
    Creance,
}

impl MotifGel {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Contentieux => "contentieux",
            Self::Recours => "recours",
            Self::Signalement => "signalement",
            Self::Requisition => "requisition",
            Self::Limitation => "limitation",
            Self::DemandeDroit => "demande_droit",
            Self::Creance => "creance",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "contentieux" => Self::Contentieux,
            "recours" => Self::Recours,
            "signalement" => Self::Signalement,
            "requisition" => Self::Requisition,
            "limitation" => Self::Limitation,
            "demande_droit" => Self::DemandeDroit,
            "creance" => Self::Creance,
            _ => return None,
        })
    }

    /// Un gel posé pour ce motif ne se lève que par l'événement qui l'a posé (la demande close, la créance
    /// soldée) : une personne ne le lève pas à la main, sinon un sort final pourrait rattraper un objet dont
    /// la demande est encore ouverte (R-RG19).
    pub const fn leve_par_evenement(self) -> bool {
        matches!(self, Self::DemandeDroit | Self::Creance)
    }
}

/// Un gel à poser par une personne habilitée.
#[derive(Clone, Debug)]
pub struct GelSaisie {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub motif: MotifGel,
    /// Objet qui justifie le gel (recours, signalement…), s'il existe.
    pub reference_id: Option<Uuid>,
    pub note: Option<String>,
    /// Date de la prochaine revue : dans le futur, au plus tard dans cinq ans.
    pub revue_le: NaiveDate,
}

/// Un gel posé par le système (demande de droit, socle propriétaire). Sans acteur.
#[derive(Clone, Debug)]
pub struct GelSysteme {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub motif: MotifGel,
    pub reference_id: Option<Uuid>,
    pub revue_le: NaiveDate,
}

#[derive(Clone, Debug, Serialize)]
pub struct GelVue {
    pub id: Uuid,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub motif: String,
    pub reference_id: Option<Uuid>,
    pub note: Option<String>,
    pub origine: String,
    pub pose_le: DateTime<Utc>,
    pub revue_le: NaiveDate,
    pub leve_le: Option<DateTime<Utc>>,
    pub leve_motif: Option<String>,
}

const COL_GEL: &str =
    "id, objet_type, objet_id, motif, reference_id, note, pose_origine, pose_le, revue_le, \
                       leve_le, leve_motif";

fn gel_de(r: &sqlx::postgres::PgRow) -> Result<GelVue, EntDbError> {
    Ok(GelVue {
        id: r.try_get("id").map_err(db)?,
        objet_type: r.try_get("objet_type").map_err(db)?,
        objet_id: r.try_get("objet_id").map_err(db)?,
        motif: r.try_get("motif").map_err(db)?,
        reference_id: r.try_get("reference_id").map_err(db)?,
        note: r.try_get("note").map_err(db)?,
        origine: r.try_get("pose_origine").map_err(db)?,
        pose_le: r.try_get("pose_le").map_err(db)?,
        revue_le: r.try_get("revue_le").map_err(db)?,
        leve_le: r.try_get("leve_le").map_err(db)?,
        leve_motif: r.try_get("leve_motif").map_err(db)?,
    })
}

fn verifier_revue(revue: NaiveDate, aujourdhui: NaiveDate) -> Result<(), EntDbError> {
    let max = aujourdhui
        .checked_add_months(Months::new(REVUE_MAX_MOIS))
        .ok_or(invalide("date de revue hors limites"))?;
    if revue <= aujourdhui {
        return Err(invalide(
            "la date de revue d'un gel doit être dans le futur",
        ));
    }
    if revue > max {
        return Err(invalide(
            "la date de revue d'un gel ne dépasse pas cinq ans",
        ));
    }
    Ok(())
}

async fn journaliser_gel(
    c: &mut PgConnection,
    etab: Uuid,
    gel_id: Uuid,
    objet_type: &str,
    objet_id: Uuid,
    evenement: &str,
    par: Option<(Uuid, &str)>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO cons_gel_journal (id, etablissement_id, gel_id, objet_type, objet_id, evenement,
                                       par_compte_id, par_role, origine)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(gel_id)
    .bind(objet_type)
    .bind(objet_id)
    .bind(evenement)
    .bind(par.map(|p| p.0))
    .bind(par.map(|p| p.1))
    .bind(if par.is_some() { "personne" } else { "systeme" })
    .execute(&mut *c)
    .await
    .map_err(db)?;
    Ok(())
}

/// Ce qui interdit le sort final d'un objet, relu dans la transaction de l'appelant : `gele` (gel du 27 ou
/// de la discipline) ou `demande_ouverte` (demande de droit non close, sujet principal ou secondaire).
pub(crate) async fn blocage_sort_final(
    c: &mut PgConnection,
    etab: Uuid,
    objet_type: &str,
    objet_id: Uuid,
) -> Result<Option<&'static str>, EntDbError> {
    let (gele, demande): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM cons_gel WHERE etablissement_id = $1 AND objet_type = $2
                         AND objet_id = $3 AND leve_le IS NULL)
                OR ($2 = 'eleve' AND public.ent_dis_eleve_gele($1, $3))
                OR EXISTS (SELECT 1 FROM cons_echeance e WHERE e.etablissement_id = $1 AND e.objet_type = $2
                            AND e.objet_id = $3 AND $2 <> 'eleve' AND e.eleve_id IS NOT NULL
                            AND public.ent_dis_eleve_gele($1, e.eleve_id)),
                EXISTS (SELECT 1 FROM rgp_demande d WHERE d.etablissement_id = $1
                         AND d.etat NOT IN ('close', 'refusee')
                         AND ((d.sujet_type = $2 AND d.sujet_id = $3)
                              OR EXISTS (SELECT 1 FROM rgp_demande_sujet s
                                          WHERE s.etablissement_id = d.etablissement_id AND s.demande_id = d.id
                                            AND s.sujet_type = $2 AND s.sujet_id = $3)
                              OR EXISTS (SELECT 1 FROM cons_echeance e
                                          WHERE e.etablissement_id = $1 AND e.objet_type = $2 AND e.objet_id = $3
                                            AND d.sujet_type = 'eleve' AND d.sujet_id = e.eleve_id)))",
    )
    .bind(etab)
    .bind(objet_type)
    .bind(objet_id)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    Ok(if gele {
        Some("gele")
    } else if demande {
        Some("demande_ouverte")
    } else {
        None
    })
}

/// Pose un gel (idempotent : le même gel ouvert n'est pas posé deux fois). Renvoie `(gel, cree)`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn poser_gel(
    c: &mut PgConnection,
    etab: Uuid,
    objet_type: &str,
    objet_id: Uuid,
    motif: MotifGel,
    reference_id: Option<Uuid>,
    note: Option<&str>,
    revue_le: NaiveDate,
    par: Option<(Uuid, &str)>,
) -> Result<(GelVue, bool), EntDbError> {
    let existant = sqlx::query(&format!(
        "SELECT {COL_GEL} FROM cons_gel
          WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3 AND motif = $4
            AND COALESCE(reference_id, '00000000-0000-0000-0000-000000000000'::uuid)
                = COALESCE($5, '00000000-0000-0000-0000-000000000000'::uuid)
            AND leve_le IS NULL"
    ))
    .bind(etab)
    .bind(objet_type)
    .bind(objet_id)
    .bind(motif.code())
    .bind(reference_id)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    if let Some(r) = existant {
        return Ok((gel_de(&r)?, false));
    }
    // Attend la fin d'une élimination en cours sur cet objet (même verrou que l'exécution).
    sqlx::query(
        "SELECT id FROM cons_intermediaire
          WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3 AND rendu_le IS NULL FOR UPDATE",
    )
    .bind(etab)
    .bind(objet_type)
    .bind(objet_id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let id = Uuid::new_v4();
    let r = sqlx::query(&format!(
        "INSERT INTO cons_gel (id, etablissement_id, objet_type, objet_id, motif, reference_id, note,
                               pose_par_compte_id, pose_origine, revue_le)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         RETURNING {COL_GEL}"
    ))
    .bind(id)
    .bind(etab)
    .bind(objet_type)
    .bind(objet_id)
    .bind(motif.code())
    .bind(reference_id)
    .bind(note.map(str::trim))
    .bind(par.map(|p| p.0))
    .bind(if par.is_some() { "personne" } else { "systeme" })
    .bind(revue_le)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    journaliser_gel(c, etab, id, objet_type, objet_id, "pose", par).await?;
    Ok((gel_de(&r)?, true))
}

pub(crate) async fn lever_gel_ligne(
    c: &mut PgConnection,
    etab: Uuid,
    gel_id: Uuid,
    motif_levee: &str,
    par: Option<(Uuid, &str)>,
) -> Result<(), EntDbError> {
    let r = sqlx::query(
        "UPDATE cons_gel
            SET leve_le = now(), leve_origine = $3, leve_par_compte_id = $4, leve_motif = $5, modifie_le = now()
          WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL
          RETURNING objet_type, objet_id",
    )
    .bind(etab)
    .bind(gel_id)
    .bind(if par.is_some() { "personne" } else { "systeme" })
    .bind(par.map(|p| p.0))
    .bind(motif_levee.trim())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(DomainError::NotFound))?;
    let ot: String = r.try_get("objet_type").map_err(db)?;
    let oi: Uuid = r.try_get("objet_id").map_err(db)?;
    journaliser_gel(c, etab, gel_id, &ot, oi, "leve", par).await
}

impl PgEnt {
    /// RGP-272 — pose un gel des sorts finaux sur un objet (droit `conservation.geler`). Idempotent : poser
    /// deux fois le même gel ouvert renvoie le gel existant.
    pub async fn conservation_geler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: GelSaisie,
    ) -> Result<GelVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationGeler)
            .await?;
        if !type_objet_valide(&cmd.objet_type) {
            return Err(invalide("type d'objet invalide"));
        }
        if cmd.motif.leve_par_evenement() {
            return Err(invalide(
                "ce motif est posé par le système (demande de droit, créance), jamais à la main",
            ));
        }
        if let Some(n) = &cmd.note {
            if !texte_valide(n, 3, 500) {
                return Err(invalide("note de gel : entre 3 et 500 caractères"));
            }
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        verifier_revue(cmd.revue_le, jour)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (gel, _) = poser_gel(
            &mut tx,
            etab,
            &cmd.objet_type,
            cmd.objet_id,
            cmd.motif,
            cmd.reference_id,
            cmd.note.as_deref(),
            cmd.revue_le,
            Some((acteur, role)),
        )
        .await?;
        tx.commit().await?;
        Ok(gel)
    }

    /// RGP-273 — lève un gel (droit `conservation.geler`, motif exigé). Un gel de demande de droit ou de
    /// créance ne se lève pas à la main : il tombe avec la demande ou la créance.
    pub async fn conservation_lever_gel(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        gel_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationGeler)
            .await?;
        if !texte_valide(motif, 3, 500) {
            return Err(invalide("motif de levée : entre 3 et 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let m: String = sqlx::query_scalar(
            "SELECT motif FROM cons_gel WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(gel_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if MotifGel::parse(&m).is_some_and(MotifGel::leve_par_evenement) {
            return Err(EntDbError::ConflitDossier(
                "ce gel tombe avec la demande ou la créance qui l'a posé",
            ));
        }
        lever_gel_ligne(&mut tx, etab, gel_id, motif, Some((acteur, role))).await?;
        tx.commit().await?;
        Ok(())
    }

    /// RGP-274 — repousse la date de revue d'un gel (droit `conservation.geler`), journalisé.
    pub async fn conservation_prolonger_revue(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        gel_id: Uuid,
        nouvelle_revue: NaiveDate,
    ) -> Result<GelVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationGeler)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        verifier_revue(nouvelle_revue, jour)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query(&format!(
            "UPDATE cons_gel SET revue_le = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL
              RETURNING {COL_GEL}"
        ))
        .bind(etab)
        .bind(gel_id)
        .bind(nouvelle_revue)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let gel = gel_de(&r)?;
        journaliser_gel(
            &mut tx,
            etab,
            gel.id,
            &gel.objet_type,
            gel.objet_id,
            "revue_prolongee",
            Some((acteur, role)),
        )
        .await?;
        tx.commit().await?;
        Ok(gel)
    }

    /// Gels de l'établissement (droit `conformite.lire`). `ouverts_seulement` écarte les gels levés.
    pub async fn conservation_gels(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ouverts_seulement: bool,
    ) -> Result<Vec<GelVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        self.conservation_gels_lire(etab, ouverts_seulement).await
    }

    /// Lecture seule des gels ; l'appelant a vérifié le droit.
    pub(crate) async fn conservation_gels_lire(
        &self,
        etab: Uuid,
        ouverts_seulement: bool,
    ) -> Result<Vec<GelVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(&format!(
            "SELECT {COL_GEL} FROM cons_gel
              WHERE etablissement_id = $1 AND ($2 = false OR leve_le IS NULL)
              ORDER BY revue_le, pose_le, id LIMIT 500"
        ))
        .bind(etab)
        .bind(ouverts_seulement)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        rows.iter().map(gel_de).collect()
    }

    /// Pose système d'un gel (R-RG19 : demande de droit ouverte ; socles 13, 25, 36 pour leurs objets).
    /// Idempotent, **aucun acteur, aucune route**. Renvoie `true` si le gel vient d'être posé.
    pub async fn conservation_geler_systeme(
        &self,
        etab: Uuid,
        cmd: GelSysteme,
    ) -> Result<bool, EntDbError> {
        if !type_objet_valide(&cmd.objet_type) {
            return Err(invalide("type d'objet invalide"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        verifier_revue(cmd.revue_le, jour)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (_, cree) = poser_gel(
            &mut tx,
            etab,
            &cmd.objet_type,
            cmd.objet_id,
            cmd.motif,
            cmd.reference_id,
            None,
            cmd.revue_le,
            None,
        )
        .await?;
        tx.commit().await?;
        Ok(cree)
    }

    /// R-RG19 — gèle les sorts finaux de la personne tant qu'une demande de droit la concerne : un gel par
    /// demande ouverte, chacun référencé à sa demande. Appel système (tâche de fond, G3a). Renvoie le nombre
    /// de gels posés (zéro au rejeu).
    pub async fn conservation_geler_pour_demandes_ouvertes(
        &self,
        etab: Uuid,
        sujet_type: &str,
        sujet_id: Uuid,
        revue_le: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let demandes = self
            .demandes_ouvertes_pour_sujet(etab, sujet_type, sujet_id)
            .await?;
        let mut poses = 0;
        for d in demandes {
            if self
                .conservation_geler_systeme(
                    etab,
                    GelSysteme {
                        objet_type: sujet_type.to_string(),
                        objet_id: sujet_id,
                        motif: MotifGel::DemandeDroit,
                        reference_id: Some(d),
                        revue_le,
                    },
                )
                .await?
            {
                poses += 1;
            }
        }
        Ok(poses)
    }

    /// Lève, par le système, les gels posés pour une référence (la demande close, la créance soldée). Les
    /// autres gels du même objet restent en place. Renvoie le nombre de gels levés.
    pub async fn conservation_lever_gels_de_reference(
        &self,
        etab: Uuid,
        motif: MotifGel,
        reference_id: Uuid,
        raison: &str,
    ) -> Result<usize, EntDbError> {
        if !texte_valide(raison, 3, 500) {
            return Err(invalide("raison de levée : entre 3 et 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM cons_gel
              WHERE etablissement_id = $1 AND motif = $2 AND reference_id = $3 AND leve_le IS NULL
              ORDER BY pose_le, id FOR UPDATE",
        )
        .bind(etab)
        .bind(motif.code())
        .bind(reference_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for id in &ids {
            lever_gel_ligne(&mut tx, etab, *id, raison, None).await?;
        }
        tx.commit().await?;
        Ok(ids.len())
    }

    /// **Garde des sorts finaux** : cet objet porte-t-il un gel ouvert ? Pour un élève, les gels du socle 13
    /// (procédure, recours : `ent_dis_gel`) comptent aussi (« procédure disciplinaire en cours », §8.3.4). Les lots (G7) et les exécuteurs (G8)
    /// l'interrogent : un objet gelé n'est dans aucun lot. Appel système.
    pub async fn objet_gele(
        &self,
        etab: Uuid,
        objet_type: &str,
        objet_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT (SELECT count(*) FROM cons_gel
                      WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3 AND leve_le IS NULL)
                    + CASE WHEN $2 = 'eleve' AND public.ent_dis_eleve_gele($1, $3) THEN 1 ELSE 0 END",
        )
        .bind(etab)
        .bind(objet_type)
        .bind(objet_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(n > 0)
    }

    /// RGP-274 — gels dont la revue est échue au `jour` : le rappel est **journalisé une fois par date de
    /// revue** (rejouer la tâche ne duplique rien). Appel système ; renvoie les gels à revoir.
    pub async fn conservation_gels_a_revoir(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<GelVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(&format!(
            "SELECT {COL_GEL} FROM cons_gel
              WHERE etablissement_id = $1 AND leve_le IS NULL AND revue_le <= $2
              ORDER BY revue_le, id"
        ))
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let gels: Vec<GelVue> = rows.iter().map(gel_de).collect::<Result<_, _>>()?;
        for g in &gels {
            // Un rappel par gel et par échéance de revue : la prolongation de la revue rouvre le rappel.
            let deja: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM cons_gel_journal j
                  WHERE j.etablissement_id = $1 AND j.gel_id = $2 AND j.evenement = 'rappel_revue'
                    AND j.le > COALESCE(
                        (SELECT max(p.le) FROM cons_gel_journal p
                          WHERE p.etablissement_id = $1 AND p.gel_id = $2
                            AND p.evenement IN ('pose', 'revue_prolongee')), '-infinity'::timestamptz)",
            )
            .bind(etab)
            .bind(g.id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja == 0 {
                journaliser_gel(
                    &mut tx,
                    etab,
                    g.id,
                    &g.objet_type,
                    g.objet_id,
                    "rappel_revue",
                    None,
                )
                .await?;
            }
        }
        tx.commit().await?;
        Ok(gels)
    }
}

// ─── Échéances ─────────────────────────────────────────────────────────────────────────────────────

/// Résultat du calcul d'échéance : les deux dates sont absentes quand la règle n'a pas la durée
/// correspondante (catégorie qui suit un autre objet, durée non fixée).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Echeance {
    pub intermediaire_le: Option<NaiveDate>,
    pub sort_le: Option<NaiveDate>,
}

/// Calcule l'échéance d'un objet : fin de l'utilité courante = fait générateur + durée d'utilité ; sort
/// final = fin de l'utilité + durée intermédiaire (§8.3 point 1). Les mois s'ajoutent au **jour du mois**,
/// ramené à la fin du mois quand il n'existe pas (31 janvier + 1 mois = 28 ou 29 février). Fonction pure.
///
/// Une durée d'utilité nulle (`Some(0)`) ouvre la conservation intermédiaire le jour du fait générateur ;
/// une durée absente laisse l'objet en utilité courante (aucune échéance inventée).
pub fn calculer_echeance(
    fait_generateur: NaiveDate,
    utilite_mois: Option<i32>,
    intermediaire_mois: Option<i32>,
) -> Result<Echeance, EntDbError> {
    let plus = |d: NaiveDate, m: i32| -> Result<NaiveDate, EntDbError> {
        let m = u32::try_from(m).map_err(|_| invalide("durée négative"))?;
        d.checked_add_months(Months::new(m))
            .ok_or(invalide("échéance hors limites"))
    };
    let intermediaire_le = utilite_mois.map(|m| plus(fait_generateur, m)).transpose()?;
    let sort_le = match (intermediaire_le, intermediaire_mois) {
        (Some(i), Some(m)) => Some(plus(i, m)?),
        _ => None,
    };
    Ok(Echeance {
        intermediaire_le,
        sort_le,
    })
}

/// Une échéance telle que le moteur la garde.
#[derive(Clone, Debug, Serialize)]
pub struct EcheanceVue {
    pub categorie: String,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub fait_generateur_le: NaiveDate,
    pub intermediaire_le: Option<NaiveDate>,
    pub sort_le: Option<NaiveDate>,
    pub regle_version: i32,
    pub etat: String,
}

fn echeance_de(r: &sqlx::postgres::PgRow) -> Result<EcheanceVue, EntDbError> {
    Ok(EcheanceVue {
        categorie: r.try_get("categorie_code").map_err(db)?,
        objet_type: r.try_get("objet_type").map_err(db)?,
        objet_id: r.try_get("objet_id").map_err(db)?,
        fait_generateur_le: r.try_get("fait_generateur_le").map_err(db)?,
        intermediaire_le: r.try_get("intermediaire_le").map_err(db)?,
        sort_le: r.try_get("sort_le").map_err(db)?,
        regle_version: r.try_get("regle_version").map_err(db)?,
        etat: r.try_get("etat").map_err(db)?,
    })
}

const COL_ECH: &str =
    "categorie_code, objet_type, objet_id, fait_generateur_le, intermediaire_le, sort_le, \
                       regle_version, etat";

/// Fait générateur d'un objet racine, déclaré par le socle propriétaire (sortie de l'élève, fin d'année…).
#[derive(Clone, Debug)]
pub struct FaitGenerateur {
    pub categorie: String,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub le: NaiveDate,
    /// Élève auquel l'objet se rattache (dossier, facture…) : son gel protège l'objet, son retour le rend à l'utilité
    /// courante. Déduit pour un objet `eleve`.
    pub eleve_id: Option<Uuid>,
}

impl PgEnt {
    /// RGP-260 — enregistre le fait générateur d'un objet et en matérialise l'échéance. Appel système du socle
    /// propriétaire.
    ///
    /// * **Catégorie validée seulement** (R-RG1) : sans règle validée, refus (`Ok(None)`) et aucune échéance.
    /// * **Idempotent** : un objet déjà suivi garde son échéance (sauf s'il a été rendu à l'utilité courante : un
    ///   nouveau fait le fait repartir) — la règle changée ne le déplace pas en
    ///   silence (R-RG39). Le recalcul est un geste explicite ([`Self::conservation_recalculer_echeance`]).
    /// * Ne copie aucune donnée de l'objet.
    pub async fn conservation_enregistrer_fait(
        &self,
        etab: Uuid,
        fait: FaitGenerateur,
    ) -> Result<Option<EcheanceVue>, EntDbError> {
        if categorie(&fait.categorie).is_none() {
            return Err(invalide("catégorie inconnue"));
        }
        if !type_objet_valide(&fait.objet_type) {
            return Err(invalide("type d'objet invalide"));
        }
        let eleve = if fait.objet_type == "eleve" {
            Some(fait.objet_id)
        } else {
            fait.eleve_id
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let Some((version, utilite, inter)) = regle_validee(&mut tx, etab, &fait.categorie).await?
        else {
            tx.commit().await?;
            return Ok(None);
        };
        let existant = sqlx::query(&format!(
            "SELECT {COL_ECH} FROM cons_echeance
              WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4"
        ))
        .bind(etab)
        .bind(&fait.categorie)
        .bind(&fait.objet_type)
        .bind(fait.objet_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let e = calculer_echeance(fait.le, utilite, inter)?;
        if let Some(r) = existant {
            let v = echeance_de(&r)?;
            if v.etat != "exclu" {
                tx.commit().await?;
                return Ok(Some(v));
            }
            // Objet rendu à l'utilité courante (retour d'un élève) puis frappé d'un NOUVEAU fait : l'échéance
            // repart de ce fait, avec la règle validée aujourd'hui.
            let r = sqlx::query(&format!(
                "UPDATE cons_echeance SET fait_generateur_le = $5, intermediaire_le = $6, sort_le = $7,
                        regle_version = $8, etat = 'actif', eleve_id = $9, calcule_le = now(), modifie_le = now()
                  WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
                  RETURNING {COL_ECH}"
            ))
            .bind(etab)
            .bind(&fait.categorie)
            .bind(&fait.objet_type)
            .bind(fait.objet_id)
            .bind(fait.le)
            .bind(e.intermediaire_le)
            .bind(e.sort_le)
            .bind(version)
            .bind(eleve)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let v = echeance_de(&r)?;
            tx.commit().await?;
            return Ok(Some(v));
        }
        let r = sqlx::query(&format!(
            "INSERT INTO cons_echeance (id, etablissement_id, categorie_code, objet_type, objet_id,
                                        fait_generateur_le, intermediaire_le, sort_le, regle_version, eleve_id, etat)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 'actif')
             RETURNING {COL_ECH}"
        ))
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&fait.categorie)
        .bind(&fait.objet_type)
        .bind(fait.objet_id)
        .bind(fait.le)
        .bind(e.intermediaire_le)
        .bind(e.sort_le)
        .bind(version)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let v = echeance_de(&r)?;
        tx.commit().await?;
        Ok(Some(v))
    }

    /// Recalcule, **à la demande**, l'échéance d'un objet encore en utilité courante avec la règle validée
    /// aujourd'hui (R-RG39 : jamais en silence). Droit `conservation.regles.proposer`. Un objet déjà en
    /// intermédiaire, en lot ou exécuté ne bouge plus.
    pub async fn conservation_recalculer_echeance(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        categorie_code: &str,
        objet_type: &str,
        objet_id: Uuid,
    ) -> Result<EcheanceVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationReglesProposer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (version, utilite, inter) = regle_validee(&mut tx, etab, categorie_code).await?.ok_or(
            EntDbError::ConflitDossier("aucune règle validée pour cette catégorie"),
        )?;
        let fait: NaiveDate = sqlx::query_scalar(
            "SELECT fait_generateur_le FROM cons_echeance
              WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
                AND etat = 'actif' FOR UPDATE",
        )
        .bind(etab)
        .bind(categorie_code)
        .bind(objet_type)
        .bind(objet_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let e = calculer_echeance(fait, utilite, inter)?;
        let r = sqlx::query(&format!(
            "UPDATE cons_echeance SET intermediaire_le = $5, sort_le = $6, regle_version = $7,
                    calcule_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
              RETURNING {COL_ECH}"
        ))
        .bind(etab)
        .bind(categorie_code)
        .bind(objet_type)
        .bind(objet_id)
        .bind(e.intermediaire_le)
        .bind(e.sort_le)
        .bind(version)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let v = echeance_de(&r)?;
        tx.commit().await?;
        Ok(v)
    }
}

/// Règle validée en vigueur : `(version, utilité, intermédiaire)`.
async fn regle_validee(
    c: &mut PgConnection,
    etab: Uuid,
    code: &str,
) -> Result<Option<(i32, Option<i32>, Option<i32>)>, EntDbError> {
    let r = sqlx::query(
        "SELECT version, utilite_mois, intermediaire_mois FROM cons_regle
          WHERE etablissement_id = $1 AND categorie_code = $2 AND etat = 'validee'",
    )
    .bind(etab)
    .bind(code)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    r.map(|r| {
        Ok((
            r.try_get("version").map_err(db)?,
            r.try_get("utilite_mois").map_err(db)?,
            r.try_get("intermediaire_mois").map_err(db)?,
        ))
    })
    .transpose()
}

// ─── Branchements (G6b) ───────────────────────────────────────────────────────────────────────────

/// Compte rendu d'une réconciliation des gels de demandes de droit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CompteRenduGelsDemandes {
    pub poses: usize,
    pub leves: usize,
}

/// Compte rendu d'un enregistrement de faits générateurs en lot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CompteRenduFaits {
    pub enregistres: usize,
    /// Faits dont la catégorie n'a pas de règle validée (R-RG1) : aucune échéance n'est créée.
    pub sans_regle_validee: usize,
}

impl PgEnt {
    /// R-RG19 — réconcilie les gels avec les demandes de droit : toute demande **ouverte** dont le sujet est
    /// connu gèle les sorts finaux de ce sujet ; toute demande **close ou refusée** lève ses gels. Appel
    /// système (tâche de fond), idempotent, sans acteur ; il tient lieu de branchement dans le guichet (G3a)
    /// sans en modifier le code : une demande rouverte regèle à la passe suivante.
    ///
    /// La revue d'un gel de demande est fixée à l'échéance effective de la demande plus 30 jours (au moins
    /// le lendemain de `jour`).
    pub async fn conservation_synchroniser_gels_demandes(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<CompteRenduGelsDemandes, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ouvertes = sqlx::query(
            "SELECT id, sujet_type, sujet_id, COALESCE(prolongee_jusqu_au, echeance_le) AS echeance
               FROM rgp_demande
              WHERE etablissement_id = $1 AND etat NOT IN ('close', 'refusee') AND sujet_id IS NOT NULL
              ORDER BY recue_le, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut cr = CompteRenduGelsDemandes::default();
        for r in &ouvertes {
            let id: Uuid = r.try_get("id").map_err(db)?;
            let st: String = r.try_get("sujet_type").map_err(db)?;
            let si: Uuid = r.try_get("sujet_id").map_err(db)?;
            let ech: NaiveDate = r.try_get("echeance").map_err(db)?;
            if !type_objet_valide(&st) {
                continue;
            }
            let revue = (ech + chrono::Days::new(30)).max(jour + chrono::Days::new(1));
            let (_, cree) = poser_gel(
                &mut tx,
                etab,
                &st,
                si,
                MotifGel::DemandeDroit,
                Some(id),
                None,
                revue,
                None,
            )
            .await?;
            if cree {
                cr.poses += 1;
            }
        }
        let a_lever: Vec<Uuid> = sqlx::query_scalar(
            "SELECT g.id FROM cons_gel g
               JOIN rgp_demande d ON d.etablissement_id = g.etablissement_id AND d.id = g.reference_id
              WHERE g.etablissement_id = $1 AND g.motif = 'demande_droit' AND g.leve_le IS NULL
                AND d.etat IN ('close', 'refusee')
              ORDER BY g.pose_le, g.id FOR UPDATE OF g",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for g in &a_lever {
            lever_gel_ligne(&mut tx, etab, *g, "demande de droit close ou refusée", None).await?;
            cr.leves += 1;
        }
        tx.commit().await?;
        Ok(cr)
    }

    /// RGP-176 — enregistre en lot les faits générateurs d'un événement (fin d'année, sortie d'élève) déclarés
    /// par le socle propriétaire. Chaque fait suit les règles de [`Self::conservation_enregistrer_fait`] ;
    /// les catégories sans règle validée sont comptées, pas enregistrées. Au plus 5 000 faits par appel.
    pub async fn conservation_enregistrer_faits(
        &self,
        etab: Uuid,
        faits: Vec<FaitGenerateur>,
    ) -> Result<CompteRenduFaits, EntDbError> {
        if faits.len() > 5000 {
            return Err(invalide("au plus 5 000 faits par appel"));
        }
        let mut cr = CompteRenduFaits::default();
        for f in faits {
            match self.conservation_enregistrer_fait(etab, f).await? {
                Some(_) => cr.enregistres += 1,
                None => cr.sans_regle_validee += 1,
            }
        }
        Ok(cr)
    }
}

// ─── Conservation intermédiaire ───────────────────────────────────────────────────────────────────

/// Un objet en conservation intermédiaire.
#[derive(Clone, Debug, Serialize)]
pub struct IntermediaireVue {
    pub categorie: String,
    pub objet_type: String,
    pub objet_id: Uuid,
    pub depuis_le: DateTime<Utc>,
    pub origine: String,
}

/// Compte rendu d'un passage en conservation intermédiaire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct CompteRenduIntermediaire {
    pub passes: usize,
    pub deja_intermediaires: usize,
}

impl PgEnt {
    /// RGP-177 — passe en conservation intermédiaire les objets dont l'utilité courante est échue au `jour`.
    /// Appel système (tâche nocturne). **Réversible, jamais destructeur** : l'objet reste en base, son
    /// propriétaire le restreint ; un gel ne l'empêche pas (il ne bloque que le sort final). Idempotent. Une
    /// ligne de `cons_execution` rend compte de la passe (R-RG22).
    pub async fn conservation_passer_en_intermediaire(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<CompteRenduIntermediaire, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let exec = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO cons_execution (id, etablissement_id, nature) VALUES ($1, $2, 'intermediaire')",
        )
        .bind(exec)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let dues = sqlx::query(
            "SELECT id, categorie_code, objet_type, objet_id FROM cons_echeance
              WHERE etablissement_id = $1 AND etat = 'actif' AND intermediaire_le IS NOT NULL
                AND intermediaire_le <= $2
              ORDER BY intermediaire_le, id FOR UPDATE",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut passes = 0usize;
        let mut deja = 0usize;
        for r in &dues {
            let id: Uuid = r.try_get("id").map_err(db)?;
            let cat: String = r.try_get("categorie_code").map_err(db)?;
            let ot: String = r.try_get("objet_type").map_err(db)?;
            let oi: Uuid = r.try_get("objet_id").map_err(db)?;
            let ouvert: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM cons_intermediaire
                  WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
                    AND rendu_le IS NULL",
            )
            .bind(etab)
            .bind(&cat)
            .bind(&ot)
            .bind(oi)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if ouvert > 0 {
                deja += 1;
            } else {
                sqlx::query(
                    "INSERT INTO cons_intermediaire (id, etablissement_id, categorie_code, objet_type, objet_id, par)
                     VALUES ($1, $2, $3, $4, $5, 'sys')",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(&cat)
                .bind(&ot)
                .bind(oi)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                passes += 1;
            }
            sqlx::query(
                "UPDATE cons_echeance SET etat = 'intermediaire', modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "UPDATE cons_execution SET fin_le = now(), objets = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exec)
        .bind(i32::try_from(passes).unwrap_or(i32::MAX))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(CompteRenduIntermediaire {
            passes,
            deja_intermediaires: deja,
        })
    }

    /// RGP-178 — rend un objet à l'utilité courante (erreur, retour d'un élève : CL27-05). Droit
    /// `conservation.intermediaire.rendre`, motif exigé. L'échéance repart de l'état « actif » ; la ligne
    /// de conservation intermédiaire est fermée, jamais supprimée.
    pub async fn conservation_rendre_a_utilite_courante(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        categorie_code: &str,
        objet_type: &str,
        objet_id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationIntermediaireRendre)
            .await?;
        if !texte_valide(motif, 3, 500) {
            return Err(invalide("motif : entre 3 et 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE cons_intermediaire SET rendu_le = now(), rendu_par_compte_id = $5, rendu_motif = $6
              WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
                AND rendu_le IS NULL",
        )
        .bind(etab)
        .bind(categorie_code)
        .bind(objet_type)
        .bind(objet_id)
        .bind(acteur)
        .bind(motif.trim())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        // Retour à l'utilité courante : l'échéance d'intermédiaire est recalculée à partir du fait générateur
        // et de la règle de la ligne (version conservée) ; si elle est déjà échue, la prochaine passe la
        // rouvre — ce qui rend ce geste inutile sans nouveau fait générateur. L'appelant le sait : le motif
        // d'un retour est en général un NOUVEAU fait (réintégration), à enregistrer ensuite.
        crate::conservation_lots::retirer_des_lots_ouverts(
            &mut tx,
            etab,
            Some(categorie_code),
            objet_type,
            objet_id,
            Some((acteur, role)),
            motif,
        )
        .await?;
        sqlx::query(
            "UPDATE cons_echeance SET etat = 'exclu', modifie_le = now()
              WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
                AND etat IN ('intermediaire', 'dans_lot')",
        )
        .bind(etab)
        .bind(categorie_code)
        .bind(objet_type)
        .bind(objet_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// RGP-275 — objets en conservation intermédiaire (droit `conservation.intermediaire.lire`). La lecture
    /// est **tracée avant d'être servie** : si la trace échoue, rien n'est rendu (R-RG8). Ne rend que des
    /// types et des identifiants, jamais le contenu des objets.
    pub async fn conservation_lire_intermediaire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        categorie_code: Option<&str>,
    ) -> Result<Vec<IntermediaireVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationIntermediaireLire)
            .await?;
        self.tracer_acces_sensible(
            etab,
            acteur,
            role,
            None,
            "conservation",
            "intermediaire_lire",
            "Consultation des objets en conservation intermédiaire",
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT categorie_code, objet_type, objet_id, depuis_le, par FROM cons_intermediaire
              WHERE etablissement_id = $1 AND rendu_le IS NULL AND ($2::text IS NULL OR categorie_code = $2)
              ORDER BY depuis_le, id LIMIT 500",
        )
        .bind(etab)
        .bind(categorie_code)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        rows.iter()
            .map(|r| {
                Ok(IntermediaireVue {
                    categorie: r.try_get("categorie_code").map_err(db)?,
                    objet_type: r.try_get("objet_type").map_err(db)?,
                    objet_id: r.try_get("objet_id").map_err(db)?,
                    depuis_le: r.try_get("depuis_le").map_err(db)?,
                    origine: r.try_get("par").map_err(db)?,
                })
            })
            .collect()
    }

    /// Le moteur a-t-il mis cet objet en conservation intermédiaire ? Garde de lecture des socles
    /// propriétaires (« accès restreint au seul service habilité »). Appel système.
    pub async fn objet_en_intermediaire(
        &self,
        etab: Uuid,
        objet_type: &str,
        objet_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM cons_intermediaire
              WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3 AND rendu_le IS NULL",
        )
        .bind(etab)
        .bind(objet_type)
        .bind(objet_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(n > 0)
    }
}

impl PgEnt {
    /// RGP-275 : la même lecture tracée, avec le libellé de la catégorie et le nom quand l'objet est un élève (R-RG32 : il faut
    /// savoir de qui il s'agit pour décider d'un retour).
    pub async fn conservation_intermediaire_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<IntermediaireDto>, EntDbError> {
        let l = self.conservation_lire_intermediaire(etab, acteur, role, None).await?;
        let ids: Vec<Uuid> = l.iter().map(|v| v.objet_id).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let noms: Vec<(Uuid, String)> =
            sqlx::query_as("SELECT id, btrim(prenom || ' ' || nom) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)")
                .bind(etab)
                .bind(&ids)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await?;
        Ok(l.into_iter()
            .map(|v| IntermediaireDto {
                categorie_libelle: categorie(&v.categorie).map_or_else(|| v.categorie.clone(), |c| c.libelle.to_string()),
                nom: noms.iter().find(|(i, _)| *i == v.objet_id).map(|(_, n)| n.clone()),
                categorie: v.categorie,
                objet_type: v.objet_type,
                objet_id: v.objet_id,
                depuis_le: v.depuis_le,
            })
            .collect())
    }

    /// RGP-274 : prévient, au plus une fois par semaine, les personnes qui posent les gels quand l'un d'eux est à revoir.
    /// Rend le nombre d'établissements prévenus.
    pub async fn conservation_rappeler_gels(&self, etab: Uuid, maintenant: DateTime<Utc>) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        let gels = self.conservation_gels_a_revoir(etab, jour).await?;
        if gels.is_empty() {
            return Ok(false);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let porteurs = self.porteurs_du_droit_conn(&mut tx, etab, Action::ConservationGeler).await?;
        if porteurs.is_empty() {
            return Ok(false);
        }
        let semaine = jour.iso_week();
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "conservation.gel_a_revoir",
                titre: "Dossiers à revoir",
                corps: &format!("{} dossier(s) à ne pas supprimer sont à revoir : ouvrez « Ne pas supprimer ».", gels.len()),
                eleve_id: None,
                objet_id: etab,
                cle: format!("cons-gels:{etab}:{}-{}", semaine.year(), semaine.week()),
            },
            &porteurs,
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Tâche de fond : le rappel de chaque établissement.
    pub async fn conservation_rappeler_gels_tous(&self) -> Result<usize, EntDbError> {
        let mut n = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("rappel_gels"),
        )
        .await
        .map_err(db)?
        {
            match self.conservation_rappeler_gels(etab, Utc::now()).await {
                Ok(true) => n += 1,
                Ok(false) => {}
                Err(e) => tracing::warn!(%etab, "rappel de revue des gels : {e}"),
            }
        }
        Ok(n)
    }
}

// ─── Tableau de bord (compteurs seulement, R-RG32) ────────────────────────────────────────────────

#[derive(Clone, Debug, Serialize)]
pub struct VolumeCategorie {
    pub categorie: String,
    pub actifs: i64,
    pub intermediaires: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct EcheancesDuMois {
    /// Premier jour du mois.
    pub mois: NaiveDate,
    pub categorie: String,
    pub sorts_finaux: i64,
}

#[derive(Clone, Debug, Serialize)]
pub struct TableauConservation {
    pub volumes: Vec<VolumeCategorie>,
    /// Sorts finaux attendus dans les douze prochains mois (RGP-232). Aucun n'est exécuté : les lots viennent
    /// après relecture.
    pub echeances_12_mois: Vec<EcheancesDuMois>,
    pub gels_ouverts: i64,
    pub gels_a_revoir: i64,
    /// Catégories du catalogue sans règle validée : aucun sort final possible (R-RG1, RGP-288).
    pub categories_non_validees: i64,
}

impl PgEnt {
    /// RGP-232 à RGP-234, RGP-288 — tableau de bord de la conservation (droit `conformite.lire`).
    pub async fn conservation_tableau(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<TableauConservation, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let fin = jour
            .checked_add_months(Months::new(12))
            .ok_or(invalide("date hors limites"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let volumes = sqlx::query(
            "SELECT categorie_code,
                    count(*) FILTER (WHERE etat = 'actif') AS actifs,
                    count(*) FILTER (WHERE etat = 'intermediaire') AS inter
               FROM cons_echeance WHERE etablissement_id = $1
              GROUP BY categorie_code ORDER BY categorie_code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let echeances = sqlx::query(
            "SELECT date_trunc('month', sort_le)::date AS mois, categorie_code, count(*) AS n
               FROM cons_echeance
              WHERE etablissement_id = $1 AND etat IN ('actif', 'intermediaire')
                AND sort_le IS NOT NULL AND sort_le > $2 AND sort_le <= $3
              GROUP BY 1, 2 ORDER BY 1, 2",
        )
        .bind(etab)
        .bind(jour)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let gels_ouverts: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM cons_gel WHERE etablissement_id = $1 AND leve_le IS NULL",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let gels_a_revoir: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM cons_gel WHERE etablissement_id = $1 AND leve_le IS NULL AND revue_le <= $2",
        )
        .bind(etab)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let validees: Vec<String> = sqlx::query_scalar(
            "SELECT categorie_code FROM cons_regle WHERE etablissement_id = $1 AND etat = 'validee'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let non_validees = crate::conservation::CATALOGUE
            .iter()
            .filter(|c| !validees.iter().any(|v| v == c.code))
            .count();
        Ok(TableauConservation {
            volumes: volumes
                .iter()
                .map(|r| {
                    Ok(VolumeCategorie {
                        categorie: r.try_get("categorie_code").map_err(db)?,
                        actifs: r.try_get("actifs").map_err(db)?,
                        intermediaires: r.try_get("inter").map_err(db)?,
                    })
                })
                .collect::<Result<_, EntDbError>>()?,
            echeances_12_mois: echeances
                .iter()
                .map(|r| {
                    Ok(EcheancesDuMois {
                        mois: r.try_get("mois").map_err(db)?,
                        categorie: r.try_get("categorie_code").map_err(db)?,
                        sorts_finaux: r.try_get("n").map_err(db)?,
                    })
                })
                .collect::<Result<_, EntDbError>>()?,
            gels_ouverts,
            gels_a_revoir,
            categories_non_validees: i64::try_from(non_validees).unwrap_or(i64::MAX),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn echeance_ajoute_les_durees_en_cascade() {
        let e = calculer_echeance(d(2027, 7, 1), Some(12), Some(120)).unwrap();
        assert_eq!(e.intermediaire_le, Some(d(2028, 7, 1)));
        assert_eq!(e.sort_le, Some(d(2038, 7, 1)));
    }

    #[test]
    fn echeance_fin_de_mois_ramenee_au_dernier_jour() {
        let e = calculer_echeance(d(2027, 1, 31), Some(1), None).unwrap();
        assert_eq!(e.intermediaire_le, Some(d(2027, 2, 28)));
        let bissextile = calculer_echeance(d(2027, 12, 31), Some(2), None).unwrap();
        assert_eq!(bissextile.intermediaire_le, Some(d(2028, 2, 29)));
        assert_eq!(bissextile.intermediaire_le.unwrap().month(), 2);
    }

    #[test]
    fn echeance_sans_duree_n_invente_rien() {
        let e = calculer_echeance(d(2027, 7, 1), None, Some(12)).unwrap();
        assert_eq!(e.intermediaire_le, None);
        assert_eq!(
            e.sort_le, None,
            "sans fin d'utilité, pas de sort final calculable"
        );
        let e = calculer_echeance(d(2027, 7, 1), Some(0), None).unwrap();
        assert_eq!(e.intermediaire_le, Some(d(2027, 7, 1)));
        assert_eq!(e.sort_le, None);
    }

    #[test]
    fn echeance_refuse_une_duree_negative() {
        assert!(calculer_echeance(d(2027, 7, 1), Some(-1), None).is_err());
    }

    #[test]
    fn revue_de_gel_dans_le_futur_et_bornee() {
        let j = d(2027, 3, 1);
        assert!(verifier_revue(j, j).is_err());
        assert!(verifier_revue(d(2027, 2, 1), j).is_err());
        assert!(verifier_revue(d(2027, 3, 2), j).is_ok());
        assert!(verifier_revue(d(2032, 3, 1), j).is_ok());
        assert!(verifier_revue(d(2032, 3, 2), j).is_err());
    }

    #[test]
    fn type_d_objet_est_un_identifiant_simple() {
        assert!(type_objet_valide("eleve"));
        assert!(type_objet_valide("rgp_demande"));
        assert!(!type_objet_valide("E"));
        assert!(!type_objet_valide("Eleve"));
        assert!(!type_objet_valide("a;drop"));
        assert!(!type_objet_valide(&"a".repeat(41)));
    }

    #[test]
    fn motifs_poses_par_evenement() {
        assert!(MotifGel::DemandeDroit.leve_par_evenement());
        assert!(MotifGel::Creance.leve_par_evenement());
        assert!(!MotifGel::Contentieux.leve_par_evenement());
        for m in [
            MotifGel::Contentieux,
            MotifGel::Recours,
            MotifGel::Signalement,
            MotifGel::Requisition,
            MotifGel::Limitation,
            MotifGel::DemandeDroit,
            MotifGel::Creance,
        ] {
            assert_eq!(MotifGel::parse(m.code()), Some(m));
        }
        assert_eq!(MotifGel::parse("autre"), None);
    }
}
