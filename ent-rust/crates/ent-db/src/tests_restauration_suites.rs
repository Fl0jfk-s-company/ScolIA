//! Socle 40, lots R1 (écrans), R2 (self), R3, R6, R7, R8, R9 et R12 : droits, élève protégé, élève parti et comptes,
//! contre la base locale (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés. Chaque test a son établissement.

use super::*;
use crate::restauration_r6::bornes_mois;
use crate::tests_evaluations::labo;
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};
use domain_eleve::{FormuleCode, RepasActiviteKind};
use uuid::Uuid;

const DIR: &str = "direction";
const COMPTA: &str = "compta";
const SECR: &str = "administratif";
const CPE: &str = "cpe";
const PARENT: &str = "parent";

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

fn lundi_futur() -> NaiveDate {
    let mut j = aujourdhui() + Duration::days(35);
    while j.weekday() != Weekday::Mon {
        j += Duration::days(1);
    }
    j
}

fn midi(j: NaiveDate) -> DateTime<Utc> {
    Utc.from_utc_datetime(&j.and_hms_opt(10, 0, 0).unwrap())
}

/// Un service neuf ouvert **tous les jours** (aucune dépendance au jour réel), avec ses formules.
async fn service(ent: &PgEnt, etab: Uuid, kind: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_repas_activite (id, etablissement_id, code, libelle, kind, ouvert_lun, ouvert_mar, ouvert_mer,
                                         ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim)
         VALUES ($1, $2, $3, 'Service suites', $4, true, true, true, true, true, true, true)",
    )
    .bind(id)
    .bind(etab)
    .bind(format!("s-{id}"))
    .bind(kind)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.formule_poser_for_actor(
        etab,
        DIR,
        FormuleSaisie {
            activite_id: id,
            code: FormuleCode::Reservation,
            ouverte_dp: true,
            ouverte_internes: true,
            ouverte_externes: true,
            ouverte_commensaux: true,
            heure_limite_reservation: None,
            veille: true,
            heure_limite_annulation: None,
            annulation_forfait_permise: true,
        },
    )
    .await
    .unwrap();
    id
}

