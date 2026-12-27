//! **Fin de conservation : ce que montrent et enregistrent les écrans** (socle 27, L26 ; RGP-230 à RGP-234, RGP-261 à RGP-288,
//! RGP-293). Les règles restent dans `conservation_moteur`, `conservation_lots` et `conservation_execution` ; ici, les vues
//! lisibles, le tri pour les archives, les pièces jointes, l'exécution demandée par une personne et les documents de preuve.

use crate::conservation::categorie;
use crate::conservation_moteur::{GelSaisie, MotifGel};
use crate::conservation_socles::{genre, ExecuteurSocles, GENRES, SANS_BLOCAGE};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::upload::UsageFichier;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_object::ObjectStore;
use ent_pdf::{Align, Document, Meta, Police};
use ent_types::conservation::*;
use sqlx::{PgConnection, Row};
use std::collections::BTreeMap;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Objet inconnu de la liste des genres (données d'un ancien essai) : rien n'est supposé sur lui.
const SANS_GENRE: &str =
    "Aucune suppression n'est prévue pour cette catégorie : tout est conservé.";

pub struct FichierRecu {
    pub nom: String,
    pub contenu: Vec<u8>,
}

/// Nom lisible d'un objet de lot, de gel ou de réquisition.
async fn libelle_objet(
    c: &mut PgConnection,
    etab: Uuid,
    objet_type: &str,
    objet: Uuid,
) -> Result<String, EntDbError> {
    let Some(g) = GENRES.iter().find(|g| g.objet_type == objet_type) else {
        return Ok(format!("Objet « {objet_type} »"));
    };
    Ok(sqlx::query_scalar::<_, Option<String>>(g.libelle)
        .bind(etab)
        .bind(objet)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .flatten()
        .unwrap_or_else(|| "Donnée déjà supprimée".into()))
}

/// L'élève auquel un objet se rattache (lui-même, une de ses années, un de ses stages).
async fn eleve_de_objet(
    c: &mut PgConnection,
    etab: Uuid,
    objet_type: &str,
    objet: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    let sql = match objet_type {
        "eleve" => return Ok(Some(objet)),
        "annee_eleve" => {
            "SELECT eleve_id FROM ent_eleve_inscription WHERE etablissement_id = $1 AND id = $2"
        }
        "stage" => "SELECT eleve_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        _ => return Ok(None),
    };
    sqlx::query_scalar(sql)
        .bind(etab)
        .bind(objet)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)
}

/// Ce qui remplace le nom d'un élève à confidentialité renforcée, pour qui n'a pas le droit d'ouvrir sa fiche.
const ELEVE_PROTEGE: &str = "Élève protégé";

impl PgEnt {
    /// Libellés d'objets tels que `acteur` peut les lire : le nom d'un élève protégé reste masqué à qui ne verrait pas sa fiche.
    /// Rend aussi l'élève de chaque objet.
    async fn libelles_pour_acteur(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        objets: &[(String, Uuid)],
    ) -> Result<Vec<(String, Option<Uuid>)>, EntDbError> {
        let mut eleves = Vec::with_capacity(objets.len());
        for (t, o) in objets {
            eleves.push(eleve_de_objet(&mut *c, etab, t, *o).await?);
        }
        let ids: Vec<Uuid> = eleves.iter().flatten().copied().collect();
        let caches = self
            .eleves_caches_a(&mut *c, etab, acteur, role, &ids)
            .await?;
        let mut v = Vec::with_capacity(objets.len());
        for ((t, o), eleve) in objets.iter().zip(eleves) {
            let libelle = if eleve.is_some_and(|e| caches.contains(&e)) {
                ELEVE_PROTEGE.to_string()
            } else {
                libelle_objet(&mut *c, etab, t, *o).await?
            };
            v.push((libelle, eleve));
        }
        Ok(v)
    }

    /// Parmi `ids`, les élèves protégés que cet acteur ne doit pas voir.
    pub(crate) async fn eleves_caches_a(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        ids: &[Uuid],
    ) -> Result<std::collections::HashSet<Uuid>, EntDbError> {
        let profil = self.profil_champs_conn(&mut *c, etab, acteur, role).await?;
        self.proteges_caches_conn(&mut *c, etab, role, &profil, ids)
            .await
    }

