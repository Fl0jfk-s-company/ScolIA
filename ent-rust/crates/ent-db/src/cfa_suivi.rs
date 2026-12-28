//! Socle 51 : **récapitulatif d'assiduité à l'employeur** (lot PBA6 ; R-PBA12, R-PBA13, R-PBA41), apprentis sans employeur,
//! **réclamations** (lot PBA12) et **exports de travail** SIFA et bilan pédagogique et financier. Rien n'est envoyé par ScolIA :
//! l'employeur lit le récapitulatif validé par son lien, les exports sont vérifiés et déclarés par une personne.

use crate::cahier_c3::decouper_jeton;
use crate::cfa_financement::{contrat_fin, euros, heures_conn};
use crate::internat_nuit::{conflit, db, refus};
use crate::postbac_pba7::lieux_sur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use domain_eleve::csv_travail::cellule_csv;
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneRecap {
    pub jour: NaiveDate,
    pub periode: String,
    pub minutes_manquees: i32,
    pub justifiee: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recap {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub valide_le: Option<DateTime<Utc>>,
    pub validable_le: DateTime<Utc>,
    pub signalement: Option<String>,
    pub lignes: Vec<LigneRecap>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Reclamation {
    pub id: Uuid,
    pub recue_le: NaiveDate,
    pub origine: String,
    pub objet: String,
    pub traitement: Option<String>,
    pub close_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ApprentiSansEmployeur {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub depuis: NaiveDate,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

async fn lire_recaps(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    contrat: Uuid,
    valides_seulement: bool,
) -> Result<Vec<Recap>, EntDbError> {
    let l: Vec<(Uuid, NaiveDate, NaiveDate, Option<DateTime<Utc>>, DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT r.id, r.du, r.au, r.valide_le, \
                r.prepare_le + make_interval(hours => COALESCE((SELECT delai_recap_heures FROM ent_opco_reglage g WHERE g.etablissement_id = $1), 24)), \
                r.signalement \
           FROM ent_apprentissage_recap r WHERE r.etablissement_id = $1 AND r.contrat_id = $2 AND (NOT $3 OR r.valide_le IS NOT NULL) \
          ORDER BY r.du DESC LIMIT 60",
    )
    .bind(etab)
    .bind(contrat)
    .bind(valides_seulement)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut v = Vec::with_capacity(l.len());
    for (id, du, au, valide_le, validable_le, signalement) in l {
        let lignes = sqlx::query_as(
            "SELECT jour, periode, minutes_manquees, justifiee FROM ent_apprentissage_recap_ligne \
              WHERE etablissement_id = $1 AND recap_id = $2 ORDER BY jour, periode DESC",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        v.push(Recap {
            id,
            contrat_id: contrat,
            du,
            au,
            valide_le,
            validable_le,
            signalement,
            lignes,
        });
    }
    Ok(v)
}

fn csv(lignes: &[Vec<String>]) -> String {
    lignes
        .iter()
        .map(|l| {
            l.iter()
                .map(|c| cellule_csv(c))
                .collect::<Vec<_>>()
                .join(";")
                + "\r\n"
        })
        .collect()
}

impl PgEnt {
    async fn cfa_suivi_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageContrats)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Prépare (ou refait, tant qu'il n'est pas validé) le récapitulatif d'une semaine écoulée : absences des jours en centre,
    /// sans motif.
    pub async fn recap_preparer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        lundi: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        if lundi.weekday() != Weekday::Mon {
            return Err(refus("la semaine commence un lundi"));
        }
        let au = lundi + Duration::days(6);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = contrat_fin(&mut tx, etab, contrat).await?;
        if au < c.debut || lundi > c.dernier_jour() {
            return Err(refus("semaine hors de la vie du contrat"));
        }
        let (aujourdhui,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if lundi > aujourdhui {
            return Err(refus("la semaine n'a pas commencé"));
        }
        let existant: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT id, valide_le IS NOT NULL FROM ent_apprentissage_recap WHERE etablissement_id = $1 AND contrat_id = $2 AND du = $3",
        )
        .bind(etab)
        .bind(contrat)
        .bind(lundi)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existant {
            Some((_, true)) => {
                return Err(conflit("le récapitulatif de cette semaine est déjà validé"))
            }
            Some((id, false)) => {
                sqlx::query("DELETE FROM ent_apprentissage_recap_ligne WHERE etablissement_id = $1 AND recap_id = $2")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                sqlx::query(
                    "UPDATE ent_apprentissage_recap SET prepare_le = now(), prepare_par_user_id = $3, signalement = NULL, signale_le = NULL \
                      WHERE etablissement_id = $1 AND id = $2",
                )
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
                sqlx::query(
                    "INSERT INTO ent_apprentissage_recap (id, etablissement_id, contrat_id, du, au, prepare_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)",
                )
                .bind(id)
                .bind(etab)
                .bind(contrat)
                .bind(lundi)
                .bind(au)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        let centre: Vec<NaiveDate> = lieux_sur(
            &mut tx,
            etab,
            c.eleve_id,
            lundi.max(c.debut),
            au.min(c.dernier_jour()),
        )
        .await?
        .into_iter()
        .filter(|(_, l)| l == "centre")
        .map(|(j, _)| j)
        .collect();
        sqlx::query(
            "INSERT INTO ent_apprentissage_recap_ligne (id, etablissement_id, recap_id, jour, periode, minutes_manquees, justifiee) \
             SELECT gen_random_uuid(), $1, $2, jour, periode, minutes_manquees, minutes_non_justifiees = 0 FROM ent_asd_demi_journee \
              WHERE etablissement_id = $1 AND eleve_id = $3 AND jour = ANY($4) AND minutes_manquees > 0",
        )
        .bind(etab)
        .bind(id)
        .bind(c.eleve_id)
        .bind(&centre)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Valide : l'employeur peut alors le lire par son lien. L'apprenti doit avoir eu le délai d'aperçu, et un signalement oblige à
    /// refaire le récapitulatif après correction.
    pub async fn recap_valider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        recap: Uuid,
    ) -> Result<(), EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(bool, bool, bool)> = sqlx::query_as(
            "SELECT valide_le IS NOT NULL, signale_le IS NOT NULL, \
                    now() >= prepare_le + make_interval(hours => COALESCE((SELECT delai_recap_heures FROM ent_opco_reglage g WHERE g.etablissement_id = $1), 24)) \
               FROM ent_apprentissage_recap WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(recap)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (valide, signale, mur) = l.ok_or_else(introuvable)?;
        if valide {
            return Err(conflit("récapitulatif déjà validé"));
        }
        if signale {
            return Err(conflit(
                "l'apprenti a signalé une erreur : corrigez l'appel puis préparez à nouveau",
            ));
        }
        if !mur {
            return Err(conflit("l'apprenti dispose encore de son délai d'aperçu"));
        }
        sqlx::query("UPDATE ent_apprentissage_recap SET valide_le = now(), valide_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(recap)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn recaps_contrat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<Recap>, EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        lire_recaps(&mut tx, etab, contrat, false).await
    }

    /// R-PBA13 : l'apprenti voit tout ce qui part, avant et après validation.
    pub async fn mes_recaps(&self, etab: Uuid, user: Uuid) -> Result<Vec<Recap>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let contrats: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT c.id FROM ent_apprentissage_contrat c JOIN ent_eleve_compte ec ON ec.etablissement_id = c.etablissement_id \
                AND ec.eleve_id = c.eleve_id WHERE c.etablissement_id = $1 AND ec.user_id = $2 ORDER BY c.debut DESC, c.id",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for (c,) in contrats {
            v.extend(lire_recaps(&mut tx, etab, c, false).await?);
        }
        Ok(v)
    }

    pub async fn mon_recap_signaler(
        &self,
        etab: Uuid,
        user: Uuid,
        recap: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > 500 {
            return Err(refus("décrivez l'erreur en 500 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_apprentissage_recap r SET signalement = $4, signale_le = now() WHERE r.etablissement_id = $1 AND r.id = $2 \
               AND r.valide_le IS NULL AND EXISTS (SELECT 1 FROM ent_apprentissage_contrat c JOIN ent_eleve_compte ec \
                 ON ec.etablissement_id = c.etablissement_id AND ec.eleve_id = c.eleve_id \
                 WHERE c.etablissement_id = $1 AND c.id = r.contrat_id AND ec.user_id = $3)",
        )
        .bind(etab)
        .bind(recap)
        .bind(user)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le maître d'apprentissage lit, par son lien, les récapitulatifs **validés** de son apprenti.
    pub async fn lien_recaps(&self, jeton: &str) -> Result<Vec<Recap>, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .lien_resoudre(&mut tx, etab, secret, "assiduite")
            .await?;
        let v = lire_recaps(&mut tx, l.etab, l.contrat, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-269 : apprentis en formation sans employeur (statut daté au jour), à accompagner.
    pub async fn apprentis_sans_employeur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ApprentiSansEmployeur>, EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        let lignes: Vec<ApprentiSansEmployeur> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_as(
                "SELECT s.eleve_id, e.nom, e.prenom, s.du AS depuis FROM ent_eleve_statut s \
                   JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id \
                  WHERE s.etablissement_id = $1 AND s.statut = 'apprenti_sans_contrat' AND s.du <= ent_aujourdhui_etab($1, now()) \
                    AND (s.au IS NULL OR s.au > ent_aujourdhui_etab($1, now())) ORDER BY s.du, e.nom, e.prenom",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let mut v = Vec::with_capacity(lignes.len());
        for l in lignes {
            if self
                .exiger_eleve_visible(etab, acteur, role, l.eleve_id)
                .await
                .is_ok()
            {
                v.push(l);
            }
        }
        Ok(v)
    }

    pub async fn reclamation_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        recue_le: NaiveDate,
        origine: &str,
        objet: &str,
    ) -> Result<Uuid, EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        let objet = objet.trim();
        if !["apprenti", "employeur", "famille", "autre"].contains(&origine)
            || objet.is_empty()
            || objet.chars().count() > 1000
        {
            return Err(refus(
                "origine connue et objet de 1 à 1000 caractères requis",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_cfa_reclamation (id, etablissement_id, recue_le, origine, objet, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(recue_le)
            .bind(origine)
            .bind(objet)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Note la réponse apportée ; avec `close_le`, la réclamation est close (elle ne se rouvre pas).
    pub async fn reclamation_traiter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        traitement: &str,
        close_le: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        let traitement = traitement.trim();
        if traitement.is_empty() || traitement.chars().count() > 2000 {
            return Err(refus("réponse de 1 à 2000 caractères requise"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cfa_reclamation SET traitement = $3, close_le = $4 WHERE etablissement_id = $1 AND id = $2 AND close_le IS NULL \
               AND ($4::date IS NULL OR $4 >= recue_le)",
        )
        .bind(etab)
        .bind(id)
        .bind(traitement)
        .bind(close_le)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "réclamation introuvable, déjà close, ou close avant sa réception",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn reclamations(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Reclamation>, EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, recue_le, origine, objet, traitement, close_le FROM ent_cfa_reclamation WHERE etablissement_id = $1 \
              ORDER BY (close_le IS NOT NULL), recue_le DESC, id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// PBA-254 : fichier de travail SIFA, les apprentis des contrats ScolIA en cours au 31 décembre.
    pub async fn export_sifa(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: i32,
    ) -> Result<String, EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        let au31 = NaiveDate::from_ymd_opt(annee, 12, 31)
            .filter(|_| (2020..=2100).contains(&annee))
            .ok_or_else(|| refus("année invalide"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, Option<NaiveDate>, Option<String>, Option<String>, String, Option<String>, String, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT e.nom, e.prenom, e.date_naissance, e.sexe, e.ine, c.diplome_code, c.rncp_code, c.siret_execution, c.debut, c.fin \
               FROM ent_apprentissage_contrat c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id \
              WHERE c.etablissement_id = $1 AND c.source = 'scolia' AND c.debut <= $2 AND c.fin >= $2 \
                AND c.etat IN ('signe', 'transmis_opco', 'depose', 'en_cours') ORDER BY e.nom, e.prenom, c.id",
        )
        .bind(etab)
        .bind(au31)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = vec![[
            "nom",
            "prenom",
            "date_naissance",
            "sexe",
            "ine",
            "diplome",
            "rncp",
            "siret_employeur",
            "debut",
            "fin",
        ]
        .map(String::from)
        .to_vec()];
        for (nom, prenom, naissance, sexe, ine, diplome, rncp, siret, debut, fin) in l {
            v.push(vec![
                nom,
                prenom,
                naissance.map(|d| d.to_string()).unwrap_or_default(),
                sexe.unwrap_or_default(),
                ine.unwrap_or_default(),
                diplome,
                rncp.unwrap_or_default(),
                siret,
                debut.to_string(),
                fin.to_string(),
            ]);
        }
        Ok(csv(&v))
    }

    /// PBA-253 : fichier de travail du bilan pédagogique et financier d'une année civile (contrats ScolIA), sans donnée nominative.
    pub async fn export_bpf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: i32,
    ) -> Result<String, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageFinancement)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let (Some(du), Some(au)) = (
            NaiveDate::from_ymd_opt(annee, 1, 1),
            NaiveDate::from_ymd_opt(annee, 12, 31),
        ) else {
            return Err(refus("année invalide"));
        };
        if !(2020..=2100).contains(&annee) {
            return Err(refus("année invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (aujourdhui,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let contrats: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND source = 'scolia' AND debut <= $3 AND fin >= $2 \
               AND etat NOT IN ('projet', 'refuse_depot') ORDER BY id",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (mut apprentis, mut minutes) = (std::collections::BTreeSet::new(), 0i64);
        for (id,) in &contrats {
            let c = contrat_fin(&mut tx, etab, *id).await?;
            let (d, f) = (du.max(c.debut), au.min(c.dernier_jour()).min(aujourdhui));
            if d <= au.min(c.dernier_jour()) {
                apprentis.insert(c.eleve_id);
            }
            minutes += heures_conn(&mut tx, etab, c.eleve_id, d, f)
                .await?
                .minutes_realisees;
        }
        let montants: Vec<(String, i64)> = sqlx::query_as(
            "SELECT f.destinataire, COALESCE(SUM(s.montant_centimes), 0)::bigint FROM ent_opco_facture_suivi s \
               JOIN ent_opco_facture f ON f.etablissement_id = s.etablissement_id AND f.id = s.facture_id \
              WHERE s.etablissement_id = $1 AND s.nature = 'encaissement' AND s.le BETWEEN $2 AND $3 GROUP BY f.destinataire",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (taxe,): (i64,) = sqlx::query_as(
            "SELECT COALESCE(SUM(montant_recu_centimes), 0)::bigint FROM ent_taxe_apprentissage_versement WHERE etablissement_id = $1 AND recu_le BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let de = |d: &str| montants.iter().find(|m| m.0 == d).map_or(0, |m| m.1);
        let ligne = |a: &str, b: String| vec![a.to_string(), b];
        Ok(csv(&[
            ligne("rubrique", annee.to_string()),
            ligne("apprentis", apprentis.len().to_string()),
            ligne("contrats", contrats.len().to_string()),
            ligne(
                "heures_stagiaires_realisees",
                format!("{},{:02}", minutes / 60, (minutes % 60) * 100 / 60),
            ),
            ligne("produits_opco_encaisses", euros(de("opco"))),
            ligne("produits_employeurs_encaisses", euros(de("employeur"))),
            ligne("taxe_apprentissage_recue", euros(taxe)),
        ]))
    }
}
