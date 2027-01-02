//! Service dossier élève et personnes (socle 2, lot S2-1) : routes `/dossier/*`
//! d'`ent-api`. Les droits, la minimisation et les règles (parts = 100 %, motif
//! de suspension…) restent décidés par le serveur ; ce client transporte.

use ent_types::dossier::{
    AdresseProtegeeDto, AjoutResponsableBody, AlertesProtectionDto, ConfirmationGuichetBody,
    ConfirmationGuichetDto, ConflitInteretBody, ConflitInteretDto, ContactBody, ContactUrgenceDto,
    EntreeChronologieDto, FicheEleveDto, InterdictionBody, LeverInterdictionBody, LienBody,
    LienEnAttenteDto, LienEnAttenteEleveDto, MonLienEnAttenteDto, NePasSolliciterBody, PayeursBody,
    PersonneBody, PersonneDto, ReglageResponsableInterditBody, ReglageResponsableInterditDto,
    ReponseLienBody, ResponsableDto, SuspensionBody,
};
use ent_types::dossier_deces::{DecesPersonneBody, DecesPersonneDto};
use ent_types::dossier_droits_parents::{
    MonParentDto, ReglerMonParentBody, ReglerRubriquesBody, RubriquesLienDto,
};
use ent_types::scolarite::ScolariteDto;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Résultat d'une demande de lien : lien actif (`201`) ou lien en attente de la confirmation de
/// la personne désignée, qui a un compte (`202`) : aucun accès n'est ouvert avant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResultatLien {
    Actif(Box<ResponsableDto>),
    EnAttente(LienEnAttenteDto),
}

fn lire_resultat_lien(v: serde_json::Value) -> Result<ResultatLien, ApiError> {
    let decodage = |e: serde_json::Error| ApiError::Decodage(e.to_string());
    if v.get("en_attente").is_some() {
        serde_json::from_value(v)
            .map(ResultatLien::EnAttente)
            .map_err(decodage)
    } else {
        serde_json::from_value(v)
            .map(|r| ResultatLien::Actif(Box::new(r)))
            .map_err(decodage)
    }
}

