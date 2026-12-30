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
    format!(
        "{p}{}",
        Uuid::new_v4().simple().to_string()[..8].to_uppercase()
    )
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
    let spec = format!(
        "S{}",
        Uuid::new_v4().simple().to_string()[..6].to_uppercase()
    );
    // Sans le droit, rien ne s'écrit.
    assert!(matches!(
        ent.bts_referentiels(etab, parent, "parent", Some(unite))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let r = referentiel(&ent, etab, dir, unite, &spec).await;
    ent.bts_epreuve_ajouter(
        etab,
        dir,
        "direction",
        r,
        &epreuve("E1", "U1", 70, false, "ccf"),
    )
    .await
    .unwrap();
    let e2 = ent
        .bts_epreuve_ajouter(
            etab,
            dir,
            "direction",
            r,
            &epreuve("E2", "U2", 49, false, "ponctuel"),
        )
        .await
        .unwrap();
    // 119 crédits : la publication est refusée.
    assert!(ent
        .bts_referentiel_publier(etab, dir, "direction", r)
        .await
        .is_err());
    ent.bts_epreuve_modifier(
        etab,
        dir,
        "direction",
        e2,
        &epreuve("E2", "U2", 50, false, "ponctuel"),
    )
    .await
    .unwrap();
    ent.bts_epreuve_ajouter(
        etab,
        dir,
        "direction",
        r,
        &epreuve("EF1", "UF1", 0, true, "ponctuel"),
    )
    .await
    .unwrap();
    let vue = ent
        .bts_referentiel_lire(etab, dir, "direction", r)
        .await
        .unwrap();
    assert_eq!(vue.referentiel.total_credits_obligatoires, 120);
    ent.bts_referentiel_publier(etab, dir, "direction", r)
        .await
        .unwrap();
    // Publié : plus aucune épreuve ne s'ajoute ni ne se retire.
    assert!(ent
        .bts_epreuve_ajouter(
            etab,
            dir,
            "direction",
            r,
            &epreuve("E3", "U3", 0, false, "ponctuel")
        )
        .await
        .is_err());
    assert!(ent
        .bts_epreuve_supprimer(etab, dir, "direction", e2)
        .await
        .is_err());
    // Une nouvelle version repart en brouillon.
    let v2 = ent
        .bts_referentiel_nouvelle_version(etab, dir, "direction", r, None)
        .await
        .unwrap();
    let d2 = ent
        .bts_referentiel_lire(etab, dir, "direction", v2)
        .await
        .unwrap();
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
    let spec = format!(
        "S{}",
        Uuid::new_v4().simple().to_string()[..6].to_uppercase()
    );
    let r = referentiel(&ent, etab, dir, unite, &spec).await;
    ent.bts_epreuve_ajouter(
        etab,
        dir,
        "direction",
        r,
        &epreuve("E1", "U1", 70, false, "ccf"),
    )
    .await
    .unwrap();
    ent.bts_epreuve_ajouter(
        etab,
        dir,
        "direction",
        r,
        &epreuve("E2", "U2", 50, false, "ponctuel"),
    )
    .await
    .unwrap();
    ent.bts_referentiel_publier(etab, dir, "direction", r)
        .await
        .unwrap();
    let eleve = etudiant(&ent, etab).await;
    let candidat = ent
        .bts_candidat_creer(
            etab,
            dir,
            "direction",
            &NouveauCandidatBts {
                eleve_id: eleve,
                referentiel_id: r,
                session: 2027,
                voie: "scolaire".into(),
                forme: None,
                derogation_forme_objet_id: None,
            },
        )
        .await
        .unwrap();
    let jour = aujourdhui();
    // Sans habilitation : tout en ponctuel.
    let a = ent
        .bts_modes_deduire(etab, dir, "direction", candidat, jour)
        .await
        .unwrap();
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
    ent.bts_habilitation_declarer(etab, dir, "direction", &hab)
        .await
        .unwrap();
    // Une seconde habilitation sur la même voie et la même période est refusée.
    assert!(ent
        .bts_habilitation_declarer(etab, dir, "direction", &hab)
        .await
        .is_err());
    let a = ent
        .bts_modes_deduire(etab, dir, "direction", candidat, jour)
        .await
        .unwrap();
    assert_eq!(
        a.iter().find(|m| m.epreuve_code == "E1").unwrap().propose,
        "ccf"
    );
    assert_eq!(
        a.iter().find(|m| m.epreuve_code == "E2").unwrap().propose,
        "ponctuel"
    );
    // Un arrêté du recteur sans pièce est refusé.
    let arrete = NouvelleHabilitationBts {
        fondement: "arrete_recteur".into(),
        voie: "apprentissage".into(),
        ..hab
    };
    assert!(ent
        .bts_habilitation_declarer(etab, dir, "direction", &arrete)
        .await
        .is_err());
    // Appliquer garde l'historique : une version par épreuve.
    assert_eq!(
        ent.bts_modes_appliquer(etab, dir, "direction", candidat, jour)
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        ent.bts_modes(etab, dir, "direction", candidat)
            .await
            .unwrap()
            .len(),
        2
    );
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
    let spec = format!(
        "S{}",
        Uuid::new_v4().simple().to_string()[..6].to_uppercase()
    );
    let r = referentiel(&ent, etab, dir, unite, &spec).await;
    ent.bts_epreuve_ajouter(
        etab,
        dir,
        "direction",
        r,
        &epreuve("E1", "U1", 120, false, "ponctuel"),
    )
    .await
    .unwrap();
    ent.bts_referentiel_publier(etab, dir, "direction", r)
        .await
        .unwrap();
    let v2 = ent
        .bts_referentiel_nouvelle_version(etab, dir, "direction", r, Some(2028))
        .await
        .unwrap();
    ent.bts_referentiel_publier(etab, dir, "direction", v2)
        .await
        .unwrap();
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
    assert!(ent
        .bts_candidat_creer(etab, dir, "direction", &cand(v2, 2027))
        .await
        .is_err());
    assert!(ent
        .bts_candidat_creer(etab, dir, "direction", &cand(r, 2028))
        .await
        .is_err());
    ent.bts_candidat_creer(etab, dir, "direction", &cand(r, 2027))
        .await
        .unwrap();
}

/// Classe d'essai dans l'année courante, rattachée au BTS ; l'élève y est affecté depuis le début.
async fn classe_bts(
    ent: &PgEnt,
    etab: Uuid,
    dir: Uuid,
    unite: Uuid,
    referentiel: Uuid,
    eleve: Uuid,
) -> (Uuid, Uuid) {
    let annee: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let classe = Uuid::new_v4();
    let nom = code("C");
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, $4, $4)")
        .bind(classe)
        .bind(etab)
        .bind(annee)
        .bind(&nom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, eleve_id, classe_id, date_debut, annee_id) VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(classe)
        .bind(aujourdhui() - Duration::days(60))
        .bind(annee)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let c = ent
        .bts_classe_rattacher(
            etab,
            dir,
            "direction",
            &NouvelleClasseBts {
                unite_id: unite,
                annee_id: annee,
                classe_id: classe,
                annee_formation: 1,
                referentiel_id: referentiel,
            },
        )
        .await
        .unwrap();
    (c, annee)
}

