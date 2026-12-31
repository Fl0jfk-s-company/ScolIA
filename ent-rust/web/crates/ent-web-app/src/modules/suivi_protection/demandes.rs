//! Socle 36, lot SO4 : demandes « parler à quelqu'un » et rendez-vous.
//!
//! - `/web/suivi/parler` (élève) : demander à parler à la psychologue, à l'assistant social, à l'infirmerie, à la vie scolaire ou à un
//!   adulte de confiance, pour soi ou pour un camarade, **sans avoir à dire pourquoi**. Les numéros d'urgence et la promesse de
//!   confidentialité passent avant le formulaire. L'élève voit ses demandes, les réponses et ses rendez-vous (invisibles des parents).
//! - `/web/suivi/demandes` (destinataires) : la file, le message, la prise en charge, la réponse, la redirection, la clôture, la
//!   proposition de rendez-vous et l'agenda. Rien n'est notifié automatiquement (R-SOC6). Le serveur décide de ce que chacun voit.

use std::collections::HashMap;

use ent_web_api::{DetailDemandeDto, LigneDemandeDto, MaDemandeDto, RdvAgendaDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    controle_creneau, controle_demande, libelle_etat_rdv, libelle_type_demande,
    options_redirection, options_type_demande, ton_etat_rdv, valider_texte, URGENCE_ELEVE,
};
use super::preoccupations::libelles;
use super::GardePersonnel;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{a_paris, date_heure_paris, paris_vers_utc};

// ── Élève ──────────────────────────────────────────────────────────────────────────────────────
#[component]
pub fn PageParler() -> impl IntoView {
    view! {
        <Title text="Parler à quelqu'un"/>
        <EnTetePage titre="Je voudrais parler à quelqu'un" sous_titre="Tu n'as pas à expliquer pourquoi."/>
        <Alerte niveau=Niveau::Erreur titre="Si tu es en danger maintenant, appelle d'abord.">
            <ul>
                {URGENCE_ELEVE.iter().map(|(n, l)| view! { <li><strong>{*n}</strong>{format!(" : {l}")}</li> }).collect_view()}
            </ul>
            <p>"Une personne te répondra pendant les heures de l'établissement. En dehors, ce message ne sera lu que plus tard."</p>
        </Alerte>
        <Alerte niveau=Niveau::Info titre="Ce qui reste confidentiel">
            <p>"Tes parents ne sont pas prévenus de ta demande. Personne ne te demande de raison. Seule la personne à qui tu écris lit ton message."</p>
        </Alerte>
        <ContenuParler/>
        <super::complements::AccesParents/>
    }
}

