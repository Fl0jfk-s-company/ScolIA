//! Logique d'écran pure des missions du personnel (socle 6, lot P11e, PRS-60 à PRS-65) : libellés, tons, statut,
//! résumé du périmètre. Aucune règle métier : le serveur décide (éligibilité, périmètre, rôle appliqué).

use chrono::NaiveDate;
use ent_types::personnels_missions::{
    CandidatPpDto, ClassePpDto, MissionDto, NommerMissionBody, NommerPpLotBody,
    PerimetreMissionDto, PpClasseBody, PropositionReconductionDto, RaisonAccesDto, ReconductionDto,
    SimulationDto, TypeMissionDto,
};
use ent_types::referentiel::AnneeScolaireDto;
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "etablissement" => "établissement",
        "site" => "site",
        "niveau" => "niveau",
        "classe" => "classe",
        "groupe" => "groupe",
        "eleves" => "élèves",
        "agents" => "agents",
        "discipline" => "discipline",
        _ => "périmètre inconnu",
    }
}

/// « 2 classes, 1 niveau » : la nature et le nombre d'éléments, jamais d'identifiant.
pub fn resume_perimetre(p: &[PerimetreMissionDto]) -> String {
    if p.is_empty() {
        return "Aucun périmètre".to_string();
    }
    let mut ordre: Vec<&str> = Vec::new();
    for e in p {
        if !ordre.contains(&e.nature.as_str()) {
            ordre.push(e.nature.as_str());
        }
    }
    ordre
        .iter()
        .map(|n| {
            let c = p.iter().filter(|e| e.nature == *n).count();
            format!("{c} {}", nature_accordee(n, c))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Nature accordée au nombre : « 1 classe », « 2 classes », « 2 niveaux ».
fn nature_accordee(nature: &str, nombre: usize) -> String {
    let base = libelle_nature(nature);
    if nombre <= 1 || base.ends_with('s') {
        base.to_string()
    } else if base.ends_with("au") {
        format!("{base}x")
    } else {
        format!("{base}s")
    }
}

pub fn libelle_avertissement(code: &str) -> &'static str {
    match code {
        "agent_sans_engagement_actif" => "L'agent n'a pas d'engagement en cours",
        "agent_n_enseigne_pas_dans_le_perimetre" => "L'agent n'enseigne pas dans ce périmètre",
        "agent_sans_fonction_eligible" => "L'agent n'a pas une fonction éligible",
        _ => "Avertissement inconnu",
    }
}

/// Statut de la mission au jour `jour` : annulée, à venir, active ou terminée.
pub fn statut(m: &MissionDto, jour: NaiveDate) -> &'static str {
    if m.annulee {
        "annulee"
    } else if m.active {
        "active"
    } else if m.du > jour {
        "a_venir"
    } else {
        "terminee"
    }
}

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "active" => "En cours",
        "a_venir" => "À venir",
        "terminee" => "Terminée",
        "annulee" => "Annulée",
        _ => "Statut inconnu",
    }
}

pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "active" => TonEtat::Ok,
        "a_venir" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

/// On met fin à une mission en cours ; on annule (correction d'erreur) une mission non annulée.
pub fn peut_terminer(m: &MissionDto) -> bool {
    m.active && !m.annulee
}

pub fn peut_annuler(m: &MissionDto) -> bool {
    !m.annulee
}

/// Gestes pour passer une mission à un collègue, comme le serveur les admet : le transfert définitif demande
/// `missions.gerer` (liste de l'établissement), la délégation datée demande `delegations.gerer`. `true` = définitif.
pub fn gestes_de_passage(miennes: bool, gerer: bool, delegue: bool, terminable: bool) -> Vec<bool> {
    let mut v = Vec::new();
    if terminable && gerer && !miennes {
        v.push(true);
    }
    if terminable && delegue {
        v.push(false);
    }
    v
}

pub fn periode(du: NaiveDate, au: Option<NaiveDate>) -> String {
    match au {
        Some(fin) => format!("{} → {}", du.format("%d/%m/%Y"), fin.format("%d/%m/%Y")),
        None => format!("depuis le {}", du.format("%d/%m/%Y")),
    }
}

pub fn phrase_terminer(m: &MissionDto) -> String {
    format!(
        "Mettre fin à la mission « {} » de {} aujourd'hui ? {}",
        m.type_libelle,
        m.agent,
        if m.droits_appliques {
            "Les droits appliqués au périmètre prennent fin avec elle."
        } else {
            "Aucun droit n'était appliqué par cette mission."
        }
    )
}

