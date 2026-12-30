//! Qui paie pour un enfant (DOS-07, D-342, migration 6456, `04_DROITS_DES_PARENTS.md` §4).
//!
//! * Le **foyer paie** : ses payeurs partagent un compte et des factures (parents ensemble). C'est le cas par défaut.
//! * **Une personne paie seule** : son compte et ses factures sont à part, même si elle vit avec un autre payeur (famille
//!   recomposée, ex-conjoints restés dans le même foyer). Le choix vaut pour cet enfant.
//! * Un adulte du foyer qui ne paie pas ne voit rien, sauf **partage des données financières** : il lit, il ne règle pas et ne
//!   voit aucun mandat.
//! * Aucune pièce émise n'est modifiée : le nouveau compte ne reçoit que les factures à venir. Un compte qui n'a plus aucun payeur
//!   reste lu et réglé par ceux qui le payaient (`ent_fin_payeur_compte`).
//! * Tout geste qui change un payeur passe par `avant_payeurs_tx` puis `apres_payeurs_tx`, dans la même transaction.

use super::*;
use crate::payeurs_tx::{
    apres_payeurs_tx, avant_payeurs_tx, compte_mele_tx, oublier_anciens_payeurs_tx,
};
use crate::tenant_tx::TenantTx;

/// Un payeur de l'enfant. `seul` : `None` laisse le réglage actuel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PayeurSaisi {
    pub lien_id: Uuid,
    pub part: i16,
    pub seul: Option<bool>,
}

/// Compte propre de la personne : celui qu'elle a déjà pour un autre enfant, sinon un nouveau foyer débiteur à son nom.
async fn foyer_propre_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    personne: Uuid,
    nom: &str,
) -> Result<Uuid, EntDbError> {
    // La fiche est verrouillée : deux enfants réglés en même temps ne lui donnent pas deux comptes.
    sqlx::query("SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
        .bind(etab)
        .bind(personne)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT f.foyer_payeur_id FROM ent_eleve_lien_finance f
           JOIN ent_eleve_lien l ON l.etablissement_id = f.etablissement_id AND l.id = f.lien_id
          WHERE f.etablissement_id = $1 AND l.personne_id = $2 AND f.foyer_payeur_id IS NOT NULL
          ORDER BY f.decide_le, f.lien_id LIMIT 1",
    )
    .bind(etab)
    .bind(personne)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(f) = existant {
        return Ok(f);
    }
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle, nature) VALUES ($1, $2, $3, 'personne_seule')")
        .bind(id)
        .bind(etab)
        .bind(nom.chars().take(120).collect::<String>())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(id)
}

/// Liens payeurs qu'une inscription ou une confirmation vient de créer (`None` : tous ceux de l'enfant, après un refus). Un refus bloquerait une famille qui ne peut rien y régler :
/// si le compte du foyer montrait à l'un les factures de l'autre, chacun des nouveaux payeurs reçoit son propre compte. La
/// direction voit « paie seul » sur la fiche et peut choisir autrement.
pub(crate) async fn separer_nouveaux_payeurs_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    nouveaux: Option<&[Uuid]>,
    actor: Option<Uuid>,
) -> Result<(), EntDbError> {
    if nouveaux.is_some_and(<[Uuid]>::is_empty) {
        return Ok(());
    }
    // Un nouveau payeur n'est jamais noté comme ancien payeur du compte commun : il ne l'a pas payé.
    oublier_anciens_payeurs_tx(conn, etab, eleve, &[]).await?;
    if !compte_mele_tx(conn, etab, eleve).await? {
        return Ok(());
    }
    let quittes = match nouveaux {
        None => avant_payeurs_tx(conn, etab, eleve).await?.comptes,
        Some(_) => Vec::new(),
    };
    let liens: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT l.id, p.id, btrim(COALESCE(p.prenom || ' ', '') || p.nom) FROM ent_eleve_lien l
           JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND ($3::uuid[] IS NULL OR l.id = ANY ($3)) AND l.est_payeur AND l.foyer_id IS NOT NULL
          ORDER BY p.id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(nouveaux)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (lien, personne, nom) in liens {
        let foyer = foyer_propre_tx(conn, etab, personne, &nom).await?;
        sqlx::query(
            "INSERT INTO ent_eleve_lien_finance (lien_id, etablissement_id, foyer_payeur_id, decide_par)
             VALUES ($1, $2, $3, $4) ON CONFLICT (lien_id) DO NOTHING",
        )
        .bind(lien)
        .bind(etab)
        .bind(foyer)
        .bind(actor)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        // Refus par jeton d'invitation : pas de compte auteur, donc pas de ligne au journal (comme `refuser_liens_attente_tx`).
        if let Some(u) = actor {
            journal_tx(
                conn,
                etab,
                Some(eleve),
                "payeur_seul_automatique",
                "Compte de facturation propre à un nouveau payeur",
                json!({ "lien_id": lien }),
                false,
                u,
            )
            .await?;
        }
    }
    oublier_anciens_payeurs_tx(conn, etab, eleve, &quittes).await
}

