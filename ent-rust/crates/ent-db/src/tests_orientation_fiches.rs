//! Socle 23, lots B8b, B8c et B9 : le circuit d'une fiche de dialogue, éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::service::PgEnt;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_types::orientation::*;
use uuid::Uuid;
use webauthn_authenticator_rs::{softpasskey::SoftPasskey, WebauthnAuthenticator};

const DIR: &str = "direction";
const ADM: &str = "administratif";
const PAR: &str = "parent";

struct Cadre {
    campagne: Uuid,
    d_seconde: Uuid,
    d_pro: Uuid,
    question: Uuid,
    choix: Vec<Uuid>,
    fiche: Uuid,
    eleve: Uuid,
}

/// Une campagne active, une question obligatoire sur la seconde, un élève mineur à deux responsables.
async fn cadre(
    ent: &PgEnt,
    etab: Uuid,
    dir: Uuid,
    p1: Uuid,
    p2: Uuid,
    maintenant: DateTime<Utc>,
) -> Cadre {
    let pool = ent.pool_verif();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(NaiveDate::from_ymd_opt(2026, 10, 1).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
    let niveau = Uuid::new_v4();
    let s = Uuid::new_v4().simple().to_string()[..8].to_string();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Niveau fiches')")
        .bind(niveau).bind(etab).bind(format!("F{s}")).execute(pool).await.unwrap();
    let mut dest = Vec::new();
    for (code, nature) in [("seconde", "niveau"), ("pro", "voie")] {
        let d = ent
            .creer_destination_a(
                etab,
                dir,
                DIR,
                &DestinationSaisieDto {
                    code: format!("{code}_{s}"),
                    libelle: format!("Vers {code}"),
                    nature: nature.into(),
                    interne: true,
                    niveau_cible_id: None,
                    ordre: 0,
                },
                maintenant,
            )
            .await
            .unwrap();
        dest.push(d.id);
    }
    let etape = |n: &str, de: i64, a: i64| EtapeSaisieDto {
        nature: n.into(),
        ouvre_le: maintenant + Duration::days(de),
        ferme_le: maintenant + Duration::days(a),
    };
    let c = ent
        .creer_campagne_a(
            etab,
            dir,
            DIR,
            &CampagneSaisieDto {
                annee_id: annee,
                niveau_id: niveau,
                libelle: "Troisième".into(),
                gabarit_code: "fiche_dialogue".into(),
                mode: "famille_dabord".into(),
                destinations: vec![
                    CampagneDestinationDto {
                        destination_id: dest[0],
                        par_defaut: true,
                    },
                    CampagneDestinationDto {
                        destination_id: dest[1],
                        par_defaut: false,
                    },
                ],
                etapes: vec![
                    etape("demande_definitive", -1, 30),
                    etape("decision", 31, 40),
                ],
            },
            maintenant,
        )
        .await
        .unwrap();
    let question = ent
        .orientation_question_creer_for_actor(
            etab,
            dir,
            DIR,
            c.id,
            QuestionSaisieDto {
                destination_id: Some(dest[0]),
                nature: "specialite".into(),
                libelle: "Deux spécialités".into(),
                min_choix: 2,
                max_choix: 2,
                choix: vec!["Mathématiques".into(), "SVT".into(), "SES".into()],
            },
        )
        .await
        .unwrap();
    let choix: Vec<Uuid> = ent
        .orientation_questions_for_actor(etab, dir, DIR, c.id)
        .await
        .unwrap()[0]
        .choix
        .iter()
        .map(|x| x.id)
        .collect();
    // La passkey par geste a son propre test ; les autres parcours s'en passent.
    exiger_passkey(ent, etab, c.id, false).await;
    ent.activer_campagne_a(etab, dir, DIR, c.id, maintenant)
        .await
        .unwrap();
    assert!(
        refus(
            ent.orientation_question_supprimer_for_actor(etab, dir, DIR, question)
                .await
        ),
        "figée hors brouillon"
    );
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, created_at, updated_at) VALUES ($1, $2, 'Dialogue', 'Camille', 'actif', (now() - interval '14 years')::date, now(), now())")
        .bind(eleve).bind(etab).execute(pool).await.unwrap();
    for (u, lien) in [(p1, "mere"), (p2, "pere")] {
        ent.link_parent(crate::foyer_repo::CreateLien {
            etablissement_id: etab,
            eleve_id: eleve,
            user_id: u,
            foyer_id: None,
            lien: lien.into(),
            peut_voir_notes: true,
            peut_voir_vs: true,
            peut_justifier_absence: true,
            peut_autoriser_sorties: true,
            est_payeur: false,
            part_paiement: None,
        })
        .await
        .unwrap();
    }
    let fiche = ent
        .orientation_fiche_ajouter_for_actor(etab, dir, DIR, c.id, eleve)
        .await
        .unwrap();
    Cadre {
        campagne: c.id,
        d_seconde: dest[0],
        d_pro: dest[1],
        question,
        choix,
        fiche,
        eleve,
    }
}

