//! Bourses (socle 26, lot B1) : `GET /moi/bourses` d'`ent-api`. Le serveur décide qui voit quoi (responsables de l'élève,
//! élève majeur) et ne renvoie jamais le texte libre d'un motif : seulement le libellé du motif codé. Montants en centimes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Un dossier de bourse tel que la famille le lit.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierBourseFamille {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub annee_scolaire: String,
    pub campagne_libelle: String,
    pub statut: String,
    pub statut_libelle: String,
    pub echelon: Option<i16>,
    pub montant_annuel_centimes: Option<i64>,
    pub trimestres_centimes: Option<[i64; 3]>,
    pub mode_versement: Option<String>,
    pub motif_libelle: Option<String>,
    pub decide_le: Option<DateTime<Utc>>,
}

impl ApiClient {
    /// `GET /moi/bourses` : les dossiers de bourse des enfants de la personne connectée (ou les siens, si majeure).
    pub async fn bourses_mes_dossiers(&self) -> Result<Vec<DossierBourseFamille>, ApiError> {
        self.appel(Methode::Get, "/moi/bourses", None).await
    }
}

/// Réglage de l'établissement : montants montrés aussi au titulaire de l'autorité parentale qui ne paie pas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct ReglageMontantsBourse {
    pub montants_aux_titulaires: bool,
}

impl ApiClient {
    /// `GET /bourses/reglage-famille` (droit `bourses.gerer`).
    pub async fn bourses_reglage_famille(&self) -> Result<ReglageMontantsBourse, ApiError> {
        self.appel(Methode::Get, "/bourses/reglage-famille", None)
            .await
    }

    /// `PUT /bourses/reglage-famille`.
    pub async fn bourses_regler_famille(
        &self,
        reglage: ReglageMontantsBourse,
    ) -> Result<ReglageMontantsBourse, ApiError> {
        let corps =
            serde_json::json!({ "montants_aux_titulaires": reglage.montants_aux_titulaires });
        self.appel(Methode::Put, "/bourses/reglage-famille", Some(corps))
            .await
    }
}

/// Une campagne de bourses (personnel).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CampagneBourse {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub libelle: String,
    pub ouverture: NaiveDate,
    pub cloture_prevue: NaiveDate,
    pub close: bool,
}

/// Un dossier de bourse tel que le personnel le lit (motif libre compris).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierBourse {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub echelon: Option<i16>,
    pub montant_annuel_centimes: Option<i64>,
    pub mode_versement: Option<String>,
    pub motif: Option<String>,
    pub motif_code: Option<String>,
    pub reference_externe: Option<String>,
    /// Cycle retenu à l'accord (`college` ou `lycee`), absent si l'accord a été saisi sans cycle.
    #[serde(default)]
    pub cycle: Option<String>,
    pub version: i32,
}

impl ApiClient {
    /// `GET /bourses/campagnes` (`bourses.gerer`).
    pub async fn bourses_campagnes(&self) -> Result<Vec<CampagneBourse>, ApiError> {
        self.appel(Methode::Get, "/bourses/campagnes", None).await
    }

    /// `POST /bourses/campagnes` : une campagne par année scolaire (`AAAA-AAAA`).
    pub async fn bourses_creer_campagne(
        &self,
        annee_scolaire: &str,
        libelle: &str,
        ouverture: NaiveDate,
        cloture_prevue: NaiveDate,
    ) -> Result<CampagneBourse, ApiError> {
        let corps = serde_json::json!({
            "annee_scolaire": annee_scolaire, "libelle": libelle,
            "ouverture": ouverture, "cloture_prevue": cloture_prevue,
        });
        self.appel(Methode::Post, "/bourses/campagnes", Some(corps))
            .await
    }

