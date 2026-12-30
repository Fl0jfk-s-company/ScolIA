//! Socle 44, lot RM5 (migration 7482) : clés (organigramme, trousseaux, remises, retours, pertes) et casiers
//! (attribution, libération, états des lieux), conception `44_RESSOURCES_MATERIELLES.md` §14.
//!
//! - Une clé est un bien de catégorie `cle` ; sa remise est un prêt (`ent_materiel_pret`).
//! - Droits : gérer = `agenda.lieux.gerer` ; casiers aussi à la vie scolaire (réglage) ; « mes clés, mon casier » : la
//!   personne elle-même, sans droit particulier. Passe général : direction (réglage).
//! - Aucun code de casier stocké (R-RM23) ; aucun montant ; aucune facturation.

use chrono::NaiveDate;
use ent_auth::{Action, Portee, Role};
use ent_types::materiel_cles::*;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{interdit, texte, texte_opt, tx};

const TYPES_CLE: [&str; 4] = ["passe_general", "passe_partiel", "salle", "autre"];
const CONSTATS: [&str; 3] = ["bon", "abime", "degrade"];
const PROTEGE: &str = "Identité protégée";

fn refus(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

fn direction(a: &Acteur<'_>) -> bool {
    matches!(Role::parse(a.role), Some(Role::Direction | Role::Admin))
}

async fn reglage(c: &mut PgConnection, etab: Uuid) -> Result<ReglageClesDto, EntDbError> {
    let r: Option<(bool, bool, bool, i16)> = sqlx::query_as(
        "SELECT passe_general_direction, casiers_un_par_personne, casiers_vie_scolaire, retour_mois
           FROM ent_materiel_cles_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(c)
    .await
    .map_err(db)?;
    Ok(r.map_or_else(ReglageClesDto::default, |r| ReglageClesDto {
        passe_general_direction: r.0,
        casiers_un_par_personne: r.1,
        casiers_vie_scolaire: r.2,
        retour_mois: r.3,
    }))
}

async fn jour(c: &mut PgConnection, etab: Uuid) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(c)
        .await
        .map_err(db)
}

async fn membre(c: &mut PgConnection, etab: Uuid, user: Uuid) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent','eleve')
           AND COALESCE(etat, 'ouvert') = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)))",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(c)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

