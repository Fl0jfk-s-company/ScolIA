//! Socle 46, lot DEM1 : élection des délégués de classe (scrutin uninominal à deux tours, R421-28).
//! Migration 2922. Conception : `46_INSTANCES.md` §9, §20.3 (IVD-147 à IVD-157), R-IVD10, R-IVD16.
//!
//! Hypothèse [H] (à confirmer, Q-IVD) : un bulletin porte **un** nom. Au premier tour seul un candidat qui réunit la
//! **majorité absolue des suffrages exprimés** est élu (au plus un) ; s'il reste des sièges, un second tour a lieu et les
//! sièges restants vont à la **majorité relative**, titulaires d'abord puis suppléants « dans l'ordre des voix »
//! (R421-28). Égalité : le plus jeune (pratique [NV]) ; à âge égal ou inconnu, **tirage au sort** en présence du bureau,
//! graine publiée, ordre rejouable. Un candidat unique est élu s'il a la majorité absolue (CIV-34). Aucun candidat :
//! carence, sièges vacants. Tout calcul est déterministe et s'explique pas à pas (R-IVD16).
//!
//! Le calcul ([`calcul`]) est pur et testé sans base ; les actions (ouverture, candidatures, clôture, double saisie,
//! calcul, tirage, second tour, proclamation) sont dans `impl PgEnt`, plus bas.

use std::collections::{BTreeMap, HashMap};

use chrono::NaiveDate;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::instances_dem0::{evenement, instance_ouverte};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CLOTURE: &str = "elections.cloture";
    pub const RESULTATS_PROCLAMES: &str = "elections.resultats_proclames";
}

/// Calcul pur du scrutin uninominal.
pub mod calcul {
    use super::*;

    #[derive(Debug, Clone)]
    pub struct CandidatVoix {
        pub id: Uuid,
        pub voix: u32,
        pub naissance: Option<NaiveDate>,
        /// Rang de tirage au sort (1 = premier) s'il a eu lieu.
        pub rang_tirage: Option<u32>,
    }

    #[derive(Debug, Clone)]
    pub struct Entree {
        pub tour: u8,
        pub sieges_titulaires: u32,
        pub sieges_suppleants: u32,
        pub exprimes: u32,
        pub candidats: Vec<CandidatVoix>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Attribution {
        pub candidat_id: Uuid,
        pub qualite: &'static str,
        pub rang: u32,
        pub voix: u32,
        pub etape: &'static str,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Issue {
        /// Tous les sièges sont attribués.
        Pourvu,
        /// Premier tour : des sièges restent, un second tour est nécessaire.
        SecondTour,
        /// Des sièges restent faute de candidats (second tour, ou aucun candidat) : sièges vacants.
        Carence,
        /// Une égalité qui touche un siège n'est pas départagée : tirage au sort requis.
        TirageRequis,
    }

    #[derive(Debug, Clone)]
    pub struct Sortie {
        pub issue: Issue,
        pub attributions: Vec<Attribution>,
        /// Candidats à départager par tirage (vide hors `TirageRequis`).
        pub a_departager: Vec<Uuid>,
        pub explication: Vec<String>,
    }

    fn majorite_absolue(voix: u32, exprimes: u32) -> bool {
        exprimes > 0 && u64::from(voix) * 2 > u64::from(exprimes)
    }

    /// Classement : voix décroissantes, puis, **si l'âge de tous les ex aequo est connu**, le plus jeune d'abord (sinon
    /// l'âge ne sépare personne : le résultat ne doit pas dépendre de l'ordre d'entrée), puis rang de tirage. Rend le
    /// classement et les candidats à tirer au sort : tout le groupe non départagé qui commence avant la barre des sièges.
    fn classer(candidats: &[CandidatVoix], sieges: usize) -> (Vec<&CandidatVoix>, Vec<Uuid>) {
        let mut c: Vec<&CandidatVoix> = candidats.iter().collect();
        c.sort_by(|a, b| b.voix.cmp(&a.voix).then(a.id.cmp(&b.id)));
        let mut classement: Vec<&CandidatVoix> = Vec::with_capacity(c.len());
        let mut a_departager = Vec::new();
        for meme_voix in c.chunk_by(|a, b| a.voix == b.voix) {
            let mut g = meme_voix.to_vec();
            let ages_connus = g.iter().all(|x| x.naissance.is_some());
            let age = |x: &CandidatVoix| if ages_connus { x.naissance } else { None };
            // Le plus jeune (naissance la plus récente) passe devant.
            g.sort_by(|a, b| {
                age(b)
                    .cmp(&age(a))
                    .then(a.rang_tirage.cmp(&b.rang_tirage))
                    .then(a.id.cmp(&b.id))
            });
            for meme_age in g.chunk_by(|a, b| age(a) == age(b)) {
                let mut rangs: Vec<_> = meme_age.iter().filter_map(|x| x.rang_tirage).collect();
                rangs.sort_unstable();
                rangs.dedup();
                if meme_age.len() > 1 && rangs.len() < meme_age.len() && classement.len() < sieges {
                    a_departager.extend(meme_age.iter().map(|x| x.id));
                }
                classement.extend_from_slice(meme_age);
            }
        }
        (classement, a_departager)
    }