    /// `POST /bourses/campagnes/{id}/cloture` : définitive, idempotente.
    pub async fn bourses_clore_campagne(&self, id: Uuid) -> Result<CampagneBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/campagnes/{id}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /bourses/dossiers?campagne_id=&statut=`.
    pub async fn bourses_dossiers(
        &self,
        campagne: Uuid,
        statut: &str,
    ) -> Result<Vec<DossierBourse>, ApiError> {
        let mut chemin = format!("/bourses/dossiers?campagne_id={campagne}");
        if !statut.is_empty() {
            chemin.push_str(&format!("&statut={statut}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /bourses/dossiers` : ouvre la demande d'un élève dans une campagne.
    pub async fn bourses_ouvrir_dossier(
        &self,
        campagne: Uuid,
        eleve: Uuid,
        reference: Option<&str>,
    ) -> Result<DossierBourse, ApiError> {
        let corps = serde_json::json!({ "campagne_id": campagne, "eleve_id": eleve, "reference_externe": reference });
        self.appel(Methode::Post, "/bourses/dossiers", Some(corps))
            .await
    }

    /// `POST /bourses/dossiers/{id}/instruction` (version lue obligatoire).
    pub async fn bourses_instruire(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<DossierBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{id}/instruction"),
            Some(serde_json::json!({ "version": version })),
        )
        .await
    }

    /// `POST /bourses/dossiers/{id}/accord` : échelon, montant annuel en centimes, mode `deduction` ou `famille`.
    /// `cycle` (`college` ou `lycee`) fait contrôler l'échelon et le montant par le serveur ; `None` : accord libre.
    pub async fn bourses_accorder(
        &self,
        id: Uuid,
        version: i32,
        echelon: i16,
        montant_centimes: i64,
        mode: &str,
        cycle: Option<&str>,
    ) -> Result<DossierBourse, ApiError> {
        let corps = serde_json::json!({ "version": version, "echelon": echelon, "montant_annuel_centimes": montant_centimes, "mode_versement": mode, "cycle": cycle });
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{id}/accord"),
            Some(corps),
        )
        .await
    }

    /// `POST /bourses/dossiers/{id}/refus` ou `/annulation` : motif obligatoire, motif codé conseillé.
    pub async fn bourses_motiver(
        &self,
        id: Uuid,
        annuler: bool,
        version: i32,
        motif: &str,
        motif_code: Option<&str>,
    ) -> Result<DossierBourse, ApiError> {
        let geste = if annuler { "annulation" } else { "refus" };
        let corps =
            serde_json::json!({ "version": version, "motif": motif, "motif_code": motif_code });
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{id}/{geste}"),
            Some(corps),
        )
        .await
    }
}

/// Un dispositif d'aide locale.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DispositifAide {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub libelle: String,
    pub financeur_libelle: String,
    pub cible_libelle: String,
    pub plafond_eleve_centimes: i64,
    pub budget_centimes: Option<i64>,
    pub attribue_centimes: i64,
    pub reste_centimes: Option<i64>,
    pub publie: bool,
}

/// Une aide locale attribuée à un élève (lecture du personnel).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AttributionAide {
    pub id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub montant_centimes: i64,
    pub statut: String,
    pub motif_libelle: Option<String>,
}

/// Une version du quotient familial.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct QuotientBourse {
    pub version: i32,
    pub quotient_euros: i32,
    pub cree_le: DateTime<Utc>,
}

/// Une prime attachée à un dossier de bourse accordé.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PrimeBourse {
    pub id: Uuid,
    pub nature_libelle: String,
    pub montant_centimes: i64,
    pub statut: String,
    pub motif_libelle: Option<String>,
}

/// Un recours après refus.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RecoursBourse {
    pub id: Uuid,
    pub statut: String,
    pub nature: String,
    pub motif_libelle: String,
    pub dossier_remplacant_id: Option<Uuid>,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EchelonPilotage {
    pub echelon: i16,
    pub dossiers: i64,
    pub montant_centimes: i64,
}

/// Pilotage d'une campagne (sans identité).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PilotageBourses {
    pub demandes: i64,
    pub instruction: i64,
    pub accordees: i64,
    pub refusees: i64,
    pub annulees: i64,
    pub taux_instruction_pct: i64,
    pub delai_moyen_heures: Option<i64>,
    pub montant_accorde_centimes: i64,
    pub par_echelon: Vec<EchelonPilotage>,
    pub primes_centimes: i64,
    pub recours_ouverts: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PrimeFamille {
    pub eleve_prenom: String,
    pub nature_libelle: String,
    pub montant_centimes: i64,
    pub annee_scolaire: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AideFamille {
    pub eleve_prenom: String,
    pub dispositif_libelle: String,
    pub financeur_libelle: String,
    pub cible_libelle: String,
    pub montant_centimes: i64,
    pub annee_scolaire: String,
}

/// Primes et aides locales publiées, telles que la famille les lit.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AidesFamille {
    pub primes: Vec<PrimeFamille>,
    pub aides_locales: Vec<AideFamille>,
}

