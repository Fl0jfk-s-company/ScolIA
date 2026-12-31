//! Accompagnement humain (socle 35, IN4) : `/web/inclusion/accompagnants`, pour la gestion. Affecter un
//! accompagnant à un élève, définir ses plages de la semaine (chevauchements signalés, jamais bloquants),
//! terminer, et comparer les heures notifiées aux heures planifiées.

use ent_web_api::inclusion_suivi::Accompagnement;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::choix_agent::ChoixAgent;
use super::suivi_modele::{
    duree, libelle_jour, libelle_type_accompagnement, minutes_depuis_heures, options_jours,
    options_motifs_fin, options_types_accompagnement, plage,
};
use crate::modules::orientation::choix::ChoixEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;

#[component]
pub fn PageAccompagnants() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().inclusion_accompagnements(false).await });
    let synthese =
        LocalResource::new(|| async { session::client().inclusion_synthese_aesh().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        synthese.refetch();
    }));
    let alerte = RwSignal::new(None::<String>);
    view! {
        <Title text="Accompagnants"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Accompagnants des élèves".to_string()
            sous_titre="Affectations, plages de la semaine et heures notifiées.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || alerte.get().map(|m| view! { <Alerte niveau=Niveau::Avertissement titre=m/> })}
        <Affecter ecriture=ecriture/>
        <h2 class="vs-section-titre">"Accompagnements en cours"</h2>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun accompagnement en cours."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|a| view! { <Ligne a=a ecriture=ecriture alerte=alerte/> }).collect_view().into_any(),
        }}
        <h2 class="vs-section-titre">"Heures par élève"</h2>
        {move || match synthese.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| synthese.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucun élève accompagné."</p> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|s| view! {
                        <li class="jvs-ligne">
                            <strong>{format!("{} {}", s.prenom, s.nom)}</strong>
                            {format!(" : {} planifiées sur {} notifiées ", duree(s.minutes_planifiees), duree(s.minutes_notifiees))}
                            {(s.minutes_planifiees < s.minutes_notifiees).then(|| view! { <Badge libelle="Heures manquantes" ton=TonEtat::Avertissement/> })}
                        </li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Affecter(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let agent = RwSignal::new(None::<(Uuid, String)>);
    let kind = RwSignal::new("individuelle".to_string());
    let heures = RwSignal::new(String::new());
    let temporaire = RwSignal::new(false);
    let affecter = move |(): ()| {
        let (Some((e, _)), Some((a, _))) = (eleve.get_untracked(), agent.get_untracked()) else {
            ecriture
                .erreur
                .set(Some("Choisissez un élève et un accompagnant.".to_string()));
            return;
        };
        let minutes = match minutes_depuis_heures(&heures.get_untracked()) {
            Ok(m) => m,
            Err(m) => {
                ecriture.erreur.set(Some(m.to_string()));
                return;
            }
        };
        let (k, t) = (kind.get_untracked(), temporaire.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .inclusion_affecter_accompagnant(e, a, &k, minutes, t)
                .await?;
            Ok("Accompagnant affecté. Définissez maintenant ses plages.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Affecter un accompagnant"</summary>
            <ChoixEleve id="inc-acc-eleve".to_string() choisi=eleve/>
            <ChoixAgent id="inc-acc-agent".to_string() choisi=agent/>
            <Selection id="inc-acc-type" libelle="Type d'aide" valeur=kind options=options_types_accompagnement()/>
            <ChampTexte id="inc-acc-heures" libelle="Heures notifiées par semaine" valeur=heures inputmode="decimal"/>
            <Case id="inc-acc-temp" libelle="Accompagnant temporaire (remplacement)" coche=temporaire/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(affecter)>"Affecter"</Bouton>
            </div>
        </details>
    }
}

#[component]
fn Ligne(a: Accompagnement, ecriture: Ecriture, alerte: RwSignal<Option<String>>) -> impl IntoView {
    let id = a.id;
    // La saisie part des plages en place : l'enregistrement remplace tout.
    let plages = RwSignal::new(
        a.plages
            .iter()
            .map(|p| (p.nature.clone(), p.jour_semaine, p.debut, p.fin))
            .collect::<Vec<_>>(),
    );
    let jour = RwSignal::new("1".to_string());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let nature = RwSignal::new("cours".to_string());
    let motif = RwSignal::new("fin_notification".to_string());
    let eleve = format!("{} {}", a.prenom, a.nom);
    let ajouter = move |(): ()| match plage(
        &jour.get_untracked(),
        &debut.get_untracked(),
        &fin.get_untracked(),
    ) {
        Ok((j, d, f)) => {
            ecriture.erreur.set(None);
            plages.update(|l| l.push((nature.get_untracked(), j, d, f)));
        }
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let enregistrer = move |(): ()| {
        let l = plages.get_untracked();
        ecriture.lancer(async move {
            let r = session::client().inclusion_definir_plages(id, &l).await?;
            // Le chevauchement est signalé par le serveur et reste affiché après le rechargement.
            alerte.set((!r.conflits.is_empty()).then(|| {
                let c = &r.conflits[0];
                format!(
                    "Plages enregistrées, mais l'accompagnant a déjà {} {} le {}.",
                    c.autre_eleve_prenom,
                    c.autre_eleve_nom,
                    libelle_jour(c.jour_semaine).to_lowercase()
                )
            }));
            Ok("Plages enregistrées.".to_string())
        });
    };
    let remplacant = RwSignal::new(None::<(Uuid, String)>);
    let fin_remplacement = RwSignal::new(String::new());
    let remplacer = move |(): ()| {
        let (Some((agent, _)), Ok(fin)) = (
            remplacant.get_untracked(),
            chrono::NaiveDate::parse_from_str(&fin_remplacement.get_untracked(), "%Y-%m-%d"),
        ) else {
            ecriture.erreur.set(Some(
                "Choisissez un remplaçant et le dernier jour.".to_string(),
            ));
            return;
        };
        ecriture.lancer(async move {
            session::client()
                .inclusion_remplacer_accompagnant(id, agent, fin)
                .await?;
            Ok("Remplacement enregistré : les plages sont reprises.".to_string())
        });
    };
    let remplacable = a.fin_prevue.is_none();
    let terminer = move |(): ()| {
        let m = motif.get_untracked();
        ecriture.lancer(async move {
            session::client()
                .inclusion_terminer_accompagnement(id, &m)
                .await?;
            Ok("Accompagnement terminé.".to_string())
        });
    };
    view! {
        <details>
            <summary>
                <strong>{eleve}</strong> " : " {a.agent_nom.clone()} " "
                {a.temporaire.then(|| view! { <Badge libelle="Temporaire" ton=TonEtat::Neutre/> })}
                {(a.minutes_planifiees < i64::from(a.minutes_notifiees)).then(|| view! { <Badge libelle="Heures à planifier" ton=TonEtat::Avertissement/> })}
            </summary>
            <p>
                {format!("{}, depuis le {}{}. {} planifiées sur {} notifiées.",
                    libelle_type_accompagnement(&a.type_accompagnement), date_longue(a.du),
                    a.au.map(|d| format!(" jusqu'au {}", date_longue(d))).unwrap_or_default(),
                    duree(a.minutes_planifiees), duree(i64::from(a.minutes_notifiees)))}
            </p>
            {move || view! {
                <ul class="ui-liste">
                    {plages.get().into_iter().enumerate().map(|(i, (n, j, d, f))| view! {
                        <li class="ui-liste__element">
                            <span class="ui-liste__principal">
                                {format!("{} de {} à {}{}", libelle_jour(j), d.format("%H:%M"), f.format("%H:%M"),
                                    if n == "pause_meridienne" { " (pause méridienne)" } else { "" })}
                            </span>
                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                plages.update(|l| { if i < l.len() { l.remove(i); } });
                            })>"Enlever"</Bouton>
                        </li>
                    }).collect_view()}
                </ul>
            }}
            <Selection id=format!("inc-pl-jour-{id}") libelle="Jour" valeur=jour options=options_jours()/>
            <ChampTexte id=format!("inc-pl-debut-{id}") libelle="Début" genre="time" valeur=debut/>
            <ChampTexte id=format!("inc-pl-fin-{id}") libelle="Fin" genre="time" valeur=fin/>
            <Selection id=format!("inc-pl-nature-{id}") libelle="Moment" valeur=nature
                options=[("cours", "Cours"), ("pause_meridienne", "Pause méridienne")].map(|(c, l)| (c.to_string(), l.to_string())).to_vec()/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(ajouter)>"Ajouter la plage"</Bouton>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer les plages"</Bouton>
            </div>
            {a.fin_prevue.map(|d| view! { <p>{format!("Remplacement jusqu'au {} inclus.", date_longue(d))}</p> })}
            {remplacable.then(|| view! {
                <details>
                    <summary>"Remplacer cet accompagnant absent"</summary>
                    <ChoixAgent id=format!("inc-rem-agent-{id}") choisi=remplacant/>
                    <ChampTexte id=format!("inc-rem-fin-{id}") libelle="Dernier jour" genre="date" valeur=fin_remplacement/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(remplacer)>"Remplacer"</Bouton>
                    </div>
                </details>
            })}
            <Selection id=format!("inc-fin-{id}") libelle="Motif de fin" valeur=motif options=options_motifs_fin()/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(terminer)>"Terminer l'accompagnement"</Bouton>
            </div>
        </details>
    }
}
