//! Socle 6, lot P15a : planning de service (PRS-133, 134, 135 ; R-P10). Migration 6450.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//!
//! * postes : validation, code unique, semaine A/B exigeant le calendrier, fermeture ;
//! * cycles A/B, jours fermés lus au socle 5, exceptions (retrait, ajout) ; couverture et trous ;
//! * absences du socle 15 : l'agent absent n'est pas compté présent ; lecture « maintenant » par l'heure ;
//! * échange : demande, acceptation par le receveur, validation par la direction, compteurs recalculés ;
//! * droits (`planning.gerer`, `planning.lire`, portée « moi »), cloisonnement par établissement, gardes SQL.

use super::*;
use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use domain_eleve::DomainError;
use ent_types::personnels_planning::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-P15-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("p15-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id
}

async fn agent_de(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab).bind(user).fetch_one(ent.pool()).await.expect("agent du compte")
}

async fn engagement(ent: &PgEnt, etab: Uuid, agent: Uuid, du: NaiveDate, heures: Option<f64>) {
    sqlx::query("DELETE FROM ent_agent_engagement WHERE etablissement_id = $1 AND agent_id = $2")
        .bind(etab)
        .bind(agent)
        .execute(ent.pool())
        .await
        .expect("retrait");
    sqlx::query(
        "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, nature, employeur_type, heures_dues_hebdo)
         VALUES ($1, $2, $3, $4, 'aed', 'etat', $5::float8::numeric)",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(agent).bind(du).bind(heures).execute(ent.pool()).await.expect("engagement");
}

fn est_conflit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Refus(RefusMetier::Conflit, _))
}
fn est_invalide(e: &EntDbError) -> bool {
    matches!(
        e,
        EntDbError::Refus(RefusMetier::Invalide, _)
            | EntDbError::Domain(DomainError::ValeurInvalide)
    )
}
fn est_interdit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Forbidden)
}

fn h(a: u32, b: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(a, b, 0).unwrap()
}

struct Cadre {
    ent: PgEnt,
    etab: Uuid,
    direction: Uuid,
    accueil: Uuid,
    u1: Uuid,
    u2: Uuid,
    a1: Uuid,
    a2: Uuid,
    /// Lundi de la semaine A (la semaine courante).
    lundi_a: NaiveDate,
}

