//! Import STS-web (socle 9, lot X6, expérimental) : `POST /imports/sts-agents/apercu` et
//! `POST /imports/sts-agents/appliquer` (droit `personnels.gerer`).
//!
//! Sans état : l'application relit le fichier et **réévalue** chaque individu au moment d'écrire
//! (une saisie faite entre-temps n'est jamais écrasée). Seuls les individus sans correspondance
//! et sans homonyme dans le fichier sont créés, par la commande du socle 6 ; tout le reste est
//! laissé « à trancher » : aucune fusion ni création automatique d'une personne qui existe peut-être.

use std::collections::HashSet;

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use base64::Engine as _;
use ent_echanges::sts::{controler_uai, decoder_xml, homonymes, lire, IndividuSts, RefusIdentite};
use ent_types::personnels::{
    ApercuStsDto, AvertissementStsDto, CorrespondanceAgentDto, CreerAgentBody,
    IdentifiantAgentBody, ImportStsBody, LigneStsDto, PersonneAgentBody, RapportStsDto,
    ResultatImportStsDto, TypeStsDto,
};

use crate::auth::EntSession;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

const XML_MAX: usize = 6 * 1024 * 1024;

fn refus(m: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, m.into())
}

struct Evalue {
    rapport: RapportStsDto,
    individus: Vec<IndividuSts>,
    homonymes: std::collections::HashSet<String>,
}

async fn lire_et_controler(state: &AppState, s: &EntSession, b: &ImportStsBody) -> Res<Evalue> {
    let (uai_sites, annee_courante) = state
        .ent
        .contexte_import_sts_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map_err(crate::routes::map_db)?;
    // Décodage et analyse hors des fils du serveur : plusieurs mégaoctets de XML.
    let fichier_b64 = b.xml_b64.clone();
    let ent = state.ent.clone();
    let lecture = tokio::task::spawn_blocking(move || {
        let octets = base64::engine::general_purpose::STANDARD
            .decode(fichier_b64.trim())
            .map_err(|_| refus("contenu base64 invalide"))?;
        if octets.len() > XML_MAX {
            return Err((
                StatusCode::PAYLOAD_TOO_LARGE,
                "fichier trop volumineux (6 Mo au plus)".to_string(),
            ));
        }
        ent.analyser_echange("sts.xml", &octets)
            .map_err(crate::routes::map_db)?;
        let xml = decoder_xml(&octets).map_err(|e| refus(e.to_string()))?;
        lire(&xml).map_err(|e| refus(e.to_string()))
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "lecture du fichier interrompue".to_string(),
        )
    })??;
    let mut r = lecture.rapport;
    let uai_confirmee = match controler_uai(r.uai.as_deref(), &uai_sites) {
        Ok(c) => c,
        Err(RefusIdentite::UaiEtrangere) => {
            return Err(refus(
                "refusé : ce fichier porte l'UAI d'un autre établissement. Rien n'a été conservé.",
            ))
        }
        Err(RefusIdentite::UaiMalFormee) => return Err(refus("refusé : UAI du fichier illisible")),
    };
    if r.uai.is_none() {
        r.notes.push("Le fichier ne porte pas d'UAI : impossible de vérifier qu'il s'agit de votre établissement.".into());
    } else if !uai_confirmee {
        r.notes.push("L'UAI de l'établissement n'est pas renseignée dans la structure : impossible de vérifier que le fichier est bien le vôtre.".into());
    }
    if r.annee.is_none() {
        r.notes.push("Le fichier n'indique pas son année scolaire de façon lisible : vérifiez qu'il s'agit de l'export de l'année voulue.".into());
    }
    if let (Some(f), Some(c)) = (r.annee, annee_courante) {
        if f != c && !b.annee_differente_autorisee {
            return Err(refus(format!(
                "refusé : le fichier est de l'année {f}-{}, l'année courante est {c}-{}. Cochez la préparation d'une autre année pour continuer.",
                f + 1,
                c + 1
            )));
        }
    }
    let n = |v: usize| i32::try_from(v).unwrap_or(i32::MAX);
    let rapport = RapportStsDto {
        uai: r.uai,
        uai_confirmee,
        annee: r.annee,
        nb_individus_lus: n(r.nb_individus_lus),
        nb_sans_nom: n(r.nb_sans_nom),
        nb_doublons_ignores: n(r.nb_doublons_ignores),
        nb_homonymes_dans_le_fichier: n(r.nb_homonymes_dans_le_fichier),
        par_type: r
            .par_type
            .into_iter()
            .map(|(t, k)| TypeStsDto {
                type_individu: t,
                nombre: n(k),
            })
            .collect(),
        nb_avertissements: n(r.nb_avertissements),
        avertissements: r
            .avertissements
            .into_iter()
            .map(|a| AvertissementStsDto {
                code: a.code.into(),
                message: a.message,
                id_sts: a.id_sts,
            })
            .collect(),
        notes: r.notes,
    };
    let homonymes = homonymes(&lecture.individus);
    Ok(Evalue {
        rapport,
        individus: lecture.individus,
        homonymes,
    })
}

fn personne(i: &IndividuSts) -> PersonneAgentBody {
    PersonneAgentBody {
        nom: i.nom.clone(),
        prenom: i.prenom.clone(),
        civilite: i.civilite.clone(),
        ..Default::default()
    }
}

