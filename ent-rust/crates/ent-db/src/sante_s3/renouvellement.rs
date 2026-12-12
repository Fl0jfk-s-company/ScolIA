//! Socle 34 santé, lot S3b : renouvellement des PAI, reconduction provisoire, tableau de rentrée, vue du chef avec
//! signature en série et relevé de conformité, adultes formés (`34_SANTE.md` §10.6, §14.6, §30.10 ; SAN-184, 185,
//! 191, 313, 314, 321 ; S-188 ; CS-05, CS-23). Migration 6414.
//!
//! - **Reconduction provisoire** (SAN-184) : le cercle maintient les soins d'un PAI **en vigueur** jusqu'à une date
//!   proche (deux mois au plus) dans l'attente de l'ordonnance ; le médecin la revoit (S-188). La date couverte se lit
//!   par `ent_san_pai_valide_jusqu` (R-S22).
//! - **Renouvellement** (SAN-185) : avis U0 à la famille quand l'échéance du PAI ou la couverture du volet soins arrive
//!   à 30 jours, une fois par date.
//! - **Tableau de rentrée** (SAN-191) et **relevé de conformité** (SAN-313) : sans aucun contenu médical.
//! - **Vue du chef** : les versions que le médecin a signées et que le chef n'a pas signées ; **signature en série**
//!   (SAN-314) : une confirmation par PAI (identifiant, version, empreinte), le résultat de chacune rendu.
//! - **Adultes formés** (SAN-321) : membres du personnel, lus par la fiche d'urgence (noms seulement).
//! - **Majorité** (CS-05) : le tableau de rentrée signale la signature de l'élève majeur à recueillir ; la version
//!   à lui proposer se prépare par `recopie` de la version en vigueur.

use std::collections::HashSet;

use ent_auth::Action;

use super::*;
use crate::ntf::catalogue::PAI_A_RENOUVELER;

pub const MOTIFS_RECONDUCTION: [&str; 3] =
    ["rentree", "autre_etablissement", "ordonnance_en_attente"];
/// Une reconduction provisoire dure deux mois au plus (S-188, défaut prudent).
pub const RECONDUCTION_MAX_JOURS: i64 = 62;
/// Avis de renouvellement à J-30.
pub const RENOUVELLEMENT_JOURS: i64 = 30;
/// Un lot de signatures en série : 100 PAI au plus.
pub const SERIE_MAX: usize = 100;

