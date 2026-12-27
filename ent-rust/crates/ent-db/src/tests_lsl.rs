//! Socle 23, lot B11 : le livret scolaire du lycée, éprouvé contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::service::PgEnt;
use chrono::{TimeZone, Utc};
use ent_types::conseils::{ConseilSaisieDto, ParticipantSaisieDto};
use ent_types::lsl::*;
use uuid::Uuid;

const DIR: &str = "direction";
const PROF: &str = "prof";
const CPE: &str = "cpe";
const ADM: &str = "administratif";

struct Cadre {
    classe: Uuid,
    cours: Uuid,
    eleve: Uuid,
    examen: Uuid,
}

async fn exec(ent: &PgEnt, sql: &str, ids: &[Uuid]) {
    let mut q = sqlx::query(sql);
    for i in ids {
        q = q.bind(i);
    }
    q.execute(ent.pool_verif())
        .await
        .unwrap_or_else(|e| panic!("{sql} : {e}"));
}

/// Une terminale de l'année en cours, un cours tenu par le professeur du labo, un élève mineur, un conseil et un avis arrêté.
async fn cadre(ent: &PgEnt, etab: Uuid, dir: Uuid, prof: Uuid, parent: Uuid) -> Cadre {
    let pool = ent.pool_verif();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(pool)
        .await
        .unwrap();
    let (debut, fin): (chrono::NaiveDate, chrono::NaiveDate) =
        sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(pool)
            .await
            .unwrap();
    let s = Uuid::new_v4().simple().to_string()[..8].to_string();
    let (niveau, classe, matiere, eleve, periode) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Terminale générale')")
        .bind(niveau).bind(etab).bind(format!("T{s}")).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau_id) VALUES ($1,$2,$3,$4,$4,$5)")
        .bind(classe).bind(etab).bind(annee).bind(format!("TG{s}")).bind(niveau).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Philosophie')")
        .bind(matiere).bind(etab).bind(format!("P{s}")).execute(pool).await.unwrap();
    exec(
        ent,
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_id, matiere_libelle, classe_id)
         VALUES ($1,$2,$3,$4,$5,'',$6)",
        &[Uuid::new_v4(), etab, annee, prof, matiere, classe],
    )
    .await;
    let cours: Uuid = sqlx::query_scalar(
        "SELECT cours_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND classe_id = $2",
    )
    .bind(etab)
    .bind(classe)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance) VALUES ($1,$2,'Livret','Sacha','actif',(now() - interval '16 years')::date)")
        .bind(eleve).bind(etab).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(eleve).bind(classe).bind(debut).execute(pool).await.unwrap();
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: eleve,
        user_id: parent,
        foyer_id: None,
        lien: "mere".into(),
        peut_voir_notes: true,
        peut_voir_vs: true,
        peut_justifier_absence: true,
        peut_autoriser_sorties: true,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_periode (id, etablissement_id, annee_id, code, libelle, kind, date_debut, date_fin, date_arret_notes)
         VALUES ($1,$2,$3,$4,'Trimestre livret','trimestre',$5,$6,'2026-10-01')",
    )
    .bind(periode).bind(etab).bind(annee).bind(format!("L{}", &periode.simple().to_string()[..10])).bind(debut).bind(fin)
    .execute(pool)
    .await
    .unwrap();
    let h = |j: u32| Utc.with_ymd_and_hms(2026, 10, j, 17, 0, 0).unwrap();
    let conseil = ent
        .planifier_conseil_a(
            etab,
            dir,
            DIR,
            &ConseilSaisieDto {
                classe_id: classe,
                periode_id: periode,
                serie_id: None,
                debut: h(20),
                fin: None,
                salle_id: None,
                president_user_id: dir,
                secretaire_user_id: None,
            },
            h(1),
        )
        .await
        .unwrap()
        .id;
    ent.ajouter_participant_a(
        etab,
        dir,
        DIR,
        conseil,
        &ParticipantSaisieDto {
            user_id: prof,
            role: "professeur".into(),
            eleve_cas_id: None,
        },
        h(1),
    )
    .await
    .ok();
    for etat in ["prepare", "en_seance"] {
        exec(
            ent,
            &format!("UPDATE cns_conseil SET etat = '{etat}' WHERE id = $1"),
            &[conseil],
        )
        .await;
    }
    let examen = Uuid::new_v4();
    exec(
        ent,
        "INSERT INTO cns_examen (id, etablissement_id, conseil_id, eleve_id, etat, avis_examen, arrete_par, arrete_le, version)
         VALUES ($1,$2,$3,$4,'arrete','favorable',$5,now(),1)",
        &[examen, etab, conseil, eleve, dir],
    )
    .await;
    Cadre {
        classe,
        cours,
        eleve,
        examen,
    }
}

