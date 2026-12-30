//! Socle 38, web EX-W1 : parité entre les DTO serveur (`examens_ex1`, `examens_ex2`) et ceux du web
//! (`ent-types::examens`). Sans base : on sérialise d'un côté et on relit de l'autre, comme le web et l'API le font.
//! Les listes fermées du web doivent aussi être exactement celles du serveur.

use crate::examens_ex1 as s1;
use crate::examens_ex2 as s2;
use chrono::{NaiveDate, NaiveTime, TimeZone, Utc};
use ent_types::examens as web;
use serde::de::DeserializeOwned;
use serde::Serialize;
use uuid::Uuid;

/// Sérialise `a`, le relit comme `B`, et vérifie que le JSON ne change pas à l'aller-retour.
fn parite<A: Serialize, B: DeserializeOwned + Serialize>(a: &A) -> B {
    let v = serde_json::to_value(a).unwrap();
    let b: B = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&b).unwrap(),
        v,
        "le JSON change entre le serveur et le web"
    );
    b
}

/// Envoi du web : le serveur doit pouvoir le lire (ses types de requête ne font que désérialiser).
fn vers_serveur<A: Serialize, B: DeserializeOwned>(a: &A) -> B {
    serde_json::from_value(serde_json::to_value(a).unwrap()).unwrap()
}

fn codes(l: &[(&str, &str)]) -> Vec<String> {
    l.iter().map(|(c, _)| c.to_string()).collect()
}

fn codes_serveur(l: &[&str]) -> Vec<String> {
    l.iter().map(|c| c.to_string()).collect()
}

#[test]
fn listes_fermees_identiques_au_serveur() {
    assert_eq!(codes(&web::NATURES_DATE), codes_serveur(&s1::NATURES_DATE));
    assert_eq!(codes(&web::FAMILLES_MESURE), codes_serveur(&s1::FAMILLES));
    assert_eq!(codes(&web::UNITES_MESURE), codes_serveur(&s1::UNITES));
    assert_eq!(
        codes(&web::NATURES_CERTIFICATION),
        codes_serveur(&s1::NATURES_CERT)
    );
    assert_eq!(
        codes(&web::NATURES_SESSION),
        codes_serveur(&s2::NATURES_SESSION)
    );
    assert_eq!(codes(&web::REGLES_NOTES), codes_serveur(&s2::REGLES_NOTES));
    assert_eq!(
        codes(&web::NATURES_EPREUVE),
        codes_serveur(&s2::NATURES_EPREUVE)
    );
}

#[test]
fn ex1_les_vues_du_serveur_se_relisent_cote_web() {
    let id = Uuid::from_u128(1);
    let _: web::MesureRefDto = parite(&s1::MesureRefVue {
        id,
        code: "tiers_temps".into(),
        libelle: "Majoration du temps".into(),
        famille: "temps".into(),
        parametre_unite: "fraction".into(),
        archive: false,
    });
    let _: web::CertificationDto = parite(&s1::CertificationVue {
        id,
        code: "pix".into(),
        libelle: "Pix".into(),
        nature: "pix".into(),
        archive: true,
    });
    for heure in [None, NaiveTime::from_hms_opt(14, 30, 0)] {
        let d: web::DateExamenDto = parite(&s1::DateVue {
            id,
            annee_id: Uuid::from_u128(2),
            nature: "resultats_dnb".into(),
            le: NaiveDate::from_ymd_opt(2027, 7, 2).unwrap(),
            heure,
            libelle: "Résultats".into(),
            source: "Note de service".into(),
        });
        assert_eq!(d.heure, heure);
    }
    let r: web::ReglesDto = parite(&s1::ReglesVue {
        retard_admission_minutes: 60,
        correction_propres_eleves: true,
        anonymat_defaut: false,
        gel_sujet_jours: 2,
        simulation_dnb_familles: false,
        copie_convocation_majeur: true,
        rappel_signature_j1: 3,
        rappel_signature_j2: 1,
        version: 4,
    });
    assert_eq!((r.version, r.rappel_signature_j1), (4, 3));
}

#[test]
fn ex1_les_envois_du_web_sont_acceptes_par_le_serveur() {
    let _: s1::NouvelleMesureRef = vers_serveur(&web::NouvelleMesureRefDto {
        code: "pause".into(),
        libelle: "Pause".into(),
        famille: "temps".into(),
        parametre_unite: "minutes".into(),
    });
    let _: s1::NouvelleCertification = vers_serveur(&web::NouvelleCertificationDto {
        code: "pix_plus".into(),
        libelle: "Pix+".into(),
        nature: "pix".into(),
    });
    let n: s1::NouvelleDate = vers_serveur(&web::NouvelleDateDto {
        annee_id: None,
        nature: "eam".into(),
        le: NaiveDate::from_ymd_opt(2027, 3, 4).unwrap(),
        heure: NaiveTime::from_hms_opt(9, 0, 0),
        libelle: "EAM".into(),
        source: "Note".into(),
        remplace: Some(Uuid::from_u128(9)),
    });
    assert_eq!(n.remplace, Some(Uuid::from_u128(9)));
    let m: s1::MajRegles = vers_serveur(&web::MajReglesDto {
        version: 7,
        retard_admission_minutes: 45,
        correction_propres_eleves: false,
        anonymat_defaut: true,
        gel_sujet_jours: 3,
        simulation_dnb_familles: true,
        copie_convocation_majeur: false,
        rappel_signature_j1: 5,
        rappel_signature_j2: 2,
    });
    assert_eq!((m.version, m.retard_admission_minutes), (7, 45));
}

