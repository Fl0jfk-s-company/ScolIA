//! Socle 34 santé, lot S8 : crises sanitaires et évictions (`34_SANTE.md` §10.13, §14.13 ; SAN-280 à SAN-286 ;
//! CS-40 à CS-42). Migration 6440.
//!
//! - **Situation sanitaire** (SAN-280, SAN-286) : déclarée par la direction ou l'infirmerie ; une seule ouverte par
//!   nature ; la clôture fige un bilan agrégé.
//! - **Décompte agrégé** (SAN-281, CS-40) : la direction et l'infirmerie lisent des nombres (cas par jour, par niveau) ;
//!   **la liste nominative n'est lue que par le cercle de soins**.
//! - **Contacts pour l'ARS** (SAN-282, CS-41) : le cercle produit, sur demande référencée, la liste des élèves qui
//!   partagent une classe, un groupe ou une chambre avec un cas sur la fenêtre ; **le cas n'est jamais nommé** dans la
//!   liste ; l'export est tracé (référence, nombre), la liste n'est pas conservée.
//! - **Éviction** (SAN-283, CS-42) : l'infirmerie enregistre durée et condition de retour ; l'appel reçoit une
//!   **dispense de présence sans cause** ; le retour exige le certificat quand il est requis.
//! - **Élèves à consigne pour un risque** (SAN-285) : canicule → consignes de chaleur, pour l'infirmerie et la direction.
//! - Hors lot (S8b) : courriers types validés (socle 8) et trousse PPMS (socle 14), ports encore absents.

use chrono::{Duration, NaiveDate};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2::exiger_n1;
use crate::sante_s2c::{self as s2c, du_catalogue, SOIGNANTS};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CRISE_OUVERTE: &str = "sante.crise_ouverte";
    pub const CRISE_CLOSE: &str = "sante.crise_close";
    pub const EVICTION: &str = "sante.eviction";
    pub const CONTACTS_EXPORTES: &str = "sante.contacts_exportes";
}

pub const NATURES: [&str; 5] = [
    "epidemie",
    "cas_grave",
    "canicule",
    "intoxication_alimentaire",
    "autre",
];
pub const NIVEAUX: [&str; 3] = ["leger", "modere", "grave"];
pub const CAUSES: [&str; 12] = [
    "gale",
    "pediculose",
    "varicelle",
    "coqueluche",
    "meningite",
    "gastro_enterite",
    "rougeole",
    "scarlatine",
    "impetigo",
    "teigne",
    "grippe",
    "autre",
];
/// Durée par défaut publiée à l'appel quand la fin n'est pas connue ; le retour la raccourcit.
pub const EVICTION_DEFAUT_JOURS: i64 = 30;
pub const EVICTION_MAX_JOURS: i64 = 90;
pub const FENETRE_DEFAUT_JOURS: i32 = 14;

pub mod regles_crise {
    use super::*;

    pub fn nature_valide(n: &str) -> bool {
        NATURES.contains(&n)
    }