fn saisie(c: &Cadre, texte: &str, valider: bool, version: i32) -> LslAppreciationSaisieDto {
    LslAppreciationSaisieDto {
        cours_id: c.cours,
        eleve_id: c.eleve,
        texte: texte.into(),
        valider,
        version,
    }
}

#[tokio::test]
async fn du_professeur_au_visa_puis_a_la_famille() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof, cpe, parent, autre_parent, sec) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
        cast.administratif.user_id,
    );
    let c = cadre(&ent, etab, dir, prof, parent).await;

    // Le professeur voit son cours ; un brouillon reste un manque, l'appréciation validée le comble.
    let mes = ent.lsl_mes_cours_for_actor(etab, prof, PROF).await.unwrap();
    let ligne = mes
        .iter()
        .find(|x| x.cours_id == c.cours)
        .expect("cours de terminale");
    assert_eq!(ligne.eleves.len(), 1);
    ent.lsl_appreciation_enregistrer_for_actor(etab, prof, PROF, saisie(&c, "Brouillon", false, 0))
        .await
        .unwrap();
    let suivi = ent
        .lsl_suivi_for_actor(etab, dir, DIR, c.classe)
        .await
        .unwrap();
    assert_eq!(
        suivi.eleves[0].appreciations_manquantes,
        vec!["Philosophie".to_string()]
    );
    assert_eq!(suivi.eleves[0].avis.as_deref(), Some("favorable"));
    assert!(!suivi.eleves[0].vise && suivi.controle && suivi.peut_viser);
    // Version périmée refusée.
    assert!(refus(
        ent.lsl_appreciation_enregistrer_for_actor(
            etab,
            prof,
            PROF,
            saisie(&c, "Écrasement", true, 0)
        )
        .await
    ));
    ent.lsl_appreciation_enregistrer_for_actor(
        etab,
        prof,
        PROF,
        saisie(&c, "Élève engagé et régulier.", true, 1),
    )
    .await
    .unwrap();
    assert!(ent
        .lsl_suivi_for_actor(etab, dir, DIR, c.classe)
        .await
        .unwrap()
        .eleves[0]
        .appreciations_manquantes
        .is_empty());

    // La vie scolaire saisit les engagements et ne voit rien d'autre.
    ent.lsl_engagement_ajouter_for_actor(etab, cpe, CPE, c.eleve, "Délégué de classe")
        .await
        .unwrap();
    let vs = ent
        .lsl_suivi_for_actor(etab, cpe, CPE, c.classe)
        .await
        .unwrap();
    assert!(!vs.controle && vs.eleves[0].avis.is_none() && vs.eleves[0].engagements.len() == 1);
    assert!(interdit(
        ent.lsl_viser_for_actor(etab, cpe, CPE, c.eleve, "favorable")
            .await
    ));
    assert!(interdit(
        ent.lsl_appreciation_enregistrer_for_actor(etab, cpe, CPE, saisie(&c, "x", true, 2))
            .await
    ));

    // Rien n'est montré à la famille avant le visa.
    let avant = ent.lsl_moi_for_actor(etab, parent, "parent").await.unwrap();
    assert!(avant
        .iter()
        .any(|x| x.eleve_id == c.eleve && x.avis.is_none()));
    assert!(refus(
        ent.lsl_demander_explication_for_actor(etab, parent, "parent", c.eleve, "Pourquoi ?")
            .await
    ));

    // Le visa porte sur l'avis lu ; il fige les appréciations.
    assert!(refus(
        ent.lsl_viser_for_actor(etab, dir, DIR, c.eleve, "tres_favorable")
            .await
    ));
    ent.lsl_viser_for_actor(etab, dir, DIR, c.eleve, "favorable")
        .await
        .unwrap();
    assert!(refus(
        ent.lsl_appreciation_enregistrer_for_actor(
            etab,
            prof,
            PROF,
            saisie(&c, "Trop tard", true, 2)
        )
        .await
    ));
    let apres = ent.lsl_moi_for_actor(etab, parent, "parent").await.unwrap();
    assert!(apres
        .iter()
        .any(|x| x.eleve_id == c.eleve && x.avis.as_deref() == Some("favorable")));
    assert!(!ent
        .lsl_moi_for_actor(etab, autre_parent, "parent")
        .await
        .unwrap()
        .iter()
        .any(|x| x.eleve_id == c.eleve));

    // Explication : un autre foyer ne peut rien, une seule demande en attente, le chef répond.
    assert!(ent
        .lsl_demander_explication_for_actor(etab, autre_parent, "parent", c.eleve, "Pourquoi ?")
        .await
        .is_err());
    ent.lsl_demander_explication_for_actor(
        etab,
        parent,
        "parent",
        c.eleve,
        "Pouvez-vous expliquer ?",
    )
    .await
    .unwrap();
    assert!(refus(
        ent.lsl_demander_explication_for_actor(etab, parent, "parent", c.eleve, "Encore ?")
            .await
    ));
    let demande = ent
        .lsl_suivi_for_actor(etab, dir, DIR, c.classe)
        .await
        .unwrap()
        .eleves[0]
        .demandes[0]
        .id;
    assert!(interdit(
        ent.lsl_repondre_for_actor(etab, sec, ADM, demande, "Réponse")
            .await
    ));
    ent.lsl_repondre_for_actor(etab, dir, DIR, demande, "Au vu des résultats de l'année.")
        .await
        .unwrap();

    // L'aide à la saisie n'est jamais pour un professeur.
    assert!(interdit(
        ent.lsl_export_csv_for_actor(etab, prof, PROF, c.classe)
            .await
    ));
    let csv = ent
        .lsl_export_csv_for_actor(etab, sec, ADM, c.classe)
        .await
        .unwrap();
    assert!(
        csv.contains(
            "Livret;Sacha;Favorable;Délégué de classe;Philosophie;Élève engagé et régulier."
        ),
        "{csv}"
    );

    // Un avis corrigé par le conseil fait tomber le visa.
    exec(
        &ent,
        "UPDATE cns_examen SET avis_examen = 'tres_favorable', version = version + 1 WHERE id = $1",
        &[c.examen],
    )
    .await;
    let suivi = ent
        .lsl_suivi_for_actor(etab, dir, DIR, c.classe)
        .await
        .unwrap();
    assert!(!suivi.eleves[0].vise && suivi.eleves[0].a_revoir);
    assert!(ent
        .lsl_moi_for_actor(etab, parent, "parent")
        .await
        .unwrap()
        .iter()
        .all(|x| x.eleve_id != c.eleve || x.avis.is_none()));

    // Les notes fermées à un responsable ferment aussi le livret.
    exec(
        &ent,
        "UPDATE ent_eleve_lien SET peut_voir_notes = false WHERE eleve_id = $1 AND user_id = $2",
        &[c.eleve, parent],
    )
    .await;
    assert!(ent
        .lsl_moi_for_actor(etab, parent, "parent")
        .await
        .unwrap()
        .iter()
        .all(|x| x.eleve_id != c.eleve));

    // Engagement retiré.
    let id = ent
        .lsl_suivi_for_actor(etab, cpe, CPE, c.classe)
        .await
        .unwrap()
        .eleves[0]
        .engagements[0]
        .id;
    ent.lsl_engagement_retirer_for_actor(etab, cpe, CPE, id)
        .await
        .unwrap();
    assert!(ent
        .lsl_suivi_for_actor(etab, cpe, CPE, c.classe)
        .await
        .unwrap()
        .eleves[0]
        .engagements
        .is_empty());
}
