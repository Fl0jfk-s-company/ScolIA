//! Socle 49 (paie), lot RH16 : les bulletins du salarié, en lecture (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | le salarié ne lit que ses bulletins d'un calcul validé ; jamais ceux d'un autre ; un non-salarié n'a rien | `mes_bulletins_et_detail` |
//! | chaque ouverture du détail laisse une ligne au journal, en ajout seul | `lecture_journalisee_en_ajout_seul` |
//! | rien d'interne dans ce qui sort (entrées, empreinte, identifiants d'autrui) | `rien_d_interne_ne_sort` |

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdi, droits_contrat};
use crate::PgEnt;
use chrono::NaiveDate;
use uuid::Uuid;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

/// Une année par exécution : la base de test garde un seul calcul vivant par employeur et par mois.
pub(crate) fn annee_neuve() -> i32 {
    2100 + (Uuid::new_v4().as_u128() % 90) as i32
}

pub(crate) struct Banc {
    pub c: Cadre,
    pub moi: Uuid,
    pub contrat_moi: Uuid,
    pub autre: Uuid,
    pub contrat_autre: Uuid,
}

async fn contrat_de(ent: &PgEnt, c: &Cadre, salarie: Uuid) -> Uuid {
    ent.rh_preparer_contrat_a(
        c.etab,
        c.gest,
        SEC,
        salarie,
        &cdi(jour(2026, 11, 2)),
        t(7, 9),
    )
    .await
    .unwrap()
    .id
}

pub(crate) async fn banc(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Banc {
    let c = cadre(ent, cast).await;
    droits_contrat(ent, cast).await;
    let a1 = agent_de(ent, c.etab, cast.prof.user_id).await;
    let moi = salarie(ent, &c, a1).await.id;
    let a2 = agent_de(ent, c.etab, cast.cpe.user_id).await;
    let autre = salarie(ent, &c, a2).await.id;
    let contrat_moi = contrat_de(ent, &c, moi).await;
    let contrat_autre = contrat_de(ent, &c, autre).await;
    Banc {
        c,
        moi,
        contrat_moi,
        autre,
        contrat_autre,
    }
}

/// Un calcul (validé ou seulement calculé) et un bulletin à deux lignes, insérés sans passer par le service de calcul.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn bulletin(
    ent: &PgEnt,
    b: &Banc,
    annee: i32,
    mois: i32,
    valide: bool,
    salarie: Uuid,
    contrat: Uuid,
    net: i64,
) -> Uuid {
    let pool = ent.pool_verif();
    let calcul = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_paie_calcul (id, etablissement_id, employeur_id, annee, mois, etat, lance_par, lance_le, valide_par, valide_le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, now(), $8, $9)",
    )
    .bind(calcul)
    .bind(b.c.etab)
    .bind(b.c.employeur)
    .bind(annee)
    .bind(mois)
    .bind(if valide { "valide" } else { "calcule" })
    .bind(b.c.gest)
    .bind(valide.then_some(b.c.valid))
    .bind(valide.then(chrono::Utc::now))
    .execute(pool)
    .await
    .unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_paie_bulletin (id, etablissement_id, calcul_id, salarie_id, contrat_id, numero, population, cdd, \
            contrat_heures_centiemes, salaire_base_centimes, prorata_presence_pm, prorata_plafond_pm, anciennete_annees, \
            maintien_centimes, avantages_nature_centimes, indemnites_non_soumises_centimes, acomptes_centimes, saisies_centimes, \
            couvert_prevoyance, couvert_mutuelle, brut_centimes, non_soumis_centimes, assiette_plafonnee_centimes, \
            total_cotisations_sal_centimes, total_cotisations_pat_centimes, csg_crds_assiette_centimes, net_social_centimes, \
            net_imposable_centimes, pas_base_centimes, pas_taux_pm, pas_centimes, net_avant_pas_centimes, net_a_payer_centimes, \
            cout_employeur_centimes, heures_remunerees_centiemes, anomalies_bloquantes, anomalies_avertissements, empreinte) \
         VALUES ($1, $2, $3, $4, $5, $6, 'non_cadre', false, 15167, 200000, 1000000, 1000000, 0, 0, 0, 0, 0, 0, true, true, \
            200000, 0, 200000, 40000, 80000, 196000, 160000, 165000, 160000, 50000, 8000, 152000, $7, 280000, 15167, 0, 0, $8)",
    )
    .bind(id)
    .bind(b.c.etab)
    .bind(calcul)
    .bind(salarie)
    .bind(contrat)
    .bind(format!("{annee}{mois:02}-M{}", &id.simple().to_string()[..8]))
    .bind(net)
    .bind("a".repeat(64))
    .execute(pool)
    .await
    .unwrap();
    for (ordre, rubrique, nature, base, taux, montant) in [
        (1i64, "salaire_base", "gain", 200_000i64, None, 200_000i64),
        (
            2,
            "vieillesse_plafonnee",
            "cotisation",
            200_000,
            Some(69_000i64),
            -13_800,
        ),
    ] {
        sqlx::query(
            "INSERT INTO ent_paie_bulletin_ligne (id, etablissement_id, bulletin_id, ordre, rubrique, nature, base_centimes, \
                taux_sal_pm, taux_pat_pm, montant_sal_centimes, montant_pat_centimes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, 0)",
        )
        .bind(Uuid::new_v4())
        .bind(b.c.etab)
        .bind(id)
        .bind(ordre)
        .bind(rubrique)
        .bind(nature)
        .bind(base)
        .bind(taux)
        .bind(taux.map(|_| 85_500i64))
        .bind(montant)
        .execute(pool)
        .await
        .unwrap();
    }
    id
}

