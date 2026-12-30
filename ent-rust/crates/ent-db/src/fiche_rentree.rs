//! Socle 4 (dossier administratif), lot A8 « fiche de rentrée » (ADM-63 à ADM-65) et INS-38 (socle 3).
//!
//! * **ADM-63** `fiche_rentree.gerer` ouvre une campagne pour une année scolaire (sections demandées, message, date
//!   prévue de clôture) : une fiche est créée **par titulaire** de l'autorité parentale, couvrant **tous ses enfants**
//!   de l'établissement. Une seule campagne ouverte par année (409 sinon). La clôture ne supprime rien.
//! * **ADM-64** le titulaire connecté (rôle parent) voit ses fiches, répond à chaque section « rien n'a changé »
//!   (`inchange`) ou par une correction (`modifie`, avec un texte court), puis envoie la fiche (toutes les sections
//!   répondues). La fiche **ne redemande rien** et **n'écrit aucune table de personnes** : une correction est lue et
//!   saisie par le secrétariat par la voie normale du dossier.
//! * **ADM-65** `dossier_admin.propositions.traiter` traite les fiches envoyées (file, détail avec les remarques).
//! * **INS-38** à la validation d'une inscription, l'élève rejoint la campagne ouverte de l'année cible : ses
//!   titulaires reçoivent une fiche (ou voient l'enfant ajouté à la leur, sections à reconfirmer).
//!
//! Une personne « ne pas solliciter » (A0-c) ou visée par une interdiction en cours (D-342) n'a jamais de fiche (vue
//! `ent_eleve_lien_famille`) ; le lien est relu à chaque accès du titulaire : interdite ensuite, elle ne voit plus l'enfant. Chaque fiche ouverte est une tâche de l'à-faire de la famille (`dos.fiche_rentree`,
//! socle 29), refermée à l'envoi, à la dispense et à la clôture. Événements : identifiants et compteurs seulement.

use crate::afaire::MotifClotureAfaire;
use crate::afaire_service::resynchroniser_objet;
use crate::finances::publier;
use crate::inscriptions::annee_cible_valide;
use crate::internat_cas::chaine_fusion_sql;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use ent_auth::{Action, Role};
use ent_events::{types, AggregateKind};
use ent_types::fiche_rentree::*;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

/// Nature de tâche de l'à-faire pour une fiche (déclarée dans `afaire.rs`).
pub const NATURE_FICHE_RENTREE: &str = "dos.fiche_rentree";

fn introuvable() -> EntDbError {
    DomainError::NotFound.into()
}

fn est_unique(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

/// Titulaire actuel (`p.id`, `p.nom`, `p.prenom`) de la fiche `f` : `f.personne_id` ne change jamais, mais la personne a
/// pu être fusionnée dans une autre depuis (`fusionnee_dans`, suivie jusqu'au bout ; `UNION` : un cycle ne boucle pas).
/// À la lecture seulement : une défusion rend la fiche à la personne d'origine sans rien réécrire.
pub(crate) const TITULAIRE_ACTUEL: &str = "JOIN LATERAL (
    WITH RECURSIVE suite AS (
        SELECT q.id, q.nom, q.prenom, q.fusionnee_dans FROM ent_personne q
         WHERE q.etablissement_id = f.etablissement_id AND q.id = f.personne_id
        UNION
        SELECT q.id, q.nom, q.prenom, q.fusionnee_dans FROM ent_personne q
          JOIN suite s ON q.id = s.fusionnee_dans
         WHERE q.etablissement_id = f.etablissement_id)
    SELECT id, nom, prenom FROM suite WHERE fusionnee_dans IS NULL) p ON true";

