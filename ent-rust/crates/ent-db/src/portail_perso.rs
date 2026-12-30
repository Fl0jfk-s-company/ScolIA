//! Socle 29, lots P9 à P13 (POR-174, POR-180 à POR-186, POR-216 à POR-225, POR-241, POR-242) : composition de l'accueil,
//! liens, postes partagés, rappels personnels, signalements et mesure d'audience.
//!
//! * **Aucun droit nouveau sur une donnée** : la composition range ce que le serveur a déjà accordé.
//! * **Rappels** : lus et écrits par leur seul auteur, direction comprise. Chaque requête filtre l'auteur, et la base
//!   le refait par une règle restrictive (`ent.acteur_id`, migration 7261).
//! * **Réglages de l'établissement** : droits `portail.modeles.gerer` et `portail.liens.gerer`, journal en clair.
//! * **Mesure** : des nombres par jour et par écran ; ni compte, ni appareil, ni adresse.

use crate::internat_nuit::{conflit, db, refus};
use crate::portail::profil_du_role;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::{Action, Role};
use ent_types::portail::{ActionPortail, ProfilPortail};
use ent_types::portail_langue::{langue_connue, langues};
use ent_types::portail_perso::*;
use sqlx::PgConnection;
use std::collections::HashSet;
use uuid::Uuid;

/// Durée de garde des nombres d'audience (recommandation de la CNIL : 25 mois au plus).
pub const AUDIENCE_MOIS: i32 = 25;

/// Réglages de composition d'une personne, lus en une fois à l'ouverture de l'accueil.
#[derive(Debug, Clone)]
pub(crate) struct Composition {
    pub modele: Vec<String>,
    pub choix: Vec<TuilePreference>,
    pub raccourcis: Vec<ActionPortail>,
    pub liens: Vec<ActionPortail>,
    pub mode_discret: bool,
    pub langue: String,
}

fn base_de(role: &str) -> Result<Role, EntDbError> {
    Role::parse(role).ok_or(EntDbError::Forbidden)
}

fn texte_net(s: &str, max: usize, trop: &'static str) -> Result<String, EntDbError> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() || t.chars().count() > max || t.contains('\0') {
        return Err(refus(trop));
    }
    Ok(t)
}

/// Pose l'auteur sur la connexion : la règle restrictive des rappels s'applique alors à toute la transaction.
async fn poser_auteur(conn: &mut PgConnection, compte: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT set_config('ent.acteur_id', $1, true)")
        .bind(compte.to_string())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn modele_de(
    conn: &mut PgConnection,
    etab: Uuid,
    profil: ProfilPortail,
) -> Result<Vec<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT tuile_code FROM ent_portail_modele
          WHERE etablissement_id = $1 AND profil_code = $2 ORDER BY rang, tuile_code",
    )
    .bind(etab)
    .bind(code_profil(profil))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

async fn choix_de(
    conn: &mut PgConnection,
    etab: Uuid,
    compte: Uuid,
    profil: ProfilPortail,
) -> Result<Vec<TuilePreference>, EntDbError> {
    let l: Vec<(String, bool, bool)> = sqlx::query_as(
        "SELECT tuile_code, epinglee, masquee FROM ent_portail_disposition
          WHERE etablissement_id = $1 AND compte_id = $2 AND profil_code = $3 ORDER BY rang, tuile_code",
    )
    .bind(etab)
    .bind(compte)
    .bind(code_profil(profil))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(code, epinglee, masquee)| TuilePreference {
            titre: String::new(),
            masquable: masquable(&code),
            code,
            epinglee,
            masquee,
        })
        .collect())
}

async fn raccourcis_de(
    conn: &mut PgConnection,
    etab: Uuid,
    profil: ProfilPortail,
) -> Result<Vec<RaccourciPortail>, EntDbError> {
    let l: Vec<(String, String)> = sqlx::query_as(
        "SELECT libelle, chemin FROM ent_portail_raccourci
          WHERE etablissement_id = $1 AND profil_code = $2 ORDER BY rang, libelle",
    )
    .bind(etab)
    .bind(code_profil(profil))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(libelle, chemin)| RaccourciPortail { libelle, chemin })
        .collect())
}

async fn liens_de(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<LienEtablissement>, EntDbError> {
    let l: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, libelle, url FROM ent_portail_lien WHERE etablissement_id = $1 ORDER BY rang, libelle",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let p: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT lien_id, profil_code FROM ent_portail_lien_public WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, libelle, url)| LienEtablissement {
            libelle,
            url,
            profils: PROFILS
                .iter()
                .filter(|(_, c, _)| p.iter().any(|(i, x)| *i == id && x == c))
                .map(|(x, _, _)| *x)
                .collect(),
        })
        .collect())
}

/// Liens montrés à un profil.
fn liens_visibles(liens: Vec<LienEtablissement>, profil: ProfilPortail) -> Vec<ActionPortail> {
    liens
        .into_iter()
        .filter(|l| l.profils.is_empty() || l.profils.contains(&profil))
        .map(|l| ActionPortail {
            libelle: l.libelle,
            lien: l.url,
        })
        .collect()
}