#[component]
fn ContenuParler() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let demandes = LocalResource::new(move || {
        version.get();
        async { session::client().suivi_demandes_mes().await }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <FormulaireDemande ecriture=ecriture/>
        <section aria-labelledby="dem-mes-titre">
            <h2 id="dem-mes-titre">"Mes demandes"</h2>
            {move || match demandes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Tu n'as encore rien demandé."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">{l.into_iter().map(|d| view! { <MaDemande d=d ecriture=ecriture/> }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireDemande(ecriture: Ecriture) -> impl IntoView {
    let adultes = LocalResource::new(|| async {
        session::client()
            .suivi_demandes_adultes()
            .await
            .unwrap_or_default()
    });
    let proposes = LocalResource::new(|| async {
        session::client()
            .suivi_demandes_destinataires()
            .await
            .unwrap_or_default()
    });
    let type_dest = RwSignal::new("psy".to_string());
    let adulte = RwSignal::new(String::new());
    let camarade = RwSignal::new(false);
    let message = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = type_dest.get_untracked();
        let agent = Uuid::parse_str(&adulte.get_untracked()).ok();
        match controle_demande(&t, agent.is_some(), &message.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(m) => {
                erreur.set(None);
                let c = camarade.get_untracked();
                let agent = (t == "adulte_confiance").then_some(agent).flatten();
                message.set(String::new());
                camarade.set(false);
                ecriture.lancer(async move {
                    session::client().suivi_demande_emettre(&t, agent, c, m.as_deref()).await.map(|_| {
                        "Ta demande est envoyée. Tu verras ici quand elle sera lue et la réponse.".to_string()
                    })
                });
            }
        }
    };
    view! {
        <section aria-labelledby="dem-form-titre">
            <h2 id="dem-form-titre">"Faire une demande"</h2>
            <form on:submit=soumettre novalidate=true>
                {move || {
                    let liste = adultes.get().unwrap_or_default();
                    let opts = options_type_demande(&proposes.get().unwrap_or_default(), !liste.is_empty());
                    // Le choix présélectionné doit faire partie des choix proposés.
                    if let Some((premier, _)) = opts.first() {
                        if !opts.iter().any(|(c, _)| *c == type_dest.get_untracked()) {
                            type_dest.set(premier.clone());
                        }
                    }
                    view! {
                        <Selection id="dem-type" libelle="À qui veux-tu parler ?" valeur=type_dest options=opts requis=true/>
                        {(type_dest.get() == "adulte_confiance").then(|| {
                            let mut o = vec![(String::new(), "Choisis un adulte".to_string())];
                            o.extend(liste.iter().map(|a| (a.agent_id.to_string(), a.nom.clone())));
                            view! { <Selection id="dem-adulte" libelle="Quel adulte de confiance ?" valeur=adulte options=o requis=true/> }
                        })}
                    }
                }}
                <Case id="dem-camarade" libelle="C'est pour un camarade (pas besoin de donner son nom)" coche=camarade/>
                <ZoneTexte id="dem-message" libelle="Un mot, si tu veux (facultatif)" valeur=message
                    aide="Tu peux ne rien écrire. Seule la personne à qui tu écris le lira."/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Envoyer"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn MaDemande(d: MaDemandeDto, ecriture: Ecriture) -> impl IntoView {
    view! {
        <li class="jvs-ligne">
            <h3>{libelle_type_demande(&d.destinataire_type)}{d.pour_camarade.then_some(" · pour un camarade")}</h3>
            <p>{format!("Envoyée le {}", date_heure_paris(d.le))}</p>
            {match (d.cloturee_le, d.prise_le) {
                (Some(_), _) => view! { <Badge libelle="Terminée" ton=TonEtat::Neutre/> }.into_any(),
                (None, Some(p)) => view! { <Badge libelle="Lue" ton=TonEtat::Ok/><span>{format!(" le {}", date_heure_paris(p))}</span> }.into_any(),
                (None, None) => view! { <Badge libelle="Envoyée, pas encore lue" ton=TonEtat::Avertissement/> }.into_any(),
            }}
            {d.reponses.into_iter().map(|r| view! {
                <blockquote><p>{r.texte}</p><footer>{date_heure_paris(r.le)}</footer></blockquote>
            }).collect_view()}
            {d.rendez_vous.into_iter().map(|r| {
                let id = r.id;
                view! {
                    <p>{format!("Rendez-vous le {}", date_heure_paris(r.debut))} " "
                        <Badge libelle=libelle_etat_rdv(&r.etat) ton=ton_etat_rdv(&r.etat)/></p>
                    {(r.etat == "propose").then(|| view! {
                        <Bouton on_click=Callback::new(move |_| {
                            ecriture.lancer(async move { session::client().suivi_rdv_repondre(id, true).await.map(|()| "Rendez-vous confirmé.".to_string()) });
                        })>"Je confirme"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            ecriture.lancer(async move { session::client().suivi_rdv_repondre(id, false).await.map(|()| "Rendez-vous refusé.".to_string()) });
                        })>"Ça ne me convient pas"</Bouton>
                    })}
                }
            }).collect_view()}
        </li>
    }
}

// ── Destinataire ───────────────────────────────────────────────────────────────────────────────
#[component]
pub fn PageDemandes() -> impl IntoView {
    view! {
        <Title text="Demandes d'élèves"/>
        <GardePersonnel titre="Demandes d'élèves" sous_titre="Ce qui vous est adressé : lire, répondre, proposer un rendez-vous.">
            <ContenuDemandes/>
        </GardePersonnel>
    }
}

#[component]
fn ContenuDemandes() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let ouvert = RwSignal::new(None::<Uuid>);
    let ouvertes = RwSignal::new(true);
    let file = LocalResource::new(move || {
        version.get();
        let o = ouvertes.get();
        async move {
            let l = session::client().suivi_demandes_file(o).await?;
            let noms = libelles(l.iter().map(|x| x.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((l, noms))
        }
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Case id="dem-ouvertes" libelle="Seulement celles qui ne sont pas closes" coche=ouvertes/>
        {move || match file.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de la file…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/> }.into_any(),
            Some(Ok((l, _))) if l.is_empty() => view! { <EtatVide titre="Rien en attente" message="Aucune demande ne vous est adressée."/> }.into_any(),
            Some(Ok((l, noms))) => view! { <ListeDemandes lignes=l noms=noms ouvert=ouvert/> }.into_any(),
        }}
        {move || ouvert.get().map(|id| view! { <DetailDemande id=id version=version ecriture=ecriture/> })}
        <Agenda version=version ecriture=ecriture/>
    }
}

