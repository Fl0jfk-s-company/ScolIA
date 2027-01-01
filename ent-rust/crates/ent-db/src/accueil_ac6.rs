//! Accueil, sorties et sûreté (socle 14), lot AC6 « main courante de l'accueil ».
//!
//! * **R-AC17** un fait a une catégorie codée, une heure (au plus `retro_heures` en arrière, jamais dans le futur), un
//!   texte court et factuel, les personnes désignées par leur rôle ; les événements ne portent aucun texte ;
//! * **R-AC18** ajout seul : une correction est une nouvelle ligne (auteur ou droit de suivi), les versions remplacées
//!   restent lisibles ; une transmission ne se retire pas ;
//! * **R-AC19** un fait transmis à la direction ou au CPE reste « à suivre » tant qu'aucune suite n'est écrite
//!   (`accueil.main_courante.suivre`) ;
//! * **R-AC20** l'accueil lit le jour (`accueil.main_courante`) ; l'historique (31 jours au plus) est réservé au suivi et
//!   journalisé ;
//! * **R-AC21** réglages par établissement (`accueil.registre`) : conservation, saisie rétroactive, catégories masquées ;
//! * **R-AC22** au terme de la conservation, les textes du fait, de ses corrections et de ses suites sont effacés.

use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::internat_securite::champ_csv;
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, Months, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::accueil::*;
use serde_json::json;
use uuid::Uuid;

pub const CATEGORIES_MC: [&str; 10] = [
    "incident",
    "incivilite",
    "intrusion",
    "objet",
    "technique",
    "securite",
    "famille",
    "secours",
    "mouvement_eleve",
    "autre",
];
pub const PERSONNES_MC: [&str; 8] = [
    "eleve",
    "parent",
    "personnel",
    "visiteur",
    "prestataire",
    "secours",
    "police",
    "inconnu",
];
pub const MC_TEXTE_MAX: usize = 500;
pub const MC_CONSERVATION_DEFAUT_MOIS: i16 = 12;
pub const MC_RETRO_DEFAUT_HEURES: i16 = 24;
const MC_PERIODE_MAX_JOURS: i64 = 31;
const MC_LIGNES_MAX: i64 = 1000;
const FUTUR_TOLERE_MINUTES: i64 = 5;

/// Texte court : blancs (retours à la ligne compris) ramenés à une espace, 1 à 500 caractères.
fn texte_court(v: &str) -> Result<String, EntDbError> {
    let t = v.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() || t.chars().count() > MC_TEXTE_MAX || t.chars().any(char::is_control) {
        return Err(refus("texte invalide (1 à 500 caractères)"));
    }
    Ok(t)
}

/// Fait inscrit par un autre socle (ACS-234) : mêmes contraintes, l'auteur est la personne qui a agi là-bas.
pub(crate) async fn inscrire_fait_depuis(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    actor: Uuid,
    categorie: &str,
    texte: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let s = Saisie {
        texte: texte.chars().take(MC_TEXTE_MAX).collect(),
        personnes: vec!["personnel".to_string()],
        transmis_a: None,
    };
    inserer(tx, etab, actor, "fait", None, Some(categorie), maintenant, &s, maintenant).await?;
    Ok(())
}

struct Saisie {
    texte: String,
    personnes: Vec<String>,
    transmis_a: Option<String>,
}

fn valider(b: &McSaisieDto) -> Result<Saisie, EntDbError> {
    if !CATEGORIES_MC.contains(&b.categorie.as_str()) {
        return Err(refus("catégorie inconnue"));
    }
    let texte = texte_court(&b.texte)?;
    if b.personnes
        .iter()
        .any(|p| !PERSONNES_MC.contains(&p.as_str()))
    {
        return Err(refus("rôle de personne inconnu"));
    }
    // Ordre fixe, sans doublon.
    let personnes = PERSONNES_MC
        .iter()
        .filter(|r| b.personnes.iter().any(|p| p == *r))
        .map(|r| (*r).to_string())
        .collect();
    let transmis_a = match b.transmis_a.as_deref() {
        None | Some("") => None,
        Some(d @ ("direction" | "cpe")) => Some(d.to_string()),
        Some(_) => return Err(refus("destinataire inconnu (direction ou cpe)")),
    };
    Ok(Saisie {
        texte,
        personnes,
        transmis_a,
    })
}

