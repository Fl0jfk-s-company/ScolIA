//! Socle 40 (restauration), lot R5 — menus versionnés : composer un brouillon, publier avec contrôles, modifier un
//! menu publié (nouvelle version, motif codé), lire le menu publié, registre des versions.
//!
//! * R-RS20 : un menu vide ou contenant un plat aux allergènes « non renseigné » n'est pas publiable ;
//! * R-RS21 : l'absence de choix végétarien dans la semaine est un **avertissement**, jamais un blocage ;
//! * une version publiée ne bouge plus (déclencheur) ; la modifier = nouvelle version, motif codé obligatoire ;
//! * aucune donnée sur une personne.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use domain_eleve::{
    a_un_choix_vegetarien, controler_publication, semaine_a_un_choix_vegetarien, Allergene,
    DomainError, MotifModificationMenu, OptionMenu, PlatDuMenu, UpsertMenuCantine,
};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("restauration_r5_menus", e))
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

/// Une ligne à poser dans un brouillon : un plat, éventuellement rattaché à une option (A, B, végétarien).
#[derive(Debug, Clone, Copy)]
pub struct LigneMenuSaisie {
    pub option: Option<OptionMenu>,
    pub plat_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum PublicationMenu {
    Publie {
        version: i16,
        avertissements: Vec<&'static str>,
    },
    /// Non publiable : le menu est vide, ou des plats ont des allergènes « non renseigné ».
    Bloque {
        vide: bool,
        plats: Vec<(String, Vec<&'static str>)>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LigneMenuVue {
    pub option: Option<&'static str>,
    pub plat: String,
    pub categorie: &'static str,
    pub vegetarien: bool,
    /// Allergènes présents ou en traces : `(code, présence)`.
    pub allergenes: Vec<(&'static str, &'static str)>,
    pub labels: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MenuVue {
    pub menu_id: Uuid,
    pub activite_id: Uuid,
    pub jour: NaiveDate,
    pub version: i16,
    pub publie_le: DateTime<Utc>,
    /// Phrase fixe : pourquoi cette version remplace la précédente (absente à la première publication).
    pub modifie: Option<&'static str>,
    pub lignes: Vec<LigneMenuVue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionMenuVue {
    pub version: i16,
    pub etat: String,
    pub publie_le: Option<DateTime<Utc>>,
    pub motif: Option<&'static str>,
}

impl PgEnt {
    /// Compose (ou recompose) le brouillon du menu d'un service pour un jour. Remplace les lignes du brouillon ;
    /// sans brouillon, en ouvre un nouveau (version suivante).
    pub async fn menu_brouillon_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        activite_id: Uuid,
        jour: NaiveDate,
        lignes: &[LigneMenuSaisie],
    ) -> Result<(Uuid, i16), EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        if lignes.is_empty() {
            return Err(invalide("un menu comporte au moins un plat"));
        }
        if lignes.len() > 40 {
            return Err(invalide("un menu comporte au plus 40 lignes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        // Plats connus et actifs.
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.plat_id).collect();
        let n_actifs: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT id) FROM ent_repas_plat WHERE etablissement_id = $1 AND actif AND id = ANY($2)",
        )
        .bind(etablissement_id)
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut distincts = ids.clone();
        distincts.sort();
        distincts.dedup();
        if n_actifs != distincts.len() as i64 {
            return Err(invalide("plat inconnu ou retiré du catalogue"));
        }
        let menu_id: Uuid = match sqlx::query_scalar(
            "INSERT INTO ent_repas_menu (id, etablissement_id, activite_id, jour) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, activite_id, jour) DO UPDATE SET jour = EXCLUDED.jour RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(activite_id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        {
            Ok(id) => id,
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                return Err(EntDbError::Domain(DomainError::NotFound));
            }
            Err(e) => return Err(db(e)),
        };
        sqlx::query(
            "SELECT id FROM ent_repas_menu WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etablissement_id)
        .bind(menu_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let brouillon: Option<(Uuid, i16)> = sqlx::query(
            "SELECT id, version FROM ent_repas_menu_version
              WHERE etablissement_id = $1 AND menu_id = $2 AND etat = 'brouillon'",
        )
        .bind(etablissement_id)
        .bind(menu_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .map(|r| (r.get("id"), r.get("version")));
        let (version_id, version) = match brouillon {
            Some((vid, v)) => {
                sqlx::query("DELETE FROM ent_repas_menu_ligne WHERE etablissement_id = $1 AND menu_version_id = $2")
                    .bind(etablissement_id)
                    .bind(vid)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                sqlx::query("DELETE FROM ent_repas_menu_option WHERE etablissement_id = $1 AND menu_version_id = $2")
                    .bind(etablissement_id)
                    .bind(vid)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                (vid, v)
            }
            None => {
                let v: i16 = sqlx::query_scalar(
                    "SELECT (COALESCE(max(version), 0) + 1)::smallint FROM ent_repas_menu_version
                      WHERE etablissement_id = $1 AND menu_id = $2",
                )
                .bind(etablissement_id)
                .bind(menu_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                let vid = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_repas_menu_version (id, etablissement_id, menu_id, version) VALUES ($1, $2, $3, $4)",
                )
                .bind(vid)
                .bind(etablissement_id)
                .bind(menu_id)
                .bind(v)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (vid, v)
            }
        };
        let mut options: std::collections::HashMap<OptionMenu, Uuid> =
            std::collections::HashMap::new();
        for l in lignes {
            if let Some(o) = l.option {
                if let std::collections::hash_map::Entry::Vacant(libre) = options.entry(o) {
                    let oid = Uuid::new_v4();
                    sqlx::query(
                        "INSERT INTO ent_repas_menu_option (id, etablissement_id, menu_version_id, code) VALUES ($1, $2, $3, $4)",
                    )
                    .bind(oid)
                    .bind(etablissement_id)
                    .bind(version_id)
                    .bind(o.as_str())
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    libre.insert(oid);
                }
            }
        }
        for (i, l) in lignes.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_repas_menu_ligne (id, etablissement_id, menu_version_id, option_id, plat_id, rang)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etablissement_id)
            .bind(version_id)
            .bind(l.option.and_then(|o| options.get(&o).copied()))
            .bind(l.plat_id)
            .bind(i as i16 + 1)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok((menu_id, version))
    }

    /// Publie le brouillon d'un menu (contrôles R-RS20 et R-RS21). Sur un menu déjà publié, un motif codé est
    /// obligatoire : la version précédente passe à « remplacé » (jamais supprimée).
    pub async fn menu_publier_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        menu_id: Uuid,
        motif: Option<MotifModificationMenu>,
    ) -> Result<PublicationMenu, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let menu = sqlx::query("SELECT activite_id, jour FROM ent_repas_menu WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etablissement_id)
            .bind(menu_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let (activite_id, jour): (Uuid, NaiveDate) = (menu.get("activite_id"), menu.get("jour"));
        let brouillon = sqlx::query(
            "SELECT id, version FROM ent_repas_menu_version WHERE etablissement_id = $1 AND menu_id = $2 AND etat = 'brouillon'",
        )
        .bind(etablissement_id)
        .bind(menu_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let (vid, version): (Uuid, i16) = (brouillon.get("id"), brouillon.get("version"));
        let publie: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_repas_menu_version WHERE etablissement_id = $1 AND menu_id = $2 AND etat = 'publie'",
        )
        .bind(etablissement_id)
        .bind(menu_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if publie.is_some() && motif.is_none() {
            return Err(invalide(
                "modifier un menu publié : un motif codé est obligatoire",
            ));
        }
        // Lecture des plats du brouillon.
        let lignes = sqlx::query(
            "SELECT p.id AS plat_id, p.libelle, p.vegetarien, o.code AS option
               FROM ent_repas_menu_ligne l
               JOIN ent_repas_plat p ON p.etablissement_id = l.etablissement_id AND p.id = l.plat_id
               LEFT JOIN ent_repas_menu_option o ON o.etablissement_id = l.etablissement_id AND o.id = l.option_id
              WHERE l.etablissement_id = $1 AND l.menu_version_id = $2 ORDER BY l.rang",
        )
        .bind(etablissement_id)
        .bind(vid)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|r| r.get("plat_id")).collect();
        let renseignes: Vec<(Uuid, String)> = sqlx::query(
            "SELECT plat_id, allergene_code FROM ent_repas_plat_allergene
              WHERE etablissement_id = $1 AND plat_id = ANY($2) AND presence = 'non_renseigne'",
        )
        .bind(etablissement_id)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| (r.get("plat_id"), r.get("allergene_code")))
        .collect();
        let plats: Vec<PlatDuMenu> = lignes
            .iter()
            .map(|r| {
                let id: Uuid = r.get("plat_id");
                let option: Option<String> = r.get("option");
                PlatDuMenu {
                    libelle: r.get("libelle"),
                    vegetarien: r.get("vegetarien"),
                    option: option.as_deref().and_then(OptionMenu::parse),
                    manquants: renseignes
                        .iter()
                        .filter(|(p, _)| *p == id)
                        .filter_map(|(_, c)| Allergene::parse(c))
                        .collect(),
                }
            })
            .collect();
        let controle = controler_publication(&plats);
        if !controle.publiable() {
            return Ok(PublicationMenu::Bloque {
                vide: controle.vide,
                plats: controle
                    .bloquants
                    .into_iter()
                    .map(|(l, m)| (l, m.into_iter().map(Allergene::as_str).collect()))
                    .collect(),
            });
        }
        // R-RS21 : choix végétarien dans la semaine (lundi à dimanche) : ce menu et les autres jours publiés du service.
        let lundi = jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()));
        let autres_jours: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM ent_repas_menu m
                  JOIN ent_repas_menu_version v ON v.etablissement_id = m.etablissement_id AND v.menu_id = m.id AND v.etat = 'publie'
                  JOIN ent_repas_menu_ligne l ON l.etablissement_id = v.etablissement_id AND l.menu_version_id = v.id
                  JOIN ent_repas_plat p ON p.etablissement_id = l.etablissement_id AND p.id = l.plat_id
                  LEFT JOIN ent_repas_menu_option o ON o.etablissement_id = l.etablissement_id AND o.id = l.option_id
                 WHERE m.etablissement_id = $1 AND m.activite_id = $2 AND m.jour BETWEEN $3 AND $4 AND m.id <> $5
                   AND (p.vegetarien OR o.code = 'vegetarien'))",
        )
        .bind(etablissement_id)
        .bind(activite_id)
        .bind(lundi)
        .bind(lundi + Duration::days(6))
        .bind(menu_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut avertissements = Vec::new();
        if !semaine_a_un_choix_vegetarien(&[a_un_choix_vegetarien(&plats), autres_jours]) {
            avertissements.push("pas_de_choix_vegetarien_cette_semaine");
        }
        if let Some(ancien) = publie {
            sqlx::query("UPDATE ent_repas_menu_version SET etat = 'remplace' WHERE etablissement_id = $1 AND id = $2")
                .bind(etablissement_id)
                .bind(ancien)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_repas_menu_version SET etat = 'publie', publie_le = now(), publie_par = $3, motif_modification = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(vid)
        .bind(actor_user_id)
        .bind(motif.map(MotifModificationMenu::as_str))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // R-RS36 / RES-248 : menu modifié (allergènes changés) ou publié le jour même : la cuisine et le responsable
        // revérifient les assiettes adaptées. Le texte ne porte aucune donnée de santé.
        let aujourdhui = crate::dossier_personnes::aujourdhui_tx(&mut tx, etablissement_id).await?;
        let change = match publie {
            Some(ancien) => {
                allergenes_tx(&mut tx, etablissement_id, ancien).await?
                    != allergenes_tx(&mut tx, etablissement_id, vid).await?
            }
            None => false,
        };
        if jour >= aujourdhui && (change || jour == aujourdhui) {
            let corps = format!(
                "Le menu du {} a changé ou vient d'être publié : vérifiez les assiettes adaptées avant le service.",
                jour.format("%d/%m")
            );
            for u in crate::internat_sorties::avis::comptes_avec_action_tx(
                &mut tx,
                etablissement_id,
                ent_auth::Action::RepasGerer,
            )
            .await?
            {
                if u == actor_user_id {
                    continue;
                }
                crate::notifications::notifier_personne(
                    &mut tx,
                    crate::notifications::EnvoiAPlanifier {
                        etablissement_id,
                        user_id: u,
                        kind: "restauration_assiettes_adaptees",
                        titre: "Assiettes adaptées à vérifier",
                        corps: &corps,
                        eleve_id: None,
                        notification_id: None,
                        source_type: "evenement",
                        source_id: vid,
                        cle_dedup: format!("menu:{vid}:assiettes"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["email", "push"],
                    },
                    vid,
                    chrono::Utc::now(),
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(PublicationMenu::Publie {
            version,
            avertissements,
        })
    }

    /// Le menu publié d'un service un jour donné (ce que voient les familles et l'affichage) : plats, options,
    /// allergènes présents ou en traces, labels. Aucune donnée personnelle.
    pub async fn menu_publie_lire(
        &self,
        etablissement_id: Uuid,
        activite_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<MenuVue>, EntDbError> {
        let mut tx = TenantTx::begin_lecture_coherente(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let Some(v) = sqlx::query(
            "SELECT m.id AS menu_id, v.id AS version_id, v.version, v.publie_le, v.motif_modification
               FROM ent_repas_menu m
               JOIN ent_repas_menu_version v ON v.etablissement_id = m.etablissement_id AND v.menu_id = m.id AND v.etat = 'publie'
              WHERE m.etablissement_id = $1 AND m.activite_id = $2 AND m.jour = $3",
        )
        .bind(etablissement_id)
        .bind(activite_id)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        else {
            return Ok(None);
        };
        let version_id: Uuid = v.get("version_id");
        let lignes = sqlx::query(
            "SELECT l.plat_id, o.code AS option FROM ent_repas_menu_ligne l
               LEFT JOIN ent_repas_menu_option o ON o.etablissement_id = l.etablissement_id AND o.id = l.option_id
              WHERE l.etablissement_id = $1 AND l.menu_version_id = $2 ORDER BY l.rang",
        )
        .bind(etablissement_id)
        .bind(version_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let ids: Vec<Uuid> = lignes.iter().map(|r| r.get("plat_id")).collect();
        let plats = self.plats_lire(etablissement_id, Some(&ids), false).await?;
        let vue = lignes
            .iter()
            .filter_map(|r| {
                let id: Uuid = r.get("plat_id");
                let p = plats.iter().find(|p| p.id == id)?;
                let option: Option<String> = r.get("option");
                Some(LigneMenuVue {
                    option: option
                        .as_deref()
                        .and_then(OptionMenu::parse)
                        .map(OptionMenu::as_str),
                    plat: p.libelle.clone(),
                    categorie: p.categorie,
                    vegetarien: p.vegetarien,
                    allergenes: p
                        .allergenes
                        .iter()
                        .filter(|(_, pres)| matches!(*pres, "present" | "traces"))
                        .copied()
                        .collect(),
                    labels: p.labels.clone(),
                })
            })
            .collect();
        let motif: Option<String> = v.get("motif_modification");
        Ok(Some(MenuVue {
            menu_id: v.get("menu_id"),
            activite_id,
            jour,
            version: v.get("version"),
            publie_le: v.get("publie_le"),
            modifie: motif
                .as_deref()
                .and_then(MotifModificationMenu::parse)
                .map(MotifModificationMenu::libelle),
            lignes: vue,
        }))
    }

    /// Registre des versions d'un menu (RES-207), de la plus récente à la plus ancienne.
    pub async fn menu_versions_lister_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        menu_id: Uuid,
    ) -> Result<Vec<VersionMenuVue>, EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_scan_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(
            "SELECT version, etat, publie_le, motif_modification FROM ent_repas_menu_version
              WHERE etablissement_id = $1 AND menu_id = $2 ORDER BY version DESC",
        )
        .bind(etablissement_id)
        .bind(menu_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| {
                let m: Option<String> = r.get("motif_modification");
                VersionMenuVue {
                    version: r.get("version"),
                    etat: r.get("etat"),
                    publie_le: r.get("publie_le"),
                    motif: m
                        .as_deref()
                        .and_then(MotifModificationMenu::parse)
                        .map(MotifModificationMenu::libelle),
                }
            })
            .collect())
    }
}

/// Une ligne de menu telle que la cuisine la recompose : le plat par son identifiant et son option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LigneSemaine {
    pub option: Option<String>,
    pub plat_id: Uuid,
}

/// Le menu d'un jour vu par la cuisine : version publiée (vue des familles) et brouillon en cours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JourSemaine {
    pub menu_id: Uuid,
    pub jour: NaiveDate,
    pub version_publiee: Option<i16>,
    pub publiees: Vec<LigneSemaine>,
    pub brouillon: Option<Vec<LigneSemaine>>,
}

impl PgEnt {
    /// La semaine d'un service (lundi à dimanche) telle que la cuisine la compose : seuls les jours qui ont un menu.
    pub async fn menus_semaine_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        activite_id: Uuid,
        lundi: NaiveDate,
    ) -> Result<Vec<JourSemaine>, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin_lecture_coherente(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(
            "SELECT m.id AS menu_id, m.jour, v.version, v.etat, l.plat_id, o.code AS option
               FROM ent_repas_menu m
               JOIN ent_repas_menu_version v ON v.etablissement_id = m.etablissement_id AND v.menu_id = m.id
                    AND v.etat IN ('publie', 'brouillon')
               LEFT JOIN ent_repas_menu_ligne l ON l.etablissement_id = v.etablissement_id AND l.menu_version_id = v.id
               LEFT JOIN ent_repas_menu_option o ON o.etablissement_id = l.etablissement_id AND o.id = l.option_id
              WHERE m.etablissement_id = $1 AND m.activite_id = $2 AND m.jour BETWEEN $3 AND $4
              ORDER BY m.jour, v.version, l.rang",
        )
        .bind(etablissement_id)
        .bind(activite_id)
        .bind(lundi)
        .bind(lundi + Duration::days(6))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut jours: Vec<JourSemaine> = Vec::new();
        for r in &rows {
            let jour: NaiveDate = r.get("jour");
            if jours.last().map(|j| j.jour) != Some(jour) {
                jours.push(JourSemaine {
                    menu_id: r.get("menu_id"),
                    jour,
                    version_publiee: None,
                    publiees: Vec::new(),
                    brouillon: None,
                });
            }
            let Some(j) = jours.last_mut() else { continue };
            let ligne = r
                .get::<Option<Uuid>, _>("plat_id")
                .map(|plat_id| LigneSemaine {
                    option: r.get("option"),
                    plat_id,
                });
            if r.get::<String, _>("etat") == "publie" {
                j.version_publiee = Some(r.get("version"));
                j.publiees.extend(ligne);
            } else {
                j.brouillon.get_or_insert_with(Vec::new).extend(ligne);
            }
        }
        Ok(jours)
    }

    /// Reporte le menu publié du midi dans le menu du jour (`ent_menu_cantine`), que lisent déjà les applications
    /// des familles et des élèves (`GET /menus-cantine`). Sans effet pour un autre service que le midi.
    pub async fn menu_reporter_au_menu_du_jour(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        menu_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let midi: Option<(Uuid, NaiveDate)> = sqlx::query(
            "SELECT m.activite_id, m.jour FROM ent_repas_menu m
               JOIN ent_repas_activite a ON a.etablissement_id = m.etablissement_id AND a.id = m.activite_id
              WHERE m.etablissement_id = $1 AND m.id = $2 AND a.kind = 'midi'",
        )
        .bind(etablissement_id)
        .bind(menu_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .map(|r| (r.get("activite_id"), r.get("jour")));
        drop(tx);
        let Some((activite_id, jour)) = midi else {
            return Ok(());
        };
        let Some(menu) = self
            .menu_publie_lire(etablissement_id, activite_id, jour)
            .await?
        else {
            return Ok(());
        };
        let du_jour = menu_du_jour(&menu.lignes);
        self.upsert_menu_cantine_for_actor(
            role,
            UpsertMenuCantine {
                etablissement_id,
                jour,
                entree: du_jour.0,
                plat: du_jour.1,
                dessert: du_jour.2,
                notes: du_jour.3,
                publie: true,
                actor_user_id,
            },
        )
        .await?;
        Ok(())
    }
}

/// Entrée, plat (avec accompagnements), dessert (avec laitages) et allergènes du menu du jour.
pub(crate) fn menu_du_jour(lignes: &[LigneMenuVue]) -> (String, String, String, String) {
    let noms = |categories: &[&str]| {
        lignes
            .iter()
            .filter(|l| categories.contains(&l.categorie))
            .map(|l| l.plat.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut allergenes: Vec<&str> = lignes
        .iter()
        .flat_map(|l| l.allergenes.iter().map(|(code, _)| *code))
        .collect();
    allergenes.sort_unstable();
    allergenes.dedup();
    let notes = if allergenes.is_empty() {
        String::new()
    } else {
        let libelles: Vec<String> = allergenes.iter().map(|c| c.replace('_', " ")).collect();
        format!("Allergènes présents ou en traces : {}", libelles.join(", "))
    };
    let mut plat = noms(&["plat", "accompagnement", "autre"]);
    // Le menu du jour exige un plat : un menu sans plat principal reprend tout ce qu'il sert.
    if plat.is_empty() {
        plat = noms(&["entree", "laitage", "dessert"]);
    }
    (
        borne(noms(&["entree"]), 500),
        borne(plat, 500),
        borne(noms(&["laitage", "dessert"]), 500),
        borne(notes, 1000),
    )
}

/// Coupe un texte à `max` octets sans casser un caractère (bornes du menu du jour).
fn borne(mut s: String, max: usize) -> String {
    if s.len() > max {
        let mut fin = max - '…'.len_utf8();
        while !s.is_char_boundary(fin) {
            fin -= 1;
        }
        s.truncate(fin);
        s.push('…');
    }
    s
}

/// Allergènes présents ou en traces des plats d'une version de menu (pour voir si une modification les change).
async fn allergenes_tx(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    version: Uuid,
) -> Result<Vec<(String, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT a.allergene_code, a.presence FROM ent_repas_menu_ligne l
           JOIN ent_repas_plat_allergene a ON a.etablissement_id = l.etablissement_id AND a.plat_id = l.plat_id
          WHERE l.etablissement_id = $1 AND l.menu_version_id = $2 AND a.presence IN ('present', 'traces')
          ORDER BY 1, 2",
    )
    .bind(etab)
    .bind(version)
    .fetch_all(conn)
    .await
    .map_err(db)
}
