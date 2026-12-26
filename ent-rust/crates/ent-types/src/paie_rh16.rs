//! Types JSON du lot RH16 du socle 49 (paie) : les bulletins du salarié, en lecture (« mes bulletins »).
//!
//! Montants en centimes (entiers). Jamais d'identifiant d'un autre salarié, jamais les entrées du calcul ni les versions de
//! référentiel : le salarié lit son bulletin, pas la mécanique. Seuls les bulletins d'un calcul **validé** sortent.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une ligne de la liste « mes bulletins », la plus récente d'abord.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonBulletinResumeDto {
    pub id: Uuid,
    /// `AAAAMM-matricule`.
    pub numero: String,
    pub annee: i32,
    pub mois: i32,
    pub brut_centimes: i64,
    pub net_a_payer_centimes: i64,
}

/// Une ligne du bulletin.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MaLigneBulletinDto {
    pub rubrique: String,
    /// `gain`, `cotisation`, `reduction`, `non_soumis` ou `retenue`.
    pub nature: String,
    pub base_centimes: i64,
    /// Taux salarial en millionièmes (absent pour un gain).
    pub taux_sal_pm: Option<i64>,
    pub montant_sal_centimes: i64,
}

/// Le détail d'un bulletin du salarié.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct MonBulletinDto {
    pub resume: MonBulletinResumeDto,
    pub total_cotisations_sal_centimes: i64,
    pub net_social_centimes: i64,
    pub net_imposable_centimes: i64,
    pub pas_centimes: i64,
    /// Taux de prélèvement à la source en millionièmes.
    pub pas_taux_pm: i64,
    pub net_avant_pas_centimes: i64,
    pub lignes: Vec<MaLigneBulletinDto>,
}

/// Un bulletin d'un salarié vu par la direction, **sans aucun montant** : de quoi choisir le mois, rien de plus (RHP-193).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BulletinReferenceDto {
    pub id: Uuid,
    /// `AAAAMM-matricule`.
    pub numero: String,
    pub annee: i32,
    pub mois: i32,
}

/// Corps de `POST /paie/bulletins/{id}/consultation` : le motif est obligatoire (10 à 500 caractères).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsulterBulletinBody {
    pub motif: String,
}

/// Le bulletin tel que la **direction** le consulte (R-RH58) : ni taux ni montant du prélèvement à la source, ni ligne d'impôt, ni
/// net avant impôt ni net à payer (leur différence redonnerait l'impôt). Seuls le salarié et la gestionnaire de paie les voient.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BulletinConsulteDto {
    pub resume: BulletinReferenceDto,
    pub brut_centimes: i64,
    pub total_cotisations_sal_centimes: i64,
    pub net_social_centimes: i64,
    pub lignes: Vec<MaLigneBulletinDto>,
}

/// Une consultation de **mon** bulletin par la direction, vue par le salarié (transparence, R-RH35).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsultationDirectionDto {
    pub bulletin_id: Uuid,
    pub numero: String,
    pub consulte_le: chrono::DateTime<chrono::Utc>,
    /// Prénom et nom du compte qui a consulté (ou « Compte de direction » sans fiche).
    pub consulte_par: String,
    pub motif: String,
}

/// Résultat du dépôt des bulletins d'un calcul validé dans le coffre « Mes documents » des salariés (RH16b).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DepotBulletinsDto {
    /// Bulletins déposés par cet appel.
    pub deposes: i32,
    /// Bulletins déjà déposés avant (l'appel est rejouable sans doublon).
    pub deja_deposes: i32,
}

/// Réponse de `POST /paie/calculs/{id}/validation` : le calcul validé, et le dépôt des bulletins au coffre des salariés.
/// La validation est acquise même si le dépôt échoue : `depot_erreur` le dit, et `POST /paie/calculs/{id}/deposer-bulletins`
/// rejoue le dépôt sans rien dupliquer.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ValidationCalculDto {
    pub calcul: crate::paie_rh::CalculPaieDto,
    pub depot: Option<DepotBulletinsDto>,
    pub depot_erreur: Option<String>,
}