async fn exiger_passkey(ent: &PgEnt, etab: Uuid, campagne: Uuid, exigee: bool) {
    sqlx::query(
        "UPDATE orn_campagne SET passkey_exigee = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(campagne)
    .bind(exigee)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

fn origine() -> url::Url {
    url::Url::parse("http://localhost:3000").unwrap()
}

async fn enroler(ent: &PgEnt, etab: Uuid, compte: Uuid) -> WebauthnAuthenticator<SoftPasskey> {
    let mut dev = WebauthnAuthenticator::new(SoftPasskey::new(true));
    let (jeton, options) = ent
        .passkey_register_start_for_actor(etab, compte)
        .await
        .unwrap();
    let ccr: ent_auth::CreationChallengeResponse = serde_json::from_value(options).unwrap();
    let reg = dev.do_registration(origine(), ccr).unwrap();
    ent.passkey_register_finish_for_actor(etab, compte, &jeton, &reg, Some("Clé".into()))
        .await
        .unwrap();
    dev
}

fn signer(
    dev: &mut WebauthnAuthenticator<SoftPasskey>,
    defi: &DefiOrientationDto,
) -> PreuvePasskeyDto {
    let rcr: ent_auth::RequestChallengeResponse =
        serde_json::from_value(defi.options.clone()).unwrap();
    let assertion = dev.do_authentication(origine(), rcr).unwrap();
    PreuvePasskeyDto {
        defi_id: defi.defi_id,
        credential: serde_json::to_value(assertion).unwrap(),
    }
}

fn depot(c: &Cadre, destination: Uuid, choix: &[Uuid]) -> DepotSaisieDto {
    let reponses = if destination == c.d_seconde {
        vec![ReponseQuestionSaisieDto {
            question_id: c.question,
            choix: choix.to_vec(),
            texte: None,
        }]
    } else {
        vec![]
    };
    DepotSaisieDto {
        etape: "demande_definitive".into(),
        voeux: vec![VoeuSaisieDto {
            destination_id: destination,
            etablissement_souhaite: None,
            reponses,
        }],
        commentaire: Some("Projet".into()),
        signature: "Parent Un".into(),
        piece: None,
        remplace_en_ligne: false,
    }
}

#[tokio::test]
async fn circuit_complet_jusqu_a_l_appel() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let now = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, now).await;

    // La famille voit sa fiche ; un autre parent sans lien, non.
    let mes = ent
        .orientation_mes_fiches_for_actor(etab, p1, PAR, now)
        .await
        .unwrap();
    assert!(mes.iter().any(|m| m.id == c.fiche && m.a_faire));
    // Question obligatoire : exactement deux spécialités.
    assert!(refus(
        ent.orientation_deposer_for_actor(
            etab,
            p1,
            PAR,
            c.fiche,
            depot(&c, c.d_seconde, &c.choix[..1]),
            now
        )
        .await
    ));
    ent.orientation_deposer_for_actor(
        etab,
        p1,
        PAR,
        c.fiche,
        depot(&c, c.d_seconde, &c.choix[..2]),
        now,
    )
    .await
    .unwrap();
    let f = ent
        .orientation_dialogue_fiche_for_actor(etab, p2, PAR, c.fiche, now)
        .await
        .unwrap();
    assert_eq!(f.statut, "attente_second");
    assert!(f.actions.confirmer && !f.actions.decider);
    assert_eq!(f.depots[0].voeux[0].reponses.len(), 1);
    // Le vœu est recopié pour le conseil.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_voeu_inscription WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(c.eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);

    // Désaccord : motivé, bloque le gel, la direction tranche.
    assert!(refus(
        ent.orientation_confirmer_for_actor(etab, p2, PAR, c.fiche, false, None, now)
            .await
    ));
    assert!(
        refus(
            ent.orientation_confirmer_for_actor(etab, p1, PAR, c.fiche, true, None, now)
                .await
        ),
        "pas soi-même"
    );
    ent.orientation_confirmer_for_actor(
        etab,
        p2,
        PAR,
        c.fiche,
        false,
        Some("Je préfère le professionnel".into()),
        now,
    )
    .await
    .unwrap();
    assert_eq!(
        ent.orientation_tableau_for_actor(etab, adm, ADM, c.campagne, now)
            .await
            .unwrap()[0]
            .statut,
        "conflit"
    );
    let csv = ent
        .orientation_export_csv_for_actor(etab, adm, ADM, c.campagne, now)
        .await
        .unwrap();
    assert!(csv.starts_with('\u{feff}'), "{csv}");
    assert_eq!(csv.lines().count(), 2, "{csv}");
    assert!(csv.lines().nth(1).unwrap().contains(';'));
    assert!(refus(
        ent.orientation_campagne_passer_for_actor(etab, dir, DIR, c.campagne, "geler", now)
            .await
    ));
    assert!(interdit(
        ent.orientation_resoudre_for_actor(
            etab,
            adm,
            ADM,
            c.fiche,
            "maintien_famille",
            "non".into(),
            now
        )
        .await
    ));
    ent.orientation_resoudre_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        "maintien_famille",
        "Entretien tenu".into(),
        now,
    )
    .await
    .unwrap();

    // Le conseil propose ; la famille ne voit rien avant publication ; seule la direction publie.
    let avis = |d, a: &str, m: Option<&str>| {
        vec![AvisSaisieDto {
            destination_id: d,
            avis: a.into(),
            options: None,
            motif: m.map(Into::into),
        }]
    };
    assert!(refus(
        ent.orientation_avis_preparer_for_actor(
            etab,
            adm,
            ADM,
            c.fiche,
            "proposition",
            avis(c.d_seconde, "defavorable", None)
        )
        .await
    ));
    ent.orientation_avis_preparer_for_actor(
        etab,
        adm,
        ADM,
        c.fiche,
        "proposition",
        avis(c.d_seconde, "defavorable", Some("Résultats")),
    )
    .await
    .unwrap();
    assert!(ent
        .orientation_dialogue_fiche_for_actor(etab, p1, PAR, c.fiche, now)
        .await
        .unwrap()
        .avis
        .is_empty());
    assert!(interdit(
        ent.orientation_avis_publier_for_actor(
            etab,
            adm,
            ADM,
            c.campagne,
            None,
            "proposition",
            now
        )
        .await
    ));
    assert_eq!(
        ent.orientation_avis_publier_for_actor(
            etab,
            dir,
            DIR,
            c.campagne,
            None,
            "proposition",
            now
        )
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        ent.orientation_dialogue_fiche_for_actor(etab, p1, PAR, c.fiche, now)
            .await
            .unwrap()
            .avis
            .len(),
        1
    );
    assert_eq!(
        ent.orientation_decider_conformes_for_actor(etab, dir, DIR, c.campagne, now)
            .await
            .unwrap(),
        0
    );

    // Décision contraire : motivée.
    assert!(refus(
        ent.orientation_decider_for_actor(etab, dir, DIR, c.fiche, c.d_pro, None, None, now)
            .await
    ));
    ent.orientation_decider_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        c.d_pro,
        Some("Les acquis ne permettent pas la seconde.".into()),
        None,
        now,
    )
    .await
    .unwrap();
    let f = ent
        .orientation_dialogue_fiche_for_actor(etab, p1, PAR, c.fiche, now)
        .await
        .unwrap();
    assert!(f.actions.repondre_decision && f.actions.deposer.is_none());
    assert!(
        !f.decision.as_ref().unwrap().conforme
            && f.decision.as_ref().unwrap().limite_reponse > now.date_naive()
    );
    let (nom, octets) = ent
        .orientation_pdf_for_actor(etab, p1, PAR, c.fiche, "decision", now)
        .await
        .unwrap();
    assert!(nom.ends_with(".pdf") && octets.starts_with(b"%PDF"));

    // Refus : ouvre l'appel ; une seule réponse.
    assert!(refus(
        ent.orientation_repondre_decision_for_actor(etab, p2, PAR, c.fiche, false, None, None, now)
            .await
    ));
    ent.orientation_repondre_decision_for_actor(
        etab,
        p2,
        PAR,
        c.fiche,
        false,
        Some("Nous contestons".into()),
        None,
        now,
    )
    .await
    .unwrap();
    // L'accord d'un responsable ne ferme pas l'appel de l'autre, et personne ne retire l'appel d'autrui.
    assert!(interdit(
        ent.orientation_appel_retirer_for_actor(etab, p1, PAR, c.fiche, None, now)
            .await
    ));
    ent.orientation_repondre_decision_for_actor(etab, p1, PAR, c.fiche, true, None, None, now)
        .await
        .unwrap();
    assert_eq!(
        ent.orientation_dialogue_fiche_for_actor(etab, p1, PAR, c.fiche, now)
            .await
            .unwrap()
            .statut,
        "appel"
    );
    assert!(
        refus(
            ent.orientation_decider_for_actor(
                etab,
                dir,
                DIR,
                c.fiche,
                c.d_seconde,
                None,
                Some("x".into()),
                now
            )
            .await
        ),
        "appel en cours"
    );
    ent.orientation_appel_completer_for_actor(
        etab,
        adm,
        ADM,
        c.fiche,
        Some("Commission".into()),
        None,
        Some("Bulletins".into()),
        None,
        now,
    )
    .await
    .unwrap();
    let piece = ent
        .orientation_dialogue_fiche_for_actor(etab, adm, ADM, c.fiche, now)
        .await
        .unwrap()
        .appel
        .unwrap()
        .pieces[0]
        .id;
    ent.orientation_appel_completer_for_actor(
        etab,
        adm,
        ADM,
        c.fiche,
        None,
        None,
        None,
        Some(piece),
        now,
    )
    .await
    .unwrap();
    ent.orientation_appel_passer_for_actor(etab, adm, ADM, c.fiche, "transmettre", now)
        .await
        .unwrap();
    ent.orientation_appel_decider_for_actor(etab, dir, DIR, c.fiche, Some(c.d_seconde), None, now)
        .await
        .unwrap();
    ent.orientation_appel_passer_for_actor(etab, dir, DIR, c.fiche, "clore", now)
        .await
        .unwrap();
    assert!(
        refus(
            ent.orientation_appel_completer_for_actor(
                etab,
                adm,
                ADM,
                c.fiche,
                Some("x".into()),
                None,
                None,
                None,
                now
            )
            .await
        ) || ent
            .orientation_appel_completer_for_actor(
                etab,
                adm,
                ADM,
                c.fiche,
                Some("x".into()),
                None,
                None,
                None,
                now
            )
            .await
            .is_err(),
        "appel clos en lecture seule"
    );
    let f = ent
        .orientation_dialogue_fiche_for_actor(etab, p1, PAR, c.fiche, now)
        .await
        .unwrap();
    assert_eq!(f.statut, "definitive");
    assert_eq!(f.appel.unwrap().issue.as_deref(), Some("reformation"));
    ent.orientation_campagne_passer_for_actor(etab, dir, DIR, c.campagne, "geler", now)
        .await
        .unwrap();
    ent.orientation_campagne_passer_for_actor(etab, dir, DIR, c.campagne, "clore", now)
        .await
        .unwrap();
}

