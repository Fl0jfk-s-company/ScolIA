//! Logique d'écran de la visio (pure, testée en natif). Le serveur reste l'autorité : droits, horaire, salle d'attente.

use chrono::NaiveDate;
use ent_types::communication::{CreneauVuDto, LignePlanningDto};
use ent_web_api::{ApiError, EntreeVisio, FaitCreneauVisio};
use serde::Deserialize;
use uuid::Uuid;

use crate::noyau::temps::a_paris;

/// Pendant l'attente, on redemande à entrer toutes les 7 secondes (comme les applis).
pub const RELANCE_ATTENTE_S: u32 = 7;

pub const ATTEND_LE_SERVEUR: &str = "L'image et le son attendent le serveur de visioconférence.";

pub fn page_salle(creneau: Uuid) -> String {
    format!("/web/visio/rdv/{creneau}")
}

/// Mes rendez-vous d'enseignant réservés du `jour` (heure de Paris), dans l'ordre.
pub fn du_jour(lignes: &[LignePlanningDto], jour: NaiveDate) -> Vec<LignePlanningDto> {
    let mut l: Vec<_> = lignes
        .iter()
        .filter(|c| c.statut == "reserve" && a_paris(c.debut).date() == jour)
        .cloned()
        .collect();
    l.sort_by_key(|c| c.debut);
    l
}

/// Le créneau réservé par moi, aujourd'hui ou plus tard.
pub fn mien_a_venir(c: &CreneauVuDto, jour: NaiveDate) -> bool {
    c.etat == "reserve_par_moi" && a_paris(c.debut).date() >= jour
}

