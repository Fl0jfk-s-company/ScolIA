//! Socle 51, lot PBA8 : **échanges CFA ↔ UFA** (modèle M1). Déclaration de l'échange (adaptateur, fréquence, champs), **export figé**
//! de l'assiduité en centre, **import en proposition** (contrats, assiduité du CFA), **écarts** signalés sans jamais écraser
//! (R-PBA39, CPB-44), resynchronisation d'un contrat. Conception : `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §20.7.
//!
//! * ScolIA est la source de l'assiduité en centre : l'export compte, par contrat et sur la période, les jours en centre attendus
//!   (calendrier d'alternance et exceptions) et les jours d'absence **de ces jours-là** (une fermeture ou un jour en entreprise
//!   n'est jamais une absence, R-PBA10, R-PBA15). Aucun motif, aucune donnée de santé.
//! * Un export est figé (déclencheurs de 3037) et porte l'empreinte SHA-256 de son contenu ; un nouvel export s'ajoute.
//! * Un import ne crée jamais de contrat seul : chaque ligne reste une proposition jusqu'à validation par une personne, qui choisit
//!   l'élève et l'employeur.
//! * Le format du fichier du partenaire relève de l'adaptateur d'échange (socle 9) : ici, des lignes structurées.
//! * Export des évaluations du semestre (PBA-212) : non fait dans ce lot (dépend des notes du socle 21 rattachées aux apprentis).

use crate::cahier_c3::empreinte;
use crate::internat_nuit::{conflit, db, refus};
use crate::postbac_pba7::{ecrire_fait, lieux_sur, NouveauContrat};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, Duration, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use std::collections::BTreeSet;
use uuid::Uuid;

