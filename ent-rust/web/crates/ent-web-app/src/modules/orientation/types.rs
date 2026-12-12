//! Types d'activités d'orientation : dix préréglages, jamais supprimés, archivés.

use ent_web_api::TypeActiviteOri;
use ent_web_ui::{Badge, Bouton, Case, ChampTexte, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;

use super::modele::code_depuis_libelle;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Types() -> impl IntoView {
    let archives = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let a = archives.get();
        async move { session::client().ori_types(a).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let libelle = RwSignal::new(String::new());
    let demi = RwSignal::new(true);
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (l, d) = (libelle.get_untracked(), demi.get_untracked());
        let code = code_depuis_libelle(&l);
        ecriture.lancer(async move {
            session::client().ori_creer_type(&code, l.trim(), d).await?;
            Ok("Type créé.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-types">
            <h2 id="ori-types" class="vs-section-titre">"Types d'activités"</h2>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().ori_preregler_types().await?;
                        Ok("Types préréglés ajoutés.".to_string())
                    });
                })>"Ajouter les dix types préréglés"</Bouton>
            </div>
            <Case id="ori-types-archives" libelle="Afficher les types archivés" coche=archives/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun type" message="Ajoutez les types préréglés ou créez le vôtre."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|t| view! { <Type t=t ecriture=ecriture/> }).collect_view().into_any(),
            }}
            <details>
                <summary>"Nouveau type"</summary>
                <form class="fgc-formulaire" on:submit=creer novalidate=true>
                    <ChampTexte id="ori-type-libelle" libelle="Libellé" valeur=libelle requis=true/>
                    <Case id="ori-type-demi" libelle="Compte en demi-journée d'orientation" coche=demi/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Créer le type"</Bouton>
                    </div>
                </form>
            </details>
        </section>
    }
}

#[component]
fn Type(t: TypeActiviteOri, ecriture: Ecriture) -> impl IntoView {
    let (id, archive) = (t.id, t.archive);
    view! {
        <p>
            <strong>{t.libelle.clone()}</strong> " "
            {t.compte_demi_journee.then(|| view! { <Badge libelle="Compte en demi-journée" ton=TonEtat::Info/> })}
            {archive.then(|| view! { " " <Badge libelle="Archivé" ton=TonEtat::Neutre/> })}
            " "
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().ori_archiver_type(id, !archive).await?;
                    Ok(if archive { "Type restauré.".to_string() } else { "Type archivé.".to_string() })
                });
            })>{if archive { "Restaurer" } else { "Archiver" }}</Bouton>
        </p>
    }
}
