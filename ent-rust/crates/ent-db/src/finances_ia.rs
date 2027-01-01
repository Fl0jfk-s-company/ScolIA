//! Lectures de l'assistant sur la facturation (socle 24, F12, §16.3) : des phrases fixes, sous le droit de la personne.
//! Rien n'est écrit : les avoirs en lot se confirment à l'écran « Avoirs en lot ».

use ent_auth::Action;
use ent_types::finances::CriteresAvoirsLot;
use uuid::Uuid;

use crate::finances::{
    aujourd_hui, db, euros, params_tx, FactureRow, SELECT_FACTURE,
};
use crate::finances_explication::explication_ligne;
use crate::service::{EntDbError, PgEnt};

/// « 2030-2031 restauration » → année et catégorie.
fn lire_demande_avoirs(saisie: &str) -> Option<(String, String)> {
    let mut mots = saisie.split_whitespace();
    let annee = mots.next()?;
    let categorie = mots.next()?.to_lowercase();
    let categorie = if categorie == "activité" || categorie == "activités" {
        "activite".to_string()
    } else {
        categorie
    };
    mots.next().is_none().then(|| (annee.to_string(), categorie))
}

type LigneLue = (
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<chrono::NaiveDate>,
    Option<chrono::NaiveDate>,
    bool,
);

