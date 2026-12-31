//! Socle 38 examens, lot EX7 : sujets confidentiels, journal d'accès, gel, compromission, lot d'impression, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession};
use crate::examens_ex3::NouvelleSalle;
use crate::examens_ex7::NouveauSujet;
use crate::service::{EntDbError, RefusMetier};
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn sujet(variante: &str) -> NouveauSujet {
    NouveauSujet { variante: variante.into(), fichier_ref: format!("objet/{}", Uuid::new_v4()), empreinte: "a".repeat(64) }
}

#[tokio::test]
async fn ex7_sujets_acces_gel_compromission_impression() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let etab = cast.etablissement_id;
    let (adm, cpe, par, prof) = (cast.administratif.user_id, cast.cpe.user_id, cast.parent_lea.user_id, cast.prof.user_id);
    let lea = cast.eleve_lea_id;
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(pool).await.unwrap();
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let midi = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(11, 0, 0).unwrap(), Utc);
    let sid = ent.examens_session_creer_for_actor(etab, adm, "administratif", NouvelleSession {
        annee_id: None, nature: "interne".into(), gabarit_code: None, titre: format!("SJ-{}", &Uuid::new_v4().simple().to_string()[..8]),
        du: jour.max(debut_an), au: jour.min(fin_an).max(jour.max(debut_an)), responsable_user_id: None, regle_notes: None }).await.unwrap();
    let ep = ent.examens_epreuve_ajouter_for_actor(etab, adm, "administratif", sid, NouvelleEpreuve {
        matiere_id: None, libelle: "Maths".into(), nature: "ecrit".into(), debut: midi, duree_minutes: 60, materiel: None, anonymat: None }).await.unwrap();

    // Droits : personne d'autre que la gestion et les auteurs.
    for (u, r) in [(cpe, "cpe"), (par, "parent"), (prof, "prof")] {
        assert!(interdit(ent.examens_sujet_deposer_for_actor(etab, u, r, ep, sujet("standard")).await), "{r}");
        assert!(interdit(ent.examens_sujets_for_actor(etab, u, r, ep).await), "{r}");
    }
    // Gardes de dépôt.
    assert!(refus(ent.examens_sujet_deposer_for_actor(etab, adm, "administratif", ep, sujet("inconnue")).await));
    assert!(refus(ent.examens_sujet_deposer_for_actor(etab, adm, "administratif", ep, NouveauSujet { variante: "standard".into(), fichier_ref: "x".into(), empreinte: "zz".into() }).await));
    // L'auteur désigné dépose ; le parent ne peut pas être auteur.
    assert!(interdit(ent.examens_sujet_auteur_ajouter_for_actor(etab, prof, "prof", ep, prof).await));
    assert!(refus(ent.examens_sujet_auteur_ajouter_for_actor(etab, adm, "administratif", ep, par).await));
    ent.examens_sujet_auteur_ajouter_for_actor(etab, adm, "administratif", ep, prof).await.unwrap();
    assert!(conflit(ent.examens_sujet_auteur_ajouter_for_actor(etab, adm, "administratif", ep, prof).await));
    let s1 = ent.examens_sujet_deposer_for_actor(etab, prof, "prof", ep, sujet("standard")).await.unwrap();
    let s2 = ent.examens_sujet_deposer_for_actor(etab, adm, "administratif", ep, sujet("standard")).await.unwrap();
    let l = ent.examens_sujets_for_actor(etab, prof, "prof", ep).await.unwrap();
    assert_eq!(l.iter().filter(|s| s.variante == "standard").map(|s| s.version).collect::<Vec<_>>(), vec![1, 2]);
    assert!(l.iter().any(|s| s.id == s1 && s.etat == "depose") && l.iter().any(|s| s.id == s2));

    // Le délai de gel réglé (2 jours par défaut) signale les versions non gelées d'une épreuve proche.
    let dans = |j: i32| sqlx::query("UPDATE ent_exa_epreuve SET debut = now() + make_interval(days => $2) WHERE id = $1").bind(ep).bind(j).execute(pool);
    dans(10).await.unwrap();
    assert!(ent.examens_sujets_for_actor(etab, adm, "administratif", ep).await.unwrap().iter().all(|s| !s.gel_a_faire));
    dans(1).await.unwrap();
    assert!(ent.examens_sujets_for_actor(etab, adm, "administratif", ep).await.unwrap().iter().all(|s| s.gel_a_faire));

    // Journal d'accès : chaque ouverture est tracée ; l'auteur n'y a pas accès ; un tiers ne peut pas ouvrir.
    assert!(interdit(ent.examens_sujet_ouvrir_for_actor(etab, cpe, "cpe", s1, false).await));
    assert!(interdit(ent.examens_sujet_ouvrir_for_actor(etab, par, "parent", Uuid::new_v4(), false).await), "sujet inconnu : même réponse qu'interdit");
    let o = ent.examens_sujet_ouvrir_for_actor(etab, prof, "prof", s1, false).await.unwrap();
    assert_eq!(o.version, 1);
    ent.examens_sujet_ouvrir_for_actor(etab, adm, "administratif", s1, true).await.unwrap();
    assert!(interdit(ent.examens_sujets_journal_for_actor(etab, prof, "prof", ep).await));
    let j = ent.examens_sujets_journal_for_actor(etab, adm, "administratif", ep).await.unwrap();
    assert!(j.iter().any(|a| a.user_id == prof && a.nature == "ouverture") && j.iter().any(|a| a.user_id == adm && a.nature == "telechargement"));
    assert!(sqlx::query("DELETE FROM ent_exa_sujet_acces").execute(pool).await.is_err(), "journal en ajout seul");

    // Validation, gel, impression.
    assert!(interdit(ent.examens_sujet_valider_for_actor(etab, prof, "prof", s1).await), "l'auteur ne valide pas son sujet");
    assert!(conflit(ent.examens_impression_tracer_for_actor(etab, adm, "administratif", s1, None, 10).await), "pas d'impression avant validation");
    ent.examens_sujet_valider_for_actor(etab, adm, "administratif", s1).await.unwrap();
    assert!(conflit(ent.examens_sujet_valider_for_actor(etab, adm, "administratif", s1).await));
    assert!(matches!(ent.examens_sujets_geler_for_actor(etab, adm, "administratif", Uuid::new_v4()).await, Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))), "épreuve inconnue : introuvable");
    assert_eq!(ent.examens_sujets_geler_for_actor(etab, adm, "administratif", ep).await.unwrap(), 1, "seul le validé gèle");
    assert_eq!(ent.examens_sujets_geler_for_actor(etab, adm, "administratif", ep).await.unwrap(), 0);
    assert!(refus(ent.examens_impression_tracer_for_actor(etab, adm, "administratif", s1, None, 0).await));
    ent.examens_impression_tracer_for_actor(etab, adm, "administratif", s1, None, 25).await.unwrap();
    assert!(sqlx::query("UPDATE ent_exa_sujet SET fichier_ref = 'autre' WHERE id = $1").bind(s1).execute(pool).await.is_err(), "le contenu d'une version ne change pas");

    // Lot d'impression : un candidat placé compte dans « standard ».
    let site = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Site EX7')").bind(site).bind(etab).bind(format!("EX7-{}", &site.simple().to_string()[..8])).execute(pool).await.unwrap();
    let salle_id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, capacite, actif, site_id, created_by_user_id) VALUES ($1, $2, $3, 'Salle EX7', 30, true, $4, $5)")
        .bind(salle_id).bind(etab).bind(format!("EX7-{}", &salle_id.simple().to_string()[..8])).bind(site).bind(adm).execute(pool).await.unwrap();
    ent.examens_public_ajouter_for_actor(etab, adm, "administratif", ep, CiblePublic { niveau_id: None, classe_id: None, groupe_id: None, eleve_id: Some(lea) }).await.unwrap();
    let salle = ent.examens_salle_ajouter_for_actor(etab, adm, "administratif", ep, NouvelleSalle { salle_id, capacite_utile: Some(10), a_part: false, responsable_user_id: None }).await.unwrap();
    ent.examens_placement_appliquer_for_actor(etab, adm, "administratif", ep).await.unwrap();
    assert!(interdit(ent.examens_impression_lot_for_actor(etab, prof, "prof", ep).await));
    let lot = ent.examens_impression_lot_for_actor(etab, adm, "administratif", ep).await.unwrap();
    assert!(lot.iter().any(|x| x.salle_epreuve_id == salle && x.variante == "standard" && x.exemplaires >= 1));
    ent.examens_impression_tracer_for_actor(etab, adm, "administratif", s1, Some(salle), 3).await.unwrap();
    assert!(matches!(ent.examens_impression_tracer_for_actor(etab, adm, "administratif", s1, Some(Uuid::new_v4()), 3).await, Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))));

    // Compromission : définitive ; le secours validé est signalé.
    assert!(interdit(ent.examens_sujet_compromettre_for_actor(etab, prof, "prof", s1).await));
    let c = ent.examens_sujet_compromettre_for_actor(etab, adm, "administratif", s1).await.unwrap();
    assert!(!c.secours_disponible);
    assert!(conflit(ent.examens_sujet_compromettre_for_actor(etab, adm, "administratif", s1).await));
    let sec = ent.examens_sujet_deposer_for_actor(etab, adm, "administratif", ep, sujet("secours")).await.unwrap();
    ent.examens_sujet_valider_for_actor(etab, adm, "administratif", sec).await.unwrap();
    assert!(ent.examens_sujet_compromettre_for_actor(etab, adm, "administratif", s2).await.unwrap().secours_disponible);
    assert!(conflit(ent.examens_sujet_valider_for_actor(etab, adm, "administratif", s2).await), "un sujet compromis ne se valide plus");

    // EXA-179 : le corrigé ne se publie qu'après la fin de l'épreuve, par la gestion ou un auteur.
    let corrige = ent.examens_sujet_deposer_for_actor(etab, adm, "administratif", ep, sujet("corrige")).await.unwrap();
    assert!(conflit(ent.examens_sujet_publier_for_actor(etab, adm, "administratif", corrige, true).await), "non validé");
    ent.examens_sujet_valider_for_actor(etab, adm, "administratif", corrige).await.unwrap();
    assert!(interdit(ent.examens_sujet_publier_for_actor(etab, par, "parent", corrige, true).await));
    for (decalage, attendu_publie) in [("1 day", false), ("-2 days", true)] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL session_replication_role = replica").execute(&mut *tx).await.unwrap();
        sqlx::query("UPDATE ent_exa_epreuve SET debut = now() + $2::interval WHERE id = $1").bind(ep).bind(decalage).execute(&mut *tx).await.unwrap();
        sqlx::query("UPDATE ent_exa_salle SET fin_prevue = now() + $2::interval WHERE epreuve_id = $1").bind(ep).bind(decalage).execute(&mut *tx).await.unwrap();
        tx.commit().await.unwrap();
        let r = ent.examens_sujet_publier_for_actor(etab, adm, "administratif", corrige, true).await;
        assert_eq!(r.is_ok(), attendu_publie, "{decalage}");
    }
    let l = ent.examens_sujets_for_actor(etab, adm, "administratif", ep).await.unwrap();
    assert!(l.iter().any(|x| x.id == corrige && x.publie_le.is_some()));
    ent.examens_sujet_publier_for_actor(etab, adm, "administratif", corrige, false).await.unwrap();
    assert!(ent.examens_sujets_for_actor(etab, adm, "administratif", ep).await.unwrap().iter().all(|x| x.publie_le.is_none()));
}

