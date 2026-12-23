//! Socle 9, lot X6 : import de la structure STS-web (divisions, groupes, matières, services).
//! Contre la base locale de labo ; sans `ENT_DATABASE_URL`, le scénario est ignoré.
//! Chaque test crée son propre établissement (identifiants neufs).

use super::*;
use crate::imports_sts::IssueSts;
use ent_echanges::sts_structure::lire;
use ent_types::personnels::IdentifiantAgentBody;
use uuid::Uuid;

const MDP: &str = "MotDePasse-X6-Aa9!";

const STS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<STS_EDT>
 <PARAMETRES><UAJ>0123456A</UAJ><ANNEE_SCOLAIRE>2026</ANNEE_SCOLAIRE></PARAMETRES>
 <DONNEES>
  <STRUCTURE>
   <DIVISIONS><DIVISION CODE="6A"><LIBELLE_EDITION>6e A</LIBELLE_EDITION>
     <SERVICES>
      <SERVICE CODE_MATIERE="020100" NB_H_COURS="4,5"><ENSEIGNANTS><ENSEIGNANT ID="S77"/></ENSEIGNANTS></SERVICE>
      <SERVICE CODE_MATIERE="020100"><ENSEIGNANTS><ENSEIGNANT ID="S99"/></ENSEIGNANTS></SERVICE>
     </SERVICES></DIVISION></DIVISIONS>
   <GROUPES><GROUPE CODE="6A-G1"><LIBELLE_LONG>Groupe 1</LIBELLE_LONG>
     <DIVISIONS_APPARTENANCE><DIVISION_APPARTENANCE CODE="6A"/></DIVISIONS_APPARTENANCE>
     <SERVICES><SERVICE CODE_MATIERE="020100"><ENSEIGNANTS><ENSEIGNANT ID="S77"/></ENSEIGNANTS></SERVICE></SERVICES>
   </GROUPE></GROUPES>
  </STRUCTURE>
  <NOMENCLATURES><MATIERES><MATIERE CODE="020100"><LIBELLE_LONG>MATHEMATIQUES</LIBELLE_LONG></MATIERE></MATIERES></NOMENCLATURES>
  <INDIVIDUS>
   <INDIVIDU ID="S77"><NOM_USAGE>Rogue</NOM_USAGE><PRENOM>Severus</PRENOM><NUMEN>1AB23CD45EF67</NUMEN></INDIVIDU>
   <INDIVIDU ID="S99"><NOM_USAGE>Inconnu</NOM_USAGE><PRENOM>Ex</PRENOM></INDIVIDU>
  </INDIVIDUS>
 </DONNEES>
</STS_EDT>"#;

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    // Pas de rejeu de migrations pendant la création du compte (déclencheur « un agent par compte »).
    let garde = crate::migrate::garde_rejeu_partagee(ent.pool_verif()).await;
    let email = format!("x6-{role}-{}@ent.local", Uuid::new_v4().simple());
    let id = ent
        .register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id;
    garde.liberer().await;
    id
}

async fn compter(ent: &PgEnt, table: &str, etab: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as(&format!(
        "SELECT count(*) FROM {table} WHERE etablissement_id = $1"
    ))
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    n
}

#[tokio::test]
async fn sts_structure_apercu_sans_ecriture_validation_puis_rejeu_sans_doublon() {
    let Some(ent) = connecter().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let adm = compte(&ent, etab, "administratif").await;
    let prof = compte(&ent, etab, "prof").await;
    ent.referentiel_assurer_annee(etab, domain_eleve::horloge::jour_paris())
        .await
        .unwrap();
    // L'enseignant S77 est rattaché à l'agent du compte « prof » ; S99 ne l'est pas.
    let (agent,): (Uuid,) = sqlx::query_as(
        "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab)
    .bind(prof)
    .fetch_one(ent.pool())
    .await
    .expect("un agent pour le compte");
    ent.ajouter_identifiant_agent_for_actor(
        etab,
        dir,
        "direction",
        agent,
        &IdentifiantAgentBody {
            systeme: "sts".into(),
            valeur: "S77".into(),
        },
    )
    .await
    .expect("identifiant STS");

    let lecture = lire(STS).expect("lecture");

    // Un professeur n'importe rien.
    assert!(matches!(
        ent.importer_sts_structure_for_actor(etab, prof, "prof", &lecture, None, false)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Aperçu : le plan est calculé, rien n'est écrit.
    let IssueSts::Plan(p) = ent
        .importer_sts_structure_for_actor(etab, adm, "administratif", &lecture, None, false)
        .await
        .expect("aperçu")
    else {
        panic!("année attendue");
    };
    assert_eq!(p.bilan.divisions_nouvelles, 1);
    assert_eq!(p.bilan.groupes_nouveaux, 1);
    assert_eq!(p.bilan.matieres_nouvelles, 1);
    assert_eq!(p.bilan.services_nouveaux, 2, "6A et le groupe pour S77");
    assert_eq!(p.bilan.services_non_rattaches, 1, "S99 n'est pas rattaché");
    assert!(p
        .services
        .iter()
        .any(|s| s.statut == "enseignant_non_rattache"
            && s.enseignant_nom.as_deref() == Some("Inconnu Ex")));
    for t in ["ent_classe", "ent_groupe", "ent_service_enseignement"] {
        assert_eq!(
            compter(&ent, t, etab).await,
            0,
            "{t} : l'aperçu n'écrit rien"
        );
    }
    // Le NUMEN ne figure nulle part dans le plan.
    assert!(!format!("{p:?}").contains("1AB23CD45EF67"));

    // Validation : tout ce qui manque est créé, le service de S99 reste en attente.
    let IssueSts::Plan(v) = ent
        .importer_sts_structure_for_actor(etab, adm, "administratif", &lecture, None, true)
        .await
        .expect("validation")
    else {
        panic!("année attendue");
    };
    assert_eq!(v.bilan.services_nouveaux, 2);
    assert_eq!(compter(&ent, "ent_classe", etab).await, 1);
    assert_eq!(compter(&ent, "ent_groupe", etab).await, 1);
    assert_eq!(compter(&ent, "ent_service_enseignement", etab).await, 2);
    let (source, classe_du_groupe): (String, Option<Uuid>) = sqlx::query_as(
        "SELECT (SELECT source FROM ent_service_enseignement WHERE etablissement_id = $1 LIMIT 1),
                (SELECT classe_id FROM ent_groupe WHERE etablissement_id = $1)",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(source, "import_sts");
    assert!(
        classe_du_groupe.is_some(),
        "le groupe d'une seule division la suit"
    );

    // Rejeu : plus rien à créer, rien de dupliqué, l'existant n'a pas bougé.
    let IssueSts::Plan(r) = ent
        .importer_sts_structure_for_actor(etab, adm, "administratif", &lecture, None, true)
        .await
        .expect("rejeu")
    else {
        panic!("année attendue");
    };
    assert_eq!(
        (
            r.bilan.divisions_nouvelles,
            r.bilan.groupes_nouveaux,
            r.bilan.matieres_nouvelles,
            r.bilan.services_nouveaux
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(r.bilan.services_existants, 2);
    assert_eq!(compter(&ent, "ent_classe", etab).await, 1);
    assert_eq!(compter(&ent, "ent_service_enseignement", etab).await, 2);

    // Autre établissement : rien n'y a été créé.
    let autre = Uuid::new_v4();
    assert_eq!(compter(&ent, "ent_classe", autre).await, 0);
}