/// Année source (la courante) et la suivante : `None` tant que la suivante n'existe pas.
pub fn annees_reconduction(l: &[AnneeScolaireDto]) -> Option<(AnneeScolaireDto, AnneeScolaireDto)> {
    let source = l.iter().find(|a| a.courante)?;
    let cible = l
        .iter()
        .filter(|a| a.date_debut > source.date_debut)
        .min_by_key(|a| a.date_debut)?;
    Some((source.clone(), cible.clone()))
}

pub fn libelle_etat_reconduction(p: &PropositionReconductionDto) -> (&'static str, TonEtat) {
    match p.etat.as_str() {
        _ if p.appliquee => ("Reconduite", TonEtat::Ok),
        "reconductible" => ("Peut être reprise", TonEtat::Info),
        "deja_reconduite" => ("Déjà reconduite", TonEtat::Ok),
        "cible_a_choisir" if p.vise_groupe => {
            ("Groupe : à nommer à la main", TonEtat::Avertissement)
        }
        "cible_a_choisir" => ("Classe à choisir", TonEtat::Avertissement),
        "agent_sans_engagement" => ("Sans engagement l'an prochain", TonEtat::Avertissement),
        _ => ("État inconnu", TonEtat::Neutre),
    }
}

/// Au moins une mission peut être reprise telle quelle.
pub fn pret_a_reconduire(r: &ReconductionDto) -> bool {
    r.propositions
        .iter()
        .any(|p| p.etat == "reconductible" && !p.appliquee)
}

/// Une raison d'accès, en clair et datée.
pub fn phrase_raison(r: &RaisonAccesDto) -> String {
    let base = match r.origine.as_str() {
        "role_etablissement" => "Son rôle couvre tout l'établissement",
        "role_designe" => "Son rôle vise cet élève, sa classe ou son niveau",
        "intervention" => match r.intervention_nature.as_deref() {
            Some("titulaire") => "Enseigne dans un cours de l'élève",
            Some("co_enseignant") => "Enseigne à deux dans un cours de l'élève",
            Some("suppleant") => "Assure une suppléance dans un cours de l'élève",
            _ => "Intervient dans un cours de l'élève",
        },
        "mission" => "A une mission qui concerne l'élève",
        "groupe_responsable" => "Est responsable d'un groupe de l'élève",
        _ => "Autre raison",
    };
    match (r.du, r.au) {
        (Some(du), au) => format!("{base}, {}", periode(du, au)),
        _ => base.to_string(),
    }
}

/// Aperçu avant de nommer : ce que la mission ouvrirait.
pub fn phrase_simulation(s: &SimulationDto) -> String {
    if s.sans_effet_sur_les_droits {
        return "Cette mission n'ouvre aucun droit nouveau.".into();
    }
    if s.agent_sans_compte {
        return "Cette personne n'a pas encore de compte : la mission n'ouvrira ses droits qu'à la création de son compte.".into();
    }
    let e = match s.eleves_supplementaires {
        0 => "Cette personne ne verra aucun élève de plus".to_string(),
        1 => "Cette personne verra 1 élève de plus".to_string(),
        n => format!("Cette personne verra {n} élèves de plus"),
    };
    format!(
        "{e}, sur {} dans le périmètre, {}.",
        s.eleves_du_perimetre,
        periode(s.du, s.au)
    )
}

pub fn phrase_annuler(m: &MissionDto) -> String {
    format!(
        "Annuler la mission « {} » de {} ? À utiliser pour une nomination faite par erreur ; pour la terminer normalement, choisissez « Terminer ».",
        m.type_libelle, m.agent
    )
}

/// Natures de périmètre que l'écran sait choisir ; les autres (site, groupe, élèves…) restent à venir.
const NATURES_CHOISISSABLES: [&str; 4] = ["etablissement", "niveau", "classe", "discipline"];

/// Types proposables à la nomination : actifs seulement, avec au moins une nature que l'écran sait choisir.
pub fn types_nommables(types: &[TypeMissionDto]) -> Vec<&TypeMissionDto> {
    types
        .iter()
        .filter(|t| t.actif && !natures_du_type(t).is_empty())
        .collect()
}

/// Natures admises par le type et choisissables ici, dans l'ordre du serveur.
pub fn natures_du_type(t: &TypeMissionDto) -> Vec<String> {
    t.perimetres_admis
        .iter()
        .filter(|n| NATURES_CHOISISSABLES.contains(&n.as_str()))
        .cloned()
        .collect()
}