    /// Consignes à surveiller selon la nature de la situation (SAN-285). Vide : pas de liste pour cette nature.
    pub fn consignes_du_risque(nature: &str) -> &'static [&'static str] {
        match nature {
            "canicule" => &[
                "eviter_chaleur",
                "exposition_soleil_limitee",
                "acces_eau_libre",
                "pas_effort_intense",
                "pauses_autorisees",
            ],
            _ => &[],
        }
    }

    /// Dates d'une éviction : début ni futur lointain ni ancien, fin après le début, durée bornée.
    pub fn dates_eviction(
        debut: NaiveDate,
        fin: Option<NaiveDate>,
        jour: NaiveDate,
    ) -> Result<(), &'static str> {
        if debut > jour + Duration::days(7) {
            return Err("Une éviction ne commence pas plus de 7 jours à l'avance.");
        }
        if debut < jour - Duration::days(30) {
            return Err("Une éviction ne se saisit pas plus de 30 jours après son début.");
        }
        if let Some(f) = fin {
            if f < debut {
                return Err("La fin prévue précède le début.");
            }
            if (f - debut).num_days() > EVICTION_MAX_JOURS {
                return Err("Une éviction dure 90 jours au plus.");
            }
        }
        Ok(())
    }

    /// Le retour est accepté si le certificat est déposé quand il est requis.
    pub fn retour_admis(certificat_requis: bool, certificat_depose: bool) -> bool {
        !certificat_requis || certificat_depose
    }

    pub fn reference_valide(r: &str) -> bool {
        let t = r.trim();
        (3..=60).contains(&t.chars().count()) && !t.contains(['\r', '\n'])
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CriseVue {
    pub id: Uuid,
    pub nature: String,
    pub debut: NaiveDate,
    pub ouverte_le: chrono::DateTime<chrono::Utc>,
    pub close_le: Option<chrono::DateTime<chrono::Utc>>,
    pub bilan_cas: Option<i32>,
    pub bilan_graves: Option<i32>,
    pub bilan_evictions: Option<i32>,
    pub bilan_exports: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CasParJour {
    pub jour: NaiveDate,
    pub cas: i64,
}

/// Décompte agrégé : des nombres, jamais un nom (CS-40).
#[derive(Debug, Clone, Serialize)]
pub struct DecompteCrise {
    pub crise: CriseVue,
    pub cas: i64,
    pub legers: i64,
    pub moderes: i64,
    pub graves: i64,
    pub gueris: i64,
    pub evictions_ouvertes: i64,
    pub par_jour: Vec<CasParJour>,
    /// Liste nominative : le cercle de soins seulement ; `None` pour la direction.
    pub liste: Option<Vec<CasVue>>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CasVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub debut: NaiveDate,
    pub niveau: String,
    pub cas_index: bool,
    pub gueri_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirCrise {
    pub nature: String,
    pub debut: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterCas {
    pub eleve_id: Uuid,
    pub niveau: String,
    pub debut: Option<NaiveDate>,
    #[serde(default)]
    pub cas_index: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemandeContacts {
    /// Référence de la demande de l'ARS.
    pub reference: String,
    pub fenetre_jours: Option<i32>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct ContactVue {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// `classe`, `groupe` ou `internat`.
    pub lien: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContactsArs {
    pub crise_id: Uuid,
    pub reference: String,
    pub fenetre_jours: i32,
    /// Le cas n'est jamais nommé (§10.13).
    pub contacts: Vec<ContactVue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EnregistrerEviction {
    pub eleve_id: Uuid,
    pub cause: String,
    pub debut: Option<NaiveDate>,
    pub fin_prevue: Option<NaiveDate>,
    #[serde(default)]
    pub certificat_requis: bool,
    pub crise_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RetourEviction {
    pub date: Option<NaiveDate>,
    #[serde(default)]
    pub certificat_depose: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EvictionVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub cause: String,
    pub debut: NaiveDate,
    pub fin_prevue: Option<NaiveDate>,
    pub certificat_requis: bool,
    pub retour_le: Option<NaiveDate>,
    pub crise_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EleveARisque {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub code: String,
    #[sqlx(skip)]
    pub libelle: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Qui {
    Cercle,
    Direction,
}

const COLONNES_CRISE: &str = "id, nature, debut, ouverte_le, close_le, bilan_cas, bilan_graves, bilan_evictions, bilan_exports";

impl PgEnt {
    /// Direction (module) ou soignant du cercle : le pilotage d'une situation. N-1 exigé.
    async fn s8_piloter(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Qui, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        exiger_n1(conn, etab).await?;
        if s2c::soignant_du_cercle(conn, etab, acteur, &SOIGNANTS).await? {
            return Ok(Qui::Cercle);
        }
        if self
            .a_action_etablissement_conn(conn, etab, acteur, role, Action::SanteModuleGerer)
            .await?
        {
            return Ok(Qui::Direction);
        }
        Err(EntDbError::Forbidden)
    }

    /// Le cercle de soins seul (données nominatives).
    async fn s8_cercle(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        match self.s8_piloter(conn, etab, acteur, role).await? {
            Qui::Cercle => Ok(()),
            Qui::Direction => Err(EntDbError::Forbidden),
        }
    }

    async fn s8_crise(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
        verrou: bool,
    ) -> Result<CriseVue, EntDbError> {
        sqlx::query_as(&format!(
            "SELECT {COLONNES_CRISE} FROM ent_san_crise WHERE etablissement_id = $1 AND id = $2{}",
            if verrou { " FOR UPDATE" } else { "" }
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    /// Déclarer une situation sanitaire (SAN-280).
    pub async fn sante_crise_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: OuvrirCrise,
    ) -> Result<CriseVue, EntDbError> {
        if !regles_crise::nature_valide(&o.nature) {
            return Err(refus(
                RefusMetier::Invalide,
                "Nature de situation inconnue.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_piloter(&mut tx, etab, acteur, role).await?;
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let debut = o.debut.unwrap_or(jour);
        if debut > jour || debut < jour - Duration::days(30) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le début est aujourd'hui ou dans les 30 derniers jours.",
            ));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query("INSERT INTO ent_san_crise (id, etablissement_id, nature, debut, ouverte_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(etab)
            .bind(&o.nature)
            .bind(debut)
            .bind(acteur)
            .execute(&mut *tx)
            .await;
        if let Err(e) = r {
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation())
            {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Une situation de cette nature est déjà ouverte.",
                ));
            }
            return Err(db(e));
        }
        s2c::evenement(&mut tx, etab, types::CRISE_OUVERTE, id, None, Some(acteur)).await?;
        let v = Self::s8_crise(&mut tx, etab, id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Les situations (ouvertes d'abord) : direction et cercle, sans aucun nom.
    pub async fn sante_crises_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CriseVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_piloter(&mut tx, etab, acteur, role).await?;
        let v = sqlx::query_as(&format!(
            "SELECT {COLONNES_CRISE} FROM ent_san_crise WHERE etablissement_id = $1
              ORDER BY (close_le IS NULL) DESC, ouverte_le DESC LIMIT 100"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Ajouter un cas (cercle seul) ; un élève n'est cas qu'une fois par situation ; un seul cas index.
    pub async fn sante_crise_cas_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        crise_id: Uuid,
        a: AjouterCas,
    ) -> Result<CasVue, EntDbError> {
        if !NIVEAUX.contains(&a.niveau.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Niveau : léger, modéré ou grave.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_cercle(&mut tx, etab, acteur, role).await?;
        let c = Self::s8_crise(&mut tx, etab, crise_id, true).await?;
        if c.close_le.is_some() {
            return Err(refus(RefusMetier::Conflit, "Cette situation est close."));
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let debut = a.debut.unwrap_or(jour);
        if debut > jour || debut < c.debut - Duration::days(14) {
            return Err(refus(
                RefusMetier::Invalide,
                "Début du cas : pas dans le futur, pas plus de 14 jours avant la situation.",
            ));
        }
        let eleve_ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 AND fusionne_dans IS NULL)")
            .bind(etab)
            .bind(a.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !eleve_ok {
            return Err(introuvable());
        }
        if a.cas_index {
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_san_crise_cas WHERE etablissement_id = $1 AND crise_id = $2 AND cas_index)")
                .bind(etab)
                .bind(crise_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if deja {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cette situation a déjà un cas index.",
                ));
            }
        }
        let id = Uuid::new_v4();
        let r = sqlx::query("INSERT INTO ent_san_crise_cas (id, etablissement_id, crise_id, eleve_id, debut, niveau, cas_index, enregistre_par)
                             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(id)
            .bind(etab)
            .bind(crise_id)
            .bind(a.eleve_id)
            .bind(debut)
            .bind(&a.niveau)
            .bind(a.cas_index)
            .bind(acteur)
            .execute(&mut *tx)
            .await;
        if let Err(e) = r {
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation())
            {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cet élève est déjà un cas de cette situation.",
                ));
            }
            return Err(db(e));
        }
        let v = Self::s8_cas(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, Some(a.eleve_id), "crise")
            .await?;
        Ok(v)
    }

    async fn s8_cas(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<CasVue, EntDbError> {
        sqlx::query_as(
            "SELECT c.id, c.eleve_id, e.nom, e.prenom, c.debut, c.niveau, c.cas_index, c.gueri_le
               FROM ent_san_crise_cas c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.id = $2")
            .bind(etab)
            .bind(id)
            .fetch_optional(conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)
    }

    /// Dater la guérison d'un cas (une fois).
    pub async fn sante_crise_cas_guerir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        crise_id: Uuid,
        cas_id: Uuid,
        date: Option<NaiveDate>,
    ) -> Result<CasVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_cercle(&mut tx, etab, acteur, role).await?;
        let c = Self::s8_crise(&mut tx, etab, crise_id, true).await?;
        if c.close_le.is_some() {
            return Err(refus(RefusMetier::Conflit, "Cette situation est close."));
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let d = date.unwrap_or(jour);
        if d > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "La guérison n'est pas datée dans le futur.",
            ));
        }
        let cas = Self::s8_cas(&mut tx, etab, cas_id).await?;
        let appartient: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_crise_cas WHERE etablissement_id = $1 AND id = $2 AND crise_id = $3)")
            .bind(etab)
            .bind(cas_id)
            .bind(crise_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !appartient {
            return Err(introuvable());
        }
        if cas.gueri_le.is_some() {
            return Err(refus(RefusMetier::Conflit, "Ce cas est déjà guéri."));
        }
        if d < cas.debut {
            return Err(refus(
                RefusMetier::Invalide,
                "La guérison précède le début du cas.",
            ));
        }
        sqlx::query("UPDATE ent_san_crise_cas SET gueri_le = $3, gueri_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cas_id)
            .bind(d)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = Self::s8_cas(&mut tx, etab, cas_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Suivre le décompte (SAN-281) : nombres pour la direction ; liste nominative en plus pour le cercle.
    pub async fn sante_crise_decompte_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        crise_id: Uuid,
    ) -> Result<DecompteCrise, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let qui = self.s8_piloter(&mut tx, etab, acteur, role).await?;
        let crise = Self::s8_crise(&mut tx, etab, crise_id, false).await?;
        let (cas, legers, moderes, graves, gueris): (i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE niveau = 'leger'), count(*) FILTER (WHERE niveau = 'modere'),
                    count(*) FILTER (WHERE niveau = 'grave'), count(*) FILTER (WHERE gueri_le IS NOT NULL)
               FROM ent_san_crise_cas WHERE etablissement_id = $1 AND crise_id = $2")
            .bind(etab)
            .bind(crise_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let par_jour: Vec<(NaiveDate, i64)> = sqlx::query_as(
            "SELECT debut, count(*) FROM ent_san_crise_cas WHERE etablissement_id = $1 AND crise_id = $2
              GROUP BY debut ORDER BY debut")
            .bind(etab)
            .bind(crise_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let evictions_ouvertes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_san_eviction WHERE etablissement_id = $1 AND crise_id = $2 AND retour_le IS NULL")
            .bind(etab)
            .bind(crise_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let liste = if qui == Qui::Cercle {
            Some(sqlx::query_as(
                "SELECT c.id, c.eleve_id, e.nom, e.prenom, c.debut, c.niveau, c.cas_index, c.gueri_le
                   FROM ent_san_crise_cas c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
                  WHERE c.etablissement_id = $1 AND c.crise_id = $2 ORDER BY c.debut, e.nom, e.prenom")
                .bind(etab)
                .bind(crise_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?)
        } else {
            None
        };
        tx.commit().await.map_err(db)?;
        // Fail-closed : la liste nominative est tracée avant d'être servie.
        if liste.is_some() {
            self.tracer_acces_sante(etab, acteur, role, None, "crise")
                .await?;
        }
        Ok(DecompteCrise {
            crise,
            cas,
            legers,
            moderes,
            graves,
            gueris,
            evictions_ouvertes,
            par_jour: par_jour
                .into_iter()
                .map(|(jour, cas)| CasParJour { jour, cas })
                .collect(),
            liste,
        })
    }

    /// Contacts d'un cas pour l'ARS (SAN-282, CS-41) : cercle seul ; classe, groupe, chambre sur la fenêtre ; le cas
    /// n'est pas dans la liste ; trace sans liste.
    pub async fn sante_crise_contacts_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        crise_id: Uuid,
        cas_id: Uuid,
        d: DemandeContacts,
    ) -> Result<ContactsArs, EntDbError> {
        if !regles_crise::reference_valide(&d.reference) {
            return Err(refus(
                RefusMetier::Invalide,
                "Référence de la demande de l'ARS : 3 à 60 caractères.",
            ));
        }
        let fenetre = d.fenetre_jours.unwrap_or(FENETRE_DEFAUT_JOURS);
        if !(1..=30).contains(&fenetre) {
            return Err(refus(RefusMetier::Invalide, "Fenêtre : 1 à 30 jours."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_cercle(&mut tx, etab, acteur, role).await?;
        let _ = Self::s8_crise(&mut tx, etab, crise_id, true).await?;
        let cas = Self::s8_cas(&mut tx, etab, cas_id).await?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_crise_cas WHERE etablissement_id = $1 AND id = $2 AND crise_id = $3)")
            .bind(etab)
            .bind(cas_id)
            .bind(crise_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        // Fenêtre : du début du cas (reculé de `fenetre` jours) à aujourd'hui.
        let depuis = cas.debut - Duration::days(fenetre as i64);
        let dossiers = s2c::dossiers_de(&mut tx, etab, cas.eleve_id).await?;
        let contacts: Vec<ContactVue> = sqlx::query_as(
            "SELECT DISTINCT ON (e.id) e.id AS eleve_id, e.nom, e.prenom, x.lien
               FROM (
                 SELECT b.eleve_id, CASE WHEN a.classe_id IS NOT NULL THEN 'classe' ELSE 'groupe' END AS lien
                   FROM ent_affectation a
                   JOIN ent_affectation b ON b.etablissement_id = a.etablissement_id
                        AND ((a.classe_id IS NOT NULL AND b.classe_id = a.classe_id)
                          OR (a.groupe_id IS NOT NULL AND b.groupe_id = a.groupe_id))
                  WHERE a.etablissement_id = $1 AND a.eleve_id = ANY ($2)
                    AND a.date_debut <= $4 AND COALESCE(a.date_fin, 'infinity'::date) >= $3
                    AND b.date_debut <= $4 AND COALESCE(b.date_fin, 'infinity'::date) >= $3
                 UNION ALL
                 SELECT j.eleve_id, 'internat'
                   FROM ent_internat_affectation i
                   JOIN ent_internat_affectation j ON j.etablissement_id = i.etablissement_id AND j.chambre_id = i.chambre_id
                  WHERE i.etablissement_id = $1 AND i.eleve_id = ANY ($2)
                    AND i.debut <= $4 AND COALESCE(i.fin, 'infinity'::date) >= $3
                    AND j.debut <= $4 AND COALESCE(j.fin, 'infinity'::date) >= $3
               ) x
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = x.eleve_id
              WHERE e.fusionne_dans IS NULL AND (e.date_sortie IS NULL OR e.date_sortie > $3)
                AND NOT (e.id = ANY ($2))
              ORDER BY e.id, x.lien")
            .bind(etab)
            .bind(&dossiers)
            .bind(depuis)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut contacts = contacts;
        contacts.sort_by(|a, b| (&a.nom, &a.prenom).cmp(&(&b.nom, &b.prenom)));
        sqlx::query("INSERT INTO ent_san_crise_contacts (id, etablissement_id, crise_id, cas_id, reference, fenetre_jours, nb_contacts, produit_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(crise_id)
            .bind(cas_id)
            .bind(d.reference.trim())
            .bind(fenetre)
            .bind(contacts.len() as i32)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::CONTACTS_EXPORTES,
            crise_id,
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, Some(cas.eleve_id), "crise_contacts")
            .await?;
        Ok(ContactsArs {
            crise_id,
            reference: d.reference.trim().to_string(),
            fenetre_jours: fenetre,
            contacts,
        })
    }

    /// Élèves à consigne pour le risque de la situation (SAN-285).
    pub async fn sante_crise_a_risque_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        crise_id: Uuid,
    ) -> Result<Vec<EleveARisque>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_piloter(&mut tx, etab, acteur, role).await?;
        let crise = Self::s8_crise(&mut tx, etab, crise_id, false).await?;
        let codes: Vec<String> = regles_crise::consignes_du_risque(&crise.nature)
            .iter()
            .map(|s| s.to_string())
            .collect();
        if codes.is_empty() {
            tx.commit().await.map_err(db)?;
            return Ok(vec![]);
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let mut v: Vec<EleveARisque> = sqlx::query_as(&format!(
            "SELECT c.eleve_id, e.nom, e.prenom, c.code FROM ent_san_consigne c
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.code = ANY ($2) AND {} AND e.fusionne_dans IS NULL
                AND (e.date_sortie IS NULL OR e.date_sortie > $3)
              ORDER BY e.nom, e.prenom, c.code",
            s2c::en_vigueur("$3")
        ))
        .bind(etab)
        .bind(&codes)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Fiches à confidentialité renforcée : masquées comme dans la liste des consignes (S2c).
        let tous: Vec<Uuid> = v
            .iter()
            .map(|e| e.eleve_id)
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        let profil = self.profil_champs_conn(&mut tx, etab, acteur, role).await?;
        let caches = self
            .proteges_caches_conn(&mut tx, etab, role, &profil, &tous)
            .await?;
        v.retain(|e| !caches.contains(&e.eleve_id));
        tx.commit().await.map_err(db)?;
        for e in &mut v {
            e.libelle = du_catalogue(&e.code)
                .map(|c| c.libelle)
                .unwrap_or("Consigne")
                .to_string();
        }
        self.tracer_acces_sante(etab, acteur, role, None, "crise")
            .await?;
        Ok(v)
    }

    /// Clore la situation (SAN-286) : toutes les évictions de la situation sont revenues ; bilan agrégé figé.
    pub async fn sante_crise_cloturer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        crise_id: Uuid,
    ) -> Result<CriseVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_piloter(&mut tx, etab, acteur, role).await?;
        let c = Self::s8_crise(&mut tx, etab, crise_id, true).await?;
        if c.close_le.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette situation est déjà close.",
            ));
        }
        let (cas, graves): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE niveau = 'grave') FROM ent_san_crise_cas
              WHERE etablissement_id = $1 AND crise_id = $2",
        )
        .bind(etab)
        .bind(crise_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (evictions, ouvertes): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE retour_le IS NULL) FROM ent_san_eviction
              WHERE etablissement_id = $1 AND crise_id = $2",
        )
        .bind(etab)
        .bind(crise_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouvertes > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Des évictions de cette situation n'ont pas de retour enregistré.",
            ));
        }
        let exports: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_san_crise_contacts WHERE etablissement_id = $1 AND crise_id = $2")
            .bind(etab)
            .bind(crise_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_san_crise SET close_le = now(), close_par = $3, bilan_cas = $4, bilan_graves = $5,
                            bilan_evictions = $6, bilan_exports = $7 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(crise_id)
            .bind(acteur)
            .bind(cas as i32)
            .bind(graves as i32)
            .bind(evictions as i32)
            .bind(exports as i32)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::CRISE_CLOSE,
            crise_id,
            None,
            Some(acteur),
        )
        .await?;
        let v = Self::s8_crise(&mut tx, etab, crise_id, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Évictions ───────────────────────────────────────────────────────────────────────────────────────────

    /// Enregistrer une éviction (SAN-283) : infirmerie du cercle ; dispense de présence sans cause à l'appel.
    pub async fn sante_eviction_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        e: EnregistrerEviction,
    ) -> Result<EvictionVue, EntDbError> {
        if !CAUSES.contains(&e.cause.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Cause d'éviction inconnue."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_cercle(&mut tx, etab, acteur, role).await?;
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let debut = e.debut.unwrap_or(jour);
        regles_crise::dates_eviction(debut, e.fin_prevue, jour)
            .map_err(|m| refus(RefusMetier::Invalide, m))?;
        let eleve_ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 AND fusionne_dans IS NULL)")
            .bind(etab)
            .bind(e.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !eleve_ok {
            return Err(introuvable());
        }
        if let Some(c) = e.crise_id {
            let crise = Self::s8_crise(&mut tx, etab, c, true).await?;
            if crise.close_le.is_some() {
                return Err(refus(RefusMetier::Conflit, "Cette situation est close."));
            }
        }
        let id = Uuid::new_v4();
        let situation_id = Uuid::new_v4();
        let fin_publiee = e
            .fin_prevue
            .unwrap_or(debut + Duration::days(EVICTION_DEFAUT_JOURS));
        let r = sqlx::query(
            "INSERT INTO ent_san_eviction (id, etablissement_id, eleve_id, crise_id, cause, debut, fin_prevue,
                                           certificat_requis, situation_id, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
            .bind(id)
            .bind(etab)
            .bind(e.eleve_id)
            .bind(e.crise_id)
            .bind(&e.cause)
            .bind(debut)
            .bind(e.fin_prevue)
            .bind(e.certificat_requis)
            .bind(situation_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await;
        if let Err(err) = r {
            if err
                .as_database_error()
                .is_some_and(|d| d.is_unique_violation())
            {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cet élève a déjà une éviction ouverte.",
                ));
            }
            return Err(db(err));
        }
        // Dispense de présence : ni cause, ni lien vers la santé, ni auteur (même règle que la remise, S2b).
        sqlx::query(
            "INSERT INTO ent_asd_situation (id, etablissement_id, eleve_id, nature, debut_jour, fin_jour, source,
                                            origine_ref_type, origine_ref_id, canal, cree_par)
             VALUES ($1, $2, $3, 'dispense_presence', $4, $5, 'socle', NULL, NULL, 'systeme', NULL)")
            .bind(situation_id)
            .bind(etab)
            .bind(e.eleve_id)
            .bind(debut)
            .bind(fin_publiee)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        s2c::evenement(
            &mut tx,
            etab,
            types::EVICTION,
            id,
            Some(e.eleve_id),
            Some(acteur),
        )
        .await?;
        let v = Self::s8_eviction(&mut tx, etab, id).await?;
        // L'appel ouvert est celui d'aujourd'hui, même pour une éviction antidatée.
        let aujourdhui = s2c::jour_etab(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        if let Err(err) = self.s2_rafraichir(etab, e.eleve_id, Some(aujourdhui)).await {
            tracing::warn!(
                ?err,
                "santé S8 : rafraîchissement de l'appel après éviction"
            );
        }
        self.tracer_acces_sante(etab, acteur, role, Some(e.eleve_id), "evictions")
            .await?;
        Ok(v)
    }

    async fn s8_eviction(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<EvictionVue, EntDbError> {
        sqlx::query_as(
            "SELECT v.id, v.eleve_id, e.nom, e.prenom, v.cause, v.debut, v.fin_prevue, v.certificat_requis, v.retour_le, v.crise_id
               FROM ent_san_eviction v JOIN ent_eleve e ON e.etablissement_id = v.etablissement_id AND e.id = v.eleve_id
              WHERE v.etablissement_id = $1 AND v.id = $2")
            .bind(etab)
            .bind(id)
            .fetch_optional(conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)
    }

    /// Retour d'éviction (CS-42) : certificat déposé si requis ; la dispense à l'appel s'arrête la veille du retour.
    pub async fn sante_eviction_retour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eviction_id: Uuid,
        r: RetourEviction,
    ) -> Result<EvictionVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_cercle(&mut tx, etab, acteur, role).await?;
        let ev: Option<(Uuid, NaiveDate, bool, Option<Uuid>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT eleve_id, debut, certificat_requis, situation_id, retour_le FROM ent_san_eviction
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(eviction_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (eleve, debut, requis, situation, deja) = ev.ok_or_else(introuvable)?;
        if deja.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "Le retour de cette éviction est déjà enregistré.",
            ));
        }
        let jour = s2c::jour_etab(&mut tx, etab).await?;
        let date = r.date.unwrap_or(jour);
        if date > jour || date < debut {
            return Err(refus(
                RefusMetier::Invalide,
                "Le retour n'est ni futur ni antérieur au début de l'éviction.",
            ));
        }
        if !regles_crise::retour_admis(requis, r.certificat_depose) {
            return Err(refus(
                RefusMetier::Conflit,
                "Le retour exige le certificat médical (sous pli).",
            ));
        }
        sqlx::query(
            "UPDATE ent_san_eviction SET retour_le = $3, retour_par = $4, certificat_depose = $5
                      WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eviction_id)
        .bind(date)
        .bind(acteur)
        .bind(r.certificat_depose)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(s) = situation {
            sqlx::query("UPDATE ent_asd_situation SET fin_jour = GREATEST(debut_jour, $3 - 1), modifie_le = now(),
                                etat = CASE WHEN $3 <= ent_aujourdhui_etab($1) THEN 'close' ELSE etat END
                          WHERE etablissement_id = $1 AND id = $2 AND etat = 'active'")
                .bind(etab)
                .bind(s)
                .bind(date)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let v = Self::s8_eviction(&mut tx, etab, eviction_id).await?;
        tx.commit().await.map_err(db)?;
        if let Err(err) = self.s2_rafraichir(etab, eleve, Some(date)).await {
            tracing::warn!(?err, "santé S8 : rafraîchissement de l'appel après retour");
        }
        self.tracer_acces_sante(etab, acteur, role, Some(eleve), "evictions")
            .await?;
        Ok(v)
    }

    /// Évictions ouvertes (cercle seul : la cause est un secret médical).
    pub async fn sante_evictions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EvictionVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s8_cercle(&mut tx, etab, acteur, role).await?;
        let v: Vec<EvictionVue> = sqlx::query_as(
            "SELECT v.id, v.eleve_id, e.nom, e.prenom, v.cause, v.debut, v.fin_prevue, v.certificat_requis, v.retour_le, v.crise_id
               FROM ent_san_eviction v JOIN ent_eleve e ON e.etablissement_id = v.etablissement_id AND e.id = v.eleve_id
              WHERE v.etablissement_id = $1 AND v.retour_le IS NULL ORDER BY v.debut, e.nom, e.prenom")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, None, "evictions")
            .await?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::regles_crise::*;
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn dates_et_retour_d_eviction() {
        let j = d(2026, 12, 5);
        assert!(dates_eviction(j, None, j).is_ok());
        assert!(dates_eviction(j, Some(d(2026, 12, 12)), j).is_ok());
        assert!(
            dates_eviction(d(2026, 12, 20), None, j).is_err(),
            "pas plus de 7 jours à l'avance"
        );
        assert!(
            dates_eviction(d(2026, 10, 1), None, j).is_err(),
            "pas de saisie très tardive"
        );
        assert!(
            dates_eviction(j, Some(d(2026, 12, 4)), j).is_err(),
            "fin avant début"
        );
        assert!(
            dates_eviction(j, Some(d(2027, 4, 1)), j).is_err(),
            "durée bornée"
        );
        assert!(retour_admis(false, false));
        assert!(retour_admis(true, true));
        assert!(!retour_admis(true, false), "certificat requis");
    }

    #[test]
    fn natures_references_et_risques() {
        assert!(nature_valide("canicule") && !nature_valide("zombie"));
        assert!(
            reference_valide("ARS-2026-114")
                && !reference_valide("ab")
                && !reference_valide("a\nb c")
        );
        assert!(consignes_du_risque("canicule").contains(&"eviter_chaleur"));
        assert!(consignes_du_risque("epidemie").is_empty());
        for c in consignes_du_risque("canicule") {
            assert!(
                du_catalogue(c).is_some(),
                "{c} absent du catalogue des consignes"
            );
        }
        assert_eq!(CAUSES.len(), 12);
    }

    /// R-S42 / séparation : aucun service de vie scolaire ou d'appel ne lit les évictions ni les cas.
    #[test]
    fn la_cause_d_eviction_ne_sort_pas_de_la_sante() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for e in std::fs::read_dir(&src).unwrap().flatten() {
            let nom = e.file_name().to_string_lossy().to_string();
            if nom.starts_with("assiduite") || nom.starts_with("appel") {
                let t = std::fs::read_to_string(e.path()).unwrap_or_default();
                assert!(
                    !t.contains("ent_san_eviction") && !t.contains("ent_san_crise"),
                    "{nom}"
                );
            }
        }
    }
}