async fn journal(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    objet: &str,
    resume: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_portail_journal (id, etablissement_id, objet, resume, par) VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(objet)
    .bind(resume.chars().take(300).collect::<String>())
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Adresse d'un lien de l'établissement : https, un hôte, ni identifiants ni espaces.
pub fn url_acceptee(u: &str) -> bool {
    let Some(reste) = u.strip_prefix("https://") else {
        return false;
    };
    let hote = reste.split(['/', '?', '#']).next().unwrap_or_default();
    u.len() <= 500
        && hote.contains('.')
        && !hote.starts_with('.')
        && !u.contains('@')
        && !u.chars().any(|c| c.is_whitespace() || c.is_control())
}

pub fn chemin_accepte(c: &str) -> bool {
    c.len() <= 120
        && c.strip_prefix("/web/").is_some_and(|r| {
            r.split('/').all(|s| {
                !s.is_empty()
                    && s.chars()
                        .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '-')
            })
        })
}

impl PgEnt {
    // ── Lecture à l'ouverture de l'accueil ──────────────────────────────────────────────────────────────────────────

    pub(crate) async fn portail_composition(
        &self,
        etab: Uuid,
        compte: Uuid,
        profil: ProfilPortail,
    ) -> Result<Composition, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Option<bool>, String)> = sqlx::query_as(
            "SELECT mode_discret, langue FROM ent_portail_reglage WHERE etablissement_id = $1 AND compte_id = $2",
        )
        .bind(etab)
        .bind(compte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (discret, langue) = r.unwrap_or((None, "fr".into()));
        Ok(Composition {
            modele: modele_de(&mut tx, etab, profil).await?,
            choix: choix_de(&mut tx, etab, compte, profil).await?,
            raccourcis: raccourcis_de(&mut tx, etab, profil)
                .await?
                .into_iter()
                .map(|r| ActionPortail {
                    libelle: r.libelle,
                    lien: r.chemin,
                })
                .collect(),
            liens: liens_visibles(liens_de(&mut tx, etab).await?, profil),
            // S-2908 : les visiteurs voient l'écran de l'accueil.
            mode_discret: discret.unwrap_or(profil == ProfilPortail::Accueil),
            langue: langue_du_profil(profil, &langue),
        })
    }

    /// Langue de l'interface d'une personne (`fr` pour les personnels).
    pub async fn portail_langue(
        &self,
        etab: Uuid,
        compte: Uuid,
        role: &str,
    ) -> Result<String, EntDbError> {
        let profil = profil_du_role(base_de(role)?);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<String> = sqlx::query_scalar(
            "SELECT langue FROM ent_portail_reglage WHERE etablissement_id = $1 AND compte_id = $2",
        )
        .bind(etab)
        .bind(compte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(langue_du_profil(profil, l.as_deref().unwrap_or("fr")))
    }

    // ── Préférences de la personne ──────────────────────────────────────────────────────────────────────────────────

    pub async fn portail_preferences(
        &self,
        etab: Uuid,
        compte: Uuid,
        role: &str,
    ) -> Result<PreferencesPortail, EntDbError> {
        let profil = profil_du_role(base_de(role)?);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Option<bool>, String, bool, bool)> = sqlx::query_as(
            "SELECT mode_discret, langue, ia_exclue, mesure_refusee FROM ent_portail_reglage
              WHERE etablissement_id = $1 AND compte_id = $2",
        )
        .bind(etab)
        .bind(compte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (discret, langue, ia_exclue, mesure_refusee) =
            r.unwrap_or((None, "fr".into(), false, false));
        let modele = modele_de(&mut tx, etab, profil).await?;
        let choix = choix_de(&mut tx, etab, compte, profil).await?;
        Ok(PreferencesPortail {
            profil,
            personnalise: !choix.is_empty(),
            tuiles: liste_reglable(profil, &modele, &choix),
            mode_discret: discret.unwrap_or(profil == ProfilPortail::Accueil),
            langue: langue_du_profil(profil, &langue),
            langues: if traduisible(profil) {
                langues()
            } else {
                vec![]
            },
            ia_exclue,
            mesure_refusee,
        })
    }

    pub async fn portail_preferences_enregistrer(
        &self,
        etab: Uuid,
        compte: Uuid,
        role: &str,
        b: &EnregistrerPreferences,
    ) -> Result<PreferencesPortail, EntDbError> {
        let profil = profil_du_role(base_de(role)?);
        if let Some(l) = &b.langue {
            if !langue_connue(l) || (l != "fr" && !traduisible(profil)) {
                return Err(refus("langue inconnue"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(tuiles) = &b.tuiles {
            let mut vues = HashSet::new();
            for t in tuiles {
                if !tuiles_du_profil(profil).any(|c| c.code == t.code)
                    || !vues.insert(t.code.as_str())
                {
                    return Err(refus("tuile inconnue pour votre profil"));
                }
                if t.masquee && (!masquable(&t.code) || t.epinglee) {
                    return Err(refus("cette tuile reste toujours visible"));
                }
            }
            sqlx::query(
                "DELETE FROM ent_portail_disposition
                  WHERE etablissement_id = $1 AND compte_id = $2 AND profil_code = $3",
            )
            .bind(etab)
            .bind(compte)
            .bind(code_profil(profil))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for (i, t) in tuiles.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO ent_portail_disposition
                         (etablissement_id, compte_id, profil_code, tuile_code, rang, epinglee, masquee)
                     VALUES ($1,$2,$3,$4,$5,$6,$7)",
                )
                .bind(etab)
                .bind(compte)
                .bind(code_profil(profil))
                .bind(&t.code)
                .bind(i as i16)
                .bind(t.epinglee)
                .bind(t.masquee)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        sqlx::query(
            "INSERT INTO ent_portail_reglage
                 (etablissement_id, compte_id, mode_discret, langue, ia_exclue, mesure_refusee)
             VALUES ($1, $2, $3, coalesce($4, 'fr'), coalesce($5, false), coalesce($6, false))
             ON CONFLICT (etablissement_id, compte_id) DO UPDATE
                SET mode_discret = coalesce($3, ent_portail_reglage.mode_discret),
                    langue = coalesce($4, ent_portail_reglage.langue),
                    ia_exclue = coalesce($5, ent_portail_reglage.ia_exclue),
                    mesure_refusee = coalesce($6, ent_portail_reglage.mesure_refusee),
                    modifie_le = now()",
        )
        .bind(etab)
        .bind(compte)
        .bind(b.mode_discret)
        .bind(&b.langue)
        .bind(b.ia_exclue)
        .bind(b.mesure_refusee)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.portail_preferences(etab, compte, role).await
    }

    /// La personne a-t-elle demandé que l'assistant ne lise pas son accueil ?
    pub(crate) async fn portail_ia_exclue(
        &self,
        etab: Uuid,
        compte: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let x: Option<bool> = sqlx::query_scalar(
            "SELECT ia_exclue FROM ent_portail_reglage WHERE etablissement_id = $1 AND compte_id = $2",
        )
        .bind(etab)
        .bind(compte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(x.unwrap_or(false))
    }

    // ── Réglages de l'établissement ─────────────────────────────────────────────────────────────────────────────────

    pub async fn portail_modele(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: ProfilPortail,
    ) -> Result<ModelePortail, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let modele = modele_de(&mut tx, etab, profil).await?;
        Ok(ModelePortail {
            profil,
            personnalise: !modele.is_empty(),
            tuiles: liste_reglable(profil, &modele, &[]),
            raccourcis: raccourcis_de(&mut tx, etab, profil).await?,
        })
    }

    pub async fn portail_modele_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: ProfilPortail,
        b: &EnregistrerModele,
    ) -> Result<ModelePortail, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        let mut vues = HashSet::new();
        if b.ordre
            .iter()
            .any(|c| !tuiles_du_profil(profil).any(|t| t.code == c) || !vues.insert(c.as_str()))
        {
            return Err(refus("tuile inconnue pour ce profil"));
        }
        if b.raccourcis.len() > MAX_RACCOURCIS {
            return Err(refus("six raccourcis au plus"));
        }
        let mut chemins = HashSet::new();
        for r in &b.raccourcis {
            if !chemin_accepte(&r.chemin) || !chemins.insert(r.chemin.as_str()) {
                return Err(refus(
                    "un raccourci mène à un écran de l'application, une seule fois",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Deux requêtes en toutes lettres : la garde des écritures financières refuse une table composée.
        for sql in [
            "DELETE FROM ent_portail_modele WHERE etablissement_id = $1 AND profil_code = $2",
            "DELETE FROM ent_portail_raccourci WHERE etablissement_id = $1 AND profil_code = $2",
        ] {
            sqlx::query(sql)
                .bind(etab)
                .bind(code_profil(profil))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        for (i, c) in b.ordre.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_portail_modele (etablissement_id, profil_code, tuile_code, rang, modifie_par)
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(etab)
            .bind(code_profil(profil))
            .bind(c)
            .bind(i as i16)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for (i, r) in b.raccourcis.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_portail_raccourci
                     (id, etablissement_id, profil_code, libelle, chemin, rang, modifie_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(code_profil(profil))
            .bind(texte_net(
                &r.libelle,
                60,
                "le nom d'un raccourci tient en 60 caractères",
            )?)
            .bind(&r.chemin)
            .bind(i as i16)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journal(
            &mut tx,
            etab,
            acteur,
            "modele",
            &format!(
                "Accueil « {} » : {}, {} raccourci(s)",
                libelle_profil(profil),
                if b.ordre.is_empty() {
                    "ordre d'origine"
                } else {
                    "ordre choisi"
                },
                b.raccourcis.len()
            ),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.portail_modele(etab, acteur, role, profil).await
    }

    pub async fn portail_liens(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<LiensEtablissement, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailLiensGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(LiensEtablissement {
            liens: liens_de(&mut tx, etab).await?,
        })
    }

    pub async fn portail_liens_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &LiensEtablissement,
    ) -> Result<LiensEtablissement, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailLiensGerer)
            .await?;
        if b.liens.len() > MAX_LIENS {
            return Err(refus("douze liens au plus"));
        }
        if b.liens.iter().any(|l| !url_acceptee(&l.url)) {
            return Err(refus(
                "une adresse doit commencer par https:// et ne contenir ni espace ni identifiant",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("DELETE FROM ent_portail_lien WHERE etablissement_id = $1")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (i, l) in b.liens.iter().enumerate() {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_portail_lien (id, etablissement_id, libelle, url, rang, modifie_par)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(id)
            .bind(etab)
            .bind(texte_net(&l.libelle, 60, "le nom d'un lien tient en 60 caractères")?)
            .bind(&l.url)
            .bind(i as i16)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for p in l
                .profils
                .iter()
                .map(|p| code_profil(*p))
                .collect::<HashSet<_>>()
            {
                sqlx::query(
                    "INSERT INTO ent_portail_lien_public (etablissement_id, lien_id, profil_code) VALUES ($1,$2,$3)",
                )
                .bind(etab)
                .bind(id)
                .bind(p)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        let noms: Vec<&str> = b.liens.iter().map(|l| l.libelle.trim()).collect();
        journal(
            &mut tx,
            etab,
            acteur,
            "liens",
            &if noms.is_empty() {
                "Liens utiles : aucun".to_string()
            } else {
                format!("Liens utiles : {}", noms.join(", "))
            },
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.portail_liens(etab, acteur, role).await
    }

    pub async fn portail_reglage_etab(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglagePortailEtab, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        reglage_etab(&mut tx, etab).await
    }

    pub async fn portail_reglage_etab_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: ReglagePortailEtab,
    ) -> Result<ReglagePortailEtab, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_portail_reglage_etab (etablissement_id, mesure_active, alerte_familles, modifie_par)
             VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id) DO UPDATE
                SET mesure_active = $2, alerte_familles = $3, modifie_par = $4, modifie_le = now()",
        )
        .bind(etab)
        .bind(b.mesure_active)
        .bind(b.alerte_familles)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let oui = |x: bool| if x { "oui" } else { "non" };
        journal(
            &mut tx,
            etab,
            acteur,
            "mesure",
            &format!(
                "Compter les ouvertures d'écran : {} ; consigne d'alerte montrée aux familles : {}",
                oui(b.mesure_active),
                oui(b.alerte_familles)
            ),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(b)
    }

    pub async fn portail_journal(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<JournalPortail>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(DateTime<Utc>, String, String)> = sqlx::query_as(
            "SELECT j.le, coalesce(nullif(btrim(u.display_name), ''), u.email), j.resume
               FROM ent_portail_journal j JOIN ent_user u ON u.id = j.par
              WHERE j.etablissement_id = $1 ORDER BY j.le DESC LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(le, par, resume)| JournalPortail { le, par, resume })
            .collect())
    }

    // ── Postes partagés ─────────────────────────────────────────────────────────────────────────────────────────────

    pub async fn portail_postes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<PostePartage>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, i16, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, libelle, inactivite_minutes, cree_le FROM ent_portail_poste_partage
              WHERE etablissement_id = $1 AND retire_le IS NULL ORDER BY libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, libelle, inactivite_minutes, cree_le)| PostePartage {
                id,
                libelle,
                inactivite_minutes,
                cree_le,
            })
            .collect())
    }

    /// Déclare le navigateur en cours comme poste partagé. Rend aussi le jeton à déposer sur ce poste (cookie) : il
    /// n'ouvre aucune session, il dit seulement « ici, l'écran est discret et la session se ferme vite ».
    pub async fn portail_poste_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &CreerPostePartage,
    ) -> Result<(PostePartage, String), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        if !(2..=60).contains(&b.inactivite_minutes) {
            return Err(refus("la fermeture se règle entre 2 et 60 minutes"));
        }
        let libelle = texte_net(&b.libelle, 60, "donnez un nom court au poste")?;
        let (jeton, empreinte) = ent_auth::generate_session_token();
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cree_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO ent_portail_poste_partage
                 (id, etablissement_id, libelle, jeton_empreinte, inactivite_minutes, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6) RETURNING cree_le",
        )
        .bind(id)
        .bind(etab)
        .bind(&libelle)
        .bind(&empreinte)
        .bind(b.inactivite_minutes)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journal(
            &mut tx,
            etab,
            acteur,
            "poste",
            &format!("Poste partagé déclaré : {libelle}"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok((
            PostePartage {
                id,
                libelle,
                inactivite_minutes: b.inactivite_minutes,
                cree_le,
            },
            jeton,
        ))
    }

    pub async fn portail_poste_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<String> = sqlx::query_scalar(
            "UPDATE ent_portail_poste_partage SET retire_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL RETURNING libelle",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(l) = l else {
            return Err(DomainError::NotFound.into());
        };
        journal(
            &mut tx,
            etab,
            acteur,
            "poste",
            &format!("Poste partagé retiré : {l}"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Poste reconnu à son jeton, dans cet établissement seulement.
    pub async fn portail_poste_reconnu(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<Option<PosteReconnu>, EntDbError> {
        if jeton.len() != 64 {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, i16)> = sqlx::query_as(
            "SELECT libelle, inactivite_minutes FROM ent_portail_poste_partage
              WHERE etablissement_id = $1 AND jeton_empreinte = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(ent_auth::hash_token(jeton))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.map(|(libelle, inactivite_minutes)| PosteReconnu {
            libelle,
            inactivite_minutes,
        }))
    }

    /// Sur un poste partagé, la session s'éteint côté serveur après le délai de l'établissement : fermer l'onglet ne la garde pas.
    pub async fn portail_poste_borner(
        &self,
        session: Uuid,
        minutes: i16,
    ) -> Result<(), EntDbError> {
        self.auth
            .borner_inactivite(session, i32::from(minutes.max(1)) * 60)
            .await?;
        Ok(())
    }

    // ── Plusieurs établissements (P9) ───────────────────────────────────────────────────────────────────────────────

    /// Établissements où la personne a un accès ouvert : le nom et l'adresse de connexion, rien d'autre (R-PO34).
    /// Seule la personne connectée lit sa liste ; aucun établissement n'apprend l'existence des autres.
    pub async fn portail_mes_etablissements(
        &self,
        etab: Uuid,
        compte: Uuid,
    ) -> Result<Vec<EtablissementDeLaPersonne>, EntDbError> {
        let adhesions = self
            .auth
            .list_memberships_for_user(compte)
            .await
            .map_err(|_| EntDbError::Forbidden)?;
        let mut v = Vec::new();
        for (id, _) in adhesions {
            if id != etab
                && !self
                    .auth
                    .acces_ouvert(id, compte)
                    .await
                    .map_err(|_| EntDbError::Forbidden)?
            {
                continue;
            }
            // Référentiel des établissements : le nom et le premier domaine, aucune donnée métier.
            let l: Option<(String, Option<String>)> = sqlx::query_as(
                "SELECT e.nom,
                        (SELECT d.domaine FROM ent_etablissement_domaine d
                          WHERE d.etablissement_id = e.id ORDER BY d.created_at, d.domaine LIMIT 1)
                   FROM ent_etablissement e WHERE e.id = $1 AND e.actif",
            )
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db)?;
            if let Some((nom, domaine)) = l {
                v.push(EtablissementDeLaPersonne {
                    nom,
                    actuel: id == etab,
                    adresse: domaine.map(|d| format!("https://{d}/web")),
                });
            }
        }
        v.sort_by(|a, b| (!a.actuel, &a.nom).cmp(&(!b.actuel, &b.nom)));
        Ok(v)
    }

    // ── Rappels personnels (P11) ────────────────────────────────────────────────────────────────────────────────────

    pub async fn rappels_miens(
        &self,
        etab: Uuid,
        compte: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<RappelPersonnel>, EntDbError> {
        base_de(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        poser_auteur(&mut tx, compte).await?;
        let l: Vec<(Uuid, String, Option<NaiveDate>, Option<Uuid>, bool, Option<String>)> =
            sqlx::query_as(
                "SELECT r.id, r.texte, r.echeance_le, r.eleve_id, r.fait_le IS NOT NULL,
                        e.prenom || ' ' || e.nom
                   FROM ent_rappel_personnel r
                   LEFT JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
                  WHERE r.etablissement_id = $1 AND r.compte_id = $2 AND r.expire_le >= $3
                  ORDER BY r.fait_le IS NOT NULL, r.echeance_le NULLS LAST, r.cree_le, r.id",
            )
            .bind(etab)
            .bind(compte)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        drop(tx);
        let mut v = Vec::with_capacity(l.len());
        for (id, texte, echeance_le, eleve_id, fait, nom) in l {
            // L'élève a pu quitter la portée de l'auteur : le rappel reste, le nom disparaît.
            let visible = match eleve_id {
                Some(e) => self
                    .rappel_eleve_permis(etab, compte, role, e)
                    .await
                    .is_ok(),
                None => false,
            };
            v.push(RappelPersonnel {
                id,
                texte,
                echeance_le,
                eleve_id: eleve_id.filter(|_| visible),
                eleve: nom.filter(|_| visible),
                fait,
                en_retard: !fait && echeance_le.is_some_and(|d| d < jour),
            });
        }
        Ok(v)
    }

    /// Un personnel ne lie qu'un élève de sa portée ; une famille, son enfant ; un élève, lui-même.
    async fn rappel_eleve_permis(
        &self,
        etab: Uuid,
        compte: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let ok = match base_de(role)? {
            Role::Parent => self
                .mes_enfants_for_parent(etab, compte, role)
                .await?
                .iter()
                .any(|e| e.eleve.id == eleve),
            Role::Eleve => self.eleve_id_for_compte(etab, compte).await? == Some(eleve),
            _ => {
                self.exiger_action_eleve(etab, compte, role, Action::ElevesAnnuaire, eleve)
                    .await?;
                self.exiger_eleve_visible(etab, compte, role, eleve).await?;
                true
            }
        };
        if ok {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn rappel_creer(
        &self,
        etab: Uuid,
        compte: Uuid,
        role: &str,
        b: &EcrireRappel,
        jour: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        let texte = texte_net(&b.texte, RAPPEL_MAX, "un rappel tient en 140 caractères")?;
        if let Some(e) = b.eleve_id {
            self.rappel_eleve_permis(etab, compte, role, e).await?;
        } else {
            base_de(role)?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        poser_auteur(&mut tx, compte).await?;
        // Les rappels échus de la personne partent ici ; un passage quotidien efface les autres.
        sqlx::query(
            "DELETE FROM ent_rappel_personnel WHERE etablissement_id = $1 AND compte_id = $2 AND expire_le < $3",
        )
        .bind(etab)
        .bind(compte)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_rappel_personnel WHERE etablissement_id = $1 AND compte_id = $2",
        )
        .bind(etab)
        .bind(compte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= RAPPELS_MAX {
            return Err(conflit(
                "vous avez déjà 200 rappels : supprimez ceux qui sont faits",
            ));
        }
        let expire = fin_annee(&mut tx, etab, jour).await?;
        if b.echeance_le.is_some_and(|d| d > expire) {
            return Err(refus(
                "les rappels s'effacent à la fin de l'année scolaire : choisissez une date avant",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rappel_personnel
                 (id, etablissement_id, compte_id, texte, echeance_le, eleve_id, fait_le, expire_le)
             VALUES ($1,$2,$3,$4,$5,$6, CASE WHEN $7 THEN now() END, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(compte)
        .bind(&texte)
        .bind(b.echeance_le)
        .bind(b.eleve_id)
        .bind(b.fait)
        .bind(expire)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Corrige ou coche un rappel. L'élève lié ne change pas.
    pub async fn rappel_modifier(
        &self,
        etab: Uuid,
        compte: Uuid,
        id: Uuid,
        b: &EcrireRappel,
    ) -> Result<(), EntDbError> {
        let texte = texte_net(&b.texte, RAPPEL_MAX, "un rappel tient en 140 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        poser_auteur(&mut tx, compte).await?;
        let n = sqlx::query(
            "UPDATE ent_rappel_personnel
                SET texte = $4, echeance_le = least($5, expire_le),
                    fait_le = CASE WHEN $6 THEN coalesce(fait_le, now()) END, modifie_le = now()
              WHERE etablissement_id = $1 AND compte_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(compte)
        .bind(id)
        .bind(&texte)
        .bind(b.echeance_le)
        .bind(b.fait)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(DomainError::NotFound.into());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn rappel_supprimer(
        &self,
        etab: Uuid,
        compte: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        poser_auteur(&mut tx, compte).await?;
        let n = sqlx::query(
            "DELETE FROM ent_rappel_personnel WHERE etablissement_id = $1 AND compte_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(compte)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(DomainError::NotFound.into());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Passage quotidien d'un établissement (S-2904, CNIL) : rappels de l'année passée et nombres trop anciens.
    pub async fn portail_nettoyer(&self, etab: Uuid, jour: NaiveDate) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = sqlx::query(
            "DELETE FROM ent_rappel_personnel WHERE etablissement_id = $1 AND expire_le < $2",
        )
        .bind(etab)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let b = sqlx::query(
            "DELETE FROM ent_portail_audience
              WHERE etablissement_id = $1 AND jour < ($2 - make_interval(months => $3))::date",
        )
        .bind(etab)
        .bind(jour)
        .bind(AUDIENCE_MOIS)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(a + b)
    }

    /// Le même passage, pour tous les établissements.
    pub async fn portail_nettoyer_partout(&self) -> Result<i64, EntDbError> {
        let etabs = etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("portail_nettoyage"),
        )
        .await?;
        let jour = Self::maintenant_local().date();
        let mut n = 0;
        for etab in etabs {
            match self.portail_nettoyer(etab, jour).await {
                Ok(x) => n += x as i64,
                Err(e) => tracing::warn!(error = %e, "portail : nettoyage non fait"),
            }
        }
        Ok(n)
    }

    // ── Signalements (P12) ──────────────────────────────────────────────────────────────────────────────────────────

    pub async fn retour_envoyer(
        &self,
        etab: Uuid,
        compte: Uuid,
        b: &EnvoyerRetour,
    ) -> Result<Uuid, EntDbError> {
        if !NATURES_RETOUR.iter().any(|(c, _)| *c == b.nature) {
            return Err(refus(
                "choisissez un problème, une idée ou un défaut d'accessibilité",
            ));
        }
        let texte = b.texte.trim();
        if !(5..=2000).contains(&texte.chars().count()) || texte.contains('\0') {
            return Err(refus("décrivez en quelques mots, 2 000 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (recents,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM mes_retour
              WHERE etablissement_id = $1 AND auteur_user_id = $2 AND cree_le > now() - interval '1 day'",
        )
        .bind(etab)
        .bind(compte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if recents >= 20 {
            return Err(conflit("vous avez déjà envoyé 20 signalements aujourd'hui"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO mes_retour (id, etablissement_id, auteur_user_id, nature, ecran_code, version, texte)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(compte)
        .bind(&b.nature)
        .bind(ecran_sans_identifiant(&b.ecran))
        .bind(env!("CARGO_PKG_VERSION"))
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Mes signalements, avec la réponse.
    pub async fn retours_miens(
        &self,
        etab: Uuid,
        compte: Uuid,
    ) -> Result<Vec<RetourDto>, EntDbError> {
        self.retours(etab, Some(compte)).await
    }

    pub async fn retours_a_traiter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RetourDto>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::RetoursTraiter)
            .await?;
        self.retours(etab, None).await
    }

    async fn retours(
        &self,
        etab: Uuid,
        auteur: Option<Uuid>,
    ) -> Result<Vec<RetourDto>, EntDbError> {
        type L = (
            Uuid,
            String,
            String,
            String,
            String,
            Option<String>,
            DateTime<Utc>,
            String,
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<L> = sqlx::query_as(
            "SELECT r.id, r.nature, r.ecran_code, r.texte, r.etat, r.reponse, r.cree_le,
                    coalesce(nullif(btrim(u.display_name), ''), u.email)
               FROM mes_retour r JOIN ent_user u ON u.id = r.auteur_user_id
              WHERE r.etablissement_id = $1 AND ($2::uuid IS NULL OR r.auteur_user_id = $2)
              ORDER BY r.etat IN ('resolu', 'ecarte'), r.cree_le DESC, r.id LIMIT 200",
        )
        .bind(etab)
        .bind(auteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, nature, ecran, texte, etat, reponse, cree_le, nom)| RetourDto {
                    id,
                    nature,
                    ecran,
                    texte,
                    etat,
                    reponse,
                    cree_le,
                    auteur: auteur.is_none().then_some(nom),
                },
            )
            .collect())
    }

    pub async fn retour_traiter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: &TraiterRetour,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::RetoursTraiter)
            .await?;
        if b.etat == "recu" || !ETATS_RETOUR.iter().any(|(c, _)| *c == b.etat) {
            return Err(refus("état inconnu"));
        }
        let reponse = b
            .reponse
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());
        if reponse.is_some_and(|r| r.chars().count() > 1000) {
            return Err(refus("la réponse tient en 1 000 caractères"));
        }
        if b.etat == "ecarte" && reponse.is_none() {
            return Err(refus("dites en une phrase pourquoi rien n'est fait"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE mes_retour SET etat = $3, reponse = coalesce($4, reponse), traite_par = $5, traite_le = now(),
                    modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&b.etat)
        .bind(reponse)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(DomainError::NotFound.into());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Mesure d'audience (P13) ─────────────────────────────────────────────────────────────────────────────────────

    /// Ajoute une ouverture d'écran au nombre du jour. Silencieux si l'établissement ou la personne n'en veut pas.
    pub async fn portail_mesurer(
        &self,
        etab: Uuid,
        compte: Uuid,
        role: &str,
        b: &CompterEcran,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        if !matches!(b.support.as_str(), "web" | "mobile") {
            return Err(refus("support inconnu"));
        }
        let profil = profil_du_role(base_de(role)?);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_portail_audience (etablissement_id, jour, profil_code, support, ecran_code)
             SELECT $1, $2, $3, $4, $5
              WHERE coalesce((SELECT mesure_active FROM ent_portail_reglage_etab WHERE etablissement_id = $1), true)
                AND NOT coalesce((SELECT mesure_refusee FROM ent_portail_reglage
                                   WHERE etablissement_id = $1 AND compte_id = $6), false)
             ON CONFLICT (etablissement_id, jour, profil_code, support, ecran_code)
             DO UPDATE SET nombre = ent_portail_audience.nombre + 1",
        )
        .bind(etab)
        .bind(jour)
        .bind(code_profil(profil))
        .bind(&b.support)
        .bind(ecran_sans_identifiant(&b.ecran))
        .bind(compte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Vrai si les ouvertures d'écran de cette personne sont comptées (sans jamais dire qui).
    pub async fn portail_mesure_permise(
        &self,
        etab: Uuid,
        compte: Uuid,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar(
            "SELECT coalesce((SELECT mesure_active FROM ent_portail_reglage_etab WHERE etablissement_id = $1), true)
                AND NOT coalesce((SELECT mesure_refusee FROM ent_portail_reglage
                                   WHERE etablissement_id = $1 AND compte_id = $2), false)",
        )
        .bind(etab)
        .bind(compte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)
    }

    pub async fn portail_audience(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jours: i64,
        jour: NaiveDate,
    ) -> Result<Audience, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::PortailModelesGerer)
            .await?;
        // Périodes fixes et longues : deux périodes voisines ne se soustraient pas pour isoler une journée.
        let jours = match jours {
            ..=7 => 7,
            8..=30 => 30,
            _ => 365,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let active = reglage_etab(&mut tx, etab).await?.mesure_active;
        // Un profil de moins de cinq personnes désignerait quelqu'un : son activité n'entre dans aucun tableau.
        let effectifs: Vec<(String, i64)> = sqlx::query_as(
            "SELECT role, count(*) FROM ent_membership WHERE etablissement_id = $1 AND etat = 'ouvert' GROUP BY 1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut effectif_par_profil: std::collections::HashMap<&'static str, i64> =
            Default::default();
        for (role, n) in &effectifs {
            if let Ok(base) = base_de(role) {
                *effectif_par_profil
                    .entry(code_profil(profil_du_role(base)))
                    .or_default() += n;
            }
        }
        let l: Vec<(String, String, String, i64)> = sqlx::query_as(
            "SELECT profil_code, support, ecran_code, sum(nombre)::bigint FROM ent_portail_audience
              WHERE etablissement_id = $1 AND jour > $2 - $3::int GROUP BY 1, 2, 3",
        )
        .bind(etab)
        .bind(jour)
        .bind(jours as i32)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let l: Vec<_> = l
            .into_iter()
            .filter(|x| {
                effectif_par_profil.get(x.0.as_str()).copied().unwrap_or(0) >= AUDIENCE_SEUIL
            })
            .collect();
        let par = |cle: &dyn Fn(&(String, String, String, i64)) -> String, max: usize| {
            let mut m: Vec<(String, i64)> = Vec::new();
            for x in &l {
                let k = cle(x);
                match m.iter_mut().find(|(c, _)| *c == k) {
                    Some((_, n)) => *n += x.3,
                    None => m.push((k, x.3)),
                }
            }
            m.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            m.truncate(max);
            m.into_iter()
                .map(|(c, n)| ligne_audience(c, n))
                .collect::<Vec<_>>()
        };
        Ok(Audience {
            active,
            jours,
            par_profil: par(
                &|x| {
                    profil_de_code(&x.0)
                        .map_or("Autres personnels", libelle_profil)
                        .to_string()
                },
                9,
            ),
            par_ecran: par(&|x| x.2.clone(), 25),
            par_support: par(
                &|x| {
                    if x.1 == "mobile" {
                        "Appli mobile"
                    } else {
                        "Site"
                    }
                    .to_string()
                },
                2,
            ),
        })
    }
}

async fn reglage_etab(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglagePortailEtab, EntDbError> {
    let r: Option<(bool, bool)> = sqlx::query_as(
        "SELECT mesure_active, alerte_familles FROM ent_portail_reglage_etab WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.map_or_else(
        ReglagePortailEtab::default,
        |(mesure_active, alerte_familles)| ReglagePortailEtab {
            mesure_active,
            alerte_familles,
        },
    ))
}

/// Fin de l'année scolaire du jour ; à défaut d'année, le 31 août qui suit.
async fn fin_annee(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<NaiveDate, EntDbError> {
    let d: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT date_fin FROM ent_annee_scolaire
          WHERE etablissement_id = $1 AND date_fin >= $2 ORDER BY date_fin LIMIT 1",
    )
    .bind(etab)
    .bind(jour)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(d.unwrap_or_else(|| {
        use chrono::Datelike;
        let an = if jour.month() >= 9 {
            jour.year() + 1
        } else {
            jour.year()
        };
        NaiveDate::from_ymd_opt(an, 8, 31).unwrap_or(jour)
    }))
}

/// L'interface traduite est celle des familles et des élèves (§14.2).
fn traduisible(p: ProfilPortail) -> bool {
    matches!(p, ProfilPortail::Famille | ProfilPortail::Eleve)
}

fn langue_du_profil(p: ProfilPortail, langue: &str) -> String {
    if traduisible(p) && langue_connue(langue) {
        langue.to_string()
    } else {
        "fr".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_lien_est_en_https_sans_identifiant() {
        assert!(url_acceptee("https://www.parcoursup.fr/index.php?x=1"));
        for u in [
            "http://ecole.fr",
            "https://",
            "https://localhost/x",
            "javascript:alert(1)",
            "https://moi@ecole.fr",
            "https://ecole.fr/a b",
        ] {
            assert!(!url_acceptee(u), "{u}");
        }
    }

    #[test]
    fn un_raccourci_reste_dans_l_application() {
        assert!(chemin_accepte("/web/edt/semaine"));
        for c in [
            "/web",
            "/web/",
            "/web//x",
            "/app",
            "https://x.fr",
            "/web/../x",
            "/web/x?y=1",
        ] {
            assert!(!chemin_accepte(c), "{c}");
        }
    }
}
