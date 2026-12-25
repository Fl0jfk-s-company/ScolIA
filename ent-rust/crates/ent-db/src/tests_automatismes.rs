//! Socle 31 (automatisations) : tâches de fond (AU1), réglages des automatismes (AU2), règles de l'établissement (AU3a).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::NaiveDate;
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
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role).await.expect("compte").id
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
        Some(Cadre { ent, etab, direction })
    }
}

#[tokio::test]
async fn tache_de_fond_verrou_passage_et_refus_non_declaree() {
    let Some(c) = Cadre::nouveau().await else { return };
    // Non déclarée : refus.
    assert!(c.ent.tache_de_fond("inconnue.tache", "t1", || async { Ok(0) }).await.is_err());
    // Passage normal : succès tracé avec le nombre d'objets.
    let p = c.ent.tache_de_fond("delegation.balayage", "t1", || async { Ok(3) }).await.unwrap();
    assert_eq!(p, crate::auto_taches::Passage::Execute);
    let l = c.ent.passages_tache("delegation.balayage", 5).await.unwrap();
    assert_eq!((l[0].0.as_str(), l[0].1), ("succes", 3));
    // Un échec est tracé, l'erreur remonte.
    assert!(c.ent.tache_de_fond("delegation.balayage", "t1", || async { Err(crate::personnels::invalide("x")) }).await.is_err());
    assert_eq!(c.ent.passages_tache("delegation.balayage", 1).await.unwrap()[0].0, "echec");
    // Deux instances : pendant qu'un passage tient le verrou, l'autre saute.
    let ent2 = connecter().await.expect("seconde instance");
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let (tx2, rx2) = tokio::sync::oneshot::channel::<()>();
    let long = tokio::spawn(async move {
        ent2.tache_de_fond("structure.fermetures_levees", "A", || async move {
            let _ = tx2.send(());
            let _ = rx.await;
            Ok(1)
        }).await
    });
    let _ = rx2.await;
    let autre = c.ent.tache_de_fond("structure.fermetures_levees", "B", || async { Ok(0) }).await.unwrap();
    assert_eq!(autre, crate::auto_taches::Passage::SauteVerrou);
    let _ = tx.send(());
    assert_eq!(long.await.unwrap().unwrap(), crate::auto_taches::Passage::Execute);
}

#[tokio::test]
async fn journal_des_passages_purge() {
    let Some(c) = Cadre::nouveau().await else { return };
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
    let restants: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_plateforme_tache_passage WHERE instance = $1")
        .bind(&marque)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(restants, 2, "un succès récent et un échec de moins de 90 jours");
}

#[tokio::test]
async fn automatismes_page_reglage_bornes_et_obligatoires() {
    let Some(c) = Cadre::nouveau().await else { return };
    let prof = compte(&c.ent, c.etab, "prof").await;
    // Un professeur ne voit pas la page.
    assert!(c.ent.automatismes_for_actor(c.etab, prof, "prof").await.is_err());
    let l = c.ent.automatismes_for_actor(c.etab, c.direction, "direction").await.unwrap();
    let relance = l.iter().find(|x| x.code == "assiduite.relance_appel").unwrap();
    assert_eq!((relance.mode.as_str(), relance.actif, relance.params.len()), ("reglable", true, 0));
    use ent_types::automatismes::*;
    let corps = |actif: Option<bool>, v: Option<i32>| ReglerAutomatismeBody { actif, params: v.map(|valeur| vec![ValeurParamBody { code: "delai_minutes".into(), valeur }]).unwrap_or_default() };
    // Paramètre inconnu et code inconnu.
    assert!(c.ent.regler_automatisme_for_actor(c.etab, c.direction, "direction", "assiduite.relance_appel", &corps(None, Some(20))).await.is_err());
    assert!(c.ent.regler_automatisme_for_actor(c.etab, c.direction, "direction", "inconnu.code", &corps(None, None)).await.is_err());
    // Obligatoire : jamais désactivable. Réglable : désactivé.
    assert!(c.ent.regler_automatisme_for_actor(c.etab, c.direction, "direction", "delegation.balayage", &corps(Some(false), None)).await.is_err());
    c.ent.regler_automatisme_for_actor(c.etab, c.direction, "direction", "assiduite.relance_appel", &corps(Some(false), None)).await.unwrap();
    assert!(!c.ent.automatisme_actif(c.etab, "assiduite.relance_appel").await.unwrap());
    assert!(c.ent.automatisme_actif(c.etab, "delegation.balayage").await.unwrap());
    // Un autre établissement garde les défauts.
    assert!(c.ent.automatisme_actif(Uuid::new_v4(), "assiduite.relance_appel").await.unwrap());
    // Réglage sans changer `actif` : conservé.
    c.ent.regler_automatisme_for_actor(c.etab, c.direction, "direction", "assiduite.relance_appel", &corps(None, None)).await.unwrap();
    assert!(!c.ent.automatisme_actif(c.etab, "assiduite.relance_appel").await.unwrap());
}

