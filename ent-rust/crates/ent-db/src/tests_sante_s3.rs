//! Socle 34 santé, lot S3a : PAI v2 en N-1 (registre, versions figées, signatures par titulaire, mise en vigueur,
//! opposition, ordonnances, retrait, reprise), éprouvés contre PostgreSQL (feature `labo`). Sans
//! `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::sante_s1::AjoutMembre;
use crate::sante_s2c::{AudienceConsigne as A, PublierConsigne};
use crate::sante_s3::{
    ConsigneDeVersion, CreerPai, EnregistrerOrdonnance, NouvelleVersion, Opposer, PaiVue,
    SignerPai, SOINS_SUSPENDUS,
};
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

pub(super) async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
        e.install_brain_p0();
    })
    .await;
    Some((ent, cast))
}

pub(super) fn refus<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(..)))
}

pub(super) fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

pub(super) const INF: &str = "infirmerie";

/// N-1, une infirmière et un médecin au cercle.
pub(super) async fn cercle(ent: &PgEnt, cast: &LaboCast) -> (Uuid, Uuid) {
    let etab = cast.etablissement_id;
    ent.sante_niveau_labo(etab, true).await.unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let (inf, med) = (cast.infirmieres[0].user_id, cast.infirmieres[1].user_id);
    for (u, f) in [(inf, "infirmier"), (med, "medecin")] {
        ent.sante_cercle_ajouter_for_actor(
            etab,
            cast.direction.user_id,
            "direction",
            AjoutMembre {
                user_id: u,
                fonction: f.into(),
                du: jour,
                au: None,
            },
        )
        .await
        .unwrap();
    }
    (inf, med)
}

pub(super) fn cv(code: &str, audiences: Vec<A>) -> ConsigneDeVersion {
    ConsigneDeVersion {
        code: code.into(),
        audiences,
    }
}

pub(super) fn signer(v: &PaiVue, version: i32, partie: &str) -> SignerPai {
    let e = v
        .versions
        .iter()
        .find(|x| x.version == version)
        .unwrap()
        .empreinte
        .clone();
    SignerPai {
        version,
        empreinte: e,
        partie: partie.into(),
        date_document: None,
        signataire_nom: None,
        personne_id: None,
    }
}

async fn codes_publies(ent: &PgEnt, etab: Uuid, eleve: Uuid, pai: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT code FROM ent_san_consigne WHERE etablissement_id = $1 AND eleve_id = $2
                         AND retire_le IS NULL AND source = 'pai' AND source_ref = $3 ORDER BY code")
        .bind(etab).bind(eleve).bind(pai).fetch_all(ent.pool_verif()).await.unwrap()
}

pub(super) async fn evenements(ent: &PgEnt, etab: Uuid, t: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = $2",
    )
    .bind(etab)
    .bind(t)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

