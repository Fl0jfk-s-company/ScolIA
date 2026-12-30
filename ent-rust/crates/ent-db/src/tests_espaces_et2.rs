//! Socle 32, lot ET2 — espaces de cours : proposition, ouverture, membres calculés à la date, exclusions, ajouts, archivage,
//! reconduction (`32_BUREAUTIQUE.md` §8, §17.1 ; ETR-100 à ETR-102, ETR-108, ETR-109, ETR-140 à ETR-147 ; R-ET1, R-ET11, R-ET12,
//! R-ET16 ; CET-01 à CET-05). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**. Instants dérivés des dates de
//! l'année du labo : aucun test ne dépend de l'heure réelle.

use super::*;
use crate::espaces::*;
use crate::espaces_cours::{
    repartir, CibleAncree, ModeRepartition, NouveauGroupe, VisibiliteArrivant,
};
use crate::referentiel_repo::CreerService;
use crate::tests_espaces_et0::*;
use crate::tests_formulaires_fo0::classe_4b;
use chrono::{Duration, NaiveDate, TimeZone};
use ent_auth::Role;
use uuid::Uuid;

type Dom = domain_eleve::DomainError;

fn introuvable<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Domain(Dom::NotFound)))
}

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Refus(crate::service::RefusMetier::Conflit, _))
    )
}

fn invalide<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Refus(crate::service::RefusMetier::Invalide, _))
    )
}

struct Monde {
    ent: PgEnt,
    etab: Uuid,
    annee: Uuid,
    classe: Uuid,
    /// Un instant en cours d'année (60 jours après la rentrée), à midi UTC.
    maintenant: chrono::DateTime<chrono::Utc>,
    prof: crate::seed::LaboPersona,
    autre: crate::seed::LaboPersona,
    cpe: crate::seed::LaboPersona,
    direction: crate::seed::LaboPersona,
    p_prof: Uuid,
    p_autre: Uuid,
    p_cpe: Uuid,
    eleves: Vec<crate::seed::LaboEleve>,
    parent: crate::seed::LaboPersona,
}

async fn monde() -> Option<Monde> {
    let (ent, cast) = labo_espaces().await?;
    let etab = cast.etablissement_id;
    let classe = classe_4b(&ent, etab).await;
    let (annee, debut): (Uuid, NaiveDate) = sqlx::query_as(
        "SELECT y.id, y.date_debut FROM ent_classe c JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
          WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(classe)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let j = debut + Duration::days(60);
    let maintenant = chrono::Utc
        .with_ymd_and_hms(
            chrono::Datelike::year(&j),
            chrono::Datelike::month(&j),
            chrono::Datelike::day(&j),
            11,
            0,
            0,
        )
        .unwrap();
    // Le semis date les engagements des agents d'« aujourd'hui » : on les antidate pour que les agents soient actifs à la date de test.
    sqlx::query("UPDATE ent_agent_engagement SET du = DATE '2020-01-01' WHERE etablissement_id = $1 AND du > DATE '2020-01-01'")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (prof, autre, cpe, direction) = (
        cast.profs[0].clone(),
        cast.profs[1].clone(),
        cast.cpe.clone(),
        cast.direction.clone(),
    );
    let p_prof = collegue(&ent, etab, prof.user_id).await;
    let p_autre = collegue(&ent, etab, autre.user_id).await;
    let p_cpe = collegue(&ent, etab, cpe.user_id).await;
    collegue(&ent, etab, direction.user_id).await;
    let (eleves, parent) = (cast.eleves.clone(), cast.parent_lea.clone());
    Some(Monde {
        ent,
        etab,
        annee,
        classe,
        maintenant,
        prof,
        autre,
        cpe,
        direction,
        p_prof,
        p_autre,
        p_cpe,
        eleves,
        parent,
    })
}

/// Un cours neuf (matière unique) de la classe 4B, enseigné par `prof` ; retourne l'identifiant du cours.
async fn cours_de(m: &Monde, prof: Uuid) -> Uuid {
    let code = format!("m{}", &Uuid::new_v4().simple().to_string()[..8]);
    let matiere = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $3)",
    )
    .bind(matiere)
    .bind(m.etab)
    .bind(&code)
    .execute(m.ent.pool_verif())
    .await
    .unwrap();
    let s = m
        .ent
        .referentiel_creer_service(
            Role::Direction.as_str(),
            m.etab,
            CreerService {
                prof_user_id: prof,
                matiere_id: Some(matiere),
                classe_id: Some(m.classe),
                groupe_id: None,
                professeur_principal: false,
            },
        )
        .await
        .unwrap();
    sqlx::query_scalar("SELECT cours_id FROM ent_service_enseignement WHERE id = $1")
        .bind(s.id)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap()
}

/// L'espace proposé du cours (créé par la tâche de proposition).
async fn espace_du_cours(m: &Monde, cours: Uuid) -> Uuid {
    m.ent
        .espaces_proposer_cours(m.etab, m.annee, m.maintenant)
        .await
        .unwrap();
    sqlx::query_scalar(
        "SELECT espace_id FROM ent_espace_ancrage WHERE etablissement_id = $1 AND cours_id = $2",
    )
    .bind(m.etab)
    .bind(cours)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap()
}

/// Les élèves de 4B ont une fiche « personne » (en production : créée à l'activation du compte, lot ET2b).
async fn fiches_eleves(m: &Monde) -> Vec<(Uuid, Uuid)> {
    let eleves: Vec<Uuid> = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_affectation WHERE etablissement_id = $1 AND classe_id = $2 AND date_fin IS NULL ORDER BY eleve_id",
    )
    .bind(m.etab)
    .bind(m.classe)
    .fetch_all(m.ent.pool_verif())
    .await
    .unwrap();
    let mut out = Vec::new();
    for e in eleves {
        let p: Uuid = match sqlx::query_scalar(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(m.etab)
        .bind(e)
        .fetch_optional(m.ent.pool_verif())
        .await
        .unwrap()
        {
            Some(p) => p,
            None => {
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id, source) VALUES ($1, $2, $3, 'Élève', $4, 'saisie')")
                    .bind(id)
                    .bind(m.etab)
                    .bind(format!("Eleve{}", &Uuid::new_v4().simple().to_string()[..6]))
                    .bind(e)
                    .execute(m.ent.pool_verif())
                    .await
                    .unwrap();
                id
            }
        };
        out.push((e, p));
    }
    assert!(!out.is_empty(), "le labo doit avoir des élèves en 4B");
    out
}

/// ETR-100 (CET-02) : un espace proposé par cours, idempotent, aux professeurs ; un cours sans professeur n'en reçoit pas ;
/// les élèves ne sont membres de rien tant que l'espace n'est pas ouvert.
#[tokio::test]
async fn et2_proposition_idempotente_et_professeurs_animateurs() {
    let Some(m) = monde().await else { return };
    let cours = cours_de(&m, m.prof.user_id).await;
    cours_de(&m, m.prof.user_id).await;
    let avis = "SELECT (SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'espaces.propose'),
                       (SELECT count(*) FROM ent_notification_envoi WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'espaces.propose')";
    let avant: (i64, i64) = sqlx::query_as(avis)
        .bind(m.etab)
        .bind(m.prof.user_id)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap();
    let b1 = m
        .ent
        .espaces_proposer_cours(m.etab, m.annee, m.maintenant)
        .await
        .unwrap();
    assert!(b1.proposes >= 2);
    let apres: (i64, i64) = sqlx::query_as(avis)
        .bind(m.etab)
        .bind(m.prof.user_id)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        (apres.0 - avant.0, apres.1 - avant.1),
        (1, 0),
        "un seul avis pour plusieurs cours, sans e-mail ni push"
    );
    let b2 = m
        .ent
        .espaces_proposer_cours(m.etab, m.annee, m.maintenant)
        .await
        .unwrap();
    assert_eq!(b2.proposes, 0, "idempotent : un cours, un espace");
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_espace_ancrage WHERE etablissement_id = $1 AND cours_id = $2",
    )
    .bind(m.etab)
    .bind(cours)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    let espace = espace_du_cours(&m, cours).await;
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_espace WHERE id = $1")
        .bind(espace)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "propose");
    // Le professeur le voit, animateur ; un autre personnel non.
    let r = m.prof.role.as_str();
    let mes = m
        .ent
        .espaces_lister(m.etab, m.prof.user_id, r, m.maintenant)
        .await
        .unwrap();
    let e = mes
        .iter()
        .find(|e| e.id == espace)
        .expect("espace proposé visible du professeur");
    assert_eq!(
        (e.type_espace.as_str(), e.role),
        ("cours", RoleEspace::Animateur)
    );
    assert!(introuvable(
        m.ent
            .espaces_detail(
                m.etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                espace,
                m.maintenant
            )
            .await
    ));
    // Aucun élève n'est membre avant l'ouverture.
    let membres = m
        .ent
        .espaces_cours_membres(m.etab, m.prof.user_id, r, espace, m.maintenant)
        .await
        .unwrap();
    assert!(membres.iter().all(|x| !x.est_eleve));
    assert!(membres
        .iter()
        .any(|x| x.personne_id == m.p_prof && x.origine.as_deref() == Some("calculee")));
}

/// ETR-101, ETR-140, CET-01 : à l'ouverture les élèves du public entrent ; le public suit la structure (un élève qui change de
/// classe sort à la date) ; seul l'animateur voit l'origine ; un non-membre reçoit « introuvable ».
#[tokio::test]
async fn et2_ouverture_membres_calcules_suivent_la_structure() {
    let Some(m) = monde().await else { return };
    let cours = cours_de(&m, m.prof.user_id).await;
    let espace = espace_du_cours(&m, cours).await;
    let eleves = fiches_eleves(&m).await;
    let r = m.prof.role.as_str();
    // Seul un animateur ouvre.
    assert!(introuvable(
        m.ent
            .espaces_cours_ouvrir(
                m.etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                espace,
                None,
                m.maintenant
            )
            .await
    ));
    // Une date après la fin d'année est refusée.
    let trop_tard = m.maintenant.date_naive() + Duration::days(900);
    assert!(invalide(
        m.ent
            .espaces_cours_ouvrir(
                m.etab,
                m.prof.user_id,
                r,
                espace,
                Some(trop_tard),
                m.maintenant
            )
            .await
    ));
    // Ouverture à une date future : les élèves n'entrent pas encore.
    let demain = m.maintenant.date_naive() + Duration::days(1);
    m.ent
        .espaces_cours_ouvrir(
            m.etab,
            m.prof.user_id,
            r,
            espace,
            Some(demain),
            m.maintenant,
        )
        .await
        .unwrap();
    let avant = m
        .ent
        .espaces_cours_membres(m.etab, m.prof.user_id, r, espace, m.maintenant)
        .await
        .unwrap();
    assert!(
        avant.iter().all(|x| !x.est_eleve),
        "pas d'élève avant la date d'ouverture"
    );
    // Le lendemain : tous les élèves du public sont là, contributeurs, jamais animateurs.
    let apres = m
        .ent
        .espaces_cours_membres(
            m.etab,
            m.prof.user_id,
            r,
            espace,
            m.maintenant + Duration::days(1),
        )
        .await
        .unwrap();
    let nb_eleves = apres.iter().filter(|x| x.est_eleve).count();
    assert_eq!(nb_eleves, eleves.len());
    assert!(apres
        .iter()
        .filter(|x| x.est_eleve)
        .all(|x| x.role == RoleEspace::Contributeur));
    // Un élève qui quitte la classe (affectation close la veille) sort de l'espace (CET-01), sans recopie.
    let (sorti, p_sorti) = eleves[0];
    sqlx::query("UPDATE ent_affectation SET date_fin = $3 WHERE etablissement_id = $1 AND eleve_id = $2 AND date_fin IS NULL")
        .bind(m.etab)
        .bind(sorti)
        .bind(m.maintenant.date_naive())
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    let j2 = m.maintenant + Duration::days(2);
    let l = m
        .ent
        .espaces_cours_membres(m.etab, m.prof.user_id, r, espace, j2)
        .await
        .unwrap();
    assert!(
        !l.iter().any(|x| x.personne_id == p_sorti),
        "l'élève qui a quitté la classe n'est plus membre"
    );
    // L'animateur voit l'origine, un co-membre ajouté en lecteur ne la voit pas.
    assert!(l.iter().all(|x| x.origine.is_some()));
    m.ent
        .espaces_cours_membre_ajouter(
            m.etab,
            m.prof.user_id,
            r,
            espace,
            NouveauMembre {
                personne_id: m.p_cpe,
                role: RoleEspace::Lecteur,
            },
            j2,
        )
        .await
        .unwrap();
    let vu_par_lecteur = m
        .ent
        .espaces_cours_membres(m.etab, m.cpe.user_id, m.cpe.role.as_str(), espace, j2)
        .await
        .unwrap();
    assert!(
        vu_par_lecteur.iter().all(|x| x.origine.is_none()),
        "l'origine est réservée aux animateurs"
    );
    let _ = m.p_autre;
}