impl ApiClient {
    /// `GET /moi/aides`.
    pub async fn bourses_mes_aides(&self) -> Result<AidesFamille, ApiError> {
        self.appel(Methode::Get, "/moi/aides", None).await
    }

    /// `GET /bourses/aides/dispositifs` (`bourses.gerer`).
    pub async fn bourses_dispositifs(&self) -> Result<Vec<DispositifAide>, ApiError> {
        self.appel(Methode::Get, "/bourses/aides/dispositifs", None)
            .await
    }

    /// `POST /bourses/aides/dispositifs`.
    pub async fn bourses_creer_dispositif(
        &self,
        annee_scolaire: &str,
        libelle: &str,
        financeur: &str,
        cible: &str,
        plafond_eleve_centimes: i64,
        budget_centimes: Option<i64>,
    ) -> Result<DispositifAide, ApiError> {
        let corps = serde_json::json!({
            "annee_scolaire": annee_scolaire, "libelle": libelle, "financeur": financeur, "cible": cible,
            "plafond_eleve_centimes": plafond_eleve_centimes, "budget_centimes": budget_centimes,
        });
        self.appel(Methode::Post, "/bourses/aides/dispositifs", Some(corps))
            .await
    }

    /// `POST /bourses/aides/dispositifs/{id}/publication` : le règlement devient lisible par les familles.
    pub async fn bourses_publier_dispositif(&self, id: Uuid) -> Result<DispositifAide, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/aides/dispositifs/{id}/publication"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /bourses/aides/dispositifs/{id}/attributions`.
    pub async fn bourses_attributions(
        &self,
        dispositif: Uuid,
    ) -> Result<Vec<AttributionAide>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/aides/dispositifs/{dispositif}/attributions"),
            None,
        )
        .await
    }

    /// `POST /bourses/aides/attributions`.
    pub async fn bourses_attribuer_aide(
        &self,
        dispositif: Uuid,
        eleve: Uuid,
        montant_centimes: i64,
    ) -> Result<AttributionAide, ApiError> {
        let corps = serde_json::json!({ "dispositif_id": dispositif, "eleve_id": eleve, "montant_centimes": montant_centimes });
        self.appel(Methode::Post, "/bourses/aides/attributions", Some(corps))
            .await
    }

    /// `POST /bourses/aides/attributions/{id}/annulation` : motif codé.
    pub async fn bourses_annuler_aide(
        &self,
        id: Uuid,
        motif_code: &str,
    ) -> Result<AttributionAide, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/aides/attributions/{id}/annulation"),
            Some(serde_json::json!({ "motif_code": motif_code })),
        )
        .await
    }

    /// `POST /bourses/quotient` : nouvelle version du quotient familial.
    pub async fn bourses_poser_quotient(
        &self,
        eleve: Uuid,
        annee: &str,
        quotient_euros: i32,
    ) -> Result<QuotientBourse, ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "annee_scolaire": annee, "quotient_euros": quotient_euros });
        self.appel(Methode::Post, "/bourses/quotient", Some(corps))
            .await
    }

    /// `GET /eleves/{id}/bourses/quotient?annee=`.
    pub async fn bourses_quotients(
        &self,
        eleve: Uuid,
        annee: &str,
    ) -> Result<Vec<QuotientBourse>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/bourses/quotient?annee={annee}"),
            None,
        )
        .await
    }

    /// `GET /bourses/dossiers/{id}/primes`.
    pub async fn bourses_primes(&self, dossier: Uuid) -> Result<Vec<PrimeBourse>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/dossiers/{dossier}/primes"),
            None,
        )
        .await
    }

    /// `POST /bourses/primes`.
    pub async fn bourses_attribuer_prime(
        &self,
        dossier: Uuid,
        nature: &str,
        montant_centimes: i64,
    ) -> Result<PrimeBourse, ApiError> {
        let corps = serde_json::json!({ "dossier_id": dossier, "nature": nature, "montant_centimes": montant_centimes });
        self.appel(Methode::Post, "/bourses/primes", Some(corps))
            .await
    }

    /// `POST /bourses/primes/{id}/annulation`.
    pub async fn bourses_annuler_prime(
        &self,
        id: Uuid,
        motif_code: &str,
    ) -> Result<PrimeBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/primes/{id}/annulation"),
            Some(serde_json::json!({ "motif_code": motif_code })),
        )
        .await
    }

    /// `GET /bourses/dossiers/{id}/recours`.
    pub async fn bourses_recours(&self, dossier: Uuid) -> Result<Vec<RecoursBourse>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/dossiers/{dossier}/recours"),
            None,
        )
        .await
    }

    /// `POST /bourses/recours` : sur un dossier refusé.
    pub async fn bourses_deposer_recours(
        &self,
        dossier: Uuid,
        nature: &str,
        motif_code: &str,
    ) -> Result<RecoursBourse, ApiError> {
        let corps = serde_json::json!({ "dossier_id": dossier, "nature": nature, "motif_code": motif_code });
        self.appel(Methode::Post, "/bourses/recours", Some(corps))
            .await
    }

    /// `POST /bourses/recours/{id}/decision` : accepté, il ouvre un dossier de remplacement.
    pub async fn bourses_decider_recours(
        &self,
        id: Uuid,
        version: i32,
        accepte: bool,
    ) -> Result<RecoursBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/recours/{id}/decision"),
            Some(serde_json::json!({ "version": version, "accepte": accepte })),
        )
        .await
    }

    /// `GET /bourses/campagnes/{id}/pilotage`.
    pub async fn bourses_pilotage(&self, campagne: Uuid) -> Result<PilotageBourses, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/campagnes/{campagne}/pilotage"),
            None,
        )
        .await
    }
}

