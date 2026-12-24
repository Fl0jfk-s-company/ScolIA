//! Socle 48 (comptabilité), lot CG19 : **veille réglementaire réduite** (migration 2991).
//!
//! Seuils, taux, références de texte et formats sont des **paramètres datés** avec leur source (R-CG33), en ajout seul : une valeur passée
//! ne se réécrit pas (elle a servi à des états), on fixe la suivante à une date postérieure. Le catalogue ci-dessous liste les clés
//! connues et leurs valeurs de départ (`initialiser`) ; les valeurs relevées « [V-sec] » dans la conception sont à confirmer avec le
//! cabinet, ce que dit leur source. Des **notes de version réglementaire** (CGA-362) annoncent chaque changement à l'établissement.
//! Lecture : `comptabilite.lire` ; écriture : `comptabilite.parametrer`.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite_reglementaire::*;
use uuid::Uuid;

/// Valeur d'un paramètre du catalogue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Valeur {
    Centimes(i64),
    Bp(i32),
    Texte(&'static str),
}

pub struct DefautParametre {
    pub valide_du: (i32, u32, u32),
    pub valeur: Valeur,
    pub source: &'static str,
}

pub struct ParametreCatalogue {
    pub cle: &'static str,
    pub libelle: &'static str,
    pub genre: &'static str,
    pub defauts: &'static [DefautParametre],
}

const fn d(valide_du: (i32, u32, u32), valeur: Valeur, source: &'static str) -> DefautParametre {
    DefautParametre {
        valide_du,
        valeur,
        source,
    }
}

pub const CATALOGUE: &[ParametreCatalogue] = &[
    ParametreCatalogue {
        cle: "seuil_commande_publique_fournitures_services_ht",
        libelle:
            "Seuil de dispense de publicité et de mise en concurrence, fournitures et services (HT)",
        genre: "montant_centimes",
        defauts: &[
            d(
                (2020, 1, 1),
                Valeur::Centimes(4_000_000),
                "CCP R2122-8 (40 000 € HT avant le 1-4-2026)",
            ),
            d(
                (2026, 4, 1),
                Valeur::Centimes(6_000_000),
                "décret du 29-12-2025 [V-sec] : numéro à confirmer",
            ),
        ],
    },
    ParametreCatalogue {
        cle: "seuil_commande_publique_travaux_ht",
        libelle: "Seuil de dispense de publicité et de mise en concurrence, travaux (HT)",
        genre: "montant_centimes",
        defauts: &[d(
            (2020, 1, 1),
            Valeur::Centimes(10_000_000),
            "CCP R2122-8 [V-sec]",
        )],
    },
    ParametreCatalogue {
        cle: "seuil_europeen_fournitures_services_ht",
        libelle:
            "Seuil européen, fournitures et services des pouvoirs adjudicateurs non centraux (HT)",
        genre: "montant_centimes",
        defauts: &[d(
            (2026, 1, 1),
            Valeur::Centimes(21_600_000),
            "règlement délégué de la Commission [V-sec]",
        )],
    },
    ParametreCatalogue {
        cle: "tva_taux_normal",
        libelle: "Taux normal de TVA",
        genre: "taux_bp",
        defauts: &[d((2014, 1, 1), Valeur::Bp(2000), "CGI art. 278")],
    },
    ParametreCatalogue {
        cle: "tva_taux_intermediaire",
        libelle: "Taux intermédiaire de TVA",
        genre: "taux_bp",
        defauts: &[d((2014, 1, 1), Valeur::Bp(1000), "CGI art. 279")],
    },
    ParametreCatalogue {
        cle: "tva_taux_reduit",
        libelle: "Taux réduit de TVA",
        genre: "taux_bp",
        defauts: &[d((2014, 1, 1), Valeur::Bp(550), "CGI art. 278-0 bis")],
    },
    ParametreCatalogue {
        cle: "tva_taux_super_reduit",
        libelle: "Taux super réduit de TVA",
        genre: "taux_bp",
        defauts: &[d((2014, 1, 1), Valeur::Bp(210), "CGI art. 281 quater")],
    },
    ParametreCatalogue {
        cle: "reference_texte_tva",
        libelle: "Texte de référence de la TVA (aucune référence d'article codée en dur)",
        genre: "texte",
        defauts: &[
            d((2020, 1, 1), Valeur::Texte("CGI, article 289 bis"), "CGI"),
            d(
                (2027, 1, 1),
                Valeur::Texte("CIBS (ordonnance 2025-1247)"),
                "recodification au 1-1-2027 [V]",
            ),
        ],
    },
    ParametreCatalogue {
        cle: "plan_comptable_version",
        libelle: "Version du plan de comptes (recueil ANC secteur non lucratif)",
        genre: "texte",
        defauts: &[d(
            (2026, 1, 1),
            Valeur::Texte("ANC 2018-06 modifié (2020-08, 2022-04, 2023-01)"),
            "recueil ANC au 1-1-2026",
        )],
    },
    ParametreCatalogue {
        cle: "fec_format",
        libelle: "Format du fichier des écritures comptables (FEC)",
        genre: "texte",
        defauts: &[d(
            (2026, 1, 1),
            Valeur::Texte("fichier à plat, tabulation, UTF-8"),
            "art. A47 A-1 du LPF ; S-4834 à confirmer avec le cabinet",
        )],
    },
    ParametreCatalogue {
        cle: "facture_electronique_reception",
        libelle: "Formats de facture électronique à la réception",
        genre: "texte",
        defauts: &[d(
            (2026, 9, 1),
            Valeur::Texte("Factur-X, UBL, CII via plateforme agréée"),
            "obligation de réception du 1-9-2026 [V-sec]",
        )],
    },
];

