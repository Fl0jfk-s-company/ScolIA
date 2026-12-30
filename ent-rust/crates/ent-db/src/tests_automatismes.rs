//! Socle 31 (automatisations) : tâches de fond (AU1), réglages des automatismes (AU2), règles de l'établissement (AU3a).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::NaiveDate;
use ent_types::regles::{
    GelReglesBody, IgnorerAnomalieBody, NouvelleRegleBody, ReglerVigilanceBody,
};
use uuid::Uuid;

const MDP: &str = "MotDePasse-S31-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("s31-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id
}

async fn eleve(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1,$2,'Nom','Prenom','actif', now(), now())")
        .bind(id).bind(etab).execute(ent.pool_verif()).await.unwrap();
    id
}

struct Cadre {
    ent: PgEnt,
    etab: Uuid,
    direction: Uuid,
}

impl Cadre {
    async fn nouveau() -> Option<Cadre> {
        let ent = connecter().await?;
        let etab = Uuid::new_v4();
        let direction = compte(&ent, etab, "direction").await;
        Some(Cadre {
            ent,
            etab,
            direction,
        })
    }
}

#[tokio::test]
async fn tache_de_fond_verrou_passage_et_refus_non_declaree() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    // Non déclarée : refus.
    assert!(c
        .ent
        .tache_de_fond("inconnue.tache", "t1", || async { Ok(0) })
        .await
        .is_err());
    // Passage normal : succès tracé avec le nombre d'objets.
    let p = c
        .ent
        .tache_de_fond("delegation.balayage", "t1", || async { Ok(3) })
        .await
        .unwrap();
    assert_eq!(p, crate::auto_taches::Passage::Execute);
    let l = c
        .ent
        .passages_tache("delegation.balayage", 5)
        .await
        .unwrap();
    assert_eq!((l[0].0.as_str(), l[0].1), ("succes", 3));
    // Un échec est tracé, l'erreur remonte.
    assert!(c
        .ent
        .tache_de_fond("delegation.balayage", "t1", || async {
            Err(crate::personnels::invalide("x"))
        })
        .await
        .is_err());
    assert_eq!(
        c.ent
            .passages_tache("delegation.balayage", 1)
            .await
            .unwrap()[0]
            .0,
        "echec"
    );
    // Deux instances : pendant qu'un passage tient le verrou, l'autre saute.
    let ent2 = connecter().await.expect("seconde instance");
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let (tx2, rx2) = tokio::sync::oneshot::channel::<()>();
    let long = tokio::spawn(async move {
        ent2.tache_de_fond("structure.fermetures_levees", "A", || async move {
            let _ = tx2.send(());
            let _ = rx.await;
            Ok(1)
        })
        .await
    });
    let _ = rx2.await;
    let autre = c
        .ent
        .tache_de_fond("structure.fermetures_levees", "B", || async { Ok(0) })
        .await
        .unwrap();
    assert_eq!(autre, crate::auto_taches::Passage::SauteVerrou);
    let _ = tx.send(());
    assert_eq!(
        long.await.unwrap().unwrap(),
        crate::auto_taches::Passage::Execute
    );
}

#[tokio::test]
async fn journal_des_passages_purge() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let marque = format!("purge-{}", Uuid::new_v4().simple());
    for (resultat, age) in [("succes", 1), ("succes", 8), ("echec", 8), ("echec", 91)] {
        sqlx::query(
            "INSERT INTO ent_plateforme_tache_passage (id, tache_code, debut, fin, resultat, instance)
             VALUES ($1, 'delegation.balayage', now() - make_interval(days => $2), now(), $3, $4)",
        )
        .bind(Uuid::new_v4())
        .bind(age)
        .bind(resultat)
        .bind(&marque)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    }
    c.ent.purger_passages_taches().await.unwrap();
    let restants: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_plateforme_tache_passage WHERE instance = $1")
            .bind(&marque)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(
        restants, 2,
        "un succès récent et un échec de moins de 90 jours"
    );
}

