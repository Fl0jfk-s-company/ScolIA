//! Socle 43, lots P0 (activités périscolaires) et T0 (lignes et abonnements de transport).
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::{Duration, NaiveDate, NaiveTime};
use ent_types::periscolaire::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-P43-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("p43-{role}-{}@ent.local", Uuid::new_v4().simple());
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
    jour: NaiveDate,
    direction: Uuid,
}

impl Cadre {
    async fn nouveau() -> Option<Cadre> {
        let ent = connecter().await?;
        let etab = Uuid::new_v4();
        let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
        let direction = compte(&ent, etab, "direction").await;
        Some(Cadre {
            ent,
            etab,
            jour,
            direction,
        })
    }
    async fn activite(&self, places: Option<i16>, tarif: Option<i32>, ouvrir: bool) -> ActiviteDto {
        let b = CreerActiviteBody {
            code: format!("club_{}", &Uuid::new_v4().simple().to_string()[..8]),
            libelle: "Club échecs".into(),
            nature: "club".into(),
            site_id: None,
            responsable_agent_id: None,
            places,
            jours: vec![1, 2, 3, 4, 5, 6, 7],
            heure_debut: NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            heure_fin: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
            du: self.jour - Duration::days(30),
            au: self.jour + Duration::days(30),
            tarif_centimes: tarif,
        };
        let a = self
            .ent
            .creer_activite_for_actor(self.etab, self.direction, "direction", &b)
            .await
            .unwrap();
        if ouvrir {
            return self
                .ent
                .changer_etat_activite_for_actor(
                    self.etab,
                    self.direction,
                    "direction",
                    a.id,
                    "ouverte",
                )
                .await
                .unwrap();
        }
        a
    }
    async fn inscrire(
        &self,
        a: Uuid,
        e: Uuid,
        autorisee: bool,
    ) -> Result<InscriptionDto, EntDbError> {
        let b = InscrireBody {
            eleve_id: e,
            autorisee_le: autorisee.then_some(self.jour),
            autorisation_source: autorisee.then(|| "famille".to_string()),
        };
        self.ent
            .inscrire_for_actor(self.etab, self.direction, "direction", a, &b)
            .await
    }
}

