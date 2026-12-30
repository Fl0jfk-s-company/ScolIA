//! Socle 13, lot D2 : punitions scolaires et retenues, éprouvées contre PostgreSQL (labo).
//!
//! « Qui voit quoi » d'abord : une punition par élève avec son motif personnel ; la famille lit le motif rédigé pour
//! elle, jamais le motif interne ni le donneur ; une punition annulée n'existe pas pour la famille ; un professeur ne
//! lit des punitions des autres que « retenue prévue ». Puis les garanties : interdits R-DS2 du catalogue, exclusion
//! de cours seulement depuis l'appel et jamais comptée absente (R-DS19), préavis et capacité des retenues, report
//! d'une séance annulée, pointage sans escalade automatique (R-DS15), confiscation tracée, contestation par la
//! famille, gardes de la base et RLS stricte. Chaque test travaille dans un **établissement supplémentaire**.

use super::*;
use crate::discipline_d2::{DonnerPunitions, ExclureDuCours, NouvelleSeance, Pointage};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Utc, Weekday};
use ent_discipline::{
    Accompagnement, IssueContestation, NaturePunition, ObjetConfisque, Origine, PresenceRetenue,
    RemisePrevue,
};
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some(ent)
}

fn t(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn refuse<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(_, _)))
}

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

async fn compter(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

fn eleve_nomme<'a>(cast: &'a LaboCast, prenom: &str) -> &'a LaboEleve {
    cast.eleves
        .iter()
        .find(|e| e.prenom == prenom)
        .unwrap_or_else(|| panic!("élève {prenom}"))
}

/// Premier jour d'au moins `jours` après aujourd'hui qui n'est ni samedi ni dimanche.
async fn jour_ouvre_dans(ent: &PgEnt, cast: &LaboCast, jours: i64) -> NaiveDate {
    let mut j = ent
        .aujourdhui_etablissement(cast.etablissement_id)
        .await
        .unwrap()
        + Duration::days(jours);
    while matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
        j += Duration::days(1);
    }
    j
}

async fn type_de(ent: &PgEnt, cast: &LaboCast, nature: NaturePunition) -> Uuid {
    ent.discipline_types_punition_for_actor(cast.etablissement_id, cast.cpe.user_id, "cpe")
        .await
        .unwrap()
        .into_iter()
        .find(|t| t.nature == nature.code())
        .unwrap_or_else(|| panic!("type {}", nature.code()))
        .id
}

fn donner(
    cast: &LaboCast,
    type_id: Uuid,
    eleves: Vec<(Uuid, &str)>,
    travail: Option<&str>,
    seance_id: Option<Uuid>,
) -> DonnerPunitions {
    DonnerPunitions {
        etablissement_id: cast.etablissement_id,
        type_id,
        eleves: eleves
            .into_iter()
            .map(|(e, m)| (e, m.to_string()))
            .collect(),
        motif_interne: Some("Bavardages répétés malgré trois rappels à l'ordre.".into()),
        travail: travail.map(Into::into),
        echeance: None,
        duree_minutes: None,
        incident_id: None,
        seance_id,
        origine: Origine::Ecran,
    }
}

async fn seance(
    ent: &PgEnt,
    cast: &LaboCast,
    jour: NaiveDate,
    capacite: i16,
    surveillant: Option<Uuid>,
) -> Uuid {
    ent.discipline_creer_seance_retenue_for_actor(
        cast.etablissement_id,
        cast.cpe.user_id,
        "cpe",
        NouvelleSeance {
            jour,
            heure_debut: t(17, 30),
            heure_fin: t(18, 30),
            salle_id: None,
            lieu_texte: Some("Salle d'étude".into()),
            surveillant_user_id: surveillant,
            capacite,
        },
    )
    .await
    .expect("séance")
    .id
}

