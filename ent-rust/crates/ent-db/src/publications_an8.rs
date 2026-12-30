//! Socle 17, lot AN8 : représentants de parents et associations, partenaires, rubrique pastorale.
//!
//! * Le droit d'un représentant vient d'un **mandat** tenu par la direction, pas d'une action du personnel. Il ne voit
//!   jamais qui reçoit : des nombres seulement.
//! * **Aucune validation de fond** : la direction ne retire ni ne corrige, elle **suspend** pour une limite légale ;
//!   autorité saisie et silencieuse 7 jours : la diffusion reprend (`ent_pub_est_suspendue`).
//! * Représentants de classe : seuls les parents ayant accepté (`liste_representants`, socle 18). Association : tous
//!   les parents, relayés par l'établissement.

use std::collections::{BTreeSet, HashSet};

use domain_eleve::publication::{
    empreinte_diffusion, plan_creer_publication, plan_motif, CreerPublication, CritereAudience,
    NaturePublication, PublicVise, SensCritere, TypeCritere,
};
use ent_types::publications_an8::{
    ApercuRepresentantDto, MandatBody, MandatDto, PartenaireBody, PublicationRepresentantDto,
    RedactionRepresentantBody, SuspensionBody,
};
use uuid::Uuid;

use crate::publications::{
    charger, criteres_de, diffuser, ecrire_criteres, introuvable, journal_pub, refus,
    resoudre_audience_pub, ConfirmationPublication, PublicationVue,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Au plus dix publications par mandat et par semaine.
const PLAFOND_HEBDOMADAIRE: i64 = 10;

fn role_direction(role: &str) -> bool {
    matches!(role, "direction" | "admin")
}

#[derive(sqlx::FromRow)]
struct LigneRep {
    id: Uuid,
    titre: String,
    corps: String,
    statut: String,
    organisation: String,
    auteur_user_id: Uuid,
    publiee_le: Option<chrono::DateTime<chrono::Utc>>,
    nb_destinataires: i64,
    nb_lues: i64,
    suspendue: bool,
    limite: Option<String>,
    motif: Option<String>,
    autorite_saisie_le: Option<chrono::NaiveDate>,
}

const SELECT_REP: &str = "SELECT p.id, v.titre, v.corps, p.statut, m.organisation, p.auteur_user_id, p.publiee_le,
        (SELECT count(DISTINCT d.user_id) FROM ent_pub_destinataire d WHERE d.etablissement_id = p.etablissement_id
            AND d.publication_id = p.id AND d.retire_le IS NULL) AS nb_destinataires,
        (SELECT count(*) FROM ent_pub_lecture l WHERE l.etablissement_id = p.etablissement_id
            AND l.publication_id = p.id) AS nb_lues,
        ent_pub_est_suspendue(p.etablissement_id, p.id) AS suspendue,
        s.limite, s.motif, s.autorite_saisie_le
   FROM ent_pub_signature_mandat sm
   JOIN ent_pub_mandat m ON m.etablissement_id = sm.etablissement_id AND m.id = sm.mandat_id
   JOIN ent_pub_publication p ON p.etablissement_id = sm.etablissement_id AND p.id = sm.publication_id
   JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                         AND v.numero = p.version_courante
   LEFT JOIN LATERAL (SELECT limite, motif, autorite_saisie_le FROM ent_pub_suspension s
         WHERE s.etablissement_id = p.etablissement_id AND s.publication_id = p.id AND s.levee_le IS NULL
         ORDER BY s.cree_le DESC LIMIT 1) s ON true";

fn rep_de(l: LigneRep, moi: Uuid) -> PublicationRepresentantDto {
    PublicationRepresentantDto {
        id: l.id,
        titre: l.titre,
        corps: l.corps,
        statut: l.statut,
        organisation: l.organisation,
        auteur_est_moi: l.auteur_user_id == moi,
        publiee_le: l.publiee_le,
        nb_destinataires: l.nb_destinataires,
        nb_lues: l.nb_lues,
        suspendue: l.suspendue,
        suspension_limite: l.limite,
        suspension_motif: l.motif,
        autorite_saisie_le: l.autorite_saisie_le,
    }
}

/// Mandat actif de la personne (parent de l'établissement) : (type, classe, organisation).
async fn mandat_actif(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    user: Uuid,
    mandat: Uuid,
) -> Result<(String, Option<Uuid>, String), EntDbError> {
    sqlx::query_as(
        "SELECT m.type, m.classe_id, m.organisation FROM ent_pub_mandat m
          WHERE m.etablissement_id = $1 AND m.user_id = $2 AND m.id = $3 AND m.retire_le IS NULL
            AND EXISTS (SELECT 1 FROM ent_membership x WHERE x.etablissement_id = m.etablissement_id
                         AND x.user_id = m.user_id AND x.role = 'parent')",
    )
    .bind(etab)
    .bind(user)
    .bind(mandat)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(EntDbError::Forbidden)
}

/// Audience d'une publication de représentants : jamais d'élèves, jamais hors consentement pour une classe.
async fn audience_rep(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    type_mandat: &str,
    criteres: &[CritereAudience],
) -> Result<crate::publications::Audience, EntDbError> {
    let mut a =
        resoudre_audience_pub(conn, etab, criteres, PublicVise::Responsables, &None).await?;
    let eleves = std::mem::take(&mut a.comptes_eleves);
    a.destinataires.retain(|(u, _)| !eleves.contains(u));
    if type_mandat == "representant_classe" {
        let accord: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT r.decideur_user_id FROM (
                SELECT DISTINCT ON (d.decideur_user_id) d.decideur_user_id, u.accorde
                  FROM ent_acc_objet o
                  JOIN ent_acc_decision d ON d.etablissement_id = o.etablissement_id AND d.objet_id = o.id
                  JOIN ent_acc_decision_usage u ON u.etablissement_id = d.etablissement_id AND u.decision_id = d.id
                 WHERE o.etablissement_id = $1 AND o.code = 'liste_representants'
                   AND d.decision <> 'annulee_par_etablissement'
                 ORDER BY d.decideur_user_id, d.decide_le DESC, d.id DESC) r
              WHERE r.accorde",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await?;
        let accord: HashSet<Uuid> = accord.into_iter().map(|(u,)| u).collect();
        a.destinataires.retain(|(u, _)| accord.contains(u));
    }
    Ok(a)
}

impl PgEnt {
    async fn exiger_direction_mandats(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if !role_direction(role) || self.limite_publieur(etab, user, role).await?.is_some() {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    // ───────────── Mandats ─────────────

    pub async fn pub_mandats_miens_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<MandatDto>, EntDbError> {
        self.mandats(etab, Some(user)).await
    }

    pub async fn pub_mandats_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<MandatDto>, EntDbError> {
        self.exiger_direction_mandats(etab, user, role).await?;
        self.mandats(etab, None).await
    }

    async fn mandats(
        &self,
        etab: Uuid,
        titulaire: Option<Uuid>,
    ) -> Result<Vec<MandatDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<(Uuid, String, Option<Uuid>, Option<String>, String, String)> = sqlx::query_as(
            "SELECT m.id, m.type, m.classe_id, c.libelle, m.organisation, COALESCE(u.display_name, u.email)
               FROM ent_pub_mandat m
               JOIN ent_user u ON u.id = m.user_id
               LEFT JOIN ent_classe c ON c.etablissement_id = m.etablissement_id AND c.id = m.classe_id
              WHERE m.etablissement_id = $1 AND m.retire_le IS NULL AND ($2::uuid IS NULL OR m.user_id = $2)
              ORDER BY m.cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(titulaire)
        .fetch_all(&mut *tx)
        .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, type_mandat, classe_id, classe, organisation, nom)| MandatDto {
                    id,
                    type_mandat,
                    classe_id,
                    classe,
                    organisation,
                    titulaire: titulaire.is_none().then_some(nom),
                },
            )
            .collect())
    }

    pub async fn pub_mandat_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        b: MandatBody,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_mandats(etab, user, role).await?;
        let organisation = plan_motif(&b.organisation).map_err(refus)?;
        if organisation.chars().count() > 80 {
            return Err(EntDbError::SaisieInvalide(
                "organisation : 80 caractères au plus",
            ));
        }
        let classe = match b.type_mandat.as_str() {
            "representant_classe" => Some(
                b.classe_id
                    .ok_or(EntDbError::SaisieInvalide("choisir la classe"))?,
            ),
            "bureau_association" => None,
            _ => return Err(EntDbError::SaisieInvalide("type de mandat inconnu")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let cible: Option<(Uuid,)> = sqlx::query_as(
            "SELECT u.id FROM ent_user u JOIN ent_membership m ON m.user_id = u.id AND m.etablissement_id = $1
              WHERE lower(u.email) = lower(btrim($2)) AND m.role = 'parent' LIMIT 1",
        )
        .bind(etab)
        .bind(&b.email)
        .fetch_optional(&mut *tx)
        .await?;
        let (cible,) = cible.ok_or(EntDbError::SaisieInvalide(
            "aucun compte parent avec cette adresse",
        ))?;
        if let Some(c) = classe {
            let ok: Option<(Uuid,)> =
                sqlx::query_as("SELECT id FROM ent_classe WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(c)
                    .fetch_optional(&mut *tx)
                    .await?;
            ok.ok_or_else(introuvable)?;
        }
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_pub_mandat WHERE etablissement_id = $1 AND user_id = $2 AND type = $3
                AND classe_id IS NOT DISTINCT FROM $4 AND organisation = $5 AND retire_le IS NULL)",
        )
        .bind(etab)
        .bind(cible)
        .bind(&b.type_mandat)
        .bind(classe)
        .bind(&organisation)
        .fetch_one(&mut *tx)
        .await?;
        if existe {
            return Err(EntDbError::ConflitDossier("ce mandat existe déjà"));
        }
        sqlx::query(
            "INSERT INTO ent_pub_mandat (id, etablissement_id, user_id, type, classe_id, organisation, accorde_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(cible)
        .bind(&b.type_mandat)
        .bind(classe)
        .bind(&organisation)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn pub_mandat_retirer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_mandats(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_pub_mandat SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await?;
        Ok(())
    }

    // ───────────── Rédaction par les représentants ─────────────

    pub async fn pub_rep_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        b: RedactionRepresentantBody,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (type_mandat, classe, organisation) =
            mandat_actif(&mut tx, etab, user, b.mandat_id).await?;
        let critere = CritereAudience {
            sens: SensCritere::Inclure,
            type_: if type_mandat == "representant_classe" {
                TypeCritere::Classe
            } else {
                TypeCritere::Etablissement
            },
            cible_id: classe,
        };
        // La forme est validée comme une annonce ; la nature et la trame sont celles des représentants.
        let mut plan = plan_creer_publication(CreerPublication {
            etablissement_id: etab,
            auteur_user_id: user,
            nature: "annonce".into(),
            rubrique_code: None,
            titre: b.titre,
            chapeau: Some(format!(
                "Publication de {organisation}, sous sa responsabilité"
            )),
            corps: b.corps,
            public_vise: "responsables".into(),
            importance: "normale".into(),
            justification_importance: None,
            criteres: vec![critere],
        })
        .map_err(refus)?;
        plan.nature = NaturePublication::Representants;
        plan.trame_code = NaturePublication::Representants.trame_par_defaut();
        // Redemander l'aperçu du même texte reprend le brouillon au lieu d'en créer un autre.
        let deja: Option<(Uuid,)> = sqlx::query_as(
            "SELECT p.id FROM ent_pub_signature_mandat s
               JOIN ent_pub_publication p ON p.etablissement_id = s.etablissement_id AND p.id = s.publication_id
               JOIN ent_pub_version v ON v.etablissement_id = p.etablissement_id AND v.publication_id = p.id
                                     AND v.numero = p.version_courante
              WHERE s.etablissement_id = $1 AND s.mandat_id = $2 AND p.auteur_user_id = $3 AND p.statut = 'brouillon'
                AND v.titre = $4 AND v.corps = $5 LIMIT 1",
        )
        .bind(etab)
        .bind(b.mandat_id)
        .bind(user)
        .bind(&plan.titre)
        .bind(&plan.corps)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((id,)) = deja {
            return Ok(id);
        }
        let annee: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1
              ORDER BY (date_debut <= ent_aujourdhui_etab($1) AND date_fin >= ent_aujourdhui_etab($1)) DESC,
                       date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await?;
        let (annee,) = annee.ok_or(EntDbError::ConflitDossier(
            "aucune année scolaire dans l'établissement",
        ))?;
        sqlx::query(
            "INSERT INTO ent_pub_publication
                (id, etablissement_id, nature, trame_code, auteur_user_id, statut, public_vise, annee_scolaire_id)
             VALUES ($1,$2,$3,$4,$5,'brouillon','responsables',$6)",
        )
        .bind(plan.id)
        .bind(etab)
        .bind(plan.nature.as_str())
        .bind(plan.trame_code)
        .bind(user)
        .bind(annee)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO ent_pub_version (id, etablissement_id, publication_id, numero, titre, chapeau, corps, empreinte, cree_par_user_id)
             VALUES ($1,$2,$3,1,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(plan.id)
        .bind(&plan.titre)
        .bind(&plan.chapeau)
        .bind(&plan.corps)
        .bind(&plan.empreinte)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        ecrire_criteres(&mut tx, etab, plan.id, &plan.criteres).await?;
        sqlx::query(
            "INSERT INTO ent_pub_signature_mandat (etablissement_id, publication_id, mandat_id) VALUES ($1,$2,$3)",
        )
        .bind(etab)
        .bind(plan.id)
        .bind(b.mandat_id)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, plan.id, "creee", user, None).await?;
        tx.commit().await?;
        Ok(plan.id)
    }

    /// Aperçu (`conf` absente) ou publication confirmée d'un brouillon de représentant.
    async fn rep_diffuser(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
        conf: Option<ConfirmationPublication>,
    ) -> Result<ApercuRepresentantDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        if b.statut != "brouillon" {
            return Err(EntDbError::ConflitDossier(
                "cette publication n'est plus un brouillon",
            ));
        }
        let mandat: Option<(Uuid,)> = sqlx::query_as(
            "SELECT mandat_id FROM ent_pub_signature_mandat WHERE etablissement_id = $1 AND publication_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        let (mandat,) = mandat.ok_or_else(introuvable)?;
        let (type_mandat, ..) = mandat_actif(&mut tx, etab, user, mandat).await?;
        let criteres = criteres_de(&mut tx, etab, id).await?;
        let a = audience_rep(&mut tx, etab, &type_mandat, &criteres).await?;
        let nb = a
            .destinataires
            .iter()
            .map(|(u, _)| *u)
            .collect::<BTreeSet<Uuid>>()
            .len();
        if nb == 0 {
            return Err(EntDbError::SaisieInvalide(
                "aucun destinataire : aucun parent concerné ou ayant accepté",
            ));
        }
        let empreinte = empreinte_diffusion(&b.empreinte, &criteres, &a.destinataires);
        if let Some(c) = conf {
            // Le plafond porte sur ce qui est parti, pas sur les brouillons.
            let (parties,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_pub_signature_mandat s
               JOIN ent_pub_publication p ON p.etablissement_id = s.etablissement_id AND p.id = s.publication_id
              WHERE s.etablissement_id = $1 AND s.mandat_id = $2 AND p.publiee_le > now() - interval '7 days'",
            )
            .bind(etab)
            .bind(mandat)
            .fetch_one(&mut *tx)
            .await?;
            if parties >= PLAFOND_HEBDOMADAIRE {
                return Err(EntDbError::ConflitDossier(
                    "dix publications au plus par semaine et par mandat",
                ));
            }
            if c.empreinte != empreinte || c.nb_destinataires != nb {
                return Err(EntDbError::ConflitDossier(
                    "les destinataires ont changé depuis l'aperçu : refaire l'aperçu",
                ));
            }
            // Compté sur ce qui part vraiment : un brouillon refait après l'aperçu ne coûte rien.
            let (recentes,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_pub_signature_mandat s
                   JOIN ent_pub_publication p ON p.etablissement_id = s.etablissement_id AND p.id = s.publication_id
                  WHERE s.etablissement_id = $1 AND s.mandat_id = $2 AND p.publiee_le > now() - interval '7 days'",
            )
            .bind(etab)
            .bind(mandat)
            .fetch_one(&mut *tx)
            .await?;
            if recentes >= PLAFOND_HEBDOMADAIRE {
                return Err(EntDbError::ConflitDossier(
                    "dix publications au plus par semaine et par mandat",
                ));
            }
            diffuser(&mut tx, etab, id, b.version, user, &a).await?;
        } else {
            journal_pub(&mut tx, etab, id, "apercu", user, None).await?;
        }
        tx.commit().await?;
        Ok(ApercuRepresentantDto {
            nb_destinataires: nb,
            empreinte,
        })
    }

    pub async fn pub_rep_apercu_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
    ) -> Result<ApercuRepresentantDto, EntDbError> {
        self.rep_diffuser(etab, user, id, None).await
    }

    pub async fn pub_rep_publier_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
        conf: ConfirmationPublication,
    ) -> Result<ApercuRepresentantDto, EntDbError> {
        self.rep_diffuser(etab, user, id, Some(conf)).await
    }

    /// L'auteur retire sa propre publication (brouillon ou publiée) ; les avis en attente sont annulés.
    pub async fn pub_rep_retirer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let motif = plan_motif(motif).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_pub_publication
                SET statut = 'retiree', retiree_le = now(), retiree_par_user_id = $3, retrait_motif = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND auteur_user_id = $3 AND nature = 'representants'
                AND statut IN ('brouillon', 'publiee')",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .bind(&motif)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        annuler_avis(&mut tx, etab, id).await?;
        journal_pub(&mut tx, etab, id, "retiree", user, Some(&motif)).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Mes publications de représentant, ou (direction, `tous`) toutes celles qui sont parties.
    pub async fn pub_rep_liste_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        tous: bool,
    ) -> Result<Vec<PublicationRepresentantDto>, EntDbError> {
        if tous {
            self.exiger_direction_mandats(etab, user, role).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows: Vec<LigneRep> = sqlx::query_as(&format!(
            "{SELECT_REP} WHERE p.etablissement_id = $1
               AND CASE WHEN $3 THEN p.statut <> 'brouillon' ELSE p.auteur_user_id = $2 END
             ORDER BY p.cree_le DESC LIMIT 100"
        ))
        .bind(etab)
        .bind(user)
        .bind(tous)
        .fetch_all(&mut *tx)
        .await?;
        Ok(rows.into_iter().map(|l| rep_de(l, user)).collect())
    }

    // ───────────── Limites légales ─────────────

    pub async fn pub_suspendre_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        b: SuspensionBody,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_mandats(etab, user, role).await?;
        if !matches!(
            b.limite.as_str(),
            "injure" | "diffamation" | "vie_privee" | "commercial" | "politique" | "laicite"
        ) {
            return Err(EntDbError::SaisieInvalide(
                "une suspension invoque une limite légale",
            ));
        }
        let motif = plan_motif(&b.motif).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let cible: Option<(bool,)> = sqlx::query_as(
            "SELECT ent_pub_est_suspendue(etablissement_id, id) FROM ent_pub_publication
              WHERE etablissement_id = $1 AND id = $2 AND nature = 'representants' AND statut = 'publiee' FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        match cible {
            None => return Err(introuvable()),
            Some((true,)) => return Err(EntDbError::ConflitDossier("publication déjà suspendue")),
            Some((false,)) => {}
        }
        sqlx::query(
            "INSERT INTO ent_pub_suspension (id, etablissement_id, publication_id, limite, motif, suspendue_par)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&b.limite)
        .bind(&motif)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        annuler_avis(&mut tx, etab, id).await?;
        journal_pub(&mut tx, etab, id, "suspendue", user, Some(&motif)).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Suite d'une suspension : `autorite` (saisie, ouvre le délai de 7 jours), `lever`, `maintenir` (réponse de
    /// l'autorité donnant raison à la direction).
    pub async fn pub_suspension_suite_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        suite: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_mandats(etab, user, role).await?;
        let (sql, acte) = match suite {
            "autorite" => (
                "UPDATE ent_pub_suspension SET autorite_saisie_le = ent_aujourdhui_etab($1)
                  WHERE etablissement_id = $1 AND publication_id = $2 AND levee_le IS NULL AND autorite_saisie_le IS NULL",
                "autorite_saisie",
            ),
            "lever" => (
                "UPDATE ent_pub_suspension SET levee_le = now()
                  WHERE etablissement_id = $1 AND publication_id = $2 AND levee_le IS NULL",
                "suspension_levee",
            ),
            "maintenir" => (
                "UPDATE ent_pub_suspension SET maintenue_le = now()
                  WHERE etablissement_id = $1 AND publication_id = $2 AND levee_le IS NULL AND maintenue_le IS NULL
                    AND autorite_saisie_le IS NOT NULL AND autorite_saisie_le + 7 > ent_aujourdhui_etab($1)",
                "suspension_maintenue",
            ),
            _ => return Err(EntDbError::SaisieInvalide("suite inconnue")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(sql)
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        if n == 0 {
            return Err(EntDbError::ConflitDossier(
                "cette suite n'est pas possible dans l'état de la suspension",
            ));
        }
        journal_pub(&mut tx, etab, id, acte, user, None).await?;
        tx.commit().await?;
        Ok(())
    }

    // ───────────── Partenaires et pastorale ─────────────

    /// Brouillon d'information de partenaire : direction ou secrétariat ; il se soumet puis se valide comme les autres.
    pub async fn pub_partenaire_creer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        b: PartenaireBody,
    ) -> Result<PublicationVue, EntDbError> {
        if !(role_direction(role) || role == "administratif")
            || self.limite_publieur(etab, user, role).await?.is_some()
        {
            return Err(EntDbError::Forbidden);
        }
        let nom = plan_motif(&b.partenaire).map_err(refus)?;
        if nom.chars().count() > 80 {
            return Err(EntDbError::SaisieInvalide(
                "nom du partenaire : 80 caractères au plus",
            ));
        }
        if b.offre_commerciale && !(b.avantage_collectif && role_direction(role)) {
            return Err(EntDbError::SaisieInvalide(
                "offre commerciale refusée : seul un avantage collectif décidé par la direction est admis",
            ));
        }
        let mut plan = plan_creer_publication(CreerPublication {
            etablissement_id: etab,
            auteur_user_id: user,
            nature: "annonce".into(),
            rubrique_code: None,
            titre: b.titre,
            chapeau: Some(format!("Information de {nom}")),
            corps: b.corps,
            public_vise: if b.avec_eleves {
                "responsables_et_eleves"
            } else {
                "responsables"
            }
            .into(),
            importance: "normale".into(),
            justification_importance: None,
            criteres: vec![CritereAudience {
                sens: SensCritere::Inclure,
                type_: TypeCritere::Etablissement,
                cible_id: None,
            }],
        })
        .map_err(refus)?;
        plan.nature = NaturePublication::Partenaire;
        plan.trame_code = NaturePublication::Partenaire.trame_par_defaut();
        let id = plan.id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let annee: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await?;
        let (annee,) = annee.ok_or(EntDbError::ConflitDossier(
            "aucune année scolaire dans l'établissement",
        ))?;
        sqlx::query(
            "INSERT INTO ent_pub_publication
                (id, etablissement_id, nature, trame_code, auteur_user_id, statut, public_vise, annee_scolaire_id)
             VALUES ($1,$2,$3,$4,$5,'brouillon',$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(plan.nature.as_str())
        .bind(plan.trame_code)
        .bind(user)
        .bind(plan.public_vise.as_str())
        .bind(annee)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO ent_pub_version (id, etablissement_id, publication_id, numero, titre, chapeau, corps, empreinte, cree_par_user_id)
             VALUES ($1,$2,$3,1,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&plan.titre)
        .bind(&plan.chapeau)
        .bind(&plan.corps)
        .bind(&plan.empreinte)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        ecrire_criteres(&mut tx, etab, id, &plan.criteres).await?;
        sqlx::query(
            "INSERT INTO ent_pub_partenaire (etablissement_id, publication_id, nom, offre_commerciale, avantage_collectif)
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(etab)
        .bind(id)
        .bind(&nom)
        .bind(b.offre_commerciale)
        .bind(b.avantage_collectif)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "creee", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Rubrique « Pastorale » : facultative, réservée au privé (CP-50).
    pub async fn pub_pastorale_activer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.exiger_direction_mandats(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (public,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_entite WHERE etablissement_id = $1 AND regime = 'public_eple')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await?;
        if public {
            return Err(EntDbError::ConflitDossier(
                "rubrique pastorale indisponible dans un établissement public",
            ));
        }
        drop(tx);
        self.pub_rubrique_creer_for_actor(etab, user, role, "pastorale", "Pastorale", 90)
            .await?;
        Ok(())
    }
}

/// Annule ce qui n'est pas encore parti et efface les avis non lus.
async fn annuler_avis(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "DELETE FROM ent_notification WHERE etablissement_id = $1 AND lu_le IS NULL
            AND id IN (SELECT notification_id FROM ent_notification_envoi
                        WHERE etablissement_id = $1 AND source_type = 'systeme' AND source_id = $2
                          AND notification_id IS NOT NULL)",
    )
    .bind(etab)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE ent_notification_envoi SET statut = 'annule', traite_le = now()
          WHERE etablissement_id = $1 AND source_type = 'systeme' AND source_id = $2 AND statut = 'en_attente'",
    )
    .bind(etab)
    .bind(id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}
