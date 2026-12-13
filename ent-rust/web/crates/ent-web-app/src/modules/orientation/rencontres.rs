//! Rencontres obligatoires (3e, 2de) et entretiens d'orientation : tableau de suivi, entretiens par élève, faits partagés par la
//! psychologue, fil de parcours. Le serveur juge la portée de chaque élève (D-022) ; le compte rendu reste masqué pour qui ne
//! tient pas les entretiens (R-OR20).

use ent_web_api::{EntretienOri, FilOri, RencontreOri};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EtatVide, Niveau, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{
    instant_depuis_saisie, libelle_etat_entretien, libelle_etat_rencontre,
    libelle_nature_entretien, plage_fr, ETATS_RENCONTRE, NATURES_ENTRETIEN,
};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn opt(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|x| !x.is_empty())
}

fn ton_rencontre(etat: &str) -> TonEtat {
    match etat {
        "faite" => TonEtat::Ok,
        "refusee" | "impossible" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

#[component]
pub fn Rencontres(annee: Uuid) -> impl IntoView {
    let relancer = RwSignal::new(false);
    let tableau = LocalResource::new(move || {
        let r = relancer.get();
        async move { session::client().ori_rencontres(None, r).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| tableau.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="fgc-section" aria-labelledby="ori-renc">
            <h2 id="ori-renc" class="vs-section-titre">"Rencontres obligatoires"</h2>
            <Alerte niveau=Niveau::Info titre="Chaque élève de 3e et de 2de doit se voir proposer une rencontre. Un entretien « rencontre obligatoire » tenu la marque faite ; un refus ou une impossibilité se motive."/>
            <Ouverture annee=annee ecriture=ecriture/>
            <Case id="ori-renc-relancer" libelle="Seulement celles à relancer" coche=relancer/>
            {move || match tableau.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/> }.into_any(),
                Some(Ok(t)) => view! {
                    <p>
                        <Badge libelle=format!("{} à proposer", t.synthese.attendues) ton=TonEtat::Neutre/> " "
                        <Badge libelle=format!("{} proposée(s)", t.synthese.proposees) ton=TonEtat::Neutre/> " "
                        <Badge libelle=format!("{} faite(s)", t.synthese.faites) ton=TonEtat::Ok/> " "
                        <Badge libelle=format!("{} refusée(s)", t.synthese.refusees) ton=TonEtat::Avertissement/> " "
                        <Badge libelle=format!("{} impossible(s)", t.synthese.impossibles) ton=TonEtat::Avertissement/>
                    </p>
                    {if t.lignes.is_empty() {
                        view! { <EtatVide titre="Aucune rencontre" message="Ouvrez la campagne pour un niveau, ou aucun élève de votre périmètre n'est concerné."/> }.into_any()
                    } else {
                        t.lignes.into_iter().map(|l| view! { <Ligne l=l ecriture=ecriture/> }).collect_view().into_any()
                    }}
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Ouverture(annee: Uuid, ecriture: Ecriture) -> impl IntoView {
    let plan = LocalResource::new(move || async move { session::client().ori_plan(annee).await });
    let niveau = RwSignal::new(String::new());
    view! {
        <details>
            <summary>"Ouvrir la campagne pour un niveau"</summary>
            {move || match plan.get() {
                Some(Ok(p)) if !p.niveaux.is_empty() => {
                    let options: Vec<(String, String)> = p.niveaux.iter().map(|n| (n.niveau_id.to_string(), n.niveau_libelle.clone())).collect();
                    view! {
                        <Selection id="ori-renc-niveau" libelle="Niveau" valeur=niveau options=options/>
                        <div class="fgc-actions">
                            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let Ok(n) = niveau.get_untracked().parse::<Uuid>() else { return };
                                ecriture.lancer(async move {
                                    let c = session::client().ori_rencontres_ouvrir(&[n]).await?;
                                    Ok(format!("{c} rencontre(s) ajoutée(s)."))
                                });
                            })>"Ouvrir"</Bouton>
                        </div>
                    }.into_any()
                }
                Some(Ok(_)) => view! { <p>"Ajoutez d'abord des niveaux au plan de l'année."</p> }.into_any(),
                Some(Err(_)) => view! { <p>"Vous n'avez pas le droit d'ouvrir la campagne."</p> }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
            }}
        </details>
    }
}

#[component]
fn Ligne(l: RencontreOri, ecriture: Ecriture) -> impl IntoView {
    let eleve = l.eleve_id;
    let etat = RwSignal::new(if l.etat == "faite" {
        "proposee".to_string()
    } else {
        l.etat.clone()
    });
    let motif = RwSignal::new(l.motif.clone().unwrap_or_default());
    let options: Vec<(String, String)> = ETATS_RENCONTRE
        .iter()
        .filter(|(c, _)| *c != "faite")
        .map(|(c, lb)| (c.to_string(), lb.to_string()))
        .collect();
    let ton = ton_rencontre(&l.etat);
    view! {
        <details>
            <summary>
                <strong>{l.nom.clone()} " " {l.prenom.clone()}</strong>
                {l.classe.clone().map(|c| view! { " (" {c} ")" })}
                " " <Badge libelle=libelle_etat_rencontre(&l.etat) ton=ton/>
            </summary>
            {l.motif.clone().map(|m| view! { <p>"Motif : " {m}</p> })}
            <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let (e, m) = (etat.get_untracked(), opt(&motif.get_untracked()));
                ecriture.lancer(async move {
                    session::client().ori_rencontre_marquer(eleve, &e, m.as_deref()).await?;
                    Ok("Rencontre mise à jour.".to_string())
                });
            }>
                <Selection id=format!("ori-renc-{eleve}-etat") libelle="État de la rencontre" valeur=etat options=options/>
                <ChampTexte id=format!("ori-renc-{eleve}-motif") libelle="Motif (obligatoire si refusée ou impossible)" valeur=motif/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
            <Entretiens eleve=eleve/>
            <Fil eleve=eleve/>
        </details>
    }
}

#[component]
fn Entretiens(eleve: Uuid) -> impl IntoView {
    let liste =
        LocalResource::new(
            move || async move { session::client().ori_entretiens_eleve(eleve).await },
        );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let nature = RwSignal::new("orientation".to_string());
    let motif = RwSignal::new(String::new());
    let avec_psy = RwSignal::new(false);
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let natures: Vec<(String, String)> = NATURES_ENTRETIEN
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <h4 class="vs-sous-titre">"Entretiens"</h4>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Aucun entretien."</p> }.into_any(),
            Some(Ok(l)) => l.into_iter().map(|e| view! { <Entretien e=e ecriture=ecriture/> }).collect_view().into_any(),
        }}
        <details>
            <summary>"Demander un entretien"</summary>
            <form class="fgc-formulaire" novalidate=true on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                let (n, m, p) = (nature.get_untracked(), opt(&motif.get_untracked()), avec_psy.get_untracked());
                let prevu = instant_depuis_saisie(&jour.get_untracked(), &heure.get_untracked());
                ecriture.lancer(async move {
                    session::client().ori_entretien_demander(eleve, &n, m.as_deref(), p, prevu).await?;
                    Ok("Entretien enregistré.".to_string())
                });
            }>
                <Selection id=format!("ori-ent-{eleve}-nature") libelle="Nature" valeur=nature options=natures/>
                <ChampTexte id=format!("ori-ent-{eleve}-motif") libelle="Motif" valeur=motif/>
                <Case id=format!("ori-ent-{eleve}-psy") libelle="Avec la psychologue" coche=avec_psy/>
                <ChampTexte id=format!("ori-ent-{eleve}-jour") libelle="Jour du rendez-vous (facultatif)" valeur=jour genre="date"/>
                <ChampTexte id=format!("ori-ent-{eleve}-heure") libelle="Heure (heure de Paris)" valeur=heure genre="time"/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[component]
fn Entretien(e: EntretienOri, ecriture: Ecriture) -> impl IntoView {
    let (id, version) = (e.id, e.version);
    let jour = RwSignal::new(String::new());
    let heure = RwSignal::new(String::new());
    let points = RwSignal::new(String::new());
    let suites = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let ouvert = matches!(e.etat.as_str(), "demande" | "fixe");
    let tenu = e.etat == "tenu";
    let quand = e.tenu_le.or(e.prevu_le).map(|d| plage_fr(d, d));
    view! {
        <div class="fgc-carte">
            <p>
                <strong>{libelle_nature_entretien(&e.nature)}</strong> " "
                <Badge libelle=libelle_etat_entretien(&e.etat) ton=if tenu { TonEtat::Ok } else { TonEtat::Neutre }/>
                {quand.map(|q| view! { " " {q} })}
                {e.avec_psy.then_some(view! { " (avec la psychologue)" })}
            </p>
            {e.motif.clone().map(|m| view! { <p>"Motif : " {m}</p> })}
            {e.motif_annulation.clone().map(|m| view! { <p>"Annulé : " {m}</p> })}
            {(tenu && e.compte_rendu_masque).then(|| view! { <p>"Le compte rendu est réservé aux personnes qui tiennent les entretiens."</p> })}
            {e.points_abordes.clone().map(|p| view! { <p>"Points abordés : " {p}</p> })}
            {e.suites.clone().map(|s| view! { <p>"Suites : " {s}</p> })}
            {ouvert.then(|| view! {
                <ChampTexte id=format!("ori-ent-{id}-jour") libelle="Jour du rendez-vous" valeur=jour genre="date"/>
                <ChampTexte id=format!("ori-ent-{id}-heure") libelle="Heure (heure de Paris)" valeur=heure genre="time"/>
                <ZoneTexte id=format!("ori-ent-{id}-points") libelle="Points abordés" valeur=points/>
                <ZoneTexte id=format!("ori-ent-{id}-suites") libelle="Suites à donner" valeur=suites/>
                <ChampTexte id=format!("ori-ent-{id}-motif") libelle="Motif d'annulation" valeur=motif/>
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Some(i) = instant_depuis_saisie(&jour.get_untracked(), &heure.get_untracked()) else { return };
                        ecriture.lancer(async move {
                            session::client().ori_entretien_fixer(id, i, version).await?;
                            Ok("Rendez-vous fixé.".to_string())
                        });
                    })>"Fixer le rendez-vous"</Bouton>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let (p, s) = (opt(&points.get_untracked()), opt(&suites.get_untracked()));
                        ecriture.lancer(async move {
                            session::client().ori_entretien_tenir(id, p.as_deref(), s.as_deref(), version).await?;
                            Ok("Entretien tenu.".to_string())
                        });
                    })>"Marquer tenu"</Bouton>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Some(m) = opt(&motif.get_untracked()) else { return };
                        ecriture.lancer(async move {
                            session::client().ori_entretien_annuler(id, &m, version).await?;
                            Ok("Entretien annulé.".to_string())
                        });
                    })>"Annuler"</Bouton>
                </div>
            })}
            {(tenu && !e.compte_rendu_masque && e.suites.is_some() && e.suites_publiees_le.is_none()).then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        ecriture.lancer(async move {
                            session::client().ori_entretien_publier_suites(id, version).await?;
                            Ok("Suites partagées avec la famille.".to_string())
                        });
                    })>"Partager les suites avec la famille"</Bouton>
                </div>
            })}
        </div>
    }
}

fn libelle_genre(g: &str) -> &'static str {
    match g {
        "entretien" => "Entretien",
        "psy" => "Psychologue",
        "rencontre" => "Rencontre",
        "activite" => "Activité",
        _ => "Événement",
    }
}

#[component]
fn Fil(eleve: Uuid) -> impl IntoView {
    let fil =
        LocalResource::new(move || async move { session::client().ori_fil_eleve(eleve).await });
    view! {
        <h4 class="vs-sous-titre">"Fil de parcours"</h4>
        {move || match fil.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fil.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <p>"Rien à afficher pour l'instant."</p> }.into_any(),
            Some(Ok(l)) => view! { <ul>{l.into_iter().map(|f: FilOri| view! {
                <li>
                    <strong>{libelle_genre(&f.genre)}</strong> " : " {f.libelle.clone()}
                    {f.detail.clone().map(|d| view! { " (" {d} ")" })}
                    " — " {plage_fr(f.le, f.le)}
                </li>
            }).collect_view()}</ul> }.into_any(),
        }}
    }
}