#[tokio::test]
async fn automatismes_page_reglage_bornes_et_obligatoires() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = compte(&c.ent, c.etab, "prof").await;
    // Un professeur ne voit pas la page.
    assert!(c
        .ent
        .automatismes_for_actor(c.etab, prof, "prof")
        .await
        .is_err());
    let l = c
        .ent
        .automatismes_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap();
    let relance = l
        .iter()
        .find(|x| x.code == "assiduite.relance_appel")
        .unwrap();
    assert_eq!(
        (relance.mode.as_str(), relance.actif, relance.params.len()),
        ("reglable", true, 0)
    );
    use ent_types::automatismes::*;
    let corps = |actif: Option<bool>, v: Option<i32>| ReglerAutomatismeBody {
        actif,
        params: v
            .map(|valeur| {
                vec![ValeurParamBody {
                    code: "delai_minutes".into(),
                    valeur,
                }]
            })
            .unwrap_or_default(),
    };
    // Paramètre inconnu et code inconnu.
    assert!(c
        .ent
        .regler_automatisme_for_actor(
            c.etab,
            c.direction,
            "direction",
            "assiduite.relance_appel",
            &corps(None, Some(20))
        )
        .await
        .is_err());
    assert!(c
        .ent
        .regler_automatisme_for_actor(
            c.etab,
            c.direction,
            "direction",
            "inconnu.code",
            &corps(None, None)
        )
        .await
        .is_err());
    // Obligatoire : jamais désactivable. Réglable : désactivé.
    assert!(c
        .ent
        .regler_automatisme_for_actor(
            c.etab,
            c.direction,
            "direction",
            "delegation.balayage",
            &corps(Some(false), None)
        )
        .await
        .is_err());
    c.ent
        .regler_automatisme_for_actor(
            c.etab,
            c.direction,
            "direction",
            "assiduite.relance_appel",
            &corps(Some(false), None),
        )
        .await
        .unwrap();
    assert!(!c
        .ent
        .automatisme_actif(c.etab, "assiduite.relance_appel")
        .await
        .unwrap());
    assert!(c
        .ent
        .automatisme_actif(c.etab, "delegation.balayage")
        .await
        .unwrap());
    // Un autre établissement garde les défauts.
    assert!(c
        .ent
        .automatisme_actif(Uuid::new_v4(), "assiduite.relance_appel")
        .await
        .unwrap());
    // Réglage sans changer `actif` : conservé.
    c.ent
        .regler_automatisme_for_actor(
            c.etab,
            c.direction,
            "direction",
            "assiduite.relance_appel",
            &corps(None, None),
        )
        .await
        .unwrap();
    assert!(!c
        .ent
        .automatisme_actif(c.etab, "assiduite.relance_appel")
        .await
        .unwrap());
}

// ---------------------------------------------------------------------------------------------
// Socle 31, lot AU3a : règles de l'établissement (rédaction, quatre yeux, exécution, idempotence, journal)
// ---------------------------------------------------------------------------------------------

fn regle_retards() -> crate::regles_auto::Regle {
    use crate::regles_auto::*;
    Regle {
        declencheur: "vs.retard_enregistre".into(),
        population: Population::Niveau("6E".into()),
        conditions: vec![Condition {
            fait: "vs.retards_n_jours".into(),
            operateur: Operateur::SupEgal,
            valeur: Valeur::Entier(3),
            fenetre_jours: Some(7),
        }],
        au_moins: None,
        jours_ouvres_seulement: true,
        effets: vec![Effet {
            code: CodeEffet::TacheCreer,
            destinataire: DestinataireRegle::Direction,
            titre: "Échanger avec l'élève sur ses retards".into(),
            echeance_jours: Some(7),
        }],
        une_fois_par: PeriodeLimite::Semaine,
        plafond_jour: 50,
    }
}

async fn taches_regles(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_afaire WHERE etablissement_id = $1 AND nature_code = 'regles.tache' AND eleve_id = $2")
        .bind(etab).bind(eleve).fetch_one(ent.pool_verif()).await.unwrap()
}

