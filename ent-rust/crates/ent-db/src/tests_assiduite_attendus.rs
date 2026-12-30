//! L'appel sait où l'élève est attendu (audit EQ002, EQ003, EQ036) : voyage, stage, examen, entreprise,
//! sortie exceptionnelle acceptée, inaptitude d'EPS. Sans `ENT_DATABASE_URL` : ignorés.

use super::*;
use chrono::{NaiveDate, NaiveTime};
use domain_eleve::{DeciderDemandeSortie, DemanderSortieExceptionnelle, SortieCreneau};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn sql(ent: &PgEnt, q: &str, etab: Uuid, id: Uuid) {
    sqlx::query(q)
        .bind(etab)
        .bind(id)
        .execute(ent.pool_verif())
        .await
        .expect(q);
}

/// Repart d'un élève sans situation ni source encore active, puis ouvre l'appel de 4B (8 h - 9 h).
async fn appel(ent: &PgEnt, cast: &LaboCast, matiere: &str) -> (Uuid, NaiveDate) {
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    for q in [
        "UPDATE ent_asd_situation SET etat = 'close' WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'active'",
        "UPDATE ent_convention_stage SET statut = 'annulee' WHERE etablissement_id = $1 AND eleve_id = $2",
        "UPDATE ent_sortie_demande SET statut = 'refusee' WHERE etablissement_id = $1 AND eleve_id = $2",
        "UPDATE ent_sortie_participant SET etat = 'retire' WHERE etablissement_id = $1 AND eleve_id = $2",
        "UPDATE ent_san_inaptitude SET levee_le = du, levee_par = saisie_par WHERE etablissement_id = $1 AND eleve_id = $2 AND levee_le IS NULL",
    ] {
        sql(ent, q, etab, lea).await;
    }
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let h = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap();
    let c = ent
        .seed_creneau_du_jour(
            etab,
            "4B",
            matiere,
            cast.prof.user_id,
            jour,
            h(8),
            h(9),
            None,
        )
        .await
        .expect("créneau")
        .id;
    let a = ent
        .ouvrir_appel(etab, c, jour, cast.prof.user_id, "prof")
        .await
        .expect("ouvrir")
        .0
        .id;
    (a, jour)
}

async fn ligne(ent: &PgEnt, cast: &LaboCast, appel: Uuid) -> (String, Option<String>) {
    let l = ent
        .appel_v2_lu(cast.etablissement_id, appel, cast.prof.user_id, "prof")
        .await
        .expect("lecture")
        .lignes
        .into_iter()
        .find(|l| l.eleve_id == cast.eleve_lea_id)
        .expect("ligne");
    (l.etat, l.libelle_court)
}

fn attendu(etat: &str, libelle: &str) -> (String, Option<String>) {
    (etat.to_string(), Some(libelle.to_string()))
}

fn present() -> (String, Option<String>) {
    ("present".to_string(), None)
}

async fn stage(ent: &PgEnt, cast: &LaboCast, jour: NaiveDate) -> Uuid {
    let (etab, ent_id, id) = (cast.etablissement_id, Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, created_by_user_id) VALUES ($1,$2,'Garage',$3)")
        .bind(ent_id).bind(etab).bind(cast.cpe.user_id).execute(ent.pool_verif()).await.expect("entreprise");
    sqlx::query(
        "INSERT INTO ent_convention_stage (id, etablissement_id, eleve_id, entreprise_id, debut, fin, tuteur_nom, created_by_user_id)
         VALUES ($1,$2,$3,$4,$5,$5,'Tuteur',$6)")
        .bind(id).bind(etab).bind(cast.eleve_lea_id).bind(ent_id).bind(jour).bind(cast.cpe.user_id)
        .execute(ent.pool_verif()).await.expect("convention");
    id
}

#[tokio::test]
async fn stage_attendu_puis_annule_revient_present() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (a, jour) = appel(&ent, &cast, "Stage").await;
    assert_eq!(ligne(&ent, &cast, a).await, present());
    let conv = stage(&ent, &cast, jour).await;
    assert_eq!(
        ligne(&ent, &cast, a).await,
        attendu("attendu_ailleurs", "en stage")
    );
    sql(&ent, "UPDATE ent_convention_stage SET statut = 'annulee' WHERE etablissement_id = $1 AND id = $2", cast.etablissement_id, conv).await;
    assert_eq!(ligne(&ent, &cast, a).await, present());
    // Rétablie : la situation annulée par le système revit.
    sql(&ent, "UPDATE ent_convention_stage SET statut = 'declaree' WHERE etablissement_id = $1 AND id = $2", cast.etablissement_id, conv).await;
    assert_eq!(
        ligne(&ent, &cast, a).await,
        attendu("attendu_ailleurs", "en stage")
    );
}

