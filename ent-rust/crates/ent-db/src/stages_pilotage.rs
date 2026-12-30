//! Socle 39 (stages), lot ST11 : **pilotage** (`39_STAGES.md` §19 : STG-118, 144, 151, 152, 157, 300, 302, 327).
//!
//! * Tableau par classe et période (attendus, trouvés, signés, visites, évaluations, attestations en retard) et
//!   liste des élèves sans stage : lecture des stages à l'établissement. Un élève protégé n'y figure pas.
//! * Export CSV : `stages.preparer` ou `stages.parametrer`, cellules protégées des formules, tracé.
//! * Organismes : historique d'accueil et relance « accueillerez-vous encore ? » (`stages.organismes.gerer`).
//!   Aucun service externe ni publication vers un autre établissement.
//! * Journal de recherche : privé à l'élève, à ses responsables en droit et à l'équipe (référent, gestion des stages).

use chrono::{Duration, NaiveDate};
use domain_eleve::csv_travail::cellule_csv;
use ent_auth::Action;
use ent_types::stages_pilotage::*;
use sqlx::Row;
use std::collections::BTreeMap;
use uuid::Uuid;

use crate::documents::CONVENTION_STAGE;
use crate::documents_natures::{titulaires_destinataires, vue_titulaires};
use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};

type R<T> = Result<T, EntDbError>;

/// Une visite prise au début ni faite ni prévue passé ce délai est en retard (comme le lot ST4).
const DELAI_CONTACT_DEBUT: i64 = 7;
/// Une attestation non signée ce nombre de jours après la fin est en retard (première relance, S-3916).
const DELAI_ATTESTATION: i64 = 3;
/// Pas de nouvelle sollicitation d'un organisme resté sans réponse avant ce délai.
const DELAI_SOLLICITATION: i64 = 14;
const MAX_DEMARCHES: i64 = 200;

const MOYENS: [&str; 5] = ["courriel", "telephone", "visite", "courrier", "autre"];
const RESULTATS: [&str; 5] = [
    "en_attente",
    "entretien",
    "acceptee",
    "refusee",
    "sans_reponse",
];
const REPONSES: [&str; 3] = ["oui", "non", "peut_etre"];

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

fn invalide(message: &'static str) -> EntDbError {
    refus(RefusMetier::Invalide, message)
}

fn borne(s: Option<&str>, max: usize, message: &'static str) -> R<Option<String>> {
    let s = s.map(str::trim).filter(|s| !s.is_empty());
    if s.is_some_and(|s| s.chars().count() > max) {
        return Err(invalide(message));
    }
    Ok(s.map(str::to_string))
}

/// Un élève attendu dans une période (ou porteur d'un dossier), avec l'avancement de son stage.
struct Ligne {
    periode_id: Option<Uuid>,
    periode: Option<String>,
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    classe: Option<String>,
    etat: Option<String>,
    organisme: Option<String>,
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    avec_referent: bool,
    trouve: bool,
    signe: bool,
    visite_faite: bool,
    visite_retard: bool,
    evaluee: bool,
    attestee: bool,
    attestation_retard: bool,
    demarches: i64,
    derniere_demarche: Option<NaiveDate>,
}

fn agreger(lignes: &[Ligne]) -> PilotageStagesDto {
    let mut t: BTreeMap<(Option<String>, Option<Uuid>, Option<String>), LignePilotageDto> =
        BTreeMap::new();
    let mut sans_stage = Vec::new();
    for l in lignes {
        let x = t
            .entry((l.periode.clone(), l.periode_id, l.classe.clone()))
            .or_insert_with(|| LignePilotageDto {
                periode_id: l.periode_id,
                periode: l.periode.clone(),
                classe: l.classe.clone(),
                attendus: 0,
                trouves: 0,
                signes: 0,
                visites_faites: 0,
                visites_en_retard: 0,
                evaluations: 0,
                attestations: 0,
                attestations_en_retard: 0,
            });
        x.attendus += 1;
        x.trouves += u32::from(l.trouve);
        x.signes += u32::from(l.signe);
        x.visites_faites += u32::from(l.visite_faite);
        x.visites_en_retard += u32::from(l.visite_retard);
        x.evaluations += u32::from(l.evaluee);
        x.attestations += u32::from(l.attestee);
        x.attestations_en_retard += u32::from(l.attestation_retard);
        if !l.trouve {
            sans_stage.push(EleveSansStageDto {
                eleve_id: l.eleve_id,
                eleve: format!("{} {}", l.prenom, l.nom),
                classe: l.classe.clone(),
                periode: l.periode.clone(),
                demarches: u32::try_from(l.demarches).unwrap_or(0),
                derniere_demarche: l.derniere_demarche,
                avec_referent: l.avec_referent,
            });
        }
    }
    PilotageStagesDto {
        lignes: t.into_values().collect(),
        sans_stage,
    }
}