#[tokio::test]
async fn mes_bulletins_et_detail() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let a = annee_neuve();
    let nov = bulletin(&ent, &b, a, 11, true, b.moi, b.contrat_moi, 150_000).await;
    let dec = bulletin(&ent, &b, a, 12, true, b.moi, b.contrat_moi, 152_000).await;
    let non_valide = bulletin(&ent, &b, a + 1, 1, false, b.moi, b.contrat_moi, 1).await;
    let d_autrui = bulletin(&ent, &b, a, 10, true, b.autre, b.contrat_autre, 2).await;
    let moi = cast.prof.user_id;
    let l = ent.rh_mes_bulletins_a(b.c.etab, moi).await.unwrap();
    let ids: Vec<Uuid> = l.iter().filter(|x| x.annee == a).map(|x| x.id).collect();
    // Le plus récent d'abord ; ni le calcul non validé, ni le bulletin d'un autre salarié.
    assert_eq!(ids, vec![dec, nov]);
    assert!(!l.iter().any(|x| x.id == non_valide || x.id == d_autrui));
    assert_eq!(
        l.iter().find(|x| x.id == dec).unwrap().net_a_payer_centimes,
        152_000
    );
    // Détail : mes lignes, dans l'ordre.
    let d = ent
        .rh_mon_bulletin_a(b.c.etab, moi, dec, t(9, 9))
        .await
        .unwrap();
    assert_eq!(d.resume.id, dec);
    assert_eq!(d.resume.net_a_payer_centimes, 152_000);
    assert_eq!(d.lignes.len(), 2);
    assert_eq!(d.lignes[0].rubrique, "salaire_base");
    assert_eq!(d.lignes[1].taux_sal_pm, Some(69_000));
    // Introuvable, sans indice : celui d'un autre, un non validé, un identifiant inconnu.
    for id in [d_autrui, non_valide, Uuid::new_v4()] {
        assert!(ent
            .rh_mon_bulletin_a(b.c.etab, moi, id, t(9, 10))
            .await
            .is_err());
    }
    // Quelqu'un qui n'est pas salarié n'a rien, ni liste ni détail.
    assert!(ent.rh_mes_bulletins_a(b.c.etab, b.c.valid).await.is_err());
    assert!(ent
        .rh_mon_bulletin_a(b.c.etab, b.c.valid, dec, t(9, 10))
        .await
        .is_err());
    // L'autre salarié ne lit pas le mien.
    assert!(ent
        .rh_mon_bulletin_a(b.c.etab, cast.cpe.user_id, dec, t(9, 10))
        .await
        .is_err());
}

#[tokio::test]
async fn lecture_journalisee_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let id = bulletin(
        &ent,
        &b,
        annee_neuve(),
        12,
        true,
        b.moi,
        b.contrat_moi,
        152_000,
    )
    .await;
    let moi = cast.prof.user_id;
    let pool = ent.pool_verif();
    let nb = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM ent_paie_bulletin_lecture WHERE bulletin_id = $1",
        )
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    assert_eq!(nb().await, 0);
    // La liste ne journalise pas ; chaque ouverture du détail, oui.
    ent.rh_mes_bulletins_a(b.c.etab, moi).await.unwrap();
    assert_eq!(nb().await, 0);
    ent.rh_mon_bulletin_a(b.c.etab, moi, id, t(9, 9))
        .await
        .unwrap();
    ent.rh_mon_bulletin_a(b.c.etab, moi, id, t(9, 10))
        .await
        .unwrap();
    assert_eq!(nb().await, 2);
    // Un refus ne journalise rien.
    assert!(ent
        .rh_mon_bulletin_a(b.c.etab, cast.cpe.user_id, id, t(9, 11))
        .await
        .is_err());
    assert_eq!(nb().await, 2);
    // Ajout seul.
    assert!(sqlx::query(
        "UPDATE ent_paie_bulletin_lecture SET lu_le = now() WHERE bulletin_id = $1"
    )
    .bind(id)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_paie_bulletin_lecture WHERE bulletin_id = $1")
            .bind(id)
            .execute(pool)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn rien_d_interne_ne_sort() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let id = bulletin(
        &ent,
        &b,
        annee_neuve(),
        12,
        true,
        b.moi,
        b.contrat_moi,
        152_000,
    )
    .await;
    let d = ent
        .rh_mon_bulletin_a(b.c.etab, cast.prof.user_id, id, t(9, 9))
        .await
        .unwrap();
    let json = serde_json::to_string(&d).unwrap();
    for interdit in [
        "empreinte",
        "salarie_id",
        "contrat_id",
        "calcul_id",
        "cout_employeur",
        "total_cotisations_pat",
        "reference",
        "variable",
        "taux_pat",
    ] {
        assert!(
            !json.contains(interdit),
            "{interdit} ne doit pas sortir : {json}"
        );
    }
}

