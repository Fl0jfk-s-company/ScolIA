//! Socle 28, lot MS9 : incidents, maintenances, surveillance des avis d'absence. Les textes viennent de l'exploitation et ne portent
//! aucun nom ni aucune donnée d'établissement : ils servent aussi à la page d'état publique, hébergée ailleurs.

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, Timelike, Utc, Weekday};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const COMPOSANTS: [(&str, &str); 7] = [
    ("web", "ENT sur ordinateur"),
    ("mobile", "Applications mobiles"),
    ("avis_absence", "Avis d'absence"),
    ("courriels", "Courriels"),
    ("sms", "SMS"),
    ("documents", "Documents et fichiers"),
    ("sauvegardes", "Sauvegardes"),
];

pub fn libelle_composant(c: &str) -> &'static str {
    COMPOSANTS
        .iter()
        .find(|x| x.0 == c)
        .map_or("Service", |x| x.1)
}

pub fn libelle_gravite_incident(g: &str) -> &'static str {
    match g {
        "panne" => "Panne",
        "degrade" => "Service ralenti",
        _ => "Information",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PointIncident {
    pub texte: String,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Incident {
    pub id: Uuid,
    pub titre: String,
    pub composant: String,
    pub gravite: String,
    pub debut_le: DateTime<Utc>,
    pub fin_le: Option<DateTime<Utc>>,
    pub compte_rendu: Option<String>,
    pub donnees_touchees: bool,
    pub points: Vec<PointIncident>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Maintenance {
    pub id: Uuid,
    pub description: String,
    pub debut_le: DateTime<Utc>,
    pub fin_le: DateTime<Utc>,
}

/// Avis d'absence du jour qui ne sont pas partis : la famille est à appeler (R-MSE7).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AvisNonPartis {
    pub total: i64,
    pub avis_du_jour: i64,
    pub eleves: Vec<AvisNonParti>,
    /// Élèves comptés dans `total` mais hors des classes d'un CPE référent : non listés.
    #[serde(default)]
    pub autres: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AvisNonParti {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub classe: Option<String>,
    pub le: DateTime<Utc>,
}

/// Page « État du service » de l'ENT.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EtatService {
    pub en_cours: Vec<Incident>,
    pub maintenances: Vec<Maintenance>,
    pub passes: Vec<Incident>,
    /// Vrai : la personne reçoit les alertes par courriel.
    pub alerte: bool,
    pub peut_alerter: bool,
    /// Servi à la vie scolaire, au secrétariat et à la direction seulement.
    pub avis: Option<AvisNonPartis>,
}

/// Bandeau en tête de l'ENT : le plus grave d'abord.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BandeauService {
    pub titre: String,
    pub panne: bool,
}

/// Bandeau à montrer : une panne ou un ralentissement en cours, sinon une maintenance dans les 48 heures.
pub fn bandeau(
    en_cours: &[Incident],
    maintenances: &[Maintenance],
    maintenant: DateTime<Utc>,
    heure: impl Fn(DateTime<Utc>) -> String,
) -> Option<BandeauService> {
    let rang = |g: &str| match g {
        "panne" => 0,
        "degrade" => 1,
        _ => 2,
    };
    if let Some(i) = en_cours.iter().min_by_key(|i| rang(&i.gravite)) {
        return Some(BandeauService {
            titre: format!("{} : {}", libelle_gravite_incident(&i.gravite), i.titre),
            panne: i.gravite == "panne",
        });
    }
    let m = maintenances
        .iter()
        .filter(|m| m.fin_le > maintenant && m.debut_le - maintenant <= chrono::Duration::hours(48))
        .min_by_key(|m| m.debut_le)?;
    Some(BandeauService {
        titre: if m.debut_le <= maintenant {
            format!(
                "Maintenance en cours jusqu'au {}. L'ENT peut être coupé quelques instants.",
                heure(m.fin_le)
            )
        } else {
            format!(
                "Maintenance prévue le {}. {}",
                heure(m.debut_le),
                m.description
            )
        },
        panne: false,
    })
}

/// Une maintenance évite les cours (S-568) : hors 7 h 30 à 18 h 30 du lundi au samedi, heure locale. Rend ce qui ne va pas.
pub fn maintenance_mal_placee(
    debut: NaiveDateTime,
    fin: NaiveDateTime,
    annonce: NaiveDateTime,
) -> Option<&'static str> {
    if fin <= debut {
        return Some("la fin précède le début");
    }
    if debut - annonce < chrono::Duration::hours(48) {
        return Some("moins de 48 heures avant : les établissements doivent être prévenus à temps");
    }
    let mut t = debut;
    while t < fin {
        let minutes = t.hour() * 60 + t.minute();
        if t.weekday() != Weekday::Sun && (450..1110).contains(&minutes) {
            return Some("pendant les heures de cours (7 h 30 à 18 h 30)");
        }
        t += chrono::Duration::minutes(15);
    }
    None
}