impl Cadre {
    async fn nouveau() -> Option<Cadre> {
        let ent = connecter().await?;
        let etab = Uuid::new_v4();
        let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
        let direction = compte(&ent, etab, "direction").await;
        let accueil = compte(&ent, etab, "accueil").await;
        let u1 = compte(&ent, etab, "prof").await;
        let u2 = compte(&ent, etab, "prof").await;
        let a1 = agent_de(&ent, etab, u1).await;
        let a2 = agent_de(&ent, etab, u2).await;
        engagement(&ent, etab, a1, jour - Duration::days(300), Some(35.0)).await;
        engagement(&ent, etab, a2, jour - Duration::days(300), None).await;
        let lundi_a = jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()));
        Some(Cadre {
            ent,
            etab,
            direction,
            accueil,
            u1,
            u2,
            a1,
            a2,
            lundi_a,
        })
    }

    async fn calendrier(&self) {
        sqlx::query(
            "INSERT INTO ent_edt_calendrier_ab (etablissement_id, reference_lundi, created_by_user_id) VALUES ($1, $2, $3)
             ON CONFLICT (etablissement_id) DO UPDATE SET reference_lundi = EXCLUDED.reference_lundi",
        )
        .bind(self.etab).bind(self.lundi_a).bind(self.direction).execute(self.ent.pool()).await.expect("calendrier");
    }

    fn corps_poste(code: &str, semaine: Option<&str>, min: i16) -> CreerPosteBody {
        CreerPosteBody {
            code: code.into(),
            libelle: format!("Poste {code}"),
            nature: "surveillance".into(),
            heure_debut: h(8, 0),
            heure_fin: h(12, 0),
            jours: vec![1, 2, 3, 4, 5],
            semaine: semaine.map(String::from),
            effectif_min: min,
        }
    }

    async fn poste(&self, code: &str, semaine: Option<&str>, min: i16) -> PosteDto {
        self.ent
            .creer_poste_for_actor(
                self.etab,
                self.direction,
                "direction",
                &Self::corps_poste(code, semaine, min),
            )
            .await
            .unwrap()
    }

    async fn regle(&self, agent: Uuid, poste: Uuid) -> RegleDto {
        self.ent
            .poser_regle_for_actor(
                self.etab,
                self.direction,
                "direction",
                &PoserRegleBody {
                    agent_id: agent,
                    poste_id: poste,
                    jours: None,
                    du: self.lundi_a - Duration::days(30),
                    au: None,
                },
            )
            .await
            .unwrap()
    }

    async fn jour(&self, date: NaiveDate, heure: Option<NaiveTime>) -> PlanningJourDto {
        self.ent
            .planning_for_actor(self.etab, self.accueil, "accueil", Some(date), heure, false)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn postes_validation_semaine_exige_calendrier_et_fermeture() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    // Semaine A/B sans calendrier : refus.
    let e = c
        .ent
        .creer_poste_for_actor(
            c.etab,
            c.direction,
            "direction",
            &Cadre::corps_poste("grille", Some("a"), 1),
        )
        .await
        .unwrap_err();
    assert!(est_invalide(&e), "{e:?}");
    c.calendrier().await;
    let p = c.poste("grille", Some("a"), 2).await;
    assert_eq!(p.jours, vec![1, 2, 3, 4, 5]);
    // Code unique, champs invalides.
    let e = c
        .ent
        .creer_poste_for_actor(
            c.etab,
            c.direction,
            "direction",
            &Cadre::corps_poste("grille", None, 1),
        )
        .await
        .unwrap_err();
    assert!(est_conflit(&e), "{e:?}");
    for mauvais in [
        CreerPosteBody {
            heure_fin: h(7, 0),
            ..Cadre::corps_poste("x1", None, 1)
        },
        CreerPosteBody {
            jours: vec![0],
            ..Cadre::corps_poste("x2", None, 1)
        },
        CreerPosteBody {
            jours: vec![1, 1],
            ..Cadre::corps_poste("x3", None, 1)
        },
        CreerPosteBody {
            nature: "paie".into(),
            ..Cadre::corps_poste("x4", None, 1)
        },
        CreerPosteBody {
            effectif_min: 0,
            ..Cadre::corps_poste("x5", None, 1)
        },
        CreerPosteBody {
            code: "Bad Code".into(),
            ..Cadre::corps_poste("x6", None, 1)
        },
    ] {
        let e = c
            .ent
            .creer_poste_for_actor(c.etab, c.direction, "direction", &mauvais)
            .await
            .unwrap_err();
        assert!(est_invalide(&e), "{e:?}");
    }
    // Fermeture : dans le futur seulement, une fois.
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let e = c
        .ent
        .fermer_poste_for_actor(
            c.etab,
            c.direction,
            "direction",
            p.id,
            &FermerPosteBody {
                ferme_le: jour - Duration::days(1),
            },
        )
        .await
        .unwrap_err();
    assert!(est_invalide(&e));
    let f = c
        .ent
        .fermer_poste_for_actor(
            c.etab,
            c.direction,
            "direction",
            p.id,
            &FermerPosteBody {
                ferme_le: jour + Duration::days(60),
            },
        )
        .await
        .unwrap();
    assert_eq!(f.ferme_le, Some(jour + Duration::days(60)));
    let e = c
        .ent
        .fermer_poste_for_actor(
            c.etab,
            c.direction,
            "direction",
            p.id,
            &FermerPosteBody {
                ferme_le: jour + Duration::days(90),
            },
        )
        .await
        .unwrap_err();
    assert!(est_conflit(&e));
    // Le poste fermé ne reçoit plus de règle après la fermeture.
    let e = c
        .ent
        .poser_regle_for_actor(
            c.etab,
            c.direction,
            "direction",
            &PoserRegleBody {
                agent_id: c.a1,
                poste_id: p.id,
                jours: None,
                du: jour + Duration::days(61),
                au: None,
            },
        )
        .await
        .unwrap_err();
    assert!(est_conflit(&e), "{e:?}");
}

