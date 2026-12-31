//! Annonces de la famille sur une séance (fiche 43, R-PS36) : absence ou départ anticipé. Elles informent les
//! encadrants et tous les titulaires, et ne retirent jamais l'élève des attendus.

use std::collections::HashMap;

use chrono::{NaiveDate, NaiveTime};
use ent_types::periscolaire::{AbsenceFamilleBody, DepartAnnonceBody};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::periscolaire::{journal_tx, libelles_eleves_tx};
use crate::periscolaire_suites::{exiger_enfant_tx, prevenir_familles_tx};
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Texte affiché aux encadrants, par élève.
pub(crate) async fn annonces_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    seances: &[Uuid],
) -> Result<HashMap<(Uuid, Uuid), String>, EntDbError> {
    let l: Vec<(
        Uuid,
        Uuid,
        String,
        Option<NaiveTime>,
        Option<String>,
        Option<String>,
    )> = sqlx::query_as(
        "SELECT a.seance_id, a.eleve_id, a.nature, a.heure, a.avec, u.display_name
           FROM ent_per_annonce a LEFT JOIN ent_user u ON u.id = a.annonce_par_user_id
          WHERE a.etablissement_id = $1 AND a.seance_id = ANY($2) AND a.annulee_le IS NULL
          ORDER BY a.nature, a.annonce_le",
    )
    .bind(etab)
    .bind(seances)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut out: HashMap<(Uuid, Uuid), String> = HashMap::new();
    for (seance, eleve, nature, heure, avec, auteur) in l {
        let par = auteur.unwrap_or_else(|| "un responsable".to_string());
        let texte = texte(&nature, heure, avec.as_deref(), &par);
        out.entry((seance, eleve))
            .and_modify(|t| {
                t.push_str(" ; ");
                t.push_str(&texte);
            })
            .or_insert(texte);
    }
    Ok(out)
}

fn texte(nature: &str, heure: Option<NaiveTime>, avec: Option<&str>, par: &str) -> String {
    if nature == "absence" {
        return format!("Absence annoncée par {par}");
    }
    let mut t = "Départ annoncé".to_string();
    if let Some(h) = heure {
        t.push_str(&format!(" à {}", h.format("%H:%M")));
    }
    if let Some(a) = avec {
        t.push_str(&format!(" avec {a}"));
    }
    format!("{t} par {par}")
}

/// Séance d'une activité où l'enfant est inscrit : libellé, jour, heures.
async fn seance_enfant_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    eleve: Uuid,
) -> Result<(String, String, NaiveDate, bool, bool), EntDbError> {
    sqlx::query_as(
        "SELECT s.etat, a.libelle, s.jour,
                (s.jour + a.heure_debut) > (now() AT TIME ZONE ent_internat_fuseau($1)),
                (s.jour + a.heure_fin) > (now() AT TIME ZONE ent_internat_fuseau($1))
           FROM ent_per_seance s
           JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id
           JOIN ent_per_inscription i ON i.etablissement_id = a.etablissement_id AND i.activite_id = a.id
                AND i.eleve_id = $3 AND i.etat = 'inscrit'
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab).bind(seance).bind(eleve).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

/// Remplace l'annonce active de cette nature (ou la retire), la journalise et avise tous les titulaires.
#[allow(clippy::too_many_arguments)]
async fn ecrire_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    seance: Uuid,
    eleve: Uuid,
    nature: &str,
    poser: bool,
    heure: Option<NaiveTime>,
    avec: Option<&str>,
    libelle: &str,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    let retirees = sqlx::query("UPDATE ent_per_annonce SET annulee_le = now() WHERE etablissement_id = $1 AND seance_id = $2 AND eleve_id = $3 AND nature = $4 AND annulee_le IS NULL")
        .bind(etab).bind(seance).bind(eleve).bind(nature).execute(&mut *conn).await.map_err(ecriture)?.rows_affected();
    if !poser && retirees == 0 {
        return Ok(());
    }
    let id = Uuid::new_v4();
    if poser {
        sqlx::query("INSERT INTO ent_per_annonce (id, etablissement_id, seance_id, eleve_id, nature, heure, avec, annonce_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(id).bind(etab).bind(seance).bind(eleve).bind(nature).bind(heure).bind(avec).bind(actor)
            .execute(&mut *conn).await.map_err(ecriture)?;
    }
    journal_tx(
        &mut *conn,
        etab,
        Some(eleve),
        "activite_annonce",
        "Annonce de la famille",
        serde_json::json!({ "seance_id": seance, "nature": nature, "posee": poser }),
        actor,
    )
    .await?;
    let auteur: Option<String> =
        sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(actor)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .flatten();
    let par = auteur.unwrap_or_else(|| "un responsable".to_string());
    let prenom_nom = libelles_eleves_tx(&mut *conn, etab, &[eleve])
        .await?
        .remove(&eleve)
        .unwrap_or_default();
    let quoi = if poser {
        texte(nature, heure, avec, &par)
    } else {
        format!("Annonce retirée par {par}")
    };
    prevenir_familles_tx(
        conn,
        etab,
        &[eleve],
        id,
        "periscolaire.annonce",
        "Annonce sur une séance",
        &format!("{quoi} : {prenom_nom}, « {libelle} » du {}. Si ce n'est pas vous, prévenez l'établissement.", jour.format("%d/%m/%Y")),
    )
    .await?;
    Ok(())
}

impl PgEnt {
    pub async fn absence_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        seance_id: Uuid,
        b: &AbsenceFamilleBody,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_enfant_tx(&mut tx, etab, actor, b.eleve_id).await?;
        let (etat, libelle, jour, pas_commencee, _) =
            seance_enfant_tx(&mut tx, etab, seance_id, b.eleve_id).await?;
        if etat == "annulee" || !pas_commencee {
            return Err(conflit(
                "La séance a commencé ou est annulée : prévenez l'établissement directement.",
            ));
        }
        ecrire_tx(
            &mut tx, etab, actor, seance_id, b.eleve_id, "absence", b.absent, None, None, &libelle,
            jour,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Départ anticipé annoncé : possible jusqu'à la fin de la séance, l'élève reste attendu jusqu'au départ marqué.
    pub async fn depart_annonce_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        seance_id: Uuid,
        b: &DepartAnnonceBody,
    ) -> Result<(), EntDbError> {
        let avec = b.avec.as_deref().map(str::trim).filter(|s| !s.is_empty());
        if avec.is_some_and(|a| a.chars().count() > 120) {
            return Err(invalide(
                "120 caractères au plus pour la personne qui vient.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_enfant_tx(&mut tx, etab, actor, b.eleve_id).await?;
        let (etat, libelle, jour, _, pas_finie) =
            seance_enfant_tx(&mut tx, etab, seance_id, b.eleve_id).await?;
        if etat == "annulee" || !pas_finie {
            return Err(conflit(
                "La séance est finie ou annulée : prévenez l'établissement directement.",
            ));
        }
        if !b.retirer && b.heure.is_none() {
            return Err(invalide("Indiquez l'heure du départ."));
        }
        ecrire_tx(
            &mut tx, etab, actor, seance_id, b.eleve_id, "depart", !b.retirer, b.heure, avec,
            &libelle, jour,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
