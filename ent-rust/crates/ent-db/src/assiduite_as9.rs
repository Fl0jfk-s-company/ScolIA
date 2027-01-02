//! Socle 12, lot AS9a : **dossier annuel d'assiduité** (R131-6) et **trace de la transmission d'un signalement**
//! (`docs/socles/12_ASSIDUITE.md` §13.3, §13.6, §22.6 ; R-AS16, R-AS26). Migration 2291.
//!
//! - **Dossier annuel** : un par élève et par année scolaire (rentrée au 1er août), ouvert au premier geste, un référent
//!   désigné, clos en fin d'année. La chronologie (entretien, commission éducative, engagement, référent, suite, note) est en
//!   **ajout seul** : une erreur s'annule avec un motif, la trace reste. Les contacts, courriers et absences (AS5) restent dans
//!   leurs tables et se lisent à côté (`contacts`).
//! - **Famille** (RA-10) : la chronologie de son enfant, **uniquement** les lignes ouvertes à la famille par la vie scolaire,
//!   sans auteur, sans note interne ; jamais le texte de l'autre responsable.
//! - **Transmission d'un signalement** : « transmis le …, par …, outil … ». ScolIA n'appelle aucun outil académique : une
//!   personne transmet, ScolIA garde la trace (une seule fois par signalement, immuable).
//! - **Limites** : les alertes automatiques (§13.4), le profil académique et l'export PDF/CSV ne sont pas dans ce lot.
//! - Aucune donnée de santé : un libellé de 500 caractères, jamais d'information médicale (rappelé à l'écran).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::assiduite_as7::annee_scolaire_du;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use ent_auth::Action;

/// Types d'événements qu'une personne ajoute à la main.
pub const TYPES_EVENEMENT: [&str; 6] = ["entretien", "commission", "engagement", "referent", "suite", "note"];
/// Outils de transmission connus (liste fermée, §13.5).
pub const OUTILS_TRANSMISSION: [&str; 5] = ["adesco", "mimosa", "courrier", "courriel", "autre"];

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

pub fn libelle_type(t: &str) -> &'static str {
    match t {
        "entretien" => "Entretien",
        "commission" => "Commission éducative",
        "engagement" => "Engagement",
        "referent" => "Référent désigné",
        "suite" => "Suite donnée",
        _ => "Note interne",
    }
}

pub fn libelle_outil(o: &str) -> &'static str {
    match o {
        "adesco" => "ADESCO",
        "mimosa" => "MIMOSA",
        "courrier" => "Courrier",
        "courriel" => "Courriel",
        _ => "Autre outil",
    }
}