    pub fn calculer(e: &Entree) -> Sortie {
        let sieges = e.sieges_titulaires + e.sieges_suppleants;
        let mut ex = vec![format!(
            "Tour {} : {} siège(s) de titulaire, {} de suppléant, {} suffrage(s) exprimé(s), {} candidat(s).",
            e.tour, e.sieges_titulaires, e.sieges_suppleants, e.exprimes, e.candidats.len()
        )];
        if e.candidats.is_empty() {
            ex.push("Aucun candidat : carence, les sièges restent vacants.".into());
            return Sortie {
                issue: Issue::Carence,
                attributions: vec![],
                a_departager: vec![],
                explication: ex,
            };
        }
        let (c, a_egalite) = classer(&e.candidats, sieges as usize);
        let mut a_departager = a_egalite;
        // Au premier tour, aucune égalité ne change l'issue : deux candidats à égalité de voix n'ont jamais tous deux la
        // majorité absolue ; le classement n'est utilisé qu'au second tour.
        if e.tour == 1 {
            a_departager.clear();
        }
        if !a_departager.is_empty() {
            for x in &c {
                ex.push(format!("Candidat {} : {} voix.", x.id, x.voix));
            }
            ex.push("Égalité non départagée (même nombre de voix, même âge ou âge inconnu) : tirage au sort requis, en présence du bureau.".into());
            return Sortie {
                issue: Issue::TirageRequis,
                attributions: vec![],
                a_departager,
                explication: ex,
            };
        }

        let mut attributions: Vec<Attribution> = Vec::new();
        let mut titulaires = 0u32;
        let mut suppleants = 0u32;
        if e.tour == 1 {
            let t = c[0];
            if majorite_absolue(t.voix, e.exprimes) {
                ex.push(format!(
                    "Candidat {} : {} voix sur {} exprimés, majorité absolue ({} > {}/2) : élu au premier tour.",
                    t.id, t.voix, e.exprimes, t.voix, e.exprimes
                ));
                attributions.push(Attribution {
                    candidat_id: t.id,
                    qualite: "titulaire",
                    rang: 1,
                    voix: t.voix,
                    etape: "majorite_absolue",
                });
                titulaires = 1;
            } else {
                ex.push(format!(
                    "Aucun candidat n'a la majorité absolue ({} voix sur {} exprimés au mieux).",
                    t.voix, e.exprimes
                ));
            }
            let restants = sieges.saturating_sub(titulaires);
            if restants > 0 {
                ex.push(format!(
                    "{restants} siège(s) restent à pourvoir : second tour à la majorité relative."
                ));
                return Sortie {
                    issue: Issue::SecondTour,
                    attributions,
                    a_departager: vec![],
                    explication: ex,
                };
            }
        } else {
            // Second tour : majorité relative, titulaires d'abord, suppléants dans l'ordre des voix.
            for x in &c {
                if titulaires + suppleants >= sieges {
                    break;
                }
                let (qualite, rang) = if titulaires < e.sieges_titulaires {
                    titulaires += 1;
                    ("titulaire", titulaires)
                } else {
                    suppleants += 1;
                    ("suppleant", suppleants)
                };
                ex.push(format!(
                    "Candidat {} : {} voix, {qualite} n° {rang} (majorité relative).",
                    x.id, x.voix
                ));
                attributions.push(Attribution {
                    candidat_id: x.id,
                    qualite,
                    rang,
                    voix: x.voix,
                    etape: "majorite_relative",
                });
            }
        }
        let attribues = attributions.len() as u32;
        let issue = if attribues >= sieges {
            Issue::Pourvu
        } else {
            ex.push(format!(
                "{} siège(s) vacant(s) faute de candidats : carence.",
                sieges - attribues
            ));
            Issue::Carence
        };
        Sortie {
            issue,
            attributions,
            a_departager: vec![],
            explication: ex,
        }
    }

    /// Ordre de tirage rejouable : tri par empreinte SHA-256 de `graine | scrutin | candidat`. Même graine, même ordre.
    pub fn ordre_tirage(graine: &str, scrutin: Uuid, candidats: &[Uuid]) -> Vec<Uuid> {
        let mut v: Vec<(Vec<u8>, Uuid)> = candidats
            .iter()
            .map(|c| {
                let mut h = Sha256::new();
                h.update(graine.trim().as_bytes());
                h.update(b"|");
                h.update(scrutin.as_bytes());
                h.update(b"|");
                h.update(c.as_bytes());
                (h.finalize().to_vec(), *c)
            })
            .collect();
        v.sort();
        v.into_iter().map(|(_, c)| c).collect()
    }
}

// ───────────────────────────── Vues et commandes ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ScrutinVue {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub classe_id: Uuid,
    pub tour: i16,
    pub scrutin_precedent_id: Option<Uuid>,
    pub sieges_titulaires: i16,
    pub sieges_suppleants: i16,
    pub date_scrutin: NaiveDate,
    pub etat: String,
    pub explication: Option<String>,
}

