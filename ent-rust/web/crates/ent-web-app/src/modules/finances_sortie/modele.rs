//! Logique pure de l'aperçu du solde de sortie : lecture de la date, phrases. Aucun calcul d'argent ici : le serveur calcule.

use chrono::NaiveDate;
use ent_web_api::types_finances::ApercuSortieDto;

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
    if a.prelevements_remis > 0 {
        morceaux.push(format!(
            "{} prélèvement{} déjà remis à la banque : jamais modifié{}, à traiter avec la famille",
            a.prelevements_remis,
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
    if r.annules == 0 {
        "Aucun prélèvement prévu à arrêter.".into()
    } else {
        format!(
            "{} prélèvement{} arrêté{} ({}).",
            r.annules,
            if r.annules > 1 { "s" } else { "" },
            if r.annules > 1 { "s" } else { "" },
            euros(r.montant_centimes)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_web_api::types_finances::ApercuAvoirDto;

    fn apercu(avoirs: &[i64], prelev: (i64, i64)) -> ApercuSortieDto {
        ApercuSortieDto {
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
                && t.contains("déjà remis")
                && t.contains("2 prélèvements sur une facture partagée"),
            "{t}"
        );
        assert_eq!(
            phrase_arret(&Default::default()),
            "Aucun prélèvement prévu à arrêter."
        );
    }
}
