//! Socle 42, lot V14a (migration 738) : inscription des familles, places, liste d'attente, tirage au sort.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v0a::Cadre;
use crate::voyages_inscription::{AttributionSaisie, CandidatureSaisie, ClassementSaisie, OuvertureSaisie, TirageSaisie};
use ent_auth::Role;
use uuid::Uuid;

/// Une sortie ouverte à places limitées (`libres` places en plus des participants déjà inscrits) et trois familles.
struct Banc {
    c: Cadre,
    sortie: Uuid,
    parents: Vec<Uuid>,
}

async fn banc(libres: i32) -> Option<Banc> {
    let c = Cadre::nouveau().await?;
    let s = c.creer("Voyage à places limitées", "voyage").await;
    c.jusqu_a_ouverte(s.id).await;
    let deja: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_participant WHERE sortie_id = $1 AND etat NOT IN ('propose','liste_attente','desiste','retire','exclu_disciplinaire')",
    )
    .bind(s.id)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_sortie SET places = $2 WHERE id = $1").bind(s.id).bind(deja as i32 + libres).execute(c.ent.pool_verif()).await.unwrap();
    let mut parents = Vec::new();
    for e in c.eleves.iter().take(3) {
        let user = crate::tests_voyages_v0a::compte(&c.ent, c.etab, "parent").await;
        sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, lien, autorite_parentale) VALUES ($1,$2,$3,$4,'mere',true)")
            .bind(Uuid::new_v4())
            .bind(c.etab)
            .bind(e)
            .bind(user)
            .execute(c.ent.pool_verif())
            .await
            .unwrap();
        parents.push(user);
    }
    Some(Banc { c, sortie: s.id, parents })
}

impl Banc {
    fn porteur(&self) -> crate::Acteur<'static> {
        self.c.a(self.c.prof, Role::Prof)
    }
    fn famille(&self, i: usize) -> crate::Acteur<'static> {
        self.c.a(self.parents[i], Role::Parent)
    }
    async fn candidater(&self, i: usize) -> Result<(), crate::service::EntDbError> {
        self.c.ent.voyage_candidater(&self.famille(i), self.sortie, CandidatureSaisie { eleve_id: self.c.eleves[i] }).await
    }
    async fn etat(&self, i: usize) -> Option<String> {
        sqlx::query_scalar("SELECT etat FROM ent_sortie_participant WHERE sortie_id = $1 AND eleve_id = $2")
            .bind(self.sortie)
            .bind(self.c.eleves[i])
            .fetch_optional(self.c.ent.pool_verif())
            .await
            .unwrap()
    }
    async fn ouvrir(&self, critere: &str, libelle: Option<&str>) -> Result<(), crate::service::EntDbError> {
        self.c
            .ent
            .voyage_inscription_ouvrir(&self.porteur(), self.sortie, OuvertureSaisie { critere: critere.into(), critere_libelle: libelle.map(Into::into) })
            .await
            .map(|_| ())
    }
}

