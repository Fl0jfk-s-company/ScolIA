//! Emploi du temps, lot T3 : modifications groupées (grève, fermeture, salle fermée) et rattrapage.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Corps de `POST /edt/lots` et `/edt/lots/apercu`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LotEdtBody {
    /// `annulation` ou `neutralisation`.
    pub nature: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `etablissement`, `classes`, `niveau`…
    pub portee: String,
    pub cibles: Vec<Uuid>,
    pub motif_public_code: String,
    pub motif_public: Option<String>,
    /// Une même clé n'est appliquée qu'une fois.
    pub cle: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChiffresLotDto {
    pub nb_seances: i64,
    pub nb_classes: i64,
    pub nb_eleves: i64,
    pub nb_intervenants: i64,
    pub nb_notifications: i64,
    pub deja_inactives: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatLotDto {
    pub deja_applique: bool,
    pub lot_id: Option<Uuid>,
    pub chiffres: ChiffresLotDto,
}

/// Professeur de la liste à cocher d'une grève.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CandidatGreveDto {
    pub user_id: Uuid,
    pub nom: String,
    pub nb_seances: i64,
}

/// Corps de `POST /edt/greve`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct GreveEdtBody {
    pub jour: NaiveDate,
    /// `matin`, `apres_midi` ou `journee`.
    pub demi_journee: String,
    pub intervenants: Vec<Uuid>,
    pub cle: Option<String>,
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PropositionSalleDto {
    pub seance_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub effectif: i64,
    pub lieu_propose: Option<Uuid>,
}

/// Corps de `POST /edt/salles/{id}/fermeture`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SalleFermeeBody {
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// (séance, salle de remplacement)
    pub propositions: Vec<(Uuid, Uuid)>,
    pub motif_public_code: Option<String>,
    pub cle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatSalleFermeeDto {
    pub deja_applique: bool,
    pub appliquees: Vec<Uuid>,
    pub refusees: Vec<(Uuid, Vec<ConflitEdtDto>)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConflitEdtDto {
    pub code: String,
    pub dur: bool,
    pub nombre: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SeanceNonAssureeDto {
    pub seance_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub cours_id: Option<Uuid>,
    pub classe: String,
    pub raison: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlageRattrapageDto {
    pub jour: NaiveDate,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

/// Corps de `POST /edt/modifications` pour une séance ajoutée (rattrapage).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AjoutSeanceBody {
    pub changement: AjoutSeance,
    pub motif_public_code: String,
    pub cle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AjoutSeance {
    Ajout {
        cours_id: Uuid,
        jour: NaiveDate,
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatModifDto {
    pub applique: bool,
    pub conflits: Vec<ConflitEdtDto>,
}

/// Modification vivante d'une séance, qu'on peut lever.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModificationVivanteDto {
    pub id: Uuid,
    pub type_code: String,
}

/// Séance réelle d'un jour (`GET /edt/seances-du-jour`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SeanceDuJourDto {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    pub classe_id: Option<Uuid>,
    pub cours_id: Option<Uuid>,
    pub matiere_libelle: String,
    pub prof_user_id: Uuid,
    pub prof_nom: Option<String>,
    pub remplacant_nom: Option<String>,
    pub salle: Option<String>,
    pub etat: String,
    pub passee: bool,
    pub modifications: Vec<ModificationVivanteDto>,
}

/// Changement demandé sur une séance (`POST /edt/modifications`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChangementSeanceDto {
    Annulation,
    Deplacement {
        nouveau_jour: NaiveDate,
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
        lieu_id: Option<Uuid>,
    },
    ChangementLieu {
        lieu_id: Uuid,
    },
    ChangementHoraire {
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
    },
    Fusion {
        avec_seance_id: Uuid,
    },
    AutreCours {
        cours_id: Uuid,
    },
    Ajout {
        cours_id: Uuid,
        jour: NaiveDate,
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
        lieu_id: Option<Uuid>,
    },
}

/// Corps de `POST /edt/modifications`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ModifierSeanceBody {
    pub seance_id: Option<Uuid>,
    pub changement: ChangementSeanceDto,
    pub motif_public_code: String,
    pub motif_interne: Option<String>,
    /// Motif de forçage des conflits (direction seulement).
    pub forcer: Option<String>,
    pub apercu: bool,
}

/// Correction d'une séance passée (`POST /edt/corrections-passe`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChangementPasseDto {
    Tenue,
    NonTenue,
    Lieu {
        lieu_id: Uuid,
    },
    Horaire {
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CorrectionPasseBody {
    pub seance_id: Uuid,
    pub changement: ChangementPasseDto,
    pub motif_public_code: String,
    pub motif_interne: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EffetsAvalDto {
    pub appel_deja_fait: bool,
    pub contenus_cahier: i64,
    pub travaux: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatCorrectionDto {
    pub effets_aval: EffetsAvalDto,
}
