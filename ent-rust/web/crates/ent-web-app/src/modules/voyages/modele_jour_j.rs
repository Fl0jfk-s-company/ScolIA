//! Jour J d'une sortie (lots V3a et V6a) : appel de départ, appels d'étape, retour. Composition des corps
//! d'envoi et lecture des résultats. **Aucune règle métier** : les états des participants, les trousses de PAI,
//! l'heure du geste et le droit d'appeler sont contrôlés par le serveur ; ce modèle ne fait que présélectionner,
//! contrôler la saisie (confort) et dire les refus en français.

use chrono::{DateTime, Utc};
use ent_types::voyages::{
    AppelDepartSaisieDto, AppelEtapeResultatDto, AppelEtapeSaisieDto, ParticipantDto,
    RemiseSaisieDto, ResultatDepartDto, ResultatRetourDto,
};
use uuid::Uuid;

/// États des participants qui sont partis avec la sortie (ceux qu'on appelle à chaque étape).
pub const ETATS_PARTIS: [&str; 4] = ["parti", "rentre", "remis", "parti_seul_autorise"];

/// Clé d'appel générée par l'appareil à partir de 128 bits d'aléa (bits de version et de variante d'un UUID v4 posés
/// à la main : `Uuid::new_v4` n'existe pas dans le navigateur, `docs/FRONTEND_LEPTOS.md` §11).
pub fn cle_depuis(alea: u128) -> Uuid {
    let mut o = alea.to_be_bytes();
    o[6] = (o[6] & 0x0f) | 0x40;
    o[8] = (o[8] & 0x3f) | 0x80;
    Uuid::from_bytes(o)
}

/// Une clé neuve : aléa du navigateur ; hors navigateur (rendu serveur, tests) un compteur, jamais utilisé pour écrire.
pub fn nouvelle_cle() -> Uuid {
    #[cfg(target_arch = "wasm32")]
    {
        let r = || (web_sys::js_sys::Math::random() * 4_294_967_296.0) as u32 as u128;
        cle_depuis((r() << 96) | (r() << 64) | (r() << 32) | r())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(1);
        cle_depuis(u128::from(N.fetch_add(1, Ordering::Relaxed)))
    }
}

/// Participants attendus au départ (présélection de l'appel). Un `inscrit` ne l'est que pour une sortie obligatoire
/// (aucune autorisation à recueillir) : pour une sortie facultative il faut l'autorisation (`pret`). Le serveur fait foi.
pub fn prets(liste: &[ParticipantDto], obligatoire: bool) -> Vec<&ParticipantDto> {
    liste
        .iter()
        .filter(|p| p.etat == "pret" || (obligatoire && p.etat == "inscrit"))
        .collect()
}

/// Participants à constater ou à remettre au retour : partis, ou rentrés mais pas encore remis.
pub fn a_constater(liste: &[ParticipantDto]) -> Vec<&ParticipantDto> {
    liste
        .iter()
        .filter(|p| matches!(p.etat.as_str(), "parti" | "rentre"))
        .collect()
}

/// Remise d'un élève rentré à une personne autorisée (la porte unique contrôle l'autorisation).
pub fn composer_remise(participant: Uuid, personne: Uuid) -> RemiseSaisieDto {
    RemiseSaisieDto {
        participant_id: participant,
        etat: "remis".into(),
        personne_id: Some(personne),
    }
}

/// Participants partis : ceux qu'on appelle à chaque étape.
pub fn partis(liste: &[ParticipantDto]) -> Vec<&ParticipantDto> {
    liste
        .iter()
        .filter(|p| ETATS_PARTIS.contains(&p.etat.as_str()))
        .collect()
}

pub fn nom_complet(p: &ParticipantDto) -> String {
    format!("{} {}", p.prenom, p.nom)
}

/// Nom d'un participant retrouvé par identifiant (résultats du serveur, qui ne rend que des identifiants).
pub fn nom_de(liste: &[ParticipantDto], id: Uuid) -> String {
    liste
        .iter()
        .find(|p| p.id == id)
        .map(nom_complet)
        .unwrap_or_else(|| "Élève inconnu".into())
}