impl ApiClient {
    /// `GET /dossier/eleves/{id}/fiche` : fiche 360° vue par la personne connectée.
    pub async fn fiche_dossier(&self, eleve_id: Uuid) -> Result<FicheEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve_id}/fiche"),
            None,
        )
        .await
    }

    /// `GET /dossier/responsables-interdits/reglage` (droit `remise.interdire`).
    pub async fn reglage_responsable_interdit(
        &self,
    ) -> Result<ReglageResponsableInterditDto, ApiError> {
        self.appel(
            Methode::Get,
            "/dossier/responsables-interdits/reglage",
            None,
        )
        .await
    }

    /// `PUT /dossier/responsables-interdits/reglage` : motif obligatoire pour ouvrir la lecture des notes.
    pub async fn definir_reglage_responsable_interdit(
        &self,
        reglage: &ReglageResponsableInterditBody,
    ) -> Result<ReglageResponsableInterditDto, ApiError> {
        self.appel(
            Methode::Put,
            "/dossier/responsables-interdits/reglage",
            Some(corps(reglage)?),
        )
        .await
    }

    /// `POST /dossier/personnes/{id}/deces`.
    pub async fn declarer_deces_personne(
        &self,
        personne_id: Uuid,
        demande: &DecesPersonneBody,
    ) -> Result<DecesPersonneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/personnes/{personne_id}/deces"),
            Some(corps(demande)?),
        )
        .await
    }

    /// `GET /dossier/moi/parents` : élève majeur, ce que chaque parent voit.
    pub async fn mes_parents(&self) -> Result<Vec<MonParentDto>, ApiError> {
        self.appel(Methode::Get, "/dossier/moi/parents", None).await
    }

    /// `PUT /dossier/moi/parents/{lien}`.
    pub async fn regler_mon_parent(
        &self,
        lien_id: Uuid,
        demande: &ReglerMonParentBody,
    ) -> Result<Vec<MonParentDto>, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/dossier/moi/parents/{lien_id}"),
            Some(corps(demande)?),
        )
        .await
    }

    /// `PUT /dossier/liens/{id}` : nature, autorité, garde, dates et droits d'un lien.
    pub async fn modifier_lien(&self, lien_id: Uuid, demande: &LienBody) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Put,
            &format!("/dossier/liens/{lien_id}"),
            Some(corps(demande)?),
        )
        .await
        .map(|_| ())
    }

    /// `POST /dossier/eleves/{id}/conflit-interet` : pour soi, ou pour un agent (direction).
    pub async fn declarer_conflit_interet(
        &self,
        eleve_id: Uuid,
        demande: &ConflitInteretBody,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve_id}/conflit-interet"),
            Some(corps(demande)?),
        )
        .await
    }

    /// `GET /dossier/conflits-interet` : déclarations actives et accès tracés (direction).
    pub async fn conflits_interet(&self) -> Result<Vec<ConflitInteretDto>, ApiError> {
        self.appel(Methode::Get, "/dossier/conflits-interet", None)
            .await
    }

    /// `POST /dossier/conflits-interet/{id}/lever`.
    pub async fn lever_conflit_interet(&self, declaration_id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/dossier/conflits-interet/{declaration_id}/lever"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }

    /// `GET /dossier/liens/{id}/rubriques` : ce que ce responsable voit de l'espace famille.
    pub async fn rubriques_lien(&self, lien_id: Uuid) -> Result<RubriquesLienDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/liens/{lien_id}/rubriques"),
            None,
        )
        .await
    }

    /// `PUT /dossier/liens/{id}/rubriques` : ouvre ou ferme les rubriques citées.
    pub async fn regler_rubriques_lien(
        &self,
        lien_id: Uuid,
        demande: &ReglerRubriquesBody,
    ) -> Result<RubriquesLienDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/dossier/liens/{lien_id}/rubriques"),
            Some(corps(demande)?),
        )
        .await
    }

    /// `GET /dossier/eleves/{id}/chronologie?limite=`.
    pub async fn chronologie_eleve(
        &self,
        eleve_id: Uuid,
        limite: usize,
    ) -> Result<Vec<EntreeChronologieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve_id}/chronologie?limite={limite}"),
            None,
        )
        .await
    }

    /// `GET /eleves/{id}/scolarite` : statut dérivé, scolarisations et inscriptions annuelles.
    pub async fn scolarite_eleve(&self, eleve_id: Uuid) -> Result<ScolariteDto, ApiError> {
        self.appel(Methode::Get, &format!("/eleves/{eleve_id}/scolarite"), None)
            .await
    }

    /// `POST /dossier/personnes` : nouvelle personne (avec ou sans e-mail).
    pub async fn creer_personne(&self, p: &PersonneBody) -> Result<PersonneDto, ApiError> {
        self.appel(Methode::Post, "/dossier/personnes", Some(corps(p)?))
            .await
    }

    /// `POST /dossier/eleves/{id}/responsables` : lier une personne existante à l'élève.
    pub async fn lier_responsable(
        &self,
        eleve_id: Uuid,
        lien: &LienBody,
    ) -> Result<ResultatLien, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/dossier/eleves/{eleve_id}/responsables"),
                Some(corps(lien)?),
            )
            .await?;
        lire_resultat_lien(v)
    }

    /// `POST /dossier/eleves/{id}/responsables/ajout` : commande unique (personne + lien, une
    /// seule transaction côté serveur).
    pub async fn ajouter_responsable(
        &self,
        eleve_id: Uuid,
        ajout: &AjoutResponsableBody,
    ) -> Result<ResultatLien, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/dossier/eleves/{eleve_id}/responsables/ajout"),
                Some(corps(ajout)?),
            )
            .await?;
        lire_resultat_lien(v)
    }

    /// `GET /dossier/mes-liens-en-attente` : liens que l'établissement a demandés à la personne
    /// connectée, en attente de sa confirmation.
    pub async fn mes_liens_en_attente(&self) -> Result<Vec<MonLienEnAttenteDto>, ApiError> {
        self.appel(Methode::Get, "/dossier/mes-liens-en-attente", None)
            .await
    }

    /// `POST /dossier/mes-liens-en-attente/{id}/reponse` : la personne accepte ou refuse.
    pub async fn repondre_lien_en_attente(
        &self,
        attente_id: Uuid,
        accepter: bool,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/dossier/mes-liens-en-attente/{attente_id}/reponse"),
                Some(corps(&ReponseLienBody { accepter })?),
            )
            .await?;
        Ok(())
    }

    /// `GET /dossier/eleves/{id}/liens-en-attente` : demandes de lien en attente (personnel).
    pub async fn liens_en_attente_eleve(
        &self,
        eleve_id: Uuid,
    ) -> Result<Vec<LienEnAttenteEleveDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve_id}/liens-en-attente"),
            None,
        )
        .await
    }

    /// `POST /dossier/liens-en-attente/{id}/confirmer-guichet` : pièce d'identité vue au guichet
    /// (seul le type est transmis, jamais de copie ni de numéro).
    pub async fn confirmer_lien_guichet(
        &self,
        attente_id: Uuid,
        piece: &str,
    ) -> Result<ConfirmationGuichetDto, ApiError> {
        let c = corps(&ConfirmationGuichetBody {
            piece: piece.to_string(),
            confirmation_direction: false,
        })?;
        self.appel(
            Methode::Post,
            &format!("/dossier/liens-en-attente/{attente_id}/confirmer-guichet"),
            Some(c),
        )
        .await
    }

    /// `GET /dossier/alertes-protection` (direction seule).
    pub async fn alertes_protection(&self) -> Result<AlertesProtectionDto, ApiError> {
        self.appel(Methode::Get, "/dossier/alertes-protection", None)
            .await
    }

    /// `POST /dossier/personnes/{id}/ne-pas-solliciter` (direction) : `204`.
    pub async fn definir_ne_pas_solliciter(
        &self,
        personne_id: Uuid,
        actif: bool,
        reference: Option<String>,
    ) -> Result<(), ApiError> {
        let c = corps(&NePasSolliciterBody { actif, reference })?;
        self.appel(
            Methode::Post,
            &format!("/dossier/personnes/{personne_id}/ne-pas-solliciter"),
            Some(c),
        )
        .await
    }

    /// `POST /dossier/adresses-protegees/{id}/ouvrir` : consultation journalisée de l'adresse.
    pub async fn ouvrir_adresse_protegee(
        &self,
        adresse_id: Uuid,
    ) -> Result<AdresseProtegeeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/adresses-protegees/{adresse_id}/ouvrir"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /dossier/liens/{id}/suspendre` (motif obligatoire).
    pub async fn suspendre_lien(
        &self,
        lien_id: Uuid,
        motif: String,
        reference: Option<String>,
    ) -> Result<ResponsableDto, ApiError> {
        let c = corps(&SuspensionBody { motif, reference })?;
        self.appel(
            Methode::Post,
            &format!("/dossier/liens/{lien_id}/suspendre"),
            Some(c),
        )
        .await
    }

    /// `POST /dossier/liens/{id}/retablir`.
    pub async fn retablir_lien(&self, lien_id: Uuid) -> Result<ResponsableDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/liens/{lien_id}/retablir"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `PUT /dossier/eleves/{id}/payeurs` : payeurs, parts, « paie seul » et partage des données financières.
    pub async fn regler_payeurs(
        &self,
        eleve_id: Uuid,
        demande: &PayeursBody,
    ) -> Result<Vec<ResponsableDto>, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/dossier/eleves/{eleve_id}/payeurs"),
            Some(corps(demande)?),
        )
        .await
    }

    /// ADM-85 : relais de communication de la famille.
    pub async fn relais_eleve(&self, eleve_id: Uuid) -> Result<Vec<serde_json::Value>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve_id}/relais"),
            None,
        )
        .await
    }

    pub async fn relais_declarer(
        &self,
        eleve_id: Uuid,
        relais: serde_json::Value,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve_id}/relais"),
            Some(relais),
        )
        .await
    }

    pub async fn relais_retirer(&self, eleve_id: Uuid, id: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/dossier/eleves/{eleve_id}/relais/{id}"),
            None,
        )
        .await
    }

    /// `POST /dossier/eleves/{id}/contacts` : contact d'urgence (proposition si famille).
    pub async fn ajouter_contact(
        &self,
        eleve_id: Uuid,
        contact: &ContactBody,
    ) -> Result<ContactUrgenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve_id}/contacts"),
            Some(corps(contact)?),
        )
        .await
    }

    /// `POST /dossier/contacts/{id}/valider`.
    pub async fn valider_contact(&self, contact_id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/contacts/{contact_id}/valider"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /dossier/eleves/{id}/interdictions` : poser une interdiction de remise ou de contact.
    pub async fn poser_interdiction(
        &self,
        eleve: Uuid,
        b: &InterdictionBody,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve}/interdictions"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /dossier/interdictions/{id}/lever` (motif obligatoire ; rien n'est effacé).
    pub async fn lever_interdiction(&self, id: Uuid, motif: String) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/interdictions/{id}/lever"),
            Some(corps(&LeverInterdictionBody { motif })?),
        )
        .await
    }

    /// `DELETE /dossier/contacts/{id}`.
    pub async fn retirer_contact(&self, contact_id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/dossier/contacts/{contact_id}"),
            None,
        )
        .await
    }
}
