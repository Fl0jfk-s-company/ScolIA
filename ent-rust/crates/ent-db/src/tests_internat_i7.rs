//! Socle 41 (internat), lot I7a « Bilan de la semaine » : règles testées contre la base locale de test (feature
//! `labo`) ; sans `ENT_DATABASE_URL`, elles sont ignorées en local (échec explicite en CI).
//!
//! **Aucun test ne dépend de l'heure réelle** (règle 33) : chaque commande reçoit son instant (semaine du lundi 2 au
//! dimanche 8 mars 2026 (nuits passées au regard de l'horloge réelle), heure d'hiver de Paris, UTC + 1). Banc d'I2 : six garçons logés depuis le 5 janvier 2026.
//!
//! | Règle / cas | Test(s) |
//! |---|---|
//! | INT-203 (brouillon calculé : nuits, retard, absence, sortie ; infirmerie jamais comptée ; idempotent) | `bilan_brouillon_calcule` |
//! | INT-204, R-IT9 (fait choisi et relu, un seul bilan, masqué refusé, publication, figé, événement) | `bilan_relecture_publication_et_gel` |
//! | INT-202, INT-207 (famille : titulaire et élève lui-même, brouillon invisible, autre famille refusée) | `bilan_famille_et_eleve` |
//! | R-IT9 (masquage tardif), jeudi, péremption | `bilan_masquage_tardif_jeudi_et_peremption` |
//! | Gardes (lundi, futur, non interne, droits, gardes SQL) | `bilan_gardes_et_droits` |

use super::tests_internat_i2::{banc, eleve_fixe, est_interdit, refus_de, utc, Banc, CPE};
use super::tests_internat_i3::{compte_eleve, parent, ELEVE, PARENT};
use super::tests_internat_i4::PROF;
use chrono::{DateTime, NaiveDate, Utc};
use ent_types::internat_bilan::*;
use uuid::Uuid;

fn lundi() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, 2).unwrap()
}

fn j(d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 3, d).unwrap()
}

/// Vendredi 6 mars 2026, 18 h à Paris.
fn vendredi() -> DateTime<Utc> {
    utc(2026, 3, 6, 17, 0)
}

async fn fait_presence(b: &Banc, eleve: Uuid, nuit: NaiveDate, marque: &str) {
    sqlx::query(
        "INSERT INTO ent_internat_presence_fait (id, etablissement_id, eleve_id, nuit, marque, par_user_id, motif_correction_code) \
         VALUES ($1,$2,$3,$4,$5,$6,'rattrapage')",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(eleve)
    .bind(nuit)
    .bind(marque)
    .bind(b.cpe)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
}

async fn liaison(b: &Banc, eleve: Uuid, nuit: NaiveDate, masque: bool) -> Uuid {
    sqlx::query(
        "INSERT INTO ent_internat_liaison_code (etablissement_id, code, libelle) VALUES ($1,'bilan_test','A aidé un camarade') \
         ON CONFLICT DO NOTHING",
    )
    .bind(b.etab)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_internat_liaison (id, etablissement_id, eleve_id, code, texte, nuit, par_user_id, pour_le_jour, masque_le, masque_par_user_id) \
         VALUES ($1,$2,$3,'bilan_test','texte libre interne',$4,$5,false,$6,$7)",
    )
    .bind(id)
    .bind(b.etab)
    .bind(eleve)
    .bind(nuit)
    .bind(b.cpe)
    .bind(masque.then(Utc::now))
    .bind(masque.then_some(b.cpe))
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    id
}

