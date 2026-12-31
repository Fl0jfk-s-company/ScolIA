//! Rendez-vous d'inscription et portes ouvertes : routes publiques ([`ClientAccueilPublic`], même origine, sans
//! session) et écrans de l'équipe ([`ApiClient`]). La réservation d'un rendez-vous passe par le jeton de
//! préinscription ([`ClientPreinscription`]).

use ent_types::accueil_public::*;
use uuid::Uuid;

use crate::{transport, ApiClient, ApiError, ClientPreinscription, Methode, PREFIXE_RELAIS};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

pub fn adresse_planning_portes_ouvertes(edition: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/portes-ouvertes/gestion/editions/{edition}/planning.pdf")
}

pub fn adresse_export_portes_ouvertes(edition: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/portes-ouvertes/gestion/editions/{edition}/export.csv")
}

/// Pages publiques : `etab` ne sert qu'en labo (l'adresse du site désigne l'établissement, D-012).
#[derive(Debug, Clone, Default)]
pub struct ClientAccueilPublic {
    pub base: String,
    pub etab: Option<Uuid>,
}

impl ClientAccueilPublic {
    fn adresse(&self, chemin: &str) -> String {
        match self.etab {
            Some(e) => format!("{}{chemin}?etablissement_id={e}", self.base),
            None => format!("{}{chemin}", self.base),
        }
    }

    pub(crate) async fn appel<T: serde::de::DeserializeOwned>(
        &self,
        methode: Methode,
        chemin: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        let (statut, texte) = transport::envoyer(
            methode,
            &self.adresse(chemin),
            transport::Auth::Aucun,
            corps,
        )
        .await?;
        if (200..300).contains(&statut) {
            let texte = if texte.trim().is_empty() {
                "null".into()
            } else {
                texte
            };
            serde_json::from_str(&texte).map_err(|e| ApiError::Decodage(e.to_string()))
        } else {
            Err(ApiError::depuis_statut(statut, texte))
        }
    }

    pub async fn directions(&self) -> Result<Vec<RdvDirectionPubliqueDto>, ApiError> {
        self.appel(Methode::Get, "/rdv-inscription/directions", None)
            .await
    }

    pub async fn creneaux(&self, code: &str) -> Result<Vec<RdvCreneauDto>, ApiError> {
        // Le code d'une direction est limité à [a-z0-9-] par le serveur.
        let code: String = code
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        self.appel(
            Methode::Get,
            &format!("/rdv-inscription/directions/{code}/creneaux"),
            None,
        )
        .await
    }

    pub async fn mon_rendez_vous(&self, jeton: &str) -> Result<RdvFamilleDto, ApiError> {
        self.appel(
            Methode::Post,
            "/rdv-inscription/lien/consulter",
            Some(corps(&lien(jeton))?),
        )
        .await
    }

    /// `geste` : `annuler` ou `reconfirmer`.
    pub async fn geste_rendez_vous(&self, jeton: &str, geste: &str) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rdv-inscription/lien/{geste}"),
            Some(corps(&lien(jeton))?),
        )
        .await
    }

    pub async fn deplacer_rendez_vous(
        &self,
        jeton: &str,
        creneau_id: Uuid,
    ) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/rdv-inscription/lien/deplacer",
            Some(corps(&RdvDeplacerLienBody {
                jeton: jeton.into(),
                creneau_id,
            })?),
        )
        .await
    }

    pub async fn portes_ouvertes(&self) -> Result<Option<PoPubliqueDto>, ApiError> {
        self.appel(Methode::Get, "/portes-ouvertes", None).await
    }

    pub async fn inscrire_visite(&self, b: &PoInscriptionBody) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/portes-ouvertes/inscriptions",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn ma_visite(&self, jeton: &str) -> Result<PoMaVisiteDto, ApiError> {
        self.appel(
            Methode::Post,
            "/portes-ouvertes/lien/consulter",
            Some(corps(&lien(jeton))?),
        )
        .await
    }

    pub async fn annuler_visite(&self, jeton: &str) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/portes-ouvertes/lien/annuler",
            Some(corps(&lien(jeton))?),
        )
        .await
    }

    pub async fn changer_visite(
        &self,
        jeton: &str,
        creneau_id: Uuid,
    ) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/portes-ouvertes/lien/changer",
            Some(corps(&PoChangerBody {
                jeton: jeton.into(),
                creneau_id,
            })?),
        )
        .await
    }

    pub async fn avis_visite(&self, b: &PoAvisBody) -> Result<AccuseDto, ApiError> {
        self.appel(Methode::Post, "/portes-ouvertes/lien/avis", Some(corps(b)?))
            .await
    }
}

