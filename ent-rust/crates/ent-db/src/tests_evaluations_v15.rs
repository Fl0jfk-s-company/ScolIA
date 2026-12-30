//! Socle 21, lot V15 « secrétariat des bulletins » : tests sur base (feature `labo`). Sans `ENT_DATABASE_URL`, ignorés
//! en local (échec en CI).
//!
//! Le défaut récurrent des contre-revues est la fuite « qui voit quoi » : chaque scénario vérifie d'abord ce qui ne
//! doit PAS sortir (responsable sous interdiction, responsable sans le droit, foyer séparé, note non publiée, motif de
//! protection) avant ce qui doit sortir. Instants : `maintenant_t()` (le monde vit dans l'année courante, comme S2-7),
//! jamais une heure codée en dur dans une règle.

use super::*;
use crate::seed::LaboCast;
use crate::tests_evaluations::{
    devoir, labo, maintenant_t, monde, r, statut, GrilleHistorique, Monde,
};
use chrono::{Duration, NaiveDate};
use domain_eleve::DomainError;
use ent_types::evaluations::*;
use ent_types::evaluations_v15::*;
use uuid::Uuid;

const DIR: &str = "direction";
const ADF: &str = "administratif";

async fn exec(ent: &PgEnt, sql: &str, binds: &[Uuid]) {
    let mut q = sqlx::query(sql);
    for b in binds {
        q = q.bind(*b);
    }
    q.execute(ent.pool_verif()).await.unwrap();
}

/// Une personne SANS compte, avec ou sans adresse, rattachée à un foyer.
async fn personne(ent: &PgEnt, etab: Uuid, nom: &str, adresse: Option<&str>) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, adresse) VALUES ($1, $2, $3, 'Test', $4)")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .bind(adresse)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

async fn foyer(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    exec(
        ent,
        "INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, 'foyer V15')",
        &[id, etab],
    )
    .await;
    id
}

async fn lier(ent: &PgEnt, etab: Uuid, eleve: Uuid, personne: Uuid, foyer: Uuid) {
    exec(
        ent,
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id, foyer_id, lien, peut_voir_notes)
         VALUES ($1, $2, $3, NULL, $4, $5, 'responsable', true)",
        &[Uuid::new_v4(), etab, eleve, personne, foyer],
    )
    .await;
}

/// Interdiction de communication active (fondement : décision de justice, motif non posé).
async fn interdire(ent: &PgEnt, etab: Uuid, eleve: Uuid, personne: Option<Uuid>, decideur: Uuid) {
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, personne_libelle, objet, fondement,
                                             consigne, du, decide_par)
         VALUES ($1, $2, $3, $4, CASE WHEN $4::uuid IS NULL THEN 'Personne non identifiée' END,
                 ARRAY['communication'], 'decision_justice', 'Ne rien transmettre', DATE '2000-01-01', $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(personne)
    .bind(decideur)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

async fn personne_du_compte(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

struct Famille {
    mere: Uuid,
    pere: Uuid,
    corner: Uuid,
    sans_adresse: Uuid,
}

/// Susan (1) et Michael (2) sont frère et sœur par leur mère (foyer F1, « 1 rue des Lilas ») ; le père de Susan vit
/// dans un AUTRE foyer à la même adresse écrite (F2) ; M. Corner (F3) est responsable de Michael, sous interdiction de
/// communication. Hannah (0) : `parent_lea` (compte, voit les notes) et `parent_tom` (compte, ne voit pas les notes).
async fn familles(ent: &PgEnt, cast: &LaboCast, m: &Monde) -> Famille {
    let etab = m.etab;
    let (f1, f2, f3) = (
        foyer(ent, etab).await,
        foyer(ent, etab).await,
        foyer(ent, etab).await,
    );
    let mere = personne(
        ent,
        etab,
        "Bones-Mere",
        Some("1 rue des Lilas\n75000 Paris"),
    )
    .await;
    let pere = personne(
        ent,
        etab,
        "Bones-Pere",
        Some("1  rue des Lilas 75000 PARIS"),
    )
    .await;
    let corner = personne(ent, etab, "Corner-Pere", Some("9 avenue Protegee")).await;
    let sans_adresse = personne(ent, etab, "Sans-Adresse", None).await;
    lier(ent, etab, m.eleves[1], mere, f1).await;
    lier(ent, etab, m.eleves[2], mere, f1).await;
    lier(ent, etab, m.eleves[1], pere, f2).await;
    lier(ent, etab, m.eleves[2], corner, f3).await;
    interdire(ent, etab, m.eleves[2], Some(corner), cast.direction.user_id).await;
    Famille {
        mere,
        pere,
        corner,
        sans_adresse,
    }
}

/// Notes publiées pour les trois élèves, une appréciation qui cite Susan dans celle de Hannah, période fermée,
/// bulletins générés (version 1).
async fn periode_prete(ent: &PgEnt, cast: &LaboCast, m: &Monde) -> Uuid {
    let (etab, prof) = (m.etab, cast.prof.user_id);
    let d1 = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Contrôle V15", 1.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d1.id,
        &SaisieGrilleBody {
            resultats: vec![
                r(m.eleves[0], "note", Some(14.0)),
                r(m.eleves[1], "note", Some(12.0)),
                r(m.eleves[2], "note", Some(9.0)),
            ],
        },
    )
    .await
    .unwrap();
    ent.publier_devoir_for_actor(etab, prof, "prof", d1.id)
        .await
        .unwrap();
    ent.saisir_appreciation_eva_for_actor(
        etab,
        prof,
        "prof",
        &AppreciationBody {
            eleve_id: m.eleves[0],
            periode_id: m.periode,
            matiere_id: Some(m.maths),
            texte: "Bon trimestre, travaille bien avec Susan.".into(),
        },
    )
    .await
    .unwrap();
    statut(ent, cast, m, "fermee").await;
    let gen = ent
        .generer_bulletins_for_actor(
            etab,
            cast.direction.user_id,
            DIR,
            &GenererBulletinsBody {
                classe_id: m.classe,
                periode_id: m.periode,
                motif: None,
                sans_conseil: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(gen.bulletins.len(), 3);
    d1.id
}

fn introuvable_ou_interdit<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Forbidden) | Err(EntDbError::Domain(DomainError::NotFound))
    )
}