/// Écrit les payeurs d'un élève, déjà contrôlés, dans la transaction de l'appelant. L'appelant encadre par `avant_payeurs_tx` et
/// `apres_payeurs_tx`. `noms` : (lien, personne, nom) des liens de l'élève.
pub(super) async fn ecrire_payeurs_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    eleve_id: Uuid,
    payeurs: &[PayeurSaisi],
    partages: Option<&[Uuid]>,
    noms: &[(Uuid, Uuid, String)],
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_eleve_lien SET est_payeur = false, part_paiement = NULL, updated_at = now()
          WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for p in payeurs {
        sqlx::query(
            "UPDATE ent_eleve_lien SET est_payeur = true, part_paiement = $4, updated_at = now()
              WHERE etablissement_id = $1 AND eleve_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(p.lien_id)
        .bind(p.part)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    // Un réglage devenu sans objet s'efface : payeur sorti, foyer qui paie de nouveau ensemble, partage retiré ou devenu payeur.
    let ensemble: Vec<Uuid> = payeurs
        .iter()
        .filter(|p| p.seul == Some(false))
        .map(|p| p.lien_id)
        .collect();
    sqlx::query(
        "DELETE FROM ent_eleve_lien_finance f USING ent_eleve_lien l
          WHERE f.etablissement_id = $1 AND l.etablissement_id = $1 AND l.id = f.lien_id AND l.eleve_id = $2
            AND CASE WHEN f.partage_finances THEN l.est_payeur OR ($4 AND NOT l.id = ANY ($5))
                     ELSE NOT l.est_payeur OR l.id = ANY ($3) END",
    )
    .bind(etab)
    .bind(eleve_id)
    .bind(&ensemble)
    .bind(partages.is_some())
    .bind(partages.unwrap_or_default())
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for p in payeurs.iter().filter(|p| p.seul == Some(true)) {
        let Some((_, personne, nom)) = noms.iter().find(|n| n.0 == p.lien_id) else {
            continue;
        };
        let foyer = foyer_propre_tx(conn, etab, *personne, nom).await?;
        sqlx::query(
            "INSERT INTO ent_eleve_lien_finance (lien_id, etablissement_id, foyer_payeur_id, decide_par)
             VALUES ($1, $2, $3, $4) ON CONFLICT (lien_id) DO NOTHING",
        )
        .bind(p.lien_id)
        .bind(etab)
        .bind(foyer)
        .bind(actor)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    for lien_id in partages.unwrap_or_default() {
        sqlx::query(
            "INSERT INTO ent_eleve_lien_finance (lien_id, etablissement_id, partage_finances, decide_par)
             VALUES ($1, $2, true, $3) ON CONFLICT (lien_id) DO NOTHING",
        )
        .bind(lien_id)
        .bind(etab)
        .bind(actor)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    verifier_parts_tx(conn, etab, eleve_id).await
}

/// Journal et événement d'un changement de payeurs.
pub(super) async fn tracer_payeurs_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    eleve_id: Uuid,
    payeurs: &[PayeurSaisi],
    partages: Option<&[Uuid]>,
) -> Result<(), EntDbError> {
    let mut payload = json!({
        "payeurs": payeurs.iter().map(|p| json!({ "lien_id": p.lien_id, "part": p.part, "seul": p.seul })).collect::<Vec<_>>()
    });
    if let Some(l) = partages {
        payload["partages"] = json!(l);
    }
    journal_tx(
        &mut *conn,
        etab,
        Some(eleve_id),
        "payeurs_definis",
        "Payeurs définis",
        payload.clone(),
        false,
        actor,
    )
    .await?;
    publier_tx(
        conn,
        etab,
        types::FOYER_PAYEUR_DEFINI,
        AggregateKind::Eleve,
        eleve_id,
        Some(eleve_id),
        payload,
        actor,
    )
    .await
}

impl PgEnt {
    /// Payeurs et parts, sans toucher au réglage « paie seul » ni aux partages.
    pub async fn definir_payeurs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
        payeurs: &[(Uuid, i16)],
    ) -> Result<Vec<Responsable>, EntDbError> {
        let p: Vec<PayeurSaisi> = payeurs
            .iter()
            .map(|(lien_id, part)| PayeurSaisi {
                lien_id: *lien_id,
                part: *part,
                seul: None,
            })
            .collect();
        self.regler_payeurs_for_actor(etab, actor, role, eleve_id, &p, None)
            .await
    }

    /// DOS-07 : désigne les payeurs (parts en %, somme = 100) ; les autres liens cessent d'être payeurs. Un payeur doit appartenir
    /// à un foyer. `partages` : liens non payeurs qui voient les factures du payeur de leur foyer (liste complète).
    pub async fn regler_payeurs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
        payeurs: &[PayeurSaisi],
        partages: Option<&[Uuid]>,
    ) -> Result<Vec<Responsable>, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PayeursDefinir)
            .await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve_id)
            .await?;
        self.dossier_exiger_eleve(etab, actor, role, eleve_id)
            .await?;
        // RP2-05 : un élève a toujours au moins un payeur ; un changement remplace la liste.
        if payeurs.is_empty() {
            return Err(invalide(
                "au moins un payeur est requis (un changement remplace la liste)",
            ));
        }
        let liens = self.responsables_bruts(etab, eleve_id).await?;
        let mut vus = std::collections::HashSet::new();
        for p in payeurs {
            if !vus.insert(p.lien_id) {
                return Err(invalide("payeur cité deux fois"));
            }
            let Some(l) = liens.iter().find(|l| l.lien_id == p.lien_id) else {
                return Err(EntDbError::Domain(DomainError::NotFound));
            };
            if l.foyer_id.is_none() {
                return Err(invalide("un payeur doit être rattaché à un foyer"));
            }
            if !(1..=100).contains(&p.part) {
                return Err(invalide("part de paiement entre 1 et 100 %"));
            }
        }
        for lien_id in partages.unwrap_or_default() {
            let Some(l) = liens.iter().find(|l| l.lien_id == *lien_id) else {
                return Err(EntDbError::Domain(DomainError::NotFound));
            };
            if vus.contains(lien_id) {
                return Err(invalide("un payeur voit déjà ses factures : le partage est pour un adulte qui ne paie pas"));
            }
            let meme_foyer = l.foyer_id.is_some()
                && liens
                    .iter()
                    .any(|p| vus.contains(&p.lien_id) && p.foyer_id == l.foyer_id);
            if !meme_foyer {
                return Err(invalide("le partage des données financières est réservé à un adulte du même foyer que le payeur"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant = avant_payeurs_tx(&mut tx, etab, eleve_id).await?;
        let noms: Vec<(Uuid, Uuid, String)> = liens
            .iter()
            .map(|l| {
                let nom = match &l.personne.prenom {
                    Some(prenom) => format!("{prenom} {}", l.personne.nom),
                    None => l.personne.nom.clone(),
                };
                (l.lien_id, l.personne.id, nom)
            })
            .collect();
        ecrire_payeurs_tx(&mut tx, etab, actor, eleve_id, payeurs, partages, &noms).await?;
        apres_payeurs_tx(&mut tx, etab, eleve_id, &avant, partages.is_some(), true).await?;
        tracer_payeurs_tx(&mut tx, etab, actor, eleve_id, payeurs, partages).await?;
        commit(tx).await?;
        let liens = self.responsables_bruts(etab, eleve_id).await?;
        let (vue, _) = self.vue_groupes_eleve(etab, actor, role, eleve_id).await?;
        Ok(liens
            .into_iter()
            .map(|r| minimiser_responsable(r, &vue))
            .collect())
    }
}
