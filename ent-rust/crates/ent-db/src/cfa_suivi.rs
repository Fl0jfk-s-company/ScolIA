//! Socle 51 : **récapitulatif d'assiduité à l'employeur** (lot PBA6 ; R-PBA12, R-PBA13, R-PBA41), apprentis sans employeur,
//! **réclamations** (lot PBA12) et **exports de travail** SIFA et bilan pédagogique et financier. Rien n'est envoyé par ScolIA :
//! l'employeur lit le récapitulatif validé par son lien, les exports sont vérifiés et déclarés par une personne.

use crate::cahier_c3::decouper_jeton;
use crate::cfa_financement::{contrat_fin, contrat_lu, euros, heures_conn};
use crate::internat_nuit::{conflit, db, refus};
use crate::postbac_pba7::lieux_sur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages_pdf::{rendre, Bloc};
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

/// Ce qui identifie le suivi pour le maître d'apprentissage : son apprenti et l'établissement, rien de plus.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct AccueilMaitre {
    pub etablissement: String,
    pub apprenti: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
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
    /// Contrat ScolIA rompu avec maintien en formation demandé : son dernier jour.
    #[sqlx(default)]
    pub maintien_jusqu_au: Option<NaiveDate>,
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
           FROM ent_apprentissage_recap r WHERE r.etablissement_id = $1 AND r.contrat_id = $2 AND (NOT $3 OR (r.valide_le IS NOT NULL \
                AND NOT EXISTS (SELECT 1 FROM ent_apprentissage_recap n WHERE n.etablissement_id = $1 AND n.contrat_id = $2 \
                    AND n.du = r.du AND n.version > r.version AND n.valide_le IS NOT NULL))) \
          ORDER BY r.du DESC, r.version DESC LIMIT 60",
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

    /// Le contrat d'un apprenti protégé est « introuvable » pour qui ne voit pas sa fiche.
    pub(crate) async fn cfa_contrat_visible(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<(), EntDbError> {
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(conn, etab, acteur, role, eleve)
            .await
    }

    /// Même règle à partir d'une pièce du contrat (visite, entretien, alerte, maître, lien, récapitulatif). Une pièce inconnue
    /// garde la réponse propre à chaque geste.
    pub(crate) async fn cfa_piece_visible(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        table: &'static str,
        piece: Uuid,
    ) -> Result<(), EntDbError> {
        let contrat: Option<Uuid> = sqlx::query_scalar(&format!(
            "SELECT contrat_id FROM {table} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(piece)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        match contrat {
            Some(c) => self.cfa_contrat_visible(conn, etab, acteur, role, c).await,
            None => Ok(()),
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
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c = contrat_fin(&mut tx, etab, contrat).await?;
        if au < c.debut || lundi > c.dernier_jour() {
            return Err(refus("semaine hors de la vie du contrat"));
        }
        let (aujourdhui,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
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
        // CPB-62 : les jours de fermeture du centre ne figurent pas dans le récapitulatif.
        let fermes: Vec<NaiveDate> = sqlx::query_scalar(
            "SELECT j::date FROM unnest($3::date[]) AS j WHERE EXISTS (SELECT 1 FROM ent_apprentissage_info_employeur i \
              WHERE i.etablissement_id = $1 AND i.contrat_id = $2 AND i.nature = 'fermeture' AND j BETWEEN i.du AND i.au)",
        )
        .bind(etab)
        .bind(contrat)
        .bind(&centre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let centre: Vec<NaiveDate> = centre.into_iter().filter(|j| !fermes.contains(j)).collect();
        // Un récapitulatif fige la semaine : elle doit être écoulée, sinon les absences suivantes ne partiraient jamais.
        if centre.iter().max().copied().unwrap_or(au) >= aujourdhui {
            return Err(refus("la semaine n'est pas écoulée"));
        }
        let existant: Option<(Uuid, bool, i32)> = sqlx::query_as(
            "SELECT id, valide_le IS NOT NULL, version FROM ent_apprentissage_recap \
              WHERE etablissement_id = $1 AND contrat_id = $2 AND du = $3 ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(contrat)
        .bind(lundi)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (id, version) = match existant {
            Some((id, false, _)) => (id, None),
            Some((valide, true, v)) => {
                // Une semaine validée ne se refait que si l'appel a changé depuis : c'est alors un rectificatif.
                let (change,): (bool,) = sqlx::query_as(
                    "WITH actuel AS (SELECT jour, periode, minutes_manquees, minutes_non_justifiees = 0 AS justifiee \
                        FROM ent_asd_demi_journee WHERE etablissement_id = $1 AND eleve_id = $3 AND jour = ANY($4) AND minutes_manquees > 0), \
                      fige AS (SELECT jour, periode, minutes_manquees, justifiee FROM ent_apprentissage_recap_ligne \
                        WHERE etablissement_id = $1 AND recap_id = $2) \
                     SELECT EXISTS ((SELECT * FROM actuel EXCEPT SELECT * FROM fige) UNION ALL (SELECT * FROM fige EXCEPT SELECT * FROM actuel))",
                )
                .bind(etab)
                .bind(valide)
                .bind(c.eleve_id)
                .bind(&centre)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !change {
                    return Err(conflit("le récapitulatif de cette semaine est déjà validé"));
                }
                (Uuid::new_v4(), Some(v + 1))
            }
            None => (Uuid::new_v4(), Some(1)),
        };
        if let Some(version) = version {
            sqlx::query(
                "INSERT INTO ent_apprentissage_recap (id, etablissement_id, contrat_id, du, au, prepare_par_user_id, version) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(id)
            .bind(etab)
            .bind(contrat)
            .bind(lundi)
            .bind(au)
            .bind(acteur)
            .bind(version)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        } else {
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
        }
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
        self.cfa_piece_visible(
            &mut tx,
            etab,
            acteur,
            role,
            "ent_apprentissage_recap",
            recap,
        )
        .await?;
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
        crate::cfa_employeur::informer_titulaires_recap(&mut tx, etab, recap).await?;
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
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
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

    /// Ce que le lien ouvre : l'apprenti, l'établissement et les dates du contrat.
    pub async fn lien_accueil(&self, jeton: &str) -> Result<AccueilMaitre, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self.lien_resoudre(&mut tx, etab, secret, "contrat").await?;
        let v = sqlx::query_as(
            "SELECT COALESCE((SELECT nom FROM ent_etablissement WHERE id = $1), 'Organisme de formation') AS etablissement, \
                    el.prenom || ' ' || el.nom AS apprenti, c.debut, c.fin \
               FROM ent_apprentissage_contrat c \
               JOIN ent_eleve el ON el.etablissement_id = c.etablissement_id AND el.id = c.eleve_id \
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(l.etab)
        .bind(l.contrat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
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
        for mut l in lignes {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let maintenus: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT m.contrat_id FROM ent_apprentissage_maintien m JOIN ent_apprentissage_contrat c \
                    ON c.etablissement_id = m.etablissement_id AND c.id = m.contrat_id \
                  WHERE m.etablissement_id = $1 AND c.eleve_id = $2",
            )
            .bind(etab)
            .bind(l.eleve_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (contrat,) in maintenus {
                let fin = contrat_lu(&mut tx, etab, contrat).await?.maintien_au();
                l.maintien_jusqu_au = l.maintien_jusqu_au.max(fin);
            }
            drop(tx);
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

    /// PBA-270 : attestation de présence en entreprise, préremplie d'après l'alternance, que l'employeur vérifie et signe.
    pub async fn attestation_presence_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.cfa_suivi_exiger(etab, acteur, role).await?;
        let c = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            contrat_lu(&mut tx, etab, contrat).await?
        };
        self.exiger_eleve_visible(etab, acteur, role, c.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let au = c.aujourdhui.min(c.dernier_jour());
        if au < c.debut {
            return Err(refus("le contrat n'a pas commencé"));
        }
        let mut jours = Vec::new();
        let mut du = c.debut;
        while du <= au {
            let fin = (du + Duration::days(1199)).min(au);
            jours.extend(
                lieux_sur(&mut tx, etab, c.eleve_id, du, fin)
                    .await?
                    .into_iter()
                    .filter(|(_, l)| l == "entreprise")
                    .map(|(j, _)| j),
            );
            du = fin + Duration::days(1);
        }
        let (apprenti, employeur): (String, String) = sqlx::query_as(
            "SELECT el.prenom || ' ' || el.nom, e.raison_sociale FROM ent_apprentissage_contrat c \
               JOIN ent_eleve el ON el.etablissement_id = c.etablissement_id AND el.id = c.eleve_id \
               JOIN ent_entreprise e ON e.etablissement_id = c.etablissement_id AND e.id = c.employeur_entreprise_id \
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let blocs = vec![
            Bloc::Titre("Attestation de présence en entreprise".into()),
            Bloc::Paragraphe(format!("Employeur : {employeur}")),
            Bloc::Paragraphe(format!("Apprenti : {apprenti}")),
            Bloc::Paragraphe(format!(
                "Du {} au {}",
                c.debut.format("%d/%m/%Y"),
                au.format("%d/%m/%Y")
            )),
            Bloc::Espace,
            Bloc::Ligne {
                gauche: "Jours prévus en entreprise d'après le calendrier".into(),
                droite: jours.len().to_string(),
                gras: true,
            },
            Bloc::Paragraphe("Jours d'absence à retirer (à compléter par l'employeur) :".into()),
            Bloc::Espace,
            Bloc::Paragraphe("Fait le                 Signature et cachet de l'employeur :".into()),
        ];
        Ok(rendre("Attestation de présence en entreprise", &blocs))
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
        let (future,): (bool,) = sqlx::query_as("SELECT $2::date > ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .bind(recue_le)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if future {
            return Err(refus("la réception ne peut pas être dans le futur"));
        }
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
        type LigneSifa = (
            Uuid,
            String,
            String,
            Option<NaiveDate>,
            Option<String>,
            Option<String>,
            String,
            Option<String>,
            String,
            NaiveDate,
            NaiveDate,
        );
        let l: Vec<LigneSifa> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.date_naissance, e.sexe, e.ine, c.diplome_code, c.rncp_code, c.siret_execution, c.debut, c.fin \
               FROM ent_apprentissage_contrat c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id \
              WHERE c.etablissement_id = $1 AND c.source = 'scolia' AND c.debut <= $2 AND c.fin >= $2 \
                AND c.etat NOT IN ('projet', 'refuse_depot') \
                AND NOT EXISTS (SELECT 1 FROM ent_apprentissage_contrat_fait f WHERE f.etablissement_id = c.etablissement_id \
                    AND f.contrat_id = c.id AND f.nature = 'rupture' AND f.date_effet <= $2) ORDER BY e.nom, e.prenom, c.id",
        )
        .bind(etab)
        .bind(au31)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        drop(tx);
        // Un fichier officiel ne part pas incomplet en silence : qui voit tous les dossiers l'établit.
        if !caches.is_empty() {
            return Err(conflit(
                "ce fichier contient un dossier à accès restreint : la direction doit l'établir",
            ));
        }
        self.tracer_consultation(
            etab,
            acteur,
            role,
            None,
            "export_sifa",
            &format!("Fichier de travail SIFA {annee} ({} apprentis)", l.len()),
            false,
        )
        .await?;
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
        for (_, nom, prenom, naissance, sexe, ine, diplome, rncp, siret, debut, fin) in l {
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
        let (mut apprentis, mut nb_contrats, mut minutes) =
            (std::collections::BTreeSet::new(), 0usize, 0i64);
        for (id,) in &contrats {
            let c = contrat_lu(&mut tx, etab, *id).await?;
            let (d, f) = (
                du.max(c.debut),
                au.min(c.dernier_jour_formation()).min(aujourdhui),
            );
            // Rompu avant l'année : ni apprenti, ni contrat, ni heure de l'année.
            if d > au.min(c.dernier_jour_formation()) {
                continue;
            }
            apprentis.insert(c.eleve_id);
            nb_contrats += 1;
            minutes += heures_conn(&mut tx, etab, c.eleve_id, d, f)
                .await?
                .minutes_realisees;
        }
        let montants: Vec<(String, i64)> = sqlx::query_as(
            "SELECT f.destinataire, COALESCE(SUM(CASE WHEN s.nature = 'encaissement_annule' THEN -s.montant_centimes ELSE s.montant_centimes END), 0)::bigint FROM ent_opco_facture_suivi s \
               JOIN ent_opco_facture f ON f.etablissement_id = s.etablissement_id AND f.id = s.facture_id \
              WHERE s.etablissement_id = $1 AND s.nature IN ('encaissement', 'encaissement_annule') AND s.le BETWEEN $2 AND $3 GROUP BY f.destinataire",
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
            ligne("contrats", nb_contrats.to_string()),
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
