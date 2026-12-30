//! Socle 43, lots P1 à P3 et T1 : inscription et calendrier côté famille (P1), appel dans l'assiduité (P2), mise en
//! facturation et attestation de présence (P3), avis de transport (T1). Le cœur (places, liste d'attente,
//! autorisation) reste celui de `periscolaire.rs` ; ici seulement le contrôle du lien familial, les ponts vers les
//! socles 8, 12 et 24, et des lectures.

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::periscolaire::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::internat_sorties::remise_autorisee_tx;
use crate::periscolaire::{
    activite_tx, dto_activite_tx, journal_tx, libelles_eleves_tx, seance_dto_tx, LigneActivite,
    COLS_ACTIVITE,
};
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Notifie (dans l'ENT) les responsables légaux des élèves donnés ; idempotent par (événement, compte, nature).
/// Aucun nom d'élève dans le texte : la notification porte l'élève par son identifiant.
pub(crate) async fn prevenir_familles_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
    source: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
) -> Result<i64, EntDbError> {
    let mut n = 0;
    for eleve in eleves {
        let users: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT user_id FROM ent_eleve_lien_rubrique
              WHERE rubrique = 'activites' AND NOT restreint AND etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale AND user_id IS NOT NULL",
        )
        .bind(etab).bind(eleve).fetch_all(&mut *conn).await.map_err(db)?;
        for (user,) in users {
            let r = sqlx::query(
                "INSERT INTO ent_notification (id, etablissement_id, destinataire_user_id, eleve_id, kind, titre, corps, source_event_id)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING",
            )
            .bind(Uuid::new_v4()).bind(etab).bind(user).bind(eleve).bind(kind).bind(titre).bind(corps).bind(source)
            .execute(&mut *conn).await.map_err(db)?;
            n += r.rows_affected() as i64;
        }
    }
    Ok(n)
}

/// Les enfants sous l'autorité du compte (autorité parentale, aucune interdiction en cours : D-342), triés par libellé.
async fn enfants_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    let ids: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT eleve_id FROM ent_eleve_lien_rubrique WHERE rubrique = 'activites' AND NOT restreint AND etablissement_id = $1 AND user_id = $2 AND autorite_parentale",
    )
    .bind(etab).bind(user).fetch_all(&mut *conn).await.map_err(db)?;
    let ids: Vec<Uuid> = ids.into_iter().map(|x| x.0).collect();
    let noms = libelles_eleves_tx(conn, etab, &ids).await?;
    let mut v: Vec<(Uuid, String)> = ids
        .into_iter()
        .map(|i| (i, noms.get(&i).cloned().unwrap_or_default()))
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    Ok(v)
}

async fn exiger_enfant_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique WHERE rubrique = 'activites' AND NOT restreint AND etablissement_id = $1 AND user_id = $2 AND eleve_id = $3 AND autorite_parentale)",
    )
    .bind(etab).bind(user).bind(eleve).fetch_one(conn).await.map_err(db)?;
    // 404 uniforme : on ne révèle pas l'existence d'un élève qui n'est pas le sien.
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

impl PgEnt {
    // ---- P1 : la famille -----------------------------------------------------------------------------------------

