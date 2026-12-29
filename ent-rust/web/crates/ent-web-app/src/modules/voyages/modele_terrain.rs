//! Pendant la sortie (lot V5a) : composition d'un événement de terrain, lecture de l'alerte « non remis ». **Aucune
//! règle métier** : les droits, l'état de la sortie, l'heure de retour retenue et le seuil d'alerte sont ceux du
//! serveur. Rien n'est envoyé aux familles : « proposer un avis » ne fait que le soumettre à la direction.

use chrono::NaiveDateTime;
use chrono::{DateTime, Utc};
use ent_types::voyages::{AlerteRemiseDto, TerrainSaisieDto, TerrainVueDto};

use crate::noyau::temps::{date_heure_paris, paris_vers_utc};

/// Types d'événement (code, libellé).
pub const TYPES_TERRAIN: [(&str, &str); 4] = [
    ("point_situation", "Point de situation"),
    ("retard_retour", "Retard de retour"),
    ("incident_transport", "Incident de transport"),
    ("incident_grave", "Incident grave"),
];

pub fn libelle_type(code: &str) -> &'static str {
    TYPES_TERRAIN
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Événement")
}

/// Lecture d'une heure saisie dans un champ `datetime-local` (heure de Paris).
pub fn lire_heure_locale(t: &str) -> Option<DateTime<Utc>> {
    NaiveDateTime::parse_from_str(t.trim(), "%Y-%m-%dT%H:%M")
        .ok()
        .map(paris_vers_utc)
}

/// Corps de `POST /voyages/{id}/terrain`. Un retard demande la nouvelle heure ; les autres types n'en portent pas ; un
/// incident grave ne propose jamais d'avis aux familles (la direction décide).
pub fn composer_terrain(
    type_: &str,
    texte: &str,
    heure_locale: &str,
    proposer_avis: bool,
) -> Result<TerrainSaisieDto, String> {
    if !TYPES_TERRAIN.iter().any(|(c, _)| *c == type_) {
        return Err("Choisissez le type d'événement.".into());
    }
    let texte = texte.trim();
    if texte.is_empty() {
        return Err("Décrivez l'événement en quelques mots.".into());
    }
    if texte.chars().count() > 2000 {
        return Err("Le texte est trop long (2000 caractères au plus).".into());
    }
    let nouvelle = if type_ == "retard_retour" {
        Some(lire_heure_locale(heure_locale).ok_or("Indiquez la nouvelle heure de retour.")?)
    } else {
        None
    };
    Ok(TerrainSaisieDto {
        type_: type_.to_string(),
        texte: texte.to_string(),
        nouvelle_heure_retour: nouvelle,
        proposer_avis: proposer_avis && type_ != "incident_grave",
    })
}

/// Ligne lisible d'un événement de la liste.
pub fn ligne_terrain(t: &TerrainVueDto) -> String {
    let mut s = format!(
        "{} · {} : {}",
        date_heure_paris(t.fait_le),
        libelle_type(&t.type_),
        t.texte
    );
    if let Some(h) = t.nouvelle_heure_retour {
        s.push_str(&format!(" (retour prévu {})", date_heure_paris(h)));
    }
    if t.avis_propose {
        s.push_str(" · avis proposé à la direction");
    }
    if let Some(h) = t.avis_familles_le {
        s.push_str(&format!(" · familles prévenues le {}", date_heure_paris(h)));
    }
    s
}

/// Phrase de l'alerte « non remis » : des nombres seulement.
pub fn phrase_alerte(a: &AlerteRemiseDto) -> String {
    if a.en_alerte {
        format!(
            "Alerte : {} élève(s) ne sont pas encore remis, retour prévu à {}.",
            a.restants,
            date_heure_paris(a.retour_prevu)
        )
    } else {
        format!(
            "Retour prévu à {} ; l'alerte se déclenche à {} s'il reste des élèves non remis.",
            date_heure_paris(a.retour_prevu),
            date_heure_paris(a.alerte_a_partir_de)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use uuid::Uuid;

    #[test]
    fn retard_demande_une_heure_et_les_autres_types_non() {
        assert!(composer_terrain("retard_retour", "Embouteillage", "", false).is_err());
        let r =
            composer_terrain("retard_retour", " Embouteillage ", "2027-03-12T19:30", true).unwrap();
        // 19:30 à Paris, le 12 mars (UTC+1) : 18:30 UTC.
        assert_eq!(
            r.nouvelle_heure_retour,
            Some(Utc.with_ymd_and_hms(2027, 3, 12, 18, 30, 0).unwrap())
        );
        assert_eq!((r.texte.as_str(), r.proposer_avis), ("Embouteillage", true));
        let p =
            composer_terrain("point_situation", "Tout va bien", "2027-03-12T19:30", false).unwrap();
        assert_eq!(
            p.nouvelle_heure_retour, None,
            "l'heure ne part que pour un retard"
        );
    }

    #[test]
    fn controles_de_saisie_et_incident_grave_sans_avis() {
        assert!(composer_terrain("autre", "x", "", false).is_err());
        assert!(composer_terrain("point_situation", "  ", "", false).is_err());
        assert!(composer_terrain("point_situation", &"a".repeat(2001), "", false).is_err());
        let g = composer_terrain("incident_grave", "Chute", "", true).unwrap();
        assert!(
            !g.proposer_avis,
            "aucun avis aux familles sans décision de la direction"
        );
    }

    #[test]
    fn lectures() {
        let t = Utc.with_ymd_and_hms(2027, 3, 12, 15, 0, 0).unwrap();
        let v = TerrainVueDto {
            id: Uuid::nil(),
            type_: "retard_retour".into(),
            texte: "Car en panne".into(),
            nouvelle_heure_retour: Some(t),
            avis_propose: true,
            fait_le: t,
            avis_familles_le: None,
        };
        let l = ligne_terrain(&v);
        assert!(
            l.contains("Retard de retour")
                && l.contains("Car en panne")
                && l.contains("avis proposé")
        );
        let a = AlerteRemiseDto {
            en_alerte: true,
            retour_prevu: t,
            alerte_a_partir_de: t,
            restants: 3,
        };
        assert!(phrase_alerte(&a).starts_with("Alerte : 3 élève(s)"));
        assert!(!phrase_alerte(&AlerteRemiseDto {
            en_alerte: false,
            ..a
        })
        .starts_with("Alerte"));
        assert_eq!(libelle_type("inconnu"), "Événement");
    }
}