/// Fait commencer la séance maintenant (le temps passe) : la base laisse bouger les horaires d'une séance prévue.
async fn commencer(ent: &PgEnt, seance: Uuid) {
    sqlx::query(
        "UPDATE ent_dis_retenue_seance SET debut = now() - interval '5 minutes', fin = now() + interval '55 minutes'
          WHERE id = $1",
    )
    .bind(seance)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

async fn etat(ent: &PgEnt, punition: Uuid) -> String {
    sqlx::query_scalar("SELECT etat FROM ent_dis_punition WHERE id = $1")
        .bind(punition)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

// ─── T1. Catalogue : préréglage, interdits R-DS2, droits ─────────────────────────────────────────────────────

#[tokio::test]
async fn d2_catalogue_preregle_et_interdits() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let types = ent
        .discipline_types_punition_for_actor(etab, cast.prof.user_id, "prof")
        .await
        .expect("le professeur lit le catalogue");
    assert_eq!(types.len(), 6, "six types préréglés : {types:?}");
    assert!(types
        .iter()
        .any(|t| t.nature == "retenue" && t.duree_defaut_minutes == Some(60)));
    // Deuxième lecture : pas de double amorçage.
    assert_eq!(
        ent.discipline_types_punition_for_actor(etab, cast.cpe.user_id, "cpe")
            .await
            .unwrap()
            .len(),
        6
    );
    let dir = (cast.direction.user_id, "direction");
    // Interdits R-DS2 : zéro, lignes, punition collective, amende.
    for libelle in [
        "Zéro de conduite",
        "100 lignes",
        "Punition collective",
        "Amende",
    ] {
        assert!(
            refuse(
                ent.discipline_enregistrer_type_punition_for_actor(
                    etab,
                    dir.0,
                    dir.1,
                    None,
                    NaturePunition::Autre,
                    libelle,
                    None,
                    true,
                    70
                )
                .await
            ),
            "{libelle} doit être refusé"
        );
    }
    // La base refuse aussi, même sans passer par le service.
    assert!(sqlx::query(
        "INSERT INTO ent_dis_punition_type (id, etablissement_id, nature, libelle) VALUES ($1, $2, 'autre', 'Copier des lignes')"
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // Une durée de retenue hors bornes ; une durée pour un devoir.
    assert!(refuse(
        ent.discipline_enregistrer_type_punition_for_actor(
            etab,
            dir.0,
            dir.1,
            None,
            NaturePunition::Retenue,
            "Retenue longue",
            Some(600),
            true,
            70
        )
        .await
    ));
    assert!(refuse(
        ent.discipline_enregistrer_type_punition_for_actor(
            etab,
            dir.0,
            dir.1,
            None,
            NaturePunition::DevoirSupplementaire,
            "Exposé",
            Some(30),
            true,
            70
        )
        .await
    ));
    let t = ent
        .discipline_enregistrer_type_punition_for_actor(
            etab,
            dir.0,
            dir.1,
            None,
            NaturePunition::Retenue,
            "Retenue du mercredi",
            Some(120),
            true,
            70,
        )
        .await
        .expect("type admis");
    // Libellé en double : conflit ; la nature d'un type existant ne change pas.
    assert!(conflit(
        ent.discipline_enregistrer_type_punition_for_actor(
            etab,
            dir.0,
            dir.1,
            None,
            NaturePunition::Retenue,
            "Retenue du mercredi",
            Some(60),
            true,
            80
        )
        .await
    ));
    assert!(refuse(
        ent.discipline_enregistrer_type_punition_for_actor(
            etab,
            dir.0,
            dir.1,
            Some(t.id),
            NaturePunition::DevoirSupplementaire,
            "Retenue du mercredi",
            None,
            true,
            70
        )
        .await
    ));
    // Le professeur et le parent ne paramètrent pas.
    assert!(ent
        .discipline_enregistrer_type_punition_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            None,
            NaturePunition::Autre,
            "Rangement",
            None,
            true,
            90
        )
        .await
        .is_err());
    assert!(interdit(
        ent.discipline_types_punition_for_actor(etab, cast.parent_lea.user_id, "parent")
            .await
    ));
}

// ─── T2. Une punition par élève : qui voit quoi ──────────────────────────────────────────────────────────────

#[tokio::test]
async fn d2_punition_par_eleve_qui_voit_quoi() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let hermione = eleve_nomme(&cast, "Hermione");
    let prof = (cast.prof.user_id, "prof");
    let devoir = type_de(&ent, &cast, NaturePunition::DevoirSupplementaire).await;

    // Le travail est obligatoire pour un devoir supplémentaire.
    assert!(refuse(
        ent.discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(&cast, devoir, vec![(lea, "Leçon non apprise.")], None, None)
        )
        .await
    ));
    // Le motif de la famille ne nomme pas un autre élève de la saisie.
    let nommant = format!("A bavardé avec {} pendant tout le cours.", hermione.prenom);
    assert!(refuse(
        ent.discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                devoir,
                vec![
                    (lea, nommant.as_str()),
                    (hermione.id, "Bavardages en cours.")
                ],
                Some("Exercices 4 et 5 page 112."),
                None
            )
        )
        .await
    ));
    let v = ent
        .discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                devoir,
                vec![
                    (lea, "Bavardages répétés en cours."),
                    (hermione.id, "Leçon non apprise."),
                ],
                Some("Exercices 4 et 5 page 112."),
                None,
            ),
        )
        .await
        .expect("deux punitions");
    assert_eq!(v.len(), 2, "une punition par élève (R-DS1)");
    assert!(v
        .iter()
        .all(|p| p.numero.starts_with("PUN-") && !p.fait_constate && p.etat == "donnee"));
    assert_ne!(v[0].numero, v[1].numero);
    let p_lea = v.iter().find(|p| p.eleve_id == lea).unwrap().id;
    let p_her = v.iter().find(|p| p.eleve_id == hermione.id).unwrap().id;
    for p in [p_lea, p_her] {
        assert_eq!(
            compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.punition_donnee'", p).await,
            1
        );
    }
    // Une exclusion de cours ne se donne pas hors de l'appel.
    let excl = type_de(&ent, &cast, NaturePunition::ExclusionCours).await;
    assert!(refuse(
        ent.discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                excl,
                vec![(lea, "Insolence.")],
                Some("Fiche d'exercices."),
                None
            )
        )
        .await
    ));

    // Famille de Léa : le motif rédigé pour elle, jamais le motif interne ni l'autre élève.
    let fam = ent
        .discipline_punitions_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .expect("vue famille");
    assert_eq!(fam.len(), 1);
    assert_eq!(fam[0].motif, "Bavardages répétés en cours.");
    let json = serde_json::to_string(&fam).unwrap();
    assert!(
        !json.contains("trois rappels"),
        "pas de motif interne : {json}"
    );
    assert!(
        !json.contains(&hermione.prenom),
        "pas d'autre élève : {json}"
    );
    assert!(fam[0].contestable && !fam[0].contestation_en_cours);
    // Un autre parent ne lit pas ; le parent privé de vie scolaire non plus ; l'élève n'est pas un parent.
    assert!(ent
        .discipline_punitions_famille_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
        .await
        .is_err());
    assert!(interdit(
        ent.discipline_punitions_famille_for_actor(etab, cast.parent_lea.user_id, "eleve", lea)
            .await
    ));
    // Le parent ne donne pas de punition.
    assert!(interdit(
        ent.discipline_donner_punitions_for_actor(
            cast.parent_lea.user_id,
            "parent",
            donner(&cast, devoir, vec![(lea, "x")], Some("y"), None)
        )
        .await
    ));

    // Vie scolaire : tout, motif interne compris ; un autre professeur ne lit pas les motifs.
    let vs = ent
        .discipline_punitions_eleve_for_actor(etab, cast.cpe.user_id, "cpe", lea)
        .await
        .unwrap();
    assert!(vs
        .iter()
        .any(|p| p.id == p_lea && p.motif_interne.is_some()));
    let mes = ent
        .discipline_mes_punitions_for_actor(etab, prof.0, prof.1)
        .await
        .unwrap();
    assert!(mes.iter().any(|p| p.id == p_lea) && mes.iter().any(|p| p.id == p_her));

    let punitions_chrono = |v: Vec<String>| v.into_iter().filter(|t| t == "Punition").count();
    let avant = punitions_chrono(
        ent.chronologie_eleve_for_actor(etab, cast.parent_lea.user_id, "parent", lea, 500)
            .await
            .map(|v| v.into_iter().map(|e| e.titre).collect())
            .unwrap_or_default(),
    );
    assert!(
        avant >= 1,
        "la punition entre dans la chronologie de la famille"
    );
    // Le donneur annule son erreur dans les 24 h : la famille ne la voit plus, l'événement d'annulation part.
    ent.discipline_annuler_ou_lever_punition_for_actor(
        etab,
        prof.0,
        prof.1,
        p_lea,
        false,
        "Erreur d'élève",
    )
    .await
    .expect("annulation par le donneur");
    assert!(ent
        .discipline_punitions_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap()
        .is_empty());
    let apres = punitions_chrono(
        ent.chronologie_eleve_for_actor(etab, cast.parent_lea.user_id, "parent", lea, 500)
            .await
            .map(|v| v.into_iter().map(|e| e.titre).collect())
            .unwrap_or_default(),
    );
    assert_eq!(
        apres,
        avant - 1,
        "une punition annulée sort de la chronologie de la famille"
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.punition_annulee'", p_lea).await,
        1
    );
    // Terminée : plus de geste ; un autre professeur ne lève pas.
    assert!(refuse(
        ent.discipline_punition_effectuee_for_actor(etab, prof.0, prof.1, p_lea)
            .await
    ));
    assert!(ent
        .discipline_annuler_ou_lever_punition_for_actor(
            etab,
            cast.profs[1].user_id,
            "prof",
            p_her,
            true,
            "Non"
        )
        .await
        .is_err());
    // Devoir rendu : marqué fait par le donneur.
    ent.discipline_punition_effectuee_for_actor(etab, prof.0, prof.1, p_her)
        .await
        .expect("devoir rendu");
    assert_eq!(etat(&ent, p_her).await, "effectuee");

    // Hors de ses classes, la punition d'un professeur est un fait constaté, tracé (R-DS20).
    let c = ent
        .discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                devoir,
                vec![(tom, "Course dans le couloir.")],
                Some("Recopier le règlement intérieur, article 3."),
                None,
            ),
        )
        .await;
    if let Ok(c) = c {
        assert!(c[0].fait_constate, "élève hors des cours du professeur");
    }
}

