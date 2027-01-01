//! Agenda (socle 19, lot AG1) : routes `/agenda/*` d'`ent-api/src/agenda.rs`. Les droits, la place du
//! lecteur (R-AG5) et l'audience sous les droits de l'auteur (R-AG8) sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::agenda::{
    AjouterHoteCampagne, AnnulationEvenement, AnnulationReservation, ApercuPublication, AttenteVue,
    CampagneOuverteVue, CampagneVue, ChoixCreneau, CreneauCampagneVue, CreneauSemaine,
    DemandePublication, DemanderRdv, ElementAgenda, EvenementCree, EvenementDetail, FaitJournal,
    GenererCreneaux, HoteRdvVue, InscrireAttente, MarquerRdv, ModifEvenement, MotifRdv,
    NouvelEvenement, NouvelleCampagne, NouvelleReservation, NouvelleSerie, PlanningSalle,
    ProposerCreneaux, ProposerRdv, RapportReservation, RdvVue, RechercheSalle, ReponseCoupon,
    ReponseInvitation, ReservationVue, ReserverCreneau, SalleDispo, TypeAgenda, VueAgenda,
};
use ent_types::agenda::{
    ContexteLieux, DecisionReservation, LieuResume, ModificationReservation, RegleLieu,
};
use ent_types::agenda::{DupliquerCampagne, FicheRdv, LigneSoiree};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /agenda?du=&au=&sources=&eleve_id=` : mon agenda sur une plage de 42 jours au plus.
    pub async fn agenda_vue(
        &self,
        du: NaiveDate,
        au: NaiveDate,
        sources: &[&str],
        eleve_id: Option<Uuid>,
    ) -> Result<VueAgenda, ApiError> {
        let mut chemin = format!("/agenda?du={du}&au={au}");
        if !sources.is_empty() {
            chemin.push_str(&format!("&sources={}", sources.join(",")));
        }
        if let Some(e) = eleve_id {
            chemin.push_str(&format!("&eleve_id={e}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /agenda/evenements/{id}`.
    pub async fn agenda_evenement(&self, id: Uuid) -> Result<EvenementDetail, ApiError> {
        self.appel(Methode::Get, &format!("/agenda/evenements/{id}"), None)
            .await
    }

    /// `POST /agenda/evenements` : crée un brouillon.
    pub async fn agenda_creer_evenement(
        &self,
        n: &NouvelEvenement,
    ) -> Result<EvenementCree, ApiError> {
        self.appel(Methode::Post, "/agenda/evenements", Some(corps(n)?))
            .await
    }

    /// `PUT /agenda/evenements/{id}`.
    pub async fn agenda_modifier_evenement(
        &self,
        id: Uuid,
        m: &ModifEvenement,
    ) -> Result<EvenementDetail, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/evenements/{id}"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /agenda/evenements/{id}/apercu-publication` : combien de personnes, sans rien écrire.
    pub async fn agenda_apercu_publication(
        &self,
        id: Uuid,
        d: &DemandePublication,
    ) -> Result<ApercuPublication, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/evenements/{id}/apercu-publication"),
            Some(corps(d)?),
        )
        .await
    }

    /// `POST /agenda/evenements/{id}/publier` (avec l'empreinte de l'aperçu confirmé).
    pub async fn agenda_publier(
        &self,
        id: Uuid,
        d: &DemandePublication,
    ) -> Result<EvenementDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/evenements/{id}/publier"),
            Some(corps(d)?),
        )
        .await
    }

    /// `POST /agenda/evenements/{id}/annuler`.
    pub async fn agenda_annuler(
        &self,
        id: Uuid,
        a: &AnnulationEvenement,
    ) -> Result<EvenementDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/evenements/{id}/annuler"),
            Some(corps(a)?),
        )
        .await
    }

    /// `POST /agenda/evenements/{id}/reponse`.
    pub async fn agenda_repondre(
        &self,
        id: Uuid,
        r: &ReponseInvitation,
    ) -> Result<EvenementDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/evenements/{id}/reponse"),
            Some(corps(r)?),
        )
        .await
    }

    /// `POST /agenda/evenements/{id}/coupon`.
    pub async fn agenda_repondre_coupon(
        &self,
        id: Uuid,
        r: &ReponseCoupon,
    ) -> Result<EvenementDetail, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/evenements/{id}/coupon"),
            Some(corps(r)?),
        )
        .await
    }

    /// `GET /agenda/recherche?q=` : mes événements d'un an autour d'aujourd'hui, par titre ou lieu.
    pub async fn agenda_rechercher(&self, q: &str) -> Result<Vec<ElementAgenda>, ApiError> {
        let q = crate::encoder_requete(q);
        self.appel(Methode::Get, &format!("/agenda/recherche?q={q}"), None)
            .await
    }

    /// `POST /agenda/series` : crée les occurrences en brouillon.
    pub async fn agenda_creer_serie(&self, s: &NouvelleSerie) -> Result<EvenementCree, ApiError> {
        self.appel(Methode::Post, "/agenda/series", Some(corps(s)?))
            .await
    }

    /// `POST /agenda/evenements/{id}/dupliquer` : un brouillon à une autre date.
    pub async fn agenda_dupliquer(
        &self,
        id: Uuid,
        jour: NaiveDate,
    ) -> Result<EvenementCree, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/evenements/{id}/dupliquer"),
            Some(serde_json::json!({ "jour": jour })),
        )
        .await
    }

    pub async fn agenda_historique(&self, id: Uuid) -> Result<Vec<FaitJournal>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/evenements/{id}/historique"),
            None,
        )
        .await
    }

    /// Les types d'événements : intégrés et locaux de l'établissement.
    pub async fn agenda_types(&self) -> Result<Vec<TypeAgenda>, ApiError> {
        self.appel(Methode::Get, "/agenda/types", None).await
    }

    /// Ajouter un type local (réglage d'établissement).
    pub async fn agenda_creer_type(
        &self,
        code: &str,
        libelle: &str,
        famille: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/agenda/types",
            Some(serde_json::json!({ "code": code, "libelle": libelle, "famille": famille })),
        )
        .await
        .map(|_| ())
    }

    /// `POST /agenda/semaine` : ajoute un créneau à la feuille de semaine (`agenda.semaine.gerer`).
    pub async fn agenda_semaine_ajouter(
        &self,
        c: &CreneauSemaine,
    ) -> Result<EvenementCree, ApiError> {
        self.appel(Methode::Post, "/agenda/semaine", Some(corps(c)?))
            .await
    }
}

