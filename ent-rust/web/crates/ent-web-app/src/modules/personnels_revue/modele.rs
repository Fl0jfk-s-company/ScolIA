//! Logique d'écran pure de la revue des accès du personnel (socle 6, lots P10 et P11g) : libellés, tons, ce que
//! l'écran propose. Aucune règle métier : le serveur décide (hiérarchie, dernier administrateur, constat disparu…).

use ent_types::personnels_revue::{LigneRevueDto, QualitePersonnelsDto, RevueAccesDto};
use ent_types::personnels_temporaires::{SecoursOuvertLigneDto, VisiteDto};
use ent_web_ui::TonEtat;

/// Libellé d'un constat figé à l'ouverture d'une revue (codes fermés du serveur).
pub fn libelle_constat(code: &str) -> &'static str {
    match code {
        "sans_engagement" => "Aucun engagement en cours",
        "engagement_termine" => "Engagement terminé, accès encore ouvert",
        "sans_passkey" => "Pas de passkey enrôlée",
        "profil_admin" => "Profil d'administration",
        "inactif_90_jours" => "Aucune connexion depuis 90 jours",
        "delegation_ouverte" => "Délégation ouverte",
        _ => "Constat inconnu",
    }
}

/// Un constat qui demande une action (par opposition à une simple information).
pub fn constat_grave(code: &str) -> bool {
    matches!(code, "sans_engagement" | "engagement_termine")
}

pub fn libelle_decision(decision: Option<&str>) -> &'static str {
    match decision {
        None => "À décider",
        Some("conserve") => "Accès conservé",
        Some("ferme") => "Accès fermé",
        Some("corrige") => "Corrigé",
        Some(_) => "Décision inconnue",
    }
}

pub fn ton_decision(decision: Option<&str>) -> TonEtat {
    match decision {
        None => TonEtat::Avertissement,
        Some("ferme") => TonEtat::Info,
        Some("conserve") | Some("corrige") => TonEtat::Ok,
        Some(_) => TonEtat::Neutre,
    }
}

/// Décisions que l'écran propose pour une ligne : « corrigé » n'a de sens que s'il y avait un constat.
pub fn decisions_proposees(ligne: &LigneRevueDto) -> Vec<&'static str> {
    if ligne.decision.is_some() {
        return Vec::new();
    }
    let mut v = vec!["conserve", "ferme"];
    if !ligne.constats.is_empty() {
        v.push("corrige");
    }
    v
}

pub fn libelle_bouton_decision(decision: &str) -> &'static str {
    match decision {
        "conserve" => "Conserver",
        "ferme" => "Fermer l'accès",
        "corrige" => "Marquer corrigé",
        _ => "Décider",
    }
}

pub fn revue_close(r: &RevueAccesDto) -> bool {
    r.close_le.is_some()
}

/// La clôture n'est proposée que quand toutes les lignes sont décidées (le serveur le revérifie).
pub fn peut_clore(r: &RevueAccesDto) -> bool {
    !revue_close(r) && r.decidees >= r.total
}

pub fn progression(r: &RevueAccesDto) -> String {
    match r.total {
        0 => "Aucun accès à examiner.".to_string(),
        n => format!("{} accès décidés sur {n}.", r.decidees),
    }
}

/// Résumé lisible d'une ligne pour le lecteur d'écran : « Alex Martin, professeur : aucune connexion… ; à décider ».
pub fn phrase_ligne(l: &LigneRevueDto) -> String {
    let nom = l.nom.clone().unwrap_or_else(|| "Personne sans nom".into());
    let constats = if l.constats.is_empty() {
        "aucun constat".to_string()
    } else {
        l.constats
            .iter()
            .map(|c| libelle_constat(c))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "{nom}, {} : {constats} ; {}",
        l.role,
        libelle_decision(l.decision.as_deref()).to_lowercase()
    )
}