/// Corps de l'appel de départ : au moins un présent (sinon l'appel est une erreur de saisie probable).
pub fn composer_depart(
    presents: &[Uuid],
    trousses_confirmees: bool,
) -> Result<AppelDepartSaisieDto, String> {
    if presents.is_empty() {
        return Err("Cochez au moins un élève présent.".into());
    }
    Ok(AppelDepartSaisieDto {
        presents: presents.to_vec(),
        trousses_absentes_confirmees: trousses_confirmees,
    })
}

/// Corps d'un appel d'étape : les présents doivent être des participants partis.
pub fn composer_appel_etape(
    cle: Uuid,
    etape: Option<Uuid>,
    fait_le: DateTime<Utc>,
    presents: &[Uuid],
    attendus: &[&ParticipantDto],
) -> Result<AppelEtapeSaisieDto, String> {
    let etape_id = etape.ok_or("Choisissez l'étape.")?;
    if presents
        .iter()
        .any(|p| !attendus.iter().any(|a| a.id == *p))
    {
        return Err("Un élève coché n'est pas parti avec la sortie.".into());
    }
    Ok(AppelEtapeSaisieDto {
        cle_client: cle,
        etape_id,
        fait_le,
        presents: presents.to_vec(),
    })
}

/// Retour d'un participant : `rentre` ou `parti_seul_autorise` (la remise à une personne passe par l'accueil).
pub fn composer_retour(participant: Uuid, parti_seul: bool) -> RemiseSaisieDto {
    RemiseSaisieDto {
        participant_id: participant,
        etat: if parti_seul {
            "parti_seul_autorise"
        } else {
            "rentre"
        }
        .into(),
        personne_id: None,
    }
}

pub fn resume_depart(r: &ResultatDepartDto) -> String {
    let mut t = format!(
        "Départ constaté : {} parti(s), {} absent(s) sur {} attendu(s).",
        r.partis, r.absents, r.attendus
    );
    if !r.non_prets_presents.is_empty() {
        t.push_str(&format!(
            " {} élève(s) présent(s) ne sont pas prêts : décision du responsable.",
            r.non_prets_presents.len()
        ));
    }
    t
}

pub fn resume_retour(r: &ResultatRetourDto) -> String {
    if r.terminee {
        "Retour constaté : chaque élève est rentré et remis, la sortie est terminée.".into()
    } else {
        format!(
            "{} constat(s) enregistré(s) ; {} élève(s) restent à constater.",
            r.constates,
            r.restants.len()
        )
    }
}

/// Cause d'un refus d'appel d'étape, en français.
pub fn libelle_erreur_appel(code: &str) -> &'static str {
    match code {
        "etape_inconnue" => "Cette étape n'appartient pas à la sortie.",
        "heure_future" => "L'heure de l'appareil est en avance : vérifiez l'horloge du téléphone.",
        "avant_la_sortie" => "Le geste est antérieur au début de la sortie.",
        "apres_le_retour" => "Le geste est postérieur au retour de la sortie.",
        "participant_inconnu" => "Un élève compté présent n'est pas parti avec la sortie.",
        _ => "Appel refusé.",
    }
}

