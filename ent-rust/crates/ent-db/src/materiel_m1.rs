//! Socle 44, lot M1 (migration 4400) : inventaire, prêts et retours, demandes d'intervention (conception `44_MATERIEL.md`).
//!
//! - **Droits** (catalogue existant, pas de nouvelle action) : gérer = `agenda.lieux.gerer` (direction, administrateur,
//!   secrétariat) ; signaler et suivre ses demandes = `agenda.lieux.lire` (tout le personnel) [H, conception §9].
//! - R-M2 un seul prêt ouvert par bien ; R-M3 on ne prête que ce qui est en service ; R-M5 emprunteur élève OU agent ;
//!   R-M7 les retards sont listés ; ils sont rappelés au seul emprunteur (RSM-133, `materiel_retards.rs`) ; R-M8 aucune facturation ; R-M10 un bien se réforme, il ne se supprime pas.
//! - Aucune donnée d'élève au-delà de l'identifiant de l'élève dans le prêt ; aucun motif.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Portee};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{interdit, texte, texte_opt, tx};

pub const CATEGORIES: [&str; 8] = [
    "informatique",
    "audiovisuel",
    "manuel",
    "cle",
    "sport",
    "laboratoire",
    "mobilier",
    "autre",
];
pub const ETATS_BIEN: [&str; 4] = ["en_service", "en_reparation", "perdu", "reforme"];
pub const NATURES: [&str; 3] = ["panne", "besoin", "securite"];
pub const URGENCES: [&str; 3] = ["basse", "normale", "haute"];
pub const ETATS_INTERVENTION: [&str; 4] = ["ouverte", "en_cours", "resolue", "refusee"];