#[tokio::test]
async fn saisie_a_la_main_jamais_reecrite() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (a, jour) = appel(&ent, &cast, "Main").await;
    stage(&ent, &cast, jour).await;
    assert_eq!(ligne(&ent, &cast, a).await.0, "attendu_ailleurs");
    ent.pointer_ligne_v2(
        cast.etablissement_id,
        a,
        cast.eleve_lea_id,
        cast.prof.user_id,
        "prof",
        SaisieLigne {
            etat: "present".into(),
            minutes: None,
            lieu_code: None,
        },
        "web",
    )
    .await
    .expect("pointer");
    assert_eq!(ligne(&ent, &cast, a).await.0, "present");
}

#[tokio::test]
async fn sortie_exceptionnelle_acceptee_prevenue_refusee_sans_effet() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (a, jour) = appel(&ent, &cast, "Sortie").await;
    let d = ent
        .demander_sortie_exceptionnelle_for_actor(
            "cpe",
            DemanderSortieExceptionnelle {
                etablissement_id: cast.etablissement_id,
                eleve_id: cast.eleve_lea_id,
                jour,
                creneau: SortieCreneau::Matin,
                motif: "Rendez-vous".into(),
                actor_user_id: cast.cpe.user_id,
            },
        )
        .await
        .expect("demande");
    assert_eq!(
        ligne(&ent, &cast, a).await,
        present(),
        "en attente : rien ne change"
    );
    ent.decider_demande_sortie_for_actor(
        "cpe",
        DeciderDemandeSortie {
            etablissement_id: cast.etablissement_id,
            demande_id: d.id,
            accepter: true,
            decision_note: String::new(),
            actor_user_id: cast.cpe.user_id,
        },
    )
    .await
    .expect("acceptation");
    assert_eq!(
        ligne(&ent, &cast, a).await,
        attendu("absent", "sortie autorisée")
    );
}

#[tokio::test]
async fn voyage_pret_attendu_ailleurs() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (a, jour) = appel(&ent, &cast, "Voyage").await;
    let (etab, sortie) = (cast.etablissement_id, Uuid::new_v4());
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let porteur: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 ORDER BY id LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_sortie (id, etablissement_id, annee_id, reference, titre, nature, forme, destination, debut, fin, etat, porteur_personne_id)
         VALUES ($1,$2,$3,$4,'Musée','obligatoire','sans_nuitee','proximite',
                 ($5::date + time '07:00') AT TIME ZONE 'Europe/Paris', ($5::date + time '17:00') AT TIME ZONE 'Europe/Paris', 'prete', $6)")
        .bind(sortie).bind(etab).bind(annee.id).bind(format!("AT-{}", &sortie.simple().to_string()[..12])).bind(jour).bind(porteur)
        .execute(ent.pool_verif()).await.expect("sortie");
    sqlx::query("INSERT INTO ent_sortie_participant (id, etablissement_id, sortie_id, eleve_id, etat) VALUES ($1,$2,$3,$4,'inscrit')")
        .bind(Uuid::new_v4()).bind(etab).bind(sortie).bind(cast.eleve_lea_id)
        .execute(ent.pool_verif()).await.expect("participant");
    assert_eq!(
        ligne(&ent, &cast, a).await,
        attendu("attendu_ailleurs", "en sortie")
    );
    // Voyage parti sans lui : l'élève n'est plus « en sortie », une absence en classe se voit.
    let participant = "UPDATE ent_sortie_participant SET etat = 'absent_depart' WHERE etablissement_id = $1 AND sortie_id = $2";
    sql(
        &ent,
        "UPDATE ent_sortie SET etat = 'en_cours' WHERE etablissement_id = $1 AND id = $2",
        etab,
        sortie,
    )
    .await;
    sql(&ent, participant, etab, sortie).await;
    assert_eq!(ligne(&ent, &cast, a).await, present());
    sql(
        &ent,
        &participant.replace("absent_depart", "parti"),
        etab,
        sortie,
    )
    .await;
    assert_eq!(
        ligne(&ent, &cast, a).await,
        attendu("attendu_ailleurs", "en sortie")
    );
    // Rentré seul à 7 h 30 (fait écrit avant l'état du participant) : attendu en classe à 8 h.
    sqlx::query("INSERT INTO ent_sortie_participant_fait (id, etablissement_id, participant_id, a, type, etat_avant, etat_apres)
                 SELECT gen_random_uuid(), etablissement_id, id, ($3::date + time '07:30') AT TIME ZONE 'Europe/Paris', 'etat', 'parti', 'rentre'
                   FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2")
        .bind(etab).bind(sortie).bind(jour).execute(ent.pool_verif()).await.expect("fait");
    sql(
        &ent,
        &participant.replace("absent_depart", "rentre"),
        etab,
        sortie,
    )
    .await;
    assert_eq!(ligne(&ent, &cast, a).await, present());
    sql(
        &ent,
        &participant.replace("absent_depart", "parti"),
        etab,
        sortie,
    )
    .await;
    // Rentré : l'appel de 8 h encore ouvert garde la sortie, et le repas reste retiré.
    let midi = activite_midi(&ent, etab).await;
    sqlx::query("UPDATE ent_sortie SET etat = 'rentree', debut = ($3::date - 1 + time '07:00') AT TIME ZONE 'Europe/Paris',
                        fin = ($3::date + time '09:00') AT TIME ZONE 'Europe/Paris',
                        rentree_le = ($3::date + time '09:00') AT TIME ZONE 'Europe/Paris' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(sortie).bind(jour).execute(ent.pool_verif()).await.expect("retour");
    assert_eq!(
        ligne(&ent, &cast, a).await,
        attendu("attendu_ailleurs", "en sortie")
    );
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_asd_situation x JOIN ent_sortie_participant p ON p.id = x.origine_ref_id WHERE x.etablissement_id = $1 AND p.sortie_id = $2",
    )
    .bind(etab).bind(sortie).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(
        n, 1,
        "une seule situation par participant, quels que soient les changements"
    );
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_repas_non_repas_v WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3 AND activite_id = $4 AND cause = 'sortie_scolaire'")
        .bind(etab).bind(cast.eleve_lea_id).bind(jour - chrono::Duration::days(1)).bind(midi).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(
        n, 1,
        "voyage terminé : le repas de la veille ne revient pas sur le compte"
    );
}