impl PgEnt {
    async fn exiger_pilotage(&self, a: &Acteur<'_>) -> R<()> {
        if self
            .peut_lire_stages_etablissement(a.etablissement_id, a.user_id, a.role)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn lignes_pilotage(&self, a: &Acteur<'_>, f: &FiltrePilotageStages) -> R<Vec<Ligne>> {
        let etab = a.etablissement_id;
        let classe = f.classe.as_deref().map(str::trim).filter(|c| !c.is_empty());
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        // Sans période choisie : l'année écoulée et ce qui vient.
        let l = sqlx::query(
            "WITH cibles AS (
                SELECT p.id AS periode_id, e.id AS eleve_id
                  FROM ent_stage_periode p
                  JOIN ent_stage_periode_public pb ON pb.etablissement_id = p.etablissement_id AND pb.periode_id = p.id
                  JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.fusionne_dans IS NULL
                   AND (e.date_sortie IS NULL OR e.date_sortie > p.du)
                   AND (e.id = pb.eleve_id OR EXISTS (
                        SELECT 1 FROM ent_affectation af
                         WHERE af.etablissement_id = p.etablissement_id AND af.eleve_id = e.id
                           AND (af.classe_id = pb.classe_id OR af.groupe_id = pb.groupe_id)
                           AND af.date_debut <= p.du AND (af.date_fin IS NULL OR af.date_fin >= p.du)))
                 WHERE p.etablissement_id = $1 AND p.etat <> 'prevue'
                   AND (($2::uuid IS NULL AND p.du > $3 - 365) OR p.id = $2)
                UNION
                SELECT s.periode_id, s.eleve_id FROM ent_stage s
                 WHERE s.etablissement_id = $1 AND s.etat <> 'annule'
                   AND (($2::uuid IS NULL AND (s.du IS NULL OR s.du > $3 - 365)) OR s.periode_id = $2)
             )
             SELECT c.periode_id, p.libelle AS periode, e.id AS eleve_id, e.nom, e.prenom, e.classe,
                    s.etat, o.raison_sociale AS organisme, s.du, s.au,
                    s.referent_personne_id IS NOT NULL AS avec_referent,
                    COALESCE(s.entreprise_id IS NOT NULL AND s.du IS NOT NULL AND s.etat NOT IN ('recherche', 'rompu'),
                             false) AS trouve,
                    x.signe,
                    EXISTS (SELECT 1 FROM ent_stage_visite v
                             WHERE v.etablissement_id = $1 AND v.stage_id = s.id AND v.statut = 'faite') AS visite_faite,
                    ((x.signe AND s.du < $4 AND NOT EXISTS (SELECT 1 FROM ent_stage_visite v
                             WHERE v.etablissement_id = $1 AND v.stage_id = s.id AND v.statut <> 'annulee'))
                     OR EXISTS (SELECT 1 FROM ent_stage_visite v
                             WHERE v.etablissement_id = $1 AND v.stage_id = s.id AND v.statut = 'prevue'
                               AND v.prevue_le < $3)) IS TRUE AS visite_retard,
                    EXISTS (SELECT 1 FROM ent_stage_evaluation ev
                             WHERE ev.etablissement_id = $1 AND ev.stage_id = s.id AND ev.etat = 'validee') AS evaluee,
                    x.attestee,
                    (x.signe AND NOT x.attestee AND s.au < $5) IS TRUE AS attestation_retard,
                    (SELECT count(*) FROM ent_stage_demarche d
                      WHERE d.etablissement_id = $1 AND d.eleve_id = e.id) AS demarches,
                    (SELECT max(d.contactee_le) FROM ent_stage_demarche d
                      WHERE d.etablissement_id = $1 AND d.eleve_id = e.id) AS derniere_demarche
               FROM cibles c
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = c.eleve_id
               LEFT JOIN ent_stage_periode p ON p.etablissement_id = $1 AND p.id = c.periode_id
               LEFT JOIN LATERAL (
                    SELECT st.id, st.etat, st.du, st.au, st.entreprise_id, st.referent_personne_id
                      FROM ent_stage st
                     WHERE st.etablissement_id = $1 AND st.eleve_id = c.eleve_id
                       AND st.periode_id IS NOT DISTINCT FROM c.periode_id AND st.etat <> 'annule'
                     ORDER BY (st.etat IN ('recherche', 'rompu')), st.du DESC NULLS LAST LIMIT 1) s ON true
               LEFT JOIN ent_entreprise o ON o.etablissement_id = $1 AND o.id = s.entreprise_id
               CROSS JOIN LATERAL (
                    -- Une convention signée ailleurs puis importée n'a pas de ligne ent_stage_convention.
                    SELECT (EXISTS (SELECT 1 FROM ent_stage_convention k
                                     WHERE k.etablissement_id = $1 AND k.stage_id = s.id AND k.etat = 'signee')
                              OR COALESCE(s.etat = ANY($7), false))
                             AND s.etat IS DISTINCT FROM 'rompu' AS signe,
                           EXISTS (SELECT 1 FROM ent_stage_attestation t
                                    WHERE t.etablissement_id = $1 AND t.stage_id = s.id AND t.etat = 'signee') AS attestee
               ) x
              WHERE ($6::text IS NULL OR e.classe = $6)
              ORDER BY e.classe NULLS LAST, e.nom, e.prenom, e.id
              LIMIT 5000",
        )
        .bind(etab)
        .bind(f.periode_id)
        .bind(jour)
        .bind(jour - Duration::days(DELAI_CONTACT_DEBUT))
        .bind(jour - Duration::days(DELAI_ATTESTATION))
        .bind(classe)
        .bind(crate::stages_suivi::ETATS_SUIVI.to_vec())
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let mut lignes: Vec<Ligne> = l
            .iter()
            .map(|r| Ligne {
                periode_id: r.get("periode_id"),
                periode: r.get("periode"),
                eleve_id: r.get("eleve_id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                classe: r.get("classe"),
                etat: r.get("etat"),
                organisme: r.get("organisme"),
                du: r.get("du"),
                au: r.get("au"),
                avec_referent: r.get("avec_referent"),
                trouve: r.get("trouve"),
                signe: r.get("signe"),
                visite_faite: r.get("visite_faite"),
                visite_retard: r.get("visite_retard"),
                evaluee: r.get("evaluee"),
                attestee: r.get("attestee"),
                attestation_retard: r.get("attestation_retard"),
                demarches: r.get("demarches"),
                derniere_demarche: r.get("derniere_demarche"),
            })
            .collect();
        self.retirer_eleves_caches(etab, a.user_id, a.role, &mut lignes, |l| l.eleve_id)
            .await?;
        Ok(lignes)
    }

    /// STG-151, STG-152, STG-302 : tableau de pilotage.
    pub async fn pilotage_stages_for_actor(
        &self,
        a: &Acteur<'_>,
        f: &FiltrePilotageStages,
    ) -> R<PilotageStagesDto> {
        self.exiger_pilotage(a).await?;
        Ok(agreger(&self.lignes_pilotage(a, f).await?))
    }

    /// STG-300 : une ligne par élève et par période, en CSV « de travail », tracé.
    pub async fn export_pilotage_stages_for_actor(
        &self,
        a: &Acteur<'_>,
        f: &FiltrePilotageStages,
    ) -> R<Vec<u8>> {
        let etab = a.etablissement_id;
        let permis = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?
            || self
                .a_action_etablissement(etab, a.user_id, a.role, Action::StagesParametrer)
                .await?;
        if !permis {
            return Err(EntDbError::Forbidden);
        }
        let lignes = self.lignes_pilotage(a, f).await?;
        let oui = |b: bool| if b { "oui" } else { "non" }.to_string();
        let jour = |d: Option<NaiveDate>| {
            d.map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_default()
        };
        let mut texte = String::from(
            "\u{FEFF}periode;classe;nom;prenom;etat;organisme;du;au;trouve;signe;visite;visite_en_retard;evaluation;attestation;attestation_en_retard\r\n",
        );
        for l in &lignes {
            let champs = [
                l.periode.clone().unwrap_or_default(),
                l.classe.clone().unwrap_or_default(),
                l.nom.clone(),
                l.prenom.clone(),
                l.etat.clone().unwrap_or_default(),
                l.organisme.clone().unwrap_or_default(),
                jour(l.du),
                jour(l.au),
                oui(l.trouve),
                oui(l.signe),
                oui(l.visite_faite),
                oui(l.visite_retard),
                oui(l.evaluee),
                oui(l.attestee),
                oui(l.attestation_retard),
            ];
            texte.push_str(&champs.map(|c| cellule_csv(&c)).join(";"));
            texte.push_str("\r\n");
        }
        let id = Uuid::new_v4();
        let n = i32::try_from(lignes.len()).unwrap_or(i32::MAX);
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_stage_export (id, etablissement_id, user_id, nature, lignes)
             VALUES ($1, $2, $3, 'pilotage', $4)",
        )
        .bind(id)
        .bind(etab)
        .bind(a.user_id)
        .bind(n)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            "stages.export",
            id,
            a.user_id,
            serde_json::json!({ "export_id": id, "lignes": n }),
        )
        .await?;
        fin(tx).await?;
        Ok(texte.into_bytes())
    }

    /// STG-118 : organismes qui ont accueilli, filtrables par début de code postal (les plus proches d'abord connus).
    pub async fn historique_organismes_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        code_postal: Option<&str>,
    ) -> R<Vec<HistoriqueOrganismeDto>> {
        self.exiger_pilotage(a).await?;
        let cp = code_postal.map(str::trim).filter(|c| {
            !c.is_empty() && c.len() <= 10 && c.chars().all(|x| x.is_ascii_alphanumeric())
        });
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT o.id, o.raison_sociale, o.code_postal, o.commune, o.etat,
                    count(s.id) AS accueils, count(DISTINCT s.eleve_id) AS eleves, max(s.du) AS dernier,
                    (SELECT round(avg((v.encadrement + v.securite + v.activites) / 3.0) * 10)::int
                       FROM ent_stage_accueil_eval v
                       JOIN ent_stage t ON t.etablissement_id = v.etablissement_id AND t.id = v.stage_id
                      WHERE v.etablissement_id = $1 AND t.entreprise_id = o.id) AS note,
                    q.envoyee_le, q.reponse, q.places
               FROM ent_entreprise o
               JOIN ent_stage s ON s.etablissement_id = o.etablissement_id AND s.entreprise_id = o.id
                AND s.etat IN ('signe', 'en_cours', 'interrompu', 'rompu', 'termine', 'evalue', 'clos')
               LEFT JOIN LATERAL (
                    SELECT envoyee_le, reponse, places FROM ent_stage_sollicitation so
                     WHERE so.etablissement_id = $1 AND so.entreprise_id = o.id
                     ORDER BY so.cree_le DESC LIMIT 1) q ON true
              WHERE o.etablissement_id = $1 AND ($2::text IS NULL OR o.code_postal LIKE $2 || '%')
              GROUP BY o.id, o.raison_sociale, o.code_postal, o.commune, o.etat, q.envoyee_le, q.reponse, q.places
              ORDER BY o.code_postal NULLS LAST, count(s.id) DESC, o.raison_sociale LIMIT 500",
        )
        .bind(etab)
        .bind(cp)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.iter()
            .map(|r| HistoriqueOrganismeDto {
                organisme_id: r.get("id"),
                organisme: r.get("raison_sociale"),
                code_postal: r.get("code_postal"),
                commune: r.get("commune"),
                etat: r.get("etat"),
                accueils: u32::try_from(r.get::<i64, _>("accueils")).unwrap_or(0),
                eleves: u32::try_from(r.get::<i64, _>("eleves")).unwrap_or(0),
                dernier_accueil: r.get("dernier"),
                accueil_dixiemes: r
                    .get::<Option<i32>, _>("note")
                    .and_then(|n| u32::try_from(n).ok()),
                derniere_sollicitation: r.get("envoyee_le"),
                derniere_reponse: r.get("reponse"),
                places: r
                    .get::<Option<i16>, _>("places")
                    .and_then(|n| u32::try_from(n).ok()),
            })
            .collect())
    }

    pub async fn sollicitations_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        organisme: Uuid,
    ) -> R<Vec<SollicitationDto>> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesOrganismesGerer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT s.id, btrim(COALESCE(c.prenom, '') || ' ' || c.nom) AS contact, s.envoyee_le, s.courriel_envoye,
                    s.reponse, s.places, s.note
               FROM ent_stage_sollicitation s
               JOIN ent_entreprise_contact c ON c.etablissement_id = s.etablissement_id AND c.id = s.contact_id
              WHERE s.etablissement_id = $1 AND s.entreprise_id = $2
              ORDER BY s.cree_le DESC LIMIT 50",
        )
        .bind(etab)
        .bind(organisme)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.iter()
            .map(|r| SollicitationDto {
                id: r.get("id"),
                contact: r.get("contact"),
                envoyee_le: r.get("envoyee_le"),
                courriel_envoye: r.get("courriel_envoye"),
                reponse: r.get("reponse"),
                places: r
                    .get::<Option<i16>, _>("places")
                    .and_then(|n| u32::try_from(n).ok()),
                note: r.get("note"),
            })
            .collect())
    }

    /// STG-144 : « accueillerez-vous encore ? », à un contact d'un organisme actif. Déclenché par un humain.
    /// Rend `true` si le courriel est parti.
    pub async fn solliciter_organisme_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        organisme: Uuid,
        b: SolliciterBody,
    ) -> R<bool> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesOrganismesGerer)
            .await?;
        let message = borne(
            b.message.as_deref(),
            1000,
            "le message est trop long (1 000 caractères au plus)",
        )?;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let o: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(organisme)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (etat,) = o.ok_or_else(introuvable)?;
        if etat != "actif" {
            return Err(refus(
                RefusMetier::Conflit,
                "seul un organisme actif peut être sollicité",
            ));
        }
        let c: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT email FROM ent_entreprise_contact
              WHERE etablissement_id = $1 AND id = $2 AND entreprise_id = $3 AND actif",
        )
        .bind(etab)
        .bind(b.contact_id)
        .bind(organisme)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let email = c
            .ok_or_else(introuvable)?
            .0
            .filter(|e| e.contains('@'))
            .ok_or_else(|| invalide("ce contact n'a pas d'adresse électronique"))?;
        let (recente,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_stage_sollicitation
                             WHERE etablissement_id = $1 AND entreprise_id = $2 AND reponse IS NULL AND envoyee_le > $3)",
        )
        .bind(etab)
        .bind(organisme)
        .bind(jour - Duration::days(DELAI_SOLLICITATION))
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if recente {
            return Err(refus(
                RefusMetier::Conflit,
                "cet organisme a été sollicité il y a moins de deux semaines et n'a pas encore répondu",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_sollicitation (id, etablissement_id, entreprise_id, contact_id, envoyee_le, envoyee_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(organisme)
        .bind(b.contact_id)
        .bind(jour)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            "stages.offre_sollicitee",
            organisme,
            a.user_id,
            serde_json::json!({ "organisme_id": organisme, "sollicitation_id": id }),
        )
        .await?;
        fin(tx).await?;
        let nom = self.nom_etablissement_document(etab).await?;
        let mut texte = format!(
            "Bonjour,\n\n{nom} vous remercie d'avoir accueilli des élèves en stage. Pourriez-vous en accueillir à nouveau \
             cette année, et combien ? Répondez simplement à ce message ou contactez l'établissement.\n"
        );
        if let Some(m) = message {
            texte.push('\n');
            texte.push_str(&m);
            texte.push('\n');
        }
        texte.push_str("\nVos coordonnées sont conservées pour l'organisation des stages ; vous pouvez demander leur retrait.\n");
        let envoye = self
            .courriel(
                &email,
                "Stages : accueillerez-vous des élèves cette année ?",
                texte,
                vec![],
            )
            .await;
        if envoye {
            let mut tx = tenant(self.pool(), etab).await?;
            sqlx::query(
                "UPDATE ent_stage_sollicitation SET courriel_envoye = true, modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            fin(tx).await?;
        }
        Ok(envoye)
    }

    pub async fn repondre_sollicitation_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        sollicitation: Uuid,
        b: ReponseSollicitationBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesOrganismesGerer)
            .await?;
        if !REPONSES.contains(&b.reponse.as_str()) || b.places.is_some_and(|p| p > 200) {
            return Err(invalide(
                "réponse inconnue ou nombre de places hors limites",
            ));
        }
        let note = borne(b.note.as_deref(), 500, "la note est trop longue")?;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_sollicitation SET reponse = $3, places = $4, note = $5, reponse_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(sollicitation)
        .bind(&b.reponse)
        .bind(b.places.and_then(|p| i16::try_from(p).ok()))
        .bind(note)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(introuvable());
        }
        fin(tx).await
    }

    // ───────────────────────── Journal de recherche (STG-157) ─────────────────────────

    /// Les élèves dont le compte connecté peut tenir le journal : lui-même, ou ses enfants en droit.
    pub async fn mes_eleves_recherche_stage_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> R<Vec<EleveRechercheDto>> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, e.prenom, e.nom FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
                AND (e.id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)
                  OR e.id IN (SELECT l.eleve_id FROM ent_eleve_lien_famille l
                                JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                               WHERE l.etablissement_id = $1 AND p.user_id = $2))
              ORDER BY e.nom, e.prenom LIMIT 50",
        )
        .bind(etab)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let mut sortie = Vec::new();
        for (id, prenom, nom) in l {
            // Droit du jour relu (lien suspendu, interdiction).
            if self.auteur_recherche(a, id).await?.is_some() {
                sortie.push(EleveRechercheDto {
                    eleve_id: id,
                    eleve: format!("{prenom} {nom}"),
                });
            }
        }
        Ok(sortie)
    }

    /// `eleve`, `responsable`, ou `None` si le compte n'est ni l'élève ni un responsable en droit.
    pub(crate) async fn auteur_recherche(
        &self,
        a: &Acteur<'_>,
        eleve: Uuid,
    ) -> R<Option<&'static str>> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let (soi,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)",
        )
        .bind(etab)
        .bind(a.user_id)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if soi {
            fin(tx).await?;
            return Ok(Some("eleve"));
        }
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let titulaires = titulaires_destinataires(
            &mut tx,
            etab,
            eleve,
            jour,
            vue_titulaires(CONVENTION_STAGE.code, None),
        )
        .await?;
        fin(tx).await?;
        Ok(
            (moi.is_some() && titulaires.iter().any(|t| t.personne_id == moi))
                .then_some("responsable"),
        )
    }

    /// Qui écrit dans le journal de cet élève : l'élève, un responsable, ou l'équipe (référent, gestion des stages).
    async fn acces_recherche(&self, a: &Acteur<'_>, eleve: Uuid) -> R<Option<&'static str>> {
        if let Some(qui) = self.auteur_recherche(a, eleve).await? {
            return Ok(Some(qui));
        }
        let etab = a.etablissement_id;
        let preparer = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        let lecteur = self
            .peut_lire_stages_etablissement(etab, a.user_id, a.role)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        let (referent,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_stage
                             WHERE etablissement_id = $1 AND eleve_id = $2 AND referent_personne_id = $3
                               AND etat NOT IN ('annule', 'clos'))",
        )
        .bind(etab)
        .bind(eleve)
        .bind(moi)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if !(preparer || lecteur || referent) {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
            .await?;
        fin(tx).await?;
        Ok((preparer || referent).then_some("equipe"))
    }

    pub async fn journal_recherche_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        eleve: Uuid,
    ) -> R<JournalRechercheDto> {
        let qui = self.acces_recherche(a, eleve).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT id, entreprise, contactee_le, moyen, resultat, note, auteur FROM ent_stage_demarche
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY contactee_le DESC, cree_le DESC LIMIT 200",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(JournalRechercheDto {
            demarches: l
                .iter()
                .map(|r| DemarcheDto {
                    id: r.get("id"),
                    entreprise: r.get("entreprise"),
                    contactee_le: r.get("contactee_le"),
                    moyen: r.get("moyen"),
                    resultat: r.get("resultat"),
                    note: r.get("note"),
                    auteur: r.get("auteur"),
                })
                .collect(),
            peut_noter: qui.is_some(),
        })
    }

    pub async fn noter_demarche_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        eleve: Uuid,
        b: NoterDemarcheBody,
    ) -> R<Uuid> {
        let qui = self
            .acces_recherche(a, eleve)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        let entreprise = borne(Some(&b.entreprise), 200, "le nom est trop long")?
            .ok_or_else(|| invalide("indiquez l'entreprise contactée"))?;
        if !MOYENS.contains(&b.moyen.as_str()) || !RESULTATS.contains(&b.resultat.as_str()) {
            return Err(invalide("moyen ou résultat inconnu"));
        }
        let note = borne(
            b.note.as_deref(),
            500,
            "la note est trop longue (500 caractères au plus)",
        )?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if b.contactee_le > jour {
            return Err(invalide("une démarche se note une fois faite"));
        }
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_stage_demarche WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if n >= MAX_DEMARCHES {
            return Err(refus(RefusMetier::Conflit, "le journal est plein"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_demarche
                (id, etablissement_id, eleve_id, entreprise, contactee_le, moyen, resultat, note, auteur, auteur_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(entreprise)
        .bind(b.contactee_le)
        .bind(&b.moyen)
        .bind(&b.resultat)
        .bind(note)
        .bind(qui)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(id)
    }

    /// La réponse reçue plus tard.
    pub async fn resultat_demarche_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        eleve: Uuid,
        demarche: Uuid,
        b: ResultatDemarcheBody,
    ) -> R<()> {
        let qui = self.acces_recherche(a, eleve).await?;
        if qui.is_none() {
            return Err(EntDbError::Forbidden);
        }
        if !RESULTATS.contains(&b.resultat.as_str()) {
            return Err(invalide("résultat inconnu"));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_demarche SET resultat = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND eleve_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(demarche)
        .bind(&b.resultat)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(introuvable());
        }
        fin(tx).await
    }
}

impl PgEnt {
    /// STG-126, STG-129 (lot ST7) : cours des classes d'une période, sur ses dates ou sur des dates à simuler.
    /// Lecture de l'emploi du temps publié, rien n'est modifié. Classes, groupes et élèves nommés comptent : un cours n'est
    /// libéré que si tout son public est concerné.
    pub async fn impact_edt_stages_for_actor(
        &self,
        a: &Acteur<'_>,
        f: &FiltreImpactEdtStages,
    ) -> R<ImpactEdtStagesDto> {
        self.exiger_pilotage(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let periode: Option<(NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT du, au FROM ent_stage_periode WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(f.periode_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(crate::ref_commun::db)?;
        let (du, au) = periode.ok_or_else(introuvable)?;
        let (du, au) = (f.du.unwrap_or(du), f.au.unwrap_or(au));
        if au < du || au - du > Duration::days(200) {
            return Err(EntDbError::SaisieInvalide("dates de la période"));
        }
        // Les élèves de la période (classes, groupes, élèves nommés), puis le public de chaque cours : un cours
        // n'est libéré que si tout son public est en stage.
        let lignes: Vec<(String, Uuid, i64, bool, bool)> = sqlx::query_as(
            "WITH concernes AS (
                SELECT DISTINCT e.id FROM ent_stage_periode_public pb
                  JOIN ent_eleve e ON e.etablissement_id = pb.etablissement_id AND e.fusionne_dans IS NULL
                   AND (e.id = pb.eleve_id OR EXISTS (
                        SELECT 1 FROM ent_affectation af
                         WHERE af.etablissement_id = pb.etablissement_id AND af.eleve_id = e.id
                           AND (af.classe_id = pb.classe_id OR af.groupe_id = pb.groupe_id)
                           AND af.date_debut <= $3 AND (af.date_fin IS NULL OR af.date_fin >= $3)))
                 WHERE pb.etablissement_id = $1 AND pb.periode_id = $2
             ),
             seances AS (
                SELECT s.* FROM ent_edt_seance s
                 WHERE s.etablissement_id = $1 AND s.jour BETWEEN $3 AND $4
                   AND s.etat IN ('prevue', 'modifiee', 'ajoutee')
             ),
             cours AS (
                SELECT k.cours_id, k.classe_id,
                       count(p.eleve_id) FILTER (WHERE p.eleve_id IN (SELECT id FROM concernes)) AS dedans,
                       count(p.eleve_id) AS total,
                       -- Cours de classe entière dont la classe est dans la période : libéré d'office.
                       NOT EXISTS (SELECT 1 FROM ent_cours g WHERE g.etablissement_id = $1 AND g.id = k.cours_id
                                      AND g.groupe_id IS NOT NULL)
                       AND EXISTS (SELECT 1 FROM ent_stage_periode_public pc WHERE pc.etablissement_id = $1
                                      AND pc.periode_id = $2 AND pc.classe_id = k.classe_id) AS entiere
                  FROM (SELECT DISTINCT cours_id, classe_id FROM seances) k
                  LEFT JOIN LATERAL (
                        SELECT x.eleve_id FROM ent_public_cours_jour($1, $3, k.cours_id) x WHERE k.cours_id IS NOT NULL
                        UNION
                        SELECT f.eleve_id FROM ent_affectation f
                         WHERE k.cours_id IS NULL AND f.etablissement_id = $1 AND f.classe_id = k.classe_id
                           AND f.date_debut <= $3 AND (f.date_fin IS NULL OR f.date_fin >= $3)) p ON true
                 GROUP BY k.cours_id, k.classe_id
             )
             SELECT s.classe, coalesce(s.remplacant_user_id, s.prof_user_id),
                    (EXTRACT(EPOCH FROM (s.heure_fin - s.heure_debut)) / 60)::bigint,
                    EXISTS (SELECT 1 FROM ent_edt_seance_lieu l
                             WHERE l.etablissement_id = s.etablissement_id AND l.seance_id = s.id),
                    c.entiere OR (c.total > 0 AND c.dedans = c.total)
               FROM seances s
               JOIN cours c ON c.cours_id IS NOT DISTINCT FROM s.cours_id AND c.classe_id IS NOT DISTINCT FROM s.classe_id
              WHERE c.entiere OR c.dedans > 0",
        )
        .bind(etab)
        .bind(f.periode_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(crate::ref_commun::db)?;
        fin(tx).await?;
        let mut ids: Vec<Uuid> = lignes.iter().map(|l| l.1).collect();
        ids.sort_unstable();
        ids.dedup();
        let noms = self.noms_publics(etab, &ids).await?;
        let mut classes: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        let mut intervenants: BTreeMap<(String, Uuid), (u32, u32)> = BTreeMap::new();
        let mut seances_avec_salle = 0;
        let mut seances_effectif_reduit = 0;
        for (classe, prof, minutes, salle, libere) in lignes {
            if !libere {
                seances_effectif_reduit += 1;
                continue;
            }
            let minutes = u32::try_from(minutes).unwrap_or(0);
            let nom = noms.get(&prof).cloned().unwrap_or_default();
            for c in [
                classes.entry(classe).or_default(),
                intervenants.entry((nom, prof)).or_default(),
            ] {
                c.0 += 1;
                c.1 += minutes;
            }
            seances_avec_salle += u32::from(salle);
        }
        let ligne = |libelle: String, (seances, minutes): (u32, u32)| LigneImpactEdtDto {
            libelle,
            seances,
            minutes,
        };
        Ok(ImpactEdtStagesDto {
            du,
            au,
            classes: classes.into_iter().map(|(k, v)| ligne(k, v)).collect(),
            intervenants: intervenants
                .into_iter()
                .map(|((k, _), v)| ligne(k, v))
                .collect(),
            seances_avec_salle,
            seances_effectif_reduit,
        })
    }
}
