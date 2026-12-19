//! Examens (socle 38), lots EX9 (fraude présumée), EX10 (oraux) et EX11 (CCF, chef-d'œuvre) : client des routes d'`ent-api`
//! (`examens_ex9.rs`, `examens_ex10.rs`, `examens_ex11.rs`), inchangées. Les types JSON reprennent ceux d'`ent-db`.
//! Le serveur décide de tout (droits, états, verrou, habilitation) ; ce client ne fait que transporter.
//! L'IA ne note jamais (R-EX27) : aucune route ni aucun champ d'IA ici.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Deserialize)]
struct CreeDto {
    id: Uuid,
}

fn corps<T: Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

// ── EX9 : fraude présumée ──────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NouvelleFraudeDto {
    pub salle_epreuve_id: Uuid,
    pub candidat_id: Uuid,
    pub constat: String,
    pub pieces_saisies: Option<String>,
    pub temoins: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FraudeDto {
    pub id: Uuid,
    pub epreuve_id: Uuid,
    pub salle_epreuve_id: Uuid,
    pub candidat_id: Uuid,
    pub etat: String,
    pub note_suspendue: bool,
    pub declare_par: Uuid,
    pub declare_le: DateTime<Utc>,
    pub rapporte_le: Option<DateTime<Utc>>,
    pub transmission_declaree_le: Option<DateTime<Utc>>,
    pub decision: Option<String>,
    pub clos_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SignatureFraudeDto {
    pub user_id: Uuid,
    pub refus: bool,
    pub observation: Option<String>,
    pub signe_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FraudeDetailDto {
    pub fraude: FraudeDto,
    pub constat: String,
    pub pieces_saisies: Option<String>,
    pub rapport_ref: Option<String>,
    pub decision_motif: Option<String>,
    pub temoins: Vec<Uuid>,
    pub signatures: Vec<SignatureFraudeDto>,
}

impl ApiClient {
    /// `GET /examens/epreuves/{id}/fraudes` (gestion).
    pub async fn examens_fraudes(&self, epreuve: Uuid) -> Result<Vec<FraudeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/fraudes"),
            None,
        )
        .await
    }

    /// `GET /examens/fraudes/{id}` : dossier complet, témoins compris (gestion seule).
    pub async fn examens_fraude(&self, id: Uuid) -> Result<FraudeDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/examens/fraudes/{id}"), None)
            .await
    }

    /// `POST /examens/fraudes` (201).
    pub async fn examens_fraude_declarer(&self, n: &NouvelleFraudeDto) -> Result<Uuid, ApiError> {
        let r: CreeDto = self
            .appel(Methode::Post, "/examens/fraudes", corps(n)?)
            .await?;
        Ok(r.id)
    }

    /// `POST /examens/fraudes/{id}/rapport` (204) : référence du procès-verbal et empreinte SHA-256 (64 caractères hexadécimaux).
    pub async fn examens_fraude_rapporter(
        &self,
        id: Uuid,
        rapport_ref: &str,
        empreinte: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/fraudes/{id}/rapport"),
            Some(serde_json::json!({ "rapport_ref": rapport_ref, "empreinte": empreinte })),
        )
        .await
    }

    /// `POST /examens/fraudes/{id}/signature` (204) : contresignature, ou refus mentionné avec observation.
    pub async fn examens_fraude_signer(
        &self,
        id: Uuid,
        refus: bool,
        observation: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/fraudes/{id}/signature"),
            Some(serde_json::json!({ "refus": refus, "observation": observation })),
        )
        .await
    }

    /// `POST /examens/fraudes/{id}/transmission` (204) : **déclaration** de la direction, jamais une preuve (R-EX22).
    pub async fn examens_fraude_transmission(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/fraudes/{id}/transmission"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /examens/fraudes/{id}/decision` (204) : direction seule ; aucune sanction automatique (R-EX24).
    pub async fn examens_fraude_decider(
        &self,
        id: Uuid,
        decision: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/fraudes/{id}/decision"),
            Some(serde_json::json!({ "decision": decision, "motif": motif })),
        )
        .await
    }
}

