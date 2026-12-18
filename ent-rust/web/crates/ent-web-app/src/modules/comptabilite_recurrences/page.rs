//! Écran des achats récurrents (CG3b) : mes modèles et leurs brouillons, mes demandes en attente (relance), demandes à décider,
//! regroupements proposés.

use ent_types::comptabilite_recurrences::{
    DemandeEnAttenteDto, RecurrenceDetailDto, RecurrenceDto,
};
use ent_web_ui::{Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use crate::modules::comptabilite_achats::ActionMotif;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageRecurrences() -> impl IntoView {
    let moteur = use_droits_moteur();
    let choisie = RwSignal::new(None::<Uuid>);
    let mes = LocalResource::new(|| async { session::client().cg_recurrences(Some("mes")).await });
    let en_attente = LocalResource::new(|| async {
        session::client().cg_demandes_en_attente(Some("mes")).await
    });
    let a_traiter = LocalResource::new(|| async {
        session::client()
            .cg_demandes_en_attente(Some("a_traiter"))
            .await
    });
    let groupes =
        LocalResource::new(|| async { session::client().cg_demandes_regroupables().await });
    let detail = LocalResource::new(move || {
        let id = choisie.get();
        async move {
            match id {
                Some(id) => session::client().cg_recurrence(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        mes.refetch();
        en_attente.refetch();
        a_traiter.refetch();
        groupes.refetch();
        detail.refetch();
    }));
    view! {
        <Title text="Achats récurrents"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Achats récurrents et relances".to_string()
            sous_titre="Un modèle prépare un brouillon à chaque échéance : vous le relisez puis le soumettez. Une demande sans décision se relance ; les demandes validées d'un même fournisseur se regroupent en un seul bon de commande.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        {move || moteur.get().a("achats.demander").then(|| view! {
            <section aria-labelledby="rec-mes">
                <h2 id="rec-mes" class="vs-section-titre">"Mes achats récurrents"</h2>
                {move || match mes.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des modèles…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| mes.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à afficher" message="Vous n'avez aucun achat récurrent."/> }.into_any(),
                    Some(Ok(l)) => view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|r| {
                                let (id, texte, etat, ton) = (r.id, phrase_recurrence(&r), libelle_etat_recurrence(&r.etat), ton_recurrence(&r.etat));
                                view! {
                                    <li class="voy-ligne">
                                        <span>{texte}</span>
                                        <Badge libelle=etat ton=ton/>
                                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisie.set(Some(id)))>"Ouvrir"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any(),
                }}
            </section>
            {move || match detail.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du modèle…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(d))) => view! { <DetailRecurrence detail=d ecriture=ecriture/> }.into_any(),
            }}
            <NouvelleRecurrence ecriture=ecriture/>
            <section aria-labelledby="rec-attente">
                <h2 id="rec-attente" class="vs-section-titre">"Mes demandes en attente de décision"</h2>
                <ListeAttente ressource=en_attente ecriture=ecriture relancer=true vide="Aucune de vos demandes n'attend de décision."/>
            </section>
        })}
        {move || (moteur.get().a("achats.valider") || moteur.get().a("budget.voter")).then(|| view! {
            <section aria-labelledby="rec-traiter">
                <h2 id="rec-traiter" class="vs-section-titre">"Demandes à décider"</h2>
                <ListeAttente ressource=a_traiter ecriture=ecriture relancer=false vide="Aucune demande n'attend votre décision."/>
            </section>
        })}
        {move || moteur.get().a("comptabilite.parametrer").then(|| view! { <ReglagesRelance ecriture=ecriture/> })}
        {move || moteur.get().a("achats.commander").then(|| view! {
            <section aria-labelledby="rec-groupes">
                <h2 id="rec-groupes" class="vs-section-titre">"Regroupements proposés"</h2>
                <p class="texte-attenue">"Des demandes validées du même fournisseur, pas encore commandées : un seul bon de commande évite des envois et des livraisons en double."</p>
                {move || match groupes.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement des regroupements…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| groupes.refetch())/> }.into_any(),
                    Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à regrouper" message="Aucun fournisseur n'a deux demandes validées en attente de commande."/> }.into_any(),
                    Some(Ok(l)) => view! {
                        {l.into_iter().map(|g| view! {
                            <h3>{phrase_groupe(&g)}</h3>
                            <ul class="voy-liste voy-liste--simple">
                                {g.demandes.iter().map(|d| view! { <li class="voy-ligne">{phrase_demande_regroupable(d)}</li> }).collect_view()}
                            </ul>
                        }).collect_view()}
                    }.into_any(),
                }}
            </section>
        })}
    }
}