    /// Activités ouvertes (ou déjà suivies) pour chaque enfant sous l'autorité du compte.
    pub async fn activites_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<ActiviteFamilleDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let enfants = enfants_tx(&mut tx, etab, actor).await?;
        let acts: Vec<LigneActivite> = sqlx::query_as(&format!(
            "SELECT {COLS_ACTIVITE} FROM ent_per_activite WHERE etablissement_id = $1 AND etat IN ('ouverte', 'close') ORDER BY libelle"
        ))
        .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let mut dtos = Vec::new();
        for a in acts {
            dtos.push(dto_activite_tx(&mut tx, etab, a).await?);
        }
        let mut out = Vec::new();
        for (eleve, libelle) in enfants {
            let insc: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
                "SELECT id, activite_id, etat FROM ent_per_inscription WHERE etablissement_id = $1 AND eleve_id = $2 AND etat <> 'retire'",
            )
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
            for a in &dtos {
                let mienne = insc.iter().find(|(_, act, _)| *act == a.id);
                // Une activité close n'est montrée que si l'enfant la suit.
                if a.etat == "close" && mienne.is_none() {
                    continue;
                }
                // Critères d'accès : on ne propose pas à un enfant une activité qui ne lui est pas ouverte.
                if mienne.is_none()
                    && crate::periscolaire_regles::critere_manquant_tx(
                        &mut tx,
                        etab,
                        a.id,
                        eleve,
                        jour.max(a.du),
                    )
                    .await?
                    .is_some()
                {
                    continue;
                }
                out.push(ActiviteFamilleDto {
                    eleve_id: eleve,
                    eleve_libelle: libelle.clone(),
                    activite: a.clone(),
                    inscription_id: mienne.map(|m| m.0),
                    inscription_etat: mienne.map(|m| m.2.clone()),
                });
            }
        }
        Ok(out)
    }

    /// Le responsable demande l'inscription de son enfant : la demande vaut autorisation (R-PS3), la place est
    /// attribuée ou la liste d'attente rejointe par le cœur commun.
    pub async fn demander_inscription_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        activite_id: Uuid,
        b: &DemandeInscriptionBody,
    ) -> Result<InscriptionDto, EntDbError> {
        let jour = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            exiger_enfant_tx(&mut tx, etab, actor, b.eleve_id).await?;
            aujourdhui_tx(&mut tx, etab).await?
        };
        // Une demande en attente d'autorisation (reconduction, pièce manquante) est confirmée plutôt que dupliquée.
        let en_attente: Option<(Uuid,)> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_as("SELECT id FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 AND etat = 'attente_autorisation'")
                .bind(etab).bind(activite_id).bind(b.eleve_id).fetch_optional(&mut *tx).await.map_err(db)?
        };
        if let Some((id,)) = en_attente {
            let corps = AutoriserBody {
                autorisee_le: jour,
                autorisation_source: "famille".to_string(),
            };
            return self.autoriser_interne(etab, actor, id, &corps).await;
        }
        let corps = InscrireBody {
            eleve_id: b.eleve_id,
            autorisee_le: Some(jour),
            autorisation_source: Some("famille".to_string()),
        };
        self.inscrire_interne(etab, actor, activite_id, &corps)
            .await
    }

    /// Le responsable retire son enfant (motif « famille »).
    pub async fn retirer_inscription_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        inscription_id: Uuid,
    ) -> Result<InscriptionDto, EntDbError> {
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let e: Option<(Uuid,)> = sqlx::query_as(
                "SELECT eleve_id FROM ent_per_inscription WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(inscription_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let (e,) = e.ok_or_else(introuvable)?;
            exiger_enfant_tx(&mut tx, etab, actor, e).await?;
        }
        self.retirer_interne(
            etab,
            actor,
            inscription_id,
            &RetirerBody {
                motif: "famille".to_string(),
            },
        )
        .await
    }

    /// Calendrier des 30 prochains jours des activités suivies par les enfants (séances prévues ou annulées).
    pub async fn calendrier_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<SeanceFamilleDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let enfants = enfants_tx(&mut tx, etab, actor).await?;
        let mut out = Vec::new();
        for (eleve, libelle) in enfants {
            let l: Vec<(String, NaiveDate, chrono::NaiveTime, chrono::NaiveTime, String, Uuid, bool)> = sqlx::query_as(
                "SELECT a.libelle, s.jour, a.heure_debut, a.heure_fin, s.etat, s.id,
                        EXISTS (SELECT 1 FROM ent_per_ponctuel p WHERE p.etablissement_id = s.etablissement_id AND p.seance_id = s.id
                                   AND p.eleve_id = i.eleve_id AND p.sens = 'absent' AND p.annule_le IS NULL)
                   FROM ent_per_inscription i
                   JOIN ent_per_activite a ON a.etablissement_id = i.etablissement_id AND a.id = i.activite_id
                   JOIN ent_per_seance s ON s.etablissement_id = a.etablissement_id AND s.activite_id = a.id
                  WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.etat = 'inscrit'
                    AND s.jour >= $3 AND s.jour <= $4 AND s.etat IN ('prevue', 'annulee')
                    AND (i.jours_presence IS NULL OR EXTRACT(ISODOW FROM s.jour)::smallint = ANY(i.jours_presence))
                  ORDER BY s.jour, a.heure_debut",
            )
            .bind(etab).bind(eleve).bind(jour).bind(jour + Duration::days(30)).fetch_all(&mut *tx).await.map_err(db)?;
            out.extend(l.into_iter().map(
                |(
                    activite_libelle,
                    jour,
                    heure_debut,
                    heure_fin,
                    etat,
                    seance_id,
                    absent_annonce,
                )| SeanceFamilleDto {
                    eleve_id: eleve,
                    eleve_libelle: libelle.clone(),
                    activite_libelle,
                    jour,
                    heure_debut,
                    heure_fin,
                    etat,
                    seance_id,
                    absent_annonce,
                },
            ));
        }
        out.sort_by(|a, b| {
            (a.jour, a.heure_debut, &a.eleve_libelle).cmp(&(
                b.jour,
                b.heure_debut,
                &b.eleve_libelle,
            ))
        });
        Ok(out)
    }

    /// PSC-149 / PSC-241 : la famille annonce que son enfant ne viendra pas à une séance (ou retire l'annonce),
    /// jusqu'au début de la séance.
    pub async fn absence_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        seance_id: Uuid,
        b: &AbsenceFamilleBody,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_enfant_tx(&mut tx, etab, actor, b.eleve_id).await?;
        let ligne: Option<(String, bool)> = sqlx::query_as(
            "SELECT s.etat, (s.jour + a.heure_debut) > (now() AT TIME ZONE ent_internat_fuseau($1))
               FROM ent_per_seance s
               JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id
               JOIN ent_per_inscription i ON i.etablissement_id = a.etablissement_id AND i.activite_id = a.id
                    AND i.eleve_id = $3 AND i.etat = 'inscrit'
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .bind(b.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (etat, a_venir) = ligne.ok_or_else(introuvable)?;
        if etat == "annulee" || !a_venir {
            return Err(conflit(
                "La séance a commencé ou est annulée : prévenez l'établissement directement.",
            ));
        }
        sqlx::query("UPDATE ent_per_ponctuel SET annule_le = now(), annule_par = $4 WHERE etablissement_id = $1 AND seance_id = $2 AND eleve_id = $3 AND annule_le IS NULL AND sens = 'absent'")
            .bind(etab).bind(seance_id).bind(b.eleve_id).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        if b.absent {
            sqlx::query("INSERT INTO ent_per_ponctuel (id, etablissement_id, seance_id, eleve_id, sens, saisi_par) VALUES ($1, $2, $3, $4, 'absent', $5)")
                .bind(Uuid::new_v4()).bind(etab).bind(seance_id).bind(b.eleve_id).bind(actor)
                .execute(&mut *tx).await.map_err(ecriture)?;
        }
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "activite_absence_famille",
            "Absence annoncée par la famille",
            serde_json::json!({ "seance_id": seance_id, "absent": b.absent }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ---- P2 : l'appel de l'assiduité -------------------------------------------------------------------------------

    /// Études et accompagnements s'appellent dans le socle 12 (obligation d'assiduité) : ouvre (ou retrouve) l'appel
    /// de la séance avec les inscrits. Les autres natures gardent la présence propre du périscolaire.
    pub async fn ouvrir_appel_assiduite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<OuvertureAppelDto, EntDbError> {
        let (activite_id, etat, jour, appel): (Uuid, String, NaiveDate, Option<Uuid>) = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_as("SELECT activite_id, etat, jour, appel_id FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(seance_id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?
        };
        let a = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let a = activite_tx(&mut tx, etab, activite_id, false).await?;
            self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, Some(seance_id))
                .await?;
            a
        };
        if etat == "annulee" {
            return Err(conflit("Cette séance est annulée."));
        }
        if let Some(ap) = appel {
            return Ok(OuvertureAppelDto {
                appel_id: ap,
                deja_ouvert: true,
            });
        }
        let eleves = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let mut l: Vec<Uuid> = crate::periscolaire_soir::attendus_tx(&mut tx, etab, seance_id)
                .await?
                .into_iter()
                .map(|x| x.eleve_id)
                .collect();
            l.sort_unstable();
            crate::periscolaire_encadrement::exiger_encadrement_tx(&mut tx, etab, seance_id, &l)
                .await?;
            l
        };
        let type_activite = match a.nature.as_str() {
            "etude" => "etude",
            "accompagnement" => "accompagnement",
            _ => {
                return Err(conflit(
                    "Seules les études et les accompagnements s'appellent dans l'assiduité.",
                ))
            }
        };
        if eleves.is_empty() {
            return Err(conflit("Aucun élève n'est attendu à cette séance."));
        }
        let v2 = self
            .ouvrir_appel_activite_verifiee(
                etab,
                actor,
                role,
                crate::assiduite_as2::OuvrirActivite {
                    type_activite: type_activite.to_string(),
                    jour,
                    heure_debut: a.heure_debut,
                    heure_fin: a.heure_fin,
                    libelle: a.libelle.clone(),
                    cle: Some(format!("per:{seance_id}")),
                    eleve_ids: eleves,
                    mode_pointage: None,
                },
            )
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_per_seance SET appel_id = $3 WHERE etablissement_id = $1 AND id = $2 AND appel_id IS NULL")
            .bind(etab).bind(seance_id).bind(v2.id).execute(&mut *tx).await.map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(OuvertureAppelDto {
            appel_id: v2.id,
            deja_ouvert: false,
        })
    }

    // ---- P3 : facturation et attestation ---------------------------------------------------------------------------

    /// Met en facturation (socle 24) les lignes à facturer en attente, au plus une fois chacune (clé `per:<ligne>`).
    /// Un refus (payeur manquant…) laisse la ligne en attente et est rapporté ; rien n'est perdu.
    pub async fn facturer_periscolaire_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &FacturerPeriscolaireBody,
    ) -> Result<ResultatFacturationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let lignes: Vec<(Uuid, Uuid, i32, String, NaiveDate, NaiveDate)> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_as(
                "SELECT f.id, f.eleve_id, f.montant_centimes, a.libelle, a.du, a.au
                   FROM ent_per_a_facturer f JOIN ent_per_activite a ON a.etablissement_id = f.etablissement_id AND a.id = f.activite_id
                  WHERE f.etablissement_id = $1 AND f.consomme_le IS NULL AND f.annule_le IS NULL AND a.etat <> 'annulee' ORDER BY f.cree_le, f.id",
            )
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?
        };
        let (mut facturees, mut deja, mut refusees) = (0, 0, Vec::new());
        for (id, eleve, montant, libelle, du, au) in lignes {
            // La ligne reste verrouillée pendant la facturation (idempotente par `per:<id>`) et n'est consommée
            // qu'après : un arrêt au milieu la laisse en attente, un retrait concurrent attend le verrou.
            let mut verrou = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let libre: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_per_a_facturer WHERE etablissement_id = $1 AND id = $2 AND consomme_le IS NULL AND annule_le IS NULL FOR UPDATE SKIP LOCKED")
                .bind(etab).bind(id).fetch_optional(&mut *verrou).await.map_err(db)?;
            if libre.is_none() {
                continue;
            }
            let corps = ent_types::finances::ConsommationBody {
                source: format!("per:{id}"),
                eleve_id: eleve,
                article_id: b.article_id,
                libelle: format!("Activité périscolaire : {libelle}"),
                quantite: 1,
                montant_unitaire_centimes: montant as i64,
                periode_debut: Some(du),
                periode_fin: Some(au),
            };
            match self
                .facturer_consommation_for_actor(etab, actor, role, &corps)
                .await
            {
                Ok(r) => {
                    sqlx::query("UPDATE ent_per_a_facturer SET consomme_le = now() WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab).bind(id).execute(&mut *verrou).await.map_err(ecriture)?;
                    verrou.commit().await.map_err(db)?;
                    if r.lignes_creees > 0 {
                        facturees += 1
                    } else {
                        deja += 1
                    }
                }
                Err(e) => {
                    verrou.rollback().await.map_err(db)?;
                    let code = match e {
                        EntDbError::ConflitDossier(_) => "payeur_manquant",
                        EntDbError::Domain(domain_eleve::DomainError::NotFound) => "eleve_inconnu",
                        _ => "refusee",
                    };
                    refusees.push(RefusFacturationDto {
                        ligne_id: id,
                        code: code.to_string(),
                    });
                }
            }
        }
        Ok(ResultatFacturationDto {
            facturees,
            deja_presentes: deja,
            refusees,
        })
    }

    /// Les données d'un certificat de présence (PSC-300) : séances tenues et présences par activité, sur une période.
    pub async fn attestation_presence_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<AttestationDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await?;
        if au < du || (au - du).num_days() > 400 {
            return Err(invalide("Période invalide (au plus 400 jours)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let noms = libelles_eleves_tx(&mut tx, etab, &[eleve]).await?;
        let libelle = noms.get(&eleve).cloned().ok_or_else(introuvable)?;
        let l: Vec<(String, String, i64, i64, i64, i64)> = sqlx::query_as(
            // Les présences (inscription retirée comprise) et, quand l'appel est fait dans l'assiduité, ses lignes.
            "SELECT a.libelle, a.nature,
                    count(*) FILTER (WHERE s.etat = 'tenue' OR ap.etat = 'valide'),
                    count(*) FILTER (WHERE p.statut = 'present' OR (ap.etat = 'valide' AND l.etat IN ('present', 'retard'))),
                    count(*) FILTER (WHERE p.statut = 'absent' OR (ap.etat = 'valide' AND l.etat = 'absent')),
                    count(*) FILTER (WHERE p.statut = 'excuse')
               FROM ent_per_seance s
               JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id
          LEFT JOIN ent_per_presence p ON p.etablissement_id = s.etablissement_id AND p.seance_id = s.id AND p.eleve_id = $2
          LEFT JOIN ent_appel ap ON ap.etablissement_id = s.etablissement_id AND ap.id = s.appel_id
          LEFT JOIN ent_appel_ligne l ON l.etablissement_id = ap.etablissement_id AND l.appel_id = ap.id AND l.eleve_id = $2
              WHERE s.etablissement_id = $1 AND s.jour BETWEEN $3 AND $4
                AND (p.id IS NOT NULL OR l.id IS NOT NULL OR EXISTS (
                      SELECT 1 FROM ent_per_inscription i WHERE i.etablissement_id = s.etablissement_id
                         AND i.activite_id = s.activite_id AND i.eleve_id = $2 AND i.etat = 'inscrit'
                         AND (i.jours_presence IS NULL OR EXTRACT(ISODOW FROM s.jour)::smallint = ANY(i.jours_presence))))
           GROUP BY a.id, a.libelle, a.nature ORDER BY a.libelle",
        )
        .bind(etab).bind(eleve).bind(du).bind(au).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(AttestationDto {
            eleve_id: eleve,
            eleve_libelle: libelle,
            du,
            au,
            activites: l
                .into_iter()
                .map(
                    |(activite_libelle, nature, t, p, a, e)| AttestationActiviteDto {
                        activite_libelle,
                        nature,
                        seances_tenues: t as i32,
                        presences: p as i32,
                        absences: a as i32,
                        excuses: e as i32,
                    },
                )
                .collect(),
        })
    }

    // ---- T1 : avis de transport ------------------------------------------------------------------------------------

    /// Prévient les familles des abonnés de la ligne (ligne annulée, retard, grève, intempéries, déviation) : une
    /// notification par compte, un avis par (ligne, jour, nature, arrêt, minutes) — seul un envoi identique est refusé (409).
    pub async fn avis_transport_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne_id: Uuid,
        b: &AvisTransportBody,
    ) -> Result<AvisTransportDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        const NATURES: [&str; 5] = ["annulee", "retard", "greve", "intemperies", "deviation"];
        if !NATURES.contains(&b.nature.as_str()) {
            return Err(invalide("Nature d'avis inconnue."));
        }
        if (b.nature == "retard") != b.retard_minutes.is_some()
            || b.retard_minutes.is_some_and(|m| !(1..=480).contains(&m))
        {
            return Err(invalide(
                "Les minutes de retard (1 à 480) accompagnent un avis de retard, et lui seul.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = aujourdhui_tx(&mut tx, etab).await?;
        let jour = b.jour.unwrap_or(aujourdhui);
        if jour < aujourdhui || jour > aujourdhui + Duration::days(30) {
            return Err(invalide(
                "Le jour d'un avis va d'aujourd'hui à dans 30 jours.",
            ));
        }
        let (libelle,): (String,) = sqlx::query_as(
            "SELECT libelle FROM ent_transport_ligne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(ligne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if let Some(arret) = b.arret_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_transport_arret WHERE etablissement_id = $1 AND ligne_id = $2 AND id = $3)")
                .bind(etab).bind(ligne_id).bind(arret).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let wd = chrono::Datelike::weekday(&jour).number_from_monday() as i16;
        let eleves: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT eleve_id FROM ent_transport_abonnement
              WHERE etablissement_id = $1 AND ligne_id = $2 AND du <= $3 AND (au IS NULL OR au >= $3)
                AND $4 = ANY(jours) AND ($5::uuid IS NULL OR arret_montee_id = $5)",
        )
        .bind(etab).bind(ligne_id).bind(jour).bind(wd).bind(b.arret_id).fetch_all(&mut *tx).await.map_err(db)?;
        let id = Uuid::new_v4();
        let quand = jour.format("%d/%m/%Y");
        let (titre, corps) = match b.nature.as_str() {
            "annulee" => (
                "Ligne de transport annulée",
                format!("La ligne « {libelle} » est annulée le {quand}."),
            ),
            "retard" => (
                "Retard de transport",
                format!(
                    "La ligne « {libelle} » aura environ {} minutes de retard le {quand}.",
                    b.retard_minutes.unwrap_or(0)
                ),
            ),
            "greve" => (
                "Grève : transport perturbé",
                format!("La ligne « {libelle} » est perturbée par une grève le {quand}."),
            ),
            "intemperies" => (
                "Intempéries : transport perturbé",
                format!("La ligne « {libelle} » est perturbée par les intempéries le {quand}."),
            ),
            _ => (
                "Déviation de transport",
                format!("La ligne « {libelle} » est déviée le {quand}."),
            ),
        };
        let ids: Vec<Uuid> = eleves.into_iter().map(|x| x.0).collect();
        let n =
            prevenir_familles_tx(&mut tx, etab, &ids, id, "transport.avis", titre, &corps).await?;
        // Un avis envoyé ne se modifie plus : le nombre de familles prévenues est connu avant l'écriture.
        sqlx::query(
            "INSERT INTO ent_transport_avis (id, etablissement_id, ligne_id, arret_id, jour, nature, retard_minutes, familles_prevenues, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id).bind(etab).bind(ligne_id).bind(b.arret_id).bind(jour).bind(&b.nature).bind(b.retard_minutes).bind(n as i32).bind(actor)
        .execute(&mut *tx).await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Ce même avis a déjà été envoyé pour ce jour.") } else { ecriture(e) }
        })?;
        tx.commit().await.map_err(db)?;
        Ok(AvisTransportDto {
            id,
            ligne_id,
            jour,
            nature: b.nature.clone(),
            retard_minutes: b.retard_minutes,
            familles_prevenues: n as i32,
        })
    }

    /// PSC-245 / R-PS37 : l'état des transports du jour, visible de toute famille de l'établissement (l'absence d'avis
    /// n'est pas une assurance : la page le dit).
    pub async fn etat_transports_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<EtatTransportDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let parent: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique
              WHERE etablissement_id = $1 AND user_id = $2 AND rubrique = 'activites' AND NOT restreint AND autorite_parentale)",
        )
        .bind(etab).bind(actor).fetch_one(&mut *tx).await.map_err(db)?;
        if !parent {
            return Err(introuvable());
        }
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let l: Vec<(String, String, Option<i16>)> = sqlx::query_as(
            "SELECT DISTINCT l.libelle, v.nature, v.retard_minutes FROM ent_transport_avis v
               JOIN ent_transport_ligne l ON l.etablissement_id = v.etablissement_id AND l.id = v.ligne_id
              WHERE v.etablissement_id = $1 AND v.jour = $2 ORDER BY l.libelle, v.nature",
        )
        .bind(etab).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(ligne_libelle, nature, retard_minutes)| EtatTransportDto {
                ligne_libelle,
                nature,
                retard_minutes,
            })
            .collect())
    }

    /// PSC-212 : l'élève attendu n'est pas monté. Une fois par jour et par sens : la famille et la gestion du
    /// périscolaire sont prévenues tout de suite.
    pub async fn signaler_non_monte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        abonnement_id: Uuid,
        b: &NonMonteBody,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        if b.sens != "matin" && b.sens != "soir" {
            return Err(invalide("Sens inconnu : matin ou soir."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let wd = chrono::Datelike::weekday(&jour).number_from_monday() as i16;
        let (eleve,): (Uuid,) = sqlx::query_as(
            "SELECT eleve_id FROM ent_transport_abonnement
              WHERE etablissement_id = $1 AND id = $2 AND du <= $3 AND (au IS NULL OR au >= $3) AND $4 = ANY(jours)",
        )
        .bind(etab).bind(abonnement_id).bind(jour).bind(wd).fetch_optional(&mut *tx).await.map_err(db)?
        .ok_or_else(|| conflit("Cet élève n'est pas attendu dans ce car aujourd'hui."))?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_transport_non_monte (id, etablissement_id, abonnement_id, eleve_id, jour, sens, signale_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id).bind(etab).bind(abonnement_id).bind(eleve).bind(jour).bind(&b.sens).bind(actor)
        .execute(&mut *tx).await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Déjà signalé aujourd'hui.") } else { ecriture(e) }
        })?;
        let moment = if b.sens == "matin" {
            "ce matin"
        } else {
            "ce soir"
        };
        prevenir_familles_tx(
            &mut tx,
            etab,
            &[eleve],
            id,
            "transport.non_monte",
            "Votre enfant n'est pas monté dans le car",
            &format!(
                "Votre enfant n'est pas monté dans son car {moment}. Contactez l'établissement."
            ),
        )
        .await?;
        for u in crate::internat_sorties::avis::comptes_avec_action_tx(
            &mut tx,
            etab,
            Action::PeriscolaireGerer,
        )
        .await?
        {
            if u == actor {
                continue;
            }
            crate::notifications::notifier_personne(
                &mut tx,
                crate::notifications::EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: u,
                    kind: "transport_non_monte",
                    titre: "Élève non monté dans le car",
                    corps: "Un élève attendu n'est pas monté dans son car : ouvrez les transports.",
                    eleve_id: Some(eleve),
                    notification_id: None,
                    source_type: "evenement",
                    source_id: id,
                    cle_dedup: format!("transport:{id}:non_monte"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                id,
                chrono::Utc::now(),
            )
            .await?;
        }
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "transport_non_monte",
            "Élève non monté",
            serde_json::json!({ "abonnement_id": abonnement_id, "sens": b.sens }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les avis de perturbation d'un jour (aujourd'hui par défaut), avec le nombre d'abonnés touchés ce jour-là.
    pub async fn perturbations_transport_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<PerturbationDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = match jour {
            Some(j) => j,
            None => aujourdhui_tx(&mut tx, etab).await?,
        };
        let wd = chrono::Datelike::weekday(&jour).number_from_monday() as i16;
        let l: Vec<(Uuid, Uuid, String, String, Option<i16>, i64)> = sqlx::query_as(
            "SELECT v.id, v.ligne_id, l.libelle, v.nature, v.retard_minutes,
                    (SELECT count(DISTINCT a.eleve_id) FROM ent_transport_abonnement a
                      WHERE a.etablissement_id = v.etablissement_id AND a.ligne_id = v.ligne_id AND a.du <= v.jour AND (a.au IS NULL OR a.au >= v.jour) AND $3 = ANY(a.jours)
                        AND (v.arret_id IS NULL OR a.arret_montee_id = v.arret_id))
               FROM ent_transport_avis v JOIN ent_transport_ligne l ON l.etablissement_id = v.etablissement_id AND l.id = v.ligne_id
              WHERE v.etablissement_id = $1 AND v.jour = $2 ORDER BY l.libelle, v.nature",
        )
        .bind(etab).bind(jour).bind(wd).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(avis_id, ligne_id, ligne_libelle, nature, retard_minutes, eleves_concernes)| {
                    PerturbationDto {
                        avis_id,
                        ligne_id,
                        ligne_libelle,
                        jour,
                        nature,
                        retard_minutes,
                        eleves_concernes,
                    }
                },
            )
            .collect())
    }

    /// Pose (ou retire) l'agent remplaçant d'une séance à venir. Le responsable d'origine reste celui de l'activité ; le
    /// suppléant ne peut faire que l'appel et la remise de cette séance. Réservé à la gestion ou au responsable.
    pub async fn poser_suppleant_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
        b: &PoserSuppleantBody,
    ) -> Result<SeanceDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite_id, etat, jour_seance): (Uuid, String, NaiveDate) =
            sqlx::query_as("SELECT activite_id, etat, jour FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab).bind(seance_id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        // Le suppléant lui-même ne se remplace pas : on exige le responsable d'origine ou la gestion.
        self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, None)
            .await?;
        if etat != "prevue" || jour_seance < aujourdhui_tx(&mut tx, etab).await? {
            return Err(conflit(
                "Seule une séance à venir peut recevoir un suppléant.",
            ));
        }
        if let Some(agent) = b.agent_id {
            if Some(agent) == a.responsable_agent_id {
                return Err(invalide(
                    "Le suppléant est différent du responsable de l'activité.",
                ));
            }
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(agent)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
        }
        sqlx::query("UPDATE ent_per_seance SET suppleant_agent_id = $3, suppleant_pose_par = $4, suppleant_pose_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(seance_id).bind(b.agent_id).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_suppleance",
            "Suppléance sur une séance d'activité",
            serde_json::json!({ "seance_id": seance_id, "agent_id": b.agent_id }),
            actor,
        )
        .await?;
        let out = seance_dto_tx(&mut tx, etab, seance_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Qui peut reprendre l'enfant à la fin de cette séance ? Titulaires, personnes autorisées à récupérer : toute
    /// personne visée par une interdiction (socle 4) est écartée, et si une interdiction sans personne identifiée est en
    /// vigueur personne n'est proposé (on ne peut pas vérifier qui est à la porte).
    pub async fn personnes_habilitees_remise_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<Vec<PersonneHabiliteeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite_id, jour_seance) =
            seance_et_inscrit_tx(&mut tx, etab, seance_id, eleve_id).await?;
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, Some(seance_id))
            .await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let _ = jour_seance;
        habilitees_tx(&mut tx, etab, eleve_id, jour).await
    }

    /// Enregistre la remise de l'enfant (une par séance et par élève, figée). Refus si la personne n'est pas habilitée
    /// aujourd'hui.
    pub async fn remettre_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
        b: &RemiseBody,
    ) -> Result<RemiseDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite_id, jour_seance) =
            seance_et_inscrit_tx(&mut tx, etab, seance_id, b.eleve_id).await?;
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, Some(seance_id))
            .await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if jour_seance != jour {
            return Err(conflit("La remise s'enregistre le jour de la séance."));
        }
        let Some(relation) =
            remise_autorisee_tx(&mut tx, etab, b.eleve_id, b.personne_id, jour).await?
        else {
            return Err(conflit(
                "Cette personne n'est pas habilitée à reprendre l'enfant aujourd'hui.",
            ));
        };
        let id = Uuid::new_v4();
        let r: (chrono::DateTime<chrono::Utc>,) = sqlx::query_as(
            "INSERT INTO ent_per_remise (id, etablissement_id, seance_id, eleve_id, personne_id, relation, remis_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING remis_le",
        )
        .bind(id).bind(etab).bind(seance_id).bind(b.eleve_id).bind(b.personne_id).bind(&relation).bind(actor)
        .fetch_one(&mut *tx).await.map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.is_unique_violation() => conflit("L'enfant a déjà été remis pour cette séance."),
            e => ecriture(e),
        })?;
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "activite_remise",
            "Remise de l'enfant en fin d'activité",
            serde_json::json!({ "seance_id": seance_id, "personne_id": b.personne_id }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RemiseDto {
            id,
            seance_id,
            eleve_id: b.eleve_id,
            personne_id: b.personne_id,
            relation,
            remis_le: r.0,
        })
    }
}