    async fn droits_conservation(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ConservationDroitsDto, EntDbError> {
        let a = |x| self.a_action_etablissement(etab, acteur, role, x);
        Ok(ConservationDroitsDto {
            geler: a(Action::ConservationGeler).await?,
            proposer_lot: a(Action::ConservationLotsProposer).await?,
            valider_lot: a(Action::ConservationLotsValider).await?,
            saisir_visa: a(Action::ConservationVisaSaisir).await?,
            requisitions: a(Action::ConservationRequisitionGerer).await?,
            archives: a(Action::ConservationVisaSaisir).await?,
            preparer_fin_contrat: a(Action::ConservationFinContratPreparer).await?,
            approuver_fin_contrat: a(Action::ConservationFinContratApprouver).await?,
        })
    }

    /// Vue d'ensemble (droit `conformite.lire`) : des nombres, jamais un nom (R-RG32).
    pub async fn conservation_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ConservationDto, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let t = self.conservation_tableau(etab, acteur, role, jour).await?;
        let peut = self.droits_conservation(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let a_traiter: BTreeMap<String, i64> = sqlx::query_as::<_, (String, i64)>(&format!(
            "SELECT e.categorie_code, count(*) FROM cons_echeance e
              WHERE e.etablissement_id = $1 AND e.etat = 'intermediaire' AND e.sort_le <= $2 AND {SANS_BLOCAGE}
              GROUP BY e.categorie_code"
        ))
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let ouverts: BTreeMap<String, Uuid> = sqlx::query_as::<_, (String, Uuid)>(
            "SELECT categorie_code, id FROM cons_lot WHERE etablissement_id = $1 AND etat NOT IN ('execute', 'annule')",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let validees: Vec<String> =
            sqlx::query_scalar("SELECT categorie_code FROM cons_regle WHERE etablissement_id = $1 AND etat = 'validee'")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await?;
        let libelle = |code: &str| {
            categorie(code).map_or_else(|| code.to_string(), |c| c.libelle.to_string())
        };
        Ok(ConservationDto {
            categories: GENRES
                .iter()
                .map(|g| {
                    let v = t.volumes.iter().find(|v| v.categorie == g.categorie);
                    ConservationCategorieDto {
                        code: g.categorie.into(),
                        libelle: libelle(g.categorie),
                        actifs: v.map_or(0, |v| v.actifs),
                        intermediaires: v.map_or(0, |v| v.intermediaires),
                        a_traiter: a_traiter.get(g.categorie).copied().unwrap_or(0),
                        lot_ouvert: ouverts.get(g.categorie).copied(),
                        sort: g.sort.into(),
                        effet: g.effet.into(),
                        regle_validee: validees.iter().any(|c| c == g.categorie),
                    }
                })
                .collect(),
            echeances: t
                .echeances_12_mois
                .into_iter()
                .map(|e| ConservationEcheanceDto {
                    mois: e.mois,
                    libelle: libelle(&e.categorie),
                    nombre: e.sorts_finaux,
                })
                .collect(),
            gels_ouverts: t.gels_ouverts,
            gels_a_revoir: t.gels_a_revoir,
            categories_non_validees: t.categories_non_validees,
            peut,
        })
    }

    /// Recense tout de suite ce que la tâche de fond recense (droit `conservation.lots.proposer`).
    pub async fn conservation_mettre_a_jour(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ConservationDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsProposer)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        self.conservation_recenser(etab, jour).await?;
        self.conservation_realigner(etab, jour).await?;
        self.conservation_passer_en_intermediaire(etab, jour)
            .await?;
        self.conservation_page(etab, acteur, role).await
    }

    // ───────────────────────────── Gels ─────────────────────────────

    pub async fn conservation_gels_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<GelDto>, EntDbError> {
        // Qui peut geler peut lire ce qui l'est, même sans le reste de la rubrique.
        let gels = if self
            .a_action_etablissement(etab, acteur, role, Action::ConformiteLire)
            .await?
        {
            self.conservation_gels(etab, acteur, role, false).await?
        } else {
            self.exiger_action_etab(etab, acteur, role, Action::ConservationGeler)
                .await?;
            self.conservation_gels_lire(etab, false).await?
        };
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let objets: Vec<_> = gels
            .iter()
            .map(|g| (g.objet_type.clone(), g.objet_id))
            .collect();
        let libelles = self
            .libelles_pour_acteur(&mut tx, etab, acteur, role, &objets)
            .await?;
        let mut v = Vec::with_capacity(gels.len());
        for (g, (libelle, _)) in gels.into_iter().zip(libelles) {
            v.push(GelDto {
                id: g.id,
                libelle,
                levable: g.leve_le.is_none()
                    && !MotifGel::parse(&g.motif)
                        .is_some_and(|m| m.leve_par_evenement() || m == MotifGel::Requisition),
                a_revoir: g.leve_le.is_none() && g.revue_le <= jour,
                motif: g.motif,
                note: g.note,
                pose_le: g.pose_le,
                revue_le: g.revue_le,
                leve_le: g.leve_le,
                leve_motif: g.leve_motif,
            });
        }
        tx.commit().await?;
        v.sort_by_key(|g| (g.leve_le.is_some(), g.revue_le));
        Ok(v)
    }

    /// Pose un gel sur le dossier d'un élève. Il protège tout ce qui se rattache à l'élève.
    pub async fn conservation_geler_eleve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: PoserGelReq,
    ) -> Result<(), EntDbError> {
        let motif = MotifGel::parse(&b.motif)
            .filter(|m| *m != MotifGel::Requisition)
            .ok_or(EntDbError::SaisieInvalide("motif inconnu"))?;
        self.exiger_action_etab(etab, acteur, role, Action::ConservationGeler)
            .await?;
        self.exiger_eleve_du_gel(etab, b.eleve_id).await?;
        self.conservation_geler(
            etab,
            acteur,
            role,
            GelSaisie {
                objet_type: "eleve".into(),
                objet_id: b.eleve_id,
                motif,
                reference_id: None,
                note: b.note.filter(|n| !n.trim().is_empty()),
                revue_le: b.revue_le,
            },
        )
        .await?;
        Ok(())
    }