/// Ouverture, candidatures, fermeture, attribution par date, liste d'attente, promotion du suivant.
#[tokio::test]
async fn inscription_par_date_liste_d_attente_et_promotion() {
    let Some(b) = banc(2).await else { return };
    // Rien avant l'ouverture ; critère pédagogique sans libellé refusé ; un tiers n'ouvre pas.
    assert!(b.candidater(0).await.is_err());
    assert!(b.ouvrir("pedagogique", None).await.is_err());
    assert!(b.c.ent.voyage_inscription_ouvrir(&b.famille(0), b.sortie, OuvertureSaisie { critere: "date".into(), critere_libelle: None }).await.is_err());
    b.ouvrir("date", None).await.unwrap();
    assert!(b.ouvrir("date", None).await.is_err(), "déjà ouverte");
    // Les familles voient la sortie ouverte ; une candidature par élève ; un tiers ne candidate pas pour l'enfant d'un autre.
    assert_eq!(b.c.ent.voyages_inscriptions_ouvertes(&b.famille(0)).await.unwrap().len(), 1);
    b.candidater(0).await.unwrap();
    assert!(b.candidater(0).await.is_err(), "une seule candidature");
    assert!(b.c.ent.voyage_candidater(&b.famille(1), b.sortie, CandidatureSaisie { eleve_id: b.c.eleves[0] }).await.is_err(), "pas son enfant");
    b.candidater(1).await.unwrap();
    b.candidater(2).await.unwrap();
    // Retirer puis reprendre : la candidature passe en fin de file (la date compte).
    b.c.ent.voyage_candidature_retirer(&b.famille(0), b.sortie, b.c.eleves[0]).await.unwrap();
    b.candidater(0).await.unwrap();
    // L'attribution attend la fermeture.
    assert!(b.c.ent.voyage_inscription_attribuer(&b.porteur(), b.sortie, AttributionSaisie { mode: "date".into(), tirage_id: None }).await.is_err());
    assert!(b.c.ent.voyage_inscription_fermer(&b.famille(0), b.sortie).await.is_err());
    let v = b.c.ent.voyage_inscription_fermer(&b.porteur(), b.sortie).await.unwrap();
    assert_eq!((v.candidats, v.places - v.occupees as i32), (3, 2));
    assert!(b.candidater(1).await.is_err(), "fermée");
    assert!(b.c.ent.voyage_inscription_attribuer(&b.famille(0), b.sortie, AttributionSaisie { mode: "date".into(), tirage_id: None }).await.is_err());
    assert!(b.c.ent.voyage_inscription_attribuer(&b.porteur(), b.sortie, AttributionSaisie { mode: "pedagogique".into(), tirage_id: None }).await.is_err(), "critère date");
    let r = b.c.ent.voyage_inscription_attribuer(&b.porteur(), b.sortie, AttributionSaisie { mode: "date".into(), tirage_id: None }).await.unwrap();
    assert_eq!((r.retenus, r.en_liste_attente), (2, 1));
    // Premiers arrivés : élèves 1 et 2 (l'élève 0 a repris sa candidature en dernier) ; l'élève 0 est en liste d'attente.
    assert_eq!(b.etat(1).await.as_deref(), Some("inscrit"));
    assert_eq!(b.etat(2).await.as_deref(), Some("inscrit"));
    assert_eq!(b.etat(0).await.as_deref(), Some("liste_attente"));
    // Plus de place : pas de promotion ; une place se libère : le suivant est promu.
    assert!(b.c.ent.voyage_inscription_promouvoir(&b.porteur(), b.sortie).await.is_err());
    let pid: Uuid = sqlx::query_scalar("SELECT id FROM ent_sortie_participant WHERE sortie_id = $1 AND eleve_id = $2").bind(b.sortie).bind(b.c.eleves[1]).fetch_one(b.c.ent.pool_verif()).await.unwrap();
    b.c.ent.voyage_participant_desister(&b.porteur(), b.sortie, pid, "famille", None).await.unwrap();
    assert!(b.c.ent.voyage_inscription_promouvoir(&b.famille(0), b.sortie).await.is_err());
    assert!(b.c.ent.voyage_inscription_promouvoir(&b.porteur(), b.sortie).await.unwrap().is_some());
    assert_eq!(b.etat(0).await.as_deref(), Some("inscrit"));
    assert!(b.c.ent.voyage_inscription_promouvoir(&b.porteur(), b.sortie).await.is_err(), "plus de place");
}

