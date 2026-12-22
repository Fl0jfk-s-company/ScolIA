//! Instances et vie démocratique (socle 46, lots DEM0 et DEM1) : routes `/instances*`, `/mandats*`, `/scrutins*` et
//! `/classes/{id}/delegues` d'`ent-api`. Le serveur décide des droits (`instances.lire`, `instances.gerer`, `mandats.saisir`,
//! `elections.organiser`, `elections.bureau`) et de toutes les règles (quorum, double saisie, calcul des sièges) ; ce client
//! ne fait que transporter. Les listes de composition ne portent jamais de coordonnées : nom et prénom seulement.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AnneeCouranteApi {
    pub annee_id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CollegeInstance {
    pub code: String,
    pub libelle: String,
    pub voix: String,
    pub ordre: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RegleInstance {
    pub quorum_mode: String,
    pub delai_convocation_jours: Option<i32>,
    pub procurations_max: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TypeInstance {
    pub code: String,
    pub regime: String,
    pub libelle: String,
    pub duree_mandat_mois: Option<i32>,
    pub source_ref: String,
    pub verifie: bool,
    pub colleges: Vec<CollegeInstance>,
    pub regle: Option<RegleInstance>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InstanceApi {
    pub id: Uuid,
    pub type_code: Option<String>,
    pub libelle: String,
    pub annee_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SiegeInstance {
    pub id: Uuid,
    pub college_code: Option<String>,
    pub rang: i32,
    pub qualite: String,
    pub voix: String,
    pub libelle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneComposition {
    pub siege: SiegeInstance,
    pub mandat_id: Option<Uuid>,
    pub personne_nom: Option<String>,
    pub fondement: Option<String>,
    pub du: Option<NaiveDate>,
    pub au_prevu: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EtatCollege {
    pub college_code: Option<String>,
    pub sieges: u32,
    pub pourvus: u32,
    pub vacants: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CompositionApi {
    pub instance: InstanceApi,
    pub date: NaiveDate,
    pub lignes: Vec<LigneComposition>,
    pub par_college: Vec<EtatCollege>,
    pub en_exercice_deliberatif: u32,
    pub vacants: u32,
    pub complete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MandatApi {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub instance_libelle: String,
    pub college_code: Option<String>,
    pub qualite: String,
    pub voix: String,
    pub fondement: String,
    pub du: NaiveDate,
    pub au_prevu: Option<NaiveDate>,
    pub clos_le: Option<NaiveDate>,
    pub motif_cloture: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ScrutinApi {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub classe_id: Uuid,
    pub tour: i16,
    pub sieges_titulaires: i16,
    pub sieges_suppleants: i16,
    pub date_scrutin: NaiveDate,
    pub etat: String,
    pub explication: Option<String>,
}

/// Une ligne de la campagne des délégués : le scrutin d'une classe et son nombre de candidats.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneCampagne {
    #[serde(flatten)]
    pub scrutin: ScrutinApi,
    pub classe_libelle: String,
    pub candidats: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CandidatApi {
    pub id: Uuid,
    pub nom: String,
    pub retire: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SaisieApi {
    pub saisie_no: i16,
    pub inscrits: i32,
    pub votants: i32,
    pub blancs: i32,
    pub nuls: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatApi {
    pub nom: String,
    pub qualite: String,
    pub rang: i16,
    pub voix: i32,
    pub etape: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ScrutinDetailApi {
    pub scrutin: ScrutinApi,
    pub candidats: Vec<CandidatApi>,
    pub saisies: Vec<SaisieApi>,
    pub resultats: Vec<ResultatApi>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DelegueApi {
    pub mandat_id: Uuid,
    pub nom: String,
    pub qualite: String,
    pub rang: i32,
}

impl ApiClient {
    pub async fn instances_annee_courante(&self) -> Result<Option<AnneeCouranteApi>, ApiError> {
        self.appel(Methode::Get, "/instances/annee-courante", None)
            .await
    }

    pub async fn instances_types(&self) -> Result<Vec<TypeInstance>, ApiError> {
        self.appel(Methode::Get, "/instances/types", None).await
    }

    pub async fn instances_liste(&self, annee: Uuid) -> Result<Vec<InstanceApi>, ApiError> {
        self.appel(Methode::Get, &format!("/instances?annee={annee}"), None)
            .await
    }

    pub async fn instance_composition(
        &self,
        instance: Uuid,
        date: NaiveDate,
    ) -> Result<CompositionApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/instances/{instance}/composition?date={date}"),
            None,
        )
        .await
    }

    pub async fn instance_creer(
        &self,
        type_code: Option<&str>,
        libelle: Option<&str>,
        annee: Uuid,
        du: NaiveDate,
    ) -> Result<InstanceApi, ApiError> {
        let corps = serde_json::json!({ "type_code": type_code, "libelle": libelle, "annee_id": annee, "du": du });
        self.appel(Methode::Post, "/instances", Some(corps)).await
    }

    pub async fn instance_ajouter_siege(
        &self,
        instance: Uuid,
        college: Option<&str>,
        qualite: &str,
        titulaire: Option<Uuid>,
    ) -> Result<SiegeInstance, ApiError> {
        let corps = serde_json::json!({ "college_code": college, "qualite": qualite, "titulaire_siege_id": titulaire });
        self.appel(
            Methode::Post,
            &format!("/instances/{instance}/sieges"),
            Some(corps),
        )
        .await
    }

    pub async fn mandats_mes(&self) -> Result<Vec<MandatApi>, ApiError> {
        self.appel(Methode::Get, "/mandats/mes", None).await
    }

    pub async fn mandat_clore(
        &self,
        mandat: Uuid,
        clos_le: NaiveDate,
        motif: &str,
    ) -> Result<MandatApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/mandats/{mandat}/cloture"),
            Some(serde_json::json!({ "clos_le": clos_le, "motif": motif })),
        )
        .await
    }

    pub async fn campagne_delegues(&self, instance: Uuid) -> Result<Vec<LigneCampagne>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/scrutins?instance={instance}"),
            None,
        )
        .await
    }

    pub async fn scrutin_detail(&self, scrutin: Uuid) -> Result<ScrutinDetailApi, ApiError> {
        self.appel(Methode::Get, &format!("/scrutins/{scrutin}"), None)
            .await
    }

    pub async fn scrutin_ouvrir(
        &self,
        instance: Uuid,
        classe: Uuid,
        titulaires: i16,
        suppleants: i16,
        date_scrutin: NaiveDate,
    ) -> Result<ScrutinApi, ApiError> {
        let corps = serde_json::json!({ "instance_id": instance, "classe_id": classe, "sieges_titulaires": titulaires, "sieges_suppleants": suppleants, "date_scrutin": date_scrutin });
        self.appel(Methode::Post, "/scrutins", Some(corps)).await
    }

    pub async fn scrutin_deposer_candidat(
        &self,
        scrutin: Uuid,
        eleve: Uuid,
    ) -> Result<CandidatApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/scrutins/{scrutin}/candidats"),
            Some(serde_json::json!({ "eleve_id": eleve })),
        )
        .await
    }

    pub async fn scrutin_clore(&self, scrutin: Uuid) -> Result<ScrutinApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/scrutins/{scrutin}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// Une saisie du bureau (1 ou 2, par deux personnes différentes) ; `voix` : (candidat, voix).
    pub async fn scrutin_saisir(
        &self,
        scrutin: Uuid,
        no: i16,
        chiffres: [i32; 4],
        voix: &[(Uuid, i32)],
    ) -> Result<ScrutinApi, ApiError> {
        let v: Vec<_> = voix
            .iter()
            .map(|(c, n)| serde_json::json!({ "candidat_id": c, "voix": n }))
            .collect();
        let corps = serde_json::json!({ "inscrits": chiffres[0], "votants": chiffres[1], "blancs": chiffres[2], "nuls": chiffres[3], "voix": v });
        self.appel(
            Methode::Post,
            &format!("/scrutins/{scrutin}/saisies/{no}"),
            Some(corps),
        )
        .await
    }

    pub async fn scrutin_calculer(&self, scrutin: Uuid) -> Result<ScrutinApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/scrutins/{scrutin}/calcul"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn scrutin_tirer(&self, scrutin: Uuid, graine: &str) -> Result<ScrutinApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/scrutins/{scrutin}/tirage"),
            Some(serde_json::json!({ "graine": graine })),
        )
        .await
    }

    /// Organise le second tour (sièges restants, candidats non élus au premier).
    pub async fn scrutin_second_tour(
        &self,
        scrutin: Uuid,
        date: NaiveDate,
    ) -> Result<ScrutinApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/scrutins/{scrutin}/second-tour"),
            Some(serde_json::json!({ "date_scrutin": date })),
        )
        .await
    }

    pub async fn scrutin_proclamer(&self, scrutin: Uuid) -> Result<ScrutinApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/scrutins/{scrutin}/proclamation"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn classe_delegues(&self, classe: Uuid) -> Result<Vec<DelegueApi>, ApiError> {
        self.appel(Methode::Get, &format!("/classes/{classe}/delegues"), None)
            .await
    }
}