#[tokio::test]
async fn regles_redaction_quatre_yeux_execution_idempotence_et_journal() {
    use crate::regles_auto::*;
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = compte(&c.ent, c.etab, "prof").await;
    let autre_direction = compte(&c.ent, c.etab, "direction").await;
    let el = eleve(&c.ent, c.etab).await;

    // Rédaction : un professeur ne peut pas ; une règle invalide (fait de santé) est refusée.
    assert!(c
        .ent
        .creer_regle_for_actor(c.etab, prof, "prof", "Retards", &regle_retards())
        .await
        .is_err());
    let mut sensible = regle_retards();
    sensible.conditions[0] = Condition {
        fait: "sante.pai".into(),
        operateur: Operateur::Egal,
        valeur: Valeur::Booleen(true),
        fenetre_jours: None,
    };
    assert!(c
        .ent
        .creer_regle_for_actor(c.etab, c.direction, "direction", "Santé", &sensible)
        .await
        .is_err());
    let (_regle, v1) = c
        .ent
        .creer_regle_for_actor(
            c.etab,
            c.direction,
            "direction",
            "Retards répétés",
            &regle_retards(),
        )
        .await
        .unwrap();

    let faits = |retards: i64| {
        FaitsEnMemoire::default()
            .avec("eleve.niveau", None, Valeur::Code("6E".into()))
            .avec("vs.retards_n_jours", Some(7), Valeur::Entier(retards))
    };
    // Un lundi : jour ouvré et semaine ISO fixes.
    let lundi = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();

    // Brouillon : ne s'exécute pas. Le rédacteur ne se valide pas lui-même ; un professeur non plus.
    assert!(c
        .ent
        .executer_regle(
            c.etab,
            v1,
            el,
            "vs.retard_enregistre",
            lundi,
            true,
            false,
            &faits(5)
        )
        .await
        .is_err());
    assert!(c
        .ent
        .valider_version_for_actor(c.etab, c.direction, "direction", v1)
        .await
        .is_err());
    assert!(c
        .ent
        .valider_version_for_actor(c.etab, prof, "prof", v1)
        .await
        .is_err());
    c.ent
        .valider_version_for_actor(c.etab, autre_direction, "direction", v1)
        .await
        .unwrap();
    // Déjà active : on ne la valide pas deux fois.
    assert!(c
        .ent
        .valider_version_for_actor(c.etab, autre_direction, "direction", v1)
        .await
        .is_err());

    // Deux retards : rien. Trois : une tâche.
    let r = c
        .ent
        .executer_regle(
            c.etab,
            v1,
            el,
            "vs.retard_enregistre",
            lundi,
            true,
            false,
            &faits(2),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.decision.resultat, r.taches_creees),
        (Resultat::ConditionsNonRemplies, 0)
    );
    assert_eq!(taches_regles(&c.ent, c.etab, el).await, 0);
    let r = c
        .ent
        .executer_regle(
            c.etab,
            v1,
            el,
            "vs.retard_enregistre",
            lundi,
            true,
            false,
            &faits(3),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.decision.resultat, r.taches_creees),
        (Resultat::EffetsProduits, 1)
    );
    assert_eq!(taches_regles(&c.ent, c.etab, el).await, 1);

    // Rejeu et autre jour de la même semaine : rien de plus (une fois par élève et par semaine).
    let jeudi = lundi + chrono::Duration::days(3);
    for j in [lundi, jeudi] {
        let r = c
            .ent
            .executer_regle(
                c.etab,
                v1,
                el,
                "vs.retard_enregistre",
                j,
                true,
                false,
                &faits(9),
            )
            .await
            .unwrap();
        assert_eq!(r.decision.resultat, Resultat::DejaFaitPeriode);
    }
    assert_eq!(taches_regles(&c.ent, c.etab, el).await, 1);
    // Semaine suivante : de nouveau possible.
    let r = c
        .ent
        .executer_regle(
            c.etab,
            v1,
            el,
            "vs.retard_enregistre",
            lundi + chrono::Duration::days(7),
            true,
            false,
            &faits(3),
        )
        .await
        .unwrap();
    assert_eq!(r.decision.resultat, Resultat::EffetsProduits);
    assert_eq!(taches_regles(&c.ent, c.etab, el).await, 2);

    // Gel : journalisé, rien produit. Autre élève : cloison par cible.
    let el2 = eleve(&c.ent, c.etab).await;
    let r = c
        .ent
        .executer_regle(
            c.etab,
            v1,
            el2,
            "vs.retard_enregistre",
            lundi,
            true,
            true,
            &faits(9),
        )
        .await
        .unwrap();
    assert_eq!(r.decision.resultat, Resultat::Gel);
    assert_eq!(taches_regles(&c.ent, c.etab, el2).await, 0);

    // Journal : faits lus conservés, ajout seul.
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_auto_regle_execution_fait WHERE etablissement_id = $1",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    assert!(n >= 4, "{n}");
    assert!(sqlx::query(
        "UPDATE ent_auto_regle_execution SET pourquoi = 'x' WHERE etablissement_id = $1"
    )
    .bind(c.etab)
    .execute(c.ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_auto_regle_execution WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );

    // Nouvelle version active : l'ancienne est archivée ; une règle avec destinataire nommé parti : effet sauté.
    let mut nommee = regle_retards();
    let parti = compte(&c.ent, c.etab, "cpe").await;
    nommee.effets[0].destinataire = DestinataireRegle::Compte(parti);
    nommee.population = Population::Tous;
    nommee.conditions.clear();
    let (r2, v2) = c
        .ent
        .creer_regle_for_actor(c.etab, c.direction, "direction", "Nommée", &nommee)
        .await
        .unwrap();
    let _ = r2;
    c.ent
        .valider_version_for_actor(c.etab, autre_direction, "direction", v2)
        .await
        .unwrap();
    sqlx::query("DELETE FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2")
        .bind(c.etab)
        .bind(parti)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let el3 = eleve(&c.ent, c.etab).await;
    let r = c
        .ent
        .executer_regle(
            c.etab,
            v2,
            el3,
            "vs.retard_enregistre",
            lundi,
            true,
            false,
            &FaitsEnMemoire::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.decision.resultat, r.effets_sautes, r.taches_creees),
        (Resultat::EffetsProduits, 1, 0)
    );
    assert_eq!(taches_regles(&c.ent, c.etab, el3).await, 0);
}

