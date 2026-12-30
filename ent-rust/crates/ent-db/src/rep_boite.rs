//! Socle 46, lot DEM7 : boîte des représentants des parents et publications.
//!
//! Représentants d'une classe : désignés par la direction (`ent_representant_classe`). Représentants de l'établissement :
//! titulaires d'un mandat en cours dans un collège « parents ». Une famille écrit aux représentants de la classe de
//! son enfant ou de l'établissement ; seuls elle et ces représentants lisent le fil. Un représentant ne lit que les
//! fils ouverts depuis le début de sa désignation.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Nouveaux fils par compte et par jour : assez pour une famille, trop peu pour inonder des bénévoles.
const FILS_PAR_JOUR: i64 = 5;

#[derive(Debug, Clone, Serialize)]
pub struct Destination {
    /// Absent = représentants de l'établissement.
    pub classe_id: Option<Uuid>,
    pub libelle: String,
    pub representants: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageRep {
    pub auteur: String,
    pub de_moi: bool,
    pub texte: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilRep {
    pub id: Uuid,
    pub sujet: String,
    pub destinataire: String,
    /// Vrai quand je lis ce fil comme représentant.
    pub recu: bool,
    pub messages: Vec<MessageRep>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Publication {
    pub id: Uuid,
    pub destinataire: String,
    pub auteur: String,
    pub titre: String,
    pub texte: String,
    pub publie_le: DateTime<Utc>,
    pub de_moi: bool,
    /// Je peux la retirer : c'est la mienne, ou je gère les instances.
    pub retirable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct EspaceRepresentants {
    /// À qui je peux écrire.
    pub destinations: Vec<Destination>,
    /// Au nom de qui je peux publier (vide si je ne suis pas représentant).
    pub mes_representations: Vec<Destination>,
    pub fils: Vec<FilRep>,
    pub publications: Vec<Publication>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DesignationRep {
    pub id: Uuid,
    pub classe: String,
    pub nom: String,
    pub du: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauFil {
    pub classe_id: Option<Uuid>,
    pub sujet: String,
    pub texte: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvellePublication {
    pub classe_id: Option<Uuid>,
    pub titre: String,
    pub texte: String,
}

/// Périmètres d'un compte : classes de ses enfants, classes qu'il représente, représentation d'établissement.
struct Perimetre {
    famille: bool,
    classes_enfants: Vec<Uuid>,
    /// (classe, début de la désignation).
    classes_representees: Vec<(Uuid, NaiveDate)>,
    etablissement_depuis: Option<NaiveDate>,
}

impl Perimetre {
    fn represente(&self, classe: Option<Uuid>) -> Option<NaiveDate> {
        match classe {
            None => self.etablissement_depuis,
            Some(c) => self
                .classes_representees
                .iter()
                .find(|x| x.0 == c)
                .map(|x| x.1),
        }
    }
}

async fn perimetre(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    jour: NaiveDate,
) -> Result<Perimetre, EntDbError> {
    let enfants: Vec<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT DISTINCT a.classe_id FROM ent_personne p
           JOIN ent_eleve_lien_actif l ON l.etablissement_id = p.etablissement_id AND l.personne_id = p.id AND l.autorite_parentale
           LEFT JOIN ent_affectation a ON a.etablissement_id = l.etablissement_id AND a.eleve_id = l.eleve_id
                AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
          WHERE p.etablissement_id = $1 AND p.user_id = $2 AND p.eleve_id IS NULL",
    )
    .bind(etab)
    .bind(user)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let representees: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT r.classe_id, r.du FROM ent_representant_classe r JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.id = r.personne_id
          WHERE r.etablissement_id = $1 AND p.user_id = $2 AND r.du <= $3 AND (r.fin_le IS NULL OR r.fin_le > $3)",
    )
    .bind(etab)
    .bind(user)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let (depuis,): (Option<NaiveDate>,) = sqlx::query_as(
        "SELECT min(m.du) FROM ent_mandat m
           JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
           JOIN ent_instance_siege g ON g.etablissement_id = m.etablissement_id AND g.id = m.siege_id
          WHERE m.etablissement_id = $1 AND p.user_id = $2 AND g.college_code = 'parents'
            AND m.du <= $3 AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > $3",
    )
    .bind(etab)
    .bind(user)
    .bind(jour)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Perimetre {
        famille: !enfants.is_empty(),
        classes_enfants: enfants.into_iter().filter_map(|c| c.0).collect(),
        classes_representees: representees,
        etablissement_depuis: depuis,
    })
}

/// Comptes représentants d'une boîte, à la date.
async fn representants(
    conn: &mut PgConnection,
    etab: Uuid,
    classe: Option<Uuid>,
    jour: NaiveDate,
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    let sql = if classe.is_some() {
        "SELECT DISTINCT p.user_id, btrim(concat_ws(' ', p.prenom, p.nom)) FROM ent_representant_classe r
           JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.id = r.personne_id AND p.user_id IS NOT NULL
          WHERE r.etablissement_id = $1 AND r.classe_id = $2 AND r.du <= $3 AND (r.fin_le IS NULL OR r.fin_le > $3) ORDER BY 2"
    } else {
        "SELECT DISTINCT p.user_id, btrim(concat_ws(' ', p.prenom, p.nom)) FROM ent_mandat m
           JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id AND p.user_id IS NOT NULL
           JOIN ent_instance_siege g ON g.etablissement_id = m.etablissement_id AND g.id = m.siege_id
          WHERE m.etablissement_id = $1 AND $2::uuid IS NULL AND g.college_code = 'parents'
            AND m.du <= $3 AND COALESCE(m.clos_le, m.au_prevu, 'infinity'::date) > $3 ORDER BY 2"
    };
    sqlx::query_as(sql)
        .bind(etab)
        .bind(classe)
        .bind(jour)
        .fetch_all(conn)
        .await
        .map_err(db)
}

async fn libelle_boite(
    conn: &mut PgConnection,
    etab: Uuid,
    classe: Option<Uuid>,
) -> Result<String, EntDbError> {
    let Some(c) = classe else {
        return Ok("Représentants des parents de l'établissement".into());
    };
    let (l,): (String,) =
        sqlx::query_as("SELECT libelle FROM ent_classe WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(c)
            .fetch_optional(conn)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
    Ok(format!("Représentants des parents de {l}"))
}

async fn nom_de(conn: &mut PgConnection, etab: Uuid, user: Uuid) -> Result<String, EntDbError> {
    let r: Option<(String,)> = sqlx::query_as("SELECT btrim(concat_ws(' ', prenom, nom)) FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 AND fusionnee_dans IS NULL ORDER BY eleve_id NULLS FIRST LIMIT 1")
        .bind(etab)
        .bind(user)
        .fetch_optional(conn)
        .await
        .map_err(db)?;
    Ok(r.map_or_else(|| "Parent".into(), |x| x.0))
}

async fn destination(
    conn: &mut PgConnection,
    etab: Uuid,
    classe: Option<Uuid>,
    jour: NaiveDate,
) -> Result<Destination, EntDbError> {
    Ok(Destination {
        classe_id: classe,
        libelle: libelle_boite(conn, etab, classe).await?,
        representants: representants(conn, etab, classe, jour)
            .await?
            .into_iter()
            .map(|r| r.1)
            .collect(),
    })
}

async fn avertir(
    conn: &mut PgConnection,
    etab: Uuid,
    objet: Uuid,
    cle: String,
    comptes: &[Uuid],
) -> Result<(), EntDbError> {
    if comptes.is_empty() {
        return Ok(());
    }
    notifier_comptes(
        conn,
        &Avis {
            etablissement_id: etab,
            kind: "representants.message",
            titre: "Représentants des parents",
            corps: "Un message vous attend dans « Représentants des parents ».",
            eleve_id: None,
            objet_id: objet,
            cle,
        },
        comptes,
    )
    .await?;
    Ok(())
}

impl PgEnt {
    /// Tout ce que mon compte voit : à qui écrire, mes fils, les publications qui me concernent (toutes pour la
    /// direction, qui peut les retirer).
    pub async fn representants_espace(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<EspaceRepresentants, EntDbError> {
        let gere = self
            .a_action_etablissement(etab, user, role, Action::InstancesGerer)
            .await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = perimetre(&mut tx, etab, user, jour).await?;
        let mut destinations = Vec::new();
        if p.famille {
            for c in std::iter::once(None).chain(p.classes_enfants.iter().copied().map(Some)) {
                let d = destination(&mut tx, etab, c, jour).await?;
                if !d.representants.is_empty() {
                    destinations.push(d);
                }
            }
        }
        let mut miennes = Vec::new();
        if p.etablissement_depuis.is_some() {
            miennes.push(destination(&mut tx, etab, None, jour).await?);
        }
        for (c, _) in &p.classes_representees {
            miennes.push(destination(&mut tx, etab, Some(*c), jour).await?);
        }
        let representees: Vec<Uuid> = p.classes_representees.iter().map(|c| c.0).collect();
        let lignes = sqlx::query("SELECT id, classe_id, auteur_user_id, sujet, cree_le FROM ent_representant_fil WHERE etablissement_id = $1 AND (auteur_user_id = $2 OR classe_id = ANY($3) OR (classe_id IS NULL AND $4)) ORDER BY cree_le DESC LIMIT 500")
            .bind(etab)
            .bind(user)
            .bind(&representees)
            .bind(p.etablissement_depuis.is_some())
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut fils = Vec::new();
        for l in lignes {
            let classe: Option<Uuid> = l.get("classe_id");
            let auteur: Uuid = l.get("auteur_user_id");
            let cree: DateTime<Utc> = l.get("cree_le");
            let recu = auteur != user
                && p.represente(classe)
                    .is_some_and(|d| domain_eleve::horloge::date_paris(cree) >= d);
            if auteur != user && !recu {
                continue;
            }
            let id: Uuid = l.get("id");
            let ms = sqlx::query("SELECT auteur_user_id, texte, cree_le FROM ent_representant_message WHERE etablissement_id = $1 AND fil_id = $2 ORDER BY cree_le, id")
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            let mut messages = Vec::new();
            for m in ms {
                let a: Uuid = m.get("auteur_user_id");
                messages.push(MessageRep {
                    auteur: nom_de(&mut tx, etab, a).await?,
                    de_moi: a == user,
                    texte: m.get("texte"),
                    cree_le: m.get("cree_le"),
                });
            }
            fils.push(FilRep {
                id,
                sujet: l.get("sujet"),
                destinataire: libelle_boite(&mut tx, etab, classe).await?,
                recu,
                messages,
            });
        }
        let lignes = sqlx::query("SELECT id, classe_id, auteur_user_id, titre, texte, publie_le FROM ent_representant_publication WHERE etablissement_id = $1 AND retire_le IS NULL AND ($2 OR auteur_user_id = $3 OR classe_id = ANY($4) OR classe_id = ANY($5) OR (classe_id IS NULL AND $6)) ORDER BY publie_le DESC LIMIT 200")
            .bind(etab)
            .bind(gere)
            .bind(user)
            .bind(&representees)
            .bind(&p.classes_enfants)
            .bind(p.famille || p.etablissement_depuis.is_some())
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut publications = Vec::new();
        for l in lignes {
            let classe: Option<Uuid> = l.get("classe_id");
            let auteur: Uuid = l.get("auteur_user_id");
            publications.push(Publication {
                id: l.get("id"),
                destinataire: libelle_boite(&mut tx, etab, classe).await?,
                auteur: nom_de(&mut tx, etab, auteur).await?,
                titre: l.get("titre"),
                texte: l.get("texte"),
                publie_le: l.get("publie_le"),
                de_moi: auteur == user,
                retirable: gere || auteur == user,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(EspaceRepresentants {
            destinations,
            mes_representations: miennes,
            fils,
            publications,
        })
    }

    pub async fn representants_ecrire(
        &self,
        etab: Uuid,
        user: Uuid,
        cmd: NouveauFil,
    ) -> Result<Uuid, EntDbError> {
        let jour = domain_eleve::horloge::jour_paris();
        if !texte_ligne(&cmd.sujet, 1, 160)
            || cmd.texte.trim().is_empty()
            || cmd.texte.chars().count() > 4000
        {
            return Err(refus(
                RefusMetier::Invalide,
                "objet (160 caractères) et message (4000 caractères) requis",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = perimetre(&mut tx, etab, user, jour).await?;
        if !(p.famille && cmd.classe_id.is_none_or(|c| p.classes_enfants.contains(&c))) {
            return Err(EntDbError::Forbidden);
        }
        let dest = representants(&mut tx, etab, cmd.classe_id, jour).await?;
        if dest.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "aucun représentant à qui écrire pour le moment",
            ));
        }
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_representant_fil WHERE etablissement_id = $1 AND auteur_user_id = $2 AND cree_le > now() - interval '1 day'")
            .bind(etab)
            .bind(user)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if n >= FILS_PAR_JOUR {
            return Err(refus(
                RefusMetier::Conflit,
                "nombre de nouveaux messages du jour atteint, répondez dans un fil existant",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_representant_fil (id, etablissement_id, classe_id, auteur_user_id, sujet) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(cmd.classe_id)
            .bind(user)
            .bind(cmd.sujet.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_representant_message (id, etablissement_id, fil_id, auteur_user_id, texte) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(user)
            .bind(cmd.texte.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let comptes: Vec<Uuid> = dest.iter().map(|d| d.0).filter(|u| *u != user).collect();
        avertir(
            &mut tx,
            etab,
            id,
            format!("representants.message:{id}"),
            &comptes,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Réponse dans un fil : son auteur, ou un représentant qui peut le lire.
    pub async fn representants_repondre(
        &self,
        etab: Uuid,
        user: Uuid,
        fil: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        let jour = domain_eleve::horloge::jour_paris();
        if texte.trim().is_empty() || texte.chars().count() > 4000 {
            return Err(refus(
                RefusMetier::Invalide,
                "message requis (4000 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f: Option<(Option<Uuid>, Uuid, DateTime<Utc>)> = sqlx::query_as("SELECT classe_id, auteur_user_id, cree_le FROM ent_representant_fil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(fil)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (classe, auteur, cree) = f.ok_or_else(introuvable)?;
        let p = perimetre(&mut tx, etab, user, jour).await?;
        if auteur != user
            && !p
                .represente(classe)
                .is_some_and(|d| domain_eleve::horloge::date_paris(cree) >= d)
        {
            return Err(introuvable());
        }
        let message = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_representant_message (id, etablissement_id, fil_id, auteur_user_id, texte) VALUES ($1,$2,$3,$4,$5)")
            .bind(message)
            .bind(etab)
            .bind(fil)
            .bind(user)
            .bind(texte.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let comptes: Vec<Uuid> = if user == auteur {
            representants(&mut tx, etab, classe, jour)
                .await?
                .into_iter()
                .map(|d| d.0)
                .filter(|u| *u != user)
                .collect()
        } else {
            vec![auteur]
        };
        avertir(
            &mut tx,
            etab,
            fil,
            format!("representants.message:{message}"),
            &comptes,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn representants_publier(
        &self,
        etab: Uuid,
        user: Uuid,
        cmd: NouvellePublication,
    ) -> Result<Uuid, EntDbError> {
        let jour = domain_eleve::horloge::jour_paris();
        if !texte_ligne(&cmd.titre, 1, 160)
            || cmd.texte.trim().is_empty()
            || cmd.texte.chars().count() > 8000
        {
            return Err(refus(
                RefusMetier::Invalide,
                "titre (160 caractères) et texte (8000 caractères) requis",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = perimetre(&mut tx, etab, user, jour).await?;
        if p.represente(cmd.classe_id).is_none() {
            return Err(EntDbError::Forbidden);
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_representant_publication (id, etablissement_id, classe_id, auteur_user_id, titre, texte) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(cmd.classe_id)
            .bind(user)
            .bind(cmd.titre.trim())
            .bind(cmd.texte.trim())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retrait par son auteur, ou par la direction (`instances.gerer`).
    pub async fn representants_retirer_publication(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let gere = self
            .a_action_etablissement(etab, user, role, Action::InstancesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_representant_publication SET retire_le = now(), retire_par = $3 WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL AND ($4 OR auteur_user_id = $3)")
            .bind(etab)
            .bind(id)
            .bind(user)
            .bind(gere)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn representants_classe_liste(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<DesignationRep>, EntDbError> {
        if !self
            .a_action_etablissement(etab, user, role, Action::InstancesGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT r.id, c.libelle, btrim(concat_ws(' ', p.prenom, p.nom)) AS nom, r.du FROM ent_representant_classe r
               JOIN ent_classe c ON c.etablissement_id = r.etablissement_id AND c.id = r.classe_id
               JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.id = r.personne_id
              WHERE r.etablissement_id = $1 AND r.fin_le IS NULL ORDER BY c.libelle, nom",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(r.iter()
            .map(|l| DesignationRep {
                id: l.get("id"),
                classe: l.get("libelle"),
                nom: l.get("nom"),
                du: l.get("du"),
            })
            .collect())
    }

    /// Désigne un responsable d'un élève de la classe comme représentant de cette classe.
    pub async fn representant_classe_designer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        classe: Uuid,
        personne: Uuid,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, user, role, Action::InstancesGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_actif l JOIN ent_affectation a ON a.etablissement_id = l.etablissement_id AND a.eleve_id = l.eleve_id
              WHERE l.etablissement_id = $1 AND l.personne_id = $2 AND l.autorite_parentale AND a.classe_id = $3
                AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4))",
        )
        .bind(etab)
        .bind(personne)
        .bind(classe)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(refus(
                RefusMetier::Invalide,
                "cette personne n'a pas d'enfant dans la classe",
            ));
        }
        sqlx::query("INSERT INTO ent_representant_classe (id, etablissement_id, classe_id, personne_id, du, designe_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(classe)
            .bind(personne)
            .bind(jour)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.is_unique_violation() => refus(RefusMetier::Conflit, "déjà représentant de cette classe"),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn representant_classe_retirer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, user, role, Action::InstancesGerer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_representant_classe SET fin_le = $3 WHERE etablissement_id = $1 AND id = $2 AND fin_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