// ── Entrées et vues ────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Deserialize)]
pub struct Reconduire {
    pub jusqu_au: NaiveDate,
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterFormation {
    pub adulte_user_id: Uuid,
    pub formee_le: NaiveDate,
    #[serde(default)]
    pub valable_jusqu: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SerieItem {
    pub pai_id: Uuid,
    pub version: i32,
    pub empreinte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatSerie {
    pub pai_id: Uuid,
    pub ok: bool,
    pub erreur: Option<String>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneRentree {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    pub version_en_vigueur: Option<i32>,
    pub version_a_signer: Option<i32>,
    /// Aucune version écrite : le médecin a à rédiger.
    pub a_rediger: bool,
    pub signatures_version_ouverte: Vec<String>,
    pub ordonnance_requise: bool,
    pub couvert_jusqu: Option<NaiveDate>,
    pub echeance: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub reconduction_a_revoir: bool,
    pub trousse_presente: bool,
    /// L'élève est devenu majeur et n'a pas signé la version en vigueur (CS-05).
    pub majeur_a_signer: bool,
    #[sqlx(skip)]
    pub a_signer: bool,
    #[sqlx(skip)]
    pub ordonnance_attendue: bool,
    #[sqlx(skip)]
    pub a_renouveler: bool,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneReleve {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub etat: String,
    pub version_en_vigueur: Option<i32>,
    pub parties_signees: Vec<String>,
    pub consignes_publiees: i64,
    pub trousse_presente: bool,
    pub ordonnance_requise: bool,
    pub couvert_jusqu: Option<NaiveDate>,
    pub adultes_formes: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneAChef {
    pub pai_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub version: i32,
    pub empreinte: String,
    pub sorties: String,
    pub signatures: Vec<String>,
}

// ── Lectures partagées avec la vue du PAI et la fiche d'urgence ────────────────────────────────────────────

pub(super) async fn formations_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    pai_id: Uuid,
    j: NaiveDate,
) -> Result<Vec<FormationVue>, EntDbError> {
    let l: Vec<(Uuid, Uuid, Option<String>, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT f.id, f.adulte_user_id, u.display_name, f.formee_le, f.valable_jusqu
           FROM ent_san_pai_formation f LEFT JOIN ent_user u ON u.id = f.adulte_user_id
          WHERE f.etablissement_id = $1 AND f.pai_id = $2 AND f.retire_le IS NULL
            AND EXISTS (SELECT 1 FROM ent_membership m WHERE m.user_id = f.adulte_user_id
                          AND m.etablissement_id = f.etablissement_id AND m.role NOT IN ('parent', 'eleve'))
          ORDER BY f.formee_le, f.id",
    )
    .bind(etab)
    .bind(pai_id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, adulte_user_id, nom, formee_le, valable_jusqu)| FormationVue {
                id,
                adulte_user_id,
                nom: nom
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| "Adulte".into()),
                formee_le,
                valable_jusqu,
                valide: formee_le <= j && valable_jusqu.is_none_or(|v| v >= j),
            },
        )
        .collect())
}

pub(super) async fn reconductions_vue(
    conn: &mut PgConnection,
    etab: Uuid,
    pai_id: Uuid,
) -> Result<Vec<ReconductionVue>, EntDbError> {
    let l: Vec<(String, NaiveDate, NaiveDate, bool)> = sqlx::query_as(
        "SELECT motif, debut, jusqu_au, revue_le IS NOT NULL FROM ent_san_pai_reconduction
          WHERE etablissement_id = $1 AND pai_id = $2 ORDER BY debut, id",
    )
    .bind(etab)
    .bind(pai_id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(motif, debut, jusqu_au, revue)| ReconductionVue {
            motif,
            debut,
            jusqu_au,
            revue,
        })
        .collect())
}

/// Adultes formés valides au jour `j` pour le PAI en vigueur de l'élève (fiche d'urgence) : noms seulement.
pub(crate) async fn adultes_formes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
    j: NaiveDate,
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT btrim(u.display_name) FROM ent_san_pai_formation f
           JOIN ent_san_pai p ON p.etablissement_id = f.etablissement_id AND p.id = f.pai_id AND p.etat = 'en_vigueur'
           JOIN ent_user u ON u.id = f.adulte_user_id
           JOIN ent_membership m ON m.user_id = f.adulte_user_id AND m.etablissement_id = f.etablissement_id
                                AND m.role NOT IN ('parent', 'eleve')
          WHERE f.etablissement_id = $1 AND p.eleve_id = ANY ($2) AND f.retire_le IS NULL AND f.formee_le <= $3
            AND (p.au IS NULL OR p.au >= $3)
            AND (f.valable_jusqu IS NULL OR f.valable_jusqu >= $3) AND btrim(COALESCE(u.display_name, '')) <> ''
          ORDER BY 1",
    )
    .bind(etab)
    .bind(eleves)
    .bind(j)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn erreur_courte(e: &EntDbError) -> String {
    match e {
        // Même message pour « inexistant » et « hors portée » : la série ne révèle l'existence d'aucun PAI.
        EntDbError::Forbidden => "PAI introuvable ou non autorisé.".into(),
        EntDbError::Refus(_, m) => (*m).to_string(),
        EntDbError::Domain(domain_eleve::DomainError::NotFound) => {
            "PAI introuvable ou non autorisé.".into()
        }
        _ => "Erreur : réessayez.".into(),
    }
}

const PARTIES_SIGNEES: &str = "COALESCE(ARRAY(SELECT DISTINCT s.partie FROM ent_san_pai_signature s
                                    JOIN ent_san_pai_version vo ON vo.etablissement_id = s.etablissement_id AND vo.id = s.version_id
                                   WHERE vo.etablissement_id = p.etablissement_id AND vo.pai_id = p.id
                                     AND {COND} ORDER BY 1), '{}'::text[])";

const TROUSSE: &str = "EXISTS (SELECT 1 FROM ent_san_trousse t WHERE t.etablissement_id = p.etablissement_id
                        AND t.eleve_id = p.eleve_id AND t.nature = 'eleve' AND t.etat IN ('presente', 'sortie'))";

