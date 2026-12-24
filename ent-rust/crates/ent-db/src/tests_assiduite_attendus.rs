//! L'appel sait où l'élève est attendu (audit EQ002, EQ003, EQ036) : voyage, stage, examen, entreprise,
//! sortie exceptionnelle acceptée, inaptitude d'EPS. Sans `ENT_DATABASE_URL` : ignorés.

use super::*;
use chrono::{NaiveDate, NaiveTime};
use domain_eleve::{DeciderDemandeSortie, DemanderSortieExceptionnelle, SortieCreneau};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| { e.install_brain_p0(); }).await;
    Some((ent, cast))
}

async fn sql(ent: &PgEnt, q: &str, etab: Uuid, id: Uuid) {
    sqlx::query(q).bind(etab).bind(id).execute(ent.pool_verif()).await.expect(q);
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
        .seed_creneau_du_jour(etab, "4B", matiere, cast.prof.user_id, jour, h(8), h(9), None)
        .await
        .expect("créneau")
        .id;
    let a = ent.ouvrir_appel(etab, c, jour, cast.prof.user_id, "prof").await.expect("ouvrir").0.id;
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
    let Some((ent, cast)) = labo().await else { return };
    let (a, jour) = appel(&ent, &cast, "Stage").await;
    assert_eq!(ligne(&ent, &cast, a).await, present());
    let conv = stage(&ent, &cast, jour).await;
    assert_eq!(ligne(&ent, &cast, a).await, attendu("attendu_ailleurs", "en stage"));
    sql(&ent, "UPDATE ent_convention_stage SET statut = 'annulee' WHERE etablissement_id = $1 AND id = $2", cast.etablissement_id, conv).await;
    assert_eq!(ligne(&ent, &cast, a).await, present());
    // Rétablie : la situation annulée par le système revit.
    sql(&ent, "UPDATE ent_convention_stage SET statut = 'declaree' WHERE etablissement_id = $1 AND id = $2", cast.etablissement_id, conv).await;
    assert_eq!(ligne(&ent, &cast, a).await, attendu("attendu_ailleurs", "en stage"));
}

#[tokio::test]
async fn saisie_a_la_main_jamais_reecrite() {
    let Some((ent, cast)) = labo().await else { return };
    let (a, jour) = appel(&ent, &cast, "Main").await;
    stage(&ent, &cast, jour).await;
    assert_eq!(ligne(&ent, &cast, a).await.0, "attendu_ailleurs");
    ent.pointer_ligne_v2(cast.etablissement_id, a, cast.eleve_lea_id, cast.prof.user_id, "prof",
        SaisieLigne { etat: "present".into(), minutes: None, lieu_code: None }, "web").await.expect("pointer");
    assert_eq!(ligne(&ent, &cast, a).await.0, "present");
}

#[tokio::test]
async fn sortie_exceptionnelle_acceptee_prevenue_refusee_sans_effet() {
    let Some((ent, cast)) = labo().await else { return };
    let (a, jour) = appel(&ent, &cast, "Sortie").await;
    let d = ent
        .demander_sortie_exceptionnelle_for_actor("cpe", DemanderSortieExceptionnelle {
            etablissement_id: cast.etablissement_id,
            eleve_id: cast.eleve_lea_id,
            jour,
            creneau: SortieCreneau::Matin,
            motif: "Rendez-vous".into(),
            actor_user_id: cast.cpe.user_id,
        })
        .await
        .expect("demande");
    assert_eq!(ligne(&ent, &cast, a).await, present(), "en attente : rien ne change");
    ent.decider_demande_sortie_for_actor("cpe", DeciderDemandeSortie {
        etablissement_id: cast.etablissement_id,
        demande_id: d.id,
        accepter: true,
        decision_note: String::new(),
        actor_user_id: cast.cpe.user_id,
    })
    .await
    .expect("acceptation");
    assert_eq!(ligne(&ent, &cast, a).await, attendu("absent", "sortie autorisée"));
}

#[tokio::test]
async fn voyage_pret_attendu_ailleurs() {
    let Some((ent, cast)) = labo().await else { return };
    let (a, jour) = appel(&ent, &cast, "Voyage").await;
    let (etab, sortie) = (cast.etablissement_id, Uuid::new_v4());
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let porteur: Uuid = sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 ORDER BY id LIMIT 1")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_sortie (id, etablissement_id, annee_id, reference, titre, nature, forme, destination, debut, fin, etat, porteur_personne_id)
         VALUES ($1,$2,$3,$4,'Musée','obligatoire','sans_nuitee','proximite',
                 ($5::date + time '07:00') AT TIME ZONE 'Europe/Paris', ($5::date + time '17:00') AT TIME ZONE 'Europe/Paris', 'prete', $6)")
        .bind(sortie).bind(etab).bind(annee.id).bind(format!("AT-{}", &sortie.simple().to_string()[..12])).bind(jour).bind(porteur)
        .execute(ent.pool_verif()).await.expect("sortie");
    sqlx::query("INSERT INTO ent_sortie_participant (id, etablissement_id, sortie_id, eleve_id, etat) VALUES ($1,$2,$3,$4,'inscrit')")
        .bind(Uuid::new_v4()).bind(etab).bind(sortie).bind(cast.eleve_lea_id)
        .execute(ent.pool_verif()).await.expect("participant");
    assert_eq!(ligne(&ent, &cast, a).await, attendu("attendu_ailleurs", "en sortie"));
}

#[tokio::test]
async fn inaptitude_eps_dispense_de_pratique_en_eps_seulement() {
    let Some((ent, cast)) = labo().await else { return };
    let (maths, _) = appel(&ent, &cast, "Maths").await;
    let (eps, jour) = appel(&ent, &cast, "EPS").await;
    sqlx::query(
        "INSERT INTO ent_san_inaptitude (id, etablissement_id, eleve_id, matiere, nature, du, au, remise_le, origine, saisie_par)
         VALUES ($1,$2,$3,'eps','totale',$4,$4,$4,'certificat',$5)")
        .bind(Uuid::new_v4()).bind(cast.etablissement_id).bind(cast.eleve_lea_id).bind(jour).bind(cast.cpe.user_id)
        .execute(ent.pool_verif()).await.expect("inaptitude");
    assert_eq!(ligne(&ent, &cast, eps).await, attendu("present_dispense", "dispensé de pratique"));
    assert_eq!(ligne(&ent, &cast, maths).await, present());
}
