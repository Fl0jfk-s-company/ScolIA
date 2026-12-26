//! Écrans personnels des examens : « Mes convocations » (élève et responsables, `/web/examens/mes-convocations`) et
//! « Mes surveillances » (personnel, `/web/examens/mes-surveillances`). Le serveur ne renvoie que ce que la personne a le
//! droit de voir (jamais la liste des candidats à un surveillant, jamais le motif d'une mesure).

use ent_web_ui::{Alerte, Badge, EnTetePage, EtatVide, Niveau, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;

use super::commun::GardeExamens;
use super::modele::{date_courte, debut_texte_utc, duree_texte, heure_texte_utc};
use super::organisation_modele::{libelle_role, trier_convocations, trier_mes_surveillances};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session as session_web;
use crate::noyau::temps::a_paris;

#[component]
pub fn PageMesConvocationsExamens() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session_web::client().examens_mes_convocations().await });
    view! {
        <Title text="Mes convocations aux examens"/>
        <EnTetePage titre="Mes convocations" sous_titre="Les épreuves à venir : jour, heure, salle, table, matériel."/>
        <nav class="exa-liens" aria-label="Autres pages d'examens">
            <a href="/web/examens/mes-inscriptions">"Mes inscriptions (à signer)"</a>
            " · "
            <a href="/web/examens/mes-certifications">"Mes certifications (Pix, ASSR, PSC1…)"</a>
            " · "
            <a href="/web/examens/mes-invitations">"Cérémonie de remise"</a>
        </nav>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des convocations…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune convocation" message="Aucune convocation n'est publiée pour le moment. Une épreuve apparaît ici dès que la place est attribuée."/>
            }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {trier_convocations(&l).into_iter().map(|c| view! {
                        <li class="jvs-ligne exa-ligne">
                            <h2 class="exa-ligne__titre">{c.libelle.clone()}</h2>
                            {c.modifiee.then(|| view! { <Badge libelle="Modifiée depuis la première publication" ton=TonEtat::Avertissement/> })}
                            <p>{format!("{} · {}", debut_texte_utc(c.debut), duree_texte(c.duree_minutes))}</p>
                            <p>{format!("Salle {} · table {}", c.salle, c.numero_table)}</p>
                            {c.materiel.clone().map(|m| view! { <p class="texte-attenue">{format!("Matériel : {m}")}</p> })}
                            {(!c.mesures.is_empty()).then(|| view! {
                                <p class="texte-attenue">{format!("Aménagements prévus : {}", c.mesures.join(", "))}</p>
                            })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
pub fn PageMesSurveillances() -> impl IntoView {
    view! {
        <Title text="Mes surveillances"/>
        <GardeExamens titre="Mes surveillances" sous_titre="Les salles où vous êtes affecté, avec le créneau et votre rôle.">
            <p><a href="/web/examens/mes-copies">"Mes copies d'examen à corriger"</a></p>
            <Liste/>
        </GardeExamens>
    }
}

#[component]
fn Liste() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session_web::client().examens_mes_surveillances().await });
    view! {
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos surveillances…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune surveillance" message="Vous n'êtes affecté à aucune surveillance."/>
            }.into_any(),
            Some(Ok(l)) => {
                let maintenant = chrono::Utc::now();
                view! {
                    <Alerte niveau=Niveau::Info titre="Seuls la salle, le créneau et votre rôle sont montrés : la liste des candidats reste à la gestion."/>
                    <ul class="jvs-liste">
                        {trier_mes_surveillances(&l, maintenant).into_iter().map(|s| view! {
                            <li class="jvs-ligne exa-ligne">
                                <h2 class="exa-ligne__titre">{s.libelle_epreuve.clone()}</h2>
                                <Badge libelle=libelle_role(&s.role) ton=TonEtat::Info/>
                                <p>{format!(
                                    "{} · de {} à {} · salle {}",
                                    date_courte(a_paris(s.debut).date()),
                                    heure_texte_utc(s.debut),
                                    heure_texte_utc(s.fin),
                                    s.salle
                                )}</p>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
    }
}