async fn semaine_type(b: &Banc, eleve: Uuid) {
    for d in [2, 3, 4] {
        fait_presence(b, eleve, j(d), "present").await;
    }
    fait_presence(b, eleve, j(5), "retard").await;
    fait_presence(b, eleve, j(6), "infirmerie").await;
    sqlx::query(
        "INSERT INTO ent_internat_absence (id, etablissement_id, eleve_id, du_nuit, au_nuit, annonce_par_user_id, annonce_qualite, statut) \
         VALUES ($1,$2,$3,$4,$5,$6,'personnel','acceptee')",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(eleve)
    .bind(j(7))
    .bind(j(8))
    .bind(b.cpe)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_internat_sortie_type (etablissement_id, code, libelle, autorisation, decideur, seul_permis, eleve_peut_demander, duree_max_heures, usage_accord_code) \
         VALUES ($1,'mercredi','Mercredi','aucune','cpe',true,true,8,'mercredi') ON CONFLICT DO NOTHING",
    )
    .bind(b.etab)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_internat_sortie (id, etablissement_id, eleve_id, type_code, debut, fin_prevue, fin_ajustee, seul, demande_par_user_id, demande_qualite, statut) \
         VALUES ($1,$2,$3,'mercredi',$4,$5,$5,true,$6,'personnel','autorisee')",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(eleve)
    .bind(utc(2026, 3, 11, 13, 0))
    .bind(utc(2026, 3, 11, 17, 0))
    .bind(b.cpe)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
}

fn generer(eleve: Uuid) -> BilanGenererDto {
    BilanGenererDto {
        eleve_id: eleve,
        semaine_du: lundi(),
    }
}

fn textes(d: &BilanDto) -> Vec<String> {
    d.lignes.iter().map(|l| l.texte.clone()).collect()
}

#[tokio::test]
async fn bilan_brouillon_calcule() {
    let Some(b) = banc().await else { return };
    let e = b.a[0];
    semaine_type(&b, e).await;
    let d = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(e), vendredi())
        .await
        .unwrap();
    assert_eq!(d.etat, "brouillon");
    let t = textes(&d);
    assert_eq!(t.len(), 4, "nuits, retard, absence, sortie : {t:?}");
    assert!(
        t[0].contains("4 sur 4"),
        "l'infirmerie n'est pas comptée : {t:?}"
    );
    assert!(t[1].contains("05/03"));
    assert!(t[2].contains("07/03") && t[2].contains("08/03"));
    assert!(
        t[3].contains("11/03") && t[3].contains("14:00"),
        "heure murale d'hiver : {t:?}"
    );
    assert!(!t
        .iter()
        .any(|x| x.contains("06/03") || x.to_lowercase().contains("infirmerie")));
    // Idempotent : une seconde génération remplace les lignes calculées, sans doublon.
    let d2 = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(e), vendredi())
        .await
        .unwrap();
    assert_eq!(d2.id, d.id);
    assert_eq!(textes(&d2), t);
    // Génération en lot : l'élève du banc sans fait n'a que des lignes calculées vides, donc un bilan vide.
    let r = b
        .ent
        .generer_bilans_semaine_a(
            b.etab,
            b.cpe,
            CPE,
            &BilanSemaineGenererDto {
                semaine_du: lundi(),
            },
            vendredi(),
        )
        .await
        .unwrap();
    assert!(r.generes >= 6 && r.deja_publies == 0, "{r:?}");
}