#[tokio::test]
async fn accord_tacite_et_decision_conforme() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let now = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, now).await;
    ent.orientation_deposer_for_actor(
        etab,
        p1,
        PAR,
        c.fiche,
        depot(&c, c.d_seconde, &c.choix[..2]),
        now,
    )
    .await
    .unwrap();
    // Sans ouverture de la fiche par le second responsable, aucun accord tacite, même longtemps après.
    assert_eq!(
        ent.orientation_dialogue_fiche_for_actor(etab, adm, ADM, c.fiche, now + Duration::days(25))
            .await
            .unwrap()
            .depots[0]
            .etat_accord,
        "en_attente_second"
    );
    ent.orientation_dialogue_fiche_for_actor(etab, p2, PAR, c.fiche, now)
        .await
        .unwrap();
    // Il a ouvert la fiche : tacite après 10 jours pleins, pas avant.
    let tard = now + Duration::days(11);
    assert_eq!(
        ent.orientation_dialogue_fiche_for_actor(etab, adm, ADM, c.fiche, now + Duration::days(9))
            .await
            .unwrap()
            .depots[0]
            .etat_accord,
        "en_attente_second"
    );
    assert_eq!(
        ent.orientation_dialogue_fiche_for_actor(etab, adm, ADM, c.fiche, tard)
            .await
            .unwrap()
            .depots[0]
            .etat_accord,
        "accord_tacite"
    );
    ent.orientation_avis_preparer_for_actor(
        etab,
        adm,
        ADM,
        c.fiche,
        "proposition",
        vec![AvisSaisieDto {
            destination_id: c.d_seconde,
            avis: "favorable".into(),
            options: None,
            motif: None,
        }],
    )
    .await
    .unwrap();
    ent.orientation_avis_publier_for_actor(etab, dir, DIR, c.campagne, None, "proposition", tard)
        .await
        .unwrap();
    assert_eq!(
        ent.orientation_decider_conformes_for_actor(etab, dir, DIR, c.campagne, tard)
            .await
            .unwrap(),
        1
    );
    // Une nouvelle identification par passkey est exigée pour chaque geste.
    exiger_passkey(&ent, etab, c.campagne, true).await;
    let mut cle = enroler(&ent, etab, p1).await;
    let repondre = |preuve| {
        ent.orientation_repondre_decision_for_actor(
            etab, p1, PAR, c.fiche, true, None, preuve, tard,
        )
    };
    assert!(
        refus(repondre(None).await),
        "une session ouverte ne suffit pas"
    );
    let defi = ent
        .orientation_defi_decision_for_actor(etab, p1, PAR, c.fiche, "contester")
        .await
        .unwrap();
    assert!(
        refus(repondre(Some(signer(&mut cle, &defi))).await),
        "le défi d'un refus ne vaut pas acceptation"
    );
    let defi = ent
        .orientation_defi_decision_for_actor(etab, p1, PAR, c.fiche, "accepter")
        .await
        .unwrap();
    let preuve = signer(&mut cle, &defi);
    repondre(Some(preuve.clone())).await.unwrap();
    assert!(
        refus(repondre(Some(preuve)).await),
        "un défi ne sert qu'une fois"
    );
    exiger_passkey(&ent, etab, c.campagne, false).await;
    // Un seul responsable a répondu : rien n'est définitif, et le temps n'y change rien.
    assert_eq!(
        ent.orientation_dialogue_fiche_for_actor(etab, adm, ADM, c.fiche, tard)
            .await
            .unwrap()
            .statut,
        "attente_reponse"
    );
    ent.orientation_repondre_decision_for_actor(etab, p2, PAR, c.fiche, true, None, None, tard)
        .await
        .unwrap();
    assert_eq!(
        ent.orientation_dialogue_fiche_for_actor(etab, p2, PAR, c.fiche, tard)
            .await
            .unwrap()
            .statut,
        "definitive"
    );
    // Un avenant est motivé et rouvre la réponse.
    assert!(refus(
        ent.orientation_decider_for_actor(etab, dir, DIR, c.fiche, c.d_seconde, None, None, tard)
            .await
    ));
    ent.orientation_decider_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        c.d_seconde,
        None,
        Some("Correction d'une erreur".into()),
        tard,
    )
    .await
    .unwrap();
    assert_eq!(
        ent.orientation_dialogue_fiche_for_actor(etab, p2, PAR, c.fiche, tard)
            .await
            .unwrap()
            .statut,
        "attente_reponse"
    );
    // Un élève non lié ne lit pas la fiche.
    let autre = cast
        .eleves
        .iter()
        .find_map(|e| e.compte.as_ref().map(|c| c.user_id));
    if let Some(u) = autre {
        assert!(ent
            .orientation_dialogue_fiche_for_actor(etab, u, "eleve", c.fiche, tard)
            .await
            .is_err());
    }
}

const PDF: &str = "JVBERi0xLjQKJSVFT0YK";

