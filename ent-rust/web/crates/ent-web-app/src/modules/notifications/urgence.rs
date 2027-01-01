//! Alertes d'urgence (socle 8, N10) : préparer, voir qui sera prévenu, déclencher, suivre les accusés ; et, pour chacun,
//! accuser réception. Tant que la remise externe n'est pas branchée, l'écran le dit.

use ent_web_api::{ApercuUrgence, ApiError, SuiviUrgence};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Taille,
    TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use serde_json::json;

use crate::modules::frm::resultats::adresse_donnees_csv;
use crate::modules::rh_statut::modele::{cellule_csv, csv};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

const HORS_ENT: &str =
    "Aucun SMS, e-mail ni notification ne part : prévenez aussi par les moyens habituels.";

#[component]
pub fn PageUrgence() -> impl IntoView {
    let moteur = use_droits_moteur();
    let declenche = move || moteur.get().a("notifications.urgence.declencher");
    view! {
        <Title text="Alertes d'urgence"/>
        <EnTetePage titre="Alertes d'urgence".to_string() sous_titre="Les alertes reçues et, pour les personnes habilitées, leur déclenchement.".to_string()/>
        <MesAlertes/>
        {move || declenche().then(|| view! { <Declencher/> })}
        {move || (declenche() && moteur.get().a("notifications.urgence.modeles.gerer")).then(|| view! { <Modeles/> })}
    }
}

