//! Socle 42, lot V1 (VOY-272) : répartition des chambres d'un séjour et liste à transmettre à l'hébergeur.
//! Règles : capacité respectée, une personne dans une seule chambre, jamais un adulte avec un élève ; une chambre
//! qui mêle filles et garçons est seulement signalée. Aucun motif ni diagnostic (le seul drapeau est « accessible »).

use std::collections::{HashMap, HashSet};

use ent_auth::Action;
use ent_types::voyages::{ChambreDto, PersonneChambreDto, PlanChambresDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, tx, Fait};

/// (participant, encadrant, nom, prénom, sexe).
type Personne = (Option<Uuid>, Option<Uuid>, String, String, Option<String>);

async fn personnes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<Personne>, EntDbError> {
    sqlx::query_as(
        "SELECT * FROM (
            SELECT p.id AS participant_id, NULL::uuid AS encadrant_id, e.nom, e.prenom, e.sexe
              FROM ent_sortie_participant p
              JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
             WHERE p.etablissement_id = $1 AND p.sortie_id = $2 AND p.etat NOT IN ('desiste','retire','liste_attente')
            UNION ALL
            SELECT NULL, se.id, pe.nom, COALESCE(pe.prenom, ''), NULL
              FROM ent_sortie_encadrant se
              JOIN ent_personne pe ON pe.etablissement_id = se.etablissement_id AND pe.id = se.personne_id
             WHERE se.etablissement_id = $1 AND se.sortie_id = $2) x
          ORDER BY (encadrant_id IS NOT NULL), nom, prenom",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn chambres_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<ChambreDto>, EntDbError> {
    let l: Vec<(Uuid, String, bool, i32)> = sqlx::query_as(
        "SELECT id, libelle, accessible, capacite FROM ent_sortie_chambre
          WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY ordre",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let occupants: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "SELECT o.chambre_id, o.participant_id, o.encadrant_id
           FROM ent_sortie_chambre_occupant o
           JOIN ent_sortie_chambre c ON c.etablissement_id = o.etablissement_id AND c.id = o.chambre_id
          WHERE o.etablissement_id = $1 AND c.sortie_id = $2",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, libelle, accessible, capacite)| ChambreDto {
            libelle,
            accessible,
            capacite,
            participants: occupants
                .iter()
                .filter(|o| o.0 == id)
                .filter_map(|o| o.1)
                .collect(),
            encadrants: occupants
                .iter()
                .filter(|o| o.0 == id)
                .filter_map(|o| o.2)
                .collect(),
        })
        .collect())
}

/// Ne garde que les personnes encore du voyage (un désistement libère sa place) et calcule les signalements.
fn composer(
    mut chambres: Vec<ChambreDto>,
    personnes: Vec<Personne>,
    modifiable: bool,
) -> PlanChambresDto {
    let sexes: HashMap<Uuid, Option<String>> = personnes
        .iter()
        .filter_map(|p| p.0.map(|id| (id, p.4.clone())))
        .collect();
    let adultes: HashSet<Uuid> = personnes.iter().filter_map(|p| p.1).collect();
    let mut avertissements = Vec::new();
    let mut loges = 0usize;
    for c in &mut chambres {
        c.participants.retain(|p| sexes.contains_key(p));
        c.encadrants.retain(|e| adultes.contains(e));
        loges += c.participants.len() + c.encadrants.len();
        let distincts: HashSet<&str> = c
            .participants
            .iter()
            .filter_map(|p| sexes[p].as_deref())
            .collect();
        if distincts.len() > 1 {
            avertissements.push(format!("{} mêle des filles et des garçons.", c.libelle));
        }
    }
    let restants = personnes.len().saturating_sub(loges);
    if !chambres.is_empty() && restants > 0 {
        avertissements.push(format!("{restants} personne(s) sans chambre."));
    }
    PlanChambresDto {
        chambres,
        personnes: personnes
            .into_iter()
            .map(|p| PersonneChambreDto {
                participant_id: p.0,
                encadrant_id: p.1,
                nom: format!("{} {}", p.2, p.3).trim().to_string(),
            })
            .collect(),
        avertissements,
        modifiable,
    }
}

/// Refus : libellé vide ou en double, capacité hors bornes ou dépassée, personne inconnue ou placée deux fois,
/// adulte avec un élève.
fn verifier(chambres: &mut [ChambreDto], personnes: &[Personne]) -> Result<(), EntDbError> {
    let eleves: HashSet<Uuid> = personnes.iter().filter_map(|p| p.0).collect();
    let adultes: HashSet<Uuid> = personnes.iter().filter_map(|p| p.1).collect();
    let mut libelles = HashSet::new();
    let mut vus = HashSet::new();
    if chambres.len() > 200 {
        return Err(invalide());
    }
    for c in chambres {
        c.libelle = c.libelle.trim().to_string();
        let places = c.participants.len() + c.encadrants.len();
        if c.libelle.is_empty()
            || c.libelle.chars().count() > 60
            || !libelles.insert(c.libelle.to_lowercase())
            || !(1..=30).contains(&c.capacite)
            || places > c.capacite as usize
            || (!c.participants.is_empty() && !c.encadrants.is_empty())
            || !c
                .participants
                .iter()
                .all(|p| eleves.contains(p) && vus.insert(*p))
            || !c
                .encadrants
                .iter()
                .all(|e| adultes.contains(e) && vus.insert(*e))
        {
            return Err(invalide());
        }
    }
    Ok(())
}