#[tokio::test]
async fn bilan_relecture_publication_et_gel() {
    let Some(b) = banc().await else { return };
    let (e, autre) = (b.a[0], b.a[1]);
    semaine_type(&b, e).await;
    let d = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(e), vendredi())
        .await
        .unwrap();
    let f = liaison(&b, e, j(3), false).await;
    let masque = liaison(&b, e, j(4), true).await;
    let ailleurs = liaison(&b, autre, j(3), false).await;
    let hors_semaine = liaison(&b, e, NaiveDate::from_ymd_opt(2026, 2, 27).unwrap(), false).await;
    for (l, frag) in [
        (masque, "masqué"),
        (ailleurs, "autre élève"),
        (hors_semaine, "semaine"),
    ] {
        let r = b
            .ent
            .ajouter_fait_bilan_a(
                b.etab,
                b.cpe,
                CPE,
                d.id,
                &BilanFaitAjoutDto {
                    liaison_id: l,
                    texte: None,
                },
            )
            .await;
        assert!(refus_de(&r, frag));
    }
    let d = b
        .ent
        .ajouter_fait_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            d.id,
            &BilanFaitAjoutDto {
                liaison_id: f,
                texte: Some("  A aidé un camarade en étude.  ".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        d.lignes.last().unwrap().texte,
        "A aidé un camarade en étude."
    );
    assert_eq!(d.lignes.last().unwrap().nature, "fait_publie");
    // Un fait ne se publie qu'une fois.
    let r = b
        .ent
        .ajouter_fait_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            d.id,
            &BilanFaitAjoutDto {
                liaison_id: f,
                texte: None,
            },
        )
        .await;
    assert!(refus_de(&r, "déjà publié"));
    // Régénérer garde le fait choisi.
    let d = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(e), vendredi())
        .await
        .unwrap();
    assert_eq!(d.lignes.len(), 5);
    // Correction, retrait.
    let nuits = d.lignes[0].id;
    let d = b
        .ent
        .modifier_ligne_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            d.id,
            nuits,
            &BilanLigneTexteDto {
                texte: "Quatre nuits à l'internat.".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(d.lignes[0].texte, "Quatre nuits à l'internat.");
    let r = b
        .ent
        .modifier_ligne_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            d.id,
            nuits,
            &BilanLigneTexteDto {
                texte: "x".repeat(501),
            },
        )
        .await;
    assert!(refus_de(&r, "500"));
    let sortie = d
        .lignes
        .iter()
        .find(|l| l.nature == "sortie_a_venir")
        .unwrap()
        .id;
    let d = b
        .ent
        .retirer_ligne_bilan_a(b.etab, b.cpe, CPE, d.id, sortie)
        .await
        .unwrap();
    assert_eq!(d.lignes.len(), 4);
    // Publication.
    assert!(b.evenements("internat.bilan_hebdomadaire").await.is_empty());
    let p = b
        .ent
        .publier_bilan_a(b.etab, b.cpe, CPE, d.id, vendredi())
        .await
        .unwrap();
    assert_eq!(p.etat, "publie");
    let ev = b.evenements("internat.bilan_hebdomadaire").await;
    assert_eq!(ev.len(), 1);
    assert!(
        !ev[0].to_string().contains("camarade"),
        "jamais de texte dans l'événement"
    );
    // Figé : service et base.
    let r = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(e), vendredi())
        .await;
    assert!(refus_de(&r, "déjà publié"));
    let r = b
        .ent
        .retirer_ligne_bilan_a(b.etab, b.cpe, CPE, p.id, nuits)
        .await;
    assert!(refus_de(&r, "publié"));
    let r = b
        .ent
        .publier_bilan_a(b.etab, b.cpe, CPE, p.id, vendredi())
        .await;
    assert!(refus_de(&r, "publié"));
    for sql in [
        "UPDATE ent_internat_bilan_ligne SET texte = 'x' WHERE bilan_id = $1",
        "DELETE FROM ent_internat_bilan_ligne WHERE bilan_id = $1",
        "UPDATE ent_internat_bilan SET etat = 'brouillon', publie_par = NULL, publie_le = NULL WHERE id = $1",
        "DELETE FROM ent_internat_bilan WHERE id = $1",
    ] {
        assert!(sqlx::query(sql).bind(p.id).execute(b.ent.pool_verif()).await.is_err(), "{sql}");
    }
    // Un fait publié ne figure que dans ce bilan.
    let r = sqlx::query("INSERT INTO ent_internat_bilan_ligne (id, etablissement_id, bilan_id, nature, liaison_id, texte) SELECT gen_random_uuid(), etablissement_id, id, 'fait_publie', $2, 'x' FROM ent_internat_bilan WHERE id = $1")
        .bind(p.id)
        .bind(f)
        .execute(b.ent.pool_verif())
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn bilan_famille_et_eleve() {
    let Some(b) = banc().await else { return };
    let e = b.a[0];
    semaine_type(&b, e).await;
    let (p0, _) = parent(&b, e, false).await;
    let (p1, _) = parent(&b, b.a[1], false).await;
    let moi = compte_eleve(&b, e, NaiveDate::from_ymd_opt(2010, 3, 1).unwrap()).await;
    let d = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(e), vendredi())
        .await
        .unwrap();
    let f = liaison(&b, e, j(3), false).await;
    b.ent
        .ajouter_fait_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            d.id,
            &BilanFaitAjoutDto {
                liaison_id: f,
                texte: None,
            },
        )
        .await
        .unwrap();
    // Brouillon : invisible.
    assert!(b
        .ent
        .bilans_famille_a(b.etab, p0, PARENT, e, vendredi())
        .await
        .unwrap()
        .is_empty());
    b.ent
        .publier_bilan_a(b.etab, b.cpe, CPE, d.id, vendredi())
        .await
        .unwrap();
    let v = b
        .ent
        .bilans_famille_a(b.etab, p0, PARENT, e, vendredi())
        .await
        .unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].lignes.len(), 5);
    assert!(v[0].lignes.iter().any(|l| l.texte == "A aidé un camarade"));
    assert!(!serde_json::to_string(&v)
        .unwrap()
        .contains("texte libre interne"));
    assert_eq!(
        b.ent
            .bilans_famille_a(b.etab, moi, ELEVE, e, vendredi())
            .await
            .unwrap()
            .len(),
        1
    );
    // Autre famille, autre élève, personnel : refusés.
    assert!(est_interdit(
        &b.ent
            .bilans_famille_a(b.etab, p1, PARENT, e, vendredi())
            .await
    ));
    assert!(est_interdit(
        &b.ent
            .bilans_famille_a(b.etab, moi, ELEVE, b.a[1], vendredi())
            .await
    ));
    assert!(est_interdit(
        &b.ent
            .bilans_famille_a(b.etab, b.cpe, CPE, e, vendredi())
            .await
    ));
    // Majeur opposé à l'information de ses parents : le parent ne voit plus le bilan.
    let majeur = b.a[2];
    let (p2, _) = parent(&b, majeur, false).await;
    compte_eleve(&b, majeur, NaiveDate::from_ymd_opt(2000, 1, 1).unwrap()).await;
    semaine_type(&b, majeur).await;
    let d = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(majeur), vendredi())
        .await
        .unwrap();
    b.ent
        .publier_bilan_a(b.etab, b.cpe, CPE, d.id, vendredi())
        .await
        .unwrap();
    // Défaut (« si_a_charge ») : refusé, et aucun avis aux titulaires.
    assert!(est_interdit(
        &b.ent
            .bilans_famille_a(b.etab, p2, PARENT, majeur, vendredi())
            .await
    ));
    assert_eq!(
        b.evenements("internat.bilan_hebdomadaire").await.len(),
        1,
        "seul l'avis du mineur"
    );
    // Règlement « toujours » : le parent lit.
    sqlx::query("INSERT INTO ent_internat_parametres (etablissement_id, majeur_info_parents) VALUES ($1,'toujours') ON CONFLICT (etablissement_id) DO UPDATE SET majeur_info_parents = 'toujours'")
        .bind(b.etab)
        .execute(b.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        b.ent
            .bilans_famille_a(b.etab, p2, PARENT, majeur, vendredi())
            .await
            .unwrap()
            .len(),
        1
    );
    sqlx::query("UPDATE ent_internat_parametres SET majeur_info_parents = 'jamais' WHERE etablissement_id = $1")
        .bind(b.etab)
        .execute(b.ent.pool_verif())
        .await
        .unwrap();
    assert!(est_interdit(
        &b.ent
            .bilans_famille_a(b.etab, p2, PARENT, majeur, vendredi())
            .await
    ));
}

