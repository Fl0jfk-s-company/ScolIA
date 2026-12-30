//! Socle 49 (paie), lot RH6b (`docs/socles/49_PAIE.md` §25, RHP-199) : tableau des échéances du personnel, persistance.
//!
//! * les **dates** viennent de la crate pure `ent-rh-echeances` (RH6a) ; cette brique ne fait que les assembler à partir des
//!   contrats signés, les mémoriser (une ligne par fait : `nature` + `cle`) et les clore ;
//! * **recalcul incrémental** : `rh_recalculer_echeances_a` rejoue le calcul pour tout l'établissement ou pour un seul salarié ;
//!   idempotent (rejeu = zéro ligne nouvelle), sérialisé par un verrou consultatif ; une échéance dont le fait a disparu
//!   (contrat terminé ou annulé) est **close**, jamais supprimée ; une échéance « faite » est définitive ;
//! * **tableau** trié (dépassées d'abord) et filtré par horizon : droit `rh.echeances.lire` ;
//! * **marquer faite** : droit `rh.dossier.gerer`, **preuve obligatoire** (note ou document), jamais sur sa propre échéance ;
//! * aucune donnée de santé (R-RH6) ; le tableau ne montre que le matricule, jamais le nom ni le NIR.
//!
//! Hors de ce lot : tâches et notifications aux responsables (socle 8), titres de séjour (RH2c), signalements DSN (RH17c),
//! entretiens réalisés (RH8). [NV] Les durées sont celles de `ent-rh-echeances`, à faire valider par le juriste (Q-RH5).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_dsn::date::Date;
use ent_rh_echeances as ech;
use ent_types::paie_rh6::*;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Une échéance née d'un contrat récent n'est créée que si sa date n'est pas plus ancienne que ce nombre de jours : à
/// l'enrôlement d'un personnel déjà en poste, les formalités d'embauche d'il y a des années ne sont pas des alertes.
const RETROSPECTIVE_JOURS: i64 = 90;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn vers_date(d: NaiveDate) -> Option<Date> {
    Date::new(
        d.year(),
        u8::try_from(d.month()).ok()?,
        u8::try_from(d.day()).ok()?,
    )
}

fn vers_chrono(d: Date) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(d.annee, u32::from(d.mois), u32::from(d.jour))
}

fn nature_de_code(code: &str) -> Option<ech::Nature> {
    use ech::Nature::*;
    [
        Dpae,
        FinEssai,
        FinCdd,
        VisiteInformation,
        EntretienParcours,
        BilanHuitAns,
        TitreSejour,
        SignalementDsn,
        DsnMensuelle,
    ]
    .into_iter()
    .find(|n| n.code() == code)
}

fn code_niveau(n: ech::Niveau) -> &'static str {
    match n {
        ech::Niveau::Depassee => "depassee",
        ech::Niveau::Aujourdhui => "aujourdhui",
        ech::Niveau::Proche => "proche",
        ech::Niveau::Lointaine => "lointaine",
    }
}

/// Une échéance calculée, avant mémorisation.
struct Calculee {
    nature: ech::Nature,
    cle: String,
    date: NaiveDate,
    salarie: Option<Uuid>,
    contrat: Option<Uuid>,
    /// Création seulement si la date n'est pas trop ancienne (voir `RETROSPECTIVE_JOURS`).
    retrospective_limitee: bool,
}

#[derive(sqlx::FromRow)]
struct LigneContrat {
    id: Uuid,
    salarie_id: Uuid,
    type_contrat: String,
    du: NaiveDate,
    au: Option<NaiveDate>,
    anciennete_du: NaiveDate,
    essai_fin: Option<NaiveDate>,
}

