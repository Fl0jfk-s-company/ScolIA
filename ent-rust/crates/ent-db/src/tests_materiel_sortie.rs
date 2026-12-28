//! Socle 44, sortie de l'inventaire (migration 7496) : chaque refus, la dérogation et les contournements (CRM-20 à 22).
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use chrono::{Duration, NaiveDate};
use ent_auth::Role;
use ent_types::materiel::{SortieReglagesDto, SortieSaisieDto};
use uuid::Uuid;

use crate::materiel_m1::{BienSaisie, EtatSaisie, PretSaisie, RetourSaisie};
use crate::ref_commun::Acteur;
use crate::tests_voyages_v0a::Cadre;
use crate::tests_voyages_v0d::cadre;
use crate::EntDbError;

async fn bien(c: &Cadre, a: &Acteur<'_>, etiquette: &str, categorie: &str) -> Uuid {
    c.ent
        .materiel_bien_creer(
            a,
            BienSaisie {
                etiquette: etiquette.into(),
                categorie: categorie.into(),
                libelle: "Matériel à réformer".into(),
                numero_serie: None,
                acquis_le: None,
                lieu_libelle: None,
            },
        )
        .await
        .unwrap()
        .id
}

async fn saisie(
    c: &Cadre,
    a: &Acteur<'_>,
    id: Uuid,
    type_: Option<&str>,
    jour: NaiveDate,
) -> SortieSaisieDto {
    let version = c
        .ent
        .materiel_sortie_biens(a)
        .await
        .unwrap()
        .into_iter()
        .find(|b| b.id == id)
        .unwrap()
        .version;
    SortieSaisieDto {
        version,
        devenir: "d3e".into(),
        decision_type: type_.map(Into::into),
        decision_reference: type_.map(|_| "DEL-2026-14".into()),
        decision_date: type_.map(|_| jour),
        derogation_motif: None,
    }
}

fn message(r: Result<impl std::fmt::Debug, EntDbError>) -> String {
    r.expect_err("refus attendu").to_string()
}