impl PgEnt {
    pub async fn voyage_chambres(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<PlanChambresDto, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        let modifiable = acces.porteur || acces.a(Action::VoyagesParticipants);
        if !(modifiable || acces.a(Action::VoyagesLire)) {
            return Err(interdit());
        }
        let chambres = chambres_tx(&mut t, a.etablissement_id, id).await?;
        let personnes = personnes_tx(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(composer(chambres, personnes, modifiable))
    }

    /// Remplace toute la répartition.
    pub async fn voyage_chambres_enregistrer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        mut chambres: Vec<ChambreDto>,
    ) -> Result<PlanChambresDto, EntDbError> {
        let mut t = tx(self, a).await?;
        // La sortie est verrouillée : deux enregistrements simultanés ne se mêlent pas.
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(acces.porteur || acces.a(Action::VoyagesParticipants)) {
            return Err(interdit());
        }
        let personnes = personnes_tx(&mut t, a.etablissement_id, id).await?;
        verifier(&mut chambres, &personnes)?;
        sqlx::query(
            "DELETE FROM ent_sortie_chambre WHERE etablissement_id = $1 AND sortie_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        for (ordre, c) in chambres.iter().enumerate() {
            let chambre = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_sortie_chambre (id, etablissement_id, sortie_id, ordre, libelle, accessible, capacite)
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(chambre)
            .bind(a.etablissement_id)
            .bind(id)
            .bind(ordre as i32)
            .bind(&c.libelle)
            .bind(c.accessible)
            .bind(c.capacite)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            let occupants = c
                .participants
                .iter()
                .map(|p| (Some(*p), None))
                .chain(c.encadrants.iter().map(|e| (None, Some(*e))));
            for (participant, encadrant) in occupants {
                sqlx::query(
                    "INSERT INTO ent_sortie_chambre_occupant (id, etablissement_id, chambre_id, participant_id, encadrant_id)
                     VALUES ($1,$2,$3,$4,$5)",
                )
                .bind(Uuid::new_v4())
                .bind(a.etablissement_id)
                .bind(chambre)
                .bind(participant as Option<Uuid>)
                .bind(encadrant as Option<Uuid>)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            }
        }
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                apres: Some(format!("{} chambre(s)", chambres.len())),
                ..Fait::simple("chambres_reparties")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(composer(chambres, personnes, true))
    }

    /// Liste à transmettre à l'hébergeur : chambre, accessibilité, noms. Export journalisé.
    pub async fn voyage_chambres_csv(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        let plan = self.voyage_chambres(a, id).await?;
        let mut out = String::from("\u{feff}Chambre;Accessible;Nom\r\n");
        for c in &plan.chambres {
            for p in &plan.personnes {
                let ici = p
                    .participant_id
                    .is_some_and(|i| c.participants.contains(&i))
                    || p.encadrant_id.is_some_and(|i| c.encadrants.contains(&i));
                if ici {
                    out.push_str(&format!(
                        "{};{};{}\r\n",
                        crate::voyages::champ_csv(&c.libelle),
                        if c.accessible { "oui" } else { "non" },
                        crate::voyages::champ_csv(&p.nom)
                    ));
                }
            }
        }
        let mut t = tx(self, a).await?;
        journaliser(&mut t, a, id, Fait::simple("chambres_exportees")).await?;
        t.commit().await.map_err(db)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regles_de_repartition() {
        let (e1, e2, adulte) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let p: Vec<Personne> = vec![
            (Some(e1), None, "A".into(), "a".into(), Some("F".into())),
            (Some(e2), None, "B".into(), "b".into(), Some("M".into())),
            (None, Some(adulte), "C".into(), "c".into(), None),
        ];
        let chambre = |eleves: Vec<Uuid>, adultes: Vec<Uuid>, capacite| {
            vec![ChambreDto {
                libelle: "101".into(),
                capacite,
                participants: eleves,
                encadrants: adultes,
                ..Default::default()
            }]
        };
        assert!(verifier(&mut chambre(vec![e1, e2], vec![], 2), &p).is_ok());
        assert!(
            verifier(&mut chambre(vec![e1, e2], vec![], 1), &p).is_err(),
            "capacité"
        );
        assert!(
            verifier(&mut chambre(vec![e1], vec![adulte], 4), &p).is_err(),
            "adulte et élève"
        );
        assert!(
            verifier(&mut chambre(vec![e1, e1], vec![], 4), &p).is_err(),
            "deux fois"
        );
        let plan = composer(chambre(vec![e1, e2], vec![], 2), p, true);
        assert_eq!(
            plan.avertissements.len(),
            2,
            "mixité et adulte sans chambre"
        );
    }
}