#[tokio::test]
async fn inscription_attente_autorisation_puis_liste_attente_et_promotion() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(Some(1), Some(1500), true).await;
    let (e1, e2, e3) = (
        eleve(&c.ent, c.etab).await,
        eleve(&c.ent, c.etab).await,
        eleve(&c.ent, c.etab).await,
    );
    // Sans autorisation : la place n'est pas attribuée (R-PS3).
    let i1 = c.inscrire(a.id, e1, false).await.unwrap();
    assert_eq!(i1.etat, "attente_autorisation");
    // Doublon refusé.
    assert!(c.inscrire(a.id, e1, false).await.is_err());
    // L'autorisation arrive : place attribuée.
    let i1 = c
        .ent
        .autoriser_inscription_for_actor(
            c.etab,
            c.direction,
            "direction",
            i1.id,
            &AutoriserBody {
                autorisee_le: c.jour,
                autorisation_source: "famille".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(i1.etat, "inscrit");
    // Activité pleine : liste d'attente.
    let i2 = c.inscrire(a.id, e2, true).await.unwrap();
    let i3 = c.inscrire(a.id, e3, true).await.unwrap();
    assert_eq!((i2.etat.as_str(), i2.rang_attente), ("attente", Some(1)));
    assert_eq!((i3.etat.as_str(), i3.rang_attente), ("attente", Some(2)));
    // Une facturation en attente existe pour l'inscrit.
    let f = c
        .ent
        .lignes_a_facturer_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].montant_centimes, 1500);
    // Le retrait du premier inscrit promeut le premier de la liste d'attente (R-PS2) et annule sa facturation.
    let r = c
        .ent
        .retirer_inscription_for_actor(
            c.etab,
            c.direction,
            "direction",
            i1.id,
            &RetirerBody {
                motif: "famille".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(r.etat, "retire");
    assert_eq!(r.promue, vec![i2.id]);
    let liste = c
        .ent
        .inscriptions_for_actor(c.etab, c.direction, "direction", a.id)
        .await
        .unwrap();
    assert!(liste.iter().all(|x| x.eleve_libelle == "Prenom Nom"));
    let etat = |id: Uuid| liste.iter().find(|x| x.id == id).unwrap().etat.clone();
    assert_eq!(
        (etat(i2.id).as_str(), etat(i3.id).as_str()),
        ("inscrit", "attente")
    );
    // Retrait déjà fait ; motif inconnu.
    assert!(c
        .ent
        .retirer_inscription_for_actor(
            c.etab,
            c.direction,
            "direction",
            i1.id,
            &RetirerBody {
                motif: "famille".into()
            }
        )
        .await
        .is_err());
    assert!(c
        .ent
        .retirer_inscription_for_actor(
            c.etab,
            c.direction,
            "direction",
            i2.id,
            &RetirerBody { motif: "xx".into() }
        )
        .await
        .is_err());
    // Autorisation invalide (date future) refusée.
    let futur = InscrireBody {
        eleve_id: eleve(&c.ent, c.etab).await,
        autorisee_le: Some(c.jour + Duration::days(3)),
        autorisation_source: Some("famille".into()),
    };
    assert!(c
        .ent
        .inscrire_for_actor(c.etab, c.direction, "direction", a.id, &futur)
        .await
        .is_err());
}

#[tokio::test]
async fn inscription_fermee_si_activite_non_ouverte_et_droits() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(None, None, false).await;
    let e = eleve(&c.ent, c.etab).await;
    assert!(
        c.inscrire(a.id, e, true).await.is_err(),
        "brouillon : inscriptions fermées"
    );
    // Un professeur ne gère pas le périscolaire ; l'accueil le lit.
    let prof = compte(&c.ent, c.etab, "prof").await;
    let accueil = compte(&c.ent, c.etab, "accueil").await;
    assert!(c
        .ent
        .activites_for_actor(c.etab, prof, "prof")
        .await
        .is_err());
    assert_eq!(
        c.ent
            .activites_for_actor(c.etab, accueil, "accueil")
            .await
            .unwrap()
            .len(),
        1
    );
    let b = InscrireBody {
        eleve_id: e,
        autorisee_le: None,
        autorisation_source: None,
    };
    assert!(c
        .ent
        .inscrire_for_actor(c.etab, accueil, "accueil", a.id, &b)
        .await
        .is_err());
}