/// Visites et accès de secours encore ouverts : une phrase et l'adresse où agir.
pub fn phrases_temporaires(
    visites: &[VisiteDto],
    secours: &[SecoursOuvertLigneDto],
) -> Vec<(String, String)> {
    let v = visites
        .iter()
        .filter(|v| matches!(v.etat.as_str(), "a_venir" | "actif"))
        .map(|v| {
            (
                format!(
                    "Visite de {} chez {}, jusqu'au {}",
                    v.visiteur,
                    v.enseignant,
                    v.jour_au.format("%d/%m/%Y")
                ),
                crate::noyau::navigation::VISITES.to_string(),
            )
        });
    let s = secours.iter().map(|s| {
        (
            format!(
                "Accès de secours de {}, jusqu'au {}",
                s.personne,
                crate::noyau::temps::date_heure_paris(s.expire_le)
            ),
            match s.agent_id {
                Some(a) => format!("/web/personnels/agents/{a}"),
                None => "/web/personnels/annuaire".to_string(),
            },
        )
    });
    s.chain(v).collect()
}

/// Une tuile du tableau de qualité : libellé, valeur et ton (un compte à zéro est bon, sinon alerte).
#[derive(Clone, Debug, PartialEq)]
pub struct TuileQualite {
    pub libelle: &'static str,
    pub valeur: i64,
    pub ton: TonEtat,
    /// Ce que le chiffre veut dire, en une phrase.
    pub aide: &'static str,
}