/// Personnes déjà connues sous le **nom de naissance** de chaque individu (vide s'il n'y en a
/// pas d'autre que le nom repris).
async fn sous_nom_de_naissance(
    state: &AppState,
    s: &EntSession,
    individus: &[IndividuSts],
) -> Res<Vec<Vec<CorrespondanceAgentDto>>> {
    let recherches: Vec<PersonneAgentBody> = individus
        .iter()
        .filter_map(|i| {
            i.nom_naissance.as_ref().map(|n| PersonneAgentBody {
                nom: n.clone(),
                ..personne(i)
            })
        })
        .collect();
    let mut trouvees = state
        .ent
        .correspondances_agents_pour_import_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &recherches,
        )
        .await
        .map_err(crate::routes::map_db)?
        .into_iter();
    Ok(individus
        .iter()
        .map(|i| match i.nom_naissance {
            Some(_) => trouvees.next().unwrap_or_default(),
            None => Vec::new(),
        })
        .collect())
}

async fn deja_rattache(state: &AppState, s: &EntSession, id_sts: &str) -> Res<bool> {
    Ok(state
        .ent
        .agent_par_identifiant(s.etablissement_id, "sts", id_sts)
        .await
        .map_err(crate::routes::map_db)?
        .is_some())
}

pub async fn apercu(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ImportStsBody>,
) -> Res<Json<ApercuStsDto>> {
    let e = lire_et_controler(&state, &s, &b).await?;
    let personnes: Vec<PersonneAgentBody> = e.individus.iter().map(personne).collect();
    let corr = state
        .ent
        .correspondances_agents_pour_import_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &personnes,
        )
        .await
        .map_err(crate::routes::map_db)?;
    let naissance = sous_nom_de_naissance(&state, &s, &e.individus).await?;
    // Même règle qu'à l'application : un agent déjà rattaché à cet identifiant n'est pas « nouveau ».
    let mut connus = HashSet::new();
    for i in &e.individus {
        if deja_rattache(&state, &s, &i.id_sts).await? {
            connus.insert(i.id_sts.clone());
        }
    }
    let mut nb_nouveaux = 0;
    let lignes: Vec<LigneStsDto> = e
        .individus
        .iter()
        .zip(corr.into_iter().zip(naissance))
        .map(|(i, (mut c, autres))| {
            for a in autres {
                if !c.iter().any(|x| x.personne_id == a.personne_id) {
                    c.push(a);
                }
            }
            let homonyme = e.homonymes.contains(&i.id_sts);
            let nouveau = c.is_empty() && !homonyme && !connus.contains(&i.id_sts);
            if nouveau {
                nb_nouveaux += 1;
            }
            LigneStsDto {
                id_sts: i.id_sts.clone(),
                type_individu: i.type_individu.clone(),
                nom: i.nom.clone(),
                prenom: i.prenom.clone(),
                statut: if nouveau { "nouveau" } else { "a_trancher" }.into(),
                homonyme_dans_le_fichier: homonyme,
                correspondances: c,
            }
        })
        .collect();
    let nb_a_trancher = i32::try_from(lignes.len()).unwrap_or(i32::MAX) - nb_nouveaux;
    Ok(Json(ApercuStsDto {
        rapport: e.rapport,
        nb_nouveaux,
        nb_a_trancher,
        lignes,
    }))
}

pub async fn appliquer(
    State(state): State<AppState>,
    s: EntSession,
    Json(b): Json<ImportStsBody>,
) -> Res<Json<ResultatImportStsDto>> {
    use ent_db::ResultatCreationAgent;
    let e = lire_et_controler(&state, &s, &b).await?;
    let naissance = sous_nom_de_naissance(&state, &s, &e.individus).await?;
    let (mut crees, mut a_trancher, mut echecs) = (0, 0, 0);
    for (i, deja) in e.individus.iter().zip(naissance) {
        // Déjà rattaché à cet identifiant STS (réimport, nom changé depuis) : jamais un doublon.
        let connu = deja_rattache(&state, &s, &i.id_sts).await?;
        if connu || e.homonymes.contains(&i.id_sts) || !deja.is_empty() {
            a_trancher += 1;
            continue;
        }
        let corps = CreerAgentBody {
            personne: Some(personne(i)),
            confirmer_nouvelle: false,
            ..Default::default()
        };
        match state
            .ent
            .creer_agent_for_actor(s.etablissement_id, s.user_id, &s.role, &corps)
            .await
        {
            Ok(ResultatCreationAgent::Cree(cree)) => {
                crees += 1;
                // Sans cet identifiant, l'import de la structure ne retrouve pas l'enseignant et
                // il faudrait le saisir à la main sur chaque fiche.
                let identifiant = IdentifiantAgentBody {
                    systeme: "sts".into(),
                    valeur: i.id_sts.clone(),
                };
                if state
                    .ent
                    .ajouter_identifiant_agent_for_actor(
                        s.etablissement_id,
                        s.user_id,
                        &s.role,
                        cree.agent_id,
                        &identifiant,
                    )
                    .await
                    .is_err()
                {
                    echecs += 1;
                }
            }
            Ok(ResultatCreationAgent::AConfirmer(_)) => a_trancher += 1,
            Err(ent_db::EntDbError::Forbidden) => {
                return Err((StatusCode::FORBIDDEN, "accès refusé".into()))
            }
            Err(_) => echecs += 1,
        }
    }
    Ok(Json(ResultatImportStsDto {
        nb_crees: crees,
        nb_a_trancher: a_trancher,
        nb_echecs: echecs,
    }))
}
