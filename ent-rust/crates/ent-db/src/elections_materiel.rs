//! Socle 46, DEM3 : ce qu'il faut pour tenir un vote au CA sur papier : notice aux électeurs (IVD-263), bulletins et
//! déclarations de candidature à imprimer (IVD-140), envoi aux électeurs (IVD-141), accord des candidats (IVD-131),
//! remplacement d'un candidat (IVD-292), remise des plis (IVD-288) et dépôt des résultats (IVD-159).

use chrono::NaiveDate;
use ent_auth::Action;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::elections_ca::{exiger, verrouiller, ElectionDetail};
use crate::elections_suivi::{comptes_des_electeurs, consigner};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Jours francs avant le scrutin en deçà desquels un candidat ne se remplace plus (BO n° 36).
const DELAI_REMPLACEMENT: i64 = 8;

#[derive(Debug, Clone, Serialize)]
pub struct Bulletin {
    pub numero: i16,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaterielVote {
    pub notice: String,
    pub bulletins: Vec<Bulletin>,
    /// Une déclaration à faire signer par candidat dont l'accord n'est pas enregistré.
    pub declarations: Vec<String>,
}

fn jj(j: NaiveDate) -> String {
    j.format("%d/%m/%Y").to_string()
}

pub(crate) fn rediger_materiel(d: &ElectionDetail) -> MaterielVote {
    let e = &d.election;
    let mut notice = vec![
        format!("{} ({})", e.libelle, e.instance_libelle),
        format!(
            "Scrutin du {}. Sièges titulaires à pourvoir : {}.",
            jj(e.date_scrutin),
            e.sieges_titulaires
        ),
    ];
    if e.urne {
        notice.push("À l'urne : présentez-vous au bureau de vote le jour du scrutin.".into());
    }
    if e.correspondance {
        notice.push("Par correspondance : glissez le bulletin, sans aucune marque, dans une première enveloppe vierge et cachetez-la.".into());
        notice.push("Placez-la dans une deuxième enveloppe portant au dos vos nom, prénom et signature, puis cachetez-la.".into());
        notice.push(format!(
            "Placez le tout dans l'enveloppe adressée à l'établissement : elle doit arriver au bureau de vote avant la clôture du {}.",
            jj(e.date_scrutin)
        ));
    }
    notice.push("Ne rayez et n'ajoutez aucun nom : le bulletin modifié est nul.".into());
    let recevables = || {
        d.listes
            .iter()
            .filter(|l| l.etat != "irrecevable" && l.etat != "retiree")
    };
    let bulletins = recevables()
        .map(|l| {
            let mut t = vec![
                format!("{} : scrutin du {}", e.libelle, jj(e.date_scrutin)),
                format!("Liste {} : {}", l.numero, l.libelle),
            ];
            t.extend(l.candidats.iter().map(|c| format!("{}. {}", c.rang, c.nom)));
            Bulletin {
                numero: l.numero,
                texte: t.join("\n"),
            }
        })
        .collect();
    let declarations = recevables()
        .flat_map(|l| {
            l.candidats.iter().filter(|c| c.accord_le.is_none()).map(move |c| {
                format!(
                    "DÉCLARATION DE CANDIDATURE\n{} ({})\nJe soussigné(e) {} accepte de figurer au rang {} de la liste « {} » pour le scrutin du {}.\n\nDate et signature :",
                    e.libelle,
                    e.instance_libelle,
                    c.nom,
                    c.rang,
                    l.libelle,
                    jj(e.date_scrutin)
                )
            })
        })
        .collect();
    MaterielVote {
        notice: notice.join("\n"),
        bulletins,
        declarations,
    }
}

async fn election_de_la_liste(
    conn: &mut PgConnection,
    etab: Uuid,
    liste: Uuid,
) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar(
        "SELECT election_id FROM ent_election_liste WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(liste)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(|| refus(RefusMetier::Invalide, "liste inconnue"))
}

impl PgEnt {
    /// Notice, bulletins et déclarations à imprimer.
    pub async fn election_materiel_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<MaterielVote, EntDbError> {
        let d = self
            .election_detail_for_actor(etab, acteur, role, id)
            .await?;
        Ok(rediger_materiel(&d))
    }