#[tokio::test]
async fn seances_appel_et_annulation() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(Some(10), None, true).await;
    let (e1, e2) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    c.inscrire(a.id, e1, true).await.unwrap();
    c.inscrire(a.id, e2, true).await.unwrap();
    let s = c
        .ent
        .generer_seances_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &GenererSeancesBody {
                du: c.jour - Duration::days(2),
                au: c.jour + Duration::days(2),
            },
        )
        .await
        .unwrap();
    assert_eq!(s.len(), 5, "tous les jours de la semaine");
    // Rejouable sans doublon.
    let s2 = c
        .ent
        .generer_seances_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &GenererSeancesBody {
                du: c.jour - Duration::days(2),
                au: c.jour + Duration::days(2),
            },
        )
        .await
        .unwrap();
    assert_eq!(s2.len(), 5);
    let passee = s
        .iter()
        .find(|x| x.jour == c.jour - Duration::days(1))
        .unwrap()
        .id;
    let future = s
        .iter()
        .find(|x| x.jour == c.jour + Duration::days(1))
        .unwrap()
        .id;
    // Appel : e1 présent, e2 non cité = absent.
    let r = c
        .ent
        .faire_appel_for_actor(
            c.etab,
            c.direction,
            "direction",
            passee,
            &AppelBody {
                presences: vec![LignePresenceBody {
                    eleve_id: e1,
                    statut: "present".into(),
                }],
            },
        )
        .await
        .unwrap();
    assert_eq!(r.seance.etat, "tenue");
    assert!(r.presences.iter().all(|p| p.eleve_libelle == "Prenom Nom"));
    let st = |e: Uuid| {
        r.presences
            .iter()
            .find(|p| p.eleve_id == e)
            .unwrap()
            .statut
            .clone()
    };
    assert_eq!((st(e1).as_str(), st(e2).as_str()), ("present", "absent"));
    // Correction rejouable.
    let r = c
        .ent
        .faire_appel_for_actor(
            c.etab,
            c.direction,
            "direction",
            passee,
            &AppelBody {
                presences: vec![LignePresenceBody {
                    eleve_id: e2,
                    statut: "excuse".into(),
                }],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        r.presences
            .iter()
            .find(|p| p.eleve_id == e2)
            .unwrap()
            .statut,
        "excuse"
    );
    // Élève non inscrit, séance à venir, statut inconnu : refusés.
    let intrus = eleve(&c.ent, c.etab).await;
    assert!(c
        .ent
        .faire_appel_for_actor(
            c.etab,
            c.direction,
            "direction",
            passee,
            &AppelBody {
                presences: vec![LignePresenceBody {
                    eleve_id: intrus,
                    statut: "present".into()
                }]
            }
        )
        .await
        .is_err());
    assert!(c
        .ent
        .faire_appel_for_actor(
            c.etab,
            c.direction,
            "direction",
            future,
            &AppelBody { presences: vec![] }
        )
        .await
        .is_err());
    assert!(c
        .ent
        .faire_appel_for_actor(
            c.etab,
            c.direction,
            "direction",
            passee,
            &AppelBody {
                presences: vec![LignePresenceBody {
                    eleve_id: e1,
                    statut: "zz".into()
                }]
            }
        )
        .await
        .is_err());
    // Annulation : motif connu, séance prévue seulement ; puis plus d'appel.
    assert!(c
        .ent
        .annuler_seance_activite_for_actor(
            c.etab,
            c.direction,
            "direction",
            future,
            &AnnulerSeanceBody { motif: "zz".into() }
        )
        .await
        .is_err());
    let an = c
        .ent
        .annuler_seance_activite_for_actor(
            c.etab,
            c.direction,
            "direction",
            future,
            &AnnulerSeanceBody {
                motif: "meteo".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (an.etat.as_str(), an.annulation_motif.as_deref()),
        ("annulee", Some("meteo"))
    );
    assert!(c
        .ent
        .annuler_seance_activite_for_actor(
            c.etab,
            c.direction,
            "direction",
            passee,
            &AnnulerSeanceBody {
                motif: "meteo".into()
            }
        )
        .await
        .is_err());
    // Un professeur étranger à l'activité ne fait pas l'appel.
    let prof = compte(&c.ent, c.etab, "prof").await;
    assert!(c
        .ent
        .faire_appel_for_actor(
            c.etab,
            prof,
            "prof",
            passee,
            &AppelBody { presences: vec![] }
        )
        .await
        .is_err());
}

fn heure(h: u32, m: u32) -> Option<NaiveTime> {
    NaiveTime::from_hms_opt(h, m, 0)
}

async fn ligne(c: &Cadre) -> LigneDto {
    let b = CreerLigneBody {
        code: format!("l_{}", &Uuid::new_v4().simple().to_string()[..8]),
        libelle: "Ligne 12".into(),
        organisateur: "region".into(),
        arrets: vec![
            ArretBody {
                ordre: 1,
                libelle: "Mairie".into(),
                heure_matin: heure(7, 30),
                heure_soir: heure(17, 40),
            },
            ArretBody {
                ordre: 2,
                libelle: "Gare".into(),
                heure_matin: heure(7, 45),
                heure_soir: heure(17, 25),
            },
            ArretBody {
                ordre: 3,
                libelle: "Collège".into(),
                heure_matin: heure(8, 0),
                heure_soir: heure(17, 10),
            },
        ],
    };
    c.ent
        .creer_ligne_for_actor(c.etab, c.direction, "direction", &b)
        .await
        .unwrap()
}

#[tokio::test]
async fn ligne_abonnements_chevauchement_cloture_et_qui_monte() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let l = ligne(&c).await;
    assert_eq!(l.arrets.len(), 3);
    // Un seul arrêt, ordre en double, organisateur inconnu : refusés.
    let mut b = CreerLigneBody {
        code: "x".into(),
        libelle: "x".into(),
        organisateur: "region".into(),
        arrets: vec![ArretBody {
            ordre: 1,
            libelle: "a".into(),
            heure_matin: None,
            heure_soir: None,
        }],
    };
    assert!(c
        .ent
        .creer_ligne_for_actor(c.etab, c.direction, "direction", &b)
        .await
        .is_err());
    b.organisateur = "ovni".into();
    assert!(c
        .ent
        .creer_ligne_for_actor(c.etab, c.direction, "direction", &b)
        .await
        .is_err());
    let (m, d) = (l.arrets[0].id, l.arrets[2].id);
    let e = eleve(&c.ent, c.etab).await;
    let ab = AbonnerBody {
        eleve_id: e,
        arret_montee_id: m,
        arret_descente_id: d,
        jours: None,
        du: c.jour,
        au: None,
    };
    let a1 = c
        .ent
        .abonner_for_actor(c.etab, c.direction, "direction", l.id, &ab)
        .await
        .unwrap();
    assert_eq!(a1.jours, vec![1, 2, 3, 4, 5]);
    // Chevauchement refusé (même élève, même ligne).
    assert!(c
        .ent
        .abonner_for_actor(c.etab, c.direction, "direction", l.id, &ab)
        .await
        .is_err());
    // Montée = descente refusé.
    let meme = AbonnerBody {
        eleve_id: eleve(&c.ent, c.etab).await,
        arret_montee_id: m,
        arret_descente_id: m,
        jours: None,
        du: c.jour,
        au: None,
    };
    assert!(c
        .ent
        .abonner_for_actor(c.etab, c.direction, "direction", l.id, &meme)
        .await
        .is_err());
    // Qui monte : un jour de semaine, à l'arrêt de montée, et pas à un autre arrêt.
    let mut lundi = c.jour;
    while chrono::Datelike::weekday(&lundi).number_from_monday() != 1 {
        lundi += Duration::days(1);
    }
    let v = c
        .ent
        .qui_monte_for_actor(c.etab, c.direction, "direction", l.id, lundi, Some(m))
        .await
        .unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].eleve_libelle, "Prenom Nom");
    assert!(c
        .ent
        .qui_monte_for_actor(
            c.etab,
            c.direction,
            "direction",
            l.id,
            lundi,
            Some(l.arrets[1].id)
        )
        .await
        .unwrap()
        .is_empty());
    let dimanche = lundi + Duration::days(6);
    assert!(c
        .ent
        .qui_monte_for_actor(c.etab, c.direction, "direction", l.id, dimanche, None)
        .await
        .unwrap()
        .is_empty());
    // Clôture, puis nouvel abonnement possible.
    let clos = c
        .ent
        .clore_abonnement_for_actor(
            c.etab,
            c.direction,
            "direction",
            a1.id,
            c.jour + Duration::days(10),
        )
        .await
        .unwrap();
    assert_eq!(clos.au, Some(c.jour + Duration::days(10)));
    assert!(c
        .ent
        .clore_abonnement_for_actor(
            c.etab,
            c.direction,
            "direction",
            a1.id,
            c.jour + Duration::days(10)
        )
        .await
        .is_err());
    let apres = AbonnerBody {
        du: c.jour + Duration::days(11),
        ..ab
    };
    c.ent
        .abonner_for_actor(c.etab, c.direction, "direction", l.id, &apres)
        .await
        .unwrap();
    // Droits : l'accueil lit, ne gère pas.
    let accueil = compte(&c.ent, c.etab, "accueil").await;
    assert_eq!(
        c.ent
            .lignes_for_actor(c.etab, accueil, "accueil")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(c
        .ent
        .abonner_for_actor(c.etab, accueil, "accueil", l.id, &apres)
        .await
        .is_err());
}

