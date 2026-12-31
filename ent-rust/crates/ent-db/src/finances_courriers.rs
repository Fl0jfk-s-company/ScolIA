//! Socle 25, P6 : courriers papier des relances envoyées (PAY-232) et orientation d'une famille vers une aide
//! (PAY-194). Un courrier par payeur, à sa seule adresse, trié par code postal. Aucun nom d'élève, aucune menace.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_pdf::{Document, Meta};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{aujourd_hui, db, euros, facture_row, introuvable, notifier_payeurs};
use crate::service::{EntDbError, PgEnt};

const MAX_COURRIERS: i64 = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Courrier {
    pub nom: String,
    pub adresse: Option<String>,
    pub palier: i16,
    pub libelle: String,
    pub facture: String,
    pub du_centimes: i64,
}

/// Premier groupe de cinq chiffres de l'adresse (code postal), pour le tri du dépôt postal.
fn code_postal(adresse: &str) -> &str {
    adresse
        .split(|c: char| !c.is_ascii_digit())
        .rev()
        .find(|m| m.len() == 5)
        .unwrap_or("")
}

/// Courriers à adresser d'abord (tri par code postal puis adresse), ceux sans adresse à la fin.
pub(crate) fn trier(courriers: &mut [Courrier]) {
    courriers.sort_by_key(|c| {
        let a = c.adresse.clone().unwrap_or_default();
        (c.adresse.is_none(), code_postal(&a).to_string(), a, c.nom.clone(), c.facture.clone())
    });
}

fn corps(c: &Courrier) -> Vec<String> {
    let somme = euros(c.du_centimes);
    let mut l = vec![
        "Madame, Monsieur,".to_string(),
        format!("Sauf erreur de notre part, {somme} restent dus sur la facture {}.", c.facture),
    ];
    if c.palier >= 3 {
        l.push(
            "Nous vous mettons en demeure de régler cette somme sous quinze jours à compter de la réception de ce \
             courrier. À défaut, l'établissement pourra engager les voies de recouvrement prévues par la loi."
                .to_string(),
        );
    } else {
        l.push("Nous vous remercions de la régler dès que possible.".to_string());
    }
    l.push(
        "Si vous rencontrez une difficulté, contactez-nous : un échéancier ou une aide peuvent être étudiés.".to_string(),
    );
    l.push("Si votre règlement a croisé ce courrier, n'en tenez pas compte.".to_string());
    l
}

