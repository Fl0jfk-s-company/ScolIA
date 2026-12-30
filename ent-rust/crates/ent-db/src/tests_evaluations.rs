//! Socle 2, lot S2-7 : une période complète de l'évaluation au bulletin, contre la
//! base locale de test (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.
//!
//! Chaque scénario part d'un établissement neuf (`seed_labo_cast`) et y crée sa propre
//! classe, ses matières, ses services, ses élèves et sa période de notes.

use super::*;
use crate::outbox::ConfigDistribution;
use crate::referentiel_repo::CreerService;
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::{today_utc, CreateEleve, CreerNotePeriode, DomainError};
use ent_types::evaluations::*;
use ent_types::evaluations_v3::{
    code_statut, CelluleSaisieDto, CreerEvaluationV3Body, PublierV3Body, SaisieLotBody,
};
use uuid::Uuid;

/// Instant de TEST pour les gestes V3 qui en demandent un (la publication « maintenant » ne s'en sert que pour son
/// horodatage ; aucun scénario de ce fichier ne dépend de sa valeur). Les scénarios de ce fichier vivent dans l'année
/// COURANTE (les contrôles du professeur principal et du conseil lisent le jour de l'établissement) : le jour qu'ils
/// utilisent est celui de l'établissement, jamais un jour UTC.
pub(crate) fn maintenant_t() -> DateTime<Utc> {
    Utc::now()
}

/// Fenêtre d'une période de notes de test autour de `jour`, **sans jamais chevaucher la fin du premier trimestre du
/// jeu de labo** (20 décembre, `seed.rs`) : une période de notes qui déborde de ce trimestre est rattachée à une autre
/// période du référentiel que celle où tombent les devoirs du jour, et les moyennes disparaissent. L'ancienne
/// fenêtre `jour − 10 … jour + 30` franchissait le 20 décembre à partir du 21 novembre (règle 33 : le test dépendait
/// de la date à laquelle il tournait, pas du jour de la semaine). Avant le 20 décembre la fenêtre finit au plus tard
/// le 20 et commence au plus tôt le 2 septembre ; après, elle commence au plus tôt le 21.
pub(crate) fn fenetre_periode_note(
    annee_debut: NaiveDate,
    annee_fin: NaiveDate,
    jour: NaiveDate,
) -> (NaiveDate, NaiveDate) {
    use chrono::Datelike;
    let debut_t1 = domain_eleve::debut_annee_scolaire(jour);
    let fin_t1 = NaiveDate::from_ymd_opt(debut_t1.year(), 12, 20).expect("20 décembre");
    let (mut debut, mut fin) = (jour - Duration::days(10), jour + Duration::days(30));
    if jour <= fin_t1 {
        // Début strictement après celui du T1 du jeu : deux périodes du même référentiel qui commencent le même jour
        // se départagent par un UUID aléatoire (test instable en début d'année, constaté un 5 septembre simulé).
        // Seul le jour de la rentrée lui-même (la fenêtre doit contenir `jour`) reste exposé à cet aléa : un jour par an.
        if jour > debut_t1 {
            debut = debut.max(debut_t1 + Duration::days(1));
        }
        fin = fin.min(fin_t1);
    } else {
        debut = debut.max(fin_t1 + Duration::days(1));
    }
    (debut.max(annee_debut), fin.min(annee_fin))
}

pub(crate) async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn distribuer(ent: &PgEnt, etab: Uuid) {
    ent.distributeur(ConfigDistribution {
        taille_lot: 200,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    })
    .distribuer_tout()
    .await
    .unwrap();
}

async fn notifs(ent: &PgEnt, etab: Uuid, user: Uuid, kind: &str) -> usize {
    ent.mes_notifications(etab, user, 200)
        .await
        .unwrap()
        .into_iter()
        .filter(|n| n.kind == kind)
        .count()
}

pub(crate) struct Monde {
    pub(crate) etab: Uuid,
    pub(crate) classe: Uuid,
    pub(crate) maths: Uuid,
    pub(crate) francais: Uuid,
    /// Service de maths du professeur du labo, professeur principal de la classe.
    pub(crate) s_maths: Uuid,
    /// Service de français d'un autre professeur.
    pub(crate) s_fr: Uuid,
    pub(crate) autre_prof: Uuid,
    /// Période de notes (registre `ent_note_periode`, utilisé par bulletins et conseils).
    pub(crate) periode: Uuid,
    /// La même période dans le référentiel (`ent_periode`), celle que lit le moteur et la grille V3.
    pub(crate) periode_eva: Uuid,
    /// Année scolaire fictive du monde (2031-2032).
    pub(crate) annee_eva: Uuid,
    /// Cours de maths (service `s_maths`).
    pub(crate) cours_maths: Uuid,
    pub(crate) eleves: Vec<Uuid>,
}

const ADMIN: &str = "admin";

pub(crate) async fn monde(ent: &PgEnt, cast: &LaboCast) -> Monde {
    let etab = cast.etablissement_id;
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let suffixe = &Uuid::new_v4().simple().to_string()[..6];
    let classe = ent
        .referentiel_creer_classe(
            ADMIN,
            etab,
            Some(annee.id),
            &format!("S27-{suffixe}"),
            Some("4e S2-7"),
            Some("4EME"),
        )
        .await
        .unwrap();
    let matiere = |code: &str, lib: &str| {
        let (code, lib) = (format!("{code}{suffixe}"), lib.to_string());
        async move {
            ent.create_matiere(
                CreateMatiere {
                    etablissement_id: etab,
                    code,
                    libelle: lib,
                    source_nomenclature: None,
                },
                None,
            )
            .await
            .unwrap()
            .id
        }
    };
    let maths = matiere("M", "Mathématiques").await;
    let francais = matiere("F", "Français").await;
    let autre_prof = cast
        .profs
        .iter()
        .map(|p| p.user_id)
        .find(|u| *u != cast.prof.user_id)
        .expect("un second professeur dans le labo");
    let s_maths = ent
        .referentiel_creer_service(
            ADMIN,
            etab,
            CreerService {
                prof_user_id: cast.prof.user_id,
                matiere_id: Some(maths),
                classe_id: Some(classe.id),
                groupe_id: None,
                professeur_principal: true,
            },
        )
        .await
        .unwrap()
        .id;
    let s_fr = ent
        .referentiel_creer_service(
            ADMIN,
            etab,
            CreerService {
                prof_user_id: autre_prof,
                matiere_id: Some(francais),
                classe_id: Some(classe.id),
                groupe_id: None,
                professeur_principal: false,
            },
        )
        .await
        .unwrap()
        .id;
    let mut eleves = Vec::new();
    for (nom, prenom) in [
        ("Abbott", "Hannah"),
        ("Bones", "Susan"),
        ("Corner", "Michael"),
    ] {
        let e = ent
            .create_eleve(CreateEleve {
                etablissement_id: etab,
                nom: nom.into(),
                prenom: prenom.into(),
                ine: None,
                sexe: None,
                date_naissance: None,
                numero_badge: None,
                redoublant: false,
                classe: None,
                regime: None,
                mef: None,
                site: None,
                date_entree: None,
                date_sortie: None,
                motif_sortie: None,
                actor_user_id: None,
            })
            .await
            .unwrap();
        ent.referentiel_affecter_eleve_classe(ADMIN, etab, classe.id, e.id, None)
            .await
            .unwrap();
        eleves.push(e.id);
    }
    // INE renseigné pour deux élèves seulement (anomalie d'export attendue pour le 3ᵉ).
    for (i, ine) in [(0usize, "111111111AA"), (1, "222222222BB")] {
        sqlx::query("UPDATE ent_eleve SET ine = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleves[i])
            .bind(ine)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    // Hannah : parent_lea voit les notes, parent_tom non.
    for (user, voit) in [
        (cast.parent_lea.user_id, true),
        (cast.parent_tom.user_id, false),
    ] {
        ent.link_parent(crate::foyer_repo::CreateLien {
            etablissement_id: etab,
            eleve_id: eleves[0],
            user_id: user,
            foyer_id: None,
            lien: "responsable".into(),
            peut_voir_notes: voit,
            peut_voir_vs: true,
            peut_justifier_absence: false,
            peut_autoriser_sorties: false,
            est_payeur: false,
            part_paiement: None,
        })
        .await
        .unwrap();
    }
    let (fenetre_debut, fenetre_fin) =
        fenetre_periode_note(annee.date_debut, annee.date_fin, today_utc());
    let periode = ent
        .creer_note_periode(CreerNotePeriode {
            etablissement_id: etab,
            code: format!("T{suffixe}"),
            libelle: "Trimestre S2-7".into(),
            date_debut: fenetre_debut,
            date_fin: fenetre_fin,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id;
    let periode_eva: Uuid =
        sqlx::query_scalar("SELECT ent_periode_de_note_pour_classe($1, $2, $3)")
            .bind(etab)
            .bind(periode)
            .bind(classe.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let cours_de = |service: Uuid| {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query_scalar::<_, Uuid>("SELECT cours_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(service)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let cours_maths = cours_de(s_maths).await;
    Monde {
        etab,
        classe: classe.id,
        maths,
        francais,
        s_maths,
        s_fr,
        autre_prof,
        periode,
        periode_eva,
        annee_eva: annee.id,
        cours_maths,
        eleves,
    }
}

pub(crate) fn devoir(
    service: Uuid,
    periode: Uuid,
    titre: &str,
    coef: f64,
    sur: f64,
) -> CreerDevoirGrilleBody {
    CreerDevoirGrilleBody {
        service_id: service,
        periode_id: periode,
        titre: titre.into(),
        date_devoir: today_utc(),
        coef,
        sur,
    }
}

pub(crate) fn r(eleve: Uuid, statut: &str, valeur: Option<f64>) -> SaisieResultatBody {
    SaisieResultatBody {
        eleve_id: eleve,
        statut: statut.into(),
        valeur,
    }
}

pub(crate) async fn statut(ent: &PgEnt, cast: &LaboCast, m: &Monde, s: &str) {
    ent.changer_statut_periode_for_actor(
        m.etab,
        cast.direction.user_id,
        "direction",
        m.periode,
        s,
        Some("réouverture de test"),
    )
    .await
    .unwrap();
}

/// Fixtures de TESTS des lecteurs historiques (cahier de textes, référentiel) : une note ou une évaluation « brute » dans
/// `eva_*` (seule source des vues `ent_note` / `ent_devoir`), posée sans passer par la grille. Triggers et clés
/// étrangères sont suspendus le temps de l'insertion (`session_replication_role = replica`, base de test locale, rôle
/// propriétaire) : on pose une ligne lisible, on ne teste pas ici les gardes d'écriture (ce sont celles de V1 et V3).
pub(crate) async fn note_eva_brute(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    matiere: Uuid,
    valeur: f64,
    date: NaiveDate,
    auteur: Uuid,
    publiee: bool,
) -> Uuid {
    let (cours, annee, evaluation, note) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_cours (id, etablissement_id, annee_id, libelle, matiere_id, classe_id, ouvert_le)
         VALUES ($1, $2, $3, 'Cours de test', $4, $5, $6)",
    )
    .bind(cours).bind(etab).bind(annee).bind(matiere).bind(Uuid::new_v4()).bind(date)
    .execute(&mut *tx).await.unwrap();
    sqlx::query(
        "INSERT INTO eva_evaluation (id, etablissement_id, annee_id, cours_id, date_eval, titre, mode, bareme, coef, etat,
                                     publication, publiee_le, publiee_par, cree_par)
         VALUES ($1, $2, $3, $4, $5, 'Évaluation de test', 'note', 20, 1, 'ouverte', 'explicite',
                 CASE WHEN $6 THEN now() END, CASE WHEN $6 THEN $7 END, $7)",
    )
    .bind(evaluation).bind(etab).bind(annee).bind(cours).bind(date).bind(publiee).bind(auteur)
    .execute(&mut *tx).await.unwrap();
    sqlx::query(
        "INSERT INTO eva_resultat (id, etablissement_id, evaluation_id, eleve_id, statut, valeur, source, saisi_par)
         VALUES ($1, $2, $3, $4, 'note', $5::double precision, 'saisie', $6)",
    )
    .bind(note).bind(etab).bind(evaluation).bind(eleve).bind(valeur).bind(auteur)
    .execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    note
}

/// Publie (fixture de test) l'évaluation qui porte la note brute `note` : `publiee_le` posé hors garde.
pub(crate) async fn publier_note_eva_brute(ent: &PgEnt, note: Uuid) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE eva_evaluation SET publiee_le = now(), publiee_par = cree_par
          WHERE id = (SELECT evaluation_id FROM eva_resultat WHERE id = $1)",
    )
    .bind(note)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

/// Une évaluation « brute » d'une classe (agenda des évaluations annoncées) : lisible par la vue `ent_devoir`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn devoir_eva_brute(
    ent: &PgEnt,
    etab: Uuid,
    classe_id: Uuid,
    matiere: Uuid,
    periode_note: Uuid,
    titre: &str,
    date: NaiveDate,
    coef: f64,
    auteur: Option<Uuid>,
) -> Uuid {
    let (cours, annee, evaluation) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_cours (id, etablissement_id, annee_id, libelle, matiere_id, classe_id, ouvert_le)
         VALUES ($1, $2, $3, 'Cours de test', $4, $5, $6)",
    )
    .bind(cours).bind(etab).bind(annee).bind(matiere).bind(classe_id).bind(date)
    .execute(&mut *tx).await.unwrap();
    sqlx::query(
        "INSERT INTO eva_evaluation (id, etablissement_id, annee_id, cours_id, periode_id, date_eval, titre, mode, bareme, coef,
                                     etat, publication, annoncee, cree_par)
         VALUES ($1, $2, $3, $4, (SELECT periode_id FROM ent_note_periode WHERE etablissement_id = $2 AND id = $5), $6, $7,
                 'note', 20, $8::double precision, 'ouverte', 'explicite', true, $9)",
    )
    .bind(evaluation).bind(etab).bind(annee).bind(cours).bind(periode_note).bind(date).bind(titre).bind(coef).bind(auteur)
    .execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    evaluation
}

/// Adaptateur de TEST : les routes et services de l'ancienne grille (écriture dans `ent_devoir` / `ent_note`) sont
/// fermés depuis V3b ; ces méthodes en rejouent les GESTES (créer un devoir, saisir une grille, publier, corriger) par
/// la grille V3 (`eva_*`), seule source des lectures. Les scénarios (bulletin, conseil, export, droits, isolation)
/// gardent ainsi leur forme et prouvent que ce que la grille V3 écrit est ce que les lecteurs lisent.
pub(crate) trait GrilleHistorique {
    async fn creer_devoir_grille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &CreerDevoirGrilleBody,
    ) -> Result<DevoirGrilleDto, EntDbError>;
    async fn saisir_grille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        devoir_id: Uuid,
        body: &SaisieGrilleBody,
    ) -> Result<RapportSaisieDto, EntDbError>;
    async fn publier_devoir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        devoir_id: Uuid,
    ) -> Result<(), EntDbError>;
    async fn corriger_note_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        devoir_id: Uuid,
        body: &CorrigerNoteBody,
    ) -> Result<(), EntDbError>;
}

