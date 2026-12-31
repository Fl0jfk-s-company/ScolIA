//! Accueil, sorties au portail et mise en sûreté (socle 14) : routes `/accueil/*` et `/vs/sorties/*` d'`ent-api`. Les
//! droits (`accueil.*`, `sorties.*`) et les verdicts sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::accueil::*;
use ent_types::recherche_eleve::*;
use ent_types::sorties_portail::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Règle de sortie d'un niveau : créneaux que les familles peuvent ouvrir.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RegleSortieNiveau {
    pub niveau: String,
    pub matin_autorise: bool,
    pub midi_autorise: bool,
    pub soir_autorise: bool,
    pub choix_parent_interdit: bool,
}

/// Règle de sortie d'un régime (`EXT`, `DP`, `INT`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RegleSortieRegime {
    pub regime: String,
    pub matin_autorise: bool,
    pub midi_autorise: bool,
    pub soir_autorise: bool,
    pub choix_parent_interdit: bool,
}

impl ApiClient {
    pub async fn personnes_connues(&self, q: &str) -> Result<Vec<PersonneConnueDto>, ApiError> {
        let q: String = q.bytes().map(|b| format!("%{b:02X}")).collect();
        self.appel(Methode::Get, &format!("/accueil/personnes?q={q}"), None)
            .await
    }