// ─── T3. Retenue : préavis, capacité, liste, pointage sans escalade ──────────────────────────────────────────

#[tokio::test]
async fn d2_retenue_planifiee_pointee_sans_absence() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let hermione = eleve_nomme(&cast, "Hermione").id;
    let prof = (cast.prof.user_id, "prof");
    let cpe = (cast.cpe.user_id, "cpe");
    let surveillant = cast.profs[1].user_id;
    let retenue = type_de(&ent, &cast, NaturePunition::Retenue).await;

    // Le professeur ne crée pas de séance.
    assert!(ent
        .discipline_creer_seance_retenue_for_actor(
            etab,
            prof.0,
            prof.1,
            NouvelleSeance {
                jour: jour_ouvre_dans(&ent, &cast, 7).await,
                heure_debut: t(17, 0),
                heure_fin: t(18, 0),
                salle_id: None,
                lieu_texte: Some("Permanence".into()),
                surveillant_user_id: None,
                capacite: 10,
            }
        )
        .await
        .is_err());
    let s = seance(
        &ent,
        &cast,
        jour_ouvre_dans(&ent, &cast, 7).await,
        1,
        Some(surveillant),
    )
    .await;

    // Le professeur donne une retenue et choisit la séance : planifiée d'emblée.
    let p1 = ent
        .discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                retenue,
                vec![(lea, "Travail non fait trois fois.")],
                None,
                Some(s),
            ),
        )
        .await
        .expect("retenue planifiée")[0]
        .clone();
    assert_eq!(p1.etat, "planifiee");
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.retenue_planifiee'", p1.id).await,
        1
    );
    // La séance est pleine (capacité 1).
    let p2 = ent
        .discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                retenue,
                vec![(hermione, "Insolence envers un camarade.")],
                None,
                None,
            ),
        )
        .await
        .unwrap()[0]
        .clone();
    assert_eq!(p2.etat, "donnee", "à planifier par la vie scolaire");
    assert!(conflit(
        ent.discipline_affecter_retenue_for_actor(etab, cpe.0, cpe.1, p2.id, s, false)
            .await
    ));
    // Une deuxième affectation active de la même punition est impossible.
    assert!(refuse(
        ent.discipline_affecter_retenue_for_actor(etab, cpe.0, cpe.1, p1.id, s, false)
            .await
    ));
    ent.discipline_modifier_seance_retenue_for_actor(etab, cpe.0, cpe.1, s, Some(surveillant), 2)
        .await
        .expect("capacité portée à 2");
    ent.discipline_affecter_retenue_for_actor(etab, cpe.0, cpe.1, p2.id, s, false)
        .await
        .expect("place libre");

    // Préavis (S-1305) : une séance du lendemain est refusée au professeur, admise à la vie scolaire qui le
    // décide explicitement.
    let demain = {
        let mut j = ent.aujourdhui_etablissement(etab).await.unwrap() + Duration::days(1);
        if j.weekday() == Weekday::Sun {
            j += Duration::days(1);
        }
        j
    };
    let s_demain = seance(&ent, &cast, demain, 5, None).await;
    let p3 = ent
        .discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                retenue,
                vec![(eleve_nomme(&cast, "Ginny").id, "Retard injustifié répété.")],
                None,
                None,
            ),
        )
        .await
        .unwrap()[0]
        .clone();
    assert!(refuse(
        ent.discipline_affecter_retenue_for_actor(etab, prof.0, prof.1, p3.id, s_demain, false)
            .await
    ));
    assert!(refuse(
        ent.discipline_affecter_retenue_for_actor(etab, cpe.0, cpe.1, p3.id, s_demain, false)
            .await
    ));
    ent.discipline_affecter_retenue_for_actor(etab, cpe.0, cpe.1, p3.id, s_demain, true)
        .await
        .expect("préavis court décidé par la vie scolaire");

    // Rappel de la veille : coupé par l'établissement, rien ne part ; rétabli, il part (la veille exacte seulement).
    ent.regler_automatisme_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        "discipline.rappels_retenue",
        &ent_types::automatismes::ReglerAutomatismeBody {
            actif: Some(false),
            params: vec![],
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.discipline_rappels_retenue_systeme(etab).await.unwrap(),
        0,
        "automatisme coupé"
    );
    ent.regler_automatisme_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        "discipline.rappels_retenue",
        &ent_types::automatismes::ReglerAutomatismeBody {
            actif: Some(true),
            params: vec![],
        },
    )
    .await
    .unwrap();
    let rappels = ent.discipline_rappels_retenue_systeme(etab).await.unwrap();
    if demain == ent.aujourdhui_etablissement(etab).await.unwrap() + Duration::days(1) {
        assert!(rappels >= 1, "rappel de la veille");
        // La famille doit avoir le droit « vie scolaire » pour recevoir le rappel.
        sqlx::query("UPDATE ent_eleve_lien SET peut_voir_vs = true WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        ent.distributeur(crate::outbox::ConfigDistribution {
            etablissement: Some(etab),
            ..Default::default()
        })
        .distribuer_tout()
        .await
        .unwrap();
        let avis: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = 'retenue_rappel' AND created_at > now() - interval '5 minutes'")
            .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
        assert!(avis >= 1, "la famille reçoit le rappel");
    }

    // Un professeur de l'élève lit « retenue prévue » d'un collègue, sans motif.
    if let Ok(v) = ent
        .discipline_punitions_eleve_for_actor(etab, surveillant, "prof", lea)
        .await
    {
        for p in v.iter().filter(|p| p.donnee_par.is_none()) {
            assert!(p.motif_famille.is_none() && p.motif_interne.is_none() && p.travail.is_none());
            assert_eq!(p.etat, "planifiee");
        }
    }

    // Liste du surveillant : sans motif ni donneur ; un professeur quelconque ne l'ouvre pas.
    let liste = ent
        .discipline_liste_retenue_for_actor(etab, surveillant, "prof", s)
        .await
        .expect("liste du surveillant");
    assert_eq!(liste.lignes.len(), 2);
    let json = serde_json::to_string(&liste).unwrap();
    assert!(
        !json.contains("Travail non fait") && !json.contains("trois rappels"),
        "{json}"
    );
    if let Some(autre) = cast.profs.get(2) {
        assert!(ent
            .discipline_liste_retenue_for_actor(etab, autre.user_id, "prof", s)
            .await
            .is_err());
    }
    // Pas de pointage avant l'heure.
    let pointages = [
        Pointage {
            punition_id: p1.id,
            presence: PresenceRetenue::Present,
            travail_rendu: Some(true),
        },
        Pointage {
            punition_id: p2.id,
            presence: PresenceRetenue::Absent,
            travail_rendu: None,
        },
    ];
    assert!(refuse(
        ent.discipline_pointer_retenue_for_actor(
            etab,
            surveillant,
            "prof",
            s,
            &pointages,
            Origine::Ecran
        )
        .await
    ));
    let absences_hermione = compter(
        &ent,
        "SELECT count(*) FROM ent_absence WHERE eleve_id = $1",
        hermione,
    )
    .await;
    commencer(&ent, s).await;
    assert_eq!(
        ent.discipline_pointer_retenue_for_actor(
            etab,
            surveillant,
            "prof",
            s,
            &pointages,
            Origine::Mobile
        )
        .await
        .expect("pointage"),
        2
    );
    assert_eq!(etat(&ent, p1.id).await, "effectuee");
    assert_eq!(etat(&ent, p2.id).await, "non_effectuee");
    // Retenue manquée : proposée à la vie scolaire, jamais d'aggravation automatique (R-DS15).
    let a_suivre = ent
        .discipline_punitions_a_suivre_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap();
    assert!(a_suivre.iter().any(|p| p.punition_id == p2.id));
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_dis_punition WHERE etablissement_id = $1",
            etab
        )
        .await,
        3,
        "aucune punition créée par le système"
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_metier_event WHERE aggregate_id = $1 AND type = 'discipline.retenue_manquee'", p2.id).await,
        1
    );
    // L'appel de retenue n'est pas une absence d'assiduité.
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_absence WHERE eleve_id = $1",
            hermione
        )
        .await,
        absences_hermione
    );
    ent.discipline_clore_seance_retenue_for_actor(etab, surveillant, "prof", s)
        .await
        .expect("clôture");
    assert!(refuse(
        ent.discipline_pointer_retenue_for_actor(
            etab,
            surveillant,
            "prof",
            s,
            &pointages,
            Origine::Ecran
        )
        .await
    ));
    // Le parent de Léa voit « faite » et la date.
    let fam = ent
        .discipline_punitions_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap();
    assert_eq!(fam[0].etat, "effectuee");
    assert!(
        fam[0].retenue_debut.is_none(),
        "affectation close : plus de séance à venir"
    );
}

