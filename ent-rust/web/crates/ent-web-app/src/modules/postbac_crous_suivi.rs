//! Socle 51, lot PBA5 (suite) : réglage de l'établissement et suivi d'assiduité des boursiers (sections de
//! `/web/postbac/crous`), et libre-service de l'étudiant (`/web/postbac/mon-dossier-bourse`). Le serveur juge tout.

use ent_web_api::cahier_types::FichierDepotBody;
use ent_web_api::{BoursierSuiviApi, MonDossierBourseApi, ReglageBourseApi};
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::postbac_crous::{libelle_issue, libelle_nature, DepotPiece};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_MA_BOURSE: &str = "/web/postbac/mon-dossier-bourse";

/// Présence d'un boursier, en texte.
pub fn phrase_presence(b: &BoursierSuiviApi) -> String {
    match b.presence_pct {
        Some(p) => format!(
            "présence {p} % ({} demi-journée(s) manquée(s) sans justification sur {})",
            b.manquees, b.attendues
        ),
        None => "aucune demi-journée constatée sur la période".to_string(),
    }
}

/// Ce qui appelle une action, du plus pressant au moins pressant.
pub fn alertes(b: &BoursierSuiviApi) -> Vec<String> {
    let mut l = Vec::new();
    if b.sous_seuil {
        l.push(if b.signalable {
            "Sous le seuil".to_string()
        } else {
            "Sous le seuil, absences de moins d'un mois".to_string()
        });
    }
    if !b.deja_signale {
        if let Some(d) = b.apprenti_depuis {
            l.push(format!(
                "En apprentissage depuis le {}",
                d.format("%d/%m/%Y")
            ));
        }
        if let Some(d) = b.parti_le {
            l.push(format!("Parti le {}", d.format("%d/%m/%Y")));
        }
    }
    l
}

/// Lit les quatre réglages saisis ; les bornes sont jugées par le serveur.
pub fn reglage_saisi(
    seuil: &str,
    periode: &str,
    justificatif: &str,
    information: &str,
    conservation: &str,
) -> Result<ReglageBourseApi, String> {
    let n = |s: &str| {
        s.trim()
            .parse::<i32>()
            .map_err(|_| "Saisissez des nombres entiers.".to_string())
    };
    Ok(ReglageBourseApi {
        seuil_presence_pct: n(seuil)?,
        periode_jours: n(periode)?,
        delai_justificatif_jours: n(justificatif)?,
        delai_information_jours: n(information)?,
        conservation_listes_ans: n(conservation)?,
    })
}

