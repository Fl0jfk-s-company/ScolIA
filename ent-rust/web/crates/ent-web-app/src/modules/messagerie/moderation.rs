//! Protection et modération (`/web/messages/moderation`, direction) : signalements de comportement, restrictions et
//! réexamens, gels et leur revue, clause de supervision de la charte, journal des accès. Le serveur refuse tout autre
//! compte.

use ent_web_api::{ComportementOuvert, GelActif, RestrictionActive};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, Confirmation, Dialogue, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{en_local, libelle_date_heure};
use super::moderation_modele::{
    libelle, libelle_motif_gel, libelle_nature_journal, options, MODES_RESTRICTION,
    MOTIFS_LEVEE_GEL, MOTIFS_RESTRICTION,
};
use super::supervision::adresse_supervision;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn date(iso: chrono::DateTime<chrono::Utc>) -> String {
    en_local(&iso.to_rfc3339())
        .map(|d| libelle_date_heure(d, aujourdhui()))
        .unwrap_or_default()
}

#[component]
pub fn PageModeration() -> impl IntoView {
    view! {
        <Title text="Protection et modération de la messagerie"/>
        <EnTetePage
            surtitre="Messagerie".to_string()
            titre="Protection et modération".to_string()
            sous_titre="Réservé à la direction. Chaque accès au contenu est motivé et journalisé.".to_string()
        />
        <p><a href="/web/messages/signalements">"Conversations signalées"</a></p>
        <Comportements/>
        <Restrictions/>
        <Gels/>
        <Charte/>
        <Journal/>
    }
}