async fn titulaire(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT personne_id FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND eleve_id = $2
                         AND user_id = $3 AND autorite_parentale ORDER BY personne_id LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn s3a_cycle_signatures_vigueur_opposition_ordonnance_retrait() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.eleve_lea_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let nouveau = CreerPai {
        eleve_id: lea,
        origine: "demande_famille".into(),
        echeance: None,
    };

    // N-0 : fermé.
    assert!(ent
        .sante_pai_creer_for_actor(etab, cast.infirmieres[0].user_id, INF, nouveau.clone())
        .await
        .is_err());
    let (inf, med) = cercle(&ent, &cast).await;
    // Le labo peut porter un ancien PAI de Léa : éteint, il est repris comme retiré et n'empêche pas d'en ouvrir un.
    sqlx::query("UPDATE ent_pai SET actif = false WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(interdit(
        ent.sante_pai_creer_for_actor(etab, cast.cpe.user_id, "cpe", nouveau.clone())
            .await
    ));
    assert!(refus(
        ent.sante_pai_creer_for_actor(
            etab,
            inf,
            INF,
            CreerPai {
                origine: "autre".into(),
                ..nouveau.clone()
            }
        )
        .await
    ));
    let p = ent
        .sante_pai_creer_for_actor(etab, inf, INF, nouveau.clone())
        .await
        .unwrap();
    assert_eq!(
        (p.etat.as_str(), p.lecture, p.versions.len()),
        ("en_preparation", "cercle", 0)
    );
    assert!(
        refus(
            ent.sante_pai_creer_for_actor(etab, inf, INF, nouveau.clone())
                .await
        ),
        "un PAI par élève (CS-25)"
    );

    // Version 1 : consignes du catalogue seulement, audiences permises ; sorties codées.
    let v1 = NouvelleVersion {
        sorties: "sans_nuitee".into(),
        ordonnance_requise: true,
        medecin_externe: false,
        consignes: vec![
            cv("repas_sans_arachide", vec![A::Restauration, A::Sorties]),
            cv("pas_de_piscine", vec![A::Professeurs]),
            cv("trousse_urgence", vec![A::Professeurs, A::Sorties]),
        ],
    };
    assert!(refus(
        ent.sante_pai_version_for_actor(
            etab,
            inf,
            INF,
            p.id,
            NouvelleVersion {
                consignes: vec![cv("allergie_arachide", vec![A::Restauration])],
                ..v1.clone()
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_pai_version_for_actor(
            etab,
            inf,
            INF,
            p.id,
            NouvelleVersion {
                sorties: "a_preciser".into(),
                ..v1.clone()
            }
        )
        .await
    ));
    assert!(interdit(
        ent.sante_pai_version_for_actor(etab, dir, "direction", p.id, v1.clone())
            .await
    ));
    let p = ent
        .sante_pai_version_for_actor(etab, inf, INF, p.id, v1.clone())
        .await
        .unwrap();
    let v = &p.versions[0];
    assert_eq!(
        (v.version, v.statut, v.empreinte_verifiee),
        (1, "a_signer", true)
    );
    assert_eq!(v.manquantes, vec!["medecin", "titulaire", "chef"]);

    // Lecteurs : titulaire (sans les oppositions), direction (vue d'organisation) ; ni professeur ni restauration.
    let vp = ent
        .sante_pai_v2_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((vp.lecture, vp.oppositions.is_none()), ("titulaire", true));
    assert!(
        vp.versions.is_empty(),
        "hors cercle : une version se lit une fois signée par le médecin"
    );
    let vd = ent
        .sante_pai_v2_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (vd.lecture, vd.oppositions.as_ref().map(Vec::len)),
        ("organisation", Some(0))
    );
    assert!(interdit(
        ent.sante_pai_v2_for_actor(etab, cast.prof.user_id, "prof", lea)
            .await
    ));
    assert!(interdit(
        ent.sante_pai_v2_for_actor(etab, cast.compta.user_id, "compta", lea)
            .await
    ));
    assert!(interdit(
        ent.sante_pai_v2_for_actor(etab, cast.parent_tom.user_id, "parent", lea)
            .await
    ));

    // Version lue = version signée ; chacun sa partie.
    let mut faux = signer(&p, 1, "titulaire");
    faux.empreinte = "0".repeat(64);
    assert!(refus(
        ent.sante_pai_signer_for_actor(etab, parent, "parent", p.id, faux)
            .await
    ));
    assert!(interdit(
        ent.sante_pai_signer_for_actor(etab, parent, "parent", p.id, signer(&p, 1, "medecin"))
            .await
    ));
    assert!(
        interdit(
            ent.sante_pai_signer_for_actor(etab, inf, INF, p.id, signer(&p, 1, "medecin"))
                .await
        ),
        "l'infirmière ne signe pas pour le médecin"
    );
    assert!(interdit(
        ent.sante_pai_signer_for_actor(etab, dir, "direction", p.id, signer(&p, 1, "titulaire"))
            .await
    ));
    assert!(
        refus(
            ent.sante_pai_signer_for_actor(
                etab,
                parent,
                "parent",
                p.id,
                signer(&p, 1, "titulaire")
            )
            .await
        ),
        "le médecin signe d'abord"
    );
    let mut doc = signer(&p, 1, "medecin");
    doc.date_document = Some(jour);
    doc.signataire_nom = Some("Dr Papier".into());
    assert!(
        refus(
            ent.sante_pai_signer_for_actor(etab, inf, INF, p.id, doc)
                .await
        ),
        "version sans médecin externe"
    );
    ent.sante_pai_signer_for_actor(etab, med, INF, p.id, signer(&p, 1, "medecin"))
        .await
        .unwrap();
    let vp = ent
        .sante_pai_v2_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap()
        .unwrap();
    assert!(vp.versions[0]
        .consignes
        .iter()
        .all(|c| c.suspendue.is_none()));
    // CS-02 : les titulaires sont avisés à la signature du médecin.
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ntf_avis WHERE etablissement_id = $1
                                         AND nature = 'sante.pai_a_signer'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(avis >= 1);
    let vp = ent
        .sante_pai_signer_for_actor(etab, parent, "parent", p.id, signer(&p, 1, "titulaire"))
        .await
        .unwrap();
    assert!(refus(
        ent.sante_pai_signer_for_actor(etab, parent, "parent", p.id, signer(&p, 1, "titulaire"))
            .await
    ));
    // Le titulaire voit sa signature avec son nom, celle du médecin sans nom.
    let s = &vp.versions[0].signatures;
    assert!(s
        .iter()
        .any(|x| x.partie == "titulaire" && x.moi && x.signataire_nom.is_some()));
    assert!(s
        .iter()
        .any(|x| x.partie == "medecin" && !x.moi && x.signataire_nom.is_none()));
    assert_eq!(vp.versions[0].manquantes, vec!["chef"]);
    assert!(
        codes_publies(&ent, etab, lea, p.id).await.is_empty(),
        "rien de publié avant la mise en vigueur"
    );

    // Le chef signe : mise en vigueur, consignes publiées.
    let p = ent
        .sante_pai_signer_for_actor(etab, dir, "direction", p.id, signer(&p, 1, "chef"))
        .await
        .unwrap();
    assert_eq!(
        (p.etat.as_str(), p.version_en_vigueur, p.du),
        ("en_vigueur", Some(1), Some(jour))
    );
    assert_eq!(p.versions[0].statut, "en_vigueur");
    assert_eq!(
        codes_publies(&ent, etab, lea, p.id).await,
        vec!["pas_de_piscine", "repas_sans_arachide", "trousse_urgence"]
    );
    assert_eq!(evenements(&ent, etab, "sante.pai_en_vigueur").await, 1);

    // R-S22 : ordonnance requise et absente : volet soins suspendu, « appeler le 15 » sur la fiche.
    assert!(p.soins_suspendus);
    let f = ent
        .sante_fiche_urgence_v2_for_actor(etab, inf, INF, lea, "classe")
        .await
        .unwrap();
    assert_eq!(f.soins_suspendus, Some(SOINS_SUSPENDUS));
    // Hors cercle : l'action, sans la cause (contre-revue S3a, constat 4).
    let f = ent
        .sante_fiche_urgence_v2_for_actor(etab, dir, "direction", lea, "sortie")
        .await
        .unwrap();
    assert_eq!(f.soins_suspendus, Some(crate::sante_s3::APPELER_LE_15));
    let r = ent
        .sante_pai_registre_for_actor(etab, inf, INF, false)
        .await
        .unwrap();
    assert!(r
        .iter()
        .any(|l| l.id == p.id && l.soins_suspendus && !l.a_regulariser));
    assert!(interdit(
        ent.sante_pai_registre_for_actor(etab, dir, "direction", false)
            .await
    ));
    assert!(refus(
        ent.sante_pai_ordonnance_for_actor(
            etab,
            inf,
            INF,
            p.id,
            EnregistrerOrdonnance {
                recue_le: jour,
                echeance: jour + Duration::days(400)
            }
        )
        .await
    ));
    let p = ent
        .sante_pai_ordonnance_for_actor(
            etab,
            inf,
            INF,
            p.id,
            EnregistrerOrdonnance {
                recue_le: jour,
                echeance: jour + Duration::days(90),
            },
        )
        .await
        .unwrap();
    assert!(!p.soins_suspendus);
    let f = ent
        .sante_fiche_urgence_v2_for_actor(etab, inf, INF, lea, "classe")
        .await
        .unwrap();
    assert_eq!(f.soins_suspendus, None);
    // Passage quotidien après l'échéance : un événement et un avis, une fois par échéance.
    assert_eq!(
        ent.sante_pai_ordonnances_echues_au(etab, jour + Duration::days(91))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.sante_pai_ordonnances_echues_au(etab, jour + Duration::days(92))
            .await
            .unwrap(),
        0
    );
    assert_eq!(evenements(&ent, etab, "sante.pai_soins_suspendus").await, 1);

    // Opposition (R-S49, CS-03) : jamais sur la partie urgence ; mesure non urgente suspendue jusqu'à la décision.
    let pere = titulaire(&ent, etab, lea, parent).await;
    let opp = |c: Vec<&str>| Opposer {
        version: 1,
        personne_id: pere,
        recue_le: jour,
        consignes_contestees: c.into_iter().map(String::from).collect(),
    };
    assert!(refus(
        ent.sante_pai_opposition_for_actor(etab, inf, INF, p.id, opp(vec!["trousse_urgence"]))
            .await
    ));
    assert!(refus(
        ent.sante_pai_opposition_for_actor(
            etab,
            inf,
            INF,
            p.id,
            Opposer {
                personne_id: Uuid::new_v4(),
                ..opp(vec!["pas_de_piscine"])
            }
        )
        .await
    ));
    assert!(interdit(
        ent.sante_pai_opposition_for_actor(
            etab,
            parent,
            "parent",
            p.id,
            opp(vec!["pas_de_piscine"])
        )
        .await
    ));
    let p = ent
        .sante_pai_opposition_for_actor(etab, inf, INF, p.id, opp(vec!["pas_de_piscine"]))
        .await
        .unwrap();
    assert!(refus(
        ent.sante_pai_opposition_for_actor(etab, inf, INF, p.id, opp(vec!["pas_de_piscine"]))
            .await
    ));
    assert_eq!(
        codes_publies(&ent, etab, lea, p.id).await,
        vec!["repas_sans_arachide", "trousse_urgence"]
    );
    let o = p.oppositions.as_ref().unwrap()[0].id;
    // CS-66 : ni le titulaire ni l'adulte qui agit ne lisent l'opposition.
    let vp = ent
        .sante_pai_v2_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap()
        .unwrap();
    assert!(vp.oppositions.is_none());
    let vd = ent
        .sante_pai_v2_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(vd.oppositions.as_ref().map(Vec::len), Some(1));
    assert!(interdit(
        ent.sante_pai_opposition_decider_for_actor(etab, inf, INF, p.id, o, "mesures_maintenues")
            .await
    ));
    assert!(refus(
        ent.sante_pai_opposition_decider_for_actor(etab, med, INF, p.id, o, "autre")
            .await
    ));
    ent.sante_pai_opposition_decider_for_actor(etab, med, INF, p.id, o, "mesures_maintenues")
        .await
        .unwrap();
    assert!(refus(
        ent.sante_pai_opposition_decider_for_actor(
            etab,
            dir,
            "direction",
            p.id,
            o,
            "opposition_retiree"
        )
        .await
    ));
    assert_eq!(
        codes_publies(&ent, etab, lea, p.id).await,
        vec!["pas_de_piscine", "repas_sans_arachide", "trousse_urgence"]
    );

    // Nouvelle opposition sur la version 1, laissée ouverte : elle suit la version suivante (constat 1).
    let p = ent
        .sante_pai_opposition_for_actor(etab, inf, INF, p.id, opp(vec!["pas_de_piscine"]))
        .await
        .unwrap();
    let o2 = p
        .oppositions
        .as_ref()
        .unwrap()
        .iter()
        .find(|x| x.decision.is_none())
        .unwrap()
        .id;

    // CS-24 : nouvelle version ; l'ancienne reste en vigueur jusqu'aux signatures ; un brouillon remplacé est abandonné.
    let v2 = NouvelleVersion {
        sorties: "avec_nuitee".into(),
        ordonnance_requise: false,
        medecin_externe: true,
        consignes: vec![
            cv("trousse_urgence", vec![A::Professeurs, A::Sorties]),
            cv("pas_de_piscine", vec![A::Professeurs]),
        ],
    };
    ent.sante_pai_version_for_actor(etab, inf, INF, p.id, v2.clone())
        .await
        .unwrap();
    let p = ent
        .sante_pai_version_for_actor(etab, inf, INF, p.id, v2.clone())
        .await
        .unwrap();
    assert_eq!(
        p.versions
            .iter()
            .map(|v| (v.version, v.statut))
            .collect::<Vec<_>>(),
        vec![(1, "en_vigueur"), (2, "abandonnee"), (3, "a_signer")]
    );
    let vp = ent
        .sante_pai_v2_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        vp.versions.iter().map(|v| v.version).collect::<Vec<_>>(),
        vec![1],
        "brouillon abandonné et version que le médecin n'a pas signée : cercle seulement"
    );
    assert!(refus(
        ent.sante_pai_signer_for_actor(etab, parent, "parent", p.id, signer(&p, 2, "titulaire"))
            .await
    ));
    // CS-26 : médecin sans compte, signature consignée d'après le document signé.
    let mut ext = signer(&p, 3, "medecin");
    ext.date_document = Some(jour);
    assert!(
        refus(
            ent.sante_pai_signer_for_actor(etab, inf, INF, p.id, ext.clone())
                .await
        ),
        "nom requis"
    );
    ext.signataire_nom = Some("Dr Externe".into());
    assert!(interdit(
        ent.sante_pai_signer_for_actor(etab, parent, "parent", p.id, ext.clone())
            .await
    ));
    ent.sante_pai_signer_for_actor(etab, inf, INF, p.id, ext)
        .await
        .unwrap();
    ent.sante_pai_signer_for_actor(etab, parent, "parent", p.id, signer(&p, 3, "titulaire"))
        .await
        .unwrap();
    assert_eq!(
        codes_publies(&ent, etab, lea, p.id).await,
        vec!["repas_sans_arachide", "trousse_urgence"],
        "la version 1 s'applique encore"
    );
    let p = ent
        .sante_pai_signer_for_actor(etab, dir, "direction", p.id, signer(&p, 3, "chef"))
        .await
        .unwrap();
    assert_eq!(p.version_en_vigueur, Some(3));
    assert_eq!(
        p.versions
            .iter()
            .map(|v| (v.version, v.statut))
            .collect::<Vec<_>>(),
        vec![(1, "remplacee"), (3, "en_vigueur")],
        "vue d'organisation : sans les brouillons abandonnés"
    );
    let p = ent
        .sante_pai_v2_for_actor(etab, inf, INF, lea)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        p.versions
            .iter()
            .map(|v| (v.version, v.statut))
            .collect::<Vec<_>>(),
        vec![(1, "remplacee"), (2, "abandonnee"), (3, "en_vigueur")]
    );
    assert_eq!(
        codes_publies(&ent, etab, lea, p.id).await,
        vec!["trousse_urgence"],
        "l'opposition ouverte sur la version 1 suspend encore la mesure"
    );
    ent.sante_pai_opposition_decider_for_actor(
        etab,
        dir,
        "direction",
        p.id,
        o2,
        "opposition_retiree",
    )
    .await
    .unwrap();
    assert_eq!(
        codes_publies(&ent, etab, lea, p.id).await,
        vec!["pas_de_piscine", "trousse_urgence"]
    );
    assert!(
        refus(
            ent.sante_pai_signer_for_actor(etab, dir, "direction", p.id, signer(&p, 1, "chef"))
                .await
        ),
        "une version remplacée ne se signe plus"
    );

    // Rien ne se réécrit en base (R-S10).
    let pool = ent.pool_verif();
    assert!(sqlx::query(
        "UPDATE ent_san_pai_version SET sorties = 'avec_nuitee' WHERE pai_id = $1 AND version = 1"
    )
    .bind(p.id)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query(
        "DELETE FROM ent_san_pai_signature WHERE version_id IN
                          (SELECT id FROM ent_san_pai_version WHERE pai_id = $1)"
    )
    .bind(p.id)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query("INSERT INTO ent_san_pai_signature (id, etablissement_id, version_id, partie, signataire_nom,
                                                             mode, empreinte)
                          SELECT gen_random_uuid(), etablissement_id, id, 'chef', 'X', 'compte', repeat('a', 64)
                            FROM ent_san_pai_version WHERE pai_id = $1 AND version = 3")
        .bind(p.id).execute(pool).await.is_err(), "empreinte différente");
    assert!(sqlx::query("DELETE FROM ent_san_pai WHERE id = $1")
        .bind(p.id)
        .execute(pool)
        .await
        .is_err());

    // Retrait (SAN-183) : motif codé, consignes retirées, PAI figé.
    assert!(refus(
        ent.sante_pai_retirer_for_actor(etab, inf, INF, p.id, "autre")
            .await
    ));
    assert!(interdit(
        ent.sante_pai_retirer_for_actor(etab, dir, "direction", p.id, "fin_de_besoin")
            .await
    ));
    let p = ent
        .sante_pai_retirer_for_actor(etab, med, INF, p.id, "fin_de_besoin")
        .await
        .unwrap();
    assert_eq!(p.etat, "retire");
    assert!(codes_publies(&ent, etab, lea, p.id).await.is_empty());
    assert!(refus(
        ent.sante_pai_signer_for_actor(etab, dir, "direction", p.id, signer(&p, 3, "chef"))
            .await
    ));
    assert!(ent
        .sante_pai_v2_for_actor(etab, parent, "parent", lea)
        .await
        .unwrap()
        .is_none());
    // Un nouveau PAI peut s'ouvrir après le retrait.
    ent.sante_pai_creer_for_actor(etab, inf, INF, nouveau)
        .await
        .unwrap();
    assert!(evenements(&ent, etab, "sante.pai_retire").await == 1);
}

