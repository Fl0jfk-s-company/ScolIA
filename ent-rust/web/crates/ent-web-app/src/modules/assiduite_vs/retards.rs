//! Retards et billets d'entrée (socle 12, lot AS7a) : arrivée tardive d'un élève (billet numéroté), retard collectif d'une
//! ligne de transport (hors compteur, sans billet), retards du jour avec annulation motivée, élèves à retards répétés.
//!
//! Routes d'`ent-api` : `GET/POST /assiduite/retards`, `POST /assiduite/retards/lot`,
//! `POST /assiduite/retards/{id}/annulation`, `GET /assiduite/retards/repetes`. Le serveur décide des droits
//! (`localisation.poser`, `appel.verifier`) ; un retard n'entre jamais dans le décompte des demi-journées.

use chrono::NaiveTime;
use ent_web_api::{EleveRetardsRepetes, RetardVue, MOTIFS_RETARD};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;

pub const ADRESSE_RETARDS: &str = "/web/assiduite/retards";

/// « 08:20 » ou « 8:20 » → heure ; `None` si illisible.
pub fn lire_heure(texte: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(texte.trim(), "%H:%M").ok()
}

/// Minutes facultatives : vide → `Ok(None)` ; entier de 1 à 600 → `Ok(Some)` ; sinon `Err`.
pub fn lire_minutes(texte: &str) -> Result<Option<i32>, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<i32>() {
        Ok(m) if (1..=600).contains(&m) => Ok(Some(m)),
        _ => Err("Les minutes de retard doivent être comprises entre 1 et 600.".into()),
    }
}

pub fn libelle_retard(r: &RetardVue) -> String {
    let base = format!(
        "{} · {} · {} min",
        r.arrivee.format("%H:%M"),
        r.motif_libelle,
        r.minutes
    );
    match &r.billet {
        Some(b) => format!("{base} · billet {b}"),
        None => base,
    }
}

#[component]
pub fn PageRetards() -> impl IntoView {
    let liste = LocalResource::new(|| async {
        crate::noyau::session::client().retards_du_jour(None).await
    });
    let repetes = LocalResource::new(|| async {
        crate::noyau::session::client().retards_repetes(3, 30).await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        liste.refetch();
        repetes.refetch();
    }));
    let billet = RwSignal::new(None::<RetardVue>);
    // Qui pose les billets sans vérifier l'appel (infirmerie) n'a pas les listes : on ne les montre pas.
    let droits = crate::noyau::coquille::use_droits_moteur();
    view! {
        <Title text="Retards et billets d'entrée"/>
        {move || billet.get().map(|r| view! { <BilletImprimable retard=r on_fermer=Callback::new(move |_| billet.set(None))/> })}
        <div class="sans-impression">
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Retards et billets d'entrée".to_string()
            sous_titre="Arrivées tardives, retards de transport collectifs et élèves à suivre.".to_string()
        />
        <p><a href=navigation::ASSIDUITE>"← Assiduité"</a></p>
        <RetourEcriture ecriture=ecriture/>
        <FormulaireBillet ecriture=ecriture/>
        <FormulaireLot ecriture=ecriture/>
        <Show when=move || droits.with(|d| d.a("appel.verifier"))>
            <section class="ra-section" aria-labelledby="ret-jour">
                <h2 id="ret-jour" class="vs-section-titre">"Retards du jour"</h2>
                {move || match liste.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement des retards…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun retard" message="Aucun retard enregistré aujourd'hui."/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="jvs-liste">
                            {l.into_iter().map(|r| view! { <LigneRetard retard=r ecriture=ecriture billet_choisi=billet/> }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </section>
            <section class="ra-section" aria-labelledby="ret-repetes">
                <h2 id="ret-repetes" class="vs-section-titre">"Retards répétés (3 retards ou plus sur 30 jours)"</h2>
                <p class="texte-attenue">
                    "Seuls les retards comptés (billets d'entrée) entrent ici ; les retards collectifs de transport et les retards annulés n'y figurent pas."
                </p>
                {move || match repetes.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| repetes.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Personne à signaler" message="Aucun élève n'atteint le seuil."/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="jvs-liste">{l.into_iter().map(ligne_repetes).collect_view()}</ul>
                    }.into_any(),
                }}
            </section>
        </Show>
        </div>
    }
}

fn ligne_repetes(e: EleveRetardsRepetes) -> impl IntoView {
    let href = format!("{}/eleves/{}", navigation::ASSIDUITE, e.eleve_id);
    let nom = if e.eleve_nom.is_empty() {
        "Élève".to_string()
    } else {
        e.eleve_nom.clone()
    };
    view! {
        <li>
            <a href=href>{nom}</a>
            " : " {e.retards} " retards, " {e.minutes} " minutes au total"
        </li>
    }
}

