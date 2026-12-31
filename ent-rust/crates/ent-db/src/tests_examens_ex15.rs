//! Socle 38 examens, lot EX15 : cérémonie de remise, accord, opposition, liste imprimable, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex15::NouvelleCeremonie;
use crate::examens_ex15_liens::ReponseCeremonieLien;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use chrono::{NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

async fn compte_eleve(ent: &PgEnt, etab: Uuid, eleve: Uuid, naissance: NaiveDate) -> Uuid {
    let pool = ent.pool_verif();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', 'Élève', now(), now())")
        .bind(user).bind(format!("ex15-{}@ent.lab", user.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())").bind(user).bind(etab).execute(pool).await.unwrap();
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2").bind(etab).bind(eleve).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id, created_at) VALUES ($1, $2, $3, now())").bind(etab).bind(eleve).bind(user).execute(pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica").execute(&mut *tx).await.unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = $3 WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(eleve).bind(naissance).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    user
}

#[tokio::test]
async fn ex15_ceremonie_accord_opposition_liste() {
    let Some((mut ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let etab = cast.etablissement_id;
    let (adm, cpe, par, par_tom, prof) = (cast.administratif.user_id, cast.cpe.user_id, cast.parent_lea.user_id, cast.parent_tom.user_id, cast.prof.user_id);
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let u_lea = compte_eleve(&ent, etab, lea, NaiveDate::from_ymd_opt(2011, 5, 1).unwrap()).await;
    let u_tom = compte_eleve(&ent, etab, tom, NaiveDate::from_ymd_opt(2000, 1, 1).unwrap()).await;
    let n = || NouvelleCeremonie { titre: "Remise des diplômes".into(), lieu: Some("Gymnase".into()), a_lieu_le: Utc::now() + chrono::Duration::days(30) };

    // Droits : la gestion seule crée et lit la liste.
    for (u, r) in [(cpe, "cpe"), (par, "parent"), (prof, "prof")] {
        assert!(interdit(ent.examens_ceremonie_creer_for_actor(etab, u, r, n()).await), "{r}");
    }
    assert!(refus(ent.examens_ceremonie_creer_for_actor(etab, adm, "administratif", NouvelleCeremonie { titre: " ".into(), ..n() }).await));
    let c = ent.examens_ceremonie_creer_for_actor(etab, adm, "administratif", n()).await.unwrap();
    assert!(refus(ent.examens_ceremonie_inviter_for_actor(etab, adm, "administratif", c, vec![]).await));
    assert_eq!(ent.examens_ceremonie_inviter_for_actor(etab, adm, "administratif", c, vec![lea, tom]).await.unwrap(), 2);
    assert_eq!(ent.examens_ceremonie_inviter_for_actor(etab, adm, "administratif", c, vec![lea, tom]).await.unwrap(), 0, "idempotent");
    assert!(interdit(ent.examens_ceremonie_liste_imprimable_for_actor(etab, par, "parent", c).await));

    // EXA-442 : inviter les lauréats publiés (ni l'ajourné, ni le résultat non publié, ni qui s'est opposé).
    let session = format!("S{}", &Uuid::new_v4().simple().to_string()[..8]);
    let c2 = ent.examens_ceremonie_creer_for_actor(etab, adm, "administratif", n()).await.unwrap();
    assert!(refus(ent.examens_ceremonie_inviter_laureats_for_actor(etab, adm, "administratif", c2, "dnb", &session).await), "aucun lauréat");
    for (e, decision) in [(lea, "admis"), (tom, "ajourne")] {
        sqlx::query("INSERT INTO ent_exa_resultat_officiel (id, etablissement_id, eleve_id, examen_code, session_libelle, decision, date_resultat, source, saisi_par) \
                     VALUES (gen_random_uuid(), $1, $2, 'dnb', $3, $4, ent_aujourdhui_etab($1), 'saisie', $5)")
            .bind(etab).bind(e).bind(&session).bind(decision).bind(adm).execute(ent.pool_verif()).await.unwrap();
    }
    sqlx::query("UPDATE ent_exa_resultat_officiel SET publie_le = now(), publie_par = $3 WHERE etablissement_id = $1 AND session_libelle = $2")
        .bind(etab).bind(&session).bind(adm).execute(ent.pool_verif()).await.unwrap();
    assert!(interdit(ent.examens_ceremonie_inviter_laureats_for_actor(etab, cpe, "cpe", c2, "dnb", &session).await));
    assert_eq!(ent.examens_ceremonie_inviter_laureats_for_actor(etab, adm, "administratif", c2, "dnb", &session).await.unwrap(), 1);
    assert_eq!(ent.examens_ceremonie_inviter_laureats_for_actor(etab, adm, "administratif", c2, "dnb", &session).await.unwrap(), 0, "idempotent");

    // Léa (mineure) : sans accord du responsable, absente de la liste ; Tom (majeur) y figure.
    let l = ent.examens_ceremonie_liste_imprimable_for_actor(etab, adm, "administratif", c).await.unwrap();
    assert!(l.lignes.iter().all(|x| x.eleve_id != lea) && l.lignes.iter().any(|x| x.eleve_id == tom));
    assert_eq!(l.non_listes, 1);

    // Tableau des réponses (EXA-448) : des nombres, pour la gestion seule ; Léa est mineure sans accord.
    assert!(interdit(ent.examens_ceremonie_reponses_for_actor(etab, par, "parent", c).await));
    assert!(interdit(ent.examens_ceremonie_reponses_for_actor(etab, prof, "prof", c).await));
    let r = ent.examens_ceremonie_reponses_for_actor(etab, adm, "administratif", c).await.unwrap();
    assert_eq!((r.invites, r.attendues, r.confirmees, r.declinees, r.accords_manquants, r.oppositions), (2, 2, 0, 0, 1, 0));
    assert_eq!(r.etat, "preparee");
    assert!(ent.examens_ceremonie_reponses_for_actor(etab, adm, "administratif", Uuid::new_v4()).await.is_err(), "cérémonie inconnue");

    // Accord : titulaire de Léa seulement ; ni l'élève, ni le parent de Tom, ni pour un majeur.
    assert!(conflit(ent.examens_ceremonie_accord_for_actor(etab, u_lea, "eleve", c, lea, true).await));
    assert!(ent.examens_ceremonie_accord_for_actor(etab, par_tom, "parent", c, lea, true).await.is_err());
    assert!(conflit(ent.examens_ceremonie_accord_for_actor(etab, u_tom, "eleve", c, tom, true).await));
    ent.examens_ceremonie_accord_for_actor(etab, par, "parent", c, lea, true).await.unwrap();
    assert_eq!(ent.examens_ceremonie_reponses_for_actor(etab, adm, "administratif", c).await.unwrap().accords_manquants, 0);
    let l = ent.examens_ceremonie_liste_imprimable_for_actor(etab, adm, "administratif", c).await.unwrap();
    assert!(l.lignes.iter().any(|x| x.eleve_id == lea));

    // Opposition (R-EX29) : l'élève opposé disparaît de la liste imprimable ; levée, il revient.
    assert!(conflit(ent.examens_ceremonie_opposition_for_actor(etab, u_lea, "eleve", c, lea, true).await), "mineur : un responsable dépose");
    assert!(ent.examens_ceremonie_opposition_for_actor(etab, par_tom, "parent", c, lea, true).await.is_err());
    ent.examens_ceremonie_opposition_for_actor(etab, par, "parent", c, lea, true).await.unwrap();
    assert!(conflit(ent.examens_ceremonie_opposition_for_actor(etab, par, "parent", c, lea, true).await), "déjà déposée");
    let l = ent.examens_ceremonie_liste_imprimable_for_actor(etab, adm, "administratif", c).await.unwrap();
    assert!(l.lignes.iter().all(|x| x.eleve_id != lea));
    ent.examens_ceremonie_opposition_for_actor(etab, par, "parent", c, lea, false).await.unwrap();
    assert!(ent.examens_ceremonie_opposition_for_actor(etab, par, "parent", c, lea, false).await.is_err(), "rien à lever");
    assert!(ent.examens_ceremonie_liste_imprimable_for_actor(etab, adm, "administratif", c).await.unwrap().lignes.iter().any(|x| x.eleve_id == lea));
    // Tom, majeur : il s'oppose seul, ses parents n'ont pas la main.
    assert!(conflit(ent.examens_ceremonie_opposition_for_actor(etab, par_tom, "parent", c, tom, true).await));
    ent.examens_ceremonie_opposition_for_actor(etab, u_tom, "eleve", c, tom, true).await.unwrap();
    assert!(ent.examens_ceremonie_liste_imprimable_for_actor(etab, adm, "administratif", c).await.unwrap().lignes.iter().all(|x| x.eleve_id != tom));

    // Un élève protégé ne figure pas sur une liste qui s'imprime et circule ; il reste compté.
    let avant = ent.examens_ceremonie_liste_imprimable_for_actor(etab, adm, "administratif", c).await.unwrap();
    crate::tests_eleve_revue_securite::proteger(&ent, &cast, lea, &[]).await;
    let l = ent.examens_ceremonie_liste_imprimable_for_actor(etab, cast.direction.user_id, "direction", c).await.unwrap();
    assert!(l.lignes.iter().all(|x| x.eleve_id != lea));
    assert_eq!(l.non_listes, avant.non_listes + 1);
    ent.lever_confidentialite("direction", etab, cast.direction.user_id, lea, "fin_de_mesure").await.unwrap();

    // États : préparée -> convoquée (les familles voient) -> tenue ; pas de retour ; annulée est définitive.
    assert!(ent.examens_mes_invitations_for_actor(etab, par, "parent", lea).await.unwrap().is_empty());
    assert!(conflit(ent.examens_ceremonie_etat_for_actor(etab, adm, "administratif", c, "tenue".into()).await));
    ent.examens_ceremonie_etat_for_actor(etab, adm, "administratif", c, "convoquee".into()).await.unwrap();
    let inv = ent.examens_mes_invitations_for_actor(etab, par, "parent", lea).await.unwrap();
    assert_eq!(inv.len(), 1);
    assert!(inv[0].accord_responsable && !inv[0].opposition && !inv[0].majeur);
    ent.examens_ceremonie_presence_for_actor(etab, par, "parent", c, lea, "confirmee".into()).await.unwrap();
    let r = ent.examens_ceremonie_reponses_for_actor(etab, adm, "administratif", c).await.unwrap();
    assert_eq!((r.invites, r.confirmees, r.attendues, r.oppositions, r.etat.as_str()), (2, 1, 1, 1, "convoquee"), "Tom s'est opposé, Léa vient");
    assert!(refus(ent.examens_ceremonie_presence_for_actor(etab, par, "parent", c, lea, "peut-etre".into()).await));
    assert!(conflit(ent.examens_ceremonie_presence_for_actor(etab, par_tom, "parent", c, tom, "declinee".into()).await));
    lien_nominatif_sans_compte(&mut ent, etab, adm, c, lea).await;
    ent.examens_ceremonie_etat_for_actor(etab, adm, "administratif", c, "tenue".into()).await.unwrap();
    assert!(conflit(ent.examens_ceremonie_etat_for_actor(etab, adm, "administratif", c, "annulee".into()).await));
    assert!(conflit(ent.examens_ceremonie_presence_for_actor(etab, par, "parent", c, lea, "declinee".into()).await));

    // Aucun lien public de liste (R-EX30) : la seule table de liens est celle du lien **nominatif** d'un invité sans compte, et elle
    // ne garde ni jeton ni code (dérivés sous le secret du serveur).
    let tables: Vec<String> = sqlx::query_scalar("SELECT table_name::text FROM information_schema.tables WHERE table_name LIKE 'ent_exa_ceremonie%' AND table_name ~ '(jeton|token|lien)'")
        .fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(tables, ["ent_exa_ceremonie_lien"]);
    let secrets: i64 = sqlx::query_scalar("SELECT count(*) FROM information_schema.columns WHERE table_name = 'ent_exa_ceremonie_lien' AND column_name ~ '(jeton|token|^code$|empreinte)'")
        .fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(secrets, 0);
}

/// EXA-444 : un responsable sans compte répond par son lien, muet avant le code.
async fn lien_nominatif_sans_compte(ent: &mut PgEnt, etab: Uuid, adm: Uuid, ceremonie: Uuid, eleve: Uuid) {
    ent.install_mail_dry_run();
    let pool = ent.pool_verif();
    let personne = Uuid::new_v4();
    let mel = format!("ex15.{}@example.test", &personne.simple().to_string()[..8]);
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email) VALUES ($1,$2,'Cérémonie','Camille',$3)")
        .bind(personne).bind(etab).bind(&mel).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, autorite_parentale) VALUES ($1,$2,$3,$4,'tuteur',true)")
        .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(personne).execute(pool).await.unwrap();
    assert_eq!(ent.examens_ceremonie_liens_envoyer_for_actor(etab, adm, "administratif", ceremonie).await.unwrap(), 1);
    assert_eq!(ent.examens_ceremonie_liens_envoyer_for_actor(etab, adm, "administratif", ceremonie).await.unwrap(), 0, "un lien valable ne repart pas");
    let corps = ent.mailer().dry_run_corps().iter().find(|m| m.0 == mel).expect("courriel envoyé").2.clone();
    let apres = corps.split("#l=").nth(1).expect("lien");
    let id = Uuid::parse_str(&apres[..36]).unwrap();
    let jeton: String = apres.split("&j=").nth(1).unwrap().split_whitespace().next().unwrap().into();
    let vue = ent.examens_lien_ceremonie_consulter(etab, id, &jeton).await.unwrap();
    assert!(!format!("{vue:?}").contains("Diplômes"));
    assert!(refus(ent.examens_lien_ceremonie_consulter(etab, id, "faux").await));
    assert!(refus(ent.examens_lien_ceremonie_invitation(etab, id, &jeton, "000000").await));
    ent.examens_lien_ceremonie_code(etab, id, &jeton).await.unwrap();
    let code = super::tests_inscriptions_i3_i4::dernier_code(ent, &mel);
    let i = ent.examens_lien_ceremonie_invitation(etab, id, &jeton, &code).await.unwrap();
    assert!(i.pour_responsable);
    let r = |presence: &str| ReponseCeremonieLien { jeton: jeton.clone(), code: code.clone(), presence: presence.into(), accord: Some(true) };
    assert!(refus(ent.examens_lien_ceremonie_repondre(etab, id, r("peut-etre")).await));
    ent.examens_lien_ceremonie_repondre(etab, id, r("confirmee")).await.unwrap();
    let i = ent.examens_lien_ceremonie_invitation(etab, id, &jeton, &code).await.unwrap();
    assert!(i.accord && i.presence == "confirmee");
    // Cinq codes faux éteignent le code, même juste ensuite.
    let faux = if code == "111111" { "222222" } else { "111111" };
    for _ in 0..5 {
        assert!(refus(ent.examens_lien_ceremonie_invitation(etab, id, &jeton, faux).await));
    }
    assert!(refus(ent.examens_lien_ceremonie_invitation(etab, id, &jeton, &code).await));
}
