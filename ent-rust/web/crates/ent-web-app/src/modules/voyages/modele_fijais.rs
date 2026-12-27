//! Honorabilité des accompagnateurs (FIJAIS) : libellés, gestes proposés selon l'état et saisie. **Aucune règle métier** :
//! qui est à contrôler, J-3, blocage de `prête`, dérogation : serveur. Le résultat du contrôle n'existe pas à l'écran (le
//! serveur ne le stocke jamais) ; l'état civil saisi n'est jamais relu, sauf dans la liste DSDEN de la direction.

use chrono::NaiveDate;
use ent_web_api::{
    AccompagnateurFijaisDto, EtatCivilFijaisSaisie, FijaisDto, ListeDsdenDto, ReglageFijaisDto,
};

use super::modele_premier_degre::date_fr;

pub const SEXES: [(&str, &str); 2] = [("F", "Féminin"), ("M", "Masculin")];

/// Rappel affiché avec toute saisie de motif : le serveur refuse ou journalise, l'écran prévient.
pub const CONSIGNE_MOTIF: &str =
    "Le motif ne doit contenir ni nom ni donnée sur une personne : il est conservé dans le journal de la sortie.";

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "a_demander" => "Accord à recueillir",
        "accord_recueilli" => "Accord recueilli",
        "liste_transmise" => "Liste transmise à la DSDEN",
        "avis_recu" => "Avis reçu",
        "exempte" => "Exempté (personnel de l'Éducation nationale)",
        _ => "État inconnu",
    }
}

/// Gestes proposés par ligne selon l'état : aide d'affichage, le serveur revérifie chaque geste.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gestes {
    pub accord: bool,
    pub retirer_accord: bool,
    pub exempter: bool,
    pub suivre: bool,
}

pub fn gestes(etat: &str) -> Gestes {
    match etat {
        "a_demander" => Gestes {
            accord: true,
            exempter: true,
            ..Gestes::default()
        },
        "accord_recueilli" => Gestes {
            accord: true,
            retirer_accord: true,
            exempter: true,
            ..Gestes::default()
        },
        "liste_transmise" => Gestes {
            retirer_accord: true,
            ..Gestes::default()
        },
        "exempte" => Gestes {
            suivre: true,
            ..Gestes::default()
        },
        _ => Gestes::default(),
    }
}

/// Personne présumée hors contrôle (personnel interne) et pas encore suivie : la direction peut l'ajouter au suivi.
pub fn hors_suivi(a: &AccompagnateurFijaisDto) -> bool {
    !a.a_controler && a.etat == "a_demander"
}

pub fn nom_complet(a: &AccompagnateurFijaisDto) -> String {
    match &a.prenom {
        Some(p) if !p.is_empty() => format!("{p} {}", a.nom),
        _ => a.nom.clone(),
    }
}

/// Phrase lue par le lecteur d'écran : l'état ne repose jamais sur la couleur.
pub fn phrase_ligne(a: &AccompagnateurFijaisDto) -> String {
    let mut s = format!("{} : {}", nom_complet(a), libelle_etat(&a.etat));
    if let Some(d) = a.accord_le {
        s.push_str(&format!(", accord le {}", date_fr(d)));
    }
    if let Some(d) = a.transmise_le {
        s.push_str(&format!(", liste transmise le {}", date_fr(d)));
    }
    if let Some(d) = a.avis_le {
        s.push_str(&format!(", avis reçu le {}", date_fr(d)));
    }
    if let Some(m) = &a.motif_exemption {
        s.push_str(&format!(" ({m})"));
    }
    if a.a_controler && a.etat != "avis_recu" && a.etat != "exempte" {
        s.push_str(", à contrôler");
    }
    if hors_suivi(a) {
        s.push_str(", présumé hors contrôle (personnel interne)");
    }
    s
}

pub fn phrase_synthese(f: &FijaisDto) -> String {
    if !f.applicable {
        return if f.exige {
            "Le contrôle ne s'applique pas à cette sortie (pas de nuitée).".to_string()
        } else {
            "Le contrôle FIJAIS n'est pas exigé par l'établissement.".to_string()
        };
    }
    format!(
        "{} accompagnateur(s) à contrôler, {} sans avis reçu ; départ dans {} jour(s).",
        f.nb_a_controler, f.nb_sans_avis, f.jours_avant_depart
    )
}

pub fn phrase_alerte(f: &FijaisDto) -> Option<&'static str> {
    if f.bloque_prete {
        Some("Le passage de la sortie à « prête » est bloqué tant que les avis ne sont pas reçus ou qu'une dérogation motivée n'est pas posée.")
    } else if f.alerte {
        Some("Départ dans moins de trois jours : des accompagnateurs n'ont pas encore d'avis reçu.")
    } else {
        None
    }
}

