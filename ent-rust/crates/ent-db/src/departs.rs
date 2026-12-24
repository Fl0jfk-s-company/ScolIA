//! Départ d'un élève (EQ029, EQ034). L'annonce d'une famille (ou le secrétariat) **prépare** une
//! fiche ; la sortie n'est enregistrée qu'à la confirmation, qui ouvre la liste de ce qui reste à
//! faire. Les retours (CDI, matériel) et le solde se cochent seuls quand tout est rendu ou payé.

use chrono::NaiveDate;
use domain_eleve::{EtablissementScolarite, MotifSortie};
use ent_auth::Action;
use ent_types::finances::SortieBody;
use ent_types::inscriptions::{
    DepartConfirmationBody, DepartDto, DepartEcartBody, DepartLigneBody, DepartLigneDto,
    DepartSaisieBody,
};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide};
use crate::scolarite::ClotureScolarisation;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Lignes d'une fiche : (code, libellé). La même liste pour tous.
const LIGNES: [(&str, &str); 6] = [
    ("livres_cdi", "Livres du CDI rendus"),
    ("materiel", "Matériel prêté rendu"),
    ("badge_cles", "Badge, clés et chambre rendus"),
    ("solde", "Solde de la famille réglé"),
    ("certificat", "Certificat de fin de scolarité signé"),
    (
        "dossier_transmis",
        "Dossier transmis à l'établissement d'accueil",
    ),
];

/// Prépare la fiche (rejouable : une fiche en attente est mise à jour, jamais doublée).
/// Sans date annoncée : dernier jour de l'année scolaire en cours.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn preparer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    source: &str,
    date: Option<NaiveDate>,
    motif: Option<&str>,
    dossier: Option<Uuid>,
    actor: Uuid,
) -> Result<Uuid, EntDbError> {
    let date = match date {
        Some(d) => d,
        None => sqlx::query_scalar(
            "SELECT COALESCE(
                 (SELECT date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante LIMIT 1),
                 ent_aujourdhui_etab($1))",
        )
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?,
    };
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO ent_depart (id, etablissement_id, eleve_id, source, date_depart, motif, dossier_id, cree_par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (etablissement_id, eleve_id) WHERE statut = 'prepare'
         DO UPDATE SET date_depart = EXCLUDED.date_depart, motif = COALESCE(EXCLUDED.motif, ent_depart.motif),
                       dossier_id = COALESCE(EXCLUDED.dossier_id, ent_depart.dossier_id)
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(source)
    .bind(date)
    .bind(motif)
    .bind(dossier)
    .bind(actor)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(id)
}

/// Toute sortie enregistrée ailleurs (fiche de l'élève, scolarité, facturation) a sa liste de ce qui
/// reste à faire : on lit la date de sortie de l'élève, quel que soit le chemin qui l'a posée. La
/// fiche en attente passe confirmée, la date corrigée est reprise, le décès n'a pas de liste.
async fn rattacher_sorties_tx(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    const SORTIS: &str = "el.etablissement_id = $1 AND el.date_sortie IS NOT NULL
        AND el.date_sortie >= ent_aujourdhui_etab($1) - 365 AND coalesce(el.motif_sortie, '') <> 'deces'";
    let majs = [
        format!(
            "UPDATE ent_depart p SET statut = 'confirme', date_depart = el.date_sortie, traite_le = now()
               FROM ent_eleve el
              WHERE p.etablissement_id = $1 AND p.eleve_id = el.id AND p.statut = 'prepare' AND {SORTIS}"
        ),
        format!(
            "UPDATE ent_depart p SET date_depart = el.date_sortie
               FROM ent_eleve el
              WHERE p.etablissement_id = $1 AND p.eleve_id = el.id AND p.statut = 'confirme' AND {SORTIS}
                AND p.date_depart <> el.date_sortie AND abs(p.date_depart - el.date_sortie) <= 90"
        ),
        format!(
            "INSERT INTO ent_depart (id, etablissement_id, eleve_id, statut, source, date_depart, traite_le)
             SELECT gen_random_uuid(), $1, el.id, 'confirme', 'secretariat', el.date_sortie, now()
               FROM ent_eleve el
              WHERE {SORTIS} AND NOT EXISTS (SELECT 1 FROM ent_depart p
                    WHERE p.etablissement_id = $1 AND p.eleve_id = el.id AND p.statut = 'confirme'
                      AND abs(p.date_depart - el.date_sortie) <= 90)"
        ),
    ];
    // Deux écrans ouverts ensemble : une seule fiche par sortie.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('departs:' || $1::text, 0))")
        .bind(etab)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    for sql in &majs {
        sqlx::query(sql)
            .bind(etab)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    Ok(())
}

/// Écarte la fiche en attente d'un dossier (la famille revient sur sa réponse).
pub(crate) async fn ecarter_du_dossier_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
    motif: &str,
    actor: Uuid,
) -> Result<bool, EntDbError> {
    let r = sqlx::query(
        "UPDATE ent_depart SET statut = 'ecarte', ecarte_motif = $3, traite_par = $4, traite_le = now()
          WHERE etablissement_id = $1 AND dossier_id = $2 AND statut = 'prepare'",
    )
    .bind(etab)
    .bind(dossier)
    .bind(motif)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.rows_affected() > 0)
}