#[derive(Clone, sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    nature: String,
    reference_id: Option<Uuid>,
    categorie: Option<String>,
    survenu_le: DateTime<Utc>,
    texte: Option<String>,
    personnes: Vec<String>,
    transmis_a: Option<String>,
    saisi_par: Uuid,
    saisi_le: DateTime<Utc>,
}

const COLONNES: &str =
    "id, nature, reference_id, categorie, survenu_le, texte, personnes, transmis_a, saisi_par, saisi_le";

fn trace(l: &Ligne) -> McTraceDto {
    McTraceDto {
        categorie: l.categorie.clone(),
        survenu_le: l.survenu_le,
        texte: l.texte.clone(),
        saisi_le: l.saisi_le,
    }
}

/// État courant d'un fait : `liees` sont ses corrections et suites, de la plus ancienne à la plus récente.
fn composer(fait: &Ligne, liees: &[Ligne], actor: Uuid, suivi: bool) -> McEntreeDto {
    let corrections: Vec<&Ligne> = liees
        .iter()
        .filter(|l| l.reference_id == Some(fait.id) && l.nature == "correction")
        .collect();
    let courant = corrections.last().copied().unwrap_or(fait);
    let versions = if corrections.is_empty() {
        Vec::new()
    } else {
        std::iter::once(fait)
            .chain(corrections.iter().copied())
            .take(corrections.len())
            .map(trace)
            .collect()
    };
    McEntreeDto {
        id: fait.id,
        categorie: courant.categorie.clone().unwrap_or_default(),
        survenu_le: courant.survenu_le,
        texte: courant.texte.clone(),
        personnes: courant.personnes.clone(),
        transmis_a: courant.transmis_a.clone(),
        saisi_le: fait.saisi_le,
        corrigeable: fait.texte.is_some() && (suivi || fait.saisi_par == actor),
        versions,
        qualification: None,
        suites: liees
            .iter()
            .filter(|l| l.reference_id == Some(fait.id) && l.nature == "suite")
            .map(trace)
            .collect(),
    }
}

/// Heure et transmission de l'état courant d'un fait (dernière correction, sinon le fait).
const COURANT: &str = "SELECT COALESCE(c.survenu_le, f.survenu_le) AS survenu_le, \
        CASE WHEN c.id IS NULL THEN f.transmis_a ELSE c.transmis_a END AS transmis_a";

fn requete_faits(filtre: &str) -> String {
    format!(
        "SELECT f.id, f.nature, f.reference_id, f.categorie, f.survenu_le, f.texte, f.personnes, f.transmis_a, \
                f.saisi_par, f.saisi_le \
           FROM ent_accueil_mc_entree f \
           LEFT JOIN LATERAL (SELECT id, survenu_le, transmis_a FROM ent_accueil_mc_entree \
                 WHERE etablissement_id = f.etablissement_id AND reference_id = f.id AND nature = 'correction' \
                 ORDER BY saisi_le DESC, cree_le DESC LIMIT 1) c ON true \
           CROSS JOIN LATERAL ({COURANT}) e \
          WHERE f.etablissement_id = $1 AND f.nature = 'fait' AND {filtre} \
          ORDER BY e.survenu_le DESC, f.cree_le DESC LIMIT {MC_LIGNES_MAX}"
    )
}

