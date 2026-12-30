//! Socle 28, lots MS12 et MS13 : vie du contrat entre la plateforme et un établissement, factures de l'abonnement.
//!
//! La console de l'opérateur écrit (jamais une route) ; l'établissement lit son contrat et ses factures avec `contrat.lire`. Une facture
//! émise ne se modifie pas : une erreur s'annule par un avoir. Aucune donnée d'élève n'entre ici.

use crate::internat_nuit::{conflit, db, refus};
use crate::portes::{journal_mes, ouverture_changee};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, Duration, Months, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_mail::OutgoingMail;
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Tableau};
use ent_types::mise_en_service::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Jours laissés pour payer.
const DELAI_PAIEMENT: i64 = 30;
/// Verrou de numérotation, commun à toute la plateforme.
const VERROU_NUMERO: i64 = 0x5343_4F46;

/// Identité de l'éditeur portée par les factures, lue dans la configuration de la plateforme.
#[derive(Debug, Clone)]
pub struct Editeur {
    pub nom: String,
    pub adresse: String,
    pub siret: String,
    pub tva: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ModifierContrat {
    pub etat: Option<String>,
    pub offre: Option<String>,
    pub debut_le: Option<NaiveDate>,
    pub fin_le: Option<NaiveDate>,
    pub prix_centimes: Option<i64>,
    pub periodicite: Option<String>,
    pub preavis_jours: Option<i16>,
    pub tva_centiemes: Option<i32>,
    pub facturation_nom: Option<String>,
    pub facturation_adresse: Option<String>,
    pub facturation_courriel: Option<String>,
    pub sous_traitance: Option<String>,
    pub sous_traitance_document: Option<Uuid>,
}

/// Factures et avoirs partagent une seule suite, sans trou.
pub fn numero(annee: i16, rang: i32) -> String {
    format!("SCO-{annee}-{rang:04}")
}

pub fn euros(c: i64) -> String {
    let (e, r) = (c / 100, c % 100);
    let mut s = String::new();
    for (i, x) in e.to_string().chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            s.push(' ');
        }
        s.push(x);
    }
    format!("{},{r:02} €", s.chars().rev().collect::<String>())
}

/// Période suivante et son montant hors taxes : une période entière, ou au prorata des jours si le contrat s'arrête avant.
pub fn periode(
    debut: NaiveDate,
    periodicite: &str,
    prix: i64,
    fin_contrat: Option<NaiveDate>,
) -> Option<(NaiveDate, i64)> {
    let mois = match periodicite {
        "mensuelle" => 1,
        "trimestrielle" => 3,
        "annuelle" => 12,
        _ => return None,
    };
    let pleine = debut.checked_add_months(Months::new(mois))? - Duration::days(1);
    match fin_contrat {
        Some(f) if f < debut => None,
        Some(f) if f < pleine => {
            let (jours, total) = ((f - debut).num_days() + 1, (pleine - debut).num_days() + 1);
            Some((f, (prix * jours + total / 2) / total))
        }
        _ => Some((pleine, prix)),
    }
}

type L = (
    Uuid,
    i16,
    i32,
    String,
    String,
    NaiveDate,
    NaiveDate,
    i64,
    i64,
    Option<NaiveDate>,
    bool,
);
const FACTURES: &str = "SELECT f.id, f.annee, f.rang, f.nature, f.libelle, f.emise_le, f.echeance_le, f.ht_centimes, f.tva_centimes,
        f.payee_le, EXISTS (SELECT 1 FROM plt_facture_abonnement a WHERE a.annule_id = f.id)
   FROM plt_facture_abonnement f WHERE f.etablissement_id = $1 ORDER BY f.emise_le DESC, f.annee DESC, f.rang DESC";

fn facture(l: L) -> FactureAbonnement {
    FactureAbonnement {
        id: l.0,
        numero: numero(l.1, l.2),
        libelle: l.4,
        avoir: l.3 == "avoir",
        annulee: l.10,
        emise_le: l.5,
        echeance_le: l.6,
        ttc_centimes: l.7 + l.8,
        payee_le: l.9,
    }
}

async fn numero_suivant(conn: &mut PgConnection, annee: i32) -> Result<i32, EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(VERROU_NUMERO)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query_scalar(
        "SELECT coalesce(max(rang), 0) + 1 FROM plt_facture_abonnement WHERE annee = $1",
    )
    .bind(annee as i16)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

