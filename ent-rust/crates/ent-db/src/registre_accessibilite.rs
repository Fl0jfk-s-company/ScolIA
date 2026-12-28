//! **Registre public d'accessibilité** (migration 7933 ; code de la construction et de l'habitation, art. R164-6, arrêté
//! du 19 avril 2017). La liste des rubriques est celle du code (prestations fournies) et de l'arrêté (pièces) ; l'établissement dit pour chacune ce qu'il tient à
//! disposition. L'ENT n'affirme jamais que l'établissement est accessible ni conforme. Lecture : `batiment.lire` ;
//! saisie : `batiment.gerer`. Le PDF est celui qu'on met à l'accueil.

use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_pdf::{Document, Meta};
use ent_types::obligations::*;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Code, libellé, réservée aux catégories 1 à 4, se renouvelle chaque année.
pub const RUBRIQUES: [(&str, &str, bool, bool); 11] = [
    (
        "prestations",
        "Prestations fournies dans l'établissement et leur accessibilité",
        false,
        false,
    ),
    (
        "attestation_travaux",
        "Attestation d'achèvement des travaux (établissement neuf)",
        false,
        false,
    ),
    (
        "attestation_conformite",
        "Attestation d'accessibilité (établissement conforme au 31 décembre 2014)",
        false,
        false,
    ),
    (
        "adap_calendrier",
        "Calendrier de l'agenda d'accessibilité programmée",
        false,
        false,
    ),
    (
        "adap_bilan",
        "Bilan à mi-parcours des travaux programmés",
        false,
        false,
    ),
    (
        "adap_achevement",
        "Attestation d'achèvement de l'agenda d'accessibilité programmée",
        false,
        false,
    ),
    (
        "derogations",
        "Arrêtés préfectoraux accordant des dérogations",
        false,
        false,
    ),
    (
        "notice",
        "Notice d'accessibilité (autorisation de travaux)",
        false,
        false,
    ),
    (
        "aide_accueil",
        "Document d'aide à l'accueil des personnes handicapées, pour le personnel",
        false,
        false,
    ),
    (
        "maintenance",
        "Maintenance des équipements d'accessibilité (ascenseurs, élévateurs, rampes)",
        false,
        false,
    ),
    (
        "formation",
        "Attestation annuelle de formation du personnel d'accueil",
        true,
        true,
    ),
];

fn rubriques_de(
    categorie: i16,
) -> impl Iterator<Item = &'static (&'static str, &'static str, bool, bool)> {
    RUBRIQUES.iter().filter(move |r| !r.2 || categorie <= 4)
}