/// Reliquat d'une bourse en déduction supérieure à la cantine et à l'internat (lot B4).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReliquatBourse {
    pub dossier_id: Uuid,
    pub eleve: String,
    pub accorde_centimes: i64,
    pub deduit_centimes: i64,
    pub deja_credite_centimes: i64,
    pub reliquat_centimes: i64,
    pub foyer_id: Option<Uuid>,
    /// Raison d'une saisie à la main, dite par le serveur.
    #[serde(default)]
    pub a_la_main: Option<String>,
}

/// Une échéance de versement d'une bourse à la famille (lot B4) : un trimestre, un montant en centimes.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcheanceBourse {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub trimestre: i16,
    pub montant_centimes: i64,
    pub statut: String,
    pub versee_le: Option<NaiveDate>,
    pub reference_versement: Option<String>,
    /// Élève du dossier : rempli par la liste de l'établissement (`GET /bourses/echeances`).
    #[serde(default)]
    pub eleve_prenom: Option<String>,
    #[serde(default)]
    pub eleve_nom: Option<String>,
}

impl ApiClient {
    /// `GET /bourses/echeances` : les versements de l'établissement, par état (`prevue`, `versee`, `annulee`) et trimestre.
    pub async fn bourses_echeances_liste(
        &self,
        statut: Option<&str>,
        trimestre: Option<i16>,
    ) -> Result<Vec<EcheanceBourse>, ApiError> {
        let mut q = Vec::new();
        if let Some(s) = statut {
            q.push(format!("statut={s}"));
        }
        if let Some(t) = trimestre {
            q.push(format!("trimestre={t}"));
        }
        let chemin = if q.is_empty() {
            "/bourses/echeances".to_string()
        } else {
            format!("/bourses/echeances?{}", q.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn bourses_reliquats(&self, annee: &str) -> Result<Vec<ReliquatBourse>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/reliquats?annee={annee}"),
            None,
        )
        .await
    }

    pub async fn bourses_reliquat_crediter(
        &self,
        dossier: Uuid,
        annee: &str,
    ) -> Result<Vec<ReliquatBourse>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/reliquats/{dossier}/credit?annee={annee}"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /bourses/dossiers/{id}/echeances` (`bourses.gerer`).
    pub async fn bourses_echeances(&self, dossier: Uuid) -> Result<Vec<EcheanceBourse>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/dossiers/{dossier}/echeances"),
            None,
        )
        .await
    }

    /// `POST /bourses/dossiers/{id}/echeances` : génère les trois échéances d'un accord versé à la famille (une seule fois).
    pub async fn bourses_generer_echeances(
        &self,
        dossier: Uuid,
    ) -> Result<Vec<EcheanceBourse>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{dossier}/echeances"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /bourses/echeances/{id}/versement` : date et référence du versement, définitif.
    pub async fn bourses_verser_echeance(
        &self,
        echeance: Uuid,
        versee_le: NaiveDate,
        reference: &str,
    ) -> Result<EcheanceBourse, ApiError> {
        let corps = serde_json::json!({ "versee_le": versee_le, "reference": reference });
        self.appel(
            Methode::Post,
            &format!("/bourses/echeances/{echeance}/versement"),
            Some(corps),
        )
        .await
    }
}

