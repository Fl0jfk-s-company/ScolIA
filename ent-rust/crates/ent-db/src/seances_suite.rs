//! Socle 46, DEM5 : ce qui entoure les séances : délégations du CA à la commission permanente (IVD-286, R-IVD40), réunion
//! d'agenda d'une séance (IVD-178) et tableau des instances avec le compte des réunions du CA (IVD-254, 255).

use chrono::{Duration, NaiveDate, NaiveTime};
use ent_auth::Action;
use ent_types::agenda::NouvelEvenement;
use ent_types::agenda_reunion::NouvelleReunion;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::refus;
use crate::seances_instances::comptes_des_membres;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Objets que le CA d'un établissement public peut déléguer à sa commission permanente.
/// Source : code de l'éducation, article R421-22 (version en vigueur au 27/02/2026, Légifrance, section
/// LEGISCTA000018377410) : seules les attributions des 6°, 7°, 8°, 9°, 10° et 12° de l'article R421-20 se délèguent.
/// Restent au conseil les 1° à 5° (autonomie pédagogique et organisation, projet d'établissement, rapport annuel,
/// budget, compte financier et tarifs, règlement intérieur), le 11° (son propre règlement) et l'article R421-21.
/// D'où : ni budget, ni décision modificative, ni compte financier, ni tarifs et barèmes, ni structures.
pub const OBJETS_DELEGABLES: [&str; 5] = ["sortie", "convention", "contrat", "projet_cvl", "libre"];

/// Un conseil d'administration se réunit au moins trois fois dans l'année (R421-25).
const REUNIONS_CA_MINIMUM: i64 = 3;

#[derive(Debug, Clone, Serialize)]
pub struct Delegations {
    /// Vrai quand l'établissement a éteint le contrôle (privé sous contrat).
    pub libres: bool,
    pub objets: Vec<String>,
    pub votee_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneTableauInstance {
    pub instance_id: Uuid,
    pub libelle: String,
    pub sieges_vacants: u32,
    pub pv_a_approuver: i64,
    pub actes_non_executoires: i64,
    pub reunions_tenues: i64,
    pub reunions_minimum: Option<i64>,
}

async fn code_instance(conn: &mut PgConnection, etab: Uuid, instance: Uuid) -> Result<(Option<String>, Uuid), EntDbError> {
    sqlx::query_as(
        "SELECT t.code, i.annee_id FROM ent_instance i LEFT JOIN ref_instance_type t ON t.id = i.type_id WHERE i.etablissement_id = $1 AND i.id = $2",
    )
    .bind(etab)
    .bind(instance)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(|| refus(RefusMetier::Invalide, "instance inconnue"))
}

/// Refuse un vote de la commission permanente sur un objet que le CA de la même année n'a pas délégué.
pub(crate) async fn exiger_delegation(conn: &mut PgConnection, etab: Uuid, instance: Uuid, objet: &str) -> Result<(), EntDbError> {
    let (code, annee) = code_instance(&mut *conn, etab, instance).await?;
    if code.as_deref() != Some("commission_permanente") {
        return Ok(());
    }
    let (libres,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_instance i JOIN ref_instance_type t ON t.id = i.type_id
           WHERE i.etablissement_id = $1 AND t.code = 'ca' AND i.annee_id = $2 AND i.delegations_libres)",
    )
    .bind(etab)
    .bind(annee)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if libres {
        return Ok(());
    }
    let (ok,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_instance_delegation d
            JOIN ent_instance i ON i.etablissement_id = d.etablissement_id AND i.id = d.instance_id
            JOIN ref_instance_type t ON t.id = i.type_id
           WHERE d.etablissement_id = $1 AND t.code = 'ca' AND i.annee_id = $2 AND d.objet_type = $3)",
    )
    .bind(etab)
    .bind(annee)
    .bind(objet)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(refus(RefusMetier::Conflit, "le conseil d'administration n'a pas délégué cet objet à la commission permanente"))
    }
}