async fn etat(c: &Cadre, id: Uuid) -> (String, bool) {
    sqlx::query_as(
        "SELECT etat, reforme_proposee_le IS NOT NULL FROM ent_materiel_bien WHERE id = $1",
    )
    .bind(id)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn refus_un_par_un_puis_sortie_tracee() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let pc = bien(&c, &dir, "PC-1", "informatique").await;

    // Seul le gestionnaire sort un bien.
    assert!(c.ent.materiel_sortie_biens(&prof).await.is_err());
    assert!(c.ent.materiel_sorties(&prof).await.is_err());

    // La voie directe est fermée, pour la direction aussi.
    let v = c.ent.materiel_sortie_biens(&dir).await.unwrap()[0].version;
    let m = message(
        c.ent
            .materiel_bien_etat(
                &dir,
                pc,
                EtatSaisie {
                    etat: "reforme".into(),
                    version: v,
                },
            )
            .await,
    );
    assert!(m.contains("sortie de l'inventaire"), "{m}");
    // La base refuse aussi tout autre chemin d'écriture.
    assert!(
        sqlx::query("UPDATE ent_materiel_bien SET etat = 'reforme' WHERE id = $1")
            .bind(pc)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("INSERT INTO ent_materiel_bien (id, etablissement_id, etiquette, categorie, libelle, etat) VALUES ($1,$2,'X','autre','x','reforme')")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .execute(c.ent.pool_verif())
        .await
        .is_err());

    // CRM-20 : rien de renseigné, le bien reste proposé à la réforme et visible.
    let s = saisie(&c, &dir, pc, None, jour).await;
    let m = message(c.ent.materiel_sortir(&dir, pc, s).await);
    assert!(
        m.contains("la décision (référence et date)")
            && m.contains("propriétaire")
            && m.contains("effacement"),
        "{m}"
    );
    assert_eq!(etat(&c, pc).await, ("en_service".to_string(), true));
    let l = c.ent.materiel_sortie_biens(&dir).await.unwrap();
    assert!(l[0].reforme_proposee && l[0].numerique && l[0].efface_le.is_none());

    // Décision incomplète, devenir inconnu, date future, version périmée.
    let mut s = saisie(&c, &dir, pc, Some("deliberation_ca"), jour).await;
    s.decision_reference = None;
    assert!(c.ent.materiel_sortir(&dir, pc, s).await.is_err());
    let mut s = saisie(&c, &dir, pc, Some("deliberation_ca"), jour).await;
    s.devenir = "poubelle".into();
    assert!(c.ent.materiel_sortir(&dir, pc, s).await.is_err());
    let s = saisie(
        &c,
        &dir,
        pc,
        Some("deliberation_ca"),
        jour + Duration::days(1),
    )
    .await;
    assert!(message(c.ent.materiel_sortir(&dir, pc, s).await).contains("futur"));
    let mut s = saisie(&c, &dir, pc, Some("deliberation_ca"), jour).await;
    s.version -= 1;
    assert!(c.ent.materiel_sortir(&dir, pc, s).await.is_err());

    // Propriétaire renseigné, il manque encore l'effacement (CRM-21).
    c.ent
        .materiel_proprietaire(&dir, pc, "etablissement")
        .await
        .unwrap();
    let s = saisie(&c, &dir, pc, Some("deliberation_ca"), jour).await;
    let m = message(c.ent.materiel_sortir(&dir, pc, s).await);
    assert!(m.contains("effacement") && !m.contains("décision"), "{m}");
    // Effacement : méthode connue, pas dans le futur.
    assert!(c
        .ent
        .materiel_effacement_attester(&dir, pc, "a_la_main", jour)
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_effacement_attester(&dir, pc, "reinitialisation", jour + Duration::days(1))
        .await
        .is_err());
    let b = c
        .ent
        .materiel_effacement_attester(&dir, pc, "effacement_certifie", jour)
        .await
        .unwrap();
    assert_eq!(b.efface_le, Some(jour));
    let s = saisie(&c, &dir, pc, Some("deliberation_ca"), jour).await;
    let t = c.ent.materiel_sortir(&dir, pc, s).await.unwrap();
    assert!(t.manques.is_empty() && t.derogation_motif.is_none());
    assert_eq!(t.decision_reference.as_deref(), Some("DEL-2026-14"));
    assert_eq!(etat(&c, pc).await, ("reforme".to_string(), false));
    // Sorti : plus de retour en arrière ni de seconde sortie ; il reste au registre.
    assert!(c.ent.materiel_sortie_biens(&dir).await.unwrap().is_empty());
    assert!(c
        .ent
        .materiel_reforme_proposer(&dir, pc, true)
        .await
        .is_err());
    assert!(c
        .ent
        .materiel_proprietaire(&dir, pc, "collectivite")
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_materiel_bien SET etat = 'en_service' WHERE id = $1")
            .bind(pc)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
    assert_eq!(c.ent.materiel_sorties(&dir).await.unwrap().len(), 1);
}

#[tokio::test]
async fn pret_reservation_et_effacement_perime() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let pc = bien(&c, &dir, "PC-2", "informatique").await;
    c.ent
        .materiel_proprietaire(&dir, pc, "etablissement")
        .await
        .unwrap();
    c.ent
        .materiel_effacement_attester(&dir, pc, "reinitialisation", jour)
        .await
        .unwrap();

    let pret = c
        .ent
        .materiel_preter(
            &dir,
            PretSaisie {
                bien_id: pc,
                eleve_id: Some(c.eleves[0]),
                user_id: None,
                classe_id: None,
                responsable_user_id: None,
                retour_prevu: jour + Duration::days(3),
                etat_depart: None,
            },
        )
        .await
        .unwrap();
    let s = saisie(&c, &dir, pc, Some("deliberation_ca"), jour).await;
    assert!(message(c.ent.materiel_sortir(&dir, pc, s).await).contains("prêté"));
    assert!(c
        .ent
        .materiel_effacement_attester(&dir, pc, "reinitialisation", jour)
        .await
        .is_err());
    c.ent
        .materiel_retour(&dir, pret.id, RetourSaisie { etat_retour: None })
        .await
        .unwrap();
    // Le prêt a rendu l'attestation antérieure sans valeur.
    let s = saisie(&c, &dir, pc, Some("deliberation_ca"), jour).await;
    assert!(message(c.ent.materiel_sortir(&dir, pc, s).await).contains("effacement"));

    // Une réservation à venir bloque la sortie.
    c.ent
        .materiel_effacement_attester(&dir, pc, "reinitialisation", jour)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_materiel_reservation (id, etablissement_id, bien_id, demandeur_user_id, debut, fin, intitule) VALUES ($1,$2,$3,$4, now() + interval '1 day', now() + interval '25 hours', 'Cours')")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(pc)
        .bind(c.dir)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let s = saisie(&c, &dir, pc, Some("deliberation_ca"), jour).await;
    assert!(message(c.ent.materiel_sortir(&dir, pc, s).await).contains("réservations"));
}