pub fn tuiles(q: &QualitePersonnelsDto) -> Vec<TuileQualite> {
    let alerte = |n: i64, ton: TonEtat| if n == 0 { TonEtat::Ok } else { ton };
    vec![
        TuileQualite {
            libelle: "Partis avec accès ouvert",
            valeur: q.partis_avec_acces_ouvert,
            ton: alerte(q.partis_avec_acces_ouvert, TonEtat::Mal),
            aide: "Doit être à zéro : tous leurs engagements sont terminés.",
        },
        TuileQualite {
            libelle: "Accès sans engagement",
            valeur: q.sans_engagement,
            ton: alerte(q.sans_engagement, TonEtat::Avertissement),
            aide: "Un accès de personnel ouvert sans engagement en cours.",
        },
        TuileQualite {
            libelle: "Sans passkey",
            valeur: q.sans_passkey,
            ton: alerte(q.sans_passkey, TonEtat::Avertissement),
            aide: "La passkey sera obligatoire pour tous les comptes.",
        },
        TuileQualite {
            libelle: "Engagements limités sans fin",
            valeur: q.engagements_limites_sans_fin,
            ton: alerte(q.engagements_limites_sans_fin, TonEtat::Avertissement),
            aide: "Contractuels, vacataires, stagiaires : une date de fin est attendue.",
        },
        TuileQualite {
            libelle: "Délégations ouvertes depuis plus de 60 jours",
            valeur: q.delegations_ouvertes_60_jours,
            ton: alerte(q.delegations_ouvertes_60_jours, TonEtat::Avertissement),
            aide: "À confirmer ou à révoquer.",
        },
        TuileQualite {
            libelle: "Invitations sans réponse",
            valeur: q.invitations_en_attente,
            ton: alerte(q.invitations_en_attente, TonEtat::Avertissement),
            aide: "Envoyées, mais pas encore acceptées : à relancer depuis la fiche.",
        },
        TuileQualite {
            libelle: "Services sans enseignant",
            valeur: q.services_vacants,
            ton: alerte(q.services_vacants, TonEtat::Avertissement),
            aide: "Cours ouverts cette année, sans titulaire ni suppléant aujourd'hui.",
        },
        TuileQualite {
            libelle: "Classes sans professeur principal",
            valeur: q.classes_sans_pp,
            ton: alerte(q.classes_sans_pp, TonEtat::Avertissement),
            aide: "À nommer depuis les missions.",
        },
        TuileQualite {
            libelle: "Créneaux sans service",
            valeur: q.creneaux_sans_service,
            ton: alerte(q.creneaux_sans_service, TonEtat::Avertissement),
            aide: "L'emploi du temps ne dit pas quel cours ils servent.",
        },
        TuileQualite {
            libelle: "Qualifications expirées",
            valeur: q.qualifications_expirees,
            ton: alerte(q.qualifications_expirees, TonEtat::Avertissement),
            aide: "Secourisme, conduite, baignade… à renouveler, pour des personnes en poste.",
        },
        TuileQualite {
            libelle: "Intervenants sans référent",
            valeur: q.intervenants_sans_referent,
            ton: alerte(q.intervenants_sans_referent, TonEtat::Avertissement),
            aide: "Chaque personne de passage doit avoir un référent.",
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use uuid::Uuid;

    fn jour() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, 3).unwrap()
    }

    fn ligne(constats: &[&str], decision: Option<&str>) -> LigneRevueDto {
        LigneRevueDto {
            id: Uuid::nil(),
            user_id: Uuid::nil(),
            nom: Some("Alex Martin".into()),
            role: "prof".into(),
            constats: constats.iter().map(|c| c.to_string()).collect(),
            decision: decision.map(str::to_string),
            decide_le: None,
        }
    }

    fn revue(total: i64, decidees: i64, close: bool) -> RevueAccesDto {
        RevueAccesDto {
            id: Uuid::nil(),
            ouverte_le: jour(),
            close_le: close.then(jour),
            total,
            decidees,
            lignes: Vec::new(),
        }
    }

    #[test]
    fn tous_les_constats_du_serveur_ont_un_libelle() {
        for c in ent_types::personnels_revue::CONSTATS_REVUE {
            assert_ne!(libelle_constat(c), "Constat inconnu", "{c}");
        }
        assert_eq!(libelle_constat("x"), "Constat inconnu");
    }

    #[test]
    fn toutes_les_decisions_du_serveur_ont_un_bouton() {
        for d in ent_types::personnels_revue::DECISIONS_REVUE {
            assert_ne!(libelle_bouton_decision(d), "Décider", "{d}");
            assert_ne!(libelle_decision(Some(d)), "Décision inconnue", "{d}");
        }
    }

    #[test]
    fn corrige_n_est_propose_que_s_il_y_a_un_constat() {
        assert_eq!(
            decisions_proposees(&ligne(&[], None)),
            ["conserve", "ferme"]
        );
        assert_eq!(
            decisions_proposees(&ligne(&["sans_passkey"], None)),
            ["conserve", "ferme", "corrige"]
        );
    }

    #[test]
    fn une_ligne_decidee_ne_propose_plus_rien() {
        assert!(decisions_proposees(&ligne(&["sans_passkey"], Some("conserve"))).is_empty());
    }

    #[test]
    fn la_cloture_attend_toutes_les_decisions_et_une_revue_ouverte() {
        assert!(!peut_clore(&revue(3, 2, false)));
        assert!(peut_clore(&revue(3, 3, false)));
        assert!(peut_clore(&revue(0, 0, false)));
        assert!(!peut_clore(&revue(3, 3, true)));
    }

    #[test]
    fn la_progression_se_dit_en_toutes_lettres() {
        assert_eq!(progression(&revue(0, 0, false)), "Aucun accès à examiner.");
        assert_eq!(progression(&revue(5, 2, false)), "2 accès décidés sur 5.");
    }

    #[test]
    fn la_phrase_de_ligne_se_lit_sans_la_couleur() {
        let p = phrase_ligne(&ligne(&["sans_passkey", "inactif_90_jours"], None));
        assert!(p.starts_with("Alex Martin, prof : Pas de passkey enrôlée, Aucune connexion"));
        assert!(p.ends_with("à décider"));
        let mut sans_nom = ligne(&[], Some("ferme"));
        sans_nom.nom = None;
        assert!(phrase_ligne(&sans_nom).starts_with("Personne sans nom, prof : aucun constat"));
    }

    #[test]
    fn un_compte_a_zero_est_bon_et_un_parti_avec_acces_est_une_alerte() {
        let q = QualitePersonnelsDto {
            jour: jour(),
            partis_avec_acces_ouvert: 2,
            sans_engagement: 0,
            sans_passkey: 4,
            engagements_limites_sans_fin: 0,
            delegations_ouvertes_60_jours: 1,
            invitations_en_attente: 0,
            services_vacants: 3,
            classes_sans_pp: 0,
            creneaux_sans_service: 0,
            qualifications_expirees: 0,
            intervenants_sans_referent: 0,
        };
        let t = tuiles(&q);
        assert_eq!(t.len(), 11);
        assert_eq!((t[6].valeur, t[6].ton), (3, TonEtat::Avertissement));
        assert_eq!(t[0].ton, TonEtat::Mal);
        assert_eq!(t[1].ton, TonEtat::Ok);
        assert_eq!(t[2].ton, TonEtat::Avertissement);
        assert_eq!(t[3].ton, TonEtat::Ok);
        assert_eq!(t[4].valeur, 1);
    }
}