impl PgEnt {
    async fn acc_exiger(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        saisir: bool,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, actor, role, Action::BatimentGerer)
            .await?
        {
            return Ok(());
        }
        if saisir {
            return Err(EntDbError::Forbidden);
        }
        self.fin_exiger(etab, actor, role, Action::BatimentLire)
            .await
    }

    async fn acc_lire(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<RegistreAccessibiliteDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let registres: Vec<(Uuid, String, i16)> = sqlx::query_as(
            "SELECT id, site, categorie FROM ent_acc_registre WHERE etablissement_id = $1 AND retire_le IS NULL ORDER BY site, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let saisies: Vec<(Uuid, String, String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT DISTINCT ON (registre_id, code) registre_id, code, statut, texte, date_piece FROM ent_acc_rubrique \
              WHERE etablissement_id = $1 ORDER BY registre_id, code, saisi_le DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let perime = jour.checked_sub_months(Months::new(12)).unwrap_or(jour);
        Ok(registres
            .into_iter()
            .map(|(id, site, categorie)| RegistreAccessibiliteDto {
                rubriques: rubriques_de(categorie)
                    .map(|(code, libelle, _, annuelle)| {
                        let s = saisies.iter().find(|s| s.0 == id && s.1 == *code);
                        let statut = s.map_or("a_completer", |s| s.2.as_str()).to_string();
                        let date_piece = s.and_then(|s| s.4);
                        RubriqueAccessibiliteDto {
                            code: (*code).into(),
                            libelle: (*libelle).into(),
                            a_actualiser: *annuelle
                                && statut == "fourni"
                                && date_piece.is_some_and(|d| d <= perime),
                            statut,
                            texte: s.map(|s| s.3.clone()).unwrap_or_default(),
                            date_piece,
                        }
                    })
                    .collect(),
                id,
                site,
                categorie,
            })
            .collect())
    }

    pub async fn acc_registres_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RegistreAccessibiliteDto>, EntDbError> {
        self.acc_exiger(etab, actor, role, false).await?;
        self.acc_lire(etab, domain_eleve::horloge::date_paris(maintenant))
            .await
    }

    pub async fn acc_creer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &NouveauRegistreBody,
    ) -> Result<Uuid, EntDbError> {
        self.acc_exiger(etab, actor, role, true).await?;
        let site = b.site.trim();
        if site.is_empty() || site.chars().count() > 120 || !(1..=5).contains(&b.categorie) {
            return Err(refus(
                "nom du site (120 caractères au plus) et catégorie de 1 à 5",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_acc_registre (id, etablissement_id, site, categorie, cree_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(site)
            .bind(b.categorie)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire un registre ouvert par erreur ou un site quitté ; ses saisies restent en base.
    pub async fn acc_retirer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.acc_exiger(etab, actor, role, true).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_acc_registre SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(crate::vie_scolaire::introuvable());
        }
        Ok(())
    }

    pub async fn acc_saisir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        registre: Uuid,
        b: &RubriqueAccessibiliteBody,
    ) -> Result<(), EntDbError> {
        self.acc_exiger(etab, actor, role, true).await?;
        let texte = b.texte.trim();
        if !["fourni", "sans_objet", "a_completer"].contains(&b.statut.as_str())
            || texte.chars().count() > 2000
        {
            return Err(refus(
                "état de la rubrique ou texte trop long (2 000 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let categorie: Option<i16> = sqlx::query_scalar(
            "SELECT categorie FROM ent_acc_registre WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(registre)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let categorie = categorie.ok_or_else(crate::vie_scolaire::introuvable)?;
        if !rubriques_de(categorie).any(|r| r.0 == b.code) {
            return Err(refus("cette rubrique ne concerne pas cet établissement"));
        }
        sqlx::query("INSERT INTO ent_acc_rubrique (id, etablissement_id, registre_id, code, statut, texte, date_piece, saisi_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(registre)
            .bind(&b.code)
            .bind(&b.statut)
            .bind(texte)
            .bind(b.date_piece)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le registre à mettre à l'accueil. Les rubriques sans objet n'y figurent pas ; celles à compléter sont dites telles.
    pub async fn acc_pdf_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        registre: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<u8>, EntDbError> {
        self.acc_exiger(etab, actor, role, false).await?;
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let r = self
            .acc_lire(etab, jour)
            .await?
            .into_iter()
            .find(|r| r.id == registre)
            .ok_or_else(crate::vie_scolaire::introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(nom_usage, nom_officiel) FROM ent_etablissement_profil WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let nom = nom.unwrap_or_else(|| "Établissement".into());
        let f = |d: NaiveDate| d.format("%d/%m/%Y").to_string();
        let mut d = Document::new(Meta {
            titre: "Registre public d'accessibilité".into(),
            auteur: nom.clone(),
            creation: None,
        })
        .avec_en_tete(&nom)
        .avec_pied(&format!(
            "Édité le {} d'après les saisies de l'établissement",
            f(jour)
        ));
        d.titre("Registre public d'accessibilité");
        d.paragraphe(&format!(
            "{} (établissement recevant du public de catégorie {}).",
            r.site, r.categorie
        ));
        for x in r.rubriques.iter().filter(|x| x.statut != "sans_objet") {
            let date = x
                .date_piece
                .map(|p| format!(" Pièce du {}.", f(p)))
                .unwrap_or_default();
            let etat = match (x.statut.as_str(), x.texte.as_str()) {
                ("fourni", "") => "À disposition à l'accueil.",
                ("fourni", texte) => texte,
                _ => "À compléter.",
            };
            d.paragraphe(&format!("{} : {etat}{date}", x.libelle));
        }
        Ok(d.octets())
    }
}
