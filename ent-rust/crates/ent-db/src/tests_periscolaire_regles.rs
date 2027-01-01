//! Socle 43, PS1, PS7 et PS8 : critères, payeur, tirage rejouable, reconduction. Aucune horloge réelle dans le tirage :
//! la graine se calcule des demandes. Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::{Duration, NaiveDate, NaiveTime};
use ent_types::periscolaire::*;
use ent_types::periscolaire_regles::*;
use uuid::Uuid;

struct Cadre {
    ent: PgEnt,
    etab: Uuid,
    jour: NaiveDate,
    direction: Uuid,
}

impl Cadre {
    async fn nouveau() -> Option<Cadre> {
        let url = crate::url_guard::url_labo_ou_echec()?;
        assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
        let ent = PgEnt::connect(&url).await.expect("connect");
        ent.migrate().await.expect("migrate");
        let etab = Uuid::new_v4();
        let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
        let email = format!("p43r-{}@ent.local", Uuid::new_v4().simple());
        let direction = ent
            .register_user(
                &email,
                "MotDePasse-P43-Aa9!",
                Some("Direction"),
                etab,
                "direction",
            )
            .await
            .expect("compte")
            .id;
        Some(Cadre {
            ent,
            etab,
            jour,
            direction,
        })
    }

    async fn eleve(&self, age: i64) -> Uuid {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, created_at, updated_at) VALUES ($1,$2,'Nom','Prenom','actif',$3, now(), now())")
            .bind(id).bind(self.etab).bind(self.jour - Duration::days(age * 366))
            .execute(self.ent.pool_verif()).await.unwrap();
        id
    }

    async fn activite(&self, places: Option<i16>, tarif: Option<i32>) -> ActiviteDto {
        let b = CreerActiviteBody {
            code: format!("club_{}", &Uuid::new_v4().simple().to_string()[..8]),
            libelle: "Club théâtre".into(),
            nature: "club".into(),
            site_id: None,
            responsable_agent_id: None,
            places,
            jours: vec![3],
            heure_debut: NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            heure_fin: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
            du: self.jour,
            au: self.jour + Duration::days(60),
            tarif_centimes: tarif,
        };
        let a = self
            .ent
            .creer_activite_for_actor(self.etab, self.direction, "direction", &b)
            .await
            .unwrap();
        self.ent
            .changer_etat_activite_for_actor(
                self.etab,
                self.direction,
                "direction",
                a.id,
                "ouverte",
            )
            .await
            .unwrap()
    }

    async fn inscrire(&self, a: Uuid, e: Uuid) -> Result<InscriptionDto, EntDbError> {
        let b = InscrireBody {
            eleve_id: e,
            autorisee_le: Some(self.jour),
            autorisation_source: Some("famille".into()),
        };
        self.ent
            .inscrire_for_actor(self.etab, self.direction, "direction", a, &b)
            .await
    }

    async fn regles(&self, a: Uuid, b: ReglesActiviteBody) -> ReglesActiviteDto {
        self.ent
            .definir_regles_activite_for_actor(self.etab, self.direction, "direction", a, &b)
            .await
            .unwrap()
    }
}

fn regles_simples() -> ReglesActiviteBody {
    ReglesActiviteBody {
        eleves_par_encadrant: None,
        accueil_mineurs: None,
        organisateur_id: None,
        payeur: "famille".into(),
        accord_objet_code: None,
        accord_usage_code: None,
        attribution: None,
        criteres: Vec::new(),
    }
}

#[tokio::test]
async fn critere_d_age_et_payeur() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(None, Some(2000)).await;
    let mut r = regles_simples();
    r.payeur = "etablissement".into();
    r.criteres = vec![CritereDto {
        nature: "age_min".into(),
        reference_id: None,
        valeur: Some("12".into()),
    }];
    c.regles(a.id, r).await;
    let (petit, grand) = (c.eleve(8).await, c.eleve(14).await);
    assert!(c.inscrire(a.id, petit).await.is_err());
    assert_eq!(c.inscrire(a.id, grand).await.unwrap().etat, "inscrit");
    // Pris en charge par l'établissement : rien à facturer à la famille.
    assert!(c
        .ent
        .lignes_a_facturer_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap()
        .is_empty());
    // Encaissement par l'organisateur : il faut le désigner.
    let mut sans = regles_simples();
    sans.payeur = "organisateur".into();
    assert!(c
        .ent
        .definir_regles_activite_for_actor(c.etab, c.direction, "direction", a.id, &sans)
        .await
        .is_err());
}

