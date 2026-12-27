//! Inclusion (socle 35, IN7 et IN8) : PPRE, tutorat, dispositifs collectifs (ULIS, UPE2A, SEGPA).
//! Routes `/inclusion/…` d'`ent-api` ; le serveur juge les droits et les listes de valeurs.

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, Deserialize)]
pub struct ObjectifPpre {
    pub id: Uuid,
    pub competence: Option<String>,
    pub texte: String,
    pub action: Option<String>,
    pub echeance: NaiveDate,
    pub bilan: Option<String>,
    pub retire: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Ppre {
    pub dossier_id: Uuid,
    pub clos: bool,
    pub echeance: Option<NaiveDate>,
    pub objectifs: Vec<ObjectifPpre>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Tutorat {
    pub id: Uuid,
    pub nature: String,
    pub objectif: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub rencontres: i64,
    pub derniere_rencontre: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Rencontre {
    pub le: NaiveDate,
    pub note: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MonTutore {
    pub tutorat_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub objectif: String,
    pub du: NaiveDate,
    pub derniere_rencontre: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MonTutorat {
    pub objectif: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub rencontres: Vec<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Dispositif {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub ferme_le: Option<NaiveDate>,
    pub eleves_en_cours: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InclusionMatiere {
    pub id: Uuid,
    pub matiere: String,
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MembreDispositif {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub inclusions: Vec<InclusionMatiere>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct InclusionPlanifiee {
    pub professeurs_prevenus: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BilanPeriode {
    pub periode: String,
    pub texte: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Positionnement {
    pub le: NaiveDate,
    pub langue_scolarisation: String,
    pub competence: String,
    pub niveau: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct EcheanceUpe2a {
    pub nom: String,
    pub prenom: String,
    pub echeance: NaiveDate,
    pub jours_restants: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MonDispositif {
    pub nature: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub matieres: Vec<String>,
}

impl ApiClient {
    async fn poster_inclusion(&self, chemin: &str, corps: Option<Value>) -> Result<(), ApiError> {
        let _: Value = self.appel(Methode::Post, chemin, corps).await?;
        Ok(())
    }

    pub async fn inclusion_ppre_ouvrir(
        &self,
        eleve: Uuid,
        echeance: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.poster_inclusion(
            "/inclusion/ppre",
            Some(json!({ "eleve_id": eleve, "echeance": echeance })),
        )
        .await
    }

    pub async fn inclusion_ppre(&self, dossier: Uuid) -> Result<Ppre, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/ppre/{dossier}/objectifs"),
            None,
        )
        .await
    }

    pub async fn inclusion_ppre_ajouter(
        &self,
        dossier: Uuid,
        competence: Option<&str>,
        texte: &str,
        action: Option<&str>,
        echeance: NaiveDate,
    ) -> Result<(), ApiError> {
        self.poster_inclusion(
            &format!("/inclusion/ppre/{dossier}/objectifs"),
            Some(json!({ "competence": competence, "texte": texte, "action": action, "echeance": echeance })),
        )
        .await
    }

    pub async fn inclusion_ppre_retirer(&self, objectif: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/inclusion/ppre/objectifs/{objectif}"),
            None,
        )
        .await
    }

    /// `bilan` : `atteint`, `en_progres` ou `non_atteint`.
    pub async fn inclusion_ppre_bilan(&self, objectif: Uuid, bilan: &str) -> Result<(), ApiError> {
        self.poster_inclusion(
            &format!("/inclusion/ppre/objectifs/{objectif}/bilan"),
            Some(json!({ "bilan": bilan })),
        )
        .await
    }

    pub async fn inclusion_mon_ppre(&self, eleve: Uuid) -> Result<Vec<Ppre>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/mon-ppre?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_tutorats(&self, eleve: Uuid) -> Result<Vec<Tutorat>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/tutorats?eleve={eleve}"),
            None,
        )
        .await
    }

    /// Un adulte (`agent`) ou un élève pair (`pair`, avec l'accord des deux familles).
    pub async fn inclusion_tutorat_designer(
        &self,
        eleve: Uuid,
        agent: Option<Uuid>,
        pair: Option<Uuid>,
        accords: (bool, bool),
        objectif: &str,
    ) -> Result<(), ApiError> {
        self.poster_inclusion(
            "/inclusion/tutorats",
            Some(json!({ "eleve_id": eleve, "agent_id": agent, "eleve_pair_id": pair,
                "accord_famille_eleve": accords.0, "accord_famille_pair": accords.1, "objectif": objectif })),
        )
        .await
    }

    pub async fn inclusion_rencontres(&self, tutorat: Uuid) -> Result<Vec<Rencontre>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/tutorats/{tutorat}/rencontres"),
            None,
        )
        .await
    }

    pub async fn inclusion_rencontre_noter(
        &self,
        tutorat: Uuid,
        le: NaiveDate,
        note: Option<&str>,
    ) -> Result<(), ApiError> {
        self.poster_inclusion(
            &format!("/inclusion/tutorats/{tutorat}/rencontres"),
            Some(json!({ "le": le, "note": note })),
        )
        .await
    }

    pub async fn inclusion_tutorat_clore(&self, tutorat: Uuid) -> Result<(), ApiError> {
        self.poster_inclusion(&format!("/inclusion/tutorats/{tutorat}/cloture"), None)
            .await
    }

    pub async fn inclusion_mes_tutores(&self) -> Result<Vec<MonTutore>, ApiError> {
        self.appel(Methode::Get, "/inclusion/mes-tutores", None)
            .await
    }

    pub async fn inclusion_mon_tutorat(&self, eleve: Uuid) -> Result<Vec<MonTutorat>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/mon-tutorat?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_dispositifs(&self) -> Result<Vec<Dispositif>, ApiError> {
        self.appel(Methode::Get, "/inclusion/collectifs", None)
            .await
    }

    pub async fn inclusion_dispositif_creer(
        &self,
        nature: &str,
        libelle: &str,
        coordonnateur: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.poster_inclusion(
            "/inclusion/collectifs",
            Some(json!({ "nature": nature, "libelle": libelle, "coordonnateur_agent_id": coordonnateur })),
        )
        .await
    }

    pub async fn inclusion_dispositif_coordonnateur(
        &self,
        id: Uuid,
        agent: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/inclusion/collectifs/{id}/coordonnateur"),
            Some(json!({ "agent_id": agent })),
        )
        .await
    }

    pub async fn inclusion_dispositif_fermer(&self, id: Uuid) -> Result<(), ApiError> {
        self.poster_inclusion(&format!("/inclusion/collectifs/{id}/fermeture"), None)
            .await
    }

    pub async fn inclusion_membres(&self, id: Uuid) -> Result<Vec<MembreDispositif>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/collectifs/{id}/eleves"),
            None,
        )
        .await
    }

    pub async fn inclusion_membre_entrer(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.poster_inclusion(
            &format!("/inclusion/collectifs/{id}/eleves"),
            Some(json!({ "eleve_id": eleve })),
        )
        .await
    }

    pub async fn inclusion_membre_sortir(
        &self,
        membre: Uuid,
        bilan: Option<&str>,
    ) -> Result<(), ApiError> {
        self.poster_inclusion(
            &format!("/inclusion/collectif-eleves/{membre}/sortie"),
            Some(json!({ "bilan": bilan })),
        )
        .await
    }

    pub async fn inclusion_matiere_planifier(
        &self,
        membre: Uuid,
        matiere: &str,
        classe: Option<Uuid>,
    ) -> Result<InclusionPlanifiee, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/collectif-eleves/{membre}/inclusions"),
            Some(json!({ "matiere": matiere, "classe_accueil_id": classe })),
        )
        .await
    }

    pub async fn inclusion_matiere_arreter(&self, inclusion: Uuid) -> Result<(), ApiError> {
        self.poster_inclusion(&format!("/inclusion/inclusions/{inclusion}/fin"), None)
            .await
    }

    pub async fn inclusion_bilans_periode(
        &self,
        membre: Uuid,
    ) -> Result<Vec<BilanPeriode>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/collectif-eleves/{membre}/bilans"),
            None,
        )
        .await
    }

    pub async fn inclusion_bilan_periode_ajouter(
        &self,
        membre: Uuid,
        periode: &str,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.poster_inclusion(
            &format!("/inclusion/collectif-eleves/{membre}/bilans"),
            Some(json!({ "periode": periode, "texte": texte })),
        )
        .await
    }

    pub async fn inclusion_positionnements(
        &self,
        membre: Uuid,
    ) -> Result<Vec<Positionnement>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/collectif-eleves/{membre}/positionnements"),
            None,
        )
        .await
    }

    /// `niveaux` : (compétence, niveau).
    pub async fn inclusion_positionner(
        &self,
        membre: Uuid,
        le: NaiveDate,
        langue: &str,
        niveaux: &[(String, String)],
    ) -> Result<(), ApiError> {
        let niveaux: Vec<Value> = niveaux
            .iter()
            .map(|(c, n)| json!({ "competence": c, "niveau": n }))
            .collect();
        self.poster_inclusion(
            &format!("/inclusion/collectif-eleves/{membre}/positionnements"),
            Some(json!({ "le": le, "langue_scolarisation": langue, "niveaux": niveaux })),
        )
        .await
    }

    pub async fn inclusion_echeances_upe2a(&self) -> Result<Vec<EcheanceUpe2a>, ApiError> {
        self.appel(Methode::Get, "/inclusion/upe2a/echeances", None)
            .await
    }

    pub async fn inclusion_mon_dispositif(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<MonDispositif>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/mon-collectif?eleve={eleve}"),
            None,
        )
        .await
    }
}