/// Une ligne de la campagne des délégués (IVD-147 : grille des classes) : le scrutin, sa classe et le nombre de candidats
/// non retirés.
#[derive(Debug, Clone, Serialize)]
pub struct ScrutinLigne {
    #[serde(flatten)]
    pub scrutin: ScrutinVue,
    pub classe_libelle: String,
    pub candidats: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidatVue {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    pub retire: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaisieVue {
    pub saisie_no: i16,
    pub saisi_par: Uuid,
    pub inscrits: i32,
    pub votants: i32,
    pub blancs: i32,
    pub nuls: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatVue {
    pub candidat_id: Uuid,
    pub nom: String,
    pub qualite: String,
    pub rang: i16,
    pub voix: i32,
    pub etape: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScrutinDetail {
    pub scrutin: ScrutinVue,
    pub candidats: Vec<CandidatVue>,
    pub saisies: Vec<SaisieVue>,
    pub resultats: Vec<ResultatVue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirScrutin {
    pub instance_id: Uuid,
    pub classe_id: Uuid,
    pub sieges_titulaires: i16,
    pub sieges_suppleants: i16,
    pub date_scrutin: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirCampagne {
    pub instance_id: Uuid,
    pub sieges_titulaires: i16,
    pub sieges_suppleants: i16,
    pub date_scrutin: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VoixCandidat {
    pub candidat_id: Uuid,
    pub voix: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaisieResultats {
    pub inscrits: i32,
    pub votants: i32,
    pub blancs: i32,
    pub nuls: i32,
    pub voix: Vec<VoixCandidat>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DelegueVue {
    pub mandat_id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    pub qualite: String,
    pub rang: i32,
}

struct Ligne {
    instance_id: Uuid,
    classe_id: Uuid,
    tour: i16,
    precedent: Option<Uuid>,
    st: i16,
    ss: i16,
    date: NaiveDate,
    etat: String,
}

impl PgEnt {
    async fn dem1_exiger(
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

    /// Ouvre le scrutin d'une classe (premier tour) pour l'assemblée des délégués de l'année.
    pub async fn scrutin_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: OuvrirScrutin,
    ) -> Result<ScrutinVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if !(1..=10).contains(&cmd.sieges_titulaires)
            || !(0..=cmd.sieges_titulaires).contains(&cmd.sieges_suppleants)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "sièges : 1 à 10 titulaires, au plus autant de suppléants",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, type_id) = instance_ouverte(&mut tx, etab, cmd.instance_id).await?;
        let code: Option<(String,)> = match type_id {
            Some(t) => sqlx::query_as("SELECT code FROM ref_instance_type WHERE id = $1")
                .bind(t)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?,
            None => None,
        };
        if code.as_ref().map(|c| c.0.as_str()) != Some("ag_delegues") {
            return Err(refus(
                RefusMetier::Invalide,
                "les délégués de classe siègent à l'assemblée des délégués",
            ));
        }
        let classe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_classe WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(cmd.classe_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        classe.ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_scrutin (id, etablissement_id, instance_id, classe_id, sieges_titulaires, sieges_suppleants, date_scrutin, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.instance_id)
        .bind(cmd.classe_id)
        .bind(cmd.sieges_titulaires)
        .bind(cmd.sieges_suppleants)
        .bind(cmd.date_scrutin)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => refus(RefusMetier::Conflit, "un scrutin existe déjà pour cette classe"),
            _ => db(e),
        })?;
        let v = scrutin_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-164 : ouvre en un geste le scrutin de toutes les classes de l'année qui ont des élèves et n'en ont pas encore.
    /// Renvoie le nombre de scrutins ouverts.
    pub async fn scrutins_campagne_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: OuvrirCampagne,
    ) -> Result<u64, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if !(1..=10).contains(&cmd.sieges_titulaires)
            || !(0..=cmd.sieges_titulaires).contains(&cmd.sieges_suppleants)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "sièges : 1 à 10 titulaires, au plus autant de suppléants",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, type_id) = instance_ouverte(&mut tx, etab, cmd.instance_id).await?;
        let code: Option<(String,)> = match type_id {
            Some(t) => sqlx::query_as("SELECT code FROM ref_instance_type WHERE id = $1")
                .bind(t)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?,
            None => None,
        };
        if code.as_ref().map(|c| c.0.as_str()) != Some("ag_delegues") {
            return Err(refus(
                RefusMetier::Invalide,
                "les délégués de classe siègent à l'assemblée des délégués",
            ));
        }
        let n = sqlx::query(
            "INSERT INTO ent_scrutin (id, etablissement_id, instance_id, classe_id, sieges_titulaires, sieges_suppleants, date_scrutin, cree_par)
             SELECT gen_random_uuid(), c.etablissement_id, i.id, c.id, $3, $4, $5, $6
               FROM ent_instance i JOIN ent_classe c ON c.etablissement_id = i.etablissement_id AND c.annee_id = i.annee_id
              WHERE i.etablissement_id = $1 AND i.id = $2 AND c.archivee_le IS NULL
                AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id
                              AND a.date_debut <= $5 AND (a.date_fin IS NULL OR a.date_fin >= $5))
                AND NOT EXISTS (SELECT 1 FROM ent_scrutin s WHERE s.etablissement_id = c.etablissement_id AND s.instance_id = i.id AND s.classe_id = c.id)",
        )
        .bind(etab)
        .bind(cmd.instance_id)
        .bind(cmd.sieges_titulaires)
        .bind(cmd.sieges_suppleants)
        .bind(cmd.date_scrutin)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Dépose la candidature d'un élève de la classe (au nom de l'élève : la candidature personnelle vient plus tard).
    pub async fn scrutin_candidat_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<CandidatVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, scrutin_id).await?;
        exiger_etat(&l, &["ouvert"], "les candidatures sont closes")?;
        let membre: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id = $3
                AND date_debut <= $4 AND (date_fin IS NULL OR date_fin >= $4) LIMIT 1",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(l.classe_id)
        .bind(l.date)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if membre.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "seuls les élèves de la classe sont éligibles",
            ));
        }
        let personne = personne_de_eleve(&mut tx, etab, eleve_id).await?;
        if let Some(precedent) = l.precedent {
            let (deja_elu,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_scrutin_resultat r JOIN ent_scrutin_candidat c
                        ON c.etablissement_id = r.etablissement_id AND c.id = r.candidat_id
                  WHERE r.etablissement_id = $1 AND r.scrutin_id = $2 AND c.personne_id = $3)",
            )
            .bind(etab)
            .bind(precedent)
            .bind(personne)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja_elu {
                return Err(refus(
                    RefusMetier::Conflit,
                    "cet élève est déjà élu au premier tour",
                ));
            }
        }
        let existant: Option<(Uuid, Option<chrono::DateTime<chrono::Utc>>)> =
            sqlx::query_as("SELECT id, retire_le FROM ent_scrutin_candidat WHERE etablissement_id = $1 AND scrutin_id = $2 AND personne_id = $3")
                .bind(etab)
                .bind(scrutin_id)
                .bind(personne)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let id = match existant {
            Some((_, None)) => {
                return Err(refus(RefusMetier::Conflit, "cet élève est déjà candidat"))
            }
            Some((id, Some(_))) => {
                sqlx::query("UPDATE ent_scrutin_candidat SET retire_le = NULL, depose_par = $3, depose_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(acteur)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_scrutin_candidat (id, etablissement_id, scrutin_id, personne_id, depose_par) VALUES ($1, $2, $3, $4, $5)")
                    .bind(id)
                    .bind(etab)
                    .bind(scrutin_id)
                    .bind(personne)
                    .bind(acteur)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                id
            }
        };
        let v = candidat_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn scrutin_candidat_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
        candidat_id: Uuid,
    ) -> Result<CandidatVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, scrutin_id).await?;
        exiger_etat(&l, &["ouvert"], "les candidatures sont closes")?;
        let n = sqlx::query("UPDATE ent_scrutin_candidat SET retire_le = now() WHERE etablissement_id = $1 AND scrutin_id = $2 AND id = $3 AND retire_le IS NULL")
            .bind(etab)
            .bind(scrutin_id)
            .bind(candidat_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        let v = candidat_vue(&mut tx, etab, candidat_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-147 : clôt le scrutin (plus de candidature ; les résultats peuvent être saisis).
    pub async fn scrutin_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
    ) -> Result<ScrutinVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, scrutin_id).await?;
        exiger_etat(&l, &["ouvert"], "ce scrutin est déjà clos")?;
        poser_etat(&mut tx, etab, scrutin_id, "clos", None).await?;
        evenement(&mut tx, etab, types::CLOTURE, scrutin_id, acteur).await?;
        let v = scrutin_vue(&mut tx, etab, scrutin_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-148, IVD-149 : une saisie des résultats du bureau (n° 1 ou 2). Deux personnes différentes ; un écart bloque (R-IVD10).
    pub async fn scrutin_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
        saisie_no: i16,
        cmd: SaisieResultats,
    ) -> Result<ScrutinVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsBureau)
            .await?;
        if ![1, 2].contains(&saisie_no) {
            return Err(refus(
                RefusMetier::Invalide,
                "la saisie est la première ou la seconde",
            ));
        }
        if cmd.inscrits < 0
            || cmd.votants < 0
            || cmd.blancs < 0
            || cmd.nuls < 0
            || cmd.voix.iter().any(|v| v.voix < 0)
        {
            return Err(refus(RefusMetier::Invalide, "aucun nombre négatif"));
        }
        if cmd.votants > cmd.inscrits || cmd.blancs + cmd.nuls > cmd.votants {
            return Err(refus(RefusMetier::Invalide, "incohérent : votants au plus égaux aux inscrits, blancs et nuls au plus égaux aux votants"));
        }
        let exprimes = cmd.votants - cmd.blancs - cmd.nuls;
        if cmd.voix.iter().map(|v| i64::from(v.voix)).sum::<i64>() != i64::from(exprimes) {
            return Err(refus(
                RefusMetier::Invalide,
                "la somme des voix doit égaler les suffrages exprimés (votants - blancs - nuls)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, scrutin_id).await?;
        exiger_etat(
            &l,
            &["clos", "saisi", "ecart"],
            "les résultats se saisissent après la clôture du scrutin et avant le calcul",
        )?;
        let actifs: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_scrutin_candidat WHERE etablissement_id = $1 AND scrutin_id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(scrutin_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut vus = std::collections::HashSet::new();
        for v in &cmd.voix {
            if !actifs.iter().any(|a| a.0 == v.candidat_id) || !vus.insert(v.candidat_id) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "voix attribuées à un candidat inconnu ou compté deux fois",
                ));
            }
        }
        // Deux personnes différentes ; on ne remplace que sa propre saisie.
        let autres: Vec<(i16, Uuid)> = sqlx::query_as("SELECT saisie_no, saisi_par FROM ent_scrutin_saisie WHERE etablissement_id = $1 AND scrutin_id = $2")
            .bind(etab)
            .bind(scrutin_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        for (no, par) in &autres {
            if *no != saisie_no && *par == acteur {
                return Err(refus(
                    RefusMetier::Interdit,
                    "la seconde saisie est faite par une autre personne (R-IVD10)",
                ));
            }
            if *no == saisie_no && *par != acteur {
                return Err(refus(
                    RefusMetier::Conflit,
                    "cette saisie appartient à une autre personne",
                ));
            }
        }
        sqlx::query("DELETE FROM ent_scrutin_saisie WHERE etablissement_id = $1 AND scrutin_id = $2 AND saisie_no = $3")
            .bind(etab)
            .bind(scrutin_id)
            .bind(saisie_no)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let sid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_scrutin_saisie (id, etablissement_id, scrutin_id, saisie_no, saisi_par, inscrits, votants, blancs, nuls)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(sid)
        .bind(etab)
        .bind(scrutin_id)
        .bind(saisie_no)
        .bind(acteur)
        .bind(cmd.inscrits)
        .bind(cmd.votants)
        .bind(cmd.blancs)
        .bind(cmd.nuls)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (a,) in &actifs {
            let voix = cmd
                .voix
                .iter()
                .find(|v| v.candidat_id == *a)
                .map_or(0, |v| v.voix);
            sqlx::query("INSERT INTO ent_scrutin_voix (etablissement_id, saisie_id, candidat_id, voix) VALUES ($1, $2, $3, $4)")
                .bind(etab)
                .bind(sid)
                .bind(a)
                .bind(voix)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let etat = match saisies_concordent(&mut tx, etab, scrutin_id).await? {
            None => "clos",
            Some(true) => "saisi",
            Some(false) => "ecart",
        };
        poser_etat(&mut tx, etab, scrutin_id, etat, None).await?;
        let v = scrutin_vue(&mut tx, etab, scrutin_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-150, IVD-152 : calcule les sièges, pas à pas ; seulement sur deux saisies identiques.
    pub async fn scrutin_calculer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
    ) -> Result<ScrutinVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsBureau)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, scrutin_id).await?;
        exiger_etat(
            &l,
            &["saisi"],
            "le calcul exige deux saisies identiques (R-IVD10)",
        )?;
        calculer_interne(&mut tx, etab, scrutin_id, &l).await?;
        let v = scrutin_vue(&mut tx, etab, scrutin_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-153 : tire au sort, en présence du bureau, les candidats à égalité ; la graine est publiée, l'ordre est rejouable.
    pub async fn scrutin_tirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
        graine: &str,
    ) -> Result<ScrutinVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsBureau)
            .await?;
        let graine = graine.trim();
        if graine.is_empty() || graine.chars().count() > 200 || graine.contains(['\r', '\n']) {
            return Err(refus(
                RefusMetier::Invalide,
                "graine : 1 à 200 caractères, sur une ligne",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, scrutin_id).await?;
        exiger_etat(&l, &["tirage_requis"], "aucun tirage n'est requis")?;
        let entree = entree_calcul(&mut tx, etab, scrutin_id, &l).await?;
        let s = calcul::calculer(&entree);
        let ordre = calcul::ordre_tirage(graine, scrutin_id, &s.a_departager);
        for (i, c) in ordre.iter().enumerate() {
            sqlx::query("INSERT INTO ent_scrutin_tirage (id, etablissement_id, scrutin_id, candidat_id, rang, graine, tire_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(scrutin_id)
                .bind(c)
                .bind((i + 1) as i16)
                .bind(graine)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        calculer_interne(&mut tx, etab, scrutin_id, &l).await?;
        let v = scrutin_vue(&mut tx, etab, scrutin_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-151 : organise le second tour (les candidats non élus au premier tour, sièges restants).
    pub async fn scrutin_second_tour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
        date_scrutin: NaiveDate,
    ) -> Result<ScrutinVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, scrutin_id).await?;
        exiger_etat(
            &l,
            &["second_tour"],
            "ce scrutin n'appelle pas de second tour",
        )?;
        if l.tour != 1 {
            return Err(refus(RefusMetier::Conflit, "il n'y a que deux tours"));
        }
        if date_scrutin < l.date {
            return Err(refus(
                RefusMetier::Invalide,
                "le second tour suit le premier",
            ));
        }
        let (elus,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_scrutin_resultat WHERE etablissement_id = $1 AND scrutin_id = $2")
            .bind(etab)
            .bind(scrutin_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let nouveau = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_scrutin (id, etablissement_id, instance_id, classe_id, tour, scrutin_precedent_id, sieges_titulaires,
                                      sieges_suppleants, date_scrutin, cree_par)
             VALUES ($1, $2, $3, $4, 2, $5, $6, $7, $8, $9)",
        )
        .bind(nouveau)
        .bind(etab)
        .bind(l.instance_id)
        .bind(l.classe_id)
        .bind(scrutin_id)
        .bind(l.st - elus as i16)
        .bind(l.ss)
        .bind(date_scrutin)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => refus(RefusMetier::Conflit, "le second tour existe déjà"),
            _ => db(e),
        })?;
        sqlx::query(
            "INSERT INTO ent_scrutin_candidat (id, etablissement_id, scrutin_id, personne_id, depose_par)
             SELECT gen_random_uuid(), c.etablissement_id, $3, c.personne_id, $4
               FROM ent_scrutin_candidat c
              WHERE c.etablissement_id = $1 AND c.scrutin_id = $2 AND c.retire_le IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_scrutin_resultat r WHERE r.etablissement_id = c.etablissement_id AND r.candidat_id = c.id)",
        )
        .bind(etab)
        .bind(scrutin_id)
        .bind(nouveau)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = scrutin_vue(&mut tx, etab, nouveau).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// IVD-156, IVD-157 : proclame les résultats et crée sièges et mandats (au premier tour gagné et au dernier tour).
    pub async fn scrutin_proclamer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
    ) -> Result<ScrutinVue, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, scrutin_id).await?;
        exiger_etat(&l, &["calcule"], "seul un scrutin calculé se proclame")?;
        instance_ouverte(&mut tx, etab, l.instance_id).await?;
        // Sièges attendus : ceux du premier tour (les sièges vacants restent visibles).
        let racine = match l.precedent {
            Some(p) => charger(&mut tx, etab, p).await?,
            None => Ligne {
                instance_id: l.instance_id,
                classe_id: l.classe_id,
                tour: 1,
                precedent: None,
                st: l.st,
                ss: l.ss,
                date: l.date,
                etat: l.etat.clone(),
            },
        };
        let (libelle_classe,): (String,) = sqlx::query_as(
            "SELECT libelle FROM ent_classe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(l.classe_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Élus dans l'ordre : ceux du premier tour (titulaires), puis ceux du dernier tour.
        let mut elus: Vec<(Uuid, Uuid, String, i32, i32)> = Vec::new(); // (résultat, personne, qualité, rang, voix)
        let mut offset_titulaires = 0;
        for s in l
            .precedent
            .iter()
            .copied()
            .chain(std::iter::once(scrutin_id))
        {
            let rows = sqlx::query(
                "SELECT r.id, c.personne_id, r.qualite, r.rang::int AS rang, r.voix FROM ent_scrutin_resultat r
                   JOIN ent_scrutin_candidat c ON c.etablissement_id = r.etablissement_id AND c.id = r.candidat_id
                  WHERE r.etablissement_id = $1 AND r.scrutin_id = $2 ORDER BY r.qualite DESC, r.rang",
            )
            .bind(etab)
            .bind(s)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut nb_tit = 0;
            for r in rows {
                let q: String = r.get("qualite");
                let rang: i32 = r.get("rang");
                let rang = if q == "titulaire" {
                    nb_tit += 1;
                    rang + offset_titulaires
                } else {
                    rang
                };
                elus.push((r.get("id"), r.get("personne_id"), q, rang, r.get("voix")));
            }
            offset_titulaires += nb_tit;
        }
        let jour = domain_eleve::horloge::jour_paris();
        // Le mandat de délégué s'arrête avec l'année scolaire de l'instance (borne de fin exclue).
        let (au_prevu,): (NaiveDate,) = sqlx::query_as(
            "SELECT GREATEST(a.date_fin + 1, $3::date + 1) FROM ent_instance i
               JOIN ent_annee_scolaire a ON a.etablissement_id = i.etablissement_id AND a.id = i.annee_id
              WHERE i.etablissement_id = $1 AND i.id = $2",
        )
        .bind(etab)
        .bind(l.instance_id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut sieges_tit: BTreeMap<i32, Uuid> = BTreeMap::new();
        for rang in 1..=i32::from(racine.st) {
            let id = creer_siege(
                &mut tx,
                etab,
                l.instance_id,
                l.classe_id,
                "titulaire",
                None,
                &format!("{libelle_classe} : délégué titulaire {rang}"),
            )
            .await?;
            sieges_tit.insert(rang, id);
        }
        let nb_tit = sieges_tit.len() as i32;
        let mut sieges_sup: BTreeMap<i32, Uuid> = BTreeMap::new();
        for rang in 1..=i32::from(racine.ss) {
            let t = sieges_tit[&(((rang - 1) % nb_tit.max(1)) + 1)];
            let id = creer_siege(
                &mut tx,
                etab,
                l.instance_id,
                l.classe_id,
                "suppleant",
                Some(t),
                &format!("{libelle_classe} : délégué suppléant {rang}"),
            )
            .await?;
            sieges_sup.insert(rang, id);
        }
        for (resultat, personne, qualite, rang, _) in &elus {
            let carte = if qualite == "titulaire" {
                &sieges_tit
            } else {
                &sieges_sup
            };
            let Some(siege) = carte.get(rang) else {
                return Err(refus(
                    RefusMetier::Conflit,
                    "attribution hors des sièges du scrutin",
                ));
            };
            let mandat = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_mandat (id, etablissement_id, instance_id, siege_id, personne_id, fondement, scrutin_id, du, saisi_par, au_prevu)
                 VALUES ($1, $2, $3, $4, $5, 'election', $6, $7, $8, $9)",
            )
            .bind(mandat)
            .bind(etab)
            .bind(l.instance_id)
            .bind(siege)
            .bind(personne)
            .bind(scrutin_id)
            .bind(jour)
            .bind(acteur)
            .bind(au_prevu)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01") => refus(RefusMetier::Conflit, "un siège de cette classe est déjà occupé"),
                _ => db(e),
            })?;
            sqlx::query("UPDATE ent_scrutin_resultat SET mandat_id = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(resultat)
                .bind(mandat)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            evenement(
                &mut tx,
                etab,
                crate::instances_dem0::types::MANDAT_OUVERT,
                mandat,
                acteur,
            )
            .await?;
        }
        sqlx::query("UPDATE ent_scrutin SET etat = 'proclame', proclame_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(scrutin_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::RESULTATS_PROCLAMES,
            scrutin_id,
            acteur,
        )
        .await?;
        let v = scrutin_vue(&mut tx, etab, scrutin_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Campagne des délégués d'une instance (droit `instances.lire`) : un scrutin par classe et par tour, classes dans l'ordre
    /// alphabétique puis tours croissants.
    pub async fn scrutins_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        instance_id: Uuid,
    ) -> Result<Vec<ScrutinLigne>, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT s.id, s.instance_id, s.classe_id, s.tour, s.scrutin_precedent_id, s.sieges_titulaires, s.sieges_suppleants,
                    s.date_scrutin, s.etat, s.explication, c.libelle AS classe_libelle,
                    (SELECT count(*) FROM ent_scrutin_candidat k
                      WHERE k.etablissement_id = s.etablissement_id AND k.scrutin_id = s.id AND k.retire_le IS NULL) AS candidats
               FROM ent_scrutin s JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
              WHERE s.etablissement_id = $1 AND s.instance_id = $2
              ORDER BY c.libelle, s.tour",
        )
        .bind(etab)
        .bind(instance_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| ScrutinLigne {
                scrutin: ScrutinVue {
                    id: r.get("id"),
                    instance_id: r.get("instance_id"),
                    classe_id: r.get("classe_id"),
                    tour: r.get("tour"),
                    scrutin_precedent_id: r.get("scrutin_precedent_id"),
                    sieges_titulaires: r.get("sieges_titulaires"),
                    sieges_suppleants: r.get("sieges_suppleants"),
                    date_scrutin: r.get("date_scrutin"),
                    etat: r.get("etat"),
                    explication: r.get("explication"),
                },
                classe_libelle: r.get("classe_libelle"),
                candidats: r.get("candidats"),
            })
            .collect())
    }

    pub async fn scrutin_detail_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
    ) -> Result<ScrutinDetail, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let scrutin = scrutin_vue(&mut tx, etab, scrutin_id).await?;
        let candidats = sqlx::query(
            "SELECT c.id, c.personne_id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom, c.retire_le IS NOT NULL AS retire
               FROM ent_scrutin_candidat c JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
              WHERE c.etablissement_id = $1 AND c.scrutin_id = $2 ORDER BY p.nom, p.prenom",
        )
        .bind(etab)
        .bind(scrutin_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| CandidatVue { id: r.get("id"), personne_id: r.get("personne_id"), nom: r.get("nom"), retire: r.get("retire") })
        .collect();
        let saisies = sqlx::query("SELECT saisie_no, saisi_par, inscrits, votants, blancs, nuls FROM ent_scrutin_saisie WHERE etablissement_id = $1 AND scrutin_id = $2 ORDER BY saisie_no")
            .bind(etab)
            .bind(scrutin_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .iter()
            .map(|r| SaisieVue { saisie_no: r.get("saisie_no"), saisi_par: r.get("saisi_par"), inscrits: r.get("inscrits"), votants: r.get("votants"), blancs: r.get("blancs"), nuls: r.get("nuls") })
            .collect();
        let resultats = sqlx::query(
            "SELECT r.candidat_id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom, r.qualite, r.rang, r.voix, r.etape
               FROM ent_scrutin_resultat r
               JOIN ent_scrutin_candidat c ON c.etablissement_id = r.etablissement_id AND c.id = r.candidat_id
               JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
              WHERE r.etablissement_id = $1 AND r.scrutin_id = $2 ORDER BY r.qualite DESC, r.rang",
        )
        .bind(etab)
        .bind(scrutin_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| ResultatVue { candidat_id: r.get("candidat_id"), nom: r.get("nom"), qualite: r.get("qualite"), rang: r.get("rang"), voix: r.get("voix"), etape: r.get("etape") })
        .collect();
        Ok(ScrutinDetail {
            scrutin,
            candidats,
            saisies,
            resultats,
        })
    }

    /// Procès-verbal de l'élection des délégués (IVD-154, 155) : à imprimer, signer et afficher.
    pub async fn scrutin_pv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        scrutin_id: Uuid,
    ) -> Result<String, EntDbError> {
        let d = self
            .scrutin_detail_for_actor(etab, acteur, role, scrutin_id)
            .await?;
        if !["calcule", "proclame"].contains(&d.scrutin.etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "le procès-verbal se prépare après le dépouillement",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (classe,): (String,) = sqlx::query_as(
            "SELECT libelle FROM ent_classe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(d.scrutin.classe_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rediger_pv_delegues(&d, &classe))
    }

    /// Lecture des délégués d'une classe (droit `instances.lire`).
    pub async fn delegues_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<DelegueVue>, EntDbError> {
        self.dem1_exiger(etab, acteur, role, Action::InstancesLire)
            .await?;
        self.instances_delegues(etab, classe_id, date).await
    }

    /// Port : les délégués de la classe à une date (titulaires puis suppléants), lus par le socle 23 (conseil de classe).
    pub async fn instances_delegues(
        &self,
        etab: Uuid,
        classe_id: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<DelegueVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT m.id, m.personne_id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom, s.qualite, s.rang
               FROM ent_mandat m
               JOIN ent_instance_siege s ON s.etablissement_id = m.etablissement_id AND s.id = m.siege_id
               JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
              WHERE m.etablissement_id = $1 AND s.classe_id = $2 AND m.du <= $3
                AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR $3 < COALESCE(m.clos_le, m.au_prevu))
              ORDER BY s.qualite DESC, s.rang",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(date)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| DelegueVue {
                mandat_id: r.get("id"),
                personne_id: r.get("personne_id"),
                nom: r.get("nom"),
                qualite: r.get("qualite"),
                rang: r.get("rang"),
            })
            .collect())
    }
}

