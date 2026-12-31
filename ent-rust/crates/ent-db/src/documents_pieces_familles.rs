//! Socle 7, D5 : ce que la **famille** (ou l'agent) voit et reçoit des pièces qu'on lui demande.
//!
//! * « mes pièces » : les demandes de mes enfants et les miennes, avec l'état de chacune ;
//! * un **avis** à la demande et au refus d'une pièce (texte neutre : ni type, ni motif, ni nom hors de l'ENT), selon les
//!   réglages de la personne ; jamais à une personne « ne pas solliciter » ni à un lien non autorisé ;
//! * une **relance** à la main, une fois par jour et par demande au plus.

use chrono::Utc;
use ent_auth::Action;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents_coffre::{jour_etab, liens_autorite, majeurs_parmi, resoudre_titulaires};
use crate::documents_pieces::{LigneManque, SujetPiece, EVT_PIECE_DECIDEE, EVT_PIECE_DEMANDEE};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub const CONSOMMATEUR_PIECES: &str = "documents.pieces_familles";
const KIND: &str = "documents.piece";

/// Les pièces d'un sujet de la personne connectée.
#[derive(Debug, Clone)]
pub struct PiecesDUnSujet {
    pub sujet: SujetPiece,
    /// Prénom de l'enfant ; vide pour ses propres pièces.
    pub prenom: String,
    pub lignes: Vec<LigneManque>,
}

impl PgEnt {
    /// Les pièces demandées à la personne connectée : pour elle, ses dossiers d'agent et les élèves dont elle a la main.
    pub async fn mes_pieces_demandees_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<PiecesDUnSujet>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        let t = resoudre_titulaires(&mut tx, a.etablissement_id, a.user_id).await?;
        let majeurs = majeurs_parmi(&mut tx, a.etablissement_id, &t.eleves, jour).await?;
        let mut eleves: Vec<Uuid> = majeurs.into_iter().collect();
        for (_, e) in liens_autorite(&mut tx, a.etablissement_id, &t.personnes, jour).await? {
            eleves.push(e);
        }
        eleves.sort_unstable();
        eleves.dedup();
        let mut sujets: Vec<(SujetPiece, String)> = Vec::new();
        for e in eleves {
            let prenom: Option<String> = sqlx::query_scalar(
                "SELECT prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(e)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(prenom) = prenom {
                sujets.push((SujetPiece::Eleve(e), prenom));
            }
        }
        sujets.extend(
            t.personnes
                .iter()
                .map(|p| (SujetPiece::Personne(*p), String::new())),
        );
        sujets.extend(
            t.agents
                .iter()
                .map(|g| (SujetPiece::Agent(*g), String::new())),
        );
        tx.commit().await.map_err(db)?;
        let mut sortie = Vec::new();
        for (sujet, prenom) in sujets {
            // Seuls les liens ci-dessus : un refus ici (droits changés entre-temps) retire le sujet, sans erreur.
            match self.ce_qui_manque_for_actor(a, sujet).await {
                Ok(lignes) if !lignes.is_empty() => sortie.push(PiecesDUnSujet {
                    sujet,
                    prenom,
                    lignes,
                }),
                Ok(_) | Err(EntDbError::Forbidden) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(sortie)
    }

    /// Ce qu'un dépôt doit reprendre d'une demande ouverte : type, sujet, motif. Le droit de déposer est vérifié ensuite
    /// par `deposer_piece_for_actor` ; une demande d'un autre établissement est introuvable.
    pub async fn demande_piece_a_deposer(
        &self,
        etab: Uuid,
        demande_id: Uuid,
    ) -> Result<(String, SujetPiece, String), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = sqlx::query(
            "SELECT type_code, eleve_id, personne_id, agent_id, motif_affiche FROM ent_doc_piece_demande
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouverte'",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        let sujet = match (
            d.get::<Option<Uuid>, _>("eleve_id"),
            d.get::<Option<Uuid>, _>("personne_id"),
            d.get::<Option<Uuid>, _>("agent_id"),
        ) {
            (Some(e), _, _) => SujetPiece::Eleve(e),
            (_, Some(p), _) => SujetPiece::Personne(p),
            (_, _, Some(g)) => SujetPiece::Agent(g),
            _ => return Err(introuvable()),
        };
        Ok((d.get("type_code"), sujet, d.get("motif_affiche")))
    }