// ---------------------------------------------------------------------------------------------
// Socle 31, lot AU3a : règles de l'établissement (rédaction, quatre yeux, exécution, idempotence, journal)
// ---------------------------------------------------------------------------------------------

fn regle_retards() -> crate::regles_auto::Regle {
    use crate::regles_auto::*;
    Regle {
        declencheur: "vs.retard_enregistre".into(),
        population: Population::Niveau("6E".into()),
        conditions: vec![Condition { fait: "vs.retards_n_jours".into(), operateur: Operateur::SupEgal, valeur: Valeur::Entier(3), fenetre_jours: Some(7) }],
        au_moins: None,
        jours_ouvres_seulement: true,
        effets: vec![Effet { code: CodeEffet::TacheCreer, destinataire: DestinataireRegle::Direction, titre: "Échanger avec l'élève sur ses retards".into(), echeance_jours: Some(7) }],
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
    let Some(c) = Cadre::nouveau().await else { return };
    let prof = compte(&c.ent, c.etab, "prof").await;
    let autre_direction = compte(&c.ent, c.etab, "direction").await;
    let el = eleve(&c.ent, c.etab).await;

    // Rédaction : un professeur ne peut pas ; une règle invalide (fait de santé) est refusée.
    assert!(c.ent.creer_regle_for_actor(c.etab, prof, "prof", "Retards", &regle_retards()).await.is_err());
    let mut sensible = regle_retards();
    sensible.conditions[0] = Condition { fait: "sante.pai".into(), operateur: Operateur::Egal, valeur: Valeur::Booleen(true), fenetre_jours: None };
    assert!(c.ent.creer_regle_for_actor(c.etab, c.direction, "direction", "Santé", &sensible).await.is_err());
    let (_regle, v1) = c.ent.creer_regle_for_actor(c.etab, c.direction, "direction", "Retards répétés", &regle_retards()).await.unwrap();

    let faits = |retards: i64| FaitsEnMemoire::default()
        .avec("eleve.niveau", None, Valeur::Code("6E".into()))
        .avec("vs.retards_n_jours", Some(7), Valeur::Entier(retards));
    // Un lundi : jour ouvré et semaine ISO fixes.
    let lundi = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();

    // Brouillon : ne s'exécute pas. Le rédacteur ne se valide pas lui-même ; un professeur non plus.
    assert!(c.ent.executer_regle(c.etab, v1, el, "vs.retard_enregistre", lundi, true, false, &faits(5)).await.is_err());
    assert!(c.ent.valider_version_for_actor(c.etab, c.direction, "direction", v1).await.is_err());
    assert!(c.ent.valider_version_for_actor(c.etab, prof, "prof", v1).await.is_err());
    c.ent.valider_version_for_actor(c.etab, autre_direction, "direction", v1).await.unwrap();
    // Déjà active : on ne la valide pas deux fois.
    assert!(c.ent.valider_version_for_actor(c.etab, autre_direction, "direction", v1).await.is_err());

    // Deux retards : rien. Trois : une tâche.
    let r = c.ent.executer_regle(c.etab, v1, el, "vs.retard_enregistre", lundi, true, false, &faits(2)).await.unwrap();
    assert_eq!((r.decision.resultat, r.taches_creees), (Resultat::ConditionsNonRemplies, 0));
    assert_eq!(taches_regles(&c.ent, c.etab, el).await, 0);
    let r = c.ent.executer_regle(c.etab, v1, el, "vs.retard_enregistre", lundi, true, false, &faits(3)).await.unwrap();
    assert_eq!((r.decision.resultat, r.taches_creees), (Resultat::EffetsProduits, 1));
    assert_eq!(taches_regles(&c.ent, c.etab, el).await, 1);

    // Rejeu et autre jour de la même semaine : rien de plus (une fois par élève et par semaine).
    let jeudi = lundi + chrono::Duration::days(3);
    for j in [lundi, jeudi] {
        let r = c.ent.executer_regle(c.etab, v1, el, "vs.retard_enregistre", j, true, false, &faits(9)).await.unwrap();
        assert_eq!(r.decision.resultat, Resultat::DejaFaitPeriode);
    }
    assert_eq!(taches_regles(&c.ent, c.etab, el).await, 1);
    // Semaine suivante : de nouveau possible.
    let r = c.ent.executer_regle(c.etab, v1, el, "vs.retard_enregistre", lundi + chrono::Duration::days(7), true, false, &faits(3)).await.unwrap();
    assert_eq!(r.decision.resultat, Resultat::EffetsProduits);
    assert_eq!(taches_regles(&c.ent, c.etab, el).await, 2);

    // Gel : journalisé, rien produit. Autre élève : cloison par cible.
    let el2 = eleve(&c.ent, c.etab).await;
    let r = c.ent.executer_regle(c.etab, v1, el2, "vs.retard_enregistre", lundi, true, true, &faits(9)).await.unwrap();
    assert_eq!(r.decision.resultat, Resultat::Gel);
    assert_eq!(taches_regles(&c.ent, c.etab, el2).await, 0);

    // Journal : faits lus conservés, ajout seul.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_auto_regle_execution_fait WHERE etablissement_id = $1").bind(c.etab).fetch_one(c.ent.pool_verif()).await.unwrap();
    assert!(n >= 4, "{n}");
    assert!(sqlx::query("UPDATE ent_auto_regle_execution SET pourquoi = 'x' WHERE etablissement_id = $1").bind(c.etab).execute(c.ent.pool_verif()).await.is_err());
    assert!(sqlx::query("DELETE FROM ent_auto_regle_execution WHERE etablissement_id = $1").bind(c.etab).execute(c.ent.pool_verif()).await.is_err());

    // Nouvelle version active : l'ancienne est archivée ; une règle avec destinataire nommé parti : effet sauté.
    let mut nommee = regle_retards();
    let parti = compte(&c.ent, c.etab, "cpe").await;
    nommee.effets[0].destinataire = DestinataireRegle::Compte(parti);
    nommee.population = Population::Tous;
    nommee.conditions.clear();
    let (r2, v2) = c.ent.creer_regle_for_actor(c.etab, c.direction, "direction", "Nommée", &nommee).await.unwrap();
    let _ = r2;
    c.ent.valider_version_for_actor(c.etab, autre_direction, "direction", v2).await.unwrap();
    sqlx::query("DELETE FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2").bind(c.etab).bind(parti).execute(c.ent.pool_verif()).await.unwrap();
    let el3 = eleve(&c.ent, c.etab).await;
    let r = c.ent.executer_regle(c.etab, v2, el3, "vs.retard_enregistre", lundi, true, false, &FaitsEnMemoire::default()).await.unwrap();
    assert_eq!((r.decision.resultat, r.effets_sautes, r.taches_creees), (Resultat::EffetsProduits, 1, 0));
    assert_eq!(taches_regles(&c.ent, c.etab, el3).await, 0);
}