pub fn phrase_derogation(f: &FijaisDto) -> Option<String> {
    f.derogation
        .as_ref()
        .map(|d| format!("Dérogation de la direction : {}", d.motif))
}

/// Motif obligatoire (exemption, dérogation) ; la longueur maximale est tenue par le serveur.
pub fn lire_motif(t: &str) -> Result<String, String> {
    let t = t.trim();
    if t.is_empty() {
        Err("Indiquez un motif.".to_string())
    } else {
        Ok(t.to_string())
    }
}

/// État civil minimal pour la liste de la DSDEN ; les contrôles de fond (date passée, longueurs) sont ceux du serveur.
pub fn composer_etat_civil(
    sexe: &str,
    nom_naissance: &str,
    premier_prenom: &str,
    date_naissance: &str,
    lieu_naissance: &str,
) -> Result<EtatCivilFijaisSaisie, String> {
    if !SEXES.iter().any(|(c, _)| *c == sexe) {
        return Err("Choisissez le sexe.".to_string());
    }
    let nom = nom_naissance.trim();
    if nom.is_empty() {
        return Err("Indiquez le nom de naissance.".to_string());
    }
    let lieu = lieu_naissance.trim();
    if lieu.is_empty() {
        return Err("Indiquez le lieu de naissance.".to_string());
    }
    let naissance = NaiveDate::parse_from_str(date_naissance.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez une date de naissance valide.".to_string())?;
    let prenom = premier_prenom.trim();
    Ok(EtatCivilFijaisSaisie {
        sexe: sexe.to_string(),
        nom_naissance: nom.to_string(),
        premier_prenom: (!prenom.is_empty()).then(|| prenom.to_string()),
        date_naissance: naissance,
        lieu_naissance: lieu.to_string(),
    })
}

/// Texte du dialogue d'arrêt du contrôle : nomme la conséquence.
pub fn message_arret_controle() -> &'static str {
    "En arrêtant le contrôle FIJAIS, plus aucun blocage ne sera posé avant le départ des voyages avec nuitée, même si des \
     accompagnateurs n'ont pas été contrôlés. À décider en connaissance de cause : la responsabilité de la direction est \
     engagée. Ce changement est enregistré à votre nom et à sa date dans un historique qui ne s’efface pas ; le contrôle peut être rétabli à tout moment."
}

pub fn phrase_reglage(r: &ReglageFijaisDto) -> String {
    match (r.exige, r.par_defaut) {
        (true, true) => "Le contrôle FIJAIS est exigé (réglage par défaut : exigé, établissement public ou privé).".to_string(),
        (true, false) => "Le contrôle FIJAIS est exigé pour les voyages avec nuitée.".to_string(),
        (false, _) => "Le contrôle FIJAIS n'est pas exigé : aucun blocage n'est posé avant le départ.".to_string(),
    }
}

fn champ_csv(v: &str) -> String {
    // Aucune cellule ne doit être lue comme une formule par un tableur.
    let mut s = v.replace('"', "\"\"");
    if s.starts_with(['=', '+', '-', '@']) {
        s.insert(0, '\'');
    }
    format!("\"{s}\"")
}

/// Liste DSDEN en CSV (séparateur « ; »), limitée aux champs exigés.
pub fn liste_csv(l: &ListeDsdenDto) -> String {
    let mut s = String::from(
        "sexe;nom de naissance;premier prénom;date de naissance;lieu de naissance\r\n",
    );
    for p in &l.personnes {
        s.push_str(&format!(
            "{};{};{};{};{}\r\n",
            champ_csv(&p.sexe),
            champ_csv(&p.nom_naissance),
            champ_csv(p.premier_prenom.as_deref().unwrap_or("")),
            champ_csv(&date_fr(p.date_naissance)),
            champ_csv(&p.lieu_naissance)
        ));
    }
    s
}