#[tokio::test]
async fn bilan_gardes_et_droits() {
    let Some(b) = banc().await else { return };
    let e = b.a[0];
    let r = b
        .ent
        .generer_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            &BilanGenererDto {
                eleve_id: e,
                semaine_du: j(3),
            },
            vendredi(),
        )
        .await;
    assert!(refus_de(&r, "lundi"));
    let r = b
        .ent
        .generer_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            &BilanGenererDto {
                eleve_id: e,
                semaine_du: j(9),
            },
            vendredi(),
        )
        .await;
    assert!(refus_de(&r, "jeudi"));
    let externe = eleve_fixe(&b.ent, b.etab, "Externe").await;
    let r = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(externe), vendredi())
        .await;
    assert!(refus_de(&r, "pas logé"));
    assert!(est_interdit(
        &b.ent
            .generer_bilan_a(b.etab, b.prof, PROF, &generer(e), vendredi())
            .await
    ));
    let (p0, _) = parent(&b, e, false).await;
    assert!(est_interdit(
        &b.ent
            .generer_bilan_a(b.etab, p0, PARENT, &generer(e), vendredi())
            .await
    ));
    assert!(est_interdit(
        &b.ent.bilans_semaine_a(b.etab, p0, PARENT, lundi()).await
    ));
    // Un bilan sans ligne ne se publie pas.
    let d = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(b.a[3]), vendredi())
        .await
        .unwrap();
    assert!(d.lignes.is_empty());
    let r = b
        .ent
        .publier_bilan_a(b.etab, b.cpe, CPE, d.id, vendredi())
        .await;
    assert!(refus_de(&r, "sans ligne"));
    // Le lundi doit être un lundi côté base aussi.
    let r = sqlx::query("INSERT INTO ent_internat_bilan (id, etablissement_id, eleve_id, semaine_du, genere_le, genere_par) VALUES ($1,$2,$3,'2026-03-03',now(),$4)")
        .bind(Uuid::new_v4())
        .bind(b.etab)
        .bind(e)
        .bind(b.cpe)
        .execute(b.ent.pool_verif())
        .await;
    assert!(r.is_err());
}

