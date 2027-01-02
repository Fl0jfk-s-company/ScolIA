//! Logique pure de l'aperçu du solde de sortie : lecture de la date, phrases. Aucun calcul d'argent ici : le serveur calcule.

use chrono::NaiveDate;
use ent_web_api::types_finances::{ApercuSortieDto, LigneReleveSortieDto};
use uuid::Uuid;

use crate::modules::finances::modele::euros;

/// Date saisie au format AAAA-MM-JJ.
pub fn lire_date(saisie: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(saisie.trim(), "%Y-%m-%d")
        .map_err(|_| "Saisissez la date de sortie au format AAAA-MM-JJ.".to_string())
}

/// Phrase de synthèse en tête de l'aperçu.
pub fn phrase_synthese(a: &ApercuSortieDto) -> String {
    let date = a.date_sortie.format("%d/%m/%Y");
    if a.avoirs.is_empty() {
        format!("Une sortie au {date} ne donnerait lieu à aucun avoir : rien n'est facturé au-delà de cette date.")
    } else {
        format!(
            "Une sortie au {date} proposerait {} d'avoir{}, à valider par la comptabilité.",
            euros(a.total_credit_centimes),
            if a.avoirs.len() > 1 {
                format!(" en {} lignes", a.avoirs.len())
            } else {
                String::new()
            }
        )
    }
}

/// Ce que le départ change pour les prélèvements : l'arrêt proposé (ou fait seul), ceux déjà remis à la banque et ceux
/// d'une facture partagée, qui restent à traiter à la main avec la famille.
pub fn phrase_prelevements(a: &ApercuSortieDto) -> Option<String> {
    let mut morceaux = Vec::new();
    let pluriel = |n: i64| if n > 1 { "s" } else { "" };
    if a.prelevements_a_venir > 0 {
        let debut = format!(
            "{} prélèvement{} prévu{} ({})",
            a.prelevements_a_venir,
            pluriel(a.prelevements_a_venir),
            pluriel(a.prelevements_a_venir),
            euros(a.prelevements_a_venir_centimes)
        );
        morceaux.push(if a.arret_automatique {
            format!(
                "{debut} : arrêt{} automatique à l'enregistrement de la sortie",
                pluriel(a.prelevements_a_venir)
            )
        } else {
            format!("{debut} : l'arrêt est proposé ci-dessous")
        });
    }
    if a.echeances_a_venir > 0 {
        morceaux.push(format!(
            "{} échéance{} à venir, que les prochains lots prélèveraient{}",
            a.echeances_a_venir,
            pluriel(a.echeances_a_venir),
            if a.arret_automatique {
                " sans l'arrêt fait à l'enregistrement de la sortie"
            } else {
                ""
            }
        ));
    }
    if a.echeances_arretees > 0 {
        morceaux.push(format!(
            "{} échéance{} arrêtée{} jusqu'à l'émission de l'avoir de sortie",
            a.echeances_arretees,
            pluriel(a.echeances_arretees),
            pluriel(a.echeances_arretees)
        ));
    }
    if a.prelevements_remis > 0 {
        morceaux.push(format!(
            "{} prélèvement{} déjà parti{} à la banque (ou dans un fichier déjà produit) : jamais modifié{}, à traiter avec la famille",
            a.prelevements_remis,
            pluriel(a.prelevements_remis),
            pluriel(a.prelevements_remis),
            pluriel(a.prelevements_remis)
        ));
    }
    if a.prelevements_partages > 0 {
        morceaux.push(format!(
            "{} prélèvement{} sur une facture partagée avec un frère ou une sœur : non arrêté{}",
            a.prelevements_partages,
            pluriel(a.prelevements_partages),
            pluriel(a.prelevements_partages)
        ));
    }
    (!morceaux.is_empty()).then(|| format!("{}.", morceaux.join(". ")))
}

/// Compte rendu après la confirmation de l'arrêt.
pub fn phrase_arret(r: &ent_web_api::types_finances::ArretPrelevementsDto) -> String {
    if r.annules == 0 && r.factures == 0 {
        return "Aucun prélèvement à arrêter.".into();
    }
    let pluriel = |n: i64| if n > 1 { "s" } else { "" };
    let mut t = if r.annules == 0 {
        "Prélèvements arrêtés : les prochains lots ne reprendront plus ces échéances.".to_string()
    } else {
        format!(
            "{} prélèvement{} arrêté{} ({}).",
            r.annules,
            pluriel(r.annules),
            pluriel(r.annules),
            euros(r.montant_centimes)
        )
    };
    if r.lots_a_refaire > 0 {
        t.push_str(
            " Le lot déjà préparé qui les portait ne peut plus partir : annulez-le et refaites-le.",
        );
    }
    t
}

