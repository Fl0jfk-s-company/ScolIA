//! Socle 45 (CDI), lot BIB2 : catégories d'emprunteurs, cartes à jeton, prêt, retour, prolongation, déliement
//! (`docs/socles/45_CDI.md` §10, R-CDI1, R-CDI2, R-CDI7, R-CDI9, R-CDI21, R-CDI23).
//!
//! * un retard ou le maximum atteint ne bloque que **le prêt suivant** et se déroge avec un motif (R-CDI7) ;
//! * la carte porte un jeton opaque : seule son empreinte est stockée, le jeton n'est rendu qu'à l'émission (R-CDI9) ;
//! * un retour sans prêt connu est une **anomalie** consignée, jamais une erreur bloquante ;
//! * le lien nominatif d'un prêt clos est délié après le délai du paramétrage (R-CDI2) ;
//! * aucune liste nominative de retardataires n'est produite (R-CDI4) : on ne rend que l'état d'un emprunteur identifié
//!   par sa carte, et des comptes.
//!
//! Hors de ce lot : réservations, relances (envois, socle 8), perte et facture (BIB7), séries de classe (BIB4),
//! suspension des échéances pendant les vacances (R-CDI8, avec le calendrier du socle 5).

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::{
    duree_nature_par_defaut, echeance_pret, empreinte_badge, refus_pret, regle_par_defaut,
    CategorieEmprunteur, EtatExemplaire, NatureNotice, StatutExemplaire,
};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi::journaliser_exemplaire;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct CategorieVue {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub max_documents: i32,
    pub duree_jours: i32,
    pub prolongations: i32,
    pub reservation: bool,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReglerCategorie {
    pub max_documents: i32,
    pub duree_jours: i32,
    pub prolongations: i32,
    pub reservation: bool,
    pub version: i32,
}

/// Une personne à qui émettre une carte : identité minimale et présence d'une carte active. Rien d'autre.
#[derive(Debug, Clone, Serialize)]
pub struct PersonneCarteVue {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub a_carte: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CarteEmise {
    pub carte_id: Uuid,
    /// Jeton à imprimer en code-barres : **rendu une seule fois**, jamais relisible.
    pub jeton: String,
    pub categorie: String,
}

/// Identité minimale d'un emprunteur au comptoir (R-CDI21) : nom, prénom, catégorie, comptes. Rien d'autre.
#[derive(Debug, Clone, Serialize)]
pub struct EmprunteurVue {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub categorie: String,
    pub max_documents: i32,
    pub en_cours: i64,
    pub en_retard: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PretVue {
    pub id: Uuid,
    pub exemplaire_id: Uuid,
    pub code_barres: String,
    pub titre: Option<String>,
    pub ouvert_le: DateTime<Utc>,
    pub echeance: NaiveDate,
    pub prolongations: i32,
    pub en_retard: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirPret {
    /// Jeton lu sur la carte ; vide quand l'emprunteur a été retrouvé par son nom (`personne_id`).
    #[serde(default)]
    pub jeton: String,
    /// CDI-147 : emprunteur choisi dans la recherche par nom (sa carte active fait foi pour la catégorie).
    #[serde(default)]
    pub personne_id: Option<Uuid>,
    pub code_barres: String,
    /// Dérogation (retard, maximum atteint) : motif obligatoire.
    pub derogation_motif: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EnregistrerRetour {
    pub code_barres: String,
    /// État constaté au retour ; absent : inchangé.
    pub etat: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatRetour {
    /// `rendu` ou `anomalie` (retour d'un exemplaire qui n'était pas prêté : consigné, jamais bloquant).
    pub resultat: &'static str,
    pub exemplaire_id: Uuid,
    pub pret_id: Option<Uuid>,
    pub en_retard: bool,
}

pub(crate) fn invalide(m: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, m)
}
pub(crate) fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

fn libelle_categorie(c: CategorieEmprunteur) -> &'static str {
    match c {
        CategorieEmprunteur::EleveCollege => "Élève de collège",
        CategorieEmprunteur::EleveLycee => "Élève de lycée",
        CategorieEmprunteur::EleveInterne => "Élève interne",
        CategorieEmprunteur::Personnel => "Personnel",
        CategorieEmprunteur::Intervenant => "Intervenant",
    }
}

fn categorie_depuis(r: &sqlx::postgres::PgRow) -> CategorieVue {
    CategorieVue {
        id: r.get("id"),
        code: r.get("code"),
        libelle: r.get("libelle"),
        max_documents: r.get("max_documents"),
        duree_jours: r.get("duree_jours"),
        prolongations: r.get("prolongations"),
        reservation: r.get("reservation"),
        version: r.get("version"),
    }
}

/// Règle effective pour une catégorie et une nature : (prêtable, durée en jours).
pub(crate) async fn regle_effective(
    c: &mut PgConnection,
    etab: Uuid,
    categorie: Uuid,
    duree_categorie: i32,
    nature: Option<NatureNotice>,
) -> Result<(bool, i32), EntDbError> {
    let Some(n) = nature else {
        return Ok((true, duree_categorie));
    };
    let r = sqlx::query("SELECT duree_jours, pretable FROM ent_pret_regle_nature WHERE etablissement_id = $1 AND categorie_id = $2 AND nature_code = $3")
        .bind(etab)
        .bind(categorie)
        .bind(n.code())
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?;
    Ok(match r {
        Some(r) => (
            r.get("pretable"),
            r.get::<Option<i32>, _>("duree_jours")
                .unwrap_or(duree_categorie),
        ),
        None => (
            true,
            duree_nature_par_defaut(n)
                .map(|d| d.min(duree_categorie))
                .unwrap_or(duree_categorie),
        ),
    })
}

pub(crate) async fn fait_pret(
    c: &mut PgConnection,
    etab: Uuid,
    pret: Option<Uuid>,
    exemplaire: Uuid,
    type_: &str,
    acteur: Uuid,
    motif: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_pret_fait (id, etablissement_id, pret_id, exemplaire_id, type, acteur_user_id, motif) VALUES ($1,$2,$3,$4,$5,$6,$7)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(pret)
        .bind(exemplaire)
        .bind(type_)
        .bind(acteur)
        .bind(motif)
        .execute(c)
        .await
        .map_err(db)?;
    Ok(())
}

impl PgEnt {
    pub(crate) async fn pret_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ── CDI-103 : catégories et règles ──

    /// Pose les cinq catégories avec leurs valeurs par défaut (D-023) et les durées courtes des DVD et revues.
    /// Idempotent : ne touche pas à une catégorie déjà réglée.
    pub async fn cdi_categories_amorcer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CategorieVue>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for c in CategorieEmprunteur::TOUS {
            let (max, duree, prol) = regle_par_defaut(*c);
            sqlx::query(
                "INSERT INTO ent_pret_categorie (id, etablissement_id, code, libelle, max_documents, duree_jours, prolongations)
                 VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (etablissement_id, code) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(c.code())
            .bind(libelle_categorie(*c))
            .bind(max)
            .bind(duree)
            .bind(prol)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let rows = sqlx::query(
            "SELECT * FROM ent_pret_categorie WHERE etablissement_id = $1 ORDER BY code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(categorie_depuis).collect())
    }

    pub async fn cdi_categories_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CategorieVue>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT * FROM ent_pret_categorie WHERE etablissement_id = $1 ORDER BY code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(categorie_depuis).collect())
    }

    pub async fn cdi_categorie_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: ReglerCategorie,
    ) -> Result<CategorieVue, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        if !(0..=100).contains(&r.max_documents)
            || !(1..=365).contains(&r.duree_jours)
            || !(0..=10).contains(&r.prolongations)
        {
            return Err(invalide(
                "maximum 0 à 100, durée 1 à 365 jours, prolongations 0 à 10",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_pret_categorie SET max_documents=$3, duree_jours=$4, prolongations=$5, reservation=$6, version=version+1, modifie_le=now()
              WHERE etablissement_id=$1 AND id=$2 AND version=$7",
        )
        .bind(etab)
        .bind(id)
        .bind(r.max_documents)
        .bind(r.duree_jours)
        .bind(r.prolongations)
        .bind(r.reservation)
        .bind(r.version)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            let existe: Option<i32> = sqlx::query_scalar(
                "SELECT 1 FROM ent_pret_categorie WHERE etablissement_id=$1 AND id=$2",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            return Err(if existe.is_some() {
                conflit("la catégorie a changé : relire avant d'enregistrer")
            } else {
                introuvable()
            });
        }
        let row =
            sqlx::query("SELECT * FROM ent_pret_categorie WHERE etablissement_id=$1 AND id=$2")
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(categorie_depuis(&row))
    }

    // ── CDI-150 : cartes ──

    /// Émet la carte d'une personne (révoque l'éventuelle carte active). Le jeton n'est rendu qu'ici.
    /// Recherche d'une personne pour lui émettre une carte (2 caractères au moins, 20 résultats au plus).
    pub async fn cdi_personnes_chercher_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        q: &str,
    ) -> Result<Vec<PersonneCarteVue>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let t = q.trim();
        if t.chars().count() < 2 {
            return Err(invalide("recherche : 2 caractères au moins"));
        }
        if t.chars().count() > 60 {
            return Err(invalide("recherche : 60 caractères au plus"));
        }
        let motif = format!(
            "%{}%",
            t.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT p.id, p.nom, p.prenom,
                    EXISTS (SELECT 1 FROM ent_pret_carte k WHERE k.etablissement_id = p.etablissement_id AND k.personne_id = p.id AND k.revoquee_le IS NULL) AS a_carte
               FROM ent_personne p
              WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL
                AND (p.nom || ' ' || COALESCE(p.prenom, '') ILIKE $2 OR COALESCE(p.prenom, '') || ' ' || p.nom ILIKE $2)
              ORDER BY p.nom, p.prenom
              LIMIT 20",
        )
        .bind(etab)
        .bind(motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| PersonneCarteVue {
                personne_id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                a_carte: r.get("a_carte"),
            })
            .collect())
    }

    pub async fn cdi_carte_emettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        personne_id: Uuid,
        categorie: &str,
    ) -> Result<CarteEmise, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let cat = CategorieEmprunteur::parse(categorie)
            .ok_or_else(|| invalide("catégorie d'emprunteur inconnue"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_personne WHERE id = $1 AND etablissement_id = $2 AND fusionnee_dans IS NULL")
            .bind(personne_id)
            .bind(etab)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if p.is_none() {
            return Err(introuvable());
        }
        let cat_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_pret_categorie WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(cat.code())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("catégories non initialisées : les amorcer d'abord"))?;
        sqlx::query("UPDATE ent_pret_carte SET revoquee_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND personne_id = $2 AND revoquee_le IS NULL")
            .bind(etab)
            .bind(personne_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let jeton = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let carte_id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_pret_carte (id, etablissement_id, personne_id, categorie_id, jeton_empreinte, emise_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(carte_id)
            .bind(etab)
            .bind(personne_id)
            .bind(cat_id)
            .bind(empreinte_badge(etab, &jeton))
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(CarteEmise {
            carte_id,
            jeton,
            categorie: cat.code().to_string(),
        })
    }

    pub async fn cdi_carte_revoquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        personne_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_pret_carte SET revoquee_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND personne_id = $2 AND revoquee_le IS NULL")
            .bind(etab)
            .bind(personne_id)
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

    /// Carte active → (personne, catégorie).
    pub(crate) async fn carte_active(
        c: &mut PgConnection,
        etab: Uuid,
        jeton: &str,
    ) -> Result<(Uuid, CategorieVue), EntDbError> {
        let r = sqlx::query(
            "SELECT k.personne_id, c.* FROM ent_pret_carte k
               JOIN ent_pret_categorie c ON c.etablissement_id = k.etablissement_id AND c.id = k.categorie_id
              WHERE k.etablissement_id = $1 AND k.jeton_empreinte = $2 AND k.revoquee_le IS NULL",
        )
        .bind(etab)
        .bind(empreinte_badge(etab, jeton))
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        // Même message pour une carte inconnue ou révoquée : rien à deviner.
        .ok_or_else(|| refus(RefusMetier::Invalide, "carte inconnue ou révoquée"))?;
        Ok((r.get("personne_id"), categorie_depuis(&r)))
    }

    /// L'emprunteur au comptoir : par la carte lue, ou par la personne retrouvée au nom (CDI-147), qui doit avoir une carte.
    pub(crate) async fn porteur(
        c: &mut PgConnection,
        etab: Uuid,
        jeton: &str,
        personne: Option<Uuid>,
    ) -> Result<(Uuid, CategorieVue), EntDbError> {
        let Some(personne) = personne else {
            return Self::carte_active(c, etab, jeton).await;
        };
        let r = sqlx::query(
            "SELECT k.personne_id, c.* FROM ent_pret_carte k
               JOIN ent_pret_categorie c ON c.etablissement_id = k.etablissement_id AND c.id = k.categorie_id
              WHERE k.etablissement_id = $1 AND k.personne_id = $2 AND k.revoquee_le IS NULL",
        )
        .bind(etab)
        .bind(personne)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(|| refus(RefusMetier::Invalide, "cette personne n'a pas de carte : émettez-en une"))?;
        Ok((r.get("personne_id"), categorie_depuis(&r)))
    }

    pub(crate) async fn comptes(
        c: &mut PgConnection,
        etab: Uuid,
        personne: Uuid,
        aujourdhui: NaiveDate,
    ) -> Result<(i64, i64), EntDbError> {
        let r = sqlx::query(
            "SELECT count(*) AS en_cours, count(*) FILTER (WHERE echeance < $3) AS en_retard FROM ent_pret
              WHERE etablissement_id = $1 AND emprunteur_personne_id = $2 AND etat = 'ouvert' AND serie_pret_id IS NULL",
        )
        .bind(etab)
        .bind(personne)
        .bind(aujourdhui)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        Ok((r.get("en_cours"), r.get("en_retard")))
    }

    /// Scan de la carte au comptoir : identité minimale et comptes (R-CDI21).
    pub async fn cdi_emprunteur_par_carte_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jeton: &str,
    ) -> Result<EmprunteurVue, EntDbError> {
        self.cdi_emprunteur_for_actor(etab, acteur, role, jeton, None)
            .await
    }

    /// Comme par la carte, ou par la personne choisie dans la recherche par nom.
    pub async fn cdi_emprunteur_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jeton: &str,
        personne: Option<Uuid>,
    ) -> Result<EmprunteurVue, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (personne, cat) = Self::porteur(&mut tx, etab, jeton, personne).await?;
        let ident = sqlx::query(
            "SELECT nom, prenom FROM ent_personne WHERE id = $1 AND etablissement_id = $2",
        )
        .bind(personne)
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (en_cours, en_retard) =
            Self::comptes(&mut tx, etab, personne, domain_eleve::horloge::jour_paris()).await?;
        tx.commit().await.map_err(db)?;
        Ok(EmprunteurVue {
            personne_id: personne,
            nom: ident.get("nom"),
            prenom: ident.get("prenom"),
            categorie: cat.code,
            max_documents: cat.max_documents,
            en_cours,
            en_retard,
        })
    }

    /// Prêts en cours d'un emprunteur (avec titres) : comptoir seulement, jamais une liste de classe (R-CDI4).
    pub async fn cdi_prets_en_cours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jeton: &str,
    ) -> Result<Vec<PretVue>, EntDbError> {
        self.cdi_prets_de_for_actor(etab, acteur, role, jeton, None)
            .await
    }

    pub async fn cdi_prets_de_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jeton: &str,
        personne: Option<Uuid>,
    ) -> Result<Vec<PretVue>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (personne, _) = Self::porteur(&mut tx, etab, jeton, personne).await?;
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let rows = sqlx::query(
            "SELECT p.id, p.exemplaire_id, e.code_barres, n.titre, p.ouvert_le, p.echeance, p.prolongations
               FROM ent_pret p JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
               LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE p.etablissement_id = $1 AND p.emprunteur_personne_id = $2 AND p.etat = 'ouvert' ORDER BY p.echeance, p.id",
        )
        .bind(etab)
        .bind(personne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| PretVue {
                id: r.get("id"),
                exemplaire_id: r.get("exemplaire_id"),
                code_barres: r.get("code_barres"),
                titre: r.get("titre"),
                ouvert_le: r.get("ouvert_le"),
                echeance: r.get("echeance"),
                prolongations: r.get("prolongations"),
                en_retard: r.get::<NaiveDate, _>("echeance") < aujourdhui,
            })
            .collect())
    }

    // ── CDI-151 à CDI-155 : prêt, retour, prolongation ──

    pub async fn cdi_pret_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: OuvrirPret,
    ) -> Result<PretVue, EntDbError> {
        self.ouvrir_origine(etab, acteur, role, o, "comptoir").await
    }

    /// CDI-160 : prêt depuis l'internat, le soir. Même contrôles que le comptoir, mais réservé aux cartes d'élèves
    /// internes (catégorie restreinte) ; l'habilitation est le droit de prêter, attribué au surveillant par son modèle.
    pub async fn cdi_pret_internat_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: OuvrirPret,
    ) -> Result<PretVue, EntDbError> {
        self.ouvrir_origine(etab, acteur, role, o, "internat").await
    }

    async fn ouvrir_origine(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        o: OuvrirPret,
        origine: &'static str,
    ) -> Result<PretVue, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let motif = match o
            .derogation_motif
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(m) if texte_ligne(m, 3, 300) => Some(m.to_string()),
            Some(_) => {
                return Err(invalide(
                    "motif de dérogation : 3 à 300 caractères sur une ligne",
                ))
            }
        };
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (personne, cat) = Self::porteur(&mut tx, etab, &o.jeton, o.personne_id).await?;
        if origine == "internat" && cat.code != CategorieEmprunteur::EleveInterne.code() {
            return Err(conflit("prêt à l'internat : carte d'élève interne requise"));
        }
        let ex = sqlx::query(
            "SELECT e.id, e.statut, e.version, e.domaine, n.nature_code, n.titre
               FROM ent_exemplaire e LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE e.etablissement_id = $1 AND e.code_barres = $2 FOR UPDATE OF e",
        )
        .bind(etab)
        .bind(o.code_barres.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let exemplaire: Uuid = ex.get("id");
        let mut statut = StatutExemplaire::parse(&ex.get::<String, _>("statut"))
            .ok_or_else(|| invalide("statut inconnu"))?;
        // Un exemplaire mis de côté se prête à la personne qui l'a réservé, et à elle seule.
        let a_retirer = if statut == StatutExemplaire::Reserve {
            crate::cdi_reservation::reservation_a_retirer(&mut tx, etab, personne, exemplaire)
                .await?
        } else {
            None
        };
        if a_retirer.is_some() {
            statut = StatutExemplaire::Disponible;
        }
        let statut_avant = if a_retirer.is_some() {
            "reserve"
        } else {
            "disponible"
        };
        let nature = ex
            .get::<Option<String>, _>("nature_code")
            .and_then(|n| NatureNotice::parse(&n));
        let (pretable, duree) =
            regle_effective(&mut tx, etab, cat.id, cat.duree_jours, nature).await?;
        let (en_cours, en_retard) = Self::comptes(&mut tx, etab, personne, aujourdhui).await?;
        if let Some(m) = refus_pret(
            statut,
            pretable,
            cat.max_documents,
            en_cours as i32,
            en_retard as i32,
            motif.is_some(),
        ) {
            return Err(conflit(m));
        }
        let pret = Uuid::new_v4();
        let echeance = crate::cdi_calendrier::echeance_ouverte(
            &mut tx,
            etab,
            echeance_pret(aujourdhui, duree),
        )
        .await?;
        sqlx::query(
            "INSERT INTO ent_pret (id, etablissement_id, exemplaire_id, emprunteur_personne_id, categorie_id, echeance, derogation_motif, ouvert_par, origine)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(pret)
        .bind(etab)
        .bind(exemplaire)
        .bind(personne)
        .bind(cat.id)
        .bind(echeance)
        .bind(&motif)
        .bind(acteur)
        .bind(origine)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_exemplaire SET statut = 'en_pret', version = version + 1, modifie_le = now(), modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(exemplaire)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_exemplaire(
            &mut tx,
            etab,
            exemplaire,
            "statut",
            Some(statut_avant),
            Some("en_pret"),
            acteur,
            None,
        )
        .await?;
        if let Some(res) = a_retirer {
            crate::cdi_reservation::retirer_reservation(&mut tx, etab, res, Utc::now()).await?;
        }
        fait_pret(
            &mut tx,
            etab,
            Some(pret),
            exemplaire,
            "ouverture",
            acteur,
            None,
        )
        .await?;
        if let Some(m) = &motif {
            fait_pret(
                &mut tx,
                etab,
                Some(pret),
                exemplaire,
                "derogation",
                acteur,
                Some(m),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(PretVue {
            id: pret,
            exemplaire_id: exemplaire,
            code_barres: o.code_barres.trim().to_string(),
            titre: ex.get("titre"),
            ouvert_le: Utc::now(),
            echeance,
            prolongations: 0,
            en_retard: false,
        })
    }

    /// Retour au scan : n'importe où, jamais bloquant. Un exemplaire non prêté ouvre une anomalie.
    pub async fn cdi_pret_retour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: EnregistrerRetour,
    ) -> Result<ResultatRetour, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let etat = match r.etat.as_deref() {
            None => None,
            Some(s) => Some(
                EtatExemplaire::parse(s).ok_or_else(|| invalide("état d'exemplaire inconnu"))?,
            ),
        };
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ex = sqlx::query("SELECT id, statut, etat FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2 FOR UPDATE")
            .bind(etab)
            .bind(r.code_barres.trim())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let exemplaire: Uuid = ex.get("id");
        let pret = sqlx::query("SELECT id, echeance, serie_pret_id FROM ent_pret WHERE etablissement_id = $1 AND exemplaire_id = $2 AND etat = 'ouvert' FOR UPDATE")
            .bind(etab)
            .bind(exemplaire)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let Some(pret) = pret else {
            fait_pret(
                &mut tx,
                etab,
                None,
                exemplaire,
                "retour_sans_pret",
                acteur,
                None,
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Ok(ResultatRetour {
                resultat: "anomalie",
                exemplaire_id: exemplaire,
                pret_id: None,
                en_retard: false,
            });
        };
        let pret_id: Uuid = pret.get("id");
        let en_retard = pret.get::<NaiveDate, _>("echeance") < aujourdhui;
        sqlx::query("UPDATE ent_pret SET etat = 'rendu', rendu_le = now(), rendu_par = $3, etat_retour = $4, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(pret_id)
            .bind(acteur)
            .bind(etat.map(|e| e.code()))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let statut_av: String = ex.get("statut");
        // Un exemplaire déclaré « hors service » au retour ne revient pas en circulation.
        let nouveau = if matches!(etat, Some(EtatExemplaire::HorsService)) {
            "en_reparation"
        } else {
            "disponible"
        };
        sqlx::query("UPDATE ent_exemplaire SET statut = $3, etat = COALESCE($4, etat), version = version + 1, modifie_le = now(), modifie_par = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(exemplaire)
            .bind(nouveau)
            .bind(etat.map(|e| e.code()))
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_exemplaire(
            &mut tx,
            etab,
            exemplaire,
            "statut",
            Some(&statut_av),
            Some(nouveau),
            acteur,
            None,
        )
        .await?;
        if let Some(e) = etat {
            let av: String = ex.get("etat");
            if av != e.code() {
                journaliser_exemplaire(
                    &mut tx,
                    etab,
                    exemplaire,
                    "etat",
                    Some(&av),
                    Some(e.code()),
                    acteur,
                    None,
                )
                .await?;
            }
        }
        fait_pret(
            &mut tx,
            etab,
            Some(pret_id),
            exemplaire,
            "retour",
            acteur,
            None,
        )
        .await?;
        if let Some(serie) = pret.get::<Option<Uuid>, _>("serie_pret_id") {
            // CDI-159 : l'attribution à un élève prend fin avec le retour ; la série se clôt avec son dernier exemplaire.
            crate::cdi_serie::apres_retour(&mut tx, etab, serie, exemplaire).await?;
        }
        if nouveau == "disponible" {
            // CDI-155 : mis de côté pour la première réservation en attente.
            crate::cdi_reservation::mettre_a_la_file(&mut tx, etab, exemplaire, acteur, Utc::now())
                .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(ResultatRetour {
            resultat: "rendu",
            exemplaire_id: exemplaire,
            pret_id: Some(pret_id),
            en_retard,
        })
    }

    pub async fn cdi_pret_prolonger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pret_id: Uuid,
    ) -> Result<PretVue, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        self.prolonger_interne(etab, acteur, pret_id, None).await
    }

    /// Prolongation commune au comptoir et à l'emprunteur (`proprietaire` : seule la personne désignée peut prolonger).
    /// Refusée si une réservation attend la notice (CDI-151).
    pub(crate) async fn prolonger_interne(
        &self,
        etab: Uuid,
        acteur: Uuid,
        pret_id: Uuid,
        proprietaire: Option<Uuid>,
    ) -> Result<PretVue, EntDbError> {
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = sqlx::query(
            "SELECT p.exemplaire_id, p.emprunteur_personne_id, p.echeance, p.prolongations, p.ouvert_le, p.etat, c.id AS cat_id, c.duree_jours,
                    c.prolongations AS max_prol, e.code_barres, e.notice_id, n.titre, n.nature_code
               FROM ent_pret p
               JOIN ent_pret_categorie c ON c.etablissement_id = p.etablissement_id AND c.id = p.categorie_id
               JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
               LEFT JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE p.etablissement_id = $1 AND p.id = $2 FOR UPDATE OF p",
        )
        .bind(etab)
        .bind(pret_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if let Some(moi) = proprietaire {
            if p.get::<Option<Uuid>, _>("emprunteur_personne_id") != Some(moi) {
                // Même réponse qu'un prêt inconnu : on ne révèle pas l'existence du prêt d'un autre.
                return Err(introuvable());
            }
        }
        if p.get::<String, _>("etat") != "ouvert" {
            return Err(conflit("ce prêt est clos"));
        }
        if let Some(notice) = p.get::<Option<Uuid>, _>("notice_id") {
            let attendu: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_reservation WHERE etablissement_id = $1 AND notice_id = $2 AND etat = 'en_attente')",
            )
            .bind(etab)
            .bind(notice)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if attendu {
                return Err(conflit("ce document est réservé : le rendre"));
            }
        }
        if p.get::<i32, _>("prolongations") >= p.get::<i32, _>("max_prol") {
            return Err(conflit(
                "nombre de prolongations atteint : rendre le document",
            ));
        }
        let nature = p
            .get::<Option<String>, _>("nature_code")
            .and_then(|n| NatureNotice::parse(&n));
        let (_, duree) =
            regle_effective(&mut tx, etab, p.get("cat_id"), p.get("duree_jours"), nature).await?;
        let base = p.get::<NaiveDate, _>("echeance").max(aujourdhui);
        let nouvelle =
            crate::cdi_calendrier::echeance_ouverte(&mut tx, etab, echeance_pret(base, duree))
                .await?;
        let prol = p.get::<i32, _>("prolongations") + 1;
        let exemplaire: Uuid = p.get("exemplaire_id");
        sqlx::query("UPDATE ent_pret SET echeance = $3, prolongations = $4, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(pret_id)
            .bind(nouvelle)
            .bind(prol)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        fait_pret(
            &mut tx,
            etab,
            Some(pret_id),
            exemplaire,
            "prolongation",
            acteur,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PretVue {
            id: pret_id,
            exemplaire_id: exemplaire,
            code_barres: p.get("code_barres"),
            titre: p.get("titre"),
            ouvert_le: p.get("ouvert_le"),
            echeance: nouvelle,
            prolongations: prol,
            en_retard: false,
        })
    }

    /// R-CDI2 : délie le lien nominatif des prêts rendus depuis plus longtemps que le délai de l'établissement.
    /// Les prêts perdus ou sans suite gardent leur emprunteur (litige possible). Retourne le nombre de prêts déliés.
    pub async fn cdi_prets_delier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<u64, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        self.cdi_prets_delier(etab).await
    }

    /// Même opération, sans acteur : pour la tâche planifiée du serveur.
    pub async fn cdi_prets_delier(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let delai: i32 = sqlx::query_scalar(
            "SELECT delai_deliement_jours FROM ent_cdi_parametres WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .unwrap_or(30);
        let n = sqlx::query(
            "UPDATE ent_pret SET emprunteur_personne_id = NULL, delie_le = now()
              WHERE etablissement_id = $1 AND etat = 'rendu' AND delie_le IS NULL AND rendu_le < now() - make_interval(days => $2)",
        )
        .bind(etab)
        .bind(delai)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_defauts() {
        for c in CategorieEmprunteur::TOUS {
            assert!(!libelle_categorie(*c).is_empty());
        }
    }
}
