//! **Élève introuvable** (`/web/eleve-introuvable`, socle 14) : ouvrir une recherche depuis un appel ou le portail, voir
//! où l'élève a été vu, qui appeler, noter les étapes, clore. Les alertes sont simulées : rien n'est envoyé.

use ent_types::recherche_eleve::{ClotureRechercheDto, RechercheDetailDto, RechercheDto};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::eleve::ChoixEleve;
use super::modele::libelle;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const ORIGINES: [(&str, &str); 3] = [
    ("appel", "Un appel"),
    ("portail", "Le portail"),
    ("autre", "Autre"),
];
const ETAPES: [(&str, &str); 10] = [
    ("verifier_appel", "Vérifier l'appel et la salle"),
    ("appeler_infirmerie", "Appeler l'infirmerie"),
    ("verifier_sorties", "Vérifier les sorties enregistrées"),
    ("chercher_locaux", "Chercher dans les locaux"),
    ("appeler_eleve", "Appeler l'élève"),
    ("appeler_responsables", "Appeler les responsables"),
    ("prevenir_direction", "Prévenir la direction"),
    ("alerte_simulee", "Alerte simulée (rien n'est envoyé)"),
    ("appeler_autorites", "Appeler les autorités"),
    ("autre", "Autre"),
];
const ISSUES: [(&str, &str); 5] = [
    ("retrouve", "Élève retrouvé"),
    ("sortie_autorisee", "Sortie autorisée"),
    ("avec_la_famille", "Avec sa famille"),
    ("autorites_saisies", "Autorités saisies"),
    ("fausse_alerte", "Fausse alerte"),
];

fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

fn heure(d: chrono::DateTime<chrono::Utc>) -> String {
    d.with_timezone(&chrono::Local)
        .format("%d/%m %H:%M")
        .to_string()
}

