//! Socle 12, lot AS9a (dossier annuel d'assiduité, trace de transmission d'un signalement). Réf. : `docs/socles/12_ASSIDUITE.md`
//! §13.3, §13.6 ; RA-10, R-AS26. Chaque test travaille dans un établissement neuf (jeu de labo).
//! Sans `ENT_DATABASE_URL` : ignorés par absence de base (le test échoue en CI, qui fournit Postgres).

use super::*;
use crate::assiduite_as9::{
    AjouterEvenement, AnnulerEvenement, DesignerReferent, NoterTransmission,
};
use chrono::{Datelike, Duration, NaiveDate};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn invalide<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::SaisieInvalide(_)))
}

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::ConflitDossier(_)))
}

fn evenement(t: &str, libelle: &str, famille: bool) -> AjouterEvenement {
    AjouterEvenement {
        type_evenement: t.into(),
        libelle: libelle.into(),
        echeance: None,
        visible_famille: famille,
    }
}

#[tokio::test]
async fn as9_dossier_chronologie_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let cpe = cast.cpe.user_id;
    let lea = cast.eleve_lea_id;
    // Pas de dossier tant qu'aucun geste n'a eu lieu.
    assert!(ent
        .dossier_annuel_for_actor(etab, cpe, "cpe", lea)
        .await
        .unwrap()
        .is_none());
    // Un professeur et une famille n'y accèdent pas.
    assert!(interdit(
        ent.dossier_annuel_ouvrir_for_actor(etab, cast.prof.user_id, "prof", lea)
            .await
    ));
    assert!(interdit(
        ent.dossier_annuel_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
            .await
    ));
    // Validation du type, du libellé et de la note.
    assert!(invalide(
        ent.dossier_evenement_ajouter_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            evenement("inconnu", "x", false)
        )
        .await
    ));
    assert!(invalide(
        ent.dossier_evenement_ajouter_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            evenement("entretien", "   ", false)
        )
        .await
    ));
    assert!(invalide(
        ent.dossier_evenement_ajouter_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            evenement("note", "interne", true)
        )
        .await
    ));
    let mut avec_echeance = evenement("engagement", "Arriver à l'heure le lundi", true);
    avec_echeance.echeance =
        Some(ent.aujourdhui_etablissement(etab).await.unwrap() + Duration::days(14));
    let e1 = ent
        .dossier_evenement_ajouter_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            evenement("entretien", "Entretien avec la famille", true),
        )
        .await
        .unwrap();
    let e2 = ent
        .dossier_evenement_ajouter_for_actor(etab, cpe, "cpe", lea, avec_echeance)
        .await
        .unwrap();
    let e3 = ent
        .dossier_evenement_ajouter_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            evenement("note", "Élève fatigué en ce moment", false),
        )
        .await
        .unwrap();
    assert!(e1.visible_famille && e2.echeance.is_some() && !e3.visible_famille);
    let d = ent
        .dossier_annuel_for_actor(etab, cpe, "cpe", lea)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(d.etat, "ouvert");
    assert_eq!(d.evenements.len(), 3);
    // Ouvrir deux fois ne crée pas deux dossiers.
    let d2 = ent
        .dossier_annuel_ouvrir_for_actor(etab, cpe, "cpe", lea)
        .await
        .unwrap();
    assert_eq!(d.id, d2.id);
    // Un événement ne se supprime pas en base (déclencheur).
    let rejet = sqlx::query(
        "DELETE FROM ent_asd_dossier_evenement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(e1.id)
    .execute(ent.pool_verif())
    .await;
    assert!(rejet.is_err());
    // Annulation motivée, une seule fois ; la ligne reste.
    assert!(invalide(
        ent.dossier_evenement_annuler_for_actor(
            etab,
            cpe,
            "cpe",
            e3.id,
            AnnulerEvenement { motif: " ".into() }
        )
        .await
    ));
    let a = ent
        .dossier_evenement_annuler_for_actor(
            etab,
            cpe,
            "cpe",
            e3.id,
            AnnulerEvenement {
                motif: "saisie sur le mauvais élève".into(),
            },
        )
        .await
        .unwrap();
    assert!(a.annule);
    assert!(conflit(
        ent.dossier_evenement_annuler_for_actor(
            etab,
            cpe,
            "cpe",
            e3.id,
            AnnulerEvenement {
                motif: "encore".into()
            }
        )
        .await
    ));
    assert_eq!(
        ent.dossier_annuel_for_actor(etab, cpe, "cpe", lea)
            .await
            .unwrap()
            .unwrap()
            .evenements
            .len(),
        3
    );
}