#[tokio::test]
async fn cycle_ab_jours_fermes_exceptions_et_trous() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    c.calendrier().await;
    let pa = c.poste("grille_a", Some("a"), 2).await;
    let pt = c.poste("etude", None, 1).await;
    c.regle(c.a1, pa.id).await;
    c.regle(c.a2, pa.id).await;
    c.regle(c.a1, pt.id).await;
    // Doublon de cycle refusé.
    let e = c
        .ent
        .poser_regle_for_actor(
            c.etab,
            c.direction,
            "direction",
            &PoserRegleBody {
                agent_id: c.a1,
                poste_id: pt.id,
                jours: None,
                du: c.lundi_a,
                au: None,
            },
        )
        .await
        .unwrap_err();
    assert!(est_conflit(&e), "{e:?}");

    let lundi_a2 = c.lundi_a + Duration::days(14);
    let lundi_b = c.lundi_a + Duration::days(7);
    // Semaine A : grille à deux, étude à un, pas de trou.
    let j = c.jour(lundi_a2, None).await;
    assert!(!j.jour_ferme);
    let grille = j
        .postes
        .iter()
        .find(|p| p.poste_code == "grille_a")
        .unwrap();
    assert_eq!((grille.presents, grille.manque), (2, false));
    // Semaine B : la grille A n'existe pas ; l'étude tourne.
    let j = c.jour(lundi_b, None).await;
    assert!(j.postes.iter().all(|p| p.poste_code != "grille_a"));
    assert_eq!(j.postes.len(), 1);
    // Samedi : rien.
    assert!(c
        .jour(lundi_a2 + Duration::days(5), None)
        .await
        .postes
        .is_empty());
    // Un retrait ouvre un trou ; le poser deux fois est refusé ; l'annuler le referme.
    let corps = PoserExceptionBody {
        agent_id: c.a2,
        poste_id: pa.id,
        jour: lundi_a2,
        nature: "retrait".into(),
        motif_code: "formation".into(),
    };
    let ex = c
        .ent
        .poser_exception_for_actor(c.etab, c.direction, "direction", &corps)
        .await
        .unwrap()
        .expect("exception écrite");
    let grille = c
        .jour(lundi_a2, None)
        .await
        .postes
        .into_iter()
        .find(|p| p.poste_code == "grille_a")
        .unwrap();
    assert_eq!((grille.presents, grille.manque), (1, true));
    assert!(est_conflit(
        &c.ent
            .poser_exception_for_actor(c.etab, c.direction, "direction", &corps)
            .await
            .unwrap_err()
    ));
    c.ent
        .annuler_exception_for_actor(c.etab, c.direction, "direction", ex.id)
        .await
        .unwrap();
    assert_eq!(
        c.jour(lundi_a2, None)
            .await
            .postes
            .iter()
            .find(|p| p.poste_code == "grille_a")
            .unwrap()
            .presents,
        2
    );
    // Motif libre refusé.
    let e = c
        .ent
        .poser_exception_for_actor(
            c.etab,
            c.direction,
            "direction",
            &PoserExceptionBody {
                motif_code: "maladie grave".into(),
                ..corps.clone()
            },
        )
        .await
        .unwrap_err();
    assert!(est_invalide(&e));
    // Jour fermé lu au socle 5 : plus de service, sauf un ajout exceptionnel.
    sqlx::query("INSERT INTO ent_periode_vacances (id, etablissement_id, libelle, kind, debut, fin, created_by_user_id) VALUES ($1, $2, 'Fermeture', 'fermeture', $3, $3, $4)")
        .bind(Uuid::new_v4()).bind(c.etab).bind(lundi_a2 + Duration::days(1)).bind(c.direction).execute(c.ent.pool()).await.unwrap();
    let ferme = c.jour(lundi_a2 + Duration::days(1), None).await;
    assert!(ferme.jour_ferme && ferme.postes.is_empty());
    let ajout = PoserExceptionBody {
        agent_id: c.a1,
        poste_id: pt.id,
        jour: lundi_a2 + Duration::days(1),
        nature: "ajout".into(),
        motif_code: "besoin_service".into(),
    };
    c.ent
        .poser_exception_for_actor(c.etab, c.direction, "direction", &ajout)
        .await
        .unwrap();
    let ferme = c.jour(lundi_a2 + Duration::days(1), None).await;
    assert_eq!(ferme.postes.len(), 1);
    assert_eq!(ferme.postes[0].services[0].origine, "ajout");
    // Mon planning (portée « moi ») : le prof voit ses propres services.
    let mien = c
        .ent
        .mon_planning_for_actor(c.etab, c.u1, lundi_a2, lundi_a2 + Duration::days(4))
        .await
        .unwrap();
    assert!(mien.iter().all(|s| s.agent_id == c.a1));
    // Le mardi est fermé (vacances) : quatre jours servis sur cinq.
    assert_eq!(
        mien.iter().filter(|s| s.poste_code == "grille_a").count(),
        4
    );
    let autre = c
        .ent
        .mon_planning_for_actor(c.etab, c.u2, lundi_b, lundi_b + Duration::days(4))
        .await
        .unwrap();
    assert!(autre.is_empty());
}