async fn grille(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    act: Uuid,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
) {
    sqlx::query(
        "INSERT INTO ent_eleve_grille_repas (id, etablissement_id, eleve_id, activite_id, lun, mar, mer, jeu, ven, sam,
                                             dim, date_debut, date_fin)
         VALUES (gen_random_uuid(), $1, $2, $3, true, true, true, true, true, true, true, $4, $5)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(act)
    .bind(debut)
    .bind(fin)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

async fn proteger(ent: &PgEnt, etab: Uuid, eleve: Uuid) {
    sqlx::query(
        "INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, du)
         VALUES (gen_random_uuid(), $1, $2, 'enc:v1:test', ent_aujourdhui_etab($1) - 1)",
    )
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

async fn dates_eleve(ent: &PgEnt, etab: Uuid, eleve: Uuid, sortie: Option<NaiveDate>) {
    sqlx::query("UPDATE ent_eleve SET date_entree = NULL, date_sortie = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(eleve)
        .bind(sortie)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(..)))
}

#[tokio::test]
async fn le_mois_compte_s_arrete_au_depart_se_valide_par_versions_et_cache_l_eleve_protege() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let (compta, secr) = (cast.compta.user_id, cast.administratif.user_id);
    let act = service(&ent, etab, "soir").await;
    let (du, _) = bornes_mois(bornes_mois(aujourdhui()).0 - Duration::days(1));
    dates_eleve(&ent, etab, lea, None).await;
    dates_eleve(&ent, etab, tom, None).await;
    grille(&ent, etab, lea, act, du, None).await;
    grille(&ent, etab, tom, act, du, None).await;
    let ligne = |m: &MoisRestauration, e: Uuid| {
        m.lignes
            .iter()
            .find(|l| l.eleve_id == e && l.activite_id == act)
            .cloned()
    };

    let m = ent
        .repas_mois_for_actor(etab, compta, COMPTA, du)
        .await
        .unwrap();
    assert!(m.terminee && m.version.is_none());
    let plein = ligne(&m, lea).unwrap().quantites.dus;
    assert!(plein > 10, "{plein}");

    // Parti le 10 sans que son inscription ait été close : plus rien n'est dû après le 10.
    dates_eleve(&ent, etab, lea, Some(du + Duration::days(9))).await;
    let m = ent
        .repas_mois_for_actor(etab, compta, COMPTA, du)
        .await
        .unwrap();
    let parti = ligne(&m, lea).unwrap().quantites.dus;
    assert!(parti <= 10 && parti < plein, "{parti} / {plein}");
    dates_eleve(&ent, etab, lea, None).await;

    // Remise : la famille demande, une seule fois par période ; la comptabilité seule décide.
    let (p, d1, d2) = (
        cast.parent_lea.user_id,
        du + Duration::days(2),
        du + Duration::days(4),
    );
    ent.repas_remise_demander_for_actor(etab, p, PARENT, lea, d1, d2, "stage")
        .await
        .unwrap();
    assert!(refuse(
        ent.repas_remise_demander_for_actor(etab, p, PARENT, lea, d2, d2, "stage")
            .await
    ));
    assert!(refuse(
        ent.repas_remise_demander_for_actor(etab, p, PARENT, lea, d1, d2, "grippe")
            .await
    ));
    assert!(interdit(
        ent.repas_remise_demander_for_actor(
            etab,
            cast.parent_tom.user_id,
            PARENT,
            lea,
            d1,
            d2,
            "stage"
        )
        .await
    ));
    let r = ent
        .repas_remises_for_actor(etab, compta, COMPTA, None)
        .await
        .unwrap();
    assert_eq!(r.len(), 1);
    assert!(interdit(
        ent.repas_remise_decider_for_actor(etab, secr, SECR, r[0].id, true)
            .await
    ));
    ent.repas_remise_decider_for_actor(etab, compta, COMPTA, r[0].id, true)
        .await
        .unwrap();
    assert!(introuvable(
        ent.repas_remise_decider_for_actor(etab, compta, COMPTA, r[0].id, false)
            .await
    ));
    let m = ent
        .repas_mois_for_actor(etab, compta, COMPTA, du)
        .await
        .unwrap();
    assert!(ligne(&m, lea).unwrap().quantites.remises >= 1);

    // Validation : comptabilité, mois terminé, versions successives ; la comparaison suit.
    assert!(interdit(
        ent.repas_mois_valider_for_actor(etab, secr, SECR, du).await
    ));
    assert!(refuse(
        ent.repas_mois_valider_for_actor(etab, compta, COMPTA, aujourdhui())
            .await
    ));
    assert_eq!(
        ent.repas_mois_valider_for_actor(etab, compta, COMPTA, du)
            .await
            .unwrap(),
        1
    );
    let csv = format!(
        "eleve_id;service_id;x;repas_officiel\n{lea};{act};\"Po;tter\";7\n{};{act};z;3\n",
        Uuid::new_v4()
    );
    assert_eq!(
        ent.repas_mois_officiel_for_actor(etab, compta, COMPTA, du, &csv)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.repas_mois_valider_for_actor(etab, compta, COMPTA, du)
            .await
            .unwrap(),
        2
    );
    let m = ent
        .repas_mois_for_actor(etab, compta, COMPTA, du)
        .await
        .unwrap();
    let l = ligne(&m, lea).unwrap();
    assert_eq!(
        (m.version, l.dus_valides, l.repas_officiel),
        (Some(2), Some(plein), Some(7))
    );

    // Qui ne voit pas : la famille, le professeur, la vie scolaire (elle ne fait que pointer).
    for (u, role) in [
        (p, PARENT),
        (cast.prof.user_id, "prof"),
        (cast.cpe.user_id, CPE),
    ] {
        assert!(
            interdit(ent.repas_mois_for_actor(etab, u, role, du).await),
            "{role}"
        );
        assert!(
            interdit(ent.repas_passages_export_for_actor(etab, u, role, du).await),
            "{role}"
        );
    }

    // Élève protégé : absent de la liste, sans nom dans l'export des passages (le compte reste complet).
    sqlx::query(
        "INSERT INTO ent_repas_passage (id, etablissement_id, eleve_id, activite_id, jour, badge_empreinte, source)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'h1:' || repeat('0', 64), 'manuel')",
    )
    .bind(etab)
    .bind(tom)
    .bind(act)
    .bind(du)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    proteger(&ent, etab, tom).await;
    let caches = ent
        .eleves_caches_au_tiers(etab, compta, COMPTA, &[tom])
        .await
        .unwrap();
    assert!(
        caches.contains(&tom),
        "la comptabilité ne voit pas une fiche protégée"
    );
    let m = ent
        .repas_mois_for_actor(etab, compta, COMPTA, du)
        .await
        .unwrap();
    assert!(ligne(&m, tom).is_none() && ligne(&m, lea).is_some());
    let export = ent
        .repas_passages_export_for_actor(etab, compta, COMPTA, du)
        .await
        .unwrap();
    assert!(
        export.contains("fiche protégée") && !export.contains("Malefoy"),
        "{export}"
    );
}

