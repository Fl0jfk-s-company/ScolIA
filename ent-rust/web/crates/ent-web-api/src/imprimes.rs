//! Trombinoscope, cartes d'élève et fiches d'urgence d'une classe (`/courriers/imprimes/…`). Le serveur décide des droits, masque
//! les photos refusées et journalise chaque fiche de santé imprimée.

use serde::Deserialize;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Imprime {
    pub nom: String,
    pub pdf_base64: String,
    pub ecartes: usize,
}

/// La classe est un libellé libre : tout ce qui n'est pas sûr dans un chemin est encodé.
fn segment(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

impl ApiClient {
    pub async fn trombinoscope_pdf(&self, classe: &str) -> Result<Imprime, ApiError> {
        let chemin = format!("/courriers/imprimes/trombinoscope/{}", segment(classe));
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `nom` : début du nom, pour refaire une seule carte ; vide = toute la classe.
    pub async fn cartes_eleves_pdf(&self, classe: &str, nom: &str) -> Result<Imprime, ApiError> {
        let chemin = format!(
            "/courriers/imprimes/cartes/{}?nom={}",
            segment(classe),
            segment(nom)
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `contexte` : classe, sortie, nuit ou accompagnement.
    pub async fn fiches_urgence_pdf(
        &self,
        classe: &str,
        contexte: &str,
    ) -> Result<Imprime, ApiError> {
        let chemin = format!(
            "/courriers/imprimes/fiches-urgence/{}?contexte={}",
            segment(classe),
            segment(contexte)
        );
        self.appel(Methode::Get, &chemin, None).await
    }
}

impl ApiClient {
    /// `GET /courriers/imprimes/masques/apercu` : `classes` vide = toutes ; rien n'est imprimé ni tracé.
    pub async fn masques_apercu(
        &self,
        classes: &[String],
    ) -> Result<ent_types::masques::MasqueApercuDto, ApiError> {
        let chemin = format!(
            "/courriers/imprimes/masques/apercu?classes={}",
            segment(&classes.join(","))
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn masques_pdf(
        &self,
        classes: &[String],
        second_bac: bool,
    ) -> Result<Imprime, ApiError> {
        let chemin = format!(
            "/courriers/imprimes/masques?classes={}&second_bac={second_bac}",
            segment(&classes.join(","))
        );
        self.appel(Methode::Get, &chemin, None).await
    }
}
