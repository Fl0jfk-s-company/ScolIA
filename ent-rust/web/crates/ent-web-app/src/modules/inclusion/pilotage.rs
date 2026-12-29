//! Pilotage de l'inclusion (socle 35, IN11) : `/web/inclusion/pilotage` : ce qui attend, les échéances, des
//! statistiques qui ne désignent personne, la conformité d'un élève et les avis des élèves. Le serveur juge.

use ent_web_ui::{Badge, EnTetePage, Selection, Squelette, TonEtat};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::pilotage_modele::{libelle_cle, libelle_piste_courte, libelle_rubrique, nombre_masque};
use super::suivi_modele::duree;
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

#[component]
pub fn PagePilotageInclusion() -> impl IntoView {
    let tableau = LocalResource::new(|| async { session::client().inclusion_tableau().await });
    let stats = LocalResource::new(|| async { session::client().inclusion_statistiques().await });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <Title text="Pilotage de l'inclusion"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Pilotage".to_string()
            sous_titre="Ce qui attend une action, les échéances et la vue d'ensemble.".to_string()
        />
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
            Some(Ok(t)) => view! {
                <h2 class="vs-section-titre">"À traiter"</h2>
                <ul class="jvs-liste">
                    <li><a href="/web/inclusion/dossiers">{format!("{} besoin(s) signalé(s) en attente", t.besoins_en_attente)}</a></li>
                    <li><a href="/web/inclusion/a-signer">{format!("{} version(s) aux signatures", t.versions_a_signer)}</a></li>
                    <li><a href="/web/inclusion/suivi-mesures">{format!("{} signalement(s) ouvert(s), {} mesure(s) non lue(s) dont {} à relancer",
                        t.signalements_ouverts, t.mesures_non_lues, t.mesures_a_relancer)}</a></li>
                    <li><a href="/web/inclusion/reunions">{format!("{} réunion(s) à clore, {} à venir sous 30 jours",
                        t.reunions_a_clore, t.reunions_a_venir_30j)}</a></li>
                    <li><a href="/web/inclusion/accompagnants">{format!("{} accompagnement(s), {} sans plage ; {} planifiées sur {} notifiées",
                        t.accompagnements_en_cours, t.accompagnements_sans_plage,
                        duree(t.minutes_planifiees), duree(t.minutes_notifiees))}</a></li>
                </ul>
                <h2 class="vs-section-titre">"Dossiers par étape"</h2>
                <ul class="jvs-liste">
                    {t.dossiers.into_iter().map(|d| view! {
                        <li>{format!("{} : {} ({})", libelle_piste_courte(&d.piste), libelle_cle(&d.etape), d.nombre)}</li>
                    }).collect_view()}
                </ul>
                <h2 class="vs-section-titre">{format!("Échéances à {} jours", t.horizon_jours)}</h2>
                {t.echeances.is_empty().then(|| view! { <p class="texte-attenue">"Aucune."</p> })}
                <ul class="jvs-liste">
                    {t.echeances.into_iter().map(|e| view! {
                        <li class="jvs-ligne">
                            {format!("{} {} : {} le {} ", e.prenom, e.nom, libelle_piste_courte(&e.piste), date_longue(e.echeance))}
                            {e.en_retard.then(|| view! { <Badge libelle="En retard" ton=TonEtat::Avertissement/> })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <h2 class="vs-section-titre">"Statistiques"</h2>
        <p class="texte-attenue">"Les effectifs de moins de cinq élèves ne sont pas affichés."</p>
        {move || match stats.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| stats.refetch())/> }.into_any(),
            Some(Ok(l)) => view! {
                <table class="ui-tableau">
                    <caption class="visuellement-cache">"Effectifs de l'inclusion"</caption>
                    <thead><tr><th scope="col">"Rubrique"</th><th scope="col">"Détail"</th><th scope="col">"Élèves"</th></tr></thead>
                    <tbody>
                        {l.into_iter().map(|c| view! {
                            <tr><td>{libelle_rubrique(&c.rubrique)}</td><td>{libelle_cle(&c.cle)}</td><td>{nombre_masque(c.nombre)}</td></tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any(),
        }}
        <h2 class="vs-section-titre">"Un élève"</h2>
        <ChoixEleve id="inc-pil-eleve".to_string() choisi=eleve/>
        {move || eleve.get().map(|(e, _)| view! { <UnEleve eleve=e/> })}
        <ParMesure/>
    }
}

#[component]
fn UnEleve(eleve: Uuid) -> impl IntoView {
    let conformite =
        LocalResource::new(
            move || async move { session::client().inclusion_conformite(eleve).await },
        );
    let retours = LocalResource::new(move || async move {
        session::client().inclusion_retours_eleve(eleve).await
    });
    view! {
        {move || match conformite.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| conformite.refetch())/> }.into_any(),
            Some(Ok(c)) => view! {
                <p>{format!("{} réunion(s) tenue(s){}, {} accompagnement(s), {} signalement(s) ouvert(s).",
                    c.reunions_tenues,
                    c.derniere_reunion.map(|d| format!(", la dernière le {}", date_longue(d))).unwrap_or_default(),
                    c.accompagnements_en_cours, c.signalements_ouverts)}</p>
                <ul class="jvs-liste">
                    {c.dossiers.into_iter().map(|d| view! {
                        <li class="jvs-ligne">
                            {format!("{} : {}{}{}. {} lecture(s). Signatures : {}.",
                                libelle_piste_courte(&d.piste), libelle_cle(&d.etape),
                                if d.en_vigueur { ", en vigueur" } else { ", pas en vigueur" },
                                d.echeance.map(|x| format!(", échéance le {}", date_longue(x))).unwrap_or_default(),
                                d.lectures,
                                if d.signatures.is_empty() { "aucune".to_string() } else { d.signatures.join(", ") })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
        <h3 class="vs-sous-titre">"Avis de l'élève sur ses mesures"</h3>
        {move || match retours.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| retours.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun avis."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul>{l.into_iter().map(|r| view! {
                    <li>{format!("{} : {} ({})", r.libelle, libelle_cle(&r.avis), date_heure_paris(r.le))}</li>
                }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

#[component]
fn ParMesure() -> impl IntoView {
    let catalogue = LocalResource::new(|| async { session::client().catalogue_sante().await });
    let code = RwSignal::new(String::new());
    let liste = LocalResource::new(move || {
        let c = code.get();
        async move {
            if c.is_empty() {
                Ok(None)
            } else {
                session::client()
                    .inclusion_eleves_par_mesure(&c)
                    .await
                    .map(Some)
            }
        }
    });
    view! {
        <h2 class="vs-section-titre">"Élèves concernés par une mesure"</h2>
        {move || catalogue.get().and_then(Result::ok).map(|c| {
            let mut o = vec![(String::new(), "Choisir une mesure".to_string())];
            o.extend(c.amenagements.into_iter().map(|a| (a.code, a.libelle)));
            view! { <Selection id="inc-pil-mesure" libelle="Mesure" valeur=code options=o/> }
        })}
        {move || match liste.get() {
            Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève."</p> }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul class="jvs-liste">{l.into_iter().map(|e| view! { <li>{format!("{} {}", e.prenom, e.nom)}</li> }).collect_view()}</ul>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}