/// Un second responsable sans compte compte comme les autres : il n'est ni ignoré ni réputé d'accord, et le silence ne
/// vaut jamais acceptation sans le constat de la direction.
#[tokio::test]
async fn responsable_sans_compte_et_silence_constate() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let t = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, t).await;
    let pool = ent.pool_verif();
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email) VALUES ($1,$2,'Dialogue','Alex',$3)")
        .bind(personne).bind(etab).bind(format!("alex.{}@example.test", &personne.simple().to_string()[..8]))
        .execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, autorite_parentale) VALUES ($1,$2,$3,$4,'tuteur',true)")
        .bind(Uuid::new_v4()).bind(etab).bind(c.eleve).bind(personne).execute(pool).await.unwrap();

    ent.orientation_deposer_for_actor(etab, p1, PAR, c.fiche, depot(&c, c.d_pro, &[]), t)
        .await
        .unwrap();
    ent.orientation_confirmer_for_actor(etab, p2, PAR, c.fiche, true, None, t)
        .await
        .unwrap();
    let f = ent
        .orientation_dialogue_fiche_for_actor(etab, adm, ADM, c.fiche, t + Duration::days(20))
        .await
        .unwrap();
    assert_eq!(f.depots[0].etat_accord, "en_attente_second");
    // La signature vient du compte, pas du champ saisi.
    assert_ne!(f.depots[0].signataire, "Parent Un");
    // L'empreinte se recalcule à partir de ce qui est conservé.
    let ok: bool = sqlx::query_scalar(&format!(
        "SELECT bool_and(d.empreinte = encode(sha256(convert_to({}, 'UTF8')), 'hex')) FROM orn_depot d WHERE d.fiche_id = $1",
        crate::orientation_fiches::SQL_SOURCE_EMPREINTE
    ))
    .bind(c.fiche)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(ok);

    // Le papier exige la pièce signée et ne remplace pas en silence un dépôt en ligne.
    let mut papier = depot(&c, c.d_pro, &[]);
    papier.signature = "Alex Dialogue".into();
    assert!(ent
        .orientation_deposer_for_actor(etab, adm, ADM, c.fiche, papier.clone(), t)
        .await
        .is_err());
    papier.piece = Some(PDF.into());
    assert!(ent
        .orientation_deposer_for_actor(etab, adm, ADM, c.fiche, papier.clone(), t)
        .await
        .is_err());
    papier.remplace_en_ligne = true;
    ent.orientation_deposer_for_actor(etab, adm, ADM, c.fiche, papier, t)
        .await
        .unwrap();

    ent.orientation_decider_for_actor(etab, dir, DIR, c.fiche, c.d_pro, None, None, t)
        .await
        .unwrap();
    let longtemps = t + Duration::days(30);
    let vu = |quand| ent.orientation_dialogue_fiche_for_actor(etab, dir, DIR, c.fiche, quand);
    assert_eq!(
        vu(longtemps).await.unwrap().statut,
        "a_notifier",
        "rien n'est réputé sans notification"
    );
    assert!(ent
        .orientation_constater_for_actor(etab, dir, DIR, c.fiche, "Silence".into(), longtemps)
        .await
        .is_err());
    ent.orientation_remise_main_propre_for_actor(
        etab,
        adm,
        ADM,
        c.fiche,
        RemiseSaisieDto {
            titulaire: personne,
            piece: PDF.into(),
        },
        t,
    )
    .await
    .unwrap();
    // La pièce signée va au tiroir administratif : ni l'autre responsable ni l'élève ne l'ouvrent.
    let pieces: Vec<_> = ent
        .list_documents_meta_eleve_for_actor(etab, adm, ADM, c.eleve)
        .await
        .unwrap()
        .into_iter()
        .map(|(d, _)| d)
        .filter(|d| d.source == "orientation")
        .collect();
    assert!(!pieces.is_empty());
    for d in &pieces {
        assert!(
            !ent.actor_can_read_document(etab, p1, PAR, d).await.unwrap(),
            "{}",
            d.titre
        );
        assert!(ent
            .actor_can_read_document(etab, adm, ADM, d)
            .await
            .unwrap());
    }
    let f = vu(longtemps).await.unwrap();
    assert_eq!(f.statut, "delai_passe");
    assert!(f.actions.constater);
    assert_eq!(f.decision.unwrap().titulaires.len(), 3);
    // Ce responsable reçoit ensuite un compte : c'est la même personne, sa notification sur papier reste acquise.
    let compte = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name) VALUES ($1, $2, 'x', 'Alex Dialogue')")
        .bind(compte)
        .bind(format!("compte.{}@example.test", compte.simple()))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_personne SET user_id = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(personne)
        .bind(compte)
        .execute(pool)
        .await
        .unwrap();
    let titulaires = vu(longtemps).await.unwrap().decision.unwrap().titulaires;
    let alex = titulaires
        .iter()
        .find(|x| x.id == compte)
        .expect("désigné par son compte");
    assert!(alex.a_un_compte && alex.notifie_le.is_some());
    ent.orientation_constater_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        "Aucune réponse".into(),
        longtemps,
    )
    .await
    .unwrap();
    assert_eq!(vu(longtemps).await.unwrap().statut, "definitive");
}

/// Le motif d'un désaccord n'est pas montré à l'autre responsable, et une nouvelle version ne l'efface pas.
#[tokio::test]
async fn desaccord_conserve_et_motif_protege() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let t = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, t).await;
    ent.orientation_deposer_for_actor(etab, p1, PAR, c.fiche, depot(&c, c.d_pro, &[]), t)
        .await
        .unwrap();
    ent.orientation_confirmer_for_actor(
        etab,
        p2,
        PAR,
        c.fiche,
        false,
        Some("Motif secret".into()),
        t,
    )
    .await
    .unwrap();
    ent.orientation_deposer_for_actor(
        etab,
        p1,
        PAR,
        c.fiche,
        depot(&c, c.d_pro, &[]),
        t + Duration::minutes(1),
    )
    .await
    .unwrap();
    let autre = ent
        .orientation_dialogue_fiche_for_actor(etab, p1, PAR, c.fiche, t)
        .await
        .unwrap();
    assert_eq!(autre.depots[0].etat_accord, "conflit");
    assert!(!format!("{:?}", autre.depots).contains("Motif secret"));
    let ecole = ent
        .orientation_dialogue_fiche_for_actor(etab, adm, ADM, c.fiche, t)
        .await
        .unwrap();
    assert!(format!("{:?}", ecole.depots).contains("Motif secret"));
}

