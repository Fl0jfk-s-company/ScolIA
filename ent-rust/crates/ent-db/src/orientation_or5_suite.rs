//! Socle 37, lot OR5 (suite) et OR6 : vœux préparés depuis les vœux définitifs du socle 23, correspondance formation / destination,
//! relance des familles qui n'ont rien saisi (ORI-210), import tableur des résultats avec rejet ligne par ligne (ORI-212).
//!
//! L'écart entre un vœu et la décision d'orientation est **signalé, jamais bloquant** (R-OR11). Aucune affectation n'est calculée.

use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::orientation_or2::annee_ou_courante;
use crate::orientation_or5::NouveauResultat;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const LIGNES_IMPORT_MAX: usize = 1000;

#[derive(Debug, Clone, Serialize)]
pub struct DestinationOri {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CorrespondanceOri {
    pub formation_id: Uuid,
    pub formation: String,
    pub etablissement: String,
    pub destination_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Correspondances {
    pub destinations: Vec<DestinationOri>,
    pub formations: Vec<CorrespondanceOri>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MajDestination {
    pub destination_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Preparation {
    pub eleves_prepares: i64,
    pub voeux_crees: i64,
    /// Élèves laissés de côté : un vœu au moins n'a pas de formation unique correspondante.
    pub sans_correspondance: i64,
    /// Élèves qui avaient déjà des vœux : rien n'est écrasé.
    pub deja_saisis: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Relance {
    pub familles_relancees: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ImportResultats {
    /// Lignes `ine;tour;issue;code_bcn;uai;rang` (séparateur `;`), avec ou sans ligne d'en-tête.
    pub contenu: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RejetImport {
    pub ligne: usize,
    pub motif: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanImport {
    pub enregistres: usize,
    pub rejets: Vec<RejetImport>,
}

/// L'écart entre les vœux Affelnet d'un élève et la décision d'orientation : `None` si tout concorde ou si rien n'est comparable.
pub(crate) async fn coherence_voeux(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    eleves: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, String>, EntDbError> {
    let l: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT v.eleve_id, f.destination_id, d.destination_id
           FROM ent_ori_aff_voeu v
           JOIN ent_ori_aff_campagne a ON a.etablissement_id = v.etablissement_id AND a.id = v.campagne_id AND a.annee_id = $2
           JOIN ent_ori_formation_cible f ON f.etablissement_id = v.etablissement_id AND f.id = v.formation_id
           LEFT JOIN LATERAL (SELECT x.destination_id FROM orn_fiche fi
                  JOIN orn_campagne c ON c.etablissement_id = fi.etablissement_id AND c.id = fi.campagne_id AND c.annee_id = $2
                  JOIN orn_decision x ON x.etablissement_id = fi.etablissement_id AND x.fiche_id = fi.id AND x.remplacee_le IS NULL
                 WHERE fi.etablissement_id = v.etablissement_id AND fi.eleve_id = v.eleve_id AND fi.retiree_le IS NULL
                 ORDER BY x.decide_le DESC LIMIT 1) d ON true
          WHERE v.etablissement_id = $1 AND v.retire_le IS NULL AND v.eleve_id = ANY($3)")
        .bind(etab).bind(annee).bind(eleves).fetch_all(conn).await.map_err(db)?;
    let mut bilan: std::collections::HashMap<Uuid, (bool, bool, bool)> = Default::default();
    for (eleve, dest_voeu, decision) in l {
        let e = bilan.entry(eleve).or_default();
        match (dest_voeu, decision) {
            (_, None) => e.0 = true,
            (Some(a), Some(b)) if a == b => e.1 = true,
            (Some(_), Some(_)) => e.2 = true,
            (None, Some(_)) => {}
        }
    }
    Ok(bilan
        .into_iter()
        .filter_map(|(eleve, (attente, concorde, ecart))| {
            if ecart && !concorde {
                Some((eleve, "ecart_decision".to_string()))
            } else if attente {
                Some((eleve, "attente_decision".to_string()))
            } else {
                None
            }
        })
        .collect())
}

impl PgEnt {
    /// Les destinations des fiches de dialogue et les formations Affelnet à relier.
    pub async fn orientation_aff_correspondances_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Correspondances, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Vec<(Uuid, String, String)> = sqlx::query_as("SELECT id, code, libelle FROM orn_destination WHERE etablissement_id = $1 AND archive_le IS NULL ORDER BY ordre, libelle, id LIMIT 300")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let f: Vec<(Uuid, String, String, Option<Uuid>)> = sqlx::query_as("SELECT id, libelle, etablissement_libelle, destination_id FROM ent_ori_formation_cible WHERE etablissement_id = $1 AND archive_le IS NULL ORDER BY libelle, id LIMIT 500")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Correspondances {
            destinations: d
                .into_iter()
                .map(|(id, code, libelle)| DestinationOri { id, code, libelle })
                .collect(),
            formations: f
                .into_iter()
                .map(
                    |(formation_id, formation, etablissement, destination_id)| CorrespondanceOri {
                        formation_id,
                        formation,
                        etablissement,
                        destination_id,
                    },
                )
                .collect(),
        })
    }

    pub async fn orientation_aff_destination_maj_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        formation: Uuid,
        m: MajDestination,
    ) -> Result<(), EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(d) = m.destination_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM orn_destination WHERE etablissement_id = $1 AND id = $2 AND archive_le IS NULL)").bind(etab).bind(d).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let n = sqlx::query("UPDATE ent_ori_formation_cible SET destination_id = $3 WHERE etablissement_id = $1 AND id = $2 AND archive_le IS NULL")
            .bind(etab).bind(formation).bind(m.destination_id).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Prépare les vœux Affelnet depuis les vœux définitifs des fiches de dialogue de l'année. Un élève n'est préparé que si **tous**
    /// ses vœux ont une formation unique correspondante et s'il n'a encore aucun vœu : rien n'est écrasé ni inventé.
    pub async fn orientation_aff_preparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Preparation, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let campagne: Option<(Uuid, i16)> = sqlx::query_as("SELECT id, nb_voeux_max FROM ent_ori_aff_campagne WHERE etablissement_id = $1 AND annee_id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        let (campagne, nb) = campagne.ok_or_else(|| {
            refus(
                RefusMetier::Conflit,
                "Aucune campagne d'affectation n'est ouverte pour cette année.",
            )
        })?;
        // (élève, rang, nombre de formations correspondantes, l'une d'elles)
        let l: Vec<(Uuid, i16, i64, Option<Uuid>)> = sqlx::query_as(
            "SELECT fi.eleve_id, vo.rang,
                    (SELECT count(*) FROM ent_ori_formation_cible f WHERE f.etablissement_id = vo.etablissement_id AND f.destination_id = vo.destination_id AND f.archive_le IS NULL),
                    (SELECT f.id FROM ent_ori_formation_cible f WHERE f.etablissement_id = vo.etablissement_id AND f.destination_id = vo.destination_id AND f.archive_le IS NULL ORDER BY f.id LIMIT 1)
               FROM orn_fiche fi
               JOIN orn_campagne c ON c.etablissement_id = fi.etablissement_id AND c.id = fi.campagne_id AND c.annee_id = $2
               JOIN orn_depot de ON de.etablissement_id = fi.etablissement_id AND de.fiche_id = fi.id AND de.etape = 'demande_definitive' AND de.remplace_le IS NULL
               JOIN orn_voeu vo ON vo.etablissement_id = de.etablissement_id AND vo.depot_id = de.id
              WHERE fi.etablissement_id = $1 AND fi.retiree_le IS NULL
              ORDER BY fi.eleve_id, vo.rang LIMIT 10000")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        let avec: Vec<Uuid> = sqlx::query_scalar("SELECT DISTINCT eleve_id FROM ent_ori_aff_voeu WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL")
            .bind(etab).bind(campagne).fetch_all(&mut *tx).await.map_err(db)?;
        let mut par_eleve: std::collections::BTreeMap<Uuid, Vec<(i16, i64, Option<Uuid>)>> =
            Default::default();
        for (eleve, rang, n, f) in l {
            par_eleve.entry(eleve).or_default().push((rang, n, f));
        }
        let mut bilan = Preparation {
            eleves_prepares: 0,
            voeux_crees: 0,
            sans_correspondance: 0,
            deja_saisis: 0,
        };
        for (eleve, voeux) in par_eleve {
            if avec.contains(&eleve) {
                bilan.deja_saisis += 1;
                continue;
            }
            let mut formations = std::collections::HashSet::new();
            let complet = voeux.iter().all(|(rang, n, f)| {
                *n == 1 && (1..=nb).contains(rang) && f.is_some_and(|f| formations.insert(f))
            });
            if !complet {
                bilan.sans_correspondance += 1;
                continue;
            }
            for (rang, _, f) in voeux {
                sqlx::query("INSERT INTO ent_ori_aff_voeu (id, etablissement_id, campagne_id, eleve_id, rang, formation_id, origine, saisi_par) VALUES ($1, $2, $3, $4, $5, $6, 'equipe', $7)")
                    .bind(Uuid::new_v4()).bind(etab).bind(campagne).bind(eleve).bind(rang).bind(f).bind(acteur).execute(&mut *tx).await.map_err(db)?;
                bilan.voeux_crees += 1;
            }
            bilan.eleves_prepares += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Relance les familles dont l'élève a des vœux définitifs vers une formation Affelnet mais aucun vœu saisi ni saisie demandée.
    /// Une relance au plus par élève et par jour.
    pub async fn orientation_aff_relancer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Relance, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if crate::orientation_or1::avis_familles_suspendus(&mut tx, etab).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "L'année est tenue en doublon : aucun avis ne part aux familles.",
            ));
        }
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let campagne: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_ori_aff_campagne WHERE etablissement_id = $1 AND annee_id = $2",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let campagne = campagne.ok_or_else(|| {
            refus(
                RefusMetier::Conflit,
                "Aucune campagne d'affectation n'est ouverte pour cette année.",
            )
        })?;
        let eleves = familles_sans_saisie(&mut tx, etab, annee, campagne).await?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        for eleve in &eleves {
            crate::orientation_avis::prevenir_famille(
                &mut tx,
                etab,
                *eleve,
                "orientation.affelnet_relance",
                "Affectation : vos vœux sont attendus",
                "Ouvrez ScolIA pour préparer ou déclarer les vœux.",
                campagne,
                format!("ori:aff:relance:{eleve}:{jour}"),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(Relance {
            familles_relancees: i64::try_from(eleves.len()).unwrap_or(i64::MAX),
        })
    }

    /// Import tableur des résultats d'un tour : chaque ligne est jugée seule, une ligne refusée ne bloque pas les autres.
    pub async fn orientation_aff_resultats_importer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        i: ImportResultats,
    ) -> Result<BilanImport, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let lignes: Vec<(usize, &str)> = i
            .contenu
            .trim_start_matches('\u{feff}')
            .lines()
            .enumerate()
            .map(|(n, l)| (n + 1, l.trim()))
            .filter(|(n, l)| {
                !l.is_empty() && !(*n == 1 && l.to_ascii_lowercase().starts_with("ine;"))
            })
            .collect();
        if lignes.is_empty() {
            return Err(refus(
                RefusMetier::Invalide,
                "Le fichier ne contient aucune ligne.",
            ));
        }
        if lignes.len() > LIGNES_IMPORT_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "1000 lignes au plus par import.",
            ));
        }
        let mut bilan = BilanImport {
            enregistres: 0,
            rejets: Vec::new(),
        };
        for (numero, ligne) in lignes {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let n = match ligne_de_resultat(&mut tx, etab, ligne).await? {
                Ok(n) => n,
                Err(motif) => {
                    bilan.rejets.push(RejetImport {
                        ligne: numero,
                        motif,
                    });
                    continue;
                }
            };
            match self
                .resultat_inserer(&mut tx, etab, acteur, &n, "secretariat")
                .await
            {
                Ok(_) => {
                    tx.commit().await.map_err(db)?;
                    bilan.enregistres += 1;
                }
                Err(
                    e @ (EntDbError::Refus(..)
                    | EntDbError::Domain(domain_eleve::DomainError::NotFound)),
                ) => bilan.rejets.push(RejetImport {
                    ligne: numero,
                    motif: e.to_string(),
                }),
                Err(e) => return Err(e),
            }
        }
        Ok(bilan)
    }
}

