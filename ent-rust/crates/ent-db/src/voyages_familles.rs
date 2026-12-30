//! Espace famille d'une sortie (migration 6939) : page d'information saisie par l'organisateur, pièces demandées et
//! déposées, panier-repas et téléphone.
//!
//! * **qui répond** : le responsable légal (autorité parentale, rubrique « activités ») d'un enfant mineur, ou l'élève
//!   majeur lui-même ; l'élève mineur consulte seulement ; tout le reste reçoit « introuvable » ;
//! * **fichiers privés** : types détectés sur les octets (PDF, JPEG, PNG), taille bornée, clé opaque au magasin, lus par
//!   l'organisateur ou par le compte qui les a déposés ; un nouveau dépôt détruit l'ancien ;
//! * chaque parent ne voit que **son** numéro ; rien sur les autres élèves.

use std::collections::HashMap;

use crate::upload::UsageFichier;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_object::ObjectStore;
use ent_types::voyages_familles::*;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, refus, tx, Fait};

const ETATS_VISIBLES: &str = "('ouverte','prete','en_cours','rentree')";
const PIECES_MAX: i64 = 15;

/// Enfants du compte inscrits à la sortie : ($1 établissement, $2 compte, $3 sortie). `peut` : répondre est permis.
const MES_ENFANTS: &str = "SELECT sp.id, e.prenom, \
        CASE WHEN COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false) \
             THEN EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.eleve_id = sp.eleve_id AND c.user_id = $2) \
             ELSE EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique l WHERE l.rubrique = 'activites' AND l.etablissement_id = $1 \
                             AND l.eleve_id = sp.eleve_id AND l.user_id = $2 AND l.autorite_parentale) \
        END AS peut \
   FROM ent_sortie_participant sp \
   JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id \
  WHERE sp.etablissement_id = $1 AND sp.sortie_id = $3 AND sp.etat NOT IN ('desiste','retire') \
    AND (EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique l WHERE l.rubrique = 'activites' AND l.etablissement_id = $1 \
                    AND l.eleve_id = sp.eleve_id AND l.user_id = $2 AND l.autorite_parentale) \
      OR EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.eleve_id = sp.eleve_id AND c.user_id = $2)) \
  ORDER BY e.prenom, sp.id";

#[derive(FromRow)]
struct LignePiece {
    id: Uuid,
    libelle: String,
    consigne: Option<String>,
    date_limite: Option<NaiveDate>,
}

#[derive(FromRow)]
struct LigneDepot {
    id: Uuid,
    piece_id: Uuid,
    participant_id: Uuid,
    nom: String,
    depose_par_user_id: Uuid,
    depose_le: DateTime<Utc>,
}

#[derive(FromRow)]
struct LigneReponse {
    participant_id: Uuid,
    user_id: Uuid,
    panier: Option<String>,
    telephone: Option<String>,
}

#[derive(FromRow)]
pub(crate) struct LigneSortie {
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    etat: String,
}

fn texte(t: &Option<String>, max: usize) -> Result<Option<String>, EntDbError> {
    let Some(t) = t.as_deref().map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if t.chars().count() > max {
        return Err(refus(RefusMetier::Invalide, "Un texte est trop long."));
    }
    Ok(Some(t.to_string()))
}

/// Numéro accepté : chiffres, espaces, « + . - ( ) », de 6 à 25 caractères dont 6 chiffres au moins.
pub(crate) fn telephone_valide(t: &str) -> bool {
    (6..=25).contains(&t.chars().count())
        && t.chars()
            .all(|c| c.is_ascii_digit() || " +.-()".contains(c))
        && t.chars().filter(char::is_ascii_digit).count() >= 6
}

async fn info_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<InfoFamilleDto, EntDbError> {
    let r: Option<(Option<String>, Option<String>, Option<String>, bool, bool)> = sqlx::query_as(
        "SELECT programme, valise, argent_prevoir, demander_panier, demander_telephone FROM ent_sortie_info_famille \
          WHERE etablissement_id = $1 AND sortie_id = $2",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.map(
        |(programme, valise, argent_prevoir, demander_panier, demander_telephone)| InfoFamilleDto {
            programme,
            valise,
            argent_prevoir,
            demander_panier,
            demander_telephone,
        },
    )
    .unwrap_or_default())
}

