//! Socle 46, DEM3 : la vie d'un scrutin au CA après son ouverture : incidents consignés au procès-verbal (IVD-276),
//! report de la date (IVD-162) et rappel aux électeurs qui n'ont pas émargé (IVD-143).

use chrono::NaiveDate;
use ent_auth::Action;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::elections_ca::{exiger, verrouiller};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct EvenementScrutin {
    pub nature: String,
    pub texte: String,
    pub saisi_le: chrono::DateTime<chrono::Utc>,
}

pub(crate) async fn journal_election(
    conn: &mut PgConnection,
    etab: Uuid,
    election: Uuid,
) -> Result<Vec<EvenementScrutin>, EntDbError> {
    let r: Vec<(String, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT nature, texte, saisi_le FROM ent_election_journal WHERE etablissement_id = $1 AND election_id = $2 ORDER BY saisi_le, id",
    )
    .bind(etab)
    .bind(election)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(r.into_iter()
        .map(|(nature, texte, saisi_le)| EvenementScrutin {
            nature,
            texte,
            saisi_le,
        })
        .collect())
}

pub(crate) async fn consigner(
    conn: &mut PgConnection,
    etab: Uuid,
    election: Uuid,
    nature: &str,
    texte: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_election_journal (id, etablissement_id, election_id, nature, texte, saisi_par) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(election)
        .bind(nature)
        .bind(texte)
        .bind(acteur)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// Comptes des électeurs inscrits qui n'ont pas encore émargé (les élèves passent par leur compte d'élève).
pub(crate) async fn comptes_des_electeurs(
    conn: &mut PgConnection,
    etab: Uuid,
    election: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT COALESCE(p.user_id, ec.user_id) FROM ent_election_electeur el
           JOIN ent_personne p ON p.etablissement_id = el.etablissement_id AND p.id = el.personne_id
           LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = p.etablissement_id AND ec.eleve_id = p.eleve_id
          WHERE el.etablissement_id = $1 AND el.election_id = $2 AND el.retire_le IS NULL
            AND NOT EXISTS (SELECT 1 FROM ent_election_emargement m WHERE m.etablissement_id = el.etablissement_id AND m.election_id = el.election_id AND m.electeur_id = el.id)
            AND COALESCE(p.user_id, ec.user_id) IS NOT NULL",
    )
    .bind(etab)
    .bind(election)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn libelle(
    conn: &mut PgConnection,
    etab: Uuid,
    election: Uuid,
) -> Result<String, EntDbError> {
    sqlx::query_scalar("SELECT libelle FROM ent_election WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(election)
        .fetch_one(conn)
        .await
        .map_err(db)
}

impl PgEnt {
    /// Consigne un incident survenu pendant les opérations : il figure au procès-verbal.
    pub async fn election_incident_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsBureau)
            .await?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > 2000 {
            return Err(refus(
                RefusMetier::Invalide,
                "incident : 1 à 2 000 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &[
                "liste_figee",
                "candidatures_arretees",
                "close",
                "saisie",
                "ecart",
                "departage_requis",
                "calculee",
            ],
            "le procès-verbal n'est plus ouvert",
        )?;
        consigner(&mut tx, etab, id, "incident", texte, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Reporte le scrutin : nouvelle date, motif consigné, électeurs prévenus. Rend le nombre de comptes prévenus.
    pub async fn election_reporter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        date: NaiveDate,
        motif: &str,
    ) -> Result<u32, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if !texte_ligne(motif, 1, 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "motif du report : 1 à 300 caractères, sur une ligne",
            ));
        }
        if date <= domain_eleve::horloge::jour_paris() {
            return Err(refus(
                RefusMetier::Invalide,
                "la nouvelle date doit être à venir",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["ouverte", "liste_figee", "candidatures_arretees"],
            "le vote est clos : il ne se reporte plus",
        )?;
        let n = sqlx::query("UPDATE ent_election SET date_scrutin = $3 WHERE etablissement_id = $1 AND id = $2 AND date_scrutin <> $3 AND liste_le <= $3 AND candidatures_le <= $3")
            .bind(etab)
            .bind(id)
            .bind(date)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "la nouvelle date est identique, ou précède la liste ou les candidatures",
            ));
        }
        let texte = format!(
            "Scrutin reporté au {} : {}",
            date.format("%d/%m/%Y"),
            motif.trim()
        );
        consigner(&mut tx, etab, id, "report", &texte, acteur).await?;
        let ids = comptes_des_electeurs(&mut tx, etab, id).await?;
        let titre = libelle(&mut tx, etab, id).await?;
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "instances.scrutin_reporte",
                titre: &titre,
                corps: &texte,
                eleve_id: None,
                objet_id: id,
                cle: format!("instances.scrutin_reporte:{id}:{date}"),
            },
            &ids,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ids.len() as u32)
    }

    /// Rappelle le vote aux électeurs qui n'ont pas émargé ; au plus une fois par jour. Rend le nombre de comptes prévenus.
    pub async fn election_rappeler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<u32, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["candidatures_arretees"],
            "le rappel part pendant le vote",
        )?;
        let jour = domain_eleve::horloge::jour_paris();
        if jour > e.date_scrutin {
            return Err(refus(RefusMetier::Conflit, "le jour du scrutin est passé"));
        }
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_election_journal WHERE etablissement_id = $1 AND election_id = $2 AND nature = 'rappel'
                              AND (saisi_le AT TIME ZONE 'Europe/Paris')::date = $3)",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(refus(
                RefusMetier::Conflit,
                "un rappel est déjà parti aujourd'hui",
            ));
        }
        let ids = comptes_des_electeurs(&mut tx, etab, id).await?;
        let titre = libelle(&mut tx, etab, id).await?;
        let corps = format!(
            "Vous n'avez pas encore voté. Le scrutin a lieu le {}.",
            e.date_scrutin.format("%d/%m/%Y")
        );
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "instances.rappel_vote",
                titre: &titre,
                corps: &corps,
                eleve_id: None,
                objet_id: id,
                cle: format!("instances.rappel_vote:{id}:{jour}"),
            },
            &ids,
        )
        .await?;
        consigner(
            &mut tx,
            etab,
            id,
            "rappel",
            &format!("Rappel envoyé à {} compte(s).", ids.len()),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ids.len() as u32)
    }
}