async fn assembler(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    faits: Vec<Ligne>,
    actor: Uuid,
    suivi: bool,
) -> Result<Vec<McEntreeDto>, EntDbError> {
    let ids: Vec<Uuid> = faits.iter().map(|f| f.id).collect();
    let liees: Vec<Ligne> = sqlx::query_as(&format!(
        "SELECT {COLONNES} FROM ent_accueil_mc_entree WHERE etablissement_id = $1 AND reference_id = ANY($2) \
          ORDER BY saisi_le, cree_le"
    ))
    .bind(etab)
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let qualifications: Vec<(Uuid, String, Option<i16>)> = sqlx::query_as(
        "SELECT DISTINCT ON (entree_id) entree_id, qualification, gravite FROM ent_accueil_mc_qualification \
          WHERE etablissement_id = $1 AND entree_id = ANY($2) ORDER BY entree_id, cree_le DESC",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    Ok(faits
        .iter()
        .map(|f| {
            let mut e = composer(f, &liees, actor, suivi);
            e.qualification = qualifications
                .iter()
                .find(|q| q.0 == f.id)
                .map(|q| McQualificationDto { qualification: q.1.clone(), gravite: q.2 });
            e
        })
        .collect())
}

/// Récapitulatif à recopier dans « Faits établissement » : la déclaration reste un geste dans l'outil national.
/// Les personnes ne sont désignées que par leur rôle ; le texte libre est à relire avant de le recopier.
fn recapitulatif(e: &McEntreeDto, quand: &str) -> String {
    let qui = if e.personnes.is_empty() {
        "à compléter".to_string()
    } else {
        e.personnes.join(", ")
    };
    let gravite = e
        .qualification
        .as_ref()
        .and_then(|q| q.gravite)
        .map_or_else(|| "à choisir (1 à 3)".to_string(), |g| g.to_string());
    let mesures = e
        .suites
        .iter()
        .filter_map(|s| s.texte.clone())
        .collect::<Vec<_>>()
        .join(" ; ");
    let mesures = if mesures.is_empty() { "à compléter".to_string() } else { mesures };
    format!(
        "Quoi : {} — {}\nQui (rôles, sans nom) : {qui}\nQuand : {quand}\nOù : à compléter\nPourquoi : à compléter\n\
         Premières mesures : {mesures}\nGravité : {gravite}\n\nRetirez tout nom de personne avant de recopier ce texte.",
        e.categorie,
        e.texte.clone().unwrap_or_else(|| "(texte effacé)".to_string()),
    )
}

async fn reglage_courant(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
) -> Result<McReglageDto, EntDbError> {
    let l: Option<(i16, i16, Vec<String>)> = sqlx::query_as(
        "SELECT conservation_mois, retro_heures, categories_masquees FROM ent_accueil_mc_reglage \
          WHERE etablissement_id = $1 ORDER BY cree_le DESC LIMIT 1",
    )
    .bind(etab)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    let (conservation_mois, retro_heures, categories_masquees) = l.unwrap_or((
        MC_CONSERVATION_DEFAUT_MOIS,
        MC_RETRO_DEFAUT_HEURES,
        Vec::new(),
    ));
    Ok(McReglageDto {
        conservation_mois,
        retro_heures,
        categories_masquees,
    })
}

async fn fait_et_liees(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    id: Uuid,
) -> Result<(Ligne, Vec<Ligne>), EntDbError> {
    let fait: Option<Ligne> = sqlx::query_as(&format!(
        "SELECT {COLONNES} FROM ent_accueil_mc_entree WHERE etablissement_id = $1 AND id = $2 AND nature = 'fait'"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    let fait = fait.ok_or(EntDbError::Domain(DomainError::NotFound))?;
    // Deux corrections simultanées du même fait se suivent : la seconde relit la première.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("accueil_mc:{id}"))
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    let liees: Vec<Ligne> = sqlx::query_as(&format!(
        "SELECT {COLONNES} FROM ent_accueil_mc_entree WHERE etablissement_id = $1 AND reference_id = $2 \
          ORDER BY saisi_le, cree_le"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    Ok((fait, liees))
}

#[allow(clippy::too_many_arguments)]
async fn inserer(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    actor: Uuid,
    nature: &str,
    reference: Option<Uuid>,
    categorie: Option<&str>,
    survenu: DateTime<Utc>,
    s: &Saisie,
    maintenant: DateTime<Utc>,
) -> Result<Ligne, EntDbError> {
    let ligne: Ligne = sqlx::query_as(&format!(
        "INSERT INTO ent_accueil_mc_entree (id, etablissement_id, nature, reference_id, categorie, survenu_le, texte, \
           personnes, transmis_a, saisi_par, saisi_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING {COLONNES}"
    ))
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(nature)
    .bind(reference)
    .bind(categorie)
    .bind(survenu)
    .bind(&s.texte)
    .bind(&s.personnes)
    .bind(&s.transmis_a)
    .bind(actor)
    .bind(maintenant)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    publier(
        tx,
        etab,
        types::ACCUEIL_MAIN_COURANTE,
        AggregateKind::Accueil,
        ligne.id,
        None,
        json!({ "nature": nature, "categorie": categorie, "transmis_a": s.transmis_a }),
        Some(actor),
        Causalite::default(),
    )
    .await?;
    Ok(ligne)
}

async fn journaliser_lecture(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    actor: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_accueil_lecture (id, etablissement_id, user_id, objet, a) VALUES ($1,$2,$3,'main_courante',$4)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(actor)
    .bind(maintenant)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    async fn mc_suivi(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, Action::AccueilMainCouranteSuivre)
            .await
    }

    /// Inscrit un fait (R-AC17).
    pub async fn noter_main_courante_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &McSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<McEntreeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilMainCourante)
            .await?;
        let s = valider(b)?;
        let suivi = self.mc_suivi(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reglage = reglage_courant(&mut tx, etab).await?;
        if reglage.categories_masquees.contains(&b.categorie) {
            return Err(refus("catégorie non proposée par l'établissement"));
        }
        let survenu = b.survenu_a.unwrap_or(maintenant);
        if survenu > maintenant + Duration::minutes(FUTUR_TOLERE_MINUTES) {
            return Err(refus("un fait ne s'inscrit jamais dans le futur"));
        }
        if survenu < maintenant - Duration::hours(i64::from(reglage.retro_heures)) {
            return Err(refus("fait trop ancien pour être inscrit"));
        }
        let ligne = inserer(
            &mut tx,
            etab,
            actor,
            "fait",
            None,
            Some(&b.categorie),
            survenu,
            &s,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(composer(&ligne, &[], actor, suivi))
    }

    /// Corrige un fait par une nouvelle ligne (R-AC18).
    pub async fn corriger_main_courante_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &McSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<McEntreeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilMainCourante)
            .await?;
        let mut s = valider(b)?;
        let suivi = self.mc_suivi(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (fait, mut liees) = fait_et_liees(&mut tx, etab, id).await?;
        if !suivi && fait.saisi_par != actor {
            return Err(EntDbError::Forbidden);
        }
        if fait.texte.is_none() {
            return Err(conflit("ce fait a dépassé sa durée de conservation"));
        }
        let courant = composer(&fait, &liees, actor, suivi);
        let reglage = reglage_courant(&mut tx, etab).await?;
        let survenu = b.survenu_a.unwrap_or(courant.survenu_le);
        if survenu > maintenant + Duration::minutes(FUTUR_TOLERE_MINUTES) {
            return Err(refus("un fait ne s'inscrit jamais dans le futur"));
        }
        if survenu != courant.survenu_le
            && survenu < fait.saisi_le - Duration::hours(i64::from(reglage.retro_heures))
        {
            return Err(refus("fait trop ancien pour être inscrit"));
        }
        // Une transmission faite ne se retire pas.
        if s.transmis_a.is_none() {
            s.transmis_a = courant.transmis_a.clone();
        }
        let ligne = inserer(
            &mut tx,
            etab,
            actor,
            "correction",
            Some(id),
            Some(&b.categorie),
            survenu,
            &s,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        liees.push(ligne);
        Ok(composer(&fait, &liees, actor, suivi))
    }

    /// Suite donnée à un fait transmis (R-AC19).
    pub async fn suivre_main_courante_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &McSuiteSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<McEntreeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilMainCouranteSuivre)
            .await?;
        let s = Saisie {
            texte: texte_court(&b.texte)?,
            personnes: Vec::new(),
            transmis_a: None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (fait, mut liees) = fait_et_liees(&mut tx, etab, id).await?;
        if composer(&fait, &liees, actor, true).transmis_a.is_none() {
            return Err(conflit("ce fait n'a pas été transmis"));
        }
        if fait.texte.is_none() {
            return Err(conflit("ce fait a dépassé sa durée de conservation"));
        }
        let ligne = inserer(
            &mut tx,
            etab,
            actor,
            "suite",
            Some(id),
            None,
            maintenant,
            &s,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        liees.push(ligne);
        Ok(composer(&fait, &liees, actor, true))
    }

    /// La main courante du jour de l'établissement (faits survenus ou saisis ce jour, R-AC20).
    pub async fn main_courante_jour_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<McJourDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilMainCourante)
            .await?;
        let suivi = self.mc_suivi(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let faits: Vec<Ligne> = sqlx::query_as(&requete_faits(
            "((e.survenu_le AT TIME ZONE ent_internat_fuseau($1))::date = ($2::timestamptz AT TIME ZONE ent_internat_fuseau($1))::date \
              OR (f.saisi_le AT TIME ZONE ent_internat_fuseau($1))::date = ($2::timestamptz AT TIME ZONE ent_internat_fuseau($1))::date)",
        ))
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let entrees = assembler(&mut tx, etab, faits, actor, suivi).await?;
        let reglage = reglage_courant(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(McJourDto {
            produite_le: maintenant,
            categories: CATEGORIES_MC
                .iter()
                .filter(|c| !reglage.categories_masquees.iter().any(|m| m == *c))
                .map(|c| (*c).to_string())
                .collect(),
            entrees,
        })
    }

    /// Faits transmis sans suite (R-AC19). Lecture journalisée.
    pub async fn main_courante_a_suivre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<McEntreeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilMainCouranteSuivre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let faits: Vec<Ligne> = sqlx::query_as(&requete_faits(
            "e.transmis_a IS NOT NULL AND f.anonymise_le IS NULL AND NOT EXISTS (SELECT 1 FROM ent_accueil_mc_entree s \
               WHERE s.etablissement_id = $1 AND s.reference_id = f.id AND s.nature = 'suite')",
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let entrees = assembler(&mut tx, etab, faits, actor, true).await?;
        journaliser_lecture(&mut tx, etab, actor, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(entrees)
    }

    /// Historique d'une période de 31 jours au plus (R-AC20). Lecture journalisée.
    pub async fn main_courante_historique_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<McEntreeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilMainCouranteSuivre)
            .await?;
        if au < du {
            return Err(refus("la fin de période précède le début"));
        }
        if (au - du).num_days() >= MC_PERIODE_MAX_JOURS {
            return Err(refus("période trop longue (31 jours au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let faits: Vec<Ligne> = sqlx::query_as(&requete_faits(
            "(e.survenu_le AT TIME ZONE ent_internat_fuseau($1))::date BETWEEN $2 AND $3",
        ))
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let entrees = assembler(&mut tx, etab, faits, actor, true).await?;
        journaliser_lecture(&mut tx, etab, actor, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(entrees)
    }

    /// Qualification d'un fait par la direction (ACS-228) : ajout seul, rien n'est créé ailleurs.
    pub async fn qualifier_main_courante_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &McQualificationDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        if !QUALIFICATIONS_MC.iter().any(|(c, _)| *c == b.qualification) {
            return Err(refus("qualification inconnue"));
        }
        let faits = b.qualification == "faits_etablissement";
        if faits != b.gravite.is_some() || b.gravite.is_some_and(|g| !(1..=3).contains(&g)) {
            return Err(refus("la gravité (1 à 3) se donne pour « Faits établissement », et seulement là"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        fait_et_liees(&mut tx, etab, id).await?;
        sqlx::query(
            "INSERT INTO ent_accueil_mc_qualification (id, etablissement_id, entree_id, qualification, gravite, par, le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&b.qualification)
        .bind(b.gravite)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Désigne un élève concerné par un fait (ACS-231). Qui écrit la main courante peut désigner.
    pub async fn designer_eleve_main_courante_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        eleve: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilMainCourante).await?;
        self.exiger_eleve_visible(etab, actor, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        fait_et_liees(&mut tx, etab, id).await?;
        sqlx::query(
            "INSERT INTO ent_accueil_mc_eleve (id, etablissement_id, entree_id, eleve_id, par, le)
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (etablissement_id, entree_id, eleve_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(eleve)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Faits de la main courante qui désignent cet élève, du plus récent au plus ancien : direction et CPE, jamais la
    /// famille. Lecture journalisée.
    pub async fn faits_accueil_eleve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<McEntreeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilMainCouranteSuivre).await?;
        self.exiger_eleve_visible(etab, actor, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT m.entree_id FROM ent_accueil_mc_eleve m
               JOIN ent_accueil_mc_entree e ON e.etablissement_id = m.etablissement_id AND e.id = m.entree_id
              WHERE m.etablissement_id = $1 AND m.eleve_id = $2 ORDER BY e.survenu_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let (fait, liees) = fait_et_liees(&mut tx, etab, id).await?;
            out.push(composer(&fait, &liees, actor, true));
        }
        journaliser_lecture(&mut tx, etab, actor, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Récapitulatif « Faits établissement » d'un fait (ACS-229). Lecture journalisée.
    pub async fn recapitulatif_main_courante_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<McRecapitulatifDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (fait, _) = fait_et_liees(&mut tx, etab, id).await?;
        let e = assembler(&mut tx, etab, vec![fait], actor, true)
            .await?
            .pop()
            .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        let quand: String = sqlx::query_scalar(
            "SELECT to_char($2::timestamptz AT TIME ZONE ent_internat_fuseau($1), 'DD/MM/YYYY à HH24:MI')",
        )
        .bind(etab)
        .bind(e.survenu_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_lecture(&mut tx, etab, actor, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(McRecapitulatifDto { texte: recapitulatif(&e, &quand) })
    }

    /// Export d'une période (ACS-233), pour le CA, l'assureur ou la justice ; rôles sans noms, lecture journalisée.
    /// Point-virgule et marque d'encodage : le fichier s'ouvre directement dans un tableur français.
    pub async fn main_courante_csv_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<String, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        let entrees = self
            .main_courante_historique_a(etab, actor, role, du, au, maintenant)
            .await?;
        let mut s = String::from(
            "\u{feff}survenu_utc;categorie;concernes;transmis_a;texte;suites;qualification;gravite\r\n",
        );
        for e in entrees {
            let suites = e.suites.iter().filter_map(|x| x.texte.clone()).collect::<Vec<_>>().join(" ; ");
            let champs = [
                e.survenu_le.to_rfc3339(),
                e.categorie.clone(),
                e.personnes.join(" "),
                e.transmis_a.clone().unwrap_or_default(),
                e.texte.clone().unwrap_or_default(),
                suites,
                e.qualification.as_ref().map(|q| q.qualification.clone()).unwrap_or_default(),
                e.qualification.as_ref().and_then(|q| q.gravite).map(|g| g.to_string()).unwrap_or_default(),
            ];
            s.push_str(&champs.iter().map(|c| champ_csv(c)).collect::<Vec<_>>().join(";"));
            s.push_str("\r\n");
        }
        Ok(s)
    }

    pub async fn main_courante_reglage(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<McReglageDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilRegistre)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = reglage_courant(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Règle la main courante (R-AC21).
    pub async fn regler_main_courante_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &McReglageDto,
        maintenant: DateTime<Utc>,
    ) -> Result<McReglageDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilRegistre)
            .await?;
        if !(1..=60).contains(&b.conservation_mois) {
            return Err(refus("conservation de 1 à 60 mois"));
        }
        if !(1..=168).contains(&b.retro_heures) {
            return Err(refus("saisie rétroactive de 1 à 168 heures"));
        }
        if b.categories_masquees
            .iter()
            .any(|c| !CATEGORIES_MC.contains(&c.as_str()))
        {
            return Err(refus("catégorie inconnue"));
        }
        if b.categories_masquees.iter().any(|c| c == "autre") {
            return Err(refus("la catégorie « autre » reste toujours proposée"));
        }
        let masquees: Vec<String> = CATEGORIES_MC
            .iter()
            .filter(|c| b.categories_masquees.iter().any(|m| m == *c))
            .map(|c| (*c).to_string())
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_accueil_mc_reglage (id, etablissement_id, conservation_mois, retro_heures, \
               categories_masquees, par, a) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(b.conservation_mois)
        .bind(b.retro_heures)
        .bind(&masquees)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(McReglageDto {
            conservation_mois: b.conservation_mois,
            retro_heures: b.retro_heures,
            categories_masquees: masquees,
        })
    }

    /// Efface les textes des faits au-delà de la conservation réglée (R-AC22). Renvoie le nombre de lignes effacées.
    pub async fn effacer_main_courante_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mois = reglage_courant(&mut tx, etab).await?.conservation_mois;
        let Some(limite) =
            maintenant.checked_sub_months(Months::new(u32::from(mois.unsigned_abs())))
        else {
            return Ok(0);
        };
        let n = sqlx::query(
            "UPDATE ent_accueil_mc_entree x SET texte = NULL, anonymise_le = $3 \
              WHERE x.etablissement_id = $1 AND x.anonymise_le IS NULL AND EXISTS (SELECT 1 FROM ent_accueil_mc_entree f \
                WHERE f.etablissement_id = $1 AND f.id = COALESCE(x.reference_id, x.id) AND f.saisi_le < $2)",
        )
        .bind(etab)
        .bind(limite)
        .bind(maintenant)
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
    fn texte_borne_et_nettoye() {
        assert_eq!(texte_court(" porte\n forcée ").unwrap(), "porte forcée");
        assert!(texte_court("   ").is_err());
        assert!(texte_court(&"a".repeat(501)).is_err());
    }
}