#[component]
fn ListeAttente(
    ressource: LocalResource<Result<Vec<DemandeEnAttenteDto>, ent_web_api::ApiError>>,
    ecriture: Ecriture,
    relancer: bool,
    #[prop(into)] vide: String,
) -> impl IntoView {
    view! {
        {move || match ressource.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(ent_web_api::ApiError::Interdit(_))) => ().into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à afficher" message=vide.clone()/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="voy-liste voy-liste--simple">
                    {l.into_iter().map(|d| {
                        let (id, texte, possible) = (d.demande_id, phrase_attente(&d), d.relance_possible);
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}</span>
                                {(relancer && possible).then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            let r = session::client().cg_relancer_demande(id).await?;
                                            Ok(format!("Relance envoyée à {} personne(s).", r.nb_destinataires))
                                        })
                                    })>"Relancer"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

/// Une ligne du modèle en cours de saisie.
#[derive(Clone, Copy)]
struct LigneSaisie {
    cle: u32,
    article: RwSignal<String>,
    designation: RwSignal<String>,
    quantite: RwSignal<String>,
    pu: RwSignal<String>,
    compte: RwSignal<String>,
}

impl LigneSaisie {
    fn nouvelle(cle: u32) -> Self {
        Self {
            cle,
            article: RwSignal::new(String::new()),
            designation: RwSignal::new(String::new()),
            quantite: RwSignal::new("1".to_string()),
            pu: RwSignal::new(String::new()),
            compte: RwSignal::new(String::new()),
        }
    }
}

#[component]
fn NouvelleRecurrence(ecriture: Ecriture) -> impl IntoView {
    let objet = RwSignal::new(String::new());
    let periodicite = RwSignal::new("hebdomadaire".to_string());
    let jour = RwSignal::new("1".to_string());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let lignes = RwSignal::new(vec![LigneSaisie::nouvelle(0)]);
    let prochaine = RwSignal::new(1u32);
    let erreur = RwSignal::new(None::<String>);
    let jours: Vec<(String, String)> = JOURS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <section aria-labelledby="rec-nouvelle">
            <h2 id="rec-nouvelle" class="vs-section-titre">"Nouvel achat récurrent"</h2>
            <p class="texte-attenue">"À chaque échéance un brouillon est préparé avec les prix du catalogue du jour ; il n'est jamais soumis sans vous."</p>
            <ChampTexte id="rec-objet" libelle="Objet" valeur=objet requis=true/>
            <Selection id="rec-per" libelle="Périodicité" valeur=periodicite
                options=vec![("hebdomadaire".to_string(), "Chaque semaine".to_string()), ("mensuelle".to_string(), "Chaque mois".to_string())]/>
            {move || if periodicite.get() == "hebdomadaire" {
                view! { <Selection id="rec-jour-sem" libelle="Jour de la semaine" valeur=jour options=jours.clone()/> }.into_any()
            } else {
                view! { <ChampTexte id="rec-jour-mois" libelle="Jour du mois (1 à 28)" valeur=jour inputmode="numeric"/> }.into_any()
            }}
            <ChampTexte id="rec-debut" libelle="Première échéance à partir du" valeur=debut genre="date"/>
            <ChampTexte id="rec-fin" libelle="Jusqu'au (facultatif)" valeur=fin genre="date"/>
            <For each=move || lignes.get() key=|l| l.cle let:l>
                <fieldset class="ui-champ">
                    <legend class="ui-champ__libelle">{format!("Ligne {}", l.cle + 1)}</legend>
                    <ChampTexte id=format!("rec-l-art-{}", l.cle) libelle="Article du catalogue (code, facultatif)" valeur=l.article/>
                    <ChampTexte id=format!("rec-l-des-{}", l.cle) libelle="Désignation (sans article)" valeur=l.designation/>
                    <ChampTexte id=format!("rec-l-q-{}", l.cle) libelle="Quantité" valeur=l.quantite inputmode="numeric"/>
                    <ChampTexte id=format!("rec-l-pu-{}", l.cle) libelle="Prix unitaire HT (€, vide pour le prix du catalogue)" valeur=l.pu inputmode="decimal"/>
                    <ChampTexte id=format!("rec-l-cpt-{}", l.cle) libelle="Compte d'imputation (facultatif avec un article)" valeur=l.compte/>
                </fieldset>
            </For>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                let k = prochaine.get_untracked();
                prochaine.set(k + 1);
                lignes.update(|v| v.push(LigneSaisie::nouvelle(k)));
            })>"Ajouter une ligne"</Bouton>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let mut composees = Vec::new();
                for l in lignes.get_untracked() {
                    match composer_ligne(&l.article.get_untracked(), &l.designation.get_untracked(), &l.quantite.get_untracked(), &l.pu.get_untracked(), &l.compte.get_untracked()) {
                        Ok(c) => composees.push(c),
                        Err(m) => { erreur.set(Some(format!("Ligne {} : {m}", l.cle + 1))); return; }
                    }
                }
                match composer_recurrence(&objet.get_untracked(), &periodicite.get_untracked(), &jour.get_untracked(), &debut.get_untracked(), &fin.get_untracked(), composees) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            let d = session::client().cg_creer_recurrence(&b).await?;
                            objet.set(String::new());
                            Ok(format!("Achat récurrent enregistré : {}.", phrase_recurrence(&d.recurrence)))
                        })
                    }
                }
            })>"Enregistrer l'achat récurrent"</Bouton>
        </section>
    }
}