fn lien(jeton: &str) -> JetonLienBody {
    JetonLienBody {
        jeton: jeton.into(),
    }
}

impl ClientPreinscription {
    pub async fn espace_rendez_vous(&self) -> Result<RdvEspaceDto, ApiError> {
        self.appel(Methode::Get, "/preinscription/rendez-vous", None)
            .await
    }

    pub async fn reserver_rendez_vous(&self, b: &RdvReserverBody) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/preinscription/rendez-vous",
            Some(corps(b)?),
        )
        .await
    }
}

impl ApiClient {
    pub async fn rdv_directions(&self) -> Result<Vec<RdvDirectionDto>, ApiError> {
        self.appel(Methode::Get, "/rdv-inscription/gestion/directions", None)
            .await
    }

    pub async fn regler_rdv_direction(
        &self,
        b: &RdvDirectionBody,
    ) -> Result<RdvDirectionDto, ApiError> {
        self.appel(
            Methode::Put,
            "/rdv-inscription/gestion/directions",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn rdv_creneaux_gestion(
        &self,
        direction: Uuid,
    ) -> Result<Vec<RdvCreneauGestionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rdv-inscription/gestion/directions/{direction}/creneaux"),
            None,
        )
        .await
    }

    pub async fn generer_rdv_creneaux(
        &self,
        direction: Uuid,
        b: &RdvGenererBody,
    ) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rdv-inscription/gestion/directions/{direction}/creneaux"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn fermer_rdv_creneau(&self, id: Uuid, fermer: bool) -> Result<AccuseDto, ApiError> {
        let geste = if fermer { "fermer" } else { "rouvrir" };
        self.appel(
            Methode::Post,
            &format!("/rdv-inscription/gestion/creneaux/{id}/{geste}"),
            None,
        )
        .await
    }

    pub async fn rdv_inscriptions(
        &self,
        recherche: &str,
        passes: bool,
    ) -> Result<Vec<RdvGestionDto>, ApiError> {
        let q = crate::encoder_requete(recherche);
        self.appel(
            Methode::Get,
            &format!("/rdv-inscription/gestion/rendez-vous?q={q}&passes={passes}"),
            None,
        )
        .await
    }

    pub async fn agir_rdv_inscription(
        &self,
        id: Uuid,
        b: &RdvActionBody,
    ) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rdv-inscription/gestion/rendez-vous/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn po_editions(&self) -> Result<Vec<PoEditionDto>, ApiError> {
        self.appel(Methode::Get, "/portes-ouvertes/gestion/editions", None)
            .await
    }

    pub async fn regler_po_edition(
        &self,
        id: Option<Uuid>,
        b: &PoEditionBody,
    ) -> Result<PoEditionDto, ApiError> {
        match id {
            None => {
                self.appel(
                    Methode::Post,
                    "/portes-ouvertes/gestion/editions",
                    Some(corps(b)?),
                )
                .await
            }
            Some(id) => {
                self.appel(
                    Methode::Put,
                    &format!("/portes-ouvertes/gestion/editions/{id}"),
                    Some(corps(b)?),
                )
                .await
            }
        }
    }

    async fn po_post<B: serde::Serialize>(
        &self,
        chemin: String,
        b: Option<&B>,
    ) -> Result<AccuseDto, ApiError> {
        let b = match b {
            Some(b) => Some(corps(b)?),
            None => None,
        };
        self.appel(
            Methode::Post,
            &format!("/portes-ouvertes/gestion/{chemin}"),
            b,
        )
        .await
    }

    pub async fn statut_po_edition(&self, id: Uuid, statut: &str) -> Result<AccuseDto, ApiError> {
        self.po_post(
            format!("editions/{id}/statut"),
            Some(&PoStatutBody {
                statut: statut.into(),
            }),
        )
        .await
    }

    pub async fn grille_po(&self, id: Uuid, b: &PoGrilleBody) -> Result<AccuseDto, ApiError> {
        self.po_post(format!("editions/{id}/creneaux"), Some(b))
            .await
    }

    pub async fn demander_avis_po(&self, id: Uuid, cible: &str) -> Result<AccuseDto, ApiError> {
        self.po_post(
            format!("editions/{id}/avis"),
            Some(&PoDemandeAvisBody {
                cible: cible.into(),
            }),
        )
        .await
    }

    pub async fn reconduire_po(
        &self,
        id: Uuid,
        b: &PoReconduireBody,
    ) -> Result<PoEditionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/portes-ouvertes/gestion/editions/{id}/reconduire"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn po_planning(&self, id: Uuid) -> Result<PoPlanningDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/portes-ouvertes/gestion/editions/{id}/planning"),
            None,
        )
        .await
    }

    pub async fn supprimer_po_creneau(&self, id: Uuid) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/portes-ouvertes/gestion/creneaux/{id}"),
            None,
        )
        .await
    }

    pub async fn affecter_po(
        &self,
        creneau: Uuid,
        b: &PoAffectationBody,
    ) -> Result<AccuseDto, ApiError> {
        self.po_post(format!("creneaux/{creneau}/equipe"), Some(b))
            .await
    }

    pub async fn retirer_po_equipe(&self, id: Uuid) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/portes-ouvertes/gestion/equipe/{id}"),
            None,
        )
        .await
    }

    pub async fn ajouter_po_visiteur(&self, b: &PoInscriptionBody) -> Result<AccuseDto, ApiError> {
        self.po_post("visites".into(), Some(b)).await
    }

    pub async fn modifier_po_visiteur(
        &self,
        id: Uuid,
        b: &PoInscriptionBody,
    ) -> Result<AccuseDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/portes-ouvertes/gestion/visites/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn agir_po_visiteur(&self, id: Uuid, action: &str) -> Result<AccuseDto, ApiError> {
        self.po_post::<()>(format!("visites/{id}/{action}"), None)
            .await
    }
}

