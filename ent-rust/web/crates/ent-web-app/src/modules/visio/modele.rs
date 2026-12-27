//! Logique d'écran de la visio (pure, testée en natif). Le serveur reste l'autorité : droits, horaire, salle d'attente.

use chrono::NaiveDate;
use ent_types::communication::{CreneauVuDto, LignePlanningDto};
use ent_web_api::{ApiError, EntreeVisio};
use leptos::prelude::{GetUntracked, RwSignal};
use serde::Deserialize;
use uuid::Uuid;

use crate::noyau::temps::a_paris;

/// Pendant l'attente, on redemande à entrer toutes les 7 secondes (comme les applis).
pub const RELANCE_ATTENTE_S: u32 = 7;

pub const ATTEND_LE_SERVEUR: &str = "L'image et le son attendent le serveur de visioconférence.";

/// La salle d'un rendez-vous parents-professeurs ou de l'agenda.
pub fn page_salle(rdv: Uuid) -> String {
    format!("/web/visio/rdv/{rdv}")
}

/// La salle d'un autre contexte (cours, réunion, conseil, instance…).
pub fn page_contexte(contexte: &str, id: Uuid) -> String {
    if contexte == "rdv" {
        page_salle(id)
    } else {
        format!("/web/visio/salle/{contexte}/{id}")
    }
}

/// Appeler les collègues d'une conversation.
pub fn page_appel(conversation: Uuid) -> String {
    format!("/web/visio/conversation/{conversation}")
}

/// Répondre à un appel reçu.
pub fn page_decrocher(appel: Uuid) -> String {
    format!("/web/visio/appel/{appel}")
}

pub const CONTEXTES: [&str; 7] = [
    "seance",
    "rdv",
    "reunion",
    "conseil",
    "instance",
    "permanence",
    "essai",
];

pub fn libelle_contexte(contexte: &str) -> &'static str {
    match contexte {
        "seance" => "Cours à distance",
        "rdv" => "Rendez-vous",
        "reunion" => "Réunion",
        "conseil" => "Conseil de classe",
        "instance" => "Instance",
        "permanence" => "Permanence",
        _ => "Salle",
    }
}

/// D'où l'on entre dans une salle.
#[derive(Clone, Debug)]
pub enum Source {
    Salle {
        contexte: String,
        id: Uuid,
    },
    Appeler(Uuid),
    Decrocher(Uuid),
    /// Sans compte : le lien reçu et le code saisi, gardés dans la mémoire de la page seulement.
    Invite {
        lien: RwSignal<String>,
        code: RwSignal<String>,
    },
}

impl Source {
    pub fn invite(&self) -> bool {
        matches!(self, Source::Invite { .. })
    }

    /// Contexte et identifiant d'une salle où le serveur accepte des invités sans compte.
    pub fn invitable(&self) -> Option<(&str, Uuid)> {
        match self {
            Source::Salle { contexte, id }
                if ["rdv", "reunion", "seance", "instance", "conseil"]
                    .contains(&contexte.as_str()) =>
            {
                Some((contexte, *id))
            }
            _ => None,
        }
    }

    pub fn libelle_entree(&self) -> &'static str {
        match self {
            Source::Salle { .. } => "Rejoindre la salle",
            Source::Appeler(_) => "Appeler",
            Source::Decrocher(_) => "Répondre et rejoindre",
            Source::Invite { .. } => "Demander à entrer",
        }
    }

    pub async fn rejoindre(&self, client: ent_web_api::ApiClient) -> Result<EntreeVisio, ApiError> {
        match self {
            Source::Salle { contexte, id } => client.visio_rejoindre(contexte, *id).await,
            Source::Appeler(c) => client.visio_appeler(*c).await,
            Source::Decrocher(a) => client.visio_decrocher(*a).await,
            Source::Invite { lien, code } => {
                let (l, c) = (lien.get_untracked(), code.get_untracked());
                client.visio_entrer_invite(&l, c.trim()).await
            }
        }
    }

    /// Ce que l'on dit quand la salle n'existe pas pour la personne (le serveur ne dit pas pourquoi).
    pub fn introuvable(&self) -> &'static str {
        match self {
            Source::Invite { .. } => "Lien ou code incorrect, ou invitation expirée ou retirée.",
            Source::Appeler(_) => "Cette conversation ne permet pas d'appeler : elle n'est pas la vôtre, ou les appels sont réservés aux personnels.",
            Source::Decrocher(_) => "Cet appel n'est plus disponible.",
            Source::Salle { .. } => "Cette salle n'est pas accessible : elle n'existe plus, n'est pas confirmée, ou n'est pas la vôtre.",
        }
    }
}

/// Le lien d'invitation est le fragment de l'adresse : `#établissement.invitation.secret`.
pub fn lire_invitation(fragment: &str) -> Option<String> {
    let l = fragment.trim_start_matches('#');
    let mut p = l.split('.');
    let ok = matches!(
        (p.next(), p.next(), p.next(), p.next()),
        (Some(e), Some(i), Some(s), None)
            if Uuid::parse_str(e).is_ok() && Uuid::parse_str(i).is_ok() && !s.is_empty()
    );
    ok.then(|| l.to_string())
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

/// Le service simulé rend une adresse du domaine réservé `.invalid` : on n'essaie pas de la joindre.
pub fn adresse_simulee(url: &str) -> bool {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split(['/', ':']).next())
        .is_some_and(|h| h.ends_with(".invalid"))
}

