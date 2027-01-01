//! D'où vient une ligne de facture (socle 24, F7) : une phrase pour la famille, déduite à la lecture de la clé
//! d'origine et de la période. Rien n'est enregistré : les lignes déjà émises sont expliquées aussi.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::finances::LigneEnAttenteDto;
use uuid::Uuid;

use crate::finances::db;
use crate::service::{EntDbError, PgEnt};

type LigneBrouillon = (
    Uuid,
    Option<String>,
    Option<String>,
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<NaiveDate>,
    Option<NaiveDate>,
);

impl PgEnt {
    /// FAC-153 : les lignes des factures en brouillon, par compte, avec leur origine (2 000 au plus).
    pub async fn lignes_en_attente_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<LigneEnAttenteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lues: Vec<LigneBrouillon> = sqlx::query_as(
            "SELECT f.id, fo.libelle, NULLIF(concat_ws(' ', e.prenom, e.nom), ''), l.libelle,
                    (l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT, l.source_cle, l.categorie,
                    l.periode_debut, l.periode_fin
               FROM ent_fac_ligne l
               JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
               LEFT JOIN ent_foyer fo ON fo.etablissement_id = f.etablissement_id AND fo.id = f.foyer_id
               LEFT JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
              WHERE l.etablissement_id = $1 AND f.statut = 'brouillon' AND f.type_piece = 'facture'
              ORDER BY fo.libelle, f.id, l.id LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lues
            .into_iter()
            .map(|(facture_id, compte, eleve, libelle, total, cle, categorie, debut, fin)| {
                LigneEnAttenteDto {
                    facture_id,
                    compte: compte.unwrap_or_else(|| "Compte sans nom".into()),
                    eleve,
                    libelle,
                    total_centimes: total,
                    explication: explication_ligne(cle.as_deref(), categorie.as_deref(), debut, fin),
                }
            })
            .collect())
    }
}

pub(crate) fn explication_ligne(
    source_cle: Option<&str>,
    categorie: Option<&str>,
    debut: Option<NaiveDate>,
    fin: Option<NaiveDate>,
) -> String {
    let periode = match (debut, fin) {
        (Some(d), Some(f)) => format!(
            " pour la période du {} au {}",
            d.format("%d/%m/%Y"),
            f.format("%d/%m/%Y")
        ),
        _ => String::new(),
    };
    let cle = source_cle.unwrap_or("");
    let texte = match cle.split(':').next().unwrap_or("") {
        "annuel" if cle.contains(":bourse:") => "Bourse ou aide déduite de vos frais",
        "annuel" if cle.contains(":red:") => "Réduction accordée par l'établissement",
        "annuel" => "Frais de l'année selon le tarif de votre enfant",
        "absence" => "Somme rendue pour des jours d'absence justifiée",
        "remise" => "Remise d'ordre : jours non pris (fermeture, stage ou voyage)",
        "sortie" => "Somme rendue à la suite du départ de l'élève",
        "regime" => "Ajustement à la suite d'un changement de régime",
        "regul" => "Régularisation demandée par la comptabilité",
        "bourse" => "Ajustement d'une bourse",
        "conso" => "Consommations enregistrées",
        "repas" => "Repas",
        "chgpayeur" => "Report à la suite d'un changement de payeur",
        "exc" => "Ligne exceptionnelle saisie par la comptabilité",
        "aide" => "Aide accordée par l'établissement",
        "relance" => "Frais de relance",
        _ => match categorie {
            Some("reduction") => "Réduction accordée par l'établissement",
            _ => "Ligne saisie par la comptabilité",
        },
    };
    format!("{texte}{periode}.")
}

#[cfg(test)]
mod tests {
    use super::explication_ligne;
    use chrono::NaiveDate;

    #[test]
    fn explique_selon_l_origine() {
        let d = NaiveDate::from_ymd_opt(2030, 11, 4);
        let f = NaiveDate::from_ymd_opt(2030, 11, 8);
        assert_eq!(
            explication_ligne(Some("remise:2030-11-04_2030-11-08:x"), Some("restauration"), d, f),
            "Remise d'ordre : jours non pris (fermeture, stage ou voyage) pour la période du 04/11/2030 au 08/11/2030."
        );
        assert!(explication_ligne(Some("annuel:2030-2031:e:bourse:b:f"), None, None, None).starts_with("Bourse"));
        assert!(explication_ligne(None, None, None, None).starts_with("Ligne saisie"));
    }
}
