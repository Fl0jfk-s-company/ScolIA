//! Socle 50 (premier degré) : jours sans classe et tableau de l'école (appels faits, en retard, élèves au seuil).
//! Droits du tableau : ceux de l'appel (`appel.faire_tout`, `appel.corriger`, `assiduite.suivre`) pour toute l'école ;
//! le professeur n'y voit que ses classes, sauf dans l'école dont il est le directeur déclaré (`ent_ecole_profil`).

use chrono::{NaiveDate, NaiveTime};
use domain_eleve::{compter_non_justifiees, periode_comptage, AbsenceDemiJournee, DemiJournee};
use ent_auth::Action;
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::TenantTx;

pub use ent_types::ecole::{
    AlerteEleveDto as AlerteEleve, ClasseTableauDto as ClasseTableau,
    EcoleTableauDto as EcoleTableau, TableauEcolesDto as TableauEcoles,
};

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_tableau", e))
}

/// Motif d'un jour sans classe d'après le calendrier de l'établissement (fermeture, férié ou vacances) pour ce site.
pub(crate) async fn jour_sans_classe(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    site: Uuid,
    jour: NaiveDate,
) -> Result<Option<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT libelle FROM public.ent_jour_calendrier
          WHERE etablissement_id = $1 AND jour = $2 AND (site_id IS NULL OR site_id = $3)
         UNION ALL
         SELECT libelle FROM public.ent_periode_vacances
          WHERE etablissement_id = $1 AND debut <= $2 AND fin >= $2
         LIMIT 1",
    )
    .bind(etab)
    .bind(jour)
    .bind(site)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)
}

/// État de l'appel d'une demi-journée au moment `heure` (celle de Paris) d'un jour donné.
pub(crate) fn etat_appel(
    cloture: Option<bool>,
    limite: NaiveTime,
    jour: NaiveDate,
    aujourd_hui: NaiveDate,
    heure: NaiveTime,
) -> &'static str {
    match cloture {
        Some(true) => "fait",
        _ if jour < aujourd_hui || (jour == aujourd_hui && heure >= limite) => "en_retard",
        Some(false) => "en_cours",
        None => "a_faire",
    }
}