#[tokio::test]
async fn import_apercu_puis_application_avec_refus_codes() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let l = ligne(&c).await;
    let (e1, e2) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    let li = |code: &str, e: Uuid, m: i16, d: i16| LigneImportBody {
        ligne_code: code.into(),
        eleve_id: e,
        ordre_montee: m,
        ordre_descente: d,
        jours: None,
        du: c.jour,
        au: None,
    };
    let b = |apercu: bool| ImporterBody {
        apercu,
        lignes: vec![
            li(&l.code, e1, 1, 3),
            li("inconnue", e2, 1, 3),
            li(&l.code, e2, 1, 9),
            li(&l.code, e1, 2, 3),
            li(&l.code, Uuid::new_v4(), 1, 3),
        ],
    };
    let r = c
        .ent
        .importer_abonnements_for_actor(c.etab, c.direction, "direction", &b(true))
        .await
        .unwrap();
    assert!(!r.applique);
    assert_eq!((r.acceptees, r.refusees), (1, 4));
    let refus: Vec<_> = r.lignes.iter().map(|x| x.refus.clone()).collect();
    assert_eq!(
        refus,
        vec![
            None,
            Some("ligne_inconnue".into()),
            Some("arret_inconnu".into()),
            Some("chevauchement".into()),
            Some("eleve_inconnu".into())
        ]
    );
    // L'aperçu n'a rien écrit.
    assert_eq!(
        c.ent
            .lignes_for_actor(c.etab, c.direction, "direction")
            .await
            .unwrap()[0]
            .abonnes,
        0
    );
    let r = c
        .ent
        .importer_abonnements_for_actor(c.etab, c.direction, "direction", &b(false))
        .await
        .unwrap();
    assert!(r.applique);
    assert_eq!(r.acceptees, 1);
    assert_eq!(
        c.ent
            .lignes_for_actor(c.etab, c.direction, "direction")
            .await
            .unwrap()[0]
            .abonnes,
        1
    );
    // Import vide refusé.
    assert!(c
        .ent
        .importer_abonnements_for_actor(
            c.etab,
            c.direction,
            "direction",
            &ImporterBody {
                lignes: vec![],
                apercu: true
            }
        )
        .await
        .is_err());
}

