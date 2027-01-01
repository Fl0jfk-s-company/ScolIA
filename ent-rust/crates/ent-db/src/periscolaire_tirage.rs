//! Socle 43, PS7 : quand les demandes dépassent les places, attribution par priorités puis tirage au sort. L'ordre est
//! une fonction pure de (graine, inscription, groupe de priorité) : il se rejoue à l'identique, sans horloge ni
//! générateur d'état. La trace (graine, rangs) est figée en base.

use ent_auth::Action;
use ent_types::periscolaire_regles::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::periscolaire::{activite_tx, journal_tx, libelles_eleves_tx, placer_tx, LigneActivite};
use crate::periscolaire_regles::{attribution_effective_tx, reglage_tx};
use crate::personnels::{conflit, db, ecriture, introuvable};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Ordre d'un tirage : groupe de priorité croissant (0 = le plus prioritaire), puis empreinte de la graine et de
/// l'identifiant, puis identifiant. L'ordre d'entrée des candidats n'influe pas.
pub(crate) fn ordonner(candidats: &[(Uuid, i16)], graine: i64) -> Vec<(Uuid, i16)> {
    let mut v: Vec<([u8; 32], Uuid, i16)> = candidats
        .iter()
        .map(|(id, groupe)| {
            let mut h = Sha256::new();
            h.update(graine.to_be_bytes());
            h.update(id.as_bytes());
            (h.finalize().into(), *id, *groupe)
        })
        .collect();
    v.sort_by_key(|a| (a.2, a.0, a.1));
    v.into_iter().map(|(_, id, g)| (id, g)).collect()
}

/// Graine d'un tirage : l'empreinte de l'activité, des demandes, de leurs priorités et des places libres. Elle ne se
/// choisit pas (refaire l'aperçu donne le même ordre) et change dès qu'une demande change.
pub(crate) fn graine_de(activite: Uuid, candidats: &[(Uuid, i16)], libres: i64) -> i64 {
    let mut v = candidats.to_vec();
    v.sort_unstable();
    let mut h = Sha256::new();
    h.update(activite.as_bytes());
    h.update(libres.to_be_bytes());
    for (id, groupe) in v {
        h.update(id.as_bytes());
        h.update(groupe.to_be_bytes());
    }
    let e: [u8; 32] = h.finalize().into();
    i64::from_be_bytes([e[0], e[1], e[2], e[3], e[4], e[5], e[6], e[7]]) & i64::MAX
}

/// Groupe de priorité : un bit par priorité réglée, la première pesant le plus ; 0 quand toutes sont remplies.
pub(crate) fn groupe_priorite(remplies: &[bool]) -> i16 {
    remplies
        .iter()
        .take(14)
        .fold(0, |g, ok| (g << 1) | i16::from(!*ok))
}

async fn candidats_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    a: &LigneActivite,
    priorites: &[String],
) -> Result<Vec<(Uuid, Uuid, i16)>, EntDbError> {
    let l: Vec<(Uuid, Uuid, bool, bool)> = sqlx::query_as(
        "SELECT i.id, i.eleve_id,
                EXISTS (SELECT 1 FROM ent_per_activite n
                          JOIN ent_per_inscription p ON p.etablissement_id = n.etablissement_id AND p.activite_id = n.reconduite_de
                         WHERE n.etablissement_id = $1 AND n.id = $2 AND p.eleve_id = i.eleve_id
                           AND (p.etat = 'inscrit' OR p.retire_motif = 'fin_activite')),
                NOT EXISTS (SELECT 1 FROM ent_per_inscription o
                              JOIN ent_per_activite x ON x.etablissement_id = o.etablissement_id AND x.id = o.activite_id
                             WHERE o.etablissement_id = $1 AND o.eleve_id = i.eleve_id AND o.activite_id <> $2
                               AND o.etat = 'inscrit' AND x.du <= $4 AND x.au >= $3)
           FROM ent_per_inscription i
          WHERE i.etablissement_id = $1 AND i.activite_id = $2 AND i.etat = 'attente'
          ORDER BY i.id",
    )
    .bind(etab).bind(a.id).bind(a.du).bind(a.au).fetch_all(conn).await.map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, eleve, reconduit, sans_autre)| {
            let remplies: Vec<bool> = priorites
                .iter()
                .map(|p| {
                    if p == "reconduit" {
                        reconduit
                    } else {
                        sans_autre
                    }
                })
                .collect();
            (id, eleve, groupe_priorite(&remplies))
        })
        .collect())
}

async fn inscrits_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar("SELECT count(*) FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'inscrit'")
        .bind(etab).bind(activite).fetch_one(conn).await.map_err(db)
}