#[tokio::test]
async fn absence_du_socle_15_et_lecture_maintenant() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let p = c.poste("etude", None, 2).await;
    c.regle(c.a1, p.id).await;
    c.regle(c.a2, p.id).await;
    let jour = c.lundi_a + Duration::days(7);
    // Absence validée de a2 le matin de ce jour (fuseau de l'établissement : large fenêtre 24 h).
    sqlx::query(
        "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, etat, debut, fin, saisie_par_user_id, saisie_canal)
         VALUES ($1, $2, $3, 'validee', $4::date::timestamptz - interval '1 day', $4::date::timestamptz + interval '2 day', $5, 'systeme')",
    )
    .bind(Uuid::new_v4()).bind(c.etab).bind(c.a2).bind(jour).bind(c.direction).execute(c.ent.pool()).await.expect("absence");
    let couv = c.jour(jour, None).await.postes.remove(0);
    assert_eq!((couv.presents, couv.manque), (1, true));
    assert_eq!(couv.services.iter().filter(|s| s.absent).count(), 1);
    // Une absence refusée ne compte pas.
    sqlx::query("UPDATE ent_absp_absence SET etat = 'refusee' WHERE etablissement_id = $1")
        .bind(c.etab)
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert_eq!(c.jour(jour, None).await.postes[0].presents, 2);
    // Lecture à une heure : dans le créneau, le poste figure ; hors créneau, non.
    assert_eq!(c.jour(jour, Some(h(9, 30))).await.postes.len(), 1);
    assert!(c.jour(jour, Some(h(13, 0))).await.postes.is_empty());
    assert!(
        c.jour(jour, Some(h(12, 0))).await.postes.is_empty(),
        "la fin est exclue"
    );
    // `maintenant` ne plante pas et rend le jour d'aujourd'hui.
    let auj = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let m = c
        .ent
        .planning_for_actor(c.etab, c.accueil, "accueil", None, None, true)
        .await
        .unwrap();
    assert_eq!(m.jour, auj);
    assert!(m.heure.is_some());
}