#[component]
fn Comportements() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().msgp_comportements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section aria-labelledby="comportements-titre">
            <h2 id="comportements-titre">"Comportements signalés par le personnel"</h2>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun comportement signalé"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="msg-suivi-liste">
                        {l.into_iter().map(|c| view! { <LigneComportement c=c ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneComportement(c: ComportementOuvert, ecriture: Ecriture) -> impl IntoView {
    let restreindre = RwSignal::new(false);
    let mode = RwSignal::new(MODES_RESTRICTION[0].0.to_string());
    let information = RwSignal::new(String::new());
    let id = c.id;
    let vise = c.vise_user_id;
    let motif = c.motif.clone();
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let traiter = move |decision: &'static str, fait: &'static str| {
        ecriture.lancer(async move {
            session::client()
                .msgp_traiter_comportement(id, decision)
                .await?;
            Ok(fait.to_string())
        });
    };
    let poser = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (m, mo, i) = (
            mode.get_untracked(),
            motif.clone(),
            information.get_untracked(),
        );
        ecriture.lancer(async move {
            let client = session::client();
            client.msgp_restreindre(vise, &m, &mo, &i).await?;
            client.msgp_traiter_comportement(id, "restriction").await?;
            restreindre.set(false);
            Ok("Restriction posée.".to_string())
        });
    };
    let lien = c.fil_id.map(adresse_supervision);
    view! {
        <li class="carte">
            <p><strong>{libelle(&MOTIFS_RESTRICTION, &c.motif)}</strong>" · "{c.vise}" · signalé par "{c.signale_par}" · "{date(c.cree_le)}</p>
            <p>{c.description}</p>
            {lien.map(|h| view! { <p><a href=h>"Consulter la conversation (motivé et journalisé)"</a></p> })}
            <div class="msg-suivi-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| traiter("classe", "Signalement classé."))>"Classer sans suite"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| traiter("transmis", "Transmission notée."))>"Noter comme transmis"</Bouton>
                <Bouton on_click=Callback::new(move |_| restreindre.set(true))>"Restreindre la personne"</Bouton>
            </div>
            <Dialogue ouvert=restreindre titre="Restreindre l'envoi de messages" id=format!("restreindre-{id}")>
                <form on:submit=poser novalidate>
                    <p>"La personne continue de recevoir les informations qui la concernent. Réexamen rappelé dans 30 jours."</p>
                    <Selection id=format!("restreindre-mode-{id}") libelle="Ce qu'elle peut encore faire" valeur=mode options=options(&MODES_RESTRICTION)/>
                    <ZoneTexte id=format!("restreindre-info-{id}") libelle="Message à la personne (laisser vide pour le message neutre proposé)" valeur=information desactive=occupe/>
                    <div class="ui-dialogue__actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| restreindre.set(false))>"Annuler"</Bouton>
                        <Bouton soumettre=true en_cours=occupe>"Restreindre"</Bouton>
                    </div>
                </form>
            </Dialogue>
        </li>
    }
}

#[component]
fn Restrictions() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().msgp_restrictions().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section aria-labelledby="restrictions-titre">
            <h2 id="restrictions-titre">"Personnes restreintes"</h2>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune restriction en cours"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="msg-suivi-liste">
                        {l.into_iter().map(|r| view! { <LigneRestriction r=r ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneRestriction(r: RestrictionActive, ecriture: Ecriture) -> impl IntoView {
    let motif_decision = RwSignal::new(String::new());
    let lever = RwSignal::new(false);
    let id = r.id;
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let lever_maintenant = Callback::new(move |_: ()| {
        ecriture.lancer(async move {
            session::client()
                .msgp_lever_restriction(id, "apaisement")
                .await?;
            Ok("Restriction levée.".to_string())
        });
    });
    let demande = r.demande.map(|d| {
        let did = d.id;
        let decider = move |decision: &'static str, fait: &'static str| {
            let motif = motif_decision.get_untracked().trim().to_string();
            ecriture.lancer(async move {
                session::client().msgp_decider_reexamen(did, decision, &motif).await?;
                Ok(fait.to_string())
            });
        };
        view! {
            <div>
                <p><strong>"Réexamen demandé"</strong>" le "{date(d.demande_le)}" : "{d.message}</p>
                <ChampTexte id=format!("reexamen-motif-{did}") libelle="Motif de votre décision (montré à la personne)" valeur=motif_decision desactive=occupe/>
                <div class="msg-suivi-actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider("maintenue", "Restriction maintenue."))>"Maintenir"</Bouton>
                    <Bouton on_click=Callback::new(move |_| decider("levee", "Restriction levée."))>"Lever"</Bouton>
                </div>
            </div>
        }
    });
    view! {
        <li class="carte">
            <p><strong>{r.nom}</strong>" · "{libelle(&MODES_RESTRICTION, &r.mode)}" · "{libelle(&MOTIFS_RESTRICTION, &r.motif)}" · depuis le "{date(r.pose_le)}</p>
            <p>"Réexamen prévu le "{date(r.reexamen_le)}{r.a_reexaminer.then_some(" (à réexaminer)")}</p>
            {demande}
            <div class="msg-suivi-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| lever.set(true))>"Lever la restriction"</Bouton>
            </div>
            <Confirmation ouvert=lever id=format!("lever-restriction-{id}") titre="Lever la restriction ?"
                message="La personne pourra de nouveau écrire sans limite." libelle_confirmer="Lever" on_confirmer=lever_maintenant/>
        </li>
    }
}

#[component]
fn Gels() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().msgp_gels().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <section aria-labelledby="gels-titre">
            <h2 id="gels-titre">"Conversations gelées"</h2>
            <p>"Un gel sans revue depuis un an est signalé : levez-le ou confirmez-le avec un motif."</p>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune conversation gelée"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="msg-suivi-liste">
                        {l.into_iter().map(|g| view! { <LigneGel g=g ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneGel(g: GelActif, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let motif_levee = RwSignal::new(MOTIFS_LEVEE_GEL[1].0.to_string());
    let fil = g.fil_id;
    // Ici et pas seulement dans la conversation : la direction n'en est souvent pas participante.
    let lever = Callback::new(move |_| {
        let m = motif_levee.get_untracked();
        ecriture.lancer(async move {
            session::client().lever_gel_conversation(fil, &m).await?;
            Ok("Gel levé.".to_string())
        });
    });
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let maintenir = Callback::new(move |_| {
        let m = motif.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session::client().msgp_maintenir_gel(fil, &m).await?;
            Ok("Gel confirmé.".to_string())
        });
    });
    view! {
        <li class="carte">
            <p><strong>{libelle_motif_gel(&g.motif)}</strong>" · posé le "{date(g.pose_le)}" par "{g.pose_par}
                {g.a_revoir.then_some(" · à revoir")}</p>
            {g.derniere_revue.map(|d| view! { <p>"Dernière revue le "{date(d)}</p> })}
            <p><a href=adresse_supervision(fil)>"Consulter ou exporter"</a></p>
            <ChampTexte id=format!("gel-motif-{fil}") libelle="Motif du maintien" valeur=motif desactive=occupe/>
            <div class="msg-suivi-actions">
                <Bouton variante=Variante::Secondaire en_cours=occupe on_click=maintenir>"Maintenir le gel"</Bouton>
            </div>
            <Selection id=format!("gel-levee-{fil}") libelle="Motif de la levée" valeur=motif_levee
                options=options(&MOTIFS_LEVEE_GEL) desactive=occupe/>
            <div class="msg-suivi-actions">
                <Bouton variante=Variante::Discret en_cours=occupe on_click=lever>"Lever le gel"</Bouton>
            </div>
        </li>
    }
}

#[component]
fn Charte() -> impl IntoView {
    let charte = LocalResource::new(|| async { session::client().msgp_charte().await });
    let annuaire = LocalResource::new(|| async { session::client().collegues_annuaire().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| charte.refetch()));
    let reference = RwSignal::new(String::new());
    let referent = RwSignal::new(String::new());
    let retrait = RwSignal::new(false);
    let occupe = Signal::derive(move || ecriture.en_cours.get());
    let attester = Callback::new(move |_| {
        let r = reference.get_untracked().trim().to_string();
        ecriture.lancer(async move {
            session::client().msgp_attester_charte(Some(&r)).await?;
            Ok("Attestation enregistrée.".to_string())
        });
    });
    let retirer = Callback::new(move |_: ()| {
        ecriture.lancer(async move {
            session::client().msgp_attester_charte(None).await?;
            Ok("Attestation retirée : aucune supervision n'est plus possible.".to_string())
        });
    });
    let designer = move |retirer: bool| {
        let Ok(id) = uuid::Uuid::parse_str(&referent.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez une personne.".into()));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .msgp_referent_supervision(id, retirer)
                .await?;
            Ok(if retirer {
                "Référent retiré."
            } else {
                "Référent désigné."
            }
            .to_string())
        });
    };
    view! {
        <section aria-labelledby="charte-titre">
            <h2 id="charte-titre">"Supervision des conversations"</h2>
            <p>"Une conversation n'est consultable, avec un motif écrit, que si la charte de l'établissement contient la clause. Les boîtes de santé ne le sont jamais."</p>
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || match charte.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| charte.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p>"Clause non attestée : la supervision est fermée."</p> }.into_any(),
                Some(Ok(Some(c))) => view! {
                    <p>"Clause attestée (charte « "{c.reference}" »), le "{date(c.attestee_le)}"."</p>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| retrait.set(true))>"Retirer l'attestation"</Bouton>
                }.into_any(),
            }}
            <ChampTexte id="charte-reference" libelle="Version de la charte qui contient la clause" valeur=reference desactive=occupe/>
            <Bouton en_cours=occupe on_click=attester>"J'atteste que la charte contient la clause"</Bouton>
            <Confirmation ouvert=retrait id="charte-retrait" titre="Retirer l'attestation ?"
                message="Aucune conversation ne pourra plus être consultée." libelle_confirmer="Retirer" on_confirmer=retirer/>
            <h3>"Référents de la supervision"</h3>
            <p>"Ils peuvent consulter comme la direction, avec le même motif et le même journal."</p>
            {move || annuaire.get().and_then(Result::ok).map(|a| {
                let mut o = vec![(String::new(), "Choisir une personne".to_string())];
                o.extend(a.iter().map(|c| (c.user_id.to_string(), c.nom.clone())));
                view! {
                    <Selection id="referent-supervision" libelle="Personne" valeur=referent options=o desactive=occupe/>
                    <div class="msg-suivi-actions">
                        <Bouton en_cours=occupe on_click=Callback::new(move |_| designer(false))>"Désigner"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=occupe on_click=Callback::new(move |_| designer(true))>"Retirer"</Bouton>
                    </div>
                }
            })}
        </section>
    }
}

#[component]
fn Journal() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().msgp_journal().await });
    view! {
        <section aria-labelledby="journal-titre">
            <h2 id="journal-titre">"Journal des accès"</h2>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| liste.refetch())>"Actualiser le journal"</Bouton>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun accès"/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="msg-suivi-liste">
                        {l.into_iter().map(|e| view! {
                            <li class="carte">
                                <p><strong>{libelle_nature_journal(&e.nature)}</strong>" · "{e.acteur}" · "{date(e.cree_le)}</p>
                                {e.motif.map(|m| view! { <p>"Motif : "{m}</p> })}
                                {e.reference.map(|r| view! { <p>"Référence : "{r}</p> })}
                                <p>"Conversation "{e.fil_id.to_string()}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
