//! Socle 43, lots P1 à P3 et T1 : famille, appel de l'assiduité, facturation, attestation, avis de transport.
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
    let email = format!("p43s-{role}-{}@ent.local", Uuid::new_v4().simple());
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

/// Un compte parent lié à l'élève avec autorité parentale.
pub(crate) async fn parent_de(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let user = compte(ent, etab, "parent").await;
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, user_id, source) VALUES ($1,$2,'Parent',$3,'saisie')")
        .bind(personne).bind(etab).bind(user).execute(ent.pool_verif()).await.expect("personne du parent");
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id, lien, autorite_parentale) VALUES ($1, $2, $3, $4, $5, 'parent', true)")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(user).bind(personne).execute(ent.pool_verif()).await.unwrap();
    user
}

async fn notifs(ent: &PgEnt, etab: Uuid, user: Uuid, kind: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = $3")
        .bind(etab).bind(user).bind(kind).fetch_one(ent.pool_verif()).await.unwrap()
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
    async fn activite(&self, nature: &str, places: Option<i16>, tarif: Option<i32>) -> ActiviteDto {
        let b = CreerActiviteBody {
            code: format!("a_{}", &Uuid::new_v4().simple().to_string()[..8]),
            libelle: "Étude du soir".into(),
            nature: nature.into(),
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
    async fn seances(&self, a: Uuid, du: i64, au: i64) -> Vec<SeanceDto> {
        let b = GenererSeancesBody {
            du: self.jour + Duration::days(du),
            au: self.jour + Duration::days(au),
        };
        self.ent
            .generer_seances_for_actor(self.etab, self.direction, "direction", a, &b)
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn famille_inscrit_son_enfant_liste_d_attente_promotion_avis_et_calendrier() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite("club", Some(1), None).await;
    let (e1, e2) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    let (p1, p2) = (
        parent_de(&c.ent, c.etab, e1).await,
        parent_de(&c.ent, c.etab, e2).await,
    );
    // La famille voit l'activité pour son enfant seulement.
    let l = c.ent.activites_famille_for_actor(c.etab, p1).await.unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!((l[0].eleve_id, l[0].inscription_etat.clone()), (e1, None));
    assert_eq!(l[0].eleve_libelle, "Prenom Nom");
    // Elle ne peut pas inscrire l'enfant d'un autre (404 uniforme).
    assert!(c
        .ent
        .demander_inscription_famille_for_actor(
            c.etab,
            p2,
            a.id,
            &DemandeInscriptionBody { eleve_id: e1 }
        )
        .await
        .is_err());
    // Sa demande vaut autorisation : place attribuée ; l'autre famille rejoint la liste d'attente.
    let i1 = c
        .ent
        .demander_inscription_famille_for_actor(
            c.etab,
            p1,
            a.id,
            &DemandeInscriptionBody { eleve_id: e1 },
        )
        .await
        .unwrap();
    assert_eq!(i1.etat, "inscrit");
    let i2 = c
        .ent
        .demander_inscription_famille_for_actor(
            c.etab,
            p2,
            a.id,
            &DemandeInscriptionBody { eleve_id: e2 },
        )
        .await
        .unwrap();
    assert_eq!((i2.etat.as_str(), i2.rang_attente), ("attente", Some(1)));
    // Une famille ne retire que ses propres inscriptions.
    assert!(c
        .ent
        .retirer_inscription_famille_for_actor(c.etab, p2, i1.id)
        .await
        .is_err());
    // Le retrait de la première famille promeut la seconde, qui est prévenue.
    let r = c
        .ent
        .retirer_inscription_famille_for_actor(c.etab, p1, i1.id)
        .await
        .unwrap();
    assert_eq!((r.etat.as_str(), r.promue.clone()), ("retire", vec![i2.id]));
    assert_eq!(
        notifs(&c.ent, c.etab, p2, "periscolaire.place_attribuee").await,
        1
    );
    assert_eq!(
        notifs(&c.ent, c.etab, p1, "periscolaire.place_attribuee").await,
        0
    );
    // Calendrier : séances à venir de l'enfant inscrit ; l'annulation prévient la famille et se voit au calendrier.
    let s = c.seances(a.id, 1, 3).await;
    let cal = c
        .ent
        .calendrier_famille_for_actor(c.etab, p2)
        .await
        .unwrap();
    assert_eq!(cal.len(), 3);
    assert!(c
        .ent
        .calendrier_famille_for_actor(c.etab, p1)
        .await
        .unwrap()
        .is_empty());
    let demain = s
        .iter()
        .find(|x| x.jour == c.jour + Duration::days(1))
        .unwrap()
        .id;
    c.ent
        .annuler_seance_activite_for_actor(
            c.etab,
            c.direction,
            "direction",
            demain,
            &AnnulerSeanceBody {
                motif: "meteo".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        notifs(&c.ent, c.etab, p2, "periscolaire.seance_annulee").await,
        1
    );
    let cal = c
        .ent
        .calendrier_famille_for_actor(c.etab, p2)
        .await
        .unwrap();
    assert_eq!(cal.iter().filter(|x| x.etat == "annulee").count(), 1);
}

#[tokio::test]
async fn appel_dans_l_assiduite_pour_une_etude_seulement() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let cpe = compte(&c.ent, c.etab, "cpe").await;
    c.ent
        .definir_activite_appelee_for_actor(c.etab, c.direction, "direction", "etude", true)
        .await
        .unwrap();
    let etude = c.activite("etude", Some(10), None).await;
    let club = c.activite("club", Some(10), None).await;
    let e = eleve(&c.ent, c.etab).await;
    for a in [&etude, &club] {
        c.ent
            .inscrire_for_actor(
                c.etab,
                c.direction,
                "direction",
                a.id,
                &InscrireBody {
                    eleve_id: e,
                    autorisee_le: Some(c.jour),
                    autorisation_source: Some("famille".into()),
                },
            )
            .await
            .unwrap();
    }
    let s_etude = c.seances(etude.id, 0, 0).await[0].id;
    let s_club = c.seances(club.id, 0, 0).await[0].id;
    // Un club garde la présence du périscolaire ; une étude s'appelle dans l'assiduité.
    assert!(c
        .ent
        .ouvrir_appel_assiduite_for_actor(c.etab, cpe, "cpe", s_club)
        .await
        .is_err());
    let o = c
        .ent
        .ouvrir_appel_assiduite_for_actor(c.etab, cpe, "cpe", s_etude)
        .await
        .unwrap();
    assert!(!o.deja_ouvert);
    let o2 = c
        .ent
        .ouvrir_appel_assiduite_for_actor(c.etab, cpe, "cpe", s_etude)
        .await
        .unwrap();
    assert_eq!((o2.appel_id, o2.deja_ouvert), (o.appel_id, true));
    // La présence propre est refusée une fois l'appel d'assiduité ouvert.
    let r = c
        .ent
        .faire_appel_for_actor(
            c.etab,
            c.direction,
            "direction",
            s_etude,
            &AppelBody { presences: vec![] },
        )
        .await;
    assert!(r.is_err());
    // Un compte sans droit d'appel n'ouvre rien.
    let prof = compte(&c.ent, c.etab, "accueil").await;
    let autre = c.activite("etude", None, None).await;
    c.ent
        .inscrire_for_actor(
            c.etab,
            c.direction,
            "direction",
            autre.id,
            &InscrireBody {
                eleve_id: e,
                autorisee_le: Some(c.jour),
                autorisation_source: Some("famille".into()),
            },
        )
        .await
        .unwrap();
    let s_autre = c.seances(autre.id, 0, 0).await[0].id;
    assert!(c
        .ent
        .ouvrir_appel_assiduite_for_actor(c.etab, prof, "accueil", s_autre)
        .await
        .is_err());
}

#[tokio::test]
async fn attestation_compte_les_presences_par_activite() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite("club", None, None).await;
    let e = eleve(&c.ent, c.etab).await;
    c.ent
        .inscrire_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &InscrireBody {
                eleve_id: e,
                autorisee_le: Some(c.jour),
                autorisation_source: Some("famille".into()),
            },
        )
        .await
        .unwrap();
    let s = c.seances(a.id, -2, -1).await;
    for (i, st) in ["present", "absent"].iter().enumerate() {
        c.ent
            .faire_appel_for_actor(
                c.etab,
                c.direction,
                "direction",
                s[i].id,
                &AppelBody {
                    presences: vec![LignePresenceBody {
                        eleve_id: e,
                        statut: (*st).into(),
                    }],
                },
            )
            .await
            .unwrap();
    }
    let at = c
        .ent
        .attestation_presence_for_actor(
            c.etab,
            c.direction,
            "direction",
            e,
            c.jour - Duration::days(5),
            c.jour,
        )
        .await
        .unwrap();
    assert_eq!(at.eleve_libelle, "Prenom Nom");
    let x = &at.activites[0];
    assert_eq!(
        (x.seances_tenues, x.presences, x.absences, x.excuses),
        (2, 1, 1, 0)
    );
    assert!(c
        .ent
        .attestation_presence_for_actor(
            c.etab,
            c.direction,
            "direction",
            e,
            c.jour,
            c.jour - Duration::days(1)
        )
        .await
        .is_err());
    assert!(c
        .ent
        .attestation_presence_for_actor(
            c.etab,
            c.direction,
            "direction",
            Uuid::new_v4(),
            c.jour - Duration::days(5),
            c.jour
        )
        .await
        .is_err());
}

#[tokio::test]
async fn avis_de_transport_previent_les_familles_une_fois() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let arrets = vec![
        ArretBody {
            ordre: 1,
            libelle: "Mairie".into(),
            heure_matin: None,
            heure_soir: None,
        },
        ArretBody {
            ordre: 2,
            libelle: "Collège".into(),
            heure_matin: None,
            heure_soir: None,
        },
    ];
    let l = c
        .ent
        .creer_ligne_for_actor(
            c.etab,
            c.direction,
            "direction",
            &CreerLigneBody {
                code: "l12".into(),
                libelle: "Ligne 12".into(),
                organisateur: "region".into(),
                arrets,
            },
        )
        .await
        .unwrap();
    let (e1, e2) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    let (p1, p2) = (
        parent_de(&c.ent, c.etab, e1).await,
        parent_de(&c.ent, c.etab, e2).await,
    );
    for e in [e1, e2] {
        c.ent
            .abonner_for_actor(
                c.etab,
                c.direction,
                "direction",
                l.id,
                &AbonnerBody {
                    eleve_id: e,
                    arret_montee_id: l.arrets[0].id,
                    arret_descente_id: l.arrets[1].id,
                    jours: Some(vec![1, 2, 3, 4, 5, 6, 7]),
                    du: c.jour,
                    au: None,
                },
            )
            .await
            .unwrap();
    }
    let avis = |nature: &str, minutes: Option<i16>, jour: Option<NaiveDate>| AvisTransportBody {
        nature: nature.into(),
        jour,
        retard_minutes: minutes,
        arret_id: None,
    };
    // Les minutes accompagnent le retard, et lui seul ; nature connue.
    assert!(c
        .ent
        .avis_transport_for_actor(
            c.etab,
            c.direction,
            "direction",
            l.id,
            &avis("retard", None, None)
        )
        .await
        .is_err());
    assert!(c
        .ent
        .avis_transport_for_actor(
            c.etab,
            c.direction,
            "direction",
            l.id,
            &avis("greve", Some(5), None)
        )
        .await
        .is_err());
    assert!(c
        .ent
        .avis_transport_for_actor(
            c.etab,
            c.direction,
            "direction",
            l.id,
            &avis("ovni", None, None)
        )
        .await
        .is_err());
    // Un jour passé est refusé.
    assert!(c
        .ent
        .avis_transport_for_actor(
            c.etab,
            c.direction,
            "direction",
            l.id,
            &avis("greve", None, Some(c.jour - Duration::days(1)))
        )
        .await
        .is_err());
    let r = c
        .ent
        .avis_transport_for_actor(
            c.etab,
            c.direction,
            "direction",
            l.id,
            &avis("retard", Some(15), None),
        )
        .await
        .unwrap();
    assert_eq!((r.familles_prevenues, r.retard_minutes), (2, Some(15)));
    let pert = c
        .ent
        .perturbations_transport_for_actor(c.etab, c.direction, "direction", None)
        .await
        .unwrap();
    assert_eq!(
        (
            pert.len(),
            pert[0].eleves_concernes,
            pert[0].nature.as_str()
        ),
        (1, 2, "retard")
    );
    assert_eq!(notifs(&c.ent, c.etab, p1, "transport.avis").await, 1);
    assert_eq!(notifs(&c.ent, c.etab, p2, "transport.avis").await, 1);
    // Avis identique le même jour : refusé (pas de doublon) ; un retard aggravé ou une autre nature passe.
    assert!(c
        .ent
        .avis_transport_for_actor(
            c.etab,
            c.direction,
            "direction",
            l.id,
            &avis("retard", Some(15), None)
        )
        .await
        .is_err());
    c.ent
        .avis_transport_for_actor(
            c.etab,
            c.direction,
            "direction",
            l.id,
            &avis("intemperies", None, None),
        )
        .await
        .unwrap();
    // Un avis envoyé ne se modifie pas.
    let e = sqlx::query("UPDATE ent_transport_avis SET nature = 'greve' WHERE id = $1")
        .bind(r.id)
        .execute(c.ent.pool_verif())
        .await;
    assert!(e.is_err());
    // Droit : un professeur n'envoie pas d'avis ; l'accueil non plus (lecture seule).
    let prof = compte(&c.ent, c.etab, "prof").await;
    assert!(c
        .ent
        .avis_transport_for_actor(c.etab, prof, "prof", l.id, &avis("greve", None, None))
        .await
        .is_err());
}