impl PgEnt {
    /// Lecteur d'une liste de PAI sans contenu : le cercle (tout) ou la direction qui gère l'accompagnement (ses
    /// élèves). Niveau N-1 exigé.
    pub(super) async fn s3b_lecteur(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        direction_seule: bool,
    ) -> Result<(bool, Option<HashSet<Uuid>>), EntDbError> {
        let cercle = self
            .s3_soignant(conn, etab, acteur, role, &SOIGNANTS)
            .await?;
        exiger_n1(conn, etab).await?;
        if cercle && !direction_seule {
            return Ok((true, None));
        }
        // Un rôle autre que la direction n'a rien ici ; la direction voit les seuls élèves de sa portée
        // `accompagnement.gerer` (vide sans le droit). Tout se lit sur la connexion de la transaction.
        if Role::parse(role) != Some(Role::Direction) {
            return Err(EntDbError::Forbidden);
        }
        let autorises = self
            .eleves_autorises_conn(conn, etab, acteur, role, Action::AccompagnementGerer)
            .await?;
        Ok((false, autorises))
    }

    /// Retire des lignes les élèves hors portée de la direction ou à fiche protégée (E6).
    pub(super) async fn s3b_filtrer<T>(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cercle: bool,
        autorises: &Option<HashSet<Uuid>>,
        mut lignes: Vec<T>,
        eleve: impl Fn(&T) -> Uuid,
    ) -> Result<Vec<T>, EntDbError> {
        if cercle {
            return Ok(lignes);
        }
        if let Some(ens) = autorises {
            lignes.retain(|l| ens.contains(&eleve(l)));
        }
        let ids: Vec<Uuid> = lignes.iter().map(&eleve).collect();
        let profil = self.profil_champs_conn(conn, etab, acteur, role).await?;
        let caches = self
            .proteges_caches_conn(conn, etab, role, &profil, &ids)
            .await?;
        lignes.retain(|l| !caches.contains(&eleve(l)));
        Ok(lignes)
    }

    // ── Reconduction provisoire ────────────────────────────────────────────────────────────────────────────