#[tokio::test]
async fn echange_demande_acceptation_validation_et_compteurs() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let p = c.poste("etude", None, 1).await;
    c.regle(c.a1, p.id).await;
    let jour = c.lundi_a + Duration::days(7);
    // a1 cède le lundi à a2 (simple transfert).
    let demande = DemanderEchangeBody {
        demandeur_agent_id: None,
        receveur_agent_id: c.a2,
        poste_cede_id: p.id,
        jour_cede: jour,
        poste_rendu_id: None,
        jour_rendu: None,
    };
    let e = c
        .ent
        .demander_echange_for_actor(c.etab, c.u1, "prof", &demande)
        .await
        .unwrap();
    assert_eq!(e.etat, "demande");
    // Le receveur seul répond ; la direction ne peut pas valider avant l'accord.
    assert!(est_interdit(
        &c.ent
            .repondre_echange_for_actor(c.etab, c.u1, e.id, true)
            .await
            .unwrap_err()
    ));
    assert!(est_conflit(
        &c.ent
            .decider_echange_for_actor(c.etab, c.direction, "direction", e.id, true)
            .await
            .unwrap_err()
    ));
    // Un prof ne valide pas.
    let e2 = c
        .ent
        .repondre_echange_for_actor(c.etab, c.u2, e.id, true)
        .await
        .unwrap();
    assert_eq!(e2.etat, "accepte");
    assert!(est_interdit(
        &c.ent
            .decider_echange_for_actor(c.etab, c.u2, "prof", e.id, true)
            .await
            .unwrap_err()
    ));
    // Même avec le droit de gérer le planning, un participant ne valide pas son propre échange.
    for participant in [c.u1, c.u2] {
        assert!(est_conflit(
            &c.ent
                .decider_echange_for_actor(c.etab, participant, "direction", e.id, true)
                .await
                .unwrap_err()
        ));
    }
    let v = c
        .ent
        .decider_echange_for_actor(c.etab, c.direction, "direction", e.id, true)
        .await
        .unwrap();
    assert_eq!(v.etat, "valide");
    // Le planning a changé : a2 tient le lundi, pas a1 ; les autres jours inchangés.
    let svc = c.jour(jour, None).await.postes.remove(0).services;
    assert_eq!(svc.len(), 1);
    assert_eq!(svc[0].agent_id, c.a2);
    assert_eq!(svc[0].origine, "ajout");
    let mardi = c
        .jour(jour + Duration::days(1), None)
        .await
        .postes
        .remove(0)
        .services;
    assert_eq!(mardi[0].agent_id, c.a1);
    // Compteurs : a1 a une semaine de 4 × 5 h moins le lundi ; a1 a des heures dues (35 h / semaine), a2 non.
    let cpt = c
        .ent
        .compteurs_for_actor(
            c.etab,
            c.direction,
            "direction",
            jour,
            jour + Duration::days(6),
        )
        .await
        .unwrap();
    let c1 = cpt.iter().find(|x| x.agent_id == c.a1).unwrap();
    let c2 = cpt.iter().find(|x| x.agent_id == c.a2).unwrap();
    assert_eq!(c1.heures_planifiees, 16.0);
    assert_eq!(c1.heures_dues, Some(35.0));
    assert_eq!(c1.ecart, Some(-19.0));
    assert_eq!(
        (c2.heures_planifiees, c2.heures_dues, c2.ecart),
        (4.0, None, None)
    );
    // Rejouer la validation ou céder un service qu'on ne tient plus : refus.
    assert!(est_conflit(
        &c.ent
            .decider_echange_for_actor(c.etab, c.direction, "direction", e.id, true)
            .await
            .unwrap_err()
    ));
    assert!(est_conflit(
        &c.ent
            .demander_echange_for_actor(c.etab, c.u1, "prof", &demande)
            .await
            .unwrap_err()
    ));
    // Retour : a2 cède à a1 le même service, avec rendu d'un autre jour → échange croisé.
    let retour = DemanderEchangeBody {
        demandeur_agent_id: None,
        receveur_agent_id: c.a1,
        poste_cede_id: p.id,
        jour_cede: jour,
        poste_rendu_id: Some(p.id),
        jour_rendu: Some(jour + Duration::days(1)),
    };
    let e3 = c
        .ent
        .demander_echange_for_actor(c.etab, c.u2, "prof", &retour)
        .await
        .unwrap();
    c.ent
        .repondre_echange_for_actor(c.etab, c.u1, e3.id, true)
        .await
        .unwrap();
    c.ent
        .decider_echange_for_actor(c.etab, c.direction, "direction", e3.id, true)
        .await
        .unwrap();
    // a1 reprend le lundi (le retrait et l'ajout se compensent : aucune exception résiduelle), a2 prend le mardi.
    assert_eq!(
        c.jour(jour, None).await.postes[0].services[0].agent_id,
        c.a1
    );
    assert_eq!(
        c.jour(jour + Duration::days(1), None).await.postes[0].services[0].agent_id,
        c.a2
    );
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_planning_exception WHERE etablissement_id = $1 AND jour = $2 AND annule_le IS NULL")
        .bind(c.etab).bind(jour).fetch_one(c.ent.pool()).await.unwrap();
    assert_eq!(n, 0);
    // Annulation d'une demande en cours par le demandeur ; refus par le receveur.
    let autre = DemanderEchangeBody {
        poste_rendu_id: None,
        jour_rendu: None,
        jour_cede: jour + Duration::days(2),
        ..demande.clone()
    };
    let e4 = c
        .ent
        .demander_echange_for_actor(c.etab, c.u1, "prof", &autre)
        .await
        .unwrap();
    assert_eq!(
        c.ent
            .annuler_echange_for_actor(c.etab, c.u1, "prof", e4.id)
            .await
            .unwrap()
            .etat,
        "annule"
    );
    assert!(est_conflit(
        &c.ent
            .annuler_echange_for_actor(c.etab, c.u1, "prof", e4.id)
            .await
            .unwrap_err()
    ));
    let e5 = c
        .ent
        .demander_echange_for_actor(c.etab, c.u1, "prof", &autre)
        .await
        .unwrap();
    assert_eq!(
        c.ent
            .repondre_echange_for_actor(c.etab, c.u2, e5.id, false)
            .await
            .unwrap()
            .etat,
        "refuse"
    );
    // Listes : le prof voit les siens, la direction tous.
    assert!(
        c.ent
            .echanges_for_actor(c.etab, c.u1, "prof", None)
            .await
            .unwrap()
            .len()
            >= 4
    );
    // L'accueil n'est pas concerné : il ne voit aucun échange d'autrui.
    assert!(c
        .ent
        .echanges_for_actor(c.etab, c.accueil, "accueil", None)
        .await
        .unwrap()
        .is_empty());
    // Échange vers soi-même ou dans le passé : invalide.
    let moi = DemanderEchangeBody {
        receveur_agent_id: c.a1,
        ..demande.clone()
    };
    assert!(est_invalide(
        &c.ent
            .demander_echange_for_actor(c.etab, c.u1, "prof", &moi)
            .await
            .unwrap_err()
    ));
    let jour_auj = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let passe = DemanderEchangeBody {
        jour_cede: jour_auj - Duration::days(1),
        ..demande.clone()
    };
    assert!(est_invalide(
        &c.ent
            .demander_echange_for_actor(c.etab, c.u1, "prof", &passe)
            .await
            .unwrap_err()
    ));
}