#[tokio::test]
async fn inscriptions_en_lot_fin_pour_impaye_et_reconduction() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, dir) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.direction.user_id,
    );
    let act = service(&ent, etab, "soir").await;
    let tous = [true; 7];
    let debut = aujourdhui();
    sqlx::query("UPDATE ent_eleve SET regime = 'demi_pensionnaire', date_sortie = NULL WHERE etablissement_id = $1 AND classe = '4B'")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Un camarade parti sans date de sortie : refusé à la pose, sans arrêter la classe.
    let parti: Uuid = sqlx::query_scalar(
        "UPDATE ent_eleve SET status = 'sorti' WHERE id = (SELECT id FROM ent_eleve WHERE etablissement_id = $1
           AND classe = '4B' AND id <> $2 ORDER BY nom, prenom LIMIT 1) RETURNING id",
    )
    .bind(etab)
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();

    assert!(interdit(
        ent.repas_inscrire_classe_for_actor(
            etab,
            cast.cpe.user_id,
            CPE,
            "4B",
            act,
            tous,
            debut,
            true
        )
        .await
    ));
    let a = ent
        .repas_inscrire_classe_for_actor(etab, dir, DIR, "4B", act, tous, debut, true)
        .await
        .unwrap();
    assert!(a.apercu && a.inscrits >= 2);
    let nb = |e: Uuid| {
        let ent = &ent;
        async move {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_eleve_grille_repas WHERE activite_id = $1 AND eleve_id = $2")
                .bind(act)
                .bind(e)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap()
        }
    };
    assert_eq!(nb(lea).await, 0, "un aperçu n'écrit rien");
    let r = ent
        .repas_inscrire_classe_for_actor(etab, dir, DIR, "4B", act, tous, debut, false)
        .await
        .unwrap();
    assert_eq!((nb(lea).await, nb(parti).await), (1, 0));
    assert!(
        r.eleves
            .iter()
            .any(|e| e.eleve_id == parti && e.ecarte.is_some()),
        "{r:?}"
    );
    let encore = ent
        .repas_inscrire_classe_for_actor(etab, dir, DIR, "4B", act, tous, debut, false)
        .await
        .unwrap();
    assert_eq!(encore.inscrits, 0);
    let l = ent
        .repas_inscriptions_for_actor(etab, dir, DIR, debut, Some("4B"))
        .await
        .unwrap();
    assert!(l
        .iter()
        .any(|i| i.eleve_id == lea && i.activite_id == act && !i.parti));

    // Fin pour impayé : direction seulement, règles, puis clôture datée.
    let fin = debut + Duration::days(10);
    let fermer = |role: &'static str, f: NaiveDate, aide: bool| {
        let ent = &ent;
        async move {
            ent.repas_fin_inscription_for_actor(etab, dir, role, lea, f, debut, aide)
                .await
        }
    };
    assert!(interdit(fermer(COMPTA, fin, true).await));
    assert!(refuse(fermer(DIR, fin, false).await));
    assert!(refuse(fermer(DIR, debut + Duration::days(3), true).await));
    fermer(DIR, fin, true).await.unwrap();
    assert!(refuse(fermer(DIR, fin, true).await), "rien d'autre à clore");
    let finie: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT date_fin FROM ent_eleve_grille_repas WHERE activite_id = $1 AND eleve_id = $2",
    )
    .bind(act)
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(finie, Some(fin));

    // La reconduction ne rouvre pas d'office ce que la direction a clos.
    let reprise = fin + Duration::days(60);
    let r = ent
        .repas_reconduire_for_actor(etab, dir, DIR, debut, fin, reprise, false)
        .await
        .unwrap();
    let x = r.eleves.iter().find(|e| e.eleve_id == lea).unwrap();
    assert!(
        x.ecarte.as_deref().is_some_and(|m| m.contains("direction")),
        "{x:?}"
    );
    assert_eq!(nb(lea).await, 1);

    // Une inscription qui commence plus tard échapperait à la clôture : on le dit.
    grille(&ent, etab, lea, act, reprise, None).await;
    assert!(refuse(fermer(DIR, fin + Duration::days(5), true).await));
}

