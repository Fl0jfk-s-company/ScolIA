//! Socle 47, lot PI9 : « mon activité » (chacun, sur soi seulement, calculée à la demande et jamais enregistrée, R-PI39) et
//! « L'établissement en chiffres » (§13.4) : la direction compose, confirme et publie des chiffres non sensibles, figés.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::pilotage::Diffusion;
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

/// Plancher d'un chiffre publié aux familles, en plus des seuils de la porte : aucune base de moins de dix personnes ou foyers.
pub const PLANCHER_PUBLICATION: i64 = 10;

/// Mon activité sur l'année scolaire en cours et sur le mois en cours.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct MonActivite {
    pub appels_annee: i64,
    pub appels_mois: i64,
    pub cahier_annee: i64,
    pub cahier_mois: i64,
    pub notes_annee: i64,
    pub notes_mois: i64,
}

/// Un chiffre publiable ou publié, déjà mis en forme.
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct ChiffrePublie {
    pub indicateur_code: String,
    pub libelle: String,
    pub valeur: String,
}

#[derive(Debug, Clone)]
pub struct Publication {
    pub id: Uuid,
    pub titre: String,
    pub presentation: String,
    pub publiee_le: DateTime<Utc>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub chiffres: Vec<ChiffrePublie>,
}

/// Nombre à la française, avec son unité.
fn mettre_en_forme(n: f64, unite: &str) -> String {
    let arrondi = (n * 100.0).round() / 100.0;
    let entier = arrondi.trunc() as i64;
    let chiffres = entier.unsigned_abs().to_string();
    let mut s = String::new();
    for (i, c) in chiffres.chars().enumerate() {
        if i > 0 && (chiffres.len() - i).is_multiple_of(3) {
            s.push(' ');
        }
        s.push(c);
    }
    let centiemes = ((arrondi - arrondi.trunc()).abs() * 100.0).round() as i64;
    if centiemes > 0 {
        s.push_str(&format!(",{centiemes:02}"));
    }
    if entier < 0 {
        s.insert(0, '-');
    }
    match unite {
        "montant" => format!("{s} €"),
        "duree" => format!("{s} j"),
        _ => s,
    }
}