/// Solde du relevé une fois les avoirs de sortie déduits.
pub fn phrase_solde(a: &ApercuSortieDto) -> String {
    let reste: i64 = a.releve.iter().map(|l| l.reste_centimes).sum();
    let solde = reste - a.total_credit_centimes;
    match solde {
        s if s > 0 => format!("Reste dû sur ces factures : {}. Après les avoirs de sortie : {} à régler.", euros(reste), euros(s)),
        0 => format!("Reste dû sur ces factures : {}. Après les avoirs de sortie : tout est soldé.", euros(reste)),
        s => format!("Reste dû sur ces factures : {}. Après les avoirs de sortie : {} à rendre à la famille.", euros(reste), euros(-s)),
    }
}

/// Foyers qui doivent encore quelque chose : identifiant, nom, reste.
pub fn restes_par_foyer(lignes: &[LigneReleveSortieDto]) -> Vec<(Uuid, String, i64)> {
    let mut out: Vec<(Uuid, String, i64)> = Vec::new();
    for l in lignes.iter().filter(|l| l.reste_centimes > 0) {
        match out.iter_mut().find(|x| x.0 == l.foyer_id) {
            Some(x) => x.2 += l.reste_centimes,
            None => out.push((l.foyer_id, l.foyer.clone(), l.reste_centimes)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::types_finances::ApercuAvoirDto;

    fn apercu(avoirs: &[i64], prelev: (i64, i64)) -> ApercuSortieDto {
        ApercuSortieDto {
            releve: Vec::new(),
            date_sortie: "2027-01-15".parse().unwrap(),
            avoirs: avoirs
                .iter()
                .map(|c| ApercuAvoirDto {
                    libelle: "Demi-pension".into(),
                    credit_centimes: *c,
                })
                .collect(),
            total_credit_centimes: avoirs.iter().sum(),
            prelevements_a_venir: prelev.0,
            prelevements_a_venir_centimes: prelev.1,
            ..Default::default()
        }
    }

    #[test]
    fn dates() {
        assert!(lire_date(" 2027-01-15 ").is_ok());
        for mauvaise in ["", "15/01/2027", "2027-13-01"] {
            assert!(lire_date(mauvaise).is_err(), "{mauvaise}");
        }
    }

    #[test]
    fn phrases() {
        assert!(phrase_synthese(&apercu(&[], (0, 0))).contains("aucun avoir"));
        let p = phrase_synthese(&apercu(&[10_000, 5_000], (0, 0)));
        assert!(p.contains("en 2 lignes") && p.contains("15/01/2027"), "{p}");
        assert_eq!(phrase_prelevements(&apercu(&[], (0, 0))), None);
        let q = phrase_prelevements(&apercu(&[], (2, 9_000))).unwrap();
        assert!(
            q.starts_with("2 prélèvements prévus") && q.contains("proposé"),
            "{q}"
        );
        let mut auto = apercu(&[], (1, 4_500));
        auto.arret_automatique = true;
        auto.prelevements_remis = 1;
        auto.prelevements_partages = 2;
        let t = phrase_prelevements(&auto).unwrap();
        assert!(
            t.contains("automatique")
                && t.contains("déjà parti")
                && t.contains("2 prélèvements sur une facture partagée"),
            "{t}"
        );
        assert_eq!(
            phrase_arret(&Default::default()),
            "Aucun prélèvement à arrêter."
        );
        let mut arrete = apercu(&[], (0, 0));
        arrete.echeances_a_venir = 1;
        arrete.echeances_arretees = 3;
        let t = phrase_prelevements(&arrete).unwrap();
        assert!(
            t.contains("1 échéance à venir") && t.contains("3 échéances arrêtées jusqu'à"),
            "{t}"
        );
        let fait = ent_web_api::types_finances::ArretPrelevementsDto {
            annules: 1,
            montant_centimes: 4_500,
            factures: 1,
            lots_a_refaire: 1,
            ..Default::default()
        };
        assert!(phrase_arret(&fait).contains("refaites-le"));
    }

    #[test]
    fn solde_et_restes_par_foyer() {
        let f = Uuid::from_u128(1);
        let l = |reste| LigneReleveSortieDto {
            numero: "F1".into(),
            foyer_id: f,
            foyer: "Durand".into(),
            libelle: "Scolarité".into(),
            emise_le: None,
            total_centimes: reste,
            regle_centimes: 0,
            reste_centimes: reste,
            partagee: false,
        };
        let mut a = apercu(&[5000], (0, 0));
        a.releve = vec![l(3000), l(1000), l(0)];
        assert_eq!(
            restes_par_foyer(&a.releve),
            vec![(f, "Durand".to_string(), 4000)]
        );
        assert!(phrase_solde(&a).contains("à rendre à la famille"));
        a.releve = vec![l(9000)];
        assert!(phrase_solde(&a).contains("à régler"));
    }
}