fn codes(c: &ControleBulletinsDto, eleve: Uuid) -> Vec<String> {
    c.lignes
        .iter()
        .filter(|l| l.eleve_id == eleve)
        .map(|l| l.code.clone())
        .collect()
}

async fn bulletin_publie(ent: &PgEnt, etab: Uuid, eleve: Uuid, periode: Uuid) -> (Uuid, i32) {
    sqlx::query_as("SELECT id, version FROM ent_bulletin WHERE etablissement_id = $1 AND eleve_id = $2 AND periode_id = $3 AND statut = 'publie'")
        .bind(etab)
        .bind(eleve)
        .bind(periode)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn du_controle_au_lot_d_impression_sans_fuite() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let fam = familles(&ent, &cast, &m).await;
    let (etab, dir, adf) = (m.etab, cast.direction.user_id, cast.administratif.user_id);
    let (hannah, susan, michael) = (m.eleves[0], m.eleves[1], m.eleves[2]);
    let t0 = maintenant_t();
    let body = ControlerBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
    };

    // Droits : ni professeur, ni famille, ni élève ne lancent le contrôle.
    for (u, role) in [
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
    ] {
        assert!(matches!(
            ent.eva_v15_controler_for_actor(etab, u, role, &body, t0)
                .await,
            Err(EntDbError::Forbidden)
        ));
    }

    // Avant génération : chaque élève est bloqué (bulletin absent) ; programmation impossible.
    let c0 = ent
        .eva_v15_controler_for_actor(etab, adf, ADF, &body, t0)
        .await
        .unwrap();
    assert_eq!(c0.nb_eleves, 3);
    for e in &m.eleves {
        assert!(codes(&c0, *e).contains(&"bulletin_absent".to_string()));
    }
    assert!(matches!(
        ent.eva_v15_programmer_for_actor(
            etab,
            dir,
            DIR,
            &ProgrammerPublicationBody {
                classe_id: m.classe,
                periode_id: m.periode,
                controle_id: c0.id,
                publier_a: t0 + Duration::hours(1),
                remise_main_propre_le: None,
            },
            t0
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    let _ = periode_prete(&ent, &cast, &m).await;
    let c1 = ent
        .eva_v15_controler_for_actor(etab, adf, ADF, &body, maintenant_t())
        .await
        .unwrap();
    assert_eq!(c1.nb_bloquants, 0, "aucun bloquant : {:?}", c1.lignes);
    // Le prénom d'un autre élève est signalé, sans recopier le texte de l'appréciation.
    let l = c1
        .lignes
        .iter()
        .find(|l| l.eleve_id == hannah && l.code == "prenom_autre_eleve")
        .expect("prénom signalé");
    assert_eq!(l.gravite, "avertissement");
    assert!(!l.detail.as_deref().unwrap_or("").contains("Susan"));
    // Jamais de fondement, de consigne ni de motif de protection dans le contrôle.
    for l in &c1.lignes {
        let txt = format!("{} {}", l.libelle, l.detail.clone().unwrap_or_default()).to_lowercase();
        assert!(
            !txt.contains("justice") && !txt.contains("ne rien transmettre"),
            "{txt}"
        );
    }

    // Programmation : direction seulement ; heure à venir ; une seule active.
    let prog = ProgrammerPublicationBody {
        classe_id: m.classe,
        periode_id: m.periode,
        controle_id: c1.id,
        publier_a: maintenant_t() + Duration::hours(1),
        remise_main_propre_le: NaiveDate::from_ymd_opt(2031, 12, 15),
    };
    assert!(matches!(
        ent.eva_v15_programmer_for_actor(etab, adf, ADF, &prog, maintenant_t())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let p = ent
        .eva_v15_programmer_for_actor(etab, dir, DIR, &prog, maintenant_t())
        .await
        .unwrap();
    assert_eq!(p.statut, "programmee");
    assert!(matches!(
        ent.eva_v15_programmer_for_actor(etab, dir, DIR, &prog, maintenant_t())
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Rien ne part avant l'heure ; la famille ne voit rien.
    let r0 = ent
        .eva_v15_executer_programmations(etab, maintenant_t())
        .await
        .unwrap();
    assert_eq!((r0.executees, r0.bulletins_publies), (0, 0));
    assert!(ent
        .bulletins_eleve_for_actor(etab, cast.parent_lea.user_id, "parent", hannah)
        .await
        .unwrap()
        .is_empty());
    // La date de mise en ligne est figée en base.
    assert!(sqlx::query(
        "UPDATE eva_v15_programmation SET publier_a = publier_a - interval '1 hour' WHERE id = $1"
    )
    .bind(p.id)
    .execute(ent.pool_verif())
    .await
    .is_err());

    let r1 = ent
        .eva_v15_executer_programmations(etab, maintenant_t() + Duration::hours(2))
        .await
        .unwrap();
    assert_eq!((r1.executees, r1.echouees, r1.bulletins_publies), (1, 0, 3));
    let p = ent
        .eva_v15_programmations_for_actor(etab, adf, ADF, m.classe, m.periode)
        .await
        .unwrap();
    assert_eq!(
        (p[0].statut.as_str(), p[0].nb_publies),
        ("executee", Some(3))
    );

    // Destinataires figés (R-V47) : Hannah → parent_lea (ENT), jamais parent_tom (sans le droit) ; Michael → sa mère
    // (papier), jamais M. Corner (interdiction).
    let (b_h, _) = bulletin_publie(&ent, etab, hannah, m.periode).await;
    let (b_m, _) = bulletin_publie(&ent, etab, michael, m.periode).await;
    let dest = |b: Uuid| {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query_as::<_, (Option<Uuid>, Option<Uuid>, String)>(
                "SELECT personne_id, user_id, canal FROM eva_v15_destinataire WHERE bulletin_id = $1 ORDER BY canal")
                .bind(b).fetch_all(&pool).await.unwrap()
        }
    };
    let dh = dest(b_h).await;
    assert_eq!(dh.len(), 1);
    assert_eq!(
        (dh[0].1, dh[0].2.as_str()),
        (Some(cast.parent_lea.user_id), "ent")
    );

    // B6 (BUL-207 à 209) : non ouvert tant que la mère n'a rien lu ; relance après sept jours, une fois par semaine.
    let plus_tard = maintenant_t() + Duration::days(8);
    let no = ent
        .eva_v15_non_ouverts_for_actor(etab, adf, ADF, m.classe, m.periode, plus_tard)
        .await
        .unwrap();
    assert!(no.lignes.iter().any(|l| l.bulletin_id == b_h), "{no:?}");
    let r = ent
        .eva_v15_relancer_non_ouverts_for_actor(etab, adf, ADF, m.classe, m.periode, plus_tard)
        .await
        .unwrap();
    assert!(r.relances >= 1);
    let r = ent
        .eva_v15_relancer_non_ouverts_for_actor(etab, adf, ADF, m.classe, m.periode, plus_tard)
        .await
        .unwrap();
    assert_eq!(r.relances, 0);
    ent.bulletin_pdf_for_actor(etab, cast.parent_lea.user_id, "parent", b_h)
        .await
        .unwrap();
    let no = ent
        .eva_v15_non_ouverts_for_actor(etab, adf, ADF, m.classe, m.periode, plus_tard)
        .await
        .unwrap();
    assert!(!no.lignes.iter().any(|l| l.bulletin_id == b_h));
    assert_eq!(
        ent.eva_v15_ajouter_destinataires_for_actor(etab, adf, ADF, b_h, plus_tard)
            .await
            .unwrap()
            .ajoutes,
        0
    );
    // Remise : jamais avant la publication, à un destinataire seulement ; deux clics ne font qu'une ligne.
    let remise = |jour: NaiveDate, user_id: Option<Uuid>| RemiseBulletinBody {
        qualite: "responsable".into(),
        user_id,
        remis_le: jour,
    };
    let publie = maintenant_t().date_naive() + Duration::days(1);
    let mere = Some(cast.parent_lea.user_id);
    assert!(ent
        .eva_v15_noter_remise_for_actor(
            etab,
            adf,
            ADF,
            b_h,
            &remise(publie - Duration::days(3), mere),
            plus_tard
        )
        .await
        .is_err());
    assert!(ent
        .eva_v15_noter_remise_for_actor(etab, adf, ADF, b_h, &remise(publie, Some(adf)), plus_tard)
        .await
        .is_err());
    for _ in 0..2 {
        ent.eva_v15_noter_remise_for_actor(etab, adf, ADF, b_h, &remise(publie, mere), plus_tard)
            .await
            .unwrap();
    }
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM eva_v15_remise WHERE bulletin_id = $1")
        .bind(b_h)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 1);
    // Parents séparés : le bulletin remis à l'un attend toujours l'autre.
    let pere = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO eva_v15_destinataire (id, etablissement_id, bulletin_id, eleve_id, qualite, personne_id, user_id, canal)
         SELECT gen_random_uuid(), etablissement_id, id, eleve_id, 'responsable', $2, $2, 'ent' FROM ent_bulletin WHERE id = $1",
    )
    .bind(b_h)
    .bind(pere)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let no = ent
        .eva_v15_non_ouverts_for_actor(etab, adf, ADF, m.classe, m.periode, plus_tard)
        .await
        .unwrap();
    assert!(
        no.lignes
            .iter()
            .any(|l| l.bulletin_id == b_h && l.destinataire_user_id == pere),
        "{no:?}"
    );
    assert!(matches!(
        ent.eva_v15_non_ouverts_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            m.classe,
            m.periode,
            plus_tard
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let dm = dest(b_m).await;
    assert_eq!(dm, vec![(Some(fam.mere), None, "papier".to_string())]);
    // Journal en ajout seul.
    assert!(
        sqlx::query("DELETE FROM eva_v15_destinataire WHERE bulletin_id = $1")
            .bind(b_m)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Lecture famille : parent_lea lit ; parent_tom non.
    assert_eq!(
        ent.bulletins_eleve_for_actor(etab, cast.parent_lea.user_id, "parent", hannah)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(introuvable_ou_interdit(
        ent.bulletin_pdf_for_actor(etab, cast.parent_tom.user_id, "parent", b_h)
            .await
    ));

    // Lot initial : la mère reçoit Susan ET Michael dans une seule enveloppe ; le père de Susan, d'un autre foyer à la
    // même adresse, a la sienne (R-27) ; M. Corner n'apparaît nulle part.
    let (lot, pdf) = ent
        .eva_v15_produire_lot_for_actor(
            etab,
            adf,
            ADF,
            &ProduireLotBody {
                classe_id: m.classe,
                periode_id: m.periode,
                nature: "initial".into(),
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert_eq!((lot.nb_envois, lot.nb_bulletins, lot.nb_ecartes), (2, 3, 0));
    let env_mere = lot
        .enveloppes
        .iter()
        .find(|e| e.destinataires.iter().any(|d| d.contains("Bones-Mere")))
        .unwrap();
    assert_eq!(
        env_mere.bulletins.len(),
        2,
        "fratrie dans une seule enveloppe"
    );
    assert_eq!(
        env_mere.destinataires.len(),
        1,
        "jamais deux foyers dans une enveloppe"
    );
    assert!(lot
        .enveloppes
        .iter()
        .all(|e| !e.adresse.contains("Protegee")));
    assert!(lot
        .enveloppes
        .iter()
        .flat_map(|e| e.destinataires.iter())
        .all(|d| !d.contains("Corner")));
    assert!(lot.nb_pages >= 3);

    // R-V39 : une interdiction posée APRÈS la publication écarte le père à l'impression suivante (un nombre, pas un nom).
    interdire(&ent, etab, susan, Some(fam.pere), dir).await;
    let (lot2, _) = ent
        .eva_v15_produire_lot_for_actor(
            etab,
            adf,
            ADF,
            &ProduireLotBody {
                classe_id: m.classe,
                periode_id: m.periode,
                nature: "initial".into(),
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    assert_eq!((lot2.nb_envois, lot2.nb_ecartes), (1, 1));
    assert!(lot2
        .enveloppes
        .iter()
        .flat_map(|e| e.destinataires.iter())
        .all(|d| !d.contains("Bones-Pere")));

    // Guichet (EVA-244) : M. Corner et le père ne peuvent rien recevoir ; bandeau sans fondement ni motif.
    let g = ent
        .eva_v15_guichet_for_actor(etab, adf, ADF, michael, maintenant_t())
        .await
        .unwrap();
    let gc = g
        .personnes
        .iter()
        .find(|p| p.personne_id == fam.corner)
        .unwrap();
    assert!(!gc.peut_recevoir);
    assert_eq!(
        gc.bandeau.as_deref(),
        Some(evaluations_v15::BANDEAU_RESTRICTION)
    );
    assert!(
        g.personnes
            .iter()
            .find(|p| p.personne_id == fam.mere)
            .unwrap()
            .peut_recevoir
    );
    assert!(matches!(
        ent.eva_v15_guichet_for_actor(etab, cast.prof.user_id, "prof", michael, maintenant_t())
            .await,
        Err(EntDbError::Forbidden)
    ));

    // EVA-250 : relevés de la classe en un PDF, un élève par page ; le professeur n'y a pas accès.
    let releves = ProduireRelevesBody {
        classe_id: m.classe,
        periode_id: m.periode,
    };
    let (_, pdf) = ent
        .eva_v15_releves_lot_for_actor(etab, adf, ADF, &releves)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert!(
        crate::evaluations_v15::pages_pdf(&pdf) >= 3,
        "un élève par page au moins"
    );
    assert!(matches!(
        ent.eva_v15_releves_lot_for_actor(etab, cast.prof.user_id, "prof", &releves)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Duplicata (EVA-251) : la mère l'obtient ; le père (interdit) et M. Corner (sans lien avec Susan) : refus neutre.
    let (b_s, _) = bulletin_publie(&ent, etab, susan, m.periode).await;
    let dup = |p: Option<Uuid>, q: &str| DuplicataBody {
        bulletin_id: b_s,
        demandeur_qualite: q.into(),
        demandeur_personne_id: p,
    };
    let (nom, octets) = ent
        .eva_v15_duplicata_for_actor(
            etab,
            adf,
            ADF,
            &dup(Some(fam.mere), "responsable"),
            maintenant_t(),
        )
        .await
        .unwrap();
    assert!(nom.starts_with("duplicata-") && octets.starts_with(b"%PDF"));
    for p in [fam.pere, fam.corner, fam.sans_adresse] {
        assert!(matches!(
            ent.eva_v15_duplicata_for_actor(
                etab,
                adf,
                ADF,
                &dup(Some(p), "responsable"),
                maintenant_t()
            )
            .await,
            Err(EntDbError::SaisieInvalide(_))
        ));
    }
    ent.eva_v15_duplicata_for_actor(etab, adf, ADF, &dup(None, "eleve"), maintenant_t())
        .await
        .unwrap();
    let (n_dup,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM eva_v15_duplicata WHERE bulletin_id = $1")
            .bind(b_s)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n_dup, 2, "un refus ne laisse aucun duplicata");

    // Un responsable sous interdiction ne lit plus le bulletin, même si son lien ouvre encore les notes.
    let doc_b = ent
        .list_documents_meta_eleve_for_actor(etab, dir, DIR, hannah)
        .await
        .unwrap()
        .into_iter()
        .map(|(d, _)| d)
        .find(|d| d.source == "bulletin")
        .expect("le bulletin publié est déposé au tiroir famille");
    let lea = cast.parent_lea.user_id;
    assert!(
        ent.actor_can_read_document(etab, lea, "parent", &doc_b)
            .await
            .unwrap(),
        "lisible avant l'interdiction"
    );
    let lea_p = personne_du_compte(&ent, etab, hannah, lea).await;
    interdire(&ent, etab, hannah, Some(lea_p), dir).await;
    // E1 : le même PDF n'est plus lisible par le dossier documentaire, ni même listé.
    assert!(!ent
        .actor_can_read_document(etab, lea, "parent", &doc_b)
        .await
        .unwrap());
    // D-342 : c'est désormais tout le dossier documentaire qui se ferme, pas le seul bulletin.
    assert!(introuvable_ou_interdit(
        ent.list_documents_meta_eleve_for_actor(etab, lea, "parent", hannah)
            .await
    ));
    assert!(introuvable_ou_interdit(
        ent.bulletins_eleve_for_actor(etab, cast.parent_lea.user_id, "parent", hannah)
            .await
    ));
    assert!(introuvable_ou_interdit(
        ent.bulletin_pdf_for_actor(etab, cast.parent_lea.user_id, "parent", b_h)
            .await
    ));
    assert!(introuvable_ou_interdit(
        ent.bulletin_detail_for_actor(etab, cast.parent_lea.user_id, "parent", b_h)
            .await
    ));
    // Les anciennes routes (appréciations, compétences) se ferment avec le bulletin.
    assert!(introuvable_ou_interdit(
        ent.list_appreciations_for_actor(etab, lea, "parent", hannah, None)
            .await
    ));
    assert!(introuvable_ou_interdit(
        ent.list_evaluations_eleve_for_actor(lea, etab, "parent", hannah, None)
            .await
    ));
    // Le personnel, lui, lit toujours.
    ent.bulletin_detail_for_actor(etab, dir, DIR, b_h)
        .await
        .unwrap();
}

#[tokio::test]
async fn rectificatif_archives_registre_et_transfert() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let fam = familles(&ent, &cast, &m).await;
    let (etab, dir, adf, prof) = (
        m.etab,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.prof.user_id,
    );
    let (susan, michael) = (m.eleves[1], m.eleves[2]);
    let d1 = periode_prete(&ent, &cast, &m).await;
    // Ordonnance de protection visant parent_lea, d'objet « visite » seulement (pas « communication ») : l'établissement
    // est caché (CE-73), donc ni destinataire figé, ni avis « bulletin publié », ni lecture.
    let lea = cast.parent_lea.user_id;
    let lea_p = personne_du_compte(&ent, etab, m.eleves[0], lea).await;
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1, $2, $3, $4, ARRAY['visite'], 'ordonnance_protection', 'Établissement caché', DATE '2000-01-01', $5)",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(m.eleves[0]).bind(lea_p).bind(dir)
    .execute(ent.pool_verif()).await.unwrap();
    ent.publier_bulletins_for_actor(
        etab,
        dir,
        DIR,
        &PublierBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
        },
    )
    .await
    .unwrap();
    ent.distributeur(crate::outbox::ConfigDistribution {
        taille_lot: 200,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    })
    .distribuer_tout()
    .await
    .unwrap();
    let avis = ent.mes_notifications(etab, lea, 200).await.unwrap();
    assert!(
        avis.iter().all(|n| n.kind != "bulletin_publie"),
        "aucun avis à la personne visée par l'ordonnance"
    );
    let (b_h, _) = bulletin_publie(&ent, etab, m.eleves[0], m.periode).await;
    let (n_lea,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM eva_v15_destinataire WHERE bulletin_id = $1 AND user_id = $2",
    )
    .bind(b_h)
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n_lea, 0);
    assert!(introuvable_ou_interdit(
        ent.bulletin_pdf_for_actor(etab, lea, "parent", b_h).await
    ));
    let (b_s1, v) = bulletin_publie(&ent, etab, susan, m.periode).await;
    assert_eq!(v, 1);

    // Rien à renvoyer tant qu'aucune version 2 n'existe.
    let (vide, _) = ent
        .eva_v15_produire_lot_for_actor(
            etab,
            adf,
            ADF,
            &ProduireLotBody {
                classe_id: m.classe,
                periode_id: m.periode,
                nature: "rectificatif".into(),
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    assert_eq!((vide.nb_envois, vide.nb_bulletins), (0, 0));

    // Correction de la note de Susan : version 2, publiée ; le renvoi ne vise que Susan et ses destinataires papier
    // de la version 1 (mère et père), relus à l'instant : le père, interdit entre-temps, est écarté.
    statut(&ent, &cast, &m, "ouverte").await;
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d1,
        &SaisieGrilleBody {
            resultats: vec![r(susan, "note", Some(13.0))],
        },
    )
    .await
    .unwrap();
    ent.publier_devoir_for_actor(etab, prof, "prof", d1)
        .await
        .ok();
    statut(&ent, &cast, &m, "fermee").await;
    ent.generer_bulletins_for_actor(
        etab,
        dir,
        DIR,
        &GenererBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
            motif: Some("Correction d'une note".into()),
            sans_conseil: false,
        },
    )
    .await
    .unwrap();
    ent.publier_bulletins_for_actor(
        etab,
        dir,
        DIR,
        &PublierBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
        },
    )
    .await
    .unwrap();
    let (b_s2, v2) = bulletin_publie(&ent, etab, susan, m.periode).await;
    assert_eq!(v2, 2);
    interdire(&ent, etab, susan, Some(fam.pere), dir).await;
    let (rect, _) = ent
        .eva_v15_produire_lot_for_actor(
            etab,
            adf,
            ADF,
            &ProduireLotBody {
                classe_id: m.classe,
                periode_id: m.periode,
                nature: "rectificatif".into(),
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    assert_eq!(
        (rect.nb_envois, rect.nb_bulletins, rect.nb_ecartes),
        (1, 1, 1)
    );
    assert!(rect.enveloppes[0].bulletins[0].contains("version 2"));
    assert!(rect.enveloppes[0].destinataires[0].contains("Bones-Mere"));

    // Duplicata d'une version remplacée : refusé (seule la version publiée se délivre).
    assert!(matches!(
        ent.eva_v15_duplicata_for_actor(
            etab,
            adf,
            ADF,
            &DuplicataBody {
                bulletin_id: b_s1,
                demandeur_qualite: "eleve".into(),
                demandeur_personne_id: None
            },
            maintenant_t()
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // Archives (EVA-252) : recherche journalisée par le NOM des critères, jamais leur valeur ; personnel du secrétariat.
    let crit = RechercheArchivesBody {
        nom: Some("Bon".into()),
        ..Default::default()
    };
    assert!(matches!(
        ent.eva_v15_rechercher_archives_for_actor(etab, prof, "prof", &crit, maintenant_t())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.eva_v15_rechercher_archives_for_actor(
            etab,
            adf,
            ADF,
            &RechercheArchivesBody::default(),
            maintenant_t()
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let res = ent
        .eva_v15_rechercher_archives_for_actor(etab, adf, ADF, &crit, maintenant_t())
        .await
        .unwrap();
    let s = res
        .iter()
        .find(|e| e.eleve_id == susan)
        .expect("Susan trouvée");
    assert_eq!(
        s.bulletins
            .iter()
            .map(|b| b.bulletin_id)
            .collect::<Vec<_>>(),
        vec![b_s2],
        "seule la version publiée"
    );
    let (crit_db,): (Vec<String>,) = sqlx::query_as(
        "SELECT criteres FROM eva_v15_archive_recherche WHERE etablissement_id = $1 AND par_user_id = $2 ORDER BY recherche_le DESC LIMIT 1")
        .bind(etab).bind(adf).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(crit_db, vec!["nom".to_string()]);
    let (traces,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM eva_v15_archive_recherche r WHERE r.etablissement_id = $1 AND r::text ILIKE '%Bon%'")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(traces, 0, "la valeur cherchée n'est jamais journalisée");

    // Registre annuel (EVA-254) : versions publiées courantes, DUA 50 ans par défaut ; une reconstitution est une
    // nouvelle version.
    let reg = ent
        .eva_v15_constituer_registre_for_actor(
            etab,
            adf,
            ADF,
            &RegistreBody {
                annee_id: m.annee_eva,
                classe_id: m.classe,
                dua_ans: None,
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    assert_eq!((reg.version, reg.nb_bulletins, reg.dua_ans), (1, 3, 50));
    let (pieces,): (Vec<Uuid>,) = sqlx::query_as(
        "SELECT array_agg(bulletin_id) FROM eva_v15_registre_piece WHERE registre_id = $1",
    )
    .bind(reg.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(pieces.contains(&b_s2) && !pieces.contains(&b_s1));
    let reg2 = ent
        .eva_v15_constituer_registre_for_actor(
            etab,
            adf,
            ADF,
            &RegistreBody {
                annee_id: m.annee_eva,
                classe_id: m.classe,
                dua_ans: Some(10),
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    assert_eq!((reg2.version, reg2.dua_ans), (2, 10));
    assert!(matches!(
        ent.eva_v15_constituer_registre_for_actor(
            etab,
            adf,
            ADF,
            &RegistreBody {
                annee_id: m.annee_eva,
                classe_id: m.classe,
                dua_ans: Some(20)
            },
            maintenant_t()
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // Dossier de transfert (EVA-255) : départ enregistré exigé ; puis une note non publiée datée d'avant le départ
    // bloque le dossier (R-V42).
    assert!(matches!(
        ent.eva_v15_dossier_transfert_for_actor(etab, adf, ADF, michael, maintenant_t())
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    statut(&ent, &cast, &m, "ouverte").await;
    let d2 = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Non publié", 1.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d2.id,
        &SaisieGrilleBody {
            resultats: vec![r(michael, "note", Some(11.0))],
        },
    )
    .await
    .unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    sqlx::query("UPDATE ent_eleve SET date_sortie = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(michael)
        .bind(jour)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let e = ent
        .eva_v15_dossier_transfert_for_actor(etab, adf, ADF, michael, maintenant_t())
        .await
        .map(|(t, _, _)| t.id);
    assert!(matches!(e, Err(EntDbError::ConflitDossier(_))), "{e:?}");
    ent.publier_devoir_for_actor(etab, prof, "prof", d2.id)
        .await
        .unwrap();
    let (t, fichier, pdf) = ent
        .eva_v15_dossier_transfert_for_actor(etab, adf, ADF, michael, maintenant_t())
        .await
        .unwrap();
    assert_eq!((t.date_depart, t.nb_bulletins), (jour, 1));
    assert!(fichier.ends_with(".pdf") && pdf.starts_with(b"%PDF"));
    let (_, relu) = ent
        .eva_v15_fichier_for_actor(etab, adf, ADF, "transfert", t.id)
        .await
        .unwrap();
    assert_eq!(relu, pdf);
    assert!(matches!(
        ent.eva_v15_dossier_transfert_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            michael,
            maintenant_t()
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    // E2 : un élève en confidentialité renforcée est absent pour le secrétariat (tiers) : archives, guichet,
    // duplicata ; la direction le voit.
    let (nom_s,): (String,) = sqlx::query_as("SELECT nom FROM ent_eleve WHERE id = $1")
        .bind(susan)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let cherche = RechercheArchivesBody {
        nom: Some(nom_s),
        ..Default::default()
    };
    let trouve = |v: &Vec<EleveArchiveDto>| v.iter().any(|e| e.eleve_id == susan);
    assert!(trouve(
        &ent.eva_v15_rechercher_archives_for_actor(etab, adf, ADF, &cherche, maintenant_t())
            .await
            .unwrap()
    ));
    ent.poser_confidentialite_a(
        DIR,
        crate::eleve_confidentialite::PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: susan,
            motif: "décision de justice".into(),
            mesures: vec![],
            du: Some(ent.aujourdhui_etablissement(etab).await.unwrap()),
            au: None,
            acteur: dir,
        },
        maintenant_t(),
    )
    .await
    .unwrap();
    assert!(!trouve(
        &ent.eva_v15_rechercher_archives_for_actor(etab, adf, ADF, &cherche, maintenant_t())
            .await
            .unwrap()
    ));
    assert!(trouve(
        &ent.eva_v15_rechercher_archives_for_actor(etab, dir, DIR, &cherche, maintenant_t())
            .await
            .unwrap()
    ));
    assert!(introuvable_ou_interdit(
        ent.eva_v15_guichet_for_actor(etab, adf, ADF, susan, maintenant_t())
            .await
    ));
    let dup_s = DuplicataBody {
        bulletin_id: b_s2,
        demandeur_qualite: "eleve".into(),
        demandeur_personne_id: None,
    };
    assert!(introuvable_ou_interdit(
        ent.eva_v15_duplicata_for_actor(etab, adf, ADF, &dup_s, maintenant_t())
            .await
    ));
    ent.eva_v15_guichet_for_actor(etab, dir, DIR, susan, maintenant_t())
        .await
        .unwrap();
    // E2 (c) : au contrôle, le secrétariat compte l'élève protégé sans le nommer ; la direction le voit.
    let ctl = ControlerBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
    };
    let c_dir = ent
        .eva_v15_controler_for_actor(etab, dir, DIR, &ctl, maintenant_t())
        .await
        .unwrap();
    let n_susan = c_dir.lignes.iter().filter(|l| l.eleve_id == susan).count();
    assert!(n_susan > 0, "{c_dir:?}");
    let c_adf = ent
        .eva_v15_controler_for_actor(etab, adf, ADF, &ctl, maintenant_t())
        .await
        .unwrap();
    assert!(
        c_adf.lignes.iter().all(|l| l.eleve_id != susan),
        "{c_adf:?}"
    );
    assert_eq!(
        c_adf
            .lignes
            .iter()
            .filter(|l| l.eleve_id == Uuid::nil())
            .count(),
        n_susan
    );
    // E2 (c) : le lot du secrétariat n'imprime pas l'envoi d'un élève protégé, il le compte ; celui de la direction, si.
    let rect = ProduireLotBody {
        classe_id: m.classe,
        periode_id: m.periode,
        nature: "rectificatif".into(),
    };
    let (lot_adf, _) = ent
        .eva_v15_produire_lot_for_actor(etab, adf, ADF, &rect, maintenant_t())
        .await
        .unwrap();
    assert_eq!(
        (lot_adf.nb_envois, lot_adf.nb_eleves_proteges),
        (0, 1),
        "{lot_adf:?}"
    );
    let (lot_dir, _) = ent
        .eva_v15_produire_lot_for_actor(etab, dir, DIR, &rect, maintenant_t())
        .await
        .unwrap();
    assert_eq!(
        (lot_dir.nb_envois, lot_dir.nb_eleves_proteges),
        (1, 0),
        "{lot_dir:?}"
    );

    // Relecture du dossier de transfert : élève devenu protégé, introuvable pour le secrétariat, lu par la direction.
    ent.poser_confidentialite_a(
        DIR,
        crate::eleve_confidentialite::PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: michael,
            motif: "décision de justice".into(),
            mesures: vec![],
            du: Some(ent.aujourdhui_etablissement(etab).await.unwrap()),
            au: None,
            acteur: dir,
        },
        maintenant_t(),
    )
    .await
    .unwrap();
    assert!(introuvable_ou_interdit(
        ent.eva_v15_fichier_for_actor(etab, adf, ADF, "transfert", t.id)
            .await
    ));
    ent.eva_v15_fichier_for_actor(etab, dir, DIR, "transfert", t.id)
        .await
        .unwrap();
    ent.eva_v15_fichier_for_actor(etab, adf, ADF, "lot", lot_adf.id)
        .await
        .unwrap();
}

#[tokio::test]
async fn programmation_relue_a_l_heure_et_bloquants() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, adf) = (m.etab, cast.direction.user_id, cast.administratif.user_id);
    let body = ControlerBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
    };
    let _ = periode_prete(&ent, &cast, &m).await;

    // Susan et Michael n'ont aucun responsable : « aucun destinataire » (bloquant). Un responsable sans compte ni
    // adresse lisible (adresse protégée) : « sans canal ». Une restriction qui ne vise aucune personne identifiée bloque.
    let sans = personne(&ent, etab, "Sans-Adresse", None).await;
    let f = foyer(&ent, etab).await;
    lier(&ent, etab, m.eleves[1], sans, f).await;
    interdire(&ent, etab, m.eleves[2], None, dir).await;
    // D25 : l'interdiction par libellé vise le lien créé APRÈS elle et non confirmé (comme la messagerie) : ce
    // responsable, avec une adresse, n'est ni destinataire papier ni lecteur ; Michael reste « sans destinataire ».
    let tardif = personne(&ent, etab, "Tardif", Some("3 rue des Ormes")).await;
    lier(&ent, etab, m.eleves[2], tardif, f).await;
    // « Ne pas solliciter » ne prive pas du bulletin : destinataire papier.
    let reserve = personne(&ent, etab, "Réservée", Some("5 rue des Saules")).await;
    lier(&ent, etab, m.eleves[1], reserve, f).await;
    sqlx::query("INSERT INTO ent_personne_reserve (id, etablissement_id, personne_id, ne_pas_solliciter) VALUES ($1, $2, $3, true)")
        .bind(Uuid::new_v4()).bind(etab).bind(reserve).execute(ent.pool_verif()).await.unwrap();
    {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
            .await
            .unwrap();
        let calc = crate::evaluations_v15::calculer_destinataires(
            &mut tx,
            etab,
            m.eleves[2],
            maintenant_t(),
        )
        .await
        .unwrap();
        assert!(calc.restreintes.contains(&tardif));
        assert!(calc.retenus.iter().all(|d| d.personne_id != Some(tardif)));
        let calc = crate::evaluations_v15::calculer_destinataires(
            &mut tx,
            etab,
            m.eleves[1],
            maintenant_t(),
        )
        .await
        .unwrap();
        assert!(calc
            .retenus
            .iter()
            .any(|d| d.personne_id == Some(reserve) && d.canal == "papier"));
    }
    let c = ent
        .eva_v15_controler_for_actor(etab, adf, ADF, &body, maintenant_t())
        .await
        .unwrap();
    assert!(codes(&c, m.eleves[1]).contains(&"destinataire_sans_canal".to_string()));
    assert!(codes(&c, m.eleves[2]).contains(&"restriction_non_rattachee".to_string()));
    assert!(codes(&c, m.eleves[2]).contains(&"aucun_destinataire".to_string()));
    assert!(c.nb_bloquants >= 3);
    assert!(matches!(
        ent.eva_v15_programmer_for_actor(
            etab,
            dir,
            DIR,
            &ProgrammerPublicationBody {
                classe_id: m.classe,
                periode_id: m.periode,
                controle_id: c.id,
                publier_a: maintenant_t() + Duration::hours(1),
                remise_main_propre_le: None,
            },
            maintenant_t()
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // Un contrôle sans bloquant (on force le cas en base de test) : programmé, puis la période est rouverte avant
    // l'heure → la programmation échoue, rien n'est publié.
    let c_ok = Uuid::new_v4();
    sqlx::query("INSERT INTO eva_v15_controle (id, etablissement_id, classe_id, periode_id, nb_eleves, nb_bloquants, nb_avertissements, realise_par, realise_le)
                 VALUES ($1, $2, $3, $4, 3, 0, 0, $5, $6)")
        .bind(c_ok).bind(etab).bind(m.classe).bind(m.periode).bind(adf).bind(maintenant_t())
        .execute(ent.pool_verif()).await.unwrap();
    let p = ent
        .eva_v15_programmer_for_actor(
            etab,
            dir,
            DIR,
            &ProgrammerPublicationBody {
                classe_id: m.classe,
                periode_id: m.periode,
                controle_id: c_ok,
                publier_a: maintenant_t() + Duration::minutes(30),
                remise_main_propre_le: None,
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    statut(&ent, &cast, &m, "ouverte").await;
    let r = ent
        .eva_v15_executer_programmations(etab, maintenant_t() + Duration::hours(1))
        .await
        .unwrap();
    assert_eq!((r.executees, r.echouees, r.bulletins_publies), (0, 1, 0));
    let p = ent
        .eva_v15_programmations_for_actor(etab, adf, ADF, m.classe, m.periode)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == p.id)
        .unwrap();
    assert_eq!(
        (p.statut.as_str(), p.echec_code.as_deref()),
        ("echouee", Some("periode_rouverte"))
    );
    let (publies,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_bulletin WHERE etablissement_id = $1 AND periode_id = $2 AND statut = 'publie'")
        .bind(etab).bind(m.periode).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(publies, 0);
    // Une programmation close ne se rouvre pas ; une annulation exige un motif.
    assert!(
        sqlx::query("UPDATE eva_v15_programmation SET statut = 'programmee' WHERE id = $1")
            .bind(p.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    statut(&ent, &cast, &m, "fermee").await;
    let p2 = ent
        .eva_v15_programmer_for_actor(
            etab,
            dir,
            DIR,
            &ProgrammerPublicationBody {
                classe_id: m.classe,
                periode_id: m.periode,
                controle_id: c_ok,
                publier_a: maintenant_t() + Duration::minutes(30),
                remise_main_propre_le: None,
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.eva_v15_annuler_programmation_for_actor(
            etab,
            dir,
            DIR,
            p2.id,
            &AnnulerProgrammationBody { motif: " ".into() },
            maintenant_t()
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let a = ent
        .eva_v15_annuler_programmation_for_actor(
            etab,
            dir,
            DIR,
            p2.id,
            &AnnulerProgrammationBody {
                motif: "Conseil reporté".into(),
            },
            maintenant_t(),
        )
        .await
        .unwrap();
    assert_eq!(a.statut, "annulee");
    let r = ent
        .eva_v15_executer_programmations(etab, maintenant_t() + Duration::hours(1))
        .await
        .unwrap();
    assert_eq!(r.executees, 0);
    // M1 : un contrôle plus récent (ici bloquant) rend l'ancien contrôle sans bloquant inutilisable.
    ent.eva_v15_controler_for_actor(etab, adf, ADF, &body, maintenant_t())
        .await
        .unwrap();
    assert!(matches!(
        ent.eva_v15_programmer_for_actor(
            etab,
            dir,
            DIR,
            &ProgrammerPublicationBody {
                classe_id: m.classe,
                periode_id: m.periode,
                controle_id: c_ok,
                publier_a: maintenant_t() + Duration::minutes(30),
                remise_main_propre_le: None,
            },
            maintenant_t()
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // E3 (b) : la publication directe ne contourne pas le bloquant « restriction non rattachée » (Michael) : refus,
    // rien n'est publié.
    assert!(matches!(
        ent.publier_bulletins_for_actor(
            etab,
            dir,
            DIR,
            &PublierBulletinsBody {
                classe_id: m.classe,
                periode_id: m.periode
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // M1 (2) : à l'heure, le même bloquant relu clôt la programmation en `controle_bloquant`, sans rien publier.
    let c_ok2 = Uuid::new_v4();
    sqlx::query("INSERT INTO eva_v15_controle (id, etablissement_id, classe_id, periode_id, nb_eleves, nb_bloquants, nb_avertissements, realise_par, realise_le)
                 VALUES ($1, $2, $3, $4, 3, 0, 0, $5, $6)")
        .bind(c_ok2).bind(etab).bind(m.classe).bind(m.periode).bind(adf).bind(maintenant_t() + Duration::minutes(1))
        .execute(ent.pool_verif()).await.unwrap();
    let p3 = ent
        .eva_v15_programmer_for_actor(
            etab,
            dir,
            DIR,
            &ProgrammerPublicationBody {
                classe_id: m.classe,
                periode_id: m.periode,
                controle_id: c_ok2,
                publier_a: maintenant_t() + Duration::minutes(30),
                remise_main_propre_le: None,
            },
            maintenant_t() + Duration::minutes(2),
        )
        .await
        .unwrap();
    let r = ent
        .eva_v15_executer_programmations(etab, maintenant_t() + Duration::hours(1))
        .await
        .unwrap();
    assert_eq!(
        (r.executees, r.echouees, r.bulletins_publies),
        (0, 1, 0),
        "{r:?}"
    );
    let p3 = ent
        .eva_v15_programmations_for_actor(etab, adf, ADF, m.classe, m.periode)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == p3.id)
        .unwrap();
    assert_eq!(
        (p3.statut.as_str(), p3.echec_code.as_deref()),
        ("echouee", Some("controle_bloquant"))
    );
    let (publies,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_bulletin WHERE etablissement_id = $1 AND periode_id = $2 AND statut = 'publie'")
        .bind(etab).bind(m.periode).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(publies, 0);

    // Cloisonnement : la classe d'un autre établissement est introuvable.
    let autre = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    assert!(matches!(
        ent.eva_v15_controler_for_actor(
            autre.etablissement_id,
            autre.administratif.user_id,
            ADF,
            &body,
            maintenant_t()
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
}

/// D-342 : sous interdiction de remise, le bulletin est fermé au père ; le réglage de la direction le rouvre (liste, PDF,
/// destinataire figé), le refermer le referme. Jamais sous interdiction de communication.
#[tokio::test]
async fn bulletin_laisse_par_la_direction_au_responsable_interdit() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, lea, eleve) = (
        m.etab,
        cast.direction.user_id,
        cast.parent_lea.user_id,
        m.eleves[0],
    );
    periode_prete(&ent, &cast, &m).await;
    let lea_p = personne_du_compte(&ent, etab, eleve, lea).await;
    exec(&ent, "UPDATE ent_eleve_lien SET autorite_parentale = true WHERE etablissement_id = $1 AND eleve_id = $2 AND personne_id = $3", &[etab, eleve, lea_p]).await;
    interdire(&ent, etab, eleve, Some(lea_p), dir).await;
    exec(&ent, "UPDATE ent_eleve_interdiction SET objet = ARRAY['remise'] WHERE etablissement_id = $1 AND eleve_id = $2", &[etab, eleve]).await;
    let regler = |oui: bool| {
        ent.definir_reglage_responsable_interdit_for_actor(
            etab,
            dir,
            DIR,
            oui,
            oui.then_some("Droit d'être informé"),
        )
    };
    regler(true).await.unwrap();
    ent.publier_bulletins_for_actor(
        etab,
        dir,
        DIR,
        &PublierBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
        },
    )
    .await
    .unwrap();
    let (b, _) = bulletin_publie(&ent, etab, eleve, m.periode).await;
    let (fige,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM eva_v15_destinataire WHERE bulletin_id = $1 AND user_id = $2",
    )
    .bind(b)
    .bind(lea)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(fige, 1, "destinataire du bulletin");
    assert_eq!(
        ent.bulletins_eleve_for_actor(etab, lea, "parent", eleve)
            .await
            .unwrap()
            .len(),
        1
    );
    ent.bulletin_pdf_for_actor(etab, lea, "parent", b)
        .await
        .expect("réglage ouvert");
    regler(false).await.unwrap();
    assert!(
        introuvable_ou_interdit(ent.bulletin_pdf_for_actor(etab, lea, "parent", b).await),
        "réglage fermé"
    );
    assert!(introuvable_ou_interdit(
        ent.bulletins_eleve_for_actor(etab, lea, "parent", eleve)
            .await
    ));
    regler(true).await.unwrap();
    exec(&ent, "UPDATE ent_eleve_interdiction SET objet = ARRAY['communication'] WHERE etablissement_id = $1 AND eleve_id = $2", &[etab, eleve]).await;
    assert!(
        introuvable_ou_interdit(ent.bulletin_pdf_for_actor(etab, lea, "parent", b).await),
        "communication interdite"
    );
}