/// Page d'état publique, prête à déposer chez un autre hébergeur (R-MSE31) : du HTML seul, sans script ni ressource distante.
pub fn page_publique(
    en_cours: &[Incident],
    maintenances: &[Maintenance],
    passes: &[Incident],
    genere_le: &str,
    heure: impl Fn(DateTime<Utc>) -> String,
) -> String {
    let e = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let mut h = String::from(
        "<!doctype html>\n<html lang=\"fr\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\">\
         <title>État de ScolIA</title><style>body{font:1rem/1.5 system-ui,sans-serif;max-width:44rem;margin:2rem auto;padding:0 1rem;color:#1d2430;background:#fff}\
         h1{font-size:1.5rem}h2{font-size:1.15rem;margin-top:2rem}li{margin:.35rem 0}.ok{color:#17603a}.ko{color:#9b1c1c}small{color:#59616e}</style></head><body>\n<h1>État de ScolIA</h1>\n",
    );
    if en_cours.is_empty() {
        h.push_str("<p class=\"ok\"><strong>Tout fonctionne.</strong></p>\n");
    } else {
        h.push_str("<p class=\"ko\"><strong>Un incident est en cours.</strong></p>\n");
    }
    h.push_str("<ul>\n");
    for (c, l) in COMPOSANTS {
        let pire = en_cours
            .iter()
            .filter(|i| i.composant == c)
            .map(|i| libelle_gravite_incident(&i.gravite))
            .next();
        h.push_str(&format!(
            "<li>{l} : <span class=\"{}\">{}</span></li>\n",
            if pire.is_some() { "ko" } else { "ok" },
            pire.unwrap_or("en service")
        ));
    }
    h.push_str("</ul>\n");
    let incident = |i: &Incident| {
        let mut s = format!(
            "<h3>{}</h3>\n<p><small>{}, depuis le {}",
            e(&i.titre),
            libelle_composant(&i.composant),
            heure(i.debut_le)
        );
        if let Some(f) = i.fin_le {
            s.push_str(&format!(", rétabli le {}", heure(f)));
        }
        s.push_str("</small></p>\n");
        for p in &i.points {
            s.push_str(&format!(
                "<p><small>{}</small><br>{}</p>\n",
                heure(p.le),
                e(&p.texte)
            ));
        }
        if let Some(c) = &i.compte_rendu {
            s.push_str(&format!("<p>{}</p>\n", e(c)));
        }
        s
    };
    for i in en_cours {
        h.push_str(&incident(i));
    }
    h.push_str("<h2>Maintenances prévues</h2>\n");
    if maintenances.is_empty() {
        h.push_str("<p>Aucune.</p>\n");
    }
    for m in maintenances {
        h.push_str(&format!(
            "<p>Du {} au {} : {}</p>\n",
            heure(m.debut_le),
            heure(m.fin_le),
            e(&m.description)
        ));
    }
    h.push_str("<h2>Incidents passés</h2>\n");
    if passes.is_empty() {
        h.push_str("<p>Aucun ces trois derniers mois.</p>\n");
    }
    for i in passes {
        h.push_str(&incident(i));
    }
    h.push_str(&format!(
        "<p><small>Page écrite le {genere_le}.</small></p>\n</body></html>\n"
    ));
    h
}