/// Une échéance de versement telle que la famille la lit (jamais la référence du versement).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcheanceBourseFamille {
    pub id: Uuid,
    pub dossier_id: Uuid,
    pub trimestre: i16,
    pub montant_centimes: i64,
    pub statut: String,
    pub statut_libelle: String,
    pub versee_le: Option<NaiveDate>,
}

impl ApiClient {
    /// `GET /moi/bourses/echeances` : les versements des dossiers de vos enfants (ou les vôtres, si majeur).
    pub async fn bourses_mes_echeances(&self) -> Result<Vec<EcheanceBourseFamille>, ApiError> {
        self.appel(Methode::Get, "/moi/bourses/echeances", None)
            .await
    }
}

/// Un fonds (social ou cantines) avec son plafond annuel et ce qui en reste.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FondsBourse {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub nature: String,
    pub nature_libelle: String,
    pub libelle: String,
    pub plafond_annuel_centimes: i64,
    pub accorde_centimes: i64,
    pub reste_centimes: i64,
    pub en_attente_centimes: i64,
}

/// Délibération du conseil d'administration rattachée à un fonds (exigée pour accorder sur le fonds des cantines).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DeliberationFonds {
    pub id: Uuid,
    pub fonds_id: Uuid,
    pub numero: String,
    pub seance_le: NaiveDate,
    pub plafond_vote_centimes: i64,
}

/// Membre de la commission d'un fonds (compte existant de l'établissement).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MembreCommission {
    pub id: Uuid,
    pub fonds_id: Uuid,
    pub user_id: Uuid,
    pub libelle: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

/// Compte proposé à la désignation d'un membre (nom ou courriel, rôle).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CompteCandidat {
    pub user_id: Uuid,
    pub libelle: String,
    pub role: String,
}

/// Fonds dont je suis membre de la commission.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FondsCommission {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub nature: String,
    pub nature_libelle: String,
    pub libelle: String,
}

/// Une lecture de la commission par un membre (journal, jamais le contenu lu).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConsultationCommission {
    pub user_id: Uuid,
    pub libelle: String,
    pub nb_lignes: i32,
    pub cree_le: DateTime<Utc>,
}

/// Une demande au fonds telle que la gestion la lit (identité comprise).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeFonds {
    pub id: Uuid,
    pub fonds_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub reference: String,
    pub statut: String,
    pub cible: String,
    pub cible_libelle: String,
    pub montant_demande_centimes: i64,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_code: Option<String>,
    pub motif_libelle: Option<String>,
    pub version: i32,
}

/// Une demande au fonds telle que la commission la lit : référence opaque, jamais l'élève.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeFondsCommission {
    pub id: Uuid,
    pub reference: String,
    pub statut: String,
    pub cible: String,
    pub cible_libelle: String,
    pub montant_demande_centimes: i64,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_code: Option<String>,
    pub motif_libelle: Option<String>,
    pub version: i32,
}

impl ApiClient {
    /// `GET /bourses/fonds` (`bourses.gerer`).
    pub async fn bourses_fonds(&self) -> Result<Vec<FondsBourse>, ApiError> {
        self.appel(Methode::Get, "/bourses/fonds", None).await
    }