#[tokio::test]
async fn droits_cloisonnement_et_gardes_sql() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let p = c.poste("etude", None, 1).await;
    // Écriture : direction seulement ; lecture : accueil oui, prof non.
    let corps = Cadre::corps_poste("autre", None, 1);
    assert!(est_interdit(
        &c.ent
            .creer_poste_for_actor(c.etab, c.accueil, "accueil", &corps)
            .await
            .unwrap_err()
    ));
    assert!(est_interdit(
        &c.ent
            .creer_poste_for_actor(c.etab, c.u1, "prof", &corps)
            .await
            .unwrap_err()
    ));
    assert!(est_interdit(
        &c.ent
            .planning_for_actor(c.etab, c.u1, "prof", None, None, true)
            .await
            .unwrap_err()
    ));
    assert!(est_interdit(
        &c.ent
            .compteurs_for_actor(c.etab, c.accueil, "accueil", c.lundi_a, c.lundi_a)
            .await
            .unwrap_err()
    ));
    assert_eq!(
        c.ent
            .postes_for_actor(c.etab, c.accueil, "accueil")
            .await
            .unwrap()
            .len(),
        1
    );
    // Cloisonnement : un autre établissement ne voit rien et ne peut pas poser sur nos agents.
    let autre = Uuid::new_v4();
    let dir2 = compte(&c.ent, autre, "direction").await;
    assert!(c
        .ent
        .postes_for_actor(autre, dir2, "direction")
        .await
        .unwrap()
        .is_empty());
    let e = c
        .ent
        .poser_regle_for_actor(
            autre,
            dir2,
            "direction",
            &PoserRegleBody {
                agent_id: c.a1,
                poste_id: p.id,
                jours: None,
                du: c.lundi_a,
                au: None,
            },
        )
        .await
        .unwrap_err();
    assert!(
        matches!(e, EntDbError::Domain(DomainError::NotFound)),
        "{e:?}"
    );
    // Gardes SQL : pas de suppression ; contenu d'une exception figé ; un échange suit ses étapes.
    c.regle(c.a1, p.id).await;
    let r = sqlx::query("DELETE FROM ent_poste_service WHERE id = $1")
        .bind(p.id)
        .execute(c.ent.pool())
        .await;
    assert!(r.is_err(), "un poste ne se supprime pas");
    let r = sqlx::query("UPDATE ent_poste_service SET code = 'x' WHERE id = $1")
        .bind(p.id)
        .execute(c.ent.pool())
        .await;
    assert!(r.is_err(), "le code d'un poste ne change pas");
    let jour = c.lundi_a + Duration::days(7);
    let ex = c
        .ent
        .poser_exception_for_actor(
            c.etab,
            c.direction,
            "direction",
            &PoserExceptionBody {
                agent_id: c.a1,
                poste_id: p.id,
                jour,
                nature: "retrait".into(),
                motif_code: "reunion".into(),
            },
        )
        .await
        .unwrap()
        .unwrap();
    let r = sqlx::query("UPDATE ent_planning_exception SET jour = jour + 1 WHERE id = $1")
        .bind(ex.id)
        .execute(c.ent.pool())
        .await;
    assert!(r.is_err(), "le contenu d'une exception ne change pas");
    let e = c
        .ent
        .demander_echange_for_actor(
            c.etab,
            c.u1,
            "prof",
            &DemanderEchangeBody {
                demandeur_agent_id: None,
                receveur_agent_id: c.a2,
                poste_cede_id: p.id,
                jour_cede: jour + Duration::days(1),
                poste_rendu_id: None,
                jour_rendu: None,
            },
        )
        .await
        .unwrap();
    let r = sqlx::query("UPDATE ent_planning_echange SET etat = 'valide' WHERE id = $1")
        .bind(e.id)
        .execute(c.ent.pool())
        .await;
    assert!(r.is_err(), "une demande ne saute pas l'acceptation");
    // Le jour demandé hors fenêtre est refusé.
    let e = c
        .ent
        .planning_for_actor(
            c.etab,
            c.accueil,
            "accueil",
            Some(c.lundi_a + Duration::days(900)),
            None,
            false,
        )
        .await
        .unwrap_err();
    assert!(est_invalide(&e));
}

#[tokio::test]
async fn attendus_du_jour_intervenants_et_droits() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    // a2 devient intervenant jusqu'à demain ; a1 reste AED (non attendu).
    sqlx::query("UPDATE ent_agent_engagement SET nature = 'intervenant', au = $3, referent_agent_id = $4 WHERE etablissement_id = $1 AND agent_id = $2")
        .bind(c.etab).bind(c.a2).bind(jour + Duration::days(1)).bind(c.a1).execute(c.ent.pool()).await.unwrap();
    let l = c
        .ent
        .attendus_for_actor(c.etab, c.accueil, "accueil", None)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!((l[0].agent_id, l[0].nature.as_str()), (c.a2, "intervenant"));
    assert!(l[0].referent_nom.is_some(), "le référent est affiché");
    assert!(c
        .ent
        .attendus_for_actor(c.etab, c.accueil, "accueil", Some(jour + Duration::days(2)))
        .await
        .unwrap()
        .is_empty());
    assert!(est_interdit(
        &c.ent
            .attendus_for_actor(c.etab, c.u1, "prof", None)
            .await
            .unwrap_err()
    ));
}

