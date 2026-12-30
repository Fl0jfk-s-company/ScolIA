//! Socle 34 (santé) : **registre des accidents d'élèves** (date, lieu, circonstances, premiers soins, témoins, suites,
//! déclaration à l'assurance).
//!
//! * Même verrou que toute donnée de santé : module actif exigé (avis du DPO), lectures tracées avant d'être servies.
//! * Premiers soins et suites par **codes** : aucun soin ni diagnostic en texte libre. Circonstances, témoins et
//!   complément sont scellés.
//! * Ajout seul : corriger ou annuler ajoute une version ; la dernière fait foi.
//! * Droits (actions existantes) : lire `sante.registre.lire` ou `sante.mouvements.lire` (infirmerie du cercle, vie
//!   scolaire, direction) ; saisir `sante.registre.saisir`, `sante.premiers_secours` ou `sante.module.gerer`. Sans `sante.lire`, un élève
//!   protégé n'apparaît ni dans la liste ni dans l'export.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::csv_travail::cellule_csv;
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{infirmier_du_cercle, introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const TABLE: &str = "ent_san_accident";
pub const SOINS: [&str; 8] = [
    "surveillance",
    "desinfection_pansement",
    "froid",
    "immobilisation",
    "position_attente",
    "appel_15",
    "secours_sur_place",
    "aucun",
];
pub const SUITES: [&str; 5] = [
    "en_classe",
    "retour_domicile",
    "medecin",
    "hopital",
    "a_preciser",
];
pub const DECLARATIONS: [&str; 3] = ["a_faire", "faite", "sans_objet"];
/// Au-delà, on refuse au lieu de tronquer : un registre ou un export d'assurance incomplet ne se voit pas.
const LIGNES_MAX: i64 = 1000;

#[derive(Debug, Clone, Deserialize)]
pub struct SaisieAccident {
    pub eleve_id: Uuid,
    pub survenu_le: DateTime<Utc>,
    pub lieu: String,
    pub circonstances: String,
    #[serde(default)]
    pub soins: Vec<String>,
    #[serde(default)]
    pub temoins: String,
    pub suite: String,
    #[serde(default)]
    pub complement: String,
    pub declaration: String,
    #[serde(default)]
    pub declaration_le: Option<NaiveDate>,
    #[serde(default)]
    pub declaration_reference: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AccidentVue {
    /// Identifiant de la ligne (version) : sert au déchiffrement.
    #[serde(skip)]
    pub id: Uuid,
    pub accident_id: Uuid,
    pub version: i32,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub survenu_le: DateTime<Utc>,
    pub lieu: String,
    pub circonstances: String,
    pub soins: Vec<String>,
    pub temoins: String,
    pub suite: String,
    pub complement: String,
    pub declaration: String,
    pub declaration_le: Option<NaiveDate>,
    pub declaration_reference: Option<String>,
    pub annule: bool,
    pub saisi_le: DateTime<Utc>,
}

pub struct ExportAccidents {
    pub nom_fichier: String,
    pub contenu: String,
}

fn invalide(m: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, m)
}

/// Contrôles de saisie, sans base.
fn controler(s: &SaisieAccident, maintenant: DateTime<Utc>) -> Result<(), EntDbError> {
    if s.survenu_le > maintenant + Duration::minutes(5)
        || s.survenu_le < maintenant - Duration::days(400)
    {
        return Err(invalide(
            "la date de l'accident est future ou date de plus d'un an",
        ));
    }
    if !texte_ligne(&s.lieu, 2, 120) {
        return Err(invalide("lieu : 2 à 120 caractères, sur une ligne"));
    }
    let n = s.circonstances.trim().chars().count();
    if !(5..=2000).contains(&n) {
        return Err(invalide("circonstances : 5 à 2000 caractères"));
    }
    if s.temoins.chars().count() > 500 || s.complement.chars().count() > 1000 {
        return Err(invalide("témoins ou complément trop long"));
    }
    if s.soins.len() > SOINS.len() || s.soins.iter().any(|x| !SOINS.contains(&x.as_str())) {
        return Err(invalide("premiers soins inconnus"));
    }
    if !SUITES.contains(&s.suite.as_str()) {
        return Err(invalide("suite inconnue"));
    }
    if !DECLARATIONS.contains(&s.declaration.as_str()) {
        return Err(invalide("état de la déclaration inconnu"));
    }
    if (s.declaration == "faite") != s.declaration_le.is_some() {
        return Err(invalide(
            "la date se saisit quand la déclaration à l'assurance est faite, et seulement alors",
        ));
    }
    if s.declaration_le
        .is_some_and(|d| d < s.survenu_le.date_naive() - Duration::days(1))
    {
        return Err(invalide("la déclaration ne précède pas l'accident"));
    }
    if s.declaration_le
        .is_some_and(|d| d > maintenant.date_naive() + Duration::days(1))
    {
        return Err(invalide("la date de déclaration est future"));
    }
    if s.declaration_reference
        .as_deref()
        .is_some_and(|r| r.chars().count() > 80 || r.contains(['\r', '\n']))
    {
        return Err(invalide("référence de déclaration trop longue"));
    }
    Ok(())
}

impl PgEnt {
    async fn accident_droit(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        actions: &[Action],
    ) -> Result<(), EntDbError> {
        for a in actions {
            if self
                .a_action_etablissement_conn(conn, etab, acteur, role, *a)
                .await?
            {
                // Un compte d'infirmerie hors du cercle de soins ne lit pas la santé.
                if Role::parse(role) == Some(Role::Infirmerie)
                    && !infirmier_du_cercle(conn, etab, acteur).await?
                {
                    return Err(EntDbError::Forbidden);
                }
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    async fn accident_inserer(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        accident: Uuid,
        version: i32,
        s: &SaisieAccident,
        annule: bool,
    ) -> Result<(), EntDbError> {
        let id = Uuid::new_v4();
        let coffre = self.infirmerie_repo();
        let circonstances =
            coffre
                .champs()
                .sceller(TABLE, "circonstances", id, s.circonstances.trim())?;
        let temoins = coffre
            .champs()
            .sceller(TABLE, "temoins", id, s.temoins.trim())?;
        let complement = coffre
            .champs()
            .sceller(TABLE, "complement", id, s.complement.trim())?;
        let reference = s
            .declaration_reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());
        sqlx::query(
            "INSERT INTO ent_san_accident (id, etablissement_id, accident_id, version, eleve_id, survenu_le, lieu,
                 circonstances, soins, temoins, suite, complement, declaration, declaration_le, declaration_reference,
                 annule, saisi_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)",
        )
        .bind(id)
        .bind(etab)
        .bind(accident)
        .bind(version)
        .bind(s.eleve_id)
        .bind(s.survenu_le)
        .bind(s.lieu.trim())
        .bind(circonstances)
        .bind(&s.soins)
        .bind(temoins)
        .bind(&s.suite)
        .bind(complement)
        .bind(&s.declaration)
        .bind(s.declaration_le)
        .bind(reference)
        .bind(annule)
        .bind(acteur)
        .execute(conn)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
                refus(RefusMetier::Conflit, "cette fiche a changé entre-temps : rechargez la page")
            }
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
            _ => db(e),
        })?;
        Ok(())
    }

    const ACCIDENT_SAISIR: [Action; 3] = [
        Action::SanteRegistreSaisir,
        Action::SantePremiersSecours,
        Action::SanteModuleGerer,
    ];
    const ACCIDENT_LIRE: [Action; 2] = [Action::SanteRegistreLire, Action::SanteMouvementsLire];

    pub async fn sante_accident_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: SaisieAccident,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_module_sante(etab).await?;
        controler(&s, Utc::now())?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.accident_droit(&mut tx, etab, acteur, role, &Self::ACCIDENT_SAISIR)
            .await?;
        let accident = Uuid::new_v4();
        self.accident_inserer(&mut tx, etab, acteur, accident, 1, &s, false)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(accident)
    }

    /// Corrige (ou annule) une fiche : nouvelle version à la suite de `version_lue`. L'élève ne change pas.
    pub async fn sante_accident_corriger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        accident: Uuid,
        version_lue: i32,
        s: SaisieAccident,
        annule: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_module_sante(etab).await?;
        controler(&s, Utc::now())?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.accident_droit(&mut tx, etab, acteur, role, &Self::ACCIDENT_SAISIR)
            .await?;
        let actuelle: Option<(i32, Uuid)> = sqlx::query_as(
            "SELECT version, eleve_id FROM ent_san_accident WHERE etablissement_id = $1 AND accident_id = $2
              ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(accident)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((version, eleve)) = actuelle else {
            return Err(introuvable());
        };
        if version != version_lue {
            return Err(refus(
                RefusMetier::Conflit,
                "cette fiche a changé entre-temps : rechargez la page",
            ));
        }
        if s.eleve_id != eleve {
            return Err(invalide(
                "l'élève d'une fiche ne change pas : annulez-la et déclarez-en une autre",
            ));
        }
        self.accident_inserer(&mut tx, etab, acteur, accident, version + 1, &s, annule)
            .await?;
        tx.commit().await.map_err(db)
    }

    async fn accidents_lus(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<(NaiveDate, NaiveDate, Vec<AccidentVue>), EntDbError> {
        self.exiger_module_sante(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.accident_droit(&mut tx, etab, acteur, role, &Self::ACCIDENT_LIRE)
            .await?;
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let au = au.unwrap_or(jour);
        let du = du.unwrap_or(au - Duration::days(365));
        if du > au {
            return Err(invalide("la période est à l'envers"));
        }
        let mut lignes: Vec<AccidentVue> = sqlx::query_as(
            "SELECT x.id, x.accident_id, x.version, x.eleve_id, btrim(e.nom || ' ' || e.prenom) AS eleve_nom, e.classe,
                    x.survenu_le, x.lieu, x.circonstances, x.soins, x.temoins, x.suite, x.complement, x.declaration,
                    x.declaration_le, x.declaration_reference, x.annule, x.saisi_le
               FROM (SELECT DISTINCT ON (accident_id) * FROM ent_san_accident
                      WHERE etablissement_id = $1 ORDER BY accident_id, version DESC) x
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE (x.survenu_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3
              ORDER BY x.survenu_le DESC, x.accident_id LIMIT $4",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(LIGNES_MAX + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if lignes.len() as i64 > LIGNES_MAX {
            return Err(invalide("trop d'accidents sur la période : réduisez-la"));
        }
        let sante = self
            .a_action_etablissement_conn(&mut tx, etab, acteur, role, Action::SanteLire)
            .await?;
        tx.commit().await.map_err(db)?;
        // Élève protégé : retiré de la liste et de l'export d'un tiers sans santé, comme « présents à l'infirmerie ».
        if !sante {
            self.retirer_eleves_caches(etab, acteur, role, &mut lignes, |x| x.eleve_id)
                .await?;
        }
        let coffre = self.infirmerie_repo();
        for l in &mut lignes {
            l.circonstances =
                coffre
                    .champs()
                    .ouvrir(TABLE, "circonstances", l.id, &l.circonstances)?;
            l.temoins = coffre.champs().ouvrir(TABLE, "temoins", l.id, &l.temoins)?;
            l.complement = coffre
                .champs()
                .ouvrir(TABLE, "complement", l.id, &l.complement)?;
        }
        Ok((du, au, lignes))
    }

    pub async fn sante_accidents_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<Vec<AccidentVue>, EntDbError> {
        let (_, _, lignes) = self.accidents_lus(etab, acteur, role, du, au).await?;
        self.tracer_acces_sante(etab, acteur, role, None, "registre")
            .await?;
        Ok(lignes)
    }

    pub async fn sante_accidents_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<ExportAccidents, EntDbError> {
        let (du, au, lignes) = self.accidents_lus(etab, acteur, role, du, au).await?;
        let c = cellule_csv;
        let mut contenu = String::from(
            "date_heure_utc;eleve;classe;lieu;circonstances;premiers_soins;temoins;suite;complement;declaration;\
             declaree_le;reference;annule;version\n",
        );
        for l in &lignes {
            let champs = [
                l.survenu_le.to_rfc3339(),
                c(&l.eleve_nom),
                c(l.classe.as_deref().unwrap_or("")),
                c(&l.lieu),
                c(&l.circonstances),
                l.soins.join(","),
                c(&l.temoins),
                l.suite.clone(),
                c(&l.complement),
                l.declaration.clone(),
                l.declaration_le.map(|d| d.to_string()).unwrap_or_default(),
                c(l.declaration_reference.as_deref().unwrap_or("")),
                if l.annule {
                    "oui".into()
                } else {
                    String::new()
                },
                l.version.to_string(),
            ];
            contenu.push_str(&champs.join(";"));
            contenu.push('\n');
        }
        self.tracer_acces_sante(etab, acteur, role, None, "registre_export")
            .await?;
        Ok(ExportAccidents {
            nom_fichier: format!("registre-accidents-{du}-{au}.csv"),
            contenu,
        })
    }
}