#[tokio::test]
async fn bts_credits_attestation_tableau_et_mon_bts() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    donner(
        &ent,
        etab,
        dir,
        &["postbac.unites", "postbac.bts", "postbac.credits"],
    )
    .await;
    let unite = unite_bts(&ent, etab, dir).await;
    let spec = format!(
        "S{}",
        Uuid::new_v4().simple().to_string()[..6].to_uppercase()
    );
    let r = referentiel(&ent, etab, dir, unite, &spec).await;
    let e1 = ent
        .bts_epreuve_ajouter(
            etab,
            dir,
            "direction",
            r,
            &epreuve("E1", "U1", 70, false, "ccf"),
        )
        .await
        .unwrap();
    ent.bts_epreuve_ajouter(
        etab,
        dir,
        "direction",
        r,
        &epreuve("E2", "U2", 50, false, "ponctuel"),
    )
    .await
    .unwrap();
    ent.bts_referentiel_publier(etab, dir, "direction", r)
        .await
        .unwrap();
    let eleve = etudiant(&ent, etab).await;
    ent.bts_candidat_creer(
        etab,
        dir,
        "direction",
        &NouveauCandidatBts {
            eleve_id: eleve,
            referentiel_id: r,
            session: 2027,
            voie: "scolaire".into(),
            forme: None,
            derogation_forme_objet_id: None,
        },
    )
    .await
    .unwrap();
    let (classe, annee) = classe_bts(&ent, etab, dir, unite, r, eleve).await;
    let jour = aujourdhui();

    // Sans droit de crédits, rien.
    assert!(matches!(
        ent.bts_credits_proposition(etab, parent, "parent", eleve, r)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Rien à attester tant qu'aucune unité n'est validée.
    let att = NouvelleAttestationBts {
        referentiel_id: r,
        conseil_consulte_le: jour,
        conseil_classe_id: None,
    };
    assert!(ent
        .bts_attestation_delivrer(etab, dir, "direction", eleve, &att, jour)
        .await
        .is_err());
    let p = ent
        .bts_credits_proposition(etab, dir, "direction", eleve, r)
        .await
        .unwrap();
    assert!(p.iter().all(|c| c.propose_fondement.is_none()));
    // Un relevé officiel (bénéfice) propose le crédit.
    let releve = ent
        .bts_piece_deposer(
            etab,
            dir,
            "direction",
            &DepotPiece {
                nom: "releve.png".into(),
                mime_type: "image/png".into(),
                contenu_base64: PNG_1PX.into(),
            },
        )
        .await
        .unwrap();
    ent.bts_benefice_saisir(
        etab,
        dir,
        "direction",
        &NouveauBenefice {
            eleve_id: eleve,
            specialite_code: spec.clone(),
            epreuve_code: "E1".into(),
            note_centiemes: 1200,
            session_obtention: 2026,
            forme_origine: "globale".into(),
            releve_objet_id: releve,
        },
    )
    .await
    .unwrap();
    let p = ent
        .bts_credits_proposition(etab, dir, "direction", eleve, r)
        .await
        .unwrap();
    assert_eq!(
        p.iter()
            .find(|c| c.epreuve_id == e1)
            .unwrap()
            .propose_fondement
            .as_deref(),
        Some("benefice")
    );
    let n = ent
        .bts_credits_decider(
            etab,
            dir,
            "direction",
            eleve,
            &DecisionCredits {
                referentiel_id: r,
                preuve_objet_id: Some(releve),
                lignes: vec![LigneCredit {
                    epreuve_id: e1,
                    acquis: true,
                    fondement: "benefice".into(),
                    motif: None,
                }],
            },
        )
        .await
        .unwrap();
    assert_eq!(n, 1);
    let a1 = ent
        .bts_attestation_delivrer(etab, dir, "direction", eleve, &att, jour)
        .await
        .unwrap();
    // Diplôme : les 120 crédits, puis une attestation qui remplace la première.
    assert!(ent
        .bts_credits_diplome(
            etab,
            dir,
            "direction",
            eleve,
            &DiplomeObtenu {
                referentiel_id: r,
                preuve_objet_id: None,
                reference: None
            }
        )
        .await
        .is_err());
    ent.bts_credits_diplome(
        etab,
        dir,
        "direction",
        eleve,
        &DiplomeObtenu {
            referentiel_id: r,
            preuve_objet_id: None,
            reference: Some("Jury de juin".into()),
        },
    )
    .await
    .unwrap();
    let a2 = ent
        .bts_attestation_delivrer(etab, dir, "direction", eleve, &att, jour)
        .await
        .unwrap();
    let liste = ent
        .bts_attestations(etab, dir, "direction", eleve)
        .await
        .unwrap();
    assert_eq!(
        liste
            .iter()
            .find(|a| a.id == a1)
            .map(|a| (a.total_credits, a.remplacee)),
        Some((70, true))
    );
    assert_eq!(
        liste
            .iter()
            .find(|a| a.id == a2)
            .map(|a| (a.total_credits, a.remplacee)),
        Some((120, false))
    );
    let pdf = ent
        .bts_attestation_pdf(etab, dir, "direction", a2)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    // Un tiers ne lit pas le PDF.
    assert!(ent
        .bts_attestation_pdf(etab, parent, "parent", a2)
        .await
        .is_err());

    // L'étudiant voit ses crédits et ses attestations ; un tiers « introuvable ».
    let compte = compte_eleve(&ent, etab, eleve).await;
    let moi = ent
        .bts_moi(etab, compte, "eleve", None, jour)
        .await
        .unwrap();
    assert_eq!(moi[0].total_credits, 120);
    assert_eq!(moi[0].attestations.len(), 2);
    assert!(ent
        .bts_attestation_pdf(etab, compte, "eleve", a2)
        .await
        .is_ok());
    assert!(ent
        .bts_moi(etab, parent, "parent", Some(eleve), jour)
        .await
        .is_err());
    // Un compte d'élève sans dossier : liste vide, pas une erreur (le menu la demande à chaque page).
    assert!(ent
        .bts_moi(etab, Uuid::new_v4(), "eleve", None, jour)
        .await
        .unwrap()
        .is_empty());

    // Écrans de pilotage : contrôle des stages, pondération, tableau.
    let st = ent
        .bts_stages_controle(etab, dir, "direction", classe, jour)
        .await
        .unwrap();
    assert_eq!(st.len(), 1);
    assert!(!st[0].sous_minimum);
    let p = ent
        .bts_ponderation(etab, dir, "direction", annee, jour)
        .await
        .unwrap();
    assert_eq!(p.coefficient_centiemes, 125);
    ent.bts_alerte_habilitation_regler(etab, dir, "direction", 90)
        .await
        .unwrap();
    let t = ent.bts_tableau(etab, dir, "direction", jour).await.unwrap();
    assert_eq!(t.alerte_habilitation_jours, 90);
    assert!(t.candidats_actifs >= 1 && t.candidats_sans_mode >= 1);

    // L'avis à l'étudiant n'exige aucun lien de famille.
    ent.bts_attestation_delivrer(etab, dir, "direction", eleve, &att, jour)
        .await
        .unwrap();
    let droits: Vec<Option<String>> = sqlx::query_scalar("SELECT droit_requis FROM ent_notification_envoi WHERE etablissement_id = $1 AND destinataire_user_id = $2")
        .bind(etab)
        .bind(compte)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert!(!droits.is_empty() && droits.iter().all(Option::is_none));
    // Un retrait rend les attestations concernées caduques.
    ent.bts_credits_decider(
        etab,
        dir,
        "direction",
        eleve,
        &DecisionCredits {
            referentiel_id: r,
            preuve_objet_id: None,
            lignes: vec![LigneCredit {
                epreuve_id: e1,
                acquis: false,
                fondement: "retrait".into(),
                motif: Some("Fraude".into()),
            }],
        },
    )
    .await
    .unwrap();
    assert!(ent
        .bts_attestations(etab, dir, "direction", eleve)
        .await
        .unwrap()
        .iter()
        .all(|a| a.remplacee));
    // Un titulaire dont aucun enfant n'est candidat ne voit rien.
    assert!(ent
        .bts_moi(etab, parent, "parent", None, jour)
        .await
        .unwrap()
        .is_empty());

    // Titulaire d'un étudiant mineur : il voit le dossier, sauf si la direction lui ferme la rubrique « notes ».
    let lea = cast.eleve_lea_id;
    ent.bts_candidat_creer(
        etab,
        dir,
        "direction",
        &NouveauCandidatBts {
            eleve_id: lea,
            referentiel_id: r,
            session: 2027,
            voie: "scolaire".into(),
            forme: None,
            derogation_forme_objet_id: None,
        },
    )
    .await
    .unwrap();
    let vus = ent
        .bts_moi(etab, parent, "parent", None, jour)
        .await
        .unwrap();
    assert_eq!(
        vus.iter().map(|d| d.eleve_id).collect::<Vec<_>>(),
        vec![lea]
    );
    sqlx::query(
        "INSERT INTO ent_eleve_lien_droit (id, etablissement_id, lien_id, droit_code, accorde, motif, decide_par)
         SELECT gen_random_uuid(), l.etablissement_id, l.id, 'notes', false, 'Essai', $3 FROM ent_eleve_lien l
           JOIN ent_eleve_lien_rubrique v ON v.etablissement_id = l.etablissement_id AND v.id = l.id AND v.rubrique = 'notes'
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND v.user_id = $4
         ON CONFLICT (etablissement_id, lien_id, droit_code) DO UPDATE SET accorde = false",
    )
    .bind(etab)
    .bind(lea)
    .bind(dir)
    .bind(parent)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent
        .bts_moi(etab, parent, "parent", None, jour)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .bts_moi(etab, parent, "parent", Some(lea), jour)
        .await
        .is_err());
}

const PNG_1PX: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";

async fn compte_eleve(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let user = Uuid::new_v4();
    let email = format!("bts-{}@test.invalid", user.simple());
    sqlx::query("INSERT INTO ent_user (id, email, display_name, password_hash, created_at, updated_at) VALUES ($1, $2, 'Étudiante', 'x', now(), now())")
        .bind(user)
        .bind(&email)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())")
        .bind(user)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    user
}