#[tokio::test]
async fn cloisonnement_entre_etablissements() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let autre = Uuid::new_v4();
    let dir2 = compte(&c.ent, autre, "direction").await;
    let a = c.activite(None, None, true).await;
    let l = ligne(&c).await;
    assert!(c
        .ent
        .activites_for_actor(autre, dir2, "direction")
        .await
        .unwrap()
        .is_empty());
    assert!(c
        .ent
        .lignes_for_actor(autre, dir2, "direction")
        .await
        .unwrap()
        .is_empty());
    assert!(c
        .ent
        .inscriptions_for_actor(autre, dir2, "direction", a.id)
        .await
        .is_err());
    assert!(c
        .ent
        .qui_monte_for_actor(autre, dir2, "direction", l.id, c.jour, None)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn non_recuperes_signales_une_fois_sauf_depart_marque_et_depart_seul_garde() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(None, None, true).await;
    sqlx::query(
        "UPDATE ent_per_activite SET nature = 'garderie' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(a.id)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    let (e1, e2) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    c.inscrire(a.id, e1, true).await.unwrap();
    c.inscrire(a.id, e2, true).await.unwrap();
    let s = c
        .ent
        .generer_seances_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &GenererSeancesBody {
                du: c.jour,
                au: c.jour,
            },
        )
        .await
        .unwrap();
    let seance = s[0].id;
    let presences = vec![
        LignePresenceBody {
            eleve_id: e1,
            statut: "present".into(),
        },
        LignePresenceBody {
            eleve_id: e2,
            statut: "present".into(),
        },
    ];
    c.ent
        .faire_appel_for_actor(
            c.etab,
            c.direction,
            "direction",
            seance,
            &AppelBody { presences },
        )
        .await
        .unwrap();
    // Sans autorisation de sortie libre, un mineur ne part pas seul ; le car reste possible.
    let seul = c
        .ent
        .marquer_depart_for_actor(
            c.etab,
            c.direction,
            "direction",
            seance,
            &DepartBody {
                eleve_id: e1,
                mode: "seul".into(),
            },
        )
        .await;
    assert!(seul.is_err(), "{seul:?}");
    c.ent
        .marquer_depart_for_actor(
            c.etab,
            c.direction,
            "direction",
            seance,
            &DepartBody {
                eleve_id: e1,
                mode: "car".into(),
            },
        )
        .await
        .unwrap();
    let h = |h: u32| c.jour.and_hms_opt(h, 0, 0).unwrap().and_utc();
    assert_eq!(
        c.ent.signaler_non_recuperes_a(c.etab, h(9)).await.unwrap(),
        0,
        "avant la fin"
    );
    assert_eq!(
        c.ent.signaler_non_recuperes_a(c.etab, h(20)).await.unwrap(),
        1
    );
    assert_eq!(
        c.ent.signaler_non_recuperes_a(c.etab, h(21)).await.unwrap(),
        0,
        "une fois par séance"
    );
    let nb: i16 =
        sqlx::query_scalar("SELECT nb FROM ent_per_non_recupere WHERE etablissement_id = $1")
            .bind(c.etab)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(nb, 1, "le parti en car n'est pas compté");
}

