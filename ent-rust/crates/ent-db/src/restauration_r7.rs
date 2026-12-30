//! Socle 40, lot R7 — commensaux et préférences non médicales.
//!
//! * commensal : convive qui n'est pas élève (personnel, stagiaire, intervenant, invité, élève d'ailleurs) ; ses
//!   repas sont des faits datés (réservé, servi, annulé), jamais des montants ;
//! * un personnel réserve **pour lui-même** quand une formule du service est « ouverte aux commensaux » (S-4001) ;
//! * préférences (§12.3) : catalogue fermé et neutre, déclaré par la famille ou l'élève majeur, jamais présumé, vu
//!   de la seule restauration ; aucune mention religieuse, aucune donnée de santé (R-RS16).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::{limite_reservation, DomainError};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages::champ_csv;
use crate::TenantTx;

pub const PREFERENCES: [&str; 4] = ["vegetarien", "sans_viande", "sans_porc", "sans_poisson"];
pub const QUALITES: [&str; 5] = [
    "personnel",
    "stagiaire",
    "intervenant",
    "invite",
    "eleve_externe",
];
pub const EMPLOYEURS: [&str; 3] = ["salarie_organisme", "agent_public", "autre"];

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("restauration_r7", e))
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreferencesEleve {
    /// Le catalogue est-il activé par l'établissement.
    pub actives: bool,
    pub codes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreferenceEleveLigne {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub codes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PreferencesVue {
    pub actives: bool,
    /// Nombre d'élèves par préférence.
    pub totaux: Vec<(String, i64)>,
    pub eleves: Vec<PreferenceEleveLigne>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommensalSaisie {
    pub nom: String,
    #[serde(default)]
    pub prenom: String,
    pub qualite: String,
    #[serde(default)]
    pub qualite_employeur: Option<String>,
    #[serde(default)]
    pub categorie_tarif: Option<String>,
    #[serde(default)]
    pub service_invitant: Option<String>,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Commensal {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub qualite: String,
    pub qualite_employeur: String,
    pub categorie_tarif: Option<String>,
    pub service_invitant: Option<String>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub actif: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepasCommensal {
    pub id: Uuid,
    pub commensal_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub activite_id: Uuid,
    pub service: String,
    pub jour: NaiveDate,
    pub servi: bool,
}

/// Un service que le personnel peut réserver, pour un jour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MonRepas {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub service: String,
    pub reservation_id: Option<Uuid>,
    pub servi: bool,
    pub peut_reserver: bool,
    pub peut_annuler: bool,
}

/// Un service ouvert aux commensaux.
struct ServiceCommensal {
    id: Uuid,
    libelle: String,
    heure: Option<chrono::NaiveTime>,
    veille: bool,
    jours: domain_eleve::JoursMasque,
}

/// Valide une fiche de commensal (textes courts, catégories fermées).
pub fn controle_commensal(c: &CommensalSaisie) -> Result<(), &'static str> {
    let n = c.nom.trim().chars().count();
    if n == 0 || n > 120 || c.prenom.chars().count() > 120 {
        return Err("nom : 1 à 120 caractères");
    }
    if !QUALITES.contains(&c.qualite.as_str()) {
        return Err("qualité inconnue");
    }
    if c.qualite_employeur
        .as_deref()
        .is_some_and(|q| !EMPLOYEURS.contains(&q))
    {
        return Err("employeur inconnu");
    }
    if c.categorie_tarif
        .as_deref()
        .is_some_and(|t| t.chars().count() > 60)
        || c.service_invitant
            .as_deref()
            .is_some_and(|t| t.chars().count() > 120)
    {
        return Err("texte trop long");
    }
    if c.au.is_some_and(|a| a < c.du) {
        return Err("la fin suit le début");
    }
    if c.qualite == "invite" && c.au.is_none() {
        return Err("un invité a une date de fin");
    }
    Ok(())
}

impl PgEnt {
    async fn repas_preferences_actives(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Option<bool> =
            sqlx::query_scalar("SELECT preferences_actives FROM ent_repas_reglage_preference WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        drop(tx);
        Ok(v.unwrap_or(true))
    }

    /// Active ou coupe le catalogue des préférences (S-4012).
    pub async fn repas_reglage_preferences_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        actives: bool,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_reglage_preference (id, etablissement_id, preferences_actives) VALUES ($1, $2, $3)
             ON CONFLICT (etablissement_id) DO UPDATE SET preferences_actives = $3, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(actives)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les préférences en cours d'un élève (famille, élève majeur, restauration).
    pub async fn repas_preferences_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<PreferencesEleve, EntDbError> {
        self.repas_famille_ou_gestion(etab, acteur, role, eleve)
            .await?;
        let actives = self.repas_preferences_actives(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let codes: Vec<String> = sqlx::query_scalar(
            "SELECT code FROM ent_repas_preference
              WHERE etablissement_id = $1 AND eleve_id = $2 AND au IS NULL ORDER BY code",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        Ok(PreferencesEleve { actives, codes })
    }

    /// La famille (ou l'élève majeur) remplace ses préférences. Le personnel n'en déclare jamais à sa place.
    pub async fn repas_preferences_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        codes: &[String],
    ) -> Result<(), EntDbError> {
        if self
            .repas_famille_ou_gestion(etab, acteur, role, eleve)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if codes.iter().any(|c| !PREFERENCES.contains(&c.as_str())) {
            return Err(invalide("préférence inconnue"));
        }
        if !codes.is_empty() && !self.repas_preferences_actives(etab).await? {
            return Err(invalide("l'établissement ne recueille pas les préférences"));
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actuels: Vec<String> = sqlx::query_scalar(
            "SELECT code FROM ent_repas_preference
              WHERE etablissement_id = $1 AND eleve_id = $2 AND au IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for retire in actuels.iter().filter(|c| !codes.contains(c)) {
            // Un retrait est daté du jour (le retrait le jour de la déclaration garde une période d'un jour).
            sqlx::query(
                "UPDATE ent_repas_preference SET au = $4, modifie_le = now()
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND code = $3 AND au IS NULL",
            )
            .bind(etab)
            .bind(eleve)
            .bind(retire)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for code in PREFERENCES {
            if codes.iter().any(|c| c == code) && !actuels.iter().any(|c| c == code) {
                sqlx::query(
                    "INSERT INTO ent_repas_preference (id, etablissement_id, eleve_id, code, du, declaree_par)
                     VALUES ($1, $2, $3, $4, $5, $6)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(eleve)
                .bind(code)
                .bind(jour)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Vue de la restauration : totaux (pour la commande) et liste nominative.
    pub async fn repas_preferences_vue_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<PreferencesVue, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let actives = self.repas_preferences_actives(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, String, String, Option<String>, String)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.classe, p.code
               FROM ent_repas_preference p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND p.au IS NULL AND (e.date_sortie IS NULL OR e.date_sortie >= $2)
              ORDER BY e.classe, e.nom, e.prenom, e.id, p.code",
        )
        .bind(etab)
        .bind(domain_eleve::horloge::jour_paris())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let totaux = PREFERENCES
            .iter()
            .map(|c| {
                (
                    c.to_string(),
                    rows.iter().filter(|r| r.4 == *c).count() as i64,
                )
            })
            .collect();
        let mut eleves: Vec<PreferenceEleveLigne> = Vec::new();
        for (id, nom, prenom, classe, code) in rows {
            if caches.contains(&id) {
                continue;
            }
            match eleves.last_mut() {
                Some(l) if l.eleve_id == id => l.codes.push(code),
                _ => eleves.push(PreferenceEleveLigne {
                    eleve_id: id,
                    nom,
                    prenom,
                    classe,
                    codes: vec![code],
                }),
            }
        }
        Ok(PreferencesVue {
            actives,
            totaux,
            eleves,
        })
    }

    /// Les commensaux (fiches), actifs d'abord.
    pub async fn repas_commensaux_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<Commensal>, EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_scan_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, nom, prenom, qualite, qualite_employeur, categorie_tarif, service_invitant, du, au, actif
               FROM ent_repas_commensal WHERE etablissement_id = $1 ORDER BY actif DESC, nom, prenom LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        Ok(rows
            .iter()
            .map(|r| Commensal {
                id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                qualite: r.get("qualite"),
                qualite_employeur: r.get("qualite_employeur"),
                categorie_tarif: r.get("categorie_tarif"),
                service_invitant: r.get("service_invitant"),
                du: r.get("du"),
                au: r.get("au"),
                actif: r.get("actif"),
            })
            .collect())
    }

    pub async fn repas_commensal_creer_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        c: CommensalSaisie,
    ) -> Result<Uuid, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        controle_commensal(&c).map_err(invalide)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_commensal
                    (id, etablissement_id, nom, prenom, qualite, qualite_employeur, categorie_tarif, service_invitant, du, au)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(c.nom.trim())
        .bind(c.prenom.trim())
        .bind(&c.qualite)
        .bind(c.qualite_employeur.as_deref().unwrap_or("autre"))
        .bind(c.categorie_tarif.as_deref().map(str::trim).filter(|t| !t.is_empty()))
        .bind(c.service_invitant.as_deref().map(str::trim).filter(|t| !t.is_empty()))
        .bind(c.du)
        .bind(c.au)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Désactive ou réactive une fiche (rien ne se supprime).
    pub async fn repas_commensal_actif_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        id: Uuid,
        actif: bool,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_repas_commensal SET actif = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Les repas des commensaux d'une période (RES-168, RES-216).
    pub async fn repas_commensaux_repas_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<RepasCommensal>, EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_scan_repas(role) {
            // La comptabilité lit les repas des personnels pour la facture ou la retenue.
            self.fin_exiger(etab, acteur, role, Action::FacturationLire)
                .await?;
        }
        if au < du || (au - du).num_days() > 92 {
            return Err(invalide("période invalide (trois mois au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT r.id, r.commensal_id, c.nom, c.prenom, r.activite_id, a.libelle, r.jour,
                    (r.servi_le IS NOT NULL) AS servi
               FROM ent_repas_commensal_repas r
               JOIN ent_repas_commensal c ON c.etablissement_id = r.etablissement_id AND c.id = r.commensal_id
               JOIN ent_repas_activite a ON a.etablissement_id = r.etablissement_id AND a.id = r.activite_id
              WHERE r.etablissement_id = $1 AND r.jour BETWEEN $2 AND $3 AND r.annule_le IS NULL
              ORDER BY r.jour, a.code, c.nom, c.prenom",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        Ok(rows
            .iter()
            .map(|r| RepasCommensal {
                id: r.get("id"),
                commensal_id: r.get("commensal_id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                activite_id: r.get("activite_id"),
                service: r.get("libelle"),
                jour: r.get("jour"),
                servi: r.get("servi"),
            })
            .collect())
    }

    /// État des repas des commensaux d'une période, pour la comptabilité et la paie (avantage en nature).
    pub async fn repas_commensaux_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<String, EntDbError> {
        let repas = self
            .repas_commensaux_repas_for_actor(etab, acteur, role, du, au)
            .await?;
        let fiches = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let l: Vec<(Uuid, String, String, Option<String>, Option<String>)> = sqlx::query_as(
                "SELECT id, qualite, qualite_employeur, categorie_tarif, service_invitant
                   FROM ent_repas_commensal WHERE etablissement_id = $1",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            drop(tx);
            l
        };
        let mut s =
            String::from("jour;service;nom;prenom;qualite;employeur;tarif;invitant;servi\n");
        for r in repas {
            let f = fiches.iter().find(|f| f.0 == r.commensal_id);
            s.push_str(&format!(
                "{};{};{};{};{};{};{};{};{}\n",
                r.jour,
                champ_csv(&r.service),
                champ_csv(&r.nom),
                champ_csv(&r.prenom),
                f.map(|f| f.1.as_str()).unwrap_or(""),
                f.map(|f| f.2.as_str()).unwrap_or(""),
                champ_csv(f.and_then(|f| f.3.as_deref()).unwrap_or("")),
                champ_csv(f.and_then(|f| f.4.as_deref()).unwrap_or("")),
                if r.servi { "oui" } else { "non" },
            ));
        }
        Ok(s)
    }

    /// La restauration inscrit les repas d'un commensal (ticket nominatif, RES-170).
    pub async fn repas_commensal_reserver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        commensal: Uuid,
        activite: Uuid,
        jours: &[NaiveDate],
    ) -> Result<usize, EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_scan_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        if jours.is_empty() || jours.len() > 40 {
            return Err(invalide("choisissez de 1 à 40 jours"));
        }
        let aujourd_hui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fiche: Option<(NaiveDate, Option<NaiveDate>, bool)> = sqlx::query_as(
            "SELECT du, au, actif FROM ent_repas_commensal WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(commensal)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (du, au, actif) = fiche.ok_or_else(introuvable)?;
        let mut n = 0;
        for &jour in jours {
            if !actif || jour < du || au.is_some_and(|f| jour > f) {
                return Err(invalide("cette fiche n'est pas valable ces jours-là"));
            }
            if jour < aujourd_hui - Duration::days(domain_eleve::DELAI_A_POSTERIORI_JOURS) {
                return Err(invalide("saisie trop ancienne"));
            }
            n += Self::poser_repas_commensal(&mut tx, etab, commensal, activite, jour, acteur)
                .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    async fn poser_repas_commensal(
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        commensal: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        acteur: Uuid,
    ) -> Result<usize, EntDbError> {
        let r = sqlx::query(
            "INSERT INTO ent_repas_commensal_repas (id, etablissement_id, commensal_id, activite_id, jour, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, commensal_id, activite_id, jour) WHERE annule_le IS NULL DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(commensal)
        .bind(activite)
        .bind(jour)
        .bind(acteur)
        .execute(&mut **tx)
        .await;
        match r {
            Ok(r) => Ok(r.rows_affected() as usize),
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => Err(introuvable()),
            Err(e) => Err(db(e)),
        }
    }

    /// Marque « servi » ou annule un repas de commensal. Un repas servi ne s'annule pas.
    pub async fn repas_commensal_etat_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        repas: Uuid,
        servir: bool,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_scan_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let sql = if servir {
            "UPDATE ent_repas_commensal_repas SET servi_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND servi_le IS NULL AND annule_le IS NULL
                AND jour <= (now() AT TIME ZONE 'Europe/Paris')::date"
        } else {
            "UPDATE ent_repas_commensal_repas SET annule_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND servi_le IS NULL AND annule_le IS NULL"
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(sql)
            .bind(etab)
            .bind(repas)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "ce repas est déjà servi ou annulé, ou à venir",
            ));
        }
        Ok(())
    }

    async fn repas_services_commensaux(
        &self,
        etab: Uuid,
    ) -> Result<Vec<ServiceCommensal>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT DISTINCT ON (a.code, a.id) a.id, a.libelle, f.heure_limite_reservation, f.veille,
                    a.ouvert_lun, a.ouvert_mar, a.ouvert_mer, a.ouvert_jeu, a.ouvert_ven, a.ouvert_sam, a.ouvert_dim
               FROM ent_repas_activite a
               JOIN ent_repas_formule f ON f.etablissement_id = a.etablissement_id AND f.activite_id = a.id
              WHERE a.etablissement_id = $1 AND a.actif AND f.ouverte_commensaux
              ORDER BY a.code, a.id, f.code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        Ok(rows
            .iter()
            .map(|r| ServiceCommensal {
                id: r.get("id"),
                libelle: r.get("libelle"),
                heure: r.get("heure_limite_reservation"),
                veille: r.get("veille"),
                jours: domain_eleve::JoursMasque {
                    lun: r.get("ouvert_lun"),
                    mar: r.get("ouvert_mar"),
                    mer: r.get("ouvert_mer"),
                    jeu: r.get("ouvert_jeu"),
                    ven: r.get("ouvert_ven"),
                    sam: r.get("ouvert_sam"),
                    dim: r.get("ouvert_dim"),
                },
            })
            .collect())
    }

    fn exiger_personnel_repas(role: &str) -> Result<(), EntDbError> {
        if Role::parse(role).is_some_and(Role::is_staff) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Mes repas au self (personnel) : les jours où je peux réserver ou annuler. Liste vide si aucun service n'est
    /// ouvert aux commensaux.
    pub async fn repas_mon_repas_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<MonRepas>, EntDbError> {
        Self::exiger_personnel_repas(role)?;
        if au < du || (au - du).num_days() >= 63 {
            return Err(invalide("période invalide (neuf semaines au plus)"));
        }
        let services = self.repas_services_commensaux(etab).await?;
        if services.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fermetures =
            crate::restauration_r1::fermetures_restauration(&mut tx, etab, du, au).await?;
        let mes: Vec<(Uuid, Uuid, NaiveDate, bool)> = sqlx::query_as(
            "SELECT r.id, r.activite_id, r.jour, (r.servi_le IS NOT NULL)
               FROM ent_repas_commensal_repas r
               JOIN ent_repas_commensal c ON c.etablissement_id = r.etablissement_id AND c.id = r.commensal_id
              WHERE r.etablissement_id = $1 AND c.user_id = $2 AND r.jour BETWEEN $3 AND $4 AND r.annule_le IS NULL",
        )
        .bind(etab)
        .bind(acteur)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let paris = domain_eleve::heure_paris(maintenant);
        let mut v = Vec::new();
        let mut jour = du;
        while jour <= au {
            for s in &services {
                let ouvert = s.jours.actif_le(jour) && !fermetures.contains(&jour);
                let mien = mes.iter().find(|m| m.1 == s.id && m.2 == jour);
                let avant = paris < limite_reservation(jour, s.heure, s.veille);
                if !ouvert && mien.is_none() {
                    continue;
                }
                v.push(MonRepas {
                    jour,
                    activite_id: s.id,
                    service: s.libelle.clone(),
                    reservation_id: mien.map(|m| m.0),
                    servi: mien.is_some_and(|m| m.3),
                    peut_reserver: ouvert && mien.is_none() && avant,
                    peut_annuler: mien.is_some_and(|m| !m.3) && avant,
                });
            }
            jour += Duration::days(1);
        }
        Ok(v)
    }

    /// Un personnel réserve son repas avant l'heure limite (sa fiche de commensal est créée au premier repas).
    pub async fn repas_mon_repas_reserver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        activite: Uuid,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        Self::exiger_personnel_repas(role)?;
        let services = self.repas_services_commensaux(etab).await?;
        let s = services
            .iter()
            .find(|s| s.id == activite)
            .ok_or_else(introuvable)?;
        if domain_eleve::heure_paris(maintenant) >= limite_reservation(jour, s.heure, s.veille) {
            return Err(invalide("l'heure limite de réservation est passée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fermetures =
            crate::restauration_r1::fermetures_restauration(&mut tx, etab, jour, jour).await?;
        if !s.jours.actif_le(jour) || fermetures.contains(&jour) {
            return Err(invalide("le service est fermé ce jour"));
        }
        let existante: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT id, actif FROM ent_repas_commensal WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let commensal = match existante {
            Some((_, false)) => {
                return Err(invalide(
                    "votre accès au self est suspendu : voyez la restauration",
                ))
            }
            Some((id, true)) => id,
            None => {
                // Le nom est celui du compte, à défaut l'adresse : la restauration doit pouvoir le reconnaître.
                let nom: Option<String> = sqlx::query_scalar(
                    "SELECT COALESCE(NULLIF(btrim(display_name), ''), email) FROM ent_user WHERE id = $1",
                )
                .bind(acteur)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let nom: String = nom.ok_or_else(introuvable)?.chars().take(120).collect();
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_repas_commensal (id, etablissement_id, user_id, nom, qualite, du)
                     VALUES ($1, $2, $3, $4, 'personnel', $5)",
                )
                .bind(id)
                .bind(etab)
                .bind(acteur)
                .bind(nom)
                .bind(domain_eleve::horloge::jour_paris())
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        Self::poser_repas_commensal(&mut tx, etab, commensal, activite, jour, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Un personnel annule **son** repas avant l'heure limite.
    pub async fn repas_mon_repas_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        repas: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        Self::exiger_personnel_repas(role)?;
        let services = self.repas_services_commensaux(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite, jour): (Uuid, NaiveDate) = sqlx::query_as(
            "SELECT r.activite_id, r.jour FROM ent_repas_commensal_repas r
               JOIN ent_repas_commensal c ON c.etablissement_id = r.etablissement_id AND c.id = r.commensal_id
              WHERE r.etablissement_id = $1 AND r.id = $2 AND c.user_id = $3
                AND r.annule_le IS NULL AND r.servi_le IS NULL FOR UPDATE OF r",
        )
        .bind(etab)
        .bind(repas)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let s = services
            .iter()
            .find(|s| s.id == activite)
            .ok_or_else(introuvable)?;
        if domain_eleve::heure_paris(maintenant) >= limite_reservation(jour, s.heure, s.veille) {
            return Err(invalide("l'heure limite d'annulation est passée"));
        }
        sqlx::query("UPDATE ent_repas_commensal_repas SET annule_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(repas)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> CommensalSaisie {
        CommensalSaisie {
            nom: "Durand".into(),
            prenom: "Alex".into(),
            qualite: "stagiaire".into(),
            qualite_employeur: None,
            categorie_tarif: None,
            service_invitant: None,
            du: NaiveDate::from_ymd_opt(2026, 9, 1).expect("date"),
            au: None,
        }
    }

    #[test]
    fn un_invite_a_une_fin_et_les_categories_sont_fermees() {
        assert!(controle_commensal(&saisie()).is_ok());
        assert!(controle_commensal(&CommensalSaisie {
            qualite: "invite".into(),
            ..saisie()
        })
        .is_err());
        assert!(controle_commensal(&CommensalSaisie {
            qualite: "ami".into(),
            ..saisie()
        })
        .is_err());
        assert!(controle_commensal(&CommensalSaisie {
            nom: "  ".into(),
            ..saisie()
        })
        .is_err());
    }

    #[test]
    fn aucune_preference_religieuse_au_catalogue() {
        assert!(!PREFERENCES
            .iter()
            .any(|p| p.contains("halal") || p.contains("casher")));
    }
}