/// ETR-141 à ETR-143, ETR-145, R-ET12, R-ET16, CET-05 : ajouts nominatifs, exclusion d'un membre calculé, élève jamais animateur,
/// un élève hors de portée du professeur refusé, jamais d'espace sans animateur.
#[tokio::test]
async fn et2_ajouts_exclusions_roles_et_toujours_un_animateur() {
    let Some(m) = monde().await else { return };
    let cours = cours_de(&m, m.prof.user_id).await;
    let espace = espace_du_cours(&m, cours).await;
    let eleves = fiches_eleves(&m).await;
    let r = m.prof.role.as_str();
    let t = m.maintenant;
    m.ent
        .espaces_cours_ouvrir(m.etab, m.prof.user_id, r, espace, Some(t.date_naive()), t)
        .await
        .unwrap();
    // Co-animateur (ETR-145) : un collègue actif ; un élève est refusé comme animateur (ETR-143).
    m.ent
        .espaces_cours_membre_ajouter(
            m.etab,
            m.prof.user_id,
            r,
            espace,
            NouveauMembre {
                personne_id: m.p_autre,
                role: RoleEspace::Animateur,
            },
            t,
        )
        .await
        .unwrap();
    let (_, p_eleve) = eleves[0];
    assert!(invalide(
        m.ent
            .espaces_cours_membre_ajouter(
                m.etab,
                m.prof.user_id,
                r,
                espace,
                NouveauMembre {
                    personne_id: p_eleve,
                    role: RoleEspace::Animateur
                },
                t
            )
            .await
    ));
    // Un élève qui n'est pas en cours chez ce professeur : refus (R-ET12) ; un identifiant inconnu : même message.
    let hors: Uuid = {
        let id = Uuid::new_v4();
        let e: Uuid = sqlx::query_scalar("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id NOT IN (SELECT eleve_id FROM ent_affectation WHERE classe_id = $2 AND date_fin IS NULL) LIMIT 1")
            .bind(m.etab)
            .bind(m.classe)
            .fetch_one(m.ent.pool_verif())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, eleve_id, source) VALUES ($1, $2, 'Hors', $3, 'saisie') ON CONFLICT DO NOTHING")
            .bind(id)
            .bind(m.etab)
            .bind(e)
            .execute(m.ent.pool_verif())
            .await
            .unwrap();
        sqlx::query_scalar(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(m.etab)
        .bind(e)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap()
    };
    assert!(invalide(
        m.ent
            .espaces_cours_membre_ajouter(
                m.etab,
                m.prof.user_id,
                r,
                espace,
                NouveauMembre {
                    personne_id: hors,
                    role: RoleEspace::Lecteur
                },
                t
            )
            .await
    ));
    assert!(invalide(
        m.ent
            .espaces_cours_membre_ajouter(
                m.etab,
                m.prof.user_id,
                r,
                espace,
                NouveauMembre {
                    personne_id: Uuid::new_v4(),
                    role: RoleEspace::Lecteur
                },
                t
            )
            .await
    ));
    // Exclusion d'un élève calculé (ETR-142), motif codé obligatoire ; il n'est plus membre ; la ligne reste (historique).
    assert!(invalide(
        m.ent
            .espaces_cours_membre_retirer(
                m.etab,
                m.prof.user_id,
                r,
                espace,
                p_eleve,
                "Motif libre !",
                t
            )
            .await
    ));
    m.ent
        .espaces_cours_membre_retirer(
            m.etab,
            m.prof.user_id,
            r,
            espace,
            p_eleve,
            "decision_equipe",
            t,
        )
        .await
        .unwrap();
    let l = m
        .ent
        .espaces_cours_membres(m.etab, m.prof.user_id, r, espace, t)
        .await
        .unwrap();
    assert!(!l.iter().any(|x| x.personne_id == p_eleve));
    let n_exclus: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_espace_membre_exclu WHERE espace_id = $1 AND personne_id = $2",
    )
    .bind(espace)
    .bind(p_eleve)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n_exclus, 1);
    // Rôle d'un membre calculé : pas modifiable (il suit la structure) ; d'un membre ajouté : oui.
    assert!(conflit(
        m.ent
            .espaces_cours_membre_role(
                m.etab,
                m.prof.user_id,
                r,
                espace,
                eleves[1].1,
                RoleEspace::Lecteur,
                t
            )
            .await
    ));
    m.ent
        .espaces_cours_membre_role(
            m.etab,
            m.prof.user_id,
            r,
            espace,
            m.p_autre,
            RoleEspace::Contributeur,
            t,
        )
        .await
        .unwrap();
    // Il reste toujours un animateur adulte : exclure le seul animateur calculé est refusé ; avec un co-animateur, c'est permis.
    m.ent
        .espaces_cours_membre_role(
            m.etab,
            m.prof.user_id,
            r,
            espace,
            m.p_autre,
            RoleEspace::Animateur,
            t,
        )
        .await
        .unwrap();
    assert!(
        invalide(
            m.ent
                .espaces_cours_membre_retirer(
                    m.etab,
                    m.prof.user_id,
                    r,
                    espace,
                    m.p_prof,
                    "depart",
                    t
                )
                .await
        ),
        "on ne se retire pas soi-même"
    );
    m.ent
        .espaces_cours_membre_retirer(
            m.etab,
            m.autre.user_id,
            m.autre.role.as_str(),
            espace,
            m.p_prof,
            "depart",
            t,
        )
        .await
        .unwrap();
    assert!(
        introuvable(
            m.ent
                .espaces_cours_membres(m.etab, m.prof.user_id, r, espace, t)
                .await
        ),
        "le professeur exclu n'est plus membre"
    );
    // L'animateur restant ne peut pas se retirer ni rétrograder en laissant l'espace sans animateur.
    assert!(conflit(
        m.ent
            .espaces_cours_membre_role(
                m.etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                espace,
                m.p_autre,
                RoleEspace::Lecteur,
                t
            )
            .await
    ));
    // L'historique des membres (ETR-147) garde les entrées, exclusions et motifs, pour un animateur seulement.
    let h = m
        .ent
        .espaces_cours_historique_membres(m.etab, m.autre.user_id, m.autre.role.as_str(), espace, t)
        .await
        .unwrap();
    assert!(h
        .iter()
        .any(|x| x.action == "membre.exclu" && x.detail.as_deref() == Some("decision_equipe")));
    assert!(introuvable(
        m.ent
            .espaces_cours_historique_membres(m.etab, m.cpe.user_id, m.cpe.role.as_str(), espace, t)
            .await
    ));
}

/// CET-04, ETR-146 : le suppléant est animateur pendant la suppléance et le titulaire garde l'animation ; transfert d'animation.
#[tokio::test]
async fn et2_suppleance_et_transfert_d_animation() {
    let Some(m) = monde().await else { return };
    let cours = cours_de(&m, m.prof.user_id).await;
    let espace = espace_du_cours(&m, cours).await;
    let r = m.prof.role.as_str();
    let t = m.maintenant;
    // Transfert à un collègue : il devient animateur, le titulaire garde l'animation (calculée).
    m.ent
        .espaces_cours_transferer(m.etab, m.prof.user_id, r, espace, m.p_autre, t)
        .await
        .unwrap();
    let l = m
        .ent
        .espaces_cours_membres(m.etab, m.prof.user_id, r, espace, t)
        .await
        .unwrap();
    assert!(l.iter().filter(|x| x.role == RoleEspace::Animateur).count() >= 2);
    assert!(
        conflit(
            m.ent
                .espaces_cours_transferer(m.etab, m.prof.user_id, r, espace, m.p_autre, t)
                .await
        ),
        "déjà animateur"
    );
    // Un non-membre ne transfère rien.
    assert!(introuvable(
        m.ent
            .espaces_cours_transferer(
                m.etab,
                m.cpe.user_id,
                m.cpe.role.as_str(),
                espace,
                m.p_cpe,
                t
            )
            .await
    ));
    // Arrivée d'un élève en cours d'année : réglage de ce qu'il voit.
    m.ent
        .espaces_cours_visibilite_arrivant(
            m.etab,
            m.prof.user_id,
            r,
            espace,
            VisibiliteArrivant::DepuisArrivee,
            t,
        )
        .await
        .unwrap();
    let v: String = sqlx::query_scalar("SELECT visibilite_arrivant FROM ent_espace WHERE id = $1")
        .bind(espace)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(v, "depuis_arrivee");
}

/// ETR-108, ETR-109 : un espace archivé est en lecture seule (aucune écriture de membre, de dossier), garde ses membres de
/// l'année ; la direction le rouvre dans le délai, un non-membre non-direction reçoit « introuvable ».
#[tokio::test]
async fn et2_archivage_lecture_seule_et_reouverture() {
    let Some(m) = monde().await else { return };
    let cours = cours_de(&m, m.prof.user_id).await;
    let espace = espace_du_cours(&m, cours).await;
    let r = m.prof.role.as_str();
    let t = m.maintenant;
    m.ent
        .espaces_cours_ouvrir(m.etab, m.prof.user_id, r, espace, Some(t.date_naive()), t)
        .await
        .unwrap();
    m.ent
        .espaces_dossier_creer(m.etab, m.prof.user_id, r, espace, None, "Chapitre 1", t)
        .await
        .unwrap();
    m.ent
        .espaces_cours_archiver(m.etab, m.prof.user_id, r, espace, t)
        .await
        .unwrap();
    assert!(conflit(
        m.ent
            .espaces_cours_archiver(m.etab, m.prof.user_id, r, espace, t)
            .await
    ));
    assert!(
        conflit(
            m.ent
                .espaces_dossier_creer(m.etab, m.prof.user_id, r, espace, None, "Chapitre 2", t)
                .await
        ),
        "lecture seule"
    );
    assert!(conflit(
        m.ent
            .espaces_cours_membre_ajouter(
                m.etab,
                m.prof.user_id,
                r,
                espace,
                NouveauMembre {
                    personne_id: m.p_cpe,
                    role: RoleEspace::Lecteur
                },
                t
            )
            .await
    ));
    // Après la fin d'année, le professeur reste membre de son espace archivé (calcul borné à la fin d'année).
    let apres_fin: chrono::DateTime<chrono::Utc> = {
        let fin: NaiveDate =
            sqlx::query_scalar("SELECT date_fin FROM ent_annee_scolaire WHERE id = $1")
                .bind(m.annee)
                .fetch_one(m.ent.pool_verif())
                .await
                .unwrap();
        let j = fin + Duration::days(40);
        chrono::Utc
            .with_ymd_and_hms(
                chrono::Datelike::year(&j),
                chrono::Datelike::month(&j),
                chrono::Datelike::day(&j),
                11,
                0,
                0,
            )
            .unwrap()
    };
    let l = m
        .ent
        .espaces_cours_membres(m.etab, m.prof.user_id, r, espace, apres_fin)
        .await
        .unwrap();
    assert!(l
        .iter()
        .any(|x| x.personne_id == m.p_prof && x.role == RoleEspace::Animateur));
    // Réouverture : refus pour un tiers non-direction ; la direction rouvre.
    assert!(introuvable(
        m.ent
            .espaces_cours_rouvrir(
                m.etab,
                m.cpe.user_id,
                m.cpe.role.as_str(),
                espace,
                apres_fin
            )
            .await
    ));
    m.ent
        .espaces_cours_rouvrir(
            m.etab,
            m.direction.user_id,
            m.direction.role.as_str(),
            espace,
            apres_fin,
        )
        .await
        .unwrap();
    assert!(
        conflit(
            m.ent
                .espaces_cours_rouvrir(
                    m.etab,
                    m.direction.user_id,
                    m.direction.role.as_str(),
                    espace,
                    apres_fin
                )
                .await
        ),
        "déjà ouvert"
    );
    // Délai dépassé : plus d'un an après la fin d'année, on ne rouvre plus.
    m.ent
        .espaces_cours_archiver(m.etab, m.prof.user_id, r, espace, apres_fin)
        .await
        .unwrap();
    let tard = apres_fin + Duration::days(400);
    assert!(conflit(
        m.ent
            .espaces_cours_rouvrir(
                m.etab,
                m.direction.user_id,
                m.direction.role.as_str(),
                espace,
                tard
            )
            .await
    ));
}