#[component]
fn DetailRecurrence(detail: RecurrenceDetailDto, ecriture: Ecriture) -> impl IntoView {
    let r: RecurrenceDto = detail.recurrence.clone();
    let (id, actions) = (r.id, actions_recurrence(&r.etat));
    view! {
        <section aria-labelledby="rec-detail">
            <h2 id="rec-detail" class="vs-section-titre">{r.objet.clone()}</h2>
            <p>{phrase_recurrence(&r)}</p>
            <h3>"Lignes du modèle"</h3>
            <ul class="voy-liste voy-liste--simple">
                {detail.lignes.iter().map(|l| view! {
                    <li class="voy-ligne">{format!("{} × {}", l.quantite, l.designation.clone().or_else(|| l.article_code.clone()).unwrap_or_default())}</li>
                }).collect_view()}
            </ul>
            <h3>"Dernières échéances"</h3>
            {if detail.occurrences.is_empty() {
                view! { <p class="texte-attenue">"Aucune échéance traitée pour le moment."</p> }.into_any()
            } else {
                view! {
                    <ul class="voy-liste voy-liste--simple">
                        {detail.occurrences.iter().map(|o| view! { <li class="voy-ligne">{phrase_occurrence(o)}</li> }).collect_view()}
                    </ul>
                }.into_any()
            }}
            <div class="voy-ligne">
                {actions.into_iter().map(|a| view! { <ActionRecurrence id=id action=a ecriture=ecriture/> }).collect_view()}
            </div>
        </section>
    }
}

#[component]
fn ActionRecurrence(id: Uuid, action: &'static str, ecriture: Ecriture) -> impl IntoView {
    let libelle = libelle_action(action);
    if motif_requis(action) {
        view! {
            <ActionMotif id=format!("rec-{action}-{id}") libelle_bouton=libelle libelle_motif="Motif" ecriture=ecriture
                action=Callback::new(move |m: String| {
                    ecriture.lancer(async move {
                        session::client().cg_changer_etat_recurrence(id, action, Some(m)).await?;
                        Ok(format!("Achat récurrent : {}.", libelle.to_lowercase()))
                    })
                })/>
        }.into_any()
    } else if action == "generer" {
        view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let g = session::client().cg_generer_recurrence(id).await?;
                    Ok(match g.occurrences.len() {
                        0 => "Aucune échéance due : rien à préparer.".to_string(),
                        n => format!("{n} échéance(s) traitée(s)."),
                    })
                })
            })>{libelle}</Bouton>
        }
        .into_any()
    } else {
        view! {
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().cg_changer_etat_recurrence(id, action, None).await?;
                    Ok(format!("Achat récurrent : {}.", libelle.to_lowercase()))
                })
            })>{libelle}</Bouton>
        }
        .into_any()
    }
}

#[component]
fn ReglagesRelance(ecriture: Ecriture) -> impl IntoView {
    let courant =
        LocalResource::new(|| async { session::client().cg_achats_relance_parametres().await });
    let apres = RwSignal::new(String::new());
    let intervalle = RwSignal::new(String::new());
    let max = RwSignal::new(String::new());
    let rattrapage = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="rec-reglages">
            <h2 id="rec-reglages" class="vs-section-titre">"Réglages des relances"</h2>
            {move || match courant.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| courant.refetch())/> }.into_any(),
                Some(Ok(p)) => view! { <p>{phrase_parametres(&p)}</p> }.into_any(),
            }}
            <p class="texte-attenue">"Laissez vide un champ à ne pas changer."</p>
            <ChampTexte id="rec-p-apres" libelle="Première relance après (jours)" valeur=apres inputmode="numeric"/>
            <ChampTexte id="rec-p-int" libelle="Puis tous les (jours)" valeur=intervalle inputmode="numeric"/>
            <ChampTexte id="rec-p-max" libelle="Nombre de relances automatiques au plus" valeur=max inputmode="numeric"/>
            <ChampTexte id="rec-p-ratt" libelle="Échéance de récurrence rattrapée jusqu'à (jours de retard)" valeur=rattrapage inputmode="numeric"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match composer_parametres(&apres.get_untracked(), &intervalle.get_untracked(), &max.get_untracked(), &rattrapage.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(b) => {
                        erreur.set(None);
                        ecriture.lancer(async move {
                            session::client().cg_achats_relance_parametres_modifier(&b).await?;
                            courant.refetch();
                            Ok("Réglages des relances enregistrés.".to_string())
                        })
                    }
                }
            })>"Enregistrer les réglages"</Bouton>
        </section>
    }
}
