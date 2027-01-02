//! Bilan de la semaine de l'internat (socle 41, lot I7a) : brouillon calculé (INT-203), relu et publié par une personne
//! (INT-204), lu des titulaires et de l'élève (INT-202, INT-207).
//!
//! Règles appliquées ici :
//! * **R-IT9** : un fait de liaison n'est vu des titulaires que publié dans le bilan, par une personne ; il ne figure
//!   que dans un seul bilan (index unique) ; un fait masqué, d'un autre élève ou d'une autre semaine est refusé ;
//! * **pas d'envoi automatique d'un texte non relu** : la génération ne produit que des lignes calculées (comptes et
//!   dates, jamais de texte libre) ; la publication est un geste explicite du responsable (`internat.gerer`) ;
//! * **R-IT6** : aucune donnée de santé ; la nuit à l'infirmerie ne figure dans aucune ligne ;
//! * un bilan publié est figé (déclencheur) ; régénérer un brouillon garde les faits publiés choisis et recalcule le reste ;
//! * famille : titulaire au sens commun (`titulaire_pour_tx`) ou l'élève lui-même ; les correspondants n'ont pas de
//!   compte famille et ne voient jamais le bilan ; les parents d'un majeur qui s'y est opposé (`majeur_info_parents` =
//!   `jamais`) ne le voient pas.
//!
//! Aucun test ne dépend de l'heure réelle (règle 33) : chaque commande reçoit son instant.

use crate::finances::publier;
use crate::internat_sorties::avis::comptes_famille_tx;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::internat_repo::map_sqlx;
use crate::internat_sorties::{eleve_majeur_tx, titulaire_libre_tx, QuiTitulaire};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use ent_auth::{Action, Role};
use ent_events::{types, AggregateKind};
use ent_types::internat_bilan::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx(e))
}

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}

fn conflit(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, msg)
}

/// Rang de départ des faits publiés (après les lignes calculées).
const RANG_FAITS: i32 = 100;

async fn jour_local_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    instant: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE ent_internat_fuseau($2))::date")
        .bind(instant)
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

fn jj_mm(d: NaiveDate) -> String {
    d.format("%d/%m").to_string()
}

/// Une ligne calculée : (nature, texte).
type Calculee = (&'static str, String);

/// Lignes calculées d'une semaine pour un élève (pur calcul sur des lectures, sans écriture).
async fn lignes_calculees_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    lundi: NaiveDate,
) -> Result<Vec<Calculee>, EntDbError> {
    let dimanche = lundi + Duration::days(6);
    let mut out: Vec<Calculee> = Vec::new();

    // Nuits : valeur courante par nuit (le fait le plus récent). L'infirmerie n'entre dans aucun compte (R-IT6).
    let faits: Vec<(NaiveDate, String)> = sqlx::query_as(
        "SELECT nuit, marque FROM ent_internat_presence_courante_v \
          WHERE etablissement_id = $1 AND eleve_id = $2 AND nuit BETWEEN $3 AND $4 ORDER BY nuit",
    )
    .bind(etab)
    .bind(eleve)
    .bind(lundi)
    .bind(dimanche)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let relevees: Vec<&(NaiveDate, String)> = faits.iter().filter(|(_, m)| m != "infirmerie").collect();
    let presentes = relevees
        .iter()
        .filter(|(_, m)| matches!(m.as_str(), "present" | "vu" | "retard" | "non_attendu_present"))
        .count() as i64;
    if !relevees.is_empty() {
        out.push((
            "nuits",
            format!(
                "Nuits à l'internat : {presentes} sur {} relevée(s).",
                relevees.len()
            ),
        ));
    }
    for (nuit, _) in faits.iter().filter(|(_, m)| m == "retard") {
        out.push(("retard", format!("Retard au retour la nuit du {}.", jj_mm(*nuit))));
    }

    // Absences annoncées (statuts en vigueur), jamais le motif.
    let absences: Vec<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT du_nuit, au_nuit FROM ent_internat_absence \
          WHERE etablissement_id = $1 AND eleve_id = $2 AND statut IN ('annoncee', 'acceptee', 'regularisee') \
            AND du_nuit <= $4 AND au_nuit >= $3 ORDER BY du_nuit",
    )
    .bind(etab)
    .bind(eleve)
    .bind(lundi)
    .bind(dimanche)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (du, au) in absences {
        let t = if du == au {
            format!("Absence annoncée la nuit du {}.", jj_mm(du))
        } else {
            format!("Absence annoncée du {} au {}.", jj_mm(du), jj_mm(au))
        };
        out.push(("absence", t));
    }

    // Sorties autorisées de la semaine suivante (heure murale de l'établissement).
    let sorties: Vec<(NaiveDateTime,)> = sqlx::query_as(
        "SELECT (debut AT TIME ZONE ent_internat_fuseau($1)) FROM ent_internat_sortie \
          WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'autorisee' \
            AND (debut AT TIME ZONE ent_internat_fuseau($1))::date BETWEEN $3 AND $4 \
          ORDER BY debut",
    )
    .bind(etab)
    .bind(eleve)
    .bind(dimanche + Duration::days(1))
    .bind(dimanche + Duration::days(7))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (d,) in sorties {
        out.push((
            "sortie_a_venir",
            format!("Sortie prévue le {} à {}.", jj_mm(d.date()), d.format("%H:%M")),
        ));
    }
    Ok(out)
}