/// Mon choix sur le bulletin électronique (L3243-2 : remis sous forme électronique sauf opposition).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct OppositionBulletinDto {
    pub opposition: bool,
    pub depuis: Option<chrono::DateTime<chrono::Utc>>,
}

/// Corps de `PUT /rh/moi/bulletins/opposition`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DefinirOppositionBody {
    pub opposition: bool,
}

/// Corps de `PUT /paie/employeurs/{id}/mentions` : ce que le bulletin doit porter sur l'employeur (R3243-1).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MentionsEmployeurBody {
    pub adresse: String,
    /// `85.31Z`.
    pub code_ape: String,
}

/// Un employeur de paie proposé pour lancer un calcul.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmployeurPaieDto {
    pub id: Uuid,
    pub raison_sociale: String,
}

/// Une ligne de la liste des calculs de paie (RH12b), le mois le plus récent d'abord. Aucun bulletin nominatif.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalculPaieResumeDto {
    pub id: Uuid,
    pub employeur_id: Uuid,
    pub employeur: String,
    pub annee: i32,
    pub mois: i32,
    /// `calcule`, `valide` ou `annule`.
    pub etat: String,
    pub nb_bulletins: i32,
    pub brut_total_centimes: i64,
    pub net_a_payer_total_centimes: i64,
    /// Vrai si c'est le compte appelant qui a lancé le calcul : il ne peut pas le valider (séparation des rôles).
    pub lance_par_moi: bool,
}

/// `GET /paie/calculs` : les employeurs et les calculs de l'établissement.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct CalculsPaieDto {
    pub employeurs: Vec<EmployeurPaieDto>,
    pub calculs: Vec<CalculPaieResumeDto>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture(nom: &str) -> serde_json::Value {
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/paie_bulletins/{nom}.json"));
        serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")))
            .unwrap()
    }

    fn resume(id: &str, mois: i32, net: i64) -> MonBulletinResumeDto {
        MonBulletinResumeDto {
            id: id.parse().unwrap(),
            numero: format!("2026{mois:02}-M0001"),
            annee: 2026,
            mois,
            brut_centimes: 200_000,
            net_a_payer_centimes: net,
        }
    }

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let liste = vec![
            resume("11111111-1111-4111-8111-111111111111", 12, 152_000),
            resume("22222222-2222-4222-8222-222222222222", 11, 150_000),
        ];
        assert_eq!(serde_json::to_value(&liste).unwrap(), fixture("liste"));
        let detail = MonBulletinDto {
            resume: liste[0].clone(),
            total_cotisations_sal_centimes: 40_000,
            net_social_centimes: 160_000,
            net_imposable_centimes: 165_000,
            pas_centimes: 8_000,
            pas_taux_pm: 50_000,
            net_avant_pas_centimes: 160_000,
            lignes: vec![
                MaLigneBulletinDto {
                    rubrique: "salaire_base".into(),
                    nature: "gain".into(),
                    base_centimes: 200_000,
                    taux_sal_pm: None,
                    montant_sal_centimes: 200_000,
                },
                MaLigneBulletinDto {
                    rubrique: "vieillesse_plafonnee".into(),
                    nature: "cotisation".into(),
                    base_centimes: 200_000,
                    taux_sal_pm: Some(69_000),
                    montant_sal_centimes: -13_800,
                },
            ],
        };
        assert_eq!(serde_json::to_value(&detail).unwrap(), fixture("detail"));
    }

    /// Rien d'interne ne sort vers le salarié (entrées, empreinte, coût employeur, identifiants d'autrui).
    #[test]
    fn rien_d_interne() {
        let t = serde_json::to_string(&fixture("detail")).unwrap();
        for m in [
            "empreinte",
            "salarie_id",
            "contrat_id",
            "calcul_id",
            "cout_employeur",
            "taux_pat",
        ] {
            assert!(!t.contains(m), "{m}");
        }
    }
}