#[tokio::test]
async fn la_famille_annonce_une_absence_avant_la_seance_seulement() {
    let Some((ent, cast)) = crate::tests_evaluations::labo().await else {
        return;
    };
    let (etab, lea, dir) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.direction.user_id,
    );
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let c = Cadre {
        ent,
        etab,
        jour,
        direction: dir,
    };
    let a = c.activite(None, None, true).await;
    c.inscrire(a.id, lea, true).await.unwrap();
    let demain = jour + Duration::days(1);
    let s = c
        .ent
        .generer_seances_for_actor(
            etab,
            dir,
            "direction",
            a.id,
            &GenererSeancesBody {
                du: demain,
                au: demain,
            },
        )
        .await
        .unwrap();
    let parent = cast.parent_lea.user_id;
    let b = AbsenceFamilleBody {
        eleve_id: lea,
        absent: true,
    };
    c.ent
        .absence_famille_for_actor(etab, parent, s[0].id, &b)
        .await
        .unwrap();
    let cal = c
        .ent
        .calendrier_famille_for_actor(etab, parent)
        .await
        .unwrap();
    assert!(cal
        .iter()
        .any(|x| x.seance_id == s[0].id && x.absent_annonce));
    // R-PS36 : l'annonce ne retire pas l'élève des attendus, elle s'affiche avec son auteur.
    c.ent
        .depart_annonce_for_actor(
            etab,
            parent,
            s[0].id,
            &DepartAnnonceBody {
                eleve_id: lea,
                heure: chrono::NaiveTime::from_hms_opt(16, 30, 0),
                avec: Some("sa grand-mère".into()),
                retirer: false,
            },
        )
        .await
        .unwrap();
    let attendus = c
        .ent
        .attendus_seance_for_actor(etab, dir, "direction", s[0].id)
        .await
        .unwrap();
    let ligne = attendus.iter().find(|x| x.eleve_id == lea).unwrap();
    let annonce = ligne.annonce.as_deref().unwrap();
    assert!(annonce.contains("Absence annoncée") && annonce.contains("16:30"));
    // Un autre parent n'a aucune autorité sur cet enfant.
    assert!(c
        .ent
        .absence_famille_for_actor(etab, cast.parent_tom.user_id, s[0].id, &b)
        .await
        .is_err());
    c.ent
        .absence_famille_for_actor(
            etab,
            parent,
            s[0].id,
            &AbsenceFamilleBody {
                eleve_id: lea,
                absent: false,
            },
        )
        .await
        .unwrap();
    let cal = c
        .ent
        .calendrier_famille_for_actor(etab, parent)
        .await
        .unwrap();
    assert!(cal
        .iter()
        .any(|x| x.seance_id == s[0].id && !x.absent_annonce));
}