type LigneBrute = (Uuid, String, String, Option<Uuid>);

async fn bilan_dto_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<BilanDto, EntDbError> {
    let b: Option<(Uuid, NaiveDate, String, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT eleve_id, semaine_du, etat, genere_le, publie_le FROM ent_internat_bilan \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (eleve_id, semaine_du, etat, genere_le, publie_le) =
        b.ok_or(EntDbError::Refus(RefusMetier::Invalide, "bilan introuvable"))?;
    let lignes: Vec<LigneBrute> = sqlx::query_as(
        "SELECT id, nature, texte, liaison_id FROM ent_internat_bilan_ligne \
          WHERE etablissement_id = $1 AND bilan_id = $2 ORDER BY rang, id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(BilanDto {
        id,
        eleve_id,
        semaine_du,
        etat,
        genere_le,
        publie_le,
        lignes: lignes
            .into_iter()
            .map(|(id, nature, texte, liaison_id)| BilanLigneDto { id, nature, texte, liaison_id })
            .collect(),
    })
}

fn verifier_lundi(semaine: NaiveDate) -> Result<(), EntDbError> {
    use chrono::Datelike;
    if semaine.weekday() != chrono::Weekday::Mon {
        return Err(invalide("la semaine commence un lundi"));
    }
    Ok(())
}

fn texte_propre(t: &str) -> Result<String, EntDbError> {
    let t = t.trim();
    if t.is_empty() || t.chars().count() > 500 {
        return Err(invalide("le texte d'une ligne fait de 1 à 500 caractères"));
    }
    Ok(t.to_string())
}