/// Ce que l'écran fait de la réponse à « rejoindre ».
pub enum Issue {
    Attente {
        hote_absent: bool,
    },
    Salle {
        hote: bool,
        /// Adresse et jeton du serveur média ; absents : la salle s'affiche sans image ni son.
        liaison: Option<(String, String)>,
    },
    Refus(String),
}

pub fn issue(source: &Source, reponse: Result<EntreeVisio, ApiError>) -> Issue {
    match reponse {
        Ok(e) if e.etat == "attente" => Issue::Attente { hote_absent: false },
        Ok(e) if e.etat == "admis" => {
            let hote = matches!(e.role.as_deref(), Some("hote" | "cohote"));
            match (e.url, e.jeton) {
                (Some(url), Some(_)) if adresse_simulee(&url) => Issue::Salle {
                    hote,
                    liaison: None,
                },
                (Some(url), Some(jeton)) if adresse_acceptable(&url) && !jeton.is_empty() => {
                    Issue::Salle {
                        hote,
                        liaison: Some((url, jeton)),
                    }
                }
                _ => Issue::Refus(
                    "Le serveur de visioconférence indique une adresse non sécurisée : connexion refusée."
                        .into(),
                ),
            }
        }
        Ok(_) => Issue::Refus("Réponse inattendue du serveur.".into()),
        // Visio non configurée : la salle s'affiche, sans image ni son.
        Err(ApiError::Serveur(503, _)) => Issue::Salle {
            hote: false,
            liaison: None,
        },
        Err(ApiError::Conflit(m)) if m.contains("pas encore arrivé") => {
            Issue::Attente { hote_absent: true }
        }
        Err(ApiError::Introuvable(_)) => Issue::Refus(source.introuvable().into()),
        Err(e) => Issue::Refus(e.message_utilisateur()),
    }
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
    fn avec_qui_dit_la_famille_et_l_eleve() {
        let mut c = ligne(4, 16, "reserve");
        assert_eq!(avec_qui(&c), "Claire Martin, au sujet de Léa Martin");
        c.responsable_nom = None;
        assert_eq!(avec_qui(&c), "Famille de Léa Martin");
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
            session_id: None,
            url: url.map(Into::into),
            jeton: url.map(|_| "jeton-secret".into()),
            role: Some(role.into()),
        })
    }

    fn salle() -> Source {
        Source::Salle {
            contexte: "rdv".into(),
            id: Uuid::nil(),
        }
    }

    #[test]
    fn issues_de_la_demande_d_entree() {
        let s = salle();
        assert!(matches!(
            issue(&s, entree("attente", None, "")),
            Issue::Attente { hote_absent: false }
        ));
        assert!(matches!(
            issue(&s, entree("admis", Some("wss://m"), "hote")),
            Issue::Salle {
                hote: true,
                liaison: Some(_)
            }
        ));
        // Service simulé : la salle, sans tentative de liaison.
        assert!(matches!(
            issue(
                &s,
                entree("admis", Some("wss://visio-simulee.invalid"), "hote")
            ),
            Issue::Salle {
                hote: true,
                liaison: None
            }
        ));
        assert!(matches!(
            issue(&s, entree("admis", Some("ws://ailleurs"), "participant")),
            Issue::Refus(_)
        ));
        assert!(matches!(
            issue(&s, Err(ApiError::Serveur(503, "x".into()))),
            Issue::Salle { liaison: None, .. }
        ));
        assert!(matches!(
            issue(
                &s,
                Err(ApiError::Conflit("l'hôte n'est pas encore arrivé".into()))
            ),
            Issue::Attente { hote_absent: true }
        ));
        assert!(matches!(
            issue(&s, Err(ApiError::Introuvable(String::new()))),
            Issue::Refus(_)
        ));
        let d = format!("{:?}", entree("admis", Some("wss://m"), "hote"));
        assert!(!d.contains("jeton-secret"), "{d}");
    }

    #[test]
    fn lien_d_invitation_lu_dans_le_fragment() {
        let (e, i) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let lien = format!("{e}.{i}.abc");
        assert_eq!(lire_invitation(&format!("#{lien}")), Some(lien));
        for non in [
            "",
            "#",
            "#a.b.c",
            &format!("#{e}.{i}"),
            &format!("#{e}.{i}.x.y"),
        ] {
            assert_eq!(lire_invitation(non), None, "{non}");
        }
    }

    #[test]
    fn seules_les_salles_ouvertes_aux_invites_le_proposent() {
        let id = Uuid::nil();
        for (contexte, oui) in [("rdv", true), ("seance", true), ("permanence", false)] {
            let s = Source::Salle {
                contexte: contexte.into(),
                id,
            };
            assert_eq!(s.invitable().is_some(), oui, "{contexte}");
        }
        assert!(Source::Appeler(id).invitable().is_none());
        assert_eq!(page_contexte("rdv", id), page_salle(id));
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
