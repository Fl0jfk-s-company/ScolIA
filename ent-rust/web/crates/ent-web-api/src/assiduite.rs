//! Assiduité (socle 12, AS14) : appel v2, épisodes d'absence, qualification, justificatifs, avis aux
//! familles, vue de la famille. Routes de `ent-api/src/assiduite.rs` et `assiduite_familles.rs` ; les
//! droits (`appel.faire`, `absences.lire_motif`, `absences.qualifier`, `assiduite.suivre`, lien de
//! famille…) sont décidés par le serveur, qui répond de la même façon à « interdit » et « inexistant ».
//! Les types JSON sont ceux d'`ent-types::assiduite`.

use chrono::NaiveDate;
use ent_types::assiduite::{
    ApercuMasseDto, AppelV2Dto, AvisDemiJourneeDto, BilanMasseDto, CommunicationFamilleDto,
    ContactDto, CorrigerLigneBody, CourrierAFaireDto, CourrierDto, DeclarerMissionBody,
    DeposerJustificatifBody, DetailEpisodeDto, EpisodeDto, EpisodeSansReponseDto,
    EpisodeVueFamilleDto, EpisodeVueProfesseurDto, FeuilleSecoursClasseDto, HistoLigneDto,
    IncoherenceV2Dto, JustificatifDto, LectureJustificatifDto, LienJustificatifDto,
    LigneMaClasseDto, LotFeuilleBody, LotFeuilleDto, MissionDelegueDto, MotifAsdDto,
    NatureMotifDto, NumeroFauxDto, ParamFamilleDto, PauseRelanceDto, PointerLigneBody,
    QualifierEpisodeBody, RectificationDto, RegleAsdDto, RequalifierEpisodeBody,
    SelectionMasseBody, SituationAccueilDto, ValiderAppelBody,
};
use serde_json::Value;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Filtre de `GET /assiduite/episodes` (valeurs de la liste fermée du serveur, sans encodage).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FiltreEpisodesApi {
    pub eleve_id: Option<Uuid>,
    pub depuis: Option<NaiveDate>,
    pub jusqu_au: Option<NaiveDate>,
    /// `a_qualifier` (défaut serveur), `qualifie`, `retire`, `tous`.
    pub etat: Option<&'static str>,
    pub avec_justificatif: Option<bool>,
    pub limite: Option<u32>,
    /// CPE référent : `true` pour voir tout l'établissement.
    pub tous_niveaux: Option<bool>,
}

impl FiltreEpisodesApi {
    /// Chaîne de requête (avec le « ? » initial) ; vide sans paramètre.
    pub fn requete(&self) -> String {
        let mut p: Vec<String> = Vec::new();
        if let Some(e) = self.eleve_id {
            p.push(format!("eleve_id={e}"));
        }
        if let Some(d) = self.depuis {
            p.push(format!("depuis={d}"));
        }
        if let Some(d) = self.jusqu_au {
            p.push(format!("jusqu_au={d}"));
        }
        if let Some(e) = self.etat {
            p.push(format!("etat={e}"));
        }
        if let Some(j) = self.avec_justificatif {
            p.push(format!("avec_justificatif={j}"));
        }
        if let Some(l) = self.limite {
            p.push(format!("limite={l}"));
        }
        if let Some(t) = self.tous_niveaux {
            p.push(format!("tous_niveaux={t}"));
        }
        if p.is_empty() {
            String::new()
        } else {
            format!("?{}", p.join("&"))
        }
    }
}

impl ApiClient {
    // ── Appel v2 ─────────────────────────────────────────────────────────────────────────────

    /// `GET /appels/{id}/v2` : lignes pré-remplies, récapitulatif, état.
    pub async fn appel_v2(&self, appel_id: Uuid) -> Result<AppelV2Dto, ApiError> {
        self.appel(Methode::Get, &format!("/appels/{appel_id}/v2"), None)
            .await
    }