pub const CHAMPS_ECHANGE: [&str; 6] = [
    "jours_centre_attendus",
    "jours_absents",
    "heures_realisees",
    "etat_contrat",
    "dates_contrat",
    "moyennes_matieres",
];

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Echange {
    pub id: Uuid,
    pub cfa_libelle: String,
    pub adaptateur_code: String,
    pub frequence: String,
    pub actif: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneExport {
    pub contrat_id: Uuid,
    pub eleve_id: Uuid,
    pub reference_source: Option<String>,
    pub jours_centre_attendus: i32,
    pub jours_absents: i32,
}

/// Moyenne d'une matière sur la période exportée (PBA-212), sur 20, deux décimales.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneEvaluation {
    pub contrat_id: Uuid,
    pub eleve_id: Uuid,
    pub reference_source: Option<String>,
    pub matiere_code: String,
    pub matiere_libelle: String,
    pub moyenne_sur_20: String,
    pub nb_notes: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportEvaluations {
    pub id: Uuid,
    pub empreinte: String,
    pub lignes: Vec<LigneEvaluation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportArrete {
    pub id: Uuid,
    pub empreinte: String,
    pub lignes: Vec<LigneExport>,
}

/// Ligne reçue du CFA. Contrats : `siret`, `diplome_code`, `debut`, `fin` ; assiduité : `mois` (n'importe quel jour du mois) et
/// `jours_absents_cfa`.
#[derive(Debug, Clone, Default)]
pub struct LigneImport {
    pub reference: String,
    pub siret: Option<String>,
    pub diplome_code: Option<String>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub mois: Option<NaiveDate>,
    pub jours_absents_cfa: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneImportee {
    pub id: Uuid,
    pub reference: String,
    pub siret: Option<String>,
    pub diplome_code: Option<String>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub mois: Option<NaiveDate>,
    pub jours_absents_cfa: Option<i32>,
    pub statut: String,
    pub contrat_id: Option<Uuid>,
}

/// Différence entre ce que dit le CFA et ce que sait ScolIA. Jamais appliquée seule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ecart {
    pub ligne_id: Uuid,
    pub reference: String,
    pub contrat_id: Option<Uuid>,
    /// `contrat_inconnu`, `siret`, `diplome`, `debut`, `fin`, `absences`.
    pub nature: &'static str,
    pub valeur_cfa: String,
    pub valeur_scolia: String,
}

/// Événement d'outbox du module apprentissage, dans la transaction du fait. Charge utile : identifiants seulement (E14).
pub(crate) async fn evenement_apprentissage(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    type_name: &str,
    aggregate_id: Uuid,
    acteur: Option<Uuid>,
) -> Result<(), EntDbError> {
    use crate::outbox::Publier;
    conn.publier(ent_events::MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: ent_events::AggregateKind::Apprentissage,
        aggregate_id,
        eleve_id: None,
        payload: serde_json::json!({ "id": aggregate_id }),
        actor_user_id: acteur.map(|u| u.to_string()),
    })
    .await?;
    Ok(())
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn premier_du_mois(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d)
}

fn dernier_du_mois(d: NaiveDate) -> NaiveDate {
    let p = premier_du_mois(d);
    let suivant = if p.month() == 12 {
        NaiveDate::from_ymd_opt(p.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(p.year(), p.month() + 1, 1)
    };
    suivant.map_or(p, |s| s - Duration::days(1))
}

impl PgEnt {
    async fn cfa_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::InteropCfa)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PBA-210 : déclare l'échange avec un CFA (adaptateur, fréquence, champs échangés).
    pub async fn echange_cfa_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cfa_libelle: &str,
        adaptateur_code: &str,
        frequence: &str,
        champs: &[String],
    ) -> Result<Uuid, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let (cfa, ad) = (cfa_libelle.trim(), adaptateur_code.trim());
        if cfa.is_empty() || cfa.chars().count() > 200 || ad.is_empty() || ad.chars().count() > 40 {
            return Err(refus(
                "CFA (200 caractères au plus) et adaptateur (40 au plus) requis",
            ));
        }
        if !["mensuelle", "semestrielle", "a_la_demande"].contains(&frequence) {
            return Err(refus("fréquence inconnue"));
        }
        let champs: BTreeSet<&str> = champs.iter().map(String::as_str).collect();
        if champs.is_empty() || champs.iter().any(|c| !CHAMPS_ECHANGE.contains(c)) {
            return Err(refus("liste de champs vide ou inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_apprentissage_echange (id, etablissement_id, cfa_libelle, adaptateur_code, frequence, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(cfa)
            .bind(ad)
            .bind(frequence)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for c in champs {
            sqlx::query("INSERT INTO ent_apprentissage_echange_champ (etablissement_id, echange_id, champ) VALUES ($1,$2,$3)")
                .bind(etab)
                .bind(id)
                .bind(c)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "interop.echange_declare",
            id,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn echanges_cfa(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Echange>, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as("SELECT id, cfa_libelle, adaptateur_code, frequence, actif FROM ent_apprentissage_echange WHERE etablissement_id = $1 ORDER BY cfa_libelle, id")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    async fn echange_actif(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        echange: Uuid,
    ) -> Result<BTreeSet<String>, EntDbError> {
        let a: Option<(bool,)> = sqlx::query_as(
            "SELECT actif FROM ent_apprentissage_echange WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(echange)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if !a.ok_or_else(introuvable)?.0 {
            return Err(conflit("cet échange est désactivé"));
        }
        let c: Vec<(String,)> = sqlx::query_as("SELECT champ FROM ent_apprentissage_echange_champ WHERE etablissement_id = $1 AND echange_id = $2")
            .bind(etab)
            .bind(echange)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        Ok(c.into_iter().map(|(c,)| c).collect())
    }

    /// PBA-211 : arrête et fige l'export de l'assiduité en centre du mois de `mois`. Chaque contrat en cours dans le mois donne une
    /// ligne ; les champs non déclarés dans l'échange sont à zéro.
    pub async fn export_assiduite_arreter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        echange: Uuid,
        mois: NaiveDate,
    ) -> Result<ExportArrete, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let (du, au) = (premier_du_mois(mois), dernier_du_mois(mois));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let champs = Self::echange_actif(&mut tx, etab, echange).await?;
        if !champs.contains("jours_centre_attendus") && !champs.contains("jours_absents") {
            return Err(conflit("cet échange ne porte pas l'assiduité"));
        }
        let contrats: Vec<(Uuid, Uuid, Option<String>)> = sqlx::query_as(
            "SELECT id, eleve_id, reference_source FROM ent_apprentissage_contrat \
              WHERE etablissement_id = $1 AND debut <= $3 AND fin >= $2 AND etat NOT IN ('projet', 'refuse_depot') ORDER BY reference_source NULLS LAST, id",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut lignes = Vec::new();
        for (contrat, eleve, reference) in contrats {
            let (attendus, absents) = Self::assiduite_centre(&mut tx, etab, eleve, du, au).await?;
            lignes.push(LigneExport {
                contrat_id: contrat,
                eleve_id: eleve,
                reference_source: reference,
                jours_centre_attendus: if champs.contains("jours_centre_attendus") {
                    attendus
                } else {
                    0
                },
                jours_absents: if champs.contains("jours_absents") {
                    absents
                } else {
                    0
                },
            });
        }
        let contenu: String = lignes
            .iter()
            .map(|l| {
                format!(
                    "{}|{}|{}|{}|{}\n",
                    l.contrat_id,
                    l.eleve_id,
                    l.reference_source.as_deref().unwrap_or(""),
                    l.jours_centre_attendus,
                    l.jours_absents
                )
            })
            .collect();
        let emp = empreinte(&format!("{du}|{au}|{contenu}"));
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_export (id, etablissement_id, echange_id, nature, periode_du, periode_au, nb_lignes, empreinte, arrete_par_user_id) \
             VALUES ($1,$2,$3,'assiduite',$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(echange)
        .bind(du)
        .bind(au)
        .bind(lignes.len() as i32)
        .bind(&emp)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for l in &lignes {
            sqlx::query(
                "INSERT INTO ent_apprentissage_export_ligne (id, etablissement_id, export_id, contrat_id, eleve_id, reference_source, jours_centre_attendus, jours_absents) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(l.contrat_id)
            .bind(l.eleve_id)
            .bind(l.reference_source.as_deref())
            .bind(l.jours_centre_attendus)
            .bind(l.jours_absents)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "interop.envoi",
            id,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportArrete {
            id,
            empreinte: emp,
            lignes,
        })
    }

    /// PBA-212 : arrête et fige l'export des évaluations d'une période (semestre) : une ligne par contrat en cours dans la période et
    /// par matière notée (moyenne des notes publiées ramenées sur 20). L'échange doit déclarer le champ `moyennes_matieres`.
    pub async fn export_evaluations_arreter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        echange: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<ExportEvaluations, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        if au < du || (au - du).num_days() > 400 {
            return Err(conflit("période invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let champs = Self::echange_actif(&mut tx, etab, echange).await?;
        if !champs.contains("moyennes_matieres") {
            return Err(conflit("cet échange ne porte pas les évaluations"));
        }
        let lignes: Vec<LigneEvaluation> = sqlx::query_as(
            "SELECT c.id AS contrat_id, c.eleve_id, c.reference_source, m.code AS matiere_code, m.libelle AS matiere_libelle, \
                    ROUND(AVG(n.valeur / n.sur * 20)::numeric, 2)::text AS moyenne_sur_20, COUNT(*)::int AS nb_notes \
               FROM ent_apprentissage_contrat c \
               JOIN ent_note n ON n.etablissement_id = c.etablissement_id AND n.eleve_id = c.eleve_id AND n.date_note BETWEEN $2 AND $3 \
                    AND n.statut = 'note' AND n.valeur IS NOT NULL AND n.publiee \
               JOIN ent_matiere m ON m.id = n.matiere_id \
              WHERE c.etablissement_id = $1 AND c.debut <= $3 AND c.fin >= $2 AND c.etat NOT IN ('projet', 'refuse_depot') \
              GROUP BY c.id, c.eleve_id, c.reference_source, m.code, m.libelle \
              ORDER BY c.reference_source NULLS LAST, c.id, m.code",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let contenu: String = lignes
            .iter()
            .map(|l| {
                format!(
                    "{}|{}|{}|{}|{}|{}\n",
                    l.contrat_id,
                    l.eleve_id,
                    l.reference_source.as_deref().unwrap_or(""),
                    l.matiere_code,
                    l.moyenne_sur_20,
                    l.nb_notes
                )
            })
            .collect();
        let emp = empreinte(&format!("{du}|{au}|{contenu}"));
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_export (id, etablissement_id, echange_id, nature, periode_du, periode_au, nb_lignes, empreinte, arrete_par_user_id) \
             VALUES ($1,$2,$3,'evaluations',$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(echange)
        .bind(du)
        .bind(au)
        .bind(lignes.len() as i32)
        .bind(&emp)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for l in &lignes {
            sqlx::query(
                "INSERT INTO ent_apprentissage_export_evaluation (id, etablissement_id, export_id, contrat_id, eleve_id, reference_source, matiere_code, matiere_libelle, moyenne_sur_20, nb_notes) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9::numeric,$10)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(l.contrat_id)
            .bind(l.eleve_id)
            .bind(l.reference_source.as_deref())
            .bind(&l.matiere_code)
            .bind(&l.matiere_libelle)
            .bind(&l.moyenne_sur_20)
            .bind(l.nb_notes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "interop.envoi",
            id,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportEvaluations {
            id,
            empreinte: emp,
            lignes,
        })
    }

    /// Relit un export d'évaluations figé.
    pub async fn export_evaluations_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        export: Uuid,
    ) -> Result<ExportEvaluations, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<(String,)> = sqlx::query_as("SELECT empreinte FROM ent_apprentissage_export WHERE etablissement_id = $1 AND id = $2 AND nature = 'evaluations'")
            .bind(etab)
            .bind(export)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (emp,) = e.ok_or_else(introuvable)?;
        let lignes = sqlx::query_as(
            "SELECT contrat_id, eleve_id, reference_source, matiere_code, matiere_libelle, moyenne_sur_20::text AS moyenne_sur_20, nb_notes \
               FROM ent_apprentissage_export_evaluation WHERE etablissement_id = $1 AND export_id = $2 ORDER BY reference_source NULLS LAST, contrat_id, matiere_code",
        )
        .bind(etab)
        .bind(export)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ExportEvaluations {
            id: export,
            empreinte: emp,
            lignes,
        })
    }

    /// Jours en centre attendus et, parmi eux, jours avec au moins une absence (R-PBA10, R-PBA11).
    pub(crate) async fn assiduite_centre(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<(i32, i32), EntDbError> {
        let lieux = lieux_sur(conn, etab, eleve, du, au).await?;
        let centre: BTreeSet<NaiveDate> = lieux
            .into_iter()
            .filter(|(_, l)| l == "centre")
            .map(|(j, _)| j)
            .collect();
        let abs: Vec<(NaiveDate,)> = sqlx::query_as(
            "SELECT DISTINCT a.jour FROM ent_appel_ligne l JOIN ent_appel a ON a.etablissement_id = l.etablissement_id AND a.id = l.appel_id \
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.etat = 'absent' AND a.jour BETWEEN $3 AND $4",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let absents = abs.into_iter().filter(|(j,)| centre.contains(j)).count();
        Ok((centre.len() as i32, absents as i32))
    }

    /// Relit un export figé.
    pub async fn export_assiduite_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        export: Uuid,
    ) -> Result<ExportArrete, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<(String,)> = sqlx::query_as("SELECT empreinte FROM ent_apprentissage_export WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(export)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (emp,) = e.ok_or_else(introuvable)?;
        let lignes = sqlx::query_as(
            "SELECT contrat_id, eleve_id, reference_source, jours_centre_attendus, jours_absents FROM ent_apprentissage_export_ligne \
              WHERE etablissement_id = $1 AND export_id = $2 ORDER BY reference_source NULLS LAST, contrat_id",
        )
        .bind(etab)
        .bind(export)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ExportArrete {
            id: export,
            empreinte: emp,
            lignes,
        })
    }

    /// PBA-213 : reçoit un fichier du CFA. Toutes les lignes sont des **propositions** ; rien n'est créé ni modifié.
    pub async fn import_cfa_recevoir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        echange: Uuid,
        nature: &str,
        lignes: &[LigneImport],
    ) -> Result<Uuid, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        if !["contrats", "assiduite"].contains(&nature) {
            return Err(refus("nature d'import inconnue (contrats ou assiduite)"));
        }
        if lignes.is_empty() || lignes.len() > 5000 {
            return Err(refus("un import compte de 1 à 5000 lignes"));
        }
        for l in lignes {
            if l.reference.trim().is_empty() || l.reference.chars().count() > 120 {
                return Err(refus(
                    "référence du contrat requise (120 caractères au plus)",
                ));
            }
            if let Some(s) = &l.siret {
                if !domain_eleve::siret_cle_valide(s) {
                    return Err(refus("SIRET invalide dans le fichier du CFA"));
                }
            }
            match nature {
                "contrats"
                    if l.debut.is_none()
                        || l.fin.is_none()
                        || l.diplome_code.is_none()
                        || l.siret.is_none() =>
                {
                    return Err(refus("ligne de contrat incomplète (SIRET, diplôme, dates)"))
                }
                "contrats" if l.fin <= l.debut => {
                    return Err(refus("la fin du contrat doit suivre son début"))
                }
                "assiduite" if l.mois.is_none() || l.jours_absents_cfa.is_none_or(|j| j < 0) => {
                    return Err(refus(
                        "ligne d'assiduité incomplète (mois, jours d'absence)",
                    ))
                }
                _ => {}
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::echange_actif(&mut tx, etab, echange).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_apprentissage_import (id, etablissement_id, echange_id, nature, recu_par_user_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(echange)
            .bind(nature)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for l in lignes {
            sqlx::query(
                "INSERT INTO ent_apprentissage_import_ligne (id, etablissement_id, import_id, reference, siret, diplome_code, debut, fin, mois, jours_absents_cfa) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(l.reference.trim())
            .bind(l.siret.as_deref())
            .bind(l.diplome_code.as_deref().map(str::trim))
            .bind(l.debut)
            .bind(l.fin)
            .bind(l.mois.map(premier_du_mois))
            .bind(l.jours_absents_cfa)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "interop.reception",
            id,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn import_cfa_lignes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        import: Uuid,
    ) -> Result<Vec<LigneImportee>, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, reference, siret, diplome_code, debut, fin, mois, jours_absents_cfa, statut, contrat_id FROM ent_apprentissage_import_ligne \
              WHERE etablissement_id = $1 AND import_id = $2 ORDER BY reference, id",
        )
        .bind(etab)
        .bind(import)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// PBA-213 : valide une ligne de contrat. La personne choisit l'élève et l'employeur ; le contrat est enregistré comme copie du
    /// CFA (état initial « projet » : la signature, la transmission et le dépôt suivent par leurs pièces). Exige aussi le droit
    /// `apprentissage.contrats`.
    pub async fn import_cfa_valider_contrat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ligne: Uuid,
        eleve: Uuid,
        employeur: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let l = self.ligne_proposee(etab, ligne).await?;
        let (Some(siret), Some(diplome), Some(debut), Some(fin)) =
            (l.siret.clone(), l.diplome_code.clone(), l.debut, l.fin)
        else {
            return Err(refus("cette ligne n'est pas une ligne de contrat"));
        };
        let contrat = self
            .contrat_enregistrer(
                etab,
                acteur,
                role,
                &NouveauContrat {
                    eleve_id: eleve,
                    source: "cfa_externe".into(),
                    reference_source: Some(l.reference.clone()),
                    employeur_entreprise_id: employeur,
                    siret_execution: siret,
                    diplome_code: diplome,
                    rncp_code: None,
                    opco_code: None,
                    debut,
                    fin,
                    debut_formation: Some(debut),
                    numero_depot: None,
                    etat_initial: "projet".into(),
                    duree_derogatoire: false,
                },
            )
            .await?;
        self.ligne_traiter(etab, acteur, ligne, "validee", Some(contrat))
            .await?;
        Ok(contrat)
    }

    pub async fn import_cfa_rejeter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ligne: Uuid,
    ) -> Result<(), EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        self.ligne_proposee(etab, ligne).await?;
        self.ligne_traiter(etab, acteur, ligne, "rejetee", None)
            .await
    }

    async fn ligne_proposee(&self, etab: Uuid, ligne: Uuid) -> Result<LigneImportee, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: LigneImportee = sqlx::query_as(
            "SELECT id, reference, siret, diplome_code, debut, fin, mois, jours_absents_cfa, statut, contrat_id FROM ent_apprentissage_import_ligne \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ligne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if l.statut != "proposee" {
            return Err(conflit("cette ligne est déjà traitée"));
        }
        Ok(l)
    }

    async fn ligne_traiter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        ligne: Uuid,
        statut: &str,
        contrat: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_import_ligne SET statut = $3, contrat_id = $4, traite_par_user_id = $5, traite_le = now() \
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'proposee'",
        )
        .bind(etab)
        .bind(ligne)
        .bind(statut)
        .bind(contrat)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("cette ligne est déjà traitée"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-214 (CPB-44) : écarts entre un import et ScolIA. Un contrat inconnu, un SIRET, un diplôme ou des dates différents, un
    /// nombre de jours d'absence différent. **Aucune valeur n'est écrasée** : ScolIA reste la source de l'assiduité en centre.
    pub async fn import_cfa_ecarts(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        import: Uuid,
    ) -> Result<Vec<Ecart>, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let lignes = self.import_cfa_lignes(etab, acteur, role, import).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut ecarts = Vec::new();
        for l in lignes {
            let c: Option<(Uuid, Uuid, String, String, NaiveDate, NaiveDate)> = sqlx::query_as(
                "SELECT id, eleve_id, siret_execution, diplome_code, debut, fin FROM ent_apprentissage_contrat \
                  WHERE etablissement_id = $1 AND reference_source = $2 ORDER BY debut DESC LIMIT 1",
            )
            .bind(etab)
            .bind(&l.reference)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some((contrat, eleve, siret, diplome, debut, fin)) = c else {
                ecarts.push(Ecart {
                    ligne_id: l.id,
                    reference: l.reference,
                    contrat_id: None,
                    nature: "contrat_inconnu",
                    valeur_cfa: "présent chez le CFA".into(),
                    valeur_scolia: "absent de ScolIA".into(),
                });
                continue;
            };
            let mut ajout = |nature: &'static str, cfa: String, sco: String| {
                ecarts.push(Ecart {
                    ligne_id: l.id,
                    reference: l.reference.clone(),
                    contrat_id: Some(contrat),
                    nature,
                    valeur_cfa: cfa,
                    valeur_scolia: sco,
                });
            };
            if let Some(s) = &l.siret {
                if *s != siret {
                    ajout("siret", s.clone(), siret.clone());
                }
            }
            if let Some(d) = &l.diplome_code {
                if *d != diplome {
                    ajout("diplome", d.clone(), diplome.clone());
                }
            }
            if let Some(d) = l.debut {
                if d != debut {
                    ajout("debut", d.to_string(), debut.to_string());
                }
            }
            if let Some(f) = l.fin {
                if f != fin {
                    ajout("fin", f.to_string(), fin.to_string());
                }
            }
            if let (Some(mois), Some(cfa)) = (l.mois, l.jours_absents_cfa) {
                let (_, absents) = Self::assiduite_centre(
                    &mut tx,
                    etab,
                    eleve,
                    premier_du_mois(mois),
                    dernier_du_mois(mois),
                )
                .await?;
                if absents != cfa {
                    ajout("absences", cfa.to_string(), absents.to_string());
                }
            }
        }
        Ok(ecarts)
    }

    /// PBA-198 : resynchronise un contrat avec une ligne importée **validée** : consigne le constat (fait `resynchronisation`) avec
    /// la liste des écarts, sans modifier le contrat (R-PBA6 : une copie de lecture ne change que par fait daté et pièce).
    pub async fn contrat_resynchroniser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        import: Uuid,
        date_effet: NaiveDate,
    ) -> Result<usize, EntDbError> {
        self.cfa_exiger(etab, acteur, role).await?;
        let ecarts: Vec<Ecart> = self
            .import_cfa_ecarts(etab, acteur, role, import)
            .await?
            .into_iter()
            .filter(|e| e.contrat_id == Some(contrat))
            .collect();
        let detail = ecarts
            .iter()
            .map(|e| {
                format!(
                    "{} : CFA {} / ScolIA {}",
                    e.nature, e.valeur_cfa, e.valeur_scolia
                )
            })
            .collect::<Vec<_>>()
            .join(" ; ");
        let detail: String = if detail.is_empty() {
            "aucun écart".into()
        } else {
            detail.chars().take(500).collect()
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<(String,)> = sqlx::query_as("SELECT etat FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = $2 AND source = 'cfa_externe'")
            .bind(etab)
            .bind(contrat)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (etat,) = etat.ok_or_else(introuvable)?;
        ecrire_fait(
            &mut tx,
            etab,
            contrat,
            "resynchronisation",
            date_effet,
            None,
            None,
            acteur,
            Some(&detail),
            &etat,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ecarts.len())
    }
}
