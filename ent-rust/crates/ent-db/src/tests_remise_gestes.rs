//! Socle 4, lot A5 : procuration temporaire, carte de retrait et fiche de secours contre la base locale (feature
//! `labo`) ; sans `ENT_DATABASE_URL`, scénarios ignorés en local. L'instant est fourni à chaque commande.

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{NaiveDate, TimeZone, Utc};
use ent_types::accueil::RemiseSaisieDto;
use ent_types::remise_gestes::*;
use uuid::Uuid;

fn t() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 10, 14, 0, 0).unwrap()
}

fn jour(m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, j).unwrap()
}

async fn net(ent: &PgEnt, c: &LaboCast) {
    for table in [
        "ent_procuration",
        "ent_carte_retrait",
        "ent_eleve_interdiction",
    ] {
        sqlx::query(&format!(
            "DELETE FROM {table} WHERE etablissement_id = $1 AND eleve_id = $2"
        ))
        .bind(c.etablissement_id)
        .bind(c.eleve_lea_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
}

fn demande(c: &LaboCast, nom: &str) -> ProcurationDemandeDto {
    ProcurationDemandeDto {
        eleve_id: c.eleve_lea_id,
        nom: nom.into(),
        prenom: "Claude".into(),
        telephone: Some("0600000000".into()),
        relation: "tante".into(),
        du: jour(3, 10),
        au: jour(5, 10),
        droits: vec!["remise".into(), "recevoir_urgences".into()],
    }
}

async fn personne_de(ent: &PgEnt, etab: Uuid, procuration: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT personne_id FROM ent_procuration WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(procuration)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn procuration_puis_carte_puis_fiche() {
    let Some((ent, c)) = labo().await else { return };
    net(&ent, &c).await;
    let etab = c.etablissement_id;
    let (parent, dir, adm) = (
        c.parent_lea.user_id,
        c.direction.user_id,
        c.administratif.user_id,
    );
    let nom = format!("Mandataire{}", Uuid::new_v4().simple());

    // Plus de trois mois : refusé.
    let mut longue = demande(&c, &nom);
    longue.au = jour(8, 1);
    assert!(ent
        .demander_procuration_a(etab, parent, "parent", &longue, t())
        .await
        .is_err());

    let id = ent
        .demander_procuration_a(etab, parent, "parent", &demande(&c, &nom), t())
        .await
        .unwrap();
    // La famille ne valide pas sa propre demande.
    let oui = ProcurationDecisionDto {
        accepter: true,
        personne_id: None,
        motif: None,
    };
    assert!(ent
        .decider_procuration_a(etab, parent, "parent", id, &oui, t())
        .await
        .is_err());
    ent.decider_procuration_a(etab, dir, "direction", id, &oui, t())
        .await
        .unwrap();
    let mandataire = personne_de(&ent, etab, id).await;
    let remise = RemiseSaisieDto {
        eleve_id: c.eleve_lea_id,
        personne_id: mandataire,
        motif: "fin_de_journee".into(),
        piece_verifiee: true,
    };
    ent.remettre_eleve_a(etab, adm, "accueil", &remise, t())
        .await
        .unwrap();

    // Carte : le code n'est pas en base, la vérification rejuge la remise.
    let emission = CarteEmissionDto {
        personne_id: mandataire,
        expire_le: None,
    };
    let carte = ent
        .emettre_carte_retrait_a(etab, dir, "direction", c.eleve_lea_id, &emission, t())
        .await
        .unwrap();
    let en_clair: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_carte_retrait WHERE empreinte = $1")
            .bind(&carte.code)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(en_clair, 0);
    let v = ent
        .verifier_carte_retrait_a(etab, adm, "accueil", &carte.code.to_lowercase(), t())
        .await
        .unwrap();
    assert_eq!(
        (v.eleve_id, v.verdict.as_str()),
        (c.eleve_lea_id, "autorisee")
    );

    let fiche = ent
        .fiche_secours_a(etab, dir, "direction", t())
        .await
        .unwrap();
    assert!(fiche.starts_with(b"%PDF"));
    assert!(ent
        .fiche_secours_a(etab, parent, "parent", t())
        .await
        .is_err());

    // Révocation de la procuration : la carte reste lisible mais ne vaut plus remise.
    ent.revoquer_procuration_a(etab, parent, "parent", id, t())
        .await
        .unwrap();
    assert!(ent
        .remettre_eleve_a(etab, adm, "accueil", &remise, t())
        .await
        .is_err());
    let v = ent
        .verifier_carte_retrait_a(etab, adm, "accueil", &carte.code, t())
        .await
        .unwrap();
    assert_eq!(v.verdict, "non_autorisee");
    ent.revoquer_carte_retrait_a(etab, dir, "direction", carte.id, t())
        .await
        .unwrap();
    assert!(ent
        .verifier_carte_retrait_a(etab, adm, "accueil", &carte.code, t())
        .await
        .is_err());

    // Jamais au profit d'une personne visée par une interdiction (rapprochement par le nom).
    let interdit = format!("Interdit{}", Uuid::new_v4().simple());
    let id = ent
        .demander_procuration_a(etab, parent, "parent", &demande(&c, &interdit), t())
        .await
        .unwrap();
    let vise = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, source) VALUES ($1,$2,$3,'Claude','saisie')")
        .bind(vise)
        .bind(etab)
        .bind(&interdit)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par) \
         VALUES ($1,$2,$3,$4,ARRAY['remise'],'decision_justice','Appeler la direction','2026-01-01',$5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c.eleve_lea_id)
    .bind(vise)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent
        .decider_procuration_a(etab, dir, "direction", id, &oui, t())
        .await
        .is_err());
    net(&ent, &c).await;
}