    pub async fn rattacher_visiteur(&self, visite: Uuid, user: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/visites/{visite}/rattacher"),
            Some(json!({ "user_id": user })),
        )
        .await
        .map(|_| ())
    }

    pub async fn rapprochements(&self) -> Result<Vec<RapprochementDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/rapprochements", None)
            .await
    }

    pub async fn decider_rapprochement(&self, id: Uuid, meme: bool) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/rapprochements/{id}/decider"),
            Some(json!({ "meme_personne": meme })),
        )
        .await
        .map(|_| ())
    }

    pub async fn livraisons(&self) -> Result<Vec<LivraisonDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/livraisons", None).await
    }

    pub async fn recevoir_livraison(&self, b: &LivraisonSaisieDto) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/accueil/livraisons", corps(b)?)
            .await
            .map(|_| ())
    }

    pub async fn retirer_livraison(&self, id: Uuid, nom: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/livraisons/{id}/retrait"),
            Some(json!({ "nom": nom })),
        )
        .await
        .map(|_| ())
    }

    pub async fn designer_eleve_main_courante(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/main-courante/{id}/eleves"),
            Some(json!({ "eleve_id": eleve })),
        )
        .await
        .map(|_| ())
    }

    pub async fn faits_accueil_eleve(&self, eleve: Uuid) -> Result<Vec<McEntreeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/faits-accueil"),
            None,
        )
        .await
    }

    pub async fn acces_refuses(&self) -> Result<Vec<AccesRefuseDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/acces-refuses", None)
            .await
    }

    pub async fn refuser_acces(&self, b: &AccesRefuseSaisieDto) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/accueil/acces-refuses", corps(b)?)
            .await
            .map(|_| ())
    }

    pub async fn lever_acces_refuse(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/acces-refuses/{id}/lever"),
            Some(json!({ "motif": motif })),
        )
        .await
        .map(|_| ())
    }

    pub async fn acces_prestataires(&self) -> Result<Vec<AccesTemporaireDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/acces-temporaires", None)
            .await
    }

    pub async fn creer_acces_prestataire(
        &self,
        b: &AccesTemporaireSaisieDto,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/accueil/acces-temporaires", corps(b)?)
            .await
            .map(|_| ())
    }

    pub async fn clore_acces_prestataire(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/acces-temporaires/{id}/clore"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn reconnaitre_appelant(&self, numero: &str) -> Result<Vec<AppelantDto>, ApiError> {
        let n: String = numero
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '+')
            .collect();
        self.appel(
            Methode::Get,
            &format!("/accueil/appelant?numero={}", n.replace('+', "%2B")),
            None,
        )
        .await
    }

    pub async fn pilotage_accueil(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<PilotageLigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/pilotage?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn posture(&self) -> Result<PostureDto, ApiError> {
        self.appel(Methode::Get, "/accueil/posture", None).await
    }

    pub async fn regler_posture(&self, b: &PostureDto) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Put, "/accueil/posture", corps(b)?)
            .await
            .map(|_| ())
    }

    pub async fn visiteurs_presents(&self) -> Result<VisiteursPresentsDto, ApiError> {
        self.appel(Methode::Get, "/accueil/visites/presents", None)
            .await
    }

    pub async fn enregistrer_visite(&self, b: &VisiteSaisieDto) -> Result<VisiteDto, ApiError> {
        self.appel(Methode::Post, "/accueil/visites", corps(b)?)
            .await
    }

    pub async fn depart_visite(&self, id: Uuid) -> Result<VisiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accueil/visites/{id}/depart"),
            None,
        )
        .await
    }

    pub async fn personnes_autorisees(
        &self,
        eleve: Uuid,
    ) -> Result<PersonnesAutoriseesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/eleves/{eleve}/personnes-autorisees"),
            None,
        )
        .await
    }

    pub async fn remises(&self, du: NaiveDate, au: NaiveDate) -> Result<Vec<RemiseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/remises?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn remettre_eleve(&self, b: &RemiseSaisieDto) -> Result<RemiseDto, ApiError> {
        self.appel(Methode::Post, "/accueil/remises", corps(b)?)
            .await
    }

    /// `None` : aucune alerte en cours.
    pub async fn alerte_ouverte(&self) -> Result<Option<AlerteDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/alerte", None).await
    }

    pub async fn declencher_alerte(&self, b: &AlerteSaisieDto) -> Result<AlerteDto, ApiError> {
        self.appel(Methode::Post, "/accueil/alerte", corps(b)?)
            .await
    }

    /// Facultatif, après le déclenchement : « c'est bien moi » (mot de passe ou preuve de passkey).
    pub async fn confirmer_alerte(&self, id: Uuid, confirmation: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/alerte/{id}/confirmer"),
            Some(json!({ "confirmation": confirmation })),
        )
        .await
        .map(|_| ())
    }

    pub async fn lever_alerte(&self, id: Uuid) -> Result<AlerteDto, ApiError> {
        self.appel(Methode::Post, &format!("/accueil/alerte/{id}/lever"), None)
            .await
    }

    pub async fn presents_alerte(&self) -> Result<PresentsAlerteDto, ApiError> {
        self.appel(Methode::Get, "/accueil/alerte/presents", None)
            .await
    }

    pub async fn pointer_alerte(&self, eleve: Uuid, statut: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/accueil/alerte/pointages",
            Some(json!({ "eleve_id": eleve, "statut": statut })),
        )
        .await
        .map(|_| ())
    }

    /// Un témoin signale un danger (tout personnel).
    pub async fn signaler_danger(&self, b: &DangerSaisieDto) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/accueil/alerte/signalements", corps(b)?)
            .await
            .map(|_| ())
    }

    pub async fn signalements_danger(&self) -> Result<Vec<DangerDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/alerte/signalements", None)
            .await
    }

    pub async fn traiter_danger(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/alerte/signalements/{id}/traiter"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn decisions_alerte(&self, id: Uuid) -> Result<Vec<DecisionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/alerte/{id}/decisions"),
            None,
        )
        .await
    }

    pub async fn noter_decision_alerte(&self, id: Uuid, texte: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/alerte/{id}/decisions"),
            Some(json!({ "texte": texte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn reglage_alerte(&self) -> Result<AlerteReglageDto, ApiError> {
        self.appel(Methode::Get, "/accueil/alerte/reglage", None)
            .await
    }

    pub async fn regler_alerte(&self, r: &AlerteReglageDto) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Put, "/accueil/alerte/reglage", corps(r)?)
            .await
            .map(|_| ())
    }

    pub async fn demandes_sortie(&self) -> Result<Vec<DemandeSortiePortailDto>, ApiError> {
        self.appel(Methode::Get, "/vs/sorties/demandes", None).await
    }

    /// `GET /vs/sorties/regles` : règles de sortie par niveau (`sorties.gerer`).
    pub async fn regles_sortie_niveau(&self) -> Result<Vec<RegleSortieNiveau>, ApiError> {
        self.appel(Methode::Get, "/vs/sorties/regles", None).await
    }

    /// `GET /vs/sorties/regles-regime` : règles de sortie par régime.
    pub async fn regles_sortie_regime(&self) -> Result<Vec<RegleSortieRegime>, ApiError> {
        self.appel(Methode::Get, "/vs/sorties/regles-regime", None)
            .await
    }

    pub async fn enregistrer_regle_sortie_niveau(
        &self,
        r: &RegleSortieNiveau,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/vs/sorties/regles", corps(r)?)
            .await
            .map(|_| ())
    }

    pub async fn enregistrer_regle_sortie_regime(
        &self,
        r: &RegleSortieRegime,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/vs/sorties/regles-regime", corps(r)?)
            .await
            .map(|_| ())
    }

    pub async fn decider_demande_sortie(
        &self,
        id: Uuid,
        accepter: bool,
        note: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/vs/sorties/demandes/{id}/decider"),
            Some(json!({ "accepter": accepter, "decision_note": note })),
        )
        .await
        .map(|_| ())
    }

    /// Contrôle au portail : le jour et l'heure sont ceux du serveur (fuseau de l'établissement).
    pub async fn controler_sortie(
        &self,
        eleve: Uuid,
        creneau: &str,
    ) -> Result<ControlePortailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/vs/sorties/controle",
            Some(json!({ "eleve_id": eleve, "creneau": creneau })),
        )
        .await
    }

    /// Contrôle saisi après coup : jour et heure réels du passage, avec le motif de la saisie différée.
    pub async fn controle_apres_coup(
        &self,
        b: &ControleApresCoupDto,
    ) -> Result<ControlePortailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/vs/sorties/controle-apres-coup",
            Some(json!(b)),
        )
        .await
    }

    pub async fn controles_sortie(
        &self,
        jour: NaiveDate,
    ) -> Result<Vec<ControlePortailDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/vs/sorties/controles?jour={jour}"),
            None,
        )
        .await
    }
}