// ───────────────────────────── Aides ─────────────────────────────

fn exiger_etat(l: &Ligne, permis: &[&str], message: &'static str) -> Result<(), EntDbError> {
    if permis.contains(&l.etat.as_str()) {
        Ok(())
    } else {
        Err(refus(RefusMetier::Conflit, message))
    }
}

fn rediger_pv_delegues(d: &ScrutinDetail, classe: &str) -> String {
    let s = &d.scrutin;
    let mut t = vec![
        "PROCÈS-VERBAL DE L'ÉLECTION DES DÉLÉGUÉS".to_string(),
        format!(
            "Classe : {classe}. {} tour, scrutin du {}.",
            if s.tour == 1 { "Premier" } else { "Second" },
            s.date_scrutin.format("%d/%m/%Y")
        ),
        format!(
            "Sièges : {} titulaire(s), {} suppléant(s).",
            s.sieges_titulaires, s.sieges_suppleants
        ),
    ];
    if let Some(x) = d.saisies.first() {
        t.push(format!(
            "Inscrits : {}. Votants : {}. Blancs : {}. Nuls : {}. Suffrages exprimés : {}.",
            x.inscrits,
            x.votants,
            x.blancs,
            x.nuls,
            x.votants - x.blancs - x.nuls
        ));
    }
    let noms: Vec<&str> = d
        .candidats
        .iter()
        .filter(|c| !c.retire)
        .map(|c| c.nom.as_str())
        .collect();
    t.push(format!(
        "Candidats : {}.",
        if noms.is_empty() {
            "aucun".to_string()
        } else {
            noms.join(", ")
        }
    ));
    if let Some(x) = &s.explication {
        t.push(x.clone());
    }
    for r in &d.resultats {
        t.push(format!(
            "- {} {} : {} ({} voix)",
            if r.qualite == "titulaire" {
                "Titulaire"
            } else {
                "Suppléant"
            },
            r.rang,
            r.nom,
            r.voix
        ));
    }
    t.push(
        "\nLe bureau de vote :                              Le chef d'établissement :".to_string(),
    );
    t.join("\n")
}

