//! Socle 28 (MS2, MS3, MS12) : ce qu'une porte fermée, un module fermé ou un contrat suspendu refuse, contrôlé pour toute session au
//! même endroit (extracteur `EntSession`). Rien n'est effacé : lire reste possible, sauf porte fermée.

use axum::http::{Method, StatusCode};
use ent_auth::Role;
use ent_db::portes::{Ouverture, REJEU_ATTENDU};
use ent_types::mise_en_service::{module_de_route, OUVERT_FAMILLES, OUVERT_PERSONNELS};

/// Routes ouvertes à toute personne connectée, quelle que soit la porte : se connaître, gérer sa session et sa passkey, savoir pourquoi
/// l'ENT est fermé, répondre à une urgence.
fn toujours_ouverte(chemin: &str) -> bool {
    chemin == "/portail/session"
        || chemin.starts_with("/portail/alerte/")
        || chemin.starts_with("/auth/")
        || chemin.starts_with("/roles/mes-droits")
}

/// Une alerte se voit et se déclenche même porte fermée : les droits de la personne restent contrôlés par la route.
fn alerte(chemin: &str) -> bool {
    sous(chemin, "/accueil/alerte") || sous(chemin, "/notifications/urgence")
}

/// Avant le premier jour, un personnel prépare son arrivée même si l'ENT n'est pas encore ouvert aux personnels.
fn arrivee(chemin: &str) -> bool {
    sous(chemin, "/personnels/moi/dossier-arrivee")
}

fn sous(chemin: &str, racine: &str) -> bool {
    chemin
        .strip_prefix(racine)
        .is_some_and(|r| r.is_empty() || r.starts_with('/'))
}

/// Sécurité des personnes : jamais refusée pour un contrat suspendu ou terminé. L'appel en fait partie, il dit qui chercher pendant
/// une alerte ; la fiche d'urgence aussi, elle se consulte par un POST tracé.
const SECURITE: &[&str] = &[
    "/appels",
    "/sante",
    "/infirmerie",
    "/accueil/visites",
    "/accueil/remises",
    "/internat/appels",
    "/internat/evenements",
    "/internat/nuits",
    "/internat/preoccupations",
    "/discipline/signalements",
    "/discipline/signalements-externes",
    "/discipline/protections",
    "/suivi/preoccupations",
];

/// Module fermé : seuls les gestes d'urgence passent encore.
fn urgence(chemin: &str) -> bool {
    alerte(chemin)
        || sous(chemin, "/sante/mouvements")
        || (chemin.starts_with("/sante/eleves/") && chemin.ends_with("/urgence"))
}

/// Écritures permises en lecture seule : la sécurité des personnes, fermer sa session, sa sécurité, l'alerte, ses propres droits sur ses données.
fn ecriture_permise(chemin: &str) -> bool {
    chemin.starts_with("/auth/")
        || chemin.starts_with("/portail/")
        || alerte(chemin)
        || SECURITE.iter().any(|r| sous(chemin, r))
        || chemin.starts_with("/notifications/")
        || chemin.starts_with("/rgpd/")
        || chemin.starts_with("/exports")
        || chemin.starts_with("/devices")
        || chemin.starts_with("/mobile/")
}

/// Routes d'import : rien n'y entre tant que la porte « données réelles » est fermée.
fn est_import(chemin: &str) -> bool {
    chemin.starts_with("/imports")
        || chemin.starts_with("/reprise")
        || chemin == "/personnels/import"
        || chemin == "/personnels/telephones/import"
        || chemin == "/voyages/reprise/importer"
}