/// Le second responsable : délai entier même à la veille de la clôture, réponse possible après le gel, motif jamais montré à
/// l'autre parent, appel que seul son auteur retire, et pas d'accord tacite pour un responsable sans compte.
#[tokio::test]
async fn second_responsable_protege() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let now = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, now).await;
    // L'étape ferme au bout de 30 jours : dépôt une heure avant.
    let veille = now + Duration::days(30) - Duration::hours(1);
    let d = depot(&c, c.d_seconde, &c.choix[..2]);
    ent.orientation_deposer_for_actor(etab, p1, PAR, c.fiche, d, veille)
        .await
        .unwrap();
    let accord = |quand: DateTime<Utc>| {
        let (ent, c) = (&ent, &c);
        async move {
            let f = ent
                .orientation_dialogue_fiche_for_actor(etab, adm, ADM, c.fiche, quand)
                .await
                .unwrap();
            f.depots[0].etat_accord.clone()
        }
    };
    assert_eq!(
        accord(veille + Duration::days(11)).await,
        "en_attente_second",
        "rien sans ouverture de la fiche"
    );
    // Le second responsable ouvre la fiche : le délai entier court à partir de là.
    ent.orientation_dialogue_fiche_for_actor(etab, p2, PAR, c.fiche, veille)
        .await
        .unwrap();
    assert_eq!(
        accord(veille + Duration::days(2)).await,
        "en_attente_second"
    );
    assert_eq!(accord(veille + Duration::days(11)).await, "accord_tacite");

    // Gel : le second responsable répond encore.
    let apres = veille + Duration::days(2);
    ent.orientation_campagne_passer_for_actor(etab, dir, DIR, c.campagne, "geler", apres)
        .await
        .unwrap();
    let lire = |u: Uuid| ent.orientation_dialogue_fiche_for_actor(etab, u, PAR, c.fiche, apres);
    assert!(lire(p2).await.unwrap().actions.confirmer);
    ent.orientation_confirmer_for_actor(
        etab,
        p2,
        PAR,
        c.fiche,
        false,
        Some("Raison personnelle".into()),
        apres,
    )
    .await
    .unwrap();
    let vu = |f: FicheDto| {
        (
            f.depots[0].etat_accord.clone(),
            f.depots[0].contradictions.len(),
        )
    };
    assert_eq!(
        vu(lire(p1).await.unwrap()),
        ("conflit".to_string(), 0),
        "le motif reste entre p2 et l'établissement"
    );
    assert_eq!(vu(lire(p2).await.unwrap()), ("conflit".to_string(), 1));
    let f = ent
        .orientation_dialogue_fiche_for_actor(etab, dir, DIR, c.fiche, apres)
        .await
        .unwrap();
    assert_eq!(vu(f), ("conflit".to_string(), 1));

    // Appel de p2 : p1 ne le retire pas.
    ent.orientation_resoudre_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        "maintien_famille",
        "Entretien".into(),
        apres,
    )
    .await
    .unwrap();
    ent.orientation_decider_for_actor(etab, dir, DIR, c.fiche, c.d_seconde, None, None, apres)
        .await
        .unwrap();
    ent.orientation_repondre_decision_for_actor(
        etab,
        p2,
        PAR,
        c.fiche,
        false,
        Some("Je conteste".into()),
        None,
        apres,
    )
    .await
    .unwrap();
    assert!(
        !lire(p1).await.unwrap().actions.retirer_appel
            && lire(p2).await.unwrap().actions.retirer_appel
    );
    // Le motif de l'appel n'est relu que par son auteur et l'établissement ; l'autre voit que l'appel existe.
    let motif = |f: FicheDto| f.appel.expect("appel visible").motif_famille;
    assert_eq!(motif(lire(p1).await.unwrap()), "");
    assert_eq!(motif(lire(p2).await.unwrap()), "Je conteste");
    assert_eq!(
        motif(
            ent.orientation_dialogue_fiche_for_actor(etab, dir, DIR, c.fiche, apres)
                .await
                .unwrap()
        ),
        "Je conteste"
    );
    assert!(interdit(
        ent.orientation_appel_retirer_for_actor(etab, p1, PAR, c.fiche, None, apres)
            .await
    ));
    ent.orientation_appel_retirer_for_actor(etab, p2, PAR, c.fiche, None, apres)
        .await
        .unwrap();

    // Second responsable sans compte : jamais tacite.
    let c2 = cadre(&ent, etab, dir, p1, p2, now).await;
    let sans_compte = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, source) VALUES ($1, $2, 'Sans Compte', 'saisie')")
        .bind(sans_compte)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let change = sqlx::query("UPDATE ent_eleve_lien SET personne_id = $4 WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(c2.eleve)
        .bind(p2)
        .bind(sans_compte)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(change.rows_affected(), 1);
    let d = depot(&c2, c2.d_seconde, &c2.choix[..2]);
    ent.orientation_deposer_for_actor(etab, p1, PAR, c2.fiche, d, now)
        .await
        .unwrap();
    let f = ent
        .orientation_dialogue_fiche_for_actor(etab, adm, ADM, c2.fiche, now + Duration::days(60))
        .await
        .unwrap();
    assert_eq!(f.depots[0].etat_accord, "en_attente_second");
}

/// Le dernier lien personnel envoyé à `to` : (identifiant, jeton) lus dans le fragment de l'adresse.
fn lien_recu(ent: &PgEnt, to: &str) -> (Uuid, String) {
    let corps = ent
        .mailer()
        .dry_run_corps()
        .into_iter()
        .rev()
        .find(|(a, _, c)| a == to && c.contains("/web/fiche-orientation#l="))
        .unwrap_or_else(|| panic!("aucun lien envoyé à {to}"))
        .2;
    let q = corps.split("/web/fiche-orientation#l=").nth(1).unwrap();
    let id = q.split('&').next().unwrap();
    let jeton = q
        .split("&j=")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap();
    (Uuid::parse_str(id).unwrap(), jeton.to_string())
}

