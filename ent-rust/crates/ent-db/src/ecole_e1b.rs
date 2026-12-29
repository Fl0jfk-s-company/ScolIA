//! Socle 50 (premier degré), suites d'E50-1 : jours de classe datés, élèves en sortie scolaire ou partis en cours de
//! demi-journée (socles 42 et 14), pré-remplissage par l'absence annoncée par la famille, lecture par la famille.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::JoursMasque;
use ent_auth::Action;
use serde::Deserialize;
use sqlx::Row;
use uuid::Uuid;

use crate::assiduite::seance_couverte;
use crate::ecole_famille::bornes;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

pub use ent_types::ecole::{AppelFamilleDto as AppelFamille, DepartEcoleDto as DepartEcole};

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}
fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_e1b", e))
}

/// Jours de classe d'une école à une date : le dernier rythme daté qui la précède, sinon les jours du profil.
pub(crate) async fn jours_ecole_le(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    site: Uuid,
    jour: NaiveDate,
    profil: JoursMasque,
) -> Result<JoursMasque, EntDbError> {
    let r = sqlx::query(
        "SELECT ouvert_lun, ouvert_mar, ouvert_mer, ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim
           FROM public.ent_ecole_rythme
          WHERE etablissement_id = $1 AND site_id = $2 AND a_partir_du <= $3
          ORDER BY a_partir_du DESC LIMIT 1",
    )
    .bind(etab)
    .bind(site)
    .bind(jour)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    Ok(r.map_or(profil, |r| JoursMasque {
        lun: r.get("ouvert_lun"),
        mar: r.get("ouvert_mar"),
        mer: r.get("ouvert_mer"),
        jeu: r.get("ouvert_jeu"),
        ven: r.get("ouvert_ven"),
        sam: r.get("ouvert_sam"),
        dim: r.get("ouvert_dim"),
    }))
}

#[derive(Debug, Clone, Deserialize)]
pub struct RythmeSaisi {
    pub a_partir_du: NaiveDate,
    pub jours: JoursMasque,
}

/// Motif codé de l'appel d'école correspondant au motif de la déclaration de la famille.
fn motif_appel(declare: &str) -> &'static str {
    let m = declare.to_lowercase();
    if m.contains("medical") || m.contains("rdv") || m.contains("rendez") {
        "rdv_medical"
    } else if m.contains("maladie") {
        "maladie"
    } else if m.contains("famil") {
        "famille"
    } else if m.contains("transport") {
        "transport"
    } else if m.contains("intemp") {
        "intemperies"
    } else {
        "autre"
    }
}

/// Élèves (parmi `eleves`) qui sont en sortie scolaire pendant la demi-journée : participants d'une sortie ouverte
/// ou terminée qui la recouvre (socle 42 ; « absent au départ », désisté ou retiré ne comptent pas).
pub(crate) async fn eleves_en_sortie(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    eleves: &[Uuid],
    jour: NaiveDate,
    demi_journee: &str,
) -> Result<Vec<Uuid>, EntDbError> {
    let (debut, fin) = bornes(demi_journee);
    sqlx::query_scalar(
        "SELECT DISTINCT p.eleve_id
           FROM public.ent_sortie s
           JOIN public.ent_sortie_participant p ON p.etablissement_id = s.etablissement_id AND p.sortie_id = s.id
          WHERE s.etablissement_id = $1 AND p.eleve_id = ANY($2)
            AND s.etat IN ('ouverte', 'prete', 'en_cours', 'rentree', 'close')
            AND p.etat IN ('inscrit', 'pret', 'parti', 'rentre', 'remis', 'parti_seul_autorise')
            AND (ent_aujourdhui_etab(s.etablissement_id, s.debut) < $3
                 OR (ent_aujourdhui_etab(s.etablissement_id, s.debut) = $3
                     AND ent_cdt_heure_locale(s.etablissement_id, s.debut) < $5))
            AND (ent_aujourdhui_etab(s.etablissement_id, s.fin) > $3
                 OR (ent_aujourdhui_etab(s.etablissement_id, s.fin) = $3
                     AND ent_cdt_heure_locale(s.etablissement_id, s.fin) > $4))",
    )
    .bind(etab)
    .bind(eleves)
    .bind(jour)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)
}

/// Élèves remis à une personne pendant la demi-journée (départ anticipé, rendez-vous, maladie ; socle 14).
pub(crate) async fn departs_de_la_demi_journee(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    eleves: &[Uuid],
    jour: NaiveDate,
    demi_journee: &str,
) -> Result<Vec<DepartEcole>, EntDbError> {
    let rows: Vec<(Uuid, DateTime<Utc>, String)> = sqlx::query_as(
        "SELECT eleve_id, a, motif FROM public.ent_accueil_remise
          WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND jour = $3 AND issue = 'remis'
            AND motif IN ('sortie_anticipee', 'rendez_vous', 'maladie_famille', 'autre')
          ORDER BY a",
    )
    .bind(etab)
    .bind(eleves)
    .bind(jour)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let bascule = NaiveTime::from_hms_opt(12, 30, 0).expect("heure");
    Ok(rows
        .into_iter()
        .filter_map(|(eleve_id, a, motif)| {
            let heure = domain_eleve::heure_paris(a).time();
            ((heure < bascule) == (demi_journee == "matin")).then_some(DepartEcole {
                eleve_id,
                heure,
                motif,
            })
        })
        .collect())
}