#[tokio::test]
async fn s3a_reprise_de_l_existant() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let tom = cast.eleve_tom_id;
    let (inf, _med) = cercle(&ent, &cast).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let pool = ent.pool_verif();
    // Un PAI de l'ancienne génération (ligne unique), signé par la famille, avec une consigne qui en est tirée.
    let ancien: Uuid = match sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM ent_pai WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(tom)
    .fetch_optional(pool)
    .await
    .unwrap()
    {
        Some(id) => {
            sqlx::query("UPDATE ent_pai SET actif = true, date_fin = NULL WHERE id = $1")
                .bind(id)
                .execute(pool)
                .await
                .unwrap();
            id
        }
        None => {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_pai (id, etablissement_id, eleve_id, motif, date_debut, updated_by_user_id)
                         VALUES ($1, $2, $3, 'scellé', $4, $5)")
                .bind(id).bind(etab).bind(tom).bind(jour - Duration::days(60)).bind(inf).execute(pool).await.unwrap();
            id
        }
    };
    let version: i32 = sqlx::query_scalar("SELECT version FROM ent_pai WHERE id = $1")
        .bind(ancien)
        .fetch_one(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_pai_signature (id, etablissement_id, eleve_id, pai_id, version, partie, signataire_nom,
                                                signataire_user_id)
                 VALUES ($1, $2, $3, $4, $5, 'famille', 'Responsable', $6) ON CONFLICT DO NOTHING")
        .bind(Uuid::new_v4()).bind(etab).bind(tom).bind(ancien).bind(version).bind(cast.parent_tom.user_id)
        .execute(pool).await.unwrap();
    let c = ent
        .sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            PublierConsigne {
                eleve_id: tom,
                code: "acces_toilettes_libre".into(),
                audiences: vec![A::Professeurs],
                source: "pai".into(),
                source_ref: Some(ancien),
                motif_manuelle: None,
                du: None,
                au: None,
            },
        )
        .await
        .unwrap();

    // Reprise rejouable : une fois.
    let n: i32 = sqlx::query_scalar("SELECT ent_san_pai_reprendre($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(n >= 1);
    let n: i32 = sqlx::query_scalar("SELECT ent_san_pai_reprendre($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(n, 0);

    let p = ent
        .sante_pai_v2_for_actor(etab, inf, INF, tom)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            p.id,
            p.origine.as_str(),
            p.etat.as_str(),
            p.version_en_vigueur
        ),
        (ancien, "reprise", "en_vigueur", Some(1))
    );
    let v = &p.versions[0];
    assert!(
        v.reprise && v.empreinte_verifiee,
        "empreinte SQL = empreinte Rust (concordance)"
    );
    assert_eq!(v.sorties, "a_preciser");
    assert!(v
        .signatures
        .iter()
        .any(|s| s.partie == "titulaire" && s.mode == "reprise"));
    let r = ent
        .sante_pai_registre_for_actor(etab, inf, INF, false)
        .await
        .unwrap();
    assert!(r.iter().any(|l| l.id == ancien && l.a_regulariser));
    // Ses consignes se publient désormais par une version signée, jamais à la main (constat 3).
    assert!(refus(
        ent.sante_consigne_publier_for_actor(
            etab,
            inf,
            INF,
            PublierConsigne {
                eleve_id: tom,
                code: "ascenseur".into(),
                audiences: vec![A::Professeurs],
                source: "pai".into(),
                source_ref: Some(ancien),
                motif_manuelle: None,
                du: None,
                au: None
            }
        )
        .await
    ));
    // La consigne tirée de l'ancien PAI reste en vigueur ; le registre v2 fait foi désormais : sa fin l'éteint, même si
    // l'ancienne ligne reste active.
    let en_vigueur = |f: crate::sante_s2c::FicheUrgenceV2| f.consignes.iter().any(|x| x.id == c.id);
    assert!(en_vigueur(
        ent.sante_fiche_urgence_v2_for_actor(etab, inf, INF, tom, "classe")
            .await
            .unwrap()
    ));
    sqlx::query("UPDATE ent_san_pai SET au = $2 WHERE id = $1")
        .bind(ancien)
        .bind(jour - Duration::days(1))
        .execute(pool)
        .await
        .unwrap();
    assert!(!en_vigueur(
        ent.sante_fiche_urgence_v2_for_actor(etab, inf, INF, tom, "classe")
            .await
            .unwrap()
    ));
    sqlx::query("UPDATE ent_san_pai SET au = NULL WHERE id = $1")
        .bind(ancien)
        .execute(pool)
        .await
        .unwrap();
    // Transition (constat 2) : l'ancien flux qui éteint le PAI l'éteint aussi pour ses consignes.
    sqlx::query("UPDATE ent_pai SET actif = false WHERE id = $1")
        .bind(ancien)
        .execute(pool)
        .await
        .unwrap();
    assert!(!en_vigueur(
        ent.sante_fiche_urgence_v2_for_actor(etab, inf, INF, tom, "classe")
            .await
            .unwrap()
    ));
    sqlx::query("UPDATE ent_pai SET actif = true WHERE id = $1")
        .bind(ancien)
        .execute(pool)
        .await
        .unwrap();
    assert!(en_vigueur(
        ent.sante_fiche_urgence_v2_for_actor(etab, inf, INF, tom, "classe")
            .await
            .unwrap()
    ));
    ent.sante_pai_retirer_for_actor(etab, inf, INF, ancien, "erreur_de_saisie")
        .await
        .unwrap();
    let lc = ent
        .sante_consignes_eleve_for_actor(etab, inf, INF, tom)
        .await
        .unwrap();
    assert!(
        lc.consignes
            .iter()
            .any(|x| x.id == c.id && x.retire_le.is_some()),
        "retirée avec le PAI"
    );
    let actif: bool = sqlx::query_scalar("SELECT actif FROM ent_pai WHERE id = $1")
        .bind(ancien)
        .fetch_one(pool)
        .await
        .unwrap();
    assert!(actif, "l'ancienne ligne n'est pas réécrite");
}