#[tokio::test]
async fn as9_referent_cloture_et_famille() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let cpe = cast.cpe.user_id;
    let lea = cast.eleve_lea_id;
    // Le référent est un membre du personnel : ni un parent, ni un inconnu.
    assert!(invalide(
        ent.dossier_referent_designer_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            DesignerReferent {
                referent_user_id: cast.parent_lea.user_id
            }
        )
        .await
    ));
    assert!(invalide(
        ent.dossier_referent_designer_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            DesignerReferent {
                referent_user_id: Uuid::new_v4()
            }
        )
        .await
    ));
    let d = ent
        .dossier_referent_designer_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            DesignerReferent {
                referent_user_id: cast.prof.user_id,
            },
        )
        .await
        .unwrap();
    assert_eq!(d.referent_user_id, Some(cast.prof.user_id));
    assert!(d.evenements.iter().any(|e| e.type_evenement == "referent"));
    ent.dossier_evenement_ajouter_for_actor(
        etab,
        cpe,
        "cpe",
        lea,
        evenement("suite", "Convocation de la famille le 12", true),
    )
    .await
    .unwrap();
    ent.dossier_evenement_ajouter_for_actor(
        etab,
        cpe,
        "cpe",
        lea,
        evenement("note", "Ne pas en parler devant l'élève", false),
    )
    .await
    .unwrap();
    // La famille ne lit que les lignes ouvertes : ni note, ni référent interne, ni auteur.
    let f = ent
        .dossier_annuel_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap();
    assert_eq!(f.evenements.len(), 1);
    assert_eq!(f.evenements[0].type_evenement, "suite");
    // Les parents d'un autre élève n'y accèdent pas, ni le personnel par cette route.
    assert!(interdit(
        ent.dossier_annuel_famille_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
            .await
    ));
    assert!(interdit(
        ent.dossier_annuel_famille_for_actor(etab, cpe, "cpe", lea)
            .await
    ));
    // Clôture : idempotente, plus d'événement ensuite.
    let c = ent
        .dossier_annuel_clore_for_actor(etab, cpe, "cpe", lea)
        .await
        .unwrap();
    assert_eq!(c.etat, "clos");
    assert!(ent
        .dossier_annuel_clore_for_actor(etab, cpe, "cpe", lea)
        .await
        .unwrap()
        .clos_le
        .is_some());
    assert!(conflit(
        ent.dossier_evenement_ajouter_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            evenement("suite", "trop tard", false)
        )
        .await
    ));
    assert!(conflit(
        ent.dossier_referent_designer_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            DesignerReferent {
                referent_user_id: cast.prof.user_id
            }
        )
        .await
    ));
}

#[tokio::test]
async fn as9_transmission_du_signalement_tracee_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let mois = NaiveDate::from_ymd_opt(jour.year(), jour.month(), 1).unwrap();
    let ajouter = |statut: &'static str, eleve: Uuid| {
        let ent = &ent;
        async move {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_signalement_assiduite (id, etablissement_id, eleve_id, mois, demi_journees, seuil, statut) VALUES ($1, $2, $3, $4, 5, 4, $5)")
                .bind(id)
                .bind(etab)
                .bind(eleve)
                .bind(mois)
                .bind(statut)
                .execute(ent.pool_verif())
                .await
                .unwrap();
            id
        }
    };
    let propose = ajouter("propose", cast.eleve_lea_id).await;
    let emis = ajouter("emis", cast.eleve_tom_id).await;
    let cmd = |outil: &str, jour: NaiveDate| NoterTransmission {
        transmis_le: jour,
        outil_code: outil.into(),
        reference: Some("DOS-42".into()),
    };
    // Droits : la direction note ; la CPE et la famille non.
    assert!(interdit(
        ent.signalement_transmission_noter_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            emis,
            cmd("adesco", jour)
        )
        .await
    ));
    assert!(interdit(
        ent.signalement_transmission_noter_for_actor(
            etab,
            cast.parent_tom.user_id,
            "parent",
            emis,
            cmd("adesco", jour)
        )
        .await
    ));
    // Seul un signalement émis ; outil connu ; date ni future ni antérieure au mois.
    assert!(conflit(
        ent.signalement_transmission_noter_for_actor(
            etab,
            dir,
            "direction",
            propose,
            cmd("adesco", jour)
        )
        .await
    ));
    assert!(invalide(
        ent.signalement_transmission_noter_for_actor(
            etab,
            dir,
            "direction",
            emis,
            cmd("pigeon", jour)
        )
        .await
    ));
    assert!(invalide(
        ent.signalement_transmission_noter_for_actor(
            etab,
            dir,
            "direction",
            emis,
            cmd("adesco", jour + Duration::days(3))
        )
        .await
    ));
    assert!(invalide(
        ent.signalement_transmission_noter_for_actor(
            etab,
            dir,
            "direction",
            emis,
            cmd("adesco", mois - Duration::days(1))
        )
        .await
    ));
    assert!(ent
        .signalement_transmission_for_actor(etab, dir, "direction", emis)
        .await
        .unwrap()
        .is_none());
    let t = ent
        .signalement_transmission_noter_for_actor(etab, dir, "direction", emis, cmd("adesco", jour))
        .await
        .unwrap();
    assert_eq!(t.outil_libelle, "ADESCO");
    assert_eq!(t.reference.as_deref(), Some("DOS-42"));
    // Une seule fois, immuable, lisible de la CPE.
    assert!(conflit(
        ent.signalement_transmission_noter_for_actor(
            etab,
            dir,
            "direction",
            emis,
            cmd("mimosa", jour)
        )
        .await
    ));
    let lu = ent
        .signalement_transmission_for_actor(etab, cast.cpe.user_id, "cpe", emis)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(lu.transmis_le, jour);
    let modif = sqlx::query("UPDATE ent_asd_signalement_transmission SET outil_code = 'autre' WHERE etablissement_id = $1").bind(etab).execute(ent.pool_verif()).await;
    assert!(modif.is_err());
    assert!(interdit(
        ent.signalement_transmission_for_actor(etab, cast.parent_tom.user_id, "parent", emis)
            .await
    ));
}
