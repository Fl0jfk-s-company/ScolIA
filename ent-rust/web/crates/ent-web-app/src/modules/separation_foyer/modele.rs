//! Logique pure de l'assistant de séparation : de la saisie au corps envoyé. Le serveur décide de tout le reste.

use ent_types::dossier_foyers::AdresseSaisie;
use ent_types::dossier_separation::{
    CourrielParentBody, NouveauFoyerSepareBody, PayeurSepareBody, PayeursSeparesBody,
    ResidenceSepareeBody, SeparationBody,
};
use uuid::Uuid;

use crate::modules::situation_familiale::modele::{date_obligatoire, residence, SaisieResidence};

/// Foyers neufs proposés (le foyer actuel porte le numéro 0).
pub const NOUVEAUX: usize = 3;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieAdresse {
    pub numero: String,
    pub voie: String,
    pub complement: String,
    pub code_postal: String,
    pub commune: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieEnfant {
    pub eleve: Uuid,
    pub nom: String,
    /// `principale`, `alternee` ou `inchangee`.
    pub mode: String,
    pub foyer: String,
    pub autre_foyer: String,
    pub rythme: String,
    pub reference: String,
    pub bascule: String,
    pub semaine: String,
    pub cycle: String,
    pub jours: String,
    pub fondement: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisiePayeur {
    pub lien: Uuid,
    pub part: String,
    pub seul: bool,
    pub part_initiale: String,
    pub seul_initial: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saisie {
    pub date_effet: String,
    pub restants: SaisieAdresse,
    pub nouveaux: [SaisieAdresse; NOUVEAUX],
    /// `(personne, numéro du foyer)`.
    pub membres: Vec<(Uuid, String)>,
    pub courriels: Vec<(Uuid, String)>,
    pub enfants: Vec<SaisieEnfant>,
    pub payeurs: Vec<(Uuid, Vec<SaisiePayeur>)>,
}

fn non_vide(s: &str) -> Option<String> {
    let v = s.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// Adresse en France ; `None` si rien n'est saisi.
pub fn adresse(s: &SaisieAdresse) -> Result<Option<AdresseSaisie>, String> {
    if [
        &s.numero,
        &s.voie,
        &s.complement,
        &s.code_postal,
        &s.commune,
    ]
    .iter()
    .all(|c| c.trim().is_empty())
    {
        return Ok(None);
    }
    if s.voie.trim().is_empty() || s.code_postal.trim().is_empty() || s.commune.trim().is_empty() {
        return Err("Adresse : indiquez la voie, le code postal et la commune.".into());
    }
    Ok(Some(AdresseSaisie {
        numero: non_vide(&s.numero),
        voie: non_vide(&s.voie),
        complement_1: non_vide(&s.complement),
        code_postal: non_vide(&s.code_postal),
        commune_libelle: non_vide(&s.commune),
        ..Default::default()
    }))
}

pub fn corps(s: &Saisie) -> Result<SeparationBody, String> {
    let choisi = |personne_foyer: &str| personne_foyer.parse::<usize>().unwrap_or(0);
    let utilises: Vec<usize> = (1..=NOUVEAUX)
        .filter(|n| s.membres.iter().any(|(_, f)| choisi(f) == *n))
        .collect();
    if utilises.is_empty() {
        return Err("Envoyez au moins une personne dans un nouveau foyer.".into());
    }
    // Numéro saisi → numéro envoyé (les foyers sans personne sont sautés).
    let rang = |saisi: &str| -> Result<u8, String> {
        let n: usize = saisi
            .parse()
            .map_err(|_| "Choisissez le foyer de résidence.".to_string())?;
        if n == 0 {
            return Ok(0);
        }
        utilises
            .iter()
            .position(|u| *u == n)
            .and_then(|i| u8::try_from(i + 1).ok())
            .ok_or_else(|| format!("Le nouveau foyer {n} ne reçoit personne."))
    };
    let mut nouveaux = Vec::new();
    for n in &utilises {
        nouveaux.push(NouveauFoyerSepareBody {
            libelle: None,
            personnes: s
                .membres
                .iter()
                .filter(|(_, f)| choisi(f) == *n)
                .map(|(p, _)| *p)
                .collect(),
            adresse: adresse(&s.nouveaux[*n - 1])?,
        });
    }
    let mut residences = Vec::new();
    for e in &s.enfants {
        let mut r = ResidenceSepareeBody {
            eleve_id: e.eleve,
            mode: e.mode.clone(),
            foyer: 0,
            autre_foyer: None,
            rythme: None,
            fondement: e.fondement.clone(),
        };
        match e.mode.as_str() {
            "inchangee" => {}
            "principale" => r.foyer = rang(&e.foyer)?,
            "alternee" => {
                r.foyer = rang(&e.foyer)?;
                let autre = rang(&e.autre_foyer)?;
                if autre == r.foyer {
                    return Err(format!("{} : choisissez deux foyers différents.", e.nom));
                }
                r.autre_foyer = Some(autre);
                // Même lecture du rythme que la saisie d'une résidence.
                let lu = residence(&SaisieResidence {
                    foyer: Uuid::nil().to_string(),
                    mode: "alternee".into(),
                    du: "2000-01-01".into(),
                    au: String::new(),
                    fondement: "declaration".into(),
                    motif_temporaire: String::new(),
                    rythme: e.rythme.clone(),
                    cycle: if e.rythme == "semaines" {
                        "2".into()
                    } else {
                        e.cycle.clone()
                    },
                    rang: e.semaine.clone(),
                    reference: e.reference.clone(),
                    bascule: e.bascule.clone(),
                    jours: e.jours.clone(),
                })?;
                r.rythme = lu.rythme;
            }
            _ => return Err(format!("{} : indiquez la résidence.", e.nom)),
        }
        if r.mode != "inchangee" && r.fondement.is_empty() {
            return Err(format!("{} : choisissez le fondement.", e.nom));
        }
        residences.push(r);
    }
    let mut payeurs = Vec::new();
    for (eleve, liens) in &s.payeurs {
        if liens
            .iter()
            .all(|l| l.part.trim() == l.part_initiale && l.seul == l.seul_initial)
        {
            continue;
        }
        let mut liste = Vec::new();
        for l in liens.iter().filter(|l| !l.part.trim().is_empty()) {
            let part: i16 = l
                .part
                .trim()
                .parse()
                .map_err(|_| "Part de paiement : un nombre de 1 à 100.".to_string())?;
            liste.push(PayeurSepareBody {
                lien_id: l.lien,
                part,
                seul: (l.seul != l.seul_initial).then_some(l.seul),
            });
        }
        if liste.iter().map(|p| i32::from(p.part)).sum::<i32>() != 100 {
            return Err("Les parts des payeurs d'un enfant doivent faire 100 %.".into());
        }
        payeurs.push(PayeursSeparesBody {
            eleve_id: *eleve,
            payeurs: liste,
        });
    }
    Ok(SeparationBody {
        date_effet: match non_vide(&s.date_effet) {
            None => None,
            Some(d) => Some(date_obligatoire(&d, "la date d'effet")?),
        },
        adresse_restants: adresse(&s.restants)?,
        nouveaux,
        courriels: s
            .courriels
            .iter()
            .filter(|(_, c)| !c.trim().is_empty())
            .map(|(p, c)| CourrielParentBody {
                personne_id: *p,
                courriel: c.trim().to_string(),
            })
            .collect(),
        residences,
        payeurs,
        apercu: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> Saisie {
        let parent = Uuid::from_u128(1);
        Saisie {
            membres: vec![(parent, "2".into()), (Uuid::from_u128(2), "0".into())],
            enfants: vec![SaisieEnfant {
                eleve: Uuid::from_u128(3),
                nom: "Ana".into(),
                mode: "principale".into(),
                foyer: "2".into(),
                fondement: "accord_parents".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn les_foyers_vides_sont_sautes() {
        let b = corps(&saisie()).unwrap();
        assert_eq!(b.nouveaux.len(), 1);
        assert_eq!(b.residences[0].foyer, 1);
        assert!(b.apercu);
        assert!(b.payeurs.is_empty());
    }

    #[test]
    fn personne_ne_part_ou_parts_fausses() {
        let mut s = saisie();
        s.membres[0].1 = "0".into();
        assert!(corps(&s).is_err());
        let mut s = saisie();
        s.payeurs = vec![(
            Uuid::from_u128(3),
            vec![SaisiePayeur {
                lien: Uuid::from_u128(4),
                part: "60".into(),
                part_initiale: "100".into(),
                ..Default::default()
            }],
        )];
        assert!(corps(&s).is_err());
    }
}