impl ApiClient {
    /// `POST /agenda/lieux/recherche` : salles libres sur un créneau (règle, emploi du temps, réservations).
    pub async fn agenda_rechercher_salles(
        &self,
        q: &RechercheSalle,
    ) -> Result<Vec<SalleDispo>, ApiError> {
        self.appel(Methode::Post, "/agenda/lieux/recherche", Some(corps(q)?))
            .await
    }

    /// `GET /agenda/lieux/{id}/planning?du=&au=` : plage de 42 jours au plus.
    pub async fn agenda_planning_salle(
        &self,
        salle: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<PlanningSalle, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/lieux/{salle}/planning?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /agenda/reservations?du=&au=` : mes réservations.
    pub async fn agenda_mes_reservations(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ReservationVue>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/reservations?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /agenda/reservations` : réserve (unitaire ou série) ; conflits dits par occurrence.
    pub async fn agenda_reserver_lieu(
        &self,
        n: &NouvelleReservation,
    ) -> Result<RapportReservation, ApiError> {
        self.appel(Methode::Post, "/agenda/reservations", Some(corps(n)?))
            .await
    }

    /// `POST /agenda/reservations/{id}/annuler`.
    pub async fn agenda_demander_echange_salle(
        &self,
        n: &ent_types::agenda::DemandeEchangeSalle,
    ) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/agenda/echanges-salle", Some(corps(n)?))
            .await
    }

    pub async fn agenda_annuler_reservation(
        &self,
        id: Uuid,
        a: &AnnulationReservation,
    ) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/reservations/{id}/annuler"),
            Some(corps(a)?),
        )
        .await
    }
}

impl ApiClient {
    /// `GET /agenda/lieux` : salles de l'établissement et leur règle.
    pub async fn agenda_lieux(&self) -> Result<Vec<LieuResume>, ApiError> {
        self.appel(Methode::Get, "/agenda/lieux", None).await
    }

    /// `GET /agenda/lieux/contexte` : droits, réglages, collègues, demandes à valider.
    pub async fn agenda_contexte_lieux(&self) -> Result<ContexteLieux, ApiError> {
        self.appel(Methode::Get, "/agenda/lieux/contexte", None)
            .await
    }

