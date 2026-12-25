//! Logique d'écran pure des équipes du personnel (socle 6, lot P11e, PRS-71 à PRS-75) : libellés, tons, choix
//! proposés. Aucune règle métier : le serveur décide (droits, confidentialité, aucune équipe n'ouvre de droits).

use ent_types::personnels::AgentResumeDto;
use ent_types::personnels_equipes::{EquipeDto, MembreEquipeDto};
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "a_venir" => "À venir",
        "active" => "Active",
        "terminee" => "Terminée",
        "close" => "Close",
        _ => "État inconnu",
    }
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "active" => TonEtat::Ok,
        "a_venir" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_role(role: &str) -> &'static str {
    match role {
        "coordinateur" => "Coordinateur",
        "membre" => "Membre",
        "invite" => "Invité",
        _ => "Rôle inconnu",
    }
}

/// Rôles qu'on peut donner à un agent ajouté : (code, libellé).
pub fn options_roles() -> Vec<(String, String)> {
    ["membre", "coordinateur"]
        .iter()
        .map(|c| (c.to_string(), libelle_role(c).to_string()))
        .collect()
}

/// Une équipe en cours (ou à venir) se clôt ; une équipe terminée ou close ne se modifie plus.
pub fn est_modifiable(e: &EquipeDto) -> bool {
    matches!(e.etat.as_str(), "active" | "a_venir")
}

pub fn peut_terminer_membre(e: &EquipeDto, m: &MembreEquipeDto) -> bool {
    est_modifiable(e) && m.actif
}

/// Caractéristiques de l'équipe en une ligne : « Liste de diffusion · Confidentielle ».
pub fn caracteristiques(e: &EquipeDto) -> String {
    let mut v: Vec<&str> = Vec::new();
    if e.liste_diffusion {
        v.push("Liste de diffusion");
    }
    if e.visible_annuaire {
        v.push("Visible dans l'annuaire");
    }
    if e.confidentielle {
        v.push("Confidentielle");
    }
    if v.is_empty() {
        "Aucune option".to_string()
    } else {
        v.join(" · ")
    }
}

/// Agents qui ne sont pas déjà membres actifs de l'équipe.
pub fn agents_ajoutables<'a>(
    e: &EquipeDto,
    agents: &'a [AgentResumeDto],
) -> Vec<&'a AgentResumeDto> {
    agents
        .iter()
        .filter(|a| {
            !e.membres
                .iter()
                .any(|m| m.actif && m.agent_id == Some(a.agent_id))
        })
        .collect()
}

pub fn nom_membre(m: &MembreEquipeDto) -> String {
    m.nom.clone().unwrap_or_else(|| "Nom non communiqué".into())
}

pub fn corps_creation<'a>(
    type_code: &'a str,
    libelle: &'a str,
) -> Result<(&'a str, &'a str), &'static str> {
    if type_code.is_empty() {
        return Err("Choisissez le type d'équipe.");
    }
    let libelle = libelle.trim();
    if libelle.is_empty() {
        return Err("Donnez un nom à l'équipe.");
    }
    Ok((type_code, libelle))
}

pub fn choix_agent(valeur: &str) -> Result<Uuid, &'static str> {
    Uuid::parse_str(valeur).map_err(|_| "Choisissez la personne à ajouter.")
}

pub fn phrase_clore(e: &EquipeDto) -> String {
    format!(
        "Clore l'équipe « {} » aujourd'hui ? Ses membres actifs ({}) quittent l'équipe ; l'historique est conservé.",
        e.libelle,
        e.membres.iter().filter(|m| m.actif).count()
    )
}