#[component]
pub fn SuiviBoursiers(annee: Uuid) -> impl IntoView {
    let a_traiter = RwSignal::new(true);
    let suivi = LocalResource::new(move || async move {
        session::client().postbac_boursiers_suivi(annee).await
    });
    view! {
        <section class="fgc-section" aria-labelledby="pc-suivi">
            <h2 id="pc-suivi" class="vs-section-titre">"Assiduité des boursiers"</h2>
            <label><input type="checkbox" prop:checked=move || a_traiter.get() on:change=move |ev| a_traiter.set(event_target_checked(&ev))/>" Seulement les situations à traiter"</label>
            <div class="fgc-actions"><Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| suivi.refetch())>"Actualiser"</Bouton></div>
            {move || match suivi.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| suivi.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let total = l.len();
                    let seulement = a_traiter.get();
                    let l: Vec<BoursierSuiviApi> = l.into_iter().filter(|b| !seulement || !alertes(b).is_empty()).collect();
                    if l.is_empty() {
                        view! { <EtatVide titre="Rien à traiter" message="Aucun boursier sous le seuil ni en changement de situation."/> }.into_any()
                    } else {
                        view! {
                            <p>{format!("{} affiché(s) sur {total} boursier(s).", l.len())}</p>
                            <ul>
                                {l.into_iter().map(|b| {
                                    let texte = format!("{} {} : {}", b.nom, b.prenom, phrase_presence(&b));
                                    view! {
                                        <li>
                                            {texte}" "
                                            {alertes(&b).into_iter().map(|a| view! { <Badge libelle=a ton=TonEtat::Neutre/> }).collect_view()}
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }
                }
            }}
        </section>
        <Reglage apres=Callback::new(move |_| suivi.refetch())/>
    }
}

/// Réglage de l'établissement : lisible par la vie scolaire, modifiable par la direction (refus du serveur sinon).
#[component]
fn Reglage(apres: Callback<()>) -> impl IntoView {
    let seuil = RwSignal::new(String::new());
    let periode = RwSignal::new(String::new());
    let justificatif = RwSignal::new(String::new());
    let information = RwSignal::new(String::new());
    let conservation = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let lu = LocalResource::new(|| async { session::client().postbac_bourse_reglage().await });
    Effect::new(move |_| {
        if let Some(Ok(r)) = lu.get() {
            seuil.set(r.seuil_presence_pct.to_string());
            periode.set(r.periode_jours.to_string());
            justificatif.set(r.delai_justificatif_jours.to_string());
            information.set(r.delai_information_jours.to_string());
            conservation.set(r.conservation_listes_ans.to_string());
        }
    });
    let ecr = Ecriture::nouveau(Callback::new(move |_| {
        lu.refetch();
        apres.run(());
    }));
    let enregistrer = move |_| {
        let r = match reglage_saisi(
            &seuil.get_untracked(),
            &periode.get_untracked(),
            &justificatif.get_untracked(),
            &information.get_untracked(),
            &conservation.get_untracked(),
        ) {
            Ok(r) => r,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecr.lancer(async move {
            session::client().postbac_bourse_reglage_ecrire(r).await?;
            Ok("Réglage enregistré.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <details>
            <summary>"Réglage de l'établissement (direction)"</summary>
            <div class="fgc-formulaire">
                <ChampTexte id="pr-seuil".to_string() libelle="Présence minimale (%)" valeur=seuil aide="80 par défaut."/>
                <ChampTexte id="pr-periode".to_string() libelle="Période observée (jours)" valeur=periode aide="30 par défaut."/>
                <ChampTexte id="pr-justif".to_string() libelle="Délai de réponse au justificatif (jours)" valeur=justificatif aide="8 par défaut."/>
                <ChampTexte id="pr-info".to_string() libelle="Délai après information, avant signature (jours)" valeur=information aide="8 par défaut ; 0 : aucun."/>
                <ChampTexte id="pr-conservation".to_string() libelle="Conservation des listes CROUS (années)" valeur=conservation aide="3 par défaut ; ensuite elles sont effacées."/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions"><Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(enregistrer)>"Enregistrer le réglage"</Bouton></div>
            </div>
        </details>
    }
}

/// Lien affiché à l'accueil de l'étudiant qui a un dossier de boursier.
#[component]
pub fn LienMaBourse() -> impl IntoView {
    let droits = crate::noyau::coquille::use_droits();
    let dossier = LocalResource::new(move || {
        let concerne = droits.get().mes_absences;
        async move {
            concerne
                && session::client()
                    .postbac_mon_dossier_bourse()
                    .await
                    .is_ok_and(|d| !d.vide())
        }
    });
    view! {
        {move || (dossier.get() == Some(true)).then(|| view! {
            <p><a href=ADRESSE_MA_BOURSE>"Mon assiduité de boursier : demandes, informations et destinataires"</a></p>
        })}
    }
}

#[component]
pub fn PageMaBourse() -> impl IntoView {
    let dossier =
        LocalResource::new(|| async { session::client().postbac_mon_dossier_bourse().await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| dossier.refetch()));
    view! {
        <Title text="Mon assiduité de boursier"/>
        <EnTetePage
            surtitre="Post-bac".to_string()
            titre="Mon assiduité de boursier".to_string()
            sous_titre="Répondre aux demandes de justificatif et aux informations avant la liste CROUS.".to_string()
        />
        <RetourEcriture ecriture=ecr/>
        {move || match dossier.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
            Some(Ok(d)) if d.vide() => view! { <EtatVide titre="Rien à signaler" message="Vous n'êtes pas déclaré boursier et aucune demande ne vous concerne."/> }.into_any(),
            Some(Ok(d)) => view! { <Dossier dossier=d ecriture=ecr/> }.into_any(),
        }}
    }
}

/// Zone de réponse écrite (une seule réponse possible).
#[component]
fn Reponse(
    id: String,
    libelle: &'static str,
    ecriture: Ecriture,
    envoyer: Callback<String>,
) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    view! {
        <ChampTexte id=id libelle=libelle valeur=texte aide="2000 caractères au plus ; une seule réponse."/>
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let t = texte.get_untracked();
                if !t.trim().is_empty() {
                    envoyer.run(t);
                }
            })>"Envoyer"</Bouton>
        </div>
    }
}

#[component]
fn Dossier(dossier: MonDossierBourseApi, ecriture: Ecriture) -> impl IntoView {
    let majeur = dossier.majeur;
    view! {
        <section class="fgc-section" aria-labelledby="mb-just">
            <h2 id="mb-just" class="vs-section-titre">"Demandes de justificatif"</h2>
            {dossier.demandes.is_empty().then(|| view! { <p>"Aucune demande."</p> })}
            <ul>
                {dossier.demandes.into_iter().map(|d| {
                    let id = d.id;
                    let etat = match &d.issue {
                        Some(i) => libelle_issue(i),
                        None if d.repondue => "Réponse reçue, en cours d'examen",
                        None => "Réponse attendue",
                    };
                    let ouverte = d.issue.is_none() && !d.repondue;
                    let sans_piece = d.issue.is_none() && !d.piece;
                    view! {
                        <li>
                            {format!("À rendre avant le {} ", d.echeance.format("%d/%m/%Y"))}
                            <Badge libelle=etat ton=TonEtat::Neutre/>
                            {d.reponse_texte.map(|t| view! { <p>"Votre réponse : "{t}</p> })}
                            {ouverte.then(|| view! {
                                <Reponse id=format!("mb-j-{id}") libelle="Votre réponse" ecriture=ecriture envoyer=Callback::new(move |t: String| {
                                    ecriture.lancer(async move {
                                        session::client().postbac_mon_justificatif(id, &t).await?;
                                        Ok("Réponse envoyée.".to_string())
                                    });
                                })/>
                            })}
                            {d.piece.then(|| view! { <p>"Pièce jointe reçue."</p> })}
                            {sans_piece.then(|| view! {
                                <DepotPiece id=format!("mb-p-{id}") libelle="Joindre votre justificatif (PDF ou image)" envoyer=Callback::new(move |f: FichierDepotBody| {
                                    ecriture.lancer(async move {
                                        session::client().postbac_mon_justificatif_piece(id, f).await?;
                                        Ok("Pièce envoyée.".to_string())
                                    });
                                })/>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
        <section class="fgc-section" aria-labelledby="mb-info">
            <h2 id="mb-info" class="vs-section-titre">"Liste transmise au CROUS"</h2>
            {dossier.informations.is_empty().then(|| view! { <p>"Aucune information."</p> })}
            <ul>
                {dossier.informations.into_iter().map(|i| {
                    let id = i.id;
                    let ouverte = i.observation.is_none() && !i.liste_signee;
                    view! {
                        <li>
                            {format!(
                                "{}, fait du {}. Informé le {} ; observations attendues jusqu'au {}.",
                                libelle_nature(&i.nature),
                                i.date_fait.format("%d/%m/%Y"),
                                i.informe_le.format("%d/%m/%Y"),
                                i.repondre_avant.format("%d/%m/%Y"),
                            )}
                            {i.liste_signee.then(|| view! { " "<Badge libelle="Liste signée" ton=TonEtat::Neutre/> })}
                            {i.observation.map(|t| view! { <p>"Vos observations : "{t}</p> })}
                            {ouverte.then(|| view! {
                                <Reponse id=format!("mb-o-{id}") libelle="Vos observations" ecriture=ecriture envoyer=Callback::new(move |t: String| {
                                    ecriture.lancer(async move {
                                        session::client().postbac_mon_observation(id, &t).await?;
                                        Ok("Observations envoyées.".to_string())
                                    });
                                })/>
                            })}
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
        {majeur.then(|| view! {
            <section class="fgc-section" aria-labelledby="mb-dest">
                <h2 id="mb-dest" class="vs-section-titre">"Qui d'autre est prévenu"</h2>
                <p>"Vous êtes seul destinataire de ces avis. Vous pouvez désigner un responsable, et retirer ce choix à tout moment."</p>
                {dossier.personnes.is_empty().then(|| view! { <p>"Aucun responsable rattaché à votre dossier."</p> })}
                <ul>
                    {dossier.personnes.into_iter().map(|p| {
                        let (uid, designation) = (p.user_id, p.designation_id);
                        view! {
                            <li>
                                {p.nom}" "
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    ecriture.lancer(async move {
                                        match designation {
                                            Some(d) => session::client().postbac_designation_revoquer(d).await?,
                                            None => session::client().postbac_designer(uid).await?,
                                        }
                                        Ok("Destinataires mis à jour.".to_string())
                                    });
                                })>{if designation.is_some() { "Retirer" } else { "Désigner" }}</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boursier() -> BoursierSuiviApi {
        BoursierSuiviApi {
            eleve_id: Uuid::nil(),
            nom: "Martin".into(),
            prenom: "Léa".into(),
            source: "secretariat".into(),
            attendues: 10,
            manquees: 4,
            presence_pct: Some(60),
            sous_seuil: true,
            premiere_absence: None,
            signalable: false,
            apprenti_depuis: None,
            parti_le: None,
            deja_signale: false,
        }
    }

    #[test]
    fn alertes_et_presence() {
        let mut b = boursier();
        assert!(phrase_presence(&b).starts_with("présence 60 %"));
        assert_eq!(alertes(&b), ["Sous le seuil, absences de moins d'un mois"]);
        b.signalable = true;
        b.parti_le = chrono::NaiveDate::from_ymd_opt(2026, 11, 2);
        assert_eq!(alertes(&b), ["Sous le seuil", "Parti le 02/11/2026"]);
        b.deja_signale = true;
        assert_eq!(alertes(&b), ["Sous le seuil"]);
    }

    #[test]
    fn reglage_refuse_un_texte() {
        assert!(reglage_saisi("80", "30", "8", "8", "3").is_ok());
        assert!(reglage_saisi("80 %", "30", "8", "8", "3").is_err());
    }
}
