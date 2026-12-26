//! Socle 49 (paie), lots RH17c et RH18c (`docs/socles/49_PAIE.md` §34.6, R-RH55, R-RH61) : enregistrement des DSN générées par
//! `ent-dsn`, dépôt, retours (accusé, bilan, CRM), taux de prélèvement à la source reçus.
//!
//! * le fichier reste un objet chiffré hors base ; la base garde l'empreinte, l'état et les anomalies (sans valeur fautive) ;
//! * **R-RH55** : une DSN avec une anomalie bloquante ne passe jamais à `controlee` ni ne se dépose (garde SQL et service) ; chaque
//!   anomalie non bloquante est motivée par la personne qui dépose ;
//! * **R-RH61** : un « annule et remplace » prend le rang suivant du même mois et de la même nature ;
//! * un retour d'une autre déclaration (empreinte différente) est refusé ; les retours et les taux reçus sont en ajout seul ;
//! * droits : `paie.dsn.generer` (enregistrer, lire), `paie.dsn.deposer` (déposer, importer les retours).
//!
//! Hors de ce lot : lecture des fichiers de retour (RH18d), dépôt machine à machine, tâches de la gestionnaire (créées par l'appelant
//! à partir des libellés rendus), calcul de la paie avec le taux reçu.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_dsn::retour::{
    appliquer, AnomalieRetour, ContenuRetour, ErreurRetour, EtatDsn, GraviteRetour, Retour, TauxPas,
};
use ent_dsn::Date;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn etat_de(s: &str) -> Option<EtatDsn> {
    Some(match s {
        "generee" => EtatDsn::Generee,
        "controlee" => EtatDsn::Controlee,
        "deposee" => EtatDsn::Deposee,
        "acceptee" => EtatDsn::Acceptee,
        "rejetee" => EtatDsn::Rejetee,
        _ => return None,
    })
}

fn etat_code(e: EtatDsn) -> &'static str {
    match e {
        EtatDsn::Generee => "generee",
        EtatDsn::Controlee => "controlee",
        EtatDsn::Deposee => "deposee",
        EtatDsn::Acceptee => "acceptee",
        EtatDsn::Rejetee => "rejetee",
    }
}

fn date_dsn(d: NaiveDate) -> Result<Date, EntDbError> {
    use chrono::Datelike;
    Date::new(d.year(), d.month() as u8, d.day() as u8)
        .ok_or_else(|| refus("date hors de la plage admise"))
}

fn date_chrono(d: Date) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.annee, u32::from(d.mois), u32::from(d.jour)).unwrap_or(NaiveDate::MIN)
}

fn texte_ok(s: &str, min: usize, max: usize) -> bool {
    let n = s.trim().chars().count();
    n >= min && n <= max && !s.chars().any(char::is_control)
}

fn code_anomalie_ok(c: &str) -> bool {
    (3..=60).contains(&c.len())
        && c.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// Fichier produit par le serveur, enregistré dans la même transaction que la déclaration.
pub(crate) struct PieceDsn<'a> {
    /// Date du fait d'un signalement.
    pub(crate) fait_le: Option<NaiveDate>,
    pub(crate) texte: &'a str,
    /// Libellés des anomalies, dans l'ordre du corps.
    pub(crate) messages: Vec<String>,
}

