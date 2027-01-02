//! Socle 42, lot V11 : le dossier comptable de la sortie, rendu en PDF et déposé dans les documents de la sortie
//! (visibles de ceux qui lisent le budget). Chaque dépôt ajoute une version ; rien ne se remplace.

use chrono::{DateTime, Utc};
use ent_object::ObjectStore;
use uuid::Uuid;

use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_argent::euros;
use crate::voyages_argent_repo::peut_argent;
use crate::voyages_pdf::{rendre, Bloc};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, tx, Fait};

impl PgEnt {
    pub async fn voyage_dossier_comptable_deposer(&self, a: &Acteur<'_>, id: Uuid) -> Result<Uuid, EntDbError> {
        let bilan = self.voyage_bilan(a, id).await?;
        let factures = self.voyage_factures(a, id).await?;
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_argent(&acces) {
            return Err(interdit());
        }
        let le: DateTime<Utc> = Utc::now();
        let montant = |c: i64| format!("{} €", euros(c));
        let ligne = |g: &str, c: Option<i64>, gras: bool| Bloc::Ligne {
            gauche: g.to_string(),
            droite: c.map(montant).unwrap_or_else(|| "non saisi".into()),
            gras,
        };
        let mut blocs = vec![
            Bloc::Titre(format!("Dossier comptable — {}", s.titre)),
            Bloc::Paragraphe(format!("Référence {}. Établi le {}.", s.reference, le.format("%d/%m/%Y"))),
            Bloc::Espace,
            Bloc::SousTitre("Bilan".into()),
            ligne("Recettes", bilan.recettes_centimes, false),
            ligne("Coût réel", bilan.cout_reel_centimes, false),
            ligne("Solde (recettes moins coût)", bilan.solde_centimes, true),
        ];
        if let Some(d) = &bilan.decision {
            blocs.push(Bloc::Paragraphe(format!(
                "Décision sur le solde : {} ({}).{}",
                d.type_.replace('_', " "),
                montant(d.montant_centimes),
                d.motif.as_deref().map(|m| format!(" Motif : {m}")).unwrap_or_default()
            )));
        }
        blocs.push(Bloc::Espace);
        blocs.push(Bloc::SousTitre("Factures fournisseurs rattachées".into()));
        if factures.rattachees.is_empty() {
            blocs.push(Bloc::Paragraphe("Aucune facture rattachée.".into()));
        }
        for f in &factures.rattachees {
            blocs.push(Bloc::Ligne {
                gauche: format!(
                    "{} — {} ({}), {}{}",
                    f.numero,
                    f.fournisseur,
                    f.reference_fournisseur,
                    f.date_facture.format("%d/%m/%Y"),
                    if f.etat == "annulee" { ", annulée" } else if f.imputee { "" } else { ", non imputée au séjour" }
                ),
                droite: montant(f.ttc_centimes),
                gras: false,
            });
        }
        blocs.push(ligne("Total des factures", Some(factures.total_centimes), true));
        let pdf = rendre("ScolIA — dossier comptable de sortie", &blocs);

        let doc = Uuid::new_v4();
        let cle = ObjectStore::key_for(a.etablissement_id, "voyages", doc, "pdf");
        let info = self.objet_put(&cle, &pdf).await?;
        crate::objets::enregistrer_objet(&mut *t, a.etablissement_id, &info, Some("application/pdf")).await?;
        sqlx::query(
            "INSERT INTO ent_sortie_document
                 (id, etablissement_id, sortie_id, type, cle_objet, nom, taille, sha256, emis_par_user_id)
             VALUES ($1,$2,$3,'dossier_comptable',$4,$5,$6,$7,$8)",
        )
        .bind(doc)
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&cle)
        .bind(format!("dossier-comptable-{}.pdf", le.format("%Y-%m-%d")))
        .bind(pdf.len() as i32)
        .bind(&info.sha256)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait::simple("dossier_comptable_depose")).await?;
        t.commit().await.map_err(db)?;
        Ok(doc)
    }
}