fn pluriel(n: i64, un: &str, plusieurs: &str) -> String {
    if n > 1 {
        format!("{n} {plusieurs}")
    } else {
        format!("{n} {un}")
    }
}

/// État affiché d'une ligne : le choix saisi l'emporte ; sinon une ligne calculable est faite
/// quand il ne reste rien, à faire sinon.
fn etat_ligne(code: &str, saisi: Option<&str>, restant: Option<i64>) -> (String, Option<String>) {
    let detail = restant.filter(|n| *n > 0).map(|n| match code {
        "livres_cdi" => pluriel(n, "livre à rendre", "livres à rendre"),
        "materiel" => pluriel(n, "objet à rendre", "objets à rendre"),
        _ => pluriel(n, "facture non soldée", "factures non soldées"),
    });
    let statut = saisi.unwrap_or(match restant {
        Some(0) => "fait",
        _ => "a_faire",
    });
    (statut.to_string(), detail)
}

impl PgEnt {
    async fn depart_exiger(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, actor, role, Action::ElevesSortie)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Passe la fiche d'un statut à l'autre ; conflit si elle n'y est plus.
    async fn depart_changer_statut(
        &self,
        etab: Uuid,
        id: Uuid,
        de: &str,
        vers: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_depart SET statut = $4 WHERE etablissement_id = $1 AND id = $2 AND statut = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(de)
        .bind(vers)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Fiches en attente, puis confirmées (les plus récentes d'abord).
    pub async fn departs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DepartDto>, EntDbError> {
        self.depart_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        rattacher_sorties_tx(&mut tx, etab).await?;
        let lignes = sqlx::query(
            "SELECT p.id, p.eleve_id, btrim(el.nom || ' ' || el.prenom) AS eleve, el.classe, p.statut,
                    p.source, p.date_depart, p.motif, p.etablissement_accueil,
                    (SELECT count(*) FROM ent_eleve_lien_actif l
                      WHERE l.etablissement_id = p.etablissement_id AND l.eleve_id = p.eleve_id
                        AND l.autorite_parentale) > 1 AS partagee,
                    (SELECT count(*) FROM ent_pret x JOIN ent_personne pe
                        ON pe.id = x.emprunteur_personne_id AND pe.etablissement_id = x.etablissement_id
                      WHERE x.etablissement_id = p.etablissement_id AND pe.eleve_id = p.eleve_id AND x.etat = 'ouvert') AS livres,
                    (SELECT count(*) FROM ent_materiel_pret m
                      WHERE m.etablissement_id = p.etablissement_id AND m.eleve_id = p.eleve_id AND m.retour_le IS NULL) AS materiel,
                    (SELECT count(DISTINCT f.id) FROM ent_fac_facture f JOIN ent_fac_ligne fl ON fl.facture_id = f.id
                      WHERE f.etablissement_id = p.etablissement_id AND fl.eleve_id = p.eleve_id AND f.statut = 'emise') AS factures
               FROM ent_depart p
               JOIN ent_eleve el ON el.id = p.eleve_id AND el.etablissement_id = p.etablissement_id
              WHERE p.etablissement_id = $1 AND p.statut <> 'ecarte'
                AND (p.statut = 'prepare' OR el.date_sortie IS NOT NULL)
              ORDER BY (p.statut = 'prepare') DESC, p.date_depart DESC, eleve LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let saisies: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
            "SELECT depart_id, code, statut, motif FROM ent_depart_ligne WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|r| {
                let id: Uuid = r.get("id");
                let statut: String = r.get("statut");
                let fiche = if statut == "confirme" {
                    LIGNES
                        .iter()
                        .map(|(code, libelle)| {
                            let saisie = saisies.iter().find(|s| s.0 == id && s.1 == *code);
                            let restant = match *code {
                                "livres_cdi" => Some(r.get::<i64, _>("livres")),
                                "materiel" => Some(r.get::<i64, _>("materiel")),
                                "solde" => Some(r.get::<i64, _>("factures")),
                                _ => None,
                            };
                            let (statut, detail) =
                                etat_ligne(code, saisie.map(|s| s.2.as_str()), restant);
                            DepartLigneDto {
                                code: (*code).to_string(),
                                libelle: (*libelle).to_string(),
                                statut,
                                detail,
                                motif: saisie.and_then(|s| s.3.clone()),
                            }
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                DepartDto {
                    id,
                    eleve_id: r.get("eleve_id"),
                    eleve: r.get("eleve"),
                    classe: r.get("classe"),
                    statut,
                    source: r.get("source"),
                    date_depart: r.get("date_depart"),
                    motif: r.get("motif"),
                    etablissement_accueil: r.get("etablissement_accueil"),
                    autorite_partagee: r.get("partagee"),
                    lignes: fiche,
                }
            })
            .collect())
    }

    pub async fn saisir_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DepartSaisieBody,
    ) -> Result<Uuid, EntDbError> {
        self.depart_exiger(etab, actor, role).await?;
        let motif = b.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 1000) {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let present: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 AND date_sortie IS NULL)",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !present {
            return Err(introuvable());
        }
        let id = preparer_tx(
            &mut tx,
            etab,
            b.eleve_id,
            "secretariat",
            Some(b.date_depart),
            motif,
            None,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Confirme le départ : enregistre la sortie (compte, cantine, internat et classe suivent) puis
    /// ouvre la liste de ce qui reste à faire.
    pub async fn confirmer_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DepartConfirmationBody,
    ) -> Result<(), EntDbError> {
        self.depart_exiger(etab, actor, role).await?;
        let motif = MotifSortie::parse(&b.motif_code)
            .filter(|m| *m != MotifSortie::Deces)
            .ok_or_else(invalide)?;
        let accueil = b
            .etablissement_accueil
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if accueil.is_some_and(|a| a.chars().count() > 200) {
            return Err(invalide());
        }
        let fiche: Option<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT eleve_id, statut, motif FROM ent_depart WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let Some((eleve, statut, _)) = fiche else {
            return Err(introuvable());
        };
        if statut != "prepare" {
            return Err(conflit());
        }
        // La fiche est prise **avant** la sortie : si la famille revient au même instant sur son annonce, une seule des deux
        // actions passe. Une sortie refusée la rend.
        self.depart_changer_statut(etab, id, "prepare", "confirme").await?;
        let sortie = self
            .cloturer_scolarisation(
                role,
                ClotureScolarisation {
                    etablissement_id: etab,
                    eleve_id: eleve,
                    date_sortie: b.date_depart,
                    motif,
                    motif_libre: None,
                    destination: EtablissementScolarite {
                        uai: None,
                        libelle: accueil.map(str::to_string),
                        type_: None,
                    },
                    exeat_document_id: None,
                    acteur: Some(actor),
                },
            )
            .await;
        let sortie = match sortie {
            Ok(_) => Ok(()),
            // Fiche sans scolarisation datée (reprise ancienne) : la sortie simple.
            Err(EntDbError::ConflitDossier(m)) if m.starts_with("aucune scolarisation") => self
                .enregistrer_sortie_for_actor(
                    etab,
                    actor,
                    role,
                    eleve,
                    &SortieBody {
                        date_sortie: b.date_depart,
                        motif: Some(b.motif_code.clone()),
                    },
                )
                .await
                .map(|_| ()),
            Err(e) => Err(e),
        };
        if let Err(e) = sortie {
            self.depart_changer_statut(etab, id, "confirme", "prepare").await?;
            return Err(e);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_depart SET date_depart = $3, etablissement_accueil = $4, traite_par = $5, traite_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'confirme'",
        )
        .bind(etab)
        .bind(id)
        .bind(b.date_depart)
        .bind(accueil)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn ecarter_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DepartEcartBody,
    ) -> Result<(), EntDbError> {
        self.depart_exiger(etab, actor, role).await?;
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 500 {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_depart SET statut = 'ecarte', ecarte_motif = $3, traite_par = $4, traite_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'prepare'",
        )
        .bind(etab)
        .bind(id)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Coche une ligne. « Sans objet » exige un motif.
    pub async fn cocher_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        code: &str,
        b: &DepartLigneBody,
    ) -> Result<(), EntDbError> {
        self.depart_exiger(etab, actor, role).await?;
        let motif = b.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if !LIGNES.iter().any(|l| l.0 == code)
            || !matches!(b.statut.as_str(), "a_faire" | "fait" | "sans_objet")
            || (b.statut == "sans_objet" && motif.is_none())
            || motif.is_some_and(|m| m.chars().count() > 500)
        {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let confirme: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_depart WHERE etablissement_id = $1 AND id = $2 AND statut = 'confirme')",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !confirme {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_depart_ligne (etablissement_id, depart_id, code, statut, motif, maj_par)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (depart_id, code) DO UPDATE
                SET statut = EXCLUDED.statut, motif = EXCLUDED.motif, maj_par = EXCLUDED.maj_par, maj_le = now()",
        )
        .bind(etab)
        .bind(id)
        .bind(code)
        .bind(&b.statut)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etat_des_lignes() {
        assert_eq!(
            etat_ligne("livres_cdi", None, Some(0)),
            ("fait".into(), None)
        );
        assert_eq!(
            etat_ligne("livres_cdi", None, Some(2)),
            ("a_faire".into(), Some("2 livres à rendre".into()))
        );
        assert_eq!(
            etat_ligne("certificat", None, None),
            ("a_faire".into(), None)
        );
        assert_eq!(
            etat_ligne("solde", Some("sans_objet"), Some(1)).0,
            "sans_objet"
        );
    }
}
