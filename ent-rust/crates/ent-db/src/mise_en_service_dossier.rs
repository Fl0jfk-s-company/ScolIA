//! Dossier de mise en service imprimable (MSE-139) : portes, prérequis avec leur preuve, étapes et journal, à montrer au délégué à la
//! protection des données, à un auditeur ou au successeur. Rien de nouveau n'y est calculé.

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Tableau};
use ent_types::mise_en_service::{EtapeVue, PrerequisVue};
use uuid::Uuid;

/// État d'un prérequis en mots.
fn etat(p: &PrerequisVue) -> &'static str {
    match p.etat.as_str() {
        "verifie" => "Vérifié par ScolIA",
        "atteste" => "Attesté",
        "deroge" => "Passé outre, avec motif",
        _ => "Manquant",
    }
}

fn etapes_restantes(l: &[EtapeVue]) -> String {
    let r: Vec<&str> = l
        .iter()
        .filter(|e| !e.faite)
        .map(|e| e.titre.as_str())
        .collect();
    if r.is_empty() {
        "Toutes les étapes du paramétrage sont faites.".into()
    } else {
        format!("Étapes restantes : {}.", r.join(", "))
    }
}

impl PgEnt {
    pub async fn mise_en_service_dossier_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        // Les deux lectures vérifient le droit de l'acteur.
        let vue = self.mise_en_service(etab, acteur, role).await?;
        let journal = self.mise_en_service_journal(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (nom, jour): (String, String) =
            sqlx::query_as("SELECT coalesce((SELECT nom FROM ent_etablissement WHERE id = $1), 'Établissement'), to_char(ent_aujourdhui_etab($1), 'DD/MM/YYYY')")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        // Les dates du journal se lisent à l'heure de l'établissement.
        let mut lignes = Vec::with_capacity(journal.len());
        for l in &journal {
            let j: String =
                sqlx::query_scalar("SELECT to_char(ent_aujourdhui_etab($1, $2), 'DD/MM/YYYY')")
                    .bind(etab)
                    .bind(l.le)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
            lignes.push(Ligne::new(vec![j, l.par.clone(), l.resume.clone()]));
        }
        let mut d = Document::new(Meta {
            titre: "Dossier de mise en service".into(),
            auteur: nom.clone(),
            creation: None,
        })
        .avec_pied(&format!("{nom}, mise en service, état au {jour}"));
        d.titre("Dossier de mise en service");
        d.paragraphe(&format!("{nom}. État au {jour}."));
        for p in &vue.portes {
            d.espace(8.0);
            d.sous_titre(&format!(
                "{} : {}",
                p.titre,
                if p.ouverte { "ouverte" } else { "fermée" }
            ));
            if let Some(v) = p.prevue_le {
                d.paragraphe(&format!("Date visée : {}.", v.format("%d/%m/%Y")));
            }
            let mut t = Tableau::new(vec![
                Colonne::new("Point", 3.0, Align::Gauche),
                Colonne::new("État", 1.6, Align::Gauche),
                Colonne::new("Preuve ou constat", 3.4, Align::Gauche),
            ]);
            for x in &p.prerequis {
                let preuve = [x.detail.clone(), x.par.clone()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ");
                t.lignes.push(Ligne::new(vec![
                    x.libelle.clone(),
                    etat(x).to_string(),
                    preuve,
                ]));
            }
            d.tableau(&t);
        }
        d.espace(8.0);
        d.sous_titre("Paramétrage");
        d.paragraphe(&etapes_restantes(&vue.etapes));
        if !lignes.is_empty() {
            d.espace(8.0);
            d.sous_titre("Journal");
            let mut t = Tableau::new(vec![
                Colonne::new("Date", 1.2, Align::Gauche),
                Colonne::new("Par", 2.0, Align::Gauche),
                Colonne::new("Quoi", 5.0, Align::Gauche),
            ]);
            t.lignes = lignes;
            d.tableau(&t);
        }
        Ok(d.octets())
    }
}