impl ApiClient {
    /// Main courante du jour (AC6).
    pub async fn main_courante_jour(&self) -> Result<McJourDto, ApiError> {
        self.appel(Methode::Get, "/accueil/main-courante", None)
            .await
    }

    pub async fn noter_main_courante(&self, b: &McSaisieDto) -> Result<McEntreeDto, ApiError> {
        self.appel(Methode::Post, "/accueil/main-courante", corps(b)?)
            .await
    }

    pub async fn corriger_main_courante(
        &self,
        id: Uuid,
        b: &McSaisieDto,
    ) -> Result<McEntreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accueil/main-courante/{id}/correction"),
            corps(b)?,
        )
        .await
    }

    pub async fn suivre_main_courante(
        &self,
        id: Uuid,
        texte: &str,
    ) -> Result<McEntreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accueil/main-courante/{id}/suite"),
            Some(json!({ "texte": texte })),
        )
        .await
    }

    pub async fn main_courante_a_suivre(&self) -> Result<Vec<McEntreeDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/main-courante/a-suivre", None)
            .await
    }

    pub async fn qualifier_main_courante(
        &self,
        id: Uuid,
        b: &McQualificationDto,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/main-courante/{id}/qualification"),
            corps(b)?,
        )
        .await
        .map(|_| ())
    }

    pub async fn recapitulatif_faits(&self, id: Uuid) -> Result<McRecapitulatifDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/main-courante/{id}/faits-etablissement"),
            None,
        )
        .await
    }

    pub async fn main_courante_historique(
        &self,
        du: &str,
        au: &str,
    ) -> Result<Vec<McEntreeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/main-courante/historique?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn main_courante_reglage(&self) -> Result<McReglageDto, ApiError> {
        self.appel(Methode::Get, "/accueil/main-courante/reglage", None)
            .await
    }

    pub async fn regler_main_courante(&self, b: &McReglageDto) -> Result<McReglageDto, ApiError> {
        self.appel(Methode::Put, "/accueil/main-courante/reglage", corps(b)?)
            .await
    }
}

