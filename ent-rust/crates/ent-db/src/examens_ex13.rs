//! Socle 38 examens, lot EX13 (allégé) : résultats officiels et remise des diplômes (`38_EXAMENS.md` §13.5 ; EXA-340, 341, 344 à 346 ;
//! R-EX25, CEX-41, CEX-42, CEX-44). Migration 2772.
//!
//! - **Rapatriement** (EXA-340) : le secrétariat saisit ou importe (tableur) les résultats officiels d'un examen national : décision,
//!   mention, moyenne si communiquée. Un élève se désigne par son **INE** ou son identifiant ; un INE inconnu est une ligne rejetée,
//!   jamais un élève créé (CEX-41). Rejouable : tant que le résultat n'est pas publié, il se corrige.
//! - **Publication** (EXA-341, R-EX25) : à l'élève et, s'il est mineur, à ses titulaires, **à partir de la date nationale** du calendrier (nature
//!   `resultats_dnb` pour le brevet, `resultats_bac` pour le baccalauréat) **de l'année scolaire du résultat** : la date d'une année
//!   passée n'ouvre pas la session suivante. Une date appartient à la dernière année commencée ce jour-là, même après sa fin (début juillet). Avant, la publication est refusée (CEX-42). Seuls le brevet
//!   et le baccalauréat ont une date nationale ici. Une fois publié, un résultat ne se corrige plus, sauf le second groupe.
//! - **Diplômes** (EXA-344 à 346) : réception en lot des diplômes des admis publiés, remise tracée (main propre, cérémonie, courrier,
//!   mandataire nommé, CEX-44), liste des non retirés.
//! - **Mes résultats** : résultats **publiés** seulement. L'élève voit les siens ; un titulaire, ceux d'un enfant **mineur non émancipé**
//!   (CEX-39) dont le lien ouvre les notes (`peut_voir_notes`).
//!
//! Choix par défaut (D-069) : l'heure de la date nationale n'est pas contrôlée (le jour suffit) ; la signature de la remise et le mandat
//! signé (socle 7), l'envoi au dossier (2), au socle 37 et au 47, et le format officiel (D-2, bloqué) arrivent avec ces socles.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::eleve_photo::majeur_ou_emancipe_tx;
use crate::examens_ex1::exa_evenement;
use crate::examens_ex12::aujourdhui;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const RESULTAT_OFFICIEL: &str = "examens.resultat_officiel";
    pub const RESULTATS_PUBLIES: &str = "resultats.publies";
    pub const DIPLOME_REMIS: &str = "diplomes.remis";
}

const DECISIONS: [&str; 5] = [
    "admis",
    "ajourne",
    "second_groupe",
    "admis_apres_second_groupe",
    "absent",
];
const MENTIONS: [&str; 4] = ["assez_bien", "bien", "tres_bien", "felicitations"];
const MODES: [&str; 4] = ["main_propre", "ceremonie", "courrier", "mandataire"];
const LOT_MAX: usize = 1000;

