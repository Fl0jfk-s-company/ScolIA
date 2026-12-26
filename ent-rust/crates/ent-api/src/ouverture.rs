//! Socle 28 (MS2, MS3, MS12) : ce qu'une porte fermée, un module fermé ou un contrat suspendu refuse, contrôlé pour toute session au
//! même endroit (extracteur `EntSession`). Rien n'est effacé : lire reste possible, sauf porte fermée.

use axum::http::{Method, StatusCode};
use ent_auth::Role;
use ent_db::portes::Ouverture;
use ent_types::mise_en_service::{module_de_route, OUVERT_FAMILLES, OUVERT_PERSONNELS};

/// Routes ouvertes à toute personne connectée, quelle que soit la porte : se connaître, gérer sa session et sa passkey, savoir pourquoi
/// l'ENT est fermé, répondre à une urgence.
fn toujours_ouverte(chemin: &str) -> bool {
    chemin == "/portail/session"
        || chemin.starts_with("/portail/alerte/")
        || chemin.starts_with("/auth/")
        || chemin.starts_with("/roles/mes-droits")
}

/// Écritures permises en lecture seule : fermer sa session, sa sécurité, l'alerte, ses propres droits sur ses données.
fn ecriture_permise(chemin: &str) -> bool {
    chemin.starts_with("/auth/")
        || chemin.starts_with("/portail/")
        || chemin.starts_with("/accueil/alerte")
        || chemin.starts_with("/notifications/")
        || chemin.starts_with("/rgpd/")
        || chemin.starts_with("/exports")
        || chemin.starts_with("/devices")
        || chemin.starts_with("/mobile/")
}

/// Routes d'import : rien n'y entre tant que la porte « données réelles » est fermée.
fn est_import(chemin: &str) -> bool {
    chemin.starts_with("/imports") || chemin.starts_with("/reprise")
}

pub fn refus(o: &Ouverture, role: Role, methode: &Method, chemin: &str) -> Option<(StatusCode, String)> {
    if !o.admet(role) && !toujours_ouverte(chemin) {
        let porte = if matches!(role, Role::Parent | Role::Eleve) { OUVERT_FAMILLES } else { OUVERT_PERSONNELS };
        return Some((StatusCode::FORBIDDEN, info_porte(porte).into()));
    }
    if matches!(*methode, Method::GET | Method::HEAD | Method::OPTIONS) {
        return None;
    }
    if o.suspendu && !ecriture_permise(chemin) {
        return Some((
            StatusCode::CONFLICT,
            "L'ENT est en lecture seule : le contrat de l'établissement est suspendu. Vos données restent consultables.".into(),
        ));
    }
    if o.import_ferme && est_import(chemin) {
        return Some((
            StatusCode::CONFLICT,
            "Import impossible : la porte « Données réelles » est encore fermée (Mise en service).".into(),
        ));
    }
    let m = module_de_route(chemin)?;
    o.modules_fermes.iter().any(|x| x == m.code).then(|| {
        (
            StatusCode::CONFLICT,
            format!("Le module « {} » est fermé dans votre établissement : lecture seule.", m.titre),
        )
    })
}

pub fn info_porte(porte: &str) -> &'static str {
    if porte == OUVERT_FAMILLES {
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
        let o = Ouverture { familles_ferme: true, ..o() };
        assert_eq!(refus(&o, Role::Parent, &Method::GET, "/notes").unwrap().0, StatusCode::FORBIDDEN);
        for c in ["/auth/me", "/auth/logout", "/portail/session", "/portail/alerte/en-securite"] {
            assert!(refus(&o, Role::Parent, &Method::POST, c).is_none(), "{c}");
        }
        assert!(refus(&o, Role::Prof, &Method::POST, "/appels").is_none());
    }

    #[test]
    fn module_ferme_se_lit_encore() {
        let o = Ouverture { modules_fermes: vec!["cdi".into()], ..o() };
        assert!(refus(&o, Role::Direction, &Method::GET, "/cdi/prets").is_none());
        assert_eq!(refus(&o, Role::Direction, &Method::POST, "/cdi/prets").unwrap().0, StatusCode::CONFLICT);
        assert!(refus(&o, Role::Direction, &Method::POST, "/messagerie").is_none());
    }

    #[test]
    fn contrat_suspendu_laisse_lire_se_deconnecter_et_exercer_ses_droits() {
        let o = Ouverture { suspendu: true, ..o() };
        assert!(refus(&o, Role::Prof, &Method::GET, "/appels").is_none());
        assert!(refus(&o, Role::Prof, &Method::POST, "/appels").is_some());
        assert!(refus(&o, Role::Parent, &Method::POST, "/auth/logout").is_none());
        assert!(refus(&o, Role::Parent, &Method::POST, "/rgpd/demandes").is_none());
        assert!(refus(&o, Role::Prof, &Method::POST, "/accueil/alerte").is_none(), "une alerte part toujours");
    }

    #[test]
    fn import_refuse_avant_les_donnees_reelles() {
        let o = Ouverture { import_ferme: true, ..o() };
        assert!(refus(&o, Role::Direction, &Method::POST, "/imports/siecle").is_some());
        assert!(refus(&o, Role::Direction, &Method::GET, "/imports/siecle").is_none());
    }
}
