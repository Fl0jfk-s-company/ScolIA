//! Répartition dans les classes de l'an prochain. La direction et l'administration tiennent les campagnes, lancent
//! le calcul, ajustent et publient ; le professeur principal donne son avis sur sa classe ; la famille peut, si
//! la campagne le permet, dire avec qui son enfant aimerait être ou non. Ces avis ne sont montrés qu'à qui les a
//! donnés et à la direction.

use std::collections::{HashMap, HashSet};

use ent_auth::Role;
use ent_types::repartition::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::evaluations::refus;
use crate::repartition_calcul::{repartir, AElever, Paire, COUT_AVEC, COUT_EVITER, COUT_SEPARER};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};

const PAR_LISTE: usize = 3;

fn administre(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Admin | Role::Direction))
}

#[derive(sqlx::FromRow, Clone)]
struct Inscrit {
    eleve_id: Uuid,
    classe_id: Uuid,
    classe: String,
    nom: String,
    prenom: String,
    sexe: String,
}

/// Élèves des classes de départ, à leur dernière affectation connue dans ces classes (la campagne reste lisible
/// après la fin de l'année).
async fn inscrits(conn: &mut PgConnection, etab: Uuid, campagne: Uuid) -> Result<Vec<Inscrit>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT ON (e.id) e.id AS eleve_id, c.id AS classe_id, c.code AS classe, e.nom, e.prenom,
                upper(left(coalesce(e.sexe, ''), 1)) AS sexe
           FROM ent_rep_classe r
           JOIN ent_classe c ON c.id = r.classe_id AND c.etablissement_id = r.etablissement_id
           JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
           JOIN ent_affectation a ON a.classe_id = c.id AND a.etablissement_id = r.etablissement_id
                AND a.date_debut <= least(ent_aujourdhui_etab($1), y.date_fin)
                AND (a.date_fin IS NULL OR a.date_fin >= least(ent_aujourdhui_etab($1), y.date_fin))
           JOIN ent_eleve e ON e.id = a.eleve_id AND e.etablissement_id = a.etablissement_id
          WHERE r.etablissement_id = $1 AND r.campagne_id = $2 AND r.sens = 'origine'
          ORDER BY e.id, a.date_debut DESC",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Classes de la campagne dont l'acteur est professeur principal.
async fn mes_classes(conn: &mut PgConnection, etab: Uuid, acteur: Uuid, campagne: Uuid) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT r.classe_id FROM ent_rep_classe r
           JOIN ent_service_enseignement s ON s.classe_id = r.classe_id AND s.etablissement_id = r.etablissement_id
          WHERE r.etablissement_id = $1 AND r.campagne_id = $2 AND r.sens = 'origine'
            AND s.prof_user_id = $3 AND s.professeur_principal",
    )
    .bind(etab)
    .bind(campagne)
    .bind(acteur)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn mes_enfants(conn: &mut PgConnection, etab: Uuid, acteur: Uuid) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT eleve_id FROM ent_eleve_lien_rubrique
          WHERE etablissement_id = $1 AND user_id = $2 AND rubrique = 'cahier' AND autorite_parentale",
    )
    .bind(etab)
    .bind(acteur)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// (état, ouverte aux familles), ligne verrouillée : les écritures d'une campagne se suivent.