fn texte_de(statut: &str, valeur: Option<f64>) -> String {
    match (statut, valeur) {
        ("note", Some(v)) => format!("{v}").replace('.', ","),
        ("vide", _) => String::new(),
        (s, _) => code_statut(s).to_string(),
    }
}

impl GrilleHistorique for PgEnt {
    async fn creer_devoir_grille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &CreerDevoirGrilleBody,
    ) -> Result<DevoirGrilleDto, EntDbError> {
        let cours: Option<Uuid> = sqlx::query_scalar(
            "SELECT cours_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(body.service_id)
        .fetch_optional(self.pool_verif())
        .await?
        .flatten();
        let cours = cours.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let c = self
            .eva_v3_creer_evaluation_for_actor(
                etab,
                acteur,
                role,
                jour,
                maintenant_t(),
                &CreerEvaluationV3Body {
                    cours_id: cours,
                    titre: body.titre.clone(),
                    date_eval: body.date_devoir,
                    bareme_m: (body.sur * 1000.0).round() as i64,
                    coef_m: (body.coef * 1000.0).round() as i64,
                    comptage: None,
                    hors_bareme_autorise: false,
                    sous_matiere_id: None,
                    restreinte_a: vec![],
                    publication: None,
                    publication_prevue_le: None,
                    annoncee: false,
                },
            )
            .await?;
        Ok(DevoirGrilleDto {
            id: c.id,
            titre: c.titre,
            date_devoir: c.date_eval,
            coef: c.coef_m as f64 / 1000.0,
            sur: c.bareme_m as f64 / 1000.0,
            publie_le: c.publiee_le,
            stats: StatsDto::default(),
        })
    }

    async fn saisir_grille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        devoir_id: Uuid,
        body: &SaisieGrilleBody,
    ) -> Result<RapportSaisieDto, EntDbError> {
        let cours: Option<Uuid> = sqlx::query_scalar(
            "SELECT cours_id FROM eva_evaluation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(devoir_id)
        .fetch_optional(self.pool_verif())
        .await?;
        let cours = cours.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let mut cellules = Vec::new();
        for r in &body.resultats {
            // L'ancienne grille REMPLAÇAIT : la version courante de la case est relue, pas devinée.
            let version: Option<i32> = sqlx::query_scalar(
                "SELECT version FROM eva_resultat WHERE etablissement_id = $1 AND evaluation_id = $2 AND eleve_id = $3",
            )
            .bind(etab)
            .bind(devoir_id)
            .bind(r.eleve_id)
            .fetch_optional(self.pool_verif())
            .await?;
            cellules.push(CelluleSaisieDto {
                evaluation_id: devoir_id,
                eleve_id: r.eleve_id,
                texte: texte_de(&r.statut, r.valeur),
                version_attendue: version,
                motif: None,
            });
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let ret = self
            .eva_v3_saisir_lot_for_actor(
                etab,
                acteur,
                role,
                jour,
                &SaisieLotBody {
                    cours_id: cours,
                    cellules,
                    origine: None,
                },
            )
            .await?;
        let mut rap = RapportSaisieDto {
            enregistres: 0,
            inchanges: 0,
            refuses: vec![],
        };
        for c in ret.cellules {
            match c.issue.as_str() {
                "ecrit" => rap.enregistres += 1,
                "inchange" | "vide" => rap.inchanges += 1,
                _ => rap.refuses.push(RefusSaisieDto {
                    eleve_id: c.eleve_id,
                    motif: c.message.unwrap_or_default(),
                }),
            }
        }
        // Les refus d'autorisation (période arrêtée, droit) remontent comme l'ancienne API : une erreur.
        if rap.enregistres == 0 && rap.inchanges == 0 {
            if let Some(r) = rap.refuses.first() {
                if r.motif.contains("période arrêtée") {
                    return Err(EntDbError::ConflitDossier("période arrêtée"));
                }
            }
        }
        Ok(rap)
    }

    async fn publier_devoir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        devoir_id: Uuid,
    ) -> Result<(), EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        self.eva_v3_publier_for_actor(
            etab,
            acteur,
            role,
            jour,
            maintenant_t(),
            devoir_id,
            &PublierV3Body {
                action: "maintenant".into(),
                prevue_le: None,
                prevue_locale: None,
                motif: None,
            },
        )
        .await
        .map(|_| ())
    }

    async fn corriger_note_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        devoir_id: Uuid,
        body: &CorrigerNoteBody,
    ) -> Result<(), EntDbError> {
        let cours: Uuid = sqlx::query_scalar(
            "SELECT cours_id FROM eva_evaluation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(devoir_id)
        .fetch_one(self.pool_verif())
        .await?;
        let version: Option<i32> = sqlx::query_scalar(
            "SELECT version FROM eva_resultat WHERE etablissement_id = $1 AND evaluation_id = $2 AND eleve_id = $3",
        )
        .bind(etab)
        .bind(devoir_id)
        .bind(body.eleve_id)
        .fetch_optional(self.pool_verif())
        .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let ret = self
            .eva_v3_saisir_lot_for_actor(
                etab,
                acteur,
                role,
                jour,
                &SaisieLotBody {
                    cours_id: cours,
                    cellules: vec![CelluleSaisieDto {
                        evaluation_id: devoir_id,
                        eleve_id: body.eleve_id,
                        texte: texte_de(&body.statut, body.valeur),
                        version_attendue: version,
                        motif: Some(body.motif.clone()),
                    }],
                    origine: None,
                },
            )
            .await?;
        match ret.cellules.first() {
            Some(c) if c.issue == "ecrit" || c.issue == "inchange" => Ok(()),
            Some(c)
                if c.message
                    .as_deref()
                    .is_some_and(|m| m.contains("seule la direction")) =>
            {
                Err(EntDbError::Forbidden)
            }
            Some(_) | None => Err(EntDbError::SaisieInvalide("correction refusée")),
        }
    }
}

/// Grille V3 du cours de maths de la classe pour la période du monde (les contrôles d'accès de l'ancienne grille).
pub(crate) async fn grille_v3(
    ent: &PgEnt,
    m: &Monde,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
) -> Result<ent_types::evaluations_v3::GrilleV3Dto, EntDbError> {
    let jour = ent.aujourdhui_etablissement(etab).await?;
    ent.eva_v3_grille_for_actor(
        etab,
        acteur,
        role,
        m.cours_maths,
        m.periode_eva,
        jour,
        maintenant_t(),
    )
    .await
}