/// ETR-102 : la reconduction copie l'arborescence (sans éléments) d'une année antérieure ; refus dans la même année, vers un
/// espace non vide ou sans être animateur des deux.
#[tokio::test]
async fn et2_reconduction_de_la_structure_de_dossiers() {
    let Some(m) = monde().await else { return };
    let cours = cours_de(&m, m.prof.user_id).await;
    let espace = espace_du_cours(&m, cours).await;
    let r = m.prof.role.as_str();
    let t = m.maintenant;
    let d1 = m
        .ent
        .espaces_dossier_creer(m.etab, m.prof.user_id, r, espace, None, "Séquence 1", t)
        .await
        .unwrap();
    let id1 = d1.id;
    m.ent
        .espaces_dossier_creer(m.etab, m.prof.user_id, r, espace, Some(id1), "Documents", t)
        .await
        .unwrap();
    // Cible : un espace de cours d'une année suivante, créé à la main (aucune structure de cours n'est nécessaire).
    let annee2 = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1, $2, '2097-2098', DATE '2097-09-01', DATE '2098-08-31', false)")
        .bind(annee2)
        .bind(m.etab)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    let cible = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_espace (id, etablissement_id, type, annee_id, libelle, etat, quota_octets, cree_par_personne_id) VALUES ($1, $2, 'cours', $3, 'Cours N+1', 'propose', 2147483648, $4)")
        .bind(cible)
        .bind(m.etab)
        .bind(annee2)
        .bind(m.p_prof)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_espace_membre_ajoute (id, etablissement_id, espace_id, personne_id, role, debut, motif_code, ajoute_par_personne_id) VALUES ($1, $2, $3, $4, 'animateur', DATE '2097-09-01', 'test', $4)")
        .bind(Uuid::new_v4())
        .bind(m.etab)
        .bind(cible)
        .bind(m.p_prof)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    // Même espace : refusé ; un tiers : introuvable.
    assert!(invalide(
        m.ent
            .espaces_cours_reconduire(m.etab, m.prof.user_id, r, espace, espace, t)
            .await
    ));
    assert!(introuvable(
        m.ent
            .espaces_cours_reconduire(m.etab, m.cpe.user_id, m.cpe.role.as_str(), espace, cible, t)
            .await
    ));
    // À une date où l'espace cible est actif (rentrée 2097), la structure est copiée, rattachée à sa source.
    let t2 = chrono::Utc.with_ymd_and_hms(2097, 10, 1, 11, 0, 0).unwrap();
    let n = m
        .ent
        .espaces_cours_reconduire(m.etab, m.prof.user_id, r, espace, cible, t2)
        .await
        .unwrap();
    assert_eq!(n, 2);
    let noms: Vec<String> =
        sqlx::query_scalar("SELECT nom FROM ent_espace_dossier WHERE espace_id = $1 ORDER BY nom")
            .bind(cible)
            .fetch_all(m.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(
        noms,
        vec!["Documents".to_string(), "Séquence 1".to_string()]
    );
    let (src, nb_elements): (Option<Uuid>, i64) = sqlx::query_as(
        "SELECT reconduit_de_espace_id, (SELECT count(*) FROM ent_espace_element WHERE espace_id = $1) FROM ent_espace WHERE id = $1",
    )
    .bind(cible)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((src, nb_elements), (Some(espace), 0));
    // Deuxième reconduction : la cible n'est plus vide.
    assert!(conflit(
        m.ent
            .espaces_cours_reconduire(m.etab, m.prof.user_id, r, espace, cible, t2)
            .await
    ));
}

/// Un espace de cours n'est pas un espace libre : les commandes de membres de l'ET1 le refusent (il se gère par les commandes de
/// cours), et un compte sans fiche ou sans le droit n'a aucune porte.
#[tokio::test]
async fn et2_les_commandes_libres_ne_touchent_pas_un_espace_de_cours() {
    let Some(m) = monde().await else { return };
    let cours = cours_de(&m, m.prof.user_id).await;
    let espace = espace_du_cours(&m, cours).await;
    let r = m.prof.role.as_str();
    let t = m.maintenant;
    assert!(conflit(
        m.ent
            .espaces_membre_ajouter(
                m.etab,
                m.prof.user_id,
                r,
                espace,
                NouveauMembre {
                    personne_id: m.p_cpe,
                    role: RoleEspace::Lecteur
                },
                t
            )
            .await
    ));
    assert!(conflit(
        m.ent
            .espaces_transferer_animation(m.etab, m.prof.user_id, r, espace, m.p_cpe, t)
            .await
    ));
}

// ───────────────────────── Lot ET2b : l'élève dans l'espace de cours ─────────────────────────

/// Compte élève du labo en classe 4B (Harry, Hermione…).
fn eleve_compte(cast_eleves: &[crate::seed::LaboEleve]) -> crate::seed::LaboPersona {
    cast_eleves
        .iter()
        .find(|e| e.classe == "4B" && e.compte.is_some())
        .and_then(|e| e.compte.clone())
        .expect("un élève de 4B avec compte")
}

/// ET2b (R-ET33, R-ET22, R-ET16) : l'élève voit l'espace **à partir de son ouverture**, y dépose, mais n'a ni annuaire, ni
/// espace personnel, ni espace libre ; la famille n'a rien ; un autre cours lui est « introuvable » ; pas de ZIP.
#[tokio::test]
async fn et2b_l_eleve_utilise_l_espace_de_cours_sans_rien_d_autre() {
    let Some(m) = monde().await else { return };
    let etab = m.etab;
    let eleve = eleve_compte(&m.eleves);
    let (er, pr) = (eleve.role.as_str().to_string(), m.prof.role.as_str());
    let cours = cours_de(&m, m.prof.user_id).await;
    let autre_cours = cours_de(&m, m.autre.user_id).await;
    let espace = espace_du_cours(&m, cours).await;
    let hors = espace_du_cours(&m, autre_cours).await;
    let t = m.maintenant;
    // Avant l'ouverture : rien pour l'élève (l'espace est proposé aux professeurs seulement).
    assert!(m
        .ent
        .espaces_lister(etab, eleve.user_id, &er, t)
        .await
        .unwrap()
        .iter()
        .all(|e| e.id != espace));
    m.ent
        .espaces_cours_ouvrir(etab, m.prof.user_id, pr, espace, Some(t.date_naive()), t)
        .await
        .unwrap();
    m.ent
        .espaces_cours_ouvrir(
            etab,
            m.autre.user_id,
            m.autre.role.as_str(),
            hors,
            Some(t.date_naive()),
            t,
        )
        .await
        .unwrap();
    // La fiche « personne » de l'élève est créée à la première utilisation (une seule).
    let mes = m
        .ent
        .espaces_lister(etab, eleve.user_id, &er, t)
        .await
        .unwrap();
    let e = mes
        .iter()
        .find(|e| e.id == espace)
        .expect("l'élève voit l'espace de son cours");
    assert_eq!(e.role, RoleEspace::Contributeur);
    // L'élève est aussi membre de l'espace de l'autre cours (même classe) : aucun accès croisé à un cours qui n'est pas le sien.
    let hors_classe: Uuid = {
        // Cours d'une autre classe (5A) : l'élève de 4B n'en est pas membre.
        let classe5: Uuid = sqlx::query_scalar("SELECT id FROM ent_classe WHERE etablissement_id = $1 AND code = '5A' AND annee_id = $2")
            .bind(etab)
            .bind(m.annee)
            .fetch_one(m.ent.pool_verif())
            .await
            .unwrap();
        let matiere = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $3)",
        )
        .bind(matiere)
        .bind(etab)
        .bind(format!("m{}", &Uuid::new_v4().simple().to_string()[..8]))
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
        let s = m
            .ent
            .referentiel_creer_service(
                Role::Direction.as_str(),
                etab,
                CreerService {
                    prof_user_id: m.prof.user_id,
                    matiere_id: Some(matiere),
                    classe_id: Some(classe5),
                    groupe_id: None,
                    professeur_principal: false,
                },
            )
            .await
            .unwrap();
        let c: Uuid =
            sqlx::query_scalar("SELECT cours_id FROM ent_service_enseignement WHERE id = $1")
                .bind(s.id)
                .fetch_one(m.ent.pool_verif())
                .await
                .unwrap();
        espace_du_cours(&m, c).await
    };
    m.ent
        .espaces_cours_ouvrir(
            etab,
            m.prof.user_id,
            pr,
            hors_classe,
            Some(t.date_naive()),
            t,
        )
        .await
        .unwrap();
    assert!(
        introuvable(
            m.ent
                .espaces_detail(etab, eleve.user_id, &er, hors_classe, t)
                .await
        ),
        "cours d'une autre classe : introuvable"
    );
    // Pas d'annuaire, pas d'espace personnel, pas d'espace libre, pas de partage.
    assert!(matches!(
        m.ent
            .espaces_chercher_collegues(etab, eleve.user_id, &er, "ro", t)
            .await,
        Err(EntDbError::Refus(crate::service::RefusMetier::Interdit, _))
    ));
    assert!(matches!(
        m.ent
            .espaces_ouvrir_mon_espace(etab, eleve.user_id, &er, t)
            .await,
        Err(EntDbError::Refus(crate::service::RefusMetier::Interdit, _))
    ));
    assert!(matches!(
        m.ent
            .espaces_creer_libre(
                etab,
                eleve.user_id,
                &er,
                NouvelEspace {
                    libelle: "x".into(),
                    description: None,
                    couleur_code: None,
                    icone_code: None,
                    membres: vec![]
                },
                t
            )
            .await,
        Err(EntDbError::Forbidden)
    ));
    // La famille n'a aucune porte (R-ET33).
    let parent = &m.parent;
    assert!(matches!(
        m.ent
            .espaces_lister(etab, parent.user_id, "parent", t)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Dépôt par l'élève : un PDF est accepté (visible des autres membres après l'analyse) ; une archive ZIP est refusée (R-ET22).
    let pdf = pdf_unique(2048);
    deposer(
        &m.ent,
        etab,
        eleve.user_id,
        &er,
        espace,
        demande("exposé.pdf", pdf.len()),
        &pdf,
        t,
    )
    .await
    .unwrap();
    let zip: Vec<u8> = {
        let mut v = b"PK\x05\x06".to_vec();
        v.extend_from_slice(&[0u8; 18]);
        v
    };
    let r = deposer(
        &m.ent,
        etab,
        eleve.user_id,
        &er,
        espace,
        demande("archive.zip", zip.len()),
        &zip,
        t,
    )
    .await;
    assert!(
        r.is_err(),
        "un ZIP n'entre pas dans un espace avec élèves : {r:?}"
    );
    let n_zip: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_espace_element WHERE espace_id = $1 AND nom ILIKE '%.zip'",
    )
    .bind(espace)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n_zip, 0);
    // Fiche unique pour l'élève, sans compte : elle n'ouvre pas les routes « soi » des responsables et des personnels.
    let fiches: Vec<Option<Uuid>> = sqlx::query_scalar(
        "SELECT p.user_id FROM ent_personne p JOIN ent_eleve_compte c ON c.etablissement_id = p.etablissement_id AND c.eleve_id = p.eleve_id
          WHERE p.etablissement_id = $1 AND c.user_id = $2",
    )
    .bind(etab)
    .bind(eleve.user_id)
    .fetch_all(m.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(fiches, vec![None]);
    assert!(m.ent.mes_coordonnees(etab, eleve.user_id).await.is_err());
    // Même refus si une fiche porte quand même le compte de l'élève.
    sqlx::query("UPDATE ent_personne SET user_id = $2 WHERE etablissement_id = $1 AND eleve_id = (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)")
        .bind(etab)
        .bind(eleve.user_id)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    assert!(m.ent.mes_coordonnees(etab, eleve.user_id).await.is_err());
}

// ───────────────────────── Lot ET3 : règles de dossier et groupes ─────────────────────────

fn depot_dans(dossier: Uuid, nom: &str, taille: usize) -> DemandeDepot {
    DemandeDepot {
        dossier_id: Some(dossier),
        nom: nom.into(),
        taille: taille as i64,
        mime: None,
        commentaire: None,
        si_existe: None,
    }
}

/// Espace de cours ouvert, deux élèves de 4B avec compte (Harry, Hermione) : retourne (monde, espace, élèves).
async fn cours_ouvert_avec_eleves() -> Option<(Monde, Uuid, Vec<crate::seed::LaboPersona>)> {
    let m = monde().await?;
    let cours = cours_de(&m, m.prof.user_id).await;
    let espace = espace_du_cours(&m, cours).await;
    let t = m.maintenant;
    m.ent
        .espaces_cours_ouvrir(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            espace,
            Some(t.date_naive()),
            t,
        )
        .await
        .unwrap();
    let comptes: Vec<_> = m
        .eleves
        .iter()
        .filter(|e| e.classe == "4B")
        .filter_map(|e| e.compte.clone())
        .take(2)
        .collect();
    assert!(comptes.len() == 2, "deux élèves de 4B avec compte");
    Some((m, espace, comptes))
}

