//! Examens (socle 38), lots EX1 et EX2 : routes `/examens/…` d'`ent-api`, inchangées ; types d'`ent-types::examens`.
//! Aucune réponse n'est mise en cache par le serveur (`Cache-Control: no-store`). Pas d'`Idempotency-Key` : après une
//! erreur réseau, l'écran recharge la liste avant de proposer de réessayer.

use ent_types::examens::{
    AjoutesDto, CandidatExamenDto, CertificationDto, CiblePublicDto, ControleDto, ConvocationDto,
    CreeDto, DateExamenDto, DemandePropositionDto, DeplacerPlaceDto, DuplicationSessionDto,
    EchangeOuvertDto, EpreuveExamenDto, ErratumExamenDto, HeuresSurveillantDto, MaSurveillanceDto,
    MajReglesDto, MesureRefDto, ModifEpreuveDto, ModifSalleDto, MotifDto, NombreCandidatsDto,
    NouvelErratumDto, NouvelleCertificationDto, NouvelleDateDto, NouvelleEpreuveDto,
    NouvelleIndisponibiliteDto, NouvelleMesureRefDto, NouvelleSalleDto, NouvelleSessionDto,
    NouvelleSurveillanceDto, PlaceExamenDto, PlanDto, PropositionDto, PublicExamenDto, RecalculDto,
    ReglesDto, SalleEpreuveDto, SessionDetailDto, SessionExamenDto, SurveillanceDto, VersionDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

fn filtre_annee(annee: Option<Uuid>) -> String {
    annee.map(|a| format!("?annee={a}")).unwrap_or_default()
}

// ── EX1 : référentiels, calendrier, règles ─────────────────────────────────────────────────────
impl ApiClient {
    /// `GET /examens/mesures` : mesures d'aménagement de référence (archivées sur demande).
    pub async fn examens_mesures(&self, archivees: bool) -> Result<Vec<MesureRefDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/mesures?archivees={archivees}"),
            None,
        )
        .await
    }

    /// `POST /examens/mesures/chargement` : charge les préréglages (idempotent), renvoie le nombre ajouté.
    pub async fn examens_mesures_charger(&self) -> Result<AjoutesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/examens/mesures/chargement",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /examens/mesures` (201).
    pub async fn examens_mesure_ajouter(
        &self,
        n: &NouvelleMesureRefDto,
    ) -> Result<CreeDto, ApiError> {
        self.appel(Methode::Post, "/examens/mesures", corps(n)?)
            .await
    }

    /// `POST /examens/mesures/{id}/archivage` (204).
    pub async fn examens_mesure_archiver(&self, id: Uuid, archiver: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/mesures/{id}/archivage"),
            Some(serde_json::json!({ "archiver": archiver })),
        )
        .await
    }

    /// `GET /examens/calendrier` : dates nationales de l'année (courante si absente).
    pub async fn examens_calendrier(
        &self,
        annee: Option<Uuid>,
    ) -> Result<Vec<DateExamenDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/calendrier{}", filtre_annee(annee)),
            None,
        )
        .await
    }

    /// `POST /examens/calendrier` (201) : ajoute une date, ou corrige l'ancienne (`remplace`).
    pub async fn examens_date_ajouter(&self, n: &NouvelleDateDto) -> Result<CreeDto, ApiError> {
        self.appel(Methode::Post, "/examens/calendrier", corps(n)?)
            .await
    }

    /// `POST /examens/calendrier/{id}/retrait` (204).
    pub async fn examens_date_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/calendrier/{id}/retrait"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /examens/regles`.
    pub async fn examens_regles(&self) -> Result<ReglesDto, ApiError> {
        self.appel(Methode::Get, "/examens/regles", None).await
    }

    /// `PUT /examens/regles` : version lue obligatoire, conflit si une autre modification est passée.
    pub async fn examens_regles_maj(&self, m: &MajReglesDto) -> Result<ReglesDto, ApiError> {
        self.appel(Methode::Put, "/examens/regles", corps(m)?).await
    }

    /// `GET /examens/certifications`.
    pub async fn examens_certifications(&self) -> Result<Vec<CertificationDto>, ApiError> {
        self.appel(Methode::Get, "/examens/certifications", None)
            .await
    }

    /// `POST /examens/certifications/chargement` : charge les préréglages (idempotent).
    pub async fn examens_certifications_charger(&self) -> Result<AjoutesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/examens/certifications/chargement",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /examens/certifications` (201).
    pub async fn examens_certification_ajouter(
        &self,
        n: &NouvelleCertificationDto,
    ) -> Result<CreeDto, ApiError> {
        self.appel(Methode::Post, "/examens/certifications", corps(n)?)
            .await
    }

    /// `POST /examens/certifications/{id}/archivage` (204).
    pub async fn examens_certification_archiver(
        &self,
        id: Uuid,
        archiver: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/certifications/{id}/archivage"),
            Some(serde_json::json!({ "archiver": archiver })),
        )
        .await
    }
}