/// Un responsable sans compte lit la fiche par son lien, sans pouvoir rien faire ; le lien meurt avec les droits, la
/// fiche ou le réglage.
#[tokio::test]
async fn lien_personnel_en_lecture_seule() {
    let Some((mut ent, cast)) = labo().await else {
        return;
    };
    ent.install_mail_dry_run();
    let (etab, dir, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let t = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, t).await;
    let pool = ent.pool_verif();
    let (personne, lien_famille) = (Uuid::new_v4(), Uuid::new_v4());
    let mel = format!(
        "sans.compte.{}@example.test",
        &personne.simple().to_string()[..8]
    );
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email) VALUES ($1,$2,'Dialogue','Alex',$3)")
        .bind(personne).bind(etab).bind(&mel).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, autorite_parentale) VALUES ($1,$2,$3,$4,'tuteur',true)")
        .bind(lien_famille).bind(etab).bind(c.eleve).bind(personne).execute(pool).await.unwrap();

    let e = ent
        .orientation_envoyer_for_actor(etab, dir, DIR, c.campagne, None, false, t)
        .await
        .unwrap();
    assert_eq!(e.liens, 1);
    let (id, jeton) = lien_recu(&ent, &mel);
    // Relancer le même jour ne renvoie rien et ne coupe pas le lien reçu.
    let recus = ent
        .mailer()
        .dry_run_corps()
        .iter()
        .filter(|m| m.0 == mel)
        .count();
    let e = ent
        .orientation_envoyer_for_actor(etab, dir, DIR, c.campagne, None, false, t)
        .await
        .unwrap();
    assert_eq!(e.liens, 1);
    assert_eq!(
        ent.mailer()
            .dry_run_corps()
            .iter()
            .filter(|m| m.0 == mel)
            .count(),
        recus
    );
    assert!(!ent
        .mailer()
        .dry_run_corps()
        .iter()
        .any(|m| m.0 == mel && m.2.contains("Camille")));

    // Avant le code : rien qui désigne l'enfant ; un jeton faux ne passe pas ; le lien expire.
    let p = ent
        .orientation_lien_consulter(etab, id, &jeton, t)
        .await
        .unwrap();
    assert!(!format!("{p:?}").contains("Camille"));
    assert!(refus(
        ent.orientation_lien_consulter(etab, id, "faux", t).await
    ));
    assert!(refus(
        ent.orientation_lien_fiche(etab, id, &jeton, "000000", t)
            .await
    ));
    assert!(refus(
        ent.orientation_lien_consulter(etab, id, &jeton, t + Duration::days(15))
            .await
    ));

    ent.orientation_lien_code(etab, id, &jeton, t)
        .await
        .unwrap();
    let code = super::tests_inscriptions_i3_i4::dernier_code(&ent, &mel);
    let vue = ent
        .orientation_lien_fiche(etab, id, &jeton, &code, t)
        .await
        .unwrap();
    assert!(vue.eleve_nom.contains("Camille"));
    assert_eq!(vue.actions, Default::default(), "lecture seule");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM orn_information i JOIN orn_depot d ON d.id = i.depot_id WHERE d.fiche_id = $1")
        .bind(c.fiche).fetch_one(pool).await.unwrap();
    assert_eq!(n, 0, "lire par lien ne vaut pas information");

    // Cinq codes faux éteignent le code, même juste ensuite.
    let faux = if code == "111111" { "222222" } else { "111111" };
    for _ in 0..5 {
        assert!(refus(
            ent.orientation_lien_fiche(etab, id, &jeton, faux, t).await
        ));
    }
    assert!(refus(
        ent.orientation_lien_fiche(etab, id, &jeton, &code, t).await
    ));

    // Droits suspendus : le lien meurt aussitôt.
    sqlx::query(
        "UPDATE ent_eleve_lien SET suspendu_le = now(), suspension_motif = 'test' WHERE id = $1",
    )
    .bind(lien_famille)
    .execute(pool)
    .await
    .unwrap();
    assert!(refus(
        ent.orientation_lien_consulter(etab, id, &jeton, t).await
    ));
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = NULL WHERE id = $1")
        .bind(lien_famille)
        .execute(pool)
        .await
        .unwrap();

    // Réglage décoché, puis fiche retirée : le lien est coupé.
    let mut r = ent
        .orientation_campagne_reglages_for_actor(etab, dir, DIR, c.campagne)
        .await
        .unwrap();
    assert!(r.lien_sans_compte);
    r.lien_sans_compte = false;
    ent.orientation_campagne_regler_for_actor(etab, dir, DIR, c.campagne, r.clone())
        .await
        .unwrap();
    assert!(refus(
        ent.orientation_lien_consulter(etab, id, &jeton, t).await
    ));
    r.lien_sans_compte = true;
    ent.orientation_campagne_regler_for_actor(etab, dir, DIR, c.campagne, r)
        .await
        .unwrap();
    ent.orientation_lien_consulter(etab, id, &jeton, t)
        .await
        .unwrap();
    ent.orientation_fiche_retirer_for_actor(etab, dir, DIR, c.fiche, "parti".into())
        .await
        .unwrap();
    assert!(refus(
        ent.orientation_lien_consulter(etab, id, &jeton, t).await
    ));
}

/// La décision est rangée au dossier (tiroir administratif) et jointe au courriel des responsables, sauf réglage décoché.
#[tokio::test]
async fn decision_rangee_et_jointe_au_courriel() {
    let Some((mut ent, cast)) = labo().await else {
        return;
    };
    ent.install_mail_dry_run();
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let t = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, t).await;
    ent.orientation_deposer_for_actor(etab, p1, PAR, c.fiche, depot(&c, c.d_pro, &[]), t)
        .await
        .unwrap();
    ent.orientation_confirmer_for_actor(etab, p2, PAR, c.fiche, true, None, t)
        .await
        .unwrap();
    let decisions = |ent: &PgEnt| {
        ent.mailer()
            .dry_run_corps()
            .iter()
            .filter(|m| m.1.contains("Notification de la décision"))
            .count()
    };
    ent.orientation_decider_for_actor(etab, dir, DIR, c.fiche, c.d_pro, None, None, t)
        .await
        .unwrap();
    assert_eq!(decisions(&ent), 0, "par défaut, rien ne part en clair");
    let pieces: Vec<_> = ent
        .list_documents_meta_eleve_for_actor(etab, adm, ADM, c.eleve)
        .await
        .unwrap()
        .into_iter()
        .map(|(d, _)| d)
        .filter(|d| d.source == "orientation")
        .collect();
    assert_eq!(pieces.len(), 1);
    assert!(!ent
        .actor_can_read_document(etab, p1, PAR, &pieces[0])
        .await
        .unwrap());

    let mut r = ent
        .orientation_campagne_reglages_for_actor(etab, dir, DIR, c.campagne)
        .await
        .unwrap();
    assert!(!r.pdf_courriel);
    r.pdf_courriel = true;
    ent.orientation_campagne_regler_for_actor(etab, dir, DIR, c.campagne, r)
        .await
        .unwrap();
    ent.orientation_decider_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        c.d_pro,
        None,
        Some("Rectification".into()),
        t,
    )
    .await
    .unwrap();
    assert_eq!(
        decisions(&ent),
        2,
        "réglage coché : un courriel par responsable"
    );
}

#[tokio::test]
async fn appel_retire_sur_papier() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let t = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, t).await;
    ent.orientation_deposer_for_actor(etab, p1, PAR, c.fiche, depot(&c, c.d_pro, &[]), t)
        .await
        .unwrap();
    ent.orientation_confirmer_for_actor(etab, p2, PAR, c.fiche, true, None, t)
        .await
        .unwrap();
    ent.orientation_decider_for_actor(etab, dir, DIR, c.fiche, c.d_pro, None, None, t)
        .await
        .unwrap();
    let papier = |accepte: bool| ReponsePapierDto {
        titulaire: p1,
        accepte,
        motif: (!accepte).then(|| "Nous contestons".to_string()),
        piece: PDF.into(),
    };
    ent.orientation_reponse_papier_for_actor(etab, adm, ADM, c.fiche, papier(false), t)
        .await
        .unwrap();
    let vu = || ent.orientation_dialogue_fiche_for_actor(etab, dir, DIR, c.fiche, t);
    let f = vu().await.unwrap();
    assert_eq!(f.appel.unwrap().etat, "ouvert");
    assert!(!f.actions.decider, "un appel fige la décision");
    ent.orientation_reponse_papier_for_actor(etab, adm, ADM, c.fiche, papier(true), t)
        .await
        .unwrap();
    assert!(vu().await.unwrap().appel.is_none_or(|a| a.etat == "retire"));
    // La montée attend tant que l'autre responsable n'a pas répondu, puis suit la décision.
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM orn_campagne WHERE id = $1")
        .bind(c.campagne)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let passage = || async {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
            .await
            .unwrap();
        crate::orientation_fiches::passages_de_l_annee(&mut tx, etab, annee, t)
            .await
            .unwrap()
            .get(&c.eleve)
            .copied()
    };
    use crate::orientation_fiches::Passage;
    assert_eq!(passage().await, Some(Passage::EnAttente));
    let p2_accepte = ReponsePapierDto {
        titulaire: p2,
        accepte: true,
        motif: None,
        piece: PDF.into(),
    };
    ent.orientation_reponse_papier_for_actor(etab, adm, ADM, c.fiche, p2_accepte, t)
        .await
        .unwrap();
    assert_eq!(passage().await, Some(Passage::Passe));
}

