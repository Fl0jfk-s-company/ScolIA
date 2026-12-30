//! Intervenants extérieurs (ORI-130 à 132) : annuaire minimal et invitations à une activité. Ils n'ont pas de compte et
//! ne voient aucune donnée d'élève.

use ent_web_ui::{Badge, Bouton, ChampTexte, Selection, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Annuaire() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().ori_intervenants().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let nom = RwSignal::new(String::new());
    let structure = RwSignal::new(String::new());
    let domaine = RwSignal::new(String::new());
    let courriel = RwSignal::new(String::new());
    let telephone = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Annuaire des intervenants extérieurs"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! { <ul class="voy-liste voy-liste--simple">{l.into_iter().map(|i| {
                    let (id, archive) = (i.id, i.archive);
                    view! {
                        <li>
                            <strong>{i.nom.clone()}</strong>
                            {i.structure.clone().map(|s| format!(", {s}"))}
                            {i.domaine.clone().map(|s| format!(" · {s}"))}
                            {i.courriel.clone().map(|s| format!(" · {s}"))}
                            {i.telephone.clone().map(|s| format!(" · {s}"))}
                            {archive.then_some(" (archivé)")}
                            " "
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().ori_intervenant_archiver(id, !archive).await.map(|()| "Enregistré.".to_string())
                            }))>{if archive { "Rétablir" } else { "Archiver" }}</Bouton>
                        </li>
                    }
                }).collect_view()}</ul> }.into_any(),
            }}
            <ChampTexte id="ori-int-nom" libelle="Nom" valeur=nom requis=true/>
            <ChampTexte id="ori-int-structure" libelle="Structure" valeur=structure/>
            <ChampTexte id="ori-int-domaine" libelle="Métier ou domaine" valeur=domaine/>
            <ChampTexte id="ori-int-courriel" libelle="Courriel professionnel" valeur=courriel/>
            <ChampTexte id="ori-int-tel" libelle="Téléphone professionnel" valeur=telephone/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (n, s, d, c, t) = (nom.get_untracked(), structure.get_untracked(), domaine.get_untracked(), courriel.get_untracked(), telephone.get_untracked());
                    if n.trim().is_empty() {
                        ecriture.erreur.set(Some("Le nom est obligatoire.".to_string()));
                        return;
                    }
                    ecriture.lancer(async move {
                        session::client().ori_intervenant_ajouter(&n, &s, &d, &c, &t).await?;
                        nom.set(String::new());
                        Ok("Intervenant ajouté.".to_string())
                    });
                })>"Ajouter à l'annuaire"</Bouton>
            </div>
        </details>
    }
}

#[component]
pub fn Invitations(activite: Uuid) -> impl IntoView {
    let invites =
        LocalResource::new(
            move || async move { session::client().ori_invitations(activite).await },
        );
    let annuaire = LocalResource::new(|| async { session::client().ori_intervenants().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| invites.refetch()));
    let choisi = RwSignal::new(String::new());
    view! {
        <h4 class="vs-sous-titre">"Intervenants"</h4>
        <RetourEcriture ecriture=ecriture/>
        {move || match invites.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| invites.refetch())/> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|i| {
                let id = i.id;
                let (libelle, ton) = match i.reponse.as_str() {
                    "confirme" => ("Venue confirmée", TonEtat::Ok),
                    "decline" => ("Ne viendra pas", TonEtat::Avertissement),
                    _ => ("Sans réponse", TonEtat::Neutre),
                };
                view! {
                    <p>
                        <strong>{i.nom.clone()}</strong>{i.structure.clone().map(|s| format!(", {s}"))} " "
                        <Badge libelle=libelle ton=ton/>
                        {i.lien_envoye_le.is_none().then_some(" (aucun courriel parti)")}
                        " "
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer(async move {
                            session::client().ori_intervenant_desinviter(id).await.map(|()| "Invitation retirée.".to_string())
                        }))>"Retirer"</Bouton>
                    </p>
                }
            }).collect_view().into_any(),
        }}
        {move || annuaire.get().and_then(Result::ok).map(|l| {
            let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir…".to_string()))
                .chain(l.iter().filter(|x| !x.archive).map(|x| (x.id.to_string(), x.nom.clone())))
                .collect();
            view! {
                <Selection id=format!("ori-act-{activite}-int") libelle="Inviter (ou renvoyer le lien)" valeur=choisi options=options/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Ok(i) = choisi.get_untracked().parse::<Uuid>() else {
                            ecriture.erreur.set(Some("Choisissez l'intervenant.".to_string()));
                            return;
                        };
                        ecriture.lancer(async move {
                            let parti = session::client().ori_intervenant_inviter(activite, i).await?;
                            Ok(if parti { "Invitation envoyée par courriel." } else { "Invitation enregistrée, sans courriel (adresse ou messagerie absente)." }.to_string())
                        });
                    })>"Inviter"</Bouton>
                </div>
            }
        })}
    }
}