// ─── T4. Séance annulée : report ou retour « à planifier » ───────────────────────────────────────────────────

#[tokio::test]
async fn d2_seance_annulee_reportee_puis_a_replanifier() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let cpe = (cast.cpe.user_id, "cpe");
    let retenue = type_de(&ent, &cast, NaturePunition::Retenue).await;
    let a = seance(&ent, &cast, jour_ouvre_dans(&ent, &cast, 7).await, 10, None).await;
    let b = seance(
        &ent,
        &cast,
        jour_ouvre_dans(&ent, &cast, 14).await,
        10,
        None,
    )
    .await;
    let p = ent
        .discipline_donner_punitions_for_actor(
            cpe.0,
            cpe.1,
            donner(
                &cast,
                retenue,
                vec![(cast.eleve_lea_id, "Dégradation du matériel de la classe.")],
                None,
                Some(a),
            ),
        )
        .await
        .unwrap()[0]
        .id;
    assert!(refuse(
        ent.discipline_annuler_seance_retenue_for_actor(
            etab,
            cpe.0,
            cpe.1,
            a,
            "Fermeture",
            Some(a)
        )
        .await
    ));
    let bilan = ent
        .discipline_annuler_seance_retenue_for_actor(
            etab,
            cpe.0,
            cpe.1,
            a,
            "Surveillant absent",
            Some(b),
        )
        .await
        .expect("report");
    assert_eq!(bilan.reportees, vec![p]);
    assert!(bilan.a_replanifier.is_empty());
    assert_eq!(etat(&ent, p).await, "planifiee");
    let liste_b = ent
        .discipline_liste_retenue_for_actor(etab, cpe.0, cpe.1, b)
        .await
        .unwrap();
    assert!(liste_b.lignes.iter().any(|l| l.punition_id == p));
    // Une séance annulée ne se modifie plus.
    assert!(ent
        .discipline_modifier_seance_retenue_for_actor(etab, cpe.0, cpe.1, a, None, 3)
        .await
        .is_err());
    let bilan = ent
        .discipline_annuler_seance_retenue_for_actor(
            etab,
            cpe.0,
            cpe.1,
            b,
            "Fermeture de l'établissement",
            None,
        )
        .await
        .expect("annulation sans report");
    assert_eq!(bilan.a_replanifier, vec![p]);
    assert_eq!(
        etat(&ent, p).await,
        "donnee",
        "la punition revient à planifier"
    );
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_retenue_affectation WHERE punition_id = $1 AND etat = 'active'", p).await,
        0
    );
}