impl PgEnt {
    /// Aperçu (`apercu`, rien n'est écrit) ou tirage. La graine se calcule des demandes ([`graine_de`]) : la
    /// confirmation renvoie celle de l'aperçu, et elle est refusée si les demandes ou les places ont changé depuis.
    pub async fn attribuer_places_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite: Uuid,
        b: &AttributionBody,
    ) -> Result<AttributionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_tx(&mut tx, etab, activite, true).await?;
        if a.etat != "ouverte" && a.etat != "close" {
            return Err(conflit(
                "Le tirage se fait sur une activité ouverte ou close.",
            ));
        }
        let (mode, faite) = attribution_effective_tx(&mut tx, etab, activite).await?;
        if mode != "tirage" {
            return Err(conflit(
                "Cette activité attribue ses places dans l'ordre d'arrivée.",
            ));
        }
        if faite {
            return Err(conflit("Le tirage de cette activité a déjà eu lieu."));
        }
        let priorites = reglage_tx(&mut tx, etab).await?.priorites;
        let candidats = candidats_tx(&mut tx, etab, &a, &priorites).await?;
        if candidats.is_empty() {
            return Err(conflit("Aucune demande en attente."));
        }
        let libres = match a.places {
            Some(p) => (i64::from(p)
                - i64::from(crate::periscolaire_places::reservees_tx(&mut tx, etab, activite).await?)
                - crate::periscolaire_places::places_prises_tx(&mut tx, etab, activite).await?)
            .max(0),
            None => candidats.len() as i64,
        };
        let tires: Vec<(Uuid, i16)> = candidats.iter().map(|c| (c.0, c.2)).collect();
        let graine = graine_de(activite, &tires, libres);
        if !b.apercu && b.graine != Some(graine) {
            return Err(conflit(
                "Les demandes ou les places ont changé depuis l'aperçu : refaites-le avant d'attribuer.",
            ));
        }
        let ordre = ordonner(&tires, graine);
        let eleve_de = |id: Uuid| {
            candidats
                .iter()
                .find(|c| c.0 == id)
                .map(|c| c.1)
                .unwrap_or_default()
        };
        let noms = libelles_eleves_tx(
            &mut tx,
            etab,
            &candidats.iter().map(|c| c.1).collect::<Vec<_>>(),
        )
        .await?;
        let mut rangs: Vec<RangTirageDto> = ordre
            .iter()
            .enumerate()
            .map(|(i, (id, groupe))| RangTirageDto {
                inscription_id: *id,
                eleve_id: eleve_de(*id),
                eleve_libelle: noms.get(&eleve_de(*id)).cloned().unwrap_or_default(),
                rang: i as i32 + 1,
                groupe_priorite: *groupe,
                retenu: (i as i64) < libres,
            })
            .collect();
        if b.apercu {
            return Ok(AttributionDto {
                activite_id: activite,
                graine,
                priorites,
                applique: false,
                rejeu_conforme: true,
                rangs,
            });
        }
        sqlx::query("UPDATE ent_per_activite SET attribuee_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(activite).execute(&mut *tx).await.map_err(ecriture)?;
        let tirage = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_per_tirage (id, etablissement_id, activite_id, graine, priorites, places, candidats, fait_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
            .bind(tirage).bind(etab).bind(activite).bind(graine).bind(&priorites).bind(a.places).bind(candidats.len() as i32).bind(actor)
            .execute(&mut *tx).await.map_err(ecriture)?;
        // Dans l'ordre du tirage : on place tant qu'il reste une place (un accord manquant laisse la place au suivant),
        // les autres prennent leur rang de liste d'attente.
        let mut attente = 0;
        for r in &mut rangs {
            let reste = match a.places {
                Some(p) => inscrits_tx(&mut tx, etab, activite).await? < i64::from(p),
                None => true,
            };
            r.retenu = false;
            if reste {
                r.retenu = placer_tx(self, &mut tx, etab, &a, r.inscription_id, r.eleve_id).await?
                    == "inscrit";
            } else {
                attente += 1;
                sqlx::query("UPDATE ent_per_inscription SET rang_attente = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(r.inscription_id).bind(attente).execute(&mut *tx).await.map_err(ecriture)?;
            }
            sqlx::query("INSERT INTO ent_per_tirage_rang (id, etablissement_id, tirage_id, inscription_id, rang, groupe_priorite, retenu) VALUES ($1, $2, $3, $4, $5, $6, $7)")
                .bind(Uuid::new_v4()).bind(etab).bind(tirage).bind(r.inscription_id).bind(r.rang).bind(r.groupe_priorite).bind(r.retenu)
                .execute(&mut *tx).await.map_err(ecriture)?;
            let (kind, titre, corps) = if r.retenu {
                (
                    "periscolaire.place_attribuee",
                    "Place attribuée",
                    format!(
                        "Votre enfant est inscrit à l'activité « {} » après le tirage au sort.",
                        a.libelle
                    ),
                )
            } else {
                ("periscolaire.tirage_non_retenu", "Liste d'attente", format!("Activité « {} » : la demande de votre enfant n'a pas été retenue au tirage ; elle reste suivie.", a.libelle))
            };
            crate::periscolaire_suites::prevenir_familles_tx(
                &mut tx,
                etab,
                &[r.eleve_id],
                r.inscription_id,
                kind,
                titre,
                &corps,
            )
            .await?;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_tirage",
            "Tirage au sort des places",
            json!({ "activite_id": activite, "graine": graine, "candidats": rangs.len() }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AttributionDto {
            activite_id: activite,
            graine,
            priorites,
            applique: true,
            rejeu_conforme: true,
            rangs,
        })
    }

    /// Relit la trace d'un tirage et le rejoue avec sa graine.
    pub async fn tirage_activite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite: Uuid,
    ) -> Result<AttributionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (tirage, graine, priorites): (Uuid, i64, Vec<String>) = sqlx::query_as(
            "SELECT id, graine, priorites FROM ent_per_tirage WHERE etablissement_id = $1 AND activite_id = $2",
        )
        .bind(etab).bind(activite).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let l: Vec<(Uuid, Uuid, i32, i16, bool)> = sqlx::query_as(
            "SELECT r.inscription_id, i.eleve_id, r.rang, r.groupe_priorite, r.retenu
               FROM ent_per_tirage_rang r JOIN ent_per_inscription i ON i.etablissement_id = r.etablissement_id AND i.id = r.inscription_id
              WHERE r.etablissement_id = $1 AND r.tirage_id = $2 ORDER BY r.rang",
        )
        .bind(etab).bind(tirage).fetch_all(&mut *tx).await.map_err(db)?;
        let rejeu = ordonner(&l.iter().map(|x| (x.0, x.3)).collect::<Vec<_>>(), graine);
        let rejeu_conforme = rejeu.iter().map(|x| x.0).eq(l.iter().map(|x| x.0));
        let noms =
            libelles_eleves_tx(&mut tx, etab, &l.iter().map(|x| x.1).collect::<Vec<_>>()).await?;
        let rangs = l
            .into_iter()
            .map(
                |(inscription_id, eleve_id, rang, groupe_priorite, retenu)| RangTirageDto {
                    inscription_id,
                    eleve_id,
                    eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
                    rang,
                    groupe_priorite,
                    retenu,
                },
            )
            .collect();
        Ok(AttributionDto {
            activite_id: activite,
            graine,
            priorites,
            applique: true,
            rejeu_conforme,
            rangs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: u128) -> Vec<(Uuid, i16)> {
        (1..=n).map(|i| (Uuid::from_u128(i), 0)).collect()
    }

    #[test]
    fn meme_graine_meme_ordre_quel_que_soit_l_ordre_d_entree() {
        let c = ids(20);
        let mut envers = c.clone();
        envers.reverse();
        assert_eq!(ordonner(&c, 42), ordonner(&envers, 42));
        assert_ne!(ordonner(&c, 42), ordonner(&c, 43));
    }

    #[test]
    fn la_graine_depend_des_seules_demandes() {
        let c = ids(5);
        let mut envers = c.clone();
        envers.reverse();
        let a = Uuid::from_u128(99);
        assert_eq!(graine_de(a, &c, 2), graine_de(a, &envers, 2));
        assert_ne!(graine_de(a, &c, 2), graine_de(a, &c[1..], 2));
        assert_ne!(graine_de(a, &c, 2), graine_de(a, &c, 3));
        assert!(graine_de(a, &c, 2) >= 0);
    }

    #[test]
    fn la_priorite_passe_avant_le_sort() {
        let mut c = ids(10);
        c[7].1 = 0;
        for (i, x) in c.iter_mut().enumerate() {
            if i != 7 {
                x.1 = 1;
            }
        }
        for graine in 0..20 {
            assert_eq!(ordonner(&c, graine)[0].0, c[7].0);
        }
    }

    #[test]
    fn groupes_de_priorite() {
        assert_eq!(groupe_priorite(&[]), 0);
        assert_eq!(groupe_priorite(&[true, true]), 0);
        assert_eq!(groupe_priorite(&[true, false]), 1);
        assert_eq!(groupe_priorite(&[false, true]), 2);
    }
}