#[tokio::test]
async fn tirage_apercu_confirmation_et_rejeu() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    c.ent
        .definir_reglage_periscolaire_for_actor(
            c.etab,
            c.direction,
            "direction",
            &ReglagePeriscolaireDto {
                attribution: "tirage".into(),
                priorites: vec!["sans_autre_activite".into()],
            },
        )
        .await
        .unwrap();
    let a = c.activite(Some(2), None).await;
    for _ in 0..4 {
        let e = c.eleve(10).await;
        // Avant le tirage, personne n'est placé, même s'il reste des places.
        assert_eq!(c.inscrire(a.id, e).await.unwrap().etat, "attente");
    }
    let apercu = c
        .ent
        .attribuer_places_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &AttributionBody {
                apercu: true,
                graine: None,
            },
        )
        .await
        .unwrap();
    // Une graine choisie n'a aucun effet : l'aperçu se refait à l'identique, on ne « relance » pas le sort.
    let refait = c
        .ent
        .attribuer_places_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &AttributionBody {
                apercu: true,
                graine: Some(7),
            },
        )
        .await
        .unwrap();
    assert_eq!((refait.graine, &refait.rangs), (apercu.graine, &apercu.rangs));
    assert!(!apercu.applique);
    assert_eq!(apercu.rangs.iter().filter(|r| r.retenu).count(), 2);
    assert!(
        c.ent
            .tirage_activite_for_actor(c.etab, c.direction, "direction", a.id)
            .await
            .is_err(),
        "l'aperçu n'écrit rien"
    );
    assert!(c
        .ent
        .attribuer_places_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &AttributionBody {
                apercu: false,
                graine: None
            }
        )
        .await
        .is_err());
    let fait = c
        .ent
        .attribuer_places_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &AttributionBody {
                apercu: false,
                graine: Some(apercu.graine),
            },
        )
        .await
        .unwrap();
    assert_eq!(fait.rangs, apercu.rangs);
    let trace = c
        .ent
        .tirage_activite_for_actor(c.etab, c.direction, "direction", a.id)
        .await
        .unwrap();
    assert!(trace.rejeu_conforme);
    assert_eq!(trace.graine, apercu.graine);
    let liste = c
        .ent
        .inscriptions_for_actor(c.etab, c.direction, "direction", a.id)
        .await
        .unwrap();
    assert_eq!(liste.iter().filter(|i| i.etat == "inscrit").count(), 2);
    let mut rangs: Vec<i32> = liste.iter().filter_map(|i| i.rang_attente).collect();
    rangs.sort_unstable();
    assert_eq!(rangs, vec![1, 2]);
    assert!(
        c.ent
            .attribuer_places_for_actor(
                c.etab,
                c.direction,
                "direction",
                a.id,
                &AttributionBody {
                    apercu: false,
                    graine: Some(apercu.graine)
                }
            )
            .await
            .is_err(),
        "un seul tirage"
    );
}

#[tokio::test]
async fn reconduction_apercu_puis_confirmation_sans_report_d_autorisation() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(Some(10), None).await;
    let e = c.eleve(10).await;
    c.inscrire(a.id, e).await.unwrap();
    let mut b = ReconduireBody {
        activite_ids: vec![a.id],
        du: c.jour + Duration::days(400),
        au: c.jour + Duration::days(600),
        avec_inscriptions: true,
        apercu: true,
    };
    let avant = c
        .ent
        .activites_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap()
        .len();
    let r = c
        .ent
        .reconduire_activites_for_actor(c.etab, c.direction, "direction", &b)
        .await
        .unwrap();
    assert_eq!(
        (
            r.applique,
            r.activites[0].reprises,
            r.activites[0].nouvelle_id
        ),
        (false, 1, None)
    );
    assert_eq!(
        c.ent
            .activites_for_actor(c.etab, c.direction, "direction")
            .await
            .unwrap()
            .len(),
        avant
    );
    b.apercu = false;
    let r = c
        .ent
        .reconduire_activites_for_actor(c.etab, c.direction, "direction", &b)
        .await
        .unwrap();
    let nouvelle = r.activites[0].nouvelle_id.expect("créée");
    let liste = c
        .ent
        .inscriptions_for_actor(c.etab, c.direction, "direction", nouvelle)
        .await
        .unwrap();
    assert_eq!(liste.len(), 1);
    assert_eq!(liste[0].etat, "attente_autorisation");
    // Rien n'est dit aux familles d'un brouillon ; l'ouverture les invite à autoriser.
    let avis = || {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND eleve_id = $2 AND kind = 'periscolaire.reinscription'")
            .bind(c.etab)
            .bind(e)
            .fetch_one(c.ent.pool_verif())
    };
    assert_eq!(avis().await.unwrap(), 0);
    let parent = crate::tests_periscolaire_suites::parent_de(&c.ent, c.etab, e).await;
    c.ent.changer_etat_activite_for_actor(c.etab, c.direction, "direction", nouvelle, "ouverte").await.unwrap();
    assert_eq!(avis().await.unwrap(), 1, "le parent {parent} est invité");
    // Deux fois la même reconduction : refusée.
    let r = c
        .ent
        .reconduire_activites_for_actor(c.etab, c.direction, "direction", &b)
        .await
        .unwrap();
    assert_eq!(r.activites[0].refus.as_deref(), Some("deja_reconduite"));
}