#[test]
fn ex2_les_vues_du_serveur_se_relisent_cote_web() {
    let id = Uuid::from_u128(1);
    let debut = Utc.with_ymd_and_hms(2027, 6, 17, 7, 0, 0).unwrap();
    let session = s2::SessionVue {
        id,
        annee_id: Uuid::from_u128(2),
        nature: "interne".into(),
        gabarit_code: None,
        titre: "Brevet blanc".into(),
        du: NaiveDate::from_ymd_opt(2027, 6, 17).unwrap(),
        au: NaiveDate::from_ymd_opt(2027, 6, 18).unwrap(),
        responsable_user_id: Some(Uuid::from_u128(3)),
        regle_notes: "hors_carnet".into(),
        etat: "brouillon".into(),
        version: 2,
        epreuves: 1,
        candidats: 30,
    };
    let _: web::SessionExamenDto = parite(&session);
    let epreuve = s2::EpreuveVue {
        id,
        session_id: id,
        matiere_id: None,
        libelle: "Mathématiques".into(),
        nature: "ecrit".into(),
        debut,
        duree_minutes: 120,
        materiel: Some("Calculatrice".into()),
        anonymat: true,
        etat: "prevue".into(),
        version: 1,
        candidats: 30,
    };
    let e: web::EpreuveExamenDto = parite(&epreuve);
    assert_eq!(e.debut, debut);
    let _: web::SessionDetailDto = parite(&s2::SessionDetail {
        session,
        epreuves: vec![epreuve],
    });
    let _: web::PublicExamenDto = parite(&s2::PublicVue {
        id,
        niveau_id: None,
        classe_id: Some(Uuid::from_u128(5)),
        groupe_id: None,
        eleve_id: None,
    });
    let c: web::CandidatExamenDto = parite(&s2::CandidatVue {
        id,
        eleve_id: Uuid::from_u128(6),
        nom: "Granger".into(),
        prenom: "Hermione".into(),
        statut: "exempte".into(),
        motif_exemption: Some("Certificat".into()),
    });
    assert_eq!(c.motif_exemption.as_deref(), Some("Certificat"));
}

#[test]
fn ex2_les_envois_du_web_sont_acceptes_par_le_serveur() {
    let debut = Utc.with_ymd_and_hms(2027, 6, 17, 7, 0, 0).unwrap();
    let n: s2::NouvelleSession = vers_serveur(&web::NouvelleSessionDto {
        annee_id: None,
        nature: "interne".into(),
        gabarit_code: None,
        titre: "Brevet blanc".into(),
        du: NaiveDate::from_ymd_opt(2027, 6, 17).unwrap(),
        au: NaiveDate::from_ymd_opt(2027, 6, 18).unwrap(),
        responsable_user_id: None,
        regle_notes: Some("hors_carnet".into()),
    });
    assert_eq!(n.regle_notes.as_deref(), Some("hors_carnet"));
    let e: s2::NouvelleEpreuve = vers_serveur(&web::NouvelleEpreuveDto {
        matiere_id: None,
        libelle: "Oral".into(),
        nature: "oral".into(),
        debut,
        duree_minutes: 20,
        materiel: None,
        anonymat: None,
    });
    assert_eq!(e.anonymat, None);
    let m: s2::ModifEpreuve = vers_serveur(&web::ModifEpreuveDto {
        version: 3,
        matiere_id: None,
        libelle: "Oral".into(),
        nature: "oral".into(),
        debut,
        duree_minutes: 25,
        materiel: Some("Salle calme".into()),
        anonymat: false,
    });
    assert_eq!(m.version, 3);
    let _: s2::CiblePublic = vers_serveur(&web::CiblePublicDto {
        classe_id: Some(Uuid::from_u128(5)),
        ..Default::default()
    });
    let d: s2::DuplicationSession = vers_serveur(&web::DuplicationSessionDto {
        titre: "Copie".into(),
        decalage_jours: Some(364),
    });
    assert_eq!(d.decalage_jours, Some(364));
    let _: s2::Motif = vers_serveur(&web::MotifDto {
        motif: "Erreur de saisie".into(),
    });
    let v: s2::Version = vers_serveur(&web::VersionDto { version: 9 });
    assert_eq!(v.version, 9);
}

