//! Réglages du contenu des bulletins, par type de classe, et présentation figée dans chaque bulletin généré.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Types de classe : un réglage pour chacun.
pub const TYPES_CLASSE: [&str; 4] = ["college", "lycee_gt", "lycee_pro", "post_bac"];

pub fn libelle_type_classe(t: &str) -> &'static str {
    match t {
        "college" => "Collège",
        "lycee_gt" => "Lycée général et technologique",
        "lycee_pro" => "Lycée professionnel",
        "post_bac" => "Post-bac",
        _ => "Classe",
    }
}

fn coche() -> bool {
    true
}

/// Ce qui apparaît sur le bulletin d'un type de classe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageBulletinDto {
    pub type_classe: String,
    /// Aucune note imprimée : matières et appréciations seulement.
    pub sans_note: bool,
    pub regrouper_par_pole: bool,
    pub nom_professeur: bool,
    pub professeur_principal: bool,
    pub coefficients: bool,
    pub moyenne_classe: bool,
    pub min_max: bool,
    pub moyenne_generale: bool,
    /// Moyenne de l'année, par matière et générale, sur le bulletin de la dernière période.
    #[serde(default = "coche")]
    pub moyenne_annuelle: bool,
    pub rang: bool,
    pub evolution: bool,
    pub absences: bool,
    pub retards: bool,
    pub appreciation_generale: bool,
    pub mentions: bool,
    pub mises_en_garde: bool,
    /// Éléments travaillés par matière, et bilan de fin de cycle quand il est validé.
    pub competences: bool,
    pub projets: bool,
    /// Activités périscolaires de la période, avec les projets.
    #[serde(default)]
    pub activites: bool,
    pub stages: bool,
    pub attestations: bool,
    /// PAP et PPS, sur l'exemplaire de la famille seulement. Peut révéler une donnée de santé : décoché par défaut.
    pub accompagnements: bool,
    /// « jamais », « derniere » (dernière période de l'année), « toutes ».
    pub avis_orientation: String,
    /// Nom et qualité imprimés en bas (« Mme Martin, cheffe d'établissement ») ; vide : rien.
    pub signataire: String,
    pub phrase_pied: String,
}

impl ReglageBulletinDto {
    /// Valeurs qui s'appliquent tant que l'établissement n'a rien réglé.
    pub fn defaut(type_classe: &str) -> ReglageBulletinDto {
        let college = type_classe == "college";
        ReglageBulletinDto {
            type_classe: type_classe.to_string(),
            sans_note: false,
            regrouper_par_pole: true,
            nom_professeur: true,
            professeur_principal: true,
            coefficients: !college,
            moyenne_classe: true,
            min_max: false,
            moyenne_generale: true,
            moyenne_annuelle: true,
            rang: false,
            evolution: true,
            absences: true,
            retards: true,
            appreciation_generale: true,
            mentions: true,
            mises_en_garde: false,
            competences: true,
            projets: true,
            activites: false,
            stages: true,
            attestations: true,
            accompagnements: false,
            avis_orientation: "derniere".to_string(),
            signataire: String::new(),
            phrase_pied: String::new(),
        }
    }
}

/// Une matière dans le bulletin d'un type de classe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatiereBulletinDto {
    pub matiere_id: Uuid,
    pub libelle: String,
    /// Pôle de la matière (référentiel), utilisé si le regroupement est coché.
    #[serde(default)]
    pub pole: Option<String>,
    /// « moyenne » (avec sa moyenne), « sans_moyenne », « masquee ».
    pub affichage: String,
    #[serde(default)]
    pub ordre: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseBulletinDto {
    pub classe_id: Uuid,
    pub code: String,
    pub type_classe: String,
    /// `true` : choisi à la main (sinon déduit du niveau).
    pub choisi: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcranReglagesBulletinDto {
    pub reglage: ReglageBulletinDto,
    pub matieres: Vec<MatiereBulletinDto>,
    pub classes: Vec<ClasseBulletinDto>,
    /// Points à vérifier (matière masquée qui compte dans la moyenne générale…).
    pub alertes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnregistrerReglagesBulletinBody {
    pub reglage: ReglageBulletinDto,
    pub matieres: Vec<MatiereBulletinDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeClasseBulletinBody {
    pub classe_id: Uuid,
    /// `None` : revenir au type déduit du niveau.
    pub type_classe: Option<String>,
}

/// Ce que le bulletin montre, figé avec lui : les applications ne montrent rien de plus que le PDF.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresentationBulletinDto {
    pub type_classe: String,
    pub sans_note: bool,
    pub coefficients: bool,
    pub moyenne_classe: bool,
    pub min_max: bool,
    pub moyenne_generale: bool,
    pub evolution: bool,
    pub absences: bool,
    pub retards: bool,
    pub appreciation_generale: bool,
    pub rang: Option<u32>,
    pub effectif_classe: Option<u32>,
    pub evolution_generale: Option<f64>,
    /// Moyenne générale de l'année (bulletin de la dernière période).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moyenne_annuelle: Option<f64>,
    pub professeur_principal: Option<String>,
    pub signataire: Option<String>,
    pub phrase_pied: Option<String>,
}