/// Phrase de résultat d'un appel d'étape ; les absents sont nommés pour être retrouvés tout de suite.
pub fn resume_appel_etape(r: &AppelEtapeResultatDto, liste: &[ParticipantDto]) -> String {
    if !r.accepte {
        return r
            .erreur
            .as_deref()
            .map(libelle_erreur_appel)
            .unwrap_or("Appel refusé.")
            .to_string();
    }
    let mut t = format!("{} présent(s) sur {}.", r.presents, r.attendus);
    if r.deja {
        t.push_str(" Appel déjà enregistré (renvoi sans effet).");
    }
    if r.differe {
        t.push_str(" Saisi hors ligne, synchronisé avec l'heure de l'appareil.");
    }
    if !r.absents_ids.is_empty() {
        let noms: Vec<String> = r.absents_ids.iter().map(|i| nom_de(liste, *i)).collect();
        t.push_str(&format!(" Absent(s) : {}.", noms.join(", ")));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn p(n: u128, etat: &str) -> ParticipantDto {
        ParticipantDto {
            id: Uuid::from_u128(n),
            eleve_id: Uuid::from_u128(n + 1000),
            nom: format!("Nom{n}"),
            prenom: "Léa".into(),
            classe: None,
            etat: etat.into(),
            en_attente_direction: false,
        }
    }

    #[test]
    fn cle_au_format_uuid_v4_et_distincte() {
        let c = cle_depuis(u128::MAX);
        assert_eq!(c.get_version_num(), 4);
        assert_eq!(c.get_variant(), uuid::Variant::RFC4122);
        assert_ne!(nouvelle_cle(), nouvelle_cle());
    }

    #[test]
    fn prets_et_partis() {
        let l = vec![
            p(1, "pret"),
            p(2, "inscrit"),
            p(3, "parti"),
            p(4, "remis"),
            p(5, "absent_depart"),
        ];
        // `inscrit` n'est présélectionné que pour une sortie obligatoire.
        assert_eq!(prets(&l, true).len(), 2);
        assert_eq!(prets(&l, false).len(), 1);
        assert_eq!(
            partis(&l).iter().map(|x| x.id).collect::<Vec<_>>(),
            vec![Uuid::from_u128(3), Uuid::from_u128(4)]
        );
    }

    #[test]
    fn le_retour_liste_les_rentres_et_les_remet_a_une_personne() {
        let l = vec![p(1, "parti"), p(2, "rentre"), p(3, "remis"), p(4, "pret")];
        assert_eq!(a_constater(&l).len(), 2);
        let r = composer_remise(Uuid::from_u128(2), Uuid::from_u128(9));
        assert_eq!(r.etat, "remis");
        assert_eq!(r.personne_id, Some(Uuid::from_u128(9)));
    }

    #[test]
    fn depart_demande_un_present() {
        assert!(composer_depart(&[], false).is_err());
        let d = composer_depart(&[Uuid::from_u128(1)], true).unwrap();
        assert!(d.trousses_absentes_confirmees && d.presents.len() == 1);
    }

    #[test]
    fn appel_etape_controle_la_saisie() {
        let l = vec![p(3, "parti"), p(4, "parti")];
        let attendus = partis(&l);
        let t = Utc.with_ymd_and_hms(2027, 5, 10, 12, 0, 0).unwrap();
        let cle = cle_depuis(7);
        assert!(
            composer_appel_etape(cle, None, t, &[], &attendus).is_err(),
            "étape obligatoire"
        );
        assert!(composer_appel_etape(
            cle,
            Some(Uuid::from_u128(9)),
            t,
            &[Uuid::from_u128(99)],
            &attendus
        )
        .is_err());
        let ok = composer_appel_etape(
            cle,
            Some(Uuid::from_u128(9)),
            t,
            &[Uuid::from_u128(3)],
            &attendus,
        )
        .unwrap();
        assert_eq!((ok.cle_client, ok.fait_le, ok.presents.len()), (cle, t, 1));
    }

    #[test]
    fn retour_sans_remise_a_une_personne() {
        let r = composer_retour(Uuid::from_u128(1), false);
        assert_eq!((r.etat.as_str(), r.personne_id), ("rentre", None));
        assert_eq!(
            composer_retour(Uuid::from_u128(1), true).etat,
            "parti_seul_autorise"
        );
    }

    #[test]
    fn resultats_en_francais_avec_absents_nommes() {
        let l = vec![p(3, "parti"), p(4, "parti")];
        let r = AppelEtapeResultatDto {
            cle_client: cle_depuis(1),
            accepte: true,
            deja: true,
            erreur: None,
            attendus: 2,
            presents: 1,
            absents: 1,
            absents_ids: vec![Uuid::from_u128(4)],
            differe: true,
        };
        let t = resume_appel_etape(&r, &l);
        assert!(
            t.contains("1 présent(s) sur 2")
                && t.contains("Nom4")
                && t.contains("hors ligne")
                && t.contains("déjà")
        );
        let refus = AppelEtapeResultatDto {
            accepte: false,
            erreur: Some("heure_future".into()),
            ..r
        };
        assert!(resume_appel_etape(&refus, &l).contains("horloge"));
        assert!(resume_depart(&ResultatDepartDto {
            attendus: 3,
            partis: 2,
            absents: 1,
            non_prets_presents: vec![Uuid::nil()]
        })
        .contains("pas prêts"));
        assert!(resume_retour(&ResultatRetourDto {
            constates: 2,
            restants: vec![],
            terminee: true
        })
        .contains("terminée"));
    }
}