// ─── T5. Exclusion ponctuelle de cours, depuis l'appel ───────────────────────────────────────────────────────

#[tokio::test]
async fn d2_exclusion_de_cours_depuis_l_appel() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let c = ent
        .seed_creneau_du_jour(
            etab,
            "4B",
            "D2",
            cast.prof.user_id,
            jour,
            t(8, 0),
            t(9, 0),
            None,
        )
        .await
        .expect("créneau")
        .id;
    let appel = ent
        .ouvrir_appel(etab, c, jour, cast.prof.user_id, "prof")
        .await
        .expect("appel")
        .0
        .id;
    let absences_avant = compter(
        &ent,
        "SELECT count(*) FROM ent_absence WHERE eleve_id = $1",
        lea,
    )
    .await;
    let cmd = |travail: &str, eleve: Uuid| ExclureDuCours {
        etablissement_id: etab,
        appel_id: appel,
        eleve_id: eleve,
        type_id: None,
        motif_famille: "Refus répété de se mettre au travail et insolence.".into(),
        motif_interne: None,
        travail: travail.into(),
        accompagne_par: Accompagnement::Delegue,
        canal: "web".into(),
        origine: Origine::Ecran,
    };
    // Le travail demandé est obligatoire (RG-34).
    assert!(refuse(
        ent.discipline_exclure_du_cours_for_actor(cast.prof.user_id, "prof", cmd("  ", lea))
            .await
    ));
    // Un professeur étranger à l'appel n'exclut personne.
    assert!(ent
        .discipline_exclure_du_cours_for_actor(
            cast.profs[1].user_id,
            "prof",
            cmd("Exercices 1 à 3.", lea)
        )
        .await
        .is_err());
    let p = ent
        .discipline_exclure_du_cours_for_actor(
            cast.prof.user_id,
            "prof",
            cmd("Exercices 1 à 3.", lea),
        )
        .await
        .expect("exclusion");
    assert!(p.numero.starts_with("PUN-"));
    assert!(refuse(
        ent.discipline_exclure_du_cours_for_actor(
            cast.prof.user_id,
            "prof",
            cmd("Exercices 1 à 3.", lea)
        )
        .await
    ));
    // L'appel porte « localisé, vie scolaire », jamais absent (R-DS19).
    let l = ent
        .appel_v2_lu(etab, appel, cast.prof.user_id, "prof")
        .await
        .unwrap()
        .lignes
        .into_iter()
        .find(|l| l.eleve_id == lea)
        .unwrap();
    assert_eq!(
        (l.etat.as_str(), l.lieu_code.as_deref()),
        ("localise", Some("vie_scolaire"))
    );
    assert_eq!(
        compter(
            &ent,
            "SELECT count(*) FROM ent_absence WHERE eleve_id = $1",
            lea
        )
        .await,
        absences_avant,
        "aucune absence créée par l'exclusion"
    );
    // Suivi du jour pour la vie scolaire ; l'arrivée confirmée met à jour l'appel et l'exclusion.
    let jour_vs = ent
        .discipline_exclusions_du_jour_for_actor(etab, cast.cpe.user_id, "cpe", jour)
        .await
        .unwrap();
    assert!(jour_vs
        .iter()
        .any(|e| e.punition_id == p.id && e.arrivee_le.is_none()));
    assert!(ent
        .discipline_confirmer_arrivee_for_actor(etab, cast.prof.user_id, "prof", p.id)
        .await
        .is_err());
    ent.discipline_confirmer_arrivee_for_actor(etab, cast.cpe.user_id, "cpe", p.id)
        .await
        .expect("arrivée");
    assert_eq!(
        compter(&ent, "SELECT count(*) FROM ent_dis_exclusion_cours WHERE punition_id = $1 AND arrivee_le IS NOT NULL", p.id).await,
        1
    );
    // Rapport du professeur, contrôlé ; la famille voit l'exclusion avec son motif.
    ent.discipline_rapport_exclusion_for_actor(
        etab,
        cast.prof.user_id,
        "prof",
        p.id,
        "L'élève a refusé de sortir ses affaires puis a répondu de façon insolente.",
    )
    .await
    .expect("rapport");
    assert!(ent
        .discipline_exclusions_du_jour_for_actor(etab, cast.cpe.user_id, "cpe", jour)
        .await
        .unwrap()
        .iter()
        .any(|e| e.punition_id == p.id && e.rapport_rendu));
    let fam = ent
        .discipline_punitions_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap();
    assert!(fam
        .iter()
        .any(|f| f.id == p.id && f.nature == "exclusion_cours"));
}

// ─── T5 bis. Contre-revue D1-D2 (M2) : exclusion annulée, aucune alerte « non arrivé » ───────────────────────