impl ApiClient {
    /// Demandes de sortie exceptionnelle d'un élève, tous statuts.
    pub async fn demandes_sortie_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<DemandeSortiePortailDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/sorties/demandes"),
            None,
        )
        .await
    }

    pub async fn demander_sortie(
        &self,
        eleve: Uuid,
        jour: NaiveDate,
        creneau: &str,
        motif: &str,
    ) -> Result<DemandeSortiePortailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/sorties/demandes"),
            Some(json!({ "jour": jour, "creneau": creneau, "motif": motif })),
        )
        .await
    }

    pub async fn recherches_eleves(&self) -> Result<Vec<RechercheDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/recherches", None).await
    }

    pub async fn recherche_eleve(&self, id: Uuid) -> Result<RechercheDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/accueil/recherches/{id}"), None)
            .await
    }

    pub async fn ouvrir_recherche(
        &self,
        eleve: Uuid,
        origine: &str,
    ) -> Result<RechercheDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/accueil/recherches",
            Some(json!({ "eleve_id": eleve, "origine": origine })),
        )
        .await
    }

    pub async fn noter_etape_recherche(
        &self,
        id: Uuid,
        code: &str,
        note: &str,
    ) -> Result<RechercheDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accueil/recherches/{id}/etapes"),
            Some(json!({ "code": code, "note": note })),
        )
        .await
    }

    pub async fn clore_recherche(
        &self,
        id: Uuid,
        b: &ClotureRechercheDto,
    ) -> Result<RechercheDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accueil/recherches/{id}/cloture"),
            corps(b)?,
        )
        .await
    }
}