/// Échéances d'un contrat signé, par les fonctions pures de RH6a. Fonction pure : testable sans base.
fn echeances_du_contrat(c: &LigneContrat) -> Vec<Calculee> {
    let mut v = Vec::new();
    let mut ajouter = |nature: ech::Nature, d: Date, limitee: bool| {
        if let Some(date) = vers_chrono(d) {
            v.push(Calculee {
                nature,
                cle: c.id.to_string(),
                date,
                salarie: Some(c.salarie_id),
                contrat: Some(c.id),
                retrospective_limitee: limitee,
            });
        }
    };
    if let Some(du) = vers_date(c.du) {
        ajouter(ech::Nature::Dpae, ech::dpae(du), true);
        ajouter(
            ech::Nature::VisiteInformation,
            ech::visite_information(du, c.type_contrat == "alternance"),
            true,
        );
        ajouter(
            ech::Nature::EntretienParcours,
            ech::entretien_parcours(du, None),
            false,
        );
    }
    if let Some(fin) = c.essai_fin.and_then(vers_date) {
        ajouter(ech::Nature::FinEssai, fin, true);
    }
    if c.type_contrat == "cdd" {
        if let Some(au) = c.au.and_then(vers_date) {
            ajouter(ech::Nature::FinCdd, ech::fin_cdd(au), false);
        }
    }
    if let Some(anc) = vers_date(c.anciennete_du) {
        ajouter(ech::Nature::BilanHuitAns, ech::bilan_huit_ans(anc), false);
    }
    v
}

/// Signalement DSN de fin de contrat : dans les 5 jours ouvrés qui suivent la fin (service-public F23892).
fn signalement_fin_contrat(contrat: Uuid, salarie: Uuid, fin: NaiveDate) -> Option<Calculee> {
    let date = vers_date(fin)
        .map(ech::signalement_dsn)
        .and_then(vers_chrono)?;
    Some(Calculee {
        nature: ech::Nature::SignalementDsn,
        cle: contrat.to_string(),
        date,
        salarie: Some(salarie),
        contrat: Some(contrat),
        retrospective_limitee: true,
    })
}

#[derive(sqlx::FromRow)]
struct Existante {
    id: Uuid,
    nature: String,
    cle: String,
    date_echeance: NaiveDate,
    etat: String,
    contrat_id: Option<Uuid>,
}

#[derive(sqlx::FromRow)]
struct LigneTableau {
    id: Uuid,
    salarie_id: Option<Uuid>,
    matricule: Option<String>,
    contrat_id: Option<Uuid>,
    nature: String,
    date_echeance: NaiveDate,
}