#[tokio::test]
async fn le_self_enregistre_note_le_repassage_et_tait_la_fiche_protegee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom, cpe) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.eleve_tom_id,
        cast.cpe.user_id,
    );
    // Le self prend le service actif du créneau : un seul « soir » dans cet établissement.
    sqlx::query(
        "UPDATE ent_repas_activite SET actif = false WHERE etablissement_id = $1 AND kind = 'soir'",
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let act = service(&ent, etab, "soir").await;
    dates_eleve(&ent, etab, lea, None).await;
    dates_eleve(&ent, etab, tom, None).await;
    grille(&ent, etab, lea, act, aujourdhui() - Duration::days(3), None).await;
    let passer = |role: &'static str, e: Uuid| {
        let ent = &ent;
        async move {
            ent.self_passage_for_actor(
                etab,
                role,
                cpe,
                None,
                Some(e),
                RepasActiviteKind::Soir,
                Utc::now(),
            )
            .await
        }
    };
    assert!(interdit(passer(PARENT, lea).await));
    let c = passer(CPE, lea).await.unwrap();
    assert!(c.enregistre);
    let c2 = passer(CPE, lea).await.unwrap();
    assert!(!c2.enregistre && !c2.verte && c2.premier_passage.is_some());

    // Sans inscription : on sert par défaut, carte orange ; le réglage de l'établissement peut dire non.
    let mut regle = ent.repas_reglage_for_actor(etab, CPE).await.unwrap();
    assert!(regle.servir_hors_droit);
    regle.servir_hors_droit = false;
    assert!(interdit(
        ent.repas_reglage_poser_for_actor(etab, CPE, cpe, regle)
            .await
    ));
    ent.repas_reglage_poser_for_actor(etab, DIR, cast.direction.user_id, regle)
        .await
        .unwrap();
    let c = passer(CPE, tom).await.unwrap();
    assert!(!c.verte && !c.enregistre && c.premier_passage.is_none());

    let e = ent
        .repas_ecarts_jour_for_actor(etab, DIR, cast.direction.user_id, aujourdhui())
        .await
        .unwrap();
    assert!(e
        .iter()
        .any(|x| x.nature == "re_passage" && x.eleve_id == lea));
    assert!(interdit(
        ent.repas_ecarts_jour_for_actor(etab, CPE, cpe, aujourdhui())
            .await
    ));

    // Protégé : introuvable par le nom pour la vie scolaire, et absent des écarts de la comptabilité.
    proteger(&ent, etab, lea).await;
    assert!(introuvable(passer(CPE, lea).await));
    let e = ent
        .repas_ecarts_jour_for_actor(etab, COMPTA, cast.compta.user_id, aujourdhui())
        .await
        .unwrap();
    assert!(e.iter().all(|x| x.eleve_id != lea));
}