#[tokio::test]
async fn pdf_du_bulletin_meme_droit_et_meme_journal() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let id = bulletin(
        &ent,
        &b,
        annee_neuve(),
        12,
        true,
        b.moi,
        b.contrat_moi,
        152_000,
    )
    .await;
    let moi = cast.prof.user_id;
    let (nom, pdf) = ent
        .rh_mon_bulletin_pdf_a(b.c.etab, moi, id, t(9, 9))
        .await
        .unwrap();
    assert!(nom.starts_with("bulletin-") && nom.ends_with(".pdf"));
    assert!(pdf.starts_with(b"%PDF-"));
    let lectures: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM ent_paie_bulletin_lecture WHERE bulletin_id = $1")
            .bind(id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(lectures, 1);
    // Le bulletin d'un autre, ou d'un calcul non validé : refus, rien de journalisé.
    assert!(ent
        .rh_mon_bulletin_pdf_a(b.c.etab, cast.cpe.user_id, id, t(9, 10))
        .await
        .is_err());
}

struct CachetT;

impl crate::documents::CachetEtablissement for CachetT {
    fn sceller(
        &self,
        _: Uuid,
        pdf: &[u8],
    ) -> Result<crate::documents::Scelle, crate::documents::ErreurCachet> {
        Ok(crate::documents::Scelle {
            octets: pdf.to_vec(),
            cle_ref: "cle-test".into(),
        })
    }
}

/// RH16b : le dépôt émet un document par bulletin du calcul validé, dans le coffre « Mes documents » du salarié, une seule fois.
#[tokio::test]
async fn depot_des_bulletins_au_coffre_rejouable() {
    use crate::documents_pdf::RenduPdfDocuments;
    use crate::documents_repo::Moteur;
    use crate::Acteur;
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    donner(
        &ent,
        b.c.etab,
        b.c.valid,
        &["paie.valider", "documents.emettre"],
    )
    .await;
    let id = bulletin(
        &ent,
        &b,
        annee_neuve(),
        12,
        true,
        b.moi,
        b.contrat_moi,
        152_000,
    )
    .await;
    let calcul: Uuid = sqlx::query_scalar("SELECT calcul_id FROM ent_paie_bulletin WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let rendu = RenduPdfDocuments;
    let cachet = CachetT;
    let moteur = Moteur {
        rendu: &rendu,
        cachet: &cachet,
        url_verification: "https://test.scolia.fr/verifier",
    };
    let valid = Acteur {
        etablissement_id: b.c.etab,
        user_id: b.c.valid,
        role: COMPTA,
    };
    // Sans le droit : refus.
    let sans = Acteur {
        etablissement_id: b.c.etab,
        user_id: cast.cpe.user_id,
        role: "cpe",
    };
    assert!(ent
        .rh_deposer_bulletins_a(&sans, calcul, &moteur)
        .await
        .is_err());
    // Un calcul non validé ne se dépose pas.
    let brouillon = bulletin(&ent, &b, annee_neuve(), 11, false, b.moi, b.contrat_moi, 1).await;
    let calcul_b: Uuid =
        sqlx::query_scalar("SELECT calcul_id FROM ent_paie_bulletin WHERE id = $1")
            .bind(brouillon)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(ent
        .rh_deposer_bulletins_a(&valid, calcul_b, &moteur)
        .await
        .is_err());

    let r = ent
        .rh_deposer_bulletins_a(&valid, calcul, &moteur)
        .await
        .unwrap();
    assert_eq!((r.deposes, r.deja_deposes), (1, 0));
    let r = ent
        .rh_deposer_bulletins_a(&valid, calcul, &moteur)
        .await
        .unwrap();
    assert_eq!((r.deposes, r.deja_deposes), (0, 1));
    // Un seul document, une seule mise à disposition au coffre de l'agent du salarié.
    let (docs, mads): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM ent_doc_document WHERE source_brique = 'paie' AND source_id = $1 AND nature_code = 'paie.bulletin' AND sensibilite = 'C3'), \
                (SELECT COUNT(*) FROM ent_doc_mise_a_disposition m JOIN ent_doc_document d ON d.id = m.document_id AND d.etablissement_id = m.etablissement_id \
                  WHERE d.source_id = $1 AND m.agent_id IS NOT NULL AND m.canal = 'coffre')",
    )
    .bind(id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((docs, mads), (1, 1));
}