/// Fiche (et son état) de cette personne dans la campagne, fusions comprises, verrouillée. Si une fusion lui en a donné
/// plusieurs : celle qui couvre déjà l'élève, sinon la sienne.
async fn fiche_du_titulaire_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
    personne: Uuid,
    eleve: Uuid,
) -> Result<Option<(Uuid, String)>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT f.id, f.etat FROM ent_fiche_rentree f
          WHERE f.etablissement_id = $1 AND f.campagne_id = $2 AND f.personne_id IN {}
          ORDER BY EXISTS (SELECT 1 FROM ent_fiche_rentree_enfant x
                            WHERE x.etablissement_id = f.etablissement_id AND x.fiche_id = f.id AND x.eleve_id = $4) DESC,
                   (f.personne_id = $3) DESC, f.id
          LIMIT 1 FOR UPDATE OF f",
        chaine_fusion_sql("$3")
    ))
    .bind(etab)
    .bind(campagne)
    .bind(personne)
    .bind(eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

/// Après une fusion ou une défusion de `personne` : les tâches de ses fiches ouvertes suivent le titulaire actuel.
pub(crate) async fn realigner_apres_fusion_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    personne: Uuid,
    par: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let fiches: Vec<Uuid> = sqlx::query_scalar(&format!(
        "SELECT f.id FROM ent_fiche_rentree f
           JOIN ent_fiche_rentree_campagne c ON c.etablissement_id = f.etablissement_id AND c.id = f.campagne_id
          WHERE f.etablissement_id = $1 AND f.personne_id IN {}
            AND c.statut = 'ouverte' AND f.etat IN ('a_faire', 'en_cours')
          ORDER BY f.id",
        chaine_fusion_sql("$2")
    ))
    .bind(etab)
    .bind(personne)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    synchroniser_taches_tx(
        conn,
        etab,
        &fiches,
        Some(par),
        MotifClotureAfaire::SansObjet,
        maintenant,
    )
    .await
}

/// Ajoute l'élève à la campagne : une fiche par titulaire joignable, l'enfant ajouté, les sections créées.
/// Retourne les fiches touchées (créées, ou rouvertes parce qu'un enfant s'y ajoute).
pub(crate) async fn inscrire_eleve_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
    eleve: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    let titulaires = crate::dossier_destinataires::titulaires_a_solliciter(&mut *conn, etab, eleve)
        .await
        .map_err(db)?;
    let mut touchees = Vec::new();
    for personne in titulaires {
        // La fiche déjà ouverte de cette personne, ou d'une fiche personne fusionnée en elle (jamais une seconde).
        let mut existante = fiche_du_titulaire_tx(conn, etab, campagne, personne, eleve).await?;
        let mut neuve = false;
        if existante.is_none() {
            let creee: Option<Uuid> = sqlx::query_scalar(
                "INSERT INTO ent_fiche_rentree (id, etablissement_id, campagne_id, personne_id)
                 VALUES ($1, $2, $3, $4) ON CONFLICT (campagne_id, personne_id) DO NOTHING RETURNING id",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(campagne)
            .bind(personne)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            existante = match creee {
                Some(id) => {
                    neuve = true;
                    Some((id, "a_faire".to_string()))
                }
                // Créée entre-temps par une autre transaction.
                None => fiche_du_titulaire_tx(conn, etab, campagne, personne, eleve).await?,
            };
        }
        let (fiche, etat) = existante.ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_fiche_rentree_section (etablissement_id, fiche_id, section)
             SELECT $1, $2, s.section FROM ent_fiche_rentree_campagne_section s
              WHERE s.etablissement_id = $1 AND s.campagne_id = $3
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(fiche)
        .bind(campagne)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        let ajoute = sqlx::query(
            "INSERT INTO ent_fiche_rentree_enfant (etablissement_id, fiche_id, eleve_id)
             VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(fiche)
        .bind(eleve)
        .execute(&mut *conn)
        .await
        .map_err(db)?
        .rows_affected()
            > 0;
        if !neuve && ajoute {
            // Un enfant de plus : la famille reconfirme ce qu'elle avait dit inchangé. Une correction que le secrétariat
            // n'a pas encore prise en compte est gardée ; sur une fiche traitée, elle est déjà saisie : tout repart.
            sqlx::query(
                "UPDATE ent_fiche_rentree_section SET etat = 'a_faire', remarque = NULL, repondue_le = NULL
                  WHERE etablissement_id = $1 AND fiche_id = $2 AND (etat = 'inchange' OR $3)",
            )
            .bind(etab)
            .bind(fiche)
            .bind(etat == "traitee")
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            // Une dispense valait pour les enfants d'avant : la fiche redevient à faire pour le nouveau.
            sqlx::query(
                "UPDATE ent_fiche_rentree SET etat = 'a_faire', envoyee_le = NULL, traitee_le = NULL, traitee_par = NULL
                  WHERE etablissement_id = $1 AND id = $2 AND etat IN ('envoyee', 'traitee', 'dispensee')",
            )
            .bind(etab)
            .bind(fiche)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        if neuve || ajoute {
            touchees.push(fiche);
        }
    }
    Ok(touchees)
}

/// Aligne la tâche de l'à-faire sur l'état de chaque fiche (ouvre ou ferme).
pub(crate) async fn synchroniser_taches_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    fiches: &[Uuid],
    par: Option<Uuid>,
    motif: MotifClotureAfaire,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    for f in fiches {
        resynchroniser_objet(conn, etab, NATURE_FICHE_RENTREE, *f, motif, par, maintenant).await?;
    }
    Ok(())
}

/// INS-38 : l'élève validé rejoint la campagne ouverte de l'année cible de son dossier, s'il y en a une.
pub(crate) async fn rejoindre_campagne_ouverte_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee_scolaire: &str,
    maintenant: DateTime<Utc>,
) -> Result<usize, EntDbError> {
    let campagne: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_fiche_rentree_campagne
          WHERE etablissement_id = $1 AND annee_scolaire = $2 AND statut = 'ouverte'",
    )
    .bind(etab)
    .bind(annee_scolaire)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(campagne) = campagne else {
        return Ok(0);
    };
    let fiches = inscrire_eleve_tx(conn, etab, campagne, eleve).await?;
    synchroniser_taches_tx(
        conn,
        etab,
        &fiches,
        None,
        MotifClotureAfaire::SansObjet,
        maintenant,
    )
    .await?;
    Ok(fiches.len())
}