pub fn phrase_terminer_membre(e: &EquipeDto, m: &MembreEquipeDto) -> String {
    format!(
        "Retirer {} de l'équipe « {} » à partir d'aujourd'hui ? Sa participation passée reste dans l'historique.",
        nom_membre(m),
        e.libelle
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn jour() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()
    }

    fn membre(n: u128, actif: bool) -> MembreEquipeDto {
        MembreEquipeDto {
            id: Uuid::from_u128(n),
            agent_id: Some(Uuid::from_u128(n)),
            personne_id: None,
            nom: Some(format!("Agent {n}")),
            role_dans_equipe: "membre".into(),
            du: jour(),
            au: None,
            actif,
        }
    }

    fn equipe(etat: &str, membres: Vec<MembreEquipeDto>) -> EquipeDto {
        EquipeDto {
            id: Uuid::nil(),
            type_code: "conseil".into(),
            type_libelle: "Conseil pédagogique".into(),
            libelle: "Conseil 2026".into(),
            annee_id: None,
            du: jour(),
            au: None,
            objet_eleve_id: None,
            liste_diffusion: true,
            visible_annuaire: false,
            confidentielle: true,
            etat: etat.into(),
            membres,
            ouvre_des_droits: false,
        }
    }

    fn agent(n: u128) -> AgentResumeDto {
        AgentResumeDto {
            agent_id: Uuid::from_u128(n),
            nom_affiche: format!("Agent {n}"),
            fonction_code: None,
            fonction_libelle: None,
            famille: None,
            etat: "actif".into(),
            email: None,
            user_id: None,
            identite_restreinte: false,
        }
    }

    #[test]
    fn chaque_etat_et_role_a_un_libelle() {
        for e in ["a_venir", "active", "terminee", "close"] {
            assert_ne!(libelle_etat(e), "État inconnu", "{e}");
        }
        for r in ["coordinateur", "membre", "invite"] {
            assert_ne!(libelle_role(r), "Rôle inconnu", "{r}");
        }
        assert_eq!(ton_etat("active"), TonEtat::Ok);
        assert_eq!(options_roles().len(), 2);
    }

    #[test]
    fn seule_une_equipe_en_cours_se_modifie() {
        let m = membre(1, true);
        assert!(est_modifiable(&equipe("active", vec![])));
        assert!(est_modifiable(&equipe("a_venir", vec![])));
        assert!(!est_modifiable(&equipe("close", vec![])));
        assert!(peut_terminer_membre(&equipe("active", vec![]), &m));
        assert!(!peut_terminer_membre(&equipe("close", vec![]), &m));
        assert!(!peut_terminer_membre(
            &equipe("active", vec![]),
            &membre(2, false)
        ));
    }

    #[test]
    fn les_caracteristiques_se_lisent() {
        let e = equipe("active", vec![]);
        assert_eq!(caracteristiques(&e), "Liste de diffusion · Confidentielle");
        let mut vide = e.clone();
        vide.liste_diffusion = false;
        vide.confidentielle = false;
        assert_eq!(caracteristiques(&vide), "Aucune option");
    }

    #[test]
    fn on_n_ajoute_pas_un_membre_deja_actif() {
        let e = equipe("active", vec![membre(1, true), membre(2, false)]);
        let agents = vec![agent(1), agent(2), agent(3)];
        let noms: Vec<_> = agents_ajoutables(&e, &agents)
            .iter()
            .map(|a| a.agent_id)
            .collect();
        assert_eq!(noms, vec![Uuid::from_u128(2), Uuid::from_u128(3)]);
    }

    #[test]
    fn la_creation_et_l_ajout_exigent_un_choix() {
        assert!(corps_creation("", "Conseil").is_err());
        assert!(corps_creation("conseil", "  ").is_err());
        assert_eq!(
            corps_creation("conseil", " Conseil ").unwrap(),
            ("conseil", "Conseil")
        );
        assert!(choix_agent("").is_err());
        assert!(choix_agent(&Uuid::from_u128(1).to_string()).is_ok());
    }

    #[test]
    fn les_phrases_de_confirmation_nomment_l_equipe() {
        let e = equipe("active", vec![membre(1, true), membre(2, false)]);
        assert!(phrase_clore(&e).contains("Conseil 2026"));
        assert!(phrase_clore(&e).contains("(1)"));
        assert!(phrase_terminer_membre(&e, &e.membres[0]).contains("Agent 1"));
        let mut sans_nom = membre(3, true);
        sans_nom.nom = None;
        assert_eq!(nom_membre(&sans_nom), "Nom non communiqué");
    }
}