#[tokio::test]
async fn la_prevision_ne_compte_personne_deux_fois_et_la_commande_est_sans_nom() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, tom, dir) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.eleve_tom_id,
        cast.direction.user_id,
    );
    let act = service(&ent, etab, "soir").await;
    dates_eleve(&ent, etab, lea, None).await;
    dates_eleve(&ent, etab, tom, None).await;
    let lundi = lundi_futur();
    let avant = midi(lundi - Duration::days(7));
    let jours = [lundi, lundi + Duration::days(1)];
    for e in [lea, tom] {
        let r = ent
            .repas_reserver_for_actor(etab, dir, DIR, e, act, &jours, avant)
            .await
            .unwrap();
        assert!(r.iter().all(|x| x.reservee), "{r:?}");
    }
    let volumes = || {
        let ent = &ent;
        async move {
            ent.volumes_repas_periode(domain_eleve::ExporterVolumesRepas {
                etablissement_id: etab,
                debut: lundi,
                fin: lundi + Duration::days(1),
                kind: None,
            })
            .await
            .unwrap()
            .into_iter()
            .filter(|v| v.activite_id == act)
            .map(|v| v.nb_prevus)
            .collect::<Vec<_>>()
        }
    };
    assert_eq!(volumes().await, vec![2, 2]);
    // Harry est ensuite inscrit au forfait : une seule assiette. Draco part après le lundi : plus de repas mardi.
    grille(&ent, etab, lea, act, lundi, None).await;
    dates_eleve(&ent, etab, tom, Some(lundi)).await;
    assert_eq!(volumes().await, vec![2, 1]);
    let e = ent
        .repas_effectif_for_actor(etab, CPE, act, lundi, avant)
        .await
        .unwrap();
    assert_eq!((e.total, e.forfait, e.reserves), (2, 1, 1));
    assert_eq!(
        ent.repas_effectif_for_actor(etab, CPE, act, jours[1], avant)
            .await
            .unwrap()
            .total,
        1
    );
    // On ne réserve pas pour un élève parti.
    let r = ent
        .repas_reserver_for_actor(
            etab,
            dir,
            DIR,
            tom,
            act,
            &[lundi + Duration::days(2)],
            avant,
        )
        .await
        .unwrap();
    assert!(!r[0].reservee);

    // Instantané de la veille : figé une fois.
    let veille = midi(lundi - Duration::days(1));
    assert!(interdit(
        ent.repas_prevision_figer_for_actor(etab, CPE, dir, act, lundi, veille)
            .await
    ));
    assert!(ent
        .repas_prevision_figer_for_actor(etab, DIR, dir, act, lundi, veille)
        .await
        .unwrap());
    assert!(!ent
        .repas_prevision_figer_for_actor(etab, DIR, dir, act, lundi, veille)
        .await
        .unwrap());
    assert!(refuse(
        ent.repas_prevision_figer_for_actor(
            etab,
            DIR,
            dir,
            act,
            lundi,
            midi(lundi + Duration::days(1))
        )
        .await
    ));
    ent.repas_servi_poser_for_actor(etab, CPE, cast.cpe.user_id, act, lundi, 5)
        .await
        .unwrap();
    let h = ent
        .repas_prevu_servi_for_actor(etab, CPE, lundi, lundi)
        .await
        .unwrap();
    assert_eq!((h[0].prevu, h[0].servis), (Some(2), 5));

    // Protégé : toujours compté, jamais nommé.
    proteger(&ent, etab, tom).await;
    let s = ent
        .repas_liste_secours_for_actor(etab, CPE, cast.cpe.user_id, act, lundi)
        .await
        .unwrap();
    assert!(s.iter().any(|x| x.eleve_id == lea) && s.iter().all(|x| x.eleve_id != tom));
    let c = ent
        .repas_commande_creer_for_actor(etab, DIR, dir, act, lundi, avant)
        .await
        .unwrap();
    assert_eq!(c.total, 2);
    assert!(
        !c.texte.contains("Potter") && !c.texte.contains("Malefoy"),
        "{}",
        c.texte
    );
    assert!(interdit(
        ent.repas_commandes_for_actor(etab, CPE, lundi).await
    ));
    ent.repas_commande_transmise_for_actor(etab, DIR, dir, c.id)
        .await
        .unwrap();
    assert!(introuvable(
        ent.repas_commande_transmise_for_actor(etab, DIR, dir, c.id)
            .await
    ));
}