// ─── 1. Une période complète ─────────────────────────────────────────────────

#[tokio::test]
async fn periode_complete_de_la_grille_au_bulletin_et_a_l_export() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, [a, b, c]) = (
        m.etab,
        cast.prof.user_id,
        [m.eleves[0], m.eleves[1], m.eleves[2]],
    );

    // Services évaluables : le professeur voit le sien, pas celui de français.
    let services = ent
        .services_evaluables_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert!(services.iter().any(|s| s.service_id == m.s_maths));
    assert!(services.iter().all(|s| s.service_id != m.s_fr));

    // Grille : deux devoirs (coef 1 sur 20, coef 2 sur 10), résultats non numériques.
    let d1 = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Contrôle 1", 1.0, 20.0),
        )
        .await
        .unwrap();
    let d2 = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Devoir maison", 2.0, 10.0),
        )
        .await
        .unwrap();
    let rap = ent
        .saisir_grille_for_actor(
            etab,
            prof,
            "prof",
            d1.id,
            &SaisieGrilleBody {
                resultats: vec![
                    r(a, "note", Some(15.0)),
                    r(b, "absent", None),
                    r(c, "note", Some(9.5)),
                ],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (rap.enregistres, rap.inchanges, rap.refuses.len()),
        (3, 0, 0)
    );
    let rap = ent
        .saisir_grille_for_actor(
            etab,
            prof,
            "prof",
            d2.id,
            &SaisieGrilleBody {
                resultats: vec![
                    r(a, "note", Some(8.0)),
                    r(b, "dispense", None),
                    r(c, "non_note", None),
                    r(Uuid::new_v4(), "note", Some(5.0)), // hors effectif
                    r(a, "note", Some(9.0)),              // doublon
                ],
            },
        )
        .await
        .unwrap();
    assert_eq!(rap.enregistres, 3);
    assert_eq!(rap.refuses.len(), 2);
    // Re-saisie identique : inchangée ; valeur hors barème refusée.
    let rap = ent
        .saisir_grille_for_actor(
            etab,
            prof,
            "prof",
            d2.id,
            &SaisieGrilleBody {
                resultats: vec![r(a, "note", Some(8.0)), r(c, "note", Some(10.5))],
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (rap.enregistres, rap.inchanges, rap.refuses.len()),
        (0, 1, 1)
    );

    let g = grille_v3(&ent, &m, etab, prof, "prof").await.unwrap();
    assert!(g.peut_saisir);
    let moy = |id: Uuid| {
        g.eleves
            .iter()
            .find(|l| l.eleve_id == id)
            .unwrap()
            .moyenne_m
    };
    // Hannah : (15 × 1 + 16 × 2) / 3 = 15,67 ; Susan : absent + dispensé → pas de moyenne ;
    // Michael : 9,5 (le non noté est exclu).
    assert_eq!(moy(a), Some(15_670));
    assert_eq!(moy(b), None);
    assert_eq!(moy(c), Some(9_500));
    let st = g.moyenne_classe.as_ref().expect("moyenne de classe");
    assert_eq!(st.effectif, 2);
    assert_eq!((st.min_m, st.max_m), (9_500, 15_670));
    assert_eq!(st.moyenne_m, 12_580); // (15,666… + 9,5) / 2 = 12,5833…
    let st1 = g
        .evaluations
        .iter()
        .find(|e| e.id == d1.id)
        .unwrap()
        .stats
        .as_ref()
        .unwrap();
    assert_eq!((st1.effectif, st1.moyenne_m), (2, 12_250));

    // Publication : seule Hannah a un parent qui voit les notes → une notification ;
    // avant publication, la famille ne voit pas l'évaluation.
    let lea = cast.parent_lea.user_id;
    let rel = ent
        .releve_eleve_for_actor(etab, lea, "parent", a, m.periode)
        .await
        .unwrap();
    assert!(rel
        .matieres
        .iter()
        .all(|x| x.evaluations.is_empty() && x.moyenne.is_none()));
    assert!(ent
        .notes_for_eleve(etab, a)
        .await
        .unwrap()
        .iter()
        .all(|n| n.devoir_id != Some(d1.id)));
    ent.publier_devoir_for_actor(etab, prof, "prof", d1.id)
        .await
        .unwrap();
    ent.publier_devoir_for_actor(etab, prof, "prof", d1.id)
        .await
        .unwrap(); // idempotent
                   // Ancien chemin de saisie : refusé sur un devoir de grille (service, effectif, verrou).
    assert!(ent
        .saisir_note_for_actor(
            "prof",
            crate::note_repo::SaisirNote {
                etablissement_id: etab,
                eleve_id: a,
                matiere_id: m.maths,
                valeur: 3.0,
                sur: 20.0,
                date_note: today_utc(),
                auteur_user_id: prof,
                libelle: None,
                devoir_id: Some(d1.id),
                periode_id: None,
            }
        )
        .await
        .is_err());
    // Moyenne historique : le devoir non publié (d2) n'y entre pas.
    let hist = ent
        .moyennes_eleve_periode(etab, a, m.periode)
        .await
        .unwrap();
    assert_eq!(
        hist.iter()
            .find(|x| x.matiere_id == m.maths)
            .map(|x| x.moyenne_sur_20),
        Some(15.0)
    );
    distribuer(&ent, etab).await;
    assert_eq!(notifs(&ent, etab, lea, "evaluation_publiee").await, 1);
    assert_eq!(
        notifs(&ent, etab, cast.parent_tom.user_id, "evaluation_publiee").await,
        0
    );
    let rel = ent
        .releve_eleve_for_actor(etab, lea, "parent", a, m.periode)
        .await
        .unwrap();
    let rm = rel
        .matieres
        .iter()
        .find(|x| x.matiere_id == m.maths)
        .unwrap();
    assert_eq!(rm.evaluations.len(), 1, "seul le devoir publié est visible");
    assert_eq!(rm.moyenne, Some(15.0));
    assert!(matches!(
        ent.releve_eleve_for_actor(etab, cast.parent_tom.user_id, "parent", a, m.periode)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Verrou partiel : notes fermées, appréciations ouvertes.
    statut(&ent, &cast, &m, "partielle_appreciations").await;
    assert!(matches!(
        ent.saisir_grille_for_actor(
            etab,
            prof,
            "prof",
            d1.id,
            &SaisieGrilleBody {
                resultats: vec![r(a, "note", Some(1.0))]
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Tardif", 1.0, 20.0)
        )
        .await,
        Err(EntDbError::SaisieInvalide(_)) // CE-47 : refus motivé de la V3 (période arrêtée pour tout le public)
    ));
    ent.saisir_appreciation_eva_for_actor(
        etab,
        prof,
        "prof",
        &AppreciationBody {
            eleve_id: a,
            periode_id: m.periode,
            matiere_id: Some(m.maths),
            texte: "Très bon trimestre.".into(),
        },
    )
    .await
    .unwrap();
    // Le professeur de français n'écrit pas l'appréciation de maths.
    assert!(matches!(
        ent.saisir_appreciation_eva_for_actor(
            etab,
            m.autre_prof,
            "prof",
            &AppreciationBody {
                eleve_id: a,
                periode_id: m.periode,
                matiere_id: Some(m.maths),
                texte: "x".into(),
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Appréciation générale : le professeur principal ; alerte des matières sans appréciation.
    let gen = ent
        .saisir_appreciation_eva_for_actor(
            etab,
            prof,
            "prof",
            &AppreciationBody {
                eleve_id: c,
                periode_id: m.periode,
                matiere_id: None,
                texte: "Des efforts à poursuivre.".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        gen.matieres_sans_appreciation,
        vec!["Mathématiques".to_string()]
    );
    assert!(matches!(
        ent.saisir_appreciation_eva_for_actor(
            etab,
            m.autre_prof,
            "prof",
            &AppreciationBody {
                eleve_id: c,
                periode_id: m.periode,
                matiere_id: None,
                texte: "x".into(),
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    // Conseil de classe : préparation, décision, avis sur un vœu.
    let conseil = ent
        .creer_conseil_eva_for_actor(
            etab,
            cast.direction.user_id,
            "direction",
            &CreerConseilBody {
                classe_id: m.classe,
                periode_id: m.periode,
                jour: today_utc(),
                heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
                lieu: "Salle 12".into(),
            },
        )
        .await
        .unwrap();
    let prep = ent
        .preparation_conseil_for_actor(etab, prof, "prof", conseil.id)
        .await
        .unwrap();
    assert!(prep.peut_decider, "professeur principal");
    assert_eq!(prep.eleves.len(), 3);
    let pa = prep.eleves.iter().find(|e| e.eleve_id == a).unwrap();
    assert_eq!(pa.moyenne_generale, Some(15.67));
    assert!(pa.appreciations_manquantes.is_empty());
    let pc = prep.eleves.iter().find(|e| e.eleve_id == c).unwrap();
    assert_eq!(
        pc.appreciations_manquantes,
        vec!["Mathématiques".to_string()]
    );
    assert_eq!(prep.appreciations_manquantes, 1); // Susan n'a pas de moyenne
    assert_eq!(prep.appreciations_generales_manquantes, 2);
    // Un professeur de la classe prépare mais ne décide pas.
    let prep2 = ent
        .preparation_conseil_for_actor(etab, m.autre_prof, "prof", conseil.id)
        .await
        .unwrap();
    assert!(!prep2.peut_decider);
    let decision = DecisionConseilBody {
        eleve_id: a,
        appreciation: "Félicitations du conseil.".into(),
        mention: Some("felicitations".into()),
        decision_code: Some("passage".into()),
        avis_orientation: Some("Seconde générale".into()),
    };
    assert!(matches!(
        ent.decider_conseil_eva_for_actor(etab, m.autre_prof, "prof", conseil.id, &decision)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.decider_conseil_eva_for_actor(
            etab,
            prof,
            "prof",
            conseil.id,
            &DecisionConseilBody {
                mention: Some("bravo".into()),
                ..decision.clone()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Réglages de l'établissement : mention décochée refusée, décision réservée à la direction.
    for cle in [
        "conseils.mention_felicitations",
        "conseils.pp_fixe_decision",
    ] {
        sqlx::query(
            "INSERT INTO ent_parametre (etablissement_id, cle, type_param, valeur_booleen, version, socle_proprietaire)
             VALUES ($1, $2, 'booleen', false, 1, 15)",
        )
        .bind(etab)
        .bind(cle)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let bride = ent
        .preparation_conseil_for_actor(etab, prof, "prof", conseil.id)
        .await
        .unwrap();
    assert_eq!(bride.mentions_ecartees, vec!["felicitations".to_string()]);
    assert!(bride.decision_reservee);
    for d in [
        DecisionConseilBody {
            decision_code: None,
            ..decision.clone()
        },
        DecisionConseilBody {
            mention: None,
            ..decision.clone()
        },
    ] {
        assert!(matches!(
            ent.decider_conseil_eva_for_actor(etab, prof, "prof", conseil.id, &d)
                .await,
            Err(EntDbError::SaisieInvalide(_))
        ));
    }
    sqlx::query("DELETE FROM ent_parametre WHERE etablissement_id = $1 AND cle LIKE 'conseils.%'")
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.decider_conseil_eva_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        conseil.id,
        &decision,
    )
    .await
    .unwrap();
    // Vœu d'orientation (ORI-01 existant) puis avis du conseil (ORI-02).
    let filiere = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_filiere (id, etablissement_id, code, libelle, created_by_user_id) VALUES ($1,$2,$3,'Seconde générale',$4)")
        .bind(filiere).bind(etab).bind(format!("2GT{}", &filiere.simple().to_string()[..4])).bind(cast.admin.user_id)
        .execute(ent.pool_verif()).await.unwrap();
    let voeu = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_voeu_inscription (id, etablissement_id, eleve_id, filiere_id, rang, annee_scolaire, created_by_user_id) VALUES ($1,$2,$3,$4,1,'2026-2027',$5)")
        .bind(voeu).bind(etab).bind(a).bind(filiere).bind(lea)
        .execute(ent.pool_verif()).await.unwrap();
    let avis = ent
        .avis_voeu_for_actor(
            etab,
            prof,
            "prof",
            conseil.id,
            &AvisVoeuBody {
                voeu_id: voeu,
                avis: "favorable".into(),
                motivation: "Résultats solides".into(),
            },
        )
        .await
        .unwrap();
    let avis_id = avis.avis_id.unwrap();
    // Avant publication du bulletin, la famille ne voit pas l'avis et ne peut y répondre.
    let o = ent
        .orientation_eleve_for_actor(etab, lea, "parent", a)
        .await
        .unwrap();
    assert!(o[0].avis.is_none());
    assert!(matches!(
        ent.repondre_avis_for_actor(etab, lea, "parent", avis_id, "accord")
            .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));

    // Le bulletin est un document visible des familles : il n'entre que les évaluations PUBLIÉES. Les notes sont
    // arrêtées : publier le second devoir est une correction, refusée au professeur, faite par la direction avec un motif.
    assert!(ent
        .publier_devoir_for_actor(etab, prof, "prof", d2.id)
        .await
        .is_err());
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let publication = ent_types::evaluations_v3::PublierV3Body {
        action: "maintenant".into(),
        prevue_le: None,
        prevue_locale: None,
        motif: Some("devoir rendu après l'arrêt".into()),
    };
    ent.eva_v3_publier_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        jour,
        maintenant_t(),
        d2.id,
        &publication,
    )
    .await
    .unwrap();

    // Bulletin : impossible tant que la période n'est pas fermée.
    let gen_body = GenererBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
        motif: None,
        sans_conseil: false,
    };
    let dir = cast.direction.user_id;
    assert!(matches!(
        ent.generer_bulletins_for_actor(etab, dir, "direction", &gen_body)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    statut(&ent, &cast, &m, "fermee").await;
    assert!(matches!(
        ent.saisir_appreciation_eva_for_actor(
            etab,
            prof,
            "prof",
            &AppreciationBody {
                eleve_id: a,
                periode_id: m.periode,
                matiere_id: Some(m.maths),
                texte: "Trop tard".into(),
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.generer_bulletins_for_actor(etab, prof, "prof", &gen_body)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // BD2 : seules les décisions d'un conseil TENU s'impriment (test dédié dans `tests_bulletins_b0`).
    sqlx::query("UPDATE ent_conseil_classe SET statut = 'tenu' WHERE id = $1")
        .bind(conseil.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let v1 = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen_body)
        .await
        .unwrap();
    assert_eq!((v1.bulletins.len(), v1.inchanges), (3, 0));
    assert!(v1
        .bulletins
        .iter()
        .all(|x| x.version == 1 && x.statut == "genere"));
    // Rien n'a changé : aucune nouvelle version.
    let again = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen_body)
        .await
        .unwrap();
    assert_eq!((again.bulletins.len(), again.inchanges), (0, 3));
    let bul_a = v1.bulletins.iter().find(|x| x.eleve_id == a).unwrap().id;
    let detail = ent
        .bulletin_detail_for_actor(etab, dir, "direction", bul_a)
        .await
        .unwrap();
    assert_eq!(detail.contenu.moyenne_generale, Some(15.67));
    assert_eq!(
        detail.contenu.conseil.as_ref().unwrap().mention.as_deref(),
        Some("felicitations")
    );
    assert_eq!(
        detail
            .contenu
            .lignes
            .iter()
            .find(|l| l.matiere == "Mathématiques")
            .unwrap()
            .appreciation
            .as_deref(),
        Some("Très bon trimestre.")
    );
    // Version non publiée : invisible pour la famille.
    assert!(ent
        .bulletins_eleve_for_actor(etab, lea, "parent", a)
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        ent.bulletin_pdf_for_actor(etab, lea, "parent", bul_a).await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));

    // Publication : archivage au dossier, notification, consultation famille.
    let pub1 = ent
        .publier_bulletins_for_actor(
            etab,
            dir,
            "direction",
            &PublierBulletinsBody {
                classe_id: m.classe,
                periode_id: m.periode,
            },
        )
        .await
        .unwrap();
    assert_eq!(pub1.bulletins.len(), 3);
    distribuer(&ent, etab).await;
    assert_eq!(notifs(&ent, etab, lea, "bulletin_publie").await, 1);
    assert_eq!(
        notifs(&ent, etab, cast.parent_tom.user_id, "bulletin_publie").await,
        0
    );
    let fam = ent
        .bulletins_eleve_for_actor(etab, lea, "parent", a)
        .await
        .unwrap();
    assert_eq!(fam.len(), 1);
    let (nom, pdf) = ent
        .bulletin_pdf_for_actor(etab, lea, "parent", bul_a)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4") && nom.ends_with("-v1.pdf"));
    let (docs,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_eleve_document WHERE etablissement_id = $1 AND eleve_id = $2 AND source = 'bulletin' AND tiroir = 'famille'")
        .bind(etab).bind(a).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(docs, 1, "bulletin archivé au dossier");
    // Avis désormais visible ; la famille répond.
    let o = ent
        .orientation_eleve_for_actor(etab, lea, "parent", a)
        .await
        .unwrap();
    assert_eq!(o[0].avis.as_deref(), Some("favorable"));
    ent.repondre_avis_for_actor(etab, lea, "parent", avis_id, "accord")
        .await
        .unwrap();
    // Une seule réponse ; l'avis communiqué ne se modifie plus.
    assert!(matches!(
        ent.repondre_avis_for_actor(etab, lea, "parent", avis_id, "desaccord")
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.avis_voeu_for_actor(
            etab,
            prof,
            "prof",
            conseil.id,
            &AvisVoeuBody {
                voeu_id: voeu,
                avis: "defavorable".into(),
                motivation: String::new(),
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));

    // Immuabilité : la base refuse de modifier ou supprimer une version.
    assert!(sqlx::query(
        "UPDATE ent_bulletin SET contenu = '{}'::jsonb WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(bul_a)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_bulletin WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(bul_a)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Correction après fermeture (EVA-14) : direction seule, motif obligatoire.
    let corr = CorrigerNoteBody {
        eleve_id: c,
        statut: "note".into(),
        valeur: Some(12.0),
        motif: "Erreur de report".into(),
    };
    assert!(matches!(
        ent.corriger_note_for_actor(etab, prof, "prof", d1.id, &corr)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.corriger_note_for_actor(
            etab,
            dir,
            "direction",
            d1.id,
            &CorrigerNoteBody {
                motif: " ".into(),
                ..corr.clone()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Un élève hors de l'effectif du devoir est refusé.
    let autre_eleve = cast.eleve_lea_id;
    assert!(matches!(
        ent.corriger_note_for_actor(
            etab,
            dir,
            "direction",
            d1.id,
            &CorrigerNoteBody {
                eleve_id: autre_eleve,
                ..corr.clone()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    ent.corriger_note_for_actor(etab, dir, "direction", d1.id, &corr)
        .await
        .unwrap();
    // Nouvelle version : motif obligatoire, seule la classe… seul l'élève changé est versionné.
    assert!(matches!(
        ent.generer_bulletins_for_actor(etab, dir, "direction", &gen_body)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let v2 = ent
        .generer_bulletins_for_actor(
            etab,
            dir,
            "direction",
            &GenererBulletinsBody {
                motif: Some("Correction d'une note".into()),
                ..gen_body.clone()
            },
        )
        .await
        .unwrap();
    // Seul Michael change (sa moyenne) : la moyenne de classe n'est plus imprimée sous le seuil d'effectif (M4).
    assert!(v2.bulletins.iter().all(|x| x.version == 2));
    let v2c = v2.bulletins.iter().find(|x| x.eleve_id == c).unwrap();
    let d2c = ent
        .bulletin_detail_for_actor(etab, dir, "direction", v2c.id)
        .await
        .unwrap();
    assert_eq!(d2c.contenu.moyenne_generale, Some(12.0));
    assert_eq!(d2c.contenu.motif.as_deref(), Some("Correction d'une note"));
    ent.publier_bulletins_for_actor(
        etab,
        dir,
        "direction",
        &PublierBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
        },
    )
    .await
    .unwrap();
    let versions = ent
        .bulletins_eleve_for_actor(etab, dir, "direction", c)
        .await
        .unwrap();
    // L'ancienne version publiée reste archivée mais sort du tiroir famille.
    let (visibles,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_eleve_document WHERE etablissement_id = $1 AND eleve_id = $2 AND source = 'bulletin' AND confidentialite = 'standard'")
        .bind(etab).bind(c).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(visibles, 1);
    // Période rouverte : publication refusée tant qu'elle n'est pas refermée.
    statut(&ent, &cast, &m, "partielle_appreciations").await;
    assert!(matches!(
        ent.publier_bulletins_for_actor(
            etab,
            dir,
            "direction",
            &PublierBulletinsBody {
                classe_id: m.classe,
                periode_id: m.periode
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // BD3 : période rouverte puis corrigée, la famille de Léa lit toujours la version publiée.
    let lire = || ent.list_appreciations_for_actor(etab, lea, "parent", a, Some(m.periode));
    let avant: Vec<String> = lire().await.unwrap().into_iter().map(|x| x.texte).collect();
    sqlx::query("INSERT INTO ent_note_appreciation (id, etablissement_id, periode_id, eleve_id, matiere_id, texte, auteur_user_id)
                 VALUES ($1,$2,$3,$4,NULL,'Saisie après publication',$5)
                 ON CONFLICT DO NOTHING")
        .bind(Uuid::new_v4()).bind(etab).bind(m.periode).bind(a).bind(prof).execute(ent.pool_verif()).await.unwrap();
    let apres: Vec<String> = lire().await.unwrap().into_iter().map(|x| x.texte).collect();
    assert_eq!(apres, avant, "rien de vivant ne passe après la publication");
    let (item, eval) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_competence_item (id, etablissement_id, code, domaine, libelle) VALUES ($1,$2,'BD3','D1','Lire')")
        .bind(item).bind(etab).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_competence_evaluation (id, etablissement_id, eleve_id, item_id, periode_id, niveau, auteur_user_id, maj_at)
                 VALUES ($1,$2,$3,$4,$5,'fragile',$6, now() - interval '30 days')")
        .bind(eval).bind(etab).bind(a).bind(item).bind(m.periode).bind(prof).execute(ent.pool_verif()).await.unwrap();
    sqlx::query(
        "UPDATE ent_competence_evaluation SET niveau = 'tres_bonne', maj_at = now() WHERE id = $1",
    )
    .bind(eval)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let comp = ent
        .list_evaluations_eleve_for_actor(etab, lea, "parent", a, Some(m.periode))
        .await
        .unwrap();
    assert_eq!(
        comp.iter().map(|e| e.niveau).collect::<Vec<_>>(),
        vec![domain_eleve::NiveauMaitrise::Fragile]
    );
    statut(&ent, &cast, &m, "fermee").await;
    assert_eq!(versions.len(), 2);
    assert!(versions
        .iter()
        .any(|v| v.version == 1 && v.statut == "remplace"));
    assert!(versions
        .iter()
        .any(|v| v.version == 2 && v.statut == "publie"));
    let fam_c: Vec<_> = ent
        .bulletins_eleve_for_actor(etab, lea, "parent", a)
        .await
        .unwrap();
    // V3c (M4) : la classe compte 3 élèves, sous le seuil des statistiques montrées aux familles (5 par défaut) : la moyenne
    // de classe n'est plus imprimée au bulletin. La correction de Michael ne change donc plus la ligne de Hannah : son
    // bulletin n'a pas de nouvelle version (avant, la moyenne de classe changeait et forçait une version 2).
    assert_eq!(
        fam_c.len(),
        1,
        "la famille ne voit que la version publiée en cours"
    );
    assert_eq!(fam_c[0].version, 1);

    // Export LSU / LSL : format documenté, anomalies signalées, trace d'export.
    assert!(matches!(
        ent.exporter_livret_for_actor(etab, prof, "prof", "lsu", m.classe, m.periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let lsu = ent
        .exporter_livret_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            "lsu",
            m.classe,
            m.periode,
        )
        .await
        .unwrap();
    assert_eq!(lsu.nb_eleves, 3);
    assert!(lsu.avertissement.contains("[NV]"));
    assert!(lsu
        .anomalies
        .iter()
        .any(|x| x.contains("INE manquant : Michael Corner")));
    assert!(lsu.contenu.contains("id-be=\"111111111AA\""));
    assert!(lsu.contenu.contains("moyenne-eleve=\"15.67/20\""));
    domain_eleve::evaluation::xml_bien_forme(&lsu.contenu).unwrap();
    let lsl = ent
        .exporter_livret_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            "lsl",
            m.classe,
            m.periode,
        )
        .await
        .unwrap();
    assert!(lsl.contenu.contains("<scolia-lsl"));
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_eva_export WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 2);
    assert!(matches!(
        ent.exporter_livret_for_actor(
            etab,
            cast.administratif.user_id,
            "administratif",
            "csv",
            m.classe,
            m.periode
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let _ = m.francais;

    // Publier ou retirer après l'arrêt refait les bulletins déjà produits : retirer le second devoir donne une version 2
    // à l'élève dont la moyenne change, puis le republier une version 3 avec l'ancienne moyenne.
    let dernier = |eleve: Uuid| {
        let ent = &ent;
        async move {
            sqlx::query_as::<_, (i32, Option<f64>, Option<String>)>(
                "SELECT version, (contenu->>'moyenne_generale')::float8, motif FROM ent_bulletin
                  WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY version DESC LIMIT 1",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
        }
    };
    for (action, version) in [("retirer", 2), ("maintenant", 3)] {
        let corps = ent_types::evaluations_v3::PublierV3Body {
            action: action.into(),
            ..publication.clone()
        };
        ent.eva_v3_publier_for_actor(etab, dir, "direction", jour, maintenant_t(), d2.id, &corps)
            .await
            .unwrap();
        let (v, moyenne, motif) = dernier(a).await;
        assert_eq!(v, version, "{action}");
        assert_eq!(
            moyenne == Some(15.67),
            action == "maintenant",
            "{action} : {moyenne:?}"
        );
        assert!(motif.unwrap().starts_with("Après l'arrêt des notes"));
    }
}

// ─── 2. Droits ───────────────────────────────────────────────────────────────

#[tokio::test]
async fn professeur_hors_classe_et_familles_refuses() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof) = (m.etab, cast.prof.user_id);
    let d = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "C1", 1.0, 20.0),
        )
        .await
        .unwrap();
    // Le professeur de français (même classe) ne crée pas de devoir de maths, ne saisit pas.
    assert!(matches!(
        ent.creer_devoir_grille_for_actor(
            etab,
            m.autre_prof,
            "prof",
            &devoir(m.s_maths, m.periode, "X", 1.0, 20.0)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.saisir_grille_for_actor(
            etab,
            m.autre_prof,
            "prof",
            d.id,
            &SaisieGrilleBody {
                resultats: vec![r(m.eleves[0], "note", Some(1.0))]
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.publier_devoir_for_actor(etab, m.autre_prof, "prof", d.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Un professeur sans aucun élève de la classe ne lit pas la grille.
    let hors = cast
        .profs
        .iter()
        .map(|p| p.user_id)
        .find(|u| *u != prof && *u != m.autre_prof)
        .expect("un troisième professeur");
    assert!(matches!(
        grille_v3(&ent, &m, etab, hors, "prof").await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.vue_classe_for_actor(etab, hors, "prof", m.classe, m.periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Famille et élève : aucune route de saisie ni de vue de classe.
    let lea = cast.parent_lea.user_id;
    assert!(matches!(
        grille_v3(&ent, &m, etab, lea, "parent").await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.saisir_grille_for_actor(
            etab,
            lea,
            "parent",
            d.id,
            &SaisieGrilleBody { resultats: vec![] }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.vue_classe_for_actor(etab, lea, "parent", m.classe, m.periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Verrou et règles : direction seulement.
    assert!(matches!(
        ent.changer_statut_periode_for_actor(etab, prof, "prof", m.periode, "fermee", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.definir_regles_calcul_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            &ReglesCalculDto {
                arrondi: "dixieme".into(),
                absent_compte_zero: false,
                ..Default::default()
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Le CPE lit la vue de classe (notes.lire établissement) mais ne saisit pas.
    assert!(ent
        .vue_classe_for_actor(etab, cast.cpe.user_id, "cpe", m.classe, m.periode)
        .await
        .is_ok());
    assert!(matches!(
        ent.saisir_grille_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            d.id,
            &SaisieGrilleBody {
                resultats: vec![r(m.eleves[0], "note", Some(1.0))]
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Rôle paramétré : « notes.saisir » sur tout l'établissement ouvre la saisie au CPE.
    let role = ent
        .creer_role_for_actor(
            etab,
            cast.admin.user_id,
            "admin",
            crate::droits_repo::RoleSaisie {
                nom: format!("Saisie notes {}", &Uuid::new_v4().simple().to_string()[..4]),
                description: None,
                modele: None,
                droits: vec![crate::droits_repo::Droit {
                    action: ent_auth::Action::NotesSaisir,
                    portee: ent_auth::Portee::Etablissement,
                    cibles: vec![],
                }],
            },
        )
        .await
        .unwrap();
    ent.attribuer_role_for_actor(
        etab,
        cast.admin.user_id,
        "admin",
        role.id,
        cast.cpe.user_id,
        None,
    )
    .await
    .unwrap();
    // Grille V3 (§14) : la saisie reste liée au cours (professeur du cours ou suppléant) ; un droit d'établissement
    // « notes.saisir » ne l'ouvre pas (droits inchangés par le basculement des lecteurs).
    assert!(matches!(
        ent.saisir_grille_for_actor(
            etab,
            cast.cpe.user_id,
            "cpe",
            d.id,
            &SaisieGrilleBody {
                resultats: vec![r(m.eleves[0], "note", Some(11.0))]
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Bilan de cycle : saisie par le professeur de la classe, validation par le PP
    // seulement quand les 8 composantes sont positionnées.
    let mut comps: Vec<ComposanteNiveauDto> = domain_eleve::evaluation::COMPOSANTES_SOCLE[..7]
        .iter()
        .map(|(c, _)| ComposanteNiveauDto {
            composante: c.to_string(),
            niveau: 3,
        })
        .collect();
    let b = ent
        .saisir_bilan_cycle_for_actor(
            etab,
            m.autre_prof,
            "prof",
            &BilanCycleBody {
                eleve_id: m.eleves[0],
                cycle: 4,
                composantes: comps.clone(),
                synthese: "En bonne voie".into(),
                non_evaluables: vec![],
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.valider_bilan_cycle_for_actor(etab, m.autre_prof, "prof", b.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.valider_bilan_cycle_for_actor(etab, prof, "prof", b.id)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    comps.push(ComposanteNiveauDto {
        composante: "REP_MND".into(),
        niveau: 4,
    });
    ent.saisir_bilan_cycle_for_actor(
        etab,
        prof,
        "prof",
        &BilanCycleBody {
            eleve_id: m.eleves[0],
            cycle: 4,
            composantes: comps,
            synthese: "Socle acquis".into(),
            non_evaluables: vec![],
        },
    )
    .await
    .unwrap();
    assert!(
        ent.bilans_cycle_eleve_for_actor(etab, lea, "parent", m.eleves[0])
            .await
            .unwrap()
            .is_empty(),
        "brouillon invisible des familles"
    );
    let v = ent
        .valider_bilan_cycle_for_actor(etab, prof, "prof", b.id)
        .await
        .unwrap();
    assert_eq!((v.statut.as_str(), v.composantes.len()), ("valide", 8));
    // Socle 22, C0 (CD2) : validé ne suffit plus, le bilan reste masqué tant que le bulletin de la dernière période n'est pas publié.
    assert!(ent
        .bilans_cycle_eleve_for_actor(etab, lea, "parent", m.eleves[0])
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        ent.saisir_bilan_cycle_for_actor(
            etab,
            prof,
            "prof",
            &BilanCycleBody {
                eleve_id: m.eleves[0],
                cycle: 4,
                composantes: vec![],
                synthese: String::new(),
                non_evaluables: vec![]
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

// ─── 2 bis. Bilan de fin de cycle (socle 22, C4) ────────────────────────────

#[tokio::test]
async fn bilan_de_cycle_avis_visa_reouverture_et_connaissance() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir, eleve) = (
        m.etab,
        cast.prof.user_id,
        cast.direction.user_id,
        m.eleves[0],
    );
    sqlx::query("UPDATE ent_classe SET niveau = '3E', niveau_id = NULL WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(m.classe).execute(ent.pool_verif()).await.unwrap();

    // L'avis d'un professeur ouvre le bilan sans rien positionner.
    let avis = AvisBilanBody {
        composante: "CPD_FRA".into(),
        niveau_suggere: Some(3),
        texte: "Bon oral".into(),
    };
    ent.c4_avis_for_actor(etab, m.autre_prof, "prof", eleve, &avis)
        .await
        .unwrap();
    assert!(ent
        .c4_avis_for_actor(
            etab,
            m.autre_prof,
            "prof",
            eleve,
            &AvisBilanBody {
                composante: "D1".into(),
                ..avis.clone()
            }
        )
        .await
        .is_err());
    let d = ent
        .c4_dossier_for_actor(etab, prof, "prof", eleve)
        .await
        .unwrap();
    assert_eq!(
        (d.avis.len(), d.bilan.as_ref().unwrap().composantes.len()),
        (1, 0),
        "rien de pré-rempli"
    );
    let tableau = ent
        .c4_classe_for_actor(etab, prof, "prof", m.classe)
        .await
        .unwrap();
    assert_eq!(tableau.cycle, Some(4));

    // Saisie avec un « non évaluable », arrêt par le PP, visa par la direction seulement.
    let composantes = domain_eleve::evaluation::COMPOSANTES_SOCLE[..7]
        .iter()
        .map(|(c, _)| ComposanteNiveauDto {
            composante: c.to_string(),
            niveau: 3,
        })
        .collect();
    let corps = BilanCycleBody {
        eleve_id: eleve,
        cycle: 4,
        composantes,
        synthese: "Acquis".into(),
        non_evaluables: vec!["REP_MND".into()],
    };
    let b = ent
        .saisir_bilan_cycle_for_actor(etab, prof, "prof", &corps)
        .await
        .unwrap();
    assert_eq!(b.non_evaluables, vec!["REP_MND".to_string()]);
    assert!(
        ent.c4_viser_for_actor(etab, dir, "direction", b.id)
            .await
            .is_err(),
        "pas encore arrêté"
    );
    ent.valider_bilan_cycle_for_actor(etab, prof, "prof", b.id)
        .await
        .unwrap();
    assert!(
        ent.c4_avis_for_actor(etab, m.autre_prof, "prof", eleve, &avis)
            .await
            .is_err(),
        "avis clos"
    );
    assert!(ent
        .c4_viser_for_actor(etab, prof, "prof", b.id)
        .await
        .is_err());
    let v = ent
        .c4_viser_for_actor(etab, dir, "direction", b.id)
        .await
        .unwrap();
    assert_eq!(v.statut, "vise");

    // Visé : figé, même en SQL.
    assert!(sqlx::query("UPDATE ent_bilan_cycle_composante SET niveau = 1 WHERE bilan_id = $1 AND niveau IS NOT NULL")
        .bind(b.id).execute(ent.pool_verif()).await.is_err());
    assert!(
        sqlx::query("UPDATE ent_bilan_cycle SET synthese = 'x' WHERE id = $1")
            .bind(b.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Le rapprochement de deux fiches rattache l'acte visé sans le modifier.
    for e in [m.eleves[1], eleve] {
        sqlx::query("UPDATE ent_bilan_cycle SET eleve_id = $2 WHERE id = $1")
            .bind(b.id)
            .bind(e)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }

    // Relance : rien tant que la famille ne peut pas lire (bulletin de la dernière période non publié).
    assert_eq!(
        ent.c4_relancer_for_actor(etab, dir, "direction", m.classe)
            .await
            .unwrap(),
        0
    );

    // Un professeur qui n'évalue qu'un élève de la classe, pas le premier de la liste, la voit quand même.
    let tiers = cast
        .profs
        .iter()
        .map(|p| p.user_id)
        .find(|u| ![prof, m.autre_prof].contains(u))
        .expect("un troisième professeur");
    let suit = |u| {
        let ent = &ent;
        async move {
            ent.c4_classes_for_actor(etab, u, "prof")
                .await
                .unwrap()
                .iter()
                .any(|c| c.0 == m.classe)
        }
    };
    assert!(!suit(tiers).await);
    let groupe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) SELECT $1, $2, annee_id, 'C4G', 'C4G' FROM ent_classe WHERE id = $3")
        .bind(groupe).bind(etab).bind(m.classe).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut, source)
                 SELECT $1, $2, annee_id, $4, $3, ent_aujourdhui() - 1, 'saisie' FROM ent_groupe WHERE id = $3")
        .bind(Uuid::new_v4()).bind(etab).bind(groupe).bind(m.eleves[2]).execute(ent.pool_verif()).await.unwrap();
    ent.referentiel_creer_service(
        ADMIN,
        etab,
        CreerService {
            prof_user_id: tiers,
            matiere_id: None,
            classe_id: None,
            groupe_id: Some(groupe),
            professeur_principal: false,
        },
    )
    .await
    .unwrap();
    assert!(suit(tiers).await);

    // Retour papier, puis réouverture : version 2, ancienne conservée, rien de signé pour la nouvelle.
    ent.c4_connaissance_papier_for_actor(etab, dir, "direction", b.id, "Mme Martin")
        .await
        .unwrap();
    ent.c4_connaissance_papier_for_actor(etab, dir, "direction", b.id, "Mme Martin")
        .await
        .unwrap();
    assert_eq!(
        ent.c4_dossier_for_actor(etab, dir, "direction", eleve)
            .await
            .unwrap()
            .connaissances
            .len(),
        1
    );
    assert!(ent
        .c4_rouvrir_for_actor(etab, prof, "prof", b.id, "erreur")
        .await
        .is_err());
    assert!(ent
        .c4_rouvrir_for_actor(etab, dir, "direction", b.id, "")
        .await
        .is_err());
    let r = ent
        .c4_rouvrir_for_actor(
            etab,
            dir,
            "direction",
            b.id,
            "Niveau saisi sur la mauvaise composante",
        )
        .await
        .unwrap();
    assert_eq!(
        (r.statut.as_str(), r.version, r.composantes.len()),
        ("brouillon", 2, 7)
    );
    assert!(ent
        .c4_dossier_for_actor(etab, dir, "direction", eleve)
        .await
        .unwrap()
        .connaissances
        .is_empty());
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_bilan_cycle_version WHERE bilan_id = $1")
            .bind(b.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 1);
    // Un parent ne prend pas connaissance d'un bilan qu'il ne voit pas (rouvert).
    assert!(ent
        .c4_connaissance_for_actor(etab, cast.parent_lea.user_id, "parent", eleve, b.id)
        .await
        .is_err());
}

// ─── 3. Isolation ────────────────────────────────────────────────────────────

#[tokio::test]
async fn isolation_entre_etablissements() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let d = ent
        .creer_devoir_grille_for_actor(
            m.etab,
            cast.prof.user_id,
            "prof",
            &devoir(m.s_maths, m.periode, "C1", 1.0, 20.0),
        )
        .await
        .unwrap();
    let autre = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let (b, dir_b) = (autre.etablissement_id, autre.direction.user_id);
    let nf = |r: Result<_, EntDbError>| matches!(r, Err(EntDbError::Domain(DomainError::NotFound)));
    assert!(nf(grille_v3(&ent, &m, b, dir_b, "direction")
        .await
        .map(|_| ())));
    assert!(nf(ent
        .saisir_grille_for_actor(
            b,
            dir_b,
            "direction",
            d.id,
            &SaisieGrilleBody { resultats: vec![] }
        )
        .await
        .map(|_| ())));
    assert!(nf(ent
        .publier_devoir_for_actor(b, dir_b, "direction", d.id)
        .await
        .map(|_| ())));
    assert!(nf(ent
        .changer_statut_periode_for_actor(b, dir_b, "direction", m.periode, "fermee", None)
        .await
        .map(|_| ())));
    assert!(nf(ent
        .vue_classe_for_actor(b, dir_b, "direction", m.classe, m.periode)
        .await
        .map(|_| ())));
    assert!(nf(ent
        .generer_bulletins_for_actor(
            b,
            dir_b,
            "direction",
            &GenererBulletinsBody {
                classe_id: m.classe,
                periode_id: m.periode,
                motif: None,
                sans_conseil: false
            }
        )
        .await
        .map(|_| ())));
    // Le service de A n'apparaît pas dans B ; B ne crée rien sur un service de A.
    assert!(ent
        .services_evaluables_for_actor(b, dir_b, "direction")
        .await
        .unwrap()
        .iter()
        .all(|s| s.service_id != m.s_maths));
    assert!(nf(ent
        .creer_devoir_grille_for_actor(
            b,
            dir_b,
            "direction",
            &devoir(m.s_maths, m.periode, "X", 1.0, 20.0)
        )
        .await
        .map(|_| ())));
    // Bulletin de A introuvable depuis B (même avec son identifiant).
    statut(&ent, &cast, &m, "fermee").await;
    let v = ent
        .generer_bulletins_for_actor(
            m.etab,
            cast.direction.user_id,
            "direction",
            &GenererBulletinsBody {
                classe_id: m.classe,
                periode_id: m.periode,
                motif: None,
                sans_conseil: false,
            },
        )
        .await
        .unwrap();
    let id = v.bulletins[0].id;
    assert!(nf(ent
        .bulletin_detail_for_actor(b, dir_b, "direction", id)
        .await
        .map(|_| ())));
    assert!(nf(ent
        .bulletin_pdf_for_actor(b, dir_b, "direction", id)
        .await
        .map(|_| ())));
    assert!(ent
        .bulletins_eleve_for_actor(b, dir_b, "direction", m.eleves[0])
        .await
        .map(|v| v.is_empty())
        .unwrap_or(true));
    // Un événement forgé dans B citant un élève de A ne notifie personne : depuis la clé
    // composée d'E0 (migration 240), la base refuse déjà la publication elle-même.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    use crate::outbox::Publier;
    let forge = tx
        .publier(ent_events::MetierEventDraft {
            etablissement_id: b,
            type_name: ent_events::types::NOTE_BULLETIN_PUBLIE.to_string(),
            aggregate: ent_events::AggregateKind::Eleve,
            aggregate_id: m.eleves[0],
            eleve_id: Some(m.eleves[0]),
            payload: serde_json::json!({ "bulletin_id": id }),
            actor_user_id: None,
        })
        .await;
    assert!(forge.is_err(), "événement inter-établissements accepté");
    drop(tx);
    distribuer(&ent, b).await;
    assert_eq!(
        notifs(&ent, b, autre.parent_lea.user_id, "bulletin_publie").await,
        0
    );
    assert_eq!(
        notifs(&ent, m.etab, cast.parent_lea.user_id, "bulletin_publie").await,
        0
    );
}

// ─── 4. Calculs : coefficients de matière, règles de l'établissement ────────

/// Les coefficients et règles de la route historique s'écrivent dans `eva_*` (V3b) : la moyenne lue (vue de classe,
/// bulletin, conseil) les applique. Le coefficient est posé AVANT les résultats (un coefficient n'est jamais
/// rétroactif, R-V23) ; l'année du monde est fictive (2031), les règles de l'année sont donc posées par la couche V1.
#[tokio::test]
async fn coefficients_de_matiere_et_regles_de_calcul() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, a) = (m.etab, cast.prof.user_id, m.eleves[0]);
    let dir = cast.direction.user_id;
    // Maths coefficient 3 (route historique, secrétariat), posé avant toute note ; refusé à un professeur.
    ent.definir_coef_matiere_for_actor(
        etab,
        cast.administratif.user_id,
        "administratif",
        &CoefMatiereBody {
            classe_id: Some(m.classe),
            matiere_id: m.maths,
            coef: 3.0,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.definir_coef_matiere_for_actor(
            etab,
            prof,
            "prof",
            &CoefMatiereBody {
                classe_id: Some(m.classe),
                matiere_id: m.maths,
                coef: 2.0,
                ..Default::default()
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let dm = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "M", 1.0, 20.0),
        )
        .await
        .unwrap();
    let df = ent
        .creer_devoir_grille_for_actor(
            etab,
            m.autre_prof,
            "prof",
            &devoir(m.s_fr, m.periode, "F", 1.0, 20.0),
        )
        .await
        .unwrap();
    let dabs = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "M2", 1.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        dm.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(16.0))],
        },
    )
    .await
    .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        m.autre_prof,
        "prof",
        df.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(10.25))],
        },
    )
    .await
    .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        dabs.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "absent", None)],
        },
    )
    .await
    .unwrap();
    let vue = |v: VueClasseDto| {
        v.lignes
            .into_iter()
            .find(|l| l.eleve_id == a)
            .unwrap()
            .moyenne_generale
    };
    // Maths coefficient 3 : (48 + 10,25) / 4 = 14,5625 → 14,56 (centième, demi vers le haut).
    assert_eq!(
        vue(ent
            .vue_classe_for_actor(etab, dir, "direction", m.classe, m.periode)
            .await
            .unwrap()),
        Some(14.56)
    );
    // Saisie du jour, aucun bulletin publié : elle se corrige, avec trace, et la moyenne suit aussitôt.
    let corriger = |coef: f64| CoefMatiereBody {
        classe_id: Some(m.classe),
        matiere_id: m.maths,
        coef,
        ..Default::default()
    };
    ent.definir_coef_matiere_for_actor(etab, dir, "direction", &corriger(1.0))
        .await
        .unwrap();
    // (16 + 10,25) / 2 = 13,125 → 13,13.
    assert_eq!(
        vue(ent
            .vue_classe_for_actor(etab, dir, "direction", m.classe, m.periode)
            .await
            .unwrap()),
        Some(13.13)
    );
    ent.definir_coef_matiere_for_actor(etab, dir, "direction", &corriger(3.0))
        .await
        .unwrap();
    assert_eq!(
        vue(ent
            .vue_classe_for_actor(etab, dir, "direction", m.classe, m.periode)
            .await
            .unwrap()),
        Some(14.56)
    );
    // V0 (D10, R-V5) : « absent = 0 » n'existe plus. Le réglage est refusé ; arrondis inconnus refusés.
    assert!(matches!(
        ent.definir_regles_calcul_for_actor(
            etab,
            dir,
            "direction",
            &ReglesCalculDto {
                arrondi: "dixieme".into(),
                absent_compte_zero: true,
                ..Default::default()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.definir_regles_calcul_for_actor(
            etab,
            dir,
            "direction",
            &ReglesCalculDto {
                arrondi: "entier".into(),
                absent_compte_zero: false,
                ..Default::default()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Le réglage d'affichage vit dans `eva_reglage` : au dixième, la même moyenne s'affiche 14,6 (le calcul reste exact).
    let mut regles = ent.eva_v1_regles(etab, m.annee_eva).await.unwrap();
    regles.regles.affichage.precision = domain_eleve::evaluation_moteur::Precision::Dixieme;
    ent.eva_v1_definir_regles_for_actor(
        etab,
        dir,
        "direction",
        m.annee_eva,
        &regles.regles,
        regles.pas_saisie_m,
    )
    .await
    .unwrap();
    let v = ent
        .vue_classe_for_actor(etab, dir, "direction", m.classe, m.periode)
        .await
        .unwrap();
    assert_eq!(v.arrondi, "dixieme");
    let l = v.lignes.iter().find(|l| l.eleve_id == a).unwrap();
    let idx = v
        .matieres
        .iter()
        .position(|x| x.matiere_id == m.maths)
        .unwrap();
    assert_eq!(l.moyennes[idx], Some(16.0));
    assert_eq!(l.moyenne_generale, Some(14.6));
    // Effacer une cellule (période ouverte) : statut « vide ».
    let rap = ent
        .saisir_grille_for_actor(
            etab,
            prof,
            "prof",
            dabs.id,
            &SaisieGrilleBody {
                resultats: vec![r(a, "vide", None)],
            },
        )
        .await
        .unwrap();
    assert_eq!(rap.inchanges + rap.enregistres, 1);
}

// ─── 5. Bout en bout (V3b) : la grille V3 écrit, tous les lecteurs lisent la même moyenne ─────────────────

/// Une note saisie dans la grille V3 puis publiée apparaît au relevé de la famille, à la lecture historique (mobile), à la
/// vue de classe, au conseil et au bulletin, avec la MÊME moyenne ; non publiée, elle n'apparaît nulle part côté famille ni
/// élève (relevé, notes, moyennes, bulletin) — et l'ancienne table (archive) n'a rien reçu.
#[tokio::test]
async fn e2e_v3b_une_note_saisie_puis_publiee_est_lue_partout_avec_la_meme_moyenne() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, prof, dir, a) = (
        m.etab,
        cast.prof.user_id,
        cast.direction.user_id,
        m.eleves[0],
    );
    let lea = cast.parent_lea.user_id;
    let d1 = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Contrôle e2e", 1.0, 20.0),
        )
        .await
        .unwrap();
    let d2 = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Interro non publiée", 2.0, 10.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d1.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(14.5))],
        },
    )
    .await
    .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d2.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(5.0))],
        },
    )
    .await
    .unwrap();
    // Non publiée : rien côté famille.
    let rel = ent
        .releve_eleve_for_actor(etab, lea, "parent", a, m.periode)
        .await
        .unwrap();
    assert!(
        rel.matieres
            .iter()
            .all(|x| x.evaluations.is_empty() && x.moyenne.is_none()),
        "{rel:?}"
    );
    assert!(rel.moyenne_generale.is_none());
    assert!(
        ent.notes_for_eleve(etab, a).await.unwrap().is_empty(),
        "la lecture historique ne montre aucune note non publiée"
    );
    assert!(ent
        .moyennes_eleve_periode(etab, a, m.periode)
        .await
        .unwrap()
        .is_empty());
    let fam = ent
        .eva_v1_moyennes_famille_for_actor(etab, lea, "parent", a, m.periode_eva)
        .await
        .unwrap();
    assert!(
        fam.generale.affichee_m.is_none()
            && fam.matieres.iter().all(|x| x.moyenne.affichee_m.is_none())
    );
    // Le personnel, lui, voit tout : (14,5 × 1 + 10 × 2) / 3 = 11,5 (le calcul est exact).
    let vue = |v: VueClasseDto| {
        v.lignes
            .into_iter()
            .find(|l| l.eleve_id == a)
            .unwrap()
            .moyenne_generale
    };
    assert_eq!(
        vue(ent
            .vue_classe_for_actor(etab, dir, "direction", m.classe, m.periode)
            .await
            .unwrap()),
        Some(11.5)
    );
    // Publication du seul premier contrôle : la famille voit 14,5, partout la même valeur.
    ent.publier_devoir_for_actor(etab, prof, "prof", d1.id)
        .await
        .unwrap();
    let rel = ent
        .releve_eleve_for_actor(etab, lea, "parent", a, m.periode)
        .await
        .unwrap();
    let rm = rel
        .matieres
        .iter()
        .find(|x| x.matiere_id == m.maths)
        .unwrap();
    assert_eq!(
        (rm.evaluations.len(), rm.moyenne, rel.moyenne_generale),
        (1, Some(14.5), Some(14.5))
    );
    let hist = ent
        .moyennes_eleve_periode(etab, a, m.periode)
        .await
        .unwrap();
    assert_eq!(
        hist.iter()
            .find(|x| x.matiere_id == m.maths)
            .map(|x| x.moyenne_sur_20),
        Some(14.5)
    );
    let fam = ent
        .eva_v1_moyennes_famille_for_actor(etab, lea, "parent", a, m.periode_eva)
        .await
        .unwrap();
    assert_eq!(fam.generale.affichee_m, Some(14_500));
    assert_eq!(ent.notes_for_eleve(etab, a).await.unwrap().len(), 1);
    // Publication du second : la même moyenne partout (vue de classe, relevé, lecture historique, grille V3).
    ent.publier_devoir_for_actor(etab, prof, "prof", d2.id)
        .await
        .unwrap();
    let rel = ent
        .releve_eleve_for_actor(etab, lea, "parent", a, m.periode)
        .await
        .unwrap();
    assert_eq!(rel.moyenne_generale, Some(11.5));
    assert_eq!(
        vue(ent
            .vue_classe_for_actor(etab, dir, "direction", m.classe, m.periode)
            .await
            .unwrap()),
        Some(11.5)
    );
    let g = grille_v3(&ent, &m, etab, prof, "prof").await.unwrap();
    assert_eq!(
        g.eleves.iter().find(|l| l.eleve_id == a).unwrap().moyenne_m,
        Some(11_500)
    );
    let hist = ent
        .moyennes_eleve_periode(etab, a, m.periode)
        .await
        .unwrap();
    assert_eq!(
        hist.iter()
            .find(|x| x.matiere_id == m.maths)
            .map(|x| x.moyenne_sur_20),
        Some(11.5)
    );
    // Une troisième évaluation, saisie mais NON publiée : le personnel la voit (vue de classe, conseil), jamais la famille
    // ni le bulletin — « une note non publiée n'apparaît nulle part côté famille/élève ».
    let d3 = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Brouillon", 10.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d3.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(20.0))],
        },
    )
    .await
    .unwrap();
    // (14,5 × 1 + 10 × 2 + 20 × 10) / 13 = 18,04 pour le personnel ; 11,5 pour la famille.
    assert_eq!(
        vue(ent
            .vue_classe_for_actor(etab, dir, "direction", m.classe, m.periode)
            .await
            .unwrap()),
        Some(18.04)
    );
    assert_eq!(
        ent.releve_eleve_for_actor(etab, lea, "parent", a, m.periode)
            .await
            .unwrap()
            .moyenne_generale,
        Some(11.5)
    );
    assert_eq!(
        ent.notes_for_eleve(etab, a).await.unwrap().len(),
        2,
        "la lecture historique ne montre pas la note non publiée"
    );
    // Conseil (personnel) : la préparation lit tout, comme la vue de classe.
    let conseil = ent
        .creer_conseil_eva_for_actor(
            etab,
            dir,
            "direction",
            &CreerConseilBody {
                classe_id: m.classe,
                periode_id: m.periode,
                jour: today_utc(),
                heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
                lieu: "Salle e2e".into(),
            },
        )
        .await
        .unwrap();
    let prep = ent
        .preparation_conseil_for_actor(etab, prof, "prof", conseil.id)
        .await
        .unwrap();
    assert_eq!(
        prep.eleves
            .iter()
            .find(|e| e.eleve_id == a)
            .unwrap()
            .moyenne_generale,
        Some(18.04)
    );
    // Bulletin (document visible des familles) : période fermée, génération ; la moyenne est celle de la famille, la
    // note non publiée n'y entre pas.
    statut(&ent, &cast, &m, "fermee").await;
    let gen_body = GenererBulletinsBody {
        classe_id: m.classe,
        periode_id: m.periode,
        motif: None,
        sans_conseil: false,
    };
    let v1 = ent
        .generer_bulletins_for_actor(etab, dir, "direction", &gen_body)
        .await
        .unwrap();
    let bul = v1.bulletins.iter().find(|x| x.eleve_id == a).unwrap().id;
    assert_eq!(
        ent.bulletin_detail_for_actor(etab, dir, "direction", bul)
            .await
            .unwrap()
            .contenu
            .moyenne_generale,
        Some(11.5)
    );
    // V3c (M4) : la direction est prévenue qu'une évaluation de la période n'a JAMAIS été publiée (ses notes ne sont pas dans
    // les moyennes imprimées) ; cette alerte ne vit que dans le rapport de génération, jamais dans le bulletin.
    assert_eq!(v1.alertes.len(), 1, "{:?}", v1.alertes);
    assert!(
        v1.alertes[0].contains("Brouillon") && v1.alertes[0].contains("jamais publiée"),
        "{:?}",
        v1.alertes
    );
    // Une fois publiée, la même évaluation entre partout, avec la même moyenne.
    statut(&ent, &cast, &m, "ouverte").await;
    ent.publier_devoir_for_actor(etab, prof, "prof", d3.id)
        .await
        .unwrap();
    assert_eq!(
        ent.releve_eleve_for_actor(etab, lea, "parent", a, m.periode)
            .await
            .unwrap()
            .moyenne_generale,
        Some(18.04)
    );
    assert_eq!(
        vue(ent
            .vue_classe_for_actor(etab, dir, "direction", m.classe, m.periode)
            .await
            .unwrap()),
        Some(18.04)
    );
    let (n_archive,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_note_archive WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(a)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        n_archive, 0,
        "rien n'a été écrit dans l'ancienne table : la grille V3 écrit dans eva_* seul"
    );
}

/// Écrans « Réglages des notes » : coefficient par niveau avec exception par classe (lu par le moteur), hors
/// moyenne générale, retrait d'une exception ; règles de l'année au-delà de l'arrondi.
#[tokio::test]
async fn coefficients_par_niveau_et_regles_completes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir) = (m.etab, cast.direction.user_id);
    let niveau = Uuid::new_v4();
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Quatrième')")
        .bind(niveau).bind(etab).bind(format!("N{}", &niveau.simple().to_string()[..8]))
        .execute(&mut *tx).await.unwrap();
    sqlx::query("UPDATE ent_classe SET niveau_id = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(m.classe)
        .bind(niveau)
        .execute(&mut *tx)
        .await
        .unwrap();
    // Exception de classe posée il y a dix jours sur le français (aucun résultat : permis).
    sqlx::query(
        "INSERT INTO eva_coefficient_matiere (id, etablissement_id, annee_id, matiere_id, classe_id, coef, valable_du)
         SELECT $1, $2, c.annee_id, $3, c.id, 5, ent_aujourdhui() - 10 FROM ent_classe c WHERE c.id = $4",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(m.francais).bind(m.classe)
    .execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();

    let par_niveau = |coef: f64, hors: bool| CoefMatiereBody {
        niveau_id: Some(niveau),
        matiere_id: m.maths,
        coef,
        hors_moyenne_generale: Some(hors),
        ..Default::default()
    };
    assert!(matches!(
        ent.definir_coef_matiere_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            &par_niveau(2.0, false)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    ent.definir_coef_matiere_for_actor(etab, dir, "direction", &par_niveau(2.0, true))
        .await
        .unwrap();
    // Les deux cibles à la fois : refusé.
    assert!(matches!(
        ent.definir_coef_matiere_for_actor(
            etab,
            dir,
            "direction",
            &CoefMatiereBody {
                classe_id: Some(m.classe),
                ..par_niveau(2.0, false)
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Erreur de saisie : corrigée le jour même sur la même ligne, avec une trace ; un UPDATE direct reste refusé.
    ent.definir_coef_matiere_for_actor(etab, dir, "direction", &par_niveau(3.0, true))
        .await
        .unwrap();
    ent.definir_coef_matiere_for_actor(etab, dir, "direction", &par_niveau(2.0, true))
        .await
        .unwrap();
    let traces: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT corrige_par FROM eva_coefficient_correction WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(traces, vec![(dir,), (dir,)]);
    assert!(sqlx::query("UPDATE eva_coefficient_matiere SET coef = 9 WHERE etablissement_id = $1 AND niveau_id = $2")
        .bind(etab).bind(niveau).execute(ent.pool_verif()).await.is_err());
    // Un bulletin publié depuis la saisie fige le coefficient.
    let (periode, bulletin) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_note_periode (id, etablissement_id, code, libelle, date_debut, date_fin) VALUES ($1, $2, $3, 'T', ent_aujourdhui() - 30, ent_aujourdhui() + 30)")
        .bind(periode).bind(etab).bind(format!("C{}", &periode.simple().to_string()[..8]))
        .execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_bulletin (id, etablissement_id, eleve_id, periode_id, version, statut, contenu, empreinte, storage_key, octets, genere_par_user_id, publie_le) VALUES ($1, $2, $3, $4, 1, 'publie', '{}'::jsonb, 'x', 'x', 1, $5, now())")
        .bind(bulletin).bind(etab).bind(cast.eleve_lea_id).bind(periode).bind(dir)
        .execute(ent.pool_verif()).await.unwrap();
    assert!(matches!(
        ent.definir_coef_matiere_for_actor(etab, dir, "direction", &par_niveau(4.0, true))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let lu = ent
        .coefficients_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(lu.niveaux.iter().any(|n| n.id == niveau));
    assert!(lu
        .classes
        .iter()
        .any(|c| c.id == m.classe && c.niveau_id == Some(niveau)));
    assert!(lu.lignes.iter().any(|l| l.niveau_id == Some(niveau)
        && l.matiere_id == m.maths
        && l.coef == 2.0
        && l.hors_moyenne_generale));
    assert!(lu
        .lignes
        .iter()
        .any(|l| l.classe_id == Some(m.classe) && l.matiere_id == m.francais && l.coef == 5.0));
    // Retrait de l'exception : la ligne est close la veille, pas effacée.
    ent.definir_coef_matiere_for_actor(
        etab,
        dir,
        "direction",
        &CoefMatiereBody {
            classe_id: Some(m.classe),
            matiere_id: m.francais,
            retirer: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let lu = ent
        .coefficients_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(!lu
        .lignes
        .iter()
        .any(|l| l.classe_id == Some(m.classe) && l.matiere_id == m.francais));

    // L'arrêt automatique se coupe, et un corps sans ce champ ne le rallume pas.
    let regles = ent
        .regles_calcul_for_actor(etab, "direction")
        .await
        .unwrap();
    assert_eq!(regles.arret_auto, Some(true));
    let coupe = ReglesCalculDto {
        arrondi: regles.arrondi.clone(),
        arret_auto: Some(false),
        ..Default::default()
    };
    let lu = ent
        .definir_regles_calcul_for_actor(etab, dir, "direction", &coupe)
        .await
        .unwrap();
    assert_eq!(lu.arret_auto, Some(false));
    let muet = ReglesCalculDto {
        arrondi: regles.arrondi.clone(),
        ..Default::default()
    };
    let lu = ent
        .definir_regles_calcul_for_actor(etab, dir, "direction", &muet)
        .await
        .unwrap();
    assert_eq!(lu.arret_auto, Some(false));

    // Règles : un champ absent garde sa valeur.
    let avant = ent
        .regles_calcul_for_actor(etab, "direction")
        .await
        .unwrap();
    let saisie = |non_rendu: &str, bonus: &str, seuil: Option<f64>| ReglesCalculDto {
        arrondi: avant.arrondi.clone(),
        non_rendu: Some(non_rendu.into()),
        bonus: Some(bonus.into()),
        bonus_seuil: seuil,
        ..Default::default()
    };
    assert!(matches!(
        ent.definir_regles_calcul_for_actor(
            etab,
            dir,
            "direction",
            &saisie("zero", "points_au_dessus", None)
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let lu = ent
        .definir_regles_calcul_for_actor(
            etab,
            dir,
            "direction",
            &saisie("zero", "points_au_dessus", Some(10.0)),
        )
        .await
        .unwrap();
    assert_eq!(
        (lu.non_rendu.as_deref(), lu.bonus.as_deref(), lu.bonus_seuil),
        (Some("zero"), Some("points_au_dessus"), Some(10.0))
    );
    assert_eq!(
        (lu.generale, lu.annuelle),
        (avant.generale.clone(), avant.annuelle.clone())
    );
    // Remise en l'état : l'année courante est partagée par les autres tests.
    ent.definir_regles_calcul_for_actor(etab, dir, "direction", &avant)
        .await
        .unwrap();
}