#[component]
fn LigneRetard(
    retard: RetardVue,
    ecriture: Ecriture,
    billet_choisi: RwSignal<Option<RetardVue>>,
) -> impl IntoView {
    let copie = StoredValue::new(retard.clone());
    let imprimable = retard.billet.is_some() && !retard.annule;
    let motif = RwSignal::new(String::new());
    let id = retard.id;
    let annule = retard.annule;
    let nom = if retard.eleve_nom.is_empty() {
        "Élève".to_string()
    } else {
        retard.eleve_nom.clone()
    };
    let detail = libelle_retard(&retard);
    let collectif = !retard.compte;
    let annuler = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            ecriture.manque("Indiquez le motif.");
            return;
        }
        ecriture.lancer(async move {
            crate::noyau::session::client()
                .retard_annuler(id, m.trim())
                .await?;
            Ok("Retard annulé : la trace est conservée.".to_string())
        });
    };
    view! {
        <li>
            <strong>{nom}</strong>
            " " {detail}
            {collectif.then(|| view! { " " <Badge libelle="Collectif" ton=TonEtat::Neutre/> })}
            {annule.then(|| view! { " " <Badge libelle="Annulé" ton=TonEtat::Avertissement/> })}
            {imprimable.then(|| view! {
                " " <Bouton variante=Variante::Discret taille=Taille::Compacte
                    on_click=Callback::new(move |_| billet_choisi.set(Some(copie.get_value())))>"Billet à imprimer"</Bouton>
            })}
            {(!annule).then(|| view! {
                <details>
                    <summary>"Annuler ce retard"</summary>
                    <form on:submit=annuler novalidate=true>
                        <ChampTexte id=format!("ret-annul-{id}") libelle="Motif de l'annulation" valeur=motif requis=true/>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte soumettre=true en_cours=ecriture.en_cours>"Annuler le retard"</Bouton>
                    </form>
                </details>
            })}
        </li>
    }
}

