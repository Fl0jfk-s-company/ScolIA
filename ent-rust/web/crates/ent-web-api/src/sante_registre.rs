//! Registre des mouvements et fermetures de l'infirmerie (socle 34, lot S2a, écrans SW2) : routes
//! `/sante/registre`, `/sante/infirmerie/etat`, `/sante/infirmerie/fermetures…` d'`ent-api`, inchangées. Droits
//! (`sante.registre.lire`, déclaration d'une fermeture par le cercle ou la direction), cercle de soins et N-0 :
//! décidés par le serveur. Les types du serveur vivent dans `ent-db` : on en lit ici la forme JSON.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une ligne du registre : qui, quand, d'où, comment c'est fini. Ni motif ni soin.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneRegistre {
    pub id: Uuid,
    pub eleve_nom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub origine: String,
    pub urgent: bool,
    pub envoye_le: Option<DateTime<Utc>>,
    pub arrivee_le: Option<DateTime<Utc>>,
    pub a_posteriori: bool,
    pub contexte: String,
    pub confidentiel: bool,
    #[serde(default)]
    pub issue: Option<String>,
    pub issue_le: Option<DateTime<Utc>>,
    pub secours_numero: Option<String>,
    #[serde(default)]
    pub secours_appel_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub secours_arrivee_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub mesures: Vec<String>,
    pub a_valider: bool,
    pub annule: bool,
    pub corrections: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FermetureInfirmerie {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin_prevue: Option<DateTime<Utc>>,
    /// `absence`, `poste_vacant`, `formation`, `sortie_scolaire`, `autre`.
    pub motif: String,
    pub rouverte_le: Option<DateTime<Utc>>,
}

/// Infirmerie ouverte ou fermée : cause (`fermeture`, `sans_soignant`), fermeture en cours et à venir.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EtatFermetures {
    pub ouverte: bool,
    #[serde(default)]
    pub cause: Option<String>,
    #[serde(default)]
    pub fermeture: Option<FermetureInfirmerie>,
    #[serde(default)]
    pub fermetures_a_venir: Vec<FermetureInfirmerie>,
}

/// Réglage des avis aux familles par issue d'un passage.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct InfoFamille {
    pub rentre: bool,
    pub secours: bool,
    pub retour_classe: bool,
}

/// Ce que l'établissement dit de son infirmerie (SAN-105).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeclarationInfirmerie {
    #[serde(default)]
    pub lieu: Option<String>,
    #[serde(default)]
    pub horaires: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    #[serde(default)]
    pub astreinte: Option<String>,
}

impl ApiClient {
    /// `GET /sante/registre?du=&au=` : registre des mouvements (un an au plus), corrections visibles.
    pub async fn sante_registre(
        &self,
        du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<Vec<LigneRegistre>, ApiError> {
        let mut q: Vec<String> = Vec::new();
        if let Some(d) = du {
            q.push(format!("du={d}"));
        }
        if let Some(a) = au {
            q.push(format!("au={a}"));
        }
        let chemin = if q.is_empty() {
            "/sante/registre".to_string()
        } else {
            format!("/sante/registre?{}", q.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /sante/infirmerie/etat` avec les fermetures à venir.
    pub async fn sante_etat_fermetures(&self) -> Result<EtatFermetures, ApiError> {
        self.appel(Methode::Get, "/sante/infirmerie/etat", None)
            .await
    }

    /// `POST /sante/infirmerie/fermetures` : fermeture à partir de maintenant, avec fin prévue facultative.
    pub async fn sante_fermer_infirmerie(
        &self,
        motif: &str,
        fin_prevue: Option<DateTime<Utc>>,
    ) -> Result<FermetureInfirmerie, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/infirmerie/fermetures",
            Some(json!({ "motif": motif, "fin_prevue": fin_prevue })),
        )
        .await
    }

    /// `GET /sante/infirmerie/declaration` : lieu, horaires, téléphone ; l'astreinte pour le personnel seulement.
    pub async fn sante_declaration_infirmerie(&self) -> Result<DeclarationInfirmerie, ApiError> {
        self.appel(Methode::Get, "/sante/infirmerie/declaration", None)
            .await
    }

    /// `PUT /sante/infirmerie/declaration` : infirmière du cercle ou direction.
    pub async fn sante_declarer_infirmerie(
        &self,
        d: &DeclarationInfirmerie,
    ) -> Result<DeclarationInfirmerie, ApiError> {
        let corps = serde_json::to_value(d).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/sante/infirmerie/declaration", Some(corps))
            .await
    }

    /// `GET /sante/infirmerie/info-famille` : issues qui préviennent la famille.
    pub async fn sante_info_famille(&self) -> Result<InfoFamille, ApiError> {
        self.appel(Methode::Get, "/sante/infirmerie/info-famille", None)
            .await
    }

    /// `PUT /sante/infirmerie/info-famille`.
    pub async fn sante_regler_info_famille(
        &self,
        n: &InfoFamille,
    ) -> Result<InfoFamille, ApiError> {
        let corps = serde_json::to_value(n).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/sante/infirmerie/info-famille", Some(corps))
            .await
    }

    /// `POST /sante/infirmerie/fermetures/{id}/reouverture` : réouverture (une seule fois).
    pub async fn sante_rouvrir_infirmerie(
        &self,
        id: Uuid,
    ) -> Result<FermetureInfirmerie, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/infirmerie/fermetures/{id}/reouverture"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /sante/registre/export?du=&au=` : CSV d'inspection (tracé par le serveur).
    pub async fn sante_registre_export(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/sante/registre/export?du={du}&au={au}")),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `POST /sante/mouvements/{id}/corrections` : `champ` `arrivee_le`, `issue_le` (avec une heure) ou
    /// `annulation` (sans heure) ; la correction reste visible.
    pub async fn sante_corriger_mouvement(
        &self,
        id: Uuid,
        champ: &str,
        valeur: Option<DateTime<Utc>>,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde::de::IgnoredAny>(
            Methode::Post,
            &format!("/sante/mouvements/{id}/corrections"),
            Some(json!({ "champ": champ, "valeur": valeur, "motif": motif })),
        )
        .await
        .map(|_| ())
    }
}
