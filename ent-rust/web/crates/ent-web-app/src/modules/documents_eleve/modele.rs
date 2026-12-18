//! Logique d'écran pure des documents d'un élève (sans Leptos ni réseau), testée en natif. Le serveur décide de tout
//! (droit d'émettre, droit du domaine, destinataires valables à la date du jour) ; ces fonctions préparent libellés et
//! choix.

use ent_types::documents_coffre::{DestinataireDto, DestinatairePossibleDto, LigneRegistreDto};
use ent_web_ui::TonEtat;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "emis" => "Émis",
        "annule" => "Annulé",
        "remplace" => "Remplacé",
        "brouillon" => "Brouillon",
        _ => "Autre état",
    }
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "emis" => TonEtat::Ok,
        "annule" => TonEtat::Mal,
        "remplace" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Seul un document émis se met à disposition (le serveur refuse le reste).
pub fn peut_mettre_a_disposition(l: &LigneRegistreDto) -> bool {
    l.etat == "emis"
}

/// Du plus récent au plus ancien.
pub fn trier(mut l: Vec<LigneRegistreDto>) -> Vec<LigneRegistreDto> {
    l.sort_by_key(|x| std::cmp::Reverse(x.cree_le));
    l
}

pub fn phrase_compte(n: usize) -> String {
    match n {
        0 => "Aucun document émis".to_string(),
        1 => "1 document émis".to_string(),
        n => format!("{n} documents émis"),
    }
}

/// Titre affiché : le titre neutre servi est signalé, jamais déguisé en vrai titre.
pub fn titre(l: &LigneRegistreDto) -> String {
    let base = match l
        .numero_affiche
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        Some(n) => format!("{} ({n})", l.titre),
        None => l.titre.clone(),
    };
    if l.titre_neutre_servi {
        format!("{base} — titre masqué")
    } else {
        base
    }
}

/// Options du choix de destinataire : la valeur est le rang dans la liste (jamais un identifiant saisi).
pub fn options_destinataires(l: &[DestinatairePossibleDto]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir un destinataire".to_string()))
        .chain(
            l.iter()
                .enumerate()
                .map(|(i, d)| (i.to_string(), libelle_destinataire(d))),
        )
        .collect()
}

pub fn libelle_destinataire(d: &DestinatairePossibleDto) -> String {
    let genre = match d.destinataire {
        DestinataireDto::Personne(_) => "responsable",
        DestinataireDto::Eleve(_) => "élève",
        DestinataireDto::Agent(_) => "agent",
    };
    if d.au_coffre {
        format!("{} ({genre})", d.libelle)
    } else {
        format!(
            "{} ({genre}, sans compte : rien dans son coffre)",
            d.libelle
        )
    }
}

/// Le destinataire choisi à partir du rang saisi ; un rang hors liste ne donne rien.
pub fn choisir(
    rang: &str,
    l: &[DestinatairePossibleDto],
) -> Result<DestinatairePossibleDto, String> {
    rang.trim()
        .parse::<usize>()
        .ok()
        .and_then(|i| l.get(i))
        .cloned()
        .ok_or_else(|| "Choisissez un destinataire.".to_string())
}

pub fn phrase_mise_a_disposition(d: &DestinatairePossibleDto) -> String {
    if d.au_coffre {
        format!("Document mis à disposition de {}.", d.libelle)
    } else {
        format!(
            "Document enregistré pour {}, mais cette personne n'a pas de compte : elle ne le verra pas dans son coffre.",
            d.libelle
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    fn ligne(jour: u32, etat: &str, neutre: bool) -> LigneRegistreDto {
        LigneRegistreDto {
            document_id: Uuid::from_u128(jour as u128),
            nature_code: "eleve.certificat_scolarite".into(),
            numero_affiche: Some("2026-0042".into()),
            etat: etat.into(),
            titre: "Certificat".into(),
            titre_neutre_servi: neutre,
            sensibilite: "C2".into(),
            eleve_id: None,
            version_courante: 1,
            cree_le: Utc.with_ymd_and_hms(2026, 9, jour, 8, 0, 0).unwrap(),
        }
    }

    fn dest(genre: &str, compte: bool) -> DestinatairePossibleDto {
        let id = Uuid::from_u128(1);
        DestinatairePossibleDto {
            destinataire: match genre {
                "eleve" => DestinataireDto::Eleve(id),
                _ => DestinataireDto::Personne(id),
            },
            libelle: "Mme Durand".into(),
            au_coffre: compte,
        }
    }

    #[test]
    fn seul_un_document_emis_se_met_a_disposition() {
        assert!(peut_mettre_a_disposition(&ligne(1, "emis", false)));
        assert!(!peut_mettre_a_disposition(&ligne(1, "annule", false)));
        assert!(!peut_mettre_a_disposition(&ligne(1, "remplace", false)));
        assert_eq!(libelle_etat("annule"), "Annulé");
        assert_eq!(ton_etat("emis"), TonEtat::Ok);
        assert_eq!(ton_etat("zzz"), TonEtat::Neutre);
    }

    #[test]
    fn le_titre_neutre_est_signale() {
        assert_eq!(titre(&ligne(1, "emis", false)), "Certificat (2026-0042)");
        assert_eq!(
            titre(&ligne(1, "emis", true)),
            "Certificat (2026-0042) — titre masqué"
        );
    }

    #[test]
    fn le_tri_met_le_plus_recent_d_abord_et_le_compte_accorde() {
        let l = trier(vec![
            ligne(1, "emis", false),
            ligne(9, "emis", false),
            ligne(5, "emis", false),
        ]);
        assert_eq!(
            l.iter()
                .map(|x| x.document_id.as_u128())
                .collect::<Vec<_>>(),
            vec![9, 5, 1]
        );
        assert_eq!(phrase_compte(0), "Aucun document émis");
        assert_eq!(phrase_compte(1), "1 document émis");
        assert_eq!(phrase_compte(3), "3 documents émis");
    }

    #[test]
    fn les_destinataires_se_choisissent_par_rang() {
        let l = vec![dest("personne", true), dest("eleve", false)];
        let o = options_destinataires(&l);
        assert_eq!(o[0].0, "");
        assert_eq!(
            o[1],
            ("0".to_string(), "Mme Durand (responsable)".to_string())
        );
        assert_eq!(
            o[2].1,
            "Mme Durand (élève, sans compte : rien dans son coffre)"
        );
        assert!(matches!(
            choisir(" 1 ", &l).unwrap().destinataire,
            DestinataireDto::Eleve(_)
        ));
        assert!(choisir("", &l).is_err());
        assert!(choisir("7", &l).is_err());
        assert!(choisir("x", &l).is_err());
    }

    #[test]
    fn la_phrase_previent_quand_le_destinataire_n_a_pas_de_compte() {
        assert_eq!(
            phrase_mise_a_disposition(&dest("personne", true)),
            "Document mis à disposition de Mme Durand."
        );
        assert!(phrase_mise_a_disposition(&dest("personne", false)).contains("n'a pas de compte"));
    }
}