#[tokio::test]
async fn commensaux_mon_repas_et_preferences() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, dir, prof) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let act = service(&ent, etab, "soir").await;
    let lundi = lundi_futur();
    let avant = midi(lundi - Duration::days(7));
    assert!(interdit(
        ent.repas_mon_repas_reserver_for_actor(
            etab,
            cast.parent_lea.user_id,
            PARENT,
            act,
            lundi,
            avant
        )
        .await
    ));
    assert!(refuse(
        ent.repas_mon_repas_reserver_for_actor(etab, prof, "prof", act, lundi, midi(lundi))
            .await
    ));
    ent.repas_mon_repas_reserver_for_actor(etab, prof, "prof", act, lundi, avant)
        .await
        .unwrap();
    let moi = ent
        .repas_mon_repas_for_actor(etab, prof, "prof", lundi, lundi, avant)
        .await
        .unwrap();
    let id = moi
        .iter()
        .find(|r| r.activite_id == act)
        .and_then(|r| r.reservation_id)
        .unwrap();
    // Le repas d'un collègue ne s'annule pas.
    assert!(introuvable(
        ent.repas_mon_repas_annuler_for_actor(etab, cast.cpe.user_id, CPE, id, avant)
            .await
    ));
    // Un repas à venir ne se marque pas servi.
    assert!(refuse(
        ent.repas_commensal_etat_for_actor(etab, CPE, id, true)
            .await
    ));
    assert!(interdit(
        ent.repas_commensaux_export_for_actor(etab, prof, "prof", lundi, lundi)
            .await
    ));
    let csv = ent
        .repas_commensaux_export_for_actor(etab, cast.compta.user_id, COMPTA, lundi, lundi)
        .await
        .unwrap();
    assert_eq!(csv.lines().count(), 2, "{csv}");
    ent.repas_mon_repas_annuler_for_actor(etab, prof, "prof", id, avant)
        .await
        .unwrap();
    // Fiche suspendue par la restauration : plus de réservation.
    let fiche = ent.repas_commensaux_for_actor(etab, DIR).await.unwrap()[0].id;
    ent.repas_commensal_actif_for_actor(etab, DIR, fiche, false)
        .await
        .unwrap();
    assert!(refuse(
        ent.repas_mon_repas_reserver_for_actor(etab, prof, "prof", act, lundi, avant)
            .await
    ));

    // Préférences : la famille les déclare, jamais le personnel ; une fiche protégée n'est pas nommée.
    let p = cast.parent_lea.user_id;
    let codes = ["sans_porc".to_string(), "vegetarien".to_string()];
    assert!(interdit(
        ent.repas_preferences_poser_for_actor(etab, dir, DIR, lea, &codes)
            .await
    ));
    assert!(interdit(
        ent.repas_preferences_poser_for_actor(etab, cast.parent_tom.user_id, PARENT, lea, &codes)
            .await
    ));
    assert!(refuse(
        ent.repas_preferences_poser_for_actor(etab, p, PARENT, lea, &["halal".to_string()])
            .await
    ));
    ent.repas_preferences_poser_for_actor(etab, p, PARENT, lea, &codes)
        .await
        .unwrap();
    ent.repas_preferences_poser_for_actor(etab, p, PARENT, lea, &codes[..1])
        .await
        .unwrap();
    ent.repas_preferences_poser_for_actor(etab, p, PARENT, lea, &codes)
        .await
        .unwrap();
    assert_eq!(
        ent.repas_preferences_eleve_for_actor(etab, p, PARENT, lea)
            .await
            .unwrap()
            .codes,
        codes
    );
    dates_eleve(&ent, etab, lea, None).await;
    let v = ent
        .repas_preferences_vue_for_actor(etab, dir, DIR)
        .await
        .unwrap();
    assert!(v
        .eleves
        .iter()
        .any(|e| e.eleve_id == lea && e.codes.len() == 2));
    assert!(interdit(
        ent.repas_preferences_vue_for_actor(etab, cast.cpe.user_id, CPE)
            .await
    ));
    proteger(&ent, etab, lea).await;
    let v = ent
        .repas_preferences_vue_for_actor(etab, cast.compta.user_id, COMPTA)
        .await
        .unwrap();
    assert!(v.eleves.iter().all(|e| e.eleve_id != lea));
    assert!(v.totaux.iter().any(|(c, n)| c == "sans_porc" && *n == 1));
}