pub fn nom_fichier_liste(l: &ListeDsdenDto) -> String {
    let ref_sure: String = l
        .reference_sortie
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    format!("liste-dsden-{ref_sure}.csv")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::{DerogationFijaisDto, LigneDsdenDto};
    use uuid::Uuid;

    fn acc(etat: &str) -> AccompagnateurFijaisDto {
        AccompagnateurFijaisDto {
            personne_id: Uuid::nil(),
            nom: "Durand".into(),
            prenom: Some("Alix".into()),
            role: "benevole".into(),
            etat: etat.into(),
            a_controler: true,
            accord_le: None,
            transmise_le: None,
            avis_le: None,
            motif_exemption: None,
            etat_civil_saisi: false,
        }
    }

    fn etat(applicable: bool) -> FijaisDto {
        FijaisDto {
            exige: true,
            applicable,
            jours_avant_depart: 2,
            nb_a_controler: 3,
            nb_sans_avis: 2,
            alerte: true,
            bloque_prete: false,
            derogation: None,
            accompagnateurs: vec![],
        }
    }

    #[test]
    fn gestes_selon_etat() {
        assert!(gestes("a_demander").accord && !gestes("a_demander").retirer_accord);
        assert!(gestes("accord_recueilli").retirer_accord);
        assert!(!gestes("liste_transmise").accord && gestes("liste_transmise").retirer_accord);
        assert!(gestes("exempte").suivre);
        assert_eq!(gestes("avis_recu"), Gestes::default());
    }

    #[test]
    fn phrase_sans_couleur() {
        let mut a = acc("accord_recueilli");
        a.accord_le = NaiveDate::from_ymd_opt(2026, 3, 1);
        let p = phrase_ligne(&a);
        assert!(p.starts_with("Alix Durand : Accord recueilli, accord le 01/03/2026"));
        assert!(p.ends_with("à contrôler"));
        assert!(!phrase_ligne(&acc("avis_recu")).contains("à contrôler"));
    }

    #[test]
    fn synthese_et_alertes() {
        assert!(phrase_synthese(&etat(true)).contains("3 accompagnateur(s)"));
        assert!(phrase_synthese(&etat(false)).contains("pas de nuitée"));
        assert!(phrase_alerte(&etat(true)).unwrap().contains("trois jours"));
        let mut f = etat(true);
        f.bloque_prete = true;
        assert!(phrase_alerte(&f).unwrap().contains("bloqué"));
        f.bloque_prete = false;
        f.alerte = false;
        assert!(phrase_alerte(&f).is_none());
        f.derogation = Some(DerogationFijaisDto {
            motif: "Avis en attente".into(),
            cree_le: chrono::Utc::now(),
        });
        assert!(phrase_derogation(&f).unwrap().contains("Avis en attente"));
    }

    #[test]
    fn etat_civil() {
        let ok = composer_etat_civil("F", " Martin ", "", "1980-05-02", " Lyon ").unwrap();
        assert_eq!(ok.nom_naissance, "Martin");
        assert_eq!(ok.premier_prenom, None);
        assert!(composer_etat_civil("X", "M", "", "1980-05-02", "L").is_err());
        assert!(composer_etat_civil("M", " ", "", "1980-05-02", "L").is_err());
        assert!(composer_etat_civil("M", "M", "", "n", "L").is_err());
        assert!(composer_etat_civil("M", "M", "", "1980-05-02", "").is_err());
        assert!(lire_motif("  ").is_err());
        assert_eq!(lire_motif(" ok "), Ok("ok".to_string()));
    }

    #[test]
    fn arret_du_controle_nomme_la_consequence() {
        let m = message_arret_controle();
        assert!(m.contains("plus aucun blocage"));
        assert!(m.contains("connaissance de cause"));
        let r = ReglageFijaisDto {
            exige: false,
            par_defaut: false,
        };
        assert!(phrase_reglage(&r).contains("aucun blocage"));
    }

    #[test]
    fn un_personnel_interne_non_suivi_peut_etre_ajoute_au_suivi() {
        let mut a = AccompagnateurFijaisDto {
            personne_id: uuid::Uuid::nil(),
            nom: "Martin".into(),
            prenom: None,
            role: "encadrant".into(),
            etat: "a_demander".into(),
            a_controler: false,
            accord_le: None,
            transmise_le: None,
            avis_le: None,
            motif_exemption: None,
            etat_civil_saisi: false,
        };
        assert!(hors_suivi(&a));
        assert!(phrase_ligne(&a).contains("présumé hors contrôle"));
        a.a_controler = true;
        assert!(!hors_suivi(&a));
    }

    #[test]
    fn csv_borne_et_protege() {
        let l = ListeDsdenDto {
            reference_sortie: "SV/26 01".into(),
            debut: chrono::Utc::now(),
            fin: chrono::Utc::now(),
            destination: None,
            personnes: vec![LigneDsdenDto {
                sexe: "F".into(),
                nom_naissance: "=CMD()".into(),
                premier_prenom: None,
                date_naissance: NaiveDate::from_ymd_opt(1980, 5, 2).unwrap(),
                lieu_naissance: "Lyon \"3e\"".into(),
            }],
        };
        let c = liste_csv(&l);
        assert!(c.contains("\"'=CMD()\""));
        assert!(c.contains("\"Lyon \"\"3e\"\"\""));
        assert_eq!(c.lines().count(), 2);
        assert_eq!(nom_fichier_liste(&l), "liste-dsden-SV2601.csv");
    }
}