#[tokio::test]
async fn pilotage_des_regles_recette_simulation_passage_exclusion_et_gel() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let direction = c.direction;
    let autre = compte(&c.ent, c.etab, "direction").await;
    let famille = compte(&c.ent, c.etab, "parent").await;
    let eleve = eleve(&c.ent, c.etab).await;
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    sqlx::query("UPDATE ent_eleve SET date_entree = $2 WHERE id = $1")
        .bind(eleve)
        .bind(jour - chrono::Duration::days(60))
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    for i in 0..14 {
        sqlx::query("INSERT INTO ent_retard (id, etablissement_id, eleve_id, jour, minutes) VALUES ($1, $2, $3, $4, 5)")
            .bind(Uuid::new_v4())
            .bind(c.etab)
            .bind(eleve)
            .bind(jour - chrono::Duration::days(i))
            .execute(c.ent.pool_verif())
            .await
            .unwrap();
    }
    // Rien sans règle, et le modèle est refusé aux familles.
    assert_eq!(c.ent.regles_balayer(c.etab).await.unwrap(), 0);
    let b = NouvelleRegleBody {
        recette: "retards_repetes".into(),
        seuil: 3,
        jours: 7,
        niveau: None,
        effet: None,
        titre: None,
        et_aussi: None,
    };
    assert!(c
        .ent
        .regle_depuis_recette(c.etab, famille, "parent", &b)
        .await
        .is_err());
    let regle = c
        .ent
        .regle_depuis_recette(c.etab, direction, "direction", &b)
        .await
        .unwrap();
    let page = c.ent.regles_page(c.etab, autre, "direction").await.unwrap();
    let r = &page.regles[0];
    assert_eq!((r.etat.as_str(), r.redigee_par_moi), ("brouillon", false));
    // Un brouillon ne produit rien ; la simulation n'écrit rien.
    assert_eq!(c.ent.regles_balayer(c.etab).await.unwrap(), 0);
    let s = c
        .ent
        .regle_simuler(c.etab, autre, "direction", r.version_id)
        .await
        .unwrap();
    assert!(s.eleves.iter().any(|e| e.eleve_id == eleve), "{s:?}");
    assert!(c
        .ent
        .regle_journal(c.etab, autre, "direction", regle)
        .await
        .unwrap()
        .is_empty());
    c.ent
        .valider_version_for_actor(c.etab, autre, "direction", r.version_id)
        .await
        .unwrap();

    // Élève mis à part, puis gel : rien. Sans eux : une tâche, une seule par semaine.
    c.ent
        .regle_exclure(c.etab, autre, "direction", regle, eleve, None, true)
        .await
        .unwrap();
    assert_eq!(c.ent.regles_balayer(c.etab).await.unwrap(), 0);
    c.ent
        .regle_exclure(c.etab, autre, "direction", regle, eleve, None, false)
        .await
        .unwrap();
    c.ent
        .regles_geler(
            c.etab,
            autre,
            "direction",
            Some(&GelReglesBody {
                motif: "deuil".into(),
                jours: 2,
                relances: true,
                rappels: true,
                resumes: true,
            }),
        )
        .await
        .unwrap();
    assert_eq!(c.ent.regles_balayer(c.etab).await.unwrap(), 0);
    // Les envois automatiques sont retenus ; l'alerte de sécurité, elle, reste à partir.
    for kind in ["rdv_rappel", "absence_constatee"] {
        sqlx::query(
            "INSERT INTO ent_notification_envoi
                (id, etablissement_id, destinataire_user_id, canal, kind, titre, corps, cle_dedup, planifie_pour, source_type, source_id)
             VALUES ($1,$2,$3,'email',$4,'T','C',$4, now() - interval '1 minute', 'evenement', $1)",
        )
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(direction)
        .bind(kind)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    }
    let mut tx = crate::tenant_tx::TenantTx::begin(c.ent.pool(), c.etab)
        .await
        .unwrap();
    assert_eq!(
        crate::regles_pilotage::retenir_envois_geles(&mut tx, c.etab, chrono::Utc::now())
            .await
            .unwrap(),
        1
    );
    tx.commit().await.unwrap();
    assert!(
        c.ent
            .regles_envois_retenus(c.etab, autre, "direction", true)
            .await
            .is_err(),
        "pas pendant la suspension"
    );
    c.ent
        .regles_geler(c.etab, autre, "direction", None)
        .await
        .unwrap();
    assert_eq!(
        c.ent
            .regles_page(c.etab, autre, "direction")
            .await
            .unwrap()
            .retenus
            .rappels,
        1
    );
    assert_eq!(
        c.ent
            .regles_envois_retenus(c.etab, autre, "direction", false)
            .await
            .unwrap(),
        1
    );
    // Dernier jour ouvré : les règles n'agissent pas le week-end.
    let ouvre = (0..7)
        .map(|i| jour - chrono::Duration::days(i))
        .find(|j| crate::discipline_d2::est_ouvre(*j))
        .unwrap();
    assert!(c.ent.regles_balayer_au(c.etab, ouvre).await.unwrap() > 0);
    assert_eq!(c.ent.regles_balayer_au(c.etab, ouvre).await.unwrap(), 0);
    assert_eq!(
        c.ent
            .regle_journal(c.etab, autre, "direction", regle)
            .await
            .unwrap()
            .len(),
        1
    );
    c.ent
        .regle_suspendre(c.etab, autre, "direction", r.version_id, true)
        .await
        .unwrap();
    c.ent
        .regle_archiver(c.etab, direction, "direction", regle)
        .await
        .unwrap();
    assert!(c
        .ent
        .regles_page(c.etab, autre, "direction")
        .await
        .unwrap()
        .regles
        .is_empty());
}