/// RH12b : la liste des calculs et des employeurs pour l'écran du gestionnaire (totaux seulement, droit de lecture).
#[tokio::test]
async fn liste_des_calculs_pour_le_gestionnaire() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    donner(
        &ent,
        b.c.etab,
        b.c.valid,
        &["paie.bulletins.lire", "paie.valider"],
    )
    .await;
    let annee = annee_neuve();
    let id = bulletin(&ent, &b, annee, 12, true, b.moi, b.contrat_moi, 152_000).await;
    let calcul: Uuid = sqlx::query_scalar("SELECT calcul_id FROM ent_paie_bulletin WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let l = ent
        .paie_calculs_a(b.c.etab, b.c.valid, COMPTA)
        .await
        .unwrap();
    assert!(l.employeurs.iter().any(|e| e.id == b.c.employeur));
    let c = l
        .calculs
        .iter()
        .find(|c| c.id == calcul)
        .expect("le calcul est listé");
    assert_eq!((c.annee, c.mois, c.etat.as_str()), (annee, 12, "valide"));
    assert_eq!(
        (
            c.nb_bulletins,
            c.brut_total_centimes,
            c.net_a_payer_total_centimes
        ),
        (1, 200_000, 0)
    );
    assert!(!c.lance_par_moi, "le validateur n'est pas le lanceur");
    // Qui établit la paie voit le net à payer ; le validateur seul ne l'a pas (R-RH58, ci-dessus 0).
    donner(&ent, b.c.etab, b.c.valid, &["paie.calculer"]).await;
    let l = ent
        .paie_calculs_a(b.c.etab, b.c.valid, COMPTA)
        .await
        .unwrap();
    let c = l
        .calculs
        .iter()
        .find(|c| c.id == calcul)
        .expect("le calcul est listé");
    assert_eq!(c.net_a_payer_total_centimes, 152_000);
    // Sans droit de lecture ni de calcul : refus.
    interdit(ent.paie_calculs_a(b.c.etab, cast.cpe.user_id, "cpe").await);
}

/// RH16 : le PDF est conservé à la première production et relu tel quel ; l'opposition est réversible et journalisée ;
/// l'archive contient les bulletins validés.
#[tokio::test]
async fn bulletin_fige_opposition_et_archive() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let id = bulletin(
        &ent,
        &b,
        annee_neuve(),
        12,
        true,
        b.moi,
        b.contrat_moi,
        152_000,
    )
    .await;
    let moi = cast.prof.user_id;
    let (_, premier) = ent
        .rh_mon_bulletin_pdf_a(b.c.etab, moi, id, t(9, 9))
        .await
        .unwrap();
    // Le nom de l'employeur change : le fichier conservé ne change pas.
    sqlx::query("UPDATE ent_rh_employeur SET raison_sociale = 'Autre nom' WHERE id = $1")
        .bind(b.c.employeur)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (_, second) = ent
        .rh_mon_bulletin_pdf_a(b.c.etab, moi, id, t(9, 10))
        .await
        .unwrap();
    assert_eq!(premier, second);
    assert!(
        sqlx::query("DELETE FROM ent_paie_bulletin_fige WHERE bulletin_id = $1")
            .bind(id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    let o = ent
        .rh_definir_mon_opposition_a(b.c.etab, moi, true, t(9, 11))
        .await
        .unwrap();
    assert!(o.opposition && o.depuis.is_some());
    let o = ent
        .rh_definir_mon_opposition_a(b.c.etab, moi, false, t(9, 12))
        .await
        .unwrap();
    assert!(!o.opposition && o.depuis.is_none());

    let zip = ent
        .rh_mon_archive_bulletins_a(b.c.etab, moi, t(9, 13))
        .await
        .unwrap();
    let entrees = crate::documents_zip::lire_zip_stored(&zip).unwrap();
    assert_eq!(entrees.len(), 1);
    assert_eq!(entrees[0].1, premier);
}
