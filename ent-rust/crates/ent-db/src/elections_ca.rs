//! Socle 46, lots DEM2 à DEM4 : corps électoraux, listes, élections au conseil d'administration et élections internes
//! (CVL, commission permanente, conseil de discipline…). Migration 7530. Conception : `46_INSTANCES.md` §9, §20.2 à §20.4.
//!
//! - Le corps électoral est **calculé** (parents titulaires de l'autorité parentale, personnels par collège, élèves des
//!   classes, membres d'une instance), puis **figé** avec son empreinte (R-IVD5). Il ne change ensuite que par décision
//!   sur réclamation. Une personne n'y figure qu'une fois (R-IVD6).
//! - Une candidature est toujours une liste : proportionnelle au plus fort reste (parents, personnels) ou scrutin
//!   plurinominal à un tour (CVL, instances internes : titulaire et suppléant).
//! - Résultats saisis **deux fois** par deux personnes (R-IVD10) ; une égalité sur un siège demande un départage motivé.
//! - La proclamation crée les sièges et les mandats ; un recours qui annule l'élection clôt les mandats.
//! - Le vote électronique n'existe pas ici (lot DEM10, en attente de décision).

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::elections_suivi::{journal_election, EvenementScrutin};
use crate::instances_dem0::{evenement, instance_ouverte};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const LISTE_FIGEE: &str = "elections.liste_figee";
    pub const PROCLAMEE: &str = "elections.proclamee";
    pub const RECOURS_DECIDE: &str = "elections.recours_decide";
}

pub const CATEGORIES: [&str; 6] = [
    "parents",
    "personnels_enseignement",
    "personnels_atss",
    "eleves_classes",
    "membres_instance",
    "libre",
];
pub const PROPORTIONNELLE: &str = "proportionnelle_plus_fort_reste";
pub const PLURINOMINAL: &str = "plurinominal_1_tour";
const FAMILLES_ENSEIGNEMENT: [&str; 4] =
    ["enseignement", "education", "accompagnement", "direction"];
const FAMILLES_ATSS: [&str; 4] = [
    "administration",
    "sante_social",
    "service_agents",
    "technique",
];

/// Calculs purs (testés sans base).
pub mod calcul {
    use super::*;

    #[derive(Debug, Clone)]
    pub struct ListeVoix {
        pub id: Uuid,
        pub voix: u32,
        /// Nombre de candidats de la liste (plafond de sièges).
        pub candidats: u32,
        /// Rang de départage décidé par le bureau (1 = prioritaire).
        pub departage: Option<u32>,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Sieges {
        pub liste_id: Uuid,
        pub au_quotient: u32,
        pub au_reste: u32,
    }

    #[derive(Debug, PartialEq, Eq)]
    pub enum Resultat {
        Calcule(Vec<Sieges>),
        /// Listes à départager parce qu'une égalité touche un siège.
        Egalite(Vec<Uuid>),
    }

    fn cle(l: &ListeVoix) -> u32 {
        l.departage.unwrap_or(u32::MAX)
    }

    /// Proportionnelle au plus fort reste (R421-30) : quotient = exprimés / sièges ; restes ; égalité de restes, la liste
    /// qui a le plus de voix, puis départage (candidat le plus âgé). Une liste ne reçoit pas plus de sièges qu'elle n'a
    /// de candidats : les sièges en trop passent aux listes suivantes.
    pub fn proportionnelle(sieges: u32, listes: &[ListeVoix]) -> Resultat {
        let exprimes: u64 = listes.iter().map(|l| u64::from(l.voix)).sum();
        let mut out: Vec<Sieges> = listes
            .iter()
            .map(|l| Sieges {
                liste_id: l.id,
                au_quotient: 0,
                au_reste: 0,
            })
            .collect();
        if exprimes == 0 || sieges == 0 {
            return Resultat::Calcule(out);
        }
        let mut restes: Vec<(usize, u64)> = Vec::new();
        let mut pris = 0u32;
        for (i, l) in listes.iter().enumerate() {
            let produit = u64::from(l.voix) * u64::from(sieges);
            let quotient = u32::try_from(produit / exprimes)
                .unwrap_or(sieges)
                .min(l.candidats);
            out[i].au_quotient = quotient;
            pris += quotient;
            restes.push((i, produit % exprimes));
        }
        let mut restants = sieges.saturating_sub(pris);
        restes.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then(listes[b.0].voix.cmp(&listes[a.0].voix))
                .then(cle(&listes[a.0]).cmp(&cle(&listes[b.0])))
        });
        while restants > 0 {
            let ouverts: Vec<(usize, u64)> = restes
                .iter()
                .copied()
                .filter(|(i, _)| out[*i].au_quotient + out[*i].au_reste < listes[*i].candidats)
                .collect();
            if ouverts.is_empty() {
                break;
            }
            let n = (restants as usize).min(ouverts.len());
            if n < ouverts.len() {
                let (d, h) = (ouverts[n - 1], ouverts[n]);
                if d.1 == h.1
                    && listes[d.0].voix == listes[h.0].voix
                    && cle(&listes[d.0]) == cle(&listes[h.0])
                {
                    return Resultat::Egalite(
                        ouverts
                            .iter()
                            .filter(|(i, r)| *r == d.1 && listes[*i].voix == listes[d.0].voix)
                            .map(|(i, _)| listes[*i].id)
                            .collect(),
                    );
                }
            }
            for (i, _) in ouverts.iter().take(n) {
                out[*i].au_reste += 1;
            }
            restants -= n as u32;
        }
        Resultat::Calcule(out)
    }

    /// Plurinominal à un tour : les candidatures qui ont le plus de voix ; une égalité sur le dernier siège se départage
    /// (règle du plus jeune pour le CVL, R421-44). Une candidature sans aucune voix n'est pas élue.
    pub fn plurinominal(sieges: u32, listes: &[ListeVoix]) -> Result<Vec<Uuid>, Vec<Uuid>> {
        let mut t: Vec<&ListeVoix> = listes.iter().filter(|l| l.voix > 0).collect();
        t.sort_by(|a, b| b.voix.cmp(&a.voix).then(cle(a).cmp(&cle(b))));
        let n = sieges as usize;
        if t.len() > n && n > 0 {
            let (d, h) = (t[n - 1], t[n]);
            if d.voix == h.voix && cle(d) == cle(h) {
                return Err(t
                    .iter()
                    .filter(|l| l.voix == d.voix)
                    .map(|l| l.id)
                    .collect());
            }
        }
        Ok(t.into_iter().take(n).map(|l| l.id).collect())
    }

    /// `n` jours ouvrés (lundi à vendredi) après `d` ; les jours fériés ne sont pas connus ici.
    pub fn apres_jours_ouvres(d: NaiveDate, n: u32) -> NaiveDate {
        let mut j = d;
        let mut reste = n;
        while reste > 0 {
            j += Duration::days(1);
            if !matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
                reste -= 1;
            }
        }
        j
    }
}