/// Le professeur annule une exclusion saisie par erreur (élève resté en classe) : le passage de vérification du
/// socle 12 n'alerte pas la vie scolaire d'un « non arrivé ». Témoin : une exclusion maintenue, elle, alerte.
#[tokio::test]
async fn d2_exclusion_annulee_sans_alerte_de_non_arrivee() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let prof = cast.prof.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let mut appels = Vec::new();
    for (debut, fin) in [((8, 0), (9, 0)), ((9, 0), (10, 0))] {
        let c = ent
            .seed_creneau_du_jour(
                etab,
                "4B",
                "D2M2",
                prof,
                jour,
                t(debut.0, debut.1),
                t(fin.0, fin.1),
                None,
            )
            .await
            .expect("créneau")
            .id;
        appels.push(
            ent.ouvrir_appel(etab, c, jour, prof, "prof")
                .await
                .expect("appel")
                .0
                .id,
        );
    }
    let exclure = |appel: Uuid| ExclureDuCours {
        etablissement_id: etab,
        appel_id: appel,
        eleve_id: lea,
        type_id: None,
        motif_famille: "Refus répété de se mettre au travail.".into(),
        motif_interne: None,
        travail: "Exercices 1 à 3.".into(),
        accompagne_par: Accompagnement::Delegue,
        canal: "web".into(),
        origine: Origine::Ecran,
    };
    let erreur = ent
        .discipline_exclure_du_cours_for_actor(prof, "prof", exclure(appels[0]))
        .await
        .expect("exclusion saisie par erreur");
    ent.discipline_exclure_du_cours_for_actor(prof, "prof", exclure(appels[1]))
        .await
        .expect("exclusion maintenue");
    ent.discipline_annuler_ou_lever_punition_for_actor(
        etab,
        prof,
        "prof",
        erreur.id,
        false,
        "Erreur de saisie : mauvais élève sélectionné.",
    )
    .await
    .expect("annulation par le donneur");
    // Instant fixé (règle 33, comme `as6_eleve_exclu_de_cours_non_arrive_alerte_a_dix_minutes`) : les deux
    // exclusions sont datées à 10 h le même jour ; le passage a lieu 11 minutes après (délai par défaut : 10).
    let t0: chrono::DateTime<Utc> = sqlx::query_scalar("SELECT ent_cdt_instant_local($1, $2, $3)")
        .bind(etab)
        .bind(jour)
        .bind(t(10, 0))
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    for a in &appels {
        sqlx::query(
            "UPDATE ent_appel_ligne SET exclusion_cours_le = $4 WHERE etablissement_id = $1 AND appel_id = $2 AND eleve_id = $3",
        )
        .bind(etab)
        .bind(a)
        .bind(lea)
        .bind(t0)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    ent.verifier_jour_systeme(etab, t0 + Duration::minutes(11))
        .await
        .unwrap();
    let alertes = |appel: Uuid| {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_asd_alerte
              WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'non_arrivee' AND appel_id = $3",
        )
        .bind(etab)
        .bind(lea)
        .bind(appel)
        .fetch_one(ent.pool_verif())
    };
    assert_eq!(
        alertes(appels[1]).await.unwrap(),
        1,
        "témoin : l'exclusion maintenue alerte"
    );
    assert_eq!(
        alertes(appels[0]).await.unwrap(),
        0,
        "alerte « non arrivé » pour une exclusion annulée"
    );
}