/// ET3 : un espace de service (famille de fonctions) et un espace d'instance ont des membres calculés ; seul un membre ou la
/// direction les crée ; une instance confidentielle n'en a pas ; un seul par cible.
#[tokio::test]
async fn et3_espaces_de_service_et_d_instance() {
    let Some(m) = monde().await else { return };
    let (etab, t) = (m.etab, m.maintenant);
    let (c, cr) = (m.cpe.user_id, m.cpe.role.as_str());
    let (p, pr) = (m.prof.user_id, m.prof.role.as_str());
    // Le CPE appartient à la vie scolaire par sa fonction : la graine la fait commencer au jour réel, on l'avance avant
    // l'instant du test.
    sqlx::query(
        "UPDATE ent_agent_fonction af SET du = DATE '2020-01-01'
           FROM ent_agent ag JOIN ent_personne pe ON pe.id = ag.personne_id
          WHERE af.agent_id = ag.id AND ag.etablissement_id = $1 AND pe.user_id = $2",
    )
    .bind(etab)
    .bind(c)
    .execute(m.ent.pool_verif())
    .await
    .unwrap();
    let service = m
        .ent
        .espaces_ancre_creer(etab, c, cr, CibleAncree::Service("education"), None, t)
        .await
        .unwrap();
    assert!(conflit(
        m.ent
            .espaces_ancre_creer(etab, c, cr, CibleAncree::Service("education"), None, t)
            .await
    ));
    assert!(introuvable(
        m.ent
            .espaces_ancre_creer(etab, p, pr, CibleAncree::Service("sante_social"), None, t)
            .await
    ));
    assert!(m
        .ent
        .espaces_lister(etab, c, cr, t)
        .await
        .unwrap()
        .iter()
        .any(|e| e.id == service));
    assert!(!m
        .ent
        .espaces_lister(etab, p, pr, t)
        .await
        .unwrap()
        .iter()
        .any(|e| e.id == service));
    // Une instance : membres = mandats en cours.
    let (instance, siege) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_instance (id, etablissement_id, libelle, annee_id, du, cree_par) VALUES ($1, $2, 'Commission cantine', $3, DATE '2020-01-01', $4)")
        .bind(instance)
        .bind(etab)
        .bind(m.annee)
        .bind(m.p_cpe)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_instance_siege (id, etablissement_id, instance_id, rang, qualite, voix) VALUES ($1, $2, $3, 1, 'titulaire', 'deliberative')")
        .bind(siege)
        .bind(etab)
        .bind(instance)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_mandat (id, etablissement_id, instance_id, siege_id, personne_id, fondement, du, saisi_par)
         VALUES ($1, $2, $3, $4, $5, 'de_droit', DATE '2020-01-01', $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(instance)
    .bind(siege)
    .bind(m.p_prof)
    .bind(m.p_cpe)
    .execute(m.ent.pool_verif())
    .await
    .unwrap();
    let possibles = m
        .ent
        .espaces_ancres_possibles(etab, p, pr, t)
        .await
        .unwrap();
    assert!(possibles
        .iter()
        .any(|a| a.genre == "instance" && a.cible == instance.to_string()));
    let esp = m
        .ent
        .espaces_ancre_creer(etab, p, pr, CibleAncree::Instance(instance), None, t)
        .await
        .unwrap();
    assert!(m
        .ent
        .espaces_lister(etab, p, pr, t)
        .await
        .unwrap()
        .iter()
        .any(|e| e.id == esp));
    assert!(!m
        .ent
        .espaces_lister(etab, m.autre.user_id, m.autre.role.as_str(), t)
        .await
        .unwrap()
        .iter()
        .any(|e| e.id == esp));
    assert!(!m
        .ent
        .espaces_ancres_possibles(etab, p, pr, t)
        .await
        .unwrap()
        .iter()
        .any(|a| a.cible == instance.to_string()));
}

/// ET4 : liens et pages : sans fichier ni version, mêmes droits que le dépôt ; l'auteur ou l'animateur modifie ; l'adresse
/// non web est refusée ; un nom est unique ; un élève lit mais ne change pas ce que le professeur a posé.
#[tokio::test]
async fn et4_liens_et_pages() {
    let Some((m, espace, eleves)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let (p, pr, h) = (m.prof.user_id, m.prof.role.as_str(), &eleves[0]);
    let lien = m
        .ent
        .espaces_note_creer(
            etab,
            p,
            pr,
            espace,
            None,
            "lien",
            "Exercices",
            Some("https://exemple.fr/ex"),
            None,
            t,
        )
        .await
        .unwrap();
    let page = m
        .ent
        .espaces_note_creer(
            etab,
            p,
            pr,
            espace,
            None,
            "page",
            "Consignes",
            None,
            Some("Lire le chapitre 3."),
            t,
        )
        .await
        .unwrap();
    assert!(invalide(
        m.ent
            .espaces_note_creer(
                etab,
                p,
                pr,
                espace,
                None,
                "lien",
                "Piège",
                Some("javascript:alert(1)"),
                None,
                t
            )
            .await
    ));
    assert!(invalide(
        m.ent
            .espaces_note_creer(
                etab,
                p,
                pr,
                espace,
                None,
                "page",
                "Vide",
                None,
                Some("  "),
                t
            )
            .await
    ));
    assert!(conflit(
        m.ent
            .espaces_note_creer(
                etab,
                p,
                pr,
                espace,
                None,
                "page",
                "exercices",
                None,
                Some("x"),
                t
            )
            .await
    ));
    let vus = m
        .ent
        .espaces_parcourir(etab, h.user_id, h.role.as_str(), espace, None, t)
        .await
        .unwrap();
    assert_eq!(
        vus.elements
            .iter()
            .map(|e| e.nature.as_str())
            .collect::<Vec<_>>(),
        vec!["page", "lien"]
    );
    let lu = m
        .ent
        .espaces_note_lire(etab, h.user_id, h.role.as_str(), lien.id, t)
        .await
        .unwrap();
    assert_eq!(lu.url.as_deref(), Some("https://exemple.fr/ex"));
    assert!(!lu.peut_modifier, "l'élève lit, il ne modifie pas");
    assert!(m
        .ent
        .espaces_note_modifier(
            etab,
            h.user_id,
            h.role.as_str(),
            page.id,
            None,
            Some("x"),
            t
        )
        .await
        .is_err());
    m.ent
        .espaces_note_modifier(etab, p, pr, page.id, None, Some("Lire le chapitre 4."), t)
        .await
        .unwrap();
    let lu = m
        .ent
        .espaces_note_lire(etab, p, pr, page.id, t)
        .await
        .unwrap();
    assert_eq!(lu.texte.as_deref(), Some("Lire le chapitre 4."));
    // Corbeille puis effacement définitif : le contenu est vidé.
    m.ent
        .espaces_element_corbeille(etab, p, pr, page.id, t)
        .await
        .unwrap();
    assert!(introuvable(
        m.ent.espaces_note_lire(etab, p, pr, page.id, t).await
    ));
    m.ent
        .espaces_vider_corbeille(etab, p, pr, espace, t)
        .await
        .unwrap();
    let reste: (String, Option<String>) = sqlx::query_as(
        "SELECT etat, texte FROM ent_espace_element WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(page.id)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(reste, ("efface".to_string(), None));
}

/// R-ET5 : les règles de dossier restreignent, jamais n'élargissent ; elles s'appliquent à l'élève, pas à l'animateur ;
/// « animateurs seuls » masque le dossier et ses sous-dossiers ; « lecture seule » interdit le dépôt ; « dépôt sans lecture »
/// ne montre à un élève que ses propres dépôts.
#[tokio::test]
async fn et3_regles_de_dossier_restreignent_sans_elargir() {
    let Some((m, espace, eleves)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let (pr, (h, g)) = (m.prof.role.as_str(), (&eleves[0], &eleves[1]));
    let (hr, gr) = (h.role.as_str(), g.role.as_str());
    let mk = |nom: &'static str, parent: Option<Uuid>| {
        let (ent, user, role) = (&m.ent, m.prof.user_id, pr);
        async move {
            ent.espaces_dossier_creer(etab, user, role, espace, parent, nom, t)
                .await
                .unwrap()
                .id
        }
    };
    let (cours_d, rendus, corriges) = (
        mk("Cours", None).await,
        mk("Rendus", None).await,
        mk("Corrigés", None).await,
    );
    let sous = mk("Détail", Some(corriges)).await;
    // Seul un animateur fixe une règle ; valeur inconnue refusée ; l'élève ne voit même pas la commande aboutir.
    assert!(invalide(
        m.ent
            .espaces_dossier_regle(etab, m.prof.user_id, pr, cours_d, "tout_permis", t)
            .await
    ));
    assert!(introuvable(
        m.ent
            .espaces_dossier_regle(etab, h.user_id, hr, cours_d, "aucune", t)
            .await
    ));
    m.ent
        .espaces_dossier_regle(etab, m.prof.user_id, pr, cours_d, "lecture_seule_eleves", t)
        .await
        .unwrap();
    m.ent
        .espaces_dossier_regle(etab, m.prof.user_id, pr, rendus, "depot_sans_lecture", t)
        .await
        .unwrap();
    m.ent
        .espaces_dossier_regle(etab, m.prof.user_id, pr, corriges, "animateurs_seuls", t)
        .await
        .unwrap();
    // Le prof dépose un support dans « Cours » et un corrigé dans « Corrigés/Détail ».
    let p = pdf_unique(1024);
    deposer_et_analyser(
        &m.ent,
        etab,
        m.prof.user_id,
        pr,
        espace,
        depot_dans(cours_d, "support.pdf", p.len()),
        &p,
        t,
    )
    .await;
    let p2 = pdf_unique(1024);
    deposer_et_analyser(
        &m.ent,
        etab,
        m.prof.user_id,
        pr,
        espace,
        depot_dans(sous, "corrige.pdf", p2.len()),
        &p2,
        t,
    )
    .await;
    // L'élève : racine sans « Corrigés » ; « Cours » en lecture seule ; « Corrigés » et son sous-dossier introuvables.
    let racine = m
        .ent
        .espaces_parcourir(etab, h.user_id, hr, espace, None, t)
        .await
        .unwrap();
    let noms: Vec<&str> = racine.dossiers.iter().map(|d| d.nom.as_str()).collect();
    assert_eq!(
        noms,
        vec!["Cours", "Rendus"],
        "« animateurs seuls » est masqué"
    );
    let c = m
        .ent
        .espaces_parcourir(etab, h.user_id, hr, espace, Some(cours_d), t)
        .await
        .unwrap();
    assert_eq!(
        (c.elements.len(), c.peut_ecrire),
        (1, false),
        "lecture seule : il lit, ne dépose pas"
    );
    let q = pdf_unique(512);
    assert!(deposer(
        &m.ent,
        etab,
        h.user_id,
        hr,
        espace,
        depot_dans(cours_d, "intrus.pdf", q.len()),
        &q,
        t
    )
    .await
    .is_err());
    assert!(introuvable(
        m.ent
            .espaces_parcourir(etab, h.user_id, hr, espace, Some(corriges), t)
            .await
    ));
    assert!(
        introuvable(
            m.ent
                .espaces_parcourir(etab, h.user_id, hr, espace, Some(sous), t)
                .await
        ),
        "la règle d'un ancêtre s'applique aux sous-dossiers (jamais élargie)"
    );
    // Même une règle « aucune » posée sur le sous-dossier n'élargit pas.
    m.ent
        .espaces_dossier_regle(etab, m.prof.user_id, pr, sous, "aucune", t)
        .await
        .unwrap();
    assert!(introuvable(
        m.ent
            .espaces_parcourir(etab, h.user_id, hr, espace, Some(sous), t)
            .await
    ));
    // Dépôt sans lecture : chacun dépose, ne voit que le sien ; l'animateur voit tout.
    let (a, b) = (pdf_unique(700), pdf_unique(800));
    deposer(
        &m.ent,
        etab,
        h.user_id,
        hr,
        espace,
        depot_dans(rendus, "harry.pdf", a.len()),
        &a,
        t,
    )
    .await
    .unwrap();
    deposer(
        &m.ent,
        etab,
        g.user_id,
        gr,
        espace,
        depot_dans(rendus, "hermione.pdf", b.len()),
        &b,
        t,
    )
    .await
    .unwrap();
    m.ent
        .espaces_analyser_versions(etab, sain(), 200, t)
        .await
        .unwrap();
    let vh = m
        .ent
        .espaces_parcourir(etab, h.user_id, hr, espace, Some(rendus), t)
        .await
        .unwrap();
    assert_eq!(
        vh.elements
            .iter()
            .map(|e| e.nom.as_str())
            .collect::<Vec<_>>(),
        vec!["harry.pdf"]
    );
    let vp = m
        .ent
        .espaces_parcourir(etab, m.prof.user_id, pr, espace, Some(rendus), t)
        .await
        .unwrap();
    assert_eq!(vp.elements.len(), 2, "le professeur voit tous les rendus");
    // Le fichier d'une camarade n'est ni listé ni téléchargeable.
    let autre_el: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_espace_element WHERE espace_id = $1 AND nom = 'hermione.pdf'",
    )
    .bind(espace)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    assert!(introuvable(
        m.ent
            .espaces_lien_telechargement(etab, h.user_id, hr, autre_el, None, t)
            .await
    ));
    // Une règle autre que « aucune » n'a de sens que dans un espace avec élèves.
    let libre = m
        .ent
        .espaces_creer_libre(
            etab,
            m.prof.user_id,
            pr,
            NouvelEspace {
                libelle: "Libre ET3".into(),
                description: None,
                couleur_code: None,
                icone_code: None,
                membres: vec![],
            },
            t,
        )
        .await
        .unwrap()
        .id;
    let dl = m
        .ent
        .espaces_dossier_creer(etab, m.prof.user_id, pr, libre, None, "Docs", t)
        .await
        .unwrap()
        .id;
    assert!(conflit(
        m.ent
            .espaces_dossier_regle(etab, m.prof.user_id, pr, dl, "animateurs_seuls", t)
            .await
    ));
}

/// ETR-103, ETR-104 : groupes d'élèves dans un espace de cours : élèves choisis parmi ceux du parent, animateurs = ceux du
/// cours, un seul groupe par élève, archivage qui suit le parent ; répartition équilibrée et reproductible.
#[tokio::test]
async fn et3_groupes_d_eleves_dans_un_espace_de_cours() {
    let Some((m, espace, eleves)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let pr = m.prof.role.as_str();
    let fiches = fiches_eleves(&m).await;
    // Aperçu : deux groupes équilibrés, rien n'est créé.
    let apercu = m
        .ent
        .espaces_groupes_apercu(
            etab,
            m.prof.user_id,
            pr,
            espace,
            2,
            ModeRepartition::Alphabetique,
            t,
        )
        .await
        .unwrap();
    assert_eq!(apercu.len(), 2);
    assert!((apercu[0].len() as i64 - apercu[1].len() as i64).abs() <= 1);
    assert_eq!(apercu.iter().map(Vec::len).sum::<usize>(), fiches.len());
    let n_avant: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_espace WHERE parent_espace_id = $1")
            .bind(espace)
            .fetch_one(m.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n_avant, 0);
    // Création : refus d'un élève hors du parent, d'un doublon, d'un groupe vide ; un élève ne crée pas de groupe.
    let (p1, p2) = (fiches[0].1, fiches[1].1);
    let hors: Uuid = Uuid::new_v4();
    let nv = |l: &str, e: Vec<Uuid>| NouveauGroupe {
        libelle: l.into(),
        eleves: e,
    };
    assert!(invalide(
        m.ent
            .espaces_groupes_creer(
                etab,
                m.prof.user_id,
                pr,
                espace,
                vec![nv("A", vec![hors])],
                t
            )
            .await
    ));
    assert!(invalide(
        m.ent
            .espaces_groupes_creer(
                etab,
                m.prof.user_id,
                pr,
                espace,
                vec![nv("A", vec![p1]), nv("B", vec![p1])],
                t
            )
            .await
    ));
    assert!(invalide(
        m.ent
            .espaces_groupes_creer(etab, m.prof.user_id, pr, espace, vec![nv("A", vec![])], t)
            .await
    ));
    assert!(matches!(
        m.ent
            .espaces_groupes_creer(
                etab,
                eleves[0].user_id,
                eleves[0].role.as_str(),
                espace,
                vec![nv("A", vec![p1])],
                t
            )
            .await,
        Err(EntDbError::Refus(crate::service::RefusMetier::Interdit, _))
    ));
    let ids = m
        .ent
        .espaces_groupes_creer(
            etab,
            m.prof.user_id,
            pr,
            espace,
            vec![nv("Exposé 1", vec![p1, p2])],
            t,
        )
        .await
        .unwrap();
    let groupe = ids[0];
    // Le professeur du cours anime le groupe (calculé) ; les deux élèves y contribuent ; un autre élève ne le voit pas.
    let membres = m
        .ent
        .espaces_cours_membres(etab, m.prof.user_id, pr, groupe, t)
        .await
        .unwrap();
    assert!(membres
        .iter()
        .any(|x| x.personne_id == m.p_prof && x.role == RoleEspace::Animateur));
    assert_eq!(membres.iter().filter(|x| x.est_eleve).count(), 2);
    let dans: Vec<Uuid> =
        sqlx::query_scalar("SELECT personne_id FROM ent_espace_membre_ajoute WHERE espace_id = $1")
            .bind(groupe)
            .fetch_all(m.ent.pool_verif())
            .await
            .unwrap();
    assert!(dans.contains(&p1) && dans.contains(&p2));
    // Archiver le parent archive ses groupes (lecture seule) ; rouvrir les rouvre.
    m.ent
        .espaces_cours_archiver(etab, m.prof.user_id, pr, espace, t)
        .await
        .unwrap();
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_espace WHERE id = $1")
        .bind(groupe)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "archive");
    assert!(conflit(
        m.ent
            .espaces_dossier_creer(etab, m.prof.user_id, pr, groupe, None, "Notes", t)
            .await
    ));
    m.ent
        .espaces_cours_rouvrir(etab, m.prof.user_id, pr, espace, t)
        .await
        .unwrap();
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_espace WHERE id = $1")
        .bind(groupe)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "ouvert");
}

/// ETR-104 : répartition équilibrée (écart d'au plus un), complète (aucun élève perdu ni dupliqué), reproductible pour une
/// même graine, différente d'une graine à l'autre.
#[test]
fn et3_repartition_equilibree_complete_et_reproductible() {
    let eleves: Vec<Uuid> = (0..23u128).map(Uuid::from_u128).collect();
    for n in [1, 2, 5, 7, 23, 40] {
        let g = repartir(eleves.clone(), n, ModeRepartition::Alphabetique);
        assert_eq!(g.len(), n.min(23));
        let (mn, mx) = (
            g.iter().map(Vec::len).min().unwrap(),
            g.iter().map(Vec::len).max().unwrap(),
        );
        assert!(mx - mn <= 1, "n = {n}");
        let mut tous: Vec<Uuid> = g.concat();
        tous.sort();
        assert_eq!(tous, eleves, "chaque élève exactement une fois");
    }
    let a = repartir(eleves.clone(), 4, ModeRepartition::Aleatoire { graine: 7 });
    assert_eq!(
        a,
        repartir(eleves.clone(), 4, ModeRepartition::Aleatoire { graine: 7 })
    );
    assert_ne!(
        a,
        repartir(eleves.clone(), 4, ModeRepartition::Aleatoire { graine: 8 })
    );
    assert_ne!(
        a,
        repartir(eleves.clone(), 4, ModeRepartition::Alphabetique)
    );
    assert_eq!(
        repartir(vec![], 3, ModeRepartition::Alphabetique),
        vec![Vec::<Uuid>::new()]
    );
}

/// Lot ET3b : l'espace d'une classe (PP animateur, professeurs contributeurs, élèves lecteurs) ; un seul par classe.
#[tokio::test]
async fn et3b_espace_de_classe_membres_calcules_et_un_seul_par_classe() {
    let Some(m) = monde().await else { return };
    let eleves = fiches_eleves(&m).await;
    cours_de(&m, m.prof.user_id).await;
    cours_de(&m, m.autre.user_id).await;
    // `prof` devient professeur principal de la 4B (un seul par classe).
    sqlx::query("UPDATE ent_service_enseignement SET professeur_principal = false WHERE etablissement_id = $1 AND classe_id = $2 AND professeur_principal")
        .bind(m.etab)
        .bind(m.classe)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_service_enseignement SET professeur_principal = true
          WHERE id = (SELECT id FROM ent_service_enseignement WHERE etablissement_id = $1 AND classe_id = $2 AND prof_user_id = $3 ORDER BY id LIMIT 1)",
    )
    .bind(m.etab)
    .bind(m.classe)
    .bind(m.prof.user_id)
    .execute(m.ent.pool_verif())
    .await
    .unwrap();
    // Un professeur de la classe qui n'en est pas animateur ne crée pas l'espace (et n'apprend rien sur la classe).
    assert!(introuvable(
        m.ent
            .espaces_ancre_creer(
                m.etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                CibleAncree::Classe(m.classe),
                None,
                m.maintenant
            )
            .await
    ));
    let espace = m
        .ent
        .espaces_ancre_creer(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            CibleAncree::Classe(m.classe),
            None,
            m.maintenant,
        )
        .await
        .unwrap();
    assert!(conflit(
        m.ent
            .espaces_ancre_creer(
                m.etab,
                m.direction.user_id,
                m.direction.role.as_str(),
                CibleAncree::Classe(m.classe),
                None,
                m.maintenant
            )
            .await
    ));
    let membres = m
        .ent
        .espaces_cours_membres(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            espace,
            m.maintenant,
        )
        .await
        .unwrap();
    let role_de = |p: Uuid| membres.iter().find(|x| x.personne_id == p).map(|x| x.role);
    assert_eq!(role_de(m.p_prof), Some(RoleEspace::Animateur));
    assert_eq!(role_de(m.p_autre), Some(RoleEspace::Contributeur));
    for (_, p) in &eleves {
        assert_eq!(
            role_de(*p),
            Some(RoleEspace::Lecteur),
            "les élèves de la classe sont lecteurs"
        );
    }
    // Un élève qui quitte la classe sort de l'espace (membre calculé, jamais recopié).
    let (eleve, fiche) = eleves[0];
    sqlx::query("UPDATE ent_affectation SET date_fin = $3 WHERE etablissement_id = $1 AND eleve_id = $2 AND date_fin IS NULL")
        .bind(m.etab)
        .bind(eleve)
        .bind(m.maintenant.date_naive() - Duration::days(1))
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    let apres = m
        .ent
        .espaces_cours_membres(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            espace,
            m.maintenant,
        )
        .await
        .unwrap();
    assert!(!apres.iter().any(|x| x.personne_id == fiche));
}

