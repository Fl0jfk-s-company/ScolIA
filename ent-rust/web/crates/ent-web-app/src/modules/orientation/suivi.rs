//! Suivi de l'orientation : élèves du périmètre à relancer, vue de direction par niveau, parcours d'un élève (fil et carnet partagé).
//! Le serveur limite chaque réponse à ce que l'acteur a le droit de voir ; l'écran affiche.

use ent_web_api::{EntreeCarnetOri, EvenementFilOri, LigneNiveauOri, LigneSuiviOri};
use ent_web_ui::{Badge, Bouton, Case, ChampTexte, EtatVide, Squelette, TonEtat, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::choix::ChoixEleve;
use super::modele::{date_fr, libelle_nature_carnet, libelle_visibilite_carnet, utc_vers_paris};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Suivi() -> impl IntoView {
    let relancer = RwSignal::new(true);
    let eleves = LocalResource::new(move || {
        let r = relancer.get();
        async move { session::client().ori_suivi_eleves(r).await }
    });
    let niveaux = LocalResource::new(|| async { session::client().ori_suivi_niveaux().await });
    view! {
        <section class="fgc-section" aria-labelledby="ori-suivi">
            <h2 id="ori-suivi" class="vs-section-titre">"Élèves à suivre"</h2>
            <Case id="ori-suivi-relancer" libelle="Seulement ceux à relancer" coche=relancer/>
            {move || match eleves.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Personne à relancer" message="Aucun élève de votre périmètre n'a de démarche en attente."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|e| view! { <LigneEleve e=e/> }).collect_view().into_any(),
            }}
        </section>
        <section class="fgc-section" aria-labelledby="ori-niv">
            <h2 id="ori-niv" class="vs-section-titre">"Vue par niveau"</h2>
            {move || match niveaux.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(_)) => view! { <p>"La vue par niveau est réservée à la direction."</p> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun niveau" message="Aucun niveau à afficher."/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|n| view! { <LigneNiveau n=n/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneEleve(e: LigneSuiviOri) -> impl IntoView {
    view! {
        <p>
            <strong>{e.nom.clone()} " " {e.prenom.clone()}</strong> " "
            {e.a_relancer.then(|| view! { <Badge libelle="À relancer" ton=TonEtat::Avertissement/> " " })}
            {e.sans_solution.then(|| view! { <Badge libelle="Sans solution" ton=TonEtat::Avertissement/> " " })}
            {e.reorientation_en_cours.then(|| view! { <Badge libelle="Réorientation en cours" ton=TonEtat::Neutre/> " " })}
            {e.rencontre.clone().map(|r| view! { "Rencontre : " {super::modele::libelle_etat_rencontre(&r)} " · " })}
            {e.voeux_affelnet} " vœu(x) Affelnet" {if e.affelnet_saisi { " (saisis)" } else { "" }}
            {e.admission.clone().map(|a| view! { " · admission : " {a} })}
            {e.fiche_avenir.clone().map(|f| view! { " · fiche Avenir : " {f} })}
            {(e.activites_manquees > 0).then(|| view! { " · " {e.activites_manquees} " activité(s) manquée(s)" })}
        </p>
    }
}

#[component]
fn LigneNiveau(n: LigneNiveauOri) -> impl IntoView {
    view! {
        <details>
            <summary>
                <strong>{n.libelle.clone()}</strong> " : " {n.eleves} " élève(s), "
                {n.demi_journees_tenues} " demi-journée(s) tenue(s) sur "
                {n.demi_journees_prevues.map_or_else(|| "?".to_string(), |d| d.to_string())}
            </summary>
            <ul>
                <li>"Rencontres : " {n.rencontres_faites} " faites sur " {n.rencontres_attendues} " attendues"</li>
                <li>"Affelnet saisi pour " {n.affelnet_saisis} " élève(s)"</li>
                <li>"Fiches Avenir : " {n.fiches_validees} " validées, " {n.fiches_reportees} " reportées ; " {n.avis_a_donner} " avis à donner"</li>
                <li>{n.sans_solution_ouverts} " suivi(s) sans solution ouvert(s)"</li>
            </ul>
        </details>
    }
}

#[component]
pub fn Parcours() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section class="fgc-section" aria-labelledby="ori-par">
            <h2 id="ori-par" class="vs-section-titre">"Parcours d'un élève"</h2>
            <ChoixEleve id="ori-par".to_string() choisi=eleve/>
            {move || eleve.get().map(|(id, _)| view! { <Fil eleve=id/> <Carnet eleve=id/> })}
        </section>
    }
}

fn quand(e: &EvenementFilOri) -> String {
    date_fr(utc_vers_paris(e.quand).0)
}

#[component]
fn Fil(eleve: Uuid) -> impl IntoView {
    let fil = LocalResource::new(move || async move { session::client().ori_fil(eleve).await });
    view! {
        <h3 class="vs-sous-titre">"Fil de parcours"</h3>
        {move || match fil.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fil.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Rien à afficher pour l'instant."</p> }.into_any(),
            Some(Ok(l)) => view! { <ul>{l.into_iter().map(|e| view! {
                <li>{quand(&e)} " — " <strong>{e.titre.clone()}</strong> {e.detail.clone().map(|d| view! { " (" {d} ")" })}</li>
            }).collect_view()}</ul> }.into_any(),
        }}
    }
}

#[component]
fn Carnet(eleve: Uuid) -> impl IntoView {
    let carnet =
        LocalResource::new(move || async move { session::client().ori_carnet(eleve).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| carnet.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <h3 class="vs-sous-titre">"Carnet d'orientation (parties partagées)"</h3>
        {move || match carnet.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| carnet.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucune entrée partagée."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|e: EntreeCarnetOri| view! {
                <details>
                    <summary>
                        <strong>{e.titre.clone()}</strong> " (" {libelle_nature_carnet(&e.nature)} ", "
                        {libelle_visibilite_carnet(&e.visibilite)} ")"
                    </summary>
                    {e.contenu.clone().map(|c| view! { <p>{c}</p> })}
                    {e.commentaires.iter().map(|c| view! { <p><em>{c.texte.clone()}</em></p> }).collect_view()}
                    <Commenter id=e.id ecriture=ecriture/>
                </details>
            }).collect_view().into_any(),
        }}
    }
}

/// Commentaire de l'équipe sur une entrée partagée.
#[component]
fn Commenter(id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let texte = RwSignal::new(String::new());
    let envoyer = move |_| {
        let t = texte.get_untracked().trim().to_string();
        if t.is_empty() {
            ecriture.erreur.set(Some("Écrivez le commentaire.".into()));
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .ori_carnet_commenter(id, &t)
                .await
                .map(|()| "Commentaire ajouté.".to_string())
        });
    };
    view! {
        <ChampTexte id=format!("ori-com-{id}") libelle="Commentaire" valeur=texte/>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(envoyer)>"Commenter"</Bouton>
    }
}