impl PgEnt {
    /// Recalcule et mémorise les échéances (`rh.dossier.gerer`) pour l'établissement entier, ou pour un seul salarié
    /// (recalcul incrémental après un événement : contrat signé, avenant, fin annoncée). Idempotent.
    pub async fn rh_recalculer_echeances_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Option<Uuid>,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<RecalculEcheancesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await?;
        self.rh_recalculer_echeances_interne(etab, salarie, jour, maintenant)
            .await
    }

    /// Le calcul lui-même, sans contrôle de droit : appelé par la commande ci-dessus et par le passage de nuit.
    async fn rh_recalculer_echeances_interne(
        &self,
        etab: Uuid,
        salarie: Option<Uuid>,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<RecalculEcheancesDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Deux recalculs simultanés se suivent (sinon deux insertions du même fait).
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 6))")
            .bind(format!("{etab}:rh_echeance"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(s) = salarie {
            let existe: Option<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(s)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if existe.is_none() {
                return Err(introuvable());
            }
        }
        let contrats: Vec<LigneContrat> = sqlx::query_as(
            "SELECT id, salarie_id, type_contrat, du, au, anciennete_du, COALESCE(essai_renouvele_fin, essai_fin) AS essai_fin \
               FROM ent_rh_contrat \
              WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours') AND ($2::uuid IS NULL OR salarie_id = $2) \
              ORDER BY du, id",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut calculees: Vec<Calculee> = contrats.iter().flat_map(echeances_du_contrat).collect();
        let finis: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT id, salarie_id, fin_le FROM ent_rh_contrat \
              WHERE etablissement_id = $1 AND etat IN ('rompu', 'termine') AND fin_le IS NOT NULL \
                AND ($2::uuid IS NULL OR salarie_id = $2) ORDER BY fin_le, id",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        calculees.extend(
            finis
                .into_iter()
                .filter_map(|(id, sal, fin)| signalement_fin_contrat(id, sal, fin)),
        );
        if salarie.is_none() {
            calculees.extend(dsn_mensuelles(&mut tx, etab, jour).await?);
        }

        let existantes: Vec<Existante> = sqlx::query_as(
            "SELECT id, nature, cle, date_echeance, etat, contrat_id FROM ent_rh_echeance \
              WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR salarie_id = $2)",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let par_cle: HashMap<(String, String), &Existante> = existantes
            .iter()
            .map(|e| ((e.nature.clone(), e.cle.clone()), e))
            .collect();

        let mut r = RecalculEcheancesDto::default();
        let mut vues: HashSet<(String, String)> = HashSet::new();
        for c in &calculees {
            let cle = (c.nature.code().to_string(), c.cle.clone());
            vues.insert(cle.clone());
            match par_cle.get(&cle) {
                None => {
                    if c.retrospective_limitee && (jour - c.date).num_days() > RETROSPECTIVE_JOURS {
                        continue;
                    }
                    sqlx::query(
                        "INSERT INTO ent_rh_echeance (id, etablissement_id, salarie_id, contrat_id, nature, cle, date_echeance, calculee_le) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    )
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(c.salarie)
                    .bind(c.contrat)
                    .bind(c.nature.code())
                    .bind(&c.cle)
                    .bind(c.date)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    r.creees += 1;
                }
                Some(e) if e.etat == "faite" => {}
                Some(e) => {
                    let rouvre = e.etat == "close";
                    let deplace = e.date_echeance != c.date;
                    if rouvre || deplace {
                        sqlx::query(
                            "UPDATE ent_rh_echeance SET date_echeance = $3, etat = 'ouverte', close_motif = NULL, calculee_le = $4 \
                              WHERE etablissement_id = $1 AND id = $2",
                        )
                        .bind(etab)
                        .bind(e.id)
                        .bind(c.date)
                        .bind(maintenant)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                        if rouvre {
                            r.rouvertes += 1;
                        } else {
                            r.deplacees += 1;
                        }
                    }
                }
            }
        }
        // Fait disparu : contrat terminé, rompu, annulé, ou date plus calculée. On clôt les échéances de contrat encore ouvertes.
        for e in existantes
            .iter()
            .filter(|e| e.etat == "ouverte" && e.contrat_id.is_some())
        {
            if vues.contains(&(e.nature.clone(), e.cle.clone())) {
                continue;
            }
            let vivant: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 AND etat IN ('signe', 'en_cours'))",
            )
            .bind(etab)
            .bind(e.contrat_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_rh_echeance SET etat = 'close', close_motif = $3, calculee_le = $4 \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(e.id)
            .bind(if vivant {
                "plus_applicable"
            } else {
                "contrat_termine"
            })
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            r.closes += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Passage de nuit : les avenants arrivés à date s'appliquent, les fins annoncées se constatent, puis les
    /// échéances sont recalculées. Idempotent. L'auteur enregistré est le système (identifiant nul). Une
    /// échéance marquée « faite » ne revient pas ; rien n'est décidé ni envoyé.
    pub async fn rh_passage_nocturne(&self, maintenant: DateTime<Utc>) -> Result<u32, EntDbError> {
        let mut traites = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("paie_rh_echeances"),
        )
        .await
        .map_err(db)?
        {
            let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
                .bind(etab)
                .bind(maintenant)
                .fetch_one(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
                .await
                .map_err(db)?;
            let r: Result<(), EntDbError> = async {
                self.rh_actualiser_contrats_interne(etab, Uuid::nil(), jour, maintenant)
                    .await?;
                self.rh_recalculer_echeances_interne(etab, None, jour, maintenant)
                    .await?;
                Ok(())
            }
            .await;
            match r {
                Ok(()) => traites += 1,
                Err(e) => tracing::warn!(etablissement = %etab, "échéances du personnel : {e}"),
            }
        }
        Ok(traites)
    }

    /// Tableau des échéances ouvertes (`rh.echeances.lire`) : dépassées d'abord, puis par date ; ne garde que ce qui est
    /// dépassé, du jour ou à moins de `horizon_jours` jours (RHP-199).
    pub async fn rh_tableau_echeances_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: NaiveDate,
        horizon_jours: i64,
    ) -> Result<Vec<EcheanceSuiviDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEcheancesLire)
            .await?;
        if !(0..=730).contains(&horizon_jours) {
            return Err(refus("horizon de 0 à 730 jours"));
        }
        let aujourdhui = vers_date(jour).ok_or_else(|| refus("date invalide"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<LigneTableau> = sqlx::query_as(
            "SELECT e.id, e.salarie_id, s.matricule, e.contrat_id, e.nature, e.date_echeance \
               FROM ent_rh_echeance e \
               LEFT JOIN ent_rh_salarie s ON s.etablissement_id = e.etablissement_id AND s.id = e.salarie_id \
              WHERE e.etablissement_id = $1 AND e.etat = 'ouverte' ORDER BY e.date_echeance, e.nature, e.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let par_id: HashMap<String, &LigneTableau> =
            lignes.iter().map(|l| (l.id.to_string(), l)).collect();
        let entrees: Vec<ech::Echeance> = lignes
            .iter()
            .filter_map(|l| {
                Some(ech::Echeance {
                    nature: nature_de_code(&l.nature)?,
                    date: vers_date(l.date_echeance)?,
                    // Jeton interne : l'identifiant de la ligne sert de clé de retour, il ne sort pas tel quel.
                    salarie: Some(l.id.to_string()),
                })
            })
            .collect();
        Ok(ech::tableau(entrees, aujourdhui, horizon_jours)
            .into_iter()
            .filter_map(|(e, niveau)| {
                let l = par_id.get(e.salarie.as_deref()?)?;
                Some(EcheanceSuiviDto {
                    id: l.id,
                    salarie_id: l.salarie_id,
                    matricule: l.matricule.clone(),
                    contrat_id: l.contrat_id,
                    nature: l.nature.clone(),
                    le: l.date_echeance,
                    niveau: code_niveau(niveau).to_string(),
                    jours_restants: i32::try_from((l.date_echeance - jour).num_days()).unwrap_or(0),
                })
            })
            .collect())
    }

    /// Marque une échéance « faite » (`rh.dossier.gerer`) avec sa preuve. Définitif. Jamais sur sa propre échéance.
    pub async fn rh_echeance_faite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &MarquerFaiteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EcheanceFaiteDto, EntDbError> {
        // La personne à qui l'échéance est déléguée (RHP-275) la traite sans le droit général.
        if let Err(e) = self
            .fin_exiger(etab, actor, role, Action::RhDossierGerer)
            .await
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let confiee: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_rh_echeance WHERE etablissement_id = $1 AND id = $2 AND delegue_a_user_id = $3)",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            if !confiee {
                return Err(e);
            }
        }
        let note = s
            .preuve_note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty());
        if note.is_none() && s.preuve_document_id.is_none() {
            return Err(refus("une preuve est obligatoire (note ou document)"));
        }
        if let Some(n) = note {
            if n.chars().count() < 3 || n.chars().count() > 300 || n.chars().any(char::is_control) {
                return Err(refus("note de preuve de 3 à 300 caractères"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(String, Option<Uuid>)> = sqlx::query_as(
            "SELECT etat, salarie_id FROM ent_rh_echeance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((etat, salarie)) = ligne else {
            return Err(introuvable());
        };
        if etat != "ouverte" {
            return Err(conflit("cette échéance n'est plus ouverte"));
        }
        if let Some(sal) = salarie {
            let propre = crate::paie_rh3b::est_soi_meme(&mut tx, etab, sal, actor).await?;
            if propre {
                return Err(EntDbError::Forbidden);
            }
        }
        sqlx::query(
            "UPDATE ent_rh_echeance SET etat = 'faite', faite_le = $3, faite_par_user_id = $4, preuve_note = $5, preuve_document_id = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(actor)
        .bind(note)
        .bind(s.preuve_document_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => {
                refus("document de preuve inconnu")
            }
            e => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(EcheanceFaiteDto {
            id,
            faite_le: maintenant,
        })
    }
}

/// DSN mensuelle du mois précédent (déposée ce mois-ci) et du mois courant (déposée le mois suivant). [NV] Le seuil de 50
/// salariés se lit sur les salariés ayant un contrat signé en cours ; la paie n'est jamais « décalée » ici.
async fn dsn_mensuelles(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Calculee>, EntDbError> {
    let effectif: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT salarie_id) FROM ent_rh_contrat WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours')",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if effectif == 0 {
        return Ok(Vec::new());
    }
    let (a, m) = (jour.year(), u8::try_from(jour.month()).unwrap_or(1));
    let precedent = if m == 1 { (a - 1, 12) } else { (a, m - 1) };
    let mut v = Vec::new();
    for (annee, mois) in [precedent, (a, m)] {
        if let Some(d) =
            ech::dsn_mensuelle(annee, mois, effectif >= 50, false).and_then(vers_chrono)
        {
            v.push(Calculee {
                nature: ech::Nature::DsnMensuelle,
                cle: format!("{annee:04}-{mois:02}"),
                date: d,
                salarie: None,
                contrat: None,
                retrospective_limitee: false,
            });
        }
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    fn contrat(
        type_contrat: &str,
        au: Option<NaiveDate>,
        essai: Option<NaiveDate>,
    ) -> LigneContrat {
        LigneContrat {
            id: Uuid::nil(),
            salarie_id: Uuid::nil(),
            type_contrat: type_contrat.into(),
            du: d(2026, 9, 1),
            au,
            anciennete_du: d(2026, 9, 1),
            essai_fin: essai,
        }
    }

    fn natures(v: &[Calculee]) -> Vec<&'static str> {
        v.iter().map(|c| c.nature.code()).collect()
    }

    #[test]
    fn fin_de_contrat_appelle_un_signalement_sous_cinq_jours_ouvres() {
        // Fin le jeudi 31 décembre 2026 ; le 1er janvier est férié : 4, 5, 6, 7 et 8 janvier.
        let c = signalement_fin_contrat(Uuid::nil(), Uuid::nil(), d(2026, 12, 31)).unwrap();
        assert_eq!(c.nature.code(), "signalement_dsn");
        assert_eq!(c.date, d(2027, 1, 8));
    }

    #[test]
    fn cdi_sans_essai() {
        let v = echeances_du_contrat(&contrat("cdi", None, None));
        assert_eq!(
            natures(&v),
            ["dpae", "visite", "entretien_parcours", "bilan_8_ans"]
        );
        let dpae = v.iter().find(|c| c.nature.code() == "dpae").unwrap();
        assert_eq!(dpae.date, d(2026, 8, 31));
        let bilan = v.iter().find(|c| c.nature.code() == "bilan_8_ans").unwrap();
        assert_eq!(bilan.date, d(2034, 9, 1));
    }

    #[test]
    fn cdd_avec_essai_et_apprenti() {
        let v = echeances_du_contrat(&contrat("cdd", Some(d(2027, 6, 30)), Some(d(2026, 9, 30))));
        assert!(natures(&v).contains(&"fin_cdd") && natures(&v).contains(&"fin_essai"));
        let visite = v.iter().find(|c| c.nature.code() == "visite").unwrap();
        assert_eq!(visite.date, d(2026, 12, 1));
        // Alternance : visite à 2 mois.
        let v = echeances_du_contrat(&contrat("alternance", None, None));
        let visite = v.iter().find(|c| c.nature.code() == "visite").unwrap();
        assert_eq!(visite.date, d(2026, 11, 1));
    }

    #[test]
    fn conversion_de_dates_aller_retour() {
        let x = d(2028, 2, 29);
        assert_eq!(vers_chrono(vers_date(x).unwrap()), Some(x));
        assert!(nature_de_code("dpae").is_some() && nature_de_code("inconnue").is_none());
    }
}