// ─── T6. Confiscation et contestation ────────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn d2_confiscation_et_contestation_par_la_famille() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let prof = (cast.prof.user_id, "prof");
    let cpe = (cast.cpe.user_id, "cpe");

    // Confiscation : description obligatoire pour « autre » ; remise tracée, une seule fois.
    assert!(refuse(
        ent.discipline_confisquer_for_actor(
            etab,
            prof.0,
            prof.1,
            lea,
            ObjetConfisque::Autre,
            None,
            RemisePrevue::Famille,
            None,
            Origine::Ecran
        )
        .await
    ));
    let c = ent
        .discipline_confisquer_for_actor(
            etab,
            prof.0,
            prof.1,
            lea,
            ObjetConfisque::Telephone,
            None,
            RemisePrevue::EleveFinJournee,
            None,
            Origine::Mobile,
        )
        .await
        .expect("confiscation");
    assert!(ent
        .discipline_objets_non_rendus_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .iter()
        .any(|o| o.id == c.id));
    assert!(ent
        .discipline_confisquer_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            lea,
            ObjetConfisque::Telephone,
            None,
            RemisePrevue::Famille,
            None,
            Origine::Ecran
        )
        .await
        .is_err());
    ent.discipline_rendre_objet_for_actor(etab, cpe.0, cpe.1, c.id, RemisePrevue::EleveFinJournee)
        .await
        .expect("rendu");
    assert!(refuse(
        ent.discipline_rendre_objet_for_actor(etab, cpe.0, cpe.1, c.id, RemisePrevue::Famille)
            .await
    ));
    assert!(!ent
        .discipline_objets_non_rendus_for_actor(etab, cpe.0, cpe.1)
        .await
        .unwrap()
        .iter()
        .any(|o| o.id == c.id));

    // Contestation : le parent lié, par écrit ; une seule ouverte ; la direction répond.
    let devoir = type_de(&ent, &cast, NaturePunition::DevoirSupplementaire).await;
    let p = ent
        .discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                devoir,
                vec![(lea, "Devoir non rendu.")],
                Some("Rendre le devoir lundi."),
                None,
            ),
        )
        .await
        .unwrap()[0]
        .id;
    assert!(ent
        .discipline_contester_punition_for_actor(
            etab,
            cast.parent_tom.user_id,
            "parent",
            p,
            "Injuste."
        )
        .await
        .is_err());
    let k = ent
        .discipline_contester_punition_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            p,
            "Le devoir a été rendu par l'ENT dimanche soir, voir la pièce jointe.",
        )
        .await
        .expect("contestation");
    assert!(conflit(
        ent.discipline_contester_punition_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            p,
            "Encore."
        )
        .await
    ));
    let fam = ent
        .discipline_punitions_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap();
    assert!(fam.iter().any(|f| f.id == p && f.contestation_en_cours));
    // Le professeur ne répond pas ; la direction lit la file et répond.
    assert!(ent
        .discipline_repondre_contestation_for_actor(
            etab,
            prof.0,
            prof.1,
            k.id,
            IssueContestation::Annulee,
            "Non"
        )
        .await
        .is_err());
    let dir = (cast.direction.user_id, "direction");
    assert!(ent
        .discipline_contestations_for_actor(etab, dir.0, dir.1)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == k.id && !x.eleve_nom.trim().is_empty()));
    let r = ent
        .discipline_repondre_contestation_for_actor(
            etab,
            dir.0,
            dir.1,
            k.id,
            IssueContestation::Levee,
            "Le devoir a bien été déposé ; la punition est levée.",
        )
        .await
        .expect("réponse");
    assert_eq!(r.issue.as_deref(), Some("levee"));
    assert_eq!(etat(&ent, p).await, "levee");
    let vu = ent
        .discipline_contestation_famille_for_actor(etab, cast.parent_lea.user_id, "parent", k.id)
        .await
        .expect("le parent lit la réponse");
    let fam = ent
        .discipline_punitions_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
        .await
        .unwrap();
    let carte = fam.iter().find(|f| f.id == p).expect("punition levée");
    assert_eq!(carte.contestation_issue.as_deref(), Some("levee"));
    assert!(carte.contestation_reponse.is_some() && !carte.contestation_en_cours);
    assert!(vu.reponse.is_some());
    assert!(ent
        .discipline_contestation_famille_for_actor(etab, cast.parent_tom.user_id, "parent", k.id)
        .await
        .is_err());
    // Contre-revue D1-D2 (M1) : le droit se vérifie à chaque lecture. Le lien perd la vie scolaire (ou le parent
    // passe sous interdiction de communication) après la contestation : la réponse ne se lit plus, comme une
    // contestation inexistante.
    let poser_vs = |v: bool| {
        sqlx::query(
            "UPDATE ent_eleve_lien SET peut_voir_vs = $4 WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
        )
        .bind(etab)
        .bind(lea)
        .bind(cast.parent_lea.user_id)
        .bind(v)
        .execute(ent.pool_verif())
    };
    poser_vs(false).await.unwrap();
    assert!(matches!(
        ent.discipline_contestation_famille_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            k.id
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    poser_vs(true).await.unwrap();
    assert!(ent
        .discipline_contestation_famille_for_actor(etab, cast.parent_lea.user_id, "parent", k.id)
        .await
        .is_ok());
}

// ─── T7. Gardes de la base et RLS stricte ────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn d2_gardes_et_rls_stricte() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let (_proprietaire, strict) = crate::tests_rls_stricte::proprietaire_et_strict(&url).await;
    let a = crate::tests_rls_stricte::seed_supplementaire(&strict).await;
    let b = crate::tests_rls_stricte::seed_supplementaire(&strict).await;
    let retenue = type_de(&strict, &a, NaturePunition::Retenue).await;
    let s = seance(&strict, &a, jour_ouvre_dans(&strict, &a, 7).await, 5, None).await;
    let p = strict
        .discipline_donner_punitions_for_actor(
            a.cpe.user_id,
            "cpe",
            donner(
                &a,
                retenue,
                vec![(a.eleve_lea_id, "Bagarre dans la cour.")],
                None,
                Some(s),
            ),
        )
        .await
        .expect("punition sous rôle strict")[0]
        .id;
    let c = strict
        .discipline_confisquer_for_actor(
            a.etablissement_id,
            a.cpe.user_id,
            "cpe",
            a.eleve_lea_id,
            ObjetConfisque::Ecouteurs,
            None,
            RemisePrevue::Famille,
            None,
            Origine::Ecran,
        )
        .await
        .expect("confiscation sous rôle strict");
    for (table, col, cible) in [
        ("ent_dis_punition", "id", p),
        ("ent_dis_retenue_affectation", "punition_id", p),
        ("ent_dis_retenue_seance", "id", s),
        ("ent_dis_confiscation", "id", c.id),
        ("ent_dis_punition_type", "id", retenue),
        ("ent_dis_journal", "objet_id", p),
    ] {
        for (etab, attendu) in [(b.etablissement_id, false), (a.etablissement_id, true)] {
            let mut tx = crate::tenant_tx::TenantTx::begin(strict.pool(), etab)
                .await
                .unwrap();
            let n: i64 =
                sqlx::query_scalar(&format!("SELECT count(*) FROM {table} WHERE {col} = $1"))
                    .bind(cible)
                    .fetch_one(&mut *tx)
                    .await
                    .unwrap();
            assert_eq!(n > 0, attendu, "{table} depuis {etab}");
        }
    }
    // Lecture depuis l'autre établissement : même réponse qu'une référence inexistante.
    assert!(strict
        .discipline_liste_retenue_for_actor(b.etablissement_id, b.cpe.user_id, "cpe", s)
        .await
        .is_err());
    assert!(strict
        .discipline_affecter_retenue_for_actor(b.etablissement_id, b.cpe.user_id, "cpe", p, s, true)
        .await
        .is_err());
    // Gardes : pas de suppression, élève et motif famille figés, état terminal gelé.
    let pool = strict.pool_verif();
    for sql in [
        "DELETE FROM ent_dis_punition WHERE id = $1",
        "DELETE FROM ent_dis_retenue_affectation WHERE punition_id = $1",
        "UPDATE ent_dis_punition SET motif_famille = 'autre texte' WHERE id = $1",
        "UPDATE ent_dis_punition SET donnee_par = gen_random_uuid() WHERE id = $1",
    ] {
        assert!(
            sqlx::query(sql).bind(p).execute(pool).await.is_err(),
            "{sql}"
        );
    }
    strict
        .discipline_annuler_ou_lever_punition_for_actor(
            a.etablissement_id,
            a.cpe.user_id,
            "cpe",
            p,
            true,
            "Levée",
        )
        .await
        .unwrap();
    assert!(sqlx::query("UPDATE ent_dis_punition SET etat = 'donnee', etat_motif = NULL, etat_par = NULL, etat_le = NULL WHERE id = $1")
        .bind(p)
        .execute(pool)
        .await
        .is_err());
}

// ─── T2 bis. L'élève voit ses propres punitions, seulement si l'établissement le coche ──────────────────────