pub fn avec_qui(c: &LignePlanningDto) -> String {
    let joindre = |a: &Option<String>, b: &Option<String>| {
        [a.as_deref(), b.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let eleve = joindre(&c.eleve_prenom, &c.eleve_nom);
    match (&c.responsable_nom, eleve.is_empty()) {
        (Some(r), false) => format!("{r}, au sujet de {eleve}"),
        (Some(r), true) => r.clone(),
        (None, false) => format!("Famille de {eleve}"),
        (None, true) => "Famille".to_string(),
    }
}

/// Adresse chiffrée obligatoire ; en clair seulement vers la machine elle-même (essais).
pub fn adresse_acceptable(url: &str) -> bool {
    if let Some(r) = url.strip_prefix("wss://") {
        return !r.is_empty();
    }
    url.strip_prefix("ws://").is_some_and(|r| {
        let hote = r.split(['/', ':']).next().unwrap_or("");
        hote == "localhost" || hote == "127.0.0.1"
    })
}

/// Ce que l'écran fait de la réponse à « rejoindre ».
pub enum Issue {
    Attente {
        hote_absent: bool,
    },
    Salle {
        hote: bool,
        url: String,
        jeton: String,
    },
    /// La salle s'affiche sans image ni son.
    SansServeur,
    Refus(String),
}

pub fn issue(reponse: Result<EntreeVisio, ApiError>) -> Issue {
    match reponse {
        Ok(e) if e.etat == "attente" => Issue::Attente { hote_absent: false },
        Ok(e) if e.etat == "admis" => match (e.url, e.jeton) {
            (Some(url), Some(jeton)) if adresse_acceptable(&url) && !jeton.is_empty() => {
                Issue::Salle {
                    hote: e.role.as_deref() == Some("hote"),
                    url,
                    jeton,
                }
            }
            _ => Issue::Refus(
                "Le serveur de visioconférence indique une adresse non sécurisée : connexion refusée."
                    .into(),
            ),
        },
        Ok(_) => Issue::Refus("Réponse inattendue du serveur.".into()),
        Err(ApiError::Serveur(503, _)) => Issue::SansServeur,
        Err(ApiError::Conflit(m)) if m.contains("pas encore arrivé") => {
            Issue::Attente { hote_absent: true }
        }
        Err(ApiError::Introuvable(_)) => Issue::Refus(
            "Ce rendez-vous n'est pas accessible : il n'existe plus, n'est pas réservé, ou n'est pas le vôtre."
                .into(),
        ),
        Err(e) => Issue::Refus(e.message_utilisateur()),
    }
}

/// La personne attendue : celle de la dernière réservation du fil.
pub fn personne_a_admettre(fil: &[FaitCreneauVisio]) -> Option<Uuid> {
    fil.iter()
        .rev()
        .find(|f| f.fait == "reserve")
        .and_then(|f| f.reserve_par_user_id)
}

/// État rendu par l'îlot média (`entVisio.lire()`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct EtatMedia {
    pub etat: String,
    pub micro: bool,
    pub camera: bool,
    pub audio_bloque: bool,
    pub erreur: String,
    pub participants: Vec<Present>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Present {
    pub nom: String,
    pub micro: bool,
    pub camera: bool,
    pub moi: bool,
}

impl EtatMedia {
    pub fn lire(json: &str) -> Self {
        serde_json::from_str(json).unwrap_or_default()
    }

    pub fn connecte(&self) -> bool {
        self.etat == "connecte"
    }

    /// Phrase d'état de la liaison.
    pub fn phrase(&self) -> &'static str {
        match self.etat.as_str() {
            "connecte" => "Connecté : l'image et le son passent par le serveur de l'établissement.",
            "connexion" => "Connexion au serveur de visioconférence…",
            "attente_serveur" => ATTEND_LE_SERVEUR,
            "perdu" => "La liaison est coupée. Vous pouvez la rétablir.",
            _ => "Image et son arrêtés.",
        }
    }
}

pub fn libelle_present(p: &Present) -> String {
    let nom = match (p.moi, p.nom.is_empty()) {
        (true, true) => "Vous".to_string(),
        (true, false) => format!("{} (vous)", p.nom),
        (false, true) => "Participant".to_string(),
        (false, false) => p.nom.clone(),
    };
    format!(
        "{nom} : micro {}, caméra {}",
        if p.micro { "ouvert" } else { "coupé" },
        if p.camera { "allumée" } else { "éteinte" }
    )
}

/// Message pour un code d'erreur de l'îlot (micro, caméra).
pub fn erreur_materiel(code: &str) -> Option<&'static str> {
    match code {
        "" => None,
        "refuse" => Some("L'accès au micro ou à la caméra est refusé. Autorisez-le dans les réglages du navigateur. Vous pouvez rejoindre sans."),
        "absent" => Some("Aucun micro ou aucune caméra n'a été trouvé. Vous pouvez rejoindre sans."),
        "occupe" => Some("Le micro ou la caméra est utilisé par une autre application."),
        "indisponible" => Some("Ce navigateur ne permet pas d'utiliser le micro et la caméra sur cette page."),
        _ => Some("Le micro ou la caméra n'a pas pu démarrer."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine;
    use chrono::{TimeZone, Utc};
    use sha2::{Digest, Sha384};

    fn ligne(jour: u32, heure: u32, statut: &str) -> LignePlanningDto {
        let debut = Utc.with_ymd_and_hms(2027, 3, jour, heure, 0, 0).unwrap();
        LignePlanningDto {
            creneau_id: Uuid::from_u128(u128::from(jour * 100 + heure)),
            rencontre_id: Uuid::nil(),
            enseignant_user_id: Uuid::nil(),
            enseignant_nom: None,
            debut,
            fin: debut + chrono::Duration::minutes(10),
            statut: statut.into(),
            eleve_prenom: Some("Léa".into()),
            eleve_nom: Some("Martin".into()),
            responsable_nom: Some("Claire Martin".into()),
        }
    }

    #[test]
    fn seuls_les_rendez_vous_reserves_du_jour() {
        let jour = NaiveDate::from_ymd_opt(2027, 3, 4).unwrap();
        let l = du_jour(
            &[
                ligne(4, 17, "reserve"),
                ligne(4, 16, "reserve"),
                ligne(4, 15, "libre"),
                ligne(5, 16, "reserve"),
                // 23 h 30 UTC le 3 = déjà le 4 à Paris.
                ligne(3, 23, "reserve"),
            ],
            jour,
        );
        let heures: Vec<_> = l.iter().map(|c| c.creneau_id.as_u128()).collect();
        assert_eq!(heures, vec![323, 416, 417]);
        assert_eq!(avec_qui(&l[0]), "Claire Martin, au sujet de Léa Martin");
    }

    #[test]
    fn seule_une_adresse_sure_est_acceptee() {
        for ok in ["wss://media.ex.fr", "ws://localhost:7880", "ws://127.0.0.1"] {
            assert!(adresse_acceptable(ok), "{ok}");
        }
        for non in [
            "ws://media.ex.fr",
            "ws://localhost.ex.fr",
            "https://x",
            "wss://",
        ] {
            assert!(!adresse_acceptable(non), "{non}");
        }
    }

    fn entree(etat: &str, url: Option<&str>, role: &str) -> Result<EntreeVisio, ApiError> {
        Ok(EntreeVisio {
            etat: etat.into(),
            url: url.map(Into::into),
            jeton: url.map(|_| "jeton-secret".into()),
            role: Some(role.into()),
        })
    }

    #[test]
    fn issues_de_la_demande_d_entree() {
        assert!(matches!(
            issue(entree("attente", None, "")),
            Issue::Attente { hote_absent: false }
        ));
        assert!(matches!(
            issue(entree("admis", Some("wss://m"), "hote")),
            Issue::Salle { hote: true, .. }
        ));
        assert!(matches!(
            issue(entree("admis", Some("ws://ailleurs"), "participant")),
            Issue::Refus(_)
        ));
        assert!(matches!(
            issue(Err(ApiError::Serveur(503, "x".into()))),
            Issue::SansServeur
        ));
        assert!(matches!(
            issue(Err(ApiError::Conflit(
                "l'hôte n'est pas encore arrivé".into()
            ))),
            Issue::Attente { hote_absent: true }
        ));
        assert!(matches!(
            issue(Err(ApiError::Introuvable(String::new()))),
            Issue::Refus(_)
        ));
        let d = format!("{:?}", entree("admis", Some("wss://m"), "hote"));
        assert!(!d.contains("jeton-secret"), "{d}");
    }

    #[test]
    fn la_personne_a_admettre_est_celle_de_la_derniere_reservation() {
        let f = |fait: &str, n: u128| FaitCreneauVisio {
            fait: fait.into(),
            reserve_par_user_id: (n > 0).then(|| Uuid::from_u128(n)),
        };
        assert_eq!(personne_a_admettre(&[]), None);
        assert_eq!(
            personne_a_admettre(&[
                f("reserve", 1),
                f("annule", 1),
                f("reserve", 2),
                f("presence", 0)
            ]),
            Some(Uuid::from_u128(2))
        );
    }

    #[test]
    fn etat_de_l_ilot_lu_sans_casser() {
        let e = EtatMedia::lire(
            r#"{"etat":"connecte","micro":true,"participants":[{"nom":"A","moi":true}]}"#,
        );
        assert!(e.connecte() && e.micro && !e.camera);
        assert_eq!(
            libelle_present(&e.participants[0]),
            "A (vous) : micro coupé, caméra éteinte"
        );
        assert_eq!(EtatMedia::lire("n'importe quoi"), EtatMedia::default());
        assert_eq!(
            EtatMedia::lire(r#"{"etat":"attente_serveur"}"#).phrase(),
            ATTEND_LE_SERVEUR
        );
    }

    /// La version du client média est figée : l'empreinte demandée au navigateur est celle du fichier servi.
    #[test]
    fn empreinte_du_client_media() {
        let paquet =
            include_bytes!("../../../../ent-web-server/static/vendor/livekit-client-2.26.3.umd.js");
        let ilot = include_str!("../../../../ent-web-server/static/visio.js");
        let empreinte = format!(
            "sha384-{}",
            base64::engine::general_purpose::STANDARD.encode(Sha384::digest(paquet))
        );
        assert!(ilot.contains(&empreinte), "{empreinte}");
        for interdit in [
            "localStorage",
            "sessionStorage",
            "document.cookie",
            "console.",
        ] {
            assert!(!ilot.contains(interdit), "{interdit}");
        }
    }
}