    /// Envoie la notice à chaque électeur qui a un compte, une seule fois. Rend le nombre de comptes prévenus.
    pub async fn election_materiel_envoyer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<u32, EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let notice = self
            .election_materiel_for_actor(etab, acteur, role, id)
            .await?
            .notice;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["candidatures_arretees"],
            "le matériel part une fois les candidatures arrêtées",
        )?;
        let (deja, titre): (bool, String) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_election_journal WHERE etablissement_id = $1 AND election_id = $2 AND nature = 'materiel'),
                    libelle FROM ent_election WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(refus(
                RefusMetier::Conflit,
                "le matériel a déjà été envoyé ; utilisez le rappel",
            ));
        }
        let ids = comptes_des_electeurs(&mut tx, etab, id).await?;
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "instances.materiel_vote",
                titre: &titre,
                corps: &notice,
                eleve_id: None,
                objet_id: id,
                cle: format!("instances.materiel_vote:{id}"),
            },
            &ids,
        )
        .await?;
        consigner(
            &mut tx,
            etab,
            id,
            "materiel",
            &format!("Notice envoyée à {} compte(s).", ids.len()),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ids.len() as u32)
    }

    /// Enregistre l'accord signé sur papier d'un candidat.
    pub async fn election_accord_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        liste_id: Uuid,
        personne_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let election = election_de_la_liste(&mut tx, etab, liste_id).await?;
        let e = verrouiller(&mut tx, etab, election).await?;
        exiger(
            &e,
            &["liste_figee", "candidatures_arretees"],
            "les candidatures ne sont plus modifiables",
        )?;
        let n = sqlx::query(
            "UPDATE ent_election_candidat SET accord_le = COALESCE(accord_le, now()), accord_mode = COALESCE(accord_mode, 'papier')
              WHERE etablissement_id = $1 AND liste_id = $2 AND personne_id = $3",
        )
        .bind(etab)
        .bind(liste_id)
        .bind(personne_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Invalide,
                "cette personne n'est pas sur la liste",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le candidat accepte lui-même sa candidature, depuis son compte (ou le compte de l'élève).
    pub async fn election_accepter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["liste_figee", "candidatures_arretees"],
            "les candidatures ne sont plus modifiables",
        )?;
        let n = sqlx::query(
            "UPDATE ent_election_candidat c SET accord_le = now(), accord_mode = 'en_ligne'
               FROM ent_personne p
              WHERE c.etablissement_id = $1 AND c.election_id = $2 AND c.accord_le IS NULL
                AND p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
                AND (p.user_id = $3 OR p.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $3))",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "aucune candidature à votre nom n'attend votre accord",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Remplace un candidat d'une liste, au même rang, jusqu'à 8 jours francs avant le scrutin.
    #[allow(clippy::too_many_arguments)]
    pub async fn election_remplacer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        liste_id: Uuid,
        sortant: Uuid,
        entrant: Uuid,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let election = election_de_la_liste(&mut tx, etab, liste_id).await?;
        let e = verrouiller(&mut tx, etab, election).await?;
        exiger(
            &e,
            &["liste_figee", "candidatures_arretees"],
            "les candidatures ne sont plus modifiables",
        )?;
        let (date,): (NaiveDate,) = sqlx::query_as(
            "SELECT date_scrutin FROM ent_election WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(election)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if (date - domain_eleve::horloge::jour_paris()).num_days() <= DELAI_REMPLACEMENT {
            return Err(refus(
                RefusMetier::Conflit,
                "un candidat se remplace au plus tard 8 jours francs avant le scrutin",
            ));
        }
        let (electeur, pris): (bool, bool) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2 AND personne_id = $3 AND retire_le IS NULL),
                    EXISTS (SELECT 1 FROM ent_election_candidat c JOIN ent_election_liste l ON l.etablissement_id = c.etablissement_id AND l.id = c.liste_id
                             WHERE c.etablissement_id = $1 AND c.election_id = $2 AND c.personne_id = $3 AND (l.etat IN ('deposee', 'recevable') OR l.id = $4))",
        )
        .bind(etab)
        .bind(election)
        .bind(entrant)
        .bind(liste_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !electeur {
            return Err(refus(
                RefusMetier::Invalide,
                "chaque candidat doit figurer sur la liste électorale",
            ));
        }
        if pris {
            return Err(refus(
                RefusMetier::Conflit,
                "cette personne est déjà candidate",
            ));
        }
        let ancien: Option<(String, i16)> = sqlx::query_as(
            "SELECT btrim(p.nom || ' ' || COALESCE(p.prenom, '')), c.rang FROM ent_election_candidat c
               JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
              WHERE c.etablissement_id = $1 AND c.liste_id = $2 AND c.personne_id = $3",
        )
        .bind(etab)
        .bind(liste_id)
        .bind(sortant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((nom_sortant, rang)) = ancien else {
            return Err(refus(
                RefusMetier::Invalide,
                "cette personne n'est pas sur la liste",
            ));
        };
        sqlx::query("UPDATE ent_election_candidat SET personne_id = $4, accord_le = NULL, accord_mode = NULL WHERE etablissement_id = $1 AND liste_id = $2 AND personne_id = $3")
            .bind(etab)
            .bind(liste_id)
            .bind(sortant)
            .bind(entrant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        consigner(
            &mut tx,
            etab,
            election,
            "remplacement",
            &format!("Candidat remplacé au rang {rang} : {nom_sortant}."),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Trace la remise des plis de vote aux élèves d'une classe, pour les familles.
    pub async fn election_plis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        classe: &str,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if !texte_ligne(classe, 1, 80) {
            return Err(refus(RefusMetier::Invalide, "classe : 1 à 80 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["candidatures_arretees"],
            "les plis se remettent une fois les candidatures arrêtées",
        )?;
        consigner(
            &mut tx,
            etab,
            id,
            "plis",
            &format!("Plis de vote remis aux élèves : {}.", classe.trim()),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Déclare le dépôt des résultats auprès de l'autorité académique (application nationale), après la proclamation.
    pub async fn election_depot_resultats_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        date: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.ele_exiger(etab, acteur, role, Action::ElectionsOrganiser)
            .await?;
        if date > domain_eleve::horloge::jour_paris() {
            return Err(refus(
                RefusMetier::Invalide,
                "la date du dépôt ne peut pas être à venir",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = verrouiller(&mut tx, etab, id).await?;
        exiger(
            &e,
            &["proclamee"],
            "les résultats se déposent après la proclamation",
        )?;
        consigner(
            &mut tx,
            etab,
            id,
            "depot",
            &format!("Résultats déposés le {}.", jj(date)),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