impl PgEnt {
    /// Le tableau des écoles un jour donné : une ligne par classe avec ses deux appels, et les élèves dont les absences
    /// sans motif légitime atteignent le seuil de leur école sur la période de comptage.
    pub async fn ecole_tableau_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        jour: NaiveDate,
        maintenant: chrono::DateTime<chrono::Utc>,
    ) -> Result<TableauEcoles, EntDbError> {
        let prof = crate::ecole_e5::est_prof(role);
        let lecture = [
            Action::AppelFaireTout,
            Action::AppelCorriger,
            Action::AssiduiteSuivre,
        ]
        .into_iter()
        .any(|a| Self::peut_etablissement(role, a));
        if !lecture && !(prof && Self::porte_classe_ouverte(role, Action::AppelFaireTout)) {
            return Err(EntDbError::Forbidden);
        }
        let local = domain_eleve::heure_paris(maintenant);
        let (aujourd_hui, heure) = (local.date(), local.time());
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let profils = sqlx::query(
            "SELECT p.site_id, s.libelle, p.directeur_user_id, p.seuil_signalement, p.mois_signalement,
                    p.heure_limite_matin, p.heure_limite_apres_midi,
                    p.ouvert_lun, p.ouvert_mar, p.ouvert_mer, p.ouvert_jeu, p.ouvert_ven, p.ouvert_sam, p.ouvert_dim
               FROM public.ent_ecole_profil p
               JOIN public.ent_site s ON s.etablissement_id = p.etablissement_id AND s.id = p.site_id
              WHERE p.etablissement_id = $1 ORDER BY s.libelle, p.site_id",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut ecoles = Vec::with_capacity(profils.len());
        for p in &profils {
            let site: Uuid = p.get("site_id");
            let ses_classes_seules =
                prof && p.get::<Option<Uuid>, _>("directeur_user_id") != Some(user_id);
            let jours = domain_eleve::JoursMasque {
                lun: p.get("ouvert_lun"),
                mar: p.get("ouvert_mar"),
                mer: p.get("ouvert_mer"),
                jeu: p.get("ouvert_jeu"),
                ven: p.get("ouvert_ven"),
                sam: p.get("ouvert_sam"),
                dim: p.get("ouvert_dim"),
            };
            let jours =
                crate::ecole_e1b::jours_ecole_le(&mut tx, etablissement_id, site, jour, jours)
                    .await?;
            let sans_classe = match jour_sans_classe(&mut tx, etablissement_id, site, jour).await? {
                Some(m) => Some(m),
                None if !jours.actif_le(jour) => {
                    Some("Pas de classe ce jour de la semaine".to_string())
                }
                None => None,
            };
            let rows = sqlx::query(
                "SELECT c.id, c.libelle,
                        (SELECT count(DISTINCT a.eleve_id) FROM public.ent_affectation a
                           JOIN public.ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                          WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id
                            AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                            AND (e.date_sortie IS NULL OR e.date_sortie > $3)) AS effectif,
                        (SELECT (x.cloture_le IS NOT NULL) FROM public.ent_ecole_appel x
                          WHERE x.etablissement_id = c.etablissement_id AND x.classe_id = c.id AND x.jour = $3
                            AND x.demi_journee = 'matin') AS matin,
                        (SELECT (x.cloture_le IS NOT NULL) FROM public.ent_ecole_appel x
                          WHERE x.etablissement_id = c.etablissement_id AND x.classe_id = c.id AND x.jour = $3
                            AND x.demi_journee = 'apres_midi') AS apres_midi
                   FROM public.ent_classe c
                  WHERE c.etablissement_id = $1 AND c.site_id = $2
                  ORDER BY c.libelle, c.id",
            )
            .bind(etablissement_id)
            .bind(site)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut classes = Vec::new();
            for r in &rows {
                let id: Uuid = r.get("id");
                let effectif: i64 = r.get("effectif");
                if effectif == 0 {
                    continue;
                }
                if ses_classes_seules
                    && !Self::tient_la_classe(&mut tx, etablissement_id, user_id, id, jour).await?
                {
                    continue;
                }
                let etat = |cloture: Option<bool>, limite: NaiveTime| match &sans_classe {
                    Some(_) => "sans_classe".to_string(),
                    None => etat_appel(cloture, limite, jour, aujourd_hui, heure).to_string(),
                };
                classes.push(ClasseTableau {
                    classe_id: id,
                    libelle: r.get("libelle"),
                    effectif,
                    matin: etat(r.get("matin"), p.get("heure_limite_matin")),
                    apres_midi: etat(r.get("apres_midi"), p.get("heure_limite_apres_midi")),
                });
            }
            let (debut, fin) = periode_comptage(&p.get::<String, _>("mois_signalement"), jour);
            let seuil: i16 = p.get("seuil_signalement");
            let ids: Vec<Uuid> = classes.iter().map(|c| c.classe_id).collect();
            let lignes = sqlx::query(
                "SELECT l.eleve_id, e.nom, e.prenom, c.libelle AS classe, a.jour, a.demi_journee,
                        CASE WHEN x.qualification = 'non_valable' THEN 'inconnu' ELSE l.motif END AS motif
                   FROM public.ent_ecole_appel_ligne l
                   JOIN public.ent_ecole_appel a ON a.etablissement_id = l.etablissement_id AND a.id = l.appel_id
                   JOIN public.ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                   JOIN public.ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
                   LEFT JOIN LATERAL (
                        SELECT q.qualification FROM public.ent_asd_absence_seance s
                          JOIN public.ent_asd_absence q ON q.etablissement_id = s.etablissement_id AND q.id = s.absence_id
                         WHERE s.etablissement_id = l.etablissement_id AND s.appel_id = l.appel_id
                           AND s.eleve_id = l.eleve_id AND s.retiree_le IS NULL AND q.etat <> 'retire'
                         LIMIT 1) x ON true
                  WHERE l.etablissement_id = $1 AND a.classe_id = ANY($2) AND l.statut = 'absent'
                    AND a.cloture_le IS NOT NULL AND a.jour BETWEEN $3 AND $4
                    AND COALESCE(x.qualification, '') NOT IN ('reputee_legitime', 'excuse_valable')
                    AND (e.date_sortie IS NULL OR e.date_sortie > $5)
                  ORDER BY e.nom, e.prenom, l.eleve_id",
            )
            .bind(etablissement_id)
            .bind(&ids)
            .bind(debut)
            .bind(fin.min(jour))
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut alertes: Vec<AlerteEleve> = Vec::new();
            let mut i = 0;
            while i < lignes.len() {
                let eleve: Uuid = lignes[i].get("eleve_id");
                let mut absences = Vec::new();
                let premiere = i;
                while i < lignes.len() && lignes[i].get::<Uuid, _>("eleve_id") == eleve {
                    let r = &lignes[i];
                    if let Some(dj) = DemiJournee::parse(&r.get::<String, _>("demi_journee")) {
                        absences.push(AbsenceDemiJournee {
                            jour: r.get("jour"),
                            demi_journee: dj,
                            motif: r.get("motif"),
                        });
                    }
                    i += 1;
                }
                let n = compter_non_justifiees(&absences, debut, fin);
                if n as i64 >= i64::from(seuil) {
                    let r = &lignes[premiere];
                    alertes.push(AlerteEleve {
                        eleve_id: eleve,
                        nom: r.get("nom"),
                        prenom: r.get("prenom"),
                        classe: r.get("classe"),
                        demi_journees: n as i64,
                    });
                }
            }
            ecoles.push(EcoleTableau {
                site_id: site,
                nom: p.get("libelle"),
                seuil,
                periode_du: debut,
                periode_au: fin,
                sans_classe,
                classes,
                alertes,
            });
        }
        Ok(TableauEcoles { jour, ecoles })
    }
}

#[cfg(test)]
mod essais {
    use super::*;

    #[test]
    fn l_appel_est_en_retard_apres_l_heure_limite() {
        let j = |d| NaiveDate::from_ymd_opt(2026, 9, d).unwrap();
        let h = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        let lim = h(9, 30);
        assert_eq!(etat_appel(None, lim, j(7), j(7), h(8, 0)), "a_faire");
        assert_eq!(
            etat_appel(Some(false), lim, j(7), j(7), h(8, 0)),
            "en_cours"
        );
        assert_eq!(etat_appel(None, lim, j(7), j(7), h(9, 30)), "en_retard");
        assert_eq!(
            etat_appel(Some(false), lim, j(7), j(8), h(8, 0)),
            "en_retard"
        );
        assert_eq!(etat_appel(Some(true), lim, j(7), j(8), h(23, 0)), "fait");
        assert_eq!(etat_appel(None, lim, j(8), j(7), h(23, 0)), "a_faire");
    }
}