// ── EX2 : sessions, épreuves, publics, candidats ───────────────────────────────────────────────
impl ApiClient {
    /// `GET /examens/sessions` : sessions de l'année (courante si absente).
    pub async fn examens_sessions(
        &self,
        annee: Option<Uuid>,
    ) -> Result<Vec<SessionExamenDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/sessions{}", filtre_annee(annee)),
            None,
        )
        .await
    }

    /// `POST /examens/sessions` (201) : crée une session en brouillon.
    pub async fn examens_session_creer(&self, n: &NouvelleSessionDto) -> Result<CreeDto, ApiError> {
        self.appel(Methode::Post, "/examens/sessions", corps(n)?)
            .await
    }

    /// `GET /examens/sessions/{id}` : session et épreuves.
    pub async fn examens_session(&self, id: Uuid) -> Result<SessionDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/examens/sessions/{id}"), None)
            .await
    }

    /// `POST /examens/sessions/{id}/duplication` (201) : nouvelle session en brouillon, dates décalées.
    pub async fn examens_session_dupliquer(
        &self,
        id: Uuid,
        d: &DuplicationSessionDto,
    ) -> Result<CreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sessions/{id}/duplication"),
            corps(d)?,
        )
        .await
    }

    /// `POST /examens/sessions/{id}/planification` : brouillon → planifiée (version lue obligatoire).
    pub async fn examens_session_planifier(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<SessionExamenDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sessions/{id}/planification"),
            corps(&VersionDto { version })?,
        )
        .await
    }

    /// `POST /examens/sessions/{id}/annulation` (204) : direction, motif obligatoire.
    pub async fn examens_session_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sessions/{id}/annulation"),
            corps(&MotifDto {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `POST /examens/sessions/{id}/epreuves` (201).
    pub async fn examens_epreuve_ajouter(
        &self,
        session: Uuid,
        n: &NouvelleEpreuveDto,
    ) -> Result<CreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sessions/{session}/epreuves"),
            corps(n)?,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}` : modifie une épreuve prévue (version lue obligatoire).
    pub async fn examens_epreuve_modifier(
        &self,
        id: Uuid,
        m: &ModifEpreuveDto,
    ) -> Result<EpreuveExamenDto, ApiError> {
        self.appel(Methode::Post, &format!("/examens/epreuves/{id}"), corps(m)?)
            .await
    }

    /// `POST /examens/epreuves/{id}/annulation` (204) : direction, motif obligatoire.
    pub async fn examens_epreuve_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{id}/annulation"),
            corps(&MotifDto {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `GET /examens/epreuves/{id}/public`.
    pub async fn examens_public(&self, epreuve: Uuid) -> Result<Vec<PublicExamenDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/public"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/public` : ajoute une cible, renvoie le nombre de candidats.
    pub async fn examens_public_ajouter(
        &self,
        epreuve: Uuid,
        c: &CiblePublicDto,
    ) -> Result<NombreCandidatsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/public"),
            corps(c)?,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/public/{public}/retrait`.
    pub async fn examens_public_retirer(
        &self,
        epreuve: Uuid,
        public: Uuid,
    ) -> Result<NombreCandidatsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/public/{public}/retrait"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /examens/epreuves/{id}/candidats`.
    pub async fn examens_candidats(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<CandidatExamenDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/candidats"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/candidats/recalcul` : recalcule les candidats à la date de l'épreuve.
    pub async fn examens_candidats_recalculer(
        &self,
        epreuve: Uuid,
    ) -> Result<RecalculDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/candidats/recalcul"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /examens/candidats/{id}/exemption` (204) : direction, motif obligatoire, une fois.
    pub async fn examens_candidat_exempter(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/candidats/{id}/exemption"),
            corps(&MotifDto {
                motif: motif.to_string(),
            })?,
        )
        .await
    }
}

// ── EX3 : salles, placement, contrôle ──────────────────────────────────────────────────────────
impl ApiClient {
    /// `GET /examens/epreuves/{id}/salles`.
    pub async fn examens_salles(&self, epreuve: Uuid) -> Result<Vec<SalleEpreuveDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/salles"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/salles` (201).
    pub async fn examens_salle_ajouter(
        &self,
        epreuve: Uuid,
        n: &NouvelleSalleDto,
    ) -> Result<CreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/salles"),
            corps(n)?,
        )
        .await
    }

    /// `POST /examens/salles/{id}` (204) : capacité, responsable, heure de fin.
    pub async fn examens_salle_modifier(
        &self,
        id: Uuid,
        m: &ModifSalleDto,
    ) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/examens/salles/{id}"), corps(m)?)
            .await
    }

    /// `POST /examens/salles/{id}/retrait` (204).
    pub async fn examens_salle_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/salles/{id}/retrait"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /examens/epreuves/{id}/placement/proposition` : lecture seule, rien n'est écrit.
    pub async fn examens_placement_proposer(&self, epreuve: Uuid) -> Result<PlanDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/placement/proposition"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/placement/application` : remplace les places non verrouillées.
    pub async fn examens_placement_appliquer(&self, epreuve: Uuid) -> Result<PlanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/placement/application"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/convocations/envoi` : prévient les candidats placés et leurs responsables.
    pub async fn examens_convocations_envoyer(&self, epreuve: Uuid) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/convocations/envoi"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /examens/epreuves/{id}/places`.
    pub async fn examens_places(&self, epreuve: Uuid) -> Result<Vec<PlaceExamenDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/places"),
            None,
        )
        .await
    }

    /// `GET /examens/epreuves/{id}/controle` : « tout est prêt » = aucun problème.
    pub async fn examens_controle(&self, epreuve: Uuid) -> Result<ControleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/controle"),
            None,
        )
        .await
    }

    /// `POST /examens/candidats/{id}/place` (204) : déplacement à la main, la place est verrouillée.
    pub async fn examens_place_deplacer(
        &self,
        candidat: Uuid,
        d: &DeplacerPlaceDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/candidats/{candidat}/place"),
            corps(d)?,
        )
        .await
    }

    /// `POST /examens/candidats/{id}/place/liberation` (204).
    pub async fn examens_place_liberer(&self, candidat: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/candidats/{candidat}/place/liberation"),
            Some(serde_json::json!({})),
        )
        .await
    }
}

