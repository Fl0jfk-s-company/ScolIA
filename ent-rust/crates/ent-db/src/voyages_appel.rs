//! Socle 42, lot V3a (migration 732) : appel de départ et constat du retour (conception §15.2, VOY-128, VOY-202, VOY-129,
//! VOY-207, R-SV24, R-SV31).
//!
//! - **Appel de départ** : sortie `prete` → `en_cours`. Chaque participant `pret` présent devient `parti`, chaque `pret` non
//!   présent `absent_depart` (il n'est plus « en sortie » : le cœur le voit absent de ses séances maintenues). Un élève présent
//!   au car mais non `pret` n'est **jamais** embarqué en silence : il est rendu dans `non_prets_presents` (décision du responsable).
//! - **Retour** : sortie `en_cours` → `rentree` seulement quand **chaque participant parti** est `remis` ou `parti_seul_autorise`
//!   (R-SV31). Un constat partiel garde la sortie en cours et rend les `restants`. `rentre` = revenu, pas encore remis.
//! - Rien n'est envoyé aux familles (R-SV3) ; l'attendu de l'internat suit (`internat_resynchroniser`) ; les traces portent des
//!   nombres et des identifiants, jamais un nom.
//! - **Limite assumée** : le contrôle de l'autorisation de « parti seul » relève du socle 14 ; en attendant, ce mode exige le
//!   droit de validation (direction).

use chrono::Utc;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_argent_v3::internat_resynchroniser;
use crate::voyages_repo::{
    charger_avec_acces, fait_participant_a, interdit, journaliser, refus, tx, Fait,
};