/// Pré-remplit les lignes encore vides d'un appel ouvert : « présent » pour l'élève en sortie scolaire, « absent »
/// avec son motif pour l'absence annoncée par la famille. Ne remplace jamais une ligne saisie.
pub(crate) async fn preremplir_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    appel_id: Uuid,
    eleves: &[Uuid],
    jour: NaiveDate,
    demi_journee: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let en_sortie = eleves_en_sortie(tx, etab, eleves, jour, demi_journee).await?;
    let (debut, fin) = bornes(demi_journee);
    let declarations: Vec<(
        Uuid,
        NaiveDate,
        Option<NaiveTime>,
        NaiveDate,
        Option<NaiveTime>,
        String,
    )> = sqlx::query_as(
        "SELECT eleve_id, debut_jour, debut_heure, fin_jour, fin_heure, motif
           FROM public.ent_absence_declaration
          WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND statut = 'active'
            AND debut_jour <= $3 AND fin_jour >= $3",
    )
    .bind(etab)
    .bind(eleves)
    .bind(jour)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let mut lignes: Vec<(Uuid, &str, &str)> = en_sortie
        .iter()
        .map(|e| (*e, "present", "inconnu"))
        .collect();
    for (eleve, dj, dh, fj, fh, motif) in &declarations {
        if !en_sortie.contains(eleve) && seance_couverte(jour, debut, fin, *dj, *dh, *fj, *fh) {
            lignes.push((*eleve, "absent", motif_appel(motif)));
        }
    }
    for (eleve, statut, motif) in lignes {
        sqlx::query(
            "INSERT INTO public.ent_ecole_appel_ligne
                 (etablissement_id, appel_id, eleve_id, statut, heure_arrivee, motif, saisi_par)
             VALUES ($1, $2, $3, $4, NULL, $5, $6)
             ON CONFLICT (etablissement_id, appel_id, eleve_id) DO NOTHING",
        )
        .bind(etab)
        .bind(appel_id)
        .bind(eleve)
        .bind(statut)
        .bind(motif)
        .bind(acteur)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    Ok(())
}

impl PgEnt {
    /// Pose le rythme d'une école à partir d'une date (quatre jours, quatre jours et demi…).
    pub async fn ecole_rythme_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        site_id: Uuid,
        s: RythmeSaisi,
    ) -> Result<(), EntDbError> {
        if !Self::peut_etablissement(role, Action::ReferentielGerer) {
            return Err(EntDbError::Forbidden);
        }
        if s.jours.aucun() {
            return Err(invalide(
                "une école est ouverte au moins un jour par semaine",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let ecole: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.ent_ecole_profil WHERE etablissement_id = $1 AND site_id = $2",
        )
        .bind(etablissement_id)
        .bind(site_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ecole.is_none() {
            return Err(invalide("ce site n'est pas une école"));
        }
        let j = s.jours;
        sqlx::query(
            "INSERT INTO public.ent_ecole_rythme (id, etablissement_id, site_id, a_partir_du, ouvert_lun, ouvert_mar,
                 ouvert_mer, ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim, pose_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (etablissement_id, site_id, a_partir_du) DO UPDATE SET
                 ouvert_lun = EXCLUDED.ouvert_lun, ouvert_mar = EXCLUDED.ouvert_mar, ouvert_mer = EXCLUDED.ouvert_mer,
                 ouvert_jeu = EXCLUDED.ouvert_jeu, ouvert_ven = EXCLUDED.ouvert_ven, ouvert_sam = EXCLUDED.ouvert_sam,
                 ouvert_dim = EXCLUDED.ouvert_dim, pose_par = EXCLUDED.pose_par, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(site_id)
        .bind(s.a_partir_du)
        .bind(j.lun)
        .bind(j.mar)
        .bind(j.mer)
        .bind(j.jeu)
        .bind(j.ven)
        .bind(j.sam)
        .bind(j.dim)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ce que la famille voit de l'appel de son enfant : les demi-journées d'appels **clôturés** sur la période
    /// (soixante-deux jours au plus), présence comprise. Jamais le nom de l'agent ni les autres élèves.
    pub async fn ecole_appels_famille_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<AppelFamille>, EntDbError> {
        if au < du || (au - du).num_days() > 62 {
            return Err(invalide("période de deux mois au plus"));
        }
        if self
            .qualite_famille(etablissement_id, acteur, role, eleve_id, true)
            .await?
            .is_none()
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows: Vec<(NaiveDate, String, String, Option<NaiveTime>, String)> = sqlx::query_as(
            "SELECT a.jour, a.demi_journee, l.statut, l.heure_arrivee, l.motif
               FROM public.ent_ecole_appel_ligne l
               JOIN public.ent_ecole_appel a ON a.etablissement_id = l.etablissement_id AND a.id = l.appel_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND a.cloture_le IS NOT NULL
                AND a.jour BETWEEN $3 AND $4
              ORDER BY a.jour DESC, a.demi_journee DESC",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(
                |(jour, demi_journee, statut, heure_arrivee, motif)| AppelFamille {
                    jour,
                    demi_journee,
                    statut,
                    heure_arrivee,
                    motif,
                },
            )
            .collect())
    }
}