/// Tirage au sort : déterministe pour une graine (rejouable), conservé, ajout seul ; il faut la fermeture ; l'attribution le suit.
#[tokio::test]
async fn tirage_au_sort_rejouable() {
    let Some(b) = banc(1).await else { return };
    b.ouvrir("date", None).await.unwrap();
    for i in 0..3 {
        b.candidater(i).await.unwrap();
    }
    assert!(b.c.ent.voyage_inscription_tirer(&b.porteur(), b.sortie, TirageSaisie { graine: Some("graine-fixe-1".into()) }).await.is_err(), "avant la fermeture");
    b.c.ent.voyage_inscription_fermer(&b.porteur(), b.sortie).await.unwrap();
    assert!(b.c.ent.voyage_inscription_tirer(&b.famille(0), b.sortie, TirageSaisie { graine: None }).await.is_err());
    assert!(b.c.ent.voyage_inscription_tirer(&b.porteur(), b.sortie, TirageSaisie { graine: Some("court".into()) }).await.is_err(), "graine trop courte");
    let t1 = b.c.ent.voyage_inscription_tirer(&b.porteur(), b.sortie, TirageSaisie { graine: Some("graine-fixe-1".into()) }).await.unwrap();
    let t2 = b.c.ent.voyage_inscription_tirer(&b.porteur(), b.sortie, TirageSaisie { graine: Some("graine-fixe-1".into()) }).await.unwrap();
    assert_eq!(t1.ordre, t2.ordre, "même graine, même ordre");
    assert_eq!(t1.ordre.len(), 3);
    assert!(b.c.ent.voyage_inscription_tirage_verifier(&b.porteur(), b.sortie, t1.id).await.unwrap(), "rejouable devant la famille");
    let r = sqlx::query("DELETE FROM ent_sortie_tirage WHERE etablissement_id = $1").bind(b.c.etab).execute(b.c.ent.pool_verif()).await;
    assert!(r.is_err(), "ajout seul");
    assert!(b.c.ent.voyage_inscription_attribuer(&b.porteur(), b.sortie, AttributionSaisie { mode: "tirage".into(), tirage_id: None }).await.is_err(), "tirage à désigner");
    assert!(b.c.ent.voyage_inscription_attribuer(&b.porteur(), b.sortie, AttributionSaisie { mode: "tirage".into(), tirage_id: Some(Uuid::new_v4()) }).await.is_err());
    let r = b.c.ent.voyage_inscription_attribuer(&b.porteur(), b.sortie, AttributionSaisie { mode: "tirage".into(), tirage_id: Some(t1.id) }).await.unwrap();
    assert_eq!((r.retenus, r.en_liste_attente), (1, 2));
    // Le premier du tirage est inscrit, les deux autres attendent dans l'ordre du tirage.
    let rang = |e: Uuid| t1.ordre.iter().position(|x| *x == e).unwrap();
    let mut inscrits = 0;
    for i in 0..3 {
        let etat = b.etat(i).await.unwrap();
        assert_eq!(etat == "inscrit", rang(b.c.eleves[i]) == 0);
        inscrits += i32::from(etat == "inscrit");
    }
    assert_eq!(inscrits, 1);
}

/// Critère pédagogique déclaré : classement de l'organisateur, les non classés passent après.
#[tokio::test]
async fn classement_pedagogique() {
    let Some(b) = banc(1).await else { return };
    b.ouvrir("pedagogique", Some("Élèves de l'option latin en priorité")).await.unwrap();
    for i in 0..3 {
        b.candidater(i).await.unwrap();
    }
    b.c.ent.voyage_inscription_fermer(&b.porteur(), b.sortie).await.unwrap();
    assert!(b.c.ent.voyage_inscription_classer(&b.famille(0), b.sortie, ClassementSaisie { ordre: vec![b.c.eleves[2]] }).await.is_err());
    assert!(b.c.ent.voyage_inscription_classer(&b.porteur(), b.sortie, ClassementSaisie { ordre: vec![b.c.eleves[2], b.c.eleves[2]] }).await.is_err(), "doublon");
    assert!(b.c.ent.voyage_inscription_classer(&b.porteur(), b.sortie, ClassementSaisie { ordre: vec![Uuid::new_v4()] }).await.is_err(), "inconnu");
    b.c.ent.voyage_inscription_classer(&b.porteur(), b.sortie, ClassementSaisie { ordre: vec![b.c.eleves[2], b.c.eleves[0]] }).await.unwrap();
    let r = b.c.ent.voyage_inscription_attribuer(&b.porteur(), b.sortie, AttributionSaisie { mode: "pedagogique".into(), tirage_id: None }).await.unwrap();
    assert_eq!((r.retenus, r.en_liste_attente), (1, 2));
    assert_eq!(b.etat(2).await.as_deref(), Some("inscrit"));
    assert_eq!(b.etat(0).await.as_deref(), Some("liste_attente"));
    assert_eq!(b.etat(1).await.as_deref(), Some("liste_attente"));
    let rangs: Vec<i32> = sqlx::query_scalar("SELECT rang_attente FROM ent_sortie_participant WHERE sortie_id = $1 AND etat = 'liste_attente' ORDER BY rang_attente")
        .bind(b.sortie)
        .fetch_all(b.c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(rangs, vec![1, 2]);
}