#[component]
fn ListeDemandes(
    lignes: Vec<LigneDemandeDto>,
    noms: HashMap<Uuid, String>,
    ouvert: RwSignal<Option<Uuid>>,
) -> impl IntoView {
    view! {
        <ul class="jvs-liste">
            {lignes.into_iter().map(|l| {
                let id = l.id;
                let nom = noms.get(&l.eleve_id).cloned().unwrap_or_else(|| "Élève".to_string());
                view! {
                    <li class="jvs-ligne">
                        <h3>{nom}{l.pour_camarade.then_some(" · demande pour un camarade")}</h3>
                        {match (l.cloturee_le, l.prise_le) {
                            (Some(_), _) => view! { <Badge libelle="Close" ton=TonEtat::Neutre/> }.into_any(),
                            (None, Some(_)) => view! { <Badge libelle="Prise en charge" ton=TonEtat::Info/> }.into_any(),
                            (None, None) => view! { <Badge libelle="À lire" ton=TonEtat::Avertissement/> }.into_any(),
                        }}
                        {l.en_retard.then(|| view! { <Badge libelle="Réponse en retard" ton=TonEtat::Mal/> })}
                        <p>{format!("{} · reçue le {}", libelle_type_demande(&l.type_actuel), date_heure_paris(l.le))}</p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(Some(id)))>"Ouvrir"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn DetailDemande(id: Uuid, version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let detail = LocalResource::new(move || {
        version.get();
        async move { session::client().suivi_demande(id).await }
    });
    view! {
        <section aria-label="Détail de la demande">
            {move || match detail.get() {
                None => view! { <Squelette lignes=3 libelle="Ouverture…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <CorpsDemande detail=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn CorpsDemande(detail: DetailDemandeDto, ecriture: Ecriture) -> impl IntoView {
    let id = detail.ligne.id;
    let eleve = detail.ligne.eleve_id;
    let close = detail.ligne.cloturee_le.is_some();
    let prise = detail.ligne.prise_le.is_some();
    let reponse = RwSignal::new(String::new());
    let vers = RwSignal::new("cpe".to_string());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <h3>"Demande"</h3>
        <p class="texte-attenue">"L'ouverture de ce message est consignée dans le journal d'accès."</p>
        {match detail.message {
            Some(m) => view! { <pre class="texte-protege">{m}</pre> }.into_any(),
            None => view! { <p>"L'élève n'a laissé aucun message : il souhaite simplement vous parler."</p> }.into_any(),
        }}
        {detail.reponses.into_iter().map(|r| view! { <blockquote><p>{r.texte}</p><footer>{date_heure_paris(r.le)}</footer></blockquote> }).collect_view()}
        {(!close).then(|| view! {
            {(!prise).then(|| view! {
                <Bouton on_click=Callback::new(move |_| {
                    ecriture.lancer(async move { session::client().suivi_demande_prendre(id).await.map(|()| "Prise en charge.".to_string()) });
                })>"Prendre en charge"</Bouton>
            })}
            <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                match valider_texte(&reponse.get_untracked()) {
                    Ok(t) => {
                        erreur.set(None);
                        reponse.set(String::new());
                        ecriture.lancer(async move { session::client().suivi_demande_repondre(id, &t).await.map(|()| "Réponse envoyée à l'élève.".to_string()) });
                    }
                    Err(m) => erreur.set(Some(m)),
                }
            }>
                <ZoneTexte id="dem-reponse" libelle="Répondre à l'élève" valeur=reponse
                    aide="Seul l'élève lit cette réponse. Pas de détail sensible : proposez plutôt un rendez-vous."/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Envoyer la réponse"</Bouton>
            </form>
            <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let analyse = |s: String| chrono::NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M").map_err(|_| "Saisissez le début et la fin du rendez-vous.".to_string());
                let res = analyse(debut.get_untracked()).and_then(|d| analyse(fin.get_untracked()).map(|f| (d, f)))
                    .and_then(|(d, f)| controle_creneau(d, f, a_paris(chrono::Utc::now())).map(|()| (d, f)));
                match res {
                    Ok((d, f)) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().suivi_rdv_proposer(eleve, Some(id), paris_vers_utc(d), paris_vers_utc(f)).await
                                .map(|_| "Rendez-vous proposé : l'élève le voit dans ses demandes.".to_string())
                        });
                    }
                    Err(m) => erreur.set(Some(m)),
                }
            }>
                <h4>"Proposer un rendez-vous"</h4>
                <p class="texte-attenue">"Niveau 1 du suivi requis. Les parents ne le voient pas."</p>
                <ChampTexte id="dem-rdv-debut" libelle="Début (heure de l'établissement)" valeur=debut genre="datetime-local" requis=true/>
                <ChampTexte id="dem-rdv-fin" libelle="Fin" valeur=fin genre="datetime-local" requis=true/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Proposer"</Bouton>
            </form>
            <form novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let v = vers.get_untracked();
                ecriture.lancer(async move { session::client().suivi_demande_rediriger(id, &v).await.map(|()| "Demande redirigée.".to_string()) });
            }>
                <Selection id="dem-vers" libelle="Rediriger vers" valeur=vers options=options_redirection() requis=true/>
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Rediriger"</Bouton>
            </form>
            <Bouton variante=Variante::Danger on_click=Callback::new(move |_| {
                ecriture.lancer(async move { session::client().suivi_demande_cloturer(id).await.map(|()| "Demande close.".to_string()) });
            })>"Clore la demande"</Bouton>
        })}
    }
}

#[component]
fn Agenda(version: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let agenda = LocalResource::new(move || {
        version.get();
        async move {
            let l = session::client().suivi_rdv_agenda().await?;
            let noms = libelles(l.iter().map(|x| x.eleve_id).collect()).await;
            Ok::<_, ent_web_api::ApiError>((l, noms))
        }
    });
    view! {
        <section aria-labelledby="dem-agenda-titre">
            <h2 id="dem-agenda-titre">"Mes rendez-vous"</h2>
            {move || match agenda.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de l'agenda…"/> }.into_any(),
                // Droit absent ou niveau 1 inactif : l'agenda reste simplement vide pour qui ne tient pas de rendez-vous.
                Some(Err(_)) => view! { <EtatVide titre="Pas d'agenda" message="Vous ne tenez pas de rendez-vous avec des élèves."/> }.into_any(),
                Some(Ok((l, _))) if l.is_empty() => view! { <EtatVide titre="Aucun rendez-vous" message="Rien n'est proposé ni confirmé."/> }.into_any(),
                Some(Ok((l, noms))) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|r| view! { <LigneRdv r=r noms=noms.clone() ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneRdv(r: RdvAgendaDto, noms: HashMap<Uuid, String>, ecriture: Ecriture) -> impl IntoView {
    let id = r.id;
    let nom = noms
        .get(&r.eleve_id)
        .cloned()
        .unwrap_or_else(|| "Élève".to_string());
    let vivant = r.etat == "propose" || r.etat == "confirme";
    let passe = r.debut <= chrono::Utc::now();
    let etat = |code: &'static str, message: &'static str| {
        Callback::new(move |_| {
            ecriture.lancer(async move {
                session::client()
                    .suivi_rdv_etat(id, code)
                    .await
                    .map(|()| message.to_string())
            });
        })
    };
    view! {
        <li class="jvs-ligne">
            <h3>{nom}</h3>
            <p>{format!("{} → {}", date_heure_paris(r.debut), date_heure_paris(r.fin))} " "
                <Badge libelle=libelle_etat_rdv(&r.etat) ton=ton_etat_rdv(&r.etat)/></p>
            {vivant.then(|| view! { <Bouton variante=Variante::Secondaire on_click=etat("annule", "Rendez-vous annulé.")>"Annuler"</Bouton> })}
            {(r.etat == "confirme").then(|| view! {
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().suivi_rdv_billet(id).await.map(|()| "Billet émis : l'appel affichera « sortie autorisée », sans motif.".to_string())
                }))>"Billet de sortie"</Bouton>
            })}
            {(r.etat == "confirme" && passe).then(|| view! {
                <Bouton on_click=etat("tenu", "Rendez-vous noté comme tenu.")>"Il a eu lieu"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=etat("absent", "Absence notée. Aucun avis n'est envoyé à la famille.")>"L'élève était absent"</Bouton>
            })}
        </li>
    }
}