async fn campagne_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CampagneFicheDto, EntDbError> {
    let r = sqlx::query(
        "SELECT c.annee_scolaire, c.statut, c.message, c.cloture_prevue_le, c.ouverte_le, c.close_le,
                (SELECT count(*) FROM ent_fiche_rentree f WHERE f.etablissement_id = c.etablissement_id
                    AND f.campagne_id = c.id AND f.etat = 'a_faire'),
                (SELECT count(*) FROM ent_fiche_rentree f WHERE f.etablissement_id = c.etablissement_id
                    AND f.campagne_id = c.id AND f.etat = 'en_cours'),
                (SELECT count(*) FROM ent_fiche_rentree f WHERE f.etablissement_id = c.etablissement_id
                    AND f.campagne_id = c.id AND f.etat = 'envoyee'),
                (SELECT count(*) FROM ent_fiche_rentree f WHERE f.etablissement_id = c.etablissement_id
                    AND f.campagne_id = c.id AND f.etat = 'traitee'),
                (SELECT count(*) FROM ent_fiche_rentree f WHERE f.etablissement_id = c.etablissement_id
                    AND f.campagne_id = c.id AND f.etat = 'dispensee')
           FROM ent_fiche_rentree_campagne c
          WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let sections: Vec<String> = sqlx::query_scalar(
        "SELECT section FROM ent_fiche_rentree_campagne_section
          WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY section",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(CampagneFicheDto {
        id,
        annee_scolaire: r.get(0),
        statut: r.get(1),
        sections,
        message: r.get(2),
        cloture_prevue_le: r.get(3),
        ouverte_le: r.get(4),
        close_le: r.get(5),
        nb_a_faire: r.get(6),
        nb_en_cours: r.get(7),
        nb_envoyees: r.get(8),
        nb_traitees: r.get(9),
        nb_dispensees: r.get(10),
    })
}

/// Lien du titulaire `$n` avec l'enfant `x.eleve_id`, relu à l'instant : ni suspendu, ni visé par une interdiction (D-342).
pub(crate) fn lien_ouvert_sql(personne: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM ent_eleve_lien_famille l
                  WHERE l.etablissement_id = x.etablissement_id AND l.eleve_id = x.eleve_id AND l.autorite_parentale
                    AND l.personne_id IN {})",
        chaine_fusion_sql(personne)
    )
}