async fn pieces_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<PieceDemandeeDto>, EntDbError> {
    let v: Vec<LignePiece> = sqlx::query_as(
        "SELECT id, libelle, consigne, date_limite FROM ent_sortie_piece_demandee \
          WHERE etablissement_id = $1 AND sortie_id = $2 AND retiree_le IS NULL ORDER BY cree_le, id",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(v.into_iter()
        .map(|p| PieceDemandeeDto {
            id: p.id,
            libelle: p.libelle,
            consigne: p.consigne,
            date_limite: p.date_limite,
        })
        .collect())
}

async fn depots_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<LigneDepot>, EntDbError> {
    sqlx::query_as(
        "SELECT d.id, d.piece_id, d.participant_id, d.nom, d.depose_par_user_id, d.depose_le FROM ent_sortie_piece_depot d \
           JOIN ent_sortie_piece_demandee p ON p.etablissement_id = d.etablissement_id AND p.id = d.piece_id \
          WHERE d.etablissement_id = $1 AND p.sortie_id = $2 AND p.retiree_le IS NULL ORDER BY d.depose_le, d.id",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Réponses des seuls comptes qui ont encore qualité pour répondre (un lien retiré ou restreint n'est plus lu).
async fn reponses_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<LigneReponse>, EntDbError> {
    sqlx::query_as(
        "SELECT r.participant_id, r.user_id, r.panier, r.telephone FROM ent_sortie_reponse_famille r \
           JOIN ent_sortie_participant sp ON sp.etablissement_id = r.etablissement_id AND sp.id = r.participant_id \
          WHERE r.etablissement_id = $1 AND sp.sortie_id = $2 \
            AND (EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique l WHERE l.rubrique = 'activites' AND l.etablissement_id = $1 \
                            AND l.eleve_id = sp.eleve_id AND l.user_id = r.user_id AND l.autorite_parentale) \
              OR EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.eleve_id = sp.eleve_id AND c.user_id = r.user_id)) \
          ORDER BY r.panier_le NULLS FIRST, r.modifie_le",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Le dernier choix de panier par participant (`reponses` est trié du plus ancien au plus récent).
fn paniers(reponses: &[LigneReponse]) -> HashMap<Uuid, String> {
    reponses
        .iter()
        .filter_map(|r| r.panier.clone().map(|p| (r.participant_id, p)))
        .collect()
}

/// Mon enfant à cette sortie, avec droit de répondre ; « introuvable » sinon.
pub(crate) async fn mon_enfant(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    sortie: Uuid,
    participant: Uuid,
) -> Result<LigneSortie, EntDbError> {
    let s: LigneSortie = sqlx::query_as(&format!(
        "SELECT debut, fin, etat FROM ent_sortie WHERE etablissement_id = $1 AND id = $2 AND etat IN {ETATS_VISIBLES}"
    ))
    .bind(a.etablissement_id)
    .bind(sortie)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let enfants: Vec<(Uuid, String, bool)> = sqlx::query_as(MES_ENFANTS)
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(sortie)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    match enfants.iter().find(|e| e.0 == participant) {
        Some((_, _, true)) => Ok(s),
        Some(_) => Err(interdit()),
        None => Err(introuvable()),
    }
}

impl PgEnt {
    // ───────────────────────── Organisateur ─────────────────────────

    pub async fn voyage_familles_gestion(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<GestionFamilleDto, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !acces.detail() {
            return Err(interdit());
        }
        let etab = a.etablissement_id;
        let mut g = GestionFamilleDto {
            info: info_tx(&mut t, etab, id).await?,
            pieces: pieces_tx(&mut t, etab, id).await?,
            suivi: vec![],
            peut_modifier: acces.gere(Action::VoyagesModifier),
        };
        if acces.gere(Action::VoyagesParticipants) || acces.encadrant {
            let lignes: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
                "SELECT sp.id, e.nom, e.prenom, \
                        NOT (EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique l WHERE l.rubrique = 'activites' AND l.etablissement_id = $1 \
                                        AND l.eleve_id = sp.eleve_id AND l.user_id IS NOT NULL AND l.autorite_parentale) \
                             OR (COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false) \
                                 AND EXISTS (SELECT 1 FROM ent_eleve_compte c WHERE c.etablissement_id = $1 AND c.eleve_id = sp.eleve_id))) \
                   FROM ent_sortie_participant sp \
                   JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id \
                  WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat NOT IN ('desiste','retire') \
                  ORDER BY e.nom, e.prenom, sp.id",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            let reponses = reponses_tx(&mut t, etab, id).await?;
            let choix = paniers(&reponses);
            // Les fichiers ne s'ouvrent qu'à qui gère les participants ; l'accompagnateur voit panier et téléphones.
            let depots = if acces.gere(Action::VoyagesParticipants) {
                depots_tx(&mut t, etab, id).await?
            } else {
                vec![]
            };
            g.suivi = lignes
                .into_iter()
                .map(|(pid, nom, prenom, sans_compte)| SuiviFamilleDto {
                    participant_id: pid,
                    nom,
                    prenom,
                    panier: choix.get(&pid).cloned(),
                    telephones: reponses
                        .iter()
                        .filter(|r| r.participant_id == pid)
                        .filter_map(|r| r.telephone.clone())
                        .collect(),
                    depots: depots
                        .iter()
                        .filter(|d| d.participant_id == pid)
                        .map(|d| DepotDto {
                            id: d.id,
                            piece_id: d.piece_id,
                            nom: Some(d.nom.clone()),
                            depose_le: d.depose_le,
                        })
                        .collect(),
                    sans_compte,
                })
                .collect();
        }
        t.commit().await.map_err(db)?;
        Ok(g)
    }

    pub async fn voyage_info_famille_ecrire(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: &InfoFamilleDto,
    ) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        let (sortie, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.gere(Action::VoyagesModifier) {
            return Err(interdit());
        }
        if matches!(sortie.etat.as_str(), "annulee" | "refusee") {
            return Err(refus(
                RefusMetier::Conflit,
                "Cette sortie est annulée ou refusée.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_info_famille (etablissement_id, sortie_id, programme, valise, argent_prevoir, demander_panier, demander_telephone, modifie_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8) \
             ON CONFLICT (etablissement_id, sortie_id) DO UPDATE SET programme = $3, valise = $4, argent_prevoir = $5, \
                demander_panier = $6, demander_telephone = $7, modifie_par_user_id = $8, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(texte(&s.programme, 4000)?)
        .bind(texte(&s.valise, 4000)?)
        .bind(texte(&s.argent_prevoir, 1000)?)
        .bind(s.demander_panier)
        .bind(s.demander_telephone)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait::simple("info_famille")).await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn voyage_piece_demander(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: &PieceDemandeeSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        let libelle = texte(&Some(s.libelle.clone()), 120)?.ok_or_else(|| {
            refus(
                RefusMetier::Invalide,
                "Indiquez le nom de la pièce demandée.",
            )
        })?;
        let consigne = texte(&s.consigne, 500)?;
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.gere(Action::VoyagesParticipants) {
            return Err(interdit());
        }
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sortie_piece_demandee WHERE etablissement_id = $1 AND sortie_id = $2 AND retiree_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if n >= PIECES_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Trop de pièces demandées pour cette sortie.",
            ));
        }
        let pid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sortie_piece_demandee (id, etablissement_id, sortie_id, libelle, consigne, date_limite, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(pid)
        .bind(a.etablissement_id)
        .bind(id)
        .bind(libelle)
        .bind(consigne)
        .bind(s.date_limite)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait::simple("piece_demandee")).await?;
        t.commit().await.map_err(db)?;
        Ok(pid)
    }

    /// La demande est retirée de la page des familles ; les fichiers déjà reçus restent jusqu'à la purge du dossier.
    pub async fn voyage_piece_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        piece: Uuid,
    ) -> Result<(), EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.gere(Action::VoyagesParticipants) {
            return Err(interdit());
        }
        let n = sqlx::query(
            "UPDATE ent_sortie_piece_demandee SET retiree_le = now() \
              WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3 AND retiree_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(piece)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(&mut t, a, id, Fait::simple("piece_retiree")).await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Contenu d'un dépôt pour l'organisateur : `(nom, mime, octets)`, consultation journalisée.
    pub async fn voyage_piece_depot_contenu(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        depot: Uuid,
    ) -> Result<(String, String, Vec<u8>), EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !acces.gere(Action::VoyagesParticipants) {
            return Err(interdit());
        }
        let (cle, nom, mime, sha): (String, String, String, String) = sqlx::query_as(
            "SELECT d.cle_objet, d.nom, d.mime, d.sha256 FROM ent_sortie_piece_depot d \
               JOIN ent_sortie_piece_demandee p ON p.etablissement_id = d.etablissement_id AND p.id = d.piece_id \
              WHERE d.etablissement_id = $1 AND p.sortie_id = $2 AND d.id = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(depot)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        journaliser(&mut t, a, id, Fait::simple("piece_consultee")).await?;
        t.commit().await.map_err(db)?;
        let octets = self
            .lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha))
            .await?;
        Ok((nom, mime, octets))
    }

    // ───────────────────────── Famille ─────────────────────────

    /// La page d'information et ce que ce compte peut faire pour ses enfants. « Introuvable » sans enfant inscrit.
    pub async fn voyage_famille_page(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<PageFamilleDto, EntDbError> {
        // Même règle d'accès que le détail famille (« introuvable » sinon), et mêmes données de base.
        let d = self.voyage_famille_detail(a, id).await?;
        let etab = a.etablissement_id;
        let mut t = tx(self, a).await?;
        let enfants: Vec<(Uuid, String, bool)> = sqlx::query_as(MES_ENFANTS)
            .bind(etab)
            .bind(a.user_id)
            .bind(id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        let info = info_tx(&mut t, etab, id).await?;
        let pieces = pieces_tx(&mut t, etab, id).await?;
        let depots = depots_tx(&mut t, etab, id).await?;
        let reponses = reponses_tx(&mut t, etab, id).await?;
        let choix = paniers(&reponses);
        let reunion: Option<(DateTime<Utc>, String, i32)> = sqlx::query_as(
            "SELECT planifiee_le, lieu, version FROM ent_sortie_reunion WHERE etablissement_id = $1 AND sortie_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let enfants = enfants
            .into_iter()
            .map(|(pid, prenom, peut)| EnfantPageDto {
                participant_id: pid,
                prenom,
                peut_repondre: peut,
                panier: peut.then(|| choix.get(&pid).cloned()).flatten(),
                telephone: reponses
                    .iter()
                    .find(|r| r.participant_id == pid && r.user_id == a.user_id)
                    .and_then(|r| r.telephone.clone()),
                depots: depots
                    .iter()
                    .filter(|x| peut && x.participant_id == pid)
                    .map(|x| DepotDto {
                        id: x.id,
                        piece_id: x.piece_id,
                        nom: (x.depose_par_user_id == a.user_id).then(|| x.nom.clone()),
                        depose_le: x.depose_le,
                    })
                    .collect(),
            })
            .collect();
        Ok(PageFamilleDto {
            sortie_id: d.sortie_id,
            titre: d.titre,
            debut: d.debut,
            fin: d.fin,
            lieu: d.destination_libelle,
            point_rendez_vous: d.point_rendez_vous,
            consignes_transport: d.consignes_transport,
            prix_centimes: d.prix_centimes,
            paiement_modalites: d.paiement_modalites,
            etapes: d
                .etapes
                .into_iter()
                .map(|e| EtapePageDto {
                    debut: e.debut,
                    lieu: e.lieu,
                })
                .collect(),
            info,
            pieces,
            enfants,
            reponses_ouvertes: d.debut > Utc::now()
                && matches!(d.etat.as_str(), "ouverte" | "prete"),
            reunion: reunion.map(|(planifiee_le, lieu, version)| ReunionPageDto {
                planifiee_le,
                lieu,
                deplacee: version > 1,
            }),
        })
    }

    pub async fn voyage_famille_repondre(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        r: &ReponseFamilleDto,
    ) -> Result<(), EntDbError> {
        let panier = match r.panier.as_deref() {
            None => None,
            Some(p @ ("etablissement" | "famille")) => Some(p.to_string()),
            Some(_) => return Err(refus(RefusMetier::Invalide, "Choix de panier inconnu.")),
        };
        let telephone = r.telephone.as_deref().map(str::trim);
        if telephone.is_some_and(|t| !t.is_empty() && !telephone_valide(t)) {
            return Err(refus(
                RefusMetier::Invalide,
                "Numéro de téléphone invalide.",
            ));
        }
        let mut t = tx(self, a).await?;
        let s = mon_enfant(&mut t, a, id, participant).await?;
        let info = info_tx(&mut t, a.etablissement_id, id).await?;
        let maintenant = Utc::now();
        if panier.is_some() && (!info.demander_panier || s.debut <= maintenant) {
            return Err(refus(
                RefusMetier::Conflit,
                "Le choix du panier-repas n'est pas ouvert.",
            ));
        }
        if telephone.is_some() && (!info.demander_telephone || s.fin <= maintenant) {
            return Err(refus(
                RefusMetier::Conflit,
                "Aucun téléphone n'est demandé pour cette sortie.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_reponse_famille (etablissement_id, participant_id, user_id, panier, panier_le, telephone) \
             VALUES ($1,$2,$3,$4, CASE WHEN $4::text IS NULL THEN NULL ELSE now() END, NULLIF($5, '')) \
             ON CONFLICT (etablissement_id, participant_id, user_id) DO UPDATE SET \
                panier = COALESCE($4, ent_sortie_reponse_famille.panier), \
                panier_le = CASE WHEN $4::text IS NULL THEN ent_sortie_reponse_famille.panier_le ELSE now() END, \
                telephone = CASE WHEN $5::text IS NULL THEN ent_sortie_reponse_famille.telephone ELSE NULLIF($5, '') END, \
                modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(participant)
        .bind(a.user_id)
        .bind(panier)
        .bind(telephone)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Dépose (ou remplace) la pièce demandée pour mon enfant.
    pub async fn voyage_famille_deposer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        piece: Uuid,
        nom: &str,
        contenu: &[u8],
    ) -> Result<(), EntDbError> {
        let refuse = || {
            refus(
                RefusMetier::Invalide,
                "Fichier refusé : PDF, JPEG ou PNG, de taille raisonnable.",
            )
        };
        let v = self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, None, contenu)
            .map_err(|_| refuse())?;
        if !matches!(v.mime, "application/pdf" | "image/jpeg" | "image/png") {
            return Err(refuse());
        }
        let etab = a.etablissement_id;
        {
            // Droits vérifiés avant d'écrire quoi que ce soit au magasin.
            let mut t = tx(self, a).await?;
            let s = mon_enfant(&mut t, a, id, participant).await?;
            if s.debut <= Utc::now() || !matches!(s.etat.as_str(), "ouverte" | "prete") {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Les dépôts sont fermés pour cette sortie.",
                ));
            }
            if !pieces_tx(&mut t, etab, id)
                .await?
                .iter()
                .any(|p| p.id == piece)
            {
                return Err(introuvable());
            }
            t.commit().await.map_err(db)?;
        }
        let cle = ObjectStore::key_for(etab, "sortie_piece_famille", Uuid::new_v4(), v.extension);
        let objet = self.objet_put(&cle, contenu).await?;
        let mut t = tx(self, a).await?;
        mon_enfant(&mut t, a, id, participant).await?;
        crate::objets::enregistrer_objet(&mut *t, etab, &objet, Some(v.mime)).await?;
        let ancien: Option<String> = sqlx::query_scalar(
            "SELECT cle_objet FROM ent_sortie_piece_depot WHERE etablissement_id = $1 AND piece_id = $2 AND participant_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(piece)
        .bind(participant)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let nom_propre: String = v
            .nom
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        sqlx::query(
            "INSERT INTO ent_sortie_piece_depot (id, etablissement_id, piece_id, participant_id, cle_objet, nom, mime, taille, sha256, depose_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) \
             ON CONFLICT (piece_id, participant_id) DO UPDATE SET cle_objet = $5, nom = $6, mime = $7, taille = $8, sha256 = $9, \
                depose_par_user_id = $10, depose_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(piece)
        .bind(participant)
        .bind(&cle)
        .bind(if nom_propre.is_empty() { "piece".to_string() } else { nom_propre })
        .bind(v.mime)
        .bind(contenu.len() as i32)
        .bind(&objet.sha256)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        if let Some(ancien) = ancien {
            // Le fichier remplacé est détruit ; en cas d'échec il reste inscrit au registre (tracé, non lisible).
            if self.objet_supprimer(&ancien).await.is_ok() {
                let mut t = tx(self, a).await?;
                crate::objets::marquer_objet_supprime(&mut *t, etab, &ancien).await?;
                t.commit().await.map_err(db)?;
            }
        }
        Ok(())
    }

    /// Relecture par le compte qui a déposé la pièce (tant qu'il a qualité pour cet enfant).
    pub async fn voyage_famille_piece_contenu(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
        piece: Uuid,
    ) -> Result<(String, String, Vec<u8>), EntDbError> {
        let mut t = tx(self, a).await?;
        mon_enfant(&mut t, a, id, participant).await?;
        let (cle, nom, mime, sha): (String, String, String, String) = sqlx::query_as(
            "SELECT d.cle_objet, d.nom, d.mime, d.sha256 FROM ent_sortie_piece_depot d \
               JOIN ent_sortie_piece_demandee p ON p.etablissement_id = d.etablissement_id AND p.id = d.piece_id \
              WHERE d.etablissement_id = $1 AND p.sortie_id = $2 AND d.participant_id = $3 AND d.piece_id = $4 \
                AND d.depose_par_user_id = $5",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(participant)
        .bind(piece)
        .bind(a.user_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        t.commit().await.map_err(db)?;
        let octets = self
            .lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha))
            .await?;
        Ok((nom, mime, octets))
    }
}

#[cfg(test)]
mod tests {
    use super::telephone_valide;

    #[test]
    fn un_numero_se_controle() {
        assert!(telephone_valide("06 12 34 56 78"));
        assert!(telephone_valide("+33 (0)6.12.34.56.78"));
        assert!(!telephone_valide("abc"));
        assert!(!telephone_valide("06 12"));
        assert!(!telephone_valide("<script>123456</script>"));
    }
}