/// Libellé d'une qualité de siège.
pub fn libelle_qualite(q: &str) -> &'static str {
    match q {
        "titulaire" => "Titulaire",
        "suppleant" => "Suppléant",
        _ => "Qualité à préciser",
    }
}

/// Libellé du fondement d'un mandat.
pub fn libelle_fondement(f: &str) -> &'static str {
    match f {
        "election" => "Élu",
        "designation" => "Désigné",
        "de_droit" => "De droit",
        "tirage_au_sort" => "Tiré au sort",
        _ => "Fondement à préciser",
    }
}

/// Libellé de l'état d'un scrutin de délégués.
pub fn libelle_etat_scrutin(e: &str) -> &'static str {
    match e {
        "ouvert" => "Candidatures ouvertes",
        "clos" => "Clos, en attente des résultats",
        "saisi" => "Résultats saisis",
        "ecart" => "Écart entre les deux saisies",
        "tirage_requis" => "Tirage au sort requis",
        "calcule" => "Calculé, à proclamer",
        "second_tour" => "Second tour nécessaire",
        "proclame" => "Proclamé",
        _ => "État à préciser",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_connus_et_repli_sans_oracle() {
        assert_eq!(libelle_qualite("suppleant"), "Suppléant");
        assert_eq!(libelle_fondement("election"), "Élu");
        assert_eq!(libelle_etat_scrutin("proclame"), "Proclamé");
        assert_eq!(libelle_etat_scrutin("inconnu"), "État à préciser");
    }

    #[test]
    fn campagne_decode_le_scrutin_a_plat() {
        let j = r#"[{"id":"00000000-0000-4000-8000-000000000001","instance_id":"00000000-0000-4000-8000-000000000002","classe_id":"00000000-0000-4000-8000-000000000003","tour":1,"scrutin_precedent_id":null,"sieges_titulaires":2,"sieges_suppleants":1,"date_scrutin":"2026-10-02","etat":"ouvert","explication":null,"classe_libelle":"6A","candidats":5}]"#;
        let l: Vec<LigneCampagne> = serde_json::from_str(j).unwrap();
        assert_eq!(l[0].classe_libelle, "6A");
        assert_eq!(l[0].scrutin.tour, 1);
        assert_eq!(l[0].candidats, 5);
    }
}