impl PgEnt {
    async fn pil_exiger_action(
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

    /// L'activité de l'appelant, et de lui seul : il n'y a volontairement pas de paramètre désignant une autre personne.
    pub async fn pilotage_mon_activite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<MonActivite, EntDbError> {
        self.pil_exiger_action(etab, acteur, role, Action::PilotageMonActivite)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = sqlx::query_as::<_, MonActivite>(
            "WITH p AS (SELECT coalesce((SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND $3 BETWEEN date_debut AND date_fin \
                                         ORDER BY date_debut DESC LIMIT 1), date_trunc('year', $3::date)::date) AS annee, \
                               date_trunc('month', $3::date)::date AS mois), \
             a AS (SELECT jour AS j FROM ent_appel, p WHERE etablissement_id = $1 AND auteur_user_id = $2 AND jour BETWEEN p.annee AND $3), \
             c AS (SELECT (cree_le AT TIME ZONE 'Europe/Paris')::date AS j FROM ent_cdt_entree, p WHERE etablissement_id = $1 AND auteur_user_id = $2 \
                      AND etat IN ('publiee','programmee') AND (cree_le AT TIME ZONE 'Europe/Paris')::date BETWEEN p.annee AND $3), \
             n AS (SELECT date_note AS j FROM ent_note, p WHERE etablissement_id = $1 AND auteur_user_id = $2 AND statut <> 'annule' \
                      AND date_note BETWEEN p.annee AND $3) \
             SELECT (SELECT count(*) FROM a) AS appels_annee, (SELECT count(*) FROM a, p WHERE a.j >= p.mois) AS appels_mois, \
                    (SELECT count(*) FROM c) AS cahier_annee, (SELECT count(*) FROM c, p WHERE c.j >= p.mois) AS cahier_mois, \
                    (SELECT count(*) FROM n) AS notes_annee, (SELECT count(*) FROM n, p WHERE n.j >= p.mois) AS notes_mois",
        )
        .bind(etab)
        .bind(acteur)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(a)
    }

    /// Chiffres que la direction peut publier pour une période : non sensibles, à l'échelle de l'établissement, publiables par la porte
    /// unique et portant sur au moins `PLANCHER_PUBLICATION` personnes.
    pub async fn pilotage_publiables(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        periode: Uuid,
    ) -> Result<Vec<ChiffrePublie>, EntDbError> {
        self.pil_exiger_action(etab, acteur, role, Action::PilotagePublier)
            .await?;
        let mut chiffres = Vec::new();
        for i in self.pilotage_catalogue(etab, acteur, role).await? {
            if i.sensibilite != "S0" {
                continue;
            }
            let valeurs = match self
                .pilotage_valeur(etab, acteur, role, &i.code, periode)
                .await
            {
                Ok(v) => v,
                // Sans le droit du domaine (finances, discipline) : le chiffre n'est simplement pas proposé.
                Err(EntDbError::Forbidden) => continue,
                Err(e) => return Err(e),
            };
            let Some(v) = valeurs
                .into_iter()
                .find(|v| v.modalite_1.is_none() && v.modalite_2.is_none())
            else {
                continue;
            };
            if v.diffusion != Diffusion::Publiable
                || v.effectif_base.is_none_or(|b| b < PLANCHER_PUBLICATION)
            {
                continue;
            }
            let valeur = match (&v.taux, v.numerateur) {
                (Some(t), _) => t.texte(),
                (None, Some(n)) if i.unite != "taux" => mettre_en_forme(n, &i.unite),
                _ => continue,
            };
            chiffres.push(ChiffrePublie {
                indicateur_code: i.code,
                libelle: i.libelle,
                valeur,
            });
        }
        Ok(chiffres)
    }

    /// Publie les chiffres choisis, figés. La confirmation est obligatoire : la page est lue par les familles.
    #[allow(clippy::too_many_arguments)]
    pub async fn pilotage_publier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        periode: Uuid,
        titre: &str,
        presentation: &str,
        codes: &[String],
        confirme: bool,
    ) -> Result<Uuid, EntDbError> {
        let publiables = self
            .pilotage_publiables(etab, acteur, role, periode)
            .await?;
        if !confirme {
            return Err(refus(
                "Confirmez la publication : la page sera lisible par les familles et les élèves.",
            ));
        }
        let (titre, presentation) = (titre.trim(), presentation.trim());
        if !(3..=150).contains(&titre.chars().count()) {
            return Err(refus("Le titre fait de 3 à 150 caractères."));
        }
        if presentation.chars().count() > 2000 {
            return Err(refus("La présentation est limitée à 2 000 caractères."));
        }
        if codes.is_empty() {
            return Err(refus("Choisissez au moins un chiffre."));
        }
        let mut choisis = Vec::with_capacity(codes.len());
        for code in codes {
            let Some(c) = publiables.iter().find(|c| &c.indicateur_code == code) else {
                return Err(refus("Un des chiffres choisis ne peut pas être publié (sensible, masqué, pas calculé ou trop petit)."));
            };
            if !choisis
                .iter()
                .any(|x: &&ChiffrePublie| x.indicateur_code == *code)
            {
                choisis.push(c);
            }
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO pil_publication (id, etablissement_id, periode_id, titre, presentation, publiee_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(periode)
            .bind(titre)
            .bind(presentation)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (ordre, c) in choisis.into_iter().enumerate() {
            sqlx::query("INSERT INTO pil_publication_ligne (id, etablissement_id, publication_id, indicateur_code, libelle, valeur, ordre) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(&c.indicateur_code)
                .bind(&c.libelle)
                .bind(&c.valeur)
                .bind(ordre as i32)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn pilotage_retirer_publication(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pil_exiger_action(etab, acteur, role, Action::PilotagePublier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE pil_publication SET retiree_le = now(), retiree_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les pages publiées, lisibles par tout membre connecté de l'établissement (familles et élèves compris). L'appelant est authentifié
    /// par la route ; il n'y a ici aucun chiffre vivant, seulement ceux que la direction a figés.
    pub async fn pilotage_publications(&self, etab: Uuid) -> Result<Vec<Publication>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, String, DateTime<Utc>, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT p.id, p.titre, p.presentation, p.publiee_le, pe.debut, pe.fin FROM pil_publication p \
               JOIN pil_periode pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.periode_id \
              WHERE p.etablissement_id = $1 AND p.retiree_le IS NULL ORDER BY p.publiee_le DESC LIMIT 20",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::with_capacity(lignes.len());
        for (id, titre, presentation, publiee_le, debut, fin) in lignes {
            let chiffres = sqlx::query_as(
                "SELECT indicateur_code, libelle, valeur FROM pil_publication_ligne WHERE etablissement_id = $1 AND publication_id = $2 ORDER BY ordre",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            sortie.push(Publication {
                id,
                titre,
                presentation,
                publiee_le,
                debut,
                fin,
                chiffres,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }
}

#[cfg(test)]
mod tests {
    use super::mettre_en_forme;

    #[test]
    fn nombres_a_la_francaise() {
        assert_eq!(mettre_en_forme(1234567.0, "effectif"), "1 234 567");
        assert_eq!(mettre_en_forme(1250.5, "montant"), "1 250,50 €");
    }
}
