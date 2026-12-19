//! Logique pure des sorties de groupe de l'internat (socle 41, lot I4) : libellés, formulaire de création, gestes
//! proposés selon le statut, élèves à pointer. Aucune règle métier : le serveur décide (accords, droits, encadrement).

use chrono::NaiveDate;
use ent_types::internat_vie::{
    AccordHorsLigneDto, ResultatAppelDto, SortieGroupeDto, SortieGroupeSaisieDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::temps::{lire_heure, paris_vers_utc};

pub const MOTIFS_REFUS: [(&str, &str); 5] = [
    ("securite", "Sécurité"),
    ("encadrement", "Encadrement insuffisant"),
    ("calendrier", "Calendrier"),
    ("reglement", "Règlement"),
    ("autre", "Autre motif"),
];

pub const MOTIFS_ANNULATION: [(&str, &str); 5] = [
    ("meteo", "Météo"),
    ("encadrement", "Encadrement"),
    ("organisateur", "Organisateur"),
    ("securite", "Sécurité"),
    ("autre", "Autre motif"),
];

pub const CANAUX_ACCORD: [(&str, &str); 3] = [
    ("telephone", "Téléphone"),
    ("papier", "Papier"),
    ("en_personne", "En personne"),
];

pub const BILANS: [(&str, &str); 3] = [
    ("sans_incident", "Sans incident"),
    ("retard", "Retour en retard"),
    ("incident", "Incident"),
];

pub fn en_options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle_statut_groupe(code: &str) -> String {
    match code {
        "brouillon" => "Brouillon".into(),
        "soumise" => "Soumise à la direction".into(),
        "acceptee" => "Acceptée".into(),
        "refusee" => "Refusée".into(),
        "annulee" => "Annulée".into(),
        "close" => "Close".into(),
        autre => autre.to_string(),
    }
}

pub fn ton_statut_groupe(code: &str) -> TonEtat {
    match code {
        "acceptee" => TonEtat::Ok,
        "soumise" => TonEtat::Avertissement,
        "refusee" | "annulee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_etat_participant(code: &str) -> String {
    match code {
        "invite" => "Invité".into(),
        "en_attente" => "En attente d'accord".into(),
        "autorise" => "Autorisé".into(),
        "refuse" => "Refusé".into(),
        "non_autorise" => "Non autorisé".into(),
        "parti" => "Parti".into(),
        "rentre" => "Rentré".into(),
        "retire" => "Retiré".into(),
        autre => autre.to_string(),
    }
}

pub fn ton_etat_participant(code: &str) -> TonEtat {
    match code {
        "autorise" | "rentre" => TonEtat::Ok,
        "en_attente" | "invite" | "parti" => TonEtat::Avertissement,
        "refuse" | "non_autorise" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

const LIMITE: usize = 120;

/// Brouillon de sortie : titre, lieu, début et fin à l'heure de Paris.
pub fn composer_groupe(
    titre: &str,
    lieu: &str,
    date_debut: &str,
    heure_debut: &str,
    date_fin: &str,
    heure_fin: &str,
) -> Result<SortieGroupeSaisieDto, &'static str> {
    let (t, l) = (titre.trim(), lieu.trim());
    if t.is_empty() || l.is_empty() {
        return Err("Le titre et le lieu sont requis.");
    }
    if t.chars().count() > LIMITE || l.chars().count() > LIMITE {
        return Err("Le titre et le lieu sont limités à 120 caractères.");
    }
    let instant = |d: &str, h: &str| {
        let d = NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").ok()?;
        let h = lire_heure(h.trim())?;
        Some(paris_vers_utc(d.and_time(h)))
    };
    let debut =
        instant(date_debut, heure_debut).ok_or("Indiquez le début (date et heure HH:MM).")?;
    let fin = instant(date_fin, heure_fin).ok_or("Indiquez la fin (date et heure HH:MM).")?;
    if fin <= debut {
        return Err("La fin doit suivre le début.");
    }
    Ok(SortieGroupeSaisieDto {
        titre: t.to_string(),
        lieu: l.to_string(),
        debut,
        fin,
        encadrants: Vec::new(),
        eleves: Vec::new(),
    })
}

/// Gestes proposés selon le statut renvoyé (le serveur refuse ce qu'il n'autorise pas).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GestesGroupe {
    pub soumettre: bool,
    pub decider: bool,
    pub annuler: bool,
    pub inviter: bool,
    pub appels: bool,
    pub clore: bool,
}

pub fn gestes_groupe(statut: &str) -> GestesGroupe {
    GestesGroupe {
        soumettre: statut == "brouillon",
        decider: statut == "soumise",
        annuler: matches!(statut, "brouillon" | "soumise" | "acceptee"),
        inviter: matches!(statut, "brouillon" | "soumise" | "acceptee"),
        appels: statut == "acceptee",
        clore: statut == "acceptee",
    }
}

/// Élèves d'un appel : au départ les autorisés, au retour ceux qui sont partis. Rien d'autre n'est pointé d'office.
pub fn eleves_a_pointer(g: &SortieGroupeDto, depart: bool) -> Vec<Uuid> {
    let etat = if depart { "autorise" } else { "parti" };
    g.participants
        .iter()
        .filter(|p| p.etat == etat)
        .map(|p| p.eleve_id)
        .collect()
}

/// « 3 ok, 1 refusé (accord_tombe) » : un refus garde son motif codé, rien n'est caché.
pub fn resume_resultats(r: &[ResultatAppelDto]) -> String {
    if r.is_empty() {
        return "Aucun élève à pointer.".to_string();
    }
    let ok = r.iter().filter(|x| x.resultat == "ok").count();
    let refus: Vec<&str> = r
        .iter()
        .filter(|x| x.resultat != "ok")
        .map(|x| x.resultat.as_str())
        .collect();
    if refus.is_empty() {
        format!("{ok} élève(s) pointé(s).")
    } else {
        format!(
            "{ok} pointé(s), {} refusé(s) : {}.",
            refus.len(),
            refus.join(", ")
        )
    }
}

/// Accord (ou refus) reçu hors ligne : le titulaire qui l'a donné, la date de réception (midi à Paris), le canal.
pub fn composer_accord_hors_ligne(
    titulaire: &str,
    accord: bool,
    date: &str,
    canal: &str,
) -> Result<AccordHorsLigneDto, &'static str> {
    let donne_par_personne_id =
        Uuid::parse_str(titulaire).map_err(|_| "Choisissez le titulaire qui a répondu.")?;
    if !CANAUX_ACCORD.iter().any(|(c, _)| *c == canal) {
        return Err("Choisissez le canal.");
    }
    let d = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date de réception.")?;
    let midi = chrono::NaiveTime::from_hms_opt(12, 0, 0).ok_or("Heure invalide.")?;
    Ok(AccordHorsLigneDto {
        donne_par_personne_id,
        accord,
        recu_le: paris_vers_utc(d.and_time(midi)),
        canal: canal.to_string(),
        piece_id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use ent_types::internat_vie::ParticipantGroupeDto;

    #[test]
    fn formulaire_de_creation() {
        assert!(composer_groupe("", "Parc", "2026-12-16", "14:00", "2026-12-16", "17:00").is_err());
        assert!(
            composer_groupe("Sortie", "Parc", "16/12", "14:00", "2026-12-16", "17:00").is_err()
        );
        assert!(composer_groupe(
            "Sortie",
            "Parc",
            "2026-12-16",
            "17:00",
            "2026-12-16",
            "14:00"
        )
        .is_err());
        let g = composer_groupe(
            " Sortie ",
            "Parc",
            "2026-12-16",
            "14:00",
            "2026-12-16",
            "17:00",
        )
        .unwrap();
        assert_eq!(g.titre, "Sortie");
        // 14 h à Paris en décembre = 13 h UTC.
        assert_eq!(
            g.debut,
            Utc.with_ymd_and_hms(2026, 12, 16, 13, 0, 0).unwrap()
        );
        assert!(g.eleves.is_empty());
    }

    #[test]
    fn gestes_selon_le_statut() {
        assert!(gestes_groupe("brouillon").soumettre);
        assert!(gestes_groupe("soumise").decider);
        assert!(gestes_groupe("acceptee").appels && gestes_groupe("acceptee").clore);
        assert_eq!(gestes_groupe("close"), GestesGroupe::default());
        assert!(!gestes_groupe("refusee").annuler);
    }

    #[test]
    fn eleves_pointes_et_resume() {
        let t = Utc.with_ymd_and_hms(2026, 12, 16, 13, 0, 0).unwrap();
        let p = |n: u128, etat: &str| ParticipantGroupeDto {
            eleve_id: Uuid::from_u128(n),
            nom: None,
            prenom: None,
            protege: false,
            etat: etat.into(),
            reponse_qualite: None,
            reponse_le: None,
            motif: None,
            parti_le: None,
            rentre_le: None,
        };
        let g = SortieGroupeDto {
            id: Uuid::from_u128(1),
            titre: "S".into(),
            lieu: "L".into(),
            debut: t,
            fin: t,
            statut: "acceptee".into(),
            cree_par_user_id: Uuid::from_u128(2),
            decide_par_user_id: None,
            decide_le: None,
            decision_motif_code: None,
            annule_motif_code: None,
            bilan_code: None,
            modele_id: None,
            encadrants: vec![],
            participants: vec![p(1, "autorise"), p(2, "en_attente"), p(3, "parti")],
            ecartes: vec![],
        };
        assert_eq!(eleves_a_pointer(&g, true), vec![Uuid::from_u128(1)]);
        assert_eq!(eleves_a_pointer(&g, false), vec![Uuid::from_u128(3)]);
        let r = |x: &str| ResultatAppelDto {
            eleve_id: Uuid::from_u128(1),
            resultat: x.into(),
        };
        assert_eq!(
            resume_resultats(&[r("ok"), r("ok")]),
            "2 élève(s) pointé(s)."
        );
        assert_eq!(
            resume_resultats(&[r("ok"), r("accord_tombe")]),
            "1 pointé(s), 1 refusé(s) : accord_tombe."
        );
        assert_eq!(resume_resultats(&[]), "Aucun élève à pointer.");
        assert_eq!(libelle_statut_groupe("soumise"), "Soumise à la direction");
        assert!(matches!(ton_etat_participant("refuse"), TonEtat::Mal));
    }

    #[test]
    fn accord_recu_hors_ligne() {
        let t = Uuid::from_u128(1).to_string();
        assert!(composer_accord_hors_ligne("", true, "2026-12-10", "papier").is_err());
        assert!(composer_accord_hors_ligne(&t, true, "2026-12-10", "pigeon").is_err());
        assert!(composer_accord_hors_ligne(&t, true, "10/12", "papier").is_err());
        let a = composer_accord_hors_ligne(&t, false, "2026-12-10", "telephone").unwrap();
        assert!(!a.accord && a.piece_id.is_none());
        assert_eq!(a.recu_le.format("%H:%M").to_string(), "11:00");
    }
}