#[tokio::test]
async fn un_depart_ferme_l_inscription_et_le_car() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(Some(1), Some(5000), true).await;
    let (parti, suivant) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    c.inscrire(a.id, parti, true).await.unwrap();
    assert_eq!(
        c.inscrire(a.id, suivant, true).await.unwrap().etat,
        "attente"
    );
    let l = ligne(&c).await;
    let ab = AbonnerBody {
        eleve_id: parti,
        arret_montee_id: l.arrets[0].id,
        arret_descente_id: l.arrets[2].id,
        jours: None,
        du: c.jour - Duration::days(3),
        au: None,
    };
    c.ent
        .abonner_for_actor(c.etab, c.direction, "direction", l.id, &ab)
        .await
        .unwrap();
    assert_eq!(
        c.ent
            .periscolaire_clore_departs_for_etab(c.etab)
            .await
            .unwrap(),
        0
    );
    sqlx::query("UPDATE ent_eleve SET date_sortie = $2 WHERE id = $1")
        .bind(parti)
        .bind(c.jour)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        c.ent
            .periscolaire_clore_departs_for_etab(c.etab)
            .await
            .unwrap(),
        2
    );
    let v = c
        .ent
        .inscriptions_for_actor(c.etab, c.direction, "direction", a.id)
        .await
        .unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!((v[0].eleve_id, v[0].etat.as_str()), (suivant, "inscrit"));
    assert_eq!(
        c.ent
            .periscolaire_clore_departs_for_etab(c.etab)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn modifier_une_activite_annule_les_seances_hors_des_jours() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(Some(5), None, true).await;
    c.inscrire(a.id, eleve(&c.ent, c.etab).await, true)
        .await
        .unwrap();
    let demain = c.jour + Duration::days(1);
    c.ent
        .generer_seances_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &GenererSeancesBody {
                du: demain,
                au: demain,
            },
        )
        .await
        .unwrap();
    let autre = (chrono::Datelike::weekday(&demain).number_from_monday() % 7 + 1) as i16;
    let mut b = CreerActiviteBody {
        code: a.code.clone(),
        libelle: "Échecs avancés".into(),
        nature: a.nature.clone(),
        site_id: None,
        responsable_agent_id: None,
        places: Some(5),
        jours: vec![autre],
        heure_debut: a.heure_debut,
        heure_fin: a.heure_fin,
        du: a.du,
        au: a.au,
        tarif_centimes: Some(100),
    };
    let m = c
        .ent
        .modifier_activite_for_actor(c.etab, c.direction, "direction", a.id, &b)
        .await
        .unwrap();
    assert_eq!(m.libelle, "Échecs avancés");
    let s = c
        .ent
        .seances_for_actor(c.etab, c.direction, "direction", a.id)
        .await
        .unwrap();
    assert_eq!(s[0].etat, "annulee");
    // Moins de places que d'inscrits : refusé. Un compte sans droit : refusé.
    b.places = Some(1);
    let autre_eleve = eleve(&c.ent, c.etab).await;
    c.inscrire(a.id, autre_eleve, true).await.unwrap();
    assert!(c
        .ent
        .modifier_activite_for_actor(c.etab, c.direction, "direction", a.id, &b)
        .await
        .is_err());
    let accueil = compte(&c.ent, c.etab, "accueil").await;
    b.places = Some(5);
    assert!(c
        .ent
        .modifier_activite_for_actor(c.etab, accueil, "accueil", a.id, &b)
        .await
        .is_err());
}

#[tokio::test]
async fn un_eleve_non_monte_est_signale_une_fois() {
    let Some((ent, cast)) = crate::tests_evaluations::labo().await else {
        return;
    };
    let (etab, lea, dir) = (
        cast.etablissement_id,
        cast.eleve_lea_id,
        cast.direction.user_id,
    );
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let c = Cadre {
        ent,
        etab,
        jour,
        direction: dir,
    };
    let l = ligne(&c).await;
    let ab = AbonnerBody {
        eleve_id: lea,
        arret_montee_id: l.arrets[0].id,
        arret_descente_id: l.arrets[2].id,
        jours: Some(vec![1, 2, 3, 4, 5, 6, 7]),
        du: jour,
        au: None,
    };
    let a = c
        .ent
        .abonner_for_actor(etab, dir, "direction", l.id, &ab)
        .await
        .unwrap();
    let b = NonMonteBody {
        sens: "matin".into(),
    };
    c.ent
        .signaler_non_monte_for_actor(etab, dir, "direction", a.id, &b)
        .await
        .unwrap();
    assert!(c
        .ent
        .signaler_non_monte_for_actor(etab, dir, "direction", a.id, &b)
        .await
        .is_err());
    assert!(c
        .ent
        .signaler_non_monte_for_actor(etab, cast.parent_lea.user_id, "parent", a.id, &b)
        .await
        .is_err());
    // La page « état des transports du jour » est ouverte aux parents, pas aux autres comptes.
    c.ent
        .avis_transport_for_actor(
            etab,
            dir,
            "direction",
            l.id,
            &AvisTransportBody {
                nature: "greve".into(),
                jour: None,
                retard_minutes: None,
                arret_id: None,
            },
        )
        .await
        .unwrap();
    let etat = c
        .ent
        .etat_transports_famille_for_actor(etab, cast.parent_tom.user_id)
        .await
        .unwrap();
    assert!(etat
        .iter()
        .any(|x| x.ligne_libelle == "Ligne 12" && x.nature == "greve"));
    assert!(c
        .ent
        .etat_transports_famille_for_actor(etab, dir)
        .await
        .is_err());
}

