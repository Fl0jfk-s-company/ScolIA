//! Socle 51, lot PBA12 (suite) : rappel de campagne SOLTéA (PBA-256), courrier de campagne aux entreprises partenaires sans
//! donnée d'apprenant (PBA-258) et lettre de remerciement d'un versement (PBA-259). Rien n'est envoyé par ScolIA.

use crate::internat_nuit::{db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages_pdf::{rendre, Bloc};
use chrono::{Datelike, NaiveDate};
use domain_eleve::csv_travail::cellule_csv;
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

/// Lettre de campagne proposée quand l'établissement n'en écrit pas une.
const LETTRE_PAR_DEFAUT: &str =
    "Madame, Monsieur, nous vous invitons à désigner notre établissement pour la part libératoire \
de votre taxe d'apprentissage sur la plateforme SOLTéA. Nous vous remercions de votre soutien.";

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

async fn nom_etablissement(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
) -> Result<String, EntDbError> {
    sqlx::query_scalar(
        "SELECT COALESCE((SELECT nom FROM ent_etablissement WHERE id = $1), 'Établissement')",
    )
    .bind(etab)
    .fetch_one(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    async fn pba12_suite_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacUnites)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Règle la date du rappel de la campagne `campagne`.
    pub async fn taxe_rappel_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: i16,
        rappel_le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.pba12_suite_exiger(etab, acteur, role).await?;
        if rappel_le.year() != i32::from(campagne) {
            return Err(refus("le rappel tombe dans l'année de la campagne"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_taxe_apprentissage_habilitation SET rappel_le = $3 WHERE etablissement_id = $1 AND campagne = $2",
        )
        .bind(etab)
        .bind(campagne)
        .bind(rappel_le)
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

    /// PBA-256 : avise une fois la direction de la campagne de l'année, à la date réglée. Passage quotidien.
    pub(crate) async fn taxe_rappel_passage(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let annee = i16::try_from(jour.year()).unwrap_or_default();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_taxe_apprentissage_habilitation WHERE etablissement_id = $1 AND campagne = $2
               AND statut <> 'refusee' AND $3 >= COALESCE(rappel_le, make_date($2, 4, 1))",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(id) = campagne else { return Ok(0) };
        let comptes = crate::acces_controle::comptes_avec_action(
            self,
            &mut tx,
            etab,
            jour,
            Action::PostbacUnites,
        )
        .await?;
        let corps = format!(
            "Campagne {annee} : vérifiez l'habilitation, prévenez les entreprises partenaires et suivez les versements annoncés."
        );
        let avis = Avis {
            etablissement_id: etab,
            kind: "apprentissage.soltea_rappel",
            titre: "Campagne SOLTéA",
            corps: &corps,
            eleve_id: None,
            objet_id: id,
            cle: format!("soltea:{id}"),
        };
        notifier_comptes(&mut tx, &avis, &comptes).await?;
        tx.commit().await.map_err(db)?;
        Ok(1)
    }

    /// PBA-258 : fichier de publipostage (CSV) des entreprises partenaires et de la lettre. Aucune donnée d'apprenant.
    pub async fn taxe_campagne_entreprises_csv(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: i16,
        message: Option<&str>,
    ) -> Result<Vec<u8>, EntDbError> {
        self.pba12_suite_exiger(etab, acteur, role).await?;
        let message = message
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or(LETTRE_PAR_DEFAUT);
        if message.chars().count() > 2000 {
            return Err(refus("la lettre est limitée à 2000 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entreprises: Vec<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT raison_sociale, siret, adresse FROM ent_entreprise
              WHERE etablissement_id = $1 AND etat = 'actif' ORDER BY lower(raison_sociale), id LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut csv = String::from("campagne;raison_sociale;siret;adresse;lettre\r\n");
        for (raison, siret, adresse) in entreprises {
            let ligne = [
                campagne.to_string(),
                raison,
                siret.unwrap_or_default(),
                adresse,
                message.to_string(),
            ];
            csv.push_str(
                &ligne
                    .iter()
                    .map(|c| cellule_csv(c))
                    .collect::<Vec<_>>()
                    .join(";"),
            );
            csv.push_str("\r\n");
        }
        Ok(csv.into_bytes())
    }

    /// PBA-259 : lettre de remerciement d'un versement **reçu** (PDF).
    pub async fn taxe_remerciement_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        versement: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.pba12_suite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Option<(String, i16, Option<i64>, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT verseur_libelle, campagne, montant_recu_centimes, recu_le FROM ent_taxe_apprentissage_versement
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(versement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (verseur, campagne, montant, recu) = v.ok_or_else(introuvable)?;
        let (Some(montant), Some(recu)) = (montant, recu) else {
            return Err(refus("le versement n'est pas encore reçu"));
        };
        let nom = nom_etablissement(&mut tx, etab).await?;
        let blocs = vec![
            Bloc::Titre(nom.clone()),
            Bloc::Paragraphe(format!("À l'attention de {verseur}")),
            Bloc::Espace,
            Bloc::SousTitre(format!("Remerciements : taxe d'apprentissage {campagne}")),
            Bloc::Paragraphe(format!(
                "Madame, Monsieur, nous avons reçu le {} votre versement de {},{:02} euros au titre de la campagne {campagne}. \
                 Nous vous remercions très sincèrement de ce soutien à la formation de nos apprentis et de nos étudiants.",
                recu.format("%d/%m/%Y"),
                montant / 100,
                montant % 100
            )),
            Bloc::Espace,
            Bloc::Paragraphe("La direction".to_string()),
        ];
        Ok(rendre(&nom, &blocs))
    }
}
