//! Socle 13, lot D13 : **sanction enregistrée** (`13_DISCIPLINE.md` §26 n° 2, DIS-274 ; migration 2273). Une
//! sanction prononcée hors ScolIA (historique Charlemagne, année de doublon) est saisie par la direction avec sa
//! catégorie, sa date, son autorité et sa durée ; une procédure d'instance `hors_scolia` la porte ; la date
//! d'effacement est calculée (R511-13 IV) ; **aucun courrier**. Règles pures : `ent_discipline::reprise`.
//!
//! La reprise des anciennes tables (P0, S2-4) est retirée avec elles (lot D14, migration 2279) : il n'y avait pas de
//! production, donc rien à reprendre. Tout accès passe par `TenantTx` ; journal du socle et événements dans la
//! transaction du fait.

use crate::discipline_d0::exiger_profil_direction;
use crate::discipline_d1::{annee_scolaire, journaliser, prochain_numero, publier};
use crate::discipline_d3::profil;
use crate::discipline_d5::{aujourdhui, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use chrono::NaiveDate;
use ent_auth::{Action, Role};
use ent_discipline::evenements as ev;
use ent_discipline::procedures as rp;
use ent_discipline::regles::Refus;
use ent_discipline::reprise::{self as rr, SanctionExterne};
use ent_discipline::{AutoriteExterne, CategorieSanction, Origine, ServiceAnnexe, Sursis};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

/// Les refus propres au lot D13 ; les autres suivent le classement de D5.
fn refus13(r: Refus) -> EntDbError {
    match r {
        Refus::SanctionDejaEffacee => EntDbError::Refus(RefusMetier::Conflit, r.message()),
        _ => refus(r),
    }
}

fn staff(role: &str) -> bool {
    Role::parse(role).is_some_and(|r| r.is_staff())
}

/// Enregistrer une sanction prononcée hors ScolIA (DIS-274).
#[derive(Debug, Clone)]
pub struct EnregistrerSanction {
    pub eleve_id: Uuid,
    pub categorie: CategorieSanction,
    pub autorite: AutoriteExterne,
    pub decision_le: NaiveDate,
    pub service: Option<ServiceAnnexe>,
    pub duree_jours: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub heures: Option<i16>,
    pub sursis: Sursis,
    pub sursis_jours: Option<i16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SanctionEnregistree {
    pub sanction_id: Uuid,
    pub numero: String,
    pub procedure_id: Uuid,
    pub efface_prevu_le: Option<NaiveDate>,
}

/// Insère la procédure `hors_scolia` et sa sanction ; aucune pièce, aucun destinataire, aucun courrier.
async fn inserer_sanction(tx: &mut TenantTx<'_>, etab: Uuid, acteur: Uuid, s: &EnregistrerSanction,
                          efface_prevu_le: Option<NaiveDate>)
    -> Result<SanctionEnregistree, EntDbError> {
    let (cadre, delai, jours_mode) = profil(tx, etab).await?;
    let annee = annee_scolaire(s.decision_le);
    let num_proc = prochain_numero(tx, etab, annee, "PROC").await?;
    let procedure_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_dis_procedure (id, etablissement_id, numero, eleve_id, cadre, instance, etat, faits_reproches,
                                        delai_defense_jours, jours_mode, engagee_par)
         VALUES ($1, $2, $3, $4, $5, 'hors_scolia', 'notifiee', $6, $7, $8, $9)",
    )
    .bind(procedure_id)
    .bind(etab)
    .bind(&num_proc)
    .bind(s.eleve_id)
    .bind(&cadre)
    .bind(rr::FAITS_HORS_SCOLIA)
    .bind(delai)
    .bind(&jours_mode)
    .bind(acteur)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    let revocable = if s.sursis == Sursis::Aucun {
        None
    } else {
        Some(rp::revocable_jusqu_au(None, s.decision_le, efface_prevu_le).map_err(refus13)?)
    };
    let fin = match (s.debut, s.duree_jours) {
        (Some(d), Some(n)) => Some(rp::fin_exclusion(d, n, crate::discipline_d2::est_ouvre)),
        _ => None,
    };
    let etat = "notifiee";
    let numero = prochain_numero(tx, etab, annee, "SAN").await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_dis_sanction (id, etablissement_id, numero, eleve_id, procedure_id, categorie, service,
                                       duree_jours, debut, fin, heures_responsabilisation, sursis, sursis_jours,
                                       revocable_jusqu_au, prononcee_par_instance, autorite_externe, prononcee_par,
                                       prononcee_le, decision_le, notifiee_le, etat, efface_regle, efface_prevu_le)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, 'hors_scolia', $15, $16,
                 now(), $17, now(), $18, $19, $20)",
    )
    .bind(id)
    .bind(etab)
    .bind(&numero)
    .bind(s.eleve_id)
    .bind(procedure_id)
    .bind(s.categorie.code())
    .bind(s.service.map(|x| x.code()))
    .bind(s.duree_jours)
    .bind(s.debut)
    .bind(fin)
    .bind(s.heures)
    .bind(s.sursis.code())
    .bind(s.sursis_jours)
    .bind(revocable)
    .bind(s.autorite.code())
    .bind(acteur)
    .bind(s.decision_le)
    .bind(etat)
    .bind(if efface_prevu_le.is_some() { "date" } else { "fin_scolarite" })
    .bind(efface_prevu_le)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    journaliser(&mut *tx, etab, "sanction", id, "sanction_enregistree", Some(acteur), Origine::Ecran,
                Some(s.autorite.code())).await?;
    // Aucun courrier : l'événement ne part pas aux familles (la décision a été notifiée hors ScolIA).
    publier(tx, etab, ev::SANCTION_ENREGISTREE, id, Some(s.eleve_id),
            json!({ "sanction_id": id, "procedure_id": procedure_id, "categorie": s.categorie.code(),
                    "autorite": s.autorite.code(), "decision_le": s.decision_le, "etat": etat, "famille": false }),
            acteur).await?;
    // Une exclusion enregistrée publie ses états attendus (lot D4) comme une exclusion décidée dans ScolIA.
    crate::discipline_d4::reconcilier_tx(tx, etab, s.eleve_id, acteur).await?;
    Ok(SanctionEnregistree { sanction_id: id, numero, procedure_id, efface_prevu_le })
}