/// Les billets d'entrée comptent (hors annulés et hors car), un retard vu par l'appel et par le billet ne compte qu'une
/// fois, et ce qui a déjà donné une tâche n'en rouvre pas une la semaine suivante.
#[tokio::test]
async fn regle_des_retards_billets_sans_doublon_ni_rappel_des_memes_faits() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let direction = c.direction;
    let autre = compte(&c.ent, c.etab, "direction").await;
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let ouvre = (0..7)
        .map(|i| jour - chrono::Duration::days(i))
        .find(|j| crate::discipline_d2::est_ouvre(*j))
        .unwrap();
    let billet = |eleve: Uuid, recul: i64, compte: bool, annule: bool| {
        sqlx::query(
            "INSERT INTO ent_asd_retard (id, etablissement_id, eleve_id, jour, arrivee_heure, minutes, motif_code, compte, cree_par, annule_le, annule_par, annule_motif)
             VALUES ($1, $2, $3, $4, '08:20', 10, 'autre', $5, $6, CASE WHEN $7 THEN now() END, CASE WHEN $7 THEN $6 END, CASE WHEN $7 THEN 'erreur' END)",
        )
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(eleve)
        .bind(ouvre - chrono::Duration::days(recul))
        .bind(compte)
        .bind(direction)
        .bind(annule)
    };
    let (trois, deux) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    // Présents depuis deux mois : sans date, l'entrée est le jour de l'essai, donc après le dernier jour ouvré le week-end.
    sqlx::query("UPDATE ent_eleve SET date_entree = $2 WHERE id = ANY($1)")
        .bind(vec![trois, deux])
        .bind(jour - chrono::Duration::days(60))
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    for i in 0..3 {
        billet(trois, i, true, false)
            .execute(c.ent.pool_verif())
            .await
            .unwrap();
    }
    // Deux retards comptés ; les autres : annulé, car, et le même jour déjà vu par l'appel.
    for (i, compte, annule) in [
        (0, true, false),
        (1, true, false),
        (2, true, true),
        (3, false, false),
    ] {
        billet(deux, i, compte, annule)
            .execute(c.ent.pool_verif())
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO ent_retard (id, etablissement_id, eleve_id, jour, minutes) VALUES ($1, $2, $3, $4, 5)")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(deux)
        .bind(ouvre)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let inconnu = NouvelleRegleBody {
        recette: "retards_repetes".into(),
        seuil: 3,
        jours: 30,
        niveau: Some("ZZ9".into()),
        effet: None,
        titre: None,
        et_aussi: None,
    };
    assert!(c
        .ent
        .regle_depuis_recette(c.etab, direction, "direction", &inconnu)
        .await
        .is_err());
    // Une seconde condition doit être un autre modèle ; l'effet « information » ne crée pas de tâche.
    let meme = NouvelleRegleBody {
        niveau: None,
        et_aussi: Some(ent_types::regles::ConditionCombinee {
            recette: "retards_repetes".into(),
            seuil: 1,
            jours: 7,
        }),
        ..inconnu.clone()
    };
    assert!(c
        .ent
        .regle_depuis_recette(c.etab, direction, "direction", &meme)
        .await
        .is_err());
    let faux_effet = NouvelleRegleBody {
        niveau: None,
        effet: Some("sanction".into()),
        ..inconnu.clone()
    };
    assert!(c
        .ent
        .regle_depuis_recette(c.etab, direction, "direction", &faux_effet)
        .await
        .is_err());
    let b = NouvelleRegleBody {
        niveau: None,
        ..inconnu
    };
    let regle = c
        .ent
        .regle_depuis_recette(c.etab, direction, "direction", &b)
        .await
        .unwrap();
    let version = c
        .ent
        .regles_page(c.etab, autre, "direction")
        .await
        .unwrap()
        .regles[0]
        .version_id;
    c.ent
        .valider_version_for_actor(c.etab, autre, "direction", version)
        .await
        .unwrap();
    assert!(c.ent.regles_balayer_au(c.etab, ouvre).await.unwrap() > 0);
    let journal = c
        .ent
        .regle_journal(c.etab, autre, "direction", regle)
        .await
        .unwrap();
    assert_eq!(
        journal.iter().map(|x| x.eleve_id).collect::<Vec<_>>(),
        vec![trois]
    );
    // Deux semaines plus tard, les mêmes retards sont toujours dans les trente jours : rien de neuf, rien à faire.
    assert_eq!(
        c.ent
            .regles_balayer_au(c.etab, ouvre + chrono::Duration::days(14))
            .await
            .unwrap(),
        0
    );
}