/// Génère (ou régénère) le brouillon d'un élève ; renvoie l'identifiant, ou `None` si le bilan est déjà publié.
async fn generer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    eleve: Uuid,
    lundi: NaiveDate,
    maintenant: DateTime<Utc>,
) -> Result<Option<Uuid>, EntDbError> {
    let existant: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, etat FROM ent_internat_bilan \
          WHERE etablissement_id = $1 AND eleve_id = $2 AND semaine_du = $3 FOR UPDATE",
    )
    .bind(etab)
    .bind(eleve)
    .bind(lundi)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let id = match existant {
        Some((_, etat)) if etat == "publie" => return Ok(None),
        Some((id, _)) => {
            sqlx::query("DELETE FROM ent_internat_bilan_ligne WHERE etablissement_id = $1 AND bilan_id = $2 AND nature <> 'fait_publie'")
                .bind(etab)
                .bind(id)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE ent_internat_bilan SET genere_le = $3, genere_par = $4, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(maintenant)
                .bind(actor)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            id
        }
        None => {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_internat_bilan (id, etablissement_id, eleve_id, semaine_du, genere_le, genere_par) \
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(lundi)
            .bind(maintenant)
            .bind(actor)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            id
        }
    };
    for (rang, (nature, texte)) in lignes_calculees_tx(conn, etab, eleve, lundi).await?.into_iter().enumerate() {
        sqlx::query(
            "INSERT INTO ent_internat_bilan_ligne (id, etablissement_id, bilan_id, nature, texte, rang) \
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(nature)
        .bind(texte)
        .bind(rang as i32)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(Some(id))
}

impl PgEnt {
    /// Portée du personnel et visibilité d'un élève protégé (R-IT30, E7) pour une action sur le bilan d'un élève.
    async fn exiger_portee_bilan(&self, etab: Uuid, actor: Uuid, role: &str, eleve: Uuid) -> Result<(), EntDbError> {
        self.personnel_exiger(etab, actor, role, &[Action::InternatGerer], eleve).await
    }

    async fn exiger_gerer_bilan(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer).await
    }

    /// INT-203 : génère le brouillon d'un élève pour une semaine (le lundi). Idempotent tant que le bilan est un
    /// brouillon ; refusé s'il est publié ; refusé pour une semaine à venir ou un élève qui n'a pas logé cette semaine.
    pub async fn generer_bilan_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &BilanGenererDto,
        maintenant: DateTime<Utc>,
    ) -> Result<BilanDto, EntDbError> {
        self.exiger_gerer_bilan(etab, actor, role).await?;
        verifier_lundi(s.semaine_du)?;
        self.exiger_portee_bilan(etab, actor, role, s.eleve_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        if s.semaine_du + Duration::days(3) > aujourdhui {
            return Err(invalide("le bilan se prépare à partir du jeudi de la semaine"));
        }
        let loge: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_internat_affectation \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND debut <= $4 AND (fin IS NULL OR fin >= $3))",
        )
        .bind(etab)
        .bind(s.eleve_id)
        .bind(s.semaine_du)
        .bind(s.semaine_du + Duration::days(6))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !loge {
            return Err(invalide("l'élève n'est pas logé à l'internat cette semaine"));
        }
        let id = generer_tx(&mut tx, etab, actor, s.eleve_id, s.semaine_du, maintenant)
            .await?
            .ok_or_else(|| conflit("le bilan de cette semaine est déjà publié"))?;
        let dto = bilan_dto_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// INT-203 : génère les brouillons de tous les internes logés cette semaine ; les bilans publiés restent intacts.
    pub async fn generer_bilans_semaine_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &BilanSemaineGenererDto,
        maintenant: DateTime<Utc>,
    ) -> Result<BilanSemaineResultatDto, EntDbError> {
        self.exiger_gerer_bilan(etab, actor, role).await?;
        verifier_lundi(s.semaine_du)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        if s.semaine_du + Duration::days(3) > aujourdhui {
            return Err(invalide("le bilan se prépare à partir du jeudi de la semaine"));
        }
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT eleve_id FROM ent_internat_affectation \
              WHERE etablissement_id = $1 AND debut <= $3 AND (fin IS NULL OR fin >= $2) ORDER BY eleve_id",
        )
        .bind(etab)
        .bind(s.semaine_du)
        .bind(s.semaine_du + Duration::days(6))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (mut generes, mut deja) = (0_i64, 0_i64);
        for e in eleves {
            if self.exiger_portee_bilan(etab, actor, role, e).await.is_err() {
                continue;
            }
            if generer_tx(&mut tx, etab, actor, e, s.semaine_du, maintenant).await?.is_some() {
                generes += 1;
            } else {
                deja += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(BilanSemaineResultatDto { semaine_du: s.semaine_du, generes, deja_publies: deja })
    }

    /// Bilans d'une semaine (brouillons et publiés), pour le responsable.
    pub async fn bilans_semaine_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        semaine_du: NaiveDate,
    ) -> Result<Vec<BilanDto>, EntDbError> {
        self.exiger_gerer_bilan(etab, actor, role).await?;
        verifier_lundi(semaine_du)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_internat_bilan WHERE etablissement_id = $1 AND semaine_du = $2 ORDER BY eleve_id",
        )
        .bind(etab)
        .bind(semaine_du)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for id in ids {
            let d = bilan_dto_tx(&mut tx, etab, id).await?;
            if self.exiger_portee_bilan(etab, actor, role, d.eleve_id).await.is_ok() {
                out.push(d);
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Un bilan, pour le responsable.
    pub async fn bilan_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<BilanDto, EntDbError> {
        self.exiger_gerer_bilan(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dto = bilan_dto_tx(&mut tx, etab, id).await?;
        self.exiger_portee_bilan(etab, actor, role, dto.eleve_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Verrouille un bilan en brouillon ; refuse un bilan publié.
    async fn brouillon_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<(Uuid, NaiveDate), EntDbError> {
        let r: Option<(Uuid, NaiveDate, String)> = sqlx::query_as(
            "SELECT eleve_id, semaine_du, etat FROM ent_internat_bilan \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        match r {
            None => Err(invalide("bilan introuvable")),
            Some((_, _, etat)) if etat != "brouillon" => Err(conflit("le bilan est publié : il ne change plus")),
            Some((e, s, _)) => Ok((e, s)),
        }
    }

    /// INT-204 : choisit un fait de liaison de la semaine à publier dans le bilan (le texte est relu par la personne).
    pub async fn ajouter_fait_bilan_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        bilan: Uuid,
        s: &BilanFaitAjoutDto,
    ) -> Result<BilanDto, EntDbError> {
        self.exiger_gerer_bilan(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, lundi) = Self::brouillon_tx(&mut tx, etab, bilan).await?;
        self.exiger_portee_bilan(etab, actor, role, eleve).await?;
        let f: Option<(Uuid, NaiveDate, Option<DateTime<Utc>>, String)> = sqlx::query_as(
            "SELECT l.eleve_id, l.nuit, l.masque_le, c.libelle FROM ent_internat_liaison l \
               JOIN ent_internat_liaison_code c ON c.etablissement_id = l.etablissement_id AND c.code = l.code \
              WHERE l.etablissement_id = $1 AND l.id = $2",
        )
        .bind(etab)
        .bind(s.liaison_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (f_eleve, nuit, masque, libelle) = f.ok_or_else(|| invalide("fait de liaison introuvable"))?;
        if f_eleve != eleve {
            return Err(invalide("ce fait concerne un autre élève"));
        }
        if masque.is_some() {
            return Err(invalide("un fait masqué ne se publie pas"));
        }
        if nuit < lundi || nuit > lundi + Duration::days(6) {
            return Err(invalide("ce fait n'est pas de la semaine du bilan"));
        }
        let texte = match &s.texte {
            Some(t) => texte_propre(t)?,
            None => texte_propre(&libelle)?,
        };
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_internat_bilan_ligne WHERE etablissement_id = $1 AND liaison_id = $2)",
        )
        .bind(etab)
        .bind(s.liaison_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("ce fait est déjà publié dans un bilan"));
        }
        let rang: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(rang), $3 - 1) + 1 FROM ent_internat_bilan_ligne \
              WHERE etablissement_id = $1 AND bilan_id = $2 AND nature = 'fait_publie'",
        )
        .bind(etab)
        .bind(bilan)
        .bind(RANG_FAITS)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_internat_bilan_ligne (id, etablissement_id, bilan_id, nature, liaison_id, texte, rang) \
             VALUES ($1,$2,$3,'fait_publie',$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(bilan)
        .bind(s.liaison_id)
        .bind(texte)
        .bind(rang)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let dto = bilan_dto_tx(&mut tx, etab, bilan).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Corrige le texte d'une ligne d'un brouillon.
    pub async fn modifier_ligne_bilan_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        bilan: Uuid,
        ligne: Uuid,
        s: &BilanLigneTexteDto,
    ) -> Result<BilanDto, EntDbError> {
        self.exiger_gerer_bilan(etab, actor, role).await?;
        let texte = texte_propre(&s.texte)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _) = Self::brouillon_tx(&mut tx, etab, bilan).await?;
        self.exiger_portee_bilan(etab, actor, role, eleve).await?;
        let n = sqlx::query(
            "UPDATE ent_internat_bilan_ligne SET texte = $4, modifiee = true WHERE etablissement_id = $1 AND bilan_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(bilan)
        .bind(ligne)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("ligne introuvable"));
        }
        let dto = bilan_dto_tx(&mut tx, etab, bilan).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Retire une ligne d'un brouillon (un fait retiré redevient publiable ailleurs).
    pub async fn retirer_ligne_bilan_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        bilan: Uuid,
        ligne: Uuid,
    ) -> Result<BilanDto, EntDbError> {
        self.exiger_gerer_bilan(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _) = Self::brouillon_tx(&mut tx, etab, bilan).await?;
        self.exiger_portee_bilan(etab, actor, role, eleve).await?;
        let n = sqlx::query(
            "DELETE FROM ent_internat_bilan_ligne WHERE etablissement_id = $1 AND bilan_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(bilan)
        .bind(ligne)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("ligne introuvable"));
        }
        let dto = bilan_dto_tx(&mut tx, etab, bilan).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// INT-204 : publie le bilan aux titulaires (geste explicite d'une personne). Un bilan sans ligne ne se publie pas.
    pub async fn publier_bilan_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        bilan: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<BilanDto, EntDbError> {
        self.exiger_gerer_bilan(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, lundi) = Self::brouillon_tx(&mut tx, etab, bilan).await?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        if lundi + Duration::days(3) > aujourdhui {
            return Err(invalide("le bilan se publie à partir du jeudi de la semaine"));
        }
        self.exiger_portee_bilan(etab, actor, role, eleve).await?;
        // R-IT9 : un fait masqué depuis son ajout ne part pas aux titulaires.
        sqlx::query(
            "DELETE FROM ent_internat_bilan_ligne l WHERE l.etablissement_id = $1 AND l.bilan_id = $2 \
                AND l.liaison_id IS NOT NULL AND EXISTS (SELECT 1 FROM ent_internat_liaison f \
                  WHERE f.etablissement_id = l.etablissement_id AND f.id = l.liaison_id AND f.masque_le IS NOT NULL)",
        )
        .bind(etab)
        .bind(bilan)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Péremption : une ligne calculée non corrigée dont la source a changé depuis la génération (absence annulée,
        // sortie refusée, nuit corrigée) ne part pas : la personne régénère. Les lignes retirées ou corrigées à la main
        // ne sont jamais recréées ni écrasées ; une donnée apparue après la génération n'est pas détectée ici.
        let fraiches: Vec<String> = lignes_calculees_tx(&mut tx, etab, eleve, lundi)
            .await?
            .into_iter()
            .map(|(_, t)| t)
            .collect();
        let stockees: Vec<String> = sqlx::query_scalar(
            "SELECT texte FROM ent_internat_bilan_ligne \
              WHERE etablissement_id = $1 AND bilan_id = $2 AND nature <> 'fait_publie' AND NOT modifiee",
        )
        .bind(etab)
        .bind(bilan)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if stockees.iter().any(|t| !fraiches.contains(t)) {
            return Err(conflit("les données de la semaine ont changé : régénérez le brouillon avant de publier"));
        }
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_internat_bilan_ligne WHERE etablissement_id = $1 AND bilan_id = $2",
        )
        .bind(etab)
        .bind(bilan)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n == 0 {
            return Err(invalide("un bilan sans ligne ne se publie pas"));
        }
        sqlx::query(
            "UPDATE ent_internat_bilan SET etat = 'publie', publie_par = $3, publie_le = $4, modifie_le = now() \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(bilan)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // R-IT22 : l'avis aux titulaires d'un majeur n'est émis que si le règlement le prévoit (`toujours`).
        let informer: bool = if eleve_majeur_tx(&mut tx, etab, eleve, aujourdhui).await? {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_internat_parametres \
                  WHERE etablissement_id = $1 AND majeur_info_parents = 'toujours')",
            )
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?
        } else {
            true
        };
        if informer {
            publier(
                &mut tx,
                etab,
                types::INTERNAT_BILAN_HEBDOMADAIRE,
                AggregateKind::Internat,
                bilan,
                Some(eleve),
                json!({ "semaine_du": lundi.to_string(), "lignes": n }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        // La famille (ou l'élève majeur) est avertie qu'un bilan l'attend : sans cet avis, la publication ne se voit pas.
        // Même règle que la lecture (R-IT22) : les titulaires, pas seulement ceux qui autorisent les sorties.
        let majeur = eleve_majeur_tx(&mut tx, etab, eleve, aujourdhui).await?;
        // `comptes_famille_tx` rend le compte de l'élève quand il est majeur.
        let mut destinataires = if majeur { comptes_famille_tx(&mut tx, etab, eleve, aujourdhui).await? } else { Vec::new() };
        if informer {
            let liens: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT user_id FROM ent_eleve_lien_communicant \
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL ORDER BY user_id",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for u in liens {
                if !destinataires.contains(&u)
                    && titulaire_libre_tx(&mut tx, etab, QuiTitulaire::Compte(u), eleve, aujourdhui).await?.is_some()
                {
                    destinataires.push(u);
                }
            }
        }
        let corps = format!("Le bilan d'internat de la semaine du {} est disponible.", lundi.format("%d/%m"));
        for user_id in destinataires {
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id,
                    kind: "internat_bilan",
                    titre: "Bilan d'internat",
                    corps: &corps,
                    eleve_id: Some(eleve),
                    notification_id: None,
                    source_type: "evenement",
                    source_id: bilan,
                    cle_dedup: format!("internat_bilan:{bilan}"),
                    droit_requis: None,
                    regroupable: true,
                    canaux_voulus: &["email", "push"],
                },
                bilan,
                maintenant,
            )
            .await?;
        }
        let dto = bilan_dto_tx(&mut tx, etab, bilan).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// INT-202, INT-207 : bilans publiés d'un enfant, vus de son titulaire ou de l'élève lui-même.
    pub async fn bilans_famille_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<BilanPublieDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_local_tx(&mut tx, etab, maintenant).await?;
        match Role::parse(role) {
            Some(Role::Parent) => {
                if self
                    .titulaire_pour_tx(&mut tx, etab, QuiTitulaire::Compte(actor), eleve, jour)
                    .await?
                    .is_none()
                {
                    return Err(EntDbError::Forbidden);
                }
                if eleve_majeur_tx(&mut tx, etab, eleve, jour).await? {
                    // R-IT22 : les parents d'un majeur ne lisent que si le règlement le prévoit (`toujours`) ;
                    // « si_a_charge » vise les payeurs, notion non lue ici : lecture refusée (décision prudente).
                    let autorise: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM ent_internat_parametres \
                          WHERE etablissement_id = $1 AND majeur_info_parents = 'toujours')",
                    )
                    .bind(etab)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                    if !autorise {
                        return Err(EntDbError::Forbidden);
                    }
                }
            }
            Some(Role::Eleve) => {
                let propre: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte \
                      WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)",
                )
                .bind(etab)
                .bind(actor)
                .bind(eleve)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !propre {
                    return Err(EntDbError::Forbidden);
                }
            }
            _ => return Err(EntDbError::Forbidden),
        }
        let bilans: Vec<(Uuid, NaiveDate, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, semaine_du, publie_le FROM ent_internat_bilan \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'publie' ORDER BY semaine_du DESC",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id, semaine_du, publie_le) in bilans {
            let lignes: Vec<(String, String)> = sqlx::query_as(
                "SELECT nature, texte FROM ent_internat_bilan_ligne \
                  WHERE etablissement_id = $1 AND bilan_id = $2 ORDER BY rang, id",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(BilanPublieDto {
                id,
                semaine_du,
                publie_le,
                lignes: lignes
                    .into_iter()
                    .map(|(nature, texte)| BilanPublieLigneDto { nature, texte })
                    .collect(),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    #[test]
    fn lundi_exige() {
        assert!(verifier_lundi(NaiveDate::from_ymd_opt(2026, 12, 7).unwrap()).is_ok());
        assert!(verifier_lundi(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap()).is_err());
    }

    #[test]
    fn texte_borne() {
        assert!(texte_propre("  ").is_err());
        assert!(texte_propre(&"a".repeat(501)).is_err());
        assert_eq!(texte_propre(" ok ").unwrap(), "ok");
    }
}