/// Valeur en vigueur à `date` parmi des versions `(valide_du, valeur)` triées par date croissante, et prochain changement.
pub fn en_vigueur<T: Clone>(
    versions: &[(NaiveDate, T)],
    date: NaiveDate,
) -> (Option<&(NaiveDate, T)>, Option<NaiveDate>) {
    let courante = versions.iter().rev().find(|v| v.0 <= date);
    let suivante = versions.iter().find(|v| v.0 > date).map(|v| v.0);
    (courante, suivante)
}

fn trouver(cle: &str) -> Option<&'static ParametreCatalogue> {
    CATALOGUE.iter().find(|p| p.cle == cle)
}

type Brute = (
    String,
    String,
    Option<i64>,
    Option<i32>,
    Option<String>,
    NaiveDate,
    String,
);

impl PgEnt {
    /// Pose les valeurs de départ du catalogue qui manquent (`comptabilite.parametrer`), sans toucher à celles qui existent.
    pub async fn cg_reglementation_initialiser_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<InitialisationReglementaireDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut ajoutes = 0;
        for p in CATALOGUE {
            for v in p.defauts {
                let du = NaiveDate::from_ymd_opt(v.valide_du.0, v.valide_du.1, v.valide_du.2)
                    .ok_or_else(|| refus("date du catalogue"))?;
                let (c, b, t) = match v.valeur {
                    Valeur::Centimes(x) => (Some(x), None, None),
                    Valeur::Bp(x) => (None, Some(x), None),
                    Valeur::Texte(x) => (None, None, Some(x)),
                };
                let n = sqlx::query(
                    "INSERT INTO ent_cg_parametre (id, etablissement_id, cle, genre, valeur_centimes, valeur_bp, valeur_texte, valide_du, source, \
                        fixe_par_user_id, fixe_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) ON CONFLICT DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(p.cle)
                .bind(p.genre)
                .bind(c)
                .bind(b)
                .bind(t)
                .bind(du)
                .bind(v.source)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
                ajoutes += n as i64;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(InitialisationReglementaireDto { ajoutes })
    }

    /// Valeurs en vigueur à une date (`comptabilite.lire`) ; sans date, aujourd'hui côté appelant.
    pub async fn cg_parametres_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        date: NaiveDate,
    ) -> Result<Vec<ParametreDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<Brute> = sqlx::query_as(
            "SELECT cle, genre, valeur_centimes, valeur_bp, valeur_texte, valide_du, source FROM ent_cg_parametre \
              WHERE etablissement_id = $1 ORDER BY cle, valide_du",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut v = Vec::new();
        for p in CATALOGUE {
            let versions: Vec<(NaiveDate, &Brute)> = rows
                .iter()
                .filter(|r| r.0 == p.cle)
                .map(|r| (r.5, r))
                .collect();
            let (courante, suivante) = en_vigueur(&versions, date);
            if let Some((du, r)) = courante {
                v.push(ParametreDto {
                    cle: p.cle.into(),
                    libelle: p.libelle.into(),
                    genre: r.1.clone(),
                    valeur_centimes: r.2,
                    valeur_bp: r.3,
                    valeur_texte: r.4.clone(),
                    valide_du: *du,
                    source: r.6.clone(),
                    prochain_changement: suivante,
                });
            }
        }
        Ok(v)
    }

    /// Historique d'un paramètre (`comptabilite.lire`), de la première valeur à la dernière.
    pub async fn cg_parametre_historique_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cle: &str,
    ) -> Result<Vec<VersionParametreDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        if trouver(cle).is_none() {
            return Err(refus("paramètre inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(NaiveDate, Option<i64>, Option<i32>, Option<String>, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT valide_du, valeur_centimes, valeur_bp, valeur_texte, source, fixe_le FROM ent_cg_parametre \
              WHERE etablissement_id = $1 AND cle = $2 ORDER BY valide_du",
        )
        .bind(etab)
        .bind(cle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let fins: Vec<Option<NaiveDate>> = (0..rows.len())
            .map(|i| rows.get(i + 1).and_then(|n| n.0.pred_opt()))
            .collect();
        Ok(rows
            .into_iter()
            .zip(fins)
            .map(|(r, fin)| VersionParametreDto {
                valide_du: r.0,
                valide_au: fin,
                valeur_centimes: r.1,
                valeur_bp: r.2,
                valeur_texte: r.3,
                source: r.4,
                fixe_le: r.5,
            })
            .collect())
    }

    /// Fixe une nouvelle valeur (`comptabilite.parametrer`) : clé du catalogue, genre respecté, date strictement postérieure à la dernière.
    pub async fn cg_parametre_fixer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &FixerParametreBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ParametreDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let p = trouver(&b.cle).ok_or_else(|| refus("paramètre inconnu du catalogue"))?;
        let source = b.source.trim();
        if !(3..=300).contains(&source.chars().count()) {
            return Err(refus("source obligatoire (3 à 300 caractères) : texte officiel ou décision à l'origine du changement"));
        }
        let texte = b.valeur_texte.as_deref().map(str::trim);
        let bonne = match p.genre {
            "montant_centimes" => {
                b.valeur_centimes.is_some_and(|x| x >= 0)
                    && b.valeur_bp.is_none()
                    && texte.is_none()
            }
            "taux_bp" => {
                b.valeur_bp.is_some_and(|x| (0..=10_000).contains(&x))
                    && b.valeur_centimes.is_none()
                    && texte.is_none()
            }
            _ => {
                texte.is_some_and(|t| (1..=300).contains(&t.chars().count()))
                    && b.valeur_centimes.is_none()
                    && b.valeur_bp.is_none()
            }
        };
        if !bonne {
            return Err(refus("la valeur ne correspond pas au genre du paramètre"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let derniere: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(valide_du) FROM ent_cg_parametre WHERE etablissement_id = $1 AND cle = $2",
        )
        .bind(etab)
        .bind(&b.cle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if derniere.is_some_and(|x| b.valide_du <= x) {
            return Err(conflit("une valeur passée ne se réécrit pas : fixer une date postérieure à la dernière valeur"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_parametre (id, etablissement_id, cle, genre, valeur_centimes, valeur_bp, valeur_texte, valide_du, source, \
                fixe_par_user_id, fixe_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&b.cle)
        .bind(p.genre)
        .bind(b.valeur_centimes)
        .bind(b.valeur_bp)
        .bind(texte)
        .bind(b.valide_du)
        .bind(source)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let jour = b.valide_du;
        let v = self.cg_parametres_a(etab, actor, role, jour).await?;
        v.into_iter()
            .find(|x| x.cle == b.cle)
            .ok_or_else(|| refus("paramètre introuvable"))
    }

    /// Notes de version réglementaire (`comptabilite.lire`), la plus récente d'abord.
    pub async fn cg_notes_version_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<NoteVersionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, String, String, NaiveDate, Option<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, titre, contenu, date_effet, cle, publiee_le FROM ent_cg_note_version WHERE etablissement_id = $1 \
              ORDER BY date_effet DESC, publiee_le DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| NoteVersionDto {
                id: r.0,
                titre: r.1,
                contenu: r.2,
                date_effet: r.3,
                cle: r.4,
                publiee_le: r.5,
            })
            .collect())
    }

    /// Publie une note (`comptabilite.parametrer`).
    pub async fn cg_publier_note_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PublierNoteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteVersionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let (titre, contenu) = (b.titre.trim(), b.contenu.trim());
        if !(3..=120).contains(&titre.chars().count())
            || !(1..=2000).contains(&contenu.chars().count())
        {
            return Err(refus(
                "titre de 3 à 120 caractères, contenu de 1 à 2 000 caractères",
            ));
        }
        if b.cle.as_deref().is_some_and(|c| trouver(c).is_none()) {
            return Err(refus("paramètre inconnu du catalogue"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cg_note_version (id, etablissement_id, titre, contenu, date_effet, cle, publiee_par_user_id, publiee_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(titre)
        .bind(contenu)
        .bind(b.date_effet)
        .bind(b.cle.as_deref())
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(NoteVersionDto {
            id,
            titre: titre.into(),
            contenu: contenu.into(),
            date_effet: b.date_effet,
            cle: b.cle.clone(),
            publiee_le: maintenant,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// Non-régression : le catalogue est cohérent (clés uniques, dates croissantes, valeur du bon genre) et ses valeurs clés sont figées.
    #[test]
    fn catalogue_coherent_et_fige() {
        let mut vues = std::collections::HashSet::new();
        for p in CATALOGUE {
            assert!(vues.insert(p.cle), "clé en double {}", p.cle);
            assert!(!p.defauts.is_empty());
            let mut prec = None;
            for v in p.defauts {
                let dt = NaiveDate::from_ymd_opt(v.valide_du.0, v.valide_du.1, v.valide_du.2)
                    .expect("date");
                assert!(
                    prec.is_none_or(|x| dt > x),
                    "dates croissantes pour {}",
                    p.cle
                );
                prec = Some(dt);
                let genre = match v.valeur {
                    Valeur::Centimes(_) => "montant_centimes",
                    Valeur::Bp(_) => "taux_bp",
                    Valeur::Texte(_) => "texte",
                };
                assert_eq!(genre, p.genre, "{}", p.cle);
                assert!(v.source.len() >= 3);
            }
        }
        let seuil = trouver("seuil_commande_publique_fournitures_services_ht").unwrap();
        assert_eq!(seuil.defauts[0].valeur, Valeur::Centimes(4_000_000));
        assert_eq!(seuil.defauts[1].valeur, Valeur::Centimes(6_000_000));
        assert_eq!(
            trouver("tva_taux_normal").unwrap().defauts[0].valeur,
            Valeur::Bp(2000)
        );
    }

    #[test]
    fn valeur_en_vigueur_a_une_date() {
        let v = vec![(j(2020, 1, 1), 40), (j(2026, 4, 1), 60)];
        assert_eq!(en_vigueur(&v, j(2026, 3, 31)).0.map(|x| x.1), Some(40));
        assert_eq!(en_vigueur(&v, j(2026, 3, 31)).1, Some(j(2026, 4, 1)));
        assert_eq!(en_vigueur(&v, j(2026, 4, 1)).0.map(|x| x.1), Some(60));
        assert_eq!(en_vigueur(&v, j(2026, 4, 1)).1, None);
        assert!(en_vigueur(&v, j(2019, 12, 31)).0.is_none());
    }
}
