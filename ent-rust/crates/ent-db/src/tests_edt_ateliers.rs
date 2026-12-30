//! Socle 10 (emploi du temps), lot T14 : ateliers à inscription (EDT-209, EDT-210).
//! Base locale de test (feature `labo`). Chaque test crée son propre établissement.

use super::*;
use crate::tests_edt_t1_t2::{acteur, adm, decor, dir, labo, Decor};
use ent_auth::Role;
use ent_types::edt_ateliers::{
    AffectationAtelierBody, NouvelAtelierBody, NouvelleCampagneAtelierBody, VoeuxAtelierBody,
};
use uuid::Uuid;

fn est_forbidden<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}
fn est_refus<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

/// Un groupe neuf réunissant Léa et Tom pour toute l'année.
async fn groupe(ent: &PgEnt, cast: &LaboCast, d: &Decor) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,'Ateliers')")
        .bind(id)
        .bind(cast.etablissement_id)
        .bind(d.annee_id)
        .bind(format!("AT{}", &id.simple().to_string()[..8]))
        .execute(ent.pool())
        .await
        .unwrap();
    for eleve in [cast.eleve_lea_id, cast.eleve_tom_id] {
        sqlx::query(
            "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(cast.etablissement_id)
        .bind(d.annee_id)
        .bind(eleve)
        .bind(id)
        .bind(d.annee_debut)
        .execute(ent.pool())
        .await
        .unwrap();
    }
    id
}

fn atelier(libelle: &str, capacite: i16, cours_id: Option<Uuid>) -> NouvelAtelierBody {
    NouvelAtelierBody {
        libelle: libelle.into(),
        capacite,
        cours_id,
        ..Default::default()
    }
}