#[tokio::test]
async fn d2_l_eleve_voit_ses_punitions_si_l_etablissement_le_coche() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let prof = (cast.prof.user_id, "prof");
    let devoir = type_de(&ent, &cast, NaturePunition::DevoirSupplementaire).await;
    ent.discipline_donner_punitions_for_actor(
        prof.0,
        prof.1,
        donner(
            &cast,
            devoir,
            vec![(lea, "Bavardages répétés en cours.")],
            Some("Fiche d'exercices."),
            None,
        ),
    )
    .await
    .expect("punition donnée");

    // Un compte élève relié à la fiche de Léa, et un autre relié à celle de Tom.
    let mut comptes = Vec::new();
    for (eleve, nom) in [(lea, "lea"), (tom, "tom")] {
        let user = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', $3, now(), now())")
            .bind(user)
            .bind(format!("d2-eleve-{user}@labo.invalid"))
            .bind(nom)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())")
            .bind(user)
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3) ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET user_id = EXCLUDED.user_id")
            .bind(etab)
            .bind(eleve)
            .bind(user)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        comptes.push(user);
    }
    let (compte_lea, compte_tom) = (comptes[0], comptes[1]);

    // Réglage éteint (valeur de départ) : rien ne change, l'élève est refusé.
    assert!(interdit(
        ent.discipline_punitions_famille_for_actor(etab, compte_lea, "eleve", lea)
            .await
    ));

    let regler = |actif: bool| {
        sqlx::query(
            "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_booleen, version, socle_proprietaire)
             VALUES ($1, 'discipline.eleve_voit_punitions', 'booleen', $2, 1, 13)
             ON CONFLICT (etablissement_id, cle) DO UPDATE SET valeur_booleen = $2",
        )
        .bind(etab)
        .bind(actif)
        .execute(ent.pool_verif())
    };
    regler(true).await.unwrap();

    // Réglage coché : Léa voit sa punition, le motif écrit pour la famille, sans contestation ni motif interne.
    let vues = ent
        .discipline_punitions_famille_for_actor(etab, compte_lea, "eleve", lea)
        .await
        .expect("l'élève lit les siennes");
    assert_eq!(vues.len(), 1);
    assert_eq!(vues[0].motif, "Bavardages répétés en cours.");
    assert!(!vues[0].contestable && !vues[0].contestation_en_cours);
    let json = serde_json::to_string(&vues).unwrap();
    assert!(
        !json.contains("trois rappels"),
        "pas de motif interne : {json}"
    );
    // Jamais celles d'un autre élève, même réglage coché ; ni un autre rôle sans lien.
    assert!(interdit(
        ent.discipline_punitions_famille_for_actor(etab, compte_tom, "eleve", lea)
            .await
    ));
    assert!(interdit(
        ent.discipline_punitions_famille_for_actor(etab, compte_lea, "eleve", tom)
            .await
    ));
    // Le parent garde son accès inchangé.
    assert_eq!(
        ent.discipline_punitions_famille_for_actor(etab, cast.parent_lea.user_id, "parent", lea)
            .await
            .expect("parent")
            .len(),
        1
    );

    // Décoché de nouveau : refusé comme avant.
    regler(false).await.unwrap();
    assert!(interdit(
        ent.discipline_punitions_famille_for_actor(etab, compte_lea, "eleve", lea)
            .await
    ));
}

// ─── T9. La famille est prévenue (manque 13/D2) ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn d2_la_famille_est_prevenue_de_la_punition_et_de_la_retenue() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let prof = (cast.prof.user_id, "prof");
    let cpe = (cast.cpe.user_id, "cpe");
    let devoir = type_de(&ent, &cast, NaturePunition::DevoirSupplementaire).await;
    let retenue = type_de(&ent, &cast, NaturePunition::Retenue).await;
    let s = seance(&ent, &cast, jour_ouvre_dans(&ent, &cast, 7).await, 5, None).await;
    ent.discipline_donner_punitions_for_actor(
        prof.0,
        prof.1,
        donner(
            &cast,
            devoir,
            vec![(lea, "Leçon non apprise.")],
            Some("Exercice 2."),
            None,
        ),
    )
    .await
    .expect("devoir");
    let p = ent
        .discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                retenue,
                vec![(lea, "Travail non fait.")],
                None,
                Some(s),
            ),
        )
        .await
        .expect("retenue datée")[0]
        .clone();
    let d = ent.distributeur(crate::outbox::ConfigDistribution {
        etablissement: Some(etab),
        ..Default::default()
    });
    d.distribuer_tout().await.unwrap();
    let kinds: Vec<String> = sqlx::query_scalar(
        "SELECT kind FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 ORDER BY kind",
    )
    .bind(etab)
    .bind(cast.parent_lea.user_id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    // Le devoir : un avis ; la retenue datée : le seul avis daté.
    assert_eq!(kinds, ["punition", "retenue_planifiee"]);
    // Aucun motif dans les textes, et un rejeu n'ajoute rien.
    let textes: Vec<String> = sqlx::query_scalar(
        "SELECT titre || ' ' || corps FROM ent_notification WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(textes
        .iter()
        .all(|t| !t.contains("Travail non fait") && !t.contains("Leçon")));
    ent.discipline_annuler_ou_lever_punition_for_actor(
        etab,
        cpe.0,
        cpe.1,
        p.id,
        false,
        "Erreur d'élève.",
    )
    .await
    .expect("annulation");
    d.distribuer_tout().await.unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'punition_annulee'",
    )
    .bind(etab)
    .bind(cast.parent_lea.user_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);

    // Un mot au carnet n'est jamais annoncé à la famille ; son annulation non plus.
    let carnet = type_de(&ent, &cast, NaturePunition::InscriptionCarnet).await;
    let mot = ent
        .discipline_donner_punitions_for_actor(
            prof.0,
            prof.1,
            donner(
                &cast,
                carnet,
                vec![(lea, "Oubli de matériel.")],
                Some("Mot au carnet."),
                None,
            ),
        )
        .await
        .expect("mot au carnet")[0]
        .clone();
    d.distribuer_tout().await.unwrap();
    let compter = "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2";
    let avant: i64 = sqlx::query_scalar(compter)
        .bind(etab)
        .bind(cast.parent_lea.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    ent.discipline_annuler_ou_lever_punition_for_actor(
        etab,
        cpe.0,
        cpe.1,
        mot.id,
        false,
        "Erreur d'élève.",
    )
    .await
    .expect("annulation du mot");
    d.distribuer_tout().await.unwrap();
    let apres: i64 = sqlx::query_scalar(compter)
        .bind(etab)
        .bind(cast.parent_lea.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(apres, avant);
}