pub fn refus(
    o: &Ouverture,
    role: Role,
    methode: &Method,
    chemin: &str,
) -> Option<(StatusCode, String)> {
    if o.rejeu_attendu {
        // Le contrôle de fidélité d'une restauration (`/pra/`) se fait avant le rejeu, donc portes fermées.
        let passe = toujours_ouverte(chemin)
            || (role.is_staff() && (alerte(chemin) || sous(chemin, "/pra")));
        return (!passe).then(|| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                info_porte(REJEU_ATTENDU).into(),
            )
        });
    }
    if !o.admet(role)
        && !toujours_ouverte(chemin)
        && !(role.is_staff() && (alerte(chemin) || arrivee(chemin)))
    {
        let porte = if matches!(role, Role::Parent | Role::Eleve) {
            OUVERT_FAMILLES
        } else {
            OUVERT_PERSONNELS
        };
        return Some((StatusCode::FORBIDDEN, info_porte(porte).into()));
    }
    if matches!(*methode, Method::GET | Method::HEAD | Method::OPTIONS) {
        return None;
    }
    if o.suspendu && !ecriture_permise(chemin) {
        return Some((
            StatusCode::CONFLICT,
            "L'ENT est en lecture seule : le contrat de l'établissement est suspendu ou terminé. Vos données restent consultables.".into(),
        ));
    }
    if o.import_ferme && est_import(chemin) {
        return Some((
            StatusCode::CONFLICT,
            "Import impossible : la porte « Données réelles » est encore fermée (Mise en service)."
                .into(),
        ));
    }
    if urgence(chemin) {
        return None;
    }
    let m = module_de_route(chemin)?;
    o.modules_fermes.iter().any(|x| x == m.code).then(|| {
        (
            StatusCode::CONFLICT,
            format!(
                "Le module « {} » est fermé dans votre établissement : lecture seule.",
                m.titre
            ),
        )
    })
}