/// R-IT9 : un fait masqué après son ajout ne part pas ; le bilan ne se prépare qu'à partir du jeudi ; une donnée qui
/// change après une correction manuelle bloque la publication.
#[tokio::test]
async fn bilan_masquage_tardif_jeudi_et_peremption() {
    let Some(b) = banc().await else { return };
    let e = b.a[0];
    semaine_type(&b, e).await;
    let mercredi = utc(2026, 3, 4, 17, 0);
    let r = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(e), mercredi)
        .await;
    assert!(refus_de(&r, "jeudi"));
    let d = b
        .ent
        .generer_bilan_a(b.etab, b.cpe, CPE, &generer(e), vendredi())
        .await
        .unwrap();
    let f = liaison(&b, e, j(3), false).await;
    let d = b
        .ent
        .ajouter_fait_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            d.id,
            &BilanFaitAjoutDto {
                liaison_id: f,
                texte: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(d.lignes.len(), 5);
    sqlx::query(
        "UPDATE ent_internat_liaison SET masque_le = now(), masque_par_user_id = $2 WHERE id = $1",
    )
    .bind(f)
    .bind(b.cpe)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    // Une ligne corrigée à la main, puis une absence annulée : la publication demande de régénérer.
    b.ent
        .modifier_ligne_bilan_a(
            b.etab,
            b.cpe,
            CPE,
            d.id,
            d.lignes[0].id,
            &BilanLigneTexteDto {
                texte: "Quatre nuits.".into(),
            },
        )
        .await
        .unwrap();
    sqlx::query("UPDATE ent_internat_absence SET statut = 'annulee' WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(b.etab)
        .bind(e)
        .execute(b.ent.pool_verif())
        .await
        .unwrap();
    let r = b
        .ent
        .publier_bilan_a(b.etab, b.cpe, CPE, d.id, vendredi())
        .await;
    assert!(refus_de(&r, "régénérez"));
}