// ── EXA-422 : errata ───────────────────────────────────────────────────────────────────────────
impl ApiClient {
    /// `GET /examens/epreuves/{id}/errata` : du plus récent au plus ancien, avec le suivi de lecture pour la gestion.
    pub async fn examens_errata(&self, epreuve: Uuid) -> Result<Vec<ErratumExamenDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/errata"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/errata` (201).
    pub async fn examens_erratum_publier(
        &self,
        epreuve: Uuid,
        n: &NouvelErratumDto,
    ) -> Result<CreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/errata"),
            corps(n)?,
        )
        .await
    }
}

// ── EX4 : surveillances ────────────────────────────────────────────────────────────────────────
impl ApiClient {
    /// `GET /examens/epreuves/{id}/surveillances`.
    pub async fn examens_surveillances(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<SurveillanceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/surveillances"),
            None,
        )
        .await
    }

    /// `POST /examens/salles/{id}/surveillances` (201).
    pub async fn examens_surveillance_ajouter(
        &self,
        salle: Uuid,
        n: &NouvelleSurveillanceDto,
    ) -> Result<CreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/salles/{salle}/surveillances"),
            corps(n)?,
        )
        .await
    }

    /// `POST /examens/surveillances/{id}/retrait` (204).
    pub async fn examens_surveillance_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/surveillances/{id}/retrait"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/surveillances/proposition` : lecture seule (corps = demande).
    pub async fn examens_surveillances_proposer(
        &self,
        epreuve: Uuid,
        d: &DemandePropositionDto,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/surveillances/proposition"),
            corps(d)?,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/surveillances/application`.
    pub async fn examens_surveillances_appliquer(
        &self,
        epreuve: Uuid,
        d: &DemandePropositionDto,
    ) -> Result<PropositionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/surveillances/application"),
            corps(d)?,
        )
        .await
    }

    /// `GET /examens/mes-surveillances`.
    pub async fn examens_mes_surveillances(&self) -> Result<Vec<MaSurveillanceDto>, ApiError> {
        self.appel(Methode::Get, "/examens/mes-surveillances", None)
            .await
    }

    /// `POST /examens/surveillances/{id}/echange` : propose ou retire sa surveillance.
    pub async fn examens_echange_demander(&self, id: Uuid, demander: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/surveillances/{id}/echange"),
            Some(serde_json::json!({ "demander": demander })),
        )
        .await
    }

    /// `POST /examens/surveillances/{id}/reprise`.
    pub async fn examens_echange_reprendre(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/surveillances/{id}/reprise"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /examens/echanges` : surveillances à reprendre.
    pub async fn examens_echanges(&self) -> Result<Vec<EchangeOuvertDto>, ApiError> {
        self.appel(Methode::Get, "/examens/echanges", None).await
    }

    /// `GET /examens/epreuves/{id}/surveillances/bilan` : heures par personne sur la session.
    pub async fn examens_surveillances_bilan(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<HeuresSurveillantDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/surveillances/bilan"),
            None,
        )
        .await
    }

    /// `POST /examens/salles/{id}/temps-compense` : rend le temps perdu par une interruption.
    pub async fn examens_temps_compenser(
        &self,
        salle: Uuid,
        minutes: i32,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/salles/{salle}/temps-compense"),
            Some(serde_json::json!({ "minutes": minutes, "motif": motif })),
        )
        .await
    }

    /// `POST /examens/indisponibilites` (201).
    pub async fn examens_indisponibilite(
        &self,
        n: &NouvelleIndisponibiliteDto,
    ) -> Result<CreeDto, ApiError> {
        self.appel(Methode::Post, "/examens/indisponibilites", corps(n)?)
            .await
    }
}

// ── EX6 (lecture) : mes convocations ───────────────────────────────────────────────────────────
impl ApiClient {
    /// `GET /examens/mes-convocations` : l'élève et ses titulaires.
    pub async fn examens_mes_convocations(&self) -> Result<Vec<ConvocationDto>, ApiError> {
        self.appel(Methode::Get, "/examens/mes-convocations", None)
            .await
    }
}