async fn journal(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    bien: Uuid,
    action: &str,
    detail: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_materiel_journal (id, etablissement_id, bien_id, action, detail, par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(bien)
        .bind(action)
        .bind(detail)
        .bind(a.user_id)
        .execute(c)
        .await
        .map_err(db)?;
    Ok(())
}

#[derive(FromRow)]
struct LigneCle {
    id: Uuid,
    etiquette: String,
    libelle: String,
    type_cle: String,
    etat: String,
    serrures: Vec<String>,
    trousseau: Option<String>,
    pret_id: Option<Uuid>,
    detenteur: Option<String>,
    detenteur_externe: Option<String>,
    retour_prevu: Option<NaiveDate>,
    recue: bool,
    en_retard: bool,
}

#[derive(FromRow)]
struct LigneCasier {
    id: Uuid,
    numero: String,
    lieu_libelle: Option<String>,
    public: String,
    fermeture: String,
    etat: String,
    code_a_changer: bool,
    version: i32,
    attribution_id: Option<Uuid>,
    eleve_id: Option<Uuid>,
    occupant: Option<String>,
    occupant_parti: bool,
    du: Option<NaiveDate>,
}

impl PgEnt {
    /// Gestion des casiers : gestionnaire du matériel, ou vie scolaire si le réglage le permet.
    async fn casiers_droit(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        let droits = self
            .droits_effectifs(a.etablissement_id, a.user_id, a.role)
            .await?;
        if droits
            .iter()
            .any(|d| d.action == Action::AgendaLieuxGerer && d.portee == Portee::Etablissement)
        {
            return Ok(());
        }
        let mut t = tx(self, a).await?;
        if Role::parse(a.role) == Some(Role::Cpe)
            && reglage(&mut t, a.etablissement_id)
                .await?
                .casiers_vie_scolaire
        {
            return Ok(());
        }
        Err(interdit())
    }

    // ---------- Clés ----------

    /// Organigramme, clés et détenteurs, trousseaux, pertes, réglages (gestionnaire).
    pub async fn cles_tableau(&self, a: &Acteur<'_>) -> Result<TableauClesDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        crate::materiel_pilotage::materiel_pilotage_tracer(&mut t, a, "cles_tableau", None, None)
            .await?;
        let cles = sqlx::query_as::<_, LigneCle>(
            "SELECT b.id, b.etiquette, b.libelle, k.type_cle, b.etat,
                    ARRAY(SELECT s.code FROM ent_materiel_cles_ouvre o JOIN ent_materiel_cles_serrure s
                            ON s.etablissement_id = o.etablissement_id AND s.id = o.serrure_id
                           WHERE o.etablissement_id = k.etablissement_id AND o.bien_id = k.bien_id ORDER BY s.code) AS serrures,
                    (SELECT tr.code FROM ent_materiel_cles_trousseau_cle tc JOIN ent_materiel_cles_trousseau tr
                        ON tr.etablissement_id = tc.etablissement_id AND tr.id = tc.trousseau_id
                      WHERE tc.etablissement_id = k.etablissement_id AND tc.bien_id = k.bien_id) AS trousseau,
                    p.id AS pret_id, u.display_name AS detenteur, r.detenteur_externe, p.retour_prevu,
                    COALESCE(r.recue_le IS NOT NULL OR r.signee_papier, false) AS recue,
                    COALESCE(p.retour_prevu < ent_aujourdhui_etab($1), false) AS en_retard
               FROM ent_materiel_cles_cle k
               JOIN ent_materiel_bien b ON b.etablissement_id = k.etablissement_id AND b.id = k.bien_id
               LEFT JOIN ent_materiel_pret p ON p.etablissement_id = k.etablissement_id AND p.bien_id = k.bien_id AND p.retour_le IS NULL
               LEFT JOIN ent_user u ON u.id = p.user_id
               LEFT JOIN ent_materiel_cles_remise r ON r.etablissement_id = k.etablissement_id AND r.pret_id = p.id
              WHERE k.etablissement_id = $1 ORDER BY b.etiquette LIMIT 2000",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?
        .into_iter()
        .map(|l| CleDto {
            id: l.id,
            etiquette: l.etiquette,
            libelle: l.libelle,
            type_cle: l.type_cle,
            etat: l.etat,
            serrures: l.serrures,
            trousseau: l.trousseau,
            pret_id: l.pret_id,
            detenteur: l.detenteur,
            detenteur_externe: l.detenteur_externe,
            retour_prevu: l.retour_prevu,
            recue: l.recue,
            en_retard: l.en_retard,
        })
        .collect();
        let serrures: Vec<(Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, code, libelle, salle_id FROM ent_materiel_cles_serrure WHERE etablissement_id = $1 ORDER BY code",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let trousseaux: Vec<(Uuid, String, String, i64)> = sqlx::query_as(
            "SELECT tr.id, tr.code, tr.libelle, count(tc.bien_id) FROM ent_materiel_cles_trousseau tr
               LEFT JOIN ent_materiel_cles_trousseau_cle tc ON tc.etablissement_id = tr.etablissement_id AND tc.trousseau_id = tr.id
              WHERE tr.etablissement_id = $1 GROUP BY tr.id, tr.code, tr.libelle ORDER BY tr.code",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let pertes: Vec<(Uuid, String, NaiveDate, Option<String>, String)> = sqlx::query_as(
            "SELECT p.id, b.etiquette, ent_aujourdhui_etab($1, p.declaree_le), p.circonstances, p.decision
               FROM ent_materiel_cles_perte p JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id
              WHERE p.etablissement_id = $1 ORDER BY (p.decision = 'a_decider') DESC, p.declaree_le DESC LIMIT 200",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let reglage = reglage(&mut t, a.etablissement_id).await?;
        t.commit().await.map_err(db)?;
        Ok(TableauClesDto {
            cles,
            serrures: serrures
                .into_iter()
                .map(|(id, code, libelle, salle_id)| SerrureDto {
                    id,
                    code,
                    libelle,
                    salle_id,
                })
                .collect(),
            trousseaux: trousseaux
                .into_iter()
                .map(|(id, code, libelle, cles)| TrousseauDto {
                    id,
                    code,
                    libelle,
                    cles,
                })
                .collect(),
            pertes: pertes
                .into_iter()
                .map(
                    |(id, etiquette, declaree_le, circonstances, decision)| PerteCleDto {
                        id,
                        etiquette,
                        declaree_le,
                        circonstances,
                        decision,
                    },
                )
                .collect(),
            reglage,
        })
    }

    /// Réglages (direction).
    pub async fn cles_reglage(
        &self,
        a: &Acteur<'_>,
        s: ReglageClesDto,
    ) -> Result<ReglageClesDto, EntDbError> {
        self.materiel_gerer(a).await?;
        if !direction(a) {
            return Err(interdit());
        }
        if !(1..=12).contains(&s.retour_mois) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_cles_reglage (etablissement_id, passe_general_direction, casiers_un_par_personne, casiers_vie_scolaire, retour_mois, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id) DO UPDATE SET passe_general_direction = $2, casiers_un_par_personne = $3,
                casiers_vie_scolaire = $4, retour_mois = $5, modifie_par = $6, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(s.passe_general_direction)
        .bind(s.casiers_un_par_personne)
        .bind(s.casiers_vie_scolaire)
        .bind(s.retour_mois)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(s)
    }

    /// Ajoute une serrure à l'organigramme.
    pub async fn cles_serrure_creer(
        &self,
        a: &Acteur<'_>,
        s: SerrureSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.materiel_gerer(a).await?;
        let code = texte(&s.code, 40)?;
        let libelle = texte(&s.libelle, 120)?;
        let mut t = tx(self, a).await?;
        if let Some(salle) = s.salle_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_salle WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(a.etablissement_id)
            .bind(salle)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_materiel_cles_serrure (id, etablissement_id, code, libelle, salle_id) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id, code) DO NOTHING",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(&code)
        .bind(&libelle)
        .bind(s.salle_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus("ce code de serrure existe déjà"));
        }
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Enregistre une clé : le bien (catégorie `cle`), son type et les serrures qu'elle ouvre. Une étiquette déjà portée
    /// par un bien de catégorie `cle` sans fiche complète la fiche de ce bien.
    pub async fn cles_creer(&self, a: &Acteur<'_>, s: CleSaisieDto) -> Result<Uuid, EntDbError> {
        self.materiel_gerer(a).await?;
        if !TYPES_CLE.contains(&s.type_cle.as_str()) || s.serrure_ids.len() > 200 {
            return Err(invalide());
        }
        let etiquette = texte(&s.etiquette, 60)?;
        let libelle = texte(&s.libelle, 200)?;
        let mut t = tx(self, a).await?;
        let existant: Option<(Uuid, String)> =
            sqlx::query_as("SELECT id, categorie FROM ent_materiel_bien WHERE etablissement_id = $1 AND etiquette = $2 FOR UPDATE")
                .bind(a.etablissement_id)
                .bind(&etiquette)
                .fetch_optional(&mut *t)
                .await
                .map_err(db)?;
        let id = match existant {
            Some((id, categorie)) if categorie == "cle" => id,
            Some(_) => return Err(refus("cette étiquette désigne un autre bien")),
            None => {
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_materiel_bien (id, etablissement_id, etiquette, categorie, libelle) VALUES ($1,$2,$3,'cle',$4)")
                    .bind(id)
                    .bind(a.etablissement_id)
                    .bind(&etiquette)
                    .bind(&libelle)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                journal(&mut t, a, id, "cree", None).await?;
                id
            }
        };
        // Déclasser un passe général lèverait la réserve à la direction (remise, suite d'une perte).
        if s.type_cle != "passe_general" && !direction(a) {
            let type_actuel: Option<String> = sqlx::query_scalar(
                "SELECT type_cle FROM ent_materiel_cles_cle WHERE etablissement_id = $1 AND bien_id = $2",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            if type_actuel.as_deref() == Some("passe_general")
                && reglage(&mut t, a.etablissement_id)
                    .await?
                    .passe_general_direction
            {
                return Err(interdit());
            }
        }
        sqlx::query(
            "INSERT INTO ent_materiel_cles_cle (etablissement_id, bien_id, type_cle) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id, bien_id) DO UPDATE SET type_cle = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&s.type_cle)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        sqlx::query(
            "DELETE FROM ent_materiel_cles_ouvre WHERE etablissement_id = $1 AND bien_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        for serrure in &s.serrure_ids {
            let n = sqlx::query(
                "INSERT INTO ent_materiel_cles_ouvre (etablissement_id, bien_id, serrure_id)
                 SELECT $1, $2, id FROM ent_materiel_cles_serrure WHERE etablissement_id = $1 AND id = $3
                 ON CONFLICT DO NOTHING",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(serrure)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 && s.serrure_ids.iter().filter(|x| *x == serrure).count() == 1 {
                return Err(introuvable());
            }
        }
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Crée ou recompose un trousseau (identifié par son code).
    pub async fn cles_trousseau(
        &self,
        a: &Acteur<'_>,
        s: TrousseauSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.materiel_gerer(a).await?;
        let code = texte(&s.code, 40)?;
        let libelle = texte(&s.libelle, 120)?;
        if s.cle_ids.len() > 100 {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_materiel_cles_trousseau (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, code) DO UPDATE SET libelle = $4 RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(&code)
        .bind(&libelle)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        sqlx::query("DELETE FROM ent_materiel_cles_trousseau_cle WHERE etablissement_id = $1 AND trousseau_id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        for cle in &s.cle_ids {
            let connue: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_cles_cle WHERE etablissement_id = $1 AND bien_id = $2)")
                .bind(a.etablissement_id)
                .bind(cle)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
            if !connue {
                return Err(introuvable());
            }
            let n = sqlx::query(
                "INSERT INTO ent_materiel_cles_trousseau_cle (etablissement_id, bien_id, trousseau_id) VALUES ($1,$2,$3)
                 ON CONFLICT (etablissement_id, bien_id) DO NOTHING",
            )
            .bind(a.etablissement_id)
            .bind(cle)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(refus("une clé est déjà dans un autre trousseau"));
            }
        }
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Remet des clés (ou un trousseau entier) à un agent : tout ou rien.
    pub async fn cles_remettre(
        &self,
        a: &Acteur<'_>,
        s: RemiseSaisieDto,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.materiel_gerer(a).await?;
        let externe = texte_opt(s.detenteur_externe.as_deref(), 120)?;
        if s.cle_ids.is_empty() == s.trousseau_id.is_none() || s.cle_ids.len() > 100 {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        membre(&mut t, a.etablissement_id, s.user_id).await?;
        let mut ids = match s.trousseau_id {
            Some(tr) => sqlx::query_scalar::<_, Uuid>(
                "SELECT bien_id FROM ent_materiel_cles_trousseau_cle WHERE etablissement_id = $1 AND trousseau_id = $2",
            )
            .bind(a.etablissement_id)
            .bind(tr)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?,
            None => s.cle_ids.clone(),
        };
        // Ordre stable : deux remises simultanées ne se bloquent pas l'une l'autre.
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            return Err(introuvable());
        }
        let r = reglage(&mut t, a.etablissement_id).await?;
        let aujourd_hui = jour(&mut t, a.etablissement_id).await?;
        let retour: NaiveDate = match s.retour_prevu {
            Some(d) => d,
            // Fin du mois réglé, cette année ou la suivante.
            None => sqlx::query_scalar(
                "SELECT min(f)::date FROM (SELECT make_date(extract(year FROM $1::date)::int + n, $2, 1) + interval '1 month - 1 day' AS f
                   FROM generate_series(0, 1) n) x WHERE f >= $1::date",
            )
            .bind(aujourd_hui)
            .bind(i32::from(r.retour_mois))
            .fetch_one(&mut *t)
            .await
            .map_err(db)?,
        };
        if retour < aujourd_hui {
            return Err(invalide());
        }
        let mut prets = Vec::with_capacity(ids.len());
        for bien in ids {
            let (etat, type_cle): (String, String) = sqlx::query_as(
                "SELECT b.etat, k.type_cle FROM ent_materiel_cles_cle k
                   JOIN ent_materiel_bien b ON b.etablissement_id = k.etablissement_id AND b.id = k.bien_id
                  WHERE k.etablissement_id = $1 AND k.bien_id = $2 FOR UPDATE OF b",
            )
            .bind(a.etablissement_id)
            .bind(bien)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
            if type_cle == "passe_general" && r.passe_general_direction && !direction(a) {
                return Err(EntDbError::Refus(
                    RefusMetier::Interdit,
                    "le passe général se remet sur décision de la direction",
                ));
            }
            if etat != "en_service" {
                return Err(refus("une clé n'est pas en service"));
            }
            let id = Uuid::new_v4();
            let n = sqlx::query(
                "INSERT INTO ent_materiel_pret (id, etablissement_id, bien_id, user_id, debut, retour_prevu, cree_par_user_id)
                 VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (etablissement_id, bien_id) WHERE retour_le IS NULL DO NOTHING",
            )
            .bind(id)
            .bind(a.etablissement_id)
            .bind(bien)
            .bind(s.user_id)
            .bind(aujourd_hui)
            .bind(retour)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                return Err(refus("une clé est déjà remise à quelqu'un"));
            }
            sqlx::query("INSERT INTO ent_materiel_cles_remise (pret_id, etablissement_id, detenteur_externe, signee_papier) VALUES ($1,$2,$3,$4)")
                .bind(id)
                .bind(a.etablissement_id)
                .bind(&externe)
                .bind(s.signee_papier)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            journal(&mut t, a, bien, "prete", None).await?;
            prets.push(id);
        }
        t.commit().await.map_err(db)?;
        Ok(prets)
    }

    /// Le détenteur confirme avoir reçu la clé (accusé personnel, pas une signature électronique).
    pub async fn cles_accuser(&self, a: &Acteur<'_>, pret_id: Uuid) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_cles_remise r SET recue_le = COALESCE(recue_le, now())
               FROM ent_materiel_pret p WHERE p.id = r.pret_id AND p.etablissement_id = r.etablissement_id
                AND r.etablissement_id = $1 AND r.pret_id = $2 AND p.user_id = $3 AND p.retour_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(pret_id)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Déclare une clé perdue : le gestionnaire, ou son détenteur. La remise est close, la décision reste à prendre.
    pub async fn cles_perte_declarer(
        &self,
        a: &Acteur<'_>,
        s: PerteSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        let gerer = self.materiel_gerer(a).await.is_ok();
        let circonstances = texte_opt(s.circonstances.as_deref(), 500)?;
        let mut t = tx(self, a).await?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT b.etat FROM ent_materiel_cles_cle k JOIN ent_materiel_bien b ON b.etablissement_id = k.etablissement_id AND b.id = k.bien_id
              WHERE k.etablissement_id = $1 AND k.bien_id = $2 FOR UPDATE OF b",
        )
        .bind(a.etablissement_id)
        .bind(s.cle_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let pret: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, user_id FROM ent_materiel_pret WHERE etablissement_id = $1 AND bien_id = $2 AND retour_le IS NULL FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(s.cle_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let detenteur = pret.is_some_and(|p| p.1 == Some(a.user_id));
        let etat = match etat {
            Some(e) if gerer || detenteur => e,
            _ => return Err(introuvable()),
        };
        if etat == "perdu" || etat == "reforme" {
            return Err(refus("cette clé est déjà déclarée perdue ou réformée"));
        }
        sqlx::query("UPDATE ent_materiel_bien SET etat = 'perdu', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(s.cle_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_materiel_pret SET retour_le = GREATEST(debut, ent_aujourdhui_etab($1)), etat_retour = 'perdu' WHERE etablissement_id = $1 AND bien_id = $2 AND retour_le IS NULL")
            .bind(a.etablissement_id)
            .bind(s.cle_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_materiel_cles_perte (id, etablissement_id, bien_id, pret_id, declaree_par, circonstances) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(s.cle_id)
            .bind(pret.map(|p| p.0))
            .bind(a.user_id)
            .bind(&circonstances)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journal(&mut t, a, s.cle_id, "etat_change", Some("perdu")).await?;
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Suite d'une perte : changer les serrures (ouvre une demande d'intervention urgente) ou sans suite.
    /// Pour un passe général, seule la direction décide (réglage).
    pub async fn cles_perte_decider(
        &self,
        a: &Acteur<'_>,
        perte_id: Uuid,
        decision: &str,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if !matches!(decision, "changer_serrures" | "sans_suite") {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let (bien, actuelle, type_cle, etiquette): (Uuid, String, String, String) = sqlx::query_as(
            "SELECT p.bien_id, p.decision, k.type_cle, b.etiquette FROM ent_materiel_cles_perte p
               JOIN ent_materiel_cles_cle k ON k.etablissement_id = p.etablissement_id AND k.bien_id = p.bien_id
               JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id
              WHERE p.etablissement_id = $1 AND p.id = $2 FOR UPDATE OF p",
        )
        .bind(a.etablissement_id)
        .bind(perte_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if actuelle != "a_decider" {
            return Err(conflit());
        }
        if type_cle == "passe_general"
            && reglage(&mut t, a.etablissement_id)
                .await?
                .passe_general_direction
            && !direction(a)
        {
            return Err(interdit());
        }
        let mut intervention = None;
        if decision == "changer_serrures" {
            let serrures: Vec<String> = sqlx::query_scalar(
                "SELECT s.code FROM ent_materiel_cles_ouvre o JOIN ent_materiel_cles_serrure s
                   ON s.etablissement_id = o.etablissement_id AND s.id = o.serrure_id
                  WHERE o.etablissement_id = $1 AND o.bien_id = $2 ORDER BY s.code",
            )
            .bind(a.etablissement_id)
            .bind(bien)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            let description: String = format!(
                "Clé {etiquette} perdue : changer les serrures {}.",
                serrures.join(", ")
            )
            .chars()
            .take(1000)
            .collect();
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_materiel_intervention (id, etablissement_id, bien_id, demandeur_user_id, nature, urgence, description)
                 VALUES ($1,$2,$3,$4,'securite','haute',$5)",
            )
            .bind(id)
            .bind(a.etablissement_id)
            .bind(bien)
            .bind(a.user_id)
            .bind(&description)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            sqlx::query("INSERT INTO ent_materiel_intervention_suivi (id, etablissement_id, intervention_id, vers_etat, par_user_id) VALUES ($1,$2,$3,'ouverte',$4)")
                .bind(Uuid::new_v4())
                .bind(a.etablissement_id)
                .bind(id)
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            intervention = Some(id);
        }
        sqlx::query("UPDATE ent_materiel_cles_perte SET decision = $3, decide_par = $4, decide_le = now(), intervention_id = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(perte_id)
            .bind(decision)
            .bind(a.user_id)
            .bind(intervention)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    // ---------- Mes clés, mon casier ----------

    /// Ce que l'acteur détient lui-même : clés (agent) et casiers (agent ou élève). Aucun droit de gestion requis.
    pub async fn cles_miennes(&self, a: &Acteur<'_>) -> Result<MesClesDto, EntDbError> {
        let eleve = self.eleve_du_compte(a).await?;
        let agent = Role::parse(a.role)
            .is_some_and(Role::is_staff)
            .then_some(a.user_id);
        let mut t = tx(self, a).await?;
        let cles: Vec<(Uuid, String, String, Vec<String>, Option<String>, NaiveDate, NaiveDate, bool)> = sqlx::query_as(
            "SELECT p.id, b.etiquette, b.libelle,
                    ARRAY(SELECT s.libelle FROM ent_materiel_cles_ouvre o JOIN ent_materiel_cles_serrure s
                            ON s.etablissement_id = o.etablissement_id AND s.id = o.serrure_id
                           WHERE o.etablissement_id = k.etablissement_id AND o.bien_id = k.bien_id ORDER BY s.libelle),
                    r.detenteur_externe, p.debut, p.retour_prevu, COALESCE(r.recue_le IS NOT NULL OR r.signee_papier, false)
               FROM ent_materiel_pret p
               JOIN ent_materiel_cles_cle k ON k.etablissement_id = p.etablissement_id AND k.bien_id = p.bien_id
               JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id
               LEFT JOIN ent_materiel_cles_remise r ON r.etablissement_id = p.etablissement_id AND r.pret_id = p.id
              WHERE p.etablissement_id = $1 AND p.user_id = $2 AND p.retour_le IS NULL ORDER BY b.etiquette",
        )
        .bind(a.etablissement_id)
        .bind(agent)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let casiers: Vec<(String, Option<String>, String, NaiveDate)> = sqlx::query_as(
            "SELECT c.numero, c.lieu_libelle, c.fermeture, x.du FROM ent_materiel_cles_attribution x
               JOIN ent_materiel_cles_casier c ON c.etablissement_id = x.etablissement_id AND c.id = x.casier_id
              WHERE x.etablissement_id = $1 AND x.au IS NULL AND (x.user_id = $2 OR x.eleve_id = $3) ORDER BY c.numero",
        )
        .bind(a.etablissement_id)
        .bind(agent)
        .bind(eleve)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(MesClesDto {
            cles: cles
                .into_iter()
                .map(
                    |(
                        pret_id,
                        etiquette,
                        libelle,
                        ouvre,
                        detenteur_externe,
                        debut,
                        retour_prevu,
                        recue,
                    )| MaCleDto {
                        pret_id,
                        etiquette,
                        libelle,
                        ouvre,
                        detenteur_externe,
                        debut,
                        retour_prevu,
                        recue,
                    },
                )
                .collect(),
            casiers: casiers
                .into_iter()
                .map(|(numero, lieu_libelle, fermeture, du)| MonCasierDto {
                    numero,
                    lieu_libelle,
                    fermeture,
                    du,
                })
                .collect(),
        })
    }

    // ---------- Casiers ----------

    /// Casiers et occupants, classes pour les campagnes. Les élèves protégés ne sont pas nommés.
    pub async fn casiers_tableau(&self, a: &Acteur<'_>) -> Result<TableauCasiersDto, EntDbError> {
        self.casiers_droit(a).await?;
        let mut t = tx(self, a).await?;
        crate::materiel_pilotage::materiel_pilotage_tracer(&mut t, a, "casiers", None, None)
            .await?;
        let lignes = sqlx::query_as::<_, LigneCasier>(
            "SELECT c.id, c.numero, c.lieu_libelle, c.public, c.fermeture, c.etat, c.code_a_changer, c.version,
                    x.id AS attribution_id, x.eleve_id,
                    COALESCE(e.nom || ' ' || COALESCE(e.prenom, ''), u.display_name) AS occupant,
                    COALESCE(e.status <> 'actif', false) AS occupant_parti, x.du
               FROM ent_materiel_cles_casier c
               LEFT JOIN ent_materiel_cles_attribution x ON x.etablissement_id = c.etablissement_id AND x.casier_id = c.id AND x.au IS NULL
               LEFT JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
               LEFT JOIN ent_user u ON u.id = x.user_id
              WHERE c.etablissement_id = $1 ORDER BY length(c.numero), c.numero LIMIT 3000",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let eleves: Vec<Uuid> = lignes.iter().filter_map(|l| l.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut t, a.etablissement_id, a.user_id, a.role, &eleves)
            .await?;
        let classes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT c.id, c.libelle FROM ent_classe c WHERE c.etablissement_id = $1 AND EXISTS (
               SELECT 1 FROM ent_affectation af WHERE af.etablissement_id = c.etablissement_id AND af.classe_id = c.id
                  AND af.date_debut <= ent_aujourdhui_etab($1) AND (af.date_fin IS NULL OR af.date_fin >= ent_aujourdhui_etab($1)))
              ORDER BY c.libelle",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(TableauCasiersDto {
            casiers: lignes
                .into_iter()
                .map(|l| CasierDto {
                    id: l.id,
                    numero: l.numero,
                    lieu_libelle: l.lieu_libelle,
                    public: l.public,
                    fermeture: l.fermeture,
                    etat: l.etat,
                    code_a_changer: l.code_a_changer,
                    version: l.version,
                    attribution_id: l.attribution_id,
                    occupant: if l.eleve_id.is_some_and(|e| caches.contains(&e)) {
                        Some(PROTEGE.to_string())
                    } else {
                        l.occupant
                    },
                    occupant_parti: l.occupant_parti,
                    du: l.du,
                })
                .collect(),
            classes: classes
                .into_iter()
                .map(|(id, libelle)| ClasseCasierDto { id, libelle })
                .collect(),
        })
    }

    /// Cherche l'occupant d'un casier par son nom (2 lettres au moins, 20 résultats au plus) : élève ou agent.
    pub async fn casiers_personnes(
        &self,
        a: &Acteur<'_>,
        public: &str,
        q: &str,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        self.casiers_droit(a).await?;
        let q = q.trim();
        if q.chars().count() < 2
            || q.chars().count() > 60
            || !matches!(public, "eleve" | "personnel")
        {
            return Err(invalide());
        }
        let motif = format!(
            "%{}%",
            q.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut t = tx(self, a).await?;
        let sql = if public == "eleve" {
            "SELECT e.id, e.nom || ' ' || COALESCE(e.prenom, '') FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.status = 'actif'
                AND (e.nom || ' ' || COALESCE(e.prenom, '')) ILIKE $2 ORDER BY 2 LIMIT 60"
        } else {
            "SELECT u.id, u.display_name FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent','eleve') AND u.display_name ILIKE $2 ORDER BY 2 LIMIT 20"
        };
        let mut l: Vec<(Uuid, String)> = sqlx::query_as(sql)
            .bind(a.etablissement_id)
            .bind(&motif)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        if public == "eleve" {
            let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
            let caches = self
                .eleves_caches_au_tiers_conn(&mut t, a.etablissement_id, a.user_id, a.role, &ids)
                .await?;
            l.retain(|x| !caches.contains(&x.0));
            l.truncate(20);
        }
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Crée une série de casiers ; les numéros existants sont laissés tels quels. Rend le nombre créé.
    pub async fn casiers_creer(
        &self,
        a: &Acteur<'_>,
        s: CasiersSaisieDto,
    ) -> Result<LotCasiersDto, EntDbError> {
        self.casiers_droit(a).await?;
        let prefixe = texte_opt(Some(&s.prefixe), 10)?.unwrap_or_default();
        let lieu = texte_opt(s.lieu_libelle.as_deref(), 120)?;
        if s.a < s.de
            || s.a - s.de >= 500
            || s.a > 999_999
            || !matches!(s.public.as_str(), "eleve" | "personnel")
            || !matches!(s.fermeture.as_str(), "cle" | "code" | "cadenas")
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let mut faits = 0;
        for n in s.de..=s.a {
            faits += sqlx::query(
                "INSERT INTO ent_materiel_cles_casier (id, etablissement_id, numero, lieu_libelle, public, fermeture)
                 VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (etablissement_id, numero) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(format!("{prefixe}{n}"))
            .bind(&lieu)
            .bind(&s.public)
            .bind(&s.fermeture)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected() as i64;
        }
        t.commit().await.map_err(db)?;
        Ok(LotCasiersDto { faits, restants: 0 })
    }

    /// Met hors service ou remet en service ; confirme le changement de code.
    pub async fn casiers_etat(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: CasierEtatDto,
    ) -> Result<(), EntDbError> {
        self.casiers_droit(a).await?;
        if !matches!(s.etat.as_str(), "actif" | "hors_service") {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_cles_casier c SET etat = $3, code_a_changer = code_a_changer AND NOT $4, version = version + 1
              WHERE etablissement_id = $1 AND id = $2 AND version = $5",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&s.etat)
        .bind(s.code_change)
        .bind(s.version)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Attribue un casier libre, en service et au bon public, avec l'état des lieux d'entrée (facultatif).
    pub async fn casiers_attribuer(
        &self,
        a: &Acteur<'_>,
        casier_id: Uuid,
        s: AttributionSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.casiers_droit(a).await?;
        let observation = texte_opt(s.observation.as_deref(), 500)?;
        if s.eleve_id.is_some() == s.user_id.is_some()
            || s.constat.as_deref().is_some_and(|c| !CONSTATS.contains(&c))
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        verrou(&mut t, a.etablissement_id).await?;
        let (public, etat, code_a_changer): (String, String, bool) = sqlx::query_as(
            "SELECT public, etat, code_a_changer FROM ent_materiel_cles_casier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(casier_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "actif" {
            return Err(refus("ce casier est hors service"));
        }
        if code_a_changer {
            return Err(refus("changez d'abord le code de ce casier"));
        }
        if (public == "eleve") != s.eleve_id.is_some() {
            return Err(refus("ce casier n'est pas destiné à ce public"));
        }
        if let Some(e) = s.eleve_id {
            let actif: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 AND status = 'actif')")
                .bind(a.etablissement_id)
                .bind(e)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
            if !actif {
                return Err(introuvable());
            }
            self.exiger_eleve_visible_conn(&mut t, a.etablissement_id, a.user_id, a.role, e)
                .await?;
        }
        if let Some(u) = s.user_id {
            membre(&mut t, a.etablissement_id, u).await?;
        }
        if reglage(&mut t, a.etablissement_id)
            .await?
            .casiers_un_par_personne
        {
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_materiel_cles_attribution WHERE etablissement_id = $1 AND au IS NULL AND (eleve_id = $2 OR user_id = $3))",
            )
            .bind(a.etablissement_id)
            .bind(s.eleve_id)
            .bind(s.user_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if deja {
                return Err(refus("cette personne a déjà un casier"));
            }
        }
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_materiel_cles_attribution (id, etablissement_id, casier_id, eleve_id, user_id, du, constat_entree, observation_entree, attribue_par)
             VALUES ($1,$2,$3,$4,$5,ent_aujourdhui_etab($2),$6,$7,$8) ON CONFLICT (etablissement_id, casier_id) WHERE au IS NULL DO NOTHING",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(casier_id)
        .bind(s.eleve_id)
        .bind(s.user_id)
        .bind(s.constat.as_deref())
        .bind(&observation)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus("ce casier est déjà occupé"));
        }
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Libère un casier avec l'état des lieux de sortie. Un casier à code est à recoder avant réattribution.
    pub async fn casiers_liberer(
        &self,
        a: &Acteur<'_>,
        attribution_id: Uuid,
        s: LiberationSaisieDto,
    ) -> Result<(), EntDbError> {
        self.casiers_droit(a).await?;
        let observation = texte_opt(s.observation.as_deref(), 500)?;
        if !CONSTATS.contains(&s.constat.as_str()) || (s.constat != "bon" && observation.is_none())
        {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let casier: Uuid = sqlx::query_scalar(
            "UPDATE ent_materiel_cles_attribution SET au = GREATEST(du, ent_aujourdhui_etab($1)), constat_sortie = $3,
                    observation_sortie = $4, libere_par = $5
              WHERE etablissement_id = $1 AND id = $2 AND au IS NULL RETURNING casier_id",
        )
        .bind(a.etablissement_id)
        .bind(attribution_id)
        .bind(&s.constat)
        .bind(&observation)
        .bind(a.user_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        sqlx::query("UPDATE ent_materiel_cles_casier SET code_a_changer = (fermeture = 'code'), version = version + 1 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(casier)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Campagne de rentrée : les élèves de la classe sans casier reçoivent, dans l'ordre alphabétique, les casiers
    /// d'élèves libres. Les élèves protégés pour cet acteur sont laissés de côté (attribution à l'unité).
    pub async fn casiers_attribuer_classe(
        &self,
        a: &Acteur<'_>,
        classe_id: Uuid,
    ) -> Result<LotCasiersDto, EntDbError> {
        self.casiers_droit(a).await?;
        let mut t = tx(self, a).await?;
        let classe_ici: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(a.etablissement_id)
        .bind(classe_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if !classe_ici {
            return Err(crate::sante_s1::introuvable());
        }
        verrou(&mut t, a.etablissement_id).await?;
        let mut eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e.id FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.status = 'actif'
                AND EXISTS (SELECT 1 FROM ent_affectation af WHERE af.etablissement_id = e.etablissement_id AND af.eleve_id = e.id
                             AND af.classe_id = $2 AND af.date_debut <= ent_aujourdhui_etab($1)
                             AND (af.date_fin IS NULL OR af.date_fin >= ent_aujourdhui_etab($1)))
                AND NOT EXISTS (SELECT 1 FROM ent_materiel_cles_attribution x WHERE x.etablissement_id = e.etablissement_id AND x.eleve_id = e.id AND x.au IS NULL)
              ORDER BY e.nom, e.prenom",
        )
        .bind(a.etablissement_id)
        .bind(classe_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let caches = self
            .eleves_caches_au_tiers_conn(&mut t, a.etablissement_id, a.user_id, a.role, &eleves)
            .await?;
        eleves.retain(|e| !caches.contains(e));
        let libres: Vec<Uuid> = sqlx::query_scalar(
            "SELECT c.id FROM ent_materiel_cles_casier c WHERE c.etablissement_id = $1 AND c.public = 'eleve' AND c.etat = 'actif' AND NOT c.code_a_changer
                AND NOT EXISTS (SELECT 1 FROM ent_materiel_cles_attribution x WHERE x.etablissement_id = c.etablissement_id AND x.casier_id = c.id AND x.au IS NULL)
              ORDER BY length(c.numero), c.numero FOR UPDATE OF c",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        for (eleve, casier) in eleves.iter().zip(&libres) {
            sqlx::query(
                "INSERT INTO ent_materiel_cles_attribution (id, etablissement_id, casier_id, eleve_id, du, attribue_par)
                 VALUES ($1,$2,$3,$4,ent_aujourdhui_etab($2),$5)",
            )
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(casier)
            .bind(eleve)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        }
        t.commit().await.map_err(db)?;
        let faits = eleves.len().min(libres.len());
        Ok(LotCasiersDto {
            faits: faits as i64,
            restants: (eleves.len() - faits) as i64,
        })
    }
}

/// Une attribution à la fois par établissement : « un casier par personne » reste vrai en concurrence.
async fn verrou(c: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 7482))")
        .bind(etab.to_string())
        .execute(c)
        .await
        .map_err(db)?;
    Ok(())
}