/// AU10 : comptes sur douze mois, retour du destinataire, purge du journal nominatif sans perdre les comptes.
#[tokio::test]
async fn bilan_retours_et_purge_du_journal() {
    use ent_types::regles::RetourRegleBody;
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let direction = c.direction;
    let autre = compte(&c.ent, c.etab, "direction").await;
    let prof = compte(&c.ent, c.etab, "prof").await;
    let el = eleve(&c.ent, c.etab).await;
    let (_, v) = c
        .ent
        .creer_regle_for_actor(c.etab, direction, "direction", "Retards", &regle_retards())
        .await
        .unwrap();
    c.ent
        .valider_version_for_actor(c.etab, autre, "direction", v)
        .await
        .unwrap();
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let faits = crate::regles_auto::FaitsEnMemoire::default()
        .avec(
            "eleve.niveau",
            None,
            crate::regles_auto::Valeur::Code("6E".into()),
        )
        .avec(
            "vs.retards_n_jours",
            Some(7),
            crate::regles_auto::Valeur::Entier(5),
        );
    c.ent
        .executer_regle(
            c.etab,
            v,
            el,
            "vs.retard_enregistre",
            jour,
            true,
            false,
            &faits,
        )
        .await
        .unwrap();

    assert!(c.ent.regles_bilan(c.etab, prof, "prof").await.is_err());
    let b = c
        .ent
        .regles_bilan(c.etab, direction, "direction")
        .await
        .unwrap();
    assert_eq!((b.regles.len(), b.regles[0].mois.len()), (1, 12));
    assert_eq!(b.regles[0].mois.last().unwrap().effets, 1);

    // Un professeur n'est pas destinataire : la tâche n'existe pas pour lui. La direction la retire.
    let tache: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_afaire WHERE etablissement_id = $1 AND nature_code = 'regles.tache'",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    let corps = RetourRegleBody {
        nature: "non_pertinente".into(),
        motif: "deja_traite".into(),
    };
    assert!(c
        .ent
        .regle_retour(c.etab, prof, "prof", tache, &corps)
        .await
        .is_err());
    assert!(c
        .ent
        .regle_retour(
            c.etab,
            direction,
            "direction",
            tache,
            &RetourRegleBody {
                nature: "x".into(),
                ..corps.clone()
            }
        )
        .await
        .is_err());
    c.ent
        .regle_retour(c.etab, direction, "direction", tache, &corps)
        .await
        .unwrap();
    c.ent
        .regle_retour(c.etab, direction, "direction", tache, &corps)
        .await
        .unwrap();
    let ouverte: bool = sqlx::query_scalar(
        "SELECT etat IN ('ouverte','prise','en_attente') FROM ent_afaire WHERE id = $1",
    )
    .bind(tache)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    assert!(!ouverte);
    let b = c
        .ent
        .regles_bilan(c.etab, direction, "direction")
        .await
        .unwrap();
    assert_eq!(
        b.regles[0].mois.last().unwrap().non_pertinentes,
        1,
        "rejeu sans double compte"
    );

    // Avant l'échéance rien n'est effacé ; après, le détail part et le compte du mois reste.
    assert_eq!(c.ent.regles_journal_purger(c.etab, jour).await.unwrap(), 0);
    assert!(
        c.ent
            .regles_journal_purger(c.etab, jour + chrono::Duration::days(500))
            .await
            .unwrap()
            >= 1
    );
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_auto_regle_execution WHERE etablissement_id = $1",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0);
    let gardes: i64 = sqlx::query_scalar("SELECT coalesce(sum(effets), 0)::bigint FROM ent_auto_regle_bilan WHERE etablissement_id = $1")
        .bind(c.etab)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(gardes, 1);
}