impl PgEnt {
    pub async fn instance_delegations_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, instance_id: Uuid) -> Result<Delegations, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(String, NaiveDate)> =
            sqlx::query_as("SELECT objet_type, votee_le FROM ent_instance_delegation WHERE etablissement_id = $1 AND instance_id = $2 ORDER BY objet_type")
                .bind(etab)
                .bind(instance_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let libres: Option<(bool,)> = sqlx::query_as("SELECT delegations_libres FROM ent_instance WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(instance_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        Ok(Delegations { libres: libres.is_some_and(|l| l.0), votee_le: lignes.first().map(|l| l.1), objets: lignes.into_iter().map(|l| l.0).collect() })
    }

    /// Remplace la liste des objets délégués, telle que le CA l'a votée (liste vide : plus aucune délégation).
    pub async fn instance_delegations_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        instance_id: Uuid,
        objets: &[String],
        votee_le: NaiveDate,
        libres: bool,
    ) -> Result<(), EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer).await?;
        if objets.iter().any(|o| !OBJETS_DELEGABLES.contains(&o.as_str())) {
            return Err(refus(RefusMetier::Invalide, "cet objet ne se délègue pas à la commission permanente"));
        }
        if votee_le > domain_eleve::horloge::jour_paris() {
            return Err(refus(RefusMetier::Invalide, "la date du vote ne peut pas être à venir"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if code_instance(&mut tx, etab, instance_id).await?.0.as_deref() != Some("ca") {
            return Err(refus(RefusMetier::Invalide, "seul un conseil d'administration délègue"));
        }
        sqlx::query("UPDATE ent_instance SET delegations_libres = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(instance_id)
            .bind(libres)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("DELETE FROM ent_instance_delegation WHERE etablissement_id = $1 AND instance_id = $2")
            .bind(etab)
            .bind(instance_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for objet in objets {
            sqlx::query(
                "INSERT INTO ent_instance_delegation (id, etablissement_id, instance_id, objet_type, votee_le, saisi_par)
                 VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (etablissement_id, instance_id, objet_type) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(instance_id)
            .bind(objet)
            .bind(votee_le)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }

    /// Ouvre dans l'agenda la réunion d'une séance, avec les membres du personnel comme invités. Les autres membres
    /// reçoivent la convocation de l'instance.
    pub async fn seance_agenda_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, seance_id: Uuid) -> Result<Uuid, EntDbError> {
        self.sea_exiger(etab, acteur, role, Action::InstancesGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = crate::seances_instances::exiger_etat(&mut tx, etab, seance_id, &["preparation", "convoquee"], "la séance a déjà eu lieu").await?;
        let (deja, numero, heure, lieu, libelle): (Option<Uuid>, i32, NaiveTime, Option<String>, String) = sqlx::query_as(
            "SELECT s.reunion_id, s.numero::int4, s.heure, s.lieu, i.libelle FROM ent_seance s
               JOIN ent_instance i ON i.etablissement_id = s.etablissement_id AND i.id = s.instance_id
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja.is_some() {
            return Err(refus(RefusMetier::Conflit, "cette séance est déjà à l'agenda"));
        }
        let membres = comptes_des_membres(&mut tx, etab, &s).await?;
        let invites: Vec<Uuid> = sqlx::query_scalar(
            "SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND user_id = ANY($2) AND etat = 'ouvert' AND role NOT IN ('parent', 'eleve')",
        )
        .bind(etab)
        .bind(&membres)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let evenement = NouvelEvenement {
            type_code: "reunion".into(),
            titre: format!("{libelle} : séance n° {numero}"),
            description: None,
            jour: s.date_seance,
            jour_fin: None,
            heure_debut: Some(heure),
            heure_fin: Some(if heure < NaiveTime::from_hms_opt(22, 0, 0).unwrap_or(heure) { heure + Duration::hours(2) } else { heure + Duration::minutes(30) }),
            salle_id: None,
            lieu_texte: lieu,
            confidentialite: None,
            invites,
            coupon: None,
        };
        let reunion = self
            .reunion_creer(etab, acteur, role, NouvelleReunion { evenement: Some(evenement), evenement_id: None, type_reunion: "instance".into(), secretaire_user_id: None })
            .await?
            .id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_seance SET reunion_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(seance_id)
            .bind(reunion)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(reunion)
    }

    /// Une ligne par instance de l'année : ce qui manque ou attend.
    pub async fn instances_tableau_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, annee_id: Uuid) -> Result<Vec<LigneTableauInstance>, EntDbError> {
        let instances = self.instances_liste_for_actor(etab, acteur, role, annee_id).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut out = Vec::with_capacity(instances.len());
        for i in instances {
            let vacants = self.instance_composition_for_actor(etab, acteur, role, i.id, jour).await?.vacants;
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let (pv, actes, tenues): (i64, i64, i64) = sqlx::query_as(
                "SELECT (SELECT count(*) FROM ent_seance WHERE etablissement_id = $1 AND instance_id = $2 AND etat = 'close' AND pv_etat <> 'approuve'),
                        (SELECT count(*) FROM ent_deliberation WHERE etablissement_id = $1 AND instance_id = $2 AND adoptee
                            AND etat IN ('adoptee', 'transmise') AND (executoire_le IS NULL OR executoire_le > $3)),
                        (SELECT count(*) FROM ent_seance WHERE etablissement_id = $1 AND instance_id = $2 AND etat = 'close')",
            )
            .bind(etab)
            .bind(i.id)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            out.push(LigneTableauInstance {
                instance_id: i.id,
                libelle: i.libelle,
                sieges_vacants: vacants,
                pv_a_approuver: pv,
                actes_non_executoires: actes,
                reunions_tenues: tenues,
                reunions_minimum: (i.type_code.as_deref() == Some("ca")).then_some(REUNIONS_CA_MINIMUM),
            });
        }
        Ok(out)
    }
}