#[tokio::test]
async fn remise_en_fin_de_garderie_personne_habilitee_sans_interdiction() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite("garderie", None, None).await;
    let e = eleve(&c.ent, c.etab).await;
    c.ent
        .inscrire_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &InscrireBody {
                eleve_id: e,
                autorisee_le: Some(c.jour),
                autorisation_source: Some("famille".into()),
            },
        )
        .await
        .unwrap();
    let s = c.seances(a.id, 0, 0).await;
    let parent = parent_de(&c.ent, c.etab, e).await;
    let personne: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(c.etab)
    .bind(parent)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    // Le parent titulaire peut reprendre l'enfant ; un inconnu non.
    let h = c
        .ent
        .personnes_habilitees_remise_for_actor(c.etab, c.direction, "direction", s[0].id, e)
        .await
        .unwrap();
    assert_eq!(
        h.iter().map(|x| x.personne_id).collect::<Vec<_>>(),
        vec![personne]
    );
    let inconnu = RemiseBody {
        eleve_id: e,
        personne_id: Uuid::new_v4(),
    };
    assert!(c
        .ent
        .remettre_eleve_for_actor(c.etab, c.direction, "direction", s[0].id, &inconnu)
        .await
        .is_err());
    // Une interdiction de remise écarte la personne : plus personne n'est habilité et la remise est refusée.
    sqlx::query("INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
                 VALUES ($1,$2,$3,$4,ARRAY['remise'],'decision_justice','Ne pas remettre',$5,$6)")
        .bind(Uuid::new_v4()).bind(c.etab).bind(e).bind(personne).bind(c.jour).bind(c.direction).execute(c.ent.pool_verif()).await.unwrap();
    assert!(c
        .ent
        .personnes_habilitees_remise_for_actor(c.etab, c.direction, "direction", s[0].id, e)
        .await
        .unwrap()
        .is_empty());
    let b = RemiseBody {
        eleve_id: e,
        personne_id: personne,
    };
    assert!(c
        .ent
        .remettre_eleve_for_actor(c.etab, c.direction, "direction", s[0].id, &b)
        .await
        .is_err());
    // Levée : la remise passe, une seule fois, et le fait est figé.
    sqlx::query("UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = $2 WHERE etablissement_id = $1").bind(c.etab).bind(c.direction).execute(c.ent.pool_verif()).await.unwrap();
    let r = c
        .ent
        .remettre_eleve_for_actor(c.etab, c.direction, "direction", s[0].id, &b)
        .await
        .unwrap();
    assert_eq!(r.personne_id, personne);
    assert!(c
        .ent
        .remettre_eleve_for_actor(c.etab, c.direction, "direction", s[0].id, &b)
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_per_remise WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
}

#[test]
fn attestation_pdf_ne_contient_que_des_chiffres() {
    let a = AttestationDto {
        eleve_id: Uuid::nil(),
        eleve_libelle: "Léa Martin".into(),
        du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
        au: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        activites: vec![AttestationActiviteDto {
            activite_libelle: "Étude".into(),
            nature: "etude".into(),
            seances_tenues: 10,
            presences: 8,
            absences: 1,
            excuses: 1,
        }],
    };
    let l = crate::periscolaire_suites::lignes_attestation(&a).join("\n");
    assert!(l.contains("Étude : 10 séance(s) tenue(s), 8 présence(s), 1 absence(s), 1 excusée(s)."));
    assert!(l.contains("du 01/09/2026 au 01/12/2026"));
    assert!(crate::periscolaire_suites::pdf_attestation(&a).starts_with(b"%PDF"));
}

#[tokio::test]
async fn facturation_de_bout_en_bout_une_ligne_par_inscription_une_seule_fois() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    // Établissement antérieur à la qualification des articles (valeur transitoire).
    sqlx::query("INSERT INTO ent_fin_parametres (etablissement_id, exiger_qualification_articles) VALUES ($1, false) ON CONFLICT (etablissement_id) DO UPDATE SET exiger_qualification_articles = false")
        .bind(c.etab).execute(c.ent.pool_verif()).await.unwrap();
    let a = c.activite("club", None, Some(1500)).await;
    let (avec_payeur, sans_payeur) = (eleve(&c.ent, c.etab).await, eleve(&c.ent, c.etab).await);
    for e in [avec_payeur, sans_payeur] {
        c.ent
            .inscrire_for_actor(
                c.etab,
                c.direction,
                "direction",
                a.id,
                &InscrireBody {
                    eleve_id: e,
                    autorisee_le: Some(c.jour),
                    autorisation_source: Some("famille".into()),
                },
            )
            .await
            .unwrap();
    }
    // Un seul élève a un foyer payeur.
    let payeur = compte(&c.ent, c.etab, "parent").await;
    let foyer = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, 'Foyer 43')",
    )
    .bind(foyer)
    .bind(c.etab)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, est_payeur, part_paiement) VALUES ($1,$2,$3,$4,$5,'mere',true,100)")
        .bind(Uuid::new_v4()).bind(c.etab).bind(avec_payeur).bind(payeur).bind(foyer).execute(c.ent.pool_verif()).await.unwrap();
    let article = c
        .ent
        .enregistrer_article_for_actor(
            c.etab,
            c.direction,
            "direction",
            None,
            &ent_types::finances::ArticleBody {
                code: "PERISCO".into(),
                libelle: "Périscolaire".into(),
                categorie: "activite".into(),
                compte_produit: None,
                actif: None,
            },
        )
        .await
        .unwrap();
    let b = FacturerPeriscolaireBody {
        article_id: article.id,
    };
    let r = c
        .ent
        .facturer_periscolaire_for_actor(c.etab, c.direction, "direction", &b)
        .await
        .unwrap();
    assert_eq!((r.facturees, r.refusees.len()), (1, 1), "{r:?}");
    assert_eq!(r.refusees[0].code, "payeur_manquant");
    // Rejouer ne refacture rien : la ligne facturée est consommée, la ligne refusée reste en attente.
    let r2 = c
        .ent
        .facturer_periscolaire_for_actor(c.etab, c.direction, "direction", &b)
        .await
        .unwrap();
    assert_eq!((r2.facturees, r2.refusees.len()), (0, 1));
    let reste: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_per_a_facturer WHERE etablissement_id = $1 AND consomme_le IS NULL").bind(c.etab).fetch_one(c.ent.pool_verif()).await.unwrap();
    assert_eq!(reste, 1);
    // Un compte sans droit de facturation est refusé.
    let prof = compte(&c.ent, c.etab, "prof").await;
    assert!(c
        .ent
        .facturer_periscolaire_for_actor(c.etab, prof, "prof", &b)
        .await
        .is_err());
}

