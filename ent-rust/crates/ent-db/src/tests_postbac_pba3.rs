//! Socle 51, lot PBA3-a (BTS). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::postbac_bts::*;
use crate::postbac_pba2::NouvelleUnite;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

async fn etudiant(ent: &PgEnt, etab: Uuid) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Bts{nom}"),
        prenom: "Léa".into(),
        ine: None,
        sexe: Some("F".into()),
        date_naissance: NaiveDate::from_ymd_opt(2007, 3, 2),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: None,
        mef: None,
        site: None,
        date_entree: Some(aujourdhui() - Duration::days(90)),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap()
    .id
}

fn code(p: &str) -> String {
    format!("{p}{}", Uuid::new_v4().simple().to_string()[..8].to_uppercase())
}

async fn unite_bts(ent: &PgEnt, etab: Uuid, dir: Uuid) -> Uuid {
    ent.unite_creer(
        etab,
        dir,
        "direction",
        &NouvelleUnite {
            nature: "section_bts".into(),
            code: code("BT"),
            libelle: "BTS".into(),
            formation_code: None,
            modele: None,
            cfa_partenaire_id: None,
            numero_declaration_activite: None,
            du: aujourdhui() - Duration::days(60),
        },
    )
    .await
    .unwrap()
}

fn epreuve(c: &str, u: &str, credits: i16, facultative: bool, forme: &str) -> NouvelleEpreuveBts {
    NouvelleEpreuveBts {
        code: c.into(),
        unite_code: u.into(),
        libelle: format!("Épreuve {c}"),
        coefficient_centiemes: 200,
        credits,
        facultative,
        forme_voies_ccf: forme.into(),
        nature: "ecrit".into(),
        discipline: "mathematiques".into(),
        annee_formation: None,
        ordre: 0,
    }
}

async fn referentiel(ent: &PgEnt, etab: Uuid, dir: Uuid, unite: Uuid, spec: &str) -> Uuid {
    ent.bts_referentiel_creer(
        etab,
        dir,
        "direction",
        &NouveauReferentiel {
            unite_id: unite,
            specialite_code: spec.into(),
            libelle: "Spécialité d'essai".into(),
            arrete_reference: "Arrêté d'essai".into(),
            premiere_session: 2027,
        },
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn bts_referentiel_exige_120_credits_et_se_fige_a_la_publication() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    donner(&ent, etab, dir, &["postbac.unites", "postbac.bts"]).await;
    let unite = unite_bts(&ent, etab, dir).await;
    let spec = format!("S{}", Uuid::new_v4().simple().to_string()[..6].to_uppercase());
    // Sans le droit, rien ne s'écrit.
    assert!(matches!(
        ent.bts_referentiels(etab, parent, "parent", Some(unite)).await,
        Err(EntDbError::Forbidden)
    ));
    let r = referentiel(&ent, etab, dir, unite, &spec).await;
    ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("E1", "U1", 70, false, "ccf")).await.unwrap();
    let e2 = ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("E2", "U2", 49, false, "ponctuel")).await.unwrap();
    // 119 crédits : la publication est refusée.
    assert!(ent.bts_referentiel_publier(etab, dir, "direction", r).await.is_err());
    ent.bts_epreuve_modifier(etab, dir, "direction", e2, &epreuve("E2", "U2", 50, false, "ponctuel")).await.unwrap();
    ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("EF1", "UF1", 0, true, "ponctuel")).await.unwrap();
    let vue = ent.bts_referentiel_lire(etab, dir, "direction", r).await.unwrap();
    assert_eq!(vue.referentiel.total_credits_obligatoires, 120);
    ent.bts_referentiel_publier(etab, dir, "direction", r).await.unwrap();
    // Publié : plus aucune épreuve ne s'ajoute ni ne se retire.
    assert!(ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("E3", "U3", 0, false, "ponctuel")).await.is_err());
    assert!(ent.bts_epreuve_supprimer(etab, dir, "direction", e2).await.is_err());
    // Une nouvelle version repart en brouillon.
    let v2 = ent.bts_referentiel_nouvelle_version(etab, dir, "direction", r, None).await.unwrap();
    let d2 = ent.bts_referentiel_lire(etab, dir, "direction", v2).await.unwrap();
    assert_eq!(d2.referentiel.version, 2);
    assert_eq!(d2.referentiel.etat, "brouillon");
    assert_eq!(d2.epreuves.len(), 3);
}