#[tokio::test]
async fn s3b_reconduction_renouvellement_formation_rentree_serie() {
    use crate::sante_s3::{AjouterFormation, Reconduire, SerieItem};
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    // Un autre élève que Léa et Tom : les scénarios S3a tournent en parallèle sur les leurs.
    let el = cast
        .eleves
        .iter()
        .find(|e| e.id != cast.eleve_lea_id && e.id != cast.eleve_tom_id)
        .unwrap()
        .clone();
    let (dir, parent) = (cast.direction.user_id, el.parent.user_id);
    let (inf, med) = cercle(&ent, &cast).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let pool = ent.pool_verif();
    sqlx::query("UPDATE ent_pai SET actif = false WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(el.id)
        .execute(pool)
        .await
        .unwrap();

    let p = ent
        .sante_pai_creer_for_actor(
            etab,
            inf,
            INF,
            CreerPai {
                eleve_id: el.id,
                origine: "autre_etablissement".into(),
                echeance: None,
            },
        )
        .await
        .unwrap();
    // Rien à reconduire tant qu'aucune version n'est en vigueur ; le tableau de rentrée dit « à rédiger ».
    let r = Reconduire {
        jusqu_au: jour + Duration::days(30),
        motif: "rentree".into(),
    };
    assert!(refus(
        ent.sante_pai_reconduire_for_actor(etab, inf, INF, p.id, r.clone())
            .await
    ));
    let t = ent
        .sante_pai_rentree_for_actor(etab, inf, INF)
        .await
        .unwrap();
    assert!(t.iter().any(|l| l.id == p.id && l.a_rediger && !l.a_signer));
    for (u, role) in [
        (cast.cpe.user_id, "cpe"),
        (cast.prof.user_id, "prof"),
        (parent, "parent"),
    ] {
        assert!(interdit(
            ent.sante_pai_rentree_for_actor(etab, u, role).await
        ));
        assert!(interdit(
            ent.sante_pai_a_signer_chef_for_actor(etab, u, role).await
        ));
        assert!(interdit(
            ent.sante_pai_releve_for_actor(etab, u, role).await
        ));
    }
    assert!(interdit(
        ent.sante_pai_rentree_for_actor(etab, dir, "direction")
            .await
    ));

    let v1 = NouvelleVersion {
        sorties: "avec_conditions".into(),
        ordonnance_requise: true,
        medecin_externe: false,
        consignes: vec![
            cv("pas_de_piscine", vec![A::Professeurs]),
            cv("trousse_urgence", vec![A::Professeurs, A::Sorties]),
        ],
    };
    let p = ent
        .sante_pai_version_for_actor(etab, inf, INF, p.id, v1)
        .await
        .unwrap();
    let t = ent
        .sante_pai_rentree_for_actor(etab, inf, INF)
        .await
        .unwrap();
    assert!(t.iter().any(|l| l.id == p.id && l.a_signer && !l.a_rediger));

    // Vue du chef : rien avant la signature du médecin ; puis la version, avec son empreinte ; jamais le contenu.
    assert!(ent
        .sante_pai_a_signer_chef_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .all(|l| l.pai_id != p.id));
    ent.sante_pai_signer_for_actor(etab, med, INF, p.id, signer(&p, 1, "medecin"))
        .await
        .unwrap();
    let a = ent
        .sante_pai_a_signer_chef_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let ligne = a
        .iter()
        .find(|l| l.pai_id == p.id)
        .expect("version à signer par le chef");
    assert_eq!(
        (ligne.version, ligne.signatures.clone()),
        (1, vec!["medecin".to_string()])
    );
    ent.sante_pai_signer_for_actor(etab, parent, "parent", p.id, signer(&p, 1, "titulaire"))
        .await
        .unwrap();

    // Signature en série : une confirmation par PAI, résultat de chacune ; l'infirmière n'est pas le chef.
    let item = |pai_id: Uuid, empreinte: &str| SerieItem {
        pai_id,
        version: 1,
        empreinte: empreinte.into(),
    };
    assert!(interdit(
        ent.sante_pai_signer_chef_serie_for_actor(
            etab,
            inf,
            INF,
            vec![item(p.id, &ligne.empreinte)]
        )
        .await
    ));
    assert!(refus(
        ent.sante_pai_signer_chef_serie_for_actor(etab, dir, "direction", vec![])
            .await
    ));
    let res = ent
        .sante_pai_signer_chef_serie_for_actor(
            etab,
            dir,
            "direction",
            vec![
                item(Uuid::new_v4(), &ligne.empreinte),
                item(p.id, &"0".repeat(64)),
                item(p.id, &ligne.empreinte),
                item(p.id, &ligne.empreinte),
            ],
        )
        .await
        .unwrap();
    assert_eq!(
        res.iter().map(|r| r.ok).collect::<Vec<_>>(),
        vec![false, false, true, false]
    );
    assert!(res[0].erreur.is_some() && res[1].erreur.as_deref().unwrap().contains("relisez"));
    let p = ent
        .sante_pai_v2_for_actor(etab, inf, INF, el.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (p.etat.as_str(), p.version_en_vigueur),
        ("en_vigueur", Some(1))
    );
    assert!(ent
        .sante_pai_a_signer_chef_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .all(|l| l.pai_id != p.id));

    // Ordonnance requise et absente : suspendu. Reconduction provisoire : motif et durée contrôlés, soins couverts.
    assert!(p.soins_suspendus);
    assert!(t.iter().all(|l| l.id != p.id || !l.ordonnance_attendue));
    assert!(ent
        .sante_pai_rentree_for_actor(etab, inf, INF)
        .await
        .unwrap()
        .iter()
        .any(|l| l.id == p.id && l.ordonnance_attendue));
    assert!(refus(
        ent.sante_pai_reconduire_for_actor(
            etab,
            inf,
            INF,
            p.id,
            Reconduire {
                motif: "autre".into(),
                ..r.clone()
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_pai_reconduire_for_actor(
            etab,
            inf,
            INF,
            p.id,
            Reconduire {
                jusqu_au: jour + Duration::days(90),
                ..r.clone()
            }
        )
        .await
    ));
    assert!(refus(
        ent.sante_pai_reconduire_for_actor(
            etab,
            inf,
            INF,
            p.id,
            Reconduire {
                jusqu_au: jour,
                ..r.clone()
            }
        )
        .await
    ));
    assert!(interdit(
        ent.sante_pai_reconduire_for_actor(etab, parent, "parent", p.id, r.clone())
            .await
    ));
    assert!(interdit(
        ent.sante_pai_reconduire_for_actor(etab, dir, "direction", p.id, r.clone())
            .await
    ));
    let p = ent
        .sante_pai_reconduire_for_actor(etab, inf, INF, p.id, r.clone())
        .await
        .unwrap();
    assert!(!p.soins_suspendus);
    assert_eq!(p.reconductions.as_ref().map(Vec::len), Some(1));
    let f = ent
        .sante_fiche_urgence_v2_for_actor(etab, inf, INF, el.id, "classe")
        .await
        .unwrap();
    assert_eq!(f.soins_suspendus, None);
    let t = ent
        .sante_pai_rentree_for_actor(etab, inf, INF)
        .await
        .unwrap();
    assert!(t.iter().any(|l| l.id == p.id
        && l.reconduction_a_revoir
        && !l.ordonnance_attendue
        && l.a_renouveler));
    // Revue du médecin : lui seul, une fois.
    assert!(interdit(
        ent.sante_pai_reconduction_revoir_for_actor(etab, inf, INF, p.id)
            .await
    ));
    ent.sante_pai_reconduction_revoir_for_actor(etab, med, INF, p.id)
        .await
        .unwrap();
    assert!(refus(
        ent.sante_pai_reconduction_revoir_for_actor(etab, med, INF, p.id)
            .await
    ));
    // Journal en base : une reconduction ne se réécrit pas.
    assert!(sqlx::query(
        "UPDATE ent_san_pai_reconduction SET jusqu_au = jusqu_au + 1 WHERE pai_id = $1"
    )
    .bind(p.id)
    .execute(pool)
    .await
    .is_err());

    // Renouvellement (SAN-185) : couverture à J-30, un avis par date ; la fin de couverture suspend les soins.
    assert_eq!(
        ent.sante_pai_renouvellements_au(etab, jour).await.unwrap(),
        1
    );
    assert_eq!(
        ent.sante_pai_renouvellements_au(etab, jour).await.unwrap(),
        0
    );
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ntf_avis WHERE etablissement_id = $1
                                         AND nature = 'sante.pai_a_renouveler'",
    )
    .bind(etab)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(avis, 1);
    assert_eq!(
        ent.sante_pai_ordonnances_echues_au(etab, jour + Duration::days(31))
            .await
            .unwrap(),
        1
    );

    // Adultes formés (SAN-321) : membres du personnel, lus par la fiche d'urgence, retrait daté.
    sqlx::query("UPDATE ent_user SET display_name = 'Prof Secouriste' WHERE id = $1")
        .bind(cast.prof.user_id)
        .execute(pool)
        .await
        .unwrap();
    let formation = AjouterFormation {
        adulte_user_id: cast.prof.user_id,
        formee_le: jour,
        valable_jusqu: None,
    };
    assert!(interdit(
        ent.sante_pai_formation_ajouter_for_actor(etab, dir, "direction", p.id, formation.clone())
            .await
    ));
    assert!(
        refus(
            ent.sante_pai_formation_ajouter_for_actor(
                etab,
                inf,
                INF,
                p.id,
                AjouterFormation {
                    adulte_user_id: parent,
                    ..formation.clone()
                }
            )
            .await
        ),
        "un parent n'est pas du personnel"
    );
    assert!(refus(
        ent.sante_pai_formation_ajouter_for_actor(
            etab,
            inf,
            INF,
            p.id,
            AjouterFormation {
                formee_le: jour + Duration::days(1),
                ..formation.clone()
            }
        )
        .await
    ));
    let p = ent
        .sante_pai_formation_ajouter_for_actor(etab, inf, INF, p.id, formation.clone())
        .await
        .unwrap();
    assert!(refus(
        ent.sante_pai_formation_ajouter_for_actor(etab, inf, INF, p.id, formation.clone())
            .await
    ));
    let fid = p.formations.as_ref().unwrap()[0].id;
    let f = ent
        .sante_fiche_urgence_v2_for_actor(etab, inf, INF, el.id, "classe")
        .await
        .unwrap();
    assert_eq!(f.adultes_formes, vec!["Prof Secouriste".to_string()]);
    let vp = ent
        .sante_pai_v2_for_actor(etab, parent, "parent", el.id)
        .await
        .unwrap()
        .unwrap();
    assert!(
        vp.formations.is_none() && vp.reconductions.is_none(),
        "cercle seulement"
    );
    ent.sante_pai_formation_retirer_for_actor(etab, inf, INF, p.id, fid)
        .await
        .unwrap();
    assert!(refus(
        ent.sante_pai_formation_retirer_for_actor(etab, inf, INF, p.id, fid)
            .await
    ));
    let f = ent
        .sante_fiche_urgence_v2_for_actor(etab, inf, INF, el.id, "classe")
        .await
        .unwrap();
    assert!(f.adultes_formes.is_empty());

    // Relevé de conformité (SAN-313) : sans contenu ; cercle et direction ; événement à chaque production.
    let avant = evenements(&ent, etab, "sante.releve_produit").await;
    let r1 = ent
        .sante_pai_releve_for_actor(etab, inf, INF)
        .await
        .unwrap();
    let l = r1.iter().find(|l| l.id == p.id).unwrap();
    assert_eq!(
        (l.consignes_publiees, l.trousse_presente, l.adultes_formes),
        (2, false, 0)
    );
    assert_eq!(
        l.parties_signees,
        vec![
            "chef".to_string(),
            "medecin".to_string(),
            "titulaire".to_string()
        ]
    );
    let r2 = ent
        .sante_pai_releve_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(r2.iter().any(|l| l.id == p.id));
    assert_eq!(
        evenements(&ent, etab, "sante.releve_produit").await,
        avant + 2
    );

    // Recopie (renouvellement sans changement, signature de l'élève majeur) : nouvelle version à signer.
    let p = ent
        .sante_pai_recopier_for_actor(etab, inf, INF, p.id)
        .await
        .unwrap();
    assert_eq!(
        p.versions
            .iter()
            .map(|v| (v.version, v.statut))
            .collect::<Vec<_>>(),
        vec![(1, "en_vigueur"), (2, "a_signer")]
    );
    assert_eq!(p.versions[1].consignes.len(), 2);
    assert_eq!(p.versions[1].sorties, "avec_conditions");
    assert!(interdit(
        ent.sante_pai_recopier_for_actor(etab, dir, "direction", p.id)
            .await
    ));

    // Élève majeur sans signature sur la version en vigueur : signalé au tableau de rentrée (CS-05).
    let naissance: Option<NaiveDate> =
        sqlx::query_scalar("SELECT date_naissance FROM ent_eleve WHERE id = $1")
            .bind(el.id)
            .fetch_one(pool)
            .await
            .unwrap();
    let ecrire = |d: Option<NaiveDate>| async move {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_eleve SET date_naissance = $2 WHERE id = $1")
            .bind(el.id)
            .bind(d)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    };
    ecrire(Some(jour - Duration::days(365 * 20))).await;
    let t = ent
        .sante_pai_rentree_for_actor(etab, inf, INF)
        .await
        .unwrap();
    ecrire(naissance).await;
    assert!(t.iter().any(|l| l.id == p.id && l.majeur_a_signer));
}

/// Socle 34 santé, lot S4 : inaptitudes à l'EPS (SAN-237, SAN-240 à SAN-246 ; R-S21 ; CS-30, CS-31).
#[tokio::test]
async fn s4_inaptitudes_eps_non_retroactives_avis_lecteurs_reprise() {
    use crate::sante_s3::EnregistrerInaptitude;
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let el = cast
        .eleves
        .iter()
        .rev()
        .find(|e| e.id != cast.eleve_lea_id && e.id != cast.eleve_tom_id)
        .unwrap()
        .clone();
    let el2 = cast
        .eleves
        .iter()
        .rev()
        .filter(|e| e.id != cast.eleve_lea_id && e.id != cast.eleve_tom_id)
        .nth(1)
        .unwrap()
        .clone();
    let (dir, parent) = (cast.direction.user_id, el.parent.user_id);
    let prof_eps = cast.profs[0].user_id;
    let (inf, med) = cercle(&ent, &cast).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let pool = ent.pool_verif();
    let nouv = |eleve_id: Uuid, nature: &str, inc: &[&str], du: NaiveDate, au: NaiveDate| {
        EnregistrerInaptitude {
            eleve_id,
            nature: nature.into(),
            incapacites: inc.iter().map(|c| c.to_string()).collect(),
            du,
            au,
            remise_le: None,
            remplace_id: None,
        }
    };

    // Une année scolaire qui couvre la période, sans toucher aux autres.
    let (annee, classe) = (Uuid::new_v4(), Uuid::new_v4());
    let fin_annee = jour + Duration::days(400);
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante)
                 VALUES ($1, $2, $3, $4, $5, false)")
        .bind(annee).bind(etab).bind(format!("S4-{annee}")).bind(jour).bind(fin_annee).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, $4, 'S4')")
        .bind(classe).bind(etab).bind(annee).bind(format!("S4-{classe}")).execute(pool).await.unwrap();

    // Refus de forme : nature, incapacités (liste fermée, jamais une maladie), dates, remise.
    for e in [
        nouv(el.id, "moyenne", &[], jour, jour + Duration::days(10)),
        nouv(el.id, "partielle", &[], jour, jour + Duration::days(10)),
        nouv(
            el.id,
            "partielle",
            &["asthme"],
            jour,
            jour + Duration::days(10),
        ),
        nouv(
            el.id,
            "totale",
            &["course"],
            jour,
            jour + Duration::days(10),
        ),
        nouv(el.id, "totale", &[], jour + Duration::days(10), jour),
        nouv(el.id, "totale", &[], jour, fin_annee + Duration::days(1)),
        EnregistrerInaptitude {
            remise_le: Some(jour + Duration::days(1)),
            ..nouv(el.id, "totale", &[], jour, jour + Duration::days(10))
        },
        // Remise antidatée : la non-rétroactivité ne se contourne pas.
        EnregistrerInaptitude {
            remise_le: Some(jour - Duration::days(60)),
            ..nouv(
                el.id,
                "totale",
                &[],
                jour - Duration::days(60),
                jour + Duration::days(10),
            )
        },
    ] {
        assert!(refus(
            ent.sante_inaptitude_enregistrer_for_actor(etab, inf, INF, e)
                .await
        ));
    }
    // Qui saisit : le cercle seulement.
    for (u, role) in [
        (dir, "direction"),
        (cast.cpe.user_id, "cpe"),
        (prof_eps, "prof"),
        (parent, "parent"),
    ] {
        assert!(interdit(
            ent.sante_inaptitude_enregistrer_for_actor(
                etab,
                u,
                role,
                nouv(el.id, "totale", &[], jour, jour + Duration::days(10))
            )
            .await
        ));
    }
    // CS-30 : certificat d'un an daté d'avant la remise, refusé pour le passé, enregistré à partir de la remise.
    let r1 = ent
        .sante_inaptitude_enregistrer_for_actor(
            etab,
            inf,
            INF,
            nouv(
                el.id,
                "partielle",
                &["natation", "course", "course"],
                jour - Duration::days(60),
                jour + Duration::days(40),
            ),
        )
        .await
        .unwrap();
    assert!(r1.periode_passee_ecartee && !r1.avis_demande);
    let i1 = r1.inaptitude;
    assert_eq!((i1.du, i1.etat, i1.lecture), (jour, "en_cours", "cercle"));
    assert_eq!(
        i1.incapacites,
        Some(vec!["course".to_string(), "natation".to_string()])
    );
    // Entièrement périmé : refusé. Chevauchement : refusé, il se remplace.
    assert!(refus(
        ent.sante_inaptitude_enregistrer_for_actor(
            etab,
            inf,
            INF,
            nouv(
                el.id,
                "totale",
                &[],
                jour - Duration::days(90),
                jour - Duration::days(10)
            )
        )
        .await
    ));
    assert!(refus(
        ent.sante_inaptitude_enregistrer_for_actor(
            etab,
            inf,
            INF,
            nouv(
                el.id,
                "totale",
                &[],
                jour + Duration::days(10),
                jour + Duration::days(20)
            )
        )
        .await
    ));

    // CS-31 : un nouveau certificat de plus de trois mois remplace l'ancien ; l'avis du médecin est demandé.
    let (e_mod, e_avis) = (
        evenements(&ent, etab, "sante.inaptitude_modifiee").await,
        evenements(&ent, etab, "sante.avis_demande").await,
    );
    let r2 = ent
        .sante_inaptitude_enregistrer_for_actor(
            etab,
            inf,
            INF,
            EnregistrerInaptitude {
                remplace_id: Some(i1.id),
                ..nouv(el.id, "totale", &[], jour, jour + Duration::days(130))
            },
        )
        .await
        .unwrap();
    assert!(r2.avis_demande && !r2.periode_passee_ecartee);
    let i2 = r2.inaptitude;
    assert_eq!(
        evenements(&ent, etab, "sante.inaptitude_modifiee").await,
        e_mod + 1
    );
    assert_eq!(
        evenements(&ent, etab, "sante.avis_demande").await,
        e_avis + 1
    );
    assert!(
        refus(
            ent.sante_inaptitude_enregistrer_for_actor(
                etab,
                inf,
                INF,
                EnregistrerInaptitude {
                    remplace_id: Some(i1.id),
                    ..nouv(
                        el.id,
                        "totale",
                        &[],
                        jour + Duration::days(200),
                        jour + Duration::days(210)
                    )
                }
            )
            .await
        ),
        "une inaptitude levée ne se remplace pas"
    );

    // Lecteurs : le cercle lit tout ; la direction nature et dates sans incapacités ; le professeur d'EPS de l'élève ;
    // personne d'autre.
    let l = ent
        .sante_inaptitudes_eleve_for_actor(etab, inf, INF, el.id)
        .await
        .unwrap();
    assert_eq!(
        l.iter().map(|v| v.etat).collect::<Vec<_>>(),
        vec!["levee", "en_cours"]
    );
    assert!(l
        .iter()
        .all(|v| v.origine.as_deref() == Some("certificat") && v.a_regulariser == Some(false)));
    let ld = ent
        .sante_inaptitudes_eleve_for_actor(etab, dir, "direction", el.id)
        .await
        .unwrap();
    assert_eq!(
        (
            ld.len(),
            ld[0].lecture,
            ld[0].incapacites.is_none(),
            ld[0].origine.is_none()
        ),
        (1, "direction", true, true)
    );
    assert!(
        interdit(
            ent.sante_inaptitudes_eleve_for_actor(etab, prof_eps, "prof", el.id)
                .await
        ),
        "pas encore professeur d'EPS de cet élève"
    );
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
                 VALUES ($1, $2, $3, $4, $5, $6)")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(el.id).bind(classe).bind(jour).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, classe_id)
                 VALUES ($1, $2, $3, $4, 'EPS', $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(prof_eps).bind(classe).execute(pool).await.unwrap();
    let lp = ent
        .sante_inaptitudes_eleve_for_actor(etab, prof_eps, "prof", el.id)
        .await
        .unwrap();
    assert_eq!(
        (
            lp.len(),
            lp[0].lecture,
            lp[0].nature.as_str(),
            lp[0].remise_le,
            lp[0].avis_demande
        ),
        (1, "professeur", "totale", None, None)
    );
    for (u, role) in [
        (cast.cpe.user_id, "cpe"),
        (cast.compta.user_id, "compta"),
        (parent, "parent"),
    ] {
        assert!(interdit(
            ent.sante_inaptitudes_eleve_for_actor(etab, u, role, el.id)
                .await
        ));
    }
    if let Some(autre) = cast.profs.get(1) {
        assert!(interdit(
            ent.sante_inaptitudes_eleve_for_actor(etab, autre.user_id, "prof", el.id)
                .await
        ));
    }

    // Port vers 12, 21, 38 : « dispensé » sans motif ni incapacités ; rien après la fin.
    let s = ent
        .sante_inaptitude_statuts_au(etab, &[el.id, el2.id], jour)
        .await
        .unwrap();
    assert_eq!(
        s.iter()
            .map(|x| (x.eleve_id, x.nature.as_str()))
            .collect::<Vec<_>>(),
        vec![(el.id, "totale")]
    );
    assert!(ent
        .sante_inaptitude_statuts_au(etab, &[el.id], jour + Duration::days(131))
        .await
        .unwrap()
        .is_empty());

    // Avis du médecin (R312-3) : file du médecin, une fois.
    assert!(interdit(
        ent.sante_inaptitudes_avis_a_donner_for_actor(etab, inf, INF)
            .await
    ));
    assert!(ent
        .sante_inaptitudes_avis_a_donner_for_actor(etab, med, INF)
        .await
        .unwrap()
        .iter()
        .any(|v| v.id == i2.id));
    assert!(interdit(
        ent.sante_inaptitude_avis_donner_for_actor(etab, inf, INF, i2.id)
            .await
    ));
    let a = ent
        .sante_inaptitude_avis_donner_for_actor(etab, med, INF, i2.id)
        .await
        .unwrap();
    assert_eq!(a.avis_donne, Some(true));
    assert!(refus(
        ent.sante_inaptitude_avis_donner_for_actor(etab, med, INF, i2.id)
            .await
    ));
    assert!(ent
        .sante_inaptitudes_avis_a_donner_for_actor(etab, med, INF)
        .await
        .unwrap()
        .iter()
        .all(|v| v.id != i2.id));

    // Levée (SAN-245) : datée, une fois ; plus de statut « dispensé ».
    assert!(interdit(
        ent.sante_inaptitude_lever_for_actor(etab, dir, "direction", i2.id)
            .await
    ));
    assert_eq!(
        ent.sante_inaptitude_lever_for_actor(etab, inf, INF, i2.id)
            .await
            .unwrap()
            .etat,
        "levee"
    );
    assert!(refus(
        ent.sante_inaptitude_lever_for_actor(etab, inf, INF, i2.id)
            .await
    ));
    assert!(ent
        .sante_inaptitude_statuts_au(etab, &[el.id], jour)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .sante_inaptitudes_eleve_for_actor(etab, prof_eps, "prof", el.id)
        .await
        .unwrap()
        .is_empty());
    // Une inaptitude à venir se lit de la direction dans la liste de l'année, sans incapacités.
    let futur = ent
        .sante_inaptitude_enregistrer_for_actor(
            etab,
            inf,
            INF,
            nouv(
                el.id,
                "partielle",
                &["saut"],
                jour + Duration::days(5),
                jour + Duration::days(20),
            ),
        )
        .await
        .unwrap()
        .inaptitude;
    assert_eq!(futur.etat, "a_venir");
    let an = ent
        .sante_inaptitudes_annee_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let ligne = an
        .iter()
        .find(|v| v.id == futur.id)
        .expect("liste de l'année");
    assert_eq!(
        (ligne.lecture, ligne.incapacites.is_none()),
        ("direction", true)
    );
    assert!(
        an.iter().all(|v| v.id != i2.id),
        "les inaptitudes levées n'y figurent pas"
    );
    assert!(ent
        .sante_inaptitudes_annee_for_actor(etab, inf, INF)
        .await
        .unwrap()
        .iter()
        .any(|v| v.id == futur.id));
    for (u, role) in [
        (cast.cpe.user_id, "cpe"),
        (prof_eps, "prof"),
        (parent, "parent"),
    ] {
        assert!(interdit(
            ent.sante_inaptitudes_annee_for_actor(etab, u, role).await
        ));
    }

    // Reprise d'une dispense « médicale » active de Vie scolaire : inaptitude totale à régulariser, sans commentaire.
    sqlx::query("INSERT INTO ent_dispense_vs (id, etablissement_id, eleve_id, motif, debut, fin, commentaire, created_by_user_id)
                 VALUES ($1, $2, $3, 'medical', $4, $5, 'texte en clair', $6)")
        .bind(Uuid::new_v4()).bind(etab).bind(el2.id).bind(jour - Duration::days(5)).bind(jour + Duration::days(30))
        .bind(inf).execute(pool).await.unwrap();
    for _ in 0..2 {
        let r = ent
            .sante_inaptitudes_eleve_for_actor(etab, inf, INF, el2.id)
            .await
            .unwrap();
        assert_eq!(
            (
                r.len(),
                r[0].origine.as_deref(),
                r[0].a_regulariser,
                r[0].nature.as_str()
            ),
            (1, Some("reprise"), Some(true), "totale")
        );
    }
    let reprise = ent
        .sante_inaptitudes_eleve_for_actor(etab, inf, INF, el2.id)
        .await
        .unwrap()[0]
        .id;
    let rr = ent
        .sante_inaptitude_enregistrer_for_actor(
            etab,
            inf,
            INF,
            EnregistrerInaptitude {
                remplace_id: Some(reprise),
                ..nouv(
                    el2.id,
                    "partielle",
                    &["course"],
                    jour,
                    jour + Duration::days(60),
                )
            },
        )
        .await
        .unwrap();
    assert_eq!(rr.inaptitude.a_regulariser, Some(false));

    // Défense en base : aucune suppression ni réécriture ; seuls la levée et l'avis s'écrivent, une fois.
    assert!(sqlx::query("DELETE FROM ent_san_inaptitude WHERE id = $1")
        .bind(i2.id)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_san_inaptitude SET nature = 'partielle' WHERE id = $1")
            .bind(i2.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_san_inaptitude SET au = au + 1 WHERE id = $1")
            .bind(futur.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_san_inaptitude SET levee_le = levee_le + 1 WHERE id = $1")
            .bind(i2.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_san_inaptitude SET du = du - 5 WHERE id = $1")
            .bind(futur.id)
            .execute(pool)
            .await
            .is_err()
    );
}