/// `titulaire` : la personne qui lit sa propre fiche, réduite aux enfants dont le lien lui reste ouvert ; `None` : le secrétariat.
async fn fiche_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    fiche: Uuid,
    titulaire: Option<Uuid>,
) -> Result<FicheRentreeDto, EntDbError> {
    let r = sqlx::query(
        "SELECT c.annee_scolaire, c.message, c.cloture_prevue_le, f.etat, f.envoyee_le
           FROM ent_fiche_rentree f
           JOIN ent_fiche_rentree_campagne c ON c.etablissement_id = f.etablissement_id AND c.id = f.campagne_id
          WHERE f.etablissement_id = $1 AND f.id = $2",
    )
    .bind(etab)
    .bind(fiche)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let enfants = sqlx::query(&format!(
        "SELECT e.id, e.prenom FROM ent_fiche_rentree_enfant x
           JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
          WHERE x.etablissement_id = $1 AND x.fiche_id = $2 AND ($3::uuid IS NULL OR {})
          ORDER BY e.prenom, e.id",
        lien_ouvert_sql("$3")
    ))
    .bind(etab)
    .bind(fiche)
    .bind(titulaire)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|r| EnfantFicheDto {
        eleve_id: r.get(0),
        prenom: r.get(1),
    })
    .collect();
    let sections = sqlx::query(
        "SELECT section, etat, remarque, repondue_le FROM ent_fiche_rentree_section
          WHERE etablissement_id = $1 AND fiche_id = $2 ORDER BY section",
    )
    .bind(etab)
    .bind(fiche)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|r| SectionFicheDto {
        section: r.get(0),
        etat: r.get(1),
        remarque: r.get(2),
        repondue_le: r.get(3),
    })
    .collect();
    Ok(FicheRentreeDto {
        id: fiche,
        annee_scolaire: r.get(0),
        message: r.get(1),
        cloture_prevue_le: r.get(2),
        etat: r.get(3),
        enfants,
        sections,
        envoyee_le: r.get(4),
    })
}