#[tokio::test]
async fn bts_habilitation_sans_chevauchement_et_mode_deduit_de_la_voie() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["postbac.unites", "postbac.bts"]).await;
    let unite = unite_bts(&ent, etab, dir).await;
    let spec = format!("S{}", Uuid::new_v4().simple().to_string()[..6].to_uppercase());
    let r = referentiel(&ent, etab, dir, unite, &spec).await;
    ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("E1", "U1", 70, false, "ccf")).await.unwrap();
    ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("E2", "U2", 50, false, "ponctuel")).await.unwrap();
    ent.bts_referentiel_publier(etab, dir, "direction", r).await.unwrap();
    let eleve = etudiant(&ent, etab).await;
    let candidat = ent
        .bts_candidat_creer(
            etab,
            dir,
            "direction",
            &NouveauCandidatBts { eleve_id: eleve, referentiel_id: r, session: 2027, voie: "scolaire".into(), forme: None, derogation_forme_objet_id: None },
        )
        .await
        .unwrap();
    let jour = aujourdhui();
    // Sans habilitation : tout en ponctuel.
    let a = ent.bts_modes_deduire(etab, dir, "direction", candidat, jour).await.unwrap();
    assert!(a.iter().all(|m| m.propose == "ponctuel"));
    // Habilitation de plein droit (établissement sous contrat) : l'épreuve prévue en CCF le devient, l'autre reste ponctuelle.
    let hab = NouvelleHabilitationBts {
        unite_id: unite,
        specialite_code: spec.clone(),
        voie: "scolaire".into(),
        fondement: "plein_droit_contrat".into(),
        du: jour - Duration::days(10),
        au: None,
        arrete_objet_id: None,
    };
    ent.bts_habilitation_declarer(etab, dir, "direction", &hab).await.unwrap();
    // Une seconde habilitation sur la même voie et la même période est refusée.
    assert!(ent.bts_habilitation_declarer(etab, dir, "direction", &hab).await.is_err());
    let a = ent.bts_modes_deduire(etab, dir, "direction", candidat, jour).await.unwrap();
    assert_eq!(a.iter().find(|m| m.epreuve_code == "E1").unwrap().propose, "ccf");
    assert_eq!(a.iter().find(|m| m.epreuve_code == "E2").unwrap().propose, "ponctuel");
    // Un arrêté du recteur sans pièce est refusé.
    let arrete = NouvelleHabilitationBts { fondement: "arrete_recteur".into(), voie: "apprentissage".into(), ..hab };
    assert!(ent.bts_habilitation_declarer(etab, dir, "direction", &arrete).await.is_err());
    // Appliquer garde l'historique : une version par épreuve.
    assert_eq!(ent.bts_modes_appliquer(etab, dir, "direction", candidat, jour).await.unwrap(), 2);
    assert_eq!(ent.bts_modes(etab, dir, "direction", candidat).await.unwrap().len(), 2);
}

#[tokio::test]
async fn bts_une_version_remplacee_sert_encore_les_sessions_en_cours() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["postbac.unites", "postbac.bts"]).await;
    let unite = unite_bts(&ent, etab, dir).await;
    let spec = format!("S{}", Uuid::new_v4().simple().to_string()[..6].to_uppercase());
    let r = referentiel(&ent, etab, dir, unite, &spec).await;
    ent.bts_epreuve_ajouter(etab, dir, "direction", r, &epreuve("E1", "U1", 120, false, "ponctuel")).await.unwrap();
    ent.bts_referentiel_publier(etab, dir, "direction", r).await.unwrap();
    let v2 = ent.bts_referentiel_nouvelle_version(etab, dir, "direction", r, Some(2028)).await.unwrap();
    ent.bts_referentiel_publier(etab, dir, "direction", v2).await.unwrap();
    let eleve = etudiant(&ent, etab).await;
    let cand = |referentiel: Uuid, session: i16| NouveauCandidatBts {
        eleve_id: eleve,
        referentiel_id: referentiel,
        session,
        voie: "scolaire".into(),
        forme: None,
        derogation_forme_objet_id: None,
    };
    // L'ancienne version sert encore 2027, pas 2028 ; la nouvelle ne sert pas 2027.
    assert!(ent.bts_candidat_creer(etab, dir, "direction", &cand(v2, 2027)).await.is_err());
    assert!(ent.bts_candidat_creer(etab, dir, "direction", &cand(r, 2028)).await.is_err());
    ent.bts_candidat_creer(etab, dir, "direction", &cand(r, 2027)).await.unwrap();
}