fn imprimer_page() {
    #[cfg(feature = "hydrate")]
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

/// Billet d'entrée à remettre à l'élève : seul ce bloc part à l'impression.
#[component]
fn BilletImprimable(retard: RetardVue, on_fermer: Callback<()>) -> impl IntoView {
    let numero = retard.billet.clone().unwrap_or_default();
    view! {
        <section class="billet-entree" aria-labelledby="ret-billet-titre">
            <h2 id="ret-billet-titre">{format!("Billet d'entrée n° {numero}")}</h2>
            <p>"Élève : "<strong>{retard.eleve_nom.clone()}</strong></p>
            <p>{format!("Le {}, arrivée à {}", retard.jour.format("%d/%m/%Y"), retard.arrivee.format("%H:%M"))}</p>
            <p>{format!("Retard de {} min · motif : {}", retard.minutes, retard.motif_libelle)}</p>
            <p>"À présenter au professeur à l'entrée en classe."</p>
            <div class="sans-impression fgc-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| imprimer_page())>"Imprimer"</Bouton>
                <Bouton variante=Variante::Discret on_click=on_fermer>"Fermer le billet"</Bouton>
            </div>
        </section>
    }
}

fn options_motifs() -> Vec<(String, String)> {
    MOTIFS_RETARD
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[component]
fn FormulaireBillet(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let heure = RwSignal::new(String::new());
    let minutes = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some((id, _)) = eleve.get_untracked() else {
            erreur.set(Some("Choisissez l'élève.".into()));
            return;
        };
        let Some(h) = lire_heure(&heure.get_untracked()) else {
            erreur.set(Some("Heure d'arrivée : format 08:20.".into()));
            return;
        };
        let m = match lire_minutes(&minutes.get_untracked()) {
            Ok(m) => m,
            Err(e) => {
                erreur.set(Some(e));
                return;
            }
        };
        let code = motif.get_untracked();
        if code.is_empty() {
            erreur.set(Some("Choisissez le motif.".into()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            let v = crate::noyau::session::client()
                .retard_enregistrer_billet(id, h, &code, m)
                .await?;
            eleve.set(None);
            Ok(match v.billet {
                Some(b) => format!("Billet d'entrée {b} enregistré ({} min).", v.minutes),
                None => "Retard enregistré.".to_string(),
            })
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="ret-billet">
            <h2 id="ret-billet" class="vs-section-titre">"Billet d'entrée"</h2>
            <p class="texte-attenue">
                "Si l'élève était marqué absent à une séance en cours, la ligne passe en retard et les minutes sont calculées ; sinon, indiquez-les."
            </p>
            {move || match eleve.get() {
                None => view! {
                    <RechercheEleve id="ret-recherche" libelle="Rechercher l'élève" action="Billet d'entrée pour"
                        on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
                }.into_any(),
                Some((_, nom)) => view! { <p>"Élève : "<strong>{nom}</strong></p> }.into_any(),
            }}
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="ret-heure" libelle="Heure d'arrivée" valeur=heure aide="Format 08:20." requis=true/>
                <Selection id="ret-motif" libelle="Motif" valeur=motif
                    options=std::iter::once((String::new(), "Choisir le motif…".to_string())).chain(options_motifs()).collect()/>
                <ChampTexte id="ret-minutes" libelle="Minutes de retard" valeur=minutes aide="Seulement s'il n'y avait aucune séance en cours."/>
                {move || erreur.get().map(|e| view! { <Alerte niveau=Niveau::Erreur titre=e/> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le billet"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn FormulaireLot(ecriture: Ecriture) -> impl IntoView {
    let choisis = RwSignal::new(Vec::<(Uuid, String)>::new());
    let heure = RwSignal::new(String::new());
    let minutes = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let ids: Vec<Uuid> = choisis.get_untracked().iter().map(|(i, _)| *i).collect();
        if ids.is_empty() {
            erreur.set(Some("Ajoutez au moins un élève.".into()));
            return;
        }
        let Some(h) = lire_heure(&heure.get_untracked()) else {
            erreur.set(Some("Heure d'arrivée : format 08:20.".into()));
            return;
        };
        let m = match lire_minutes(&minutes.get_untracked()) {
            Ok(m) => m,
            Err(e) => {
                erreur.set(Some(e));
                return;
            }
        };
        let l = libelle.get_untracked();
        if l.trim().is_empty() {
            erreur.set(Some("Indiquez la cause (ligne de car, grève…).".into()));
            return;
        }
        erreur.set(None);
        ecriture.lancer(async move {
            let lot = crate::noyau::session::client()
                .retards_enregistrer_lot(&ids, h, l.trim(), m)
                .await?;
            choisis.set(Vec::new());
            Ok(format!(
                "{} retard(s) collectif(s) enregistré(s), hors compteur.",
                lot.retards.len()
            ))
        });
    };
    view! {
        <section class="ra-section" aria-labelledby="ret-lot">
            <h2 id="ret-lot" class="vs-section-titre">"Retard collectif (transport)"</h2>
            <p class="texte-attenue">
                "Un car en retard ne pénalise pas les élèves : pas de billet, pas de décompte de retards répétés."
            </p>
            <RechercheEleve id="ret-lot-recherche" libelle="Ajouter un élève" action="Ajouter au retard collectif :"
                on_choisir=Callback::new(move |e: (Uuid, String)| {
                    choisis.update(|v| if !v.iter().any(|(i, _)| *i == e.0) { v.push(e) });
                })/>
            <ul class="jvs-liste" aria-label="Élèves du retard collectif">
                {move || choisis.get().into_iter().map(|(id, nom)| view! {
                    <li>
                        {nom.clone()} " "
                        <Bouton variante=Variante::Discret taille=Taille::Compacte
                            libelle_accessible=format!("Retirer {nom}")
                            on_click=Callback::new(move |_| choisis.update(|v| v.retain(|(i, _)| *i != id)))>"Retirer"</Bouton>
                    </li>
                }).collect_view()}
            </ul>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <ChampTexte id="ret-lot-libelle" libelle="Cause" valeur=libelle aide="Par exemple : ligne de car 12 en panne." requis=true/>
                <ChampTexte id="ret-lot-heure" libelle="Heure d'arrivée" valeur=heure aide="Format 08:20." requis=true/>
                <ChampTexte id="ret-lot-minutes" libelle="Minutes de retard" valeur=minutes aide="Seulement s'il n'y avait aucune séance en cours."/>
                {move || erreur.get().map(|e| view! { <Alerte niveau=Niveau::Erreur titre=e/> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer le retard collectif"</Bouton>
            </form>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_heures_et_les_minutes() {
        assert_eq!(lire_heure("08:20"), NaiveTime::from_hms_opt(8, 20, 0));
        assert_eq!(lire_heure(" 8:05 "), NaiveTime::from_hms_opt(8, 5, 0));
        assert!(lire_heure("25:00").is_none());
        assert!(lire_heure("huit heures").is_none());
        assert_eq!(lire_minutes(""), Ok(None));
        assert_eq!(lire_minutes("15"), Ok(Some(15)));
        assert!(lire_minutes("0").is_err());
        assert!(lire_minutes("601").is_err());
        assert!(lire_minutes("abc").is_err());
    }
}