#[tokio::test]
async fn candidat_absent_a_l_examen_n_est_plus_en_examen() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (a, jour) = appel(&ent, &cast, "Examen").await;
    let etab = cast.etablissement_id;
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let (session, epreuve, candidat) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_exa_session (id, etablissement_id, annee_id, nature, titre, du, au, etat, cree_par) VALUES ($1,$2,$3,'interne',$4,$5,$5,'planifiee',$6)")
        .bind(session).bind(etab).bind(annee.id).bind(format!("Blanc {session}")).bind(jour).bind(cast.cpe.user_id)
        .execute(ent.pool_verif()).await.expect("session");
    sqlx::query("INSERT INTO ent_exa_epreuve (id, etablissement_id, session_id, libelle, nature, debut, duree_minutes, cree_par)
                 VALUES ($1,$2,$3,'Maths','ecrit', ($4::date + time '07:30') AT TIME ZONE 'Europe/Paris', 120, $5)")
        .bind(epreuve).bind(etab).bind(session).bind(jour).bind(cast.cpe.user_id).execute(ent.pool_verif()).await.expect("épreuve");
    sqlx::query("INSERT INTO ent_exa_candidat (id, etablissement_id, epreuve_id, eleve_id) VALUES ($1,$2,$3,$4)")
        .bind(candidat).bind(etab).bind(epreuve).bind(cast.eleve_lea_id).execute(ent.pool_verif()).await.expect("candidat");
    assert_eq!(
        ligne(&ent, &cast, a).await,
        attendu("attendu_ailleurs", "examen")
    );
    sqlx::query("INSERT INTO ent_exa_emargement (id, etablissement_id, candidat_id, statut, saisi_par) VALUES ($1,$2,$3,'absent',$4)")
        .bind(Uuid::new_v4()).bind(etab).bind(candidat).bind(cast.cpe.user_id).execute(ent.pool_verif()).await.expect("émargement");
    assert_eq!(
        ligne(&ent, &cast, a).await,
        present(),
        "absent à l'épreuve : l'absence n'est jamais masquée"
    );
}