#[derive(Debug, Clone, Deserialize)]
pub struct AppelDepartSaisie {
    /// Participants (`participant_id`) présents au départ.
    pub presents: Vec<Uuid>,
    /// Les trousses des présents non cochées « emportées » bloquent l'appel (VOY-191) ; `true` l'assume, avec trace au journal.
    #[serde(default)]
    pub trousses_absentes_confirmees: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatDepart {
    pub attendus: i32,
    pub partis: i32,
    pub absents: i32,
    /// Présents au car mais pas `pret` (exigence manquante, bloqué…) : laissés tels quels, à décider par le responsable.
    pub non_prets_presents: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RemiseSaisie {
    pub participant_id: Uuid,
    /// `rentre`, `remis` ou `parti_seul_autorise`.
    pub etat: String,
    /// La personne à qui l'élève est remis : obligatoire pour `remis` (contrôlée par la porte unique de l'internat, socle 4).
    #[serde(default)]
    pub personne_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResultatRetour {
    pub constates: i32,
    /// Participants encore `parti` ou `rentre` (ni remis, ni partis seuls) : la sortie reste en cours tant qu'il y en a.
    pub restants: Vec<Uuid>,
    pub terminee: bool,
}

async fn peut_appeler(acces: &crate::voyages_repo::Acces) -> bool {
    acces.porteur
        || acces.encadrant
        || acces.a(Action::VoyagesValider)
        || acces.a(Action::VoyagesParticipants)
}

impl PgEnt {
    /// VOY-202 / VOY-128 : appel de départ.
    pub async fn voyage_appel_depart(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: AppelDepartSaisie,
    ) -> Result<ResultatDepart, EntDbError> {
        if saisie.presents.len() > 2000 {
            return Err(invalide());
        }
        let maintenant = Utc::now();
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_appeler(&acces).await {
            return Err(interdit());
        }
        if s.etat != "prete" {
            return Err(refus(
                RefusMetier::Conflit,
                "L'appel de départ se fait sur une sortie prête.",
            ));
        }
        // La destination ou la déclaration ont pu changer depuis que la sortie est « prête » : on revérifie ici
        // les gardes de l'étranger (R-SV10) et du conseil d'administration avant de laisser partir un groupe.
        crate::voyages_ariane::exiger_declaration(&mut t, a, &s).await?;
        crate::voyages_deliberation::exiger_executoire(&mut t, a, &s).await?;
        crate::voyages_exigences_repo::actualiser(&mut t, a.etablissement_id, Some(a.user_id), &s)
            .await?;
        let lignes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        // Un identifiant étranger à la sortie est une erreur de saisie, pas un oubli silencieux.
        if saisie
            .presents
            .iter()
            .any(|p| !lignes.iter().any(|(i, _)| i == p))
        {
            return Err(invalide());
        }
        // Sortie obligatoire sans image ni soins : aucune campagne possible, donc aucun élève n'est `pret`. Il part
        // dès qu'aucune exigence bloquante n'est en suspens. Une sortie **facultative** exige au contraire
        // l'autorisation : seul un élève `pret` (recalculé ci-dessus) part.
        let sans_blocage: Vec<Uuid> = sqlx::query_scalar(
            "SELECT sp.id FROM ent_sortie_participant sp
              WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND sp.etat = 'inscrit' AND $3 <> 'facultative'
                AND NOT EXISTS (SELECT 1 FROM ent_sortie_exigence x
                                 WHERE x.etablissement_id = sp.etablissement_id AND x.participant_id = sp.id
                                   AND x.bloquante AND x.etat NOT IN ('remplie', 'derogee', 'levee'))",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&s.nature)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let lignes: Vec<(Uuid, String)> = lignes
            .into_iter()
            .map(|(p, e)| {
                if sans_blocage.contains(&p) {
                    (p, "pret".to_string())
                } else {
                    (p, e)
                }
            })
            .collect();
        // VOY-191 : rappel bloquant, un nombre seulement (la santé reste au cercle de soins).
        let eleves_presents: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_sortie_participant
              WHERE etablissement_id = $1 AND sortie_id = $2 AND id = ANY ($3) AND etat IN ('pret', 'inscrit')
                AND (etat = 'pret' OR id = ANY ($4))",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&saisie.presents)
        .bind(&sans_blocage)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let trousses_manquantes =
            PgEnt::s7_trousses_non_emportees(&mut t, a.etablissement_id, id, &eleves_presents)
                .await?;
        if trousses_manquantes > 0 && !saisie.trousses_absentes_confirmees {
            return Err(refus(
                RefusMetier::Conflit,
                "Des trousses des élèves présents ne sont pas cochées « emportées » : cochez-les, ou confirmez le départ sans elles.",
            ));
        }
        let (mut partis, mut absents) = (0, 0);
        let mut non_prets_presents = Vec::new();
        for (pid, etat) in &lignes {
            let present = saisie.presents.contains(pid);
            let apres = match (etat.as_str(), present) {
                ("pret", true) => "parti",
                ("pret", false) => "absent_depart",
                (_, true) => {
                    non_prets_presents.push(*pid);
                    continue;
                }
                _ => continue,
            };
            sqlx::query(
                "UPDATE ent_sortie_participant SET etat = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(pid)
            .bind(apres)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            fait_participant_a(
                &mut t,
                a,
                *pid,
                "etat",
                Some(etat),
                apres,
                None,
                None,
                maintenant,
            )
            .await?;
            if apres == "parti" {
                partis += 1;
            } else {
                absents += 1;
            }
        }
        if partis == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Personne n'est prêt à partir : le départ ne peut pas être enregistré.",
            ));
        }
        let attendus = partis + absents;
        sqlx::query(
            "INSERT INTO ent_sortie_appel (id, etablissement_id, sortie_id, type, fait_le, fait_par_user_id, attendus, presents, absents)
             VALUES ($1,$2,$3,'depart',$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(maintenant)
        .bind(a.user_id)
        .bind(attendus)
        .bind(partis)
        .bind(absents)
        .execute(&mut *t)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.is_unique_violation() => conflit(),
            e => db(e),
        })?;
        sqlx::query("UPDATE ent_sortie SET etat = 'en_cours', modifie_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        internat_resynchroniser(&mut t, a, id, maintenant).await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                action: "appel_depart",
                etat_avant: Some("prete"),
                etat_apres: Some("en_cours"),
                champ: None,
                avant: None,
                apres: Some(if trousses_manquantes > 0 {
                    format!("{partis} partis, {absents} absents, {trousses_manquantes} trousse(s) non emportée(s) confirmée(s)")
                } else {
                    format!("{partis} partis, {absents} absents")
                }),
                motif: None,
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(ResultatDepart {
            attendus,
            partis,
            absents,
            non_prets_presents,
        })
    }

    /// VOY-129 / VOY-207 : constat du retour et remise, par lots. La sortie passe `rentree` quand plus personne n'est à remettre.
    pub async fn voyage_retour(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        remises: Vec<RemiseSaisie>,
    ) -> Result<ResultatRetour, EntDbError> {
        if remises.is_empty() || remises.len() > 2000 {
            return Err(invalide());
        }
        if remises
            .iter()
            .any(|r| !matches!(r.etat.as_str(), "rentre" | "remis" | "parti_seul_autorise"))
        {
            return Err(invalide());
        }
        // `remis` désigne qui reçoit l'élève ; les autres états n'en désignent personne.
        if remises
            .iter()
            .any(|r| (r.etat == "remis") != r.personne_id.is_some())
        {
            return Err(invalide());
        }
        let maintenant = Utc::now();
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_appeler(&acces).await {
            return Err(interdit());
        }
        if remises.iter().any(|r| r.etat == "parti_seul_autorise")
            && !acces.a(Action::VoyagesValider)
        {
            return Err(interdit());
        }
        if s.etat != "en_cours" {
            return Err(refus(
                RefusMetier::Conflit,
                "Le retour se constate sur une sortie en cours.",
            ));
        }
        let lignes: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
            "SELECT id, etat, eleve_id FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        // Sur la transaction en cours : un second emprunt du pool bloquerait sous charge.
        let (jour,): (chrono::NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
            .bind(a.etablissement_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        let mut constates = 0;
        for r in &remises {
            let Some((_, etat, eleve_id)) = lignes.iter().find(|(i, _, _)| *i == r.participant_id)
            else {
                return Err(invalide());
            };
            // Seul un participant parti (ou rentré, pas encore remis) se constate ; rejouer un état déjà posé ne fait rien.
            if etat == &r.etat {
                continue;
            }
            let transition_ok = matches!(
                (etat.as_str(), r.etat.as_str()),
                ("parti", _) | ("rentre", "remis" | "parti_seul_autorise")
            );
            if !transition_ok {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Ce participant n'est pas parti : il ne se remet pas.",
                ));
            }
            if matches!(r.etat.as_str(), "remis" | "parti_seul_autorise") {
                // La remise passe par la porte unique de l'internat (titulaire, personne autorisée, tiers autorisé ; interdiction prioritaire).
                if let Some(personne) = r.personne_id {
                    if !crate::internat_sorties::personne_peut_prendre_l_eleve_tx(
                        &mut t,
                        a.etablissement_id,
                        *eleve_id,
                        personne,
                        jour,
                    )
                    .await?
                    {
                        return Err(refus(
                            RefusMetier::Conflit,
                            "Cette personne n'est pas autorisée à reprendre l'élève : la remise est refusée.",
                        ));
                    }
                }
                sqlx::query(
                    "INSERT INTO ent_sortie_remise (id, etablissement_id, participant_id, mode, personne_id, jour, fait_par_user_id)
                     VALUES ($1,$2,$3,$4,$5,$6,$7)",
                )
                .bind(Uuid::new_v4())
                .bind(a.etablissement_id)
                .bind(r.participant_id)
                .bind(&r.etat)
                .bind(r.personne_id)
                .bind(jour)
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            }
            sqlx::query(
                "UPDATE ent_sortie_participant SET etat = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(r.participant_id)
            .bind(&r.etat)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            fait_participant_a(
                &mut t,
                a,
                r.participant_id,
                "etat",
                Some(etat),
                &r.etat,
                None,
                None,
                maintenant,
            )
            .await?;
            constates += 1;
        }
        let restants: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_sortie_participant
              WHERE etablissement_id = $1 AND sortie_id = $2 AND etat IN ('parti', 'rentre') ORDER BY id",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let terminee = restants.is_empty();
        if terminee {
            let (partis, absents): (i64, i64) = sqlx::query_as(
                "SELECT count(*) FILTER (WHERE etat IN ('rentre', 'remis', 'parti_seul_autorise')),
                        count(*) FILTER (WHERE etat = 'absent_depart')
                   FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_sortie_appel (id, etablissement_id, sortie_id, type, fait_le, fait_par_user_id, attendus, presents, absents)
                 VALUES ($1,$2,$3,'retour',$4,$5,$6,$7,0)",
            )
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(id)
            .bind(maintenant)
            .bind(a.user_id)
            .bind((partis + absents) as i32)
            .bind(partis as i32)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE ent_sortie SET etat = 'rentree', modifie_le = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(a.etablissement_id)
                .bind(id)
                .bind(maintenant)
                .execute(&mut *t)
                .await
                .map_err(db)?;
            internat_resynchroniser(&mut t, a, id, maintenant).await?;
            journaliser(
                &mut t,
                a,
                id,
                Fait {
                    action: "retour_constate",
                    etat_avant: Some("en_cours"),
                    etat_apres: Some("rentree"),
                    champ: None,
                    avant: None,
                    apres: Some(format!("{partis} participants rentrés")),
                    motif: None,
                },
            )
            .await?;
        }
        t.commit().await.map_err(db)?;
        Ok(ResultatRetour {
            constates,
            restants,
            terminee,
        })
    }
}

impl PgEnt {
    /// Personnes autorisées à reprendre un participant au retour : réservé à qui fait l'appel de la sortie (le
    /// porteur n'a pas le droit de l'accueil). La liste des personnes interdites n'est pas rendue.
    pub async fn voyage_personnes_autorisees(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        participant: Uuid,
    ) -> Result<ent_types::accueil::PersonnesAutoriseesDto, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_appeler(&acces).await {
            return Err(interdit());
        }
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_sortie_participant
              WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3 AND etat IN ('parti', 'rentre')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(participant)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(crate::ref_commun::introuvable)?;
        t.commit().await.map_err(db)?;
        let mut p = self
            .personnes_autorisees_sans_droit(
                a.etablissement_id,
                a.user_id,
                a.role,
                eleve,
                Utc::now(),
            )
            .await?;
        p.interdites.clear();
        Ok(p)
    }
}