#[tokio::test]
async fn controles_coches_seulement_et_vigilance_eteinte_par_defaut() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let (etab, dir) = (c.etab, c.direction);
    let eleve = eleve(&c.ent, etab).await;
    let famille = compte(&c.ent, etab, "parent").await;
    assert!(c.ent.controles_page(etab, famille, "parent").await.is_err());
    let p = c.ent.controles_page(etab, dir, "direction").await.unwrap();
    assert!(
        p.controles
            .iter()
            .all(|x| !x.actif && x.anomalies.is_empty())
            && !p.vigilance_active
    );
    c.ent
        .controle_activer(etab, dir, "direction", "eleve_sans_classe", true)
        .await
        .unwrap();
    let p = c.ent.controles_page(etab, dir, "direction").await.unwrap();
    let a = &p
        .controles
        .iter()
        .find(|x| x.code == "eleve_sans_classe")
        .unwrap()
        .anomalies;
    assert_eq!(a.len(), 1);
    let id = a[0].id;
    c.ent
        .anomalie_prendre(etab, dir, "direction", id)
        .await
        .unwrap();
    assert!(c
        .ent
        .anomalie_prendre(etab, dir, "direction", id)
        .await
        .is_err());
    c.ent
        .anomalie_ignorer(
            etab,
            dir,
            "direction",
            id,
            &IgnorerAnomalieBody {
                motif: "normal_ici".into(),
                jours: 30,
            },
        )
        .await
        .unwrap();
    // Toutes les requêtes des contrôles sont valides.
    for code in [
        "eleve_sans_responsable",
        "eleve_sans_naissance",
        "classe_sans_pp",
        "eleve_sans_contact_parent",
        "eleve_interne_sans_chambre",
        "classe_sans_eleve",
        "sortie_sans_encadrant",
    ] {
        c.ent
            .controle_activer(etab, dir, "direction", code, true)
            .await
            .unwrap();
    }
    // L'élève sort : ses anomalies se referment.
    sqlx::query("UPDATE ent_eleve SET status = 'sorti' WHERE id = $1")
        .bind(eleve)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    c.ent.controles_passer_partout().await.unwrap();
    let p = c.ent.controles_page(etab, dir, "direction").await.unwrap();
    assert!(p.controles.iter().all(|x| x.anomalies.is_empty()), "{p:?}");
    sqlx::query("UPDATE ent_eleve SET status = 'actif' WHERE id = $1")
        .bind(eleve)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();

    // Vigilance : refusée sans les deux confirmations ; puis il faut deux indices.
    let jour = c.ent.aujourdhui_etablissement(etab).await.unwrap();
    for i in 0..4 {
        sqlx::query("INSERT INTO ent_retard (id, etablissement_id, eleve_id, jour, minutes) VALUES ($1,$2,$3,$4,5)")
            .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(jour - chrono::Duration::days(i)).execute(c.ent.pool_verif()).await.unwrap();
    }
    // Un billet du même jour que l'appel ne compte pas une seconde fois.
    sqlx::query("INSERT INTO ent_asd_retard (id, etablissement_id, eleve_id, jour, arrivee_heure, minutes, motif_code, compte, cree_par) VALUES ($1,$2,$3,$4,'08:20',10,'autre',true,$5)")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(jour).bind(dir).execute(c.ent.pool_verif()).await.unwrap();
    let mut b = ReglerVigilanceBody {
        actif: true,
        seuil_retards: 4,
        seuil_absences: 1,
        analyse_impact_faite: true,
        familles_informees: false,
    };
    assert!(c
        .ent
        .vigilance_regler(etab, dir, "direction", &b)
        .await
        .is_err());
    b.familles_informees = true;
    c.ent
        .vigilance_regler(etab, dir, "direction", &b)
        .await
        .unwrap();
    assert!(c
        .ent
        .controles_page(etab, dir, "direction")
        .await
        .unwrap()
        .vigilance
        .is_empty());
    sqlx::query("INSERT INTO ent_absence (id, etablissement_id, eleve_id, debut, fin, motif) SELECT $1,$2,$3,$4,$4, code FROM ent_absence_motif LIMIT 1")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(jour).execute(c.ent.pool_verif()).await.unwrap();
    let v = c
        .ent
        .controles_page(etab, dir, "direction")
        .await
        .unwrap()
        .vigilance;
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].faits[0], "4 retards");
    c.ent
        .vigilance_vu(etab, dir, "direction", eleve)
        .await
        .unwrap();
    assert!(c
        .ent
        .controles_page(etab, dir, "direction")
        .await
        .unwrap()
        .vigilance
        .is_empty());
}