#[tokio::test]
async fn suppleance_ouvre_l_appel_de_la_seance_seulement() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite("club", None, None).await;
    let e = eleve(&c.ent, c.etab).await;
    c.ent
        .inscrire_for_actor(
            c.etab,
            c.direction,
            "direction",
            a.id,
            &InscrireBody {
                eleve_id: e,
                autorisee_le: Some(c.jour),
                autorisation_source: Some("famille".into()),
            },
        )
        .await
        .unwrap();
    let s = c.seances(a.id, -1, 1).await; // hier, aujourd'hui, demain
    let remplacant = compte(&c.ent, c.etab, "prof").await;
    let agent: Uuid = sqlx::query_scalar("SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id WHERE a.etablissement_id = $1 AND p.user_id = $2")
        .bind(c.etab).bind(remplacant).fetch_one(c.ent.pool_verif()).await.expect("agent du remplaçant");
    let appel = AppelBody {
        presences: vec![LignePresenceBody {
            eleve_id: e,
            statut: "present".into(),
        }],
    };
    // Sans suppléance, le remplaçant n'a pas la main.
    assert!(c
        .ent
        .faire_appel_for_actor(c.etab, remplacant, "prof", s[1].id, &appel)
        .await
        .is_err());
    // Le remplaçant ne se pose pas lui-même ; la gestion pose le suppléant sur la séance du jour.
    assert!(c
        .ent
        .poser_suppleant_for_actor(
            c.etab,
            remplacant,
            "prof",
            s[1].id,
            &PoserSuppleantBody {
                agent_id: Some(agent)
            }
        )
        .await
        .is_err());
    let posee = c
        .ent
        .poser_suppleant_for_actor(
            c.etab,
            c.direction,
            "direction",
            s[1].id,
            &PoserSuppleantBody {
                agent_id: Some(agent),
            },
        )
        .await
        .unwrap();
    assert_eq!(posee.suppleant_agent_id, Some(agent));
    // Séance passée : refus ; agent inconnu : refus.
    assert!(c
        .ent
        .poser_suppleant_for_actor(
            c.etab,
            c.direction,
            "direction",
            s[0].id,
            &PoserSuppleantBody {
                agent_id: Some(agent)
            }
        )
        .await
        .is_err());
    assert!(c
        .ent
        .poser_suppleant_for_actor(
            c.etab,
            c.direction,
            "direction",
            s[2].id,
            &PoserSuppleantBody {
                agent_id: Some(Uuid::new_v4())
            }
        )
        .await
        .is_err());
    // Le suppléant fait l'appel de la séance du jour, pas celui d'une autre séance.
    c.ent
        .faire_appel_for_actor(c.etab, remplacant, "prof", s[1].id, &appel)
        .await
        .expect("appel par le suppléant");
    assert!(c
        .ent
        .faire_appel_for_actor(c.etab, remplacant, "prof", s[0].id, &appel)
        .await
        .is_err());
    // Retrait de la suppléance.
    let r = c
        .ent
        .poser_suppleant_for_actor(
            c.etab,
            c.direction,
            "direction",
            s[2].id,
            &PoserSuppleantBody { agent_id: None },
        )
        .await
        .unwrap();
    assert_eq!(r.suppleant_agent_id, None);
}