/// Lot ET3b : l'espace d'une équipe (coordinateur animateur, membres contributeurs) ; jamais d'élève ; pas d'espace pour une
/// équipe confidentielle ; un espace de projet appartient à son créateur, personnels seulement.
#[tokio::test]
async fn et3b_espace_d_equipe_et_de_projet() {
    let Some(m) = monde().await else { return };
    let eleves = fiches_eleves(&m).await;
    let type_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_equipe_type WHERE code = 'equipe_projet' AND etablissement_id IS NULL",
    )
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    let equipe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_equipe (id, etablissement_id, type_id, libelle, annee_id, du) VALUES ($1, $2, $3, 'Équipe projet test', $4, DATE '2020-01-01')")
        .bind(equipe)
        .bind(m.etab)
        .bind(type_id)
        .bind(m.annee)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    for (p, role) in [(m.p_prof, "coordinateur"), (m.p_autre, "membre")] {
        sqlx::query(
            "INSERT INTO ent_equipe_membre (id, etablissement_id, equipe_id, agent_id, role_dans_equipe, du)
             SELECT $1, $2, $3, ag.id, $5, DATE '2020-01-01' FROM ent_agent ag WHERE ag.etablissement_id = $2 AND ag.personne_id = $4",
        )
        .bind(Uuid::new_v4())
        .bind(m.etab)
        .bind(equipe)
        .bind(p)
        .bind(role)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    }
    assert!(introuvable(
        m.ent
            .espaces_ancre_creer(
                m.etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                CibleAncree::Equipe(equipe),
                None,
                m.maintenant
            )
            .await
    ));
    let espace = m
        .ent
        .espaces_ancre_creer(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            CibleAncree::Equipe(equipe),
            Some("Pilotage".to_string()),
            m.maintenant,
        )
        .await
        .unwrap();
    let membres = m
        .ent
        .espaces_cours_membres(
            m.etab,
            m.autre.user_id,
            m.autre.role.as_str(),
            espace,
            m.maintenant,
        )
        .await
        .unwrap();
    assert_eq!(
        membres
            .iter()
            .find(|x| x.personne_id == m.p_prof)
            .map(|x| x.role),
        Some(RoleEspace::Animateur)
    );
    assert_eq!(
        membres
            .iter()
            .find(|x| x.personne_id == m.p_autre)
            .map(|x| x.role),
        Some(RoleEspace::Contributeur)
    );
    // Jamais d'élève dans un espace d'équipe.
    let (_, fiche) = eleves[0];
    let e = m
        .ent
        .espaces_cours_membre_ajouter(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            espace,
            NouveauMembre {
                personne_id: fiche,
                role: RoleEspace::Lecteur,
            },
            m.maintenant,
        )
        .await;
    assert!(invalide(e));
    // Équipe confidentielle : pas d'espace partagé.
    let conf = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_equipe (id, etablissement_id, type_id, libelle, annee_id, du, confidentielle) VALUES ($1, $2, $3, 'Confidentielle', $4, DATE '2020-01-01', true)")
        .bind(conf)
        .bind(m.etab)
        .bind(type_id)
        .bind(m.annee)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    assert!(conflit(
        m.ent
            .espaces_ancre_creer(
                m.etab,
                m.direction.user_id,
                m.direction.role.as_str(),
                CibleAncree::Equipe(conf),
                None,
                m.maintenant
            )
            .await
    ));
    // Projet : créateur animateur, un collègue ajouté, un élève refusé s'il n'est pas à l'animateur.
    let projet = m
        .ent
        .espaces_projet_creer(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            "Voyage à Rome",
            m.maintenant,
        )
        .await
        .unwrap();
    m.ent
        .espaces_cours_membre_ajouter(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            projet,
            NouveauMembre {
                personne_id: m.p_cpe,
                role: RoleEspace::Contributeur,
            },
            m.maintenant,
        )
        .await
        .unwrap();
    let membres = m
        .ent
        .espaces_cours_membres(
            m.etab,
            m.prof.user_id,
            m.prof.role.as_str(),
            projet,
            m.maintenant,
        )
        .await
        .unwrap();
    assert_eq!(membres.len(), 2);
    assert!(introuvable(
        m.ent
            .espaces_cours_membres(
                m.etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                projet,
                m.maintenant
            )
            .await
    ));
    // Un élève ne crée pas de projet.
    let el = eleve_compte(&m.eleves);
    assert!(m
        .ent
        .espaces_projet_creer(
            m.etab,
            el.user_id,
            el.role.as_str(),
            "Mon projet",
            m.maintenant
        )
        .await
        .is_err());
}