impl PgEnt {
    pub(crate) async fn dsn_lire_ou_deposer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::PaieDsnGenerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::PaieDsnDeposer)
                .await?;
        }
        Ok(())
    }

    /// Enregistre une DSN générée (`paie.dsn.generer`). Sans anomalie bloquante elle est `controlee`, sinon `generee`.
    pub async fn dsn_enregistrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &EnregistrerDsnBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DsnDto, EntDbError> {
        self.dsn_enregistrer_piece(etab, actor, role, s, None, maintenant)
            .await
    }

    pub(crate) async fn dsn_enregistrer_piece(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &EnregistrerDsnBody,
        piece: Option<PieceDsn<'_>>,
        maintenant: DateTime<Utc>,
    ) -> Result<DsnDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnGenerer)
            .await?;
        if !(2024..=2100).contains(&s.annee) || !(1..=12).contains(&s.mois) {
            return Err(refus("mois de déclaration hors plage"));
        }
        if !["mensuelle", "arret", "reprise", "fin_contrat"].contains(&s.nature.as_str()) {
            return Err(refus("nature de DSN inconnue"));
        }
        if !["normale", "neant", "annule_remplace"].contains(&s.type_declaration.as_str()) {
            return Err(refus("type de DSN inconnu"));
        }
        if !["P26V01", "P27V01"].contains(&s.norme.as_str()) {
            return Err(refus("norme DSN inconnue"));
        }
        if !["production", "test_editeur"].contains(&s.environnement.as_str()) {
            return Err(refus("environnement inconnu"));
        }
        if s.empreinte.len() != 64
            || !s
                .empreinte
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(refus("empreinte du fichier invalide"));
        }
        let remplace = s.type_declaration == "annule_remplace";
        if remplace != s.annule_remplace_id.is_some()
            || remplace != (s.rang > 0)
            || !(0..=99).contains(&s.rang)
        {
            return Err(refus(
                "annule et remplace : rang et déclaration remplacée vont ensemble",
            ));
        }
        if s.type_declaration == "neant" && s.nature != "mensuelle" {
            return Err(refus("seule une DSN mensuelle peut être néant"));
        }
        if (s.nature == "mensuelle") != s.salarie_id.is_none() {
            return Err(refus("un signalement vise un salarié, une mensuelle aucun"));
        }
        for a in &s.anomalies {
            if !code_anomalie_ok(&a.code)
                || !["bloquante", "non_bloquante"].contains(&a.gravite.as_str())
                || !texte_ok(&a.rubrique, 1, 20)
            {
                return Err(refus("anomalie mal formée"));
            }
        }
        let bloquants = s
            .anomalies
            .iter()
            .filter(|a| a.gravite == "bloquante")
            .count() as i32;
        let non_bloquants = s.anomalies.len() as i32 - bloquants;
        let etat = if bloquants == 0 {
            "controlee"
        } else {
            "generee"
        };
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let employeur_id = match s.salarie_id {
            Some(sal) => {
                let e: Uuid = sqlx::query_scalar("SELECT employeur_id FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(sal)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?
                    .ok_or_else(|| refus("salarié inconnu"))?;
                if s.employeur_id.is_some_and(|x| x != e) {
                    return Err(refus("le salarié relève d'un autre employeur"));
                }
                Some(e)
            }
            None => {
                if let Some(emp) = s.employeur_id {
                    let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_rh_employeur WHERE etablissement_id = $1 AND id = $2)")
                        .bind(etab)
                        .bind(emp)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(db)?;
                    if !existe {
                        return Err(refus("employeur inconnu"));
                    }
                }
                s.employeur_id
            }
        };
        if let Some(cible) = s.annule_remplace_id {
            let c: Option<(i32, i32, String, String, i32, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
                "SELECT annee, mois, nature, environnement, rang, employeur_id, salarie_id FROM ent_dsn_declaration WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(cible)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some((a, m, n, e, r, emp, sal)) = c else {
                return Err(refus("la déclaration à remplacer n'existe pas"));
            };
            if a != s.annee
                || m != s.mois
                || n != s.nature
                || e != s.environnement
                || s.rang != r + 1
                || emp != employeur_id
                || sal != s.salarie_id
            {
                return Err(refus("l'annule et remplace doit viser le même mois, la même nature et le rang précédent"));
            }
        }
        // Une DSN fautive jamais déposée laisse la place à sa nouvelle génération (elle reste en base, « abandonnee »).
        sqlx::query(
            "UPDATE ent_dsn_declaration SET etat = 'abandonnee' WHERE etablissement_id = $1 AND annee = $2 AND mois = $3 AND nature = $4 \
             AND rang = $5 AND environnement = $6 AND employeur_id IS NOT DISTINCT FROM $7 AND salarie_id IS NOT DISTINCT FROM $8 \
             AND fait_le IS NOT DISTINCT FROM $9 AND (etat = 'generee' OR ($10 AND etat = 'controlee'))",
        )
        .bind(etab)
        .bind(s.annee)
        .bind(s.mois)
        .bind(&s.nature)
        .bind(s.rang)
        .bind(&s.environnement)
        .bind(employeur_id)
        .bind(s.salarie_id)
        .bind(piece.as_ref().and_then(|p| p.fait_le))
        .bind(piece.is_some())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_dsn_declaration (id, etablissement_id, annee, mois, nature, type_declaration, norme, rang, annule_remplace_id, \
             objet_id, empreinte, controle_bloquants, controle_non_bloquants, etat, environnement, generee_par_user_id, generee_le, \
             employeur_id, salarie_id, fait_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.annee)
        .bind(s.mois)
        .bind(&s.nature)
        .bind(&s.type_declaration)
        .bind(&s.norme)
        .bind(s.rang)
        .bind(s.annule_remplace_id)
        .bind(s.objet_id)
        .bind(&s.empreinte)
        .bind(bloquants)
        .bind(non_bloquants)
        .bind(etat)
        .bind(&s.environnement)
        .bind(actor)
        .bind(maintenant)
        .bind(employeur_id)
        .bind(s.salarie_id)
        .bind(piece.as_ref().and_then(|p| p.fait_le))
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("une DSN de ce mois, de cette nature et de ce rang existe déjà")
            }
            e => db(e),
        })?;
        for (rang, a) in s.anomalies.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_dsn_anomalie (id, etablissement_id, declaration_id, code, gravite, rubrique, message) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(&a.code)
            .bind(&a.gravite)
            .bind(&a.rubrique)
            .bind(piece.as_ref().and_then(|p| p.messages.get(rang)))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if let Some(p) = &piece {
            let scelle = crate::champs_chiffres::ChampsSensibles::depuis_env()
                .sceller("ent_dsn_fichier", "contenu_chiffre", id, p.texte)
                .map_err(EntDbError::Domain)?;
            sqlx::query(
                "INSERT INTO ent_dsn_fichier (etablissement_id, declaration_id, contenu_chiffre) VALUES ($1,$2,$3)",
            )
            .bind(etab)
            .bind(id)
            .bind(scelle)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(DsnDto {
            id,
            annee: s.annee,
            mois: s.mois,
            nature: s.nature.clone(),
            type_declaration: s.type_declaration.clone(),
            norme: s.norme.clone(),
            rang: s.rang,
            etat: etat.into(),
            environnement: s.environnement.clone(),
            controle_bloquants: bloquants,
            controle_non_bloquants: non_bloquants,
            deposee_le: None,
        })
    }

    /// Déclarations de l'établissement, les plus récentes d'abord (`paie.dsn.generer` ou `paie.dsn.deposer`).
    pub async fn dsn_lister_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DsnDto>, EntDbError> {
        self.dsn_lire_ou_deposer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let l: Vec<(Uuid, i32, i32, String, String, String, i32, String, String, i32, i32, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, annee, mois, nature, type_declaration, norme, rang, etat, environnement, controle_bloquants, \
             controle_non_bloquants, deposee_le FROM ent_dsn_declaration WHERE etablissement_id = $1 \
             ORDER BY annee DESC, mois DESC, nature, rang DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    annee,
                    mois,
                    nature,
                    type_declaration,
                    norme,
                    rang,
                    etat,
                    environnement,
                    b,
                    nb,
                    deposee_le,
                )| DsnDto {
                    id,
                    annee,
                    mois,
                    nature,
                    type_declaration,
                    norme,
                    rang,
                    etat,
                    environnement,
                    controle_bloquants: b,
                    controle_non_bloquants: nb,
                    deposee_le,
                },
            )
            .collect())
    }

    /// Marque une DSN déposée (`paie.dsn.deposer`) : état `controlee`, aucune anomalie bloquante, chaque non bloquante motivée.
    pub async fn dsn_deposer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &DeposerDsnBody,
    ) -> Result<DsnDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnDeposer)
            .await?;
        for m in &s.motivations {
            if !code_anomalie_ok(&m.code) || !texte_ok(&m.motif, 3, 300) {
                return Err(refus(
                    "motivation : code d'anomalie et motif de 3 à 300 caractères",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let d: Option<(i32, i32, String, String, String, String, i32, String, String, i32, i32)> = sqlx::query_as(
            "SELECT annee, mois, nature, type_declaration, norme, etat, rang, environnement, empreinte, controle_bloquants, \
             controle_non_bloquants FROM ent_dsn_declaration WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((
            annee,
            mois,
            nature,
            type_declaration,
            norme,
            etat,
            rang,
            environnement,
            _emp,
            bloquants,
            non_bloquants,
        )) = d
        else {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        if etat != "controlee" || bloquants != 0 {
            return Err(conflit(
                "seule une DSN contrôlée, sans anomalie bloquante, se dépose",
            ));
        }
        // La date de dépôt est une pièce probante : jamais avant le début du mois déclaré, jamais dans le futur (un jour de tolérance).
        let debut = chrono::NaiveDate::from_ymd_opt(annee, u32::try_from(mois).unwrap_or(0), 1);
        let limite = domain_eleve::horloge::jour_paris() + chrono::Duration::days(1);
        if debut.is_none_or(|d| s.deposee_le < d) || s.deposee_le > limite {
            return Err(refus(
                "date de dépôt : après le début du mois déclaré et au plus tard demain",
            ));
        }
        let non: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, code FROM ent_dsn_anomalie WHERE etablissement_id = $1 AND declaration_id = $2 AND gravite = 'non_bloquante'",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (aid, code) in &non {
            let Some(m) = s.motivations.iter().find(|m| &m.code == code) else {
                return Err(refus(
                    "chaque anomalie non bloquante doit être motivée avant le dépôt",
                ));
            };
            sqlx::query("UPDATE ent_dsn_anomalie SET motif = $3, motive_par_user_id = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(aid)
                .bind(m.motif.trim())
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_dsn_declaration SET etat = 'deposee', deposee_le = $3, deposee_par_user_id = $4 \
             WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(s.deposee_le)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(DsnDto {
            id,
            annee,
            mois,
            nature,
            type_declaration,
            norme,
            rang,
            etat: "deposee".into(),
            environnement,
            controle_bloquants: bloquants,
            controle_non_bloquants: non_bloquants,
            deposee_le: Some(s.deposee_le),
        })
    }

    /// Importe un retour (`paie.dsn.deposer`) : rattachement par empreinte, nouvel état, taux de prélèvement reçus, tâches à créer.
    pub async fn dsn_retour_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        s: &RetourDsnBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RetourDsnDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieDsnDeposer)
            .await?;
        let recu = date_dsn(s.recu_le)?;
        let contenu = match s.nature.as_str() {
            "accuse" => ContenuRetour::Accuse {
                recu_le: recu,
                identifiant_depot: String::new(),
            },
            "bilan" => {
                let mut v = Vec::new();
                for a in &s.anomalies {
                    let gravite = match a.gravite.as_str() {
                        "bloquante" => GraviteRetour::Bloquante,
                        "non_bloquante" => GraviteRetour::NonBloquante,
                        "information" => GraviteRetour::Information,
                        _ => return Err(refus("gravité d'anomalie inconnue")),
                    };
                    if !code_anomalie_ok(&a.code) || !texte_ok(&a.rubrique, 1, 20) {
                        return Err(refus("anomalie mal formée"));
                    }
                    v.push(AnomalieRetour {
                        code: a.code.clone(),
                        gravite,
                        rubrique: a.rubrique.clone(),
                        salarie: a.salarie_id.map(|u| u.to_string()),
                    });
                }
                ContenuRetour::Bilan { anomalies: v }
            }
            "crm_nominatif" => {
                let mut v = Vec::new();
                for t in &s.taux {
                    v.push(TauxPas {
                        salarie: t.salarie_id.to_string(),
                        taux_centiemes: t.taux_centiemes,
                        date_effet: date_dsn(t.date_effet)?,
                    });
                }
                ContenuRetour::CrmNominatif { taux: v }
            }
            "crm_cotisations" => ContenuRetour::CrmCotisations {
                cotisations: Vec::new(),
            },
            _ => return Err(refus("nature de retour inconnue")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Option<(String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT etat, empreinte, deposee_le FROM ent_dsn_declaration WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((etat, empreinte, deposee_le)) = d else {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        let (Some(etat_av), Some(deposee_le)) = (etat_de(&etat), deposee_le) else {
            return Err(conflit("cette DSN n'a pas été déposée"));
        };
        let retour = Retour {
            empreinte_declaration: s.empreinte_declaration.clone(),
            recu_le: recu,
            contenu,
        };
        let app =
            appliquer(etat_av, &empreinte, date_dsn(deposee_le)?, &retour).map_err(
                |e| match e {
                    ErreurRetour::AutreDeclaration => {
                        refus("ce retour ne répond pas à cette déclaration")
                    }
                    ErreurRetour::EtatIncompatible { .. } => {
                        conflit("ce retour n'est pas attendu dans l'état actuel de la DSN")
                    }
                    ErreurRetour::TauxHorsBornes => refus("taux de prélèvement hors de 0 à 100 %"),
                    ErreurRetour::DateAvantDepot => refus("retour daté avant le dépôt"),
                },
            )?;
        let retour_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_dsn_retour (id, etablissement_id, declaration_id, nature, recu_le, nb_anomalies, objet_id, \
             importe_par_user_id, importe_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(retour_id)
        .bind(etab)
        .bind(id)
        .bind(&s.nature)
        .bind(s.recu_le)
        .bind(s.anomalies.len() as i32)
        .bind(s.objet_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if app.etat != etat_av {
            sqlx::query(
                "UPDATE ent_dsn_declaration SET etat = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(etat_code(app.etat))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for t in &app.taux_a_enregistrer {
            let salarie: Uuid = t
                .salarie
                .parse()
                .map_err(|_| refus("identifiant de salarié invalide"))?;
            // Personne n'enregistre son propre taux, même depuis un second compte.
            if crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await? {
                return Err(conflit(
                    "ce retour contient votre propre taux d'imposition : une autre personne habilitée doit l'enregistrer",
                ));
            }
            sqlx::query(
                "INSERT INTO ent_paie_taux_pas (id, etablissement_id, salarie_id, taux_centiemes, date_effet, retour_id) \
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(salarie)
            .bind(t.taux_centiemes as i32)
            .bind(date_chrono(t.date_effet))
            .bind(retour_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| match e {
                sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => refus("salarié inconnu dans le retour"),
                sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                    conflit("un taux existe déjà pour ce salarié à cette date d'effet")
                }
                e => db(e),
            })?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RetourDsnDto {
            etat: etat_code(app.etat).into(),
            taches: app
                .taches
                .into_iter()
                .map(|t| TacheDsnDto {
                    libelle: t.libelle,
                    echeance: date_chrono(t.echeance),
                    salarie_id: t.salarie.and_then(|s| s.parse().ok()),
                })
                .collect(),
            taux_enregistres: app.taux_a_enregistrer.len() as i32,
        })
    }
}