/// La séance existe, n'est pas annulée, l'élève y est inscrit : renvoie l'activité et le jour.
async fn seance_et_inscrit_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    seance_id: Uuid,
    eleve_id: Uuid,
) -> Result<(Uuid, NaiveDate), EntDbError> {
    let (activite_id, etat, jour): (Uuid, String, NaiveDate) =
        sqlx::query_as("SELECT activite_id, etat, jour FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(seance_id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
    if etat == "annulee" {
        return Err(conflit("Cette séance est annulée."));
    }
    let inscrit: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 AND etat = 'inscrit')
             OR EXISTS (SELECT 1 FROM ent_per_ponctuel WHERE etablissement_id = $1 AND seance_id = $4 AND eleve_id = $3 AND sens = 'present' AND annule_le IS NULL)",
    )
    .bind(etab).bind(activite_id).bind(eleve_id).bind(seance_id).fetch_one(&mut *conn).await.map_err(db)?;
    if !inscrit {
        return Err(introuvable());
    }
    Ok((activite_id, jour))
}

async fn habilitees_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
    jour: NaiveDate,
) -> Result<Vec<PersonneHabiliteeDto>, EntDbError> {
    let candidats: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT p.id, p.nom, p.prenom FROM ent_personne p WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL AND p.id IN (
            SELECT l.personne_id FROM ent_eleve_lien l WHERE l.etablissement_id = $1 AND l.eleve_id = $2
               AND l.personne_id IS NOT NULL AND l.suspendu_le IS NULL
            UNION SELECT c.personne_id FROM ent_eleve_contact_urgence c
             WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND c.peut_recuperer AND c.statut = 'valide')
          ORDER BY p.nom, p.prenom, p.id",
    )
    .bind(etab).bind(eleve_id).fetch_all(&mut *conn).await.map_err(db)?;
    let mut out = Vec::new();
    for (personne_id, nom, prenom) in candidats {
        if let Some(relation) = remise_autorisee_tx(conn, etab, eleve_id, personne_id, jour).await?
        {
            out.push(PersonneHabiliteeDto {
                personne_id,
                nom,
                prenom,
                relation,
            });
        }
    }
    Ok(out)
}