/// Élèves attendus à Affelnet (vœu définitif vers une formation reliée) qui n'ont ni vœu ni demande de saisie.
pub(crate) async fn familles_sans_saisie(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    campagne: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT fi.eleve_id FROM orn_fiche fi
           JOIN orn_campagne c ON c.etablissement_id = fi.etablissement_id AND c.id = fi.campagne_id AND c.annee_id = $2
           JOIN orn_depot de ON de.etablissement_id = fi.etablissement_id AND de.fiche_id = fi.id AND de.etape = 'demande_definitive' AND de.remplace_le IS NULL
           JOIN orn_voeu vo ON vo.etablissement_id = de.etablissement_id AND vo.depot_id = de.id
           JOIN ent_ori_formation_cible f ON f.etablissement_id = vo.etablissement_id AND f.destination_id = vo.destination_id AND f.archive_le IS NULL
          WHERE fi.etablissement_id = $1 AND fi.retiree_le IS NULL
            AND NOT EXISTS (SELECT 1 FROM ent_ori_aff_voeu a WHERE a.etablissement_id = fi.etablissement_id AND a.campagne_id = $3 AND a.eleve_id = fi.eleve_id AND a.retire_le IS NULL)
            AND NOT EXISTS (SELECT 1 FROM ent_ori_aff_suivi s WHERE s.etablissement_id = fi.etablissement_id AND s.campagne_id = $3 AND s.eleve_id = fi.eleve_id AND s.saisie_demandee)
          LIMIT 2000")
        .bind(etab).bind(annee).bind(campagne).fetch_all(conn).await.map_err(db)
}