impl PgEnt {
    async fn d13_exiger(&self, etab: Uuid, acteur: Uuid, role: &str, action: Action) -> Result<(), EntDbError> {
        if staff(role) && self.a_action_etablissement(etab, acteur, role, action).await? {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    // ── Sanction prononcée hors ScolIA (DIS-274) ───────────────────────────────────────────────────────────

    /// Enregistre une sanction prononcée hors ScolIA : la direction seule (`sanctions.prononcer` et profil
    /// direction) ; contrôles de l'échelle, de la durée, du sursis et de la compétence ; une sanction déjà effaçable
    /// n'est pas enregistrée ; aucun courrier.
    pub async fn discipline_enregistrer_sanction_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str,
                                                           cmd: EnregistrerSanction)
        -> Result<SanctionEnregistree, EntDbError> {
        self.d13_exiger(etab, acteur, role, Action::SanctionsPrononcer).await?;
        exiger_profil_direction(role)?;
        self.exiger_eleve_existe(etab, cmd.eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let r = Self::enregistrer_tx(&mut tx, etab, acteur, &cmd, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    async fn enregistrer_tx(tx: &mut TenantTx<'_>, etab: Uuid, acteur: Uuid, cmd: &EnregistrerSanction,
                            jour: NaiveDate) -> Result<SanctionEnregistree, EntDbError> {
        let efface = rr::controler_externe(&SanctionExterne {
            categorie: cmd.categorie,
            autorite: cmd.autorite,
            decision_le: cmd.decision_le,
            service: cmd.service.is_some(),
            duree_jours: cmd.duree_jours,
            debut: cmd.debut,
            heures: cmd.heures,
            sursis: cmd.sursis,
            sursis_jours: cmd.sursis_jours,
        }, jour).map_err(refus13)?;
        inserer_sanction(tx, etab, acteur, cmd, efface).await
    }
}

impl PgEnt {
    /// DIS-281 : ce qui est à reporter dans Charlemagne pendant l'année de doublon (punitions, sanctions,
    /// effacements de la période), sans aucun texte libre.
    pub async fn discipline_report_csv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<String, EntDbError> {
        self.d13_exiger(etab, acteur, role, Action::SanctionsPrononcer).await?;
        if au < du || (au - du).num_days() > 400 {
            return Err(EntDbError::SaisieInvalide("choisissez une période d'un an au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(NaiveDate, String, String, String, String, String, String, Option<i32>, Uuid, Uuid)> = sqlx::query_as(
            "SELECT x.jour, x.evenement, x.numero, e.nom, e.prenom, coalesce(e.classe, ''), x.nature, x.duree, x.id, x.eleve_id
               FROM (
                 SELECT ent_aujourdhui_etab(p.etablissement_id, p.donnee_le) AS jour, 'punition' AS evenement, p.numero,
                        p.eleve_id, p.nature, p.duree_minutes::int AS duree, p.id
                   FROM ent_dis_punition p
                  WHERE p.etablissement_id = $1 AND p.etat NOT IN ('annulee', 'levee') AND p.purge_le IS NULL
                 UNION ALL
                 SELECT s.decision_le, 'sanction', s.numero, s.eleve_id, s.categorie, s.duree_jours::int, s.id
                   FROM ent_dis_sanction s WHERE s.etablissement_id = $1 AND s.etat <> 'annulee'
                 UNION ALL
                 SELECT ent_aujourdhui_etab(s.etablissement_id, s.efface_le), 'effacement', s.numero, s.eleve_id, s.categorie, NULL, s.id
                   FROM ent_dis_sanction s WHERE s.etablissement_id = $1 AND s.efface_le IS NOT NULL
               ) x
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = x.eleve_id
              WHERE x.jour BETWEEN $2 AND $3
              ORDER BY x.jour, e.nom, e.prenom, x.numero",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Comme l'export des punitions : jamais les lignes de son propre enfant, et chaque ligne sortie est tracée.
        let mut parent: std::collections::HashMap<Uuid, bool> = Default::default();
        for l in &lignes {
            if let std::collections::hash_map::Entry::Vacant(place) = parent.entry(l.9) {
                place.insert(self.est_titulaire_autorise(etab, acteur, l.9).await?);
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cellule = crate::assiduite_as9b::cellule_csv;
        let mut csv = String::from("Date;Événement;Numéro;Nom;Prénom;Classe;Nature;Durée\r\n");
        for (jour, evenement, numero, nom, prenom, classe, nature, duree, id, eleve) in lignes {
            if parent.get(&eleve) == Some(&true) {
                continue;
            }
            let objet = if evenement == "punition" { "punition" } else { "sanction" };
            journaliser(&mut tx, etab, objet, id, "export_nominatif", Some(acteur), Origine::Ecran, None).await?;
            let duree = match (duree, evenement.as_str()) {
                (Some(d), "punition") => format!("{d} min"),
                (Some(d), _) => format!("{d} j"),
                (None, _) => String::new(),
            };
            let cellules = [jour.format("%d/%m/%Y").to_string(), evenement, numero, nom, prenom, classe, nature, duree];
            csv.push_str(&cellules.map(|c| cellule(&c)).join(";"));
            csv.push_str("\r\n");
        }
        tx.commit().await.map_err(db)?;
        Ok(csv)
    }
}
