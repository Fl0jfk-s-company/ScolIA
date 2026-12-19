//! Logique d'écran pure des calculs de paie (socle 49, lot RH12b) : libellés, montants et règles d'affichage des gestes.
//! Le serveur reste l'autorité (droits, séparation du lanceur et du validateur, un calcul vivant par mois).

use ent_types::paie_rh16::{CalculPaieResumeDto, DepotBulletinsDto};
use ent_web_ui::TonEtat;

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

pub fn libelle_mois(mois: i32) -> &'static str {
    MOIS.get((mois as usize).wrapping_sub(1))
        .copied()
        .unwrap_or("mois inconnu")
}

pub fn periode(annee: i32, mois: i32) -> String {
    format!("{} {annee}", libelle_mois(mois))
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "calcule" => "À valider",
        "valide" => "Validé",
        "annule" => "Annulé",
        _ => "État inconnu",
    }
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "calcule" => TonEtat::Avertissement,
        "valide" => TonEtat::Ok,
        _ => TonEtat::Neutre,
    }
}

/// `123456` → `1 234,56 €`.
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    let entier = (a / 100).to_string();
    let mut g = String::new();
    for (i, c) in entier.chars().enumerate() {
        if i > 0 && (entier.len() - i).is_multiple_of(3) {
            g.push(' ');
        }
        g.push(c);
    }
    format!("{signe}{g},{:02} €", a % 100)
}

pub fn phrase_totaux(c: &CalculPaieResumeDto) -> String {
    let n = match c.nb_bulletins {
        0 => "Aucun bulletin".to_string(),
        1 => "1 bulletin".to_string(),
        n => format!("{n} bulletins"),
    };
    format!(
        "{n} · brut {} · net à payer {}",
        euros(c.brut_total_centimes),
        euros(c.net_a_payer_total_centimes)
    )
}

/// Qui peut valider ce calcul : à l'état calculé, avec le droit, et **pas** le compte qui l'a lancé.
pub fn peut_valider(c: &CalculPaieResumeDto, a_le_droit: bool) -> bool {
    a_le_droit && c.etat == "calcule" && !c.lance_par_moi
}

/// Phrase quand le droit est là mais que la séparation des rôles l'interdit.
pub fn phrase_autre_compte(c: &CalculPaieResumeDto, a_le_droit: bool) -> Option<&'static str> {
    (a_le_droit && c.etat == "calcule" && c.lance_par_moi)
        .then_some("Vous avez lancé ce calcul : un autre compte doit le valider.")
}

pub fn peut_annuler(c: &CalculPaieResumeDto, a_le_droit: bool) -> bool {
    a_le_droit && c.etat == "calcule"
}

pub fn phrase_depot(d: &DepotBulletinsDto) -> String {
    match (d.deposes, d.deja_deposes) {
        (0, 0) => "Aucun bulletin à déposer.".to_string(),
        (n, 0) => format!("{n} bulletin(s) déposé(s) dans le coffre des salariés."),
        (0, n) => format!("{n} bulletin(s) déjà déposé(s) : rien de plus à faire."),
        (n, m) => format!("{n} bulletin(s) déposé(s), {m} déjà déposé(s)."),
    }
}

/// Un motif d'annulation de 5 à 300 caractères (comme le serveur).
pub fn motif_valide(m: &str) -> bool {
    (5..=300).contains(&m.trim().chars().count())
}

/// Compte rendu de la transmission du journal de paie : une écriture en brouillard, jamais validée par la paie.
pub fn phrase_journal(e: &ent_types::paie_rh19c::EcriturePaieDto) -> String {
    format!(
        "Journal de paie transmis : écriture en brouillard ({} ligne(s)) dans la comptabilité, à valider là-bas.",
        e.lignes.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn calcul(etat: &str, lance_par_moi: bool) -> CalculPaieResumeDto {
        CalculPaieResumeDto {
            id: Uuid::nil(),
            employeur_id: Uuid::nil(),
            employeur: "OGEC".into(),
            annee: 2026,
            mois: 12,
            etat: etat.into(),
            nb_bulletins: 2,
            brut_total_centimes: 400_000,
            net_a_payer_total_centimes: 304_000,
            lance_par_moi,
        }
    }

    #[test]
    fn libelles_et_montants() {
        assert_eq!(periode(2026, 12), "décembre 2026");
        assert_eq!(libelle_mois(13), "mois inconnu");
        assert_eq!(euros(123_456), "1 234,56 €");
        assert_eq!(euros(-5), "-0,05 €");
        assert_eq!(
            phrase_totaux(&calcul("calcule", false)),
            "2 bulletins · brut 4 000,00 € · net à payer 3 040,00 €"
        );
        assert_eq!(libelle_etat("calcule"), "À valider");
    }

    #[test]
    fn la_validation_exige_le_droit_l_etat_et_un_autre_compte() {
        assert!(peut_valider(&calcul("calcule", false), true));
        assert!(!peut_valider(&calcul("calcule", true), true));
        assert!(!peut_valider(&calcul("calcule", false), false));
        assert!(!peut_valider(&calcul("valide", false), true));
        assert!(phrase_autre_compte(&calcul("calcule", true), true).is_some());
        assert!(phrase_autre_compte(&calcul("calcule", false), true).is_none());
        assert!(peut_annuler(&calcul("calcule", true), true));
        assert!(!peut_annuler(&calcul("valide", true), true));
    }

    #[test]
    fn depot_et_motif() {
        assert!(phrase_depot(&DepotBulletinsDto {
            deposes: 2,
            deja_deposes: 0
        })
        .starts_with("2 bulletin(s) déposé(s)"));
        assert!(phrase_depot(&DepotBulletinsDto {
            deposes: 0,
            deja_deposes: 2
        })
        .contains("rien de plus"));
        assert!(!motif_valide("abc"));
        assert!(motif_valide("erreur de saisie"));
        assert!(!motif_valide(&"x".repeat(301)));
    }

    #[test]
    fn phrase_du_journal() {
        let e = ent_types::paie_rh19c::EcriturePaieDto {
            lignes: Vec::new(),
            ecart_centimes: 0,
            comptes_manquants: Vec::new(),
            ecriture_id: None,
        };
        assert!(phrase_journal(&e).contains("brouillard (0 ligne(s))"));
    }
}
