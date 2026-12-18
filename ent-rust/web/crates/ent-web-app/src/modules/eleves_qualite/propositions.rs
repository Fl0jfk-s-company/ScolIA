//! E9d — file des propositions de modification des fiches (`/web/fiches/propositions`).
//!
//! Pour qui : le secrétariat (droit `eleves.propositions.traiter`). Une famille, un élève majeur ou un
//! membre du personnel propose une valeur ; **rien ne change sur la fiche avant la décision**. L'écran
//! montre la valeur actuelle et la valeur proposée côte à côte, laisse accepter ou refuser champ par
//! champ, et demande les motifs que le serveur exige. Le serveur refait chaque contrôle (droit, fiche
//! modifiée depuis le dépôt, champ verrouillé) et son message est affiché tel quel.

use ent_types::propositions::PropositionDto;
use ent_web_ui::{
    Alerte, Annonce, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, Niveau,
    Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{
    champs_a_decider, confirmation_decision, libelle_champ, libelle_source,
    libelle_statut_proposition, motifs_de_nature, preparer_decision, resume_file,
    ton_statut_proposition, valeur_affichee, ChoixChamp, SaisieDecision, LIMITE_FILE, MOTIFS_REFUS,
    NATURES, STATUTS_FILE,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PagePropositionsEleves() -> impl IntoView {
    let statut = RwSignal::new("en_attente".to_string());
    let annonce = RwSignal::new(String::new());
    let droits = use_droits_moteur();
    let file = LocalResource::new(move || {
        let s = statut.get();
        async move { session::client().propositions_eleves(&s, LIMITE_FILE).await }
    });
    let ouvert = RwSignal::new(false);
    let courante = RwSignal::new(None::<PropositionDto>);
    let recharger = Callback::new(move |_| {
        ouvert.set(false);
        file.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    let peut_decider = Memo::new(move |_| droits.with(|d| d.a("eleves.propositions.traiter")));
    let ouvrir = Callback::new(move |p: PropositionDto| {
        courante.set(Some(p));
        ouvert.set(true);
    });
    Effect::new(move |_| {
        if let Some(Ok(l)) = file.get() {
            annonce.set(resume_file(l.len(), &statut.get_untracked()));
        }
    });
    let options: Vec<(String, String)> = STATUTS_FILE
        .iter()
        .map(|(v, l)| ((*v).to_string(), (*l).to_string()))
        .collect();

    view! {
        <Title text="Propositions de modification"/>
        <EnTetePage
            surtitre="Qualité des fiches".to_string()
            titre="Propositions de modification".to_string()
            sous_titre="Les familles, les élèves majeurs et le personnel proposent ; la fiche ne change qu'après votre décision.".to_string()
        />
        <Annonce message=annonce/>
        <Annonce message=Signal::derive(move || ecriture.annonce.get())/>
        <nav class="qualite-liens" aria-label="Qualité des fiches">
            <a href=navigation::FICHES_DOUBLONS>"Doublons"</a>
            <a href=navigation::ELEVES>"Liste des élèves"</a>
        </nav>
        <div class="qualite-outils">
            <Selection id="qualite-statut" libelle="Afficher" valeur=statut options=options/>
        </div>
        {move || match file.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des propositions…"/> }.into_any(),
            Some(Err(e)) => {
                view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/> }
                    .into_any()
            }
            Some(Ok(l)) if l.is_empty() => {
                let a_traiter = statut.get() == "en_attente";
                view! {
                    <EtatVide
                        titre=resume_file(0, &statut.get())
                        message=if a_traiter {
                            "Rien n'attend de décision pour le moment.".to_string()
                        } else {
                            "Essayez un autre statut.".to_string()
                        }
                    />
                }
                    .into_any()
            }
            Some(Ok(l)) => {
                view! {
                    <p class="qualite-compteur">{resume_file(l.len(), &statut.get())}</p>
                    <ul class="qualite-liste">
                        {l
                            .into_iter()
                            .map(|p| view! { <li><CarteProposition p=p peut_decider=peut_decider ouvrir=ouvrir/></li> })
                            .collect_view()}
                    </ul>
                }
                    .into_any()
            }
        }}
        <Dialogue ouvert=ouvert titre="Décider de la proposition" id="qualite-decision">
            {move || {
                courante
                    .get()
                    .map(|p| view! { <FormulaireDecision p=p ouvert=ouvert ecriture=ecriture/> })
            }}
        </Dialogue>
    }
}

#[component]
fn CarteProposition(
    p: PropositionDto,
    peut_decider: Memo<bool>,
    ouvrir: Callback<PropositionDto>,
) -> impl IntoView {
    let a_traiter = p.statut == "en_attente";
    let depose = date_heure_paris(p.cree_le);
    let titre = format!("{} — {}", libelle_source(&p.source), depose);
    let p_ouvrir = p.clone();
    let lien = p.eleve_id.map(|e| format!("{}/{e}", navigation::ELEVES));
    view! {
        <article class="qualite-carte">
            <header class="qualite-carte__entete">
                <h2 class="qualite-carte__titre">{titre}</h2>
                <Badge
                    libelle=libelle_statut_proposition(&p.statut).to_string()
                    ton=ton_statut_proposition(&p.statut)
                />
            </header>
            {lien.map(|h| view! { <p><a href=h>"Ouvrir la fiche de l'élève"</a></p> })}
            <table class="ui-tableau qualite-champs">
                <caption class="ui-sr">"Champs proposés"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Champ"</th>
                        <th scope="col">"Valeur actuelle"</th>
                        <th scope="col">"Valeur proposée"</th>
                        <th scope="col">"Décision"</th>
                    </tr>
                </thead>
                <tbody>
                    {p
                        .champs
                        .iter()
                        .map(|c| {
                            let actuel = c
                                .actuel
                                .as_ref()
                                .map_or_else(|| "—".to_string(), |v| valeur_affichee(&c.champ, v));
                            view! {
                                <tr>
                                    <th scope="row">{libelle_champ(&c.champ)}</th>
                                    <td data-label="Valeur actuelle">{actuel}</td>
                                    <td data-label="Valeur proposée">{valeur_affichee(&c.champ, &c.propose)}</td>
                                    <td data-label="Décision">{libelle_decision_champ(&c.decision)}</td>
                                </tr>
                            }
                        })
                        .collect_view()}
                </tbody>
            </table>
            {p.commentaire.clone().filter(|c| !c.trim().is_empty()).map(|c| {
                view! { <p class="qualite-commentaire"><strong>"Précision du déposant : "</strong>{c}</p> }
            })}
            {p.piece_document_id.map(|_| view! { <p class="qualite-piece">"Une pièce justificative est jointe au dépôt."</p> })}
            {p.regle_auto.clone().map(|r| view! { <p class="qualite-info">"Appliquée par la règle automatique « " {r} " »."</p> })}
            {(!a_traiter)
                .then(|| {
                    p.decision_code
                        .clone()
                        .map(|c| {
                            let t = format!("Motif : {}", super::modele::libelle_refus(&c));
                            view! {
                                <p class="qualite-info">
                                    {t}
                                    {p.decision_motif.clone().map(|m| format!(" — {m}"))}
                                </p>
                            }
                        })
                })
                .flatten()}
            <Show when=move || a_traiter && peut_decider.get()>
                <div class="qualite-actions">
                    <Bouton on_click=Callback::new({
                        let p = p_ouvrir.clone();
                        move |_| ouvrir.run(p.clone())
                    })>"Décider"</Bouton>
                </div>
            </Show>
        </article>
    }
}

fn libelle_decision_champ(d: &str) -> &'static str {
    match d {
        "en_attente" => "À décider",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "obsolete" => "Sans objet",
        _ => "—",
    }
}

#[component]
fn FormulaireDecision(
    p: PropositionDto,
    ouvert: RwSignal<bool>,
    ecriture: Ecriture,
) -> impl IntoView {
    let a_decider: Vec<_> = champs_a_decider(&p).into_iter().cloned().collect();
    let cases: Vec<(String, String, String, RwSignal<bool>)> = a_decider
        .iter()
        .map(|c| {
            (
                c.champ.clone(),
                libelle_champ(&c.champ),
                valeur_affichee(&c.champ, &c.propose),
                RwSignal::new(true),
            )
        })
        .collect();
    let nature = RwSignal::new("correction".to_string());
    let motif_code = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    Effect::new(move |precedent: Option<()>| {
        nature.track();
        if precedent.is_some() {
            motif_code.set(String::new());
        }
    });
    let refus_code = RwSignal::new(String::new());
    let refus_motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let champs_cases = StoredValue::new(cases.clone());
    let accepte_etat_civil = Memo::new(move |_| {
        champs_cases.with_value(|l| {
            l.iter()
                .any(|(c, _, _, s)| s.get() && super::modele::est_etat_civil(c))
        })
    });
    let refuse_un =
        Memo::new(move |_| champs_cases.with_value(|l| l.iter().any(|(_, _, _, s)| !s.get())));
    let proposition = StoredValue::new(p.clone());
    let identifiant = p.id;

    let envoyer = Callback::new(move |_| {
        let saisie = SaisieDecision {
            choix: champs_cases.with_value(|l| {
                l.iter()
                    .map(|(c, _, _, s)| ChoixChamp {
                        champ: c.clone(),
                        accepte: s.get_untracked(),
                    })
                    .collect()
            }),
            nature: nature.get_untracked(),
            motif_code: motif_code.get_untracked(),
            motif: motif.get_untracked(),
            refus_code: refus_code.get_untracked(),
            refus_motif: refus_motif.get_untracked(),
        };
        let prop = proposition.get_value();
        match preparer_decision(&saisie, &prop) {
            Err(m) => erreur.set(Some(m)),
            Ok(corps) => {
                erreur.set(None);
                let acceptes = corps.champs_acceptes.len();
                let refuses = saisie.choix.len() - acceptes;
                ecriture.lancer(async move {
                    session::client()
                        .decider_proposition_eleve(identifiant, &corps)
                        .await
                        .map(|_| confirmation_decision(acceptes, refuses))
                });
            }
        }
    });

    let natures: Vec<(String, String)> = NATURES
        .iter()
        .map(|(v, l)| ((*v).to_string(), (*l).to_string()))
        .collect();
    let motifs_refus: Vec<(String, String)> =
        std::iter::once((String::new(), "Choisir un motif".to_string()))
            .chain(
                MOTIFS_REFUS
                    .iter()
                    .map(|(v, l)| ((*v).to_string(), (*l).to_string())),
            )
            .collect();
    let desactive = Signal::derive(move || ecriture.en_cours.get());

    view! {
        <form
            class="qualite-formulaire"
            on:submit=move |ev| {
                ev.prevent_default();
                envoyer.run(());
            }
        >
            <fieldset class="qualite-choix">
                <legend>"Champs à accepter (décochez pour refuser)"</legend>
                {cases
                    .into_iter()
                    .enumerate()
                    .map(|(i, (_, libelle, valeur, coche))| {
                        view! {
                            <Case
                                id=format!("qualite-champ-{i}")
                                libelle=format!("{libelle} : {valeur}")
                                coche=coche
                                desactive=desactive
                            />
                        }
                    })
                    .collect_view()}
            </fieldset>
            <Show when=move || accepte_etat_civil.get()>
                <Selection
                    id="qualite-nature"
                    libelle="Nature de la modification de l'état civil"
                    valeur=nature
                    options=natures.clone()
                    requis=true
                    desactive=desactive
                />
                {move || {
                    let mut options = vec![(String::new(), "Choisir un motif".to_string())];
                    options.extend(motifs_de_nature(&nature.get()));
                    view! {
                        <Selection
                            id="qualite-motif"
                            libelle="Motif"
                            valeur=motif_code
                            options=options
                            requis=true
                            desactive=desactive
                        />
                    }
                }}
                <ChampTexte
                    id="qualite-motif-precision"
                    libelle="Précision"
                    valeur=motif
                    aide="Obligatoire si le motif est « autre »."
                    desactive=desactive
                />
            </Show>
            <Show when=move || refuse_un.get()>
                <Selection
                    id="qualite-refus"
                    libelle="Motif du refus (visible du déposant)"
                    valeur=refus_code
                    options=motifs_refus.clone()
                    requis=true
                    desactive=desactive
                />
                <ChampTexte
                    id="qualite-refus-precision"
                    libelle="Précision pour le déposant"
                    valeur=refus_motif
                    aide="Obligatoire si le motif est « autre »."
                    desactive=desactive
                />
            </Show>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || ecriture.erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>
                    "Retour"
                </Bouton>
                <Bouton soumettre=true en_cours=desactive>"Enregistrer la décision"</Bouton>
            </div>
        </form>
    }
}