#[tokio::test]
async fn paniers_commandes_gaspillage_et_hygiene() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, dir, cpe) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let act = service(&ent, etab, "soir").await;
    let j = aujourdhui();

    // R8 : panier remis une seule fois, commande de groupe.
    ent.repas_panier_remettre_for_actor(etab, cpe, CPE, lea, act)
        .await
        .unwrap();
    ent.repas_panier_remettre_for_actor(etab, cpe, CPE, lea, act)
        .await
        .unwrap();
    assert!(introuvable(
        ent.repas_panier_remettre_for_actor(etab, cpe, CPE, lea, Uuid::new_v4())
            .await
    ));
    assert!(interdit(
        ent.repas_paniers_du_jour_for_actor(etab, cast.prof.user_id, "prof")
            .await
    ));
    ent.repas_paniers_du_jour_for_actor(etab, cpe, CPE)
        .await
        .unwrap();
    let saisie = || CommandeGroupeSaisie {
        jour: j + Duration::days(9),
        nature: "panier".into(),
        motif: "examen".into(),
        libelle: "Brevet blanc".into(),
        nombre: 40,
        nb_vegetarien: 3,
        nb_sans_porc: 2,
        centre_cout: None,
    };
    assert!(interdit(
        ent.repas_commande_groupe_creer_for_actor(etab, cpe, CPE, saisie())
            .await
    ));
    let c = ent
        .repas_commande_groupe_creer_for_actor(etab, dir, DIR, saisie())
        .await
        .unwrap();
    ent.repas_commande_groupe_statut_for_actor(etab, dir, DIR, c, true)
        .await
        .unwrap();
    assert!(refuse(
        ent.repas_commande_groupe_statut_for_actor(etab, dir, DIR, c, true)
            .await
    ));
    ent.repas_commande_groupe_statut_for_actor(etab, dir, DIR, c, false)
        .await
        .unwrap();
    let l = ent
        .repas_commandes_groupe_for_actor(etab, DIR, j, j + Duration::days(30))
        .await
        .unwrap();
    assert_eq!(l[0].statut, "annulee");
    ent.repas_commandes_sorties_for_actor(etab, DIR, j, j + Duration::days(30))
        .await
        .unwrap();
    assert!(introuvable(
        ent.repas_commande_sortie_confirmer_for_actor(etab, dir, DIR, Uuid::new_v4(), 1)
            .await
    ));

    // R9 : la pesée annulée ne compte plus ; les indicateurs suivent le comptage de fin de service.
    // Le jeu de labo pointe déjà des repas les jours de semaine : on compare à ce qui existait avant le service.
    let avant = ent
        .repas_indicateurs_for_actor(etab, DIR, j, j, Utc::now())
        .await
        .unwrap()
        .repas_servis;
    let p = ent
        .repas_pesee_for_actor(etab, CPE, cpe, act, j, "assiettes", 900)
        .await
        .unwrap();
    ent.repas_pesee_for_actor(etab, CPE, cpe, act, j, "pain", 100)
        .await
        .unwrap();
    assert!(introuvable(
        ent.repas_pesee_for_actor(etab, CPE, cpe, Uuid::new_v4(), j, "pain", 100)
            .await
    ));
    ent.repas_servi_poser_for_actor(etab, CPE, cpe, act, j, 10)
        .await
        .unwrap();
    let i = ent
        .repas_indicateurs_for_actor(etab, DIR, j, j, Utc::now())
        .await
        .unwrap();
    assert_eq!(
        (i.repas_servis - avant, i.grammes_total, i.grammes_par_repas),
        (10, 1000, Some(100))
    );
    ent.repas_pesee_annuler_for_actor(etab, CPE, cpe, p)
        .await
        .unwrap();
    let i = ent
        .repas_indicateurs_for_actor(etab, DIR, j, j, Utc::now())
        .await
        .unwrap();
    assert_eq!(i.grammes_total, 100);
    assert!(interdit(
        ent.repas_indicateurs_for_actor(etab, CPE, j, j, Utc::now())
            .await
    ));
    ent.repas_don_for_actor(etab, DIR, dir, j, "Banque alimentaire", 2500)
        .await
        .unwrap();
    assert_eq!(
        ent.repas_dons_for_actor(etab, DIR, j, j)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(refuse(
        ent.repas_egalim_poser_for_actor(etab, DIR, dir, 2026, 300, 400, "achats")
            .await
    ));
    ent.repas_egalim_poser_for_actor(etab, DIR, dir, 2026, 500, 210, "achats")
        .await
        .unwrap();
    assert!(ent.repas_egalim_for_actor(etab, CPE).await.unwrap()[0]
        .information
        .contains("21,0 %"));

    // R12 : le témoin se garde cinq jours pleins ; hors seuil, une action est exigée.
    ent.repas_temoin_for_actor(etab, CPE, cpe, act, j, "Gratin")
        .await
        .unwrap();
    let t = ent.repas_temoins_for_actor(etab, CPE, j).await.unwrap()[0].clone();
    assert_eq!(t.conserve_jusqu_au, j + Duration::days(5));
    assert!(refuse(
        ent.repas_temoin_eliminer_for_actor(etab, CPE, cpe, t.id, j + Duration::days(5))
            .await
    ));
    ent.repas_temoin_eliminer_for_actor(etab, CPE, cpe, t.id, j + Duration::days(6))
        .await
        .unwrap();
    assert!(refuse(
        ent.repas_temperature_for_actor(etab, CPE, cpe, j, "froid", "Frigo 1", 80, None)
            .await
    ));
    assert!(!ent
        .repas_temperature_for_actor(
            etab,
            CPE,
            cpe,
            j,
            "froid",
            "Frigo 1",
            80,
            Some("Produits jetés")
        )
        .await
        .unwrap());
    assert!(ent
        .repas_temperature_for_actor(etab, CPE, cpe, j, "chaud", "Bain-marie", 650, None)
        .await
        .unwrap());
    assert_eq!(
        ent.repas_temperatures_for_actor(etab, CPE, j, j)
            .await
            .unwrap()
            .len(),
        2
    );
    let compta = cast.compta.user_id;
    ent.repas_rapprocher_for_actor(etab, COMPTA, compta, j, 12)
        .await
        .unwrap();
    let r = ent
        .repas_rapprochement_for_actor(etab, COMPTA, compta, j)
        .await
        .unwrap();
    // L'établissement est partagé avec les autres essais, qui comptent aussi des repas ce mois-ci.
    assert!(r.repas_comptes >= 10);
    assert_eq!(
        (r.repas_factures, r.ecart),
        (Some(12), Some(12 - r.repas_comptes))
    );
    assert!(interdit(
        ent.repas_rapprochement_for_actor(etab, CPE, cpe, j).await
    ));
    assert!(interdit(
        ent.repas_droits_constates_for_actor(etab, SECR, cast.administratif.user_id, j, j)
            .await
    ));
    ent.repas_droits_constates_for_actor(etab, COMPTA, compta, j, j)
        .await
        .unwrap();
}

