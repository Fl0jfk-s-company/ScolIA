//! Logique d'écran pure du départ guidé d'un agent (socle 6, lot P11c, PRS-30 et PRS-31) : libellés, tons, lignes
//! du récapitulatif. Aucune règle métier : le serveur contrôle chaque étape (date, engagement, éléments à corriger).

use ent_types::personnels_depart::{DepartDto, RecapDepartDto};
use ent_web_ui::TonEtat;

/// Motifs de fin proposés (codes fermés du serveur, jamais de texte libre).
pub const MOTIFS: [(&str, &str); 13] = [
    ("fin_contrat", "Fin de contrat"),
    ("fin_periode_essai", "Fin de période d'essai"),
    ("demission", "Démission"),
    ("rupture_conventionnelle", "Rupture conventionnelle"),
    ("licenciement", "Licenciement"),
    ("abandon_de_poste", "Abandon de poste"),
    ("retraite", "Départ à la retraite"),
    ("mutation", "Mutation"),
    ("detachement", "Détachement"),
    ("fin_mission", "Fin de mission"),
    ("radiation", "Radiation"),
    ("deces", "Décès"),
    ("autre", "Autre motif"),
];

pub fn libelle_motif(code: &str) -> &'static str {
    MOTIFS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Motif inconnu")
}

/// Options du `<select>` : (valeur, libellé).
pub fn options_motifs() -> Vec<(String, String)> {
    MOTIFS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "planifie" => "Planifié",
        "execute" => "Exécuté",
        "annule" => "Annulé",
        _ => "Statut inconnu",
    }
}

pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "planifie" => TonEtat::Info,
        "execute" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_acces(acces: &str) -> &'static str {
    match acces {
        "ouvert" => "Accès au compte ouvert",
        "suspendu" => "Accès au compte suspendu",
        "ferme" => "Accès au compte fermé",
        "sans_compte" => "Pas de compte",
        _ => "Accès inconnu",
    }
}

/// Une ligne du récapitulatif : ce que le départ touche. `a_traiter` : l'élément reste ouvert (à reprendre).
#[derive(Clone, Debug, PartialEq)]
pub struct LigneRecap {
    pub libelle: &'static str,
    pub valeur: i64,
    pub a_traiter: bool,
}

pub fn lignes_recap(r: &RecapDepartDto) -> Vec<LigneRecap> {
    let ligne = |libelle, valeur: i64, a_traiter| LigneRecap {
        libelle,
        valeur,
        a_traiter: a_traiter && valeur > 0,
    };
    vec![
        ligne(
            "Interventions de services encore ouvertes",
            r.interventions,
            true,
        ),
        ligne("Missions encore ouvertes", r.missions, true),
        ligne(
            "Responsabilités de groupes",
            r.responsabilites_groupes,
            true,
        ),
        ligne("Équipes", r.equipes, true),
        ligne("Délégations en cours", r.delegations, true),
        ligne(
            "Services qui deviennent vacants (aucun autre intervenant)",
            r.services_sans_successeur,
            false,
        ),
        ligne("Contrats de paie à terminer", r.contrats_paie, true),
        ligne("Matériel et ouvrages à rendre", r.prets_a_rendre, true),
        ligne(
            "Badges d'accès à reprendre et désactiver",
            r.badges_a_desactiver,
            true,
        ),
        ligne("Conversations à confier", r.conversations, true),
    ]
}

/// Éléments qui commencent après le départ : le serveur refuse l'exécution tant qu'il en reste.
pub fn bloque_execution(d: &DepartDto) -> bool {
    d.recap.commencent_apres_depart > 0
}

/// L'écran propose d'exécuter ou d'annuler seulement un départ encore planifié.
pub fn est_planifie(d: &DepartDto) -> bool {
    d.statut == "planifie"
}

pub fn phrase_blocage(d: &DepartDto) -> Option<String> {
    let n = d.recap.commencent_apres_depart;
    (est_planifie(d) && n > 0).then(|| {
        format!(
            "{n} élément{} commence{} après le dernier jour : à corriger avant d'exécuter le départ.",
            if n > 1 { "s" } else { "" },
            if n > 1 { "nt" } else { "" }
        )
    })
}

pub fn phrase_execution(date: &str) -> String {
    format!(
        "Exécuter le départ au {date} ? L'engagement prend fin à cette date et l'accès au compte est fermé selon les règles de l'établissement."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use uuid::Uuid;

    fn depart(statut: &str, apres: i64) -> DepartDto {
        DepartDto {
            id: Uuid::nil(),
            agent_id: Uuid::nil(),
            engagement_id: Uuid::nil(),
            date_depart: NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            motif_fin: "mutation".into(),
            statut: statut.into(),
            recap: RecapDepartDto {
                interventions: 2,
                commencent_apres_depart: apres,
                acces: "ouvert".into(),
                ..Default::default()
            },
        }
    }

    #[test]
    fn chaque_motif_a_un_libelle_distinct() {
        let mut libelles: Vec<_> = MOTIFS.iter().map(|(c, _)| libelle_motif(c)).collect();
        libelles.sort_unstable();
        libelles.dedup();
        assert_eq!(libelles.len(), MOTIFS.len());
        assert_eq!(libelle_motif("inconnu"), "Motif inconnu");
        assert_eq!(options_motifs().len(), MOTIFS.len());
    }

    #[test]
    fn statuts_et_acces_ont_un_libelle() {
        assert_eq!(libelle_statut("planifie"), "Planifié");
        assert_eq!(libelle_statut("x"), "Statut inconnu");
        assert_eq!(ton_statut("execute"), TonEtat::Ok);
        assert_eq!(libelle_acces("sans_compte"), "Pas de compte");
    }

    #[test]
    fn le_recapitulatif_signale_ce_qui_reste_ouvert() {
        let l = lignes_recap(&depart("planifie", 0).recap);
        assert_eq!(l.len(), 10);
        assert!(l[0].a_traiter && l[0].valeur == 2);
        assert!(!l[1].a_traiter);
        // Les services vacants sont une information, pas une action demandée ici.
        let mut r = depart("planifie", 0).recap;
        r.services_sans_successeur = 3;
        r.badges_a_desactiver = 1;
        assert!(!lignes_recap(&r)[5].a_traiter);
        assert!(lignes_recap(&r)[8].a_traiter);
    }

    #[test]
    fn un_element_apres_le_depart_bloque_l_execution() {
        assert!(bloque_execution(&depart("planifie", 1)));
        assert!(!bloque_execution(&depart("planifie", 0)));
        assert!(phrase_blocage(&depart("planifie", 1))
            .unwrap()
            .contains("1 élément commence"));
        assert!(phrase_blocage(&depart("planifie", 2))
            .unwrap()
            .contains("2 éléments commencent"));
        assert!(phrase_blocage(&depart("execute", 2)).is_none());
        assert!(phrase_blocage(&depart("planifie", 0)).is_none());
    }

    #[test]
    fn seul_un_depart_planifie_se_modifie() {
        assert!(est_planifie(&depart("planifie", 0)));
        assert!(!est_planifie(&depart("execute", 0)));
        assert!(!est_planifie(&depart("annule", 0)));
        assert!(phrase_execution("31/12/2026").contains("31/12/2026"));
    }
}