/// Exercice de restauration, montré à l'établissement comme preuve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExercicePra {
    pub fait_le: NaiveDate,
    pub nature: String,
    pub reussi: bool,
    pub duree_minutes: i32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maintenant() -> DateTime<Utc> {
        DateTime::from_timestamp(1_798_000_000, 0).unwrap()
    }

    fn i(g: &str) -> Incident {
        Incident {
            id: Uuid::nil(),
            titre: "Courriels <lents>".into(),
            composant: "courriels".into(),
            gravite: g.into(),
            debut_le: DateTime::UNIX_EPOCH,
            fin_le: None,
            compte_rendu: None,
            donnees_touchees: false,
            points: vec![],
        }
    }

    #[test]
    fn la_panne_passe_devant() {
        let b = bandeau(&[i("information"), i("panne")], &[], maintenant(), |_| {
            String::new()
        })
        .unwrap();
        assert!(b.panne && b.titre.starts_with("Panne"));
        assert!(bandeau(&[], &[], maintenant(), |_| String::new()).is_none());
    }

    #[test]
    fn maintenance_annoncee_seulement_dans_les_48_heures() {
        let n = maintenant();
        let m = |h: i64| Maintenance {
            id: Uuid::nil(),
            description: "Mise à jour.".into(),
            debut_le: n + chrono::Duration::hours(h),
            fin_le: n + chrono::Duration::hours(h + 1),
        };
        assert!(bandeau(&[], &[m(72)], n, |_| "x".into()).is_none());
        assert!(bandeau(&[], &[m(20)], n, |_| "x".into())
            .unwrap()
            .titre
            .contains("prévue"));
        assert!(bandeau(
            &[],
            &[Maintenance {
                debut_le: n - chrono::Duration::hours(1),
                ..m(1)
            }],
            n,
            |_| "x".into()
        )
        .unwrap()
        .titre
        .contains("en cours"));
    }

    #[test]
    fn maintenance_hors_des_cours_et_annoncee_a_temps() {
        let t = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        // Vendredi 11 décembre 2026.
        assert_eq!(
            maintenance_mal_placee(
                t("2026-12-11 21:00"),
                t("2026-12-11 23:00"),
                t("2026-12-08 10:00")
            ),
            None
        );
        assert!(maintenance_mal_placee(
            t("2026-12-11 18:00"),
            t("2026-12-11 20:00"),
            t("2026-12-08 10:00")
        )
        .is_some());
        assert!(maintenance_mal_placee(
            t("2026-12-11 21:00"),
            t("2026-12-12 09:00"),
            t("2026-12-08 10:00")
        )
        .is_some());
        assert!(maintenance_mal_placee(
            t("2026-12-11 21:00"),
            t("2026-12-11 23:00"),
            t("2026-12-10 10:00")
        )
        .is_some());
        assert_eq!(
            maintenance_mal_placee(
                t("2026-12-13 09:00"),
                t("2026-12-13 12:00"),
                t("2026-12-08 10:00")
            ),
            None
        );
    }

    #[test]
    fn page_publique_echappee_et_sans_ressource_distante() {
        let p = page_publique(&[i("degrade")], &[], &[], "le 1er", |_| "x".into());
        assert!(p.contains("Courriels &lt;lents&gt;") && p.contains("Service ralenti"));
        assert!(!p.contains("http") && !p.contains("<script"));
        assert!(page_publique(&[], &[], &[], "x", |_| "x".into()).contains("Tout fonctionne"));
    }
}