#[tokio::test]
async fn inaptitude_eps_dispense_de_pratique_en_eps_seulement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (maths, _) = appel(&ent, &cast, "Maths").await;
    sqlx::query("INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1,$2,'EPS','Éducation physique et sportive') ON CONFLICT DO NOTHING")
        .bind(Uuid::new_v4()).bind(cast.etablissement_id).execute(ent.pool_verif()).await.expect("matière");
    let (eps, jour) = appel(&ent, &cast, "EPS").await;
    sqlx::query(
        "INSERT INTO ent_san_inaptitude (id, etablissement_id, eleve_id, matiere, nature, du, au, remise_le, origine, saisie_par)
         VALUES ($1,$2,$3,'eps','totale',$4,$4,$4,'certificat',$5)")
        .bind(Uuid::new_v4()).bind(cast.etablissement_id).bind(cast.eleve_lea_id).bind(jour).bind(cast.cpe.user_id)
        .execute(ent.pool_verif()).await.expect("inaptitude");
    assert_eq!(
        ligne(&ent, &cast, eps).await,
        attendu("present_dispense", "dispensé de pratique")
    );
    assert_eq!(ligne(&ent, &cast, maths).await, present());
    // La dispense suit dans les notes, et la levée la retire.
    let actives = "SELECT count(*) FROM eva_dispense_port WHERE etablissement_id = $1 AND eleve_id = $2 AND retiree_le IS NULL AND du = $3";
    let n: i64 = sqlx::query_scalar(actives)
        .bind(cast.etablissement_id)
        .bind(cast.eleve_lea_id)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(n >= 1, "dispense posée dans les notes");
    sql(&ent, "UPDATE ent_san_inaptitude SET levee_le = du, levee_par = saisie_par WHERE etablissement_id = $1 AND eleve_id = $2 AND levee_le IS NULL",
        cast.etablissement_id, cast.eleve_lea_id).await;
    let n: i64 = sqlx::query_scalar(actives)
        .bind(cast.etablissement_id)
        .bind(cast.eleve_lea_id)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);
}

// ── Cantine : EQ035, EQ018, EQ007 ──────────────────────────────────────────────────────────

async fn retires(ent: &PgEnt, etab: Uuid, eleve: Uuid, jour: NaiveDate) -> Vec<String> {
    sqlx::query_scalar("SELECT cause FROM ent_repas_non_repas_v WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3 ORDER BY cause")
        .bind(etab).bind(eleve).bind(jour).fetch_all(ent.pool_verif()).await.unwrap()
}

async fn activite_midi(ent: &PgEnt, etab: Uuid) -> Uuid {
    sqlx::query("INSERT INTO ent_repas_activite (id, etablissement_id, code, libelle, kind) VALUES ($1,$2,'AT-MIDI','Midi','midi') ON CONFLICT DO NOTHING")
        .bind(Uuid::new_v4()).bind(etab).execute(ent.pool_verif()).await.unwrap();
    sqlx::query_scalar("SELECT id FROM ent_repas_activite WHERE etablissement_id = $1 AND actif AND kind = 'midi' ORDER BY code, id LIMIT 1")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap()
}

#[tokio::test]
async fn stage_retire_le_repas_et_le_retablissement_le_verrouille() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (_, jour) = appel(&ent, &cast, "Cantine").await;
    let midi = activite_midi(&ent, etab).await;
    let jour = jour + chrono::Duration::days(3);
    assert!(!retires(&ent, etab, lea, jour)
        .await
        .contains(&"stage".to_string()));
    let conv = stage(&ent, &cast, jour).await;
    assert!(retires(&ent, etab, lea, jour)
        .await
        .contains(&"stage".to_string()));
    ent.repas_retablir_for_actor(
        etab,
        "admin",
        cast.cpe.user_id,
        lea,
        midi,
        jour,
        chrono::Utc::now(),
    )
    .await
    .expect("rétablir");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_repas_non_repas_v WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3 AND activite_id = $4")
        .bind(etab).bind(lea).bind(jour).bind(midi).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(n, 0, "un repas rétabli à la main reste dû");
    sql(&ent, "UPDATE ent_convention_stage SET statut = 'annulee' WHERE etablissement_id = $1 AND id = $2", etab, conv).await;
}