impl ClientAccueilPublic {
    /// Page publique d'inscription : les campagnes que l'établissement y montre.
    pub async fn inscriptions_publiques(
        &self,
    ) -> Result<Vec<ent_types::inscriptions_contacts::CampagnePubliqueDto>, ApiError> {
        self.appel(Methode::Get, "/public/inscriptions", None).await
    }

    pub async fn consulter_avis_externe(
        &self,
        b: &ent_types::inscriptions_avis_externe::JetonAvisExterneBody,
    ) -> Result<ent_types::inscriptions_avis_externe::AvisExternePublicDto, ApiError> {
        self.appel(
            Methode::Post,
            "/public/avis-externe/consulter",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn repondre_avis_externe(
        &self,
        b: &ent_types::inscriptions_avis_externe::ReponseAvisExterneBody,
    ) -> Result<(), ApiError> {
        self.appel::<Option<serde_json::Value>>(
            Methode::Post,
            "/public/avis-externe/repondre",
            Some(corps(b)?),
        )
        .await
        .map(|_| ())
    }

    pub async fn consulter_transmission(
        &self,
        b: &ent_types::inscriptions_avis_externe::JetonAvisExterneBody,
    ) -> Result<ent_types::departs_transmission::TransmissionPubliqueDto, ApiError> {
        self.appel(
            Methode::Post,
            "/public/transmission/consulter",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn demander_information(
        &self,
        b: &ent_types::inscriptions_contacts::DemandeInformationBody,
    ) -> Result<(), ApiError> {
        self.appel::<Option<serde_json::Value>>(
            Methode::Post,
            "/public/inscriptions/information",
            Some(corps(b)?),
        )
        .await
        .map(|_| ())
    }
}