impl PgEnt {
    /// Les lignes d'une facture, chacune avec son origine. Refusé si un élève de la pièce est marqué « hors IA ».
    pub(crate) async fn ia_expliquer_facture(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        numero: &str,
    ) -> Result<Vec<String>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<LigneLue> = sqlx::query_as(
            "SELECT l.libelle, (l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT, l.source_cle, l.categorie,
                    l.periode_debut, l.periode_fin,
                    EXISTS (SELECT 1 FROM ent_ia_exclusion x WHERE x.etablissement_id = $1 AND x.eleve_id = l.eleve_id
                              AND x.levee_le IS NULL)
               FROM ent_fac_facture f
               JOIN ent_fac_ligne l ON l.etablissement_id = f.etablissement_id AND l.facture_id = f.id
              WHERE f.etablissement_id = $1 AND upper(f.numero) = upper($2) ORDER BY l.id",
        )
        .bind(etab)
        .bind(numero.trim())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if lignes.iter().any(|l| l.6) {
            return Ok(vec![
                "Un élève de cette pièce est « hors IA » : ouvrez la pièce à l'écran.".into(),
            ]);
        }
        Ok(lignes
            .into_iter()
            .map(|(libelle, total, cle, categorie, debut, fin, _)| {
                format!(
                    "{libelle} : {}. {}",
                    euros(total),
                    explication_ligne(cle.as_deref(), categorie.as_deref(), debut, fin)
                )
            })
            .collect())
    }

    /// Ce qui reste dû sur les factures qui portent des frais de cet élève.
    pub(crate) async fn ia_solde_eleve(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<String>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let factures: Vec<FactureRow> = sqlx::query_as(&format!(
            "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture'
                AND EXISTS (SELECT 1 FROM ent_fac_ligne l WHERE l.etablissement_id = f.etablissement_id
                              AND l.facture_id = f.id AND l.eleve_id = $2)
              ORDER BY f.emise_at"
        ))
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let dus: Vec<(String, i64)> = factures
            .iter()
            .map(|f| (f.numero.clone(), f.reste()))
            .filter(|x| x.1 > 0)
            .collect();
        if dus.is_empty() {
            return Ok(Vec::new());
        }
        let total: i64 = dus.iter().map(|x| x.1).sum();
        let mut lignes = vec![format!("Reste dû au total : {}", euros(total))];
        lignes.extend(
            dus.into_iter()
                .map(|(n, r)| format!("Facture {n} : {}", euros(r))),
        );
        Ok(lignes)
    }

    /// Ce que coûte la grille la plus récente aux familles types.
    pub(crate) async fn ia_simuler_grille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(String, Vec<String>), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationSimuler)
            .await?;
        let versions = self.grilles_for_actor(etab, actor, role, None).await?;
        let choisie = ["brouillon", "proposee", "votee", "en_vigueur"]
            .iter()
            .find_map(|s| {
                versions
                    .iter()
                    .filter(|v| v.statut == *s)
                    .max_by(|a, b| (&a.annee_scolaire, a.numero).cmp(&(&b.annee_scolaire, b.numero)))
            });
        let Some(v) = choisie else {
            return Ok(("Aucune grille à simuler.".into(), Vec::new()));
        };
        let effets = self
            .effet_familles_types_for_actor(etab, actor, role, v.id)
            .await?;
        Ok((
            format!("Grille {} « {} » :", v.annee_scolaire, v.libelle),
            effets
                .into_iter()
                .map(|e| format!("{} : {} par an", e.libelle, euros(e.total_simule_centimes)))
                .collect(),
        ))
    }

    /// Facturé, avoirs et net de l'année en cours, par nature légale.
    pub(crate) async fn ia_etat_contributions(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(String, Vec<String>), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let mois_debut = params_tx(&mut tx, etab).await?.mois_debut;
        tx.commit().await.map_err(db)?;
        let jour = aujourd_hui();
        let debut = if chrono::Datelike::month(&jour) >= mois_debut as u32 {
            chrono::Datelike::year(&jour)
        } else {
            chrono::Datelike::year(&jour) - 1
        };
        let annee = format!("{debut}-{}", debut + 1);
        let e = self
            .etat_contributions_for_actor(etab, actor, role, &annee)
            .await?;
        let mut lignes: Vec<String> = e
            .lignes
            .iter()
            .map(|l| {
                format!(
                    "{} : facturé {}, avoirs {}, net {}",
                    l.nature_legale.replace('_', " "),
                    euros(l.facture_centimes),
                    euros(l.avoirs_centimes),
                    euros(l.net_centimes)
                )
            })
            .collect();
        if !lignes.is_empty() {
            lignes.push(format!("Total net : {}", euros(e.total_net_centimes)));
        }
        Ok((format!("Contributions {annee} :"), lignes))
    }

    /// Aperçu des avoirs d'une catégorie, sans rien créer.
    pub(crate) async fn ia_avoirs_lot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        saisie: &str,
    ) -> Result<(String, Vec<String>), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationAvoirs)
            .await?;
        let demande = lire_demande_avoirs(saisie)
            .filter(|(a, _)| crate::finances::annee_valide(a).is_ok());
        let Some((annee_scolaire, categorie)) = demande else {
            return Ok((
                "Écrivez l'année puis la catégorie, par exemple : 2030-2031 restauration.".into(),
                Vec::new(),
            ));
        };
        let a = self
            .apercu_avoirs_lot_for_actor(
                etab,
                actor,
                role,
                &CriteresAvoirsLot {
                    annee_scolaire,
                    categorie,
                    debut: None,
                    fin: None,
                    taux_bps: 10_000,
                },
            )
            .await?;
        let mut lignes: Vec<String> = a
            .lignes
            .iter()
            .map(|l| format!("Facture {} : {}", l.facture, euros(l.credit_centimes)))
            .collect();
        lignes.extend(a.ecartees.iter().map(|e| format!("Laissée de côté, {e}")));
        Ok((
            format!(
                "{} avoir(s) possible(s), total {}. Rien n'est créé : vérifiez et confirmez à l'écran « Avoirs en lot ».",
                a.nb_pieces,
                euros(a.total_centimes)
            ),
            lignes,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::lire_demande_avoirs;

    #[test]
    fn annee_puis_categorie() {
        assert_eq!(
            lire_demande_avoirs(" 2030-2031 Activités "),
            Some(("2030-2031".into(), "activite".into()))
        );
        assert_eq!(lire_demande_avoirs("restauration"), None);
        assert_eq!(lire_demande_avoirs("2030-2031 frais divers"), None);
    }
}