    /// Reconduire provisoirement les soins d'un PAI en vigueur (SAN-184, CS-23) : deux mois au plus, motif codé.
    pub async fn sante_pai_reconduire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        r: Reconduire,
    ) -> Result<PaiVue, EntDbError> {
        if !MOTIFS_RECONDUCTION.contains(&r.motif.as_str()) {
            return Err(invalide(
                "Motif : rentrée, arrivée d'un autre établissement ou ordonnance en attente.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        if p.etat != "en_vigueur" {
            return Err(conflit(
                "Seul un PAI en vigueur se reconduit : signez d'abord une version.",
            ));
        }
        if r.jusqu_au <= j || r.jusqu_au > j + Duration::days(RECONDUCTION_MAX_JOURS) {
            return Err(invalide(
                "La reconduction dure deux mois au plus, à partir d'aujourd'hui.",
            ));
        }
        // Contre-revue S3b (constat 1) : pas de reconductions en chaîne sans le médecin ; une nouvelle reconduction
        // attend la revue de la précédente (S-188), sinon la règle « sans ordonnance valide, soins suspendus » se
        // contournerait indéfiniment.
        let en_attente: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_san_pai_reconduction
                             WHERE etablissement_id = $1 AND pai_id = $2 AND revue_le IS NULL)",
        )
        .bind(etab)
        .bind(pai_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_attente {
            return Err(conflit("Une reconduction attend la revue du médecin : elle précède toute nouvelle reconduction."));
        }
        sqlx::query(
            "INSERT INTO ent_san_pai_reconduction (id, etablissement_id, pai_id, motif, debut, jusqu_au, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(pai_id)
        .bind(&r.motif)
        .bind(j)
        .bind(r.jusqu_au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::PAI_RECONDUIT,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id, "jusqu_au": r.jusqu_au.to_string() }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    /// Revue des reconductions par le médecin du cercle (S-188) : une fois.
    pub async fn sante_pai_reconduction_revoir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
    ) -> Result<PaiVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        if !self
            .s3_soignant(&mut tx, etab, acteur, role, &["medecin"])
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        let n = sqlx::query(
            "UPDATE ent_san_pai_reconduction SET revue_le = now(), revue_par = $3
              WHERE etablissement_id = $1 AND pai_id = $2 AND revue_le IS NULL",
        )
        .bind(etab)
        .bind(pai_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("Aucune reconduction à revoir."));
        }
        evenement(
            &mut tx,
            etab,
            types::PAI_RECONDUCTION_REVUE,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    /// Recopier la version en vigueur en une nouvelle version à signer (renouvellement sans changement, signature de
    /// l'élève devenu majeur, CS-05) : mêmes sorties, ordonnance et consignes.
    pub async fn sante_pai_recopier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
    ) -> Result<PaiVue, EntDbError> {
        let nouvelle = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
            let p = pai_ligne(&mut tx, etab, pai_id, false).await?;
            let numero = p
                .version_en_vigueur
                .ok_or(conflit("Aucune version en vigueur à recopier."))?;
            let v = versions(&mut tx, etab, pai_id)
                .await?
                .into_iter()
                .find(|v| v.version == numero)
                .ok_or_else(introuvable)?;
            if !SORTIES.contains(&v.sorties.as_str()) {
                return Err(invalide(
                    "Précisez les sorties : créez une version en les indiquant.",
                ));
            }
            let consignes = consignes_version(&mut tx, etab, v.id).await?;
            // Contre-revue S3b (constat 5) : ne jamais abandonner par mégarde une version déjà en cours de signature.
            let signee: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_san_pai_version vo
                                  JOIN ent_san_pai_signature s ON s.etablissement_id = vo.etablissement_id AND s.version_id = vo.id
                                 WHERE vo.etablissement_id = $1 AND vo.pai_id = $2
                                   AND vo.en_vigueur_le IS NULL AND vo.abandonnee_le IS NULL)",
            )
            .bind(etab)
            .bind(pai_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if signee {
                return Err(conflit("Une version est en cours de signature : terminez-la avant d'en recopier une autre."));
            }
            tx.commit().await.map_err(db)?;
            NouvelleVersion {
                sorties: v.sorties,
                ordonnance_requise: v.ordonnance_requise,
                medecin_externe: v.medecin_externe,
                consignes: consignes
                    .into_iter()
                    .map(|(code, a)| ConsigneDeVersion {
                        code,
                        audiences: a
                            .iter()
                            .filter_map(|x| AudienceConsigne::parse(x))
                            .collect(),
                    })
                    .collect(),
            }
        };
        self.sante_pai_version_for_actor(etab, acteur, role, pai_id, nouvelle)
            .await
    }

    // ── Adultes formés ─────────────────────────────────────────────────────────────────────────────────────

    /// Désigner un adulte formé au geste du PAI (SAN-321) : membre du personnel de l'établissement.
    pub async fn sante_pai_formation_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        f: AjouterFormation,
    ) -> Result<PaiVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        if f.formee_le > j || f.valable_jusqu.is_some_and(|v| v < f.formee_le) {
            return Err(invalide(
                "Dates : formation passée ou du jour, validité après la formation.",
            ));
        }
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        if p.etat == "retire" {
            return Err(conflit("PAI retiré."));
        }
        let r: Option<String> = sqlx::query_scalar(
            "SELECT role FROM ent_membership WHERE user_id = $1 AND etablissement_id = $2",
        )
        .bind(f.adulte_user_id)
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if !r
            .as_deref()
            .and_then(Role::parse)
            .is_some_and(|r| r.is_staff())
        {
            return Err(invalide(
                "Cet adulte n'est pas un membre du personnel de l'établissement.",
            ));
        }
        let ins = sqlx::query(
            "INSERT INTO ent_san_pai_formation (id, etablissement_id, pai_id, adulte_user_id, formee_le, valable_jusqu,
                                                saisie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(pai_id)
        .bind(f.adulte_user_id)
        .bind(f.formee_le)
        .bind(f.valable_jusqu)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(d)) = &ins {
            if d.is_unique_violation() {
                return Err(conflit(
                    "Cet adulte est déjà désigné pour ce PAI : retirez-le avant de le redésigner.",
                ));
            }
        }
        ins.map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::PAI_FORMATION,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    /// Retirer un adulte formé (retrait daté, une fois).
    pub async fn sante_pai_formation_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        pai_id: Uuid,
        formation_id: Uuid,
    ) -> Result<PaiVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        let p = pai_ligne(&mut tx, etab, pai_id, true).await?;
        let n = sqlx::query(
            "UPDATE ent_san_pai_formation SET retire_le = now(), retire_par = $4
              WHERE etablissement_id = $1 AND pai_id = $2 AND id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(pai_id)
        .bind(formation_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("Formation introuvable ou déjà retirée."));
        }
        evenement(
            &mut tx,
            etab,
            types::PAI_FORMATION,
            pai_id,
            p.eleve_id,
            serde_json::json!({ "id": pai_id, "retrait": true }),
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.s3_relire(etab, acteur, role, pai_id, p.eleve_id).await
    }

    // ── Tableau de rentrée, relevé de conformité ───────────────────────────────────────────────────────────

    /// Tableau de rentrée des PAI (SAN-191) : à rédiger, à signer, ordonnance attendue, à renouveler, reconduction à
    /// revoir, trousse, signature de l'élève majeur. Cercle de soins ; sans contenu ; tracé.
    pub async fn sante_pai_rentree_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneRentree>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j = self.s3_exiger_cercle(&mut tx, etab, acteur, role).await?;
        reprendre(&mut tx, etab).await?;
        let ouverte = PARTIES_SIGNEES.replace(
            "{COND}",
            "vo.en_vigueur_le IS NULL AND vo.abandonnee_le IS NULL",
        );
        let mut l: Vec<LigneRentree> = sqlx::query_as(&format!(
            "SELECT p.id, p.eleve_id, e.nom, e.prenom, e.classe, p.etat, p.version_en_vigueur,
                    (SELECT vo.version FROM ent_san_pai_version vo WHERE vo.etablissement_id = p.etablissement_id
                        AND vo.pai_id = p.id AND vo.en_vigueur_le IS NULL AND vo.abandonnee_le IS NULL) AS version_a_signer,
                    NOT EXISTS (SELECT 1 FROM ent_san_pai_version vo WHERE vo.etablissement_id = p.etablissement_id
                                   AND vo.pai_id = p.id AND vo.abandonnee_le IS NULL) AS a_rediger,
                    {ouverte} AS signatures_version_ouverte,
                    COALESCE(vv.ordonnance_requise, false) AS ordonnance_requise,
                    ent_san_pai_valide_jusqu(p.etablissement_id, p.id) AS couvert_jusqu,
                    p.echeance, p.au,
                    EXISTS (SELECT 1 FROM ent_san_pai_reconduction r WHERE r.etablissement_id = p.etablissement_id
                               AND r.pai_id = p.id AND r.revue_le IS NULL) AS reconduction_a_revoir,
                    {TROUSSE} AS trousse_presente,
                    (p.etat = 'en_vigueur' AND ent_internat_eleve_majeur(p.etablissement_id, p.eleve_id, $2)
                       AND NOT EXISTS (SELECT 1 FROM ent_san_pai_signature s
                                         JOIN ent_san_pai_version vs ON vs.etablissement_id = s.etablissement_id AND vs.id = s.version_id
                                        WHERE vs.etablissement_id = p.etablissement_id AND vs.pai_id = p.id
                                          AND vs.version = p.version_en_vigueur AND s.partie = 'eleve')) AS majeur_a_signer
               FROM ent_san_pai p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
               LEFT JOIN ent_san_pai_version vv ON vv.etablissement_id = p.etablissement_id AND vv.pai_id = p.id
                                               AND vv.version = p.version_en_vigueur
              WHERE p.etablissement_id = $1 AND p.etat <> 'retire'
              ORDER BY e.nom, e.prenom, p.cree_le"
        ))
        .bind(etab)
        .bind(j)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let horizon = j + Duration::days(60);
        for x in &mut l {
            x.a_signer = x.version_a_signer.is_some();
            let en_cours = x.etat == "en_vigueur" && x.au.is_none_or(|a| a >= j);
            x.ordonnance_attendue =
                en_cours && x.ordonnance_requise && x.couvert_jusqu.is_none_or(|c| c < j);
            x.a_renouveler = en_cours
                && (x.echeance.is_some_and(|e| e <= horizon)
                    || (x.ordonnance_requise && x.couvert_jusqu.is_some_and(|c| c <= horizon)));
        }
        self.tracer_acces_sante(etab, acteur, role, None, "pai")
            .await?;
        Ok(l)
    }

    /// Relevé de conformité des PAI (SAN-313) : signatures, consignes publiées, trousse, couverture des soins,
    /// adultes formés ; **sans contenu**. Cercle (tout) ou direction (ses élèves) ; tracé et événement.
    pub async fn sante_pai_releve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneReleve>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cercle, autorises) = self.s3b_lecteur(&mut tx, etab, acteur, role, false).await?;
        let j = jour(&mut tx, etab).await?;
        let signees = PARTIES_SIGNEES.replace("{COND}", "vo.version = p.version_en_vigueur");
        let l: Vec<LigneReleve> = sqlx::query_as(&format!(
            "SELECT p.id, p.eleve_id, e.nom, e.prenom, e.classe, p.etat, p.version_en_vigueur,
                    {signees} AS parties_signees,
                    (SELECT count(*) FROM ent_san_consigne c WHERE c.etablissement_id = p.etablissement_id
                        AND c.eleve_id = p.eleve_id AND c.source = 'pai' AND c.source_ref = p.id AND c.retire_le IS NULL
                        AND c.du <= $2 AND (c.au IS NULL OR c.au >= $2)) AS consignes_publiees,
                    {TROUSSE} AS trousse_presente,
                    COALESCE(vv.ordonnance_requise, false) AS ordonnance_requise,
                    ent_san_pai_valide_jusqu(p.etablissement_id, p.id) AS couvert_jusqu,
                    (SELECT count(*) FROM ent_san_pai_formation f WHERE f.etablissement_id = p.etablissement_id
                        AND f.pai_id = p.id AND f.retire_le IS NULL AND f.formee_le <= $2
                        AND (f.valable_jusqu IS NULL OR f.valable_jusqu >= $2)
                        AND EXISTS (SELECT 1 FROM ent_membership m WHERE m.user_id = f.adulte_user_id
                                      AND m.etablissement_id = f.etablissement_id AND m.role NOT IN ('parent', 'eleve')))
                      AS adultes_formes
               FROM ent_san_pai p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
               LEFT JOIN ent_san_pai_version vv ON vv.etablissement_id = p.etablissement_id AND vv.pai_id = p.id
                                               AND vv.version = p.version_en_vigueur
              WHERE p.etablissement_id = $1 AND p.etat = 'en_vigueur' AND (p.au IS NULL OR p.au >= $2)
              ORDER BY e.nom, e.prenom, p.cree_le"
        ))
        .bind(etab)
        .bind(j)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let l = self
            .s3b_filtrer(&mut tx, etab, acteur, role, cercle, &autorises, l, |x| {
                x.eleve_id
            })
            .await?;
        s2c::evenement(
            &mut tx,
            etab,
            types::RELEVE_PRODUIT,
            Uuid::new_v4(),
            None,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(
            etab,
            acteur,
            role,
            None,
            if cercle { "pai" } else { "pai_organisation" },
        )
        .await?;
        Ok(l)
    }

    // ── Vue du chef et signature en série ──────────────────────────────────────────────────────────────────

    /// Versions que le médecin a signées et que le chef n'a pas encore signées (SAN-177, SAN-314) : la direction qui
    /// gère l'accompagnement de ses élèves ; ni diagnostic ni consignes ; tracé.
    pub async fn sante_pai_a_signer_chef_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneAChef>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cercle, autorises) = self.s3b_lecteur(&mut tx, etab, acteur, role, true).await?;
        let l: Vec<LigneAChef> = sqlx::query_as(
            "SELECT p.id AS pai_id, p.eleve_id, e.nom, e.prenom, e.classe, v.version, v.empreinte, v.sorties,
                    COALESCE(ARRAY(SELECT DISTINCT s.partie FROM ent_san_pai_signature s
                                    WHERE s.etablissement_id = v.etablissement_id AND s.version_id = v.id ORDER BY 1),
                             '{}'::text[]) AS signatures
               FROM ent_san_pai p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
               JOIN ent_san_pai_version v ON v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                                         AND v.en_vigueur_le IS NULL AND v.abandonnee_le IS NULL
              WHERE p.etablissement_id = $1 AND p.etat <> 'retire'
                AND EXISTS (SELECT 1 FROM ent_san_pai_signature s WHERE s.etablissement_id = v.etablissement_id
                               AND s.version_id = v.id AND s.partie = 'medecin')
                AND NOT EXISTS (SELECT 1 FROM ent_san_pai_signature s WHERE s.etablissement_id = v.etablissement_id
                                   AND s.version_id = v.id AND s.partie = 'chef')
              ORDER BY e.nom, e.prenom, p.cree_le",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let l = self
            .s3b_filtrer(&mut tx, etab, acteur, role, cercle, &autorises, l, |x| {
                x.eleve_id
            })
            .await?;
        tx.commit().await.map_err(db)?;
        self.tracer_acces_sante(etab, acteur, role, None, "pai_organisation")
            .await?;
        Ok(l)
    }

    /// Signer en série les PAI de rentrée (SAN-314) : une confirmation par PAI (identifiant, version et empreinte
    /// lues), chacune jugée seule par la règle de la signature du chef ; le résultat de chacune est rendu.
    pub async fn sante_pai_signer_chef_serie_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        items: Vec<SerieItem>,
    ) -> Result<Vec<ResultatSerie>, EntDbError> {
        if Role::parse(role) != Some(Role::Direction) {
            return Err(EntDbError::Forbidden);
        }
        if items.is_empty() || items.len() > SERIE_MAX {
            return Err(invalide("Une série compte de 1 à 100 PAI."));
        }
        let mut out = Vec::with_capacity(items.len());
        for it in items {
            let r = self
                .sante_pai_signer_for_actor(
                    etab,
                    acteur,
                    role,
                    it.pai_id,
                    SignerPai {
                        version: it.version,
                        empreinte: it.empreinte,
                        partie: "chef".into(),
                        date_document: None,
                        signataire_nom: None,
                        personne_id: None,
                    },
                )
                .await;
            out.push(match r {
                Ok(_) => ResultatSerie {
                    pai_id: it.pai_id,
                    ok: true,
                    erreur: None,
                },
                Err(e) => ResultatSerie {
                    pai_id: it.pai_id,
                    ok: false,
                    erreur: Some(erreur_courte(&e)),
                },
            });
        }
        Ok(out)
    }

    // ── Renouvellement (passage quotidien) ─────────────────────────────────────────────────────────────────

    /// Avis « PAI à renouveler » (SAN-185) : l'échéance du PAI, ou la couverture du volet soins d'un PAI à ordonnance,
    /// arrive à 30 jours ; une fois par date. Hors N-1 : rien.
    pub async fn sante_pai_renouvellements_au(
        &self,
        etab: Uuid,
        j: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match exiger_n1(&mut tx, etab).await {
            Ok(()) => {}
            Err(EntDbError::Refus(..)) => return Ok(0),
            Err(e) => return Err(e),
        }
        let l: Vec<(Uuid, Uuid, Option<NaiveDate>, bool, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT p.id, p.eleve_id, p.echeance, COALESCE(v.ordonnance_requise, false),
                    ent_san_pai_valide_jusqu(p.etablissement_id, p.id)
               FROM ent_san_pai p
               LEFT JOIN ent_san_pai_version v ON v.etablissement_id = p.etablissement_id AND v.pai_id = p.id
                                              AND v.version = p.version_en_vigueur
              WHERE p.etablissement_id = $1 AND p.etat = 'en_vigueur' AND (p.au IS NULL OR p.au >= $2)
              ORDER BY p.id",
        )
        .bind(etab)
        .bind(j)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let maintenant: DateTime<Utc> = crate::sante_s2::maintenant(&mut tx).await?;
        let mut n = 0;
        for (id, eleve_id, echeance, requise, couvert) in l {
            // Une couverture déjà échue relève de l'avis « ordonnance échue » (passage des ordonnances), pas d'un second.
            let couvert = couvert.filter(|c| requise && *c >= j);
            let due = [echeance, couvert].into_iter().flatten().min();
            let Some(due) = due else { continue };
            if due > j + Duration::days(RENOUVELLEMENT_JOURS) {
                continue;
            }
            let r = aviser(
                &mut tx,
                DemandeAvis {
                    etablissement_id: etab,
                    nature: &PAI_A_RENOUVELER,
                    eleve_id: Some(eleve_id),
                    cle: format!("san:pai:{id}:renouveler:{due}"),
                    parametres: vec![("jour", ValeurParam::Jour(due))],
                    emetteur_brique: Some("sante"),
                    source_type: "sante_pai".into(),
                    source_id: Some(id),
                    cause_event_id: None,
                    effet_le: maintenant,
                    urgence_plus: None,
                    delai_min: None,
                },
            )
            .await;
            match r {
                Ok(a) if a.cree => n += 1,
                Ok(_) => {}
                Err(RefusAvis::Base(e)) => return Err(db(e)),
                Err(e) => tracing::debug!(%etab, %id, "PAI à renouveler : avis non émis ({e})"),
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