async fn charger(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Ligne, EntDbError> {
    let r = sqlx::query(
        "SELECT instance_id, classe_id, tour, scrutin_precedent_id, sieges_titulaires, sieges_suppleants, date_scrutin, etat
           FROM ent_scrutin WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(Ligne {
        instance_id: r.get("instance_id"),
        classe_id: r.get("classe_id"),
        tour: r.get("tour"),
        precedent: r.get("scrutin_precedent_id"),
        st: r.get("sieges_titulaires"),
        ss: r.get("sieges_suppleants"),
        date: r.get("date_scrutin"),
        etat: r.get("etat"),
    })
}

async fn poser_etat(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    etat: &str,
    explication: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_scrutin SET etat = $3, explication = COALESCE($4, explication), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .bind(etat)
        .bind(explication)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn scrutin_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ScrutinVue, EntDbError> {
    let r = sqlx::query(
        "SELECT id, instance_id, classe_id, tour, scrutin_precedent_id, sieges_titulaires, sieges_suppleants, date_scrutin, etat, explication
           FROM ent_scrutin WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(ScrutinVue {
        id: r.get("id"),
        instance_id: r.get("instance_id"),
        classe_id: r.get("classe_id"),
        tour: r.get("tour"),
        scrutin_precedent_id: r.get("scrutin_precedent_id"),
        sieges_titulaires: r.get("sieges_titulaires"),
        sieges_suppleants: r.get("sieges_suppleants"),
        date_scrutin: r.get("date_scrutin"),
        etat: r.get("etat"),
        explication: r.get("explication"),
    })
}

async fn candidat_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CandidatVue, EntDbError> {
    let r = sqlx::query(
        "SELECT c.id, c.personne_id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom, c.retire_le IS NOT NULL AS retire
           FROM ent_scrutin_candidat c JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
          WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(CandidatVue {
        id: r.get("id"),
        personne_id: r.get("personne_id"),
        nom: r.get("nom"),
        retire: r.get("retire"),
    })
}

/// La personne qui représente l'élève (créée au besoin, avec son nom et son prénom seulement).
pub(crate) async fn personne_de_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
) -> Result<Uuid, EntDbError> {
    let p: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2")
            .bind(etab)
            .bind(eleve_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    if let Some((id,)) = p {
        return Ok(id);
    }
    let id = Uuid::new_v4();
    let n = sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id)
         SELECT $1, e.etablissement_id, e.nom, e.prenom, e.id FROM ent_eleve e WHERE e.etablissement_id = $2 AND e.id = $3",
    )
    .bind(id)
    .bind(etab)
    .bind(eleve_id)
    .execute(conn)
    .await
    .map_err(db)?;
    if n.rows_affected() == 0 {
        return Err(introuvable());
    }
    Ok(id)
}

/// Les deux saisies existent-elles et concordent-elles ? `None` : il en manque une.
async fn saisies_concordent(
    conn: &mut PgConnection,
    etab: Uuid,
    scrutin_id: Uuid,
) -> Result<Option<bool>, EntDbError> {
    let rows = sqlx::query("SELECT id, saisie_no, inscrits, votants, blancs, nuls FROM ent_scrutin_saisie WHERE etablissement_id = $1 AND scrutin_id = $2 ORDER BY saisie_no")
        .bind(etab)
        .bind(scrutin_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    if rows.len() < 2 {
        return Ok(None);
    }
    let tete = |r: &sqlx::postgres::PgRow| {
        (
            r.get::<i32, _>("inscrits"),
            r.get::<i32, _>("votants"),
            r.get::<i32, _>("blancs"),
            r.get::<i32, _>("nuls"),
        )
    };
    if tete(&rows[0]) != tete(&rows[1]) {
        return Ok(Some(false));
    }
    let mut cartes: Vec<BTreeMap<Uuid, i32>> = Vec::new();
    for r in &rows {
        let id: Uuid = r.get("id");
        let v: Vec<(Uuid, i32)> = sqlx::query_as("SELECT candidat_id, voix FROM ent_scrutin_voix WHERE etablissement_id = $1 AND saisie_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        cartes.push(v.into_iter().collect());
    }
    Ok(Some(cartes[0] == cartes[1]))
}

async fn entree_calcul(
    conn: &mut PgConnection,
    etab: Uuid,
    scrutin_id: Uuid,
    l: &Ligne,
) -> Result<calcul::Entree, EntDbError> {
    let (saisie, votants, blancs, nuls): (Uuid, i32, i32, i32) =
        sqlx::query_as("SELECT id, votants, blancs, nuls FROM ent_scrutin_saisie WHERE etablissement_id = $1 AND scrutin_id = $2 AND saisie_no = 1")
            .bind(etab)
            .bind(scrutin_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .ok_or_else(|| refus(RefusMetier::Conflit, "aucune saisie"))?;
    let rows = sqlx::query(
        "SELECT v.candidat_id, v.voix, e.date_naissance, t.rang AS rang_tirage
           FROM ent_scrutin_voix v
           JOIN ent_scrutin_candidat c ON c.etablissement_id = v.etablissement_id AND c.id = v.candidat_id
           JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
           LEFT JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
           LEFT JOIN ent_scrutin_tirage t ON t.etablissement_id = c.etablissement_id AND t.candidat_id = c.id
          WHERE v.etablissement_id = $1 AND v.saisie_id = $2 AND c.retire_le IS NULL",
    )
    .bind(etab)
    .bind(saisie)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(calcul::Entree {
        tour: l.tour as u8,
        sieges_titulaires: l.st as u32,
        sieges_suppleants: l.ss as u32,
        exprimes: (votants - blancs - nuls) as u32,
        candidats: rows
            .iter()
            .map(|r| calcul::CandidatVoix {
                id: r.get("candidat_id"),
                voix: r.get::<i32, _>("voix") as u32,
                naissance: r.get("date_naissance"),
                rang_tirage: r.get::<Option<i16>, _>("rang_tirage").map(|x| x as u32),
            })
            .collect(),
    })
}

/// Calcule, écrit l'explication, les attributions et l'état suivant.
async fn calculer_interne(
    conn: &mut PgConnection,
    etab: Uuid,
    scrutin_id: Uuid,
    l: &Ligne,
) -> Result<(), EntDbError> {
    let entree = entree_calcul(conn, etab, scrutin_id, l).await?;
    let s = calcul::calculer(&entree);
    let noms: HashMap<Uuid, String> = sqlx::query(
        "SELECT c.id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom FROM ent_scrutin_candidat c
           JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
          WHERE c.etablissement_id = $1 AND c.scrutin_id = $2",
    )
    .bind(etab)
    .bind(scrutin_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .iter()
    .map(|r| (r.get("id"), r.get("nom")))
    .collect();
    // L'explication cite les noms (affichée au bureau) à la place des identifiants.
    let mut texte = s.explication.join("\n");
    for (id, nom) in &noms {
        texte = texte.replace(&id.to_string(), nom);
    }
    for a in &s.attributions {
        sqlx::query(
            "INSERT INTO ent_scrutin_resultat (id, etablissement_id, scrutin_id, candidat_id, qualite, rang, voix, etape)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(scrutin_id)
        .bind(a.candidat_id)
        .bind(a.qualite)
        .bind(a.rang as i16)
        .bind(a.voix as i32)
        .bind(a.etape)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    let etat = match s.issue {
        calcul::Issue::Pourvu | calcul::Issue::Carence => "calcule",
        calcul::Issue::SecondTour => "second_tour",
        calcul::Issue::TirageRequis => "tirage_requis",
    };
    poser_etat(conn, etab, scrutin_id, etat, Some(&texte)).await
}

async fn creer_siege(
    conn: &mut PgConnection,
    etab: Uuid,
    instance_id: Uuid,
    classe_id: Uuid,
    qualite: &str,
    titulaire: Option<Uuid>,
    libelle: &str,
) -> Result<Uuid, EntDbError> {
    let (rang,): (i32,) = sqlx::query_as(
        "SELECT COALESCE(max(rang), 0)::int + 1 FROM ent_instance_siege
          WHERE etablissement_id = $1 AND instance_id = $2 AND college_code = 'delegues' AND qualite = $3",
    )
    .bind(etab)
    .bind(instance_id)
    .bind(qualite)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_instance_siege (id, etablissement_id, instance_id, college_code, rang, qualite, voix, titulaire_siege_id, libelle, classe_id)
         VALUES ($1, $2, $3, 'delegues', $4, $5, 'deliberative', $6, $7, $8)",
    )
    .bind(id)
    .bind(etab)
    .bind(instance_id)
    .bind(rang)
    .bind(qualite)
    .bind(titulaire)
    .bind(libelle)
    .bind(classe_id)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::calcul::*;
    use super::*;

    fn j(a: i32, m: u32, d: u32) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(a, m, d)
    }
    fn c(n: u128, voix: u32, nais: Option<NaiveDate>) -> CandidatVoix {
        CandidatVoix {
            id: Uuid::from_u128(n),
            voix,
            naissance: nais,
            rang_tirage: None,
        }
    }
    fn entree(tour: u8, exprimes: u32, candidats: Vec<CandidatVoix>) -> Entree {
        Entree {
            tour,
            sieges_titulaires: 2,
            sieges_suppleants: 2,
            exprimes,
            candidats,
        }
    }

    #[test]
    fn premier_tour_majorite_absolue_puis_second_tour() {
        let s = calculer(&entree(
            1,
            24,
            vec![
                c(1, 14, j(2012, 3, 1)),
                c(2, 6, j(2012, 4, 1)),
                c(3, 4, j(2012, 5, 1)),
            ],
        ));
        assert_eq!(s.issue, Issue::SecondTour);
        assert_eq!(s.attributions.len(), 1);
        assert_eq!(
            (
                s.attributions[0].candidat_id,
                s.attributions[0].qualite,
                s.attributions[0].etape
            ),
            (Uuid::from_u128(1), "titulaire", "majorite_absolue")
        );
        assert!(s.explication.iter().any(|l| l.contains("majorité absolue")));
    }

    #[test]
    fn la_moitie_exacte_n_est_pas_la_majorite_absolue() {
        let s = calculer(&entree(
            1,
            20,
            vec![
                c(1, 10, j(2012, 3, 1)),
                c(2, 6, j(2012, 4, 1)),
                c(3, 4, j(2012, 5, 1)),
            ],
        ));
        assert_eq!(s.issue, Issue::SecondTour);
        assert!(s.attributions.is_empty());
    }

    #[test]
    fn second_tour_majorite_relative_titulaires_puis_suppleants() {
        let s = calculer(&entree(
            2,
            25,
            vec![
                c(1, 3, j(2012, 3, 1)),
                c(2, 9, j(2012, 4, 1)),
                c(3, 7, j(2012, 5, 1)),
                c(4, 5, j(2012, 6, 1)),
                c(5, 1, j(2012, 7, 1)),
            ],
        ));
        assert_eq!(s.issue, Issue::Pourvu);
        let v: Vec<_> = s
            .attributions
            .iter()
            .map(|a| (a.candidat_id.as_u128(), a.qualite, a.rang))
            .collect();
        assert_eq!(
            v,
            vec![
                (2, "titulaire", 1),
                (3, "titulaire", 2),
                (4, "suppleant", 1),
                (1, "suppleant", 2)
            ]
        );
    }

    #[test]
    fn egalite_le_plus_jeune_passe_devant() {
        let s = calculer(&entree(
            2,
            20,
            vec![
                c(1, 8, j(2012, 3, 1)),
                c(2, 8, j(2012, 9, 1)),
                c(3, 2, j(2012, 5, 1)),
                c(4, 1, j(2012, 5, 1)),
                c(5, 1, j(2012, 6, 1)),
            ],
        ));
        assert_eq!(s.issue, Issue::Pourvu);
        assert_eq!(
            s.attributions[0].candidat_id,
            Uuid::from_u128(2),
            "né le 1er septembre : le plus jeune"
        );
    }

    #[test]
    fn egalite_a_age_egal_exige_un_tirage_puis_se_resout() {
        let mut e = entree(
            2,
            20,
            vec![
                c(1, 8, j(2012, 3, 1)),
                c(2, 8, j(2012, 3, 1)),
                c(3, 2, j(2012, 5, 1)),
                c(4, 1, j(2012, 6, 1)),
                c(5, 1, j(2012, 7, 1)),
            ],
        );
        let s = calculer(&e);
        assert_eq!(s.issue, Issue::TirageRequis);
        assert!(
            s.a_departager.contains(&Uuid::from_u128(1))
                && s.a_departager.contains(&Uuid::from_u128(2))
        );
        e.candidats[0].rang_tirage = Some(2);
        e.candidats[1].rang_tirage = Some(1);
        let s = calculer(&e);
        assert_eq!(s.issue, Issue::Pourvu);
        assert_eq!(s.attributions[0].candidat_id, Uuid::from_u128(2));
    }

    #[test]
    fn egalite_a_trois_ou_quatre_tire_tout_le_groupe() {
        for n in [3u128, 4] {
            let candidats: Vec<_> = (1..=n).map(|i| c(i, 8, j(2012, 3, 1))).collect();
            let mut e = entree(2, 30, candidats);
            (e.sieges_titulaires, e.sieges_suppleants) = (1, 0);
            let s = calculer(&e);
            assert_eq!(
                (s.issue, s.a_departager.len()),
                (Issue::TirageRequis, n as usize)
            );
            // Après tirage, n'importe lequel du groupe peut être élu : ici le dernier.
            for (i, cand) in e.candidats.iter_mut().enumerate() {
                cand.rang_tirage = Some((n as usize - i) as _);
            }
            assert_eq!(calculer(&e).attributions[0].candidat_id, Uuid::from_u128(n));
        }
    }

    #[test]
    fn un_age_inconnu_ne_departage_personne_dans_le_groupe() {
        let mut inconnu = c(3, 8, j(2012, 3, 1));
        inconnu.naissance = None;
        let mut e = entree(
            2,
            30,
            vec![c(1, 8, j(2012, 9, 1)), c(2, 8, j(2012, 3, 1)), inconnu],
        );
        (e.sieges_titulaires, e.sieges_suppleants) = (1, 0);
        let s = calculer(&e);
        assert_eq!((s.issue, s.a_departager.len()), (Issue::TirageRequis, 3));
    }

    #[test]
    fn une_egalite_hors_des_sieges_ne_demande_pas_de_tirage() {
        let mut e = entree(
            2,
            20,
            vec![
                c(1, 9, j(2012, 3, 1)),
                c(2, 5, j(2012, 4, 1)),
                c(3, 3, j(2012, 5, 1)),
                c(4, 2, j(2012, 6, 1)),
                c(5, 1, j(2012, 7, 1)),
                c(6, 1, j(2012, 7, 1)),
            ],
        );
        e.sieges_titulaires = 1;
        e.sieges_suppleants = 1;
        assert_eq!(calculer(&e).issue, Issue::Pourvu);
    }

    #[test]
    fn candidat_unique_et_carences() {
        // CIV-34 : candidat unique, majorité absolue au premier tour (2 sièges : il en reste, second tour).
        let s = calculer(&entree(1, 20, vec![c(1, 15, j(2012, 3, 1))]));
        assert_eq!((s.issue, s.attributions.len()), (Issue::SecondTour, 1));
        // Second tour, un seul candidat pour quatre sièges : un titulaire, trois sièges vacants.
        let s = calculer(&entree(2, 20, vec![c(1, 15, j(2012, 3, 1))]));
        assert_eq!((s.issue, s.attributions.len()), (Issue::Carence, 1));
        // Aucun candidat.
        let s = calculer(&entree(1, 0, vec![]));
        assert_eq!((s.issue, s.attributions.len()), (Issue::Carence, 0));
    }

    #[test]
    fn le_tirage_est_rejouable_et_depend_de_la_graine() {
        let scrutin = Uuid::from_u128(99);
        let ids: Vec<Uuid> = (1..=5).map(Uuid::from_u128).collect();
        let a = ordre_tirage("graine publique", scrutin, &ids);
        assert_eq!(a, ordre_tirage("graine publique", scrutin, &ids));
        assert_eq!(
            a,
            ordre_tirage("  graine publique ", scrutin, &ids),
            "espaces de bord ignorés"
        );
        let mut inv = ids.clone();
        inv.reverse();
        assert_eq!(
            a,
            ordre_tirage("graine publique", scrutin, &inv),
            "indépendant de l'ordre d'entrée"
        );
        assert_ne!(a, ordre_tirage("autre graine", scrutin, &ids));
        let mut tri = a.clone();
        tri.sort();
        assert_eq!(tri, ids);
    }
}