    /// `POST /bourses/fonds` : un fonds par année et par nature (`social` ou `cantine`), plafond en centimes.
    pub async fn bourses_creer_fonds(
        &self,
        annee_scolaire: &str,
        nature: &str,
        libelle: &str,
        plafond_centimes: i64,
    ) -> Result<FondsBourse, ApiError> {
        let corps = serde_json::json!({
            "annee_scolaire": annee_scolaire, "nature": nature, "libelle": libelle,
            "plafond_annuel_centimes": plafond_centimes,
        });
        self.appel(Methode::Post, "/bourses/fonds", Some(corps))
            .await
    }

    /// `GET /bourses/fonds/{id}/deliberations` : de la plus récente à la plus ancienne.
    pub async fn bourses_fonds_deliberations(
        &self,
        fonds: Uuid,
    ) -> Result<Vec<DeliberationFonds>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/fonds/{fonds}/deliberations"),
            None,
        )
        .await
    }

    /// `POST /bourses/fonds/{id}/deliberations` : numéro, date de séance et plafond voté (centimes) ; ajout seul.
    pub async fn bourses_enregistrer_deliberation(
        &self,
        fonds: Uuid,
        numero: &str,
        seance_le: NaiveDate,
        plafond_vote_centimes: i64,
    ) -> Result<DeliberationFonds, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/{fonds}/deliberations"),
            Some(serde_json::json!({
                "numero": numero, "seance_le": seance_le, "plafond_vote_centimes": plafond_vote_centimes,
            })),
        )
        .await
    }

    /// `GET /bourses/fonds/{id}/membres`.
    pub async fn bourses_fonds_membres(
        &self,
        fonds: Uuid,
    ) -> Result<Vec<MembreCommission>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/fonds/{fonds}/membres"),
            None,
        )
        .await
    }

    /// `POST /bourses/fonds/{id}/membres` : un compte existant de l'établissement (aucun compte créé).
    pub async fn bourses_ajouter_membre(
        &self,
        fonds: Uuid,
        user_id: Uuid,
    ) -> Result<MembreCommission, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/{fonds}/membres"),
            Some(serde_json::json!({ "user_id": user_id })),
        )
        .await
    }

    /// `POST /bourses/fonds/membres/{id}/retrait` : définitif.
    pub async fn bourses_retirer_membre(&self, membre: Uuid) -> Result<MembreCommission, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/membres/{membre}/retrait"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /bourses/fonds/comptes?q=` : deux lettres au moins, vingt comptes au plus.
    pub async fn bourses_chercher_comptes(&self, q: &str) -> Result<Vec<CompteCandidat>, ApiError> {
        let q = crate::encoder_requete(q);
        self.appel(Methode::Get, &format!("/bourses/fonds/comptes?q={q}"), None)
            .await
    }

    /// `GET /moi/commission/fonds` : les fonds dont je suis membre de la commission.
    pub async fn bourses_mes_fonds_commission(&self) -> Result<Vec<FondsCommission>, ApiError> {
        self.appel(Methode::Get, "/moi/commission/fonds", None)
            .await
    }

    /// `GET /moi/commission/fonds/{id}/demandes?statut=` : lecture pseudonymisée, journalisée côté serveur.
    pub async fn bourses_commission_membre(
        &self,
        fonds: Uuid,
        statut: &str,
    ) -> Result<Vec<DemandeFondsCommission>, ApiError> {
        let mut chemin = format!("/moi/commission/fonds/{fonds}/demandes");
        if !statut.is_empty() {
            chemin.push_str(&format!("?statut={}", crate::encoder_requete(statut)));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /bourses/fonds/{id}/consultations` : journal des lectures de la commission.
    pub async fn bourses_consultations_commission(
        &self,
        fonds: Uuid,
    ) -> Result<Vec<ConsultationCommission>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/fonds/{fonds}/consultations"),
            None,
        )
        .await
    }

    /// `POST /bourses/fonds/{id}/plafond` : jamais sous le total déjà accordé.
    pub async fn bourses_plafond_fonds(
        &self,
        id: Uuid,
        plafond_centimes: i64,
    ) -> Result<FondsBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/{id}/plafond"),
            Some(serde_json::json!({ "plafond_annuel_centimes": plafond_centimes })),
        )
        .await
    }

    /// `GET /bourses/fonds/{id}/demandes?statut=` : lecture de la gestion.
    pub async fn bourses_fonds_demandes(
        &self,
        fonds: Uuid,
        statut: &str,
    ) -> Result<Vec<DemandeFonds>, ApiError> {
        let mut chemin = format!("/bourses/fonds/{fonds}/demandes");
        if !statut.is_empty() {
            chemin.push_str(&format!("?statut={statut}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /bourses/fonds/{id}/commission?statut=` : lecture pseudonymisée.
    pub async fn bourses_fonds_commission(
        &self,
        fonds: Uuid,
        statut: &str,
    ) -> Result<Vec<DemandeFondsCommission>, ApiError> {
        let mut chemin = format!("/bourses/fonds/{fonds}/commission");
        if !statut.is_empty() {
            chemin.push_str(&format!("?statut={statut}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// Jours et lieux de stage de l'élève d'une demande (aide aux frais).
    pub async fn bourses_demande_stages(&self, id: Uuid) -> Result<Vec<StageAideDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/fonds/demandes/{id}/stages"),
            None,
        )
        .await
    }

    /// `POST /bourses/fonds/demandes` : dépose la demande d'un élève.
    pub async fn bourses_deposer_demande_fonds(
        &self,
        fonds: Uuid,
        eleve: Uuid,
        cible: &str,
        montant_centimes: i64,
    ) -> Result<DemandeFonds, ApiError> {
        let corps = serde_json::json!({
            "fonds_id": fonds, "eleve_id": eleve, "cible": cible, "montant_demande_centimes": montant_centimes,
        });
        self.appel(Methode::Post, "/bourses/fonds/demandes", Some(corps))
            .await
    }

    /// `POST /bourses/fonds/demandes/{id}/commission` (version lue obligatoire).
    pub async fn bourses_demande_en_commission(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<DemandeFonds, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/demandes/{id}/commission"),
            Some(serde_json::json!({ "version": version })),
        )
        .await
    }

    /// `POST /bourses/fonds/demandes/{id}/accord` : montant accordé en centimes, au plus le montant demandé.
    pub async fn bourses_accorder_demande_fonds(
        &self,
        id: Uuid,
        version: i32,
        montant_centimes: i64,
    ) -> Result<DemandeFonds, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/demandes/{id}/accord"),
            Some(serde_json::json!({ "version": version, "montant_accorde_centimes": montant_centimes })),
        )
        .await
    }

    /// `POST /bourses/fonds/demandes/{id}/refus` ou `/annulation` : motif codé obligatoire.
    pub async fn bourses_motiver_demande_fonds(
        &self,
        id: Uuid,
        annuler: bool,
        version: i32,
        motif_code: &str,
    ) -> Result<DemandeFonds, ApiError> {
        let geste = if annuler { "annulation" } else { "refus" };
        self.appel(
            Methode::Post,
            &format!("/bourses/fonds/demandes/{id}/{geste}"),
            Some(serde_json::json!({ "version": version, "motif_code": motif_code })),
        )
        .await
    }
}

