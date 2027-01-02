//! Personnels (socle 6, lot P7) : départ guidé d'un agent (`docs/socles/06_PERSONNELS.md` §10.3, PRS-30, PRS-31,
//! PRS-35). Routes `ent-api/src/personnels_depart.rs`. Aucune logique métier.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /personnels/agents/{id}/departs` (PRS-30). Le motif est codé (jamais de texte).
#[derive(Clone, Debug, Deserialize)]
pub struct PlanifierDepartBody {
    /// Engagement qui prend fin ; défaut : l'unique engagement en cours à la date de départ.
    #[serde(default)]
    pub engagement_id: Option<Uuid>,
    /// Dernier jour de l'agent.
    pub date_depart: NaiveDate,
    pub motif_fin: String,
}

/// Ce que le départ touche, au jour de départ (PRS-31 : récapitulatif avant / après).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RecapDepartDto {
    /// Interventions de services encore ouvertes après le départ.
    pub interventions: i64,
    /// Missions encore ouvertes après le départ.
    pub missions: i64,
    pub responsabilites_groupes: i64,
    pub equipes: i64,
    /// Délégations accordées ou reçues encore en cours.
    pub delegations: i64,
    /// Services dont l'agent est le seul à saisir : ils deviennent vacants (calculé, rien à décider ici).
    pub services_sans_successeur: i64,
    /// Éléments qui COMMENCENT après la date de départ : à corriger avant l'exécution.
    pub commencent_apres_depart: i64,
    /// Contrats de paie encore ouverts après la date de départ : à terminer aux mêmes date et motif.
    #[serde(default)]
    pub contrats_paie: i64,
    /// Matériel et ouvrages prêtés à l'agent, pas encore rendus.
    #[serde(default)]
    pub prets_a_rendre: i64,
    /// Badges d'accès qu'il détient (ou vient de rendre) et qui ne sont pas encore désactivés (R-RM20).
    #[serde(default)]
    pub badges_a_desactiver: i64,
    /// Parmi les conversations, celles avec des familles ou des élèves : elles recevront un message.
    #[serde(default)]
    pub conversations_familles: i64,
    /// Un autre engagement est en cours aujourd'hui (réembauche) : rien ne se confie.
    #[serde(default)]
    pub reengage: bool,
    /// Conversations de messagerie à confier à un collègue (ou à clore, pour les fils internes).
    #[serde(default)]
    pub conversations: i64,
    /// Compte de l'agent, pour confier ses conversations.
    #[serde(default)]
    pub compte_user_id: Option<Uuid>,
    /// État de l'accès au compte : `ouvert`, `suspendu`, `ferme` ou `sans_compte`.
    pub acces: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DepartDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub engagement_id: Uuid,
    pub date_depart: NaiveDate,
    pub motif_fin: String,
    /// `planifie`, `execute` ou `annule`.
    pub statut: String,
    /// Récapitulatif de ce qui reste ouvert (avant l'exécution) ou de ce qu'il reste (après).
    pub recap: RecapDepartDto,
}
