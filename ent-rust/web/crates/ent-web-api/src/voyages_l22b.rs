//! Sorties et voyages (socle 42), second morceau du paquet L22 : premier degré et note d'organisation, honorabilité FIJAIS,
//! sorties à l'étranger (OST/IST, pièces vues, AST préparée, dossier préfecture), pièces du bilan pédagogique, lien
//! prestataire / fournisseur. Les types reflètent le JSON du serveur ; aucune règle ici : droits, états et refus viennent de
//! l'API.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

// ───────────────────────── Premier degré ─────────────────────────

/// Réglage d'établissement du premier degré (`application` : `auto`, `oui` ou `non`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagePremierDegreDto {
    pub application: String,
    pub taux_bloquant: bool,
    pub delai_bloquant: bool,
    pub ien_reponse_bloquante: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EncadrementDto {
    /// `maternelle`, `elementaire` ou absent (niveau inconnu).
    pub taux: Option<String>,
    pub eleves: u32,
    pub adultes: u32,
    pub enseignants: u32,
    pub adultes_requis: u32,
    pub exception_proximite: bool,
    /// `taux_incalculable`, `adultes_insuffisants`, `aucun_enseignant`.
    pub ecarts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DelaiDirecteurDto {
    pub minimum_jours: i64,
    pub jours_restants: i64,
    pub conforme: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EvaluationIenDto {
    pub depot_limite: NaiveDate,
    pub reponse_limite: NaiveDate,
    /// `depot_en_retard`, `reponse_attendue`, `reponse_en_retard`, `reponse_defavorable`.
    pub ecarts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IenLigneDto {
    pub id: Uuid,
    /// `depose`, `reponse_favorable`, `reponse_defavorable`.
    pub evenement: String,
    pub le: NaiveDate,
    pub reference: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TransmissionDsdenDto {
    pub id: Uuid,
    pub transmise_le: NaiveDate,
    pub reference: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PremierDegreDto {
    pub applicable: bool,
    pub reglage: ReglagePremierDegreDto,
    pub ecole_college_cycle3: bool,
    pub encadrement: Option<EncadrementDto>,
    pub delai_directeur: Option<DelaiDirecteurDto>,
    pub ien: Option<EvaluationIenDto>,
    pub ien_historique: Vec<IenLigneDto>,
    pub transmissions_dsden: Vec<TransmissionDsdenDto>,
    pub destination_a_corriger: Option<String>,
}

// ───────────────────────── FIJAIS ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReglageFijaisDto {
    pub exige: bool,
    pub par_defaut: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccompagnateurFijaisDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub role: String,
    /// `a_demander`, `accord_recueilli`, `liste_transmise`, `avis_recu`, `exempte`.
    pub etat: String,
    pub a_controler: bool,
    pub accord_le: Option<NaiveDate>,
    pub transmise_le: Option<NaiveDate>,
    pub avis_le: Option<NaiveDate>,
    pub motif_exemption: Option<String>,
    pub etat_civil_saisi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DerogationFijaisDto {
    pub motif: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FijaisDto {
    pub exige: bool,
    pub applicable: bool,
    pub jours_avant_depart: i64,
    pub nb_a_controler: i64,
    pub nb_sans_avis: i64,
    pub alerte: bool,
    pub bloque_prete: bool,
    pub derogation: Option<DerogationFijaisDto>,
    pub accompagnateurs: Vec<AccompagnateurFijaisDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneDsdenDto {
    pub sexe: String,
    pub nom_naissance: String,
    pub premier_prenom: Option<String>,
    pub date_naissance: NaiveDate,
    pub lieu_naissance: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ListeDsdenDto {
    pub reference_sortie: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub destination: Option<String>,
    pub personnes: Vec<LigneDsdenDto>,
}

/// État civil minimal demandé pour la liste de la DSDEN.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EtatCivilFijaisSaisie {
    /// `F` ou `M`.
    pub sexe: String,
    pub nom_naissance: String,
    pub premier_prenom: Option<String>,
    pub date_naissance: NaiveDate,
    pub lieu_naissance: String,
}

// ───────────────────────── Étranger ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OppositionDto {
    pub id: Uuid,
    /// `OST` ou `IST`.
    #[serde(rename = "type")]
    pub type_op: String,
    pub decision_le: NaiveDate,
    pub fin_le: Option<NaiveDate>,
    pub levee_le: Option<NaiveDate>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PieceVueDto {
    pub id: Uuid,
    pub participant_id: Uuid,
    pub type_piece: String,
    pub vue_le: NaiveDate,
    pub valable_jusqu_au: Option<NaiveDate>,
    pub copie_conservee: bool,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PiecesVuesDto {
    pub copie_autorisee: bool,
    pub pieces: Vec<PieceVueDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LignePrefectureDto {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub nationalite: String,
    pub titre_nature: Option<String>,
    pub titre_numero: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TransmissionPrefectureDto {
    pub transmis_le: NaiveDate,
    pub nb_eleves: i32,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierPrefectureDto {
    pub pays: Option<String>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub jours_avant: i64,
    pub a_preparer: bool,
    pub lignes: Vec<LignePrefectureDto>,
    pub nationalites_a_renseigner: i64,
    pub transmission: Option<TransmissionPrefectureDto>,
}

// ───────────────────────── Bilan ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanPieceDto {
    pub id: Uuid,
    pub nom: String,
    pub mime: String,
    pub taille: i32,
    pub depose_le: DateTime<Utc>,
    pub montrable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanPiecesDto {
    pub pieces: Vec<BilanPieceDto>,
    pub peut_deposer: bool,
}

// ───────────────────────── Prestataire / fournisseur ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LienFournisseurDto {
    pub fournisseur_id: Uuid,
    pub numero: String,
    pub raison_sociale: String,
    pub siren: Option<String>,
    pub etat: String,
    /// `rattache` ou `cree`.
    pub origine: String,
    pub lie_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CandidatFournisseurDto {
    pub fournisseur_id: Uuid,
    pub numero: String,
    pub raison_sociale: String,
    pub siren: Option<String>,
    pub etat: String,
    /// `siren` ou `nom`.
    pub motif: String,
    pub deja_lie: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TiersDto {
    pub prestataire_id: Uuid,
    pub lien: Option<LienFournisseurDto>,
    pub candidats: Vec<CandidatFournisseurDto>,
    pub peut_gerer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CommandePrestataireDto {
    pub commande_id: Uuid,
    pub numero: i32,
    pub sortie_id: Uuid,
    pub sortie_reference: String,
    pub sortie_titre: String,
    pub statut: String,
    pub montant_centimes: i64,
    pub debut_commande: DateTime<Utc>,
    pub fin_commande: DateTime<Utc>,
}

impl ApiClient {
    async fn octets_l22b(&self, chemin: &str) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url(chemin), self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    // Premier degré

    /// `GET /voyages/premier-degre/reglage` (direction).
    pub async fn premier_degre_reglage(&self) -> Result<ReglagePremierDegreDto, ApiError> {
        self.appel(Methode::Get, "/voyages/premier-degre/reglage", None)
            .await
    }

    /// `PUT /voyages/premier-degre/reglage`.
    pub async fn premier_degre_reglage_ecrire(
        &self,
        r: &ReglagePremierDegreDto,
    ) -> Result<ReglagePremierDegreDto, ApiError> {
        self.appel(
            Methode::Put,
            "/voyages/premier-degre/reglage",
            Some(json!({
                "application": r.application,
                "taux_bloquant": r.taux_bloquant,
                "delai_bloquant": r.delai_bloquant,
                "ien_reponse_bloquante": r.ien_reponse_bloquante,
            })),
        )
        .await
    }

    /// `GET /voyages/{id}/premier-degre`.
    pub async fn voyage_premier_degre(&self, id: Uuid) -> Result<PremierDegreDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/premier-degre"), None)
            .await
    }

    /// `POST /voyages/{id}/premier-degre/cycle3`.
    pub async fn voyage_premier_degre_cycle3(&self, id: Uuid, oui: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/premier-degre/cycle3"),
            Some(json!({ "oui": oui })),
        )
        .await
    }

    /// `POST /voyages/{id}/ien-suivi` : dépôt ou réponse de l'IEN (ajout seul).
    pub async fn voyage_ien_suivi(
        &self,
        id: Uuid,
        evenement: &str,
        le: NaiveDate,
        reference: Option<&str>,
    ) -> Result<Vec<IenLigneDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/ien-suivi"),
            Some(json!({ "evenement": evenement, "le": le, "reference": reference })),
        )
        .await
    }

    /// `GET /voyages/{id}/note-organisation` : PDF.
    pub async fn voyage_note_organisation(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_l22b(&format!("/voyages/{id}/note-organisation"))
            .await
    }

    /// `POST /voyages/{id}/note-organisation/transmission` : trace « transmise à la DSDEN » (rien n'est envoyé).
    pub async fn voyage_note_transmise(
        &self,
        id: Uuid,
        le: NaiveDate,
        reference: Option<&str>,
    ) -> Result<Vec<TransmissionDsdenDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/note-organisation/transmission"),
            Some(json!({ "transmise_le": le, "reference": reference })),
        )
        .await
    }

    // FIJAIS

    /// `GET /voyages-fijais/reglage` (direction).
    pub async fn fijais_reglage(&self) -> Result<ReglageFijaisDto, ApiError> {
        self.appel(Methode::Get, "/voyages-fijais/reglage", None)
            .await
    }

    /// `PUT /voyages-fijais/reglage`.
    pub async fn fijais_regler(&self, exige: bool) -> Result<ReglageFijaisDto, ApiError> {
        self.appel(
            Methode::Put,
            "/voyages-fijais/reglage",
            Some(json!({ "exige": exige })),
        )
        .await
    }

    /// `GET /voyages/{id}/fijais`.
    pub async fn voyage_fijais(&self, id: Uuid) -> Result<FijaisDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/fijais"), None)
            .await
    }

    /// `GET /voyages/{id}/fijais/liste-dsden` (direction, tracé côté serveur).
    pub async fn voyage_fijais_liste(&self, id: Uuid) -> Result<ListeDsdenDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/fijais/liste-dsden"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/fijais/transmise` ou `/avis-recu` (`etape`), sans liste : toutes les personnes de l'étape.
    pub async fn voyage_fijais_geste(
        &self,
        id: Uuid,
        etape: &str,
        date: NaiveDate,
    ) -> Result<FijaisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/fijais/{etape}"),
            Some(json!({ "date": date })),
        )
        .await
    }

    /// `POST /voyages/{id}/fijais/derogation`.
    pub async fn voyage_fijais_deroger(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<FijaisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/fijais/derogation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /voyages/{id}/fijais/{pid}/suivi` : ajoute (ou rétablit) l'accompagnateur au suivi.
    pub async fn voyage_fijais_suivre(&self, id: Uuid, pid: Uuid) -> Result<FijaisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/fijais/{pid}/suivi"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/fijais/{pid}/accord`.
    pub async fn voyage_fijais_accord(
        &self,
        id: Uuid,
        pid: Uuid,
        accord_le: NaiveDate,
        etat_civil: &EtatCivilFijaisSaisie,
    ) -> Result<FijaisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/fijais/{pid}/accord"),
            Some(json!({ "accord_le": accord_le, "etat_civil": etat_civil })),
        )
        .await
    }

    /// `POST /voyages/{id}/fijais/{pid}/accord/retrait`.
    pub async fn voyage_fijais_retirer_accord(
        &self,
        id: Uuid,
        pid: Uuid,
    ) -> Result<FijaisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/fijais/{pid}/accord/retrait"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/fijais/{pid}/exemption`.
    pub async fn voyage_fijais_exempter(
        &self,
        id: Uuid,
        pid: Uuid,
        motif: &str,
    ) -> Result<FijaisDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/fijais/{pid}/exemption"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    // Étranger

    /// `GET /voyages/{id}/participants/{pid}/opposition` (direction).
    pub async fn voyage_oppositions(
        &self,
        id: Uuid,
        pid: Uuid,
    ) -> Result<Vec<OppositionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/participants/{pid}/opposition"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/participants/{pid}/opposition`.
    pub async fn voyage_opposition_poser(
        &self,
        id: Uuid,
        pid: Uuid,
        type_op: &str,
        decision_le: NaiveDate,
        fin_le: Option<NaiveDate>,
    ) -> Result<Vec<OppositionDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/participants/{pid}/opposition"),
            Some(json!({ "type": type_op, "decision_le": decision_le, "fin_le": fin_le })),
        )
        .await
    }

    /// `POST /voyages/{id}/participants/{pid}/opposition/levee`.
    pub async fn voyage_opposition_lever(
        &self,
        id: Uuid,
        pid: Uuid,
        pose_id: Uuid,
    ) -> Result<Vec<OppositionDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/participants/{pid}/opposition/levee"),
            Some(json!({ "pose_id": pose_id })),
        )
        .await
    }

    /// `GET /voyages/{id}/pieces-vues`.
    pub async fn voyage_pieces_vues(&self, id: Uuid) -> Result<PiecesVuesDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/pieces-vues"), None)
            .await
    }

    /// `POST /voyages/{id}/participants/{pid}/pieces-vues` ; `copie` = (nom, contenu en base64), seulement si
    /// l'établissement conserve les copies (le serveur refuse sinon).
    pub async fn voyage_piece_vue_noter(
        &self,
        id: Uuid,
        pid: Uuid,
        type_piece: &str,
        vue_le: Option<NaiveDate>,
        valable_jusqu_au: Option<NaiveDate>,
        copie: Option<(&str, &str)>,
    ) -> Result<PiecesVuesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/participants/{pid}/pieces-vues"),
            Some(json!({
                "type_piece": type_piece,
                "vue_le": vue_le,
                "valable_jusqu_au": valable_jusqu_au,
                "copie_nom": copie.map(|(n, _)| n),
                "copie_base64": copie.map(|(_, b)| b),
            })),
        )
        .await
    }

    /// `GET /voyages/{id}/participants/{pid}/ast` : PDF « préparé ».
    pub async fn voyage_ast_preparee(&self, id: Uuid, pid: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_l22b(&format!("/voyages/{id}/participants/{pid}/ast"))
            .await
    }

    /// `GET /voyages/{id}/participants/{pid}/copie-identite` : copie d'une pièce d'identité conservée (direction seule, lecture tracée).
    pub async fn voyage_copie_identite(
        &self,
        id: Uuid,
        pid: Uuid,
        type_piece: &str,
    ) -> Result<Vec<u8>, ApiError> {
        self.octets_l22b(&format!(
            "/voyages/{id}/participants/{pid}/copie-identite?type_piece={type_piece}"
        ))
        .await
    }

    /// `GET /voyages/{id}/prefecture`.
    pub async fn voyage_prefecture(&self, id: Uuid) -> Result<DossierPrefectureDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/prefecture"), None)
            .await
    }

    /// `GET /voyages/{id}/prefecture/pdf` (direction, tracé).
    pub async fn voyage_prefecture_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_l22b(&format!("/voyages/{id}/prefecture/pdf"))
            .await
    }

    /// `POST /voyages/{id}/prefecture/transmission` : trace « transmis le » (rien n'est envoyé).
    pub async fn voyage_prefecture_transmettre(
        &self,
        id: Uuid,
        le: Option<NaiveDate>,
    ) -> Result<DossierPrefectureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/prefecture/transmission"),
            Some(json!({ "transmis_le": le })),
        )
        .await
    }

    /// `PUT /voyages/{id}/participants/{pid}/prefecture`.
    pub async fn voyage_prefecture_saisir(
        &self,
        id: Uuid,
        pid: Uuid,
        nationalite: &str,
        titre_nature: Option<&str>,
        titre_numero: Option<&str>,
    ) -> Result<DossierPrefectureDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/{id}/participants/{pid}/prefecture"),
            Some(json!({
                "nationalite": nationalite,
                "titre_nature": titre_nature,
                "titre_numero": titre_numero,
            })),
        )
        .await
    }

    /// `DELETE /voyages/{id}/participants/{pid}/prefecture`.
    pub async fn voyage_prefecture_effacer(
        &self,
        id: Uuid,
        pid: Uuid,
    ) -> Result<DossierPrefectureDto, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/voyages/{id}/participants/{pid}/prefecture"),
            None,
        )
        .await
    }

    // Bilan

    /// `GET /voyages/{id}/bilan/pieces`.
    pub async fn voyage_bilan_pieces(&self, id: Uuid) -> Result<BilanPiecesDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/bilan/pieces"), None)
            .await
    }

    /// `POST /voyages/{id}/bilan/pieces`.
    pub async fn voyage_bilan_piece_deposer(
        &self,
        id: Uuid,
        nom: &str,
        contenu_base64: &str,
        eleves: &[Uuid],
        aucun_eleve_identifiable: bool,
    ) -> Result<BilanPiecesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/bilan/pieces"),
            Some(json!({
                "nom": nom,
                "contenu_base64": contenu_base64,
                "eleves": eleves,
                "aucun_eleve_identifiable": aucun_eleve_identifiable,
            })),
        )
        .await
    }

    /// `GET /voyages/{id}/bilan/pieces/{pid}` : fichier (droit à l'image revérifié par le serveur).
    pub async fn voyage_bilan_piece_lire(&self, id: Uuid, pid: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_l22b(&format!("/voyages/{id}/bilan/pieces/{pid}"))
            .await
    }

    /// `POST /voyages/{id}/bilan/pieces/{pid}/retirer`.
    pub async fn voyage_bilan_piece_retirer(
        &self,
        id: Uuid,
        pid: Uuid,
    ) -> Result<BilanPiecesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/bilan/pieces/{pid}/retirer"),
            None,
        )
        .await
    }

    // Prestataire / fournisseur

    /// `GET /voyages/prestataires/{pid}/tiers`.
    pub async fn prestataire_tiers(&self, pid: Uuid) -> Result<TiersDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/prestataires/{pid}/tiers"),
            None,
        )
        .await
    }

    /// `POST /voyages/prestataires/{pid}/tiers/rattacher`.
    pub async fn prestataire_tiers_rattacher(
        &self,
        pid: Uuid,
        fournisseur: Uuid,
    ) -> Result<TiersDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/prestataires/{pid}/tiers/rattacher"),
            Some(json!({ "fournisseur_id": fournisseur })),
        )
        .await
    }

    /// `POST /voyages/prestataires/{pid}/tiers/creer-fournisseur`.
    pub async fn prestataire_tiers_creer(&self, pid: Uuid) -> Result<TiersDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/prestataires/{pid}/tiers/creer-fournisseur"),
            None,
        )
        .await
    }

    /// `POST /voyages/prestataires/{pid}/tiers/detacher`.
    pub async fn prestataire_tiers_detacher(&self, pid: Uuid) -> Result<TiersDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/prestataires/{pid}/tiers/detacher"),
            None,
        )
        .await
    }

    /// `GET /voyages/prestataires/{pid}/commandes`.
    pub async fn prestataire_commandes(
        &self,
        pid: Uuid,
    ) -> Result<Vec<CommandePrestataireDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/prestataires/{pid}/commandes"),
            None,
        )
        .await
    }
}