#[tokio::test]
async fn ex7_depot_du_fichier_et_telechargements_journalises() {
    let Some((mut ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    ent.installer_presigner(ent_object::presign::Presigner::local(b"cle-de-test-examens-0123456789abcdef", 60).unwrap());
    ent.installer_objets(ent_object::ObjectStore::with_provider(std::sync::Arc::new(ent_object::provider::MemoryProvider::new())));
    let etab = cast.etablissement_id;
    let (adm, cpe, par, prof) = (cast.administratif.user_id, cast.cpe.user_id, cast.parent_lea.user_id, cast.prof.user_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(pool).await.unwrap();
    // Une épreuve d'hier : son corrigé peut être publié.
    let hier = DateTime::<Utc>::from_naive_utc_and_offset(jour.pred_opt().unwrap().and_hms_opt(8, 0, 0).unwrap(), Utc);
    let debut_an: NaiveDate = sqlx::query_scalar("SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let du = jour.pred_opt().unwrap().max(debut_an);
    let sid = ent.examens_session_creer_for_actor(etab, adm, "administratif", NouvelleSession {
        annee_id: None, nature: "interne".into(), gabarit_code: None, titre: format!("FI-{}", &Uuid::new_v4().simple().to_string()[..8]),
        du, au: jour.max(du), responsable_user_id: None, regle_notes: None }).await.unwrap();
    let ep = ent.examens_epreuve_ajouter_for_actor(etab, adm, "administratif", sid, NouvelleEpreuve {
        matiere_id: None, libelle: "Maths".into(), nature: "ecrit".into(), debut: hier, duree_minutes: 60, materiel: None, anonymat: None }).await.unwrap();
    ent.examens_public_ajouter_for_actor(etab, adm, "administratif", ep, CiblePublic { niveau_id: None, classe_id: None, groupe_id: None, eleve_id: Some(cast.eleve_lea_id) }).await.unwrap();

    let pdf: &[u8] = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n";
    assert!(interdit(ent.examens_sujet_deposer_fichier_for_actor(etab, prof, "prof", ep, "standard", "sujet.pdf", pdf).await));
    assert!(refus(ent.examens_sujet_deposer_fichier_for_actor(etab, adm, "administratif", ep, "corrige", "sujet.pdf", b"pas un pdf").await));
    let id = ent.examens_sujet_deposer_fichier_for_actor(etab, adm, "administratif", ep, "corrige", "corrige.pdf", pdf).await.unwrap();
    assert!(interdit(ent.examens_sujet_lien_for_actor(etab, cpe, "cpe", id).await));
    assert!(!ent.examens_sujet_lien_for_actor(etab, adm, "administratif", id).await.unwrap().is_empty());
    // Une version saisie par référence n'a pas de fichier à télécharger.
    let sans = ent.examens_sujet_deposer_for_actor(etab, adm, "administratif", ep, sujet("standard")).await.unwrap();
    assert!(conflit(ent.examens_sujet_lien_for_actor(etab, adm, "administratif", sans).await));
    // Publié : la famille du candidat le télécharge, et le journal le dit.
    assert!(ent.examens_sujet_publie_lien_for_actor(etab, par, "parent", id).await.is_err());
    ent.examens_sujet_valider_for_actor(etab, adm, "administratif", id).await.unwrap();
    ent.examens_sujet_publier_for_actor(etab, adm, "administratif", id, true).await.unwrap();
    assert!(!ent.examens_sujet_publie_lien_for_actor(etab, par, "parent", id).await.unwrap().is_empty());
    assert!(ent.examens_sujet_publie_lien_for_actor(etab, cast.parent_tom.user_id, "parent", id).await.is_err(), "un autre foyer");
    let journal = ent.examens_sujets_journal_for_actor(etab, adm, "administratif", ep).await.unwrap();
    assert!(journal.iter().any(|a| a.user_id == par && a.nature == "telechargement"));

    // Banque de sujets (EXA-180) : l'auteur ou la gestion verse une version validée d'une épreuve tenue.
    assert!(conflit(ent.examens_sujet_banque_for_actor(etab, adm, "administratif", sans, true).await), "version non validée");
    assert!(interdit(ent.examens_sujet_banque_for_actor(etab, cpe, "cpe", id, true).await));
    assert!(ent.examens_banque_for_actor(etab, prof, "prof").await.unwrap().iter().all(|s| s.sujet_id != id), "rien avant la décision");
    ent.examens_sujet_banque_for_actor(etab, adm, "administratif", id, true).await.unwrap();
    assert!(ent.examens_banque_for_actor(etab, prof, "prof").await.unwrap().iter().any(|s| s.sujet_id == id && s.epreuve == "Maths"));
    for (u, r) in [(par, "parent"), (cpe, "cpe")] {
        assert!(interdit(ent.examens_banque_for_actor(etab, u, r).await), "{r}");
    }
    assert!(!ent.examens_banque_lien_for_actor(etab, prof, "prof", id).await.unwrap().is_empty());
    assert!(ent.examens_sujets_journal_for_actor(etab, adm, "administratif", ep).await.unwrap().iter().any(|a| a.user_id == prof && a.nature == "telechargement"));
    ent.examens_sujet_banque_for_actor(etab, adm, "administratif", id, false).await.unwrap();
    assert!(ent.examens_banque_lien_for_actor(etab, prof, "prof", id).await.is_err(), "retiré de la banque");
}