/// Demande au fonds social ou au fonds des cantines, telle que la famille la lit.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeFondsFamille {
    pub eleve_prenom: String,
    pub reference: String,
    pub nature_libelle: String,
    pub cible_libelle: String,
    /// `en_cours`, `accordee`, `refusee` ou `annulee`.
    pub etat: String,
    /// Absents pour un titulaire de l'autorité parentale qui ne paie pas (réglage de l'établissement).
    pub montant_demande_centimes: Option<i64>,
    pub montant_accorde_centimes: Option<i64>,
    pub motif_libelle: Option<String>,
    pub annee_scolaire: String,
}

impl ApiClient {
    /// `GET /moi/aides/fonds`.
    pub async fn bourses_mes_demandes_fonds(&self) -> Result<Vec<DemandeFondsFamille>, ApiError> {
        self.appel(Methode::Get, "/moi/aides/fonds", None).await
    }
}

/// Une ligne du barème d'une campagne (lot B2b).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneBaremeBourse {
    pub cycle: String,
    pub echelon: i16,
    pub montant_annuel_centimes: i64,
    pub plafond_ressources_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
struct BaremeBourse {
    lignes: Vec<LigneBaremeBourse>,
}

/// Dossier en cours auquel manque une pièce requise ; jamais le contenu d'une pièce.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierIncomplet {
    pub dossier_id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub pieces_manquantes_libelles: Vec<String>,
    pub relances: i64,
    pub derniere_relance: Option<DateTime<Utc>>,
    pub relance_recente: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanRelances {
    pub relances: i32,
    pub deja_relances_cette_semaine: i32,
    pub sans_destinataire: i32,
}