pub fn options_natures(t: &TypeMissionDto) -> Vec<(String, String)> {
    natures_du_type(t)
        .into_iter()
        .map(|n| {
            let l = libelle_nature(&n);
            let mut c = l.chars();
            let cap = c
                .next()
                .map(|p| p.to_uppercase().collect::<String>() + c.as_str())
                .unwrap_or_default();
            (n, cap)
        })
        .collect()
}

/// Corps de nomination, ou la raison pour laquelle le formulaire n'est pas prêt. Les dates restent au serveur
/// (jour de l'établissement ; fin d'année pour une mission annuelle).
pub fn corps_nomination(
    type_id: &str,
    agent_id: &str,
    nature: &str,
    cible: &str,
) -> Result<NommerMissionBody, &'static str> {
    let type_id = Uuid::parse_str(type_id).map_err(|_| "Choisissez un type de mission.")?;
    let agent_id = Uuid::parse_str(agent_id).map_err(|_| "Choisissez la personne à nommer.")?;
    if !NATURES_CHOISISSABLES.contains(&nature) {
        return Err("Choisissez le périmètre de la mission.");
    }
    if nature == "discipline" && cible.is_empty() {
        return Err("Choisissez la discipline.");
    }
    let cible_id = if matches!(nature, "etablissement" | "discipline") {
        None
    } else {
        Some(Uuid::parse_str(cible).map_err(|_| "Choisissez la classe ou le niveau concerné.")?)
    };
    Ok(NommerMissionBody {
        type_id: Some(type_id),
        agent_id,
        perimetres: vec![PerimetreMissionDto {
            nature: nature.to_string(),
            cible_id,
            discipline_code: (nature == "discipline").then(|| cible.to_string()),
        }],
        ..Default::default()
    })
}

