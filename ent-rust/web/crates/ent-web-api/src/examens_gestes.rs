//! Examens (socle 38), gestes de gestion : aménagements (EX5), voisins à séparer (EX3), incidents (EX6), questions et
//! rattrapage des oraux (EX10). Le serveur décide des droits.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::examens::ErratumExamenDto;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MesureDecision {
    pub code: String,
    /// Fraction (majoration) ou minutes (pause) ; absente pour les autres mesures.
    pub valeur: Option<f64>,
    /// `accordee` ou `refusee`.
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NouvelleDecision {
    pub eleve_id: Uuid,
    pub examen_code: String,
    pub session_libelle: Option<String>,
    pub autorite: String,
    pub decide_le: NaiveDate,
    pub valable_jusqu_au: Option<NaiveDate>,
    pub mesures: Vec<MesureDecision>,
    pub remplace: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MesureLue {
    pub code: String,
    #[serde(default)]
    pub valeur: Option<f64>,
    #[serde(default)]
    pub statut: String,
    /// `decision` ou `pap_pps` (mesures appliquées à une épreuve).
    #[serde(default)]
    pub source: String,
    /// Signalée comme non utilisée par le candidat (mesures appliquées).
    #[serde(default)]
    pub non_utilisee: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DecisionAmenagement {
    pub id: Uuid,
    pub examen_code: String,
    #[serde(default)]
    pub session_libelle: Option<String>,
    pub autorite: String,
    pub decide_le: NaiveDate,
    #[serde(default)]
    pub valable_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    pub recours_depose_le: Option<NaiveDate>,
    #[serde(default)]
    pub recours_issue: Option<String>,
    pub remplacee: bool,
    pub mesures: Vec<MesureLue>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MesuresCandidat {
    pub candidat_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub mesures: Vec<MesureLue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PaireASeparer {
    pub eleve_a_id: Uuid,
    pub nom_a: String,
    pub eleve_b_id: Uuid,
    pub nom_b: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IncidentExamen {
    pub id: Uuid,
    pub nature: String,
    pub description: String,
    pub signale_le: DateTime<Utc>,
    #[serde(default)]
    pub clos_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SujetExamen {
    pub id: Uuid,
    pub variante: String,
    pub version: i32,
    pub etat: String,
    pub depose_le: DateTime<Utc>,
    #[serde(default)]
    pub publie_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub gel_a_faire: bool,
    #[serde(default)]
    pub banque_le: Option<DateTime<Utc>>,
}

/// Un ancien sujet de la banque de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SujetBanque {
    pub sujet_id: Uuid,
    pub epreuve: String,
    pub matiere: Option<String>,
    pub session: String,
    pub variante: String,
    pub debut: DateTime<Utc>,
}

/// Sujet ou corrigé publié après l'épreuve, pour l'élève et ses titulaires.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SujetPublie {
    pub sujet_id: Uuid,
    pub eleve_id: Uuid,
    pub libelle: String,
    pub variante: String,
    pub fichier_ref: String,
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReponsesCeremonie {
    pub invites: i64,
    pub confirmees: i64,
    pub declinees: i64,
    pub attendues: i64,
    pub accords_manquants: i64,
    pub oppositions: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct OuvertureSujet {
    pub fichier_ref: String,
    pub empreinte: String,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccesSujet {
    pub version: i32,
    pub variante: String,
    pub user_id: Uuid,
    pub nature: String,
    pub acces_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LotImpression {
    pub salle_epreuve_id: Uuid,
    pub variante: String,
    pub exemplaires: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CopieExamen {
    pub id: Uuid,
    #[serde(default)]
    pub numero_anonyme: Option<String>,
    /// Absent tant que l'anonymat n'est pas levé.
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    /// `ouverte`, `repartie`, `corrigee` ou `perdue`.
    pub etat: String,
    #[serde(default)]
    pub correcteur_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ComptageCopies {
    pub salle_epreuve_id: Uuid,
    pub presents: i64,
    pub copies: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MesCopiesEpreuve {
    pub epreuve_id: Uuid,
    pub libelle: String,
    pub a_corriger: i64,
    pub corrigees: i64,
}

#[derive(Deserialize)]
struct Geles {
    geles: i64,
}

#[derive(Deserialize)]
struct Nombre {
    nombre: i64,
}

#[derive(Deserialize)]
struct Compromis {
    secours_disponible: bool,
}

#[derive(Deserialize)]
struct Compte {
    candidats_avec_mesures: i64,
}

#[derive(Deserialize)]
struct Cree {
    #[allow(dead_code)]
    id: Uuid,
}

impl ApiClient {
    pub async fn examens_decisions(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<DecisionAmenagement>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/eleves/{eleve}/amenagements/decisions"),
            None,
        )
        .await
    }

    pub async fn examens_decision_enregistrer(&self, n: &NouvelleDecision) -> Result<(), ApiError> {
        let corps = serde_json::to_value(n).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<Cree>(
            Methode::Post,
            "/examens/amenagements/decisions",
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    /// `issue` : `maintenue`, `modifiee`, `annulee`, ou absente tant qu'elle n'est pas connue.
    pub async fn examens_decision_recours(
        &self,
        id: Uuid,
        depose_le: NaiveDate,
        issue: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/amenagements/decisions/{id}/recours"),
            Some(serde_json::json!({ "depose_le": depose_le, "issue": issue })),
        )
        .await
    }

    /// Reprend les mesures d'une décision en vigueur avec de nouvelles dates ; l'ancienne devient caduque.
    pub async fn examens_decision_reconduire(
        &self,
        id: Uuid,
        decide_le: NaiveDate,
        valable_jusqu_au: Option<NaiveDate>,
        session_libelle: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/amenagements/decisions/{id}/reconduction"),
            Some(serde_json::json!({
                "decide_le": decide_le,
                "valable_jusqu_au": valable_jusqu_au,
                "session_libelle": session_libelle,
            })),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_mesure_non_utilisee(
        &self,
        epreuve: Uuid,
        candidat: Uuid,
        code: &str,
        non_utilisee: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/mesures/non-utilisation"),
            Some(serde_json::json!({
                "candidat_id": candidat, "code": code, "non_utilisee": non_utilisee,
            })),
        )
        .await
    }

    pub async fn examens_mesures_appliquer(&self, epreuve: Uuid) -> Result<i64, ApiError> {
        self.appel::<Compte>(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/mesures/application"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|c| c.candidats_avec_mesures)
    }

    pub async fn examens_mesures_appliquees(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<MesuresCandidat>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/mesures"),
            None,
        )
        .await
    }

    pub async fn examens_voisins(&self, session: Uuid) -> Result<Vec<PaireASeparer>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/sessions/{session}/voisins"),
            None,
        )
        .await
    }

    pub async fn examens_voisins_ajouter(
        &self,
        session: Uuid,
        a: Uuid,
        b: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sessions/{session}/voisins"),
            Some(serde_json::json!({ "eleve_a_id": a, "eleve_b_id": b })),
        )
        .await
    }

    pub async fn examens_voisins_retirer(
        &self,
        session: Uuid,
        a: Uuid,
        b: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sessions/{session}/voisins/retrait"),
            Some(serde_json::json!({ "eleve_a_id": a, "eleve_b_id": b })),
        )
        .await
    }

    pub async fn examens_incidents(&self, epreuve: Uuid) -> Result<Vec<IncidentExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/incidents"),
            None,
        )
        .await
    }

    pub async fn examens_incident_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/incidents/{id}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    // ── Sujets (EX7) ──

    /// Verse (ou retire) une version à la banque de sujets.
    pub async fn examens_sujet_banque(&self, id: Uuid, verser: bool) -> Result<(), ApiError> {
        self.appel(
            if verser {
                Methode::Post
            } else {
                Methode::Delete
            },
            &format!("/examens/sujets/{id}/banque"),
            None,
        )
        .await
    }

    pub async fn examens_banque_sujets(&self) -> Result<Vec<SujetBanque>, ApiError> {
        self.appel(Methode::Get, "/examens/banque-sujets", None)
            .await
    }

    pub async fn examens_banque_lien(&self, id: Uuid) -> Result<String, ApiError> {
        Ok(self
            .appel::<LienBanque>(
                Methode::Post,
                &format!("/examens/banque-sujets/{id}/lien"),
                None,
            )
            .await?
            .url)
    }

    pub async fn examens_sujets(&self, epreuve: Uuid) -> Result<Vec<SujetExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/sujets"),
            None,
        )
        .await
    }

    pub async fn examens_sujet_deposer(
        &self,
        epreuve: Uuid,
        variante: &str,
        fichier_ref: &str,
        empreinte: &str,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/sujets"),
            Some(serde_json::json!({ "variante": variante, "fichier_ref": fichier_ref, "empreinte": empreinte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_sujet_valider(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sujets/{id}/validation"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn examens_sujets_geler(&self, epreuve: Uuid) -> Result<i64, ApiError> {
        self.appel::<Geles>(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/sujets/gel"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|g| g.geles)
    }

    /// `true` : une variante de secours validée peut remplacer le sujet.
    pub async fn examens_sujet_compromettre(&self, id: Uuid) -> Result<bool, ApiError> {
        self.appel::<Compromis>(
            Methode::Post,
            &format!("/examens/sujets/{id}/compromis"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|c| c.secours_disponible)
    }

    /// `POST /examens/epreuves/{id}/sujets/fichier` : dépose le fichier (PDF) d'une version.
    pub async fn examens_sujet_deposer_fichier(
        &self,
        epreuve: Uuid,
        variante: &str,
        nom: &str,
        contenu_base64: &str,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/sujets/fichier"),
            Some(serde_json::json!({ "variante": variante, "nom": nom, "contenu_base64": contenu_base64 })),
        )
        .await
        .map(drop)
    }

    /// `POST /examens/sujets/{id}/lien` : lien court, téléchargement journalisé.
    pub async fn examens_sujet_lien(&self, id: Uuid) -> Result<String, ApiError> {
        let l: LienSujet = self
            .appel(
                Methode::Post,
                &format!("/examens/sujets/{id}/lien"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(l.url)
    }

    /// `POST /examens/mes-sujets-publies/{id}/lien` : sujet ou corrigé publié.
    pub async fn examens_sujet_publie_lien(&self, id: Uuid) -> Result<String, ApiError> {
        let l: LienSujet = self
            .appel(
                Methode::Post,
                &format!("/examens/mes-sujets-publies/{id}/lien"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(l.url)
    }

    /// Chaque ouverture est journalisée par le serveur.
    pub async fn examens_sujet_ouvrir(&self, id: Uuid) -> Result<OuvertureSujet, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sujets/{id}/ouverture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn examens_sujets_journal(&self, epreuve: Uuid) -> Result<Vec<AccesSujet>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/sujets/journal"),
            None,
        )
        .await
    }

    pub async fn examens_lot_impression(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<LotImpression>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/sujets/lot-impression"),
            None,
        )
        .await
    }

    pub async fn examens_impression_tracer(
        &self,
        sujet: Uuid,
        salle: Option<Uuid>,
        exemplaires: i16,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sujets/{sujet}/impression"),
            Some(serde_json::json!({ "salle_epreuve_id": salle, "exemplaires": exemplaires })),
        )
        .await
    }

    pub async fn examens_sujet_auteur(
        &self,
        epreuve: Uuid,
        user: Uuid,
        retirer: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            if retirer {
                Methode::Delete
            } else {
                Methode::Post
            },
            &format!("/examens/epreuves/{epreuve}/sujets/auteurs/{user}"),
            None,
        )
        .await
    }

    // ── Copies (EX8) ──

    pub async fn examens_copies(&self, epreuve: Uuid) -> Result<Vec<CopieExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/copies"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/evaluations` (EXA-250) : rend (évaluations créées, candidats sans cours).
    pub async fn examens_evaluations_creer(
        &self,
        epreuve: Uuid,
        bareme_m: i64,
    ) -> Result<(usize, usize), ApiError> {
        #[derive(serde::Deserialize)]
        struct R {
            evaluations: usize,
            sans_cours: usize,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/examens/epreuves/{epreuve}/evaluations"),
                Some(serde_json::json!({ "bareme_m": bareme_m })),
            )
            .await?;
        Ok((r.evaluations, r.sans_cours))
    }

    pub async fn examens_copies_ouvrir(&self, epreuve: Uuid) -> Result<i64, ApiError> {
        self.appel::<Nombre>(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/copies"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|n| n.nombre)
    }

    /// `POST /examens/sessions/{id}/calendrier-publication` (EXA-129) ; rend le nombre d'élèves annoncés.
    pub async fn examens_calendrier_publier(&self, session: Uuid) -> Result<i64, ApiError> {
        let r: Annonces = self
            .appel(
                Methode::Post,
                &format!("/examens/sessions/{session}/calendrier-publication"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(r.candidats)
    }

    /// `GET /examens/mes-epreuves` : les épreuves à venir des calendriers publiés.
    pub async fn examens_mes_epreuves(&self) -> Result<Vec<EpreuveCalendrier>, ApiError> {
        self.appel(Methode::Get, "/examens/mes-epreuves", None)
            .await
    }

    /// `GET /examens/sessions/{id}/conflits` (EXA-132).
    pub async fn examens_conflits(&self, session: Uuid) -> Result<Vec<ConflitExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/sessions/{session}/conflits"),
            None,
        )
        .await
    }

    /// `GET /examens/epreuves/{id}/requisition` : les cours qui seraient déplacés ; rien n'est écrit.
    pub async fn examens_requisition_apercu(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<CoursADeplacer>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/requisition"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/requisition` : réserver les salles et, si demandé, déplacer les cours.
    pub async fn examens_requisitionner(
        &self,
        epreuve: Uuid,
        deplacer: bool,
    ) -> Result<Requisition, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/requisition"),
            Some(serde_json::json!({ "deplacer": deplacer })),
        )
        .await
    }

    /// `GET /examens/epreuves/{id}/seances-touchees` (EXA-126).
    pub async fn examens_seances_touchees(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<SeanceTouchee>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/seances-touchees"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/neutralisation` (EXA-127) : rend (cours neutralisés, échecs).
    pub async fn examens_neutraliser(&self, epreuve: Uuid) -> Result<(usize, usize), ApiError> {
        #[derive(serde::Deserialize)]
        struct R {
            neutralisees: usize,
            echecs: usize,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/examens/epreuves/{epreuve}/neutralisation"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok((r.neutralisees, r.echecs))
    }

    pub async fn examens_copies_comptage(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<ComptageCopies>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/copies/comptage"),
            None,
        )
        .await
    }

    pub async fn examens_copies_repartir(
        &self,
        epreuve: Uuid,
        correcteurs: &[Uuid],
    ) -> Result<i64, ApiError> {
        self.appel::<Nombre>(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/copies/repartition"),
            Some(serde_json::json!({ "correcteurs": correcteurs })),
        )
        .await
        .map(|n| n.nombre)
    }

    pub async fn examens_copie_reaffecter(
        &self,
        id: Uuid,
        correcteur: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/copies/{id}/correcteur"),
            Some(serde_json::json!({ "correcteur_id": correcteur })),
        )
        .await
    }

    pub async fn examens_copie_perdue(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/copies/{id}/perdue"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn examens_copie_corrigee(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/copies/{id}/corrigee"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn examens_mes_copies(&self, epreuve: Uuid) -> Result<Vec<CopieExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/copies/mes-copies"),
            None,
        )
        .await
    }

    pub async fn examens_mes_copies_epreuves(&self) -> Result<Vec<MesCopiesEpreuve>, ApiError> {
        self.appel(Methode::Get, "/examens/mes-copies", None).await
    }

    pub async fn examens_anonymat_lever(&self, epreuve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/anonymat/levee"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// Dépose le PDF de l'attestation : versé au dossier de l'élève.
    pub async fn examens_attestation_pdf(
        &self,
        passage: Uuid,
        fichier: &crate::cahier_types::FichierDepotBody,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(fichier).map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/examens/certification-passages/{passage}/attestation-pdf"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    /// Attestation d'une réussite : référence du PDF et son empreinte SHA-256.
    pub async fn examens_attestation(
        &self,
        passage: Uuid,
        fichier_ref: &str,
        empreinte: &str,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/certification-passages/{passage}/attestation"),
            Some(serde_json::json!({ "fichier_ref": fichier_ref, "empreinte": empreinte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_oral_question_deposer(
        &self,
        candidat: Uuid,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/candidats/{candidat}/oral/questions"),
            Some(serde_json::json!({ "texte": texte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_oral_rattrapage(
        &self,
        passage: Uuid,
        jury: Uuid,
        salle: Option<Uuid>,
        debut: DateTime<Utc>,
        fin: DateTime<Utc>,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/oral/passages/{passage}/rattrapage"),
            Some(serde_json::json!({ "jury_id": jury, "salle_epreuve_id": salle, "debut": debut, "fin": fin })),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_sujet_publication(&self, id: Uuid, publier: bool) -> Result<(), ApiError> {
        self.appel(
            if publier {
                Methode::Post
            } else {
                Methode::Delete
            },
            &format!("/examens/sujets/{id}/publication"),
            None,
        )
        .await
    }

    pub async fn examens_mes_sujets_publies(&self) -> Result<Vec<SujetPublie>, ApiError> {
        self.appel(Methode::Get, "/examens/mes-sujets-publies", None)
            .await
    }

    pub async fn examens_ceremonie_reponses(
        &self,
        id: Uuid,
    ) -> Result<ReponsesCeremonie, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/ceremonies/{id}/reponses"),
            None,
        )
        .await
    }

    /// Errata des épreuves où l'on surveille, les non lus d'abord.
    pub async fn examens_mes_errata(&self) -> Result<Vec<ErratumExamenDto>, ApiError> {
        self.appel(Methode::Get, "/examens/mes-errata", None).await
    }

    pub async fn examens_erratum_lu(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/errata/{id}/lu"),
            Some(serde_json::json!({})),
        )
        .await
    }
}

#[derive(Clone, Debug, serde::Deserialize)]
struct LienSujet {
    url: String,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct EpreuveCalendrier {
    pub epreuve_id: Uuid,
    pub session: String,
    pub libelle: String,
    pub debut: chrono::DateTime<chrono::Utc>,
    pub duree_minutes: i16,
    #[serde(default)]
    pub materiel: Option<String>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    #[serde(default)]
    pub eleve: Option<String>,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct ConflitExamen {
    pub epreuve_id: Uuid,
    pub epreuve: String,
    pub debut: chrono::DateTime<chrono::Utc>,
    pub personne: String,
    pub nature: String,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct Requisition {
    pub salles: usize,
    pub cours_deplaces: usize,
    pub cours_sans_salle: usize,
    pub cours_refuses: usize,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct CoursADeplacer {
    pub seance_id: Uuid,
    pub jour: chrono::NaiveDate,
    pub heure_debut: chrono::NaiveTime,
    pub heure_fin: chrono::NaiveTime,
    pub classe: String,
    pub matiere: String,
    pub salle_actuelle: String,
    #[serde(default)]
    pub salle_proposee: Option<String>,
}

#[derive(Clone, Debug, serde::Deserialize)]
struct Annonces {
    candidats: i64,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct SeanceTouchee {
    pub seance_id: Uuid,
    pub jour: chrono::NaiveDate,
    pub heure_debut: chrono::NaiveTime,
    pub heure_fin: chrono::NaiveTime,
    pub classe: String,
    pub matiere: String,
    pub portee: String,
}

#[derive(Deserialize)]
struct LienBanque {
    url: String,
}