async fn verrouiller(conn: &mut PgConnection, etab: Uuid, campagne: Uuid) -> Result<(String, bool), EntDbError> {
    sqlx::query_as("SELECT etat, ouverte_familles FROM ent_rep_campagne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab)
        .bind(campagne)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

#[derive(sqlx::FromRow)]
struct Saisie {
    eleve_id: Uuid,
    niveau: Option<i16>,
    classe_id: Option<Uuid>,
    fige: bool,
}

async fn saisies(conn: &mut PgConnection, etab: Uuid, campagne: Uuid) -> Result<HashMap<Uuid, Saisie>, EntDbError> {
    let l: Vec<Saisie> = sqlx::query_as(
        "SELECT eleve_id, niveau, classe_id, fige FROM ent_rep_eleve WHERE etablissement_id = $1 AND campagne_id = $2",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|s| (s.eleve_id, s)).collect())
}

async fn liens(conn: &mut PgConnection, etab: Uuid, campagne: Uuid) -> Result<Vec<(Uuid, Uuid, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT eleve_id, autre_id, genre FROM ent_rep_lien WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY cree_le, autre_id",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn poser_liens(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    campagne: Uuid,
    eleve: Uuid,
    genre: &str,
    autres: &[Uuid],
    permis: &HashSet<Uuid>,
) -> Result<(), EntDbError> {
    let uniques: HashSet<Uuid> = autres.iter().copied().collect();
    if uniques.len() > PAR_LISTE {
        return Err(refus("trois camarades au plus par liste"));
    }
    if uniques.iter().any(|u| *u == eleve || !permis.contains(u)) {
        return Err(refus("ce camarade ne peut pas être désigné"));
    }
    sqlx::query("DELETE FROM ent_rep_lien WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND genre = $4")
        .bind(etab)
        .bind(campagne)
        .bind(eleve)
        .bind(genre)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    for autre in uniques {
        sqlx::query("INSERT INTO ent_rep_lien (etablissement_id, campagne_id, eleve_id, autre_id, genre, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(etab)
            .bind(campagne)
            .bind(eleve)
            .bind(autre)
            .bind(genre)
            .bind(acteur)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    Ok(())
}

impl PgEnt {
    pub async fn repartitions_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<EcranRepDto, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let admin = administre(role);
        let famille = r == Role::Parent;
        if !admin && !famille && !r.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let enfants = if famille { mes_enfants(&mut tx, etab, acteur).await? } else { vec![] };
        let campagnes: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
            "SELECT id, libelle, etat, ouverte_familles FROM ent_rep_campagne WHERE etablissement_id = $1 ORDER BY cree_le DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut vues = Vec::new();
        for (id, libelle, etat, ouverte_familles) in campagnes {
            // Les familles ne voient qu'une saisie en cours qui leur est ouverte.
            if famille && !(etat == "saisie" && ouverte_familles) {
                continue;
            }
            let mes = if admin || famille { vec![] } else { mes_classes(&mut tx, etab, acteur, id).await? };
            if !admin && !famille && (mes.is_empty() || etat == "preparation") {
                continue;
            }
            let tous = inscrits(&mut tx, etab, id).await?;
            if famille && !tous.iter().any(|i| enfants.contains(&i.eleve_id)) {
                continue;
            }
            let notes = saisies(&mut tx, etab, id).await?;
            let tous_liens = liens(&mut tx, etab, id).await?;
            let classes: Vec<(Uuid, String, String, i16, bool)> = sqlx::query_as(
                "SELECT r.classe_id, c.code, r.sens, r.capacite, r.prete_le IS NOT NULL FROM ent_rep_classe r
                   JOIN ent_classe c ON c.id = r.classe_id AND c.etablissement_id = r.etablissement_id
                  WHERE r.etablissement_id = $1 AND r.campagne_id = $2 ORDER BY c.code",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let de = |sens: &str| -> Vec<ClasseRepDto> {
                classes
                    .iter()
                    .filter(|c| c.2 == sens)
                    .map(|c| ClasseRepDto { classe_id: c.0, code: c.1.clone(), capacite: c.3, prete: c.4 })
                    .collect()
            };
            let (origines, arrivees) = (de("origine"), de("arrivee"));
            let du_genre = |eleve: Uuid, genre: &str| -> Vec<Uuid> {
                tous_liens.iter().filter(|l| l.0 == eleve && l.2 == genre).map(|l| l.1).collect()
            };
            let visibles = tous.iter().filter(|i| {
                admin || (famille && enfants.contains(&i.eleve_id)) || mes.contains(&i.classe_id)
            });
            let mut eleves: Vec<EleveRepDto> = visibles
                .map(|i| {
                    let s = notes.get(&i.eleve_id);
                    // Camarades désignables : ceux de la classe ; la direction voit tout le niveau. La famille n'a
                    // que le prénom et l'initiale.
                    let camarades = tous
                        .iter()
                        .filter(|x| x.eleve_id != i.eleve_id && (admin || x.classe_id == i.classe_id))
                        .map(|x| CamaradeDto {
                            eleve_id: x.eleve_id,
                            nom: if famille {
                                format!("{} {}.", x.prenom, x.nom.chars().next().unwrap_or(' '))
                            } else {
                                format!("{} {}", x.nom, x.prenom)
                            },
                        })
                        .collect();
                    EleveRepDto {
                        eleve_id: i.eleve_id,
                        nom: format!("{} {}", i.nom, i.prenom),
                        classe_origine: i.classe.clone(),
                        sexe: if famille { String::new() } else { i.sexe.clone() },
                        niveau: if famille { None } else { s.and_then(|s| s.niveau) },
                        separer: if famille { vec![] } else { du_genre(i.eleve_id, "separer") },
                        avec: if famille || admin { du_genre(i.eleve_id, "avec") } else { vec![] },
                        eviter: if famille || admin { du_genre(i.eleve_id, "eviter") } else { vec![] },
                        classe_id: if admin { s.and_then(|s| s.classe_id) } else { None },
                        fige: admin && s.is_some_and(|s| s.fige),
                        camarades,
                    }
                })
                .collect();
            eleves.sort_by(|a, b| (&a.classe_origine, &a.nom).cmp(&(&b.classe_origine, &b.nom)));
            let (bilan, alertes) = if admin {
                bilan(&arrivees, &tous, &notes, &tous_liens)
            } else {
                (vec![], vec![])
            };
            vues.push(CampagneRepDto {
                id,
                libelle,
                etat,
                ouverte_familles,
                origines,
                arrivees: if famille { vec![] } else { arrivees },
                eleves,
                mes_classes: mes,
                bilan,
                alertes,
            });
        }
        let classes = if admin {
            sqlx::query_as::<_, (Uuid, String, String)>(
                "SELECT c.id, c.code, y.libelle FROM ent_classe c
                   JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
                  WHERE c.etablissement_id = $1 AND y.date_fin >= ent_aujourdhui_etab($1) - 120
                  ORDER BY y.date_debut, c.code",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .map(|(classe_id, code, annee)| ChoixClasseDto { classe_id, code, annee })
            .collect()
        } else {
            vec![]
        };
        tx.commit().await.map_err(db)?;
        Ok(EcranRepDto { administre: admin, famille, campagnes: vues, classes })
    }

    pub async fn enregistrer_repartition_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        id: Option<Uuid>,
        b: &CampagneRepBody,
    ) -> Result<Uuid, EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 160 {
            return Err(refus("titre obligatoire (160 caractères)"));
        }
        if !["preparation", "saisie", "close"].contains(&b.etat.as_str()) {
            return Err(refus("état inconnu"));
        }
        if !(1..=60).contains(&b.capacite) {
            return Err(refus("capacité d'une classe entre 1 et 60"));
        }
        if b.origines.iter().any(|c| b.arrivees.contains(c)) {
            return Err(refus("une classe ne peut pas être à la fois de départ et d'arrivée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let cible = id.unwrap_or_else(Uuid::new_v4);
        if let Some(c) = id {
            if verrouiller(&mut tx, etab, c).await?.0 == "publiee" {
                return Err(refus("campagne déjà publiée"));
            }
            sqlx::query("UPDATE ent_rep_campagne SET libelle = $3, etat = $4, ouverte_familles = $5, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
        } else {
            sqlx::query("INSERT INTO ent_rep_campagne (etablissement_id, id, libelle, etat, ouverte_familles) VALUES ($1, $2, $3, $4, $5)")
        }
        .bind(etab)
        .bind(cible)
        .bind(libelle)
        .bind(&b.etat)
        .bind(b.ouverte_familles)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let toutes: Vec<Uuid> = b.origines.iter().chain(&b.arrivees).copied().collect();
        sqlx::query("DELETE FROM ent_rep_classe WHERE etablissement_id = $1 AND campagne_id = $2 AND NOT classe_id = ANY($3)")
            .bind(etab)
            .bind(cible)
            .bind(&toutes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (liste, sens) in [(&b.origines, "origine"), (&b.arrivees, "arrivee")] {
            sqlx::query(
                "INSERT INTO ent_rep_classe (etablissement_id, campagne_id, classe_id, sens, capacite)
                 SELECT $1, $2, id, $4, $5 FROM ent_classe WHERE etablissement_id = $1 AND id = ANY($3)
                 ON CONFLICT (etablissement_id, campagne_id, classe_id) DO UPDATE SET sens = EXCLUDED.sens, capacite = EXCLUDED.capacite",
            )
            .bind(etab)
            .bind(cible)
            .bind(liste)
            .bind(sens)
            .bind(b.capacite)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(cible)
    }

    /// Avis du professeur principal (ou de la direction) sur un élève.
    pub async fn avis_repartition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
        b: &AvisRepBody,
    ) -> Result<(), EntDbError> {
        if b.niveau.is_some_and(|n| !(1..=5).contains(&n)) {
            return Err(refus("niveau attendu de 1 à 5"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (etat, _) = verrouiller(&mut tx, etab, campagne).await?;
        let tous = inscrits(&mut tx, etab, campagne).await?;
        let moi = tous.iter().find(|i| i.eleve_id == eleve).cloned();
        let permis = administre(role)
            || match &moi {
                Some(i) => mes_classes(&mut tx, etab, acteur, campagne).await?.contains(&i.classe_id),
                None => false,
            };
        if !permis {
            return Err(EntDbError::Forbidden);
        }
        let moi = moi.ok_or_else(introuvable)?;
        if etat == "publiee" || (!administre(role) && etat != "saisie") {
            return Err(refus("la saisie est fermée"));
        }
        let camarades: HashSet<Uuid> = tous
            .iter()
            .filter(|i| administre(role) || i.classe_id == moi.classe_id)
            .map(|i| i.eleve_id)
            .collect();
        sqlx::query(
            "INSERT INTO ent_rep_eleve (etablissement_id, campagne_id, eleve_id, niveau) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, campagne_id, eleve_id) DO UPDATE SET niveau = EXCLUDED.niveau, modifie_le = now()",
        )
        .bind(etab)
        .bind(campagne)
        .bind(eleve)
        .bind(b.niveau)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        poser_liens(&mut tx, etab, acteur, campagne, eleve, "separer", &b.separer, &camarades).await?;
        tx.commit().await.map_err(db)
    }

    pub async fn souhaits_repartition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
        b: &SouhaitsRepBody,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if !mes_enfants(&mut tx, etab, acteur).await?.contains(&eleve) {
            return Err(EntDbError::Forbidden);
        }
        let (etat, ouverte) = verrouiller(&mut tx, etab, campagne).await?;
        if etat != "saisie" || !ouverte {
            return Err(refus("les souhaits sont fermés"));
        }
        if b.avec.iter().any(|x| b.eviter.contains(x)) {
            return Err(refus("un même camarade ne peut pas être dans les deux listes"));
        }
        let tous = inscrits(&mut tx, etab, campagne).await?;
        let classe = tous.iter().find(|i| i.eleve_id == eleve).map(|i| i.classe_id).ok_or_else(introuvable)?;
        let camarades: HashSet<Uuid> = tous.iter().filter(|i| i.classe_id == classe).map(|i| i.eleve_id).collect();
        poser_liens(&mut tx, etab, acteur, campagne, eleve, "avec", &b.avec, &camarades).await?;
        poser_liens(&mut tx, etab, acteur, campagne, eleve, "eviter", &b.eviter, &camarades).await?;
        tx.commit().await.map_err(db)
    }

    /// Le professeur principal signale que sa classe est renseignée.
    pub async fn classe_prete_repartition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        classe: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        verrouiller(&mut tx, etab, campagne).await?;
        if !administre(role) && !mes_classes(&mut tx, etab, acteur, campagne).await?.contains(&classe) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("UPDATE ent_rep_classe SET prete_le = now(), prete_par = $4 WHERE etablissement_id = $1 AND campagne_id = $2 AND classe_id = $3 AND sens = 'origine'")
            .bind(etab)
            .bind(campagne)
            .bind(classe)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Calcule la proposition ; les élèves placés à la main ne bougent pas.
    pub async fn calculer_repartition_for_actor(&self, etab: Uuid, role: &str, campagne: Uuid) -> Result<(), EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if verrouiller(&mut tx, etab, campagne).await?.0 == "publiee" {
            return Err(refus("campagne déjà publiée"));
        }
        let arrivees: Vec<(Uuid, i16)> = sqlx::query_as(
            "SELECT classe_id, capacite FROM ent_rep_classe WHERE etablissement_id = $1 AND campagne_id = $2 AND sens = 'arrivee' ORDER BY classe_id",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let tous = inscrits(&mut tx, etab, campagne).await?;
        if arrivees.is_empty() || tous.is_empty() {
            return Err(refus("choisissez des classes de départ avec des élèves, et des classes d'arrivée"));
        }
        if arrivees.iter().map(|a| a.1 as usize).sum::<usize>() < tous.len() {
            return Err(refus("les classes d'arrivée n'ont pas assez de places"));
        }
        let notes = saisies(&mut tx, etab, campagne).await?;
        let index: HashMap<Uuid, usize> = tous.iter().enumerate().map(|(i, e)| (e.eleve_id, i)).collect();
        let eleves: Vec<AElever> = tous
            .iter()
            .map(|e| {
                let s = notes.get(&e.eleve_id);
                AElever {
                    id: e.eleve_id,
                    fille: match e.sexe.as_str() {
                        "F" => Some(true),
                        "M" => Some(false),
                        _ => None,
                    },
                    niveau: s.and_then(|s| s.niveau),
                    origine: e.classe_id,
                    impose: s
                        .filter(|s| s.fige)
                        .and_then(|s| s.classe_id)
                        .and_then(|c| arrivees.iter().position(|a| a.0 == c)),
                }
            })
            .collect();
        let paires: Vec<Paire> = liens(&mut tx, etab, campagne)
            .await?
            .into_iter()
            .filter_map(|(a, b, genre)| {
                let cout = match genre.as_str() {
                    "separer" => COUT_SEPARER,
                    "eviter" => COUT_EVITER,
                    _ => COUT_AVEC,
                };
                Some((*index.get(&a)?, *index.get(&b)?, cout))
            })
            .collect();
        let capacites: Vec<i16> = arrivees.iter().map(|a| a.1).collect();
        for (e, c) in eleves.iter().zip(repartir(&eleves, &capacites, &paires)) {
            sqlx::query(
                "INSERT INTO ent_rep_eleve (etablissement_id, campagne_id, eleve_id, classe_id) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (etablissement_id, campagne_id, eleve_id) DO UPDATE SET classe_id = EXCLUDED.classe_id, modifie_le = now()",
            )
            .bind(etab)
            .bind(campagne)
            .bind(e.id)
            .bind(arrivees[c].0)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }

    /// Place un élève à la main (le calcul ne le déplacera plus), ou le rend au calcul.
    pub async fn placer_repartition_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
        classe: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if verrouiller(&mut tx, etab, campagne).await?.0 == "publiee" {
            return Err(refus("campagne déjà publiée"));
        }
        if !inscrits(&mut tx, etab, campagne).await?.iter().any(|i| i.eleve_id == eleve) {
            return Err(introuvable());
        }
        if let Some(c) = classe {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_rep_classe WHERE etablissement_id = $1 AND campagne_id = $2 AND classe_id = $3 AND sens = 'arrivee')",
            )
            .bind(etab)
            .bind(campagne)
            .bind(c)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(refus("classe d'arrivée inconnue"));
            }
        }
        sqlx::query(
            "INSERT INTO ent_rep_eleve (etablissement_id, campagne_id, eleve_id, classe_id, fige) VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, campagne_id, eleve_id)
             DO UPDATE SET classe_id = coalesce(EXCLUDED.classe_id, ent_rep_eleve.classe_id), fige = EXCLUDED.fige, modifie_le = now()",
        )
        .bind(etab)
        .bind(campagne)
        .bind(eleve)
        .bind(classe)
        .bind(classe.is_some())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Inscrit chaque élève dans sa classe d'arrivée au registre. En cas d'échec en route, la campagne reste non
    /// publiée et la publication peut être relancée (une affectation déjà faite est simplement reposée).
    pub async fn publier_repartition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        confirmer: bool,
    ) -> Result<usize, EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        if !confirmer {
            return Err(refus("confirmez la publication : les élèves changent de classe au registre"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if verrouiller(&mut tx, etab, campagne).await?.0 == "publiee" {
            return Err(refus("campagne déjà publiée"));
        }
        let tous = inscrits(&mut tx, etab, campagne).await?;
        let notes = saisies(&mut tx, etab, campagne).await?;
        tx.commit().await.map_err(db)?;
        let places: Vec<(Uuid, Uuid)> = tous
            .iter()
            .filter_map(|i| Some((i.eleve_id, notes.get(&i.eleve_id)?.classe_id?)))
            .collect();
        if places.is_empty() || places.len() < tous.len() {
            return Err(refus("tous les élèves n'ont pas de classe : lancez le calcul"));
        }
        for (eleve, classe) in &places {
            self.referentiel_affecter_eleve_classe(role, etab, *classe, *eleve, None).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("UPDATE ent_rep_campagne SET etat = 'publiee', publie_le = now(), publie_par = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(campagne)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(places.len())
    }
}

/// Effectifs et équilibre de chaque classe d'arrivée, et ce qui n'est pas respecté.
fn bilan(
    arrivees: &[ClasseRepDto],
    tous: &[Inscrit],
    notes: &HashMap<Uuid, Saisie>,
    liens: &[(Uuid, Uuid, String)],
) -> (Vec<BilanClasseDto>, Vec<String>) {
    let classe_de = |e: Uuid| notes.get(&e).and_then(|s| s.classe_id);
    let nom = |e: Uuid| tous.iter().find(|i| i.eleve_id == e).map(|i| format!("{} {}", i.nom, i.prenom));
    let bilans = arrivees
        .iter()
        .map(|c| {
            let dedans: Vec<&Inscrit> = tous.iter().filter(|i| classe_de(i.eleve_id) == Some(c.classe_id)).collect();
            let niveaux: Vec<i16> = dedans.iter().filter_map(|i| notes.get(&i.eleve_id)?.niveau).collect();
            BilanClasseDto {
                classe_id: c.classe_id,
                code: c.code.clone(),
                effectif: dedans.len(),
                capacite: c.capacite,
                filles: dedans.iter().filter(|i| i.sexe == "F").count(),
                garcons: dedans.iter().filter(|i| i.sexe == "M").count(),
                niveau_moyen: (!niveaux.is_empty())
                    .then(|| niveaux.iter().map(|n| f32::from(*n)).sum::<f32>() / niveaux.len() as f32),
            }
        })
        .collect();
    let alertes = liens
        .iter()
        .filter_map(|(a, b, genre)| {
            let (ca, cb) = (classe_de(*a)?, classe_de(*b)?);
            let texte = match genre.as_str() {
                "separer" if ca == cb => "à séparer, mais dans la même classe",
                "eviter" if ca == cb => "souhait d'être séparés non suivi",
                "avec" if ca != cb => "souhait d'être ensemble non suivi",
                _ => return None,
            };
            Some(format!("{} et {} : {texte}", nom(*a)?, nom(*b)?))
        })
        .collect();
    (bilans, alertes)
}