/// La personne titulaire du compte parent connecté.
async fn personne_parent(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    role: &str,
) -> Result<Uuid, EntDbError> {
    if Role::parse(role) != Some(Role::Parent) {
        return Err(EntDbError::Forbidden);
    }
    sqlx::query_scalar(
        "SELECT p.id FROM ent_personne p
          WHERE p.etablissement_id = $1 AND p.user_id = $2 AND p.fusionnee_dans IS NULL",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Forbidden)
}

/// Fiche d'une campagne ouverte appartenant à cette personne, verrouillée ; sinon 404 (jamais celle d'un autre).
async fn fiche_ouverte_de(
    conn: &mut PgConnection,
    etab: Uuid,
    personne: Uuid,
    fiche: Uuid,
) -> Result<String, EntDbError> {
    let r: Option<(String, String)> = sqlx::query_as(&format!(
        "SELECT f.etat, c.statut FROM ent_fiche_rentree f
           JOIN ent_fiche_rentree_campagne c ON c.etablissement_id = f.etablissement_id AND c.id = f.campagne_id
          WHERE f.etablissement_id = $1 AND f.id = $2 AND f.personne_id IN {}
            AND EXISTS (SELECT 1 FROM ent_fiche_rentree_enfant x
                         WHERE x.etablissement_id = f.etablissement_id AND x.fiche_id = f.id AND {})
            FOR UPDATE OF f",
        chaine_fusion_sql("$3"),
        lien_ouvert_sql("$3")
    ))
    .bind(etab)
    .bind(fiche)
    .bind(personne)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (etat, statut) = r.ok_or_else(introuvable)?;
    if statut != "ouverte" {
        return Err(conflit("la campagne de fiche de rentrée est close"));
    }
    Ok(etat)
}

impl PgEnt {
    /// ADM-63 : ouvre une campagne et crée les fiches des titulaires de tous les élèves de l'établissement.
    pub async fn ouvrir_campagne_fiche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CampagneFicheSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneFicheDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FicheRentreeGerer)
            .await?;
        let annee = b.annee_scolaire.trim();
        // Même forme que l'année cible des inscriptions (INS-38 les compare) ; 9 caractères : ni signe ni zéro en tête.
        if annee.len() != 9 || !annee_cible_valide(annee) {
            return Err(refus(
                "année scolaire invalide (attendu : AAAA-AAAA, par exemple 2026-2027)",
            ));
        }
        if b.sections.is_empty() {
            return Err(refus("au moins une section est demandée aux familles"));
        }
        for (i, s) in b.sections.iter().enumerate() {
            if !SECTIONS_FICHE_RENTREE.contains(&s.as_str()) {
                return Err(refus("section de fiche de rentrée inconnue"));
            }
            if b.sections[..i].contains(s) {
                return Err(refus("section en double"));
            }
        }
        let message = b
            .message
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if message.is_some_and(|m| m.chars().count() > 1000) {
            return Err(refus("message trop long (1 000 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let ins = sqlx::query(
            "INSERT INTO ent_fiche_rentree_campagne
                 (id, etablissement_id, annee_scolaire, message, cloture_prevue_le, ouverte_par, ouverte_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(annee)
        .bind(message)
        .bind(b.cloture_prevue_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await;
        if let Err(e) = ins {
            return Err(if est_unique(&e) {
                conflit("une campagne de fiche de rentrée est déjà ouverte pour cette année")
            } else {
                db(e)
            });
        }
        for s in &b.sections {
            sqlx::query(
                "INSERT INTO ent_fiche_rentree_campagne_section (etablissement_id, campagne_id, section)
                 VALUES ($1, $2, $3)",
            )
            .bind(etab)
            .bind(id)
            .bind(s)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e.id FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.status IN ('preinscrit', 'actif') AND e.date_sortie IS NULL
              ORDER BY e.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut fiches: Vec<Uuid> = Vec::new();
        for e in eleves {
            for f in inscrire_eleve_tx(&mut tx, etab, id, e).await? {
                if !fiches.contains(&f) {
                    fiches.push(f);
                }
            }
        }
        synchroniser_taches_tx(
            &mut tx,
            etab,
            &fiches,
            Some(actor),
            MotifClotureAfaire::SansObjet,
            maintenant,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            types::FICHE_RENTREE_OUVERTE,
            AggregateKind::Foyer,
            id,
            None,
            json!({ "campagne_id": id, "annee_scolaire": annee, "nb_fiches": fiches.len(), "nb_sections": b.sections.len() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let dto = campagne_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Campagnes de l'établissement, les plus récentes d'abord, avec le décompte des fiches par état.
    pub async fn campagnes_fiche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CampagneFicheDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FicheRentreeGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_fiche_rentree_campagne WHERE etablissement_id = $1
              ORDER BY ouverte_le DESC, id LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(campagne_dto(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Clôt la campagne : plus aucune réponse n'est acceptée, les tâches de la famille se ferment ; rien n'est supprimé.
    pub async fn clore_campagne_fiche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CampagneFicheDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FicheRentreeGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let statut: Option<String> = sqlx::query_scalar(
            "SELECT statut FROM ent_fiche_rentree_campagne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match statut.as_deref() {
            None => return Err(introuvable()),
            Some("close") => return Err(conflit("campagne déjà close")),
            _ => {}
        }
        sqlx::query(
            "UPDATE ent_fiche_rentree_campagne SET statut = 'close', close_par = $3, close_le = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(campagne)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let a_fermer: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_fiche_rentree
              WHERE etablissement_id = $1 AND campagne_id = $2 AND etat IN ('a_faire', 'en_cours')",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        synchroniser_taches_tx(
            &mut tx,
            etab,
            &a_fermer,
            Some(actor),
            MotifClotureAfaire::Expiree,
            maintenant,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            types::FICHE_RENTREE_CLOSE,
            AggregateKind::Foyer,
            campagne,
            None,
            json!({ "campagne_id": campagne, "nb_fiches_sans_envoi": a_fermer.len() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let dto = campagne_dto(&mut tx, etab, campagne).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// ADM-65 : file des fiches d'une campagne (filtre d'état facultatif), sans aucune coordonnée.
    pub async fn file_fiches_rentree_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        etat: Option<&str>,
    ) -> Result<Vec<LigneFileFicheDto>, EntDbError> {
        self.exiger_traitement_fiche(etab, actor, role).await?;
        if let Some(e) = etat {
            if !["a_faire", "en_cours", "envoyee", "traitee", "dispensee"].contains(&e) {
                return Err(refus("état de fiche inconnu"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "SELECT f.id, p.id, p.nom, p.prenom, f.etat, f.envoyee_le,
                    (SELECT count(*) FROM ent_fiche_rentree_enfant x
                      WHERE x.etablissement_id = f.etablissement_id AND x.fiche_id = f.id),
                    (SELECT count(*) FROM ent_fiche_rentree_section s
                      WHERE s.etablissement_id = f.etablissement_id AND s.fiche_id = f.id AND s.etat = 'modifie')
               FROM ent_fiche_rentree f
               {TITULAIRE_ACTUEL}
              WHERE f.etablissement_id = $1 AND f.campagne_id = $2 AND ($3::text IS NULL OR f.etat = $3)
              ORDER BY p.nom, p.prenom, f.id LIMIT 2000"
        ))
        .bind(etab)
        .bind(campagne)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| LigneFileFicheDto {
                fiche_id: r.get(0),
                personne_id: r.get(1),
                nom: r.get(2),
                prenom: r.get(3),
                etat: r.get(4),
                envoyee_le: r.get(5),
                nb_enfants: r.get(6),
                nb_sections_modifiees: r.get(7),
            })
            .collect())
    }

    /// Détail d'une fiche pour le secrétariat (les remarques de la famille).
    pub async fn fiche_rentree_secretariat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fiche: Uuid,
    ) -> Result<FicheSecretariatDto, EntDbError> {
        self.exiger_traitement_fiche(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (personne, nom, prenom): (Uuid, String, Option<String>) = sqlx::query_as(&format!(
            "SELECT p.id, p.nom, p.prenom FROM ent_fiche_rentree f
               {TITULAIRE_ACTUEL}
              WHERE f.etablissement_id = $1 AND f.id = $2"
        ))
        .bind(etab)
        .bind(fiche)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let dto = fiche_dto(&mut tx, etab, fiche, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(FicheSecretariatDto {
            fiche: dto,
            personne_id: personne,
            nom,
            prenom,
        })
    }

    /// ADM-65 : le secrétariat a lu et saisi les corrections de la fiche envoyée.
    pub async fn traiter_fiche_rentree_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fiche: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.exiger_traitement_fiche(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_fiche_rentree WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(fiche)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("envoyee") => {}
            Some("traitee") => return Err(conflit("fiche déjà traitée")),
            Some(_) => return Err(conflit("seule une fiche envoyée par la famille se traite")),
        }
        sqlx::query(
            "UPDATE ent_fiche_rentree SET etat = 'traitee', traitee_le = $3, traitee_par = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(fiche)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::FICHE_RENTREE_TRAITEE,
            AggregateKind::Foyer,
            fiche,
            None,
            json!({ "fiche_id": fiche }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Dispense une fiche (famille injoignable, enfant parti) : la tâche de la famille se ferme.
    pub async fn dispenser_fiche_rentree_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fiche: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FicheRentreeGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_fiche_rentree WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(fiche)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("traitee") | Some("dispensee") => return Err(conflit("fiche déjà clôturée")),
            Some(_) => {}
        }
        sqlx::query("UPDATE ent_fiche_rentree SET etat = 'dispensee' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(fiche)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        synchroniser_taches_tx(
            &mut tx,
            etab,
            &[fiche],
            Some(actor),
            MotifClotureAfaire::Annulee,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le traitement des fiches suit le droit de traiter les propositions (ADM-65) ; la gestion de campagne l'inclut.
    async fn exiger_traitement_fiche(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, actor, role, Action::DossierAdminPropositionsTraiter)
            .await?
        {
            return Ok(());
        }
        self.fin_exiger(etab, actor, role, Action::FicheRentreeGerer)
            .await
    }

    /// ADM-64 : les fiches du titulaire connecté (campagnes ouvertes ou récentes), tous ses enfants réunis.
    pub async fn mes_fiches_rentree_a(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<FicheRentreeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let personne = personne_parent(&mut tx, etab, user, role).await?;
        let ids: Vec<Uuid> = sqlx::query_scalar(&format!(
            "SELECT f.id FROM ent_fiche_rentree f
               JOIN ent_fiche_rentree_campagne c ON c.etablissement_id = f.etablissement_id AND c.id = f.campagne_id
              WHERE f.etablissement_id = $1 AND f.personne_id IN {}
                AND EXISTS (SELECT 1 FROM ent_fiche_rentree_enfant x
                             WHERE x.etablissement_id = f.etablissement_id AND x.fiche_id = f.id AND {})
              ORDER BY c.ouverte_le DESC, f.id LIMIT 20",
            chaine_fusion_sql("$2"),
            lien_ouvert_sql("$2")
        ))
        .bind(etab)
        .bind(personne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            out.push(fiche_dto(&mut tx, etab, id, Some(personne)).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// ADM-64 : répond à une section (« rien n'a changé » ou une correction).
    pub async fn repondre_section_fiche_a(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fiche: Uuid,
        section: &str,
        b: &ReponseSectionDto,
        maintenant: DateTime<Utc>,
    ) -> Result<FicheRentreeDto, EntDbError> {
        let remarque = b
            .remarque
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());
        match b.etat.as_str() {
            "inchange" if remarque.is_some() => {
                return Err(refus("« rien n'a changé » ne porte pas de remarque"))
            }
            "inchange" => {}
            "modifie" => match remarque {
                None => return Err(refus("décrivez ce qui a changé")),
                Some(r) if r.chars().count() > 1000 => {
                    return Err(refus("remarque trop longue (1 000 caractères au plus)"))
                }
                Some(_) => {}
            },
            _ => return Err(refus("réponse inconnue : « inchange » ou « modifie »")),
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let personne = personne_parent(&mut tx, etab, user, role).await?;
        let etat = fiche_ouverte_de(&mut tx, etab, personne, fiche).await?;
        if !matches!(etat.as_str(), "a_faire" | "en_cours") {
            return Err(conflit("la fiche est déjà envoyée"));
        }
        let n = sqlx::query(
            "UPDATE ent_fiche_rentree_section SET etat = $4, remarque = $5, repondue_le = $6
              WHERE etablissement_id = $1 AND fiche_id = $2 AND section = $3",
        )
        .bind(etab)
        .bind(fiche)
        .bind(section)
        .bind(&b.etat)
        .bind(if b.etat == "modifie" { remarque } else { None })
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        sqlx::query(
            "UPDATE ent_fiche_rentree SET etat = 'en_cours' WHERE etablissement_id = $1 AND id = $2 AND etat = 'a_faire'",
        )
        .bind(etab)
        .bind(fiche)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let dto = fiche_dto(&mut tx, etab, fiche, Some(personne)).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// ADM-64 : envoie la fiche, quand toutes ses sections ont reçu une réponse. La tâche de la famille se ferme.
    pub async fn envoyer_fiche_rentree_a(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fiche: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FicheRentreeDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let personne = personne_parent(&mut tx, etab, user, role).await?;
        let etat = fiche_ouverte_de(&mut tx, etab, personne, fiche).await?;
        if !matches!(etat.as_str(), "a_faire" | "en_cours") {
            return Err(conflit("la fiche est déjà envoyée"));
        }
        let (restantes, modifiees): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE etat = 'a_faire'), count(*) FILTER (WHERE etat = 'modifie')
               FROM ent_fiche_rentree_section WHERE etablissement_id = $1 AND fiche_id = $2",
        )
        .bind(etab)
        .bind(fiche)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if restantes > 0 {
            return Err(conflit(
                "répondez à toutes les sections avant d'envoyer la fiche",
            ));
        }
        sqlx::query(
            "UPDATE ent_fiche_rentree SET etat = 'envoyee', envoyee_le = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(fiche)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        synchroniser_taches_tx(
            &mut tx,
            etab,
            &[fiche],
            Some(user),
            MotifClotureAfaire::Faite,
            maintenant,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            types::FICHE_RENTREE_ENVOYEE,
            AggregateKind::Foyer,
            fiche,
            None,
            json!({ "fiche_id": fiche, "nb_sections_modifiees": modifiees }),
            Some(user),
            Causalite::default(),
        )
        .await?;
        let dto = fiche_dto(&mut tx, etab, fiche, Some(personne)).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }
}
