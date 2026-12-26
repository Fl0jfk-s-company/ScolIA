//! Socle 23, lot B2 « préparation du conseil » (`docs/socles/23_BULLETINS.md` §7.3, §15, BUL-121 à BUL-126).
//!
//! * **BUL-125** un avis par professeur et par élève, **BUL-124** une note au président pour un professeur absent ;
//!   les deux se déposent (et se remplacent) jusqu'à l'ouverture de la séance : le déclencheur
//!   `cns_preparation_garde` le garantit en base, le service le dit avant ;
//! * **R-B5** une note au président n'est lisible que de son auteur et du président effectif : ni le secrétariat, ni
//!   un collègue, ni la direction qui ne préside pas ; elle n'a pas de vue séance ;
//! * **BUL-122** les élèves « à discuter » : motifs d'une liste fermée, jamais de texte ni d'auteur dans la liste ;
//! * **BUL-126** l'état de préparation ne donne que des nombres (relance en un geste côté présentation) ;
//! * les droits : `conseils.preparer` **et** être acteur de ce conseil (président effectif, professeur principal,
//!   professeur ou CPE convoqué, chef d'établissement) ; le secrétariat n'a pas cette action ;
//! * les événements ne portent que des identifiants et des codes, jamais un texte (R-V17).
//!
//! Hors de ce lot (suite de B2, une fois les socles 21 et 22 versés) : dossier en un clic (moyennes, synthèses,
//! assiduité, « ce qui a changé »), propositions en brouillon (B3, `cns_examen`), fiche de dialogue (B8).

use crate::conseils_b1::date_arret;
use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::conseil_planif::{self as regles, DelegationPresidence, EtatConseil};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::conseils::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

pub const NATURES_AVIS: [&str; 2] = ["avis", "note_president"];
pub const MOTIFS_MARQUAGE: [&str; 7] = [
    "difficultes",
    "progres",
    "comportement",
    "assiduite",
    "orientation",
    "famille",
    "autre",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Texte d'un avis : 600 caractères au plus, non vide, sans caractère de contrôle hors saut de ligne.
fn texte_avis(v: &str) -> Result<String, EntDbError> {
    let normalise = v.replace("\r\n", "\n");
    let t = normalise.trim();
    if t.is_empty() || t.chars().count() > 600 || t.chars().any(|c| c.is_control() && c != '\n') {
        return Err(refus(
            "texte obligatoire (600 caractères au plus, sans caractère de contrôle)",
        ));
    }
    Ok(t.to_string())
}

/// Ce que les gestes de préparation savent d'un conseil.
pub(crate) struct Contexte {
    pub(crate) classe_id: Uuid,
    pub(crate) periode_id: Uuid,
    pub(crate) debut: DateTime<Utc>,
    pub(crate) etat: String,
}

/// Président effectif d'un conseil à l'instant `a` (délégation la plus récente en cours, sinon le président désigné).
pub(crate) async fn president_a(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    designe: Uuid,
    serie: Option<Uuid>,
    a: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    let l: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT delegue_user_id, du, au, cree_le FROM cns_delegation \
          WHERE etablissement_id = $1 AND (conseil_id = $2 OR ($3::uuid IS NOT NULL AND serie_id = $3))",
    )
    .bind(etab)
    .bind(id)
    .bind(serie)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let dels: Vec<DelegationPresidence> = l
        .into_iter()
        .map(|(delegue, du, au, creee_le)| DelegationPresidence {
            delegue,
            du,
            au,
            creee_le,
        })
        .collect();
    Ok(regles::president_effectif(designe, &dels, a))
}

