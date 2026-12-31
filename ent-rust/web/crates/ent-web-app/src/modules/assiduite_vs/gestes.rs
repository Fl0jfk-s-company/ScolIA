//! Petits gestes d'assiduité (socle 12) : relances d'une absence, localisation et retard annoncé à l'accueil,
//! arrêt d'un mois, désignation du référent, trace des exports. Le serveur décide des droits.

use chrono::{NaiveDate, NaiveTime};
use ent_types::assiduite::DeclarerMissionBody;
use ent_web_api::{RelanceEpisode, LIEUX_LOCALISATION};
use ent_web_ui::{
    Alerte, Bouton, ChampTexte, EtatVide, Niveau, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use crate::composants_metier::recherche_personnel::RecherchePersonnel;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

pub fn libelle_relance(r: &RelanceEpisode) -> String {
    let etape = match r.etape.as_str() {
        "rappel" => "Rappel",
        "canal_externe" => "Relance par un autre canal",
        "sans_reponse" => "Passage en « sans réponse »",
        "proposition_sans_motif" => "Proposition « sans motif »",
        _ => "Relance",
    };
    let statut = match r.statut.as_str() {
        "envoyee" => "partie",
        "proposee" => "proposée à la vie scolaire",
        "sautee" => "non envoyée",
        _ => "état inconnu",
    };
    format!("{etape} du {} : {statut}", r.jour_prevu.format("%d/%m/%Y"))
}

/// Relances d'une absence, chargées à la demande.
#[component]
pub fn RelancesEpisode(episode: Uuid) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let o = ouvert.get();
        async move {
            if o {
                session::client().relances_episode(episode).await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    view! {
        <Bouton variante=Variante::Discret taille=Taille::Compacte
            on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            {move || if ouvert.get() { "Masquer les relances" } else { "Voir les relances de cette absence" }}
        </Bouton>
        {move || ouvert.get().then(|| match liste.get() {
            None | Some(Ok(None)) => view! { <Squelette lignes=2 libelle="Chargement des relances…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucune relance pour cette absence."</p> }.into_any(),
            Some(Ok(Some(l))) => view! {
                <ul class="jvs-liste">{l.iter().map(|r| view! { <li>{libelle_relance(r)}</li> }).collect_view()}</ul>
            }.into_any(),
        })}
    }
}

/// À l'accueil : dire où est l'élève, ou qu'il arrivera plus tard.
#[component]
pub fn GestesAccueil(eleve_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let lieu = RwSignal::new("infirmerie".to_string());
    let heure = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let localiser = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let l = lieu.get_untracked();
        ecriture.lancer(async move {
            session::client().localiser_eleve(eleve_id, &l).await?;
            Ok("Localisation notée : les appels ouverts en tiennent compte.".to_string())
        });
    };
    let annoncer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(h) = NaiveTime::parse_from_str(heure.get_untracked().trim(), "%H:%M") else {
            erreur.set(Some("Heure d'arrivée au format 10:00.".into()));
            return;
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().annoncer_retard(eleve_id, h).await?;
            Ok("Retard annoncé : l'élève est attendu à cette heure.".to_string())
        });
    };
    let lieux: Vec<(String, String)> = LIEUX_LOCALISATION
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <form class="fgc-formulaire" on:submit=localiser novalidate=true aria-label="Localiser l'élève">
            <Selection id="acc-lieu" libelle="L'élève est ici" valeur=lieu
                options=lieux/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter la localisation"</Bouton>
        </form>
        <form class="fgc-formulaire" on:submit=annoncer novalidate=true aria-label="Annoncer un retard">
            <ChampTexte id="acc-arrivee" libelle="Il arrivera à" valeur=heure genre="time"/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Annoncer le retard"</Bouton>
        </form>
    }
}

/// Mission de représentation d'un élève délégué (AS-168) : pré-remplit l'appel, n'est jamais une absence.
#[component]
pub fn MissionDelegue(eleve_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    let jour = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let instance = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(j) = jour.get_untracked().parse::<NaiveDate>() else {
            erreur.set(Some("Choisissez le jour de la mission.".into()));
            return;
        };
        erreur.set(None);
        let heure = |s: String| NaiveTime::parse_from_str(s.trim(), "%H:%M").ok();
        let corps = DeclarerMissionBody {
            eleve_id,
            jour: j,
            heure_debut: heure(debut.get_untracked()),
            heure_fin: heure(fin.get_untracked()),
            instance: Some(instance.get_untracked()).filter(|t| !t.trim().is_empty()),
        };
        ecriture.lancer(async move {
            session::client().declarer_mission(&corps).await?;
            Ok(
                "Mission notée : l'élève est attendu en instance, ce n'est pas une absence."
                    .to_string(),
            )
        });
    };
    view! {
        <details>
            <summary>"Mission de délégué"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true aria-label="Déclarer une mission">
                <ChampTexte id="mis-jour" libelle="Jour" valeur=jour genre="date" requis=true/>
                <ChampTexte id="mis-debut" libelle="De (facultatif)" valeur=debut genre="time"/>
                <ChampTexte id="mis-fin" libelle="À (facultatif)" valeur=fin genre="time"/>
                <ChampTexte id="mis-instance" libelle="Instance (facultatif)" valeur=instance/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Noter la mission"</Bouton>
            </form>
        </details>
    }
}