/// Un modèle crée destinations, questions et calendrier ; un redoublement exige dialogue, avis et accompagnement.
#[tokio::test]
async fn modele_prerempli_et_regles_du_redoublement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let t = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, t).await;
    let (annee, niveau): (Uuid, Uuid) =
        sqlx::query_as("SELECT annee_id, niveau_id FROM orn_campagne WHERE id = $1")
            .bind(c.campagne)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let niveau2 = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Niveau modèle')")
        .bind(niveau2).bind(etab).bind(format!("M{}", &niveau2.simple().to_string()[..8])).execute(ent.pool_verif()).await.unwrap();
    assert_ne!(niveau, niveau2);
    assert_eq!(ent.orientation_modeles().len(), 10);
    for m in ent.orientation_modeles() {
        let n = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Niveau modèle')")
            .bind(n).bind(etab).bind(format!("M{}", &n.simple().to_string()[..8])).execute(ent.pool_verif()).await.unwrap();
        let s = ModeleSaisieDto {
            modele: m.code.clone(),
            annee_id: annee,
            niveau_id: n,
            libelle: None,
        };
        let cree = ent
            .orientation_campagne_depuis_modele_for_actor(etab, dir, DIR, &s, t)
            .await
            .expect(&m.code);
        assert_eq!(
            (cree.etat.as_str(), cree.gabarit_code.as_str()),
            ("brouillon", m.code.as_str())
        );
    }

    // Redoublement : une destination de la campagne est un maintien.
    let maintien = c.d_pro;
    sqlx::query("UPDATE orn_destination SET nature = 'maintien' WHERE id = $1")
        .bind(maintien)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let decider = || {
        ent.orientation_decider_for_actor(
            etab,
            dir,
            DIR,
            c.fiche,
            maintien,
            Some("Acquis insuffisants".into()),
            None,
            t,
        )
    };
    assert!(refus(decider().await), "sans dialogue");
    ent.orientation_entretien_tracer_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        EntretienSaisieDto {
            tenu_le: t.date_naive(),
            participants: "Famille et PP".into(),
            compte_rendu: "Dialogue".into(),
        },
    )
    .await
    .unwrap();
    assert!(refus(decider().await), "sans avis du conseil");
    ent.orientation_avis_preparer_for_actor(
        etab,
        adm,
        ADM,
        c.fiche,
        "proposition",
        vec![AvisSaisieDto {
            destination_id: maintien,
            avis: "favorable".into(),
            options: None,
            motif: None,
        }],
    )
    .await
    .unwrap();
    ent.orientation_avis_publier_for_actor(etab, dir, DIR, c.campagne, None, "proposition", t)
        .await
        .unwrap();
    assert!(refus(decider().await), "sans accompagnement");
    ent.orientation_redoublement_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        RedoublementSaisieDto {
            accompagnement: "PPRE en français".into(),
            accord_dasen: None,
            deja_redouble: None,
            verification: None,
        },
    )
    .await
    .unwrap();
    let lu = |u, r| ent.orientation_dialogue_fiche_for_actor(etab, u, r, c.fiche, t);
    assert!(lu(dir, DIR).await.unwrap().accompagnement.is_some());
    assert!(
        lu(p1, PAR).await.unwrap().accompagnement.is_none(),
        "une préparation n'annonce rien"
    );
    // Un élève déjà redoublant au collège : accord du DASEN exigé.
    sqlx::query("UPDATE ent_niveau SET code = '3E' WHERE id = $1")
        .bind(niveau)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // R-B32 : un historique muet ne vaut pas « jamais redoublé ».
    assert!(refus(decider().await), "antériorité non déclarée");
    let declarer = |deja: bool, verification: Option<&str>| {
        ent.orientation_redoublement_for_actor(
            etab,
            dir,
            DIR,
            c.fiche,
            RedoublementSaisieDto {
                accompagnement: "PPRE en français".into(),
                accord_dasen: None,
                deja_redouble: Some(deja),
                verification: verification.map(str::to_string),
            },
        )
    };
    assert!(refus(declarer(true, None).await), "sans dire comment");
    declarer(true, Some("Bulletins de l'ancien collège"))
        .await
        .unwrap();
    assert!(refus(decider().await), "déclaré redoublant : accord exigé");
    sqlx::query("UPDATE ent_eleve SET redoublant = true WHERE id = $1")
        .bind(c.eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(refus(decider().await), "sans accord du DASEN");
    let pdf = "JVBERi0xLjQKJSVFT0YK".to_string();
    ent.orientation_redoublement_for_actor(
        etab,
        dir,
        DIR,
        c.fiche,
        RedoublementSaisieDto {
            accompagnement: "PPRE en français".into(),
            accord_dasen: Some(pdf),
            deja_redouble: None,
            verification: None,
        },
    )
    .await
    .unwrap();
    decider().await.unwrap();
    let signee = lu(p1, PAR).await.unwrap().decision.unwrap().signature;
    assert!(signee.is_some_and(|s| !s.is_empty()), "la décision est signée");
    assert!(
        lu(p1, PAR).await.unwrap().accompagnement.is_some(),
        "la décision le fait connaître"
    );
    assert!(refus(
        ent.orientation_redoublement_for_actor(
            etab,
            dir,
            DIR,
            c.fiche,
            RedoublementSaisieDto {
                accompagnement: "Autre texte".into(),
                accord_dasen: None,
                deja_redouble: None,
                verification: None,
            }
        )
        .await
    ));
    // Fiche retirée ou campagne fermée : le dossier ne se saisit plus, quelle que soit la décision.
    let saisir = || {
        ent.orientation_redoublement_for_actor(
            etab,
            dir,
            DIR,
            c.fiche,
            RedoublementSaisieDto {
                accompagnement: "Autre texte".into(),
                accord_dasen: None,
                deja_redouble: None,
                verification: None,
            },
        )
    };
    sqlx::query("UPDATE orn_fiche SET retiree_le = now(), retiree_motif = 'test' WHERE id = $1")
        .bind(c.fiche)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(refus(saisir().await), "fiche retirée");
    assert!(
        ent.orientation_decider_conformes_for_actor(etab, dir, DIR, Uuid::new_v4(), t)
            .await
            .is_err(),
        "campagne inconnue"
    );
}