#[tokio::test]
async fn la_purge_demande_une_regle_validee_et_la_base_refuse_la_suppression_hors_purge() {
    use ent_auth::{Action, Portee};
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let l = ligne(&c).await;
    let e = eleve(&c.ent, c.etab).await;
    let ab = AbonnerBody {
        eleve_id: e,
        arret_montee_id: l.arrets[0].id,
        arret_descente_id: l.arrets[2].id,
        jours: None,
        du: c.jour,
        au: None,
    };
    let a = c
        .ent
        .abonner_for_actor(c.etab, c.direction, "direction", l.id, &ab)
        .await
        .unwrap();
    c.ent
        .clore_abonnement_for_actor(c.etab, c.direction, "direction", a.id, c.jour)
        .await
        .unwrap();
    let admin = compte(&c.ent, c.etab, "admin").await;
    let dpo = compte(&c.ent, c.etab, "personnel").await;
    let droit = |action| crate::droits_repo::Droit {
        action,
        portee: Portee::Etablissement,
        cibles: vec![],
    };
    let saisie = crate::droits_repo::RoleSaisie {
        nom: "DPO périscolaire".into(),
        description: None,
        modele: None,
        droits: vec![
            droit(Action::ConservationReglesValider),
            droit(Action::ConservationLotsValider),
        ],
    };
    let role = c
        .ent
        .creer_role_for_actor(c.etab, admin, "admin", saisie)
        .await
        .unwrap();
    c.ent
        .attribuer_role_for_actor(c.etab, admin, "admin", role.id, dpo, None)
        .await
        .unwrap();
    let plus_tard = chrono::Utc::now() + Duration::days(365 * 10);
    // Sans règle validée : rien à purger, et le geste est refusé.
    let v = c
        .ent
        .periscolaire_purges_apercu_a(c.etab, dpo, "personnel", plus_tard)
        .await
        .unwrap();
    assert_eq!(v.len(), 5);
    assert!(v.iter().all(|x| x.jusqu_au.is_none() && x.lignes == 0));
    assert!(c
        .ent
        .periscolaire_purger_a(c.etab, dpo, "personnel", "transports", plus_tard)
        .await
        .is_err());
    c.ent
        .charger_catalogue_conservation(c.etab, c.direction, "direction")
        .await
        .unwrap();
    c.ent
        .valider_regle_conservation(c.etab, dpo, "personnel", "vie.pratique")
        .await
        .unwrap();
    // Hors purge, la base refuse toute suppression ; la direction n'a pas le droit de purger.
    assert!(
        sqlx::query("DELETE FROM ent_transport_abonnement WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
    assert!(c
        .ent
        .periscolaire_purger_a(c.etab, c.direction, "direction", "transports", plus_tard)
        .await
        .is_err());
    let fait = c
        .ent
        .periscolaire_purger_a(c.etab, dpo, "personnel", "transports", plus_tard)
        .await
        .unwrap();
    assert_eq!(fait.lignes, 1);
    for categorie in ["presences", "covoiturage"] {
        assert_eq!(
            c.ent
                .periscolaire_purger_a(c.etab, dpo, "personnel", categorie, plus_tard)
                .await
                .unwrap()
                .lignes,
            0
        );
    }
}

#[tokio::test]
async fn capacite_de_securite_bloque_l_appel_sauf_derogation() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite(Some(10), None, true).await;
    let (e1, e2) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    c.inscrire(a.id, e1, true).await.unwrap();
    c.inscrire(a.id, e2, true).await.unwrap();
    sqlx::query("UPDATE ent_per_activite SET eleves_par_encadrant = 1 WHERE id = $1")
        .bind(a.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let s = c
        .ent
        .generer_seances_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &GenererSeancesBody {
                du: c.jour,
                au: c.jour,
            },
        )
        .await
        .unwrap()[0]
        .id;
    let presents = |l: &[Uuid]| AppelBody {
        presences: l
            .iter()
            .map(|e| LignePresenceBody {
                eleve_id: *e,
                statut: "present".into(),
            })
            .collect(),
    };
    assert!(c
        .ent
        .faire_appel_for_actor(c.etab, c.direction, "direction", s, &presents(&[e1, e2]))
        .await
        .is_err());
    let d = c
        .ent
        .deroger_capacite_for_actor(
            c.etab,
            c.direction,
            "direction",
            s,
            &DerogationCapaciteBody {
                motif: "Collègue en route".into(),
            },
        )
        .await
        .unwrap();
    assert!(d.suffisant && d.requis == 2 && d.encadrants == 1);
    c.ent
        .faire_appel_for_actor(c.etab, c.direction, "direction", s, &presents(&[e1, e2]))
        .await
        .unwrap();
}
