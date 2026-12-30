//! Logique d'écran pure de l'organisation d'une épreuve (socle 38, EX3 et EX4) : salles, placement, contrôle du plan,
//! surveillances, convocations. Le serveur reste l'autorité (capacités, conflits, droits) ; ici, libellés, regroupements
//! et contrôles de saisie.

use chrono::{DateTime, Utc};
use ent_types::examens::{
    ControleDto, ConvocationDto, DemandePropositionDto, DeplacerPlaceDto, MaSurveillanceDto,
    ModifSalleDto, NouvelErratumDto, NouvelleSalleDto, NouvelleSurveillanceDto, PlaceExamenDto,
    ProblemeDto, SalleEpreuveDto, ERRATUM_TEXTE_MAX, PROBLEMES_CONTROLE, ROLES_SURVEILLANCE,
};
use uuid::Uuid;

pub fn options_role() -> Vec<(String, String)> {
    ROLES_SURVEILLANCE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn libelle_role(code: &str) -> String {
    ROLES_SURVEILLANCE
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| "Rôle".to_string(), |(_, l)| l.to_string())
}

pub fn libelle_probleme(code: &str) -> String {
    PROBLEMES_CONTROLE
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| "Point à vérifier".to_string(), |(_, l)| l.to_string())
}

/// Problèmes du contrôle regroupés par code, avec leur nombre : « Un candidat n'a pas de place (3) ».
pub fn resume_controle(c: &ControleDto) -> Vec<String> {
    let mut v: Vec<(&str, usize)> = Vec::new();
    for p in &c.problemes {
        match v.iter_mut().find(|(code, _)| *code == p.code) {
            Some((_, n)) => *n += 1,
            None => v.push((p.code.as_str(), 1)),
        }
    }
    v.into_iter()
        .map(|(code, n)| {
            if n > 1 {
                format!("{} ({n})", libelle_probleme(code))
            } else {
                libelle_probleme(code)
            }
        })
        .collect()
}

/// Un contrôle est « prêt » seulement si le serveur le dit **et** n'a listé aucun problème (jamais l'un sans l'autre).
pub fn est_pret(c: &ControleDto) -> bool {
    c.pret && c.problemes.is_empty()
}

/// Nom de salle d'un problème, pour le lecteur d'écran.
pub fn salle_du_probleme<'a>(p: &ProblemeDto, salles: &'a [SalleEpreuveDto]) -> Option<&'a str> {
    let id = p.salle_epreuve_id?;
    salles
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.libelle.as_str())
}

/// Places d'une salle, triées par numéro de table.
pub fn places_de_salle(places: &[PlaceExamenDto], salle: Uuid) -> Vec<&PlaceExamenDto> {
    let mut v: Vec<&PlaceExamenDto> = places
        .iter()
        .filter(|p| p.salle_epreuve_id == salle)
        .collect();
    v.sort_by_key(|p| p.numero_table);
    v
}

/// « 12 places sur 15 » ; une capacité dépassée est dite en toutes lettres.
pub fn remplissage(s: &SalleEpreuveDto) -> String {
    if s.places > i64::from(s.capacite_utile) {
        format!(
            "{} places pour {} : capacité dépassée",
            s.places, s.capacite_utile
        )
    } else {
        format!("{} place(s) sur {}", s.places, s.capacite_utile)
    }
}

/// Phrase lue pour une place : « Granger Hermione, salle B12, table 4, place verrouillée ».
pub fn phrase_place(p: &PlaceExamenDto) -> String {
    format!(
        "{} {}, {}, table {}{}",
        p.nom,
        p.prenom,
        p.salle,
        p.numero_table,
        if p.verrouillee {
            ", place verrouillée"
        } else {
            ""
        }
    )
}

pub fn valider_salle(
    salle_id: &str,
    capacite: &str,
    a_part: bool,
    responsable: &str,
) -> Result<NouvelleSalleDto, String> {
    let salle_id: Uuid = salle_id
        .parse()
        .map_err(|_| "Choisissez une salle.".to_string())?;
    let capacite_utile = if capacite.trim().is_empty() {
        None
    } else {
        Some(capacite_saisie(capacite)?)
    };
    Ok(NouvelleSalleDto {
        salle_id,
        capacite_utile,
        a_part,
        responsable_user_id: responsable_saisi(responsable)?,
    })
}

fn capacite_saisie(c: &str) -> Result<i16, String> {
    let n: i16 = c
        .trim()
        .parse()
        .map_err(|_| "Capacité : nombre entier attendu.".to_string())?;
    if !(1..=500).contains(&n) {
        return Err("La capacité d'examen va de 1 à 500 places.".to_string());
    }
    Ok(n)
}

fn responsable_saisi(r: &str) -> Result<Option<Uuid>, String> {
    if r.trim().is_empty() {
        return Ok(None);
    }
    r.parse()
        .map(Some)
        .map_err(|_| "Responsable non reconnu.".to_string())
}