    /// `POST /agenda/reservations/{id}/modifier` : déplacer ou corriger (tout ou rien).
    pub async fn agenda_modifier_reservation(
        &self,
        id: Uuid,
        m: &ModificationReservation,
    ) -> Result<RapportReservation, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/reservations/{id}/modifier"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /agenda/reservations/{id}/decision` (204).
    pub async fn agenda_decider_reservation(
        &self,
        id: Uuid,
        d: &DecisionReservation,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/agenda/reservations/{id}/decision"),
            Some(corps(d)?),
        )
        .await
    }

    /// `GET /agenda/lieux/{id}/regle`.
    pub async fn agenda_regle_lieu(&self, salle: Uuid) -> Result<RegleLieu, ApiError> {
        self.appel(Methode::Get, &format!("/agenda/lieux/{salle}/regle"), None)
            .await
    }

    /// `PUT /agenda/lieux/{id}/regle`.
    pub async fn agenda_parametrer_lieu(
        &self,
        salle: Uuid,
        r: &RegleLieu,
    ) -> Result<RegleLieu, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/agenda/lieux/{salle}/regle"),
            Some(corps(r)?),
        )
        .await
    }

    /// `PUT /structure/parametres/{cle}` : réglage d'établissement (`referentiel.gerer`).
    pub async fn agenda_reglage_salles(
        &self,
        cle: &str,
        valeur: impl Into<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/structure/parametres/{cle}"),
                Some(corps(&serde_json::json!({ "valeur": valeur.into() }))?),
            )
            .await?;
        Ok(())
    }
}

// ───────────────────────── Rendez-vous individuels (lot AG4) ─────────────────────────

impl ApiClient {
    /// `GET /agenda/rdv` : mes rendez-vous, selon ma place (hôte, participant, informé).
    pub async fn agenda_rdv_miens(&self) -> Result<Vec<RdvVue>, ApiError> {
        self.appel(Methode::Get, "/agenda/rdv", None).await
    }

    /// `GET /agenda/rdv/hotes?eleve_id=` : à qui la famille peut demander un rendez-vous pour cet enfant.
    pub async fn agenda_rdv_hotes(&self, eleve: Uuid) -> Result<Vec<HoteRdvVue>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/rdv/hotes?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `POST /agenda/rdv/demandes` : la famille demande un rendez-vous (AGD-151).
    pub async fn agenda_rdv_demander(&self, d: &DemanderRdv) -> Result<RdvVue, ApiError> {
        self.appel(Methode::Post, "/agenda/rdv/demandes", Some(corps(d)?))
            .await
    }

    /// `POST /agenda/rdv` : le personnel propose des créneaux ou enregistre un rendez-vous convenu.
    pub async fn agenda_rdv_proposer(&self, p: &ProposerRdv) -> Result<RdvVue, ApiError> {
        self.appel(Methode::Post, "/agenda/rdv", Some(corps(p)?))
            .await
    }

    /// `GET /agenda/rdv/{id}/fiche` : la fiche de l'hôte (historique, rendez-vous précédents, suite).
    pub async fn agenda_rdv_fiche(&self, id: Uuid) -> Result<FicheRdv, ApiError> {
        self.appel(Methode::Get, &format!("/agenda/rdv/{id}/fiche"), None)
            .await
    }