    async fn exiger_eleve_du_gel(&self, etab: Uuid, eleve: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let la: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        if la {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    // ───────────────────────────── Lots ─────────────────────────────

    pub async fn conservation_lots_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LotDto>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = lots(&mut tx, etab, acteur, None).await?;
        tx.commit().await?;
        Ok(v)
    }

    pub async fn conservation_lot_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<LotDto, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = lots(&mut tx, etab, acteur, Some(lot)).await?;
        tx.commit().await?;
        v.into_iter().next().ok_or_else(introuvable)
    }

    /// Prépare une relecture avec ce qui a atteint sa durée aujourd'hui.
    pub async fn conservation_preparer_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
    ) -> Result<LotDto, EntDbError> {
        if genre(code).is_none() {
            return Err(EntDbError::ConflitDossier(SANS_GENRE));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let sort: Option<String> = sqlx::query_scalar(
            "SELECT sort_final FROM cons_regle WHERE etablissement_id = $1 AND categorie_code = $2 AND etat = 'validee'",
        )
        .bind(etab)
        .bind(code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        if sort.as_deref() == Some("conservation_definitive") {
            return Err(EntDbError::ConflitDossier(
                "votre règle garde ces données définitivement : rien n'est à supprimer",
            ));
        }
        self.conservation_realigner(etab, jour).await?;
        let lot = self
            .conservation_proposer_lot(etab, acteur, role, code, jour)
            .await?
            .ok_or(EntDbError::ConflitDossier(
                "rien n'a atteint sa durée dans cette catégorie, ou tout est protégé",
            ))?;
        self.conservation_lot_page(etab, acteur, role, lot.id).await
    }

    /// Échantillon à relire (RGP-262) : tracé avant d'être servi, le même à chaque ouverture.
    pub async fn conservation_echantillon_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<LotEchantillonDto, EntDbError> {
        let objets = self
            .conservation_ouvrir_echantillon(etab, acteur, role, lot)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let paires: Vec<_> = objets
            .iter()
            .map(|o| (o.objet_type.clone(), o.objet_id))
            .collect();
        let libelles = self
            .libelles_pour_acteur(&mut tx, etab, acteur, role, &paires)
            .await?;
        let mut eleves: Vec<Uuid> = libelles.iter().filter_map(|(_, e)| *e).collect();
        let mut v = Vec::with_capacity(objets.len());
        for (o, (libelle, _)) in objets.into_iter().zip(libelles) {
            let r = sqlx::query(
                "SELECT e.fait_generateur_le, o.a_verser FROM cons_lot_objet o
                   JOIN cons_lot l ON l.etablissement_id = o.etablissement_id AND l.id = o.lot_id
                   JOIN cons_echeance e ON e.etablissement_id = o.etablissement_id AND e.categorie_code = l.categorie_code
                                       AND e.objet_type = o.objet_type AND e.objet_id = o.objet_id
                  WHERE o.etablissement_id = $1 AND o.lot_id = $2 AND o.objet_type = $3 AND o.objet_id = $4",
            )
            .bind(etab)
            .bind(lot)
            .bind(&o.objet_type)
            .bind(o.objet_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            v.push(LotObjetDto {
                libelle,
                objet_type: o.objet_type,
                objet_id: o.objet_id,
                depuis_le: r.try_get("fait_generateur_le").map_err(db)?,
                a_verser: r.try_get("a_verser").map_err(db)?,
            });
        }
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM cons_lot_objet WHERE etablissement_id = $1 AND lot_id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        // R-RG8 : la trace nomme chaque élève relu, avant de servir la liste.
        eleves.sort_unstable();
        eleves.dedup();
        for e in eleves {
            self.tracer_consultation(
                etab,
                acteur,
                role,
                Some(e),
                "conservation_echantillon",
                "Relecture avant suppression en fin de conservation",
                false,
            )
            .await?;
        }
        Ok(LotEchantillonDto { objets: v, total })
    }

    /// RGP-282 — choisit les dossiers à garder pour les archives, selon un critère écrit et noté sur le lot. Avant toute
    /// validation : elle porte sur ce choix. Droit `conservation.lots.proposer`.
    pub async fn conservation_trier_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
        b: &TriArchivesReq,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsProposer)
            .await?;
        let (condition, texte): (&str, String) = match b.critere.as_str() {
            "aucun" => ("false", "aucun dossier".into()),
            "tous" => ("true", "tous les dossiers".into()),
            "un_sur" => {
                let pas = b
                    .pas
                    .filter(|p| (2..=100).contains(p))
                    .ok_or(EntDbError::SaisieInvalide("un dossier sur 2 à 100"))?;
                ("rang % $3::int = 1", format!("un dossier sur {pas}"))
            }
            "initiale" => {
                let i: String = b
                    .initiales
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| c.is_alphabetic())
                    .collect::<String>()
                    .to_uppercase();
                if i.is_empty() || i.chars().count() > 26 {
                    return Err(EntDbError::SaisieInvalide("indiquez au moins une lettre"));
                }
                (
                    "position(left(cle, 1) IN $4) > 0",
                    format!("noms commençant par {i}"),
                )
            }
            _ => return Err(EntDbError::SaisieInvalide("critère inconnu")),
        };
        let initiales: String = b
            .initiales
            .as_deref()
            .unwrap_or_default()
            .chars()
            .filter(|c| c.is_alphabetic())
            .collect::<String>()
            .to_uppercase();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query(
            "SELECT etat, sort_final, categorie_code = 'scol.dossier' AS dossiers, (SELECT count(*) FROM cons_lot_validation v WHERE v.etablissement_id = $1 AND v.lot_id = l.id) AS n
               FROM cons_lot l WHERE l.etablissement_id = $1 AND l.id = $2 FOR UPDATE OF l",
        )
        .bind(etab)
        .bind(lot)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if r.try_get::<String, _>("sort_final").map_err(db)? != "tri"
            || !r.try_get::<bool, _>("dossiers").map_err(db)?
        {
            return Err(EntDbError::ConflitDossier(
                "cette catégorie ne va pas aux archives",
            ));
        }
        let etat: String = r.try_get("etat").map_err(db)?;
        if !matches!(etat.as_str(), "propose" | "en_relecture")
            || r.try_get::<i64, _>("n").map_err(db)? > 0
        {
            return Err(EntDbError::ConflitDossier(
                "le contenu ne change plus une fois qu'une validation est posée",
            ));
        }
        // Rang et initiale sur le nom sans accent, dans un ordre stable.
        sqlx::query(&format!(
            "UPDATE cons_lot_objet o SET a_verser = x.garde
               FROM (SELECT id, ({condition}) AS garde
                       FROM (SELECT q.id, upper(translate(e.nom, 'ÀÂÄÉÈÊËÎÏÔÖÙÛÜÇàâäéèêëîïôöùûüç', 'AAAEEEEIIOOUUUCaaaeeeeiioouuuc')) AS cle,
                                    row_number() OVER (ORDER BY e.nom, e.prenom, q.id) AS rang
                               FROM cons_lot_objet q
                               JOIN ent_eleve e ON e.etablissement_id = q.etablissement_id AND e.id = q.objet_id
                              WHERE q.etablissement_id = $1 AND q.lot_id = $2 AND q.objet_type = 'eleve' AND q.retire_le IS NULL
                                AND ($3::int IS NULL OR true) AND ($4::text IS NULL OR true)) r) x
              WHERE o.etablissement_id = $1 AND o.id = x.id"
        ))
        .bind(etab)
        .bind(lot)
        .bind(b.pas)
        .bind(&initiales)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE cons_lot SET critere_tri = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lot)
            .bind(texte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// RGP-266 — visa du service d'archives, avec sa pièce (R-RG6).
    pub async fn conservation_viser_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
        b: &VisaReq,
        piece: FichierRecu,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationVisaSaisir)
            .await?;
        let id = self
            .conservation_deposer_piece(etab, acteur, "visa", piece)
            .await?;
        self.conservation_saisir_visa(
            etab,
            acteur,
            role,
            lot,
            &b.reference,
            b.date,
            &b.service,
            Some(id),
        )
        .await?;
        Ok(())
    }

    /// Garde une pièce jointe (PDF ou image). L'appelant a déjà vérifié le droit.
    pub(crate) async fn conservation_deposer_piece(
        &self,
        etab: Uuid,
        acteur: Uuid,
        usage: &str,
        f: FichierRecu,
    ) -> Result<Uuid, EntDbError> {
        let valide = self
            .politique_fichiers()
            .valider(UsageFichier::Document, &f.nom, None, &f.contenu)
            .map_err(EntDbError::Fichier)?;
        let id = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, "conservation_piece", id, valide.extension);
        let info = self.objet_put(&cle, &f.contenu).await?;
        let nom: String = f
            .nom
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(200)
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(valide.mime)).await?;
        sqlx::query(
            "INSERT INTO cons_piece (id, etablissement_id, usage, nom, mime, cle_objet, sha256, taille_octets, depose_par_compte_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(usage)
        .bind(if nom.is_empty() { "piece".to_string() } else { nom })
        .bind(valide.mime)
        .bind(&cle)
        .bind(&info.sha256)
        .bind(i64::try_from(info.taille).unwrap_or(i64::MAX))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(id)
    }

    /// RGP-267 — exécution demandée par une personne, après relecture, validations et visa. L'appelant a vérifié le mot de passe ou
    /// la passkey. Droit `conservation.lots.valider`. Le travail continue si la connexion se coupe ; un arrêt du serveur est repris
    /// par la tâche de fond, objet par objet.
    pub async fn conservation_lancer_execution(
        self: &std::sync::Arc<Self>,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationLotsValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = lots(&mut tx, etab, acteur, Some(lot))
            .await?
            .into_iter()
            .next()
            .ok_or_else(introuvable)?;
        tx.commit().await?;
        if l.etat == "execute" {
            return Ok(());
        }
        if l.blocage.is_some() || !matches!(l.etat.as_str(), "valide" | "vise" | "en_execution") {
            return Err(EntDbError::ConflitDossier("cette relecture n'est pas prête : il manque une validation, un visa ou l'accusé des archives"));
        }
        // Le registre doit pouvoir sortir de la base avant qu'on efface : sinon une restauration ramènerait ce qui part ici.
        self.conservation_copier_registre(etab).await.map_err(|e| {
            tracing::error!(etablissement = %etab, erreur = %e, "registre des suppressions non copié : exécution refusée");
            EntDbError::ConflitDossier(
                "le stockage des preuves ne répond pas : rien n'a été supprimé, réessayez plus tard",
            )
        })?;
        self.audit_compte(
            etab,
            acteur,
            role,
            "conservation_lot_execute",
            "Suppression en fin de conservation lancée",
            serde_json::json!({ "lot_id": lot, "categorie": l.categorie, "objets": l.objets }),
        )
        .await;
        let ent = std::sync::Arc::clone(self);
        let travail = tokio::spawn(async move {
            let r = ent
                .conservation_executer_lot(etab, lot, &ExecuteurSocles::new(ent.pool().clone()))
                .await;
            if r.is_ok() {
                let _ = ent.conservation_retirer_fichiers(etab).await;
                if let Err(e) = ent.conservation_copier_registre(etab).await {
                    tracing::warn!(etablissement = %etab, erreur = %e, "registre des suppressions non copié, repris par la tâche");
                }
            }
            r
        });
        // Un petit lot finit tout de suite ; un grand continue et l'écran montre « en cours ».
        match tokio::time::timeout(std::time::Duration::from_secs(20), travail).await {
            Ok(Ok(r)) => r.map(|_| ()),
            Ok(Err(_)) => Err(EntDbError::ConflitDossier(
                "l'exécution s'est interrompue : elle reprendra seule",
            )),
            Err(_) => Ok(()),
        }
    }

    /// Partie de la tâche de fond : recense, fait passer en conservation intermédiaire, reprend une exécution interrompue, contrôle
    /// le lendemain (RGP-286), retire les fichiers et, en janvier et en juillet, prépare les relectures (S-544). Ne supprime que ce
    /// que des personnes ont déjà validé **et lancé** (`en_execution`).
    pub(crate) async fn conservation_tache(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        self.conservation_recenser(etab, jour).await?;
        self.conservation_realigner(etab, jour).await?;
        let echu: bool = {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let b = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM cons_echeance WHERE etablissement_id = $1 AND etat = 'actif' AND intermediaire_le <= $2)",
            )
            .bind(etab)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await?;
            b
        };
        if echu {
            self.conservation_passer_en_intermediaire(etab, jour)
                .await?;
        }
        let ex = ExecuteurSocles::new(self.pool().clone());
        for lot in self
            .lots_systeme(
                etab,
                "etat = 'en_execution' AND modifie_le < now() - interval '30 minutes'",
            )
            .await?
        {
            self.conservation_executer_lot(etab, lot, &ex).await?;
        }
        self.conservation_retirer_fichiers(etab).await?;
        self.conservation_copier_registre_si_change(etab).await?;
        let a_controler = self
            .lots_systeme(etab, "etat = 'execute' AND controle_le IS NULL AND execute_le < now() - interval '20 hours'")
            .await?;
        for lot in a_controler {
            let restants = self.conservation_controler_lot(etab, lot, &ex).await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query("UPDATE cons_lot SET controle_le = now(), controle_restants = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(lot)
                .bind(i32::try_from(restants).unwrap_or(i32::MAX))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await?;
        }
        let mut prepares = 0;
        if matches!(jour.month(), 1 | 7) {
            for g in GENRES {
                let mut tx = TenantTx::begin(self.pool(), etab).await?;
                // Une relecture par fenêtre : annulée ou finie, elle ne revient pas toute seule avant la suivante.
                let pret: bool = sqlx::query_scalar(&format!(
                    "SELECT EXISTS (SELECT 1 FROM cons_echeance e WHERE e.etablissement_id = $1 AND e.categorie_code = $2
                                       AND e.etat = 'intermediaire' AND e.sort_le <= $3 AND {SANS_BLOCAGE})
                        AND EXISTS (SELECT 1 FROM cons_regle r WHERE r.etablissement_id = $1 AND r.categorie_code = $2 AND r.etat = 'validee'
                                       AND r.sort_final IN ('destruction', 'tri'))
                        AND NOT EXISTS (SELECT 1 FROM cons_lot l WHERE l.etablissement_id = $1 AND l.categorie_code = $2
                                           AND (l.etat NOT IN ('execute', 'annule') OR l.jour_de_reference >= date_trunc('month', $3::date)::date))"
                ))
                .bind(etab)
                .bind(g.categorie)
                .bind(jour)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                tx.commit().await?;
                if pret
                    && self
                        .conservation_proposer_lot_systeme(etab, g.categorie, jour)
                        .await?
                        .is_some()
                {
                    prepares += 1;
                }
            }
        }
        Ok(prepares)
    }

    async fn lots_systeme(
        &self,
        etab: Uuid,
        condition: &'static str,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = sqlx::query_scalar(&format!("SELECT id FROM cons_lot WHERE etablissement_id = $1 AND {condition} ORDER BY propose_le"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(v)
    }

    // ───────────────────────────── Documents de preuve ─────────────────────────────

    /// Bordereau d'élimination (RGP-265, RGP-308) : jamais un nom.
    pub async fn conservation_bordereau_lignes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<Vec<(String, String)>, EntDbError> {
        let b = self.conservation_bordereau(etab, acteur, role, lot).await?;
        let l = self.conservation_lot_page(etab, acteur, role, lot).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let nom = crate::violations::nom_etablissement(&mut tx, etab).await?;
        let critere: Option<String> = sqlx::query_scalar(
            "SELECT critere_tri FROM cons_lot WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut v = vec![
            ("Établissement".to_string(), nom),
            ("Numéro du bordereau".into(), lot.to_string()),
            ("Nature des documents".into(), b.libelle),
            (
                "Référence de la règle".into(),
                format!("{} (règle version {})", b.source, b.regle_version),
            ),
            (
                "Dates extrêmes".into(),
                dates_extremes(b.premier_fait_le, b.dernier_fait_le),
            ),
            ("Nombre de dossiers".into(), l.objets.to_string()),
            (
                "Dossiers proposés à l'élimination".into(),
                (l.objets - l.objets_a_verser).to_string(),
            ),
            (
                "Dossiers gardés pour les archives".into(),
                l.objets_a_verser.to_string(),
            ),
        ];
        if let Some(c) = critere {
            v.push(("Critère de tri".into(), c));
        }
        v.push(("Mode de destruction".into(), "effacement dans la base et le stockage ; sauvegardes effacées à l'expiration de leur durée".into()));
        if let Some(x) = l.visa {
            v.push((
                "Visa".into(),
                format!(
                    "{}, {} du {}",
                    x.service,
                    x.reference,
                    x.date.format("%d/%m/%Y")
                ),
            ));
        }
        Ok(v)
    }

    pub async fn conservation_bordereau_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let lignes = self
            .conservation_bordereau_lignes(etab, acteur, role, lot)
            .await?;
        let mut d = Document::new(meta("Bordereau d'élimination"))
            .avec_pied("Bordereau d'élimination : aucun nom n'y figure. Aucune destruction sans le visa du service d'archives lorsqu'il est exigé.");
        d.titre("Bordereau d'élimination");
        tableau_pdf(&mut d, &lignes);
        d.espace(24.0);
        d.paragraphe("Le chef d'établissement (date et signature) :");
        d.espace(48.0);
        d.paragraphe("Visa du service d'archives (date, référence et signature) :");
        d.espace(48.0);
        Ok(d.octets())
    }

    pub async fn conservation_certificat_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let c = self
            .conservation_certificat(etab, acteur, role, lot)
            .await?;
        let l = self.conservation_lot_page(etab, acteur, role, lot).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let nom = crate::violations::nom_etablissement(&mut tx, etab).await?;
        let quand = crate::violations::instants_locaux(&mut tx, etab, &[c.execute_le]).await?;
        tx.commit().await?;
        let mut lignes = vec![
            ("Établissement".to_string(), nom),
            ("Numéro du lot".into(), lot.to_string()),
            ("Nature des documents".into(), c.libelle),
            (
                "Règle appliquée".into(),
                format!("version {}", c.regle_version),
            ),
            (
                "Dates extrêmes".into(),
                dates_extremes(c.premier_fait_le, c.dernier_fait_le),
            ),
            (
                "Exécuté le".into(),
                quand
                    .get(&c.execute_le)
                    .cloned()
                    .unwrap_or_else(|| c.execute_le.to_rfc3339()),
            ),
            ("Dossiers détruits".into(), c.detruits.to_string()),
            ("Dossiers anonymisés".into(), c.anonymises.to_string()),
            (
                "Dossiers versés aux archives puis anonymisés".into(),
                c.verses.to_string(),
            ),
            (
                "Dossiers conservés (protégés ou en échec)".into(),
                c.refuses.to_string(),
            ),
            (
                "Validations".into(),
                format!("{} personne(s)", l.validations_faites),
            ),
        ];
        if let (Some(r), Some(le)) = (c.visa_reference, c.visa_date) {
            lignes.push((
                "Visa du service d'archives".into(),
                format!("{r} du {}", le.format("%d/%m/%Y")),
            ));
        }
        lignes.push((
            "Contrôle du lendemain".into(),
            match l.resultat.and_then(|r| r.restants) {
                None => "pas encore fait".into(),
                Some(0) => "aucune donnée ne subsiste".into(),
                Some(n) => format!("{n} dossier(s) à vérifier"),
            },
        ));
        let mut d = Document::new(meta("Certificat de destruction"))
            .avec_pied("Certificat établi par ScolIA à partir du registre des destructions.");
        d.titre("Certificat de destruction");
        tableau_pdf(&mut d, &lignes);
        d.espace(12.0);
        d.paragraphe(crate::conservation_fin::MENTION_SAUVEGARDES);
        Ok(d.octets())
    }

    // ───────────────────────────── Réquisitions ─────────────────────────────

    pub async fn requisitions_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RequisitionDto>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationRequisitionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT id, reference, autorite, recue_le, objet_type, objet_id, etat FROM cons_requisition
              WHERE etablissement_id = $1 ORDER BY etat = 'close', recue_le DESC, id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::with_capacity(rows.len());
        for r in rows {
            let id: Uuid = r.try_get("id").map_err(db)?;
            let remises: Vec<(String, String, DateTime<Utc>)> = sqlx::query_as(
                "SELECT nature, description, remis_le FROM cons_requisition_remise
                  WHERE etablissement_id = $1 AND requisition_id = $2 ORDER BY remis_le",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let (ot, oi): (String, Uuid) = (
                r.try_get("objet_type").map_err(db)?,
                r.try_get("objet_id").map_err(db)?,
            );
            v.push(RequisitionDto {
                id,
                reference: r.try_get("reference").map_err(db)?,
                autorite: r.try_get("autorite").map_err(db)?,
                recue_le: r.try_get("recue_le").map_err(db)?,
                libelle: self
                    .libelles_pour_acteur(&mut tx, etab, acteur, role, &[(ot, oi)])
                    .await?
                    .remove(0)
                    .0,
                etat: r.try_get("etat").map_err(db)?,
                remises: remises
                    .into_iter()
                    .map(|(nature, description, remis_le)| RequisitionRemiseDto {
                        nature,
                        description,
                        remis_le,
                    })
                    .collect(),
            });
        }
        tx.commit().await?;
        Ok(v)
    }

    /// RGP-293 — la réquisition et sa pièce ; le dossier de l'élève est protégé aussitôt.
    pub async fn requisition_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: RequisitionReq,
        piece: FichierRecu,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationRequisitionGerer)
            .await?;
        self.exiger_eleve_du_gel(etab, b.eleve_id).await?;
        let id = self
            .conservation_deposer_piece(etab, acteur, "requisition", piece)
            .await?;
        self.conservation_enregistrer_requisition(
            etab,
            acteur,
            role,
            crate::conservation_fin::RequisitionSaisie {
                reference: b.reference,
                autorite: b.autorite,
                recue_le: b.recue_le,
                objet_type: "eleve".into(),
                objet_id: b.eleve_id,
                piece_document_id: id,
            },
        )
        .await?;
        Ok(())
    }
}