impl ApiClient {
    /// `GET /bourses/campagnes/{id}/bareme` (`bourses.gerer`).
    pub async fn bourses_bareme(&self, campagne: Uuid) -> Result<Vec<LigneBaremeBourse>, ApiError> {
        let b: BaremeBourse = self
            .appel(
                Methode::Get,
                &format!("/bourses/campagnes/{campagne}/bareme"),
                None,
            )
            .await?;
        Ok(b.lignes)
    }

    /// `POST /bourses/campagnes/{id}/bareme` : pose ou met à jour une ligne (montants en centimes).
    pub async fn bourses_poser_bareme(
        &self,
        campagne: Uuid,
        cycle: &str,
        echelon: i16,
        montant_centimes: i64,
        plafond_centimes: Option<i64>,
    ) -> Result<Vec<LigneBaremeBourse>, ApiError> {
        let corps = serde_json::json!({ "lignes": [{
            "cycle": cycle, "echelon": echelon,
            "montant_annuel_centimes": montant_centimes, "plafond_ressources_centimes": plafond_centimes,
        }] });
        let b: BaremeBourse = self
            .appel(
                Methode::Post,
                &format!("/bourses/campagnes/{campagne}/bareme"),
                Some(corps),
            )
            .await?;
        Ok(b.lignes)
    }

    /// `GET /bourses/campagnes/{id}/incomplets`.
    pub async fn bourses_incomplets(
        &self,
        campagne: Uuid,
    ) -> Result<Vec<DossierIncomplet>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/campagnes/{campagne}/incomplets"),
            None,
        )
        .await
    }

    /// `POST /bourses/campagnes/{id}/relances` : relance tous les dossiers incomplets (une fois par semaine et par dossier).
    pub async fn bourses_relancer(&self, campagne: Uuid) -> Result<BilanRelances, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/campagnes/{campagne}/relances"),
            Some(serde_json::json!({})),
        )
        .await
    }
}

/// Fichier d'une pièce jointe (`GET /bourses/pieces/{id}/fichier`), sous le préfixe du relais.
pub fn lien_piece_bourse(piece: Uuid) -> String {
    format!("{}/bourses/pieces/{piece}/fichier", crate::PREFIXE_RELAIS)
}

/// Pièce justificative jointe à un dossier : un lien vers un document du dossier de l'élève.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct PieceBourse {
    pub id: Uuid,
    pub document_id: Uuid,
    pub nature: String,
    pub nature_libelle: String,
    pub retiree: bool,
}

impl ApiClient {
    /// `GET /bourses/dossiers/{id}/pieces`.
    pub async fn bourses_pieces(&self, dossier: Uuid) -> Result<Vec<PieceBourse>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/bourses/dossiers/{dossier}/pieces"),
            None,
        )
        .await
    }

    /// `POST /bourses/dossiers/{id}/pieces/depot` : dépose un scan chez l'élève et le joint au dossier.
    pub async fn bourses_deposer_piece(
        &self,
        dossier: Uuid,
        nature: &str,
        mime: Option<&str>,
        contenu_base64: String,
    ) -> Result<PieceBourse, ApiError> {
        let corps = serde_json::json!({ "nature": nature, "mime_type": mime, "contenu_base64": contenu_base64 });
        self.appel(
            Methode::Post,
            &format!("/bourses/dossiers/{dossier}/pieces/depot"),
            Some(corps),
        )
        .await
    }

    /// `POST /bourses/pieces/{id}/retrait`.
    pub async fn bourses_retirer_piece(&self, piece: Uuid) -> Result<PieceBourse, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/bourses/pieces/{piece}/retrait"),
            None,
        )
        .await
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct StageAideDto {
    pub du: chrono::NaiveDate,
    pub au: chrono::NaiveDate,
    pub commune: Option<String>,
    pub code_postal: Option<String>,
    pub jours: i64,
}