// ───────────────────────────── Commandes et vues ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct OuvrirElection {
    pub instance_id: Uuid,
    pub categorie: String,
    pub libelle: String,
    /// Collège des sièges de l'instance que l'élection pourvoit (parents, personnels…).
    pub college_code: Option<String>,
    pub mode_code: Option<String>,
    pub sieges_titulaires: u32,
    pub suppleants: Option<bool>,
    pub source_instance_id: Option<Uuid>,
    pub source_college_code: Option<String>,
    #[serde(default)]
    pub classes: Vec<Uuid>,
    pub date_scrutin: NaiveDate,
    /// Par défaut : 20 jours avant le scrutin (R421-30).
    pub liste_le: Option<NaiveDate>,
    /// Par défaut : 11 jours avant le scrutin (10 jours francs).
    pub candidatures_le: Option<NaiveDate>,
    pub correspondance: Option<bool>,
    pub urne: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeposerListe {
    pub libelle: String,
    /// Dans l'ordre de la liste (titulaire puis suppléant au scrutin plurinominal).
    pub candidats: Vec<Uuid>,
    pub profession_foi: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct VoixListe {
    pub liste_id: Uuid,
    pub voix: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaisirElection {
    pub inscrits: u32,
    pub votants: u32,
    pub blancs: u32,
    pub nuls: u32,
    pub voix: Vec<VoixListe>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Departager {
    /// Listes à égalité, de la prioritaire à la dernière.
    pub ordre: Vec<Uuid>,
    pub motif: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElectionVue {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub instance_libelle: String,
    pub categorie: String,
    pub libelle: String,
    pub college_code: Option<String>,
    pub mode_code: String,
    pub sieges_titulaires: i16,
    pub suppleants: bool,
    pub date_reference: NaiveDate,
    pub date_scrutin: NaiveDate,
    pub liste_le: NaiveDate,
    pub candidatures_le: NaiveDate,
    pub urne: bool,
    pub correspondance: bool,
    pub electronique: bool,
    pub etat: String,
    pub empreinte: Option<String>,
    pub explication: Option<String>,
    pub proclamee_le: Option<NaiveDate>,
    pub recours_jusqu_au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElecteurVue {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    pub raison_code: String,
    pub anomalie: Option<String>,
    pub inscrit_par: String,
    pub retire: bool,
    pub emarge: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidatElection {
    pub personne_id: Uuid,
    pub nom: String,
    pub rang: i16,
    /// Accord enregistré du candidat ; jamais rendu aux électeurs.
    pub accord_le: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListeElectionVue {
    pub id: Uuid,
    pub numero: i16,
    pub libelle: String,
    pub profession_foi: Option<String>,
    pub etat: String,
    pub motif: Option<String>,
    pub candidats: Vec<CandidatElection>,
    /// Voix (première saisie), une fois le dépouillement concordant.
    pub voix: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SiegeElu {
    pub qualite: String,
    pub rang: i16,
    pub nom: String,
    pub liste_libelle: String,
    pub attribution: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReclamationVue {
    pub id: Uuid,
    pub personne_nom: String,
    pub objet: String,
    pub decision: Option<String>,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecoursVue {
    pub id: Uuid,
    pub depose_par: String,
    pub objet: String,
    pub depose_le: NaiveDate,
    pub decision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Depouillement {
    pub inscrits: i32,
    pub votants: i32,
    pub blancs: i32,
    pub nuls: i32,
    pub exprimes: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElectionDetail {
    pub election: ElectionVue,
    pub inscrits: u32,
    pub emarges: u32,
    pub anomalies: u32,
    pub listes: Vec<ListeElectionVue>,
    pub saisies: Vec<i16>,
    pub depouillement: Option<Depouillement>,
    pub elus: Vec<SiegeElu>,
    pub reclamations: Vec<ReclamationVue>,
    pub recours: Vec<RecoursVue>,
    /// Incidents, reports et rappels, dans l'ordre.
    pub journal: Vec<EvenementScrutin>,
    /// Listes à départager quand l'état est `departage_requis`.
    pub a_departager: Vec<Uuid>,
}

/// Ce que voit un électeur ou un candidat : jamais le corps électoral.
#[derive(Debug, Clone, Serialize)]
pub struct MonElection {
    pub election: ElectionVue,
    pub listes: Vec<ListeElectionVue>,
    pub elus: Vec<SiegeElu>,
    /// Aucun détail des voix sous 10 votants (R-IVD13).
    pub depouillement: Option<Depouillement>,
    pub ma_reclamation: Option<String>,
    /// Vrai quand une candidature à mon nom attend mon accord.
    pub accord_attendu: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProcesVerbal {
    pub texte: String,
}

// ───────────────────────────── Actions ─────────────────────────────

impl PgEnt {
    pub(crate) async fn ele_exiger(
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

    pub async fn election_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: OuvrirElection,
    ) -> Result<ElectionVue, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if !CATEGORIES.contains(&cmd.categorie.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "catégorie d'élection inconnue",
            ));
        }
        let mode = cmd.mode_code.clone().unwrap_or_else(|| {
            if ["parents", "personnels_enseignement", "personnels_atss"]
                .contains(&cmd.categorie.as_str())
            {
                PROPORTIONNELLE.into()
            } else {
                PLURINOMINAL.into()
            }
        });
        if ![PROPORTIONNELLE, PLURINOMINAL].contains(&mode.as_str()) {
            return Err(refus(RefusMetier::Invalide, "mode de scrutin inconnu"));
        }
        if !texte_ligne(&cmd.libelle, 1, 160) {
            return Err(refus(
                RefusMetier::Invalide,
                "libellé : 1 à 160 caractères, sur une ligne",
            ));
        }
        if !(1..=40).contains(&cmd.sieges_titulaires) {
            return Err(refus(RefusMetier::Invalide, "de 1 à 40 sièges titulaires"));
        }
        if (cmd.categorie == "membres_instance") != cmd.source_instance_id.is_some() {
            return Err(refus(
                RefusMetier::Invalide,
                "les membres d'une instance ne votent que si cette instance est désignée",
            ));
        }
        let liste_le = cmd
            .liste_le
            .unwrap_or(cmd.date_scrutin - Duration::days(20));
        let candidatures_le = cmd
            .candidatures_le
            .unwrap_or(cmd.date_scrutin - Duration::days(11));
        if liste_le > cmd.date_scrutin || candidatures_le > cmd.date_scrutin {
            return Err(refus(
                RefusMetier::Invalide,
                "les échéances précèdent le scrutin",
            ));
        }
        let (urne, corresp) = (
            cmd.urne.unwrap_or(true),
            cmd.correspondance.unwrap_or(cmd.categorie == "parents"),
        );
        if !urne && !corresp {
            return Err(refus(
                RefusMetier::Invalide,
                "une modalité de vote au moins : urne ou correspondance",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        instance_ouverte(&mut tx, etab, cmd.instance_id).await?;
        if let Some(s) = cmd.source_instance_id {
            let (_,) = sqlx::query_as::<_, (Uuid,)>(
                "SELECT id FROM ent_instance WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(s)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        }
        let college = college_de(
            &mut tx,
            etab,
            cmd.instance_id,
            &cmd.categorie,
            cmd.college_code.as_deref(),
        )
        .await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_election (id, etablissement_id, instance_id, categorie, libelle, college_code, mode_code, sieges_titulaires,
                suppleants, source_instance_id, source_college_code, date_reference, date_scrutin, liste_le, candidatures_le, urne, correspondance, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$12,$14,$15,$16,$17)",
        )
        .bind(id)
        .bind(etab)
        .bind(cmd.instance_id)
        .bind(&cmd.categorie)
        .bind(cmd.libelle.trim())
        .bind(college)
        .bind(&mode)
        .bind(cmd.sieges_titulaires as i16)
        .bind(cmd.suppleants.unwrap_or(true))
        .bind(cmd.source_instance_id)
        .bind(cmd.source_college_code.as_deref().filter(|c| !c.is_empty()))
        .bind(liste_le)
        .bind(cmd.date_scrutin)
        .bind(candidatures_le)
        .bind(urne)
        .bind(corresp)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for c in &cmd.classes {
            let n = sqlx::query(
                "INSERT INTO ent_election_classe (etablissement_id, election_id, classe_id)
                 SELECT $1, $2, id FROM ent_classe WHERE etablissement_id = $1 AND id = $3 ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(c)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if n.rows_affected() == 0 {
                return Err(introuvable());
            }
        }
        let v = vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Calcule (ou recalcule, tant que la liste n'est pas figée) le corps électoral.
    pub async fn election_corps_calculer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<ElecteurVue>, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(&e, &["ouverte"], "le corps électoral est figé")?;
        // Un électeur retiré à la main le reste : un nouveau calcul ne défait pas une correction.
        sqlx::query("DELETE FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2 AND inscrit_par = 'calcul' AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        calculer_corps(&mut tx, etab, &e).await?;
        let v = electeurs(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn election_electeurs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<ElecteurVue>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ElectionsBureau)
            .await?
        {
            self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        vue(&mut tx, etab, id).await?;
        electeurs(&mut tx, etab, id).await
    }

    /// Ajout manuel (corps « libre » ou correction avant figement).
    pub async fn election_electeur_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        personne_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["ouverte"],
            "le corps électoral est figé : passer par une réclamation",
        )?;
        inscrire(
            &mut tx,
            etab,
            id,
            personne_id,
            "saisie_manuelle",
            None,
            "manuel",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn election_electeur_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        electeur_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["ouverte"],
            "le corps électoral est figé : passer par une réclamation",
        )?;
        let n = sqlx::query("UPDATE ent_election_electeur SET retire_le = now() WHERE etablissement_id = $1 AND election_id = $2 AND id = $3 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(electeur_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn election_figer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ElectionVue, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(&e, &["ouverte"], "la liste est déjà figée")?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT personne_id FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2 AND retire_le IS NULL ORDER BY personne_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if ids.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "liste électorale vide : calculer le corps électoral d'abord",
            ));
        }
        let mut h = Sha256::new();
        for (p,) in &ids {
            h.update(p.as_bytes());
        }
        let empreinte = h
            .finalize()
            .iter()
            .map(|o| format!("{o:02x}"))
            .collect::<String>();
        sqlx::query("UPDATE ent_election SET etat = 'liste_figee', liste_figee_le = now(), empreinte = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&empreinte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evenement(&mut tx, etab, types::LISTE_FIGEE, e.instance_id, acteur).await?;
        let v = vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Réclamation sur la liste, déposée par l'intéressé (sa propre personne) ou par l'organisateur pour quelqu'un.
    pub async fn election_reclamer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        objet: &str,
        personne_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        if objet.trim().is_empty() || objet.chars().count() > 500 {
            return Err(refus(
                RefusMetier::Invalide,
                "objet de la réclamation : 1 à 500 caractères",
            ));
        }
        let organisateur = self
            .a_action_etablissement(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["liste_figee", "candidatures_arretees", "ouverte"],
            "le délai des réclamations est passé",
        )?;
        let personne = match personne_id {
            Some(p) if organisateur => p,
            _ => ma_personne(&mut tx, etab, acteur).await?.ok_or_else(|| {
                refus(
                    RefusMetier::Invalide,
                    "aucune fiche personne liée à ce compte",
                )
            })?,
        };
        sqlx::query("INSERT INTO ent_election_reclamation (id, etablissement_id, election_id, personne_id, objet, depose_par) SELECT $1,$2,$3,p.id,$5,$6 FROM ent_personne p WHERE p.etablissement_id = $2 AND p.id = $4")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(personne)
            .bind(objet.trim())
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Décision sur une réclamation (R-IVD7) : acceptée, elle inscrit la personne si elle est absente. Elle ne **retire**
    /// une personne inscrite que si `retirer` est demandé : un électeur qui signale une erreur ne perd pas son vote.
    #[allow(clippy::too_many_arguments)]
    pub async fn election_reclamation_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reclamation_id: Uuid,
        acceptee: bool,
        retirer: bool,
        motif: Option<String>,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: (Uuid, Uuid, Option<String>) = sqlx::query_as("SELECT election_id, personne_id, decision FROM ent_election_reclamation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(reclamation_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if r.2.is_some() {
            return Err(refus(RefusMetier::Conflit, "réclamation déjà tranchée"));
        }
        let e = verrouiller(&mut tx, etab, r.0).await?;
        exiger(
            &e,
            &["ouverte", "liste_figee", "candidatures_arretees"],
            "le vote est clos",
        )?;
        if acceptee && !retirer {
            inscrire(&mut tx, etab, r.0, r.1, "reclamation", None, "reclamation").await?;
        } else if acceptee {
            let (engage,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_election_emargement m JOIN ent_election_electeur el ON el.etablissement_id = m.etablissement_id AND el.id = m.electeur_id
                                 WHERE m.etablissement_id = $1 AND m.election_id = $2 AND el.personne_id = $3)
                     OR EXISTS (SELECT 1 FROM ent_election_candidat c JOIN ent_election_liste l ON l.etablissement_id = c.etablissement_id AND l.id = c.liste_id
                                 WHERE c.etablissement_id = $1 AND c.election_id = $2 AND c.personne_id = $3 AND l.etat IN ('deposee', 'recevable'))",
            )
            .bind(etab)
            .bind(r.0)
            .bind(r.1)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if engage {
                return Err(refus(RefusMetier::Conflit, "cette personne est candidate ou a déjà voté : elle ne se retire plus de la liste"));
            }
            let n = sqlx::query("UPDATE ent_election_electeur SET retire_le = now() WHERE etablissement_id = $1 AND election_id = $2 AND personne_id = $3 AND retire_le IS NULL")
                .bind(etab)
                .bind(r.0)
                .bind(r.1)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            if n.rows_affected() == 0 {
                return Err(refus(
                    RefusMetier::Conflit,
                    "cette personne n'est pas sur la liste électorale",
                ));
            }
        }
        sqlx::query("UPDATE ent_election_reclamation SET decision = $3, motif = $4, decide_par = $5, decide_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(reclamation_id)
            .bind(if acceptee { "acceptee" } else { "rejetee" })
            .bind(motif)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn election_liste_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: DeposerListe,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if !texte_ligne(&cmd.libelle, 1, 120) {
            return Err(refus(
                RefusMetier::Invalide,
                "nom de la liste : 1 à 120 caractères, sur une ligne",
            ));
        }
        if cmd
            .profession_foi
            .as_ref()
            .is_some_and(|p| p.chars().count() > 6000)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "profession de foi : 6 000 caractères au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["liste_figee"],
            "les candidatures se déposent après le figement de la liste et avant leur arrêt",
        )?;
        if domain_eleve::horloge::jour_paris() > e.candidatures_le {
            return Err(refus(
                RefusMetier::Conflit,
                "la date limite des candidatures est passée",
            ));
        }
        let (min, max) = if e.mode_code == PROPORTIONNELLE {
            (2, 2 * e.sieges as usize)
        } else {
            (1, 2)
        };
        if !(min..=max).contains(&cmd.candidats.len()) {
            return Err(refus(
                RefusMetier::Invalide,
                if e.mode_code == PROPORTIONNELLE {
                    "une liste compte au moins 2 noms et au plus le double des sièges"
                } else {
                    "une candidature compte un titulaire et, au plus, un suppléant"
                },
            ));
        }
        let mut distincts = cmd.candidats.clone();
        distincts.sort();
        distincts.dedup();
        if distincts.len() != cmd.candidats.len() {
            return Err(refus(RefusMetier::Invalide, "un même nom figure deux fois"));
        }
        for p in &cmd.candidats {
            let (ok,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2 AND personne_id = $3 AND retire_le IS NULL)")
                .bind(etab)
                .bind(id)
                .bind(p)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !ok {
                return Err(refus(
                    RefusMetier::Invalide,
                    "chaque candidat doit figurer sur la liste électorale",
                ));
            }
            if ailleurs(&mut tx, etab, id, None, *p).await? {
                return Err(refus(
                    RefusMetier::Conflit,
                    "un candidat figure déjà sur une autre liste",
                ));
            }
        }
        let (numero,): (i16,) = sqlx::query_as("SELECT (COALESCE(max(numero), 0) + 1)::int2 FROM ent_election_liste WHERE etablissement_id = $1 AND election_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let liste = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_election_liste (id, etablissement_id, election_id, numero, libelle, profession_foi, depose_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(liste)
            .bind(etab)
            .bind(id)
            .bind(numero)
            .bind(cmd.libelle.trim())
            .bind(cmd.profession_foi.as_deref().map(str::trim).filter(|p| !p.is_empty()))
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (i, p) in cmd.candidats.iter().enumerate() {
            sqlx::query("INSERT INTO ent_election_candidat (id, etablissement_id, liste_id, election_id, personne_id, rang) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(liste)
                .bind(id)
                .bind(p)
                .bind(i as i16 + 1)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// `etat` : `recevable`, `irrecevable` (motif obligatoire) ou `retiree`.
    pub async fn election_liste_statuer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        liste_id: Uuid,
        etat: &str,
        motif: Option<String>,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if !["recevable", "irrecevable", "retiree"].contains(&etat) {
            return Err(refus(RefusMetier::Invalide, "décision inconnue"));
        }
        if etat == "irrecevable" && motif.as_ref().is_none_or(|m| m.trim().is_empty()) {
            return Err(refus(
                RefusMetier::Invalide,
                "une candidature refusée est motivée",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (election,): (Uuid,) = sqlx::query_as(
            "SELECT election_id FROM ent_election_liste WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(liste_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let e = verrouiller(&mut tx, etab, election).await?;
        exiger(&e, &["liste_figee"], "les candidatures sont arrêtées")?;
        if etat == "recevable" {
            let candidats: Vec<(Uuid,)> = sqlx::query_as("SELECT personne_id FROM ent_election_candidat WHERE etablissement_id = $1 AND liste_id = $2")
                .bind(etab)
                .bind(liste_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            for (p,) in candidats {
                if ailleurs(&mut tx, etab, election, Some(liste_id), p).await? {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "un candidat figure déjà sur une autre liste",
                    ));
                }
            }
        }
        sqlx::query("UPDATE ent_election_liste SET etat = $3, motif = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(liste_id)
            .bind(etat)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Arrête les candidatures (les listes non examinées deviennent recevables), clôt le vote, ou annule l'élection.
    pub async fn election_etape_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        etape: &str,
    ) -> Result<ElectionVue, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        let nouvel = match etape {
            "arreter_candidatures" => {
                exiger(
                    &e,
                    &["liste_figee"],
                    "les candidatures ne s'arrêtent qu'après le figement de la liste",
                )?;
                if domain_eleve::horloge::jour_paris() < e.candidatures_le {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "les candidatures restent ouvertes jusqu'à la date annoncée",
                    ));
                }
                sqlx::query("UPDATE ent_election_liste SET etat = 'recevable' WHERE etablissement_id = $1 AND election_id = $2 AND etat = 'deposee'")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                "candidatures_arretees"
            }
            "clore" => {
                exiger(
                    &e,
                    &["candidatures_arretees"],
                    "le vote se clôt après l'arrêt des candidatures",
                )?;
                if domain_eleve::horloge::jour_paris() < e.date_scrutin {
                    return Err(refus(
                        RefusMetier::Conflit,
                        "le vote ne se clôt pas avant le jour du scrutin",
                    ));
                }
                "close"
            }
            "annuler" => {
                exiger(
                    &e,
                    &[
                        "ouverte",
                        "liste_figee",
                        "candidatures_arretees",
                        "close",
                        "saisie",
                        "ecart",
                        "departage_requis",
                        "calculee",
                    ],
                    "une élection proclamée s'annule par un recours",
                )?;
                "annulee"
            }
            _ => return Err(refus(RefusMetier::Invalide, "étape inconnue")),
        };
        sqlx::query("UPDATE ent_election SET etat = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(nouvel)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// R-IVD6 : une personne n'émarge qu'une fois.
    pub async fn election_emarger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        electeur_id: Uuid,
        modalite: &str,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsBureau)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["candidatures_arretees", "close"],
            "l'émargement se fait pendant le vote",
        )?;
        if !((modalite == "urne" && e.urne) || (modalite == "correspondance" && e.correspondance)) {
            return Err(refus(
                RefusMetier::Invalide,
                "modalité non ouverte pour ce scrutin",
            ));
        }
        let (ok,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2 AND id = $3 AND retire_le IS NULL)")
            .bind(etab)
            .bind(id)
            .bind(electeur_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        sqlx::query("INSERT INTO ent_election_emargement (id, etablissement_id, election_id, electeur_id, modalite, saisi_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(electeur_id)
            .bind(modalite)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|err| match &err {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => refus(RefusMetier::Conflit, "cet électeur a déjà émargé"),
                _ => db(err),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// R-IVD10 : saisie n° 1 et saisie n° 2 par deux personnes différentes. Un écart bloque le calcul.
    pub async fn election_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        no: i16,
        cmd: SaisirElection,
    ) -> Result<ElectionVue, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsBureau)
            .await?;
        if ![1, 2].contains(&no) {
            return Err(refus(RefusMetier::Invalide, "saisie n° 1 ou n° 2"));
        }
        if cmd.votants > cmd.inscrits
            || u64::from(cmd.blancs) + u64::from(cmd.nuls) > u64::from(cmd.votants)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "chiffres incohérents (votants, blancs, nuls)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["close", "saisie", "ecart"],
            "les résultats se saisissent après la clôture du vote",
        )?;
        let (inscrits,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if i64::from(cmd.inscrits) != inscrits {
            return Err(refus(
                RefusMetier::Invalide,
                "le nombre d'inscrits ne correspond pas à la liste électorale",
            ));
        }
        let listes: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_election_liste WHERE etablissement_id = $1 AND election_id = $2 AND etat = 'recevable'")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let saisies: HashMap<Uuid, u32> = cmd.voix.iter().map(|v| (v.liste_id, v.voix)).collect();
        if saisies.len() != cmd.voix.len()
            || saisies.len() != listes.len()
            || listes.iter().any(|(l,)| !saisies.contains_key(l))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "les voix de chaque liste recevable, une fois chacune",
            ));
        }
        let exprimes = cmd.votants - cmd.blancs - cmd.nuls;
        let total: u64 = saisies.values().map(|v| u64::from(*v)).sum();
        let plafond = if e.mode_code == PROPORTIONNELLE {
            u64::from(exprimes)
        } else {
            u64::from(exprimes) * u64::from(e.sieges)
        };
        if total > plafond || (e.mode_code == PROPORTIONNELLE && total != u64::from(exprimes)) {
            return Err(refus(
                RefusMetier::Invalide,
                "le total des voix ne correspond pas aux suffrages exprimés",
            ));
        }
        let autre: Option<(Uuid,)> = sqlx::query_as("SELECT saisi_par FROM ent_election_saisie WHERE etablissement_id = $1 AND election_id = $2 AND saisie_no = $3")
            .bind(etab)
            .bind(id)
            .bind(3 - no)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if autre.is_some_and(|(p,)| p == acteur) {
            return Err(refus(
                RefusMetier::Conflit,
                "les deux saisies sont faites par deux personnes différentes",
            ));
        }
        sqlx::query("DELETE FROM ent_election_saisie WHERE etablissement_id = $1 AND election_id = $2 AND saisie_no = $3")
            .bind(etab)
            .bind(id)
            .bind(no)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let saisie = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_election_saisie (id, etablissement_id, election_id, saisie_no, saisi_par, inscrits, votants, blancs, nuls) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)")
            .bind(saisie)
            .bind(etab)
            .bind(id)
            .bind(no)
            .bind(acteur)
            .bind(cmd.inscrits as i32)
            .bind(cmd.votants as i32)
            .bind(cmd.blancs as i32)
            .bind(cmd.nuls as i32)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (liste, voix) in &saisies {
            sqlx::query("INSERT INTO ent_election_voix (etablissement_id, saisie_id, liste_id, voix) VALUES ($1,$2,$3,$4)")
                .bind(etab)
                .bind(saisie)
                .bind(liste)
                .bind(*voix as i32)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let etat = match concordance(&mut tx, etab, id).await? {
            Some(false) => "ecart",
            _ => "saisie",
        };
        sqlx::query("UPDATE ent_election SET etat = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(etat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn election_calculer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ElectionDetail, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsBureau)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["saisie", "departage_requis"],
            "il faut deux saisies concordantes",
        )?;
        if concordance(&mut tx, etab, id).await? != Some(true) {
            return Err(refus(
                RefusMetier::Conflit,
                "il faut deux saisies concordantes",
            ));
        }
        attribuer(&mut tx, etab, &e).await?;
        tx.commit().await.map_err(db)?;
        self.election_detail_for_actor(etab, acteur, role, id).await
    }

    pub async fn election_departager_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        cmd: Departager,
    ) -> Result<ElectionDetail, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsBureau)
            .await?;
        if cmd.motif.trim().is_empty() || cmd.motif.chars().count() > 300 {
            return Err(refus(
                RefusMetier::Invalide,
                "le départage est motivé (300 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(&e, &["departage_requis"], "aucune égalité à départager")?;
        let attendu = a_departager(&mut tx, etab, &e).await?;
        let mut a: Vec<Uuid> = cmd.ordre.clone();
        a.sort();
        let mut b = attendu.clone();
        b.sort();
        if a != b {
            return Err(refus(
                RefusMetier::Invalide,
                "classer exactement les listes à égalité",
            ));
        }
        let (deja,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_election_departage WHERE etablissement_id = $1 AND election_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        for (i, l) in cmd.ordre.iter().enumerate() {
            sqlx::query("INSERT INTO ent_election_departage (id, etablissement_id, election_id, liste_id, ordre, motif, decide_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(l)
                .bind((deja as usize + i + 1) as i16)
                .bind(cmd.motif.trim())
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        attribuer(&mut tx, etab, &e).await?;
        tx.commit().await.map_err(db)?;
        self.election_detail_for_actor(etab, acteur, role, id).await
    }

    /// Proclame : sièges et mandats créés dans l'instance, délai de recours ouvert (5 jours ouvrés, R421-30).
    pub async fn election_proclamer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ElectionDetail, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(&e, &["calculee"], "seule une élection calculée se proclame")?;
        instance_ouverte(&mut tx, etab, e.instance_id).await?;
        creer_mandats(&mut tx, etab, acteur, &e).await?;
        let jour = domain_eleve::horloge::jour_paris();
        sqlx::query("UPDATE ent_election SET etat = 'proclamee', proclamee_le = $3, recours_jusqu_au = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(jour)
            .bind(calcul::apres_jours_ouvres(jour, 5))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evenement(&mut tx, etab, types::PROCLAMEE, e.instance_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        self.election_detail_for_actor(etab, acteur, role, id).await
    }

    pub async fn election_recours_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        depose_par: &str,
        objet: &str,
        depose_le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if !texte_ligne(depose_par, 1, 160)
            || objet.trim().is_empty()
            || objet.chars().count() > 500
        {
            return Err(refus(
                RefusMetier::Invalide,
                "auteur et objet du recours obligatoires",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["proclamee"],
            "un recours porte sur une élection proclamée",
        )?;
        sqlx::query("INSERT INTO ent_election_recours (id, etablissement_id, election_id, depose_par_texte, objet, depose_le, saisi_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(depose_par.trim())
            .bind(objet.trim())
            .bind(depose_le)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// `annulation` : les mandats issus de l'élection sont clos (motif `annulation`), l'élection est annulée.
    pub async fn election_recours_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        recours_id: Uuid,
        annulation: bool,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (election, decision): (Uuid, Option<String>) = sqlx::query_as("SELECT election_id, decision FROM ent_election_recours WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(recours_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if decision.is_some() {
            return Err(refus(RefusMetier::Conflit, "recours déjà tranché"));
        }
        let e = verrouiller(&mut tx, etab, election).await?;
        let jour = domain_eleve::horloge::jour_paris();
        sqlx::query("UPDATE ent_election_recours SET decision = $3, decide_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(recours_id)
            .bind(if annulation { "annulation" } else { "rejete" })
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if annulation && e.etat != "annulee" {
            sqlx::query(
                "UPDATE ent_mandat SET clos_le = GREATEST(du, $3), motif_cloture = 'annulation', clos_par = $4
                  WHERE etablissement_id = $1 AND election_id = $2 AND clos_le IS NULL",
            )
            .bind(etab)
            .bind(election)
            .bind(jour)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_election SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(election)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        evenement(&mut tx, etab, types::RECOURS_DECIDE, e.instance_id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn elections_liste_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        instance_id: Option<Uuid>,
    ) -> Result<Vec<ElectionVue>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ElectionsBureau)
            .await?
        {
            self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_election WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR instance_id = $2) ORDER BY date_scrutin DESC, libelle")
            .bind(etab)
            .bind(instance_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(vue(&mut tx, etab, id).await?);
        }
        Ok(out)
    }

    pub async fn election_detail_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ElectionDetail, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ElectionsBureau)
            .await?
        {
            self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let election = vue(&mut tx, etab, id).await?;
        let e = verrouiller(&mut tx, etab, id).await?;
        let (inscrits, emarges, anomalies): (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE retire_le IS NULL),
                    (SELECT count(*) FROM ent_election_emargement m WHERE m.etablissement_id = $1 AND m.election_id = $2),
                    count(*) FILTER (WHERE retire_le IS NULL AND anomalie IS NOT NULL)
               FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let listes = listes(&mut tx, etab, id).await?;
        let saisies: Vec<(i16,)> = sqlx::query_as("SELECT saisie_no FROM ent_election_saisie WHERE etablissement_id = $1 AND election_id = $2 ORDER BY saisie_no")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let a_dep = if election.etat == "departage_requis" {
            a_departager(&mut tx, etab, &e).await?
        } else {
            Vec::new()
        };
        let reclamations = sqlx::query(
            "SELECT r.id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom, r.objet, r.decision, r.motif FROM ent_election_reclamation r
               JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.id = r.personne_id
              WHERE r.etablissement_id = $1 AND r.election_id = $2 ORDER BY r.depose_le",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| ReclamationVue { id: r.get("id"), personne_nom: r.get("nom"), objet: r.get("objet"), decision: r.get("decision"), motif: r.get("motif") })
        .collect();
        let recours = sqlx::query("SELECT id, depose_par_texte, objet, depose_le, decision FROM ent_election_recours WHERE etablissement_id = $1 AND election_id = $2 ORDER BY depose_le")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .map(|r| RecoursVue { id: r.get("id"), depose_par: r.get("depose_par_texte"), objet: r.get("objet"), depose_le: r.get("depose_le"), decision: r.get("decision") })
            .collect();
        Ok(ElectionDetail {
            election,
            inscrits: inscrits as u32,
            emarges: emarges as u32,
            anomalies: anomalies as u32,
            listes,
            saisies: saisies.into_iter().map(|(n,)| n).collect(),
            depouillement: depouillement(&mut tx, etab, id).await?,
            elus: elus(&mut tx, etab, id).await?,
            journal: journal_election(&mut tx, etab, id).await?,
            reclamations,
            recours,
            a_departager: a_dep,
        })
    }

    /// Procès-verbal en texte, à relire, imprimer et faire signer par le bureau.
    pub async fn election_pv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ProcesVerbal, EntDbError> {
        let d = self
            .election_detail_for_actor(etab, acteur, role, id)
            .await?;
        Ok(ProcesVerbal {
            texte: rediger_pv(&d),
        })
    }

    /// Les élections où le compte est électeur : listes, professions de foi, élus. Jamais la liste électorale.
    pub async fn mes_elections_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Vec<MonElection>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT e.id FROM ent_election e
              WHERE e.etablissement_id = $1 AND e.etat NOT IN ('ouverte', 'annulee')
                AND EXISTS (SELECT 1 FROM ent_election_electeur el JOIN ent_personne p ON p.etablissement_id = el.etablissement_id AND p.id = el.personne_id
                             WHERE el.etablissement_id = $1 AND el.election_id = e.id AND el.retire_le IS NULL
                               AND (p.user_id = $2 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)))
              ORDER BY e.date_scrutin DESC",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            let mut election = vue(&mut tx, etab, id).await?;
            let proclamee = election.etat == "proclamee";
            let mut l = listes(&mut tx, etab, id).await?;
            let (accord_attendu,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_election_candidat c
                   JOIN ent_election_liste li ON li.etablissement_id = c.etablissement_id AND li.id = c.liste_id
                   JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
                   JOIN ent_election e ON e.etablissement_id = c.etablissement_id AND e.id = c.election_id
                  WHERE c.etablissement_id = $1 AND c.election_id = $2 AND c.accord_le IS NULL AND li.etat IN ('deposee', 'recevable')
                    AND e.etat IN ('liste_figee', 'candidatures_arretees')
                    AND (p.user_id = $3 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $3)))",
            )
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            l.retain(|x| x.etat == "recevable");
            l.iter_mut()
                .flat_map(|x| x.candidats.iter_mut())
                .for_each(|c| c.accord_le = None);
            let dep = if proclamee {
                depouillement(&mut tx, etab, id).await?
            } else {
                None
            };
            let detail = dep.as_ref().is_some_and(|d| d.votants >= 10);
            if !detail {
                for x in &mut l {
                    x.voix = None;
                }
                // L'explication détaille les voix de chaque liste (R-IVD13).
                election.explication = None;
            }
            election.empreinte = None;
            // Les étapes du dépouillement (écart entre saisies, égalité, calcul) restent au bureau jusqu'à la proclamation.
            if ["saisie", "ecart", "departage_requis", "calculee"].contains(&election.etat.as_str())
            {
                election.etat = "close".into();
            }
            let ma: Option<(Option<String>,)> = sqlx::query_as(
                "SELECT r.decision FROM ent_election_reclamation r WHERE r.etablissement_id = $1 AND r.election_id = $2 AND r.depose_par = $3 ORDER BY r.depose_le DESC LIMIT 1",
            )
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            out.push(MonElection {
                listes: l,
                elus: if proclamee {
                    elus(&mut tx, etab, id).await?
                } else {
                    Vec::new()
                },
                depouillement: if detail { dep } else { None },
                ma_reclamation: ma.map(|(d,)| d.unwrap_or_else(|| "en attente".into())),
                accord_attendu,
                election,
            });
        }
        Ok(out)
    }
}

// ───────────────────────────── Interne ─────────────────────────────

pub(crate) struct Election {
    id: Uuid,
    instance_id: Uuid,
    categorie: String,
    mode_code: String,
    sieges: u32,
    suppleants: bool,
    college: Option<String>,
    source: Option<Uuid>,
    source_college: Option<String>,
    reference: NaiveDate,
    candidatures_le: NaiveDate,
    pub(crate) date_scrutin: NaiveDate,
    urne: bool,
    correspondance: bool,
    etat: String,
}

pub(crate) async fn verrouiller(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Election, EntDbError> {
    let r = sqlx::query(
        "SELECT id, instance_id, categorie, mode_code, sieges_titulaires, suppleants, college_code, source_instance_id, source_college_code,
                date_reference, candidatures_le, date_scrutin, urne, correspondance, etat
           FROM ent_election WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(Election {
        id: r.get("id"),
        instance_id: r.get("instance_id"),
        categorie: r.get("categorie"),
        mode_code: r.get("mode_code"),
        sieges: r.get::<i16, _>("sieges_titulaires") as u32,
        suppleants: r.get("suppleants"),
        college: r.get("college_code"),
        source: r.get("source_instance_id"),
        source_college: r.get("source_college_code"),
        reference: r.get("date_reference"),
        candidatures_le: r.get("candidatures_le"),
        date_scrutin: r.get("date_scrutin"),
        urne: r.get("urne"),
        correspondance: r.get("correspondance"),
        etat: r.get("etat"),
    })
}

pub(crate) fn exiger(
    e: &Election,
    etats: &[&str],
    message: &'static str,
) -> Result<(), EntDbError> {
    if etats.contains(&e.etat.as_str()) {
        Ok(())
    } else {
        Err(refus(RefusMetier::Conflit, message))
    }
}

async fn vue(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<ElectionVue, EntDbError> {
    let r = sqlx::query(
        "SELECT e.*, i.libelle AS instance_libelle FROM ent_election e
           JOIN ent_instance i ON i.etablissement_id = e.etablissement_id AND i.id = e.instance_id
          WHERE e.etablissement_id = $1 AND e.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(ElectionVue {
        id: r.get("id"),
        instance_id: r.get("instance_id"),
        instance_libelle: r.get("instance_libelle"),
        categorie: r.get("categorie"),
        libelle: r.get("libelle"),
        college_code: r.get("college_code"),
        mode_code: r.get("mode_code"),
        sieges_titulaires: r.get("sieges_titulaires"),
        suppleants: r.get("suppleants"),
        date_reference: r.get("date_reference"),
        date_scrutin: r.get("date_scrutin"),
        liste_le: r.get("liste_le"),
        candidatures_le: r.get("candidatures_le"),
        urne: r.get("urne"),
        correspondance: r.get("correspondance"),
        electronique: r.get("electronique"),
        etat: r.get("etat"),
        empreinte: r.get("empreinte"),
        explication: r.get("explication"),
        proclamee_le: r.get("proclamee_le"),
        recours_jusqu_au: r.get("recours_jusqu_au"),
    })
}

/// Collège des sièges à pourvoir : celui qui est demandé (il doit exister pour ce type d'instance), sinon celui qui
/// correspond aux électeurs. Un collège inconnu créerait des sièges hors de la composition de l'instance.
async fn college_de(
    conn: &mut PgConnection,
    etab: Uuid,
    instance: Uuid,
    categorie: &str,
    demande: Option<&str>,
) -> Result<Option<String>, EntDbError> {
    let connus: Vec<String> = sqlx::query_scalar(
        "SELECT c.code FROM ent_instance i JOIN ref_instance_college c ON c.type_id = i.type_id WHERE i.etablissement_id = $1 AND i.id = $2 ORDER BY c.ordre",
    )
    .bind(etab)
    .bind(instance)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    if let Some(d) = demande.map(str::trim).filter(|d| !d.is_empty()) {
        if !connus.is_empty() && !connus.iter().any(|c| c == d) {
            return Err(refus(
                RefusMetier::Invalide,
                "collège inconnu pour ce type d'instance",
            ));
        }
        return Ok(Some(d.to_string()));
    }
    let voulus: &[&str] = match categorie {
        "parents" => &["parents"],
        "personnels_enseignement" => &["personnels_enseignement", "personnels"],
        "personnels_atss" => &["personnels_atss", "personnels"],
        "eleves_classes" => &["eleves"],
        _ => &[],
    };
    Ok(voulus
        .iter()
        .find(|v| connus.iter().any(|c| c == *v))
        .map(|v| (*v).to_string()))
}

async fn ma_personne(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    let r: Option<(Uuid,)> = sqlx::query_as(
        "SELECT p.id FROM ent_personne p WHERE p.etablissement_id = $1 AND (p.user_id = $2
             OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2))
          ORDER BY p.user_id = $2 DESC NULLS LAST LIMIT 1",
    )
    .bind(etab)
    .bind(acteur)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.map(|(i,)| i))
}

/// La personne figure-t-elle sur une autre liste déposée ou recevable ? (L'élection est verrouillée par l'appelant.)
async fn ailleurs(
    conn: &mut PgConnection,
    etab: Uuid,
    election: Uuid,
    sauf: Option<Uuid>,
    personne: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_election_candidat c JOIN ent_election_liste l ON l.etablissement_id = c.etablissement_id AND l.id = c.liste_id
                         WHERE c.etablissement_id = $1 AND c.election_id = $2 AND c.personne_id = $3 AND l.etat IN ('deposee', 'recevable')
                           AND ($4::uuid IS NULL OR l.id <> $4))",
    )
    .bind(etab)
    .bind(election)
    .bind(personne)
    .bind(sauf)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn inscrire(
    conn: &mut PgConnection,
    etab: Uuid,
    election: Uuid,
    personne: Uuid,
    raison: &str,
    anomalie: Option<&str>,
    par: &str,
) -> Result<(), EntDbError> {
    let n = sqlx::query(
        "INSERT INTO ent_election_electeur (id, etablissement_id, election_id, personne_id, raison_code, anomalie, inscrit_par)
         SELECT $1, $2, $3, p.id, $5, $6, $7 FROM ent_personne p WHERE p.etablissement_id = $2 AND p.id = $4
         ON CONFLICT (etablissement_id, election_id, personne_id)
         DO UPDATE SET retire_le = NULL, raison_code = EXCLUDED.raison_code, inscrit_par = EXCLUDED.inscrit_par
          WHERE ent_election_electeur.retire_le IS NOT NULL AND EXCLUDED.inscrit_par <> 'calcul'",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(election)
    .bind(personne)
    .bind(raison)
    .bind(anomalie)
    .bind(par)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    if n.rows_affected() == 0 {
        let (existe,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2 AND personne_id = $3)")
            .bind(etab)
            .bind(election)
            .bind(personne)
            .fetch_one(conn)
            .await
            .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
    }
    Ok(())
}

async fn calculer_corps(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &Election,
) -> Result<(), EntDbError> {
    let annee: (Uuid,) =
        sqlx::query_as("SELECT annee_id FROM ent_instance WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(e.instance_id)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    // (personne, raison, anomalie)
    let mut corps: BTreeMap<Uuid, (&'static str, Option<String>)> = BTreeMap::new();
    match e.categorie.as_str() {
        "parents" => {
            let rows = sqlx::query(
                "SELECT DISTINCT p.id, (p.adresse IS NULL OR btrim(p.adresse) = '') AS sans_adresse
                   FROM ent_eleve_lien_actif l
                   JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id AND p.eleve_id IS NULL
                        AND p.fusionnee_dans IS NULL
                   JOIN ent_affectation a ON a.etablissement_id = l.etablissement_id AND a.eleve_id = l.eleve_id AND a.classe_id IS NOT NULL
                        AND a.annee_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                  WHERE l.etablissement_id = $1 AND l.autorite_parentale",
            )
            .bind(etab)
            .bind(annee.0)
            .bind(e.reference)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            for r in rows {
                let sans: bool = r.get("sans_adresse");
                corps.insert(
                    r.get("id"),
                    (
                        "autorite_parentale",
                        sans.then(|| "adresse postale absente".to_string()),
                    ),
                );
            }
        }
        "personnels_enseignement" | "personnels_atss" => {
            let familles: Vec<String> = if e.categorie == "personnels_atss" {
                FAMILLES_ATSS.as_slice()
            } else {
                FAMILLES_ENSEIGNEMENT.as_slice()
            }
            .iter()
            .map(|s| (*s).to_string())
            .collect();
            let rows = sqlx::query(
                "SELECT DISTINCT ag.personne_id,
                        bool_or(g.nature NOT IN ('titulaire', 'stagiaire', 'maitre_contractuel', 'maitre_agree')) AS non_titulaire,
                        bool_or(f.code IN ('chef_etablissement', 'adjoint', 'gestionnaire', 'cpe')) AS de_droit
                   FROM ent_agent ag
                   JOIN ent_agent_engagement g ON g.etablissement_id = ag.etablissement_id AND g.agent_id = ag.id AND g.annule_le IS NULL
                        AND g.du <= $3 AND (g.au IS NULL OR g.au >= $3)
                        AND g.nature NOT IN ('intervenant', 'benevole', 'stagiaire_ecole', 'service_civique')
                   JOIN ent_agent_fonction af ON af.etablissement_id = ag.etablissement_id AND af.agent_id = ag.id AND af.annule_le IS NULL
                        AND af.du <= $3 AND (af.au IS NULL OR af.au >= $3)
                   JOIN ent_fonction f ON f.id = af.fonction_id AND f.famille = ANY($2)
                  WHERE ag.etablissement_id = $1
                  GROUP BY ag.personne_id",
            )
            .bind(etab)
            .bind(&familles)
            .bind(e.reference)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            for r in rows {
                let anomalie = if r.get::<bool, _>("de_droit") {
                    Some("membre de droit possible : à vérifier".to_string())
                } else if r.get::<bool, _>("non_titulaire") {
                    Some("non titulaire : vérifier les 150 heures annuelles".to_string())
                } else {
                    None
                };
                corps.insert(r.get("personne_id"), ("personnel", anomalie));
            }
        }
        "eleves_classes" => {
            let eleves: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT DISTINCT a.eleve_id FROM ent_affectation a
                  WHERE a.etablissement_id = $1 AND a.annee_id = $2 AND a.classe_id IS NOT NULL AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                    AND (NOT EXISTS (SELECT 1 FROM ent_election_classe c WHERE c.etablissement_id = $1 AND c.election_id = $4)
                         OR EXISTS (SELECT 1 FROM ent_election_classe c WHERE c.etablissement_id = $1 AND c.election_id = $4 AND c.classe_id = a.classe_id))",
            )
            .bind(etab)
            .bind(annee.0)
            .bind(e.reference)
            .bind(e.id)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            for (eleve,) in eleves {
                sqlx::query(
                    "INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id, source)
                     SELECT $1, e.etablissement_id, e.nom, e.prenom, e.id, 'saisie' FROM ent_eleve e
                      WHERE e.etablissement_id = $2 AND e.id = $3
                        AND NOT EXISTS (SELECT 1 FROM ent_personne p WHERE p.etablissement_id = $2 AND p.eleve_id = $3)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(eleve)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
                let p: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2",
                )
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
                if let Some((p,)) = p {
                    corps.insert(p, ("eleve", None));
                }
            }
        }
        "membres_instance" => {
            let rows: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT DISTINCT m.personne_id FROM ent_mandat m
                   JOIN ent_instance_siege s ON s.etablissement_id = m.etablissement_id AND s.id = m.siege_id
                  WHERE m.etablissement_id = $1 AND m.instance_id = $2 AND m.du <= $3 AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > $3
                    AND ($4::text IS NULL OR s.college_code = $4)",
            )
            .bind(etab)
            .bind(e.source)
            .bind(e.reference.max(domain_eleve::horloge::jour_paris()))
            .bind(e.source_college.as_deref())
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            for (p,) in rows {
                corps.insert(p, ("mandat", None));
            }
        }
        _ => {
            return Err(refus(
                RefusMetier::Invalide,
                "corps électoral libre : ajouter les électeurs à la main",
            ))
        }
    }
    for (personne, (raison, anomalie)) in &corps {
        inscrire(
            conn,
            etab,
            e.id,
            *personne,
            raison,
            anomalie.as_deref(),
            "calcul",
        )
        .await?;
    }
    Ok(())
}

async fn electeurs(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<ElecteurVue>, EntDbError> {
    Ok(sqlx::query(
        "SELECT el.id, el.personne_id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom, el.raison_code, el.anomalie, el.inscrit_par,
                el.retire_le IS NOT NULL AS retire,
                EXISTS (SELECT 1 FROM ent_election_emargement m WHERE m.etablissement_id = el.etablissement_id AND m.election_id = el.election_id AND m.electeur_id = el.id) AS emarge
           FROM ent_election_electeur el JOIN ent_personne p ON p.etablissement_id = el.etablissement_id AND p.id = el.personne_id
          WHERE el.etablissement_id = $1 AND el.election_id = $2 ORDER BY lower(p.nom), lower(COALESCE(p.prenom, ''))",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|r| ElecteurVue {
        id: r.get("id"),
        personne_id: r.get("personne_id"),
        nom: r.get("nom"),
        raison_code: r.get("raison_code"),
        anomalie: r.get("anomalie"),
        inscrit_par: r.get("inscrit_par"),
        retire: r.get("retire"),
        emarge: r.get("emarge"),
    })
    .collect())
}

async fn listes(
    conn: &mut PgConnection,
    etab: Uuid,
    election: Uuid,
) -> Result<Vec<ListeElectionVue>, EntDbError> {
    let concorde = concordance(&mut *conn, etab, election).await? == Some(true);
    let rows = sqlx::query(
        "SELECT l.id, l.numero, l.libelle, l.profession_foi, l.etat, l.motif,
                (SELECT v.voix FROM ent_election_voix v JOIN ent_election_saisie s ON s.etablissement_id = v.etablissement_id AND s.id = v.saisie_id
                  WHERE v.etablissement_id = l.etablissement_id AND v.liste_id = l.id AND s.saisie_no = 1) AS voix
           FROM ent_election_liste l WHERE l.etablissement_id = $1 AND l.election_id = $2 ORDER BY l.numero",
    )
    .bind(etab)
    .bind(election)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let candidats = sqlx::query(
        "SELECT c.liste_id, c.personne_id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom, c.rang, c.accord_le FROM ent_election_candidat c
           JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
          WHERE c.etablissement_id = $1 AND c.election_id = $2 ORDER BY c.rang",
    )
    .bind(etab)
    .bind(election)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let id: Uuid = r.get("id");
            ListeElectionVue {
                id,
                numero: r.get("numero"),
                libelle: r.get("libelle"),
                profession_foi: r.get("profession_foi"),
                etat: r.get("etat"),
                motif: r.get("motif"),
                candidats: candidats
                    .iter()
                    .filter(|c| c.get::<Uuid, _>("liste_id") == id)
                    .map(|c| CandidatElection {
                        personne_id: c.get("personne_id"),
                        nom: c.get("nom"),
                        rang: c.get("rang"),
                        accord_le: c.get("accord_le"),
                    })
                    .collect(),
                voix: if concorde { r.get("voix") } else { None },
            }
        })
        .collect())
}

/// `None` : il manque une saisie ; `Some(false)` : écart.
async fn concordance(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Option<bool>, EntDbError> {
    let rows: Vec<(i32, i32, i32, i32, String)> = sqlx::query_as(
        "SELECT s.inscrits, s.votants, s.blancs, s.nuls,
                COALESCE((SELECT string_agg(v.liste_id::text || ':' || v.voix::text, ',' ORDER BY v.liste_id) FROM ent_election_voix v
                           WHERE v.etablissement_id = s.etablissement_id AND v.saisie_id = s.id), '')
           FROM ent_election_saisie s WHERE s.etablissement_id = $1 AND s.election_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(if rows.len() < 2 {
        None
    } else {
        Some(rows[0] == rows[1])
    })
}

async fn depouillement(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Option<Depouillement>, EntDbError> {
    if concordance(&mut *conn, etab, id).await? != Some(true) {
        return Ok(None);
    }
    let r: (i32, i32, i32, i32) = sqlx::query_as("SELECT inscrits, votants, blancs, nuls FROM ent_election_saisie WHERE etablissement_id = $1 AND election_id = $2 AND saisie_no = 1")
        .bind(etab)
        .bind(id)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(Some(Depouillement {
        inscrits: r.0,
        votants: r.1,
        blancs: r.2,
        nuls: r.3,
        exprimes: r.1 - r.2 - r.3,
    }))
}

async fn entree_calcul(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<calcul::ListeVoix>, EntDbError> {
    let rows = sqlx::query(
        "SELECT l.id, v.voix,
                (SELECT count(*) FROM ent_election_candidat c WHERE c.etablissement_id = l.etablissement_id AND c.liste_id = l.id) AS n,
                (SELECT d.ordre FROM ent_election_departage d WHERE d.etablissement_id = l.etablissement_id AND d.election_id = l.election_id AND d.liste_id = l.id) AS departage
           FROM ent_election_liste l
           JOIN ent_election_saisie s ON s.etablissement_id = l.etablissement_id AND s.election_id = l.election_id AND s.saisie_no = 1
           JOIN ent_election_voix v ON v.etablissement_id = s.etablissement_id AND v.saisie_id = s.id AND v.liste_id = l.id
          WHERE l.etablissement_id = $1 AND l.election_id = $2 AND l.etat = 'recevable' ORDER BY l.numero",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|r| calcul::ListeVoix {
            id: r.get("id"),
            voix: r.get::<i32, _>("voix") as u32,
            candidats: r.get::<i64, _>("n") as u32,
            departage: r.get::<Option<i16>, _>("departage").map(|d| d as u32),
        })
        .collect())
}

async fn a_departager(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &Election,
) -> Result<Vec<Uuid>, EntDbError> {
    let l = entree_calcul(conn, etab, e.id).await?;
    Ok(if e.mode_code == PROPORTIONNELLE {
        match calcul::proportionnelle(e.sieges, &l) {
            calcul::Resultat::Egalite(x) => x,
            calcul::Resultat::Calcule(_) => Vec::new(),
        }
    } else {
        calcul::plurinominal(e.sieges, &l).err().unwrap_or_default()
    })
}

/// Attribue les sièges (ou demande un départage) et écrit l'explication.
async fn attribuer(conn: &mut PgConnection, etab: Uuid, e: &Election) -> Result<(), EntDbError> {
    let entree = entree_calcul(conn, etab, e.id).await?;
    // (liste, rang du candidat dans la liste, qualité, rang du siège, attribution)
    let mut sieges: Vec<(Uuid, i16, &'static str, u32, &'static str)> = Vec::new();
    let mut explication = Vec::new();
    let pourvus: u32 = if e.mode_code == PROPORTIONNELLE {
        let exprimes: u32 = entree.iter().map(|l| l.voix).sum();
        let res = match calcul::proportionnelle(e.sieges, &entree) {
            calcul::Resultat::Egalite(_) => return etat_departage(conn, etab, e.id).await,
            calcul::Resultat::Calcule(r) => r,
        };
        explication.push(format!("Proportionnelle au plus fort reste : {exprimes} suffrage(s) exprimé(s) pour {} siège(s), quotient {:.2}.", e.sieges, f64::from(exprimes) / f64::from(e.sieges)));
        let mut rang_tit = 0;
        let mut rang_sup = 0;
        for (i, (l, s)) in entree.iter().zip(&res).enumerate() {
            let k = s.au_quotient + s.au_reste;
            explication.push(format!(
                "Liste {} : {} voix, {} siège(s) au quotient, {} au plus fort reste.",
                i + 1,
                l.voix,
                s.au_quotient,
                s.au_reste
            ));
            for n in 1..=k {
                rang_tit += 1;
                sieges.push((
                    l.id,
                    n as i16,
                    "titulaire",
                    rang_tit,
                    if n <= s.au_quotient {
                        "quotient"
                    } else {
                        "reste"
                    },
                ));
            }
            if e.suppleants {
                for n in (k + 1)..=(2 * k).min(l.candidats) {
                    rang_sup += 1;
                    sieges.push((l.id, n as i16, "suppleant", rang_sup, "suppleance"));
                }
            }
        }
        rang_tit
    } else {
        let elus = match calcul::plurinominal(e.sieges, &entree) {
            Err(_) => return etat_departage(conn, etab, e.id).await,
            Ok(x) => x,
        };
        explication.push(format!(
            "Scrutin plurinominal à un tour : les {} candidatures qui ont le plus de voix.",
            e.sieges
        ));
        for (i, id) in elus.iter().enumerate() {
            let l = entree.iter().find(|l| l.id == *id);
            let (voix, cands, departage) = l.map_or((0, 0, false), |l| {
                (l.voix, l.candidats, l.departage.is_some())
            });
            let rang = i as u32 + 1;
            sieges.push((
                *id,
                1,
                "titulaire",
                rang,
                if departage { "departage" } else { "majorite" },
            ));
            explication.push(format!("Siège {rang} : {voix} voix."));
            if e.suppleants && cands >= 2 {
                sieges.push((*id, 2, "suppleant", rang, "suppleance"));
            }
        }
        elus.len() as u32
    };
    if pourvus < e.sieges {
        explication.push(format!(
            "Carence : {} siège(s) restent vacants.",
            e.sieges - pourvus
        ));
    }
    sqlx::query("DELETE FROM ent_election_siege WHERE etablissement_id = $1 AND election_id = $2 AND mandat_id IS NULL")
        .bind(etab)
        .bind(e.id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    for (liste, rang_liste, qualite, rang, attribution) in sieges {
        sqlx::query(
            "INSERT INTO ent_election_siege (id, etablissement_id, election_id, liste_id, candidat_id, qualite, rang, attribution)
             SELECT $1, $2, $3, $4, c.id, $6, $7, $8 FROM ent_election_candidat c WHERE c.etablissement_id = $2 AND c.liste_id = $4 AND c.rang = $5",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(e.id)
        .bind(liste)
        .bind(rang_liste)
        .bind(qualite)
        .bind(rang as i16)
        .bind(attribution)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    sqlx::query("UPDATE ent_election SET etat = 'calculee', explication = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(e.id)
        .bind(explication.join("\n"))
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn etat_departage(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_election SET etat = 'departage_requis' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Un siège vacant du collège (créé au besoin) pour chaque élu, puis son mandat.
async fn creer_mandats(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    e: &Election,
) -> Result<(), EntDbError> {
    let jour = domain_eleve::horloge::jour_paris();
    let (au_prevu,): (NaiveDate,) = sqlx::query_as(
        "SELECT GREATEST(
                    CASE WHEN t.duree_mandat_mois >= 24 THEN ($3::date + make_interval(months => t.duree_mandat_mois))::date ELSE a.date_fin + 1 END,
                    $3::date + 1)
           FROM ent_instance i
           JOIN ent_annee_scolaire a ON a.etablissement_id = i.etablissement_id AND a.id = i.annee_id
           LEFT JOIN ref_instance_type t ON t.id = i.type_id
          WHERE i.etablissement_id = $1 AND i.id = $2",
    )
    .bind(etab)
    .bind(e.instance_id)
    .bind(jour)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let elus = sqlx::query(
        "SELECT s.id, s.qualite, s.liste_id, c.personne_id FROM ent_election_siege s
           JOIN ent_election_candidat c ON c.etablissement_id = s.etablissement_id AND c.id = s.candidat_id
          WHERE s.etablissement_id = $1 AND s.election_id = $2 AND s.mandat_id IS NULL ORDER BY s.qualite DESC, s.rang",
    )
    .bind(etab)
    .bind(e.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // Le n-ième suppléant d'une liste supplée le n-ième titulaire de **cette** liste.
    let mut titulaires: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    let mut suppleants: HashMap<Uuid, usize> = HashMap::new();
    for r in elus {
        let qualite: String = r.get("qualite");
        let liste: Uuid = r.get("liste_id");
        let titulaire = if qualite == "suppleant" {
            let n = suppleants.entry(liste).or_default();
            let t = titulaires.get(&liste).and_then(|t| t.get(*n)).copied();
            *n += 1;
            t
        } else {
            None
        };
        if qualite == "suppleant" && titulaire.is_none() {
            continue;
        }
        let siege = siege_libre(conn, etab, e, &qualite, titulaire, jour).await?;
        if qualite == "titulaire" {
            titulaires.entry(liste).or_default().push(siege);
        }
        let mandat = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_mandat (id, etablissement_id, instance_id, siege_id, personne_id, fondement, election_id, du, saisi_par, au_prevu)
             VALUES ($1, $2, $3, $4, $5, 'election', $6, $7, $8, $9)",
        )
        .bind(mandat)
        .bind(etab)
        .bind(e.instance_id)
        .bind(siege)
        .bind(r.get::<Uuid, _>("personne_id"))
        .bind(e.id)
        .bind(jour)
        .bind(acteur)
        .bind(au_prevu)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_election_siege SET mandat_id = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(r.get::<Uuid, _>("id"))
        .bind(mandat)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

async fn siege_libre(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &Election,
    qualite: &str,
    titulaire: Option<Uuid>,
    jour: NaiveDate,
) -> Result<Uuid, EntDbError> {
    let libre: Option<(Uuid,)> = sqlx::query_as(
        "SELECT s.id FROM ent_instance_siege s
          WHERE s.etablissement_id = $1 AND s.instance_id = $2 AND s.college_code IS NOT DISTINCT FROM $3 AND s.qualite = $4
            AND ($5::uuid IS NULL OR s.titulaire_siege_id = $5)
            AND NOT EXISTS (SELECT 1 FROM ent_mandat m WHERE m.etablissement_id = s.etablissement_id AND m.siege_id = s.id
                             AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > $6)
          ORDER BY s.rang LIMIT 1",
    )
    .bind(etab)
    .bind(e.instance_id)
    .bind(e.college.as_deref())
    .bind(qualite)
    .bind(titulaire)
    .bind(jour)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some((id,)) = libre {
        return Ok(id);
    }
    let (rang,): (i32,) = sqlx::query_as(
        "SELECT COALESCE(max(rang), 0)::int + 1 FROM ent_instance_siege WHERE etablissement_id = $1 AND instance_id = $2 AND college_code IS NOT DISTINCT FROM $3 AND qualite = $4",
    )
    .bind(etab)
    .bind(e.instance_id)
    .bind(e.college.as_deref())
    .bind(qualite)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let voix: (Option<String>,) = sqlx::query_as(
        "SELECT (SELECT c.voix FROM ent_instance i JOIN ref_instance_college c ON c.type_id = i.type_id AND c.code = $3
                  WHERE i.etablissement_id = $1 AND i.id = $2)",
    )
    .bind(etab)
    .bind(e.instance_id)
    .bind(e.college.as_deref())
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_instance_siege (id, etablissement_id, instance_id, college_code, rang, qualite, voix, titulaire_siege_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(id)
    .bind(etab)
    .bind(e.instance_id)
    .bind(e.college.as_deref())
    .bind(rang)
    .bind(qualite)
    .bind(voix.0.unwrap_or_else(|| "deliberative".into()))
    .bind(titulaire)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(id)
}

async fn elus(
    conn: &mut PgConnection,
    etab: Uuid,
    election: Uuid,
) -> Result<Vec<SiegeElu>, EntDbError> {
    Ok(sqlx::query(
        "SELECT s.qualite, s.rang, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS nom, l.libelle, s.attribution
           FROM ent_election_siege s
           JOIN ent_election_candidat c ON c.etablissement_id = s.etablissement_id AND c.id = s.candidat_id
           JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
           JOIN ent_election_liste l ON l.etablissement_id = s.etablissement_id AND l.id = s.liste_id
          WHERE s.etablissement_id = $1 AND s.election_id = $2 ORDER BY s.qualite DESC, s.rang",
    )
    .bind(etab)
    .bind(election)
    .fetch_all(conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|r| SiegeElu { qualite: r.get("qualite"), rang: r.get("rang"), nom: r.get("nom"), liste_libelle: r.get("libelle"), attribution: r.get("attribution") })
    .collect())
}

fn rediger_pv(d: &ElectionDetail) -> String {
    let e = &d.election;
    let jj = |j: NaiveDate| j.format("%d/%m/%Y").to_string();
    let mut t = vec![
        "PROCÈS-VERBAL".to_string(),
        format!("{} ({})", e.libelle, e.instance_libelle),
        format!(
            "Scrutin du {}. Sièges titulaires à pourvoir : {}.",
            jj(e.date_scrutin),
            e.sieges_titulaires
        ),
    ];
    match &d.depouillement {
        Some(x) => t.push(format!(
            "Inscrits : {}. Votants : {}. Blancs : {}. Nuls : {}. Suffrages exprimés : {}.",
            x.inscrits, x.votants, x.blancs, x.nuls, x.exprimes
        )),
        None => t.push("Dépouillement non encore validé.".to_string()),
    }
    t.push("Candidatures :".to_string());
    for l in d.listes.iter().filter(|l| l.etat == "recevable") {
        let noms = l
            .candidats
            .iter()
            .map(|c| c.nom.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let voix = l.voix.map_or_else(String::new, |v| format!(" : {v} voix"));
        t.push(format!("- {} {}{voix} ({noms})", l.numero, l.libelle));
    }
    if let Some(x) = &e.explication {
        t.push("Attribution des sièges :".to_string());
        t.push(x.clone());
    }
    for s in &d.elus {
        t.push(format!(
            "- {} {} : {} ({})",
            if s.qualite == "titulaire" {
                "Titulaire"
            } else {
                "Suppléant"
            },
            s.rang,
            s.nom,
            s.liste_libelle
        ));
    }
    // Au procès-verbal : les incidents, les reports et les candidats remplacés. Les envois et les dépôts restent au journal.
    for x in &d.journal {
        match x.nature.as_str() {
            "incident" => t.push(format!("Incident : {}", x.texte)),
            "report" | "remplacement" => t.push(x.texte.clone()),
            _ => {}
        }
    }
    if let Some(r) = e.recours_jusqu_au {
        t.push(format!(
            "Résultats proclamés le {}. Contestation possible jusqu'au {}.",
            e.proclamee_le.map_or_else(String::new, jj),
            jj(r)
        ));
    }
    t.push("Signatures du président et des membres du bureau :".to_string());
    t.join("\n")
}

#[cfg(test)]
mod tests {
    use super::calcul::*;
    use super::*;

    fn l(n: u128, voix: u32, candidats: u32) -> ListeVoix {
        ListeVoix {
            id: Uuid::from_u128(n),
            voix,
            candidats,
            departage: None,
        }
    }

    #[test]
    fn plus_fort_reste_reparti_au_quotient_puis_aux_restes() {
        // 100 exprimés, 5 sièges, quotient 20 : 47 → 2 (reste 7), 33 → 1 (reste 13), 20 → 1 (reste 0).
        let r = proportionnelle(5, &[l(1, 47, 10), l(2, 33, 10), l(3, 20, 10)]);
        let Resultat::Calcule(s) = r else {
            panic!("égalité inattendue")
        };
        assert_eq!(
            s.iter()
                .map(|x| x.au_quotient + x.au_reste)
                .collect::<Vec<_>>(),
            vec![2, 2, 1]
        );
    }

    #[test]
    fn egalite_de_restes_la_liste_aux_plus_de_voix_puis_departage() {
        let r = proportionnelle(2, &[l(1, 75, 4), l(2, 25, 4)]);
        let Resultat::Calcule(s) = r else {
            panic!("les voix départagent")
        };
        assert_eq!(
            (
                s[0].au_quotient + s[0].au_reste,
                s[1].au_quotient + s[1].au_reste
            ),
            (2, 0)
        );
        assert!(
            matches!(proportionnelle(1, &[l(1, 50, 2), l(2, 50, 2)]), Resultat::Egalite(x) if x.len() == 2)
        );
        let mut b = l(2, 50, 2);
        b.departage = Some(1);
        let Resultat::Calcule(s) = proportionnelle(1, &[l(1, 50, 2), b]) else {
            panic!()
        };
        assert_eq!(s[1].au_reste, 1);
    }

    #[test]
    fn une_liste_courte_cede_ses_sieges() {
        let Resultat::Calcule(s) = proportionnelle(4, &[l(1, 90, 2), l(2, 10, 4)]) else {
            panic!()
        };
        assert_eq!(
            (
                s[0].au_quotient + s[0].au_reste,
                s[1].au_quotient + s[1].au_reste
            ),
            (2, 2)
        );
    }

    #[test]
    fn plurinominal_egalite_et_jours_ouvres() {
        assert_eq!(
            plurinominal(1, &[l(1, 3, 1), l(2, 5, 1)]),
            Ok(vec![Uuid::from_u128(2)])
        );
        assert!(plurinominal(1, &[l(1, 5, 1), l(2, 5, 1)]).is_err());
        assert_eq!(plurinominal(3, &[l(1, 0, 1)]), Ok(vec![]));
        // vendredi 9 octobre 2026 + 5 jours ouvrés = vendredi 16.
        assert_eq!(
            apres_jours_ouvres(NaiveDate::from_ymd_opt(2026, 10, 9).unwrap(), 5),
            NaiveDate::from_ymd_opt(2026, 10, 16).unwrap()
        );
    }
}
