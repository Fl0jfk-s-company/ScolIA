//! Socle 24, F9 (FAC-249) : rapport annuel de la facturation au conseil d'administration. Des totaux seulement, aucun nom.

use std::collections::BTreeMap;

use ent_auth::Action;
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Tableau};
use uuid::Uuid;

use crate::finances::{annee_valide, db, echeances_couvertes, FactureRow, SELECT_FACTURE};
use crate::service::{EntDbError, PgEnt};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct TotauxAnnee {
    pub factures: i64,
    pub facture_centimes: i64,
    pub avoirs_centimes: i64,
    pub encaisse_centimes: i64,
    pub du_centimes: i64,
    pub retard_centimes: i64,
    pub comptes: i64,
    pub perte_centimes: i64,
    pub categories: BTreeMap<String, i64>,
}

/// « 2025-2026 » -> « 2024-2025 ».
fn annee_precedente(a: &str) -> Option<String> {
    let debut: i32 = a.get(..4)?.parse().ok()?;
    Some(format!("{}-{}", debut - 1, debut))
}

async fn totaux(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    annee: &str,
) -> Result<TotauxAnnee, EntDbError> {
    let jour = crate::finances::aujourd_hui();
    let factures: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.annee_scolaire = $2 AND f.statut <> 'brouillon'"
    ))
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut t = TotauxAnnee::default();
    let mut comptes = std::collections::BTreeSet::new();
    for f in factures {
        comptes.insert(f.foyer_id);
        if f.type_piece == "avoir" {
            t.avoirs_centimes += -f.total_centimes;
            continue;
        }
        t.factures += 1;
        t.facture_centimes += f.total_centimes;
        t.encaisse_centimes += f.encaisse;
        if f.statut == "emise" {
            for (e, couvert) in echeances_couvertes(conn, etab, &f).await? {
                let du = e.montant_centimes - couvert;
                if du > 0 && !e.perdue {
                    t.du_centimes += du;
                    if e.date_echeance < jour && !e.gelee {
                        t.retard_centimes += du;
                    }
                }
            }
        }
    }
    t.comptes = comptes.len() as i64;
    let categories: Vec<(String, i64)> = sqlx::query_as(
        "SELECT COALESCE(l.categorie, 'autre'), SUM(l.montant_unitaire_centimes * l.quantite)::BIGINT
           FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
          WHERE l.etablissement_id = $1 AND f.annee_scolaire = $2 AND f.statut <> 'brouillon'
          GROUP BY 1",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    t.categories = categories.into_iter().collect();
    let (perte,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(SUM(p.montant_centimes), 0)::BIGINT FROM ent_pay_creance_perte p
           JOIN ent_fac_facture f ON f.etablissement_id = p.etablissement_id AND f.id = p.facture_id
          WHERE p.etablissement_id = $1 AND f.annee_scolaire = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    t.perte_centimes = perte;
    Ok(t)
}

impl PgEnt {
    pub(crate) async fn totaux_annee_finances(&self, etab: Uuid, annee: &str) -> Result<TotauxAnnee, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let t = totaux(&mut tx, etab, annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(t)
    }

    /// PDF du rapport annuel, l'année choisie comparée à la précédente.
    pub async fn rapport_annuel_finances_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationPilotage)
            .await?;
        let annee = annee_valide(annee)?;
        let courante = self.totaux_annee_finances(etab, &annee).await?;
        let avant_libelle = annee_precedente(&annee).unwrap_or_default();
        let avant = self.totaux_annee_finances(etab, &avant_libelle).await?;
        let habillage = self.habillage_finances(etab).await?;
        let mut d = Document::habille(
            Meta {
                titre: format!("Rapport annuel de facturation {annee}"),
                ..Meta::default()
            },
            &habillage,
        );
        d.titre(&format!("Facturation des familles, année {annee}"));
        d.paragraphe(&format!(
            "Arrêté au {}. Totaux seulement ; l'année précédente sert de comparaison.",
            crate::finances::aujourd_hui().format("%d/%m/%Y")
        ));
        let e = domain_eleve::euros_centimes;
        let mut t = Tableau::new(vec![
            Colonne::new("Indicateur", 5.0, Align::Gauche),
            Colonne::new(annee.as_str(), 2.5, Align::Droite),
            Colonne::new(avant_libelle.as_str(), 2.5, Align::Droite),
        ]);
        let mut ligne = |nom: &str, a: String, b: String| t.lignes.push(Ligne::new(vec![nom.to_string(), a, b]));
        ligne("Factures émises", courante.factures.to_string(), avant.factures.to_string());
        ligne("Comptes facturés", courante.comptes.to_string(), avant.comptes.to_string());
        ligne("Montant facturé", e(courante.facture_centimes), e(avant.facture_centimes));
        ligne("Avoirs émis", e(courante.avoirs_centimes), e(avant.avoirs_centimes));
        ligne("Encaissé", e(courante.encaisse_centimes), e(avant.encaisse_centimes));
        ligne("Reste dû", e(courante.du_centimes), e(avant.du_centimes));
        ligne("Dont en retard", e(courante.retard_centimes), e(avant.retard_centimes));
        ligne("Créances passées en perte", e(courante.perte_centimes), e(avant.perte_centimes));
        d.tableau(&t);
        d.sous_titre("Par catégorie (réductions et aides en négatif)");
        let mut c = Tableau::new(vec![
            Colonne::new("Catégorie", 5.0, Align::Gauche),
            Colonne::new(annee.as_str(), 2.5, Align::Droite),
            Colonne::new(avant_libelle.as_str(), 2.5, Align::Droite),
        ]);
        let noms: std::collections::BTreeSet<&String> =
            courante.categories.keys().chain(avant.categories.keys()).collect();
        for n in noms {
            c.lignes.push(Ligne::new(vec![
                n.replace('_', " "),
                e(courante.categories.get(n).copied().unwrap_or(0)),
                e(avant.categories.get(n).copied().unwrap_or(0)),
            ]));
        }
        d.tableau(&c);
        Ok(d.octets())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annee_precedente_lisible() {
        assert_eq!(annee_precedente("2026-2027").as_deref(), Some("2025-2026"));
        assert_eq!(annee_precedente("x"), None);
    }
}