impl PgEnt {
    pub async fn contrat_plateforme_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ContratVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ContratLire)
            .await?;
        self.contrat_vue(etab).await
    }

    /// Nom court de l'établissement : la console le fait retaper avant un geste qui coupe un accès.
    pub async fn slug_etablissement(&self, etab: Uuid) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: Option<String> =
            sqlx::query_scalar("SELECT slug FROM ent_etablissement WHERE id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        s.ok_or(DomainError::NotFound.into())
    }

    /// Vue du contrat pour la console de la plateforme.
    pub async fn contrat_vue(&self, etab: Uuid) -> Result<ContratVue, EntDbError> {
        type C = (
            String,
            Option<String>,
            Option<NaiveDate>,
            Option<NaiveDate>,
            Option<NaiveDate>,
            i16,
            Option<i64>,
            Option<String>,
            String,
            Option<String>,
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<C> = sqlx::query_as(
            "SELECT etat, offre_code, debut_le, fin_le, preavis_le, preavis_jours, prix_centimes, periodicite, sous_traitance_etat,
                    suspendu_motif FROM plt_etablissement_contrat WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let c = c.ok_or(DomainError::NotFound)?;
        let f: Vec<L> = sqlx::query_as(FACTURES)
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        Ok(ContratVue {
            etat: c.0,
            offre: c.1,
            debut_le: c.2,
            fin_le: c.3,
            preavis_le: c.4,
            preavis_jours: c.5,
            prix_centimes: c.6,
            periodicite: c.7,
            sous_traitance: c.8,
            suspendu_motif: c.9,
            factures: f.into_iter().map(facture).collect(),
        })
    }

    /// Enregistre ou corrige le contrat (console). Un établissement ancien sans contrat en reçoit un.
    pub async fn plateforme_contrat_modifier(
        &self,
        etab: Uuid,
        b: &ModifierContrat,
    ) -> Result<(), EntDbError> {
        if b.etat
            .as_deref()
            .is_some_and(|e| !["pilote", "essai", "actif"].contains(&e))
        {
            return Err(refus(
                "état : pilote, essai ou actif (préavis, suspension et fin ont leur commande)",
            ));
        }
        if b.prix_centimes.is_some_and(|p| p < 0) {
            return Err(refus("prix négatif"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO plt_etablissement_contrat (etablissement_id, etat) VALUES ($1, 'pilote') ON CONFLICT (etablissement_id) DO NOTHING",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE plt_etablissement_contrat SET etat = coalesce($2, etat), offre_code = coalesce($3, offre_code),
                    debut_le = coalesce($4, debut_le), fin_le = coalesce($5, fin_le), prix_centimes = coalesce($6, prix_centimes),
                    periodicite = coalesce($7, periodicite), preavis_jours = coalesce($8, preavis_jours),
                    tva_centiemes = coalesce($9, tva_centiemes), facturation_nom = coalesce($10, facturation_nom),
                    facturation_adresse = coalesce($11, facturation_adresse), facturation_courriel = coalesce($12, facturation_courriel),
                    sous_traitance_etat = coalesce($13, sous_traitance_etat),
                    sous_traitance_document_id = coalesce($14, sous_traitance_document_id)
              WHERE etablissement_id = $1 AND ($2::text IS NULL OR etat IN ('pilote', 'essai', 'actif'))",
        )
        .bind(etab)
        .bind(&b.etat)
        .bind(&b.offre)
        .bind(b.debut_le)
        .bind(b.fin_le)
        .bind(b.prix_centimes)
        .bind(&b.periodicite)
        .bind(b.preavis_jours)
        .bind(b.tva_centiemes)
        .bind(&b.facturation_nom)
        .bind(&b.facturation_adresse)
        .bind(&b.facturation_courriel)
        .bind(&b.sous_traitance)
        .bind(b.sous_traitance_document)
        .execute(&mut *tx)
        .await
        .map_err(db)
        .and_then(|r| if r.rows_affected() == 1 { Ok(()) } else { Err(conflit("contrat suspendu, en préavis ou terminé")) })?;
        journal_mes(
            &mut tx,
            etab,
            None,
            "contrat",
            "Contrat mis à jour par la plateforme",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        ouverture_changee(etab);
        Ok(())
    }

    /// Lecture seule pour tout l'établissement : rien n'est effacé, chacun lit et exporte encore.
    pub async fn plateforme_contrat_suspendre(
        &self,
        etab: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let motif = motif.trim();
        if !(3..=500).contains(&motif.chars().count()) {
            return Err(refus("dites pourquoi (3 à 500 caractères)"));
        }
        self.contrat_transition(
            etab,
            "UPDATE plt_etablissement_contrat SET etat_avant_suspension = etat, etat = 'suspendu', suspendu_motif = $2
              WHERE etablissement_id = $1 AND etat IN ('pilote', 'essai', 'actif', 'preavis')",
            motif,
            &format!("Contrat suspendu, lecture seule : {motif}"),
        )
        .await
    }

    pub async fn plateforme_contrat_reactiver(&self, etab: Uuid) -> Result<(), EntDbError> {
        self.contrat_transition(
            etab,
            "UPDATE plt_etablissement_contrat SET etat = coalesce(etat_avant_suspension, 'pilote'), etat_avant_suspension = NULL,
                    suspendu_motif = nullif($2, '') WHERE etablissement_id = $1 AND etat = 'suspendu'",
            "",
            "Contrat réactivé",
        )
        .await
    }

    /// Passe en préavis : la fin est fixée au terme du préavis prévu au contrat.
    pub async fn plateforme_contrat_preavis(
        &self,
        etab: Uuid,
        le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.contrat_transition(
            etab,
            "UPDATE plt_etablissement_contrat SET etat = 'preavis', preavis_le = $2::date, fin_le = $2::date + preavis_jours
              WHERE etablissement_id = $1 AND etat IN ('pilote', 'essai', 'actif') AND offre_code IS NOT NULL",
            &le.to_string(),
            &format!("Préavis reçu le {} : pensez à demander l'export complet de vos données", le.format("%d/%m/%Y")),
        )
        .await
    }

    /// Fin de contrat : les portes se ferment aux familles et aux personnels. L'effacement des données garde son propre circuit
    /// (deux personnes, attestation), jamais déclenché ici.
    pub async fn plateforme_contrat_terminer(
        &self,
        etab: Uuid,
        le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.contrat_transition(
            etab,
            "WITH t AS (UPDATE plt_etablissement_contrat SET etat = 'termine', fin_le = greatest($2::date, debut_le)
                         WHERE etablissement_id = $1 AND etat <> 'termine' RETURNING etablissement_id)
             INSERT INTO mes_porte (etablissement_id, porte, etat, motif, change_le)
             SELECT t.etablissement_id, p, 'fermee', 'Fin du contrat', now() FROM t, unnest(ARRAY['ouvert_personnels', 'ouvert_familles']) p
             ON CONFLICT (etablissement_id, porte) DO UPDATE SET etat = 'fermee', motif = 'Fin du contrat', change_par = NULL,
                    change_le = now(), modifie_le = now()",
            &le.to_string(),
            "Contrat terminé : l'ENT est fermé aux personnels et aux familles",
        )
        .await
    }

    async fn contrat_transition(
        &self,
        etab: Uuid,
        sql: &'static str,
        valeur: &str,
        resume: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(sql)
            .bind(etab)
            .bind(valeur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(conflit("le contrat n'est pas dans un état qui le permet"));
        }
        journal_mes(&mut tx, etab, None, "contrat", resume).await?;
        tx.commit().await.map_err(db)?;
        ouverture_changee(etab);
        Ok(())
    }

    /// Rattache l'établissement à un organisme (mêmes gestionnaires). N'ouvre aucune donnée d'un établissement à l'autre.
    pub async fn plateforme_organisme_lier(
        &self,
        etab: Uuid,
        avec: Uuid,
    ) -> Result<Uuid, EntDbError> {
        if etab == avec {
            return Err(refus("deux établissements différents"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let connu: Option<Uuid> = sqlx::query_scalar(
            "SELECT organisme_id FROM plt_etablissement_organisme WHERE etablissement_id = $1",
        )
        .bind(avec)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let organisme = connu.unwrap_or_else(Uuid::new_v4);
        for (e, change) in [(avec, false), (etab, true)] {
            let sql = if change {
                "INSERT INTO plt_etablissement_organisme (organisme_id, etablissement_id) VALUES ($1,$2)
                 ON CONFLICT (etablissement_id) DO UPDATE SET organisme_id = $1, lie_le = now()"
            } else {
                "INSERT INTO plt_etablissement_organisme (organisme_id, etablissement_id) VALUES ($1,$2) ON CONFLICT DO NOTHING"
            };
            sqlx::query(sql)
                .bind(organisme)
                .bind(e)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journal_mes(
            &mut tx,
            etab,
            None,
            "contrat",
            "Rattaché à un organisme de gestion (aucune donnée partagée)",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(organisme)
    }

    /// Émet la facture de la prochaine période si elle a commencé. `None` : rien à facturer (pilote, essai, déjà à jour, contrat fini).
    pub async fn plateforme_facturer(
        &self,
        etab: Uuid,
        jour: NaiveDate,
        ed: &Editeur,
    ) -> Result<Option<String>, EntDbError> {
        type C = (
            String,
            Option<NaiveDate>,
            Option<NaiveDate>,
            Option<i64>,
            Option<String>,
            i32,
            Option<String>,
            Option<String>,
            String,
            String,
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<C> = sqlx::query_as(
            "SELECT c.etat, c.debut_le, c.fin_le, c.prix_centimes, c.periodicite, c.tva_centiemes, c.facturation_nom,
                    c.facturation_adresse, coalesce(c.offre_code, 'ScolIA'), e.nom
               FROM plt_etablissement_contrat c JOIN ent_etablissement e ON e.id = c.etablissement_id
              WHERE c.etablissement_id = $1 FOR UPDATE OF c",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let c = c.ok_or(DomainError::NotFound)?;
        if !["actif", "preavis"].contains(&c.0.as_str()) {
            return Ok(None);
        }
        let (Some(debut), Some(prix), Some(periodicite)) = (c.1, c.3, c.4) else {
            return Err(refus("complétez le contrat : début, prix et périodicité"));
        };
        if prix == 0 {
            return Ok(None);
        }
        let derniere: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(f.periode_fin) FROM plt_facture_abonnement f WHERE f.etablissement_id = $1 AND f.nature = 'facture'
                AND NOT EXISTS (SELECT 1 FROM plt_facture_abonnement a WHERE a.annule_id = f.id)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let depuis = derniere.map_or(debut, |d| d + Duration::days(1));
        if depuis > jour {
            return Ok(None);
        }
        let Some((fin, ht)) = periode(depuis, &periodicite, prix, c.2) else {
            return Ok(None);
        };
        let rang = numero_suivant(&mut tx, jour.year()).await?;
        sqlx::query(
            "INSERT INTO plt_facture_abonnement (id, etablissement_id, annee, rang, periode_debut, periode_fin, emise_le, echeance_le,
                    libelle, ht_centimes, tva_centiemes, tva_centimes, emetteur_nom, emetteur_adresse, emetteur_siret, emetteur_tva,
                    client_nom, client_adresse)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(jour.year() as i16)
        .bind(rang)
        .bind(depuis)
        .bind(fin)
        .bind(jour)
        .bind(jour + Duration::days(DELAI_PAIEMENT))
        .bind(format!("Abonnement {} du {} au {}", c.8, depuis.format("%d/%m/%Y"), fin.format("%d/%m/%Y")))
        .bind(ht)
        .bind(c.5)
        .bind(tva(ht, i64::from(c.5)))
        .bind(&ed.nom)
        .bind(&ed.adresse)
        .bind(&ed.siret)
        .bind(&ed.tva)
        .bind(c.6.unwrap_or(c.9))
        .bind(&c.7)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let n = numero(jour.year() as i16, rang);
        journal_mes(
            &mut tx,
            etab,
            None,
            "contrat",
            &format!("Facture d'abonnement {n} émise"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(Some(n))
    }

    /// Annule une facture par un avoir du même montant. Une facture payée s'annule aussi : le remboursement se fait hors de l'ENT.
    pub async fn plateforme_facture_avoir(
        &self,
        etab: Uuid,
        numero_facture: &str,
        jour: NaiveDate,
    ) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (id, _) = trouver(&mut tx, etab, numero_facture).await?;
        let rang = numero_suivant(&mut tx, jour.year()).await?;
        let n = sqlx::query(
            "INSERT INTO plt_facture_abonnement (id, etablissement_id, annee, rang, nature, annule_id, periode_debut, periode_fin, emise_le,
                    echeance_le, libelle, ht_centimes, tva_centiemes, tva_centimes, emetteur_nom, emetteur_adresse, emetteur_siret,
                    emetteur_tva, client_nom, client_adresse)
             SELECT $3, etablissement_id, $4, $5, 'avoir', id, periode_debut, periode_fin, $6, $6, 'Avoir sur la facture ' || $7,
                    ht_centimes, tva_centiemes, tva_centimes, emetteur_nom, emetteur_adresse, emetteur_siret, emetteur_tva, client_nom,
                    client_adresse
               FROM plt_facture_abonnement f WHERE f.etablissement_id = $1 AND f.id = $2 AND f.nature = 'facture'
                AND NOT EXISTS (SELECT 1 FROM plt_facture_abonnement a WHERE a.annule_id = f.id)",
        )
        .bind(etab)
        .bind(id)
        .bind(Uuid::new_v4())
        .bind(jour.year() as i16)
        .bind(rang)
        .bind(jour)
        .bind(numero_facture)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("facture déjà annulée, ou c'est un avoir"));
        }
        let avoir = numero(jour.year() as i16, rang);
        journal_mes(
            &mut tx,
            etab,
            None,
            "contrat",
            &format!("Avoir {avoir} sur la facture {numero_facture}"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(avoir)
    }

    pub async fn plateforme_facture_payee(
        &self,
        etab: Uuid,
        numero_facture: &str,
        le: NaiveDate,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (id, _) = trouver(&mut tx, etab, numero_facture).await?;
        sqlx::query("UPDATE plt_facture_abonnement SET payee_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journal_mes(
            &mut tx,
            etab,
            None,
            "contrat",
            &format!("Facture {numero_facture} payée"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Relance les factures en retard : trois au plus, à quinze jours d'écart, à l'adresse de facturation.
    pub async fn plateforme_factures_relancer(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let courriel: Option<String> =
            sqlx::query_scalar("SELECT facturation_courriel FROM plt_etablissement_contrat WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .flatten();
        let courriel = courriel.ok_or(refus("aucune adresse de facturation dans le contrat"))?;
        let dues: Vec<(Uuid, i16, i32, i64, NaiveDate)> = sqlx::query_as(
            "SELECT f.id, f.annee, f.rang, f.ht_centimes + f.tva_centimes, f.echeance_le FROM plt_facture_abonnement f
              WHERE f.etablissement_id = $1 AND f.nature = 'facture' AND f.payee_le IS NULL AND f.echeance_le < $2 AND f.relances < 3
                AND (f.relancee_le IS NULL OR f.relancee_le <= $2::date - 15)
                AND NOT EXISTS (SELECT 1 FROM plt_facture_abonnement a WHERE a.annule_id = f.id) ORDER BY f.echeance_le",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut n = 0;
        for (id, annee, rang, ttc, echeance) in dues {
            let num = numero(annee, rang);
            let corps = format!(
                "Bonjour,\n\nSauf erreur de notre part, la facture {num} ({}) arrivée à échéance le {} n'est pas réglée.\nElle est disponible dans l'ENT, page « Mon contrat ».\n\nSi le paiement est déjà parti, ignorez ce message.\n",
                euros(ttc),
                echeance.format("%d/%m/%Y")
            );
            let parti = self
                .mailer()
                .send(OutgoingMail {
                    to: courriel.clone(),
                    subject: format!("Rappel : facture {num}"),
                    body_text: corps,
                    attachments: vec![],
                })
                .await
                .is_ok_and(|r| self.envoi_reussi(&r));
            if !parti {
                return Err(EntDbError::EnvoiImpossible);
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query(
                "UPDATE plt_facture_abonnement SET relances = relances + 1, relancee_le = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journal_mes(
                &mut tx,
                etab,
                None,
                "contrat",
                &format!("Rappel envoyé pour la facture {num}"),
            )
            .await?;
            tx.commit().await.map_err(db)?;
            n += 1;
        }
        Ok(n)
    }

    /// Facture en PDF, pour l'établissement concerné.
    pub async fn facture_abonnement_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ContratLire)
            .await?;
        type F = (
            i16,
            i32,
            String,
            String,
            NaiveDate,
            NaiveDate,
            i64,
            i32,
            i64,
        );
        type M = (
            String,
            String,
            String,
            Option<String>,
            String,
            Option<String>,
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f: Option<F> = sqlx::query_as(
            "SELECT annee, rang, nature, libelle, emise_le, echeance_le, ht_centimes, tva_centiemes, tva_centimes
               FROM plt_facture_abonnement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let f = f.ok_or(DomainError::NotFound)?;
        let m: M = sqlx::query_as(
            "SELECT emetteur_nom, emetteur_adresse, emetteur_siret, emetteur_tva, client_nom, client_adresse
               FROM plt_facture_abonnement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let num = numero(f.0, f.1);
        let titre = if f.2 == "avoir" {
            format!("Avoir {num}")
        } else {
            format!("Facture {num}")
        };
        let mut d = Document::new(Meta {
            titre: titre.clone(),
            auteur: m.0.clone(),
            creation: None,
        })
        .avec_pied(&format!("{} · SIRET {}", m.0, m.2));
        d.titre(&titre);
        d.paragraphe(&m.0);
        d.paragraphe(&m.1);
        if let Some(t) = &m.3 {
            d.paragraphe(&format!("TVA intracommunautaire : {t}"));
        }
        d.espace(12.0);
        d.sous_titre("Client");
        d.paragraphe(&m.4);
        if let Some(a) = &m.5 {
            d.paragraphe(a);
        }
        d.espace(12.0);
        d.ligne_droite(
            "Date d'émission",
            &f.4.format("%d/%m/%Y").to_string(),
            false,
        );
        if f.2 != "avoir" {
            d.ligne_droite(
                "À payer avant le",
                &f.5.format("%d/%m/%Y").to_string(),
                false,
            );
        }
        d.espace(8.0);
        let mut t = Tableau::new(vec![
            Colonne::new("Désignation", 5.0, Align::Gauche),
            Colonne::new("Montant hors taxes", 2.0, Align::Droite),
        ]);
        t.lignes.push(Ligne::new(vec![f.3.clone(), euros(f.6)]));
        d.tableau(&t);
        d.espace(8.0);
        d.ligne_droite("Total hors taxes", &euros(f.6), false);
        d.ligne_droite(
            &format!("TVA {},{:02} %", f.7 / 100, f.7 % 100),
            &euros(f.8),
            false,
        );
        d.ligne_droite("Total toutes taxes comprises", &euros(f.6 + f.8), true);
        if f.7 == 0 {
            d.paragraphe("TVA non applicable.");
        }
        if f.2 != "avoir" {
            d.espace(8.0);
            d.paragraphe("En cas de retard de paiement : pénalités au taux de trois fois l'intérêt légal et indemnité forfaitaire de recouvrement de 40 €. Pas d'escompte pour paiement anticipé.");
        }
        Ok((format!("{num}.pdf"), d.octets()))
    }
}

/// Facture de cet établissement à partir de son numéro.
async fn trouver(
    conn: &mut PgConnection,
    etab: Uuid,
    num: &str,
) -> Result<(Uuid, String), EntDbError> {
    let mut p = num.split('-');
    let (Some("SCO"), Some(Ok(a)), Some(Ok(r)), None) = (
        p.next(),
        p.next().map(str::parse::<i16>),
        p.next().map(str::parse::<i32>),
        p.next(),
    ) else {
        return Err(refus("numéro attendu : SCO-2027-0001"));
    };
    let l: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, nature FROM plt_facture_abonnement WHERE etablissement_id = $1 AND annee = $2 AND rang = $3 AND nature = 'facture'",
    )
    .bind(etab)
    .bind(a)
    .bind(r)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    l.ok_or(DomainError::NotFound.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn periodes_entieres_et_prorata_de_fin() {
        assert_eq!(
            periode(d(2027, 9, 1), "annuelle", 120_000, None),
            Some((d(2028, 8, 31), 120_000))
        );
        assert_eq!(
            periode(d(2027, 1, 31), "mensuelle", 10_000, None),
            Some((d(2027, 2, 27), 10_000))
        );
        // Trois mois et une fin au bout de 46 jours sur 92.
        assert_eq!(
            periode(d(2027, 7, 1), "trimestrielle", 9_200, Some(d(2027, 8, 15))),
            Some((d(2027, 8, 15), 4_600))
        );
        assert_eq!(
            periode(d(2027, 7, 1), "mensuelle", 9_200, Some(d(2027, 6, 30))),
            None
        );
        assert_eq!(periode(d(2027, 7, 1), "autre", 9_200, None), None);
    }

    #[test]
    fn numeros_et_montants_lisibles() {
        assert_eq!(numero(2027, 12), "SCO-2027-0012");
        assert_eq!(
            (euros(5), euros(123_456_789)),
            ("0,05 €".into(), "1 234 567,89 €".into())
        );
    }
}