fn dates_extremes(a: Option<NaiveDate>, b: Option<NaiveDate>) -> String {
    match (a, b) {
        (Some(a), Some(b)) if a == b => a.format("%d/%m/%Y").to_string(),
        (Some(a), Some(b)) => format!("du {} au {}", a.format("%d/%m/%Y"), b.format("%d/%m/%Y")),
        _ => "non connues".into(),
    }
}

pub(crate) fn meta(titre: &str) -> Meta {
    Meta {
        titre: titre.into(),
        ..Meta::default()
    }
}

pub(crate) fn tableau_pdf(d: &mut Document, lignes: &[(String, String)]) {
    for (k, v) in lignes {
        d.texte(k, Police::HelveticaGras, 10.5, Align::Gauche);
        d.paragraphe(v);
        d.espace(3.0);
    }
}

/// Lots lisibles, avec ce qui bloque l'exécution. `seul` : un lot précis.
async fn lots(
    c: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    seul: Option<Uuid>,
) -> Result<Vec<LotDto>, EntDbError> {
    let rows = sqlx::query(
        "SELECT l.id, l.categorie_code, l.sort_final, l.etat, l.visa_exige, l.validations_requises, l.jour_de_reference, l.execute_le,
                l.controle_le IS NOT NULL AS controle, l.controle_restants,
                (SELECT count(*) FROM cons_lot_validation v WHERE v.etablissement_id = $1 AND v.lot_id = l.id) AS vf,
                EXISTS (SELECT 1 FROM cons_lot_validation v WHERE v.etablissement_id = $1 AND v.lot_id = l.id AND v.par_compte_id = $2) AS moi,
                o.n, o.retires, o.a_verser, o.d, o.a, o.v, o.r,
                x.reference, x.date_visa, x.service,
                (SELECT count(*) FROM cons_lot_objet q WHERE q.etablissement_id = $1 AND q.lot_id = l.id AND q.retire_le IS NULL AND q.a_verser
                    AND NOT EXISTS (SELECT 1 FROM arc_versement_objet ao
                                      JOIN arc_versement av ON av.etablissement_id = ao.etablissement_id AND av.id = ao.versement_id
                                     WHERE ao.etablissement_id = $1 AND av.lot_id = l.id AND av.etat = 'accuse'
                                       AND ao.objet_type = q.objet_type AND ao.objet_id = q.objet_id)) AS a_accuser
           FROM cons_lot l
           LEFT JOIN cons_visa x ON x.etablissement_id = $1 AND x.lot_id = l.id
           CROSS JOIN LATERAL (
                SELECT count(*) FILTER (WHERE retire_le IS NULL) AS n, count(*) FILTER (WHERE retire_le IS NOT NULL) AS retires,
                       count(*) FILTER (WHERE retire_le IS NULL AND a_verser) AS a_verser,
                       count(*) FILTER (WHERE resultat = 'detruit') AS d, count(*) FILTER (WHERE resultat = 'anonymise') AS a,
                       count(*) FILTER (WHERE resultat = 'verse') AS v, count(*) FILTER (WHERE resultat = 'refuse') AS r
                  FROM cons_lot_objet WHERE etablissement_id = $1 AND lot_id = l.id) o
          WHERE l.etablissement_id = $1 AND ($3::uuid IS NULL OR l.id = $3)
          ORDER BY l.propose_le DESC, l.id LIMIT 200",
    )
    .bind(etab)
    .bind(acteur)
    .bind(seul)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    rows.iter()
        .map(|r| {
            let code: String = r.try_get("categorie_code").map_err(db)?;
            let g = genre(&code);
            let etat: String = r.try_get("etat").map_err(db)?;
            let sort: String = r.try_get("sort_final").map_err(db)?;
            let execute_le: Option<DateTime<Utc>> = r.try_get("execute_le").map_err(db)?;
            let a_accuser: i64 = r.try_get("a_accuser").map_err(db)?;
            let blocage = if g.is_none() {
                Some(SANS_GENRE.to_string())
            } else if a_accuser > 0 && !matches!(etat.as_str(), "execute" | "annule") {
                Some(format!("{a_accuser} dossier(s) gardé(s) pour les archives attendent l'accusé de réception du service d'archives."))
            } else {
                None
            };
            Ok(LotDto {
                id: r.try_get("id").map_err(db)?,
                libelle: categorie(&code).map_or_else(|| code.clone(), |c| c.libelle.to_string()),
                sort: if sort == "tri" && g.is_some_and(|g| g.objet_type == "eleve") { "versement".into() } else { g.map_or("destruction", |g| g.sort).into() },
                effet: g.map_or(SANS_GENRE, |g| g.effet).into(),
                categorie: code,
                visa_exige: r.try_get("visa_exige").map_err(db)?,
                validations_requises: r.try_get("validations_requises").map_err(db)?,
                validations_faites: r.try_get("vf").map_err(db)?,
                deja_valide_par_moi: r.try_get("moi").map_err(db)?,
                objets: r.try_get("n").map_err(db)?,
                objets_retires: r.try_get("retires").map_err(db)?,
                objets_a_verser: r.try_get("a_verser").map_err(db)?,
                jour_de_reference: r.try_get("jour_de_reference").map_err(db)?,
                visa: match r.try_get::<Option<String>, _>("reference").map_err(db)? {
                    None => None,
                    Some(reference) => Some(VisaDto {
                        reference,
                        date: r.try_get("date_visa").map_err(db)?,
                        service: r.try_get("service").map_err(db)?,
                    }),
                },
                resultat: match execute_le.filter(|_| etat == "execute") {
                    None => None,
                    Some(execute_le) => Some(LotResultatDto {
                        execute_le,
                        detruits: r.try_get("d").map_err(db)?,
                        anonymises: r.try_get("a").map_err(db)?,
                        verses: r.try_get("v").map_err(db)?,
                        refuses: r.try_get("r").map_err(db)?,
                        restants: r.try_get::<Option<i32>, _>("controle_restants").map_err(db)?.map(i64::from),
                    }),
                },
                etat,
                blocage,
            })
        })
        .collect()
}