    /// `POST /agenda/rdv/{id}/suite` (204) : note interne de l'hôte, jamais montrée aux familles.
    pub async fn agenda_rdv_suite(&self, id: Uuid, texte: &str) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/agenda/rdv/{id}/suite"),
            Some(serde_json::json!({ "texte": texte })),
        )
        .await
    }

    /// `POST /agenda/rdv/{id}/participants` : ajouter un collègue ou un responsable.
    pub async fn agenda_rdv_participant(&self, id: Uuid, user: Uuid) -> Result<RdvVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/rdv/{id}/participants"),
            Some(serde_json::json!({ "user_id": user })),
        )
        .await
    }

    /// `GET /agenda/campagnes` : les campagnes de l'organisateur.
    pub async fn agenda_campagnes(&self) -> Result<Vec<CampagneVue>, ApiError> {
        self.appel(Methode::Get, "/agenda/campagnes", None).await
    }

    pub async fn agenda_campagne_ma_soiree(&self) -> Result<Vec<LigneSoiree>, ApiError> {
        self.appel(Methode::Get, "/agenda/campagnes-ma-soiree", None)
            .await
    }

    pub async fn agenda_campagne_planning(&self, id: Uuid) -> Result<Vec<LigneSoiree>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/campagnes/{id}/planning"),
            None,
        )
        .await
    }

    pub async fn agenda_campagne_dupliquer(
        &self,
        id: Uuid,
        nom: &str,
    ) -> Result<CampagneVue, ApiError> {
        let n = DupliquerCampagne {
            nom: nom.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/agenda/campagnes/{id}/dupliquer"),
            Some(corps(&n)?),
        )
        .await
    }

    pub async fn agenda_campagne_creer(
        &self,
        n: &NouvelleCampagne,
    ) -> Result<CampagneVue, ApiError> {
        self.appel(Methode::Post, "/agenda/campagnes", Some(corps(n)?))
            .await
    }

    pub async fn agenda_campagne_hote(
        &self,
        id: Uuid,
        h: &AjouterHoteCampagne,
    ) -> Result<CampagneVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/campagnes/{id}/hotes"),
            Some(corps(h)?),
        )
        .await
    }

    /// Rend le nombre de créneaux créés.
    /// `POST /agenda/campagnes/{id}/hotes-classe` : tous les professeurs d'une classe deviennent hôtes.
    pub async fn agenda_campagne_hotes_classe(
        &self,
        id: Uuid,
        h: &ent_types::agenda::AjouterHotesClasse,
    ) -> Result<CampagneVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/campagnes/{id}/hotes-classe"),
            Some(corps(h)?),
        )
        .await
    }

    /// `GET /agenda/campagnes/{id}/sans-rdv` : élèves dont la famille n'a rien pris.
    pub async fn agenda_campagne_sans_rdv(
        &self,
        id: Uuid,
    ) -> Result<Vec<ent_types::agenda::EleveSansRdv>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/campagnes/{id}/sans-rdv"),
            None,
        )
        .await
    }

    /// `POST /agenda/campagnes/{id}/relancer` : écrit aux responsables ; rend le nombre de personnes prévenues.
    pub async fn agenda_campagne_relancer(&self, id: Uuid) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/campagnes/{id}/relancer"),
            None,
        )
        .await
    }

    pub async fn agenda_campagne_generer(
        &self,
        id: Uuid,
        g: &GenererCreneaux,
    ) -> Result<i64, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/campagnes/{id}/generer"),
            Some(corps(g)?),
        )
        .await
    }

    /// `action` : `ouvrir`, `suspendre` ou `fermer`.
    pub async fn agenda_campagne_statut(
        &self,
        id: Uuid,
        action: &str,
    ) -> Result<CampagneVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/campagnes/{id}/statut/{action}"),
            None,
        )
        .await
    }

    /// `GET /agenda/campagnes-ouvertes?eleve_id=` : ce que la famille peut réserver.
    pub async fn agenda_campagnes_ouvertes(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<CampagneOuverteVue>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/campagnes-ouvertes?eleve_id={eleve}"),
            None,
        )
        .await
    }

    pub async fn agenda_campagne_creneaux(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<CreneauCampagneVue>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/agenda/campagnes/{id}/creneaux?eleve_id={eleve}"),
            None,
        )
        .await
    }

    pub async fn agenda_campagne_reserver(
        &self,
        creneau: Uuid,
        eleve: Uuid,
    ) -> Result<RdvVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/campagne-creneaux/{creneau}/reserver"),
            Some(corps(&ReserverCreneau { eleve_id: eleve })?),
        )
        .await
    }

    pub async fn agenda_attente_inscrire(
        &self,
        campagne: Uuid,
        hote: Uuid,
        eleve: Uuid,
    ) -> Result<AttenteVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/campagnes/{campagne}/attente"),
            Some(corps(&InscrireAttente {
                hote_user_id: hote,
                eleve_id: eleve,
            })?),
        )
        .await
    }

    /// `POST /agenda/rdv/{id}/choisir`.
    pub async fn agenda_rdv_choisir(&self, id: Uuid, c: &ChoixCreneau) -> Result<RdvVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/rdv/{id}/choisir"),
            Some(corps(c)?),
        )
        .await
    }

    /// `POST /agenda/rdv/{id}/refuser`.
    pub async fn agenda_rdv_refuser(&self, id: Uuid, m: &MotifRdv) -> Result<RdvVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/rdv/{id}/refuser"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /agenda/rdv/{id}/annuler`.
    pub async fn agenda_rdv_annuler(&self, id: Uuid, m: &MotifRdv) -> Result<RdvVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/rdv/{id}/annuler"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /agenda/rdv/{id}/empechement` : « je ne peux plus », le serveur rouvre la proposition.
    pub async fn agenda_rdv_empechement(&self, id: Uuid, m: &MotifRdv) -> Result<RdvVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/rdv/{id}/empechement"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /agenda/rdv/{id}/creneaux` : l'hôte propose (ou repropose) des créneaux.
    pub async fn agenda_rdv_creneaux(
        &self,
        id: Uuid,
        p: &ProposerCreneaux,
    ) -> Result<RdvVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/rdv/{id}/creneaux"),
            Some(corps(p)?),
        )
        .await
    }

    /// `POST /agenda/rdv/{id}/marquer` : `honore` ou `non_venu`.
    pub async fn agenda_rdv_marquer(&self, id: Uuid, m: &MarquerRdv) -> Result<RdvVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/rdv/{id}/marquer"),
            Some(corps(m)?),
        )
        .await
    }
}