#[derive(Debug, Clone, Deserialize)]
pub struct BienSaisie {
    pub etiquette: String,
    pub categorie: String,
    pub libelle: String,
    #[serde(default)]
    pub numero_serie: Option<String>,
    #[serde(default)]
    pub acquis_le: Option<NaiveDate>,
    #[serde(default)]
    pub lieu_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct BienVue {
    pub id: Uuid,
    pub etiquette: String,
    pub categorie: String,
    pub libelle: String,
    pub numero_serie: Option<String>,
    pub acquis_le: Option<NaiveDate>,
    pub lieu_libelle: Option<String>,
    pub etat: String,
    pub version: i32,
    /// Réservable (chariot, appareil mobile ; lot M3).
    pub reservable: bool,
    /// Prêt ouvert : le bien est actuellement chez quelqu'un (jamais son nom ici).
    pub prete: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EtatSaisie {
    /// `en_service`, `en_reparation`, `perdu` ou `reforme`.
    pub etat: String,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PretSaisie {
    pub bien_id: Uuid,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    #[serde(default)]
    pub user_id: Option<Uuid>,
    /// Prêt à une classe (lot M3) : un responsable agent nommé est alors obligatoire.
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub responsable_user_id: Option<Uuid>,
    pub retour_prevu: NaiveDate,
    #[serde(default)]
    pub etat_depart: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RetourSaisie {
    #[serde(default)]
    pub etat_retour: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct PretVue {
    pub id: Uuid,
    pub bien_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub eleve_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
    pub classe_id: Option<Uuid>,
    pub classe_libelle: Option<String>,
    pub responsable_user_id: Option<Uuid>,
    pub debut: NaiveDate,
    pub retour_prevu: NaiveDate,
    pub retour_le: Option<NaiveDate>,
    pub etat_depart: Option<String>,
    pub etat_retour: Option<String>,
    /// Ouvert et en retard à la date du jour de l'établissement (listé ; rappel à l'emprunteur par le passage quotidien).
    pub en_retard: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InterventionSaisie {
    #[serde(default)]
    pub bien_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_libelle: Option<String>,
    pub nature: String,
    #[serde(default)]
    pub urgence: Option<String>,
    pub description: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SuiviSaisie {
    pub etat: String,
    pub version: i32,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InterventionVue {
    pub id: Uuid,
    pub bien_id: Option<Uuid>,
    pub lieu_libelle: Option<String>,
    pub nature: String,
    pub urgence: String,
    pub description: String,
    pub etat: String,
    pub version: i32,
    pub cree_le: DateTime<Utc>,
    /// La demande est celle de l'acteur.
    pub mienne: bool,
}

/// Un emprunteur possible : un élève scolarisé ou un agent (identifiant et nom d'usage, rien d'autre).
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct EmprunteurVue {
    /// `eleve` ou `agent`.
    pub genre: String,
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}

/// Règles pures.
pub mod regles {
    /// Transitions admises d'une demande d'intervention : on avance, on ne rouvre pas une demande close.
    pub fn transition_admise(de: &str, vers: &str) -> bool {
        matches!(
            (de, vers),
            ("ouverte", "en_cours")
                | ("ouverte", "resolue")
                | ("ouverte", "refusee")
                | ("en_cours", "resolue")
                | ("en_cours", "refusee")
        )
    }

    /// Un bien se prête seulement en service.
    pub fn pretable(etat: &str) -> bool {
        etat == "en_service"
    }

    /// Passages d'état d'un bien : un bien réformé ne revient pas ; un bien perdu peut être retrouvé (retour en service).
    pub fn etat_admis(de: &str, vers: &str) -> bool {
        de != vers && de != "reforme"
    }
}

impl PgEnt {
    async fn materiel_droits(&self, a: &Acteur<'_>) -> Result<(bool, bool), EntDbError> {
        let d = self
            .droits_effectifs(a.etablissement_id, a.user_id, a.role)
            .await?;
        let a_droit = |x: Action| {
            d.iter()
                .any(|y| y.action == x && y.portee == Portee::Etablissement)
        };
        let gerer = a_droit(Action::AgendaLieuxGerer);
        Ok((gerer, gerer || a_droit(Action::AgendaLieuxLire)))
    }

    pub(crate) async fn materiel_gerer(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        if self.materiel_droits(a).await?.0 {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    pub(crate) async fn materiel_signaler(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        let (gerer, signaler) = self.materiel_droits(a).await?;
        if signaler {
            Ok(gerer)
        } else {
            Err(interdit())
        }
    }

    /// Crée un bien (gestionnaire).
    pub async fn materiel_bien_creer(
        &self,
        a: &Acteur<'_>,
        s: BienSaisie,
    ) -> Result<BienVue, EntDbError> {
        self.materiel_gerer(a).await?;
        if !CATEGORIES.contains(&s.categorie.as_str()) {
            return Err(invalide());
        }
        let etiquette = texte(&s.etiquette, 60)?;
        let libelle = texte(&s.libelle, 200)?;
        let serie = texte_opt(s.numero_serie.as_deref(), 100)?;
        let lieu = texte_opt(s.lieu_libelle.as_deref(), 120)?;
        let id = Uuid::new_v4();
        let mut t = tx(self, a).await?;
        let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_bien WHERE etablissement_id = $1 AND etiquette = $2)")
            .bind(a.etablissement_id)
            .bind(&etiquette)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if deja {
            return Err(conflit());
        }
        sqlx::query(
            "INSERT INTO ent_materiel_bien (id, etablissement_id, etiquette, categorie, libelle, numero_serie, acquis_le, lieu_libelle)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(&etiquette)
        .bind(&s.categorie)
        .bind(&libelle)
        .bind(&serie)
        .bind(s.acquis_le)
        .bind(&lieu)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, "cree", None).await?;
        let v = bien(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Liste l'inventaire (gestionnaire), filtrable par catégorie et état.
    pub async fn materiel_biens(
        &self,
        a: &Acteur<'_>,
        categorie: Option<&str>,
        etat: Option<&str>,
    ) -> Result<Vec<BienVue>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, BienVue>(&format!("{SELECT_BIEN} WHERE b.etablissement_id = $1 AND ($2::text IS NULL OR b.categorie = $2) AND ($3::text IS NULL OR b.etat = $3) ORDER BY b.etiquette LIMIT 1000"))
            .bind(a.etablissement_id)
            .bind(categorie)
            .bind(etat)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Retrouve un bien par son étiquette (lot M6, scan mobile) : tout le personnel qui peut signaler (pas seulement
    /// le gestionnaire), pour désigner l'objet d'une demande. Un bien inconnu de l'établissement est introuvable.
    pub async fn materiel_bien_par_etiquette(
        &self,
        a: &Acteur<'_>,
        etiquette: &str,
    ) -> Result<BienVue, EntDbError> {
        self.materiel_signaler(a).await?;
        let etiquette = texte(etiquette, 120)?;
        let mut t = tx(self, a).await?;
        let v = sqlx::query_as::<_, BienVue>(&format!(
            "{SELECT_BIEN} WHERE b.etablissement_id = $1 AND b.etiquette = $2"
        ))
        .bind(a.etablissement_id)
        .bind(&etiquette)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Change l'état d'un bien (réparation, perte, retour en service ; la réforme est une sortie, `materiel_sortie`). Un bien prêté ne change d'état qu'après son retour.
    pub async fn materiel_bien_etat(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: EtatSaisie,
    ) -> Result<BienVue, EntDbError> {
        self.materiel_gerer(a).await?;
        if !ETATS_BIEN.contains(&s.etat.as_str()) {
            return Err(invalide());
        }
        // La réforme est une sortie de l'inventaire : elle a sa procédure (décision, effacement, propriétaire).
        if s.etat == "reforme" {
            return Err(EntDbError::Refus(
                crate::service::RefusMetier::Invalide,
                "La réforme passe par la sortie de l'inventaire (décision, effacement des données, propriétaire).",
            ));
        }
        let mut t = tx(self, a).await?;
        let (actuel, version): (String, i32) = sqlx::query_as("SELECT etat, version FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if version != s.version || !regles::etat_admis(&actuel, &s.etat) {
            return Err(conflit());
        }
        let prete: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_pret WHERE etablissement_id = $1 AND bien_id = $2 AND retour_le IS NULL)")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if prete && s.etat != "perdu" {
            return Err(conflit());
        }
        sqlx::query("UPDATE ent_materiel_bien SET etat = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(&s.etat)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        if prete {
            // Perdu chez l'emprunteur : le prêt se clôt, le fait est tracé (pas de retour effectif réel : rendu = jour de la perte).
            sqlx::query("UPDATE ent_materiel_pret SET retour_le = ent_aujourdhui_etab($1), etat_retour = 'perdu' WHERE etablissement_id = $1 AND bien_id = $2 AND retour_le IS NULL")
                .bind(a.etablissement_id)
                .bind(id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        journaliser(&mut t, a, id, "etat_change", Some(&s.etat)).await?;
        let v = bien(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Cherche un emprunteur par nom (gestionnaire) : 2 caractères au moins, 20 résultats au plus. Le texte cherché n'est pas conservé.
    pub async fn materiel_emprunteurs(
        &self,
        a: &Acteur<'_>,
        q: &str,
    ) -> Result<Vec<EmprunteurVue>, EntDbError> {
        self.materiel_gerer(a).await?;
        let q = q.trim();
        if q.chars().count() < 2 || q.chars().count() > 60 {
            return Err(invalide());
        }
        let motif = format!(
            "%{}%",
            q.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        // Élèves protégés cachés à cet acteur : écartés avant la limite de 20.
        let proteges: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e.id FROM ent_eleve e WHERE e.etablissement_id = $1 AND ent_eleve_confidentiel($1, e.id)",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *tx(self, a).await?)
        .await
        .map_err(db)?;
        let caches: Vec<Uuid> = self
            .eleves_caches_au_tiers(a.etablissement_id, a.user_id, a.role, &proteges)
            .await?
            .into_iter()
            .collect();
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, EmprunteurVue>(
            "(SELECT 'eleve' AS genre, e.id, e.nom, e.prenom FROM ent_eleve e
               WHERE e.etablissement_id = $1 AND e.status = 'actif' AND (e.nom || ' ' || COALESCE(e.prenom, '')) ILIKE $2
                 AND NOT (e.id = ANY($3)))
             UNION ALL
             (SELECT 'agent' AS genre, p.user_id AS id, p.nom, p.prenom FROM ent_agent ag
                JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
               WHERE ag.etablissement_id = $1 AND p.user_id IS NOT NULL AND p.fusionnee_dans IS NULL
                 AND (p.nom || ' ' || COALESCE(p.prenom, '')) ILIKE $2)
             ORDER BY nom, prenom LIMIT 20",
        )
        .bind(a.etablissement_id)
        .bind(&motif)
        .bind(&caches)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Prête un bien à un élève ou à un agent (gestionnaire).
    pub async fn materiel_preter(
        &self,
        a: &Acteur<'_>,
        s: PretSaisie,
    ) -> Result<PretVue, EntDbError> {
        self.materiel_gerer(a).await?;
        let genres = usize::from(s.eleve_id.is_some())
            + usize::from(s.user_id.is_some())
            + usize::from(s.classe_id.is_some());
        if genres != 1 || s.classe_id.is_some() != s.responsable_user_id.is_some() {
            return Err(invalide());
        }
        let etat_depart = texte_opt(s.etat_depart.as_deref(), 200)?;
        let mut t = tx(self, a).await?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !regles::pretable(&etat) {
            return Err(conflit());
        }
        // Socle 44 RM5 : une clé de l'organigramme se remet par « Clés » (passe général, accusé, intervenant).
        let cle_suivie: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_cles_cle WHERE etablissement_id = $1 AND bien_id = $2)",
        )
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if cle_suivie {
            return Err(conflit());
        }
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(a.etablissement_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if s.retour_prevu < jour {
            return Err(invalide());
        }
        if let Some(e) = s.eleve_id {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(a.etablissement_id)
            .bind(e)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
            self.exiger_eleve_visible_conn(&mut t, a.etablissement_id, a.user_id, a.role, e)
                .await?;
        }
        if let Some(c) = s.classe_id {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(a.etablissement_id)
            .bind(c)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
        }
        for u in s.user_id.into_iter().chain(s.responsable_user_id) {
            let membre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2)")
                .bind(a.etablissement_id)
                .bind(u)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
            if !membre {
                return Err(introuvable());
            }
        }
        let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_pret WHERE etablissement_id = $1 AND bien_id = $2 AND retour_le IS NULL)")
            .bind(a.etablissement_id)
            .bind(s.bien_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if deja {
            return Err(conflit());
        }
        // R-M3 a posteriori : un bien réservé sur la période du prêt ne se prête pas (le gestionnaire annule d'abord la réservation).
        let reserve: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_reservation r WHERE r.etablissement_id = $1 AND r.bien_id = $2
               AND r.statut = 'confirmee' AND r.fin > now()
               AND ent_aujourdhui_etab($1, r.debut) <= $3)",
        )
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .bind(s.retour_prevu)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if reserve {
            return Err(conflit());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_materiel_pret (id, etablissement_id, bien_id, eleve_id, user_id, classe_id, responsable_user_id, debut, retour_prevu, etat_depart, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .bind(s.eleve_id)
        .bind(s.user_id)
        .bind(s.classe_id)
        .bind(s.responsable_user_id)
        .bind(jour)
        .bind(s.retour_prevu)
        .bind(&etat_depart)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, s.bien_id, "prete", None).await?;
        let v = pret(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Enregistre le retour d'un prêt (gestionnaire). La différence d'état est une constatation, jamais une facture (R-M8).
    pub async fn materiel_retour(
        &self,
        a: &Acteur<'_>,
        pret_id: Uuid,
        s: RetourSaisie,
    ) -> Result<PretVue, EntDbError> {
        self.materiel_gerer(a).await?;
        let etat_retour = texte_opt(s.etat_retour.as_deref(), 200)?;
        let mut t = tx(self, a).await?;
        let (bien_id, ouvert): (Uuid, bool) = sqlx::query_as("SELECT bien_id, retour_le IS NULL FROM ent_materiel_pret WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(pret_id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if !ouvert {
            return Err(conflit());
        }
        sqlx::query("UPDATE ent_materiel_pret SET retour_le = GREATEST(debut, ent_aujourdhui_etab($1)), etat_retour = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(pret_id)
            .bind(&etat_retour)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journaliser(&mut t, a, bien_id, "rendu", None).await?;
        let v = pret(&mut t, a, pret_id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Prêts ouverts (ou tous), les retards en tête (gestionnaire). Les rappels partent du passage quotidien, pas d'ici.
    pub async fn materiel_prets(
        &self,
        a: &Acteur<'_>,
        seulement_ouverts: bool,
        seulement_retards: bool,
    ) -> Result<Vec<PretVue>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        crate::materiel_pilotage::materiel_pilotage_tracer(&mut t, a, "prets", None, None).await?;
        let l = sqlx::query_as::<_, PretVue>(&format!(
            "{SELECT_PRET} WHERE p.etablissement_id = $1 AND (NOT $2 OR p.retour_le IS NULL)
               AND (NOT $3 OR (p.retour_le IS NULL AND p.retour_prevu < ent_aujourdhui_etab($1)))
             ORDER BY (p.retour_le IS NULL AND p.retour_prevu < ent_aujourdhui_etab($1)) DESC, p.retour_prevu LIMIT 1000"
        ))
        .bind(a.etablissement_id)
        .bind(seulement_ouverts)
        .bind(seulement_retards)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// « Mon matériel » : les prêts ouverts de l'acteur lui-même (agent).
    pub async fn materiel_mes_prets(&self, a: &Acteur<'_>) -> Result<Vec<PretVue>, EntDbError> {
        self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, PretVue>(&format!("{SELECT_PRET} WHERE p.etablissement_id = $1 AND (p.user_id = $2 OR p.responsable_user_id = $2) AND p.retour_le IS NULL ORDER BY p.retour_prevu"))
            .bind(a.etablissement_id)
            .bind(a.user_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// « Mon matériel » de tout compte (RSM-136) : les prêts à mon nom (agent), ceux de mon compte élève, ou ceux de mes
    /// enfants (liens ouverts : un responsable écarté par une interdiction n'y voit rien).
    pub async fn materiel_mon_materiel_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<ent_types::materiel::MonPretDto>, EntDbError> {
        let enfants: Vec<Uuid> = if role == "parent" {
            self.foyers
                .eleves_de("ent_eleve_lien_famille", etab, user)
                .await?
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        let mut t = crate::tenant_tx::TenantTx::begin(self.pool(), etab)
            .await
            .map_err(db)?;
        type Ligne = (
            Uuid,
            String,
            String,
            NaiveDate,
            NaiveDate,
            bool,
            Option<String>,
        );
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT p.id, b.etiquette, b.libelle, p.debut, p.retour_prevu,
                    p.retour_prevu < ent_aujourdhui_etab($1),
                    CASE WHEN p.eleve_id = ANY($3) THEN e.prenom END
               FROM ent_materiel_pret p
               JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id
               LEFT JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
              WHERE p.etablissement_id = $1 AND p.retour_le IS NULL
                AND (p.user_id = $2 OR p.responsable_user_id = $2 OR p.eleve_id = ANY($3)
                     OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2))
              ORDER BY p.retour_prevu, p.id LIMIT 500",
        )
        .bind(etab)
        .bind(user)
        .bind(&enfants)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(id, etiquette, libelle, debut, retour_prevu, en_retard, enfant)| {
                    ent_types::materiel::MonPretDto {
                        id,
                        etiquette,
                        libelle,
                        debut,
                        retour_prevu,
                        en_retard,
                        enfant,
                    }
                },
            )
            .collect())
    }

    /// Signale une panne, un besoin ou un risque (tout le personnel). Une demande ouverte sur le même bien n'est pas doublée.
    pub async fn materiel_intervention_ouvrir(
        &self,
        a: &Acteur<'_>,
        s: InterventionSaisie,
    ) -> Result<InterventionVue, EntDbError> {
        self.materiel_signaler(a).await?;
        if !NATURES.contains(&s.nature.as_str()) {
            return Err(invalide());
        }
        let urgence = s.urgence.clone().unwrap_or_else(|| "normale".into());
        if !URGENCES.contains(&urgence.as_str()) {
            return Err(invalide());
        }
        let description = texte(&s.description, 1000)?;
        let lieu = texte_opt(s.lieu_libelle.as_deref(), 120)?;
        if s.bien_id.is_none() && lieu.is_none() {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        if let Some(b) = s.bien_id {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2)")
                .bind(a.etablissement_id)
                .bind(b)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
            let doublon: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_intervention WHERE etablissement_id = $1 AND bien_id = $2 AND etat IN ('ouverte','en_cours'))")
                .bind(a.etablissement_id)
                .bind(b)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
            if doublon {
                return Err(conflit());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_materiel_intervention (id, etablissement_id, bien_id, lieu_libelle, demandeur_user_id, nature, urgence, description)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .bind(&lieu)
        .bind(a.user_id)
        .bind(&s.nature)
        .bind(&urgence)
        .bind(&description)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        suivre(&mut t, a, id, "ouverte", None).await?;
        crate::materiel_astreinte::alerter(&mut t, a.etablissement_id, id, Utc::now()).await?;
        let v = intervention(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// File des demandes : toutes pour un gestionnaire (urgence puis ancienneté), les siennes pour les autres.
    pub async fn materiel_interventions(
        &self,
        a: &Acteur<'_>,
        ouvertes_seulement: bool,
    ) -> Result<Vec<InterventionVue>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, InterventionVue>(&format!(
            "{SELECT_INTERVENTION} WHERE i.etablissement_id = $1 AND ($2 OR i.demandeur_user_id = $3)
               AND (NOT $4 OR i.etat IN ('ouverte','en_cours'))
             ORDER BY (i.etat IN ('ouverte','en_cours')) DESC,
                      CASE i.urgence WHEN 'haute' THEN 0 WHEN 'normale' THEN 1 ELSE 2 END, i.cree_le LIMIT 500"
        ))
        .bind(a.etablissement_id)
        .bind(gerer)
        .bind(a.user_id)
        .bind(ouvertes_seulement)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Fait avancer une demande (gestionnaire) : en cours, résolue ou refusée ; le refus se motive.
    pub async fn materiel_intervention_suivre(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: SuiviSaisie,
    ) -> Result<InterventionVue, EntDbError> {
        self.materiel_gerer(a).await?;
        if !ETATS_INTERVENTION.contains(&s.etat.as_str()) {
            return Err(invalide());
        }
        let note = texte_opt(s.note.as_deref(), 1000)?;
        if s.etat == "refusee" && note.is_none() {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let (etat, version): (String, i32) = sqlx::query_as("SELECT etat, version FROM ent_materiel_intervention WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if version != s.version || !regles::transition_admise(&etat, &s.etat) {
            return Err(conflit());
        }
        sqlx::query("UPDATE ent_materiel_intervention SET etat = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(&s.etat)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        suivre(&mut t, a, id, &s.etat, note.as_deref()).await?;
        let v = intervention(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// RSM-175 : « toujours en panne ». Le demandeur (ou un gestionnaire) rouvre une demande résolue depuis 30 jours au plus.
    pub async fn materiel_intervention_rouvrir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<InterventionVue, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let (etat, demandeur, bien): (String, Uuid, Option<Uuid>) = sqlx::query_as(
            "SELECT etat, demandeur_user_id, bien_id FROM ent_materiel_intervention WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        // La demande d'un autre n'existe pas pour qui ne gère pas.
        if !gerer && demandeur != a.user_id {
            return Err(introuvable());
        }
        let recente: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_intervention_suivi WHERE etablissement_id = $1 AND intervention_id = $2
                AND vers_etat = 'resolue' AND cree_le > now() - interval '30 days')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let deja_ouverte: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_intervention WHERE etablissement_id = $1 AND bien_id = $2 AND etat IN ('ouverte','en_cours'))",
        )
        .bind(a.etablissement_id)
        .bind(bien)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if etat != "resolue" || !recente || deja_ouverte {
            return Err(conflit());
        }
        sqlx::query("UPDATE ent_materiel_intervention SET etat = 'ouverte', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        suivre(
            &mut t,
            a,
            id,
            "ouverte",
            Some("Rouverte : le problème persiste."),
        )
        .await?;
        crate::materiel_astreinte::alerter(&mut t, a.etablissement_id, id, Utc::now()).await?;
        let v = intervention(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }
}

const SELECT_BIEN: &str = "SELECT b.id, b.etiquette, b.categorie, b.libelle, b.numero_serie, b.acquis_le, b.lieu_libelle, b.etat, b.version, b.reservable,
    EXISTS (SELECT 1 FROM ent_materiel_pret p WHERE p.etablissement_id = b.etablissement_id AND p.bien_id = b.id AND p.retour_le IS NULL) AS prete
    FROM ent_materiel_bien b";

const SELECT_PRET: &str = "SELECT p.id, p.bien_id, b.etiquette, b.libelle, p.eleve_id, p.user_id, p.classe_id, c.libelle AS classe_libelle, p.responsable_user_id,
    p.debut, p.retour_prevu, p.retour_le, p.etat_depart, p.etat_retour,
    (p.retour_le IS NULL AND p.retour_prevu < ent_aujourdhui_etab(p.etablissement_id)) AS en_retard
    FROM ent_materiel_pret p JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id
    LEFT JOIN ent_classe c ON c.id = p.classe_id AND c.etablissement_id = p.etablissement_id";

const SELECT_INTERVENTION: &str = "SELECT i.id, i.bien_id, i.lieu_libelle, i.nature, i.urgence, i.description, i.etat, i.version, i.cree_le,
    (i.demandeur_user_id = $3) AS mienne FROM ent_materiel_intervention i";

async fn bien(c: &mut PgConnection, a: &Acteur<'_>, id: Uuid) -> Result<BienVue, EntDbError> {
    sqlx::query_as::<_, BienVue>(&format!(
        "{SELECT_BIEN} WHERE b.etablissement_id = $1 AND b.id = $2"
    ))
    .bind(a.etablissement_id)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn pret(c: &mut PgConnection, a: &Acteur<'_>, id: Uuid) -> Result<PretVue, EntDbError> {
    sqlx::query_as::<_, PretVue>(&format!(
        "{SELECT_PRET} WHERE p.etablissement_id = $1 AND p.id = $2"
    ))
    .bind(a.etablissement_id)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn intervention(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    id: Uuid,
) -> Result<InterventionVue, EntDbError> {
    sqlx::query_as::<_, InterventionVue>(&format!(
        "{SELECT_INTERVENTION} WHERE i.etablissement_id = $1 AND i.id = $2"
    ))
    .bind(a.etablissement_id)
    .bind(id)
    .bind(a.user_id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn journaliser(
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

async fn suivre(
    c: &mut PgConnection,
    a: &Acteur<'_>,
    intervention: Uuid,
    etat: &str,
    note: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_materiel_intervention_suivi (id, etablissement_id, intervention_id, vers_etat, note, par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(intervention)
        .bind(etat)
        .bind(note)
        .bind(a.user_id)
        .execute(c)
        .await
        .map_err(db)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::regles::*;

    #[test]
    fn transitions() {
        assert!(transition_admise("ouverte", "en_cours"));
        assert!(transition_admise("en_cours", "resolue"));
        assert!(!transition_admise("resolue", "ouverte"));
        assert!(!transition_admise("refusee", "en_cours"));
        assert!(!transition_admise("en_cours", "en_cours"));
    }

    #[test]
    fn biens() {
        assert!(pretable("en_service"));
        assert!(!pretable("en_reparation") && !pretable("perdu") && !pretable("reforme"));
        assert!(etat_admis("perdu", "en_service"));
        assert!(!etat_admis("reforme", "en_service"));
        assert!(!etat_admis("en_service", "en_service"));
    }
}