#[component]
pub fn PageRecherche() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let origine = RwSignal::new("appel".to_string());
    let ouverte = RwSignal::new(None::<Uuid>);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().recherches_eleves().await }
    });
    let ouvrir = move |_| {
        let Some((e, _)) = eleve.get_untracked() else {
            ecriture.erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let o = origine.get_untracked();
        ecriture.lancer(async move {
            let d = session::client().ouvrir_recherche(e, &o).await?;
            ouverte.try_set(Some(d.recherche.id));
            Ok("Recherche ouverte.".to_string())
        });
    };
    view! {
        <Title text="Élève introuvable"/>
        <EnTetePage
            surtitre="Sûreté".to_string()
            titre="Élève introuvable".to_string()
            sous_titre="Ouvrir une recherche, suivre les étapes et clore.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section aria-labelledby="rec-ouvrir">
            <h2 id="rec-ouvrir" class="vs-section-titre">"Signaler un élève introuvable"</h2>
            <ChoixEleve id="rec-eleve" choisi=eleve/>
            <Selection id="rec-origine" libelle="Signalé depuis" valeur=origine options=options(&ORIGINES)/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(ouvrir)>"Ouvrir la recherche"</Bouton>
            </div>
        </section>
        {move || ouverte.get().map(|id| view! { <Detail id=id ecriture=ecriture version=version/> })}
        <section aria-labelledby="rec-liste">
            <h2 id="rec-liste" class="vs-section-titre">"Recherches"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des recherches…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune recherche" message="Aucun élève n'a été signalé introuvable."/> }.into_any(),
                Some(Ok(l)) => view! { <Liste l=l ouverte=ouverte/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Liste(l: Vec<RechercheDto>, ouverte: RwSignal<Option<Uuid>>) -> impl IntoView {
    view! {
        <ul class="dis-personnes">
            {l.into_iter().map(|r| {
                let id = r.id;
                let etat = match r.issue.as_deref() {
                    Some(i) => libelle(&ISSUES, i).to_string(),
                    None => "En cours".to_string(),
                };
                view! {
                    <li class="dis-personne">
                        <p><strong>{r.eleve_label}</strong>{format!(" · {} · {etat}", heure(r.signale_le))}</p>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouverte.set(Some(id)))>"Ouvrir"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Detail(id: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let detail = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().recherche_eleve(id).await }
    });
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de la recherche…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
            Some(Ok(d)) => view! { <Fiche d=d ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Fiche(d: RechercheDetailDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.recherche.id;
    let code = RwSignal::new("verifier_appel".to_string());
    let note = RwSignal::new(String::new());
    let issue = RwSignal::new("retrouve".to_string());
    let compte_rendu = RwSignal::new(String::new());
    let noter = move |_| {
        let (c, n) = (code.get_untracked(), note.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .noter_etape_recherche(id, &c, n.trim())
                .await?;
            Ok("Étape notée.".to_string())
        });
    };
    let clore = move |_| {
        let b = ClotureRechercheDto {
            issue: issue.get_untracked(),
            compte_rendu: compte_rendu.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().clore_recherche(id, &b).await?;
            Ok("Recherche close.".to_string())
        });
    };
    let close = d.recherche.cloture_le.is_some();
    let eleve_id = d.recherche.eleve_id;
    // Pas de photo (ou pas le droit de la voir) : rien à la place.
    let photo_ok = RwSignal::new(true);
    view! {
        <section aria-labelledby="rec-fiche">
            <h2 id="rec-fiche" class="vs-section-titre">{format!("Recherche : {}", d.recherche.eleve_label)}</h2>
            {(!close).then(|| view! {
                <Show when=move || photo_ok.get()>
                    <img class="fiche-photo__image" alt="Photo de l'élève recherché" width="120"
                        src=ent_web_api::adresse_photo_eleve(eleve_id) on:error=move |_| photo_ok.set(false)/>
                </Show>
            })}
            {close.then(|| view! {
                <p class="dis-actions">
                    <crate::modules::suivi_protection::LienPreoccupation origine="direct" eleve_id=d.recherche.eleve_id/>
                    <a class="ui-btn ui-btn--discret" href="/web/discipline">"Noter un incident"</a>
                </p>
            })}
            <h3>"Dernières traces du jour"</h3>
            {if d.lieux.is_empty() {
                view! { <p>"Aucune trace enregistrée aujourd'hui."</p> }.into_any()
            } else {
                view! { <ul>{d.lieux.into_iter().map(|l| view! { <li>{format!("{} · {}", l.heure, l.libelle)}</li> }).collect_view()}</ul> }.into_any()
            }}
            <h3>"Personnes à appeler"</h3>
            <ul>{d.contacts.into_iter().map(|c| view! {
                <li>
                    {format!("{} ({}) ", c.nom, c.relation)}
                    {[c.telephone, c.telephone_2].into_iter().flatten().map(|t| view! { <a href=format!("tel:{t}")>{t.clone()}</a>" " }).collect_view()}
                </li>
            }).collect_view()}</ul>
            <h3>"Liste de contrôle"</h3>
            <ul>{d.controle.into_iter().map(|c| view! {
                <li>{format!("{} : {}", libelle(&ETAPES, &c.code), if c.faite { "fait" } else { "à faire" })}</li>
            }).collect_view()}</ul>
            <h3>"Étapes"</h3>
            <ol>{d.etapes.into_iter().map(|e| view! {
                <li>{format!("{} · {} {}", heure(e.fait_le), libelle(&ETAPES, &e.code), e.note)}</li>
            }).collect_view()}</ol>
            {if close {
                view! {
                    <Alerte niveau=Niveau::Succes titre="Recherche close">{d.recherche.compte_rendu.unwrap_or_default()}</Alerte>
                }.into_any()
            } else {
                view! {
                    <Selection id="rec-etape" libelle="Étape" valeur=code options=options(&ETAPES)/>
                    <ChampTexte id="rec-note" libelle="Note (facultatif)" valeur=note/>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(noter)>"Noter l'étape"</Bouton>
                    </div>
                    <Selection id="rec-issue" libelle="Issue" valeur=issue options=options(&ISSUES)/>
                    <ChampTexte id="rec-cr" libelle="Compte rendu" valeur=compte_rendu requis=true/>
                    <div class="dis-actions">
                        <Bouton variante=Variante::Primaire on_click=Callback::new(clore)>"Clore la recherche"</Bouton>
                    </div>
                }.into_any()
            }}
        </section>
    }
}