// ───────────────────────── Appartenance datée (contre-revue du 22/12) ─────────────────────────

/// Un professeur dont l'intervention est terminée quitte l'espace de classe (il ne garde pas l'accès aux travaux des élèves),
/// mais en était bien membre à la date où il enseignait ; un élève sorti de l'établissement quitte aussi l'espace.
#[tokio::test]
async fn et3b_un_professeur_parti_et_un_eleve_sorti_quittent_l_espace_de_classe() {
    let Some(m) = monde().await else { return };
    let eleves = fiches_eleves(&m).await;
    cours_de(&m, m.prof.user_id).await;
    cours_de(&m, m.autre.user_id).await;
    let role_autre = m.autre.role.as_str();
    let espace = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_espace (id, etablissement_id, type, annee_id, libelle, etat, quota_octets, cree_par_personne_id, ouvert_eleves_le, contributions_eleves_ouvertes)
         SELECT $1, $2, 'classe', $3, 'Classe datée', 'ouvert', 1073741824, $4, y.date_debut, false FROM ent_annee_scolaire y WHERE y.id = $3",
    )
    .bind(espace)
    .bind(m.etab)
    .bind(m.annee)
    .bind(m.p_prof)
    .execute(m.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_espace_ancrage (espace_id, etablissement_id, type, classe_id) VALUES ($1, $2, 'classe', $3)")
        .bind(espace)
        .bind(m.etab)
        .bind(m.classe)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    let liste = m
        .ent
        .espaces_lister(m.etab, m.autre.user_id, role_autre, m.maintenant)
        .await
        .unwrap();
    assert!(
        liste.iter().any(|e| e.id == espace),
        "il enseigne dans la classe : il voit l'espace"
    );
    // Toutes ses interventions dans la classe ont fini dix jours plus tôt.
    let fin = m.maintenant.date_naive() - Duration::days(10);
    let n = sqlx::query(
        "UPDATE ent_service_intervenant i SET au = $4
           FROM ent_service_enseignement s, ent_agent ag
          WHERE i.etablissement_id = $1 AND s.etablissement_id = $1 AND s.id = i.service_id AND s.classe_id = $2
            AND ag.etablissement_id = $1 AND ag.id = i.agent_id AND ag.personne_id = $3 AND i.annule_le IS NULL AND i.du <= $4",
    )
    .bind(m.etab)
    .bind(m.classe)
    .bind(m.p_autre)
    .bind(fin)
    .execute(m.ent.pool_verif())
    .await
    .unwrap()
    .rows_affected();
    assert!(n >= 1, "le cours neuf a créé une intervention");
    let (sorti, p_sorti) = eleves[0];
    sqlx::query("UPDATE ent_eleve SET date_sortie = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(m.etab)
        .bind(sorti)
        .bind(fin)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    let membres_au = |jour: NaiveDate| {
        let pool = m.ent.pool_verif();
        let etab = m.etab;
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT personne_id FROM ent_espace_membres_a($1, $2, $3)",
            )
            .bind(etab)
            .bind(espace)
            .bind(jour)
            .fetch_all(pool)
            .await
            .unwrap()
        }
    };
    let avant = membres_au(fin - Duration::days(1)).await;
    assert!(
        avant.contains(&m.p_autre) && avant.contains(&p_sorti),
        "membres à la date où ils y étaient"
    );
    let apres = membres_au(m.maintenant.date_naive()).await;
    assert!(
        !apres.contains(&m.p_autre),
        "un professeur parti n'est plus membre"
    );
    assert!(
        !apres.contains(&p_sorti),
        "un élève sorti n'est plus membre"
    );
    assert!(
        apres.contains(&m.p_prof),
        "le professeur resté est toujours membre"
    );
    assert!(introuvable(
        m.ent
            .espaces_detail(m.etab, m.autre.user_id, role_autre, espace, m.maintenant)
            .await
    ));
    let liste = m
        .ent
        .espaces_lister(m.etab, m.autre.user_id, role_autre, m.maintenant)
        .await
        .unwrap();
    assert!(liste.iter().all(|e| e.id != espace));
}