/// NTF : les textes d'urgence relus et adaptés par l'établissement. Le serveur refuse un texte hors bornes ou qui parle
/// d'exercice.
#[component]
fn Modeles() -> impl IntoView {
    let modeles = LocalResource::new(|| async { session::client().modeles_urgence().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| modeles.refetch()));
    view! {
        <section aria-labelledby="urg-modeles">
            <h2 id="urg-modeles">"Textes des alertes"</h2>
            <p class="texte-attenue">"Relisez-les à froid, une fois par an : ils partent tels quels."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match modeles.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des textes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| modeles.refetch())/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|m| view! {
                    <ModeleTexte code=m.code titre=m.titre texte=m.texte actif=m.actif a_revoir=m.revision_due ecriture=ecriture/>
                }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn ModeleTexte(
    code: String,
    titre: String,
    texte: String,
    actif: bool,
    a_revoir: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let saisie = RwSignal::new(texte);
    let en_service = RwSignal::new(actif);
    let id = format!("urg-modele-{code}");
    let accessible = format!("Enregistrer le texte : {titre}");
    view! {
        <details>
            <summary>
                {titre.clone()}
                {(!actif).then_some(" (hors service)")}
                {a_revoir.then_some(" (à relire)")}
            </summary>
            <ZoneTexte id=id.clone() libelle=titre valeur=saisie aide="De 10 à 600 caractères."/>
            <Case id=format!("{id}-actif") libelle="Proposé au déclenchement" coche=en_service/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours libelle_accessible=accessible
                on_click=Callback::new(move |_| {
                    let code = code.clone();
                    let texte = saisie.get_untracked();
                    let actif = en_service.get_untracked();
                    ecriture.lancer(async move {
                        session::client().regler_modele_urgence(&code, &texte, actif).await?;
                        Ok("Texte enregistré et marqué relu.".to_string())
                    });
                })>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn MesAlertes() -> impl IntoView {
    let alertes = LocalResource::new(|| async { session::client().mes_alertes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| alertes.refetch()));
    view! {
        <section class="ra-section" aria-labelledby="urg-recues">
            <h2 id="urg-recues" class="vs-section-titre">"Pour moi"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match alertes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| alertes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune alerte."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|a| {
                            let id = a.urgence_id;
                            view! {
                                <li class="jvs-ligne">
                                    <div>
                                        <strong>{if a.exercice { "Exercice. " } else { "" }} {a.texte}</strong>
                                        <p class="texte-attenue">{date_heure_paris(a.declenche_le)}</p>
                                    </div>
                                    {if a.accuse_le.is_some() {
                                        view! { <Badge libelle="Reçu confirmé" ton=TonEtat::Ok/> }.into_any()
                                    } else {
                                        view! {
                                            <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().accuser_alerte(id).await?;
                                                    Ok("Réception confirmée.".to_string())
                                                }))
                                            >"J'ai reçu"</Bouton>
                                        }.into_any()
                                    }}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Secondes en clair : « 40 s », « 3 min 05 s ».
fn duree(s: i64) -> String {
    if s < 60 {
        format!("{s} s")
    } else {
        format!("{} min {:02} s", s / 60, s % 60)
    }
}

/// Le compte rendu d'une alerte, pour le registre de sûreté.
fn compte_rendu(
    (texte, debut, exercice, simulee): &(String, String, bool, bool),
    s: &SuiviUrgence,
) -> String {
    let delai = |d: Option<i64>| d.map(duree).unwrap_or_else(|| "Aucun accusé".into());
    let mut lignes = vec![
        ("Message", texte.clone()),
        ("Déclenchée le", debut.clone()),
        ("Exercice", if *exercice { "oui" } else { "non" }.into()),
        (
            "Envoi réel par SMS, e-mail ou push",
            if *simulee { "non" } else { "oui" }.into(),
        ),
        (
            "Personnels ayant accusé réception",
            format!("{} sur {}", s.personnels.accuses, s.personnels.total),
        ),
        (
            "Familles ayant accusé réception",
            format!("{} sur {}", s.familles.accuses, s.familles.total),
        ),
        ("Délai pour la moitié des accusés", delai(s.delai_median_s)),
        ("Délai du dernier accusé", delai(s.delai_dernier_s)),
        ("Sans moyen de contact", s.non_joignables.to_string()),
        ("Exclus", s.exclus.to_string()),
    ];
    lignes.extend(
        s.sans_accuse
            .iter()
            .filter_map(|x| x.nom.clone())
            .map(|n| ("Personnel sans accusé", n)),
    );
    let lignes: Vec<Vec<String>> = lignes
        .into_iter()
        .map(|(a, b)| vec![cellule_csv(a), cellule_csv(&b)])
        .collect();
    csv(&["Rubrique", "Valeur"], &lignes)
}

#[component]
fn Declencher() -> impl IntoView {
    let modeles = LocalResource::new(|| async { session::client().modeles_urgence().await });
    let passees = LocalResource::new(|| async { session::client().urgences().await });
    let modele = RwSignal::new(String::new());
    let phrase = RwSignal::new(String::new());
    let exercice = RwSignal::new(false);
    let familles = RwSignal::new(false);
    let apercu = RwSignal::new(None::<ApercuUrgence>);
    let erreur = RwSignal::new(None::<String>);
    let en_cours = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        apercu.set(None);
        passees.refetch();
    }));
    let preparer = Callback::new(move |_| {
        if en_cours.get_untracked() {
            return;
        }
        let p = phrase.get_untracked();
        let demande = json!({
            "modele": modele.get_untracked(),
            "exercice": exercice.get_untracked(),
            "avec_familles": familles.get_untracked(),
            "phrase": (!p.trim().is_empty()).then(|| p.trim().to_string()),
        });
        en_cours.set(true);
        erreur.set(None);
        spawn_local(async move {
            let r = session::client().preparer_urgence(demande).await;
            en_cours.set(false);
            match r {
                Ok(a) => apercu.set(Some(a)),
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <section class="ra-section" aria-labelledby="urg-declencher">
            <h2 id="urg-declencher" class="vs-section-titre">"Déclencher une alerte"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <label class="ui-champ__libelle" for="urg-modele">"Situation"</label>
            <select id="urg-modele" prop:value=move || modele.get() on:change=move |ev| modele.set(event_target_value(&ev))>
                <option value="">"Choisir"</option>
                {move || modeles.get().and_then(Result::ok).map(|l| l.into_iter().filter(|m| m.actif && m.declenchable).map(|m| view! {
                    <option value=m.code>{m.titre}</option>
                }).collect_view())}
            </select>
            <ChampTexte id="urg-phrase" libelle="Précision (facultative)" valeur=phrase/>
            <Case id="urg-exercice" libelle="C'est un exercice" coche=exercice/>
            <Case id="urg-familles" libelle="Exercice : prévenir aussi les familles" coche=familles/>
            <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=preparer>"Voir qui sera prévenu"</Bouton>
            {move || apercu.get().map(|a| {
                let id = a.preparation_id;
                view! {
                    <div class="qualite-carte">
                        <p><strong>{a.texte}</strong></p>
                        <p>{format!("{} personnel(s), {} famille(s), {} exclu(s), {} sans moyen de contact.", a.audience.personnels, a.audience.familles, a.audience.exclus, a.audience.non_joignables)}</p>
                        {a.remise_simulee.then(|| view! { <Alerte niveau=Niveau::Avertissement titre=HORS_ENT.to_string()/> })}
                        <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(move |_| ecriture.lancer_unique(
                            "Vérifiez la liste ci-dessous avant de relancer.",
                            async move {
                                session::client().declencher_urgence(id).await?;
                                Ok("Alerte déclenchée.".to_string())
                            },
                        ))>"Déclencher maintenant"</Bouton>
                    </div>
                }
            })}
        </section>
        <section class="ra-section" aria-labelledby="urg-suivi">
            <h2 id="urg-suivi" class="vs-section-titre">"Alertes passées et en cours"</h2>
            {move || match passees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| passees.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune alerte."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|u| {
                            let id = u.id;
                            let suivi = RwSignal::new(None::<Result<SuiviUrgence, ApiError>>);
                            let entete = StoredValue::new((u.texte.clone(), date_heure_paris(u.declenche_le), u.exercice, u.remise_simulee));
                            view! {
                                <li class="jvs-ligne">
                                    <div>
                                        <strong>{if u.exercice { "Exercice. " } else { "" }} {u.texte}</strong>
                                        <p class="texte-attenue">{date_heure_paris(u.declenche_le)}</p>
                                        {move || suivi.get().map(|r| match r {
                                            Err(e) => view! { <p class="ui-champ__erreur" role="alert">{e.message_utilisateur()}</p> }.into_any(),
                                            Ok(s) => {
                                                let adresse = adresse_donnees_csv(entete.with_value(|e| compte_rendu(e, &s)).trim_start_matches('\u{feff}'));
                                                let manquants = s.sans_accuse.iter().filter_map(|x| x.nom.clone()).collect::<Vec<_>>().join(", ");
                                                view! {
                                                    <p role="status">{format!("Personnels : {} sur {}. Familles : {} sur {}.", s.personnels.accuses, s.personnels.total, s.familles.accuses, s.familles.total)}</p>
                                                    {(!manquants.is_empty()).then(|| view! { <p>{format!("Sans réponse : {manquants}")}</p> })}
                                                    <p><a href=adresse download="compte-rendu-alerte.csv">"Compte rendu (tableur)"</a></p>
                                                }.into_any()
                                            }
                                        })}
                                    </div>
                                    <Bouton variante=Variante::Discret taille=Taille::Compacte on_click=Callback::new(move |_| {
                                        spawn_local(async move { suivi.set(Some(session::client().suivi_urgence(id).await)) });
                                    })>"Suivi"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests_compte_rendu {
    use super::duree;

    #[test]
    fn durees_lisibles() {
        assert_eq!(duree(40), "40 s");
        assert_eq!(duree(185), "3 min 05 s");
    }
}