    /// Relance d'une demande ouverte. `0` : personne à prévenir, ou déjà relancée aujourd'hui.
    pub async fn relancer_demande_piece_for_actor(
        &self,
        a: &Acteur<'_>,
        demande_id: Uuid,
    ) -> Result<usize, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsPiecesDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let d = sqlx::query(
            "SELECT eleve_id, personne_id, agent_id, etat FROM ent_doc_piece_demande WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let eleve: Option<Uuid> = d.get("eleve_id");
        if !self
            .doc_peut_sur_sujet(a, Action::DocumentsPiecesDemander, eleve)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if d.get::<String, _>("etat") != "ouverte" {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "cette demande n'est plus ouverte",
            ));
        }
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        use chrono::Datelike;
        let source = Uuid::from_u128(
            demande_id.as_u128() ^ u128::from(jour.num_days_from_ce().unsigned_abs()),
        );
        let n = prevenir_piece_tx(
            &mut tx,
            a.etablissement_id,
            source,
            (eleve, d.get("personne_id"), d.get("agent_id")),
            "Rappel : une pièce est attendue",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

/// Avertit les personnes qui ont la main sur le sujet. Idempotent sur `source`.
async fn prevenir_piece_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    source: Uuid,
    (eleve, personne, agent): (Option<Uuid>, Option<Uuid>, Option<Uuid>),
    titre: &str,
) -> Result<usize, EntDbError> {
    let jour = jour_etab(conn, etab).await?;
    let comptes: Vec<Uuid> = if let Some(e) = eleve {
        if majeurs_parmi(conn, etab, &[e], jour).await?.contains(&e) {
            sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
                .bind(etab)
                .bind(e)
                .fetch_all(&mut *conn)
                .await
                .map_err(db)?
        } else {
            sqlx::query_scalar(
                "SELECT DISTINCT l.user_id FROM ent_eleve_lien_famille_sollicitable l
                  WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale AND l.user_id IS NOT NULL",
            )
            .bind(etab)
            .bind(e)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?
        }
    } else {
        sqlx::query_scalar(
            "SELECT p.user_id FROM ent_personne p
              WHERE p.etablissement_id = $1 AND p.user_id IS NOT NULL
                AND (p.id = $2 OR p.id = (SELECT g.personne_id FROM ent_agent g WHERE g.etablissement_id = $1 AND g.id = $3))",
        )
        .bind(etab)
        .bind(personne)
        .bind(agent)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
    };
    let mut n = 0usize;
    for user_id in comptes {
        n += notifier_personne(
            conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id,
                kind: KIND,
                titre,
                corps: "Ouvrez « Mes documents » pour voir ce qui est attendu et déposer la pièce.",
                eleve_id: eleve,
                notification_id: None,
                source_type: "systeme",
                source_id: source,
                cle_dedup: format!("piece:{source}"),
                droit_requis: None,
                regroupable: true,
                canaux_voulus: &["email", "push"],
            },
            source,
            Utc::now(),
        )
        .await?;
    }
    Ok(n)
}

pub struct ConsommateurPieces;

async fn traiter(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), EntDbError> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    let (table_sql, titre) = if e.type_name == EVT_PIECE_DEMANDEE {
        (
            "SELECT eleve_id, personne_id, agent_id FROM ent_doc_piece_demande WHERE etablissement_id = $1 AND id = $2",
            "Une pièce vous est demandée",
        )
    } else if e.payload.get("decision").and_then(|v| v.as_str()) == Some("refusee") {
        (
            "SELECT eleve_id, personne_id, agent_id FROM ent_doc_piece WHERE etablissement_id = $1 AND id = $2",
            "Une pièce est à déposer de nouveau",
        )
    } else {
        return Ok(());
    };
    // Les demandes des inscriptions ont leurs propres messages (le déposant n'a pas toujours de compte).
    if e.payload.get("brique").and_then(|v| v.as_str()) == Some("inscriptions") {
        return Ok(());
    }
    let Some(sujet) = sqlx::query(table_sql)
        .bind(etab)
        .bind(e.aggregate_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
    else {
        return Ok(());
    };
    prevenir_piece_tx(
        tx,
        etab,
        e.id,
        (
            sujet.get("eleve_id"),
            sujet.get("personne_id"),
            sujet.get("agent_id"),
        ),
        titre,
    )
    .await?;
    Ok(())
}

impl Consommateur for ConsommateurPieces {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_PIECES
    }

    fn types(&self) -> &'static [&'static str] {
        &[EVT_PIECE_DEMANDEE, EVT_PIECE_DECIDEE]
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move { traiter(tx, evt).await.map_err(|e| e.to_string()) })
    }
}