#[tokio::test]
async fn dossier_de_stage_signe_retire_le_repas_et_l_arret_le_rend() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let (_, jour) = appel(&ent, &cast, "Cantine").await;
    activite_midi(&ent, etab).await;
    let jour = jour + chrono::Duration::days(3);
    let stage_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_stage (id, etablissement_id, eleve_id, dispositif_code, du, au, etat)
         SELECT $1, $2, $3, code, $4, $4, 'a_signer' FROM ref_stage_dispositif ORDER BY code LIMIT 1",
    )
    .bind(stage_id).bind(etab).bind(lea).bind(jour).execute(ent.pool_verif()).await.expect("dossier de stage");
    let stage = "stage".to_string();
    assert!(
        !retires(&ent, etab, lea, jour).await.contains(&stage),
        "non signé : le repas reste prévu"
    );
    sql(
        &ent,
        "UPDATE ent_stage SET etat = 'signe' WHERE etablissement_id = $1 AND id = $2",
        etab,
        stage_id,
    )
    .await;
    assert!(retires(&ent, etab, lea, jour).await.contains(&stage));
    // Jour déclaré non travaillé : le repas revient.
    sqlx::query("INSERT INTO ent_stage_horaire_exception (id, etablissement_id, stage_id, jour) VALUES ($1,$2,$3,$4)")
        .bind(Uuid::new_v4()).bind(etab).bind(stage_id).bind(jour).execute(ent.pool_verif()).await.expect("exception");
    assert!(!retires(&ent, etab, lea, jour).await.contains(&stage));
    // Stage rompu avant ce jour, puis clos : le repas reste prévu.
    sql(
        &ent,
        "DELETE FROM ent_stage_horaire_exception WHERE etablissement_id = $1 AND stage_id = $2",
        etab,
        stage_id,
    )
    .await;
    sqlx::query(
        "INSERT INTO ent_stage_fait (id, etablissement_id, stage_id, a, type, etat_apres, acteur_type)
         VALUES ($1, $2, $3, $4::date - interval '1 day', 'rupture', 'rompu', 'systeme')",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(stage_id).bind(jour).execute(ent.pool_verif()).await.expect("rupture");
    sql(
        &ent,
        "UPDATE ent_stage SET etat = 'clos' WHERE etablissement_id = $1 AND id = $2",
        etab,
        stage_id,
    )
    .await;
    assert!(!retires(&ent, etab, lea, jour).await.contains(&stage));
}

#[tokio::test]
async fn regime_pose_les_jours_sans_toucher_les_choix_a_la_main() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let midi = activite_midi(&ent, etab).await;
    sql(
        &ent,
        "DELETE FROM ent_eleve_grille_repas WHERE etablissement_id = $1 AND eleve_id = $2",
        etab,
        lea,
    )
    .await;
    sql(
        &ent,
        "UPDATE ent_eleve SET regime = 'DP' WHERE etablissement_id = $1 AND id = $2",
        etab,
        lea,
    )
    .await;
    let ecart = |v: Vec<EcartRegimeRepas>| v.into_iter().find(|e| e.eleve_id == lea);
    let e = ecart(
        ent.repas_ecarts_regime_for_actor(etab, "admin", jour)
            .await
            .unwrap(),
    )
    .expect("écart");
    assert_eq!(e.situation, "sans_jours");
    ent.repas_appliquer_regime_for_actor(etab, "admin", cast.cpe.user_id, vec![lea], jour)
        .await
        .expect("appliquer");
    assert!(ecart(
        ent.repas_ecarts_regime_for_actor(etab, "admin", jour)
            .await
            .unwrap()
    )
    .is_none());
    // Jours choisis à la main : signalés, jamais réécrits.
    sql(&ent, "UPDATE ent_eleve_grille_repas SET jeu = false WHERE etablissement_id = $1 AND eleve_id = $2", etab, lea).await;
    let e = ecart(
        ent.repas_ecarts_regime_for_actor(etab, "admin", jour)
            .await
            .unwrap(),
    )
    .expect("écart");
    assert_eq!(e.situation, "atypique");
    assert_eq!(
        ent.repas_appliquer_regime_for_actor(etab, "admin", cast.cpe.user_id, vec![lea], jour)
            .await
            .unwrap(),
        0
    );
    // Externe : les jours sont clos.
    sql(
        &ent,
        "UPDATE ent_eleve SET regime = 'EXT' WHERE etablissement_id = $1 AND id = $2",
        etab,
        lea,
    )
    .await;
    ent.repas_appliquer_regime_for_actor(etab, "admin", cast.cpe.user_id, vec![lea], jour)
        .await
        .expect("clore");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_eleve_grille_repas WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3 AND (date_fin IS NULL OR date_fin >= $4)")
        .bind(etab).bind(lea).bind(midi).bind(jour).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(n, 0);
}