#[test]
fn ex3_ex4_ex6_les_vues_du_serveur_se_relisent_cote_web() {
    use crate::{examens_ex3 as s3, examens_ex4 as s4, examens_ex6 as s6};
    let id = Uuid::from_u128(1);
    let t = Utc.with_ymd_and_hms(2027, 6, 17, 7, 0, 0).unwrap();
    let _: web::SalleEpreuveDto = parite(&s3::SalleVue {
        id,
        salle_id: Uuid::from_u128(2),
        libelle: "B12".into(),
        capacite_utile: 15,
        a_part: false,
        responsable_user_id: None,
        fin_prevue: t,
        places: 12,
    });
    let _: web::PlaceExamenDto = parite(&s3::PlaceVue {
        candidat_id: id,
        eleve_id: id,
        nom: "Granger".into(),
        prenom: "Hermione".into(),
        salle_epreuve_id: id,
        salle: "B12".into(),
        numero_table: 4,
        verrouillee: true,
    });
    let p: web::PlanDto = parite(&s3::PlanVue {
        places: vec![s3::PlaceProposee {
            candidat_id: id,
            salle_epreuve_id: id,
            numero_table: 2,
        }],
        sans_place: vec![id],
        voisins_restants: vec![(id, Uuid::from_u128(3))],
    });
    assert_eq!((p.places.len(), p.voisins_restants.len()), (1, 1));
    let c: web::ControleDto = parite(&s3::Controle {
        pret: false,
        problemes: vec![s3::Probleme {
            code: "capacite_depassee".into(),
            candidat_id: None,
            salle_epreuve_id: Some(id),
        }],
    });
    assert_eq!(c.problemes[0].salle_epreuve_id, Some(id));
    let _: web::SurveillanceDto = parite(&s4::SurveillanceVue {
        id,
        salle_epreuve_id: id,
        user_id: id,
        role: "lecteur".into(),
    });
    let _: web::MaSurveillanceDto = parite(&s4::MaSurveillance {
        id,
        salle_epreuve_id: id,
        epreuve_id: id,
        libelle_epreuve: "Maths".into(),
        salle: "B12".into(),
        role: "surveillant".into(),
        debut: t,
        fin: t,
        echange_demande: true,
    });
    let _: web::PropositionDto = parite(&s4::Proposition {
        affectations: vec![s4::Affectation {
            salle_epreuve_id: id,
            user_id: id,
            role: "surveillant".into(),
        }],
        manques: vec![id],
        ecartes: vec![s4::Ecarte {
            user_id: id,
            motif: "absent",
        }],
    });
    let cv: web::ConvocationDto = parite(&s6::Convocation {
        candidat_id: id,
        eleve_id: id,
        epreuve_id: id,
        libelle: "Maths".into(),
        debut: t,
        duree_minutes: 120,
        salle: "B12".into(),
        numero_table: 4,
        materiel: None,
        modifiee: true,
        mesures: vec!["tiers_temps".into()],
    });
    assert!(cv.modifiee);
}

#[test]
fn ex3_ex4_les_envois_du_web_sont_acceptes_par_le_serveur() {
    use crate::{examens_ex3 as s3, examens_ex4 as s4};
    let t = Utc.with_ymd_and_hms(2027, 6, 17, 7, 0, 0).unwrap();
    let id = Uuid::from_u128(1);
    let n: s3::NouvelleSalle = vers_serveur(&web::NouvelleSalleDto {
        salle_id: id,
        capacite_utile: Some(12),
        a_part: true,
        responsable_user_id: None,
    });
    assert!(n.a_part);
    let m: s3::ModifSalle = vers_serveur(&web::ModifSalleDto {
        capacite_utile: 10,
        responsable_user_id: Some(id),
        fin_prevue: Some(t),
    });
    assert_eq!(m.capacite_utile, 10);
    let d: s3::DeplacerPlace = vers_serveur(&web::DeplacerPlaceDto {
        salle_epreuve_id: id,
        numero_table: 3,
    });
    assert_eq!(d.numero_table, 3);
    let n: s4::NouvelleSurveillance = vers_serveur(&web::NouvelleSurveillanceDto {
        user_id: id,
        role: "lecteur".into(),
    });
    assert_eq!(n.role, "lecteur");
    let _: s4::NouvelleIndisponibilite = vers_serveur(&web::NouvelleIndisponibiliteDto {
        user_id: None,
        du: t,
        au: t,
    });
    let d: s4::DemandeProposition = vers_serveur(&web::DemandePropositionDto {
        pool: vec![id],
        par_salle: 2,
    });
    assert_eq!(d.par_salle, 2);
    // Rôles et problèmes : listes fermées du web alignées sur celles du serveur.
    assert_eq!(codes(&web::ROLES_SURVEILLANCE), codes_serveur(&s4::ROLES));
}