impl ApiClient {
    /// Choix de sortie d'un élève, tels que la famille les voit.
    pub async fn choix_sortie(&self, eleve: Uuid) -> Result<ChoixSortieDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/sorties/choix"),
            None,
        )
        .await
    }

    /// `GET /eleves/{id}/sorties/aujourdhui` : journée écourtée de l'élève, ou rien.
    pub async fn sortie_anticipee(
        &self,
        eleve: Uuid,
    ) -> Result<Option<ent_types::sorties_portail::SortieAnticipeeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/sorties/aujourdhui"),
            None,
        )
        .await
    }

    /// `GET /vs/sorties/anticipees` : les journées écourtées du jour.
    pub async fn sorties_anticipees(
        &self,
    ) -> Result<Vec<ent_types::sorties_portail::SortieAnticipeeDto>, ApiError> {
        self.appel(Methode::Get, "/vs/sorties/anticipees", None)
            .await
    }

    pub async fn enregistrer_choix_sortie(
        &self,
        eleve: Uuid,
        matin: bool,
        midi: bool,
        soir: bool,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Put,
            &format!("/eleves/{eleve}/sorties"),
            Some(json!({ "matin": matin, "midi": midi, "soir": soir })),
        )
        .await
        .map(|_| ())
    }

    async fn geste_sortie(
        &self,
        chemin: String,
        corps_: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, &chemin, corps_)
            .await
            .map(|_| ())
    }

    pub async fn annuler_demande_sortie_eleve(
        &self,
        eleve: Uuid,
        id: Uuid,
    ) -> Result<(), ApiError> {
        self.geste_sortie(
            format!("/eleves/{eleve}/sorties/demandes/{id}/annuler"),
            None,
        )
        .await
    }

    pub async fn sorties_du_jour(&self) -> Result<Vec<SortieDuJourDto>, ApiError> {
        self.appel(Methode::Get, "/vs/sorties/jour", None).await
    }

    /// Départ (`retour = false`) ou retour d'une sortie acceptée.
    pub async fn pointer_sortie(&self, id: Uuid, retour: bool) -> Result<(), ApiError> {
        let geste = if retour { "retour" } else { "depart" };
        self.geste_sortie(format!("/vs/sorties/demandes/{id}/{geste}"), None)
            .await
    }

    pub async fn sortie_imperieuse(&self, b: &SortieImperieuseSaisieDto) -> Result<(), ApiError> {
        self.geste_sortie("/vs/sorties/imperieuse".into(), corps(b)?)
            .await
    }

    pub async fn restrictions_sortie(&self) -> Result<Vec<RestrictionDto>, ApiError> {
        self.appel(Methode::Get, "/vs/sorties/restrictions", None)
            .await
    }

    pub async fn poser_restriction_sortie(&self, b: &RestrictionSaisieDto) -> Result<(), ApiError> {
        self.geste_sortie("/vs/sorties/restrictions".into(), corps(b)?)
            .await
    }

    pub async fn lever_restriction_sortie(&self, id: Uuid) -> Result<(), ApiError> {
        self.geste_sortie(format!("/vs/sorties/restrictions/{id}/levee"), None)
            .await
    }

    pub async fn signaler_depart(&self, b: &DepartSaisieDto) -> Result<(), ApiError> {
        self.geste_sortie("/vs/sorties/parti".into(), corps(b)?)
            .await
    }

    pub async fn controler_carte(
        &self,
        numero: &str,
        creneau: &str,
    ) -> Result<ControlePortailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/vs/sorties/controle-carte",
            Some(json!({ "numero": numero, "creneau": creneau })),
        )
        .await
    }

    pub async fn accords_classe(&self, classe: &str) -> Result<Vec<AccordClasseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/vs/sorties/accords?classe={}",
                crate::communication::encoder_requete(classe)
            ),
            None,
        )
        .await
    }

    pub async fn relancer_accords(&self, classe: &str) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!(
                "/vs/sorties/accords/relance?classe={}",
                crate::communication::encoder_requete(classe)
            ),
            None,
        )
        .await
    }

    pub async fn changement_site_autorise(&self) -> Result<bool, ApiError> {
        #[derive(serde::Deserialize)]
        struct Param {
            autoriser_changement_site: bool,
        }
        let p: Param = self.appel(Methode::Get, "/vs/sorties/param", None).await?;
        Ok(p.autoriser_changement_site)
    }

    pub async fn regler_changement_site(&self, autorise: bool) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Put,
            "/vs/sorties/param",
            Some(json!({ "autoriser_changement_site": autorise })),
        )
        .await
        .map(|_| ())
    }
}

impl ApiClient {
    pub async fn ppms(&self) -> Result<Vec<PpmsElementDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/ppms", None).await
    }

    pub async fn creer_ppms(&self, b: &PpmsSaisieDto) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/accueil/ppms", corps(b)?)
            .await
            .map(|_| ())
    }

    pub async fn modifier_ppms(&self, id: Uuid, b: &PpmsSaisieDto) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Put, &format!("/accueil/ppms/{id}"), corps(b)?)
            .await
            .map(|_| ())
    }

    pub async fn ppms_fichiers(&self) -> Result<Vec<PpmsFichierDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/ppms/fichiers", None)
            .await
    }

    pub async fn joindre_fichier_ppms(
        &self,
        element: Uuid,
        b: &PpmsFichierSaisieDto,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/ppms/{element}/fichiers"),
            corps(b)?,
        )
        .await
        .map(|_| ())
    }

    pub async fn retirer_fichier_ppms(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Delete,
            &format!("/accueil/ppms/fichiers/{id}"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn version_ppms(&self) -> Result<Option<PpmsVersionDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/ppms/version", None)
            .await
    }

    pub async fn publier_ppms(&self, note: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/accueil/ppms/version",
            Some(json!({ "note": note })),
        )
        .await
        .map(|_| ())
    }

    pub async fn accuser_ppms(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/ppms/version/{id}/lu"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn avertir_familles_ppms(&self, element: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/ppms/{element}/avertir-familles"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn supprimer_ppms(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Delete, &format!("/accueil/ppms/{id}"), None)
            .await
            .map(|_| ())
    }
}