#[derive(Debug, Clone, Deserialize)]
pub struct LigneResultat {
    /// Numéro INE de l'élève ; sinon `eleve_id`.
    pub ine: Option<String>,
    pub eleve_id: Option<Uuid>,
    pub decision: String,
    pub mention: Option<String>,
    /// Moyenne sur 20 si communiquée.
    pub moyenne: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LotResultats {
    pub examen_code: String,
    pub session_libelle: String,
    pub date_resultat: NaiveDate,
    /// `tableur` pour un import, `saisie` sinon.
    #[serde(default)]
    pub tableur: bool,
    pub lignes: Vec<LigneResultat>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Rejet {
    /// Rang de la ligne dans le lot, à partir de 1.
    pub ligne: usize,
    pub motif: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanLot {
    pub crees: i64,
    pub mis_a_jour: i64,
    pub rejetes: Vec<Rejet>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub decision: String,
    pub mention: Option<String>,
    pub moyenne: Option<f64>,
    pub date_resultat: NaiveDate,
    pub publie_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonResultat {
    pub eleve_id: Uuid,
    pub examen_code: String,
    pub session_libelle: String,
    pub decision: String,
    pub mention: Option<String>,
    pub moyenne: Option<f64>,
    pub date_resultat: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemiseDiplome {
    /// `main_propre`, `ceremonie`, `courrier` ou `mandataire`.
    pub mode: String,
    /// Obligatoire pour un mandataire : nom de la personne qui retire.
    pub tiers_nom: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiplomeVue {
    pub id: Uuid,
    pub resultat_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub recu_le: NaiveDate,
    pub remis_le: Option<DateTime<Utc>>,
    pub mode: Option<String>,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Opération impossible dans l'état actuel du résultat ou du diplôme.",
            );
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

fn code_valide(c: &str) -> bool {
    (2..=40).contains(&c.len())
        && c.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && c.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Nature de la date nationale qui gouverne la publication d'un examen.
fn nature_date(examen_code: &str) -> Option<&'static str> {
    match examen_code {
        "brevet" | "dnb" => Some("resultats_dnb"),
        c if c == "bac" || c.starts_with("bac_") => Some("resultats_bac"),
        _ => None,
    }
}

impl PgEnt {
    /// Saisit ou importe un lot de résultats officiels (EXA-340). Les lignes invalides sont rejetées une à une ; les autres sont écrites.
    pub async fn examens_resultats_importer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: LotResultats,
    ) -> Result<BilanLot, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let session = lot.session_libelle.trim().to_string();
        if !code_valide(&lot.examen_code) || session.is_empty() || session.chars().count() > 60 {
            return Err(refus(
                RefusMetier::Invalide,
                "Code d'examen ou session invalide.",
            ));
        }
        if lot.lignes.is_empty() || lot.lignes.len() > LOT_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Un lot compte de 1 à 1000 lignes.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Déjà rapatriés pour cet examen et cette session : (élève, décision, publié ?).
        let existants: Vec<(Uuid, String, bool)> = sqlx::query_as(
            "SELECT eleve_id, decision, publie_le IS NOT NULL FROM ent_exa_resultat_officiel WHERE etablissement_id = $1 AND examen_code = $2 AND session_libelle = $3")
            .bind(etab).bind(&lot.examen_code).bind(&session).fetch_all(&mut *tx).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let mut bilan = BilanLot {
            crees: 0,
            mis_a_jour: 0,
            rejetes: vec![],
        };
        let mut vus: Vec<Uuid> = Vec::new();
        let source = if lot.tableur { "tableur" } else { "saisie" };
        for (i, l) in lot.lignes.iter().enumerate() {
            let rang = i + 1;
            let mut rejet = |motif: &str| {
                bilan.rejetes.push(Rejet {
                    ligne: rang,
                    motif: motif.into(),
                })
            };
            if !DECISIONS.contains(&l.decision.as_str()) {
                rejet("décision inconnue");
                continue;
            }
            if let Some(m) = &l.mention {
                if !MENTIONS.contains(&m.as_str()) {
                    rejet("mention inconnue");
                    continue;
                }
                if l.decision != "admis" && l.decision != "admis_apres_second_groupe" {
                    rejet("une mention suppose un admis");
                    continue;
                }
            }
            if l.moyenne
                .is_some_and(|m| !(0.0..=20.0).contains(&m) || m.is_nan())
            {
                rejet("moyenne hors de 0 à 20");
                continue;
            }
            let eleve: Option<Uuid> = match (&l.ine, l.eleve_id) {
                (Some(ine), _) if !ine.trim().is_empty() => sqlx::query_scalar(
                    "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND ine = $2 LIMIT 1",
                )
                .bind(etab)
                .bind(ine.trim())
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?,
                (_, Some(e)) => sqlx::query_scalar(
                    "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(e)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?,
                _ => None,
            };
            let Some(eleve) = eleve else {
                rejet("élève inconnu (INE ou identifiant), aucun élève n'est créé");
                continue;
            };
            if vus.contains(&eleve) {
                rejet("élève déjà présent dans ce lot");
                continue;
            }
            vus.push(eleve);
            let ancien = existants.iter().find(|e| e.0 == eleve);
            if let Some((_, decision, true)) = ancien {
                if decision != "second_groupe" {
                    rejet("résultat déjà publié, il ne se corrige plus");
                    continue;
                }
                if l.decision == "second_groupe" || l.decision == "admis" {
                    rejet("après publication, le second groupe se règle en admis après second groupe, ajourné ou absent");
                    continue;
                }
                // Déjà publié, le résultat final est visible aussitôt : il ne peut pas être daté du futur (R-EX25).
                if lot.date_resultat > jour {
                    rejet(
                        "résultat déjà publié : la décision finale ne peut pas être datée du futur",
                    );
                    continue;
                }
            }
            let cree: bool = sqlx::query_scalar(
                "INSERT INTO ent_exa_resultat_officiel (id, etablissement_id, eleve_id, examen_code, session_libelle, decision, mention, moyenne, date_resultat, source, saisi_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8::float8::numeric, $9, $10, $11)
                 ON CONFLICT (etablissement_id, eleve_id, examen_code, session_libelle) DO UPDATE SET decision = EXCLUDED.decision, mention = EXCLUDED.mention,
                     moyenne = EXCLUDED.moyenne, date_resultat = EXCLUDED.date_resultat, source = EXCLUDED.source, saisi_par = EXCLUDED.saisi_par, saisi_le = now()
                 RETURNING (xmax = 0)")
                .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(&lot.examen_code).bind(&session).bind(&l.decision).bind(&l.mention)
                .bind(l.moyenne).bind(lot.date_resultat).bind(source).bind(acteur)
                .fetch_one(&mut *tx).await.map_err(erreur_garde)?;
            if cree {
                bilan.crees += 1
            } else {
                bilan.mis_a_jour += 1
            }
        }
        if bilan.crees + bilan.mis_a_jour > 0 {
            exa_evenement(&mut tx, etab, types::RESULTAT_OFFICIEL, etab, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Publie les résultats d'un examen et d'une session à l'élève et à ses titulaires (EXA-341), à partir de la date nationale (R-EX25).
    /// La date nationale qui compte est celle de l'année scolaire de `date_resultat`. L'année d'une date est la dernière commencée ce
    /// jour-là : une année qui finit début juillet garde les résultats qui tombent juste après sa fin. Un résultat daté du futur ne se publie pas.
    /// Rend le nombre de résultats publiés ; rejouable (les déjà publiés ne comptent pas).
    pub async fn examens_resultats_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        examen_code: &str,
        session: &str,
    ) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let Some(nature) = nature_date(examen_code) else {
            return Err(refus(
                RefusMetier::Invalide,
                "Seuls le brevet et le baccalauréat ont une date nationale de résultats.",
            ));
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Lignes à publier, verrouillées : seules celles qui viennent d'être contrôlées sont publiées (un import simultané attend).
        let a_publier: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT r.id, r.date_resultat <= ent_aujourdhui_etab($1) AND EXISTS (
                        SELECT 1 FROM ent_exa_calendrier_date c
                         WHERE c.etablissement_id = $1 AND c.nature = $4 AND c.retire_le IS NULL AND c.le <= ent_aujourdhui_etab($1)
                           AND (SELECT max(a.date_debut) FROM ent_annee_scolaire a WHERE a.etablissement_id = $1 AND a.date_debut <= c.le)
                             = (SELECT max(a.date_debut) FROM ent_annee_scolaire a WHERE a.etablissement_id = $1 AND a.date_debut <= r.date_resultat))
               FROM ent_exa_resultat_officiel r
              WHERE r.etablissement_id = $1 AND r.examen_code = $2 AND r.session_libelle = $3 AND r.publie_le IS NULL ORDER BY r.id FOR UPDATE OF r")
            .bind(etab).bind(examen_code).bind(session.trim()).bind(nature).fetch_all(&mut *tx).await.map_err(db)?;
        if a_publier.iter().any(|(_, ouverte)| !ouverte) {
            return Err(refus(RefusMetier::Conflit, "La date nationale de publication des résultats de cette année scolaire n'est pas atteinte, ou n'est pas paramétrée au calendrier."));
        }
        let ids: Vec<Uuid> = a_publier.into_iter().map(|(id, _)| id).collect();
        let n = sqlx::query("UPDATE ent_exa_resultat_officiel SET publie_le = now(), publie_par = $3 WHERE etablissement_id = $1 AND id = ANY($2) AND publie_le IS NULL")
            .bind(etab).bind(&ids).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        if n > 0 {
            exa_evenement(&mut tx, etab, types::RESULTATS_PUBLIES, etab, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Résultats rapatriés d'un examen et d'une session (gestion), élèves cachés aux tiers exclus.
    pub async fn examens_resultats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        examen_code: &str,
        session: &str,
    ) -> Result<Vec<ResultatVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, String, Option<String>, Option<f64>, NaiveDate, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT r.id, r.eleve_id, e.nom, e.prenom, r.decision, r.mention, r.moyenne::float8, r.date_resultat, r.publie_le
               FROM ent_exa_resultat_officiel r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.examen_code = $2 AND r.session_libelle = $3 ORDER BY e.nom, e.prenom, r.id LIMIT 3000")
            .bind(etab).bind(examen_code).bind(session.trim()).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (id, eleve_id, nom, prenom, decision, mention, moyenne, date_resultat, publie_le) in l {
            if self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve_id)
                .await?
            {
                continue;
            }
            v.push(ResultatVue {
                id,
                eleve_id,
                nom,
                prenom,
                decision,
                mention,
                moyenne,
                date_resultat,
                publie_le,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Résultats **publiés** de l'élève connecté, ou des enfants mineurs du titulaire connecté dont le lien ouvre les notes.
    /// Le titulaire d'un élève majeur ou émancipé n'y a pas accès (CEX-39).
    pub async fn examens_mes_resultats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MonResultat>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Vec<Uuid> = match ent_auth::Role::parse(role) {
            Some(ent_auth::Role::Parent) => {
                let lies: Vec<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_lien_rubrique WHERE rubrique = 'notes' AND etablissement_id = $1 AND user_id = $2")
                    .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
                let jour = aujourdhui(&mut tx, etab).await?;
                let mut mineurs = vec![];
                for e in lies {
                    if !majeur_ou_emancipe_tx(&mut tx, etab, e, jour).await? {
                        mineurs.push(e);
                    }
                }
                mineurs
            }
            Some(ent_auth::Role::Eleve) => sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2").bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?,
            _ => return Err(EntDbError::Forbidden),
        };
        if eleves.is_empty() {
            tx.commit().await.map_err(db)?;
            return Ok(vec![]);
        }
        let l: Vec<(Uuid, String, String, String, Option<String>, Option<f64>, NaiveDate)> = sqlx::query_as(
            "SELECT eleve_id, examen_code, session_libelle, decision, mention, moyenne::float8, date_resultat FROM ent_exa_resultat_officiel
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND publie_le IS NOT NULL ORDER BY date_resultat DESC, examen_code LIMIT 200")
            .bind(etab).bind(&eleves).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    eleve_id,
                    examen_code,
                    session_libelle,
                    decision,
                    mention,
                    moyenne,
                    date_resultat,
                )| MonResultat {
                    eleve_id,
                    examen_code,
                    session_libelle,
                    decision,
                    mention,
                    moyenne,
                    date_resultat,
                },
            )
            .collect())
    }

    /// Réceptionne les diplômes de tous les admis publiés d'un examen et d'une session (EXA-344) ; rend le nombre de diplômes ajoutés.
    pub async fn examens_diplomes_recevoir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        examen_code: &str,
        session: &str,
    ) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_exa_diplome (id, etablissement_id, resultat_id, recu_le, recu_par)
             SELECT gen_random_uuid(), r.etablissement_id, r.id, ent_aujourdhui_etab($1), $4 FROM ent_exa_resultat_officiel r
              WHERE r.etablissement_id = $1 AND r.examen_code = $2 AND r.session_libelle = $3 AND r.publie_le IS NOT NULL
                AND r.decision IN ('admis', 'admis_apres_second_groupe')
             ON CONFLICT (etablissement_id, resultat_id) DO NOTHING")
            .bind(etab).bind(examen_code).bind(session.trim()).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Remet un diplôme reçu (EXA-345, CEX-44) : une seule fois ; un mandataire est nommé.
    pub async fn examens_diplome_remettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: RemiseDiplome,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !MODES.contains(&r.mode.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Mode de remise inconnu."));
        }
        let tiers = r
            .tiers_nom
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        if (r.mode == "mandataire") != tiers.is_some()
            || tiers.is_some_and(|t| t.chars().count() > 200)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Un mandataire est nommé (200 caractères au plus) ; les autres modes n'en ont pas.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_diplome SET remis_le = now(), remis_par = $3, mode = $4, tiers_nom = $5 WHERE etablissement_id = $1 AND id = $2 AND remis_le IS NULL")
            .bind(etab).bind(id).bind(acteur).bind(&r.mode).bind(tiers).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_diplome WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe {
                refus(RefusMetier::Conflit, "Ce diplôme est déjà remis.")
            } else {
                introuvable()
            });
        }
        exa_evenement(&mut tx, etab, types::DIPLOME_REMIS, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Diplômes reçus d'un examen et d'une session ; `non_retires` ne garde que ceux qui n'ont pas été remis (EXA-346).
    pub async fn examens_diplomes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        examen_code: &str,
        session: &str,
        non_retires: bool,
    ) -> Result<Vec<DiplomeVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Uuid, String, String, NaiveDate, Option<DateTime<Utc>>, Option<String>)> = sqlx::query_as(
            "SELECT d.id, d.resultat_id, r.eleve_id, e.nom, e.prenom, d.recu_le, d.remis_le, d.mode FROM ent_exa_diplome d
               JOIN ent_exa_resultat_officiel r ON r.etablissement_id = d.etablissement_id AND r.id = d.resultat_id
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE d.etablissement_id = $1 AND r.examen_code = $2 AND r.session_libelle = $3 AND (NOT $4 OR d.remis_le IS NULL)
              ORDER BY e.nom, e.prenom, d.id LIMIT 3000")
            .bind(etab).bind(examen_code).bind(session.trim()).bind(non_retires).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (id, resultat_id, eleve_id, nom, prenom, recu_le, remis_le, mode) in l {
            if self
                .eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve_id)
                .await?
            {
                continue;
            }
            v.push(DiplomeVue {
                id,
                resultat_id,
                eleve_id,
                nom,
                prenom,
                recu_le,
                remis_le,
                mode,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}