/// Annuler une activité ne laisse ni ligne facturable ni séance « prévue » au calendrier, et prévient la famille.
#[tokio::test]
async fn annuler_une_activite_solde_les_lignes_les_seances_et_previent() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite("club", Some(10), Some(5000)).await;
    let e = eleve(&c.ent, c.etab).await;
    let p = parent_de(&c.ent, c.etab, e).await;
    c.ent
        .demander_inscription_famille_for_actor(
            c.etab,
            p,
            a.id,
            &DemandeInscriptionBody { eleve_id: e },
        )
        .await
        .unwrap();
    c.seances(a.id, 1, 3).await;
    c.ent
        .changer_etat_activite_for_actor(c.etab, c.direction, "direction", a.id, "annulee")
        .await
        .unwrap();
    assert!(c
        .ent
        .calendrier_famille_for_actor(c.etab, p)
        .await
        .unwrap()
        .is_empty());
    assert!(c
        .ent
        .lignes_a_facturer_for_actor(c.etab, c.direction, "direction")
        .await
        .unwrap()
        .iter()
        .all(|l| l.activite_id != a.id));
    assert_eq!(
        notifs(&c.ent, c.etab, p, "periscolaire.activite_annulee").await,
        1
    );
}

/// D-342 : le parent visé par une interdiction, quel qu'en soit l'objet, ne voit plus l'enfant au périscolaire, ne l'inscrit
/// pas et n'est plus prévenu ; l'autre parent, si.
#[tokio::test]
async fn parent_interdit_absent_du_periscolaire() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite("club", None, None).await;
    let e = eleve(&c.ent, c.etab).await;
    let (interdit, autre) = (
        parent_de(&c.ent, c.etab, e).await,
        parent_de(&c.ent, c.etab, e).await,
    );
    c.ent
        .demander_inscription_famille_for_actor(
            c.etab,
            interdit,
            a.id,
            &DemandeInscriptionBody { eleve_id: e },
        )
        .await
        .unwrap();
    let demain = c.seances(a.id, 1, 1).await[0].id;
    assert_eq!(
        c.ent
            .calendrier_famille_for_actor(c.etab, interdit)
            .await
            .unwrap()
            .len(),
        1,
        "témoin"
    );
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         SELECT gen_random_uuid(), $1, $2, personne_id, ARRAY['remise'], 'decision_justice', 'Prévenir', ent_aujourdhui_etab($1), $4
           FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(c.etab).bind(e).bind(interdit).bind(c.direction).execute(c.ent.pool_verif()).await.unwrap();
    assert!(c
        .ent
        .activites_famille_for_actor(c.etab, interdit)
        .await
        .unwrap()
        .is_empty());
    assert!(c
        .ent
        .calendrier_famille_for_actor(c.etab, interdit)
        .await
        .unwrap()
        .is_empty());
    assert!(c
        .ent
        .demander_inscription_famille_for_actor(
            c.etab,
            interdit,
            a.id,
            &DemandeInscriptionBody { eleve_id: e }
        )
        .await
        .is_err());
    c.ent
        .annuler_seance_activite_for_actor(
            c.etab,
            c.direction,
            "direction",
            demain,
            &AnnulerSeanceBody {
                motif: "meteo".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        notifs(&c.ent, c.etab, interdit, "periscolaire.seance_annulee").await,
        0
    );
    assert_eq!(
        notifs(&c.ent, c.etab, autre, "periscolaire.seance_annulee").await,
        1
    );
}