/// « Alex Martin, Sam Roy » ou « Aucun » : les professeurs principaux en cours d'une classe.
pub fn pp_en_cours(c: &ClassePpDto) -> String {
    if c.professeurs_principaux.is_empty() {
        "Aucun".to_string()
    } else {
        c.professeurs_principaux
            .iter()
            .map(|p| p.agent.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Candidats d'une classe sans ceux qui sont déjà professeur principal ; le serveur les range (enseignants de la classe en tête).
pub fn candidats_pp(c: &ClassePpDto) -> Vec<&CandidatPpDto> {
    c.candidats
        .iter()
        .filter(|a| {
            !c.professeurs_principaux
                .iter()
                .any(|p| p.agent_id == a.agent_id)
        })
        .collect()
}

/// Nominations du lot : une ligne par classe dont un choix est fait (valeur vide = pas de changement).
pub fn nominations_pp(choix: &[(Uuid, String)]) -> Result<NommerPpLotBody, &'static str> {
    let mut nominations = Vec::new();
    for (classe_id, valeur) in choix {
        if valeur.is_empty() {
            continue;
        }
        let agent_id = Uuid::parse_str(valeur).map_err(|_| "Choix de professeur invalide.")?;
        nominations.push(PpClasseBody {
            classe_id: *classe_id,
            agent_id,
        });
    }
    if nominations.is_empty() {
        return Err("Choisissez au moins un professeur principal.");
    }
    Ok(NommerPpLotBody {
        nominations,
        ..Default::default()
    })
}

pub fn phrase_sans_pp(n: usize) -> String {
    match n {
        0 => "Toutes les classes ont un professeur principal.".to_string(),
        1 => "1 classe n'a pas de professeur principal.".to_string(),
        n => format!("{n} classes n'ont pas de professeur principal."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    fn mission(active: bool, annulee: bool, du: NaiveDate) -> MissionDto {
        MissionDto {
            id: Uuid::nil(),
            type_id: Uuid::nil(),
            type_code: "professeur_principal".into(),
            type_libelle: "Professeur principal".into(),
            agent_id: Uuid::nil(),
            agent: "Alex Martin".into(),
            annee_id: None,
            du,
            au: None,
            origine: "manuelle".into(),
            perimetres: vec![],
            annulee,
            active,
            droits_appliques: true,
            avertissements: vec![],
        }
    }

    fn p(nature: &str) -> PerimetreMissionDto {
        PerimetreMissionDto {
            nature: nature.into(),
            ..Default::default()
        }
    }

    #[test]
    fn le_perimetre_se_resume_par_nature() {
        assert_eq!(resume_perimetre(&[]), "Aucun périmètre");
        assert_eq!(resume_perimetre(&[p("classe")]), "1 classe");
        assert_eq!(
            resume_perimetre(&[p("classe"), p("niveau"), p("classe")]),
            "2 classes, 1 niveau"
        );
        assert_eq!(resume_perimetre(&[p("niveau"), p("niveau")]), "2 niveaux");
        assert_eq!(resume_perimetre(&[p("eleves"), p("eleves")]), "2 élèves");
    }

    #[test]
    fn chaque_avertissement_et_nature_a_un_libelle() {
        for c in [
            "agent_sans_engagement_actif",
            "agent_n_enseigne_pas_dans_le_perimetre",
            "agent_sans_fonction_eligible",
        ] {
            assert_ne!(libelle_avertissement(c), "Avertissement inconnu", "{c}");
        }
        for n in [
            "etablissement",
            "site",
            "niveau",
            "classe",
            "groupe",
            "eleves",
            "agents",
            "discipline",
        ] {
            assert_ne!(libelle_nature(n), "périmètre inconnu", "{n}");
        }
    }

    #[test]
    fn le_statut_suit_les_dates_et_l_annulation() {
        let t = jour(12, 4);
        assert_eq!(statut(&mission(true, false, jour(9, 1)), t), "active");
        assert_eq!(statut(&mission(false, false, jour(12, 20)), t), "a_venir");
        assert_eq!(statut(&mission(false, false, jour(9, 1)), t), "terminee");
        assert_eq!(statut(&mission(true, true, jour(9, 1)), t), "annulee");
        assert_eq!(libelle_statut("a_venir"), "À venir");
        assert_eq!(ton_statut("active"), TonEtat::Ok);
    }

    #[test]
    fn terminer_et_annuler_ne_se_proposent_pas_n_importe_quand() {
        assert!(peut_terminer(&mission(true, false, jour(9, 1))));
        assert!(!peut_terminer(&mission(false, false, jour(12, 20))));
        assert!(!peut_terminer(&mission(true, true, jour(9, 1))));
        assert!(peut_annuler(&mission(false, false, jour(12, 20))));
        assert!(!peut_annuler(&mission(true, true, jour(9, 1))));
    }

    #[test]
    fn les_phrases_de_confirmation_nomment_la_mission_et_l_agent() {
        let m = mission(true, false, jour(9, 1));
        assert!(phrase_terminer(&m).contains("Professeur principal"));
        assert!(phrase_terminer(&m).contains("prennent fin"));
        let mut sans = m.clone();
        sans.droits_appliques = false;
        assert!(phrase_terminer(&sans).contains("Aucun droit"));
        assert!(phrase_annuler(&m).contains("Alex Martin"));
        assert_eq!(periode(jour(9, 1), None), "depuis le 01/09/2026");
    }

    fn type_mission(actif: bool, perimetres: &[&str]) -> TypeMissionDto {
        TypeMissionDto {
            id: Uuid::nil(),
            code: "referent".into(),
            libelle: "Référent".into(),
            description: None,
            perimetres_admis: perimetres.iter().map(|s| s.to_string()).collect(),
            cardinalite_max: None,
            annuelle: true,
            porte_un_role: false,
            visible_familles: false,
            visible_eleves: false,
            regle_eligibilite: "aucune".into(),
            effet_regle: "avertir".into(),
            proprietaire_socle: None,
            fourni: true,
            actif,
        }
    }

    #[test]
    fn seuls_les_types_actifs_aux_natures_choisissables_se_proposent() {
        let l = vec![
            type_mission(true, &["classe", "groupe"]),
            type_mission(false, &["classe"]),
            type_mission(true, &["eleves"]),
        ];
        assert_eq!(types_nommables(&l).len(), 1);
        assert_eq!(
            options_natures(&l[0]),
            vec![("classe".to_string(), "Classe".to_string())]
        );
    }

    #[test]
    fn la_nomination_exige_type_personne_et_cible() {
        let u = Uuid::from_u128(7).to_string();
        assert!(corps_nomination("", &u, "classe", &u).is_err());
        assert!(corps_nomination(&u, "", "classe", &u).is_err());
        assert!(corps_nomination(&u, &u, "groupe", &u).is_err());
        assert!(corps_nomination(&u, &u, "classe", "").is_err());
        let c = corps_nomination(&u, &u, "classe", &u).unwrap();
        assert_eq!(c.perimetres[0].nature, "classe");
        assert!(c.perimetres[0].cible_id.is_some());
        let e = corps_nomination(&u, &u, "etablissement", "").unwrap();
        assert!(e.perimetres[0].cible_id.is_none());
    }

    fn cand(n: u128, nom: &str) -> CandidatPpDto {
        CandidatPpDto {
            agent_id: Uuid::from_u128(n),
            agent: nom.into(),
        }
    }

    #[test]
    fn le_tableau_pp_se_lit_et_se_filtre() {
        let c = ClassePpDto {
            classe_id: Uuid::from_u128(1),
            classe: "6A".into(),
            professeurs_principaux: vec![cand(2, "Alex Martin")],
            candidats: vec![cand(2, "Alex Martin"), cand(3, "Sam Roy")],
        };
        assert_eq!(pp_en_cours(&c), "Alex Martin");
        let reste = candidats_pp(&c);
        assert_eq!(reste.len(), 1);
        assert_eq!(reste[0].agent, "Sam Roy");
        let mut vide = c.clone();
        vide.professeurs_principaux.clear();
        assert_eq!(pp_en_cours(&vide), "Aucun");
        assert_eq!(
            phrase_sans_pp(0),
            "Toutes les classes ont un professeur principal."
        );
        assert_eq!(
            phrase_sans_pp(1),
            "1 classe n'a pas de professeur principal."
        );
        assert_eq!(
            phrase_sans_pp(3),
            "3 classes n'ont pas de professeur principal."
        );
    }

    #[test]
    fn le_lot_ignore_les_classes_sans_choix() {
        let a = Uuid::from_u128(9).to_string();
        let choix = vec![(Uuid::from_u128(1), String::new()), (Uuid::from_u128(2), a)];
        let l = nominations_pp(&choix).unwrap();
        assert_eq!(l.nominations.len(), 1);
        assert_eq!(l.nominations[0].classe_id, Uuid::from_u128(2));
        assert!(nominations_pp(&[(Uuid::from_u128(1), String::new())]).is_err());
        assert!(nominations_pp(&[(Uuid::from_u128(1), "x".into())]).is_err());
    }

    #[test]
    fn la_reconduction_vise_l_annee_qui_suit_la_courante() {
        let an = |n: i32, courante: bool| AnneeScolaireDto {
            id: Uuid::from_u128(n as u128),
            libelle: format!("{n}-{}", n + 1),
            date_debut: NaiveDate::from_ymd_opt(n, 9, 1).unwrap(),
            date_fin: NaiveDate::from_ymd_opt(n + 1, 7, 5).unwrap(),
            courante,
        };
        let l = [
            an(2027, false),
            an(2025, false),
            an(2026, true),
            an(2028, false),
        ];
        let (s, c) = annees_reconduction(&l).unwrap();
        assert_eq!(
            (s.libelle.as_str(), c.libelle.as_str()),
            ("2026-2027", "2027-2028")
        );
        assert!(annees_reconduction(&l[1..3]).is_none());
    }

    #[test]
    fn la_simulation_se_dit_en_une_phrase() {
        let mut s = SimulationDto {
            eleves_supplementaires: 12,
            eleves_du_perimetre: 28,
            actions: vec![],
            du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            au: None,
            sans_effet_sur_les_droits: false,
            agent_sans_compte: false,
            avertissements: vec![],
        };
        assert!(phrase_simulation(&s).starts_with("Cette personne verra 12 élèves de plus, sur 28"));
        s.eleves_supplementaires = 0;
        assert!(phrase_simulation(&s).contains("aucun élève de plus"));
        s.sans_effet_sur_les_droits = true;
        assert!(phrase_simulation(&s).contains("aucun droit"));
    }

    #[test]
    fn une_raison_dit_pourquoi_et_jusqu_a_quand() {
        let r = RaisonAccesDto {
            origine: "intervention".into(),
            action: None,
            service_id: None,
            intervention_nature: Some("titulaire".into()),
            mission_id: None,
            mission_type_code: None,
            groupe_id: None,
            du: NaiveDate::from_ymd_opt(2026, 9, 1),
            au: None,
            lecture_seule: false,
        };
        assert_eq!(
            phrase_raison(&r),
            "Enseigne dans un cours de l'élève, depuis le 01/09/2026"
        );
    }

    #[test]
    fn confier_n_est_propose_qu_a_qui_le_serveur_l_accepte() {
        // Professeur, sur sa propre mission : le serveur refuserait la délégation.
        assert!(gestes_de_passage(true, false, false, true).is_empty());
        // Direction : transférer ET confier dans la liste de l'établissement.
        assert_eq!(gestes_de_passage(false, true, true, true), [true, false]);
        assert_eq!(gestes_de_passage(true, false, true, true), [false]);
        assert!(gestes_de_passage(false, true, true, false).is_empty());
    }
}