impl PgEnt {
    /// `conseils.preparer` puis appartenance au conseil. Verrouille la ligne du conseil en partage : l'état lu ne
    /// bouge plus jusqu'à la fin de la transaction. Renvoie le contexte et si l'acteur préside.
    pub(crate) async fn exiger_acteur_du_conseil(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(Contexte, bool), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConseilsPreparer)
            .await?;
        let (classe_id, periode_id, debut, etat, designe, serie): (
            Uuid,
            Uuid,
            DateTime<Utc>,
            String,
            Uuid,
            Option<Uuid>,
        ) = sqlx::query_as(
            "SELECT classe_id, periode_id, debut, etat, president_user_id, serie_id FROM cns_conseil \
              WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let president = president_a(&mut *tx, etab, conseil, designe, serie, maintenant).await?;
        let preside = president == actor;
        let acteur = preside
            || designe == actor
            || self
                .fin_exiger(etab, actor, role, Action::ConseilsDeleguer)
                .await
                .is_ok()
            || sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM cns_participant WHERE etablissement_id = $1 AND conseil_id = $2 \
                    AND user_id = $3 AND role IN ('president', 'pp', 'professeur', 'cpe'))",
            )
            .bind(etab)
            .bind(conseil)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !acteur {
            return Err(EntDbError::Forbidden);
        }
        Ok((
            Contexte {
                classe_id,
                periode_id,
                debut,
                etat,
            },
            preside,
        ))
    }

    /// L'élève est dans la classe du conseil à la date d'arrêt (sinon, au début du conseil).
    pub(crate) async fn exiger_eleve_de_la_classe(
        tx: &mut PgConnection,
        etab: Uuid,
        c: &Contexte,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let jour = date_arret(&mut *tx, etab, c.periode_id, c.classe_id)
            .await?
            .unwrap_or_else(|| c.debut.date_naive());
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.classe_id = $2 \
                AND a.eleve_id = $3 AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4))",
        )
        .bind(etab)
        .bind(c.classe_id)
        .bind(eleve)
        .bind(jour)
        .fetch_one(tx)
        .await
        .map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(refus("cet élève n'est pas dans la classe de ce conseil"))
        }
    }

    fn exiger_preparation_ouverte(c: &Contexte) -> Result<(), EntDbError> {
        if EtatConseil::depuis_code(&c.etat).is_some_and(EtatConseil::est_modifiable) {
            Ok(())
        } else {
            Err(conflit(
                "la préparation est fermée : le conseil est en séance, tenu, clos ou annulé",
            ))
        }
    }

    // ───────────────────────── Ouverture de la préparation ─────────────────────────

    /// Passe un conseil de « planifie » à « prepare » (BUL-120) : la préparation est ouverte, la date n'est plus négociable
    /// sans retour à « planifie ». Le journal des transitions garde la trace.
    pub async fn ouvrir_preparation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat,): (String,) = sqlx::query_as(
            "SELECT etat FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "planifie" {
            return Err(conflit(
                "la préparation ne s'ouvre que pour un conseil planifié",
            ));
        }
        sqlx::query(
            "UPDATE cns_conseil SET etat = 'prepare', motif_etat_texte = NULL, version = version + 1, \
                    modifie_par = $3, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(conseil)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_PREPARATION_OUVERTE,
            AggregateKind::Conseil,
            conseil,
            None,
            json!({ "conseil_id": conseil }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    // ───────────────────────── Avis et notes au président (BUL-124, BUL-125) ─────────────────────────

    /// Dépose (ou remplace) l'avis ou la note au président de l'acteur pour un élève de la classe.
    pub async fn deposer_avis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &AvisSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<AvisDto, EntDbError> {
        if !NATURES_AVIS.contains(&b.nature.as_str()) {
            return Err(refus("nature inconnue : « avis » ou « note_president »"));
        }
        let texte = texte_avis(&b.texte)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (c, _) = self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, conseil, maintenant)
            .await?;
        Self::exiger_preparation_ouverte(&c)?;
        Self::exiger_eleve_de_la_classe(&mut tx, etab, &c, b.eleve_id).await?;
        let (id, modifie_le): (Uuid, DateTime<Utc>) = sqlx::query_as(
            "INSERT INTO cns_avis_professeur (id, etablissement_id, conseil_id, eleve_id, auteur_user_id, nature, texte, cree_le, modifie_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$8) \
             ON CONFLICT (etablissement_id, conseil_id, eleve_id, auteur_user_id, nature) \
             DO UPDATE SET texte = EXCLUDED.texte, modifie_le = EXCLUDED.modifie_le \
             RETURNING id, modifie_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(conseil)
        .bind(b.eleve_id)
        .bind(actor)
        .bind(&b.nature)
        .bind(&texte)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Une note au président ne laisse aucun événement : qui écrit sur quel élève reste confidentiel (R-B5).
        if b.nature == "avis" {
            publier(
                &mut tx,
                etab,
                types::CONSEILS_AVIS_DEPOSE,
                AggregateKind::Conseil,
                conseil,
                None,
                json!({ "conseil_id": conseil, "eleve_id": b.eleve_id, "nature": b.nature }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(AvisDto {
            id,
            eleve_id: b.eleve_id,
            auteur_user_id: actor,
            nature: b.nature.clone(),
            texte,
            modifie_le,
        })
    }

    /// Retire son propre avis ou sa propre note (jamais ceux d'un autre).
    pub async fn retirer_avis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        eleve: Uuid,
        nature: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !NATURES_AVIS.contains(&nature) {
            return Err(refus("nature inconnue : « avis » ou « note_president »"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (c, _) = self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, conseil, maintenant)
            .await?;
        Self::exiger_preparation_ouverte(&c)?;
        let n = sqlx::query(
            "DELETE FROM cns_avis_professeur WHERE etablissement_id = $1 AND conseil_id = $2 AND eleve_id = $3 \
                AND auteur_user_id = $4 AND nature = $5",
        )
        .bind(etab)
        .bind(conseil)
        .bind(eleve)
        .bind(actor)
        .bind(nature)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Avis lisibles par l'acteur : tous les avis du conseil ; les notes au président seulement si l'acteur en est
    /// l'auteur ou préside (R-B5). Filtre facultatif par élève.
    pub async fn lister_avis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        eleve: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AvisDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, preside) = self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, conseil, maintenant)
            .await?;
        let l: Vec<(Uuid, Uuid, Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, eleve_id, auteur_user_id, nature, texte, modifie_le FROM cns_avis_professeur \
              WHERE etablissement_id = $1 AND conseil_id = $2 AND ($3::uuid IS NULL OR eleve_id = $3) \
                AND (nature = 'avis' OR auteur_user_id = $4 OR $5) \
              ORDER BY eleve_id, nature, modifie_le, id LIMIT 2000",
        )
        .bind(etab)
        .bind(conseil)
        .bind(eleve)
        .bind(actor)
        .bind(preside)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, eleve_id, auteur_user_id, nature, texte, modifie_le)| AvisDto {
                    id,
                    eleve_id,
                    auteur_user_id,
                    nature,
                    texte,
                    modifie_le,
                },
            )
            .collect())
    }

    // ───────────────────────── Élèves à discuter (BUL-122) ─────────────────────────

    /// Marque un élève « à discuter » pour un motif ; le refaire ne change rien.
    pub async fn marquer_eleve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &MarquageSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !MOTIFS_MARQUAGE.contains(&b.motif_code.as_str()) {
            return Err(refus("motif de marquage inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (c, _) = self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, conseil, maintenant)
            .await?;
        Self::exiger_preparation_ouverte(&c)?;
        Self::exiger_eleve_de_la_classe(&mut tx, etab, &c, b.eleve_id).await?;
        sqlx::query(
            "INSERT INTO cns_marquage (id, etablissement_id, conseil_id, eleve_id, auteur_user_id, motif_code, cree_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(conseil)
        .bind(b.eleve_id)
        .bind(actor)
        .bind(&b.motif_code)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Retire son propre marquage.
    pub async fn demarquer_eleve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &MarquageSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (c, _) = self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, conseil, maintenant)
            .await?;
        Self::exiger_preparation_ouverte(&c)?;
        let n = sqlx::query(
            "DELETE FROM cns_marquage WHERE etablissement_id = $1 AND conseil_id = $2 AND eleve_id = $3 \
                AND auteur_user_id = $4 AND motif_code = $5",
        )
        .bind(etab)
        .bind(conseil)
        .bind(b.eleve_id)
        .bind(actor)
        .bind(&b.motif_code)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Les élèves à discuter, les plus marqués d'abord (BUL-138 : ils passent en premier en séance).
    pub async fn lister_a_discuter_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<EleveADiscuterDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_acteur_du_conseil(&mut tx, etab, actor, role, conseil, maintenant)
            .await?;
        let l: Vec<(Uuid, Vec<String>, i64)> = sqlx::query_as(
            "SELECT eleve_id, array_agg(DISTINCT motif_code ORDER BY motif_code), count(DISTINCT auteur_user_id) \
               FROM cns_marquage WHERE etablissement_id = $1 AND conseil_id = $2 \
              GROUP BY eleve_id ORDER BY 3 DESC, eleve_id",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(eleve_id, motifs, nb_marqueurs)| EleveADiscuterDto {
                eleve_id,
                motifs,
                nb_marqueurs,
            })
            .collect())
    }

    // ───────────────────────── État de préparation (BUL-126) ─────────────────────────

    /// Des nombres seulement : effectif, élèves ayant un avis ou un marquage, notes déposées, professeurs convoqués qui
    /// n'ont encore déposé aucun avis (base de la relance). Lisible de la planification et des acteurs du conseil.
    pub async fn etat_preparation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<EtatPreparationDto, EntDbError> {
        let planif = self
            .fin_exiger(etab, actor, role, Action::ConseilsPlanifier)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Les acteurs du conseil voient tous les nombres ; la planification seule (secrétariat) n'a pas le nombre de notes.
        let (c, acteur) = match self
            .exiger_acteur_du_conseil(&mut tx, etab, actor, role, conseil, maintenant)
            .await
        {
            Ok((c, _)) => (c, true),
            Err(EntDbError::Forbidden) if planif => {
                let (classe_id, periode_id, debut, etat): (Uuid, Uuid, DateTime<Utc>, String) =
                    sqlx::query_as(
                        "SELECT classe_id, periode_id, debut, etat FROM cns_conseil \
                          WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(etab)
                    .bind(conseil)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?
                    .ok_or_else(introuvable)?;
                (
                    Contexte {
                        classe_id,
                        periode_id,
                        debut,
                        etat,
                    },
                    false,
                )
            }
            Err(e) => return Err(e),
        };
        let jour = date_arret(&mut tx, etab, c.periode_id, c.classe_id)
            .await?
            .unwrap_or_else(|| c.debut.date_naive());
        let (effectif, avec_avis, marques, notes, convoques, sans_avis): (i64, i64, i64, i64, i64, i64) =
            sqlx::query_as(
                "SELECT \
                   (SELECT count(DISTINCT a.eleve_id) FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.classe_id = $3 \
                      AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)), \
                   (SELECT count(DISTINCT eleve_id) FROM cns_avis_professeur WHERE etablissement_id = $1 AND conseil_id = $2 AND nature = 'avis'), \
                   (SELECT count(DISTINCT eleve_id) FROM cns_marquage WHERE etablissement_id = $1 AND conseil_id = $2), \
                   (SELECT count(*) FROM cns_avis_professeur WHERE etablissement_id = $1 AND conseil_id = $2 AND nature = 'note_president'), \
                   (SELECT count(DISTINCT user_id) FROM cns_participant WHERE etablissement_id = $1 AND conseil_id = $2 AND role IN ('professeur', 'pp')), \
                   (SELECT count(DISTINCT p.user_id) FROM cns_participant p WHERE p.etablissement_id = $1 AND p.conseil_id = $2 \
                      AND p.role IN ('professeur', 'pp') AND NOT EXISTS (SELECT 1 FROM cns_avis_professeur v \
                        WHERE v.etablissement_id = p.etablissement_id AND v.conseil_id = p.conseil_id \
                          AND v.auteur_user_id = p.user_id AND v.nature = 'avis'))",
            )
            .bind(etab)
            .bind(conseil)
            .bind(c.classe_id)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        Ok(EtatPreparationDto {
            conseil_id: conseil,
            etat: c.etat,
            effectif,
            eleves_avec_avis: avec_avis,
            eleves_marques: marques,
            notes_au_president: if acteur { notes } else { 0 },
            professeurs_convoques: convoques,
            professeurs_sans_avis: sans_avis,
        })
    }
}