/// Texte de l'attestation : des chiffres (séances tenues, présences, absences), jamais de motif ni de commentaire.
pub fn lignes_attestation(a: &AttestationDto) -> Vec<String> {
    let mut l = vec![
        "Attestation de présence aux activités périscolaires".to_string(),
        String::new(),
        format!("Élève : {}", a.eleve_libelle),
        format!(
            "Période : du {} au {}",
            a.du.format("%d/%m/%Y"),
            a.au.format("%d/%m/%Y")
        ),
        "----".to_string(),
    ];
    if a.activites.is_empty() {
        l.push("Aucune séance tenue sur la période.".to_string());
    }
    for x in &a.activites {
        l.push(format!(
            "{} : {} séance(s) tenue(s), {} présence(s), {} absence(s), {} excusée(s).",
            x.activite_libelle, x.seances_tenues, x.presences, x.absences, x.excuses
        ));
    }
    l.push(String::new());
    l.push("Document établi d'après les appels enregistrés dans l'ENT.".to_string());
    l
}

/// PDF de l'attestation de présence (brique `ent-pdf`, D-062).
pub fn pdf_attestation(a: &AttestationDto) -> Vec<u8> {
    ent_pdf::rendre_lignes(
        ent_pdf::Meta {
            titre: "Attestation de présence aux activités périscolaires".to_string(),
            auteur: "ScolIA".to_string(),
            creation: None,
        },
        "ScolIA — document généré par l'ENT",
        &lignes_attestation(a),
    )
}