#[tokio::test]
async fn registre_des_internes_reserve_fige_et_sans_adresse_protegee() {
    use super::tests_internat_i2::{banc, est_interdit, refus_de, utc, CPE, DIR};
    let Some(b) = banc().await else { return };
    let maintenant = utc(2026, 4, 2, 9, 0);
    let le = NaiveDate::from_ymd_opt(2026, 4, 1).unwrap();
    let dir = b.cast.direction.user_id;
    let produire = |qui: Uuid, role: &'static str, jour: NaiveDate| {
        let b = &b;
        async move {
            b.ent
                .produire_registre_internes_a(b.etab, qui, role, jour, maintenant)
                .await
        }
    };
    assert!(
        produire(b.cpe, CPE, le).await.is_err(),
        "le registre est réservé à la direction"
    );
    assert!(est_interdit(
        &produire(b.cast.prof.user_id, "prof", le).await
    ));
    assert!(refus_de(
        &produire(dir, DIR, le + Duration::days(5)).await,
        "date passée"
    ));
    let r = produire(dir, DIR, le).await.unwrap();
    let ligne = r.lignes.iter().find(|l| l.eleve_id == b.a[0]).unwrap();
    assert_ne!(ligne.adresse, "Adresse protégée");
    assert_eq!(r.registre.nb_lignes as usize, r.lignes.len());

    // Protégé après la production : ce qui a été figé ne ressort plus.
    proteger(&b.ent, b.etab, b.a[0]).await;
    let lu = b
        .ent
        .lire_registre_internes_a(b.etab, dir, DIR, r.registre.id, maintenant)
        .await
        .unwrap();
    let ligne = lu.lignes.iter().find(|l| l.eleve_id == b.a[0]).unwrap();
    assert_eq!(
        (ligne.adresse.as_str(), ligne.responsables.as_str()),
        ("Adresse protégée", "Voir la direction")
    );
    assert!(b
        .ent
        .lire_registre_internes_a(b.etab, b.cpe, CPE, r.registre.id, maintenant)
        .await
        .is_err());
    assert_eq!(
        b.ent
            .lister_registres_internes_a(b.etab, dir, DIR)
            .await
            .unwrap()
            .len(),
        1
    );
    for sql in [
        "UPDATE ent_internat_registre_ligne SET adresse = 'x' WHERE etablissement_id = $1",
        "DELETE FROM ent_internat_registre WHERE etablissement_id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(b.etab)
                .execute(b.ent.pool_verif())
                .await
                .is_err(),
            "{sql}"
        );
    }

    let i = b
        .ent
        .indicateurs_internat_a(b.etab, b.cpe, CPE, le - Duration::days(30), le)
        .await
        .unwrap();
    assert!(
        i.internes >= 6 && i.lits_occupes >= 1 && i.lits >= i.lits_occupes,
        "{i:?}"
    );
    assert!(est_interdit(
        &b.ent
            .indicateurs_internat_a(b.etab, b.cast.prof.user_id, "prof", le, le)
            .await
    ));
    assert!(refus_de(
        &b.ent
            .indicateurs_internat_a(b.etab, b.cpe, CPE, le, le - Duration::days(1))
            .await,
        "période"
    ));
}