impl PgEnt {
    /// Les relances envoyées depuis `depuis` (30 jours par défaut), au palier demandé ou plus, encore dues
    /// aujourd'hui, en un seul PDF à imprimer.
    pub async fn courriers_relance_pdf_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        palier_min: i16,
        depuis: Option<NaiveDate>,
    ) -> Result<Vec<u8>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        let jour = aujourd_hui();
        let depuis = depuis.unwrap_or(jour - chrono::Duration::days(30));
        let habillage = self.habillage_finances(etab).await?;
        let mut tx = self.fin_tx(etab).await?;
        let relances: Vec<(Uuid, Uuid, i16, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (facture_id) facture_id, foyer_id, palier, libelle FROM ent_fin_relance
              WHERE etablissement_id = $1 AND statut = 'envoyee' AND palier >= $2
                AND (decide_le AT TIME ZONE 'Europe/Paris')::date >= $3
              ORDER BY facture_id, palier DESC, decide_le DESC
              LIMIT $4",
        )
        .bind(etab)
        .bind(palier_min)
        .bind(depuis)
        .bind(MAX_COURRIERS)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut courriers = Vec::new();
        for (facture, foyer, palier, libelle) in relances {
            if crate::paiements_rtransactions::relances_suspendues(&mut tx, etab, foyer, jour).await? {
                continue;
            }
            let piece = facture_row(&mut tx, etab, facture).await?;
            let (du, _) = crate::finances_sepa::retard_de(&mut tx, etab, &piece).await?;
            if du == 0 {
                continue;
            }
            let payeurs: Vec<(String, Option<String>)> = sqlx::query_as(
                "SELECT concat_ws(' ', p.prenom, p.nom), NULLIF(btrim(p.adresse), '') FROM ent_personne p
                  WHERE p.etablissement_id = $1 AND p.id IN (SELECT personne_id FROM ent_fin_payeur_compte
                         WHERE etablissement_id = $1 AND foyer_id = $2 AND NOT ancien)
                    AND NOT EXISTS (SELECT 1 FROM ent_pay_cosignataire_deces d
                                     WHERE d.etablissement_id = $1 AND d.personne_id = p.id)
                  ORDER BY p.nom, p.prenom, p.id",
            )
            .bind(etab)
            .bind(foyer)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (nom, adresse) in payeurs {
                courriers.push(Courrier {
                    nom,
                    adresse,
                    palier,
                    libelle: libelle.clone(),
                    facture: piece.numero.clone(),
                    du_centimes: du,
                });
            }
        }
        if courriers.is_empty() {
            return Err(introuvable());
        }
        trier(&mut courriers);
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "relance.courriers_imprimes", "relance")
                .detail(&format!("{} courrier(s), palier {palier_min} et plus, depuis le {depuis}", courriers.len())),
        )
        .await?;
        tx.commit().await.map_err(db)?;

        let mut d = Document::habille(
            Meta {
                titre: "Courriers de relance".into(),
                ..Meta::default()
            },
            &habillage,
        );
        for (i, c) in courriers.iter().enumerate() {
            if i > 0 {
                d.saut_de_page();
            }
            d.paragraphe(&c.nom);
            d.paragraphe(c.adresse.as_deref().unwrap_or("Adresse manquante : à compléter avant envoi."));
            d.espace(24.0);
            d.paragraphe(&format!("Le {}", jour.format("%d/%m/%Y")));
            d.titre(&c.libelle);
            for p in corps(c) {
                d.paragraphe(&p);
            }
        }
        Ok(d.octets())
    }

    /// Propose à la famille de se faire aider : un avis dans l'application, sans montant. Rien n'est transmis
    /// au service social, c'est la famille qui le saisit. Une fois par mois au plus.
    pub async fn orienter_vers_aide_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<i64, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        let mut tx = self.fin_tx(etab).await?;
        let connu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2)",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !connu {
            return Err(introuvable());
        }
        let mois = aujourd_hui().format("%Y-%m").to_string();
        let evenement = crate::notif_modules::uuid_stable(&format!("orientation:{foyer}:{mois}"));
        let n = notifier_payeurs(
            &mut tx,
            etab,
            foyer,
            evenement,
            "fin.orientation_sociale",
            "Besoin d'aide pour les frais ?",
            "Une aide ou un échéancier peuvent être étudiés. Vous pouvez en faire la demande depuis votre espace, \
             rubrique « Demander une aide », ou contacter le service social de l'établissement.",
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "paiements.orientation_sociale", "foyer")
                .objet(foyer)
                .foyer(foyer),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(nom: &str, adresse: Option<&str>) -> Courrier {
        Courrier {
            nom: nom.into(),
            adresse: adresse.map(str::to_string),
            palier: 2,
            libelle: "Relance".into(),
            facture: "F1".into(),
            du_centimes: 100,
        }
    }

    #[test]
    fn tri_par_code_postal_et_sans_adresse_a_la_fin() {
        let mut l = vec![c("Z", None), c("B", Some("2 rue B 75011 Paris")), c("A", Some("10000 route 1 13001 Marseille"))];
        trier(&mut l);
        assert_eq!(l.iter().map(|x| x.nom.as_str()).collect::<Vec<_>>(), ["A", "B", "Z"]);
    }

    #[test]
    fn mise_en_demeure_seulement_au_palier_3() {
        assert!(!corps(&c("A", None)).join(" ").contains("mettons en demeure"));
        let mut m = c("A", None);
        m.palier = 3;
        assert!(corps(&m).join(" ").contains("sous quinze jours"));
    }
}