#[tokio::test]
async fn bien_de_la_collectivite_et_derogation() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let sec = c.a(c.sec, Role::Administratif);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let table = bien(&c, &sec, "MOB-1", "mobilier").await;
    c.ent
        .materiel_proprietaire(&sec, table, "collectivite")
        .await
        .unwrap();

    // CRM-22 : la délibération de l'établissement ne sort pas un bien de la collectivité.
    let s = saisie(&c, &sec, table, Some("deliberation_ca"), jour).await;
    let m = message(c.ent.materiel_sortir(&sec, table, s).await);
    assert!(m.contains("décision du propriétaire"), "{m}");
    // Le secrétariat ne contourne pas en changeant le propriétaire.
    assert!(c
        .ent
        .materiel_proprietaire(&sec, table, "etablissement")
        .await
        .is_err());

    // Dérogation : ni le secrétariat, ni un motif trop court.
    let mut s = saisie(&c, &sec, table, Some("deliberation_ca"), jour).await;
    s.derogation_motif = Some("Mobilier détruit par un dégât des eaux".into());
    assert!(message(c.ent.materiel_sortir(&sec, table, s.clone()).await).contains("direction"));
    let mut court = s.clone();
    court.derogation_motif = Some("vu".into());
    assert!(c.ent.materiel_sortir(&dir, table, court).await.is_err());
    assert_eq!(etat(&c, table).await.0, "en_service");
    let t = c.ent.materiel_sortir(&dir, table, s).await.unwrap();
    assert_eq!(t.manques, vec!["decision_proprietaire"]);
    assert!(t.derogation_motif.is_some());

    // Avec la décision de la collectivité, aucune dérogation.
    let chaise = bien(&c, &sec, "MOB-2", "mobilier").await;
    c.ent
        .materiel_proprietaire(&sec, chaise, "collectivite")
        .await
        .unwrap();
    let s = saisie(&c, &sec, chaise, Some("decision_collectivite"), jour).await;
    let t = c.ent.materiel_sortir(&sec, chaise, s).await.unwrap();
    assert!(t.manques.is_empty());
    assert_eq!(t.proprietaire.as_deref(), Some("collectivite"));
}

#[tokio::test]
async fn reglages_reserves_a_la_direction() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let sec = c.a(c.sec, Role::Administratif);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    assert_eq!(
        c.ent.materiel_sortie_reglages(&sec).await.unwrap(),
        SortieReglagesDto::default()
    );
    let aucune = SortieReglagesDto {
        exiger_decision: false,
        exiger_effacement: false,
        exiger_proprietaire: false,
    };
    assert!(c
        .ent
        .materiel_sortie_reglages_definir(&sec, aucune)
        .await
        .is_err());
    c.ent
        .materiel_sortie_reglages_definir(&dir, aucune)
        .await
        .unwrap();
    let pc = bien(&c, &sec, "PC-3", "informatique").await;
    let s = saisie(&c, &sec, pc, None, jour).await;
    let t = c.ent.materiel_sortir(&sec, pc, s).await.unwrap();
    assert!(t.manques.is_empty() && t.decision_type.is_none());
}
