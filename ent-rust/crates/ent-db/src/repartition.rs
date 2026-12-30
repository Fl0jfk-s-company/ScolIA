//! Répartition dans les classes de l'an prochain. La direction et l'administration tiennent les campagnes, lancent
//! le calcul, ajustent et publient ; le professeur principal donne son avis sur sa classe ; la famille peut, si
//! la campagne le permet, dire avec qui son enfant aimerait être ou non. Ces avis ne sont montrés qu'à qui les a
//! donnés et à la direction.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use ent_auth::Role;
use ent_types::repartition::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::evaluations::refus;
use crate::journal_scolarite::tracer;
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
async fn inscrits(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<Inscrit>, EntDbError> {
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
async fn mes_classes(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    campagne: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT r.classe_id FROM ent_rep_classe r
           JOIN ent_service_enseignement s ON s.classe_id = r.classe_id AND s.etablissement_id = r.etablissement_id
          WHERE r.etablissement_id = $1 AND r.campagne_id = $2 AND r.sens = 'origine'
            AND s.prof_user_id = $3 AND s.professeur_principal AND s.etat = 'ouvert'
            AND (s.au IS NULL OR s.au >= ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(campagne)
    .bind(acteur)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn mes_enfants(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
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

/// Élèves protégés : jamais proposés à une autre famille.
async fn confidentiels(
    conn: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<HashSet<Uuid>, EntDbError> {
    let l: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2) AND ent_eleve_confidentiel($1, id)")
        .bind(etab)
        .bind(ids)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    Ok(l.into_iter().collect())
}

/// Une année d'arrivée est-elle déjà commencée ?
async fn annee_commencee(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_rep_classe r
           JOIN ent_classe c ON c.id = r.classe_id AND c.etablissement_id = r.etablissement_id
           JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
          WHERE r.etablissement_id = $1 AND r.campagne_id = $2 AND r.sens = 'arrivee' AND y.date_debut <= ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_one(conn)
    .await
    .map_err(db)
}

fn figee(etat: &str) -> bool {
    matches!(etat, "publication" | "publiee")
}

/// (état, ouverte aux familles), ligne verrouillée : les écritures d'une campagne se suivent.
async fn verrouiller(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<(String, bool), EntDbError> {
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

async fn saisies(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<HashMap<Uuid, Saisie>, EntDbError> {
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

async fn liens(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<(Uuid, Uuid, String, Uuid)>, EntDbError> {
    sqlx::query_as(
        "SELECT eleve_id, autre_id, genre, cree_par FROM ent_rep_lien WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY cree_le, autre_id",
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
    // Seuls les liens que l'acteur voit sont remplacés ; les souhaits sont en plus propres à chaque parent.
    let visibles: Vec<Uuid> = permis.iter().copied().collect();
    sqlx::query(
        "DELETE FROM ent_rep_lien WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND genre = $4
            AND autre_id = ANY($5) AND ($4 = 'separer' OR cree_par = $6)",
    )
        .bind(etab)
        .bind(campagne)
        .bind(eleve)
        .bind(genre)
        .bind(&visibles)
        .bind(acteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    for autre in uniques {
        sqlx::query("INSERT INTO ent_rep_lien (etablissement_id, campagne_id, eleve_id, autre_id, genre, cree_par) VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING")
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
    pub async fn repartitions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EcranRepDto, EntDbError> {
        let r = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let admin = administre(role);
        let famille = r == Role::Parent;
        if !admin && !famille && !r.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let enfants = if famille {
            mes_enfants(&mut tx, etab, acteur).await?
        } else {
            vec![]
        };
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
            let mes = if admin || famille {
                vec![]
            } else {
                mes_classes(&mut tx, etab, acteur, id).await?
            };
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
                    .map(|c| ClasseRepDto {
                        classe_id: c.0,
                        code: c.1.clone(),
                        capacite: c.3,
                        prete: c.4,
                    })
                    .collect()
            };
            let (origines, arrivees) = (de("origine"), de("arrivee"));
            let ids: Vec<Uuid> = tous.iter().map(|i| i.eleve_id).collect();
            // Famille : aucun élève protégé n'est désignable, sans en donner le nombre. Personnel : selon ses droits.
            let caches = if famille {
                confidentiels(&mut tx, etab, &ids)
                    .await?
                    .into_iter()
                    .filter(|x| !enfants.contains(x))
                    .collect()
            } else {
                self.eleves_caches_au_tiers(etab, acteur, role, &ids)
                    .await?
            };
            let du_genre = |eleve: Uuid, genre: &str| -> Vec<Uuid> {
                let mut l: Vec<Uuid> = tous_liens
                    .iter()
                    .filter(|l| {
                        l.0 == eleve
                            && l.2 == genre
                            && !caches.contains(&l.1)
                            && (genre == "separer" || l.3 == acteur)
                    })
                    .map(|l| l.1)
                    .collect();
                l.dedup();
                l
            };
            let noms_parents: HashMap<Uuid, String> = if admin {
                sqlx::query_as::<_, (Uuid, String)>("SELECT id, coalesce(display_name, 'Sans nom') FROM ent_user WHERE id = ANY($1)")
                    .bind(tous_liens.iter().map(|l| l.3).collect::<Vec<_>>())
                    .fetch_all(&mut *tx)
                    .await
                    .map_err(db)?
                    .into_iter()
                    .collect()
            } else {
                HashMap::new()
            };
            let nom_eleve = |e: Uuid| {
                tous.iter()
                    .find(|i| i.eleve_id == e)
                    .map(|i| format!("{} {}", i.nom, i.prenom))
            };
            let souhaits = |eleve: Uuid| -> Vec<String> {
                let mut par: Vec<(Uuid, Vec<String>)> = Vec::new();
                for l in tous_liens
                    .iter()
                    .filter(|l| l.0 == eleve && l.2 != "separer" && !caches.contains(&l.1))
                {
                    let Some(nom) = nom_eleve(l.1) else { continue };
                    let texte = format!("{} {nom}", if l.2 == "avec" { "avec" } else { "sans" });
                    match par.iter_mut().find(|x| x.0 == l.3) {
                        Some(x) => x.1.push(texte),
                        None => par.push((l.3, vec![texte])),
                    }
                }
                par.into_iter()
                    .map(|(u, v)| {
                        format!(
                            "{} : {}",
                            noms_parents
                                .get(&u)
                                .cloned()
                                .unwrap_or_else(|| "Parent".into()),
                            v.join(", ")
                        )
                    })
                    .collect()
            };
            let visibles = tous.iter().filter(|i| {
                !caches.contains(&i.eleve_id)
                    && (admin
                        || (famille && enfants.contains(&i.eleve_id))
                        || mes.contains(&i.classe_id))
            });
            let mut eleves: Vec<EleveRepDto> = visibles
                .map(|i| {
                    let s = notes.get(&i.eleve_id);
                    // Camarades désignables : ceux de la classe ; la direction voit tout le niveau. La famille n'a
                    // que le prénom et l'initiale.
                    let camarades = tous
                        .iter()
                        .filter(|x| {
                            !admin
                                && x.eleve_id != i.eleve_id
                                && x.classe_id == i.classe_id
                                && !caches.contains(&x.eleve_id)
                        })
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
                        sexe: if famille {
                            String::new()
                        } else {
                            i.sexe.clone()
                        },
                        niveau: if famille {
                            None
                        } else {
                            s.and_then(|s| s.niveau)
                        },
                        separer: if famille {
                            vec![]
                        } else {
                            du_genre(i.eleve_id, "separer")
                        },
                        avec: if famille {
                            du_genre(i.eleve_id, "avec")
                        } else {
                            vec![]
                        },
                        eviter: if famille {
                            du_genre(i.eleve_id, "eviter")
                        } else {
                            vec![]
                        },
                        souhaits_familles: if admin { souhaits(i.eleve_id) } else { vec![] },
                        classe_id: if admin {
                            s.and_then(|s| s.classe_id)
                        } else {
                            None
                        },
                        fige: admin && s.is_some_and(|s| s.fige),
                        camarades,
                    }
                })
                .collect();
            eleves.sort_by(|a, b| (&a.classe_origine, &a.nom).cmp(&(&b.classe_origine, &b.nom)));
            let (bilan, alertes) = if admin {
                bilan(&arrivees, &tous, &notes, &tous_liens, &caches)
            } else {
                (vec![], vec![])
            };
            let date_requise = admin && annee_commencee(&mut tx, etab, id).await?;
            vues.push(CampagneRepDto {
                masques: if famille {
                    0
                } else {
                    tous.iter()
                        .filter(|i| {
                            caches.contains(&i.eleve_id) && (admin || mes.contains(&i.classe_id))
                        })
                        .count()
                },
                date_requise,
                annuaire: if admin {
                    tous.iter()
                        .filter(|x| !caches.contains(&x.eleve_id))
                        .map(|x| CamaradeDto {
                            eleve_id: x.eleve_id,
                            nom: format!("{} {} ({})", x.nom, x.prenom, x.classe),
                        })
                        .collect()
                } else {
                    vec![]
                },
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
        Ok(EcranRepDto {
            administre: admin,
            famille,
            campagnes: vues,
            classes,
        })
    }

    pub async fn enregistrer_repartition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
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
            return Err(refus(
                "une classe ne peut pas être à la fois de départ et d'arrivée",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let cible = id.unwrap_or_else(Uuid::new_v4);
        if let Some(c) = id {
            // Publication interrompue : seule sortie, revenir en « close » pour corriger puis republier.
            // (Une publication en cours tient la ligne verrouillée : on attend ici qu'elle finisse.)
            match verrouiller(&mut tx, etab, c).await?.0.as_str() {
                "publiee" => return Err(refus("campagne déjà publiée")),
                "publication" if b.etat != "close" => {
                    return Err(refus("publication interrompue : relancez-la ou repassez la campagne en « Saisie close »"))
                }
                _ => {}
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
        // Une classe d'arrivée retirée emporte les placements qui la visaient : personne n'y sera inscrit.
        sqlx::query(
            "UPDATE ent_rep_eleve e SET classe_id = NULL, fige = FALSE, modifie_le = now()
              WHERE e.etablissement_id = $1 AND e.campagne_id = $2 AND e.classe_id IS NOT NULL AND NOT EXISTS (
                    SELECT 1 FROM ent_rep_classe r WHERE r.etablissement_id = $1 AND r.campagne_id = $2
                       AND r.classe_id = e.classe_id AND r.sens = 'arrivee')",
        )
        .bind(etab)
        .bind(cible)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tracer(
            &mut tx,
            etab,
            acteur,
            "repartition",
            cible,
            None,
            "campagne",
            &b.etat,
        )
        .await?;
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
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (etat, _) = verrouiller(&mut tx, etab, campagne).await?;
        let tous = inscrits(&mut tx, etab, campagne).await?;
        let moi = tous.iter().find(|i| i.eleve_id == eleve).cloned();
        let permis = administre(role)
            || match &moi {
                Some(i) => mes_classes(&mut tx, etab, acteur, campagne)
                    .await?
                    .contains(&i.classe_id),
                None => false,
            };
        if !permis {
            return Err(EntDbError::Forbidden);
        }
        let moi = moi.ok_or_else(introuvable)?;
        if figee(&etat) || (!administre(role) && etat != "saisie") {
            return Err(refus("la saisie est fermée"));
        }
        let ids: Vec<Uuid> = tous.iter().map(|i| i.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let camarades: HashSet<Uuid> = tous
            .iter()
            .filter(|i| {
                (administre(role) || i.classe_id == moi.classe_id) && !caches.contains(&i.eleve_id)
            })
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
        // Une séparation posée par la direction avec un élève d'une autre classe reste en place : le professeur
        // principal peut la renvoyer avec son avis sans être refusé.
        let hors: HashSet<Uuid> = liens(&mut tx, etab, campagne)
            .await?
            .into_iter()
            .filter(|l| l.0 == eleve && l.2 == "separer" && !camarades.contains(&l.1))
            .map(|l| l.1)
            .collect();
        let demandes: Vec<Uuid> = b
            .separer
            .iter()
            .copied()
            .filter(|x| !hors.contains(x))
            .collect();
        poser_liens(
            &mut tx, etab, acteur, campagne, eleve, "separer", &demandes, &camarades,
        )
        .await?;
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
            return Err(refus(
                "un même camarade ne peut pas être dans les deux listes",
            ));
        }
        let tous = inscrits(&mut tx, etab, campagne).await?;
        let classe = tous
            .iter()
            .find(|i| i.eleve_id == eleve)
            .map(|i| i.classe_id)
            .ok_or_else(introuvable)?;
        let ids: Vec<Uuid> = tous.iter().map(|i| i.eleve_id).collect();
        let proteges = confidentiels(&mut tx, etab, &ids).await?;
        let camarades: HashSet<Uuid> = tous
            .iter()
            .filter(|i| i.classe_id == classe && !proteges.contains(&i.eleve_id))
            .map(|i| i.eleve_id)
            .collect();
        poser_liens(
            &mut tx, etab, acteur, campagne, eleve, "avec", &b.avec, &camarades,
        )
        .await?;
        poser_liens(
            &mut tx, etab, acteur, campagne, eleve, "eviter", &b.eviter, &camarades,
        )
        .await?;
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
        let (etat, _) = verrouiller(&mut tx, etab, campagne).await?;
        if etat != "saisie" {
            return Err(refus("la saisie est fermée"));
        }
        if !administre(role)
            && !mes_classes(&mut tx, etab, acteur, campagne)
                .await?
                .contains(&classe)
        {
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
    pub async fn calculer_repartition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<(), EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if figee(&verrouiller(&mut tx, etab, campagne).await?.0) {
            return Err(refus("campagne publiée ou en cours de publication"));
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
            return Err(refus(
                "choisissez des classes de départ avec des élèves, et des classes d'arrivée",
            ));
        }
        if arrivees.iter().map(|a| a.1 as usize).sum::<usize>() < tous.len() {
            return Err(refus("les classes d'arrivée n'ont pas assez de places"));
        }
        let notes = saisies(&mut tx, etab, campagne).await?;
        let index: HashMap<Uuid, usize> = tous
            .iter()
            .enumerate()
            .map(|(i, e)| (e.eleve_id, i))
            .collect();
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
            .filter_map(|(a, b, genre, _)| {
                let cout = match genre.as_str() {
                    "separer" => COUT_SEPARER,
                    "eviter" => COUT_EVITER,
                    _ => COUT_AVEC,
                };
                Some((*index.get(&a)?, *index.get(&b)?, cout))
            })
            .collect();
        let capacites: Vec<i16> = arrivees.iter().map(|a| a.1).collect();
        // Calcul pur, potentiellement long : hors du fil asynchrone.
        let (eleves, affectation) = tokio::task::spawn_blocking(move || {
            let a = repartir(&eleves, &capacites, &paires);
            (eleves, a)
        })
        .await
        .map_err(|_| refus("le calcul a échoué : relancez-le"))?;
        for (e, c) in eleves.iter().zip(affectation) {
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
        tracer(
            &mut tx,
            etab,
            acteur,
            "repartition",
            campagne,
            None,
            "calcul",
            "",
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Place un élève à la main (le calcul ne le déplacera plus), ou le rend au calcul.
    pub async fn placer_repartition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
        classe: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if figee(&verrouiller(&mut tx, etab, campagne).await?.0) {
            return Err(refus("campagne publiée ou en cours de publication"));
        }
        if !inscrits(&mut tx, etab, campagne)
            .await?
            .iter()
            .any(|i| i.eleve_id == eleve)
        {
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
        let action = if classe.is_some() {
            "placement_a_la_main"
        } else {
            "rendu_au_calcul"
        };
        tracer(
            &mut tx,
            etab,
            acteur,
            "repartition",
            campagne,
            Some(eleve),
            action,
            &classe.map(|c| c.to_string()).unwrap_or_default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Inscrit chaque élève dans sa classe d'arrivée au registre. La campagne passe « en publication » (plus aucun
    /// changement) et sa ligne reste verrouillée pendant les affectations : une seconde publication attend. En cas
    /// d'échec en route, elle reste « en publication » et se relance.
    pub async fn publier_repartition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        confirmer: bool,
        date: Option<NaiveDate>,
    ) -> Result<usize, EntDbError> {
        if !administre(role) {
            return Err(EntDbError::Forbidden);
        }
        if !confirmer {
            return Err(refus(
                "confirmez la publication : les élèves changent de classe au registre",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (etat, _) = verrouiller(&mut tx, etab, campagne).await?;
        if etat == "publiee" {
            return Err(refus("campagne déjà publiée"));
        }
        if date.is_none() && annee_commencee(&mut tx, etab, campagne).await? {
            return Err(refus(
                "l'année d'arrivée est commencée : indiquez le jour du changement de classe",
            ));
        }
        // En reprise, il peut ne rester personne à affecter.
        if a_publier(&mut tx, etab, campagne).await?.is_empty() && etat != "publication" {
            return Err(refus("aucun élève dans les classes de départ"));
        }
        sqlx::query("UPDATE ent_rep_campagne SET etat = 'publication', modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(campagne)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tracer(
            &mut tx,
            etab,
            acteur,
            "repartition",
            campagne,
            None,
            "publication_lancee",
            "",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if verrouiller(&mut tx, etab, campagne).await?.0 != "publication" {
            return Err(refus("la campagne a changé entre-temps : rouvrez l'écran"));
        }
        // Relu sous verrou : la liste a pu changer depuis le premier contrôle.
        let places = a_publier(&mut tx, etab, campagne).await?;
        for (eleve, classe) in &places {
            self.referentiel_affecter_eleve_classe(role, etab, *classe, *eleve, date)
                .await?;
            // Transaction courte : la trace reste même si une affectation suivante échoue.
            let mut trace = TenantTx::begin(self.pool(), etab).await?;
            tracer(
                &mut trace,
                etab,
                acteur,
                "repartition",
                campagne,
                Some(*eleve),
                "publication",
                &classe.to_string(),
            )
            .await?;
            trace.commit().await.map_err(db)?;
        }
        // Les demandes de séparation et les souhaits n'ont plus d'usage une fois les classes faites : effacés.
        sqlx::query("DELETE FROM ent_rep_lien WHERE etablissement_id = $1 AND campagne_id = $2")
            .bind(etab)
            .bind(campagne)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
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

/// Élèves restant à affecter et leur classe ; refus si l'un d'eux n'en a pas.
async fn a_publier(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<(Uuid, Uuid)>, EntDbError> {
    let tous = inscrits(conn, etab, campagne).await?;
    let notes = saisies(conn, etab, campagne).await?;
    let places: Vec<(Uuid, Uuid)> = tous
        .iter()
        .filter_map(|i| Some((i.eleve_id, notes.get(&i.eleve_id)?.classe_id?)))
        .collect();
    if places.len() < tous.len() {
        return Err(refus(
            "tous les élèves n'ont pas de classe : lancez le calcul",
        ));
    }
    Ok(places)
}

/// Effectifs et équilibre de chaque classe d'arrivée, et ce qui n'est pas respecté.
fn bilan(
    arrivees: &[ClasseRepDto],
    tous: &[Inscrit],
    notes: &HashMap<Uuid, Saisie>,
    liens: &[(Uuid, Uuid, String, Uuid)],
    caches: &HashSet<Uuid>,
) -> (Vec<BilanClasseDto>, Vec<String>) {
    let classe_de = |e: Uuid| notes.get(&e).and_then(|s| s.classe_id);
    let nom = |e: Uuid| {
        tous.iter()
            .find(|i| i.eleve_id == e)
            .map(|i| format!("{} {}", i.nom, i.prenom))
    };
    let bilans = arrivees
        .iter()
        .map(|c| {
            let dedans: Vec<&Inscrit> = tous
                .iter()
                .filter(|i| classe_de(i.eleve_id) == Some(c.classe_id))
                .collect();
            let niveaux: Vec<i16> = dedans
                .iter()
                .filter_map(|i| notes.get(&i.eleve_id)?.niveau)
                .collect();
            BilanClasseDto {
                classe_id: c.classe_id,
                code: c.code.clone(),
                effectif: dedans.len(),
                capacite: c.capacite,
                filles: dedans.iter().filter(|i| i.sexe == "F").count(),
                garcons: dedans.iter().filter(|i| i.sexe == "M").count(),
                niveau_moyen: (!niveaux.is_empty()).then(|| {
                    niveaux.iter().map(|n| f32::from(*n)).sum::<f32>() / niveaux.len() as f32
                }),
            }
        })
        .collect();
    let mut alertes: Vec<String> = liens
        .iter()
        .filter(|l| !caches.contains(&l.0) && !caches.contains(&l.1))
        .filter_map(|(a, b, genre, _)| {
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
    alertes.sort();
    alertes.dedup();
    (bilans, alertes)
}