/// Une affectation se relit et se termine ; un terme déjà passé n'est jamais repoussé par ce geste.
#[tokio::test]
async fn affectations_relues_puis_terminees() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let p = c.poste("portail", None, 1).await;
    let r = c.regle(c.a1, p.id).await;
    let l = c
        .ent
        .regles_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap();
    assert_eq!((l.len(), l[0].id, l[0].au), (1, r.id, None));
    assert_eq!(l[0].poste_libelle, "Poste portail");
    assert!(!l[0].agent_nom.is_empty());
    assert!(est_interdit(
        &c.ent
            .regles_for_actor(c.etab, c.u1, "prof")
            .await
            .unwrap_err()
    ));
    for (demande, attendu) in [(jour, jour), (jour + Duration::days(40), jour)] {
        c.ent
            .annuler_regle_for_actor(c.etab, c.direction, "direction", r.id, Some(demande))
            .await
            .unwrap();
        assert_eq!(
            c.ent
                .regles_for_actor(c.etab, c.direction, "direction")
                .await
                .unwrap()[0]
                .au,
            Some(attendu)
        );
    }
    c.ent
        .annuler_regle_for_actor(
            c.etab,
            c.direction,
            "direction",
            r.id,
            Some(jour - Duration::days(1)),
        )
        .await
        .unwrap();
    assert!(c
        .ent
        .regles_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap()
        .is_empty());
}

async fn contrat(c: &Cadre, agent: Uuid, du: NaiveDate, au: Option<NaiveDate>) {
    sqlx::query(
        "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, au, nature, employeur_type)
         VALUES ($1, $2, $3, $4, $5, 'aed', 'etat')",
    )
    .bind(Uuid::new_v4()).bind(c.etab).bind(agent).bind(du).bind(au).execute(c.ent.pool()).await.expect("contrat");
}

/// Un contrat renouvelé n'est pas une arrivée ; un retour après un départ repart d'une liste vierge.
#[tokio::test]
async fn arrivees_renouvellement_et_retour() {
    use ent_types::personnels_suivi::CocherArriveeBody;
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let j = |n: i64| jour - Duration::days(n);
    for a in [c.a1, c.a2] {
        sqlx::query("DELETE FROM ent_agent_engagement WHERE agent_id = $1")
            .bind(a)
            .execute(c.ent.pool())
            .await
            .unwrap();
    }
    // a1 : présent sans interruption depuis 300 jours, renouvelé il y a 10 jours. a2 : parti, puis revenu.
    contrat(&c, c.a1, j(300), Some(j(11))).await;
    contrat(&c, c.a1, j(10), None).await;
    contrat(&c, c.a2, j(300), Some(j(60))).await;
    contrat(&c, c.a2, j(5), None).await;
    let vu = |r: &ent_types::personnels_suivi::ArriveesDto, a: Uuid| {
        r.arrivants.iter().find(|x| x.agent_id == a).cloned()
    };
    let (r1, r2) = tokio::join!(
        c.ent.arrivees_for_actor(c.etab, c.direction, "direction"),
        c.ent.arrivees_for_actor(c.etab, c.direction, "direction"),
    );
    let (r, r2) = (r1.unwrap(), r2.unwrap());
    assert_eq!(
        (r.points.len(), r2.points.len()),
        (7, 7),
        "la liste proposée n'est posée qu'une fois"
    );
    assert!(
        vu(&r, c.a1).is_none(),
        "un renouvellement n'est pas une arrivée"
    );
    assert_eq!(vu(&r, c.a2).unwrap().du, j(5));
    let point = r.points[0].id;
    let coche = CocherArriveeBody {
        point_id: point,
        fait: true,
    };
    c.ent
        .cocher_arrivee_for_actor(c.etab, c.direction, "direction", c.a2, &coche)
        .await
        .unwrap();
    // Coché lors du premier séjour : ne vaut plus.
    sqlx::query(
        "UPDATE ent_arrivee_fait SET fait_le = now() - interval '200 days' WHERE agent_id = $1",
    )
    .bind(c.a2)
    .execute(c.ent.pool())
    .await
    .unwrap();
    let r = c
        .ent
        .arrivees_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap();
    assert!(vu(&r, c.a2).unwrap().faits.is_empty());
    let r = c
        .ent
        .cocher_arrivee_for_actor(c.etab, c.direction, "direction", c.a2, &coche)
        .await
        .unwrap();
    assert_eq!(vu(&r, c.a2).unwrap().faits, vec![point]);
    assert!(est_interdit(
        &c.ent
            .arrivees_for_actor(c.etab, c.u1, "prof")
            .await
            .unwrap_err()
    ));
}

