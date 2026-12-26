//! Valeur d'une case de la grille de compétences : une seule liste déroulante par case.
//! `""` vide, `n:<niveau>` positionné, `ne` non évalué, `nv:<motif>` non évaluable.

use ent_types::competences::EchelleDto;
use ent_types::competences_suivi::{
    CaseCompetenceDto, GrilleCompetencesDto, SaisieCaseDto, MOTIFS_NON_EVALUABLE,
};
use std::collections::HashMap;
use uuid::Uuid;

/// Au-delà, l'écran avertit (lisibilité et charge).
pub const ELEMENTS_CONSEILLES: usize = 8;

pub fn valeur(c: &CaseCompetenceDto) -> String {
    match (c.statut.as_deref(), c.niveau_code.as_deref()) {
        (Some("positionne"), Some(n)) => format!("n:{n}"),
        (Some("non_evalue"), _) => "ne".to_string(),
        // Le motif interne n'est pas rendu par la grille : la valeur « autre » le conserve tant qu'on ne la change pas.
        (Some("non_evaluable"), _) => "nv:autre".to_string(),
        _ => String::new(),
    }
}

fn libelle_motif(m: &str) -> &'static str {
    match m {
        "allophone_premiere_annee" => "allophone, première année",
        "adaptation_dispositif" => "adaptation du dispositif",
        _ => "autre motif",
    }
}

pub fn options_case(echelle: Option<&EchelleDto>) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), "—".to_string())];
    if let Some(e) = echelle {
        let mut n: Vec<_> = e.niveaux.iter().collect();
        n.sort_by_key(|x| x.rang);
        v.extend(
            n.into_iter()
                .map(|x| (format!("n:{}", x.code), x.libelle.clone())),
        );
    }
    v.push(("ne".to_string(), "Non évalué".to_string()));
    v.extend(MOTIFS_NON_EVALUABLE.iter().map(|m| {
        (
            format!("nv:{m}"),
            format!("Non évaluable : {}", libelle_motif(m)),
        )
    }));
    v
}

fn saisie(eleve_id: Uuid, element_id: Uuid, v: &str) -> SaisieCaseDto {
    let (statut, niveau, motif) = if let Some(n) = v.strip_prefix("n:") {
        (Some("positionne"), Some(n), None)
    } else if let Some(m) = v.strip_prefix("nv:") {
        (Some("non_evaluable"), None, Some(m))
    } else if v == "ne" {
        (Some("non_evalue"), None, None)
    } else {
        (None, None, None)
    };
    SaisieCaseDto {
        eleve_id,
        element_id,
        statut: statut.map(str::to_string),
        niveau: niveau.map(str::to_string),
        motif: motif.map(str::to_string),
    }
}

/// Seules les cases modifiées partent au serveur.
pub fn modifications(
    g: &GrilleCompetencesDto,
    saisi: &HashMap<(Uuid, Uuid), String>,
) -> Vec<SaisieCaseDto> {
    let mut v = Vec::new();
    for l in &g.eleves {
        for c in &l.cases {
            if let Some(nouveau) = saisi.get(&(l.eleve_id, c.element_id)) {
                if *nouveau != valeur(c) {
                    v.push(saisie(l.eleve_id, c.element_id, nouveau));
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::competences_suivi::LigneCompetencesDto;

    #[test]
    fn seules_les_cases_changees_partent_et_une_case_videe_s_annule() {
        let (eleve, e1, e2) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let case = |element_id, statut: &str, niveau: Option<&str>| CaseCompetenceDto {
            element_id,
            echelle_code: "maitrise".into(),
            statut: Some(statut.into()),
            niveau_code: niveau.map(str::to_string),
        };
        let g = GrilleCompetencesDto {
            evaluation_id: Uuid::from_u128(4),
            cours_id: Uuid::from_u128(4),
            titre: "C".into(),
            date: Default::default(),
            peut_saisir: true,
            elements: vec![],
            disponibles: vec![],
            eleves: vec![LigneCompetencesDto {
                eleve_id: eleve,
                nom: "N".into(),
                prenom: "P".into(),
                empeche: None,
                saisie_ouverte: true,
                cases: vec![
                    case(e1, "positionne", Some("fragile")),
                    case(e2, "non_evalue", None),
                ],
            }],
        };
        let mut s = HashMap::new();
        s.insert((eleve, e1), "n:fragile".to_string());
        assert!(modifications(&g, &s).is_empty());
        s.insert((eleve, e1), String::new());
        s.insert((eleve, e2), "nv:adaptation_dispositif".to_string());
        let m = modifications(&g, &s);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].statut, None);
        assert_eq!(m[1].motif.as_deref(), Some("adaptation_dispositif"));
    }
}