#[tokio::test]
async fn commission_et_maintien_apres_appel() {
    let Some((mut ent, cast)) = labo().await else {
        return;
    };
    ent.install_mail_dry_run();
    let (etab, dir, adm, p1, p2) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let t = Utc::now();
    let c = cadre(&ent, etab, dir, p1, p2, t).await;
    sqlx::query("UPDATE ent_niveau SET code = '3E' WHERE id = (SELECT niveau_id FROM orn_campagne WHERE id = $1)")
        .bind(c.campagne)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.orientation_deposer_for_actor(etab, p1, PAR, c.fiche, depot(&c, c.d_pro, &[]), t)
        .await
        .unwrap();
    ent.orientation_confirmer_for_actor(etab, p2, PAR, c.fiche, true, None, t)
        .await
        .unwrap();
    ent.orientation_decider_for_actor(etab, dir, DIR, c.fiche, c.d_pro, None, None, t)
        .await
        .unwrap();
    ent.orientation_reponse_papier_for_actor(
        etab,
        adm,
        ADM,
        c.fiche,
        ReponsePapierDto {
            titulaire: p1,
            accepte: false,
            motif: Some("Nous contestons".into()),
            piece: PDF.into(),
        },
        t,
    )
    .await
    .unwrap();
    let membre = |nom: &str| MembreSaisieDto {
        nom: nom.into(),
        qualite: "Professeur d'un autre établissement".into(),
        courriel: None,
    };
    let parent: String = sqlx::query_scalar(
        "SELECT btrim(concat_ws(' ', p.prenom, p.nom)) FROM ent_eleve_lien_famille l JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id WHERE l.eleve_id = $1 LIMIT 1",
    )
    .bind(c.eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(refus(
        ent.orientation_commission_ajouter_for_actor(etab, adm, ADM, c.fiche, membre(&parent), t)
            .await
    ));
    ent.orientation_commission_ajouter_for_actor(
        etab,
        adm,
        ADM,
        c.fiche,
        membre("Claire Extérieure"),
        t,
    )
    .await
    .unwrap();
    acces_borne_de_la_commission(&ent, etab, dir, adm, c.fiche, t).await;
    let vue = || ent.orientation_dialogue_fiche_for_actor(etab, dir, DIR, c.fiche, t);
    let v = vue().await.unwrap();
    assert!(
        v.actions.juger_appel && v.actions.conduire_appel && !v.actions.decider,
        "un appel ouvert se conduit et se juge, la décision ne se refait pas"
    );
    assert_eq!(v.appel.unwrap().membres.len(), 1);
    assert!(refus(
        ent.orientation_maintien_demander_for_actor(etab, p1, PAR, c.fiche, t)
            .await
    ));
    ent.orientation_appel_decider_for_actor(etab, dir, DIR, c.fiche, None, None, t)
        .await
        .unwrap();
    let f = ent
        .orientation_dialogue_fiche_for_actor(etab, p1, PAR, c.fiche, t)
        .await
        .unwrap();
    assert!(f.actions.demander_maintien);
    assert!(
        f.appel.unwrap().membres.is_empty(),
        "les membres restent à l'équipe"
    );
    ent.orientation_maintien_demander_for_actor(etab, p1, PAR, c.fiche, t)
        .await
        .unwrap();
    // Demandé et pas encore enregistré : la direction le voit et la montée attend.
    let v = vue().await.unwrap();
    assert_eq!(v.statut, "appel");
    assert!(v.actions.juger_appel);
    ent.orientation_maintien_accorder_for_actor(etab, dir, DIR, c.fiche, t)
        .await
        .unwrap();
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM orn_campagne WHERE id = $1")
        .bind(c.campagne)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let p = crate::orientation_fiches::passages_de_l_annee(&mut tx, etab, annee, t)
        .await
        .unwrap();
    assert_eq!(
        p.get(&c.eleve).copied(),
        Some(crate::orientation_fiches::Passage::Maintien)
    );
}

/// Un membre sans compte lit le dossier par son lien et son code, jusqu'à la séance + 7 jours, puis plus.
async fn acces_borne_de_la_commission(
    ent: &PgEnt,
    etab: Uuid,
    dir: Uuid,
    adm: Uuid,
    fiche: Uuid,
    t: chrono::DateTime<Utc>,
) {
    let mel = format!("commission.{}@example.test", &Uuid::new_v4().simple().to_string()[..8]);
    ent.orientation_commission_ajouter_for_actor(
        etab,
        adm,
        ADM,
        fiche,
        MembreSaisieDto {
            nom: "Marc Lointain".into(),
            qualite: "Chef d'un autre établissement".into(),
            courriel: Some(mel.clone()),
        },
        t,
    )
    .await
    .unwrap();
    let vue = || ent.orientation_dialogue_fiche_for_actor(etab, dir, DIR, fiche, t);
    let membre = vue()
        .await
        .unwrap()
        .appel
        .unwrap()
        .membres
        .into_iter()
        .find(|m| m.courriel.is_some())
        .unwrap()
        .id;
    let envoyer = || ent.orientation_commission_envoyer_for_actor(etab, adm, ADM, fiche, membre, t);
    assert!(refus(envoyer().await), "sans date de séance");
    let seance = t.date_naive() + Duration::days(3);
    ent.orientation_appel_completer_for_actor(
        etab,
        adm,
        ADM,
        fiche,
        Some("Commission privée".into()),
        Some(seance),
        Some("Certificat médical".into()),
        None,
        t,
    )
    .await
    .unwrap();
    let piece = vue().await.unwrap().appel.unwrap().pieces[0].id;
    ent.orientation_appel_piece_sous_pli_for_actor(etab, adm, ADM, fiche, piece, true)
        .await
        .unwrap();
    assert!(vue().await.unwrap().appel.unwrap().pieces[0].sous_pli);
    envoyer().await.unwrap();
    let corps = ent
        .mailer()
        .dry_run_corps()
        .into_iter()
        .rev()
        .find(|(a, _, c)| a == &mel && c.contains("/web/commission-appel#l="))
        .expect("lien envoyé")
        .2;
    let q = corps.split("/web/commission-appel#l=").nth(1).unwrap();
    let jeton = q.split("&j=").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    let public = ent
        .orientation_commission_consulter(etab, membre, &jeton, t)
        .await
        .unwrap();
    assert!(!format!("{public:?}").contains("Camille"), "rien sur l'enfant avant le code");
    assert!(refus(ent.orientation_commission_consulter(etab, membre, "faux", t).await));
    assert!(refus(
        ent.orientation_commission_consulter(Uuid::new_v4(), membre, &jeton, t)
            .await
    ));
    assert!(refus(
        ent.orientation_commission_dossier(etab, membre, &jeton, "000000", t)
            .await
    ));
    ent.orientation_commission_code(etab, membre, &jeton, t)
        .await
        .unwrap();
    let code = super::tests_inscriptions_i3_i4::dernier_code(ent, &mel);
    let (_, pdf) = ent
        .orientation_commission_dossier(etab, membre, &jeton, &code, t)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-"));
    let membres = vue().await.unwrap().appel.unwrap().membres;
    let lui = membres.iter().find(|m| m.id == membre).unwrap();
    assert_eq!(lui.consultations, 1);
    assert!(lui.envoye_le.is_some());
    assert!(refus(
        ent.orientation_commission_consulter(etab, membre, &jeton, t + Duration::days(12))
            .await
    ));
    ent.orientation_commission_retirer_for_actor(etab, adm, ADM, fiche, membre)
        .await
        .unwrap();
    assert!(refus(
        ent.orientation_commission_consulter(etab, membre, &jeton, t).await
    ));
}