/// Un import partiel ne vide pas les colonnes qu'il ne donne pas ; le numéro d'une personne partie n'est plus
/// proposé aux collègues, et reste visible de qui tient la liste.
#[tokio::test]
async fn telephones_import_partiel_et_personne_partie() {
    use ent_types::annuaire_tel::{EnregistrerNumeroBody, ImportNumerosBody};
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let corps = EnregistrerNumeroBody {
        libelle: "Infirmerie".into(),
        categorie: "urgence".into(),
        poste: Some("220".into()),
        ligne_directe: None,
        portable: None,
        synonymes: Some("santé".into()),
        agent_id: Some(c.a2),
    };
    c.ent
        .enregistrer_numero_for_actor(c.etab, c.direction, "direction", None, &corps)
        .await
        .unwrap();
    let tableau = ImportNumerosBody {
        contenu: "Libellé;Portable\ninfirmerie;06 00 00 00 00\nInconnue;".into(),
    };
    let r = c
        .ent
        .importer_numeros_for_actor(c.etab, c.direction, "direction", &tableau)
        .await
        .unwrap();
    assert_eq!((r.ajoutes, r.mis_a_jour, r.refusees.len()), (0, 1, 1));
    let l = c.ent.numeros_for_actor(c.etab, c.u1, "prof").await.unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(
        (
            l[0].categorie.as_str(),
            l[0].poste.as_deref(),
            l[0].synonymes.as_deref()
        ),
        ("urgence", Some("220"), Some("santé"))
    );
    assert_eq!(
        (l[0].portable.as_deref(), l[0].agent_id),
        (Some("06 00 00 00 00"), Some(c.a2))
    );
    sqlx::query("UPDATE ent_agent_engagement SET au = $2 WHERE agent_id = $1")
        .bind(c.a2)
        .bind(jour - Duration::days(1))
        .execute(c.ent.pool())
        .await
        .unwrap();
    assert!(c
        .ent
        .numeros_for_actor(c.etab, c.u1, "prof")
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        c.ent
            .numeros_for_actor(c.etab, c.direction, "direction")
            .await
            .unwrap()
            .len(),
        1
    );
}

/// Conservation : l'année réglée se compte après celle du jour demandé, qui finit le 31 août.
#[tokio::test]
async fn purge_des_demandes_de_remplacement_selon_le_reglage() {
    use ent_types::remplacements_surveillants::ConservationRsvDto;
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    // 31 août et 1er septembre de part et d'autre de la fin de l'année scolaire précédente.
    let fin = NaiveDate::from_ymd_opt(
        if jour.month() >= 9 {
            jour.year()
        } else {
            jour.year() - 1
        },
        8,
        31,
    )
    .unwrap();
    for d in [fin, fin + Duration::days(1), jour] {
        sqlx::query("INSERT INTO ent_rsv_demande (id, etablissement_id, jour, remplace, mission, limite, cree_par_user_id)
                     VALUES ($1, $2, $3, 'X', 'Étude', now(), $4)")
            .bind(Uuid::new_v4()).bind(c.etab).bind(d).bind(c.direction).execute(c.ent.pool()).await.unwrap();
    }
    assert_eq!(
        c.ent.purger_remplacements_echus_etab(c.etab).await.unwrap(),
        0,
        "un an par défaut : rien n'est échu"
    );
    c.ent
        .regler_conservation_remplacements_for_actor(
            c.etab,
            c.direction,
            "direction",
            ConservationRsvDto { annees_apres: 0 },
        )
        .await
        .unwrap();
    assert_eq!(
        c.ent.purger_remplacements_echus_etab(c.etab).await.unwrap(),
        1,
        "seule l'année finie part"
    );
}

/// Une ligne annulée (saisie erronée) ne compte ni comme présence ni comme départ.
#[tokio::test]
async fn ligne_annulee_ni_depart_ni_presence() {
    use ent_types::annuaire_tel::EnregistrerNumeroBody;
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let jour = c.ent.aujourdhui_etablissement(c.etab).await.unwrap();
    let j = |n: i64| jour - Duration::days(n);
    sqlx::query("DELETE FROM ent_agent_engagement WHERE agent_id = $1")
        .bind(c.a2)
        .execute(c.ent.pool())
        .await
        .unwrap();
    // Parti hier ; une ligne sans fin, saisie par erreur puis annulée, ne le rend pas présent.
    contrat(&c, c.a2, j(300), None).await;
    sqlx::query("UPDATE ent_agent_engagement SET annule_le = now() WHERE agent_id = $1")
        .bind(c.a2)
        .execute(c.ent.pool())
        .await
        .unwrap();
    contrat(&c, c.a2, j(200), Some(j(1))).await;
    let corps = EnregistrerNumeroBody {
        libelle: "Vie scolaire".into(),
        categorie: "urgence".into(),
        poste: Some("221".into()),
        ligne_directe: None,
        portable: None,
        synonymes: None,
        agent_id: Some(c.a2),
    };
    c.ent
        .enregistrer_numero_for_actor(c.etab, c.direction, "direction", None, &corps)
        .await
        .unwrap();
    assert!(c
        .ent
        .numeros_for_actor(c.etab, c.u1, "prof")
        .await
        .unwrap()
        .is_empty());
    let r = c
        .ent
        .arrivees_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap();
    assert!(
        r.arrivants.iter().all(|x| x.agent_id != c.a2),
        "la ligne annulée ne fait pas une présence"
    );
}