#[tokio::test]
async fn grille_exceptions_liste_proposee_et_hors_cours() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let a = c.activite("garderie", Some(2), None).await;
    let (e1, e2, e3) = (
        eleve(&c.ent, c.etab).await,
        eleve(&c.ent, c.etab).await,
        eleve(&c.ent, c.etab).await,
    );
    let mut inscriptions = Vec::new();
    for e in [e1, e2] {
        let i = c
            .ent
            .inscrire_for_actor(
                c.etab,
                c.direction,
                "direction",
                a.id,
                &InscrireBody {
                    eleve_id: e,
                    autorisee_le: Some(c.jour),
                    autorisation_source: Some("famille".into()),
                },
            )
            .await
            .unwrap();
        inscriptions.push(i.id);
    }
    // e2 ne reste pas le jour de la semaine d'aujourd'hui.
    let wd = chrono::Datelike::weekday(&c.jour).number_from_monday() as i16;
    let autres: Vec<i16> = (1..=7).filter(|j| *j != wd).collect();
    let g = c
        .ent
        .poser_grille_soir_for_actor(
            c.etab,
            c.direction,
            "direction",
            inscriptions[1],
            &PoserGrilleBody { jours: autres },
        )
        .await
        .unwrap();
    assert_eq!(g.jours.len(), 6);
    let s = c.seances(a.id, 0, 0).await[0].id;
    let ids = |l: Vec<AttenduDto>| {
        l.into_iter()
            .map(|x| x.eleve_id)
            .collect::<std::collections::HashSet<_>>()
    };
    assert_eq!(
        ids(c
            .ent
            .attendus_seance_for_actor(c.etab, c.direction, "direction", s)
            .await
            .unwrap()),
        [e1].into()
    );
    // e3, non inscrit, reste exceptionnellement ; les places du soir (2) sont alors prises.
    let ponctuel = |e: Uuid, sens: &str| PoserPonctuelBody {
        eleve_id: e,
        sens: Some(sens.into()),
    };
    let l = c
        .ent
        .poser_ponctuel_for_actor(
            c.etab,
            c.direction,
            "direction",
            s,
            &ponctuel(e3, "present"),
        )
        .await
        .unwrap();
    assert_eq!(ids(l), [e1, e3].into());
    assert!(c
        .ent
        .poser_ponctuel_for_actor(
            c.etab,
            c.direction,
            "direction",
            s,
            &ponctuel(e2, "present")
        )
        .await
        .is_err());
    // L'accueil signale qu'un enfant ne reste pas, mais n'en ajoute pas.
    let accueil = compte(&c.ent, c.etab, "accueil").await;
    assert!(c
        .ent
        .poser_ponctuel_for_actor(c.etab, accueil, "accueil", s, &ponctuel(e2, "present"))
        .await
        .is_err());
    let l = c
        .ent
        .poser_ponctuel_for_actor(c.etab, accueil, "accueil", s, &ponctuel(e1, "absent"))
        .await
        .unwrap();
    assert_eq!(ids(l), [e3].into());
    // Sans statut, seuls les attendus sont notés absents.
    let appel = c
        .ent
        .faire_appel_for_actor(
            c.etab,
            c.direction,
            "direction",
            s,
            &AppelBody { presences: vec![] },
        )
        .await
        .unwrap();
    assert_eq!(
        appel
            .presences
            .iter()
            .map(|p| (p.eleve_id, p.statut.as_str()))
            .collect::<Vec<_>>(),
        vec![(e3, "absent")]
    );
    let t = c
        .ent
        .hors_cours_for_actor(c.etab, accueil, "accueil", None)
        .await
        .unwrap();
    // e2 (hors grille) n'y est pas ; e1 y reste, marqué « ne reste pas ».
    let mut vus: Vec<(Uuid, bool, &str)> = t
        .lignes
        .iter()
        .map(|x| (x.eleve_id, x.ponctuel, x.situation.as_str()))
        .collect();
    vus.sort();
    let mut voulus = vec![(e1, false, "ne_reste_pas"), (e3, true, "absent")];
    voulus.sort();
    assert_eq!(vus, voulus);
    // Sans droit ni activité désignée : rien.
    let parent = compte(&c.ent, c.etab, "parent").await;
    assert!(c
        .ent
        .hors_cours_for_actor(c.etab, parent, "parent", None)
        .await
        .is_err());
}