/// Une ligne `ine;tour;issue;code_bcn;uai;rang` : le résultat à enregistrer, ou le motif du rejet.
async fn ligne_de_resultat(
    conn: &mut PgConnection,
    etab: Uuid,
    ligne: &str,
) -> Result<Result<NouveauResultat, String>, EntDbError> {
    let c: Vec<&str> = ligne.split(';').map(str::trim).collect();
    if c.len() < 3 || c.len() > 6 {
        return Ok(Err(
            "Colonnes attendues : ine;tour;issue;code_bcn;uai;rang.".into(),
        ));
    }
    let champ = |i: usize| c.get(i).copied().unwrap_or("");
    let ine = champ(0).to_ascii_uppercase();
    if ine.is_empty() {
        return Ok(Err("INE manquant.".into()));
    }
    let eleves: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND upper(ine) = $2 LIMIT 2",
    )
    .bind(etab)
    .bind(&ine)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let [eleve_id] = eleves[..] else {
        return Ok(Err("INE inconnu ou porté par plusieurs élèves.".into()));
    };
    let Ok(tour) = champ(1).parse::<i16>() else {
        return Ok(Err("Tour illisible (1 à 3).".into()));
    };
    let issue = champ(2).to_ascii_lowercase();
    let (code, uai) = (champ(3), champ(4));
    let mut formation_id = None;
    if !code.is_empty() || !uai.is_empty() {
        let f: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM ent_ori_formation_cible WHERE etablissement_id = $1 AND archive_le IS NULL AND upper(code_bcn) = upper($2) AND upper(uai) = upper($3) LIMIT 2")
            .bind(etab).bind(code).bind(uai).fetch_all(&mut *conn).await.map_err(db)?;
        let [id] = f[..] else {
            return Ok(Err(
                "Formation introuvable au catalogue (code BCN et UAI).".into()
            ));
        };
        formation_id = Some(id);
    }
    let rang_liste = if champ(5).is_empty() {
        None
    } else {
        match champ(5).parse::<i16>() {
            Ok(r) => Some(r),
            Err(_) => return Ok(Err("Rang illisible.".into())),
        }
    };
    Ok(Ok(NouveauResultat {
        eleve_id,
        tour,
        issue,
        formation_id,
        rang_liste,
    }))
}