pub fn valider_modif_salle(
    capacite: &str,
    responsable: &str,
    fin: Option<DateTime<Utc>>,
) -> Result<ModifSalleDto, String> {
    Ok(ModifSalleDto {
        capacite_utile: capacite_saisie(capacite)?,
        responsable_user_id: responsable_saisi(responsable)?,
        fin_prevue: fin,
    })
}

pub fn valider_deplacement(salle: &str, table: &str) -> Result<DeplacerPlaceDto, String> {
    let salle_epreuve_id: Uuid = salle
        .parse()
        .map_err(|_| "Choisissez la salle d'arrivée.".to_string())?;
    let numero_table: i16 = table
        .trim()
        .parse()
        .map_err(|_| "Table : nombre entier attendu.".to_string())?;
    if numero_table < 1 {
        return Err("Le numéro de table commence à 1.".to_string());
    }
    Ok(DeplacerPlaceDto {
        salle_epreuve_id,
        numero_table,
    })
}

pub fn valider_surveillance(user: &str, role: &str) -> Result<NouvelleSurveillanceDto, String> {
    let user_id: Uuid = user
        .parse()
        .map_err(|_| "Choisissez une personne.".to_string())?;
    if !ROLES_SURVEILLANCE.iter().any(|(c, _)| *c == role) {
        return Err("Choisissez un rôle.".to_string());
    }
    Ok(NouvelleSurveillanceDto {
        user_id,
        role: role.to_string(),
    })
}

/// Erratum : de 1 à 600 caractères, rogné (comme le serveur).
pub fn valider_erratum(texte: &str) -> Result<NouvelErratumDto, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Err("Rédigez l'erratum.".to_string());
    }
    if t.chars().count() > ERRATUM_TEXTE_MAX {
        return Err(format!("{ERRATUM_TEXTE_MAX} caractères au plus."));
    }
    Ok(NouvelErratumDto {
        texte: t.to_string(),
    })
}

/// « 3 lus sur 4 », ou « non lu » quand personne n'est encore affecté ; la gestion voit le suivi, jamais qui n'a pas lu.
pub fn suivi_lecture(nb_lus: Option<i64>, nb_attendus: Option<i64>) -> String {
    match (nb_lus, nb_attendus) {
        (Some(_), Some(0)) => "Aucune personne affectée à l'épreuve.".to_string(),
        (Some(l), Some(a)) => format!("{l} lu(s) sur {a}"),
        _ => String::new(),
    }
}

/// Proposition équitable : 1 à 10 par salle, au plus 200 personnes (comme le serveur).
pub fn valider_proposition(
    pool: Vec<Uuid>,
    par_salle: &str,
) -> Result<DemandePropositionDto, String> {
    if pool.is_empty() {
        return Err("Cochez au moins une personne parmi lesquelles choisir.".to_string());
    }
    if pool.len() > 200 {
        return Err("200 personnes au plus.".to_string());
    }
    let n: i16 = par_salle
        .trim()
        .parse()
        .map_err(|_| "Surveillants par salle : nombre entier attendu.".to_string())?;
    if !(1..=10).contains(&n) {
        return Err("De 1 à 10 surveillants par salle.".to_string());
    }
    Ok(DemandePropositionDto { pool, par_salle: n })
}

/// Surveillances à venir d'abord (par début), les passées ensuite.
pub fn trier_mes_surveillances(
    l: &[MaSurveillanceDto],
    maintenant: DateTime<Utc>,
) -> Vec<&MaSurveillanceDto> {
    let mut v: Vec<&MaSurveillanceDto> = l.iter().collect();
    v.sort_by_key(|s| (s.fin < maintenant, s.debut));
    v
}