pub fn info_porte(porte: &str) -> &'static str {
    if porte == REJEU_ATTENDU {
        "L'ENT est en cours de rétablissement, après une restauration ou une panne. Il rouvrira dès que les vérifications seront terminées."
    } else if porte == OUVERT_FAMILLES {
        "L'ENT n'est pas encore ouvert aux familles et aux élèves. L'établissement vous préviendra du jour d'ouverture."
    } else {
        "L'ENT n'est pas encore ouvert aux personnels. La direction vous préviendra du jour d'ouverture."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn o() -> Ouverture {
        Ouverture::default()
    }

    #[test]
    fn porte_familles_fermee_sauf_session_et_alerte() {
        let o = Ouverture {
            familles_ferme: true,
            ..o()
        };
        assert_eq!(
            refus(&o, Role::Parent, &Method::GET, "/notes").unwrap().0,
            StatusCode::FORBIDDEN
        );
        for c in [
            "/auth/me",
            "/auth/logout",
            "/portail/session",
            "/portail/alerte/en-securite",
        ] {
            assert!(refus(&o, Role::Parent, &Method::POST, c).is_none(), "{c}");
        }
        assert!(refus(&o, Role::Prof, &Method::POST, "/appels").is_none());
    }

    #[test]
    fn restauration_non_rejouee_ferme_a_tous_sauf_l_alerte() {
        let o = Ouverture {
            rejeu_attendu: true,
            ..o()
        };
        for r in [Role::Admin, Role::Direction, Role::Prof, Role::Parent] {
            assert_eq!(
                refus(&o, r, &Method::GET, "/eleves").unwrap().0,
                StatusCode::SERVICE_UNAVAILABLE
            );
            assert!(refus(&o, r, &Method::POST, "/auth/logout").is_none());
        }
        assert!(refus(&o, Role::Prof, &Method::POST, "/accueil/alerte").is_none());
        assert!(refus(
            &o,
            Role::Direction,
            &Method::POST,
            "/pra/inventaire/verifier"
        )
        .is_none());
        assert!(refus(&o, Role::Parent, &Method::GET, "/pra/inventaire").is_some());
    }

    #[test]
    fn module_ferme_se_lit_encore() {
        let o = Ouverture {
            modules_fermes: vec!["cdi".into()],
            ..o()
        };
        assert!(refus(&o, Role::Direction, &Method::GET, "/cdi/prets").is_none());
        assert_eq!(
            refus(&o, Role::Direction, &Method::POST, "/cdi/prets")
                .unwrap()
                .0,
            StatusCode::CONFLICT
        );
        assert!(refus(&o, Role::Direction, &Method::POST, "/messagerie").is_none());
    }

    #[test]
    fn contrat_suspendu_laisse_lire_se_deconnecter_et_exercer_ses_droits() {
        let o = Ouverture {
            suspendu: true,
            ..o()
        };
        assert!(refus(&o, Role::Prof, &Method::GET, "/appels").is_none());
        assert!(refus(&o, Role::Prof, &Method::POST, "/eva/evaluations").is_some());
        assert!(refus(&o, Role::Direction, &Method::POST, "/appelsuffixe").is_some());
        assert!(refus(&o, Role::Parent, &Method::POST, "/auth/logout").is_none());
        assert!(refus(&o, Role::Parent, &Method::POST, "/rgpd/demandes").is_none());
        assert!(
            refus(&o, Role::Prof, &Method::POST, "/accueil/alerte").is_none(),
            "une alerte part toujours"
        );
    }

    #[test]
    fn la_securite_des_personnes_ne_se_suspend_jamais() {
        let o = Ouverture {
            suspendu: true,
            ..o()
        };
        for c in [
            "/appels",
            "/appels/1/v2/valider",
            "/sante/eleves/1/urgence",
            "/sante/mouvements/premiers-secours",
            "/accueil/visites",
            "/accueil/visites/1/depart",
            "/internat/appels/1/pointages",
            "/internat/evenements",
            "/discipline/signalements",
            "/notifications/urgence/declencher",
            "/notifications/urgence/1/confirmer",
            "/accueil/alerte/1/confirmer",
        ] {
            assert!(refus(&o, Role::Cpe, &Method::POST, c).is_none(), "{c}");
        }
    }

    #[test]
    fn porte_ou_module_ferme_laisse_passer_l_alerte_du_personnel() {
        let o = Ouverture {
            personnels_ferme: true,
            familles_ferme: true,
            ..o()
        };
        assert!(refus(&o, Role::Prof, &Method::GET, "/accueil/alerte").is_none());
        assert!(refus(
            &o,
            Role::Cpe,
            &Method::POST,
            "/notifications/urgence/declencher"
        )
        .is_none());
        assert!(refus(
            &o,
            Role::Prof,
            &Method::GET,
            "/personnels/moi/dossier-arrivee"
        )
        .is_none());
        assert!(refus(
            &o,
            Role::Parent,
            &Method::GET,
            "/personnels/moi/dossier-arrivee"
        )
        .is_some());
        assert!(refus(&o, Role::Prof, &Method::GET, "/notes").is_some());
        assert!(refus(&o, Role::Parent, &Method::GET, "/accueil/alerte").is_some());
        let o = Ouverture {
            modules_fermes: ent_types::mise_en_service::MODULES
                .iter()
                .map(|m| m.code.to_string())
                .collect(),
            ..Ouverture::default()
        };
        assert!(refus(&o, Role::Cpe, &Method::POST, "/sante/eleves/1/urgence").is_none());
        assert!(refus(&o, Role::Cpe, &Method::POST, "/accueil/alerte").is_none());
    }

    #[test]
    fn import_refuse_avant_les_donnees_reelles() {
        let o = Ouverture {
            import_ferme: true,
            ..o()
        };
        assert!(refus(&o, Role::Direction, &Method::POST, "/imports/siecle").is_some());
        assert!(refus(&o, Role::Direction, &Method::GET, "/imports/siecle").is_none());
        for c in [
            "/personnels/import",
            "/personnels/telephones/import",
            "/voyages/reprise/importer",
        ] {
            assert!(
                refus(&o, Role::Direction, &Method::POST, c).is_some(),
                "{c}"
            );
        }
    }
}
