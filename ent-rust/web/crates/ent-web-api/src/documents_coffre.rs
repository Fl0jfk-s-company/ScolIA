//! Coffre de documents (socle 7, lots D4, D12b et D12c) : routes `/documents/coffre…`, `/documents/non-ouverts`,
//! `/documents/{id}/accuses` et retraits d'`ent-api`, inchangées. Le serveur décide de tout (lien avec autorité
//! parentale relu au jour, sensibilité, document annulé ou remplacé) ; types d'`ent-types::documents_coffre`.
//!
//! L'ouverture d'un PDF et l'export ZIP sont de simples liens : le navigateur les télécharge avec le cookie de session,
//! par le relais `/web/api` ; le contenu ne transite jamais par le code de l'écran.

use ent_types::documents_coffre::{
    AccuseDto, DestinataireDto, DestinatairePossibleDto, FiltreCoffreDto, FiltreRegistreDto,
    LigneCoffreDto, LigneRegistreDto, MettreADispositionDto, MiseADispositionDto, MotifDto,
    NonOuvertDto, RetraitDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::communication::encoder_requete;
use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

/// Chaîne de requête du filtre (paramètres vides omis, valeurs encodées).
pub fn requete_coffre(f: &FiltreCoffreDto) -> String {
    let mut p: Vec<String> = Vec::new();
    if f.pour_moi {
        p.push("pour_moi=true".to_string());
    } else if let Some(e) = f.eleve_id {
        p.push(format!("eleve_id={e}"));
    }
    if let Some(a) = f.annee {
        p.push(format!("annee={a}"));
    }
    if let Some(s) = f
        .famille
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        p.push(format!("famille={}", encoder_requete(s)));
    }
    if p.is_empty() {
        String::new()
    } else {
        format!("?{}", p.join("&"))
    }
}

/// Chaîne de requête du registre (paramètres vides omis, valeurs encodées).
pub fn requete_registre(f: &FiltreRegistreDto) -> String {
    let mut p: Vec<String> = Vec::new();
    if let Some(e) = f.eleve_id {
        p.push(format!("eleve_id={e}"));
    }
    if let Some(n) = f
        .nature_code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        p.push(format!("nature_code={}", encoder_requete(n)));
    }
    if let Some(e) = f.etat.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        p.push(format!("etat={}", encoder_requete(e)));
    }
    if let Some(l) = f.limite {
        p.push(format!("limite={l}"));
    }
    if p.is_empty() {
        String::new()
    } else {
        format!("?{}", p.join("&"))
    }
}

/// Adresse du PDF d'une mise à disposition (ouverture : le serveur journalise le premier accès).
pub fn lien_fichier_coffre(mise_a_disposition_id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/documents/coffre/{mise_a_disposition_id}/fichier")
}

/// Adresse de l'export ZIP du coffre (mêmes filtres que la liste).
pub fn lien_export_coffre(f: &FiltreCoffreDto) -> String {
    format!(
        "{PREFIXE_RELAIS}/documents/coffre/export{}",
        requete_coffre(f)
    )
}

impl ApiClient {
    /// `GET /documents/coffre` : mon coffre (ou celui de mes enfants) selon les filtres.
    pub async fn coffre_liste(&self, f: &FiltreCoffreDto) -> Result<Vec<LigneCoffreDto>, ApiError> {
        let chemin = format!("/documents/coffre{}", requete_coffre(f));
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /documents/registre` : les documents émis (titre neutre hors droit du domaine).
    pub async fn coffre_registre(
        &self,
        f: &FiltreRegistreDto,
    ) -> Result<Vec<LigneRegistreDto>, ApiError> {
        let chemin = format!("/documents/registre{}", requete_registre(f));
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /documents/{id}/destinataires` : les destinataires possibles (aide ; le serveur relit les droits à l'envoi).
    pub async fn coffre_destinataires(
        &self,
        document_id: Uuid,
    ) -> Result<Vec<DestinatairePossibleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/documents/{document_id}/destinataires"),
            None,
        )
        .await
    }

    /// `POST /documents/{id}/mises-a-disposition` : mettre un document émis à disposition d'un destinataire.
    pub async fn coffre_mettre_a_disposition(
        &self,
        document_id: Uuid,
        destinataire: DestinataireDto,
    ) -> Result<MiseADispositionDto, ApiError> {
        let corps = serde_json::to_value(MettreADispositionDto { destinataire })
            .unwrap_or_else(|_| json!({}));
        self.appel(
            Methode::Post,
            &format!("/documents/{document_id}/mises-a-disposition"),
            Some(corps),
        )
        .await
    }