/// Convocations à venir d'abord, par début.
pub fn trier_convocations(l: &[ConvocationDto]) -> Vec<&ConvocationDto> {
    let mut v: Vec<&ConvocationDto> = l.iter().collect();
    v.sort_by_key(|c| c.debut);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn salle(places: i64, cap: i16) -> SalleEpreuveDto {
        SalleEpreuveDto {
            id: Uuid::from_u128(1),
            salle_id: Uuid::from_u128(2),
            libelle: "B12".into(),
            capacite_utile: cap,
            a_part: false,
            responsable_user_id: None,
            fin_prevue: Utc.with_ymd_and_hms(2027, 6, 17, 10, 0, 0).unwrap(),
            places,
        }
    }

    fn pb(code: &str) -> ProblemeDto {
        ProblemeDto {
            code: code.into(),
            candidat_id: None,
            salle_epreuve_id: None,
        }
    }

    #[test]
    fn le_controle_regroupe_les_problemes_et_ne_dit_pret_que_sans_probleme() {
        let c = ControleDto {
            pret: false,
            problemes: vec![
                pb("candidat_sans_place"),
                pb("candidat_sans_place"),
                pb("salle_sans_responsable"),
            ],
        };
        let r = resume_controle(&c);
        assert_eq!(r.len(), 2);
        assert!(r[0].ends_with("(2)"), "{r:?}");
        assert!(!est_pret(&c));
        // Un serveur qui dirait « prêt » avec des problèmes listés n'est pas cru.
        let incoherent = ControleDto { pret: true, ..c };
        assert!(!est_pret(&incoherent));
        assert!(est_pret(&ControleDto {
            pret: true,
            problemes: vec![]
        }));
        // Code inconnu : libellé neutre, jamais le code brut.
        assert!(!libelle_probleme("zzz").contains("zzz"));
    }

    #[test]
    fn remplissage_dit_la_capacite_depassee() {
        assert_eq!(remplissage(&salle(12, 15)), "12 place(s) sur 15");
        assert!(remplissage(&salle(16, 15)).contains("capacité dépassée"));
    }

    #[test]
    fn places_triees_par_table_et_phrase_lue() {
        let mk = |t: i16, v: bool| PlaceExamenDto {
            candidat_id: Uuid::from_u128(u128::from(t.unsigned_abs())),
            eleve_id: Uuid::nil(),
            nom: "Granger".into(),
            prenom: "Hermione".into(),
            salle_epreuve_id: Uuid::from_u128(1),
            salle: "B12".into(),
            numero_table: t,
            verrouillee: v,
        };
        let l = vec![mk(3, false), mk(1, true), mk(2, false)];
        let v = places_de_salle(&l, Uuid::from_u128(1));
        assert_eq!(
            v.iter().map(|p| p.numero_table).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert!(places_de_salle(&l, Uuid::from_u128(9)).is_empty());
        assert!(phrase_place(&l[1]).ends_with("place verrouillée"));
        assert!(!phrase_place(&l[0]).contains("verrouillée"));
    }

    #[test]
    fn salle_et_deplacement_sont_controles() {
        let id = Uuid::from_u128(5).to_string();
        assert!(valider_salle("", "", false, "").is_err());
        assert_eq!(
            valider_salle(&id, "", true, "").unwrap().capacite_utile,
            None
        );
        assert_eq!(
            valider_salle(&id, "20", false, "").unwrap().capacite_utile,
            Some(20)
        );
        assert!(valider_salle(&id, "0", false, "").is_err());
        assert!(valider_salle(&id, "501", false, "").is_err());
        assert!(valider_salle(&id, "x", false, "").is_err());
        assert!(valider_salle(&id, "", false, "pas-un-uuid").is_err());
        assert!(valider_modif_salle("12", &id, None)
            .unwrap()
            .responsable_user_id
            .is_some());
        assert!(valider_deplacement(&id, "0").is_err());
        assert!(valider_deplacement("", "3").is_err());
        assert_eq!(valider_deplacement(&id, " 3 ").unwrap().numero_table, 3);
    }

    #[test]
    fn surveillance_et_proposition_sont_bornees() {
        let id = Uuid::from_u128(5).to_string();
        assert!(valider_surveillance(&id, "surveillant").is_ok());
        assert!(valider_surveillance(&id, "chef").is_err());
        assert!(valider_surveillance("", "lecteur").is_err());
        let pool = vec![Uuid::from_u128(1)];
        assert!(valider_proposition(vec![], "2").is_err());
        assert!(valider_proposition(pool.clone(), "0").is_err());
        assert!(valider_proposition(pool.clone(), "11").is_err());
        assert_eq!(valider_proposition(pool, "2").unwrap().par_salle, 2);
        let trop: Vec<Uuid> = (0..201).map(Uuid::from_u128).collect();
        assert!(valider_proposition(trop, "2").is_err());
    }

    #[test]
    fn erratum_borne_et_suivi_de_lecture() {
        assert!(valider_erratum("   ").is_err());
        assert!(valider_erratum(&"x".repeat(601)).is_err());
        assert_eq!(
            valider_erratum("  Question 3 : lire 12.  ").unwrap().texte,
            "Question 3 : lire 12."
        );
        assert_eq!(suivi_lecture(Some(3), Some(4)), "3 lu(s) sur 4");
        assert_eq!(
            suivi_lecture(Some(0), Some(0)),
            "Aucune personne affectée à l'épreuve."
        );
        assert_eq!(suivi_lecture(None, None), "");
    }

    #[test]
    fn mes_surveillances_a_venir_d_abord() {
        let mk = |h: u32| MaSurveillanceDto {
            salle_epreuve_id: None,
            id: Uuid::nil(),
            epreuve_id: Uuid::nil(),
            libelle_epreuve: format!("E{h}"),
            salle: "B12".into(),
            role: "surveillant".into(),
            debut: Utc.with_ymd_and_hms(2027, 6, 17, h, 0, 0).unwrap(),
            echange_demande: false,
            fin: Utc.with_ymd_and_hms(2027, 6, 17, h + 1, 0, 0).unwrap(),
        };
        let l = vec![mk(8), mk(14), mk(10)];
        let now = Utc.with_ymd_and_hms(2027, 6, 17, 9, 30, 0).unwrap();
        let v: Vec<&str> = trier_mes_surveillances(&l, now)
            .iter()
            .map(|s| s.libelle_epreuve.as_str())
            .collect();
        assert_eq!(v, ["E10", "E14", "E8"]);
        assert_eq!(libelle_role("lecteur"), "Lecteur");
    }
}