/// Texte net : retours à la ligne et contrôles réduits à des espaces, bornes en caractères.
fn net(s: &str) -> String {
    s.replace("\r\n", "\n").chars().map(|c| if c != '\n' && c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterEvenement {
    #[serde(rename = "type")]
    pub type_evenement: String,
    pub libelle: String,
    pub echeance: Option<NaiveDate>,
    #[serde(default)]
    pub visible_famille: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnnulerEvenement {
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DesignerReferent {
    pub referent_user_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NoterTransmission {
    pub transmis_le: NaiveDate,
    pub outil_code: String,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvenementVue {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_evenement: String,
    pub type_libelle: String,
    pub libelle: String,
    pub echeance: Option<NaiveDate>,
    pub visible_famille: bool,
    pub auteur_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub annule: bool,
    pub annule_motif: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub annee_scolaire: String,
    pub etat: String,
    pub referent_user_id: Option<Uuid>,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub evenements: Vec<EvenementVue>,
    /// Contacts tracés avec la famille cette année (AS5) : leur détail se lit dans les contacts.
    pub nb_contacts: i64,
}

/// Ce que la famille lit : ni auteur, ni note interne, ni annulation.
#[derive(Debug, Clone, Serialize)]
pub struct EvenementFamilleVue {
    #[serde(rename = "type")]
    pub type_evenement: String,
    pub type_libelle: String,
    pub libelle: String,
    pub echeance: Option<NaiveDate>,
    pub jour: NaiveDate,
}

#[derive(Debug, Clone, Serialize)]
pub struct DossierFamilleVue {
    pub eleve_id: Uuid,
    pub eleve_prenom: String,
    pub eleve_nom: String,
    pub annee_scolaire: String,
    pub evenements: Vec<EvenementFamilleVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TransmissionVue {
    pub signalement_id: Uuid,
    pub transmis_le: NaiveDate,
    pub outil_code: String,
    pub outil_libelle: String,
    pub reference: Option<String>,
    pub transmis_par: Uuid,
    pub cree_le: DateTime<Utc>,
}

fn vue_evenement(r: &sqlx::postgres::PgRow) -> EvenementVue {
    let t: String = r.get("type");
    EvenementVue {
        id: r.get("id"),
        type_libelle: libelle_type(&t).to_string(),
        type_evenement: t,
        libelle: r.get("libelle"),
        echeance: r.get("echeance"),
        visible_famille: r.get("visible_famille"),
        auteur_id: r.get("auteur_id"),
        cree_le: r.get("cree_le"),
        annule: r.get::<Option<DateTime<Utc>>, _>("annule_le").is_some(),
        annule_motif: r.get("annule_motif"),
    }
}

impl PgEnt {
    async fn dossier_charger(&self, tx: &mut TenantTx<'_>, etab: Uuid, dossier: sqlx::postgres::PgRow) -> Result<DossierVue, EntDbError> {
        let id: Uuid = dossier.get("id");
        let eleve: Uuid = dossier.get("eleve_id");
        let annee: String = dossier.get("annee_scolaire");
        let evenements = sqlx::query(
            "SELECT id, type, libelle, echeance, visible_famille, auteur_id, cree_le, annule_le, annule_motif
               FROM ent_asd_dossier_evenement WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY cree_le, id LIMIT 500",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let (debut, fin) = bornes_annee(&annee);
        let nb: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_asd_contact WHERE etablissement_id = $1 AND eleve_id = $2 AND cree_le >= $3 AND cree_le < $4",
        )
        .bind(etab)
        .bind(eleve)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        Ok(DossierVue {
            id,
            eleve_id: eleve,
            annee_scolaire: annee,
            etat: dossier.get("etat"),
            referent_user_id: dossier.get("referent_user_id"),
            ouvert_le: dossier.get("ouvert_le"),
            clos_le: dossier.get("clos_le"),
            evenements: evenements.iter().map(vue_evenement).collect(),
            nb_contacts: nb,
        })
    }

    /// Ouvre le dossier de l'année en cours (idempotent) dans la transaction de l'appelant ; rend `(id, etat)`.
    async fn dossier_obtenir(&self, tx: &mut TenantTx<'_>, etab: Uuid, eleve: Uuid, acteur: Uuid) -> Result<(Uuid, String), EntDbError> {
        let annee = annee_scolaire_du(self.aujourdhui_etablissement(etab).await?);
        sqlx::query(
            "INSERT INTO ent_asd_dossier (id, etablissement_id, eleve_id, annee_scolaire, ouvert_par) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, eleve_id, annee_scolaire) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(&annee)
        .bind(acteur)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        // Dossier neuf : le CPE référent de la classe de l'élève est désigné d'emblée, s'il n'y en a qu'un (modifiable).
        sqlx::query(
            "UPDATE ent_asd_dossier d SET referent_user_id = x.user_id
               FROM (SELECT min(p.user_id::text)::uuid AS user_id
                       FROM ent_mission m
                       JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'cpe_referent'
                       JOIN ent_agent a ON a.etablissement_id = m.etablissement_id AND a.id = m.agent_id
                       JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                       JOIN ent_mission_perimetre r ON r.etablissement_id = m.etablissement_id AND r.mission_id = m.id
                       JOIN ent_classe c ON c.etablissement_id = m.etablissement_id
                            AND ((r.nature = 'classe' AND r.cible_id = c.id) OR (r.nature = 'niveau' AND r.cible_id = c.niveau_id))
                       JOIN ent_affectation f ON f.etablissement_id = c.etablissement_id AND f.classe_id = c.id
                      WHERE m.etablissement_id = $1 AND f.eleve_id = $2
                        AND f.date_debut <= ent_aujourdhui_etab($1) AND (f.date_fin IS NULL OR f.date_fin >= ent_aujourdhui_etab($1))
                        AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1))
                     HAVING count(DISTINCT p.user_id) = 1) x
              WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.annee_scolaire = $3
                AND d.referent_user_id IS NULL AND d.etat <> 'clos' AND x.user_id IS NOT NULL
                AND NOT EXISTS (SELECT 1 FROM ent_asd_dossier_evenement v
                                 WHERE v.etablissement_id = d.etablissement_id AND v.dossier_id = d.id)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&annee)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        let r = sqlx::query("SELECT id, etat FROM ent_asd_dossier WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_scolaire = $3 FOR UPDATE")
            .bind(etab)
            .bind(eleve)
            .bind(&annee)
            .fetch_one(&mut **tx)
            .await
            .map_err(db)?;
        Ok((r.get("id"), r.get("etat")))
    }

    /// Dossier de l'année en cours d'un élève, avec sa chronologie (`assiduite.suivre`). `None` : pas encore ouvert.
    pub async fn dossier_annuel_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<Option<DossierVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre).await?;
        self.exiger_eleve_existe(etab, eleve).await?;
        let annee = annee_scolaire_du(self.aujourdhui_etablissement(etab).await?);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let d = sqlx::query(
            "SELECT id, eleve_id, annee_scolaire, etat, referent_user_id, ouvert_le, clos_le FROM ent_asd_dossier
              WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_scolaire = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let v = match d {
            Some(r) => Some(self.dossier_charger(&mut tx, etab, r).await?),
            None => None,
        };
        tx.commit().await?;
        Ok(v)
    }

    /// Ouvre le dossier de l'année (idempotent) et le rend.
    pub async fn dossier_annuel_ouvrir_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<DossierVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre).await?;
        self.exiger_eleve_existe(etab, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (id, _) = self.dossier_obtenir(&mut tx, etab, eleve, acteur).await?;
        let r = sqlx::query("SELECT id, eleve_id, annee_scolaire, etat, referent_user_id, ouvert_le, clos_le FROM ent_asd_dossier WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let v = self.dossier_charger(&mut tx, etab, r).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// Ajoute un événement à la chronologie (ouvre le dossier au besoin). Refusé si le dossier est clos.
    pub async fn dossier_evenement_ajouter_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, cmd: AjouterEvenement) -> Result<EvenementVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre).await?;
        if !TYPES_EVENEMENT.contains(&cmd.type_evenement.as_str()) {
            return Err(invalide("type d'événement inconnu"));
        }
        let libelle = net(&cmd.libelle);
        let n = libelle.chars().count();
        if n == 0 || n > 500 {
            return Err(invalide("libellé : 1 à 500 caractères"));
        }
        if cmd.type_evenement == "note" && cmd.visible_famille {
            return Err(invalide("une note interne ne s'ouvre pas à la famille"));
        }
        self.exiger_eleve_existe(etab, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (dossier, etat) = self.dossier_obtenir(&mut tx, etab, eleve, acteur).await?;
        if etat == "clos" {
            return Err(conflit("dossier clos pour cette année scolaire"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_asd_dossier_evenement (id, etablissement_id, dossier_id, eleve_id, type, libelle, echeance, visible_famille, auteur_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(dossier)
        .bind(eleve)
        .bind(&cmd.type_evenement)
        .bind(&libelle)
        .bind(cmd.echeance)
        .bind(cmd.visible_famille)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query("SELECT id, type, libelle, echeance, visible_famille, auteur_id, cree_le, annule_le, annule_motif FROM ent_asd_dossier_evenement WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(vue_evenement(&r))
    }

    /// Annule un événement avec un motif (la trace reste, une seule fois).
    pub async fn dossier_evenement_annuler_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, evenement: Uuid, cmd: AnnulerEvenement) -> Result<EvenementVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre).await?;
        let motif = net(&cmd.motif);
        let n = motif.chars().count();
        if n == 0 || n > 200 {
            return Err(invalide("motif d'annulation : 1 à 200 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let actuel = sqlx::query("SELECT annule_le FROM ent_asd_dossier_evenement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(evenement)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        if actuel.get::<Option<DateTime<Utc>>, _>("annule_le").is_some() {
            return Err(conflit("événement déjà annulé"));
        }
        sqlx::query("UPDATE ent_asd_dossier_evenement SET annule_le = now(), annule_par = $3, annule_motif = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(evenement)
            .bind(acteur)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let r = sqlx::query("SELECT id, type, libelle, echeance, visible_famille, auteur_id, cree_le, annule_le, annule_motif FROM ent_asd_dossier_evenement WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(evenement)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(vue_evenement(&r))
    }

    /// Désigne le référent du dossier (un membre du personnel de l'établissement) et trace le geste dans la chronologie.
    pub async fn dossier_referent_designer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, cmd: DesignerReferent) -> Result<DossierVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre).await?;
        self.exiger_eleve_existe(etab, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let membre: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT m.role, u.display_name FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.user_id = $2",
        )
        .bind(etab)
        .bind(cmd.referent_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((role_ref, nom)) = membre else { return Err(invalide("le référent doit appartenir à l'établissement")) };
        if matches!(ent_auth::Role::parse(&role_ref), Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)) {
            return Err(invalide("le référent doit être un membre du personnel"));
        }
        let (dossier, etat) = self.dossier_obtenir(&mut tx, etab, eleve, acteur).await?;
        if etat == "clos" {
            return Err(conflit("dossier clos pour cette année scolaire"));
        }
        sqlx::query("UPDATE ent_asd_dossier SET referent_user_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(dossier)
            .bind(cmd.referent_user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_asd_dossier_evenement (id, etablissement_id, dossier_id, eleve_id, type, libelle, visible_famille, auteur_id)
             VALUES ($1, $2, $3, $4, 'referent', $5, false, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(dossier)
        .bind(eleve)
        .bind(format!("Référent désigné : {}", nom.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "membre du personnel".into())))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query("SELECT id, eleve_id, annee_scolaire, etat, referent_user_id, ouvert_le, clos_le FROM ent_asd_dossier WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(dossier)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let v = self.dossier_charger(&mut tx, etab, r).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// Clôt le dossier de l'année (fin d'année) : plus d'événement ensuite. Idempotent : un dossier déjà clos est rendu tel quel.
    pub async fn dossier_annuel_clore_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<DossierVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre).await?;
        self.exiger_eleve_existe(etab, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (dossier, etat) = self.dossier_obtenir(&mut tx, etab, eleve, acteur).await?;
        if etat != "clos" {
            sqlx::query("UPDATE ent_asd_dossier SET etat = 'clos', clos_le = now(), clos_par = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(dossier)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let r = sqlx::query("SELECT id, eleve_id, annee_scolaire, etat, referent_user_id, ouvert_le, clos_le FROM ent_asd_dossier WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(dossier)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let v = self.dossier_charger(&mut tx, etab, r).await?;
        tx.commit().await?;
        Ok(v)
    }

    /// La famille (responsable avec autorité parentale ou payeur, ou l'élève majeur) lit la chronologie ouverte à la famille.
    pub async fn dossier_annuel_famille_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<DossierFamilleVue, EntDbError> {
        if !matches!(ent_auth::Role::parse(role), Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let annee = annee_scolaire_du(self.aujourdhui_etablissement(etab).await?);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let autorise: Option<(String, String)> = sqlx::query_as(
            "SELECT e.prenom, e.nom FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.id = $2
                AND (EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique l
                              WHERE l.rubrique = 'vie_scolaire' AND l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id AND l.user_id = $3
                                AND (l.est_payeur OR l.autorite_parentale))
                     OR EXISTS (SELECT 1 FROM ent_eleve_compte ec
                                 WHERE ec.etablissement_id = e.etablissement_id AND ec.eleve_id = e.id AND ec.user_id = $3
                                   AND ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui())))",
        )
        .bind(etab)
        .bind(eleve)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // Même réponse pour « inexistant » et « interdit ».
        let Some((prenom, nom)) = autorise else { return Err(EntDbError::Forbidden) };
        let rows = sqlx::query(
            "SELECT x.type, x.libelle, x.echeance, x.cree_le FROM ent_asd_dossier_evenement x
               JOIN ent_asd_dossier d ON d.etablissement_id = x.etablissement_id AND d.id = x.dossier_id
              WHERE x.etablissement_id = $1 AND x.eleve_id = $2 AND d.annee_scolaire = $3
                AND x.visible_famille AND x.annule_le IS NULL AND x.type <> 'note'
              ORDER BY x.cree_le, x.id LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let evenements = rows
            .iter()
            .map(|r| {
                let t: String = r.get("type");
                EvenementFamilleVue {
                    type_libelle: libelle_type(&t).to_string(),
                    type_evenement: t,
                    libelle: r.get("libelle"),
                    echeance: r.get("echeance"),
                    jour: r.get::<DateTime<Utc>, _>("cree_le").date_naive(),
                }
            })
            .collect();
        Ok(DossierFamilleVue { eleve_id: eleve, eleve_prenom: prenom, eleve_nom: nom, annee_scolaire: annee, evenements })
    }

    /// Note la transmission d'un signalement émis : date, outil, référence. Une seule fois (`discipline.gerer`, direction).
    pub async fn signalement_transmission_noter_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, signalement: Uuid, cmd: NoterTransmission) -> Result<TransmissionVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::DisciplineGerer).await?;
        if !OUTILS_TRANSMISSION.contains(&cmd.outil_code.as_str()) {
            return Err(invalide("outil de transmission inconnu"));
        }
        let reference = cmd.reference.as_deref().map(net).filter(|r| !r.is_empty());
        if reference.as_ref().is_some_and(|r| r.chars().count() > 80) {
            return Err(invalide("référence : 80 caractères au plus"));
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        if cmd.transmis_le > aujourdhui {
            return Err(invalide("la date de transmission ne peut pas être dans le futur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let s = sqlx::query("SELECT eleve_id, statut, mois FROM ent_signalement_assiduite WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(signalement)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        let statut: String = s.get("statut");
        if statut != "emis" {
            return Err(conflit("seul un signalement émis peut être noté comme transmis"));
        }
        let mois: NaiveDate = s.get("mois");
        if cmd.transmis_le < mois {
            return Err(invalide("la transmission ne peut pas précéder le mois du signalement"));
        }
        let eleve: Uuid = s.get("eleve_id");
        let existe: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_asd_signalement_transmission WHERE etablissement_id = $1 AND signalement_id = $2")
            .bind(etab)
            .bind(signalement)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if existe.is_some() {
            return Err(conflit("transmission déjà notée pour ce signalement"));
        }
        let cree: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO ent_asd_signalement_transmission (id, etablissement_id, signalement_id, eleve_id, transmis_le, outil_code, reference, transmis_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING cree_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(signalement)
        .bind(eleve)
        .bind(cmd.transmis_le)
        .bind(&cmd.outil_code)
        .bind(&reference)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(TransmissionVue {
            signalement_id: signalement,
            transmis_le: cmd.transmis_le,
            outil_libelle: libelle_outil(&cmd.outil_code).to_string(),
            outil_code: cmd.outil_code,
            reference,
            transmis_par: acteur,
            cree_le: cree,
        })
    }

    /// Trace de la transmission d'un signalement (`None` : pas encore transmis). Lecture : `discipline.gerer` ou `assiduite.suivre`.
    pub async fn signalement_transmission_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, signalement: Uuid) -> Result<Option<TransmissionVue>, EntDbError> {
        if self.exiger_action_etab(etab, acteur, role, Action::DisciplineGerer).await.is_err() {
            self.exiger_action_etab(etab, acteur, role, Action::AssiduiteSuivre).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query(
            "SELECT signalement_id, transmis_le, outil_code, reference, transmis_par, cree_le FROM ent_asd_signalement_transmission
              WHERE etablissement_id = $1 AND signalement_id = $2",
        )
        .bind(etab)
        .bind(signalement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(r.map(|r| {
            let o: String = r.get("outil_code");
            TransmissionVue {
                signalement_id: r.get("signalement_id"),
                transmis_le: r.get("transmis_le"),
                outil_libelle: libelle_outil(&o).to_string(),
                outil_code: o,
                reference: r.get("reference"),
                transmis_par: r.get("transmis_par"),
                cree_le: r.get("cree_le"),
            }
        }))
    }
}

/// Bornes (UTC, approchées au 1er août minuit) de l'année `AAAA-AAAA` pour compter les contacts de l'année.
fn bornes_annee(annee: &str) -> (DateTime<Utc>, DateTime<Utc>) {
    let debut: i32 = annee.get(0..4).and_then(|s| s.parse().ok()).unwrap_or(2000);
    let d = |y: i32| NaiveDate::from_ymd_opt(y, 8, 1).unwrap().and_hms_opt(0, 0, 0).unwrap().and_utc();
    (d(debut), d(debut + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_bornes() {
        for t in TYPES_EVENEMENT {
            assert_ne!(libelle_type(t), "");
        }
        let (a, b) = bornes_annee("2026-2027");
        assert_eq!(a.date_naive(), NaiveDate::from_ymd_opt(2026, 8, 1).unwrap());
        assert_eq!(b.date_naive(), NaiveDate::from_ymd_opt(2027, 8, 1).unwrap());
        assert_eq!(libelle_outil("adesco"), "ADESCO");
        assert_eq!(net("  a\u{7}b \r\n c "), "a b \n c");
    }
}