    /// `GET /documents/{id}/accuses` : qui a reçu et ouvert le document (personnel, registre des documents).
    pub async fn coffre_accuses(&self, document_id: Uuid) -> Result<Vec<AccuseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/documents/{document_id}/accuses"),
            None,
        )
        .await
    }

    /// `GET /documents/non-ouverts?famille=` : mises à disposition jamais ouvertes d'une famille de natures.
    pub async fn coffre_non_ouverts(&self, famille: &str) -> Result<Vec<NonOuvertDto>, ApiError> {
        let chemin = format!(
            "/documents/non-ouverts?famille={}",
            encoder_requete(famille)
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /documents/mises-a-disposition/{id}/retrait` : retirer une mise à disposition, motif obligatoire.
    pub async fn coffre_retirer(
        &self,
        mise_a_disposition_id: Uuid,
        motif: &str,
    ) -> Result<RetraitDto, ApiError> {
        let corps = serde_json::to_value(MotifDto {
            motif: motif.to_string(),
        })
        .unwrap_or_else(|_| json!({}));
        self.appel(
            Methode::Post,
            &format!("/documents/mises-a-disposition/{mise_a_disposition_id}/retrait"),
            Some(corps),
        )
        .await
    }

    /// `POST /documents/mises-a-disposition/{id}/rendre` : rendre à nouveau un document retiré, motif obligatoire.
    pub async fn coffre_rendre(
        &self,
        mise_a_disposition_id: Uuid,
        motif: &str,
    ) -> Result<MiseADispositionDto, ApiError> {
        let corps = serde_json::to_value(MotifDto {
            motif: motif.to_string(),
        })
        .unwrap_or_else(|_| json!({}));
        self.appel(
            Methode::Post,
            &format!("/documents/mises-a-disposition/{mise_a_disposition_id}/rendre"),
            Some(corps),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_filtre_vide_ne_met_rien_dans_l_adresse() {
        assert_eq!(requete_coffre(&FiltreCoffreDto::default()), "");
    }

    #[test]
    fn pour_moi_l_emporte_sur_l_eleve_et_la_famille_est_encodee() {
        let e = Uuid::from_u128(7);
        let f = FiltreCoffreDto {
            eleve_id: Some(e),
            pour_moi: true,
            annee: Some(2026),
            famille: Some(" inscriptions. ".into()),
        };
        assert_eq!(
            requete_coffre(&f),
            "?pour_moi=true&annee=2026&famille=inscriptions."
        );
        let g = FiltreCoffreDto {
            eleve_id: Some(e),
            ..FiltreCoffreDto::default()
        };
        assert_eq!(requete_coffre(&g), format!("?eleve_id={e}"));
    }

    #[test]
    fn le_registre_filtre_par_eleve_et_encode_les_valeurs() {
        assert_eq!(requete_registre(&FiltreRegistreDto::default()), "");
        let e = Uuid::from_u128(3);
        let f = FiltreRegistreDto {
            eleve_id: Some(e),
            nature_code: Some(" eleve.certificat ".into()),
            etat: Some("".into()),
            limite: Some(50),
        };
        assert_eq!(
            requete_registre(&f),
            format!("?eleve_id={e}&nature_code=eleve.certificat&limite=50")
        );
    }

    #[test]
    fn le_destinataire_part_au_format_du_serveur() {
        let e = Uuid::from_u128(5);
        let v = serde_json::to_value(MettreADispositionDto {
            destinataire: DestinataireDto::Eleve(e),
        })
        .unwrap();
        assert_eq!(v["destinataire"]["type"], "eleve");
        assert_eq!(v["destinataire"]["id"], e.to_string());
    }

    #[test]
    fn les_liens_passent_par_le_relais_et_gardent_les_filtres() {
        let id = Uuid::from_u128(1);
        assert_eq!(
            lien_fichier_coffre(id),
            format!("/web/api/documents/coffre/{id}/fichier")
        );
        let f = FiltreCoffreDto {
            annee: Some(2025),
            ..FiltreCoffreDto::default()
        };
        assert_eq!(
            lien_export_coffre(&f),
            "/web/api/documents/coffre/export?annee=2025"
        );
    }
}