/// Feuille d'appel de secours du jour (AS-197) : préparée à la demande, puis imprimée.
#[component]
pub fn FeuilleSecours() -> impl IntoView {
    let demandee = RwSignal::new(false);
    let liste = LocalResource::new(move || {
        let d = demandee.get();
        async move {
            if d {
                session::client().feuille_secours().await.map(Some)
            } else {
                Ok(None)
            }
        }
    });
    let imprimer = move |_| {
        #[cfg(feature = "hydrate")]
        if let Some(w) = web_sys::window() {
            let _ = w.print();
        }
    };
    view! {
        <section class="ra-section" aria-labelledby="asd-secours">
            <h2 id="asd-secours" class="vs-section-titre">"Feuille d'appel de secours"</h2>
            <p class="texte-attenue">"En cas de panne : les classes du jour et leurs élèves, à imprimer puis à saisir au retour."</p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demandee.set(true))>"Préparer la feuille"</Bouton>
            {move || match liste.get() {
                None | Some(Ok(None)) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucune classe n'a cours aujourd'hui."</p> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <Bouton variante=Variante::Primaire on_click=Callback::new(imprimer)>"Imprimer"</Bouton>
                    <div class="feuille-secours">
                        {l.into_iter().map(|c| view! {
                            <section class="feuille-secours__classe">
                                <h3>{format!("{} — {}", c.classe, c.seances.join(" · "))}</h3>
                                <ul class="jvs-liste">{c.eleves.into_iter().map(|n| view! { <li>"☐ " {n}</li> }).collect_view()}</ul>
                            </section>
                        }).collect_view()}
                    </div>
                }.into_any(),
            }}
        </section>
    }
}

/// « 2026-11 » → premier jour du mois.
pub fn lire_mois(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{}-01", texte.trim()), "%Y-%m-%d").ok()
}

/// Arrêt manuel d'un mois terminé (direction) ; la tâche automatique le fait aussi.
#[component]
pub fn ArretDuMois() -> impl IntoView {
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let mois = RwSignal::new(String::new());
    let confirme = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(m) = lire_mois(&mois.get_untracked()) else {
            erreur.set(Some("Choisissez le mois (format 2026-11).".into()));
            return;
        };
        erreur.set(None);
        if !confirme.get_untracked() {
            confirme.set(true);
            return;
        }
        confirme.set(false);
        ecriture.lancer(async move {
            let a = session::client().arreter_mois_assiduite(m).await?;
            Ok(if a.arrete_maintenant {
                format!(
                    "Mois arrêté : décompte figé pour {} élève(s).",
                    a.eleves.len()
                )
            } else {
                "Ce mois était déjà arrêté : rien n'a changé.".to_string()
            })
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="asd-arret">
            <h2 id="asd-arret" class="vs-section-titre">"Arrêter un mois"</h2>
            <p class="texte-attenue">
                "Le décompte du mois est figé ; les corrections ultérieures apparaissent en rectifications. Cela ne se défait pas."
            </p>
            <RetourEcriture ecriture=ecriture/>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="asd-arret-mois" libelle="Mois terminé" valeur=mois genre="month" requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>
                    {move || if confirme.get() { "Confirmer l'arrêt du mois" } else { "Arrêter ce mois" }}
                </Bouton>
            </form>
        </section>
    }
}

/// Désigner le référent du dossier annuel.
#[component]
pub fn DesignerReferent(eleve_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    view! {
        <details>
            <summary>"Désigner le référent"</summary>
            <RecherchePersonnel id="dos-referent" libelle="Rechercher la personne" action="Désigner référent"
                on_choisir=Callback::new(move |(user, nom): (Uuid, String)| {
                    ecriture.lancer(async move {
                        session::client().dossier_annuel_referent(eleve_id, user).await?;
                        Ok(format!("{nom} est référent de ce dossier."))
                    });
                })/>
        </details>
    }
}

fn libelle_nature(n: &str) -> &'static str {
    match n {
        "registre" => "Registre d'appel",
        "employeur" => "Absences pour l'employeur",
        "boursiers" => "Absences des boursiers",
        _ => "Autre",
    }
}

/// Trace des exports, pour la direction et le secrétariat.
#[component]
pub fn TracesExport() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().traces_export_assiduite().await });
    view! {
        <section class="ra-section" aria-labelledby="asd-traces">
            <h2 id="asd-traces" class="vs-section-titre">"Exports réalisés"</h2>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ent_web_api::ApiError::Interdit(_))) => view! {
                    <p class="texte-attenue">"La liste des exports est réservée à la direction et au secrétariat."</p>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun export" message="Aucun fichier n'a encore été exporté."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <table class="jvs-tableau">
                        <caption>"Derniers exports d'assiduité"</caption>
                        <thead>
                            <tr>
                                <th scope="col">"Date"</th>
                                <th scope="col">"Fichier"</th>
                                <th scope="col">"Période"</th>
                                <th scope="col">"Lignes"</th>
                            </tr>
                        </thead>
                        <tbody>
                            {l.into_iter().map(|t| {
                                let periode = match (t.du, t.au) {
                                    (Some(a), Some(b)) => format!("{} au {}", a.format("%d/%m/%Y"), b.format("%d/%m/%Y")),
                                    (None, Some(b)) => format!("jusqu'au {}", b.format("%d/%m/%Y")),
                                    _ => String::new(),
                                };
                                let fichier = match t.classe {
                                    Some(c) => format!("{} ({c})", libelle_nature(&t.nature)),
                                    None => libelle_nature(&t.nature).to_string(),
                                };
                                view! {
                                    <tr>
                                        <th scope="row">{date_heure_paris(t.exporte_le)}</th>
                                        <td>{fichier}</td>
                                        <td>{periode}</td>
                                        <td>{t.lignes}</td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table>
                }.into_any(),
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_mois() {
        assert_eq!(lire_mois("2026-11"), NaiveDate::from_ymd_opt(2026, 11, 1));
        assert!(lire_mois("novembre").is_none());
    }
}
