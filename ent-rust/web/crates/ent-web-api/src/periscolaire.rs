//! Périscolaire et transports (socle 43, lots P0 et T0) : routes `/periscolaire/…` et `/transports/…` d'`ent-api`,
//! inchangées. Droits `periscolaire.*` et `transport.*` décidés par le serveur ; types d'`ent-types::periscolaire`.

use ent_types::periscolaire::ReglageFinDto;
use ent_types::periscolaire::{
    AbonnementDto, ActiviteDto, ActiviteFamilleDto, AvisTransportDto, EncadrementDto,
    EtatTransportDto, InscriptionDto, LigneAFacturerDto, LigneDto, MonteeDto, PersonneHabiliteeDto,
    PerturbationDto, RemiseDto, ResultatFacturationDto, ResultatImportDto, SeanceAppelDto,
    SeanceDto, SeanceFamilleDto,
};
use ent_types::periscolaire::{AttenduDto, GrilleLigneDto, HorsCoursDto, OuvertureAppelDto};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /periscolaire/activites`.
    pub async fn periscolaire_activites(&self) -> Result<Vec<ActiviteDto>, ApiError> {
        self.appel(Methode::Get, "/periscolaire/activites", None)
            .await
    }

    /// `POST /periscolaire/activites` (201) ; corps : `CreerActiviteBody`.
    pub async fn periscolaire_creer_activite(&self, corps: Value) -> Result<ActiviteDto, ApiError> {
        self.appel(Methode::Post, "/periscolaire/activites", Some(corps))
            .await
    }

    /// `POST /periscolaire/activites/{id}/etat` : `ouverte`, `close` ou `annulee`.
    pub async fn periscolaire_changer_etat(
        &self,
        id: Uuid,
        etat: &str,
    ) -> Result<ActiviteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/activites/{id}/etat"),
            Some(json!({ "etat": etat })),
        )
        .await
    }

    /// `PUT /periscolaire/activites/{id}` ; corps : `CreerActiviteBody` (le code et la nature ne changent pas).
    pub async fn periscolaire_modifier_activite(
        &self,
        id: Uuid,
        corps: Value,
    ) -> Result<ActiviteDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/periscolaire/activites/{id}"),
            Some(corps),
        )
        .await
    }

    /// `POST /transports/abonnements/{id}/non-monte` (201) : `matin` ou `soir`.
    pub async fn transports_non_monte(&self, abonnement: Uuid, sens: &str) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/transports/abonnements/{abonnement}/non-monte"),
            Some(json!({ "sens": sens })),
        )
        .await
    }

    /// `GET /periscolaire/purges` : ce qui est échu selon la conservation validée.
    pub async fn periscolaire_purges(
        &self,
    ) -> Result<Vec<ent_types::internat_pilotage::PurgeInternatDto>, ApiError> {
        self.appel(Methode::Get, "/periscolaire/purges", None).await
    }

    pub async fn periscolaire_purger(
        &self,
        categorie: &str,
    ) -> Result<ent_types::internat_pilotage::PurgeInternatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/purges/{categorie}"),
            None,
        )
        .await
    }

    /// `GET /famille/transports/jour` : les avis de car du jour, pour toutes les familles.
    pub async fn famille_etat_transports(&self) -> Result<Vec<EtatTransportDto>, ApiError> {
        self.appel(Methode::Get, "/famille/transports/jour", None)
            .await
    }

    /// `GET /periscolaire/activites/{id}/inscriptions`.
    pub async fn periscolaire_inscriptions(
        &self,
        id: Uuid,
    ) -> Result<Vec<InscriptionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/activites/{id}/inscriptions"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/activites/{id}/inscriptions` (201) : autorisation facultative (date du jour au plus).
    pub async fn periscolaire_inscrire(
        &self,
        activite: Uuid,
        eleve: Uuid,
        autorisation: Option<(String, &str)>,
    ) -> Result<InscriptionDto, ApiError> {
        let corps = match autorisation {
            Some((date, source)) => {
                json!({ "eleve_id": eleve, "autorisee_le": date, "autorisation_source": source })
            }
            None => json!({ "eleve_id": eleve }),
        };
        self.appel(
            Methode::Post,
            &format!("/periscolaire/activites/{activite}/inscriptions"),
            Some(corps),
        )
        .await
    }

    /// `POST /periscolaire/inscriptions/{id}/autorisation`.
    pub async fn periscolaire_autoriser(
        &self,
        id: Uuid,
        date: &str,
        source: &str,
    ) -> Result<InscriptionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/inscriptions/{id}/autorisation"),
            Some(json!({ "autorisee_le": date, "autorisation_source": source })),
        )
        .await
    }

    /// `POST /periscolaire/inscriptions/{id}/retrait`.
    pub async fn periscolaire_retirer(
        &self,
        id: Uuid,
        motif: &str,
        decision: Option<String>,
    ) -> Result<InscriptionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/inscriptions/{id}/retrait"),
            Some(json!({ "motif": motif, "decision": decision })),
        )
        .await
    }

    /// `GET /periscolaire/activites/{id}/seances`.
    pub async fn periscolaire_seances(&self, id: Uuid) -> Result<Vec<SeanceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/activites/{id}/seances"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/activites/{id}/seances` : génère les séances entre deux dates (`AAAA-MM-JJ`).
    pub async fn periscolaire_generer_seances(
        &self,
        id: Uuid,
        du: &str,
        au: &str,
    ) -> Result<Vec<SeanceDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/activites/{id}/seances"),
            Some(json!({ "du": du, "au": au })),
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/annulation`.
    pub async fn periscolaire_annuler_seance(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<SeanceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{id}/annulation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /periscolaire/seances/{id}/appel`.
    pub async fn periscolaire_lire_appel(&self, id: Uuid) -> Result<SeanceAppelDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/seances/{id}/appel"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/appel` : un statut (`present`, `absent`, `excuse`) par élève.
    pub async fn periscolaire_faire_appel(
        &self,
        id: Uuid,
        presences: &[(Uuid, &str)],
    ) -> Result<SeanceAppelDto, ApiError> {
        let l: Vec<Value> = presences
            .iter()
            .map(|(e, s)| json!({ "eleve_id": e, "statut": s }))
            .collect();
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{id}/appel"),
            Some(json!({ "presences": l })),
        )
        .await
    }

    /// `GET /periscolaire/seances/{id}/attendus` : la liste proposée à l'appel.
    pub async fn periscolaire_attendus(&self, seance: Uuid) -> Result<Vec<AttenduDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/seances/{seance}/attendus"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/ponctuel` : `present`, `absent` ou `None` (retour à la grille).
    pub async fn periscolaire_ponctuel(
        &self,
        seance: Uuid,
        eleve: Uuid,
        sens: Option<&str>,
    ) -> Result<Vec<AttenduDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{seance}/ponctuel"),
            Some(json!({ "eleve_id": eleve, "sens": sens })),
        )
        .await
    }

    /// `GET /periscolaire/activites/{id}/grille`.
    pub async fn periscolaire_grille(
        &self,
        activite: Uuid,
    ) -> Result<Vec<GrilleLigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/activites/{activite}/grille"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/inscriptions/{id}/grille`.
    pub async fn periscolaire_poser_grille(
        &self,
        inscription: Uuid,
        jours: &[i16],
    ) -> Result<GrilleLigneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/inscriptions/{inscription}/grille"),
            Some(json!({ "jours": jours })),
        )
        .await
    }

    /// `GET /periscolaire/hors-cours` : le tableau du jour.
    pub async fn periscolaire_hors_cours(&self) -> Result<HorsCoursDto, ApiError> {
        self.appel(Methode::Get, "/periscolaire/hors-cours", None)
            .await
    }

    pub async fn periscolaire_reglage_fin(&self) -> Result<ReglageFinDto, ApiError> {
        self.appel(Methode::Get, "/periscolaire/reglage-fin", None)
            .await
    }

    pub async fn periscolaire_definir_reglage_fin(&self, delai: i16) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/periscolaire/reglage-fin",
            Some(json!({ "delai_non_recuperes_min": delai })),
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/depart` : `seul`, `car` ou `internat`.
    pub async fn periscolaire_depart(
        &self,
        seance: Uuid,
        eleve: Uuid,
        mode: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{seance}/depart"),
            Some(json!({ "eleve_id": eleve, "mode": mode })),
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/appel-assiduite` : ouvre (ou retrouve) l'appel du socle 12.
    pub async fn periscolaire_appel_assiduite(
        &self,
        seance: Uuid,
    ) -> Result<OuvertureAppelDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{seance}/appel-assiduite"),
            None,
        )
        .await
    }

    /// `GET /periscolaire/a-facturer`.
    pub async fn periscolaire_a_facturer(&self) -> Result<Vec<LigneAFacturerDto>, ApiError> {
        self.appel(Methode::Get, "/periscolaire/a-facturer", None)
            .await
    }

    /// `POST /periscolaire/facturation` : met en facturation (socle 24) les lignes à facturer, sous l'article choisi.
    pub async fn periscolaire_facturer(
        &self,
        article_id: Uuid,
    ) -> Result<ResultatFacturationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/periscolaire/facturation",
            Some(json!({ "article_id": article_id })),
        )
        .await
    }

    /// `GET /transports/lignes`.
    pub async fn transports_lignes(&self) -> Result<Vec<LigneDto>, ApiError> {
        self.appel(Methode::Get, "/transports/lignes", None).await
    }

    /// `POST /transports/lignes` (201) ; corps : `CreerLigneBody`.
    pub async fn transports_creer_ligne(&self, corps: Value) -> Result<LigneDto, ApiError> {
        self.appel(Methode::Post, "/transports/lignes", Some(corps))
            .await
    }

    /// `POST /transports/lignes/{id}/abonnements` (201) ; corps : `AbonnerBody`.
    pub async fn transports_abonner(
        &self,
        ligne: Uuid,
        corps: Value,
    ) -> Result<AbonnementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/transports/lignes/{ligne}/abonnements"),
            Some(corps),
        )
        .await
    }

    /// `POST /transports/abonnements/{id}/cloture`.
    pub async fn transports_clore(&self, id: Uuid, au: &str) -> Result<AbonnementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/transports/abonnements/{id}/cloture"),
            Some(json!({ "au": au })),
        )
        .await
    }

    /// `GET /transports/lignes/{id}/montees?jour=…&arret_id=…` : qui monte ce jour-là.
    pub async fn transports_montees(
        &self,
        ligne: Uuid,
        jour: &str,
        arret: Option<Uuid>,
    ) -> Result<Vec<MonteeDto>, ApiError> {
        let mut chemin = format!("/transports/lignes/{ligne}/montees?jour={jour}");
        if let Some(a) = arret {
            chemin.push_str(&format!("&arret_id={a}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /transports/import` : `apercu = true` ne retient rien ; chaque ligne est acceptée ou refusée avec un code.
    pub async fn transports_importer(
        &self,
        lignes: Vec<Value>,
        apercu: bool,
    ) -> Result<ResultatImportDto, ApiError> {
        self.appel(
            Methode::Post,
            "/transports/import",
            Some(json!({ "lignes": lignes, "apercu": apercu })),
        )
        .await
    }

    /// `GET /famille/periscolaire/activites` : pour chaque enfant, activités ouvertes et état de l'inscription.
    pub async fn famille_activites(&self) -> Result<Vec<ActiviteFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/famille/periscolaire/activites", None)
            .await
    }

    /// `POST /famille/periscolaire/activites/{id}/inscription` : la demande du responsable vaut autorisation.
    pub async fn famille_demander_inscription(
        &self,
        activite: Uuid,
        eleve: Uuid,
    ) -> Result<InscriptionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/periscolaire/activites/{activite}/inscription"),
            Some(json!({ "eleve_id": eleve })),
        )
        .await
    }

    /// `POST /famille/periscolaire/inscriptions/{id}/retrait`.
    pub async fn famille_retirer_inscription(&self, id: Uuid) -> Result<InscriptionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/periscolaire/inscriptions/{id}/retrait"),
            None,
        )
        .await
    }

    /// `GET /famille/periscolaire/calendrier` : séances des 30 prochains jours.
    pub async fn famille_calendrier_periscolaire(&self) -> Result<Vec<SeanceFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/famille/periscolaire/calendrier", None)
            .await
    }

    /// PSC-132 : la famille prend la place proposée.
    pub async fn famille_accepter_place(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/periscolaire/inscriptions/{id}/accepter"),
            None,
        )
        .await
    }

    pub async fn periscolaire_accepter_place(&self, inscription: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/inscriptions/{inscription}/accepter"),
            None,
        )
        .await
    }

    pub async fn periscolaire_places_reservees(
        &self,
        activite: Uuid,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/activites/{activite}/places-reservees"),
            None,
        )
        .await
    }

    pub async fn periscolaire_reserver_places(
        &self,
        activite: Uuid,
        nombre: i64,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Put,
            &format!("/periscolaire/activites/{activite}/places-reservees"),
            Some(serde_json::json!({ "nombre": nombre })),
        )
        .await
        .map(|_| ())
    }

    pub async fn periscolaire_place_reservee(&self, inscription: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/inscriptions/{inscription}/place-reservee"),
            None,
        )
        .await
    }

    pub async fn periscolaire_delai_attente(&self) -> Result<i64, ApiError> {
        let v: serde_json::Value = self
            .appel(Methode::Get, "/periscolaire/reglage-attente", None)
            .await?;
        Ok(v["nombre"].as_i64().unwrap_or(0))
    }

    pub async fn periscolaire_regler_delai_attente(&self, nombre: i64) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Put,
            "/periscolaire/reglage-attente",
            Some(serde_json::json!({ "nombre": nombre })),
        )
        .await
        .map(|_| ())
    }

    pub async fn periscolaire_etat_facturation(
        &self,
        du: chrono::NaiveDate,
        au: chrono::NaiveDate,
    ) -> Result<Vec<serde_json::Value>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/etat-facturation?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn periscolaire_heures(
        &self,
        du: chrono::NaiveDate,
        au: chrono::NaiveDate,
    ) -> Result<Vec<serde_json::Value>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/heures?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /famille/periscolaire/seances/{id}/depart` : départ anticipé annoncé (ou retiré).
    pub async fn famille_depart_annonce(
        &self,
        seance: Uuid,
        eleve_id: Uuid,
        heure: Option<chrono::NaiveTime>,
        avec: &str,
        retirer: bool,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/famille/periscolaire/seances/{seance}/depart"),
            Some(json!({ "eleve_id": eleve_id, "heure": heure, "avec": avec, "retirer": retirer })),
        )
        .await
    }

    /// `POST /famille/periscolaire/seances/{id}/absence` : « ne viendra pas » (ou retrait de l'annonce).
    pub async fn famille_absence_periscolaire(
        &self,
        seance: Uuid,
        eleve_id: Uuid,
        absent: bool,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve_id, "absent": absent });
        self.appel::<()>(
            Methode::Post,
            &format!("/famille/periscolaire/seances/{seance}/absence"),
            Some(corps),
        )
        .await
    }

    /// `POST /transports/lignes/{id}/avis` : prévient les familles abonnées (annulée, retard, grève…).
    pub async fn transports_avis(
        &self,
        ligne: Uuid,
        nature: &str,
        jour: Option<&str>,
        retard_minutes: Option<i16>,
    ) -> Result<AvisTransportDto, ApiError> {
        let corps = json!({ "nature": nature, "jour": jour, "retard_minutes": retard_minutes });
        self.appel(
            Methode::Post,
            &format!("/transports/lignes/{ligne}/avis"),
            Some(corps),
        )
        .await
    }

    /// `GET /periscolaire/seances/{id}/remise/{eleve_id}` : personnes habilitées à reprendre l'enfant aujourd'hui.
    pub async fn periscolaire_habilitees(
        &self,
        seance: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<PersonneHabiliteeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/seances/{seance}/remise/{eleve}"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/remise` (201) : enregistre la remise de l'enfant.
    pub async fn periscolaire_remettre(
        &self,
        seance: Uuid,
        eleve: Uuid,
        personne: Uuid,
    ) -> Result<RemiseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{seance}/remise"),
            Some(json!({ "eleve_id": eleve, "personne_id": personne })),
        )
        .await
    }

    /// `GET /periscolaire/seances/{id}/encadrement`.
    pub async fn periscolaire_encadrement(&self, seance: Uuid) -> Result<EncadrementDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/seances/{seance}/encadrement"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/renfort` : second encadrant de la séance.
    pub async fn periscolaire_renfort(
        &self,
        seance: Uuid,
        agent_id: Uuid,
        retirer: bool,
    ) -> Result<EncadrementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{seance}/renfort"),
            Some(json!({ "agent_id": agent_id, "retirer": retirer })),
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/derogation-capacite` : décision motivée de la direction.
    pub async fn periscolaire_derogation_capacite(
        &self,
        seance: Uuid,
        motif: &str,
    ) -> Result<EncadrementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{seance}/derogation-capacite"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /periscolaire/seances/{id}/suppleant` : pose (ou retire, `None`) l'agent remplaçant.
    pub async fn periscolaire_poser_suppleant(
        &self,
        seance: Uuid,
        agent: Option<Uuid>,
    ) -> Result<SeanceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/seances/{seance}/suppleant"),
            Some(json!({ "agent_id": agent })),
        )
        .await
    }

    /// `GET /transports/perturbations` : avis du jour et élèves touchés.
    pub async fn transports_perturbations(&self) -> Result<Vec<PerturbationDto>, ApiError> {
        self.appel(Methode::Get, "/transports/perturbations", None)
            .await
    }
}