    /// `POST /appels/{id}/v2/lignes` : pointe un élève (immédiat, historisé).
    pub async fn pointer_ligne(
        &self,
        appel_id: Uuid,
        saisie: &PointerLigneBody,
    ) -> Result<ent_types::assiduite::LigneAppelV2Dto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/appels/{appel_id}/v2/lignes"),
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /appels/{id}/v2/valider` : « Appel fait ».
    /// `POST /appels/{id}/v2/lot` : les lignes modifiées et « Appel fait » en une requête.
    pub async fn envoyer_feuille(
        &self,
        appel_id: Uuid,
        lot: &LotFeuilleBody,
    ) -> Result<LotFeuilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/appels/{appel_id}/v2/lot"),
            Some(corps(lot)?),
        )
        .await
    }

    pub async fn valider_appel_v2(
        &self,
        appel_id: Uuid,
        confirme_non_pointes: bool,
    ) -> Result<AppelV2Dto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/appels/{appel_id}/v2/valider"),
            Some(corps(&ValiderAppelBody {
                confirme_non_pointes,
            })?),
        )
        .await
    }

    /// `POST /appels/{id}/v2/corrections` : correction d'une ligne (l'intervenant le jour même).
    pub async fn corriger_ligne(
        &self,
        appel_id: Uuid,
        correction: &CorrigerLigneBody,
    ) -> Result<ent_types::assiduite::LigneAppelV2Dto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/appels/{appel_id}/v2/corrections"),
            Some(corps(correction)?),
        )
        .await
    }

    /// `GET /appels/{id}/lignes/{eleve}/historique`.
    pub async fn historique_ligne(
        &self,
        appel_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<HistoLigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/appels/{appel_id}/lignes/{eleve_id}/historique"),
            None,
        )
        .await
    }

    /// `GET /appels/{id}/incoherences`.
    pub async fn incoherences_appel(
        &self,
        appel_id: Uuid,
    ) -> Result<Vec<IncoherenceV2Dto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/appels/{appel_id}/incoherences"),
            None,
        )
        .await
    }

    // ── Épisodes, qualification, justificatifs ───────────────────────────────────────────────

    /// `GET /assiduite/episodes` (vie scolaire : `absences.lire_motif`).
    /// Classes d'un CPE référent ; vide : la file montre tout l'établissement.
    pub async fn perimetre_absences(&self) -> Result<Vec<String>, ApiError> {
        self.appel(Methode::Get, "/assiduite/mon-perimetre", None)
            .await
    }

    pub async fn episodes(&self, filtre: &FiltreEpisodesApi) -> Result<Vec<EpisodeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/episodes{}", filtre.requete()),
            None,
        )
        .await
    }

    /// `GET /assiduite/episodes/{id}` : épisode, historique, propositions.
    pub async fn episode(&self, id: Uuid) -> Result<DetailEpisodeDto, ApiError> {
        self.appel(Methode::Get, &format!("/assiduite/episodes/{id}"), None)
            .await
    }

    /// `POST /assiduite/episodes/{id}/qualification` (`absences.qualifier`).
    pub async fn qualifier_episode(
        &self,
        id: Uuid,
        q: &QualifierEpisodeBody,
    ) -> Result<EpisodeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/episodes/{id}/qualification"),
            Some(corps(q)?),
        )
        .await
    }

    /// `POST /assiduite/episodes/masse/apercu` : rien n'est écrit, rend l'empreinte à confirmer.
    pub async fn apercu_qualification_masse(
        &self,
        s: &SelectionMasseBody,
    ) -> Result<ApercuMasseDto, ApiError> {
        self.appel(
            Methode::Post,
            "/assiduite/episodes/masse/apercu",
            Some(corps(s)?),
        )
        .await
    }

    /// `POST /assiduite/episodes/masse` : seulement avec l'empreinte de l'aperçu.
    pub async fn qualifier_masse(&self, s: &SelectionMasseBody) -> Result<BilanMasseDto, ApiError> {
        self.appel(Methode::Post, "/assiduite/episodes/masse", Some(corps(s)?))
            .await
    }

    /// `POST /assiduite/situations/mission` : mission de représentation d'un délégué (AS-168).
    pub async fn declarer_mission(&self, m: &DeclarerMissionBody) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                "/assiduite/situations/mission",
                Some(serde_json::to_value(m).map_err(|e| ApiError::Decodage(e.to_string()))?),
            )
            .await?;
        Ok(())
    }

    /// `GET /assiduite/eleves/{id}/missions` (AS-250).
    pub async fn missions_eleve(&self, eleve_id: Uuid) -> Result<Vec<MissionDelegueDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/eleves/{eleve_id}/missions"),
            None,
        )
        .await
    }

    /// `GET /assiduite/feuille-secours` (AS-197).
    pub async fn feuille_secours(&self) -> Result<Vec<FeuilleSecoursClasseDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/feuille-secours", None)
            .await
    }

    /// `GET /assiduite/ma-classe` : comptes par élève des classes dont on est professeur principal (AS-237).
    /// IND-136, IND-137 : ma classe comparée au niveau, sans nom.
    pub async fn pil_ma_classe(
        &self,
    ) -> Result<Vec<ent_types::pilotage::MaClassePilotageDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/ma-classe", None).await
    }

    /// `GET /assiduite/ma-classe/{classe}/jour` : absences et retards du jour (professeur principal).
    pub async fn classe_jour(
        &self,
        classe_id: Uuid,
    ) -> Result<ent_types::assiduite::ClasseJourDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/ma-classe/{classe_id}/jour"),
            None,
        )
        .await
    }

    pub async fn ma_classe(&self) -> Result<Vec<LigneMaClasseDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/ma-classe", None).await
    }

    /// `GET /assiduite/mes-episodes?jour=` : vue du professeur (régularisation seulement, R-AS21).
    pub async fn mes_episodes(
        &self,
        depuis: Option<NaiveDate>,
    ) -> Result<Vec<EpisodeVueProfesseurDto>, ApiError> {
        let chemin = match depuis {
            Some(d) => format!("/assiduite/mes-episodes?jour={d}"),
            None => "/assiduite/mes-episodes".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /assiduite/eleves/{id}/episodes` : vue de la famille ou de l'élève majeur (R-AS22).
    pub async fn episodes_famille(
        &self,
        eleve_id: Uuid,
    ) -> Result<Vec<EpisodeVueFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/eleves/{eleve_id}/episodes"),
            None,
        )
        .await
    }

    /// `GET /assiduite/episodes/{id}/justificatifs`.
    pub async fn justificatifs_episode(&self, id: Uuid) -> Result<Vec<JustificatifDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/episodes/{id}/justificatifs"),
            None,
        )
        .await
    }

    /// Retirer un justificatif déposé par erreur (la pièce n'est plus présentée, la trace reste).
    pub async fn retirer_piece_justificative(
        &self,
        id: Uuid,
        justificatif_id: Uuid,
    ) -> Result<JustificatifDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/episodes/{id}/justificatifs/{justificatif_id}/retirer"),
            None,
        )
        .await
    }

    /// Qui a ouvert les pièces de cette absence.
    pub async fn lectures_justificatifs(
        &self,
        id: Uuid,
    ) -> Result<Vec<LectureJustificatifDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/episodes/{id}/justificatifs/lectures"),
            None,
        )
        .await
    }

    /// `POST /assiduite/episodes/{id}/justificatifs` : texte seul (la pièce passe par le corps complet).
    pub async fn deposer_justificatif(
        &self,
        id: Uuid,
        depot: &DeposerJustificatifBody,
    ) -> Result<JustificatifDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/episodes/{id}/justificatifs"),
            Some(corps(depot)?),
        )
        .await
    }

    /// `POST /assiduite/episodes/{id}/justificatifs` avec une pièce (contenu en base64).
    pub async fn deposer_piece_justificative(
        &self,
        id: Uuid,
        depot: &DeposerJustificatifBody,
        nom: &str,
        mime_type: &str,
        contenu_base64: &str,
    ) -> Result<JustificatifDto, ApiError> {
        let mut c = corps(depot)?;
        if let Value::Object(m) = &mut c {
            m.insert(
                "fichier".into(),
                serde_json::json!({
                    "nom": nom,
                    "mime_type": mime_type,
                    "contenu_base64": contenu_base64,
                }),
            );
        }
        self.appel(
            Methode::Post,
            &format!("/assiduite/episodes/{id}/justificatifs"),
            Some(c),
        )
        .await
    }

    /// `POST /assiduite/episodes/{id}/justificatifs/{jid}/lien` : lien pré-signé court (lecture journalisée).
    pub async fn lien_justificatif(
        &self,
        id: Uuid,
        justificatif_id: Uuid,
    ) -> Result<LienJustificatifDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/episodes/{id}/justificatifs/{justificatif_id}/lien"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /assiduite/motifs-famille` : motifs actifs et visibles pour la famille.
    pub async fn motifs_famille(&self) -> Result<Vec<MotifAsdDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/motifs-famille", None)
            .await
    }

    /// `GET /assiduite/motifs` : tous les motifs de l'établissement.
    pub async fn motifs_etablissement(&self) -> Result<Vec<MotifAsdDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/motifs", None).await
    }

    /// `POST /assiduite/motifs` : nouveau motif de l'établissement (l'identifiant est ignoré par le serveur).
    pub async fn creer_motif(&self, motif: &MotifAsdDto) -> Result<MotifAsdDto, ApiError> {
        self.appel(Methode::Post, "/assiduite/motifs", Some(corps(motif)?))
            .await
    }

    /// `PUT /assiduite/motifs/{id}`.
    pub async fn modifier_motif(&self, motif: &MotifAsdDto) -> Result<MotifAsdDto, ApiError> {
        let corps = serde_json::to_value(motif).unwrap_or_default();
        self.appel(
            Methode::Put,
            &format!("/assiduite/motifs/{}", motif.id),
            Some(corps),
        )
        .await
    }

    /// `GET /assiduite/regle-en-vigueur` : la règle qui s'applique aujourd'hui.
    pub async fn regle_assiduite_datee(&self) -> Result<RegleAsdDto, ApiError> {
        self.appel(Methode::Get, "/assiduite/regle-en-vigueur", None)
            .await
    }

    /// `POST /assiduite/regles` : nouvelle version, qui ne s'applique jamais au passé.
    pub async fn definir_regle_assiduite_datee(
        &self,
        regle: &RegleAsdDto,
    ) -> Result<RegleAsdDto, ApiError> {
        self.appel(Methode::Post, "/assiduite/regles", Some(corps(regle)?))
            .await
    }

    /// `GET /assiduite/natures-motif` : les cinq motifs de L131-8 et les natures de classement.
    pub async fn natures_motif(&self) -> Result<Vec<NatureMotifDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/natures-motif", None)
            .await
    }

    // ── Information des familles (AS5) ───────────────────────────────────────────────────────

    /// `GET /assiduite/eleves/{id}/avis?du=` : avis prévus, partis et démentis (`assiduite.suivre`).
    pub async fn avis_eleve(
        &self,
        eleve_id: Uuid,
        du: Option<NaiveDate>,
    ) -> Result<Vec<AvisDemiJourneeDto>, ApiError> {
        let chemin = match du {
            Some(d) => format!("/assiduite/eleves/{eleve_id}/avis?du={d}"),
            None => format!("/assiduite/eleves/{eleve_id}/avis"),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /assiduite/familles/parametres`.
    pub async fn parametres_famille(&self) -> Result<ParamFamilleDto, ApiError> {
        self.appel(Methode::Get, "/assiduite/familles/parametres", None)
            .await
    }

    /// `GET /assiduite/courriers` : courriers à décider ou à poster.
    pub async fn courriers_a_faire(&self) -> Result<Vec<CourrierAFaireDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/courriers", None).await
    }

    /// `POST /assiduite/courriers` : prépare un courrier (rien ne part).
    pub async fn preparer_courrier_absence(
        &self,
        eleve_id: Uuid,
        absence_id: Uuid,
        nature: &str,
    ) -> Result<CourrierDto, ApiError> {
        let b =
            serde_json::json!({ "eleve_id": eleve_id, "absence_id": absence_id, "nature": nature });
        self.appel(Methode::Post, "/assiduite/courriers", Some(b))
            .await
    }

    /// Décide (`valider`) ou note posté (`poster`) un courrier.
    pub async fn avancer_courrier(&self, id: Uuid, geste: &str) -> Result<CourrierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/courriers/{id}/{geste}"),
            None,
        )
        .await
    }

    /// `POST /assiduite/courriers/{id}/abandonner`.
    pub async fn abandonner_courrier(&self, id: Uuid, code: &str) -> Result<CourrierDto, ApiError> {
        let b = serde_json::json!({ "code": code });
        self.appel(
            Methode::Post,
            &format!("/assiduite/courriers/{id}/abandonner"),
            Some(b),
        )
        .await
    }

    /// `GET /assiduite/contacts/numeros-faux`.
    pub async fn numeros_faux(&self) -> Result<Vec<NumeroFauxDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/contacts/numeros-faux", None)
            .await
    }

    /// `POST /assiduite/contacts/{id}/numero-faux/cloturer`.
    pub async fn cloturer_numero_faux(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/contacts/{id}/numero-faux/cloturer"),
            None,
        )
        .await
    }

    /// `GET /assiduite/relances/sans-reponse` : file « sans réponse » (J+5) et propositions (J+8).
    pub async fn sans_reponse(&self) -> Result<Vec<EpisodeSansReponseDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/relances/sans-reponse", None)
            .await
    }

    /// `GET /assiduite/activites-appelees` : les activités hors cours, leur appel et qui peut l'ouvrir.
    pub async fn activites_appelees(
        &self,
    ) -> Result<Vec<ent_types::assiduite::ActiviteAppeleeDto>, ApiError> {
        self.appel(Methode::Get, "/assiduite/activites-appelees", None)
            .await
    }

    /// `PUT /assiduite/activites-appelees` (`assiduite.regle_gerer`) : règle une activité.
    pub async fn regler_activite_appelee(
        &self,
        activite: &ent_types::assiduite::ActiviteAppeleeDto,
    ) -> Result<(), ApiError> {
        let c = serde_json::to_value(activite).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/assiduite/activites-appelees", Some(c))
            .await
    }

    /// `GET /vs/permanence/attendus` : élèves sans cours à cette heure et attendus. `debut`, `fin` : `HH:MM`.
    pub async fn permanence_attendus(
        &self,
        jour: NaiveDate,
        debut: &str,
        fin: &str,
    ) -> Result<ent_types::sorties::PermanenceListeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/vs/permanence/attendus?jour={jour}&debut={debut}:00&fin={fin}:00"),
            None,
        )
        .await
    }

    /// `POST /appels/activites` : ouvre (ou retrouve) l'appel de permanence de cette heure.
    pub async fn ouvrir_permanence(
        &self,
        jour: NaiveDate,
        debut: &str,
        fin: &str,
        eleve_ids: &[Uuid],
    ) -> Result<AppelV2Dto, ApiError> {
        self.appel(
            Methode::Post,
            "/appels/activites",
            Some(serde_json::json!({
                "type_activite": "permanence",
                "jour": jour,
                "heure_debut": format!("{debut}:00"),
                "heure_fin": format!("{fin}:00"),
                "libelle": "Permanence",
                "eleve_ids": eleve_ids,
                "mode_pointage": "tous_presents",
            })),
        )
        .await
    }

    /// `GET /vs/sorties/autorisations/a-revoir`.
    pub async fn accords_sortie_a_revoir(
        &self,
    ) -> Result<Vec<ent_types::sorties::AutorisationARevoirDto>, ApiError> {
        self.appel(Methode::Get, "/vs/sorties/autorisations/a-revoir", None)
            .await
    }

    /// `GET /vs/sorties/autorisations/{eleve}`.
    pub async fn accord_sortie(
        &self,
        eleve_id: Uuid,
    ) -> Result<ent_types::sorties::AutorisationFicheDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/vs/sorties/autorisations/{eleve_id}"),
            None,
        )
        .await
    }

    /// `PUT /vs/sorties/autorisations/{eleve}`.
    pub async fn enregistrer_accord_sortie(
        &self,
        eleve_id: Uuid,
        corps_accord: &ent_types::sorties::EnregistrerAutorisationBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/vs/sorties/autorisations/{eleve_id}"),
            Some(serde_json::json!(corps_accord)),
        )
        .await
    }

    /// `GET /assiduite/relances/pauses` : pauses en cours ou terminées depuis peu.
    pub async fn pauses_relance(
        &self,
        eleve_id: Option<Uuid>,
    ) -> Result<Vec<PauseRelanceDto>, ApiError> {
        let chemin = match eleve_id {
            Some(id) => format!("/assiduite/relances/pauses?eleve_id={id}"),
            None => "/assiduite/relances/pauses".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /assiduite/relances/pauses` : suspendre, ou prolonger, les relances d'un élève.
    pub async fn poser_pause_relance(
        &self,
        eleve_id: Uuid,
        jusqu_au: NaiveDate,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/assiduite/relances/pauses",
            Some(serde_json::json!({
                "eleve_id": eleve_id,
                "jusqu_au": jusqu_au,
                "motif": motif,
            })),
        )
        .await
    }

    /// `POST /assiduite/relances/pauses/{id}/lever`.
    pub async fn lever_pause_relance(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/relances/pauses/{id}/lever"),
            None,
        )
        .await
    }

    /// `GET /assiduite/eleves/{id}/communications` : ce que la famille a reçu de la vie scolaire.
    pub async fn communications_famille(
        &self,
        eleve_id: Uuid,
    ) -> Result<Vec<CommunicationFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/eleves/{eleve_id}/communications"),
            None,
        )
        .await
    }

    // ── Accueil (AS-216) ─────────────────────────────────────────────────────────────────────

    /// `GET /assiduite/eleves/{id}/situation-accueil` : lecture unitaire journalisée côté serveur.
    pub async fn situation_accueil(&self, eleve_id: Uuid) -> Result<SituationAccueilDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/eleves/{eleve_id}/situation-accueil"),
            None,
        )
        .await
    }

    // ── Dossier d'un élève (AS14d) ──────────────────────────────────────────────────────────

    /// `POST /assiduite/episodes/{id}/requalification` (`absences.qualifier`, motif codé obligatoire).
    pub async fn requalifier_episode(
        &self,
        id: Uuid,
        q: &RequalifierEpisodeBody,
    ) -> Result<EpisodeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/episodes/{id}/requalification"),
            Some(corps(q)?),
        )
        .await
    }

    /// `GET /assiduite/eleves/{id}/contacts` (`assiduite.suivre`).
    pub async fn contacts_eleve(&self, eleve_id: Uuid) -> Result<Vec<ContactDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/eleves/{eleve_id}/contacts"),
            None,
        )
        .await
    }

    /// `GET /assiduite/eleves/{id}/courriers` (`assiduite.suivre`).
    pub async fn courriers_eleve(&self, eleve_id: Uuid) -> Result<Vec<CourrierDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/eleves/{eleve_id}/courriers"),
            None,
        )
        .await
    }

    /// `GET /assiduite/mois/{mois}/rectifications` (`assiduite.signaler`) : celles de tout
    /// l'établissement pour le mois ; l'écran filtre l'élève.
    pub async fn rectifications_mois(
        &self,
        mois: NaiveDate,
    ) -> Result<Vec<RectificationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/mois/{mois}/rectifications"),
            None,
        )
        .await
    }

    /// `POST /assiduite/rectifications/{id}/vue` : « vue » une seule fois.
    pub async fn rectification_vue(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/rectifications/{id}/vue"),
            None,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtre_vide_sans_point_d_interrogation() {
        assert_eq!(FiltreEpisodesApi::default().requete(), "");
    }

    #[test]
    fn filtre_compose_les_parametres() {
        let f = FiltreEpisodesApi {
            etat: Some("tous"),
            avec_justificatif: Some(true),
            limite: Some(50),
            ..Default::default()
        };
        assert_eq!(f.requete(), "?etat=tous&avec_justificatif=true&limite=50");
    }
}

/// Profil académique proposé à la règle d'assiduité (les champs détaillés restent côté serveur).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ProfilAcademiqueResume {
    pub id: uuid::Uuid,
    pub code_academie: String,
    pub version: i32,
    pub libelle: String,
}

impl ApiClient {
    /// `GET /assiduite/profils-academiques`.
    pub async fn profils_academiques(&self) -> Result<Vec<ProfilAcademiqueResume>, ApiError> {
        self.appel(Methode::Get, "/assiduite/profils-academiques", None)
            .await
    }
}