// ── EX10 : oraux ───────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct JuryDto {
    pub id: Uuid,
    pub libelle: String,
    pub membres: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SujetOralDto {
    pub id: Uuid,
    pub candidat_id: Uuid,
    pub intitule: String,
    pub etat: String,
    pub declare_le: DateTime<Utc>,
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PassageOralDto {
    pub id: Uuid,
    pub candidat_id: Uuid,
    pub jury_id: Uuid,
    pub salle_epreuve_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub etat: String,
    pub rattrape_de: Option<Uuid>,
    pub verrouille: bool,
    pub question_tiree: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct NoteOralDto {
    pub version: i32,
    pub note: f64,
    pub appreciation: Option<String>,
    pub saisi_par: Uuid,
    pub saisi_le: DateTime<Utc>,
    pub motif_correction: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonPassageOralDto {
    pub epreuve_id: Uuid,
    pub candidat_id: Uuid,
    pub jury: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub salle_epreuve_id: Option<Uuid>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct NouveauPassageOralDto {
    pub candidat_id: Uuid,
    pub jury_id: Uuid,
    pub salle_epreuve_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DemandePlanningDto {
    pub jury_id: Uuid,
    pub salle_epreuve_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i64,
    pub pause_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PropositionPlanningDto {
    pub passages: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>)>,
    pub appliques: bool,
}

/// Une note saisie : soit une note directe, soit des critères (le serveur calcule la note sur la grille).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NouvelleNoteOralDto {
    pub note: Option<f64>,
    pub appreciation: Option<String>,
    pub motif_correction: Option<String>,
}

impl ApiClient {
    /// `GET /examens/epreuves/{id}/oral/juries`.
    pub async fn examens_oral_juries(&self, epreuve: Uuid) -> Result<Vec<JuryDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/oral/juries"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/oral/juries` (201) : deux membres du personnel au moins.
    pub async fn examens_oral_jury_creer(
        &self,
        epreuve: Uuid,
        libelle: &str,
        membres: &[Uuid],
    ) -> Result<Uuid, ApiError> {
        let r: CreeDto = self
            .appel(
                Methode::Post,
                &format!("/examens/epreuves/{epreuve}/oral/juries"),
                Some(serde_json::json!({ "libelle": libelle, "membres": membres })),
            )
            .await?;
        Ok(r.id)
    }

    /// `GET /examens/epreuves/{id}/oral/sujets`.
    pub async fn examens_oral_sujets(&self, epreuve: Uuid) -> Result<Vec<SujetOralDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/oral/sujets"),
            None,
        )
        .await
    }

    /// `POST /examens/oral/sujets/{id}/decision` (204) : validation, ou refus avec motif.
    pub async fn examens_oral_sujet_decider(
        &self,
        id: Uuid,
        valide: bool,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/oral/sujets/{id}/decision"),
            Some(serde_json::json!({ "valide": valide, "motif": motif })),
        )
        .await
    }

    /// `GET /examens/epreuves/{id}/oral/passages`.
    pub async fn examens_oral_passages(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<PassageOralDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/oral/passages"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/oral/passages` (201).
    pub async fn examens_oral_passage_planifier(
        &self,
        epreuve: Uuid,
        n: &NouveauPassageOralDto,
    ) -> Result<Uuid, ApiError> {
        let r: CreeDto = self
            .appel(
                Methode::Post,
                &format!("/examens/epreuves/{epreuve}/oral/passages"),
                corps(n)?,
            )
            .await?;
        Ok(r.id)
    }

    /// `POST /examens/epreuves/{id}/oral/planning?appliquer=…` : proposition (rien d'écrit), ou application explicite.
    pub async fn examens_oral_planning(
        &self,
        epreuve: Uuid,
        d: &DemandePlanningDto,
        appliquer: bool,
    ) -> Result<PropositionPlanningDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/oral/planning?appliquer={appliquer}"),
            corps(d)?,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/oral/verrou` : pose le verrou de notation ; rend le nombre de passages verrouillés.
    pub async fn examens_oral_verrouiller(&self, epreuve: Uuid) -> Result<i64, ApiError> {
        #[derive(Deserialize)]
        struct R {
            verrouilles: i64,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/examens/epreuves/{epreuve}/oral/verrou"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(r.verrouilles)
    }

    /// `POST /examens/oral/passages/{id}/marque` (204) : absent ou de nouveau présent. Le passage reste en trace.
    pub async fn examens_oral_marquer(&self, id: Uuid, absent: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/oral/passages/{id}/marque"),
            Some(serde_json::json!({ "absent": absent })),
        )
        .await
    }

    /// `POST /examens/oral/passages/{id}/question` : tire la question (une seule fois, jamais rejouée).
    pub async fn examens_oral_tirer(&self, id: Uuid) -> Result<String, ApiError> {
        #[derive(Deserialize)]
        struct R {
            question: String,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/examens/oral/passages/{id}/question"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(r.question)
    }

    /// `GET /examens/oral/passages/{id}/notes` : toutes les versions (membres du jury et gestion).
    pub async fn examens_oral_notes(&self, id: Uuid) -> Result<Vec<NoteOralDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/oral/passages/{id}/notes"),
            None,
        )
        .await
    }

    /// `POST /examens/oral/passages/{id}/notes` (201) : ajoute une version ; rend son numéro.
    pub async fn examens_oral_noter(
        &self,
        id: Uuid,
        n: &NouvelleNoteOralDto,
    ) -> Result<i32, ApiError> {
        #[derive(Deserialize)]
        struct R {
            version: i32,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/examens/oral/passages/{id}/notes"),
                corps(n)?,
            )
            .await?;
        Ok(r.version)
    }

    /// `GET /examens/oral/mes-passages` : l'élève voit créneau, jury et salle, jamais note ni question tirée.
    pub async fn examens_oral_mes_passages(&self) -> Result<Vec<MonPassageOralDto>, ApiError> {
        self.appel(Methode::Get, "/examens/oral/mes-passages", None)
            .await
    }
}

// ── EX11 : CCF, chef-d'œuvre, procès-verbaux ───────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct HabilitationDto {
    pub id: Uuid,
    pub user_id: Uuid,
    pub discipline: String,
    pub valide_du: NaiveDate,
    pub valide_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CritereGrilleDto {
    pub libelle: String,
    pub maximum: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NouvelleSituationDto {
    pub genre: Option<String>,
    pub libelle: String,
    pub discipline: String,
    pub prevue_le: DateTime<Utc>,
    pub remplace_id: Option<Uuid>,
    pub criteres: Vec<CritereGrilleDto>,
    pub evaluateurs: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CritereDto {
    pub id: Uuid,
    pub libelle: String,
    pub maximum: f64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SituationDto {
    pub id: Uuid,
    pub genre: String,
    pub libelle: String,
    pub discipline: String,
    pub prevue_le: DateTime<Utc>,
    pub remplace_id: Option<Uuid>,
    pub etat: String,
    pub pv_arrete_le: Option<DateTime<Utc>>,
    pub transmission_declaree_le: Option<DateTime<Utc>>,
    pub evaluateurs: Vec<Uuid>,
    pub signatures: Vec<Uuid>,
    pub candidats_manquants: i64,
    #[serde(default)]
    pub criteres: Vec<CritereDto>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ChefOeuvreDto {
    pub elaboration: Option<f64>,
    pub oral: Option<f64>,
    pub moyenne_affichee: Option<f64>,
}

impl ApiClient {
    /// `GET /examens/ccf/habilitations` (direction).
    pub async fn examens_ccf_habilitations(&self) -> Result<Vec<HabilitationDto>, ApiError> {
        self.appel(Methode::Get, "/examens/ccf/habilitations", None)
            .await
    }

    /// `POST /examens/ccf/habilitations` (201) : direction ; un membre du personnel, une discipline (code minuscule).
    pub async fn examens_ccf_habilitation_ajouter(
        &self,
        user_id: Uuid,
        discipline: &str,
        valide_du: NaiveDate,
        valide_au: Option<NaiveDate>,
    ) -> Result<Uuid, ApiError> {
        let r: CreeDto = self
            .appel(
                Methode::Post,
                "/examens/ccf/habilitations",
                Some(serde_json::json!({
                    "user_id": user_id,
                    "discipline": discipline,
                    "valide_du": valide_du,
                    "valide_au": valide_au,
                })),
            )
            .await?;
        Ok(r.id)
    }

    /// `GET /examens/epreuves/{id}/ccf/situations` : tableau des situations de l'épreuve.
    pub async fn examens_ccf_situations(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<SituationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/ccf/situations"),
            None,
        )
        .await
    }

    /// `POST /examens/epreuves/{id}/ccf/situations` (201).
    pub async fn examens_ccf_situation_creer(
        &self,
        epreuve: Uuid,
        n: &NouvelleSituationDto,
    ) -> Result<Uuid, ApiError> {
        let r: CreeDto = self
            .appel(
                Methode::Post,
                &format!("/examens/epreuves/{epreuve}/ccf/situations"),
                corps(n)?,
            )
            .await?;
        Ok(r.id)
    }

    /// `POST /examens/ccf/situations/{id}/pv` : arrête le procès-verbal (tous les candidats évalués) ; rend l'empreinte.
    pub async fn examens_ccf_pv_arreter(&self, situation: Uuid) -> Result<String, ApiError> {
        #[derive(Deserialize)]
        struct R {
            empreinte: String,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/examens/ccf/situations/{situation}/pv"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(r.empreinte)
    }

    /// `POST /examens/ccf/situations/{id}/pv/signature` (204) : signature d'un évaluateur de la situation.
    pub async fn examens_ccf_pv_signer(&self, situation: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/ccf/situations/{situation}/pv/signature"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /examens/ccf/situations/{id}/transmission` (204) : **déclaration** seulement (R-EX22).
    pub async fn examens_ccf_transmission(&self, situation: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/ccf/situations/{situation}/transmission"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /examens/ccf/situations/{id}/candidats/{candidat}/evaluation` : `evalue` (un nombre de points par critère),
    /// `absent_justifie` ou `dispense` (motif obligatoire, décision seulement). Rend la note calculée, s'il y en a une.
    pub async fn examens_ccf_evaluer(
        &self,
        situation: Uuid,
        candidat: Uuid,
        statut: &str,
        points: &[(Uuid, f64)],
        motif: Option<&str>,
    ) -> Result<Option<f64>, ApiError> {
        #[derive(Deserialize)]
        struct R {
            note: Option<f64>,
        }
        let points: Vec<serde_json::Value> = points
            .iter()
            .map(|(c, p)| serde_json::json!({ "critere_id": c, "points": p }))
            .collect();
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/examens/ccf/situations/{situation}/candidats/{candidat}/evaluation"),
                Some(serde_json::json!({ "statut": statut, "points": points, "motif": motif })),
            )
            .await?;
        Ok(r.note)
    }

    /// `GET /examens/ccf/eleves/{id}/chef-oeuvre` : calcul 50/50 affiché pour information seulement.
    pub async fn examens_ccf_chef_oeuvre(&self, eleve: Uuid) -> Result<ChefOeuvreDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/ccf/eleves/{eleve}/chef-oeuvre"),
            None,
        )
        .await
    }
}