/// CET-01 : un élève qui quitte le public du cours quitte aussi l'espace de groupe, à la même date ; il y revient s'il est
/// ajouté nominativement à l'espace de cours. La liste « mes espaces » suit.
#[tokio::test]
async fn et3_un_eleve_sorti_du_cours_quitte_l_espace_de_groupe() {
    let Some((m, espace, comptes)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let pr = m.prof.role.as_str();
    fiches_eleves(&m).await;
    let el = &comptes[0];
    let er = el.role.as_str();
    let (eleve, p_eleve): (Uuid, Uuid) = sqlx::query_as(
        "SELECT p.eleve_id, p.id FROM ent_eleve_compte c JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.eleve_id = c.eleve_id
          WHERE c.etablissement_id = $1 AND c.user_id = $2",
    )
    .bind(etab)
    .bind(el.user_id)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    let groupe = m
        .ent
        .espaces_groupes_creer(
            etab,
            m.prof.user_id,
            pr,
            espace,
            vec![NouveauGroupe {
                libelle: "Exposé".into(),
                eleves: vec![p_eleve],
            }],
            t,
        )
        .await
        .unwrap()[0];
    assert!(m
        .ent
        .espaces_lister(etab, el.user_id, er, t)
        .await
        .unwrap()
        .iter()
        .any(|e| e.id == groupe));
    assert!(
        m.ent
            .espaces_lister(etab, m.prof.user_id, pr, t)
            .await
            .unwrap()
            .iter()
            .any(|e| e.id == groupe),
        "animateur calculé du groupe"
    );
    sqlx::query("UPDATE ent_affectation SET date_fin = $3 WHERE etablissement_id = $1 AND eleve_id = $2 AND date_fin IS NULL")
        .bind(etab)
        .bind(eleve)
        .bind(t.date_naive())
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    // Le jour même il est encore du cours ; le lendemain il n'est plus ni du cours ni du groupe.
    assert!(m
        .ent
        .espaces_detail(etab, el.user_id, er, groupe, t)
        .await
        .is_ok());
    let t1 = t + Duration::days(1);
    assert!(introuvable(
        m.ent.espaces_detail(etab, el.user_id, er, espace, t1).await
    ));
    assert!(
        introuvable(m.ent.espaces_detail(etab, el.user_id, er, groupe, t1).await),
        "sorti du cours : sorti du groupe"
    );
    assert!(m
        .ent
        .espaces_lister(etab, el.user_id, er, t1)
        .await
        .unwrap()
        .iter()
        .all(|e| e.id != groupe && e.id != espace));
    // Ajouté nominativement à l'espace de cours, il retrouve son groupe.
    sqlx::query(
        "INSERT INTO ent_espace_membre_ajoute (id, etablissement_id, espace_id, personne_id, role, debut, motif_code, ajoute_par_personne_id)
         VALUES ($1, $2, $3, $4, 'contributeur', $5, 'test', $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(espace)
    .bind(p_eleve)
    .bind(t1.date_naive())
    .bind(m.p_prof)
    .execute(m.ent.pool_verif())
    .await
    .unwrap();
    assert!(m
        .ent
        .espaces_detail(etab, el.user_id, er, groupe, t1)
        .await
        .is_ok());
}

/// ETR-100 : la passe d'ordonnanceur trouve elle-même l'année en cours, propose les cours sans espace, ne refait rien, et ne
/// propose rien hors de l'année scolaire.
#[tokio::test]
async fn et2_passe_d_ordonnanceur_propose_l_annee_en_cours() {
    let Some(m) = monde().await else { return };
    let cours = cours_de(&m, m.prof.user_id).await;
    let hors_annee = chrono::Utc.with_ymd_and_hms(2001, 1, 15, 11, 0, 0).unwrap();
    assert_eq!(
        m.ent
            .espaces_proposer_annee_en_cours(m.etab, hors_annee)
            .await
            .unwrap()
            .proposes,
        0
    );
    let b = m
        .ent
        .espaces_proposer_annee_en_cours(m.etab, m.maintenant)
        .await
        .unwrap();
    assert!(b.proposes >= 1);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_espace_ancrage WHERE etablissement_id = $1 AND type = 'cours' AND cours_id = $2")
        .bind(m.etab)
        .bind(cours)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        m.ent
            .espaces_proposer_annee_en_cours(m.etab, m.maintenant)
            .await
            .unwrap()
            .proposes,
        0,
        "idempotente"
    );
}

// ───────────────────────── Lots ET7 (casier) et ET5 (conversion éteinte) ─────────────────────────

#[tokio::test]
async fn et7_casier_remise_ouverture_famille_retrait_relance() {
    let Some((m, espace, comptes)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let (pr, prof) = (m.prof.role.as_str(), m.prof.user_id);
    let dossier = m
        .ent
        .espaces_dossier_creer(etab, prof, pr, espace, None, "Sujets", t)
        .await
        .unwrap()
        .id;
    let p = pdf_unique(900);
    deposer_et_analyser(
        &m.ent,
        etab,
        prof,
        pr,
        espace,
        depot_dans(dossier, "sujet.pdf", p.len()),
        &p,
        t,
    )
    .await;
    let element: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_espace_element WHERE espace_id = $1 AND nom = 'sujet.pdf'",
    )
    .bind(espace)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    fiches_eleves(&m).await;
    let eleves = m
        .ent
        .casier_eleves(etab, prof, pr, espace, t)
        .await
        .unwrap();
    let h = &comptes[0];
    let h_eleve: Uuid = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(h.user_id)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    assert!(eleves.iter().any(|e| e.eleve_id == h_eleve));
    let remise = |eleves: Vec<Uuid>| crate::NouvelleRemise {
        element_id: element,
        espace_id: espace,
        eleves,
        consigne: Some("Pour lundi".into()),
        a_montrer_famille: false,
        disponible_le: None,
    };
    // Un élève qui n'est pas de l'espace, un élève qui remet, un collègue qui n'anime pas : refusés.
    assert!(invalide(
        m.ent
            .casier_remettre(etab, prof, pr, remise(vec![Uuid::new_v4()]), t)
            .await
    ));
    assert!(m
        .ent
        .casier_remettre(etab, h.user_id, h.role.as_str(), remise(vec![h_eleve]), t)
        .await
        .is_err());
    assert!(introuvable(
        m.ent
            .casier_remettre(
                etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                remise(vec![h_eleve]),
                t
            )
            .await
    ));
    let tous: Vec<Uuid> = eleves.iter().map(|e| e.eleve_id).collect();
    let dist = m
        .ent
        .casier_remettre(etab, prof, pr, remise(tous.clone()), t)
        .await
        .unwrap();

    let mien = m
        .ent
        .casier_recu(etab, h.user_id, h.role.as_str(), None, t)
        .await
        .unwrap();
    assert_eq!(mien.len(), 1);
    assert!(!mien[0].ouvert);
    let rid = mien[0].remise_id;
    // La remise d'un camarade n'est pas téléchargeable.
    let g = &comptes[1];
    assert!(introuvable(
        m.ent
            .casier_lien(etab, g.user_id, g.role.as_str(), rid, None, t)
            .await
    ));
    m.ent
        .casier_lien(etab, h.user_id, h.role.as_str(), rid, None, t)
        .await
        .unwrap();
    let envois = m.ent.casier_envois(etab, prof, pr).await.unwrap();
    let e = envois.iter().find(|e| e.id == dist).unwrap();
    assert_eq!(e.destinataires.len(), tous.len());
    assert_eq!(
        e.destinataires
            .iter()
            .filter(|d| d.ouvert_le.is_some())
            .count(),
        1
    );
    // Relance : ceux qui n'ont pas ouvert, une seule fois.
    assert_eq!(
        m.ent
            .casier_relancer(etab, prof, pr, dist, t)
            .await
            .unwrap(),
        tous.len() - 1
    );
    assert_eq!(
        m.ent
            .casier_relancer(etab, prof, pr, dist, t)
            .await
            .unwrap(),
        0
    );
    // La famille : rien tant que ce n'est pas coché.
    let enfant: Uuid = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND user_id = $2 LIMIT 1")
        .bind(etab).bind(m.parent.user_id).fetch_one(m.ent.pool_verif()).await.unwrap();
    let pa = m.parent.role.as_str();
    assert!(m
        .ent
        .casier_recu(etab, m.parent.user_id, pa, Some(enfant), t)
        .await
        .unwrap()
        .is_empty());
    assert!(introuvable(
        m.ent
            .casier_recu(etab, m.parent.user_id, pa, Some(Uuid::new_v4()), t)
            .await
    ));
    // Un collègue ne retire pas la remise d'autrui ; retirée, l'élève qui l'avait ouverte la voit retirée et ne la télécharge plus.
    assert!(introuvable(
        m.ent
            .casier_retirer(etab, m.autre.user_id, m.autre.role.as_str(), dist, None, t)
            .await
    ));
    // Rubrique « documents » fermée pour ce responsable (D-342) : plus de casier du tout.
    let montre = crate::NouvelleRemise {
        a_montrer_famille: true,
        ..remise(vec![enfant])
    };
    m.ent
        .casier_remettre(etab, prof, pr, montre, t)
        .await
        .unwrap();
    let vu = m
        .ent
        .casier_recu(etab, m.parent.user_id, pa, Some(enfant), t)
        .await
        .unwrap();
    assert_eq!(vu.len(), 1);
    m.ent
        .casier_lien(etab, m.parent.user_id, pa, vu[0].remise_id, Some(enfant), t)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_lien_droit (id, etablissement_id, lien_id, droit_code, accorde, motif, decide_par)
         SELECT gen_random_uuid(), l.etablissement_id, l.id, 'documents', false, 'essai', $3
           FROM ent_eleve_lien l JOIN ent_personne p ON p.id = l.personne_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND p.user_id = $4",
    )
    .bind(etab).bind(enfant).bind(prof).bind(m.parent.user_id).execute(m.ent.pool_verif()).await.unwrap();
    assert!(introuvable(
        m.ent
            .casier_recu(etab, m.parent.user_id, pa, Some(enfant), t)
            .await
    ));
    assert!(introuvable(
        m.ent
            .casier_lien(etab, m.parent.user_id, pa, vu[0].remise_id, Some(enfant), t)
            .await
    ));
    m.ent
        .casier_retirer(etab, prof, pr, dist, None, t)
        .await
        .unwrap();
    let mien = m
        .ent
        .casier_recu(etab, h.user_id, h.role.as_str(), None, t)
        .await
        .unwrap();
    let retiree = mien
        .iter()
        .find(|r| r.remise_id == rid)
        .expect("la remise retirée reste visible à l'élève qui l'avait ouverte");
    assert!(retiree.retire && retiree.consigne.is_none());
    assert!(introuvable(
        m.ent
            .casier_lien(etab, h.user_id, h.role.as_str(), rid, None, t)
            .await
    ));
    assert!(m
        .ent
        .casier_recu(etab, g.user_id, g.role.as_str(), None, t)
        .await
        .unwrap()
        .is_empty());
    // Un espace archivé se lit mais ne reçoit plus de remise.
    sqlx::query("UPDATE ent_espace SET etat = 'archive' WHERE id = $1")
        .bind(espace)
        .execute(m.ent.pool_verif())
        .await
        .unwrap();
    assert!(conflit(
        m.ent
            .casier_remettre(etab, prof, pr, remise(tous.clone()), t)
            .await
    ));
}

#[tokio::test]
async fn et5_la_conversion_est_eteinte_tant_que_la_direction_ne_l_active_pas() {
    let Some((m, espace, _)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let (pr, prof, dr, dir) = (
        m.prof.role.as_str(),
        m.prof.user_id,
        m.direction.role.as_str(),
        m.direction.user_id,
    );
    let dossier = m
        .ent
        .espaces_dossier_creer(etab, prof, pr, espace, None, "Bureau", t)
        .await
        .unwrap()
        .id;
    let p = pdf_unique(600);
    deposer_et_analyser(
        &m.ent,
        etab,
        prof,
        pr,
        espace,
        depot_dans(dossier, "fiche.pdf", p.len()),
        &p,
        t,
    )
    .await;
    let element: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_espace_element WHERE espace_id = $1 AND nom = 'fiche.pdf'",
    )
    .bind(espace)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    let r = m.ent.bureautique_reglage(etab, prof, pr).await.unwrap();
    assert!(r.conversion == crate::ModeConversion::Eteinte && !r.peut_regler);
    assert!(conflit(
        m.ent
            .bureautique_convertir(etab, prof, pr, element, t)
            .await
    ));
    assert!(m
        .ent
        .bureautique_regler(etab, prof, pr, crate::ModeConversion::Simulee, t)
        .await
        .is_err());
    m.ent
        .bureautique_regler(etab, dir, dr, crate::ModeConversion::Simulee, t)
        .await
        .unwrap();
    // En mode simulé, un PDF n'a rien à convertir.
    assert!(invalide(
        m.ent
            .bureautique_convertir(etab, prof, pr, element, t)
            .await
    ));
    m.ent
        .bureautique_regler(etab, dir, dr, crate::ModeConversion::Eteinte, t)
        .await
        .unwrap();
    assert!(conflit(
        m.ent
            .bureautique_convertir(etab, prof, pr, element, t)
            .await
    ));
}

#[tokio::test]
async fn et6_commentaires_moderation_signalement_et_recherche_respectent_les_droits() {
    let Some((m, espace, comptes)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let (pr, prof) = (m.prof.role.as_str(), m.prof.user_id);
    fiches_eleves(&m).await;
    let (h, g) = (&comptes[0], &comptes[1]);
    let (hr, gr) = (h.role.as_str(), g.role.as_str());
    let dossier = m
        .ent
        .espaces_dossier_creer(etab, prof, pr, espace, None, "Exposés volcans", t)
        .await
        .unwrap()
        .id;
    let p = pdf_unique(901);
    deposer_et_analyser(
        &m.ent,
        etab,
        prof,
        pr,
        espace,
        depot_dans(dossier, "Éruption.pdf", p.len()),
        &p,
        t,
    )
    .await;
    let element: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_espace_element WHERE espace_id = $1 AND nom = 'Éruption.pdf'",
    )
    .bind(espace)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    let dire = |texte: &str, parent: Option<Uuid>| crate::NouveauCommentaire {
        texte: texte.into(),
        parent_id: parent,
    };

    // Commenter : membre oui, étranger à l'espace « introuvable ».
    let c1 = m
        .ent
        .espaces_commenter(
            etab,
            h.user_id,
            hr,
            element,
            dire("Très clair, merci", None),
            t,
        )
        .await
        .unwrap();
    let c2 = m
        .ent
        .espaces_commenter(
            etab,
            g.user_id,
            gr,
            element,
            dire("espèce de connard", Some(c1)),
            t,
        )
        .await
        .unwrap();
    assert!(introuvable(
        m.ent
            .espaces_commenter(
                etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                element,
                dire("x", None),
                t
            )
            .await
    ));
    // L'alerte de mots n'est visible que de l'animateur, et ne masque rien.
    let vu_eleve = m
        .ent
        .espaces_commentaires(etab, h.user_id, hr, element, t)
        .await
        .unwrap();
    assert!(vu_eleve
        .commentaires
        .iter()
        .all(|c| !c.alerte && c.texte.is_some()));
    let vu_prof = m
        .ent
        .espaces_commentaires(etab, prof, pr, element, t)
        .await
        .unwrap();
    assert!(
        vu_prof.peut_moderer
            && vu_prof
                .commentaires
                .iter()
                .any(|c| c.id == c2 && c.alerte && c.parent_id == Some(c1))
    );

    // Signaler puis traiter : l'élève n'a pas de file, le professeur masque, le texte n'est plus lu des autres.
    let signal = crate::NouveauSignalement {
        cible_type: "commentaire".into(),
        cible_id: c2,
        motif: "blessant".into(),
        detail: None,
    };
    m.ent
        .espaces_signaler(etab, h.user_id, hr, signal.clone(), t)
        .await
        .unwrap();
    m.ent
        .espaces_signaler(etab, h.user_id, hr, signal, t)
        .await
        .unwrap();
    assert!(m
        .ent
        .espaces_signalements(etab, h.user_id, hr, t)
        .await
        .is_err());
    assert!(m
        .ent
        .espaces_signalements(etab, m.autre.user_id, m.autre.role.as_str(), t)
        .await
        .unwrap()
        .is_empty());
    let file = m.ent.espaces_signalements(etab, prof, pr, t).await.unwrap();
    assert_eq!(
        file.len(),
        1,
        "un second signalement ouvert du même contenu ne s'ajoute pas"
    );
    assert_eq!(file[0].extrait.as_deref(), Some("espèce de connard"));
    m.ent
        .espaces_signalement_traiter(etab, prof, pr, file[0].id, "masquer", t)
        .await
        .unwrap();
    let vu = m
        .ent
        .espaces_commentaires(etab, h.user_id, hr, element, t)
        .await
        .unwrap();
    assert!(vu
        .commentaires
        .iter()
        .any(|c| c.id == c2 && c.texte.is_none() && c.etat == "masque"));

    // Mis en lecture seule, l'élève lit mais ne commente plus ; la main rendue, il peut de nouveau.
    let p_h: Uuid = sqlx::query_scalar("SELECT p.id FROM ent_personne p JOIN ent_eleve_compte c ON c.etablissement_id = p.etablissement_id AND c.eleve_id = p.eleve_id
          WHERE c.etablissement_id = $1 AND c.user_id = $2")
        .bind(etab).bind(h.user_id).fetch_one(m.ent.pool_verif()).await.unwrap();
    m.ent
        .espaces_membre_geler(etab, prof, pr, espace, p_h, true, t)
        .await
        .unwrap();
    assert!(
        !m.ent
            .espaces_commentaires(etab, h.user_id, hr, element, t)
            .await
            .unwrap()
            .peut_commenter
    );
    assert!(m
        .ent
        .espaces_commenter(etab, h.user_id, hr, element, dire("quand même", None), t)
        .await
        .is_err());
    m.ent
        .espaces_membre_geler(etab, prof, pr, espace, p_h, false, t)
        .await
        .unwrap();
    assert!(
        m.ent
            .espaces_commentaires(etab, h.user_id, hr, element, t)
            .await
            .unwrap()
            .peut_commenter
    );

    // Ce qu'un élève a retiré ne revient pas à l'écran par un « rétablir ».
    m.ent
        .espaces_commentaire_retirer(etab, h.user_id, hr, c1, t)
        .await
        .unwrap();
    assert!(conflit(
        m.ent
            .espaces_commentaire_masquer(etab, prof, pr, c1, None, t)
            .await
    ));

    // Un signalement qui vise le professeur : il ne sait pas qui a signalé et ne peut pas le classer lui-même.
    let vise = crate::NouveauSignalement {
        cible_type: "element".into(),
        cible_id: element,
        motif: "autre".into(),
        detail: Some("de Harry".into()),
    };
    m.ent
        .espaces_signaler(etab, h.user_id, hr, vise, t)
        .await
        .unwrap();
    let s = m
        .ent
        .espaces_signalements(etab, prof, pr, t)
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.cible_type == "element")
        .unwrap();
    assert!(
        s.me_concerne
            && s.a_traiter
            && s.detail.is_none()
            && s.signale_par_nom == "un membre de l'espace"
    );
    assert!(m
        .ent
        .espaces_signalement_traiter(etab, prof, pr, s.id, "classer", t)
        .await
        .is_err());
    m.ent
        .espaces_signalement_traiter(etab, prof, pr, s.id, "transmettre", t)
        .await
        .unwrap();
    assert!(!m
        .ent
        .espaces_signalements(etab, prof, pr, t)
        .await
        .unwrap()
        .iter()
        .any(|x| x.a_traiter));
    let (cr, cpe) = (m.cpe.role.as_str(), m.cpe.user_id);
    let chez_cpe = m.ent.espaces_signalements(etab, cpe, cr, t).await.unwrap();
    assert!(
        chez_cpe[0].id == s.id && chez_cpe[0].a_traiter && chez_cpe[0].detail.is_some(),
        "ce qui est transmis arrive en tête"
    );
    m.ent
        .espaces_signalement_traiter(etab, cpe, cr, s.id, "classer", t)
        .await
        .unwrap();

    // Fermer les commentaires.
    m.ent
        .espaces_commentaires_regler(etab, prof, pr, espace, false, t)
        .await
        .unwrap();
    assert!(m
        .ent
        .espaces_commenter(etab, h.user_id, hr, element, dire("encore", None), t)
        .await
        .is_err());
    m.ent
        .espaces_commenter(
            etab,
            prof,
            pr,
            element,
            dire("Commentaires fermés.", None),
            t,
        )
        .await
        .unwrap();

    // Recherche sans accents, limitée à ce qu'on peut ouvrir.
    let r = m
        .ent
        .espaces_rechercher(etab, h.user_id, hr, "eruption", t)
        .await
        .unwrap();
    assert!(r.iter().any(|x| x.id == element && !x.dossier));
    let r = m
        .ent
        .espaces_rechercher(etab, h.user_id, hr, "volcan", t)
        .await
        .unwrap();
    assert!(r.iter().any(|x| x.id == dossier && x.dossier));
    assert!(m
        .ent
        .espaces_rechercher(etab, m.autre.user_id, m.autre.role.as_str(), "eruption", t)
        .await
        .unwrap()
        .is_empty());

    // Un document masqué disparaît des résultats et de la lecture des autres élèves ; illicite, il n'est plus servi à personne.
    m.ent
        .espaces_element_masquer(etab, prof, pr, element, Some("illicite".into()), t)
        .await
        .unwrap();
    assert!(m
        .ent
        .espaces_rechercher(etab, h.user_id, hr, "eruption", t)
        .await
        .unwrap()
        .is_empty());
    assert!(introuvable(
        m.ent
            .espaces_commentaires(etab, h.user_id, hr, element, t)
            .await
    ));
    assert!(introuvable(
        m.ent
            .espaces_lien_telechargement(etab, prof, pr, element, None, t)
            .await
    ));
    m.ent
        .espaces_element_masquer(etab, prof, pr, element, None, t)
        .await
        .unwrap();
    m.ent
        .espaces_lien_telechargement(etab, prof, pr, element, None, t)
        .await
        .unwrap();
}

#[tokio::test]
async fn et8_joindre_un_document_copie_la_version_et_respecte_les_deux_droits() {
    let Some((m, espace, comptes)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let (pr, prof) = (m.prof.role.as_str(), m.prof.user_id);
    let p = pdf_unique(900);
    let depot = DemandeDepot {
        dossier_id: None,
        nom: "enonce.pdf".into(),
        taille: p.len() as i64,
        mime: None,
        commentaire: None,
        si_existe: None,
    };
    deposer_et_analyser(&m.ent, etab, prof, pr, espace, depot, &p, t).await;
    let element: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_espace_element WHERE espace_id = $1 AND nom = 'enonce.pdf'",
    )
    .bind(espace)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    fiches_eleves(&m).await;
    let h = &comptes[0];
    let h_eleve: Uuid = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(h.user_id)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    let cmd = domain_eleve::OuvrirFil {
        etablissement_id: etab,
        eleve_id: h_eleve,
        sujet: "Pour jeudi".into(),
        premier_message: "Voici l'énoncé.".into(),
        actor_user_id: prof,
    };
    let (_, message) = m.ent.ouvrir_fil_for_actor(pr, cmd).await.unwrap();
    // Le professeur joint le document de son cours à son message : la pièce porte le nom du document.
    let piece = m
        .ent
        .espaces_joindre_au_message(etab, prof, pr, element, message.id, t)
        .await
        .unwrap();
    assert_eq!(piece.nom, "enonce.pdf");
    // Un collègue qui n'est pas membre de l'espace ne peut pas s'en servir, même pour ses propres messages.
    assert!(introuvable(
        m.ent
            .espaces_joindre_au_message(
                etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                element,
                message.id,
                t
            )
            .await
    ));
    // L'élève ne joint pas à un travail qui n'existe pas.
    let a = crate::Acteur {
        etablissement_id: etab,
        user_id: h.user_id,
        role: h.role.as_str(),
    };
    assert!(m
        .ent
        .espaces_joindre_a_la_remise(&a, element, Uuid::new_v4(), t)
        .await
        .is_err());
}

/// ET9, ET11 : un effacement se propose et se valide à deux, la condition est revérifiée à la seconde signature, un gel
/// l'arrête ; après trente jours, les documents masqués et les commentaires partent aussi.
#[tokio::test]
async fn et11_effacement_a_deux_signatures_gel_et_fin_des_preuves() {
    let Some((m, espace, _)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let (pr, prof) = (m.prof.role.as_str(), m.prof.user_id);
    let (dr, dir) = (m.direction.role.as_str(), m.direction.user_id);
    let racine = |nom: &str, taille: usize| DemandeDepot {
        dossier_id: None,
        nom: nom.into(),
        taille: taille as i64,
        mime: None,
        commentaire: None,
        si_existe: None,
    };
    let p = pdf_unique(910);
    deposer_et_analyser(
        &m.ent,
        etab,
        prof,
        pr,
        espace,
        racine("ancien.pdf", p.len()),
        &p,
        t,
    )
    .await;
    let element: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_espace_element WHERE espace_id = $1 AND nom = 'ancien.pdf'",
    )
    .bind(espace)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    m.ent
        .espaces_commenter(
            etab,
            prof,
            pr,
            element,
            crate::NouveauCommentaire {
                texte: "À revoir".into(),
                parent_id: None,
            },
            t,
        )
        .await
        .unwrap();
    m.ent
        .espaces_element_masquer(etab, prof, pr, element, Some("autre".into()), t)
        .await
        .unwrap();
    m.ent
        .espaces_cours_archiver(etab, prof, pr, espace, t)
        .await
        .unwrap();

    // Trop récent, puis proposable ; le professeur n'a pas accès au tableau.
    assert!(m.ent.espaces_tableau(etab, prof, pr, t).await.is_err());
    assert!(invalide(
        m.ent
            .espaces_lot_proposer(etab, dir, dr, vec![espace], t)
            .await
    ));
    let tard = t + Duration::days(400);
    let lot = m
        .ent
        .espaces_lot_proposer(etab, dir, dr, vec![espace], tard)
        .await
        .unwrap();
    assert!(
        m.ent
            .espaces_lot_traiter(etab, dir, dr, lot, true, tard)
            .await
            .is_err(),
        "jamais seul"
    );

    // Une seconde personne de la direction.
    let second = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', 'Seconde signature', now(), now())")
        .bind(second).bind(format!("{second}@essai.test")).execute(m.ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_membership (etablissement_id, user_id, role, created_at) VALUES ($1, $2, 'direction', now())")
        .bind(etab).bind(second).execute(m.ent.pool_verif()).await.unwrap();
    collegue(&m.ent, etab, second).await;

    // La durée est allongée entre les deux signatures : rien ne part.
    m.ent
        .espaces_conservation_regler(etab, dir, dr, 24, tard)
        .await
        .unwrap();
    assert_eq!(
        m.ent
            .espaces_lot_traiter(etab, second, dr, lot, true, tard)
            .await
            .unwrap(),
        0
    );
    m.ent
        .espaces_conservation_regler(etab, dir, dr, 12, tard)
        .await
        .unwrap();

    // Un gel posé après la proposition l'arrête aussi ; levé, un nouveau lot aboutit.
    let lot = m
        .ent
        .espaces_lot_proposer(etab, dir, dr, vec![espace], tard)
        .await
        .unwrap();
    m.ent
        .espaces_contentieux_poser(etab, dir, dr, espace, "Recours", tard)
        .await
        .unwrap();
    assert_eq!(
        m.ent
            .espaces_lot_traiter(etab, second, dr, lot, true, tard)
            .await
            .unwrap(),
        0
    );
    assert!(invalide(
        m.ent
            .espaces_lot_proposer(etab, dir, dr, vec![espace], tard)
            .await
    ));
    let gel = m
        .ent
        .espaces_tableau(etab, dir, dr, tard)
        .await
        .unwrap()
        .gros
        .into_iter()
        .find(|e| e.id == espace)
        .unwrap()
        .contentieux
        .unwrap();
    m.ent
        .espaces_contentieux_lever(etab, dir, dr, gel, tard)
        .await
        .unwrap();
    let lot = m
        .ent
        .espaces_lot_proposer(etab, dir, dr, vec![espace], tard)
        .await
        .unwrap();
    assert_eq!(
        m.ent
            .espaces_lot_traiter(etab, second, dr, lot, true, tard)
            .await
            .unwrap(),
        1
    );
    assert!(conflit(
        m.ent
            .espaces_lot_traiter(etab, second, dr, lot, true, tard)
            .await
    ));

    // Trente jours plus tard, plus rien : ni le document masqué, ni ses commentaires.
    m.ent
        .espaces_purger_corbeille(etab, 100, tard + Duration::days(31))
        .await
        .unwrap();
    let (etat, commentaires): (String, i64) = sqlx::query_as(
        "SELECT e.etat, (SELECT count(*) FROM ent_espace_commentaire c WHERE c.element_id = e.id) FROM ent_espace_element e WHERE e.id = $1",
    )
    .bind(element).fetch_one(m.ent.pool_verif()).await.unwrap();
    assert_eq!((etat.as_str(), commentaires), ("efface", 0));
}

/// ET10 : l'élève verse ses travaux, choisit qui les voit ; professeur et famille ne voient que ce qui leur est ouvert.
#[tokio::test]
async fn et10_portfolio_visibilite_propositions_et_version_figee() {
    let Some((m, espace, comptes)) = cours_ouvert_avec_eleves().await else {
        return;
    };
    let (etab, t) = (m.etab, m.maintenant);
    let (pr, prof) = (m.prof.role.as_str(), m.prof.user_id);
    fiches_eleves(&m).await;
    let (h, g) = (&comptes[0], &comptes[1]);
    let (hr, gr) = (h.role.as_str(), g.role.as_str());
    let h_eleve: Uuid = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(h.user_id)
    .fetch_one(m.ent.pool_verif())
    .await
    .unwrap();
    let racine = |nom: &str, taille: usize| DemandeDepot {
        dossier_id: None,
        nom: nom.into(),
        taille: taille as i64,
        mime: None,
        commentaire: None,
        si_existe: None,
    };
    let (p, q) = (pdf_unique(911), pdf_unique(912));
    deposer_et_analyser(
        &m.ent,
        etab,
        h.user_id,
        hr,
        espace,
        racine("mon-expose.pdf", p.len()),
        &p,
        t,
    )
    .await;
    deposer_et_analyser(
        &m.ent,
        etab,
        prof,
        pr,
        espace,
        racine("corrige.pdf", q.len()),
        &q,
        t,
    )
    .await;
    let id_de = |nom: &'static str| {
        let ent = &m.ent;
        async move {
            sqlx::query_scalar::<_, Uuid>(
                "SELECT id FROM ent_espace_element WHERE espace_id = $1 AND nom = $2",
            )
            .bind(espace)
            .bind(nom)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
        }
    };
    let (mien, du_prof) = (id_de("mon-expose.pdf").await, id_de("corrige.pdf").await);
    let fiche = |v: &str| crate::FichePortfolio {
        titre: "Mon exposé".into(),
        matiere: None,
        reflexion: None,
        visibilite: v.into(),
    };

    // On ne verse que ses propres travaux, une seule fois.
    assert!(m
        .ent
        .portfolio_verser(etab, h.user_id, hr, du_prof, fiche("moi"), t)
        .await
        .is_err());
    assert!(m
        .ent
        .portfolio_verser(etab, g.user_id, gr, mien, fiche("moi"), t)
        .await
        .is_err());
    let id = m
        .ent
        .portfolio_verser(etab, h.user_id, hr, mien, fiche("moi"), t)
        .await
        .unwrap();
    assert!(conflit(
        m.ent
            .portfolio_verser(etab, h.user_id, hr, mien, fiche("moi"), t)
            .await
    ));

    // « Moi seulement » : le professeur ne voit rien et n'a pas de lien ; un collègue et un autre élève sont « introuvables ».
    assert!(m
        .ent
        .portfolio_voir(etab, prof, pr, Some(h_eleve), t)
        .await
        .unwrap()
        .elements
        .is_empty());
    assert!(introuvable(
        m.ent
            .portfolio_lien(etab, prof, pr, id, Some(h_eleve), t)
            .await
    ));
    assert!(introuvable(
        m.ent
            .portfolio_voir(
                etab,
                m.autre.user_id,
                m.autre.role.as_str(),
                Some(h_eleve),
                t
            )
            .await
    ));
    assert!(m
        .ent
        .portfolio_voir(etab, g.user_id, gr, Some(h_eleve), t)
        .await
        .is_err());
    m.ent
        .portfolio_modifier(etab, h.user_id, hr, id, fiche("mes_professeurs"))
        .await
        .unwrap();
    assert!(introuvable(
        m.ent
            .portfolio_modifier(etab, g.user_id, gr, id, fiche("famille"))
            .await
    ));
    assert_eq!(
        m.ent
            .portfolio_voir(etab, prof, pr, Some(h_eleve), t)
            .await
            .unwrap()
            .elements
            .len(),
        1
    );
    m.ent
        .portfolio_lien(etab, prof, pr, id, Some(h_eleve), t)
        .await
        .unwrap();

    // Une proposition du professeur : l'élève décide, une fois.
    m.ent
        .portfolio_proposer(etab, prof, pr, du_prof, h_eleve, Some("À garder".into()), t)
        .await
        .unwrap();
    let vues = m
        .ent
        .portfolio_voir(etab, h.user_id, hr, None, t)
        .await
        .unwrap()
        .propositions;
    assert_eq!(vues.len(), 1);
    assert!(introuvable(
        m.ent
            .portfolio_repondre(etab, g.user_id, gr, vues[0].id, true, t)
            .await
    ));
    m.ent
        .portfolio_repondre(etab, h.user_id, hr, vues[0].id, true, t)
        .await
        .unwrap();
    assert!(introuvable(
        m.ent
            .portfolio_repondre(etab, h.user_id, hr, vues[0].id, false, t)
            .await
    ));
    let apres = m
        .ent
        .portfolio_voir(etab, h.user_id, hr, None, t)
        .await
        .unwrap();
    assert_eq!((apres.elements.len(), apres.propositions.len()), (2, 0));

    // Le document mis à la corbeille reste au portfolio tant que l'élève l'y garde ; retiré, il s'efface.
    m.ent
        .espaces_element_corbeille(etab, h.user_id, hr, mien, t)
        .await
        .unwrap();
    let plus_tard = t + Duration::days(31);
    m.ent
        .espaces_purger_corbeille(etab, 100, plus_tard)
        .await
        .unwrap();
    m.ent
        .portfolio_lien(etab, h.user_id, hr, id, None, plus_tard)
        .await
        .unwrap();
    m.ent
        .portfolio_retirer(etab, h.user_id, hr, id, plus_tard)
        .await
        .unwrap();
    m.ent
        .espaces_purger_corbeille(etab, 100, plus_tard)
        .await
        .unwrap();
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_espace_element WHERE id = $1")
        .bind(mien)
        .fetch_one(m.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "efface");
}