#[tokio::test]
async fn t14_campagne_voeux_repartition_ajustement_publication() {
    let Some((ent, cast)) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let d = decor(&ent, &cast).await;
    let g = groupe(&ent, &cast, &d).await;
    let nouvelle = NouvelleCampagneAtelierBody {
        annee_id: d.annee_id,
        libelle: "AP cycle 1".into(),
        du: d.annee_debut,
        au: d.annee_fin,
        nb_voeux: 2,
        obligatoire: true,
        classe_ids: vec![],
        groupe_ids: vec![g],
    };
    let lea = acteur(&cast, cast.parent_lea.user_id, Role::Parent);
    let prof = acteur(&cast, cast.prof.user_id, Role::Prof);
    assert!(est_forbidden(
        ent.edt_choix_creer_campagne(&prof, &nouvelle).await
    ));
    assert!(est_forbidden(
        ent.edt_choix_creer_campagne(&lea, &nouvelle).await
    ));
    let c = ent
        .edt_choix_creer_campagne(&adm(&cast), &nouvelle)
        .await
        .unwrap();
    assert_eq!(c.etat, "brouillon");
    // Pas d'ouverture sans atelier.
    assert!(est_refus(ent.edt_choix_ouvrir(&dir(&cast), c.id).await));
    let theatre = ent
        .edt_choix_ajouter_atelier(&dir(&cast), c.id, &atelier("Théâtre", 1, Some(d.cours)))
        .await
        .unwrap();
    let echecs = ent
        .edt_choix_ajouter_atelier(&dir(&cast), c.id, &atelier("Échecs", 1, None))
        .await
        .unwrap();
    // Brouillon : la famille ne voit rien et ne saisit rien.
    assert!(ent
        .edt_choix_mes(&lea, Some(cast.eleve_lea_id))
        .await
        .unwrap()
        .is_empty());
    let voeux = VoeuxAtelierBody {
        eleve_id: Some(cast.eleve_lea_id),
        atelier_ids: vec![theatre, echecs],
    };
    assert!(est_refus(ent.edt_choix_saisir(&lea, c.id, &voeux).await));
    ent.edt_choix_ouvrir(&dir(&cast), c.id).await.unwrap();
    ent.edt_choix_saisir(&lea, c.id, &voeux).await.unwrap();
    // Jamais l'enfant d'un autre ; pas plus de vœux que prévu ni deux fois le même.
    let tom = VoeuxAtelierBody {
        eleve_id: Some(cast.eleve_tom_id),
        atelier_ids: vec![theatre],
    };
    assert!(est_forbidden(ent.edt_choix_saisir(&lea, c.id, &tom).await));
    let double = VoeuxAtelierBody {
        eleve_id: Some(cast.eleve_lea_id),
        atelier_ids: vec![theatre, theatre],
    };
    assert!(ent.edt_choix_saisir(&lea, c.id, &double).await.is_err());
    ent.edt_choix_saisir(&adm(&cast), c.id, &tom).await.unwrap();
    // Répartir avant la clôture est refusé.
    assert!(est_refus(ent.edt_choix_repartir(&dir(&cast), c.id).await));
    ent.edt_choix_clore(&dir(&cast), c.id).await.unwrap();
    assert!(est_refus(ent.edt_choix_saisir(&lea, c.id, &voeux).await));
    // Clôture trop rapide : on rouvre, la famille corrige, on clôt à nouveau.
    ent.edt_choix_ouvrir(&dir(&cast), c.id).await.unwrap();
    ent.edt_choix_saisir(&lea, c.id, &voeux).await.unwrap();
    ent.edt_choix_clore(&dir(&cast), c.id).await.unwrap();
    let bilan = ent.edt_choix_repartir(&dir(&cast), c.id).await.unwrap();
    assert_eq!(
        (bilan.affectes, bilan.premier_voeu, bilan.sans_atelier),
        (2, 1, 0)
    );
    let avant = ent.edt_choix_detail(&dir(&cast), c.id).await.unwrap();
    assert!(avant.campagne.graine.is_some());
    // Même graine : la répartition rejouée est identique.
    ent.edt_choix_repartir(&dir(&cast), c.id).await.unwrap();
    assert_eq!(
        ent.edt_choix_detail(&dir(&cast), c.id).await.unwrap(),
        avant
    );
    // Répartie : la saisie ne se rouvre plus.
    assert!(est_refus(ent.edt_choix_ouvrir(&dir(&cast), c.id).await));
    // Rien n'est annoncé avant la publication.
    let mes = ent
        .edt_choix_mes(&lea, Some(cast.eleve_lea_id))
        .await
        .unwrap();
    assert_eq!(
        (mes.len(), mes[0].atelier_id, mes[0].campagne.graine),
        (1, None, None)
    );
    // Ajustement à la main : un atelier complet refuse ; on libère puis on déplace.
    let de = |e: Uuid| {
        avant
            .inscrits
            .iter()
            .find(|i| i.eleve_id == e)
            .unwrap()
            .atelier_id
            .unwrap()
    };
    let (de_lea, de_tom) = (de(cast.eleve_lea_id), de(cast.eleve_tom_id));
    let vers = |eleve_id: Uuid, atelier_id: Option<Uuid>| AffectationAtelierBody {
        eleve_id,
        atelier_id,
    };
    assert!(est_refus(
        ent.edt_choix_affecter(&dir(&cast), c.id, &vers(cast.eleve_lea_id, Some(de_tom)))
            .await
    ));
    ent.edt_choix_affecter(&dir(&cast), c.id, &vers(cast.eleve_tom_id, None))
        .await
        .unwrap();
    // Campagne obligatoire : un élève sans atelier bloque la publication.
    assert!(est_refus(ent.edt_choix_publier(&dir(&cast), c.id).await));
    ent.edt_choix_affecter(&dir(&cast), c.id, &vers(cast.eleve_lea_id, Some(de_tom)))
        .await
        .unwrap();
    ent.edt_choix_affecter(&dir(&cast), c.id, &vers(cast.eleve_tom_id, Some(de_lea)))
        .await
        .unwrap();
    // Les choix faits à la main survivent à une nouvelle répartition.
    ent.edt_choix_repartir(&dir(&cast), c.id).await.unwrap();
    ent.edt_choix_publier(&dir(&cast), c.id).await.unwrap();
    let mes = ent
        .edt_choix_mes(&lea, Some(cast.eleve_lea_id))
        .await
        .unwrap();
    assert_eq!(mes[0].atelier_id, Some(de_tom));
    // L'atelier rattaché à un cours y inscrit son élève pour le cycle.
    let membres: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cours_membre WHERE etablissement_id = $1 AND cours_id = $2 AND motif_code = 'decloisonnement'",
    )
    .bind(cast.etablissement_id)
    .bind(d.cours)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(membres, 1);
    // Publié : plus rien ne change.
    assert!(est_refus(
        ent.edt_choix_affecter(&dir(&cast), c.id, &vers(cast.eleve_tom_id, None))
            .await
    ));
    assert!(est_refus(ent.edt_choix_repartir(&dir(&cast), c.id).await));
}
