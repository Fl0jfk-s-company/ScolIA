//! Groupes (socle 5, lot S6) : `/web/referentiel/groupes`. Enseignements en groupe, dispositifs, activités et listes :
//! effectif, composition du jour, cours ouverts, fermeture avec aperçu. Routes `/structure/groupes*` d'`ent-api` : droits
//! (`referentiel.lire` pour la liste ; `referentiel.gerer` ou `structure.gerer` pour le détail et la fermeture) et effets
//! sont décidés par le serveur. Ajout et retrait d'élèves depuis la composition ; création,
//! génération, demi-groupes, dédoublement et mise à jour : `creation.rs`.

mod correction;
mod creation;
pub mod modele;

use ent_types::referentiel_admin::AnneeStatutDto;
use ent_types::structure_groupes::{GroupeDto, GroupeFermeDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EtatVide, Niveau, Selection, Squelette,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::referentiel_admin::EnTeteReferentiel;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;
use modele::{
    capacite_atteinte, composer_fermeture, etat_groupe, filtrer_groupes, groupe_ferme,
    libelle_effectif, libelle_nature, message_fermeture, phrase_apercu, resume_groupes,
    ErreurChamp, NATURES,
};

pub const ADRESSE: &str = "/web/referentiel/groupes";

fn peut_gerer() -> Signal<bool> {
    let moteur = use_droits_moteur();
    Signal::derive(move || moteur.get().peut_gerer_referentiel())
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

#[component]
pub fn PageGroupes() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Groupes"/>
        <EnTeteReferentiel
            titre="Groupes"
            sous_titre="Enseignements en groupe, dispositifs, activités et listes : effectif et composition."
            courant=ADRESSE
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée : les groupes se rattachent à une année."/>
            }.into_any(),
            Some(Ok(l)) => view! { <GroupesAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn GroupesAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let defaut = annees
        .iter()
        .find(|a| a.courante)
        .or_else(|| annees.first())
        .map(|a| a.id.to_string())
        .unwrap_or_default();
    let annee = RwSignal::new(defaut);
    let options: Vec<(String, String)> = annees
        .iter()
        .map(|a| {
            let suffixe = if a.courante { " (courante)" } else { "" };
            (a.id.to_string(), format!("{}{}", a.libelle, suffixe))
        })
        .collect();
    let mut natures = vec![(String::new(), "Toutes les natures".to_string())];
    natures.extend(NATURES.iter().map(|(c, l)| (c.to_string(), l.to_string())));
    let (texte, nature, fermes, a_verifier) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(false),
        RwSignal::new(false),
    );
    let ressource = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        let (n, f) = (nature.get(), fermes.get());
        async move { session::client().groupes_structure(id, &n, f).await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ressource.refetch()));
    let cible = RwSignal::new(None::<GroupeDto>);
    let (detail_ouvert, fermer_ouvert) = (RwSignal::new(false), RwSignal::new(false));
    let gerer = peut_gerer();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="ra-formulaire mo-filtres">
            <Selection id="gr-annee" libelle="Année scolaire" valeur=annee options=options/>
            <Selection id="gr-nature" libelle="Nature" valeur=nature options=natures/>
            <ChampTexte id="gr-recherche" libelle="Rechercher (code ou libellé)" valeur=texte genre="search"/>
            <Case id="gr-fermes" libelle="Afficher aussi les groupes fermés" coche=fermes/>
            <Case id="gr-verifier" libelle="Seulement les groupes à revoir (nature déduite à la reprise)" coche=a_verifier/>
        </div>
        {move || match ressource.get() {
            None => view! { <Squelette lignes=5 libelle="Chargement des groupes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun groupe" message="Aucun groupe ne correspond à ces critères pour cette année."/>
            }.into_any(),
            Some(Ok(l)) => {
                let total = l.len();
                let vus = filtrer_groupes(&l, &texte.get(), a_verifier.get());
                let resume = resume_groupes(vus.len(), total);
                view! {
                    <p class="texte-attenue" role="status">{resume}</p>
                    <TableauGroupes groupes=vus cible=cible detail=detail_ouvert fermer=fermer_ouvert/>
                }.into_any()
            }
        }}
        {move || gerer.get().then(|| view! { <creation::SectionCreation annee=annee ecriture=ecriture/> })}
        {move || gerer.get().then(|| view! {
            <DialogueMembres ouvert=detail_ouvert cible=cible/>
            <DialogueFermerGroupe ouvert=fermer_ouvert cible=cible ecriture=ecriture/>
        })}
    }
}

#[component]
fn TableauGroupes(
    groupes: Vec<GroupeDto>,
    cible: RwSignal<Option<GroupeDto>>,
    detail: RwSignal<bool>,
    fermer: RwSignal<bool>,
) -> impl IntoView {
    let gerer = peut_gerer();
    if groupes.is_empty() {
        return view! { <EtatVide titre="Aucun résultat" message="Aucun groupe ne correspond à la recherche."/> }.into_any();
    }
    view! {
        <div class="ra-tableau-conteneur">
            <table class="ra-tableau">
                <caption class="ui-sr">"Groupes de l'année"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Code"</th>
                        <th scope="col">"Groupe"</th>
                        <th scope="col">"Nature"</th>
                        <th scope="col">"Effectif"</th>
                        <th scope="col">"État"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {groupes.into_iter().map(|g| {
                        let (etat, ton) = etat_groupe(&g);
                        let ferme = groupe_ferme(&g);
                        let plein = capacite_atteinte(&g);
                        let nom = g.libelle.clone();
                        let (g1, g2) = (g.clone(), g.clone());
                        let (e1, e2) = (
                            format!("Voir la composition du groupe {nom}"),
                            format!("Fermer le groupe {nom}"),
                        );
                        view! {
                            <tr>
                                <th scope="row">{g.code.clone()}</th>
                                <td>
                                    {g.libelle.clone()}
                                    {g.nature_a_verifier.then(|| view! { <Badge libelle="Nature à revoir" ton=TonEtat::Avertissement/> })}
                                    {(!g.ouvre_droits).then(|| view! { <span class="texte-attenue">" — sans droits associés"</span> })}
                                </td>
                                <td>{libelle_nature(&g.nature)}</td>
                                <td>{libelle_effectif(&g)}{plein.then(|| view! { <Badge libelle="Complet" ton=TonEtat::Avertissement/> })}</td>
                                <td><Badge libelle=etat ton=ton/></td>
                                <td>
                                    {move || gerer.get().then(|| {
                                        let (g1, g2) = (g1.clone(), g2.clone());
                                        let (e1, e2) = (e1.clone(), e2.clone());
                                        view! {
                                            <Bouton variante=Variante::Discret libelle_accessible=e1
                                                on_click=Callback::new(move |_| { cible.set(Some(g1.clone())); detail.set(true); })>"Composition"</Bouton>
                                            {(!ferme).then(|| view! {
                                                <Bouton variante=Variante::Discret libelle_accessible=e2
                                                    on_click=Callback::new(move |_| { cible.set(Some(g2.clone())); fermer.set(true); })>"Fermer"</Bouton>
                                            })}
                                        }
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }.into_any()
}

#[component]
fn DialogueMembres(ouvert: RwSignal<bool>, cible: RwSignal<Option<GroupeDto>>) -> impl IntoView {
    let detail = LocalResource::new(move || {
        let c = cible.get();
        let o = ouvert.get();
        async move {
            match (o, c) {
                (true, Some(c)) => Some(session::client().groupe_detail(c.id).await),
                _ => None,
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| detail.refetch()));
    let effet = RwSignal::new(String::new());
    let date_effet = move || {
        let t = effet.get_untracked();
        chrono::NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok()
    };
    let ajouter = Callback::new(move |(eleve, nom): (Uuid, String)| {
        let Some(g) = cible.get_untracked() else {
            return;
        };
        let jour = date_effet();
        ecriture.lancer(async move {
            let r = session::client()
                .composer_groupe(g.id, &[eleve], &[], jour)
                .await?;
            Ok(if !r.entrants.is_empty() {
                format!("{nom} rejoint le groupe.")
            } else if !r.deja_membres.is_empty() {
                format!("{nom} est déjà dans le groupe.")
            } else if r.refuses.iter().any(|x| x.get("cause").and_then(|c| c.as_str()) == Some("mineur_non_conforme")) {
                format!("{nom} n'a pas été ajouté : mineur en atelier à travaux réglementés, dossier incomplet (voir Apprentissage).")
            } else {
                format!("{nom} n'a pas pu être ajouté : vérifiez sa classe et sa scolarité.")
            })
        });
    });
    let membres = Signal::derive(move || {
        detail
            .get()
            .flatten()
            .and_then(Result::ok)
            .map(|d| d.membres.iter().map(|m| m.eleve_id).collect::<Vec<_>>())
            .unwrap_or_default()
    });
    view! {
        <Dialogue ouvert=ouvert titre="Composition du groupe" id="dlg-groupe-membres">
            <p>{move || cible.get().map(|g| format!("{} — {}", g.code, g.libelle)).unwrap_or_default()}</p>
            {move || match detail.get().flatten() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la composition…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/>
                }.into_any(),
                Some(Ok(d)) => {
                    let n_cours = d.cours_ouverts.len();
                    view! {
                        <p class="texte-attenue" role="status">
                            {format!("{} · {} cours ouvert{}", libelle_effectif(&d.groupe), n_cours, if n_cours > 1 { "s" } else { "" })}
                        </p>
                        {if d.membres.is_empty() {
                            view! { <EtatVide titre="Aucun élève" message="Aucun élève n'est dans ce groupe aujourd'hui."/> }.into_any()
                        } else {
                            view! {
                                <ul class="ui-liste">
                                    {d.membres.into_iter().map(|m| {
                                        let nom = format!("{} {}", m.prenom, m.nom);
                                        let (id, affiche, libelle) = (m.eleve_id, nom.clone(), format!("Retirer {nom} du groupe"));
                                        let nom_corrige = nom.clone();
                                        let retirer = Callback::new(move |_| {
                                            let Some(g) = cible.get_untracked() else { return };
                                            let jour = date_effet();
                                            let nom = nom.clone();
                                            ecriture.lancer(async move {
                                                let r = session::client().composer_groupe(g.id, &[], &[id], jour).await?;
                                                Ok(if r.sortants.is_empty() {
                                                    format!("{nom} n'a pas pu être retiré.")
                                                } else {
                                                    format!("{nom} quitte le groupe.")
                                                })
                                            });
                                        });
                                        view! {
                                        <li class="ui-liste__element">
                                            <span class="ui-liste__titre">{affiche}</span>
                                            <span class="texte-attenue">{format!("depuis le {}", m.depuis.format("%d/%m/%Y"))}</span>
                                            {m.jusqu_a.map(|j| view! { <span class="texte-attenue">{format!(" jusqu'au {}", j.format("%d/%m/%Y"))}</span> })}
                                            <Bouton variante=Variante::Discret libelle_accessible=libelle
                                                desactive=Signal::derive(move || ecriture.en_cours.get())
                                                on_click=retirer>"Retirer"</Bouton>
                                            <correction::Corriger eleve=m.eleve_id nom=nom_corrige groupe=cible ecriture=ecriture/>
                                        </li>
                                    }}).collect_view()}
                                </ul>
                            }.into_any()
                        }}
                    }.into_any()
                }
            }}
            <RetourEcriture ecriture=ecriture/>
            <h3>"Ajouter un élève"</h3>
            <ChampTexte id="grp-effet" libelle="À partir du (vide : aujourd'hui)" valeur=effet genre="date"/>
            <RechercheEleve id="grp-eleve" libelle="Nom de l'élève" action="Ajouter l'élève" on_choisir=ajouter/>
            <AjoutParClasse cible=cible effet=effet ecriture=ecriture membres=membres/>
            <div class="ra-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Ajout en une fois : toute une classe, ou les élèves cochés (les membres actuels sont exclus).
#[component]
fn AjoutParClasse(
    cible: RwSignal<Option<GroupeDto>>,
    effet: RwSignal<String>,
    ecriture: Ecriture,
    membres: Signal<Vec<Uuid>>,
) -> impl IntoView {
    let classe = RwSignal::new(String::new());
    let choisis = RwSignal::new(Vec::<Uuid>::new());
    // Changer de groupe remet la saisie à zéro.
    Effect::new(move |_| {
        cible.track();
        classe.set(String::new());
        choisis.set(Vec::new());
    });
    let classes = LocalResource::new(move || {
        let annee = cible.get().map(|g| g.annee_id);
        async move {
            match annee {
                Some(a) => Some(session::client().classes_annee(a, aujourdhui()).await),
                None => None,
            }
        }
    });
    let eleves = LocalResource::new(move || {
        let id = classe.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => Some(session::client().classe(id, aujourdhui()).await),
                None => None,
            }
        }
    });
    // Toute la classe est cochée au chargement ; on décoche ceux qui n'entrent pas dans le groupe.
    Effect::new(move |_| {
        let deja = membres.get_untracked();
        let tous = eleves
            .get()
            .flatten()
            .and_then(Result::ok)
            .map(|d| {
                d.eleves
                    .iter()
                    .map(|e| e.id)
                    .filter(|id| !deja.contains(id))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        choisis.set(tous);
    });
    let ajouter = Callback::new(move |_| {
        let Some(g) = cible.get_untracked() else {
            return;
        };
        let deja = membres.get_untracked();
        let ids: Vec<Uuid> = choisis
            .get_untracked()
            .into_iter()
            .filter(|id| !deja.contains(id))
            .collect();
        if ids.is_empty() {
            ecriture.manque("Sélectionnez au moins une ligne.");
            return;
        }
        let jour = chrono::NaiveDate::parse_from_str(effet.get_untracked().trim(), "%Y-%m-%d").ok();
        ecriture.lancer(async move {
            let r = session::client()
                .composer_groupe(g.id, &ids, &[], jour)
                .await?;
            let mut message = format!("{} élève(s) ajouté(s) au groupe", r.entrants.len());
            if !r.deja_membres.is_empty() {
                message.push_str(&format!(", {} déjà présent(s)", r.deja_membres.len()));
            }
            let mineurs = r
                .refuses
                .iter()
                .filter(|x| x.get("cause").and_then(|c| c.as_str()) == Some("mineur_non_conforme"))
                .count();
            if mineurs > 0 {
                message.push_str(&format!(
                    ", {mineurs} mineur(s) refusé(s) : atelier à travaux réglementés, dossier incomplet (avis d'aptitude, formation à la sécurité, encadrant ou dérogation ; voir Apprentissage)"
                ));
            }
            if r.refuses.len() > mineurs {
                message.push_str(&format!(
                    ", {} refusé(s) (classe ou scolarité à vérifier)",
                    r.refuses.len() - mineurs
                ));
            }
            if r.capacite_depassee {
                message.push_str(" ; capacité du groupe dépassée");
            }
            message.push('.');
            Ok(message)
        });
    });
    view! {
        <h3>"Ajouter une classe ou une sélection"</h3>
        {move || match classes.get().flatten() {
            None => view! { <Squelette lignes=1 libelle="Chargement des classes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| classes.refetch())/>
            }.into_any(),
            Some(Ok(l)) => {
                let mut options = vec![(String::new(), "Choisir une classe…".to_string())];
                options.extend(l.into_iter().map(|c| (c.id.to_string(), c.code)));
                view! { <Selection id="grp-classe" libelle="Classe" valeur=classe options=options/> }.into_any()
            }
        }}
        {move || eleves.get().flatten().map(|r| match r {
            Err(e) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| eleves.refetch())/>
            }.into_any(),
            Ok(d) => {
                let deja = membres.get();
                let proposes: Vec<_> = d.eleves.into_iter().filter(|e| !deja.contains(&e.id)).collect();
                if proposes.is_empty() {
                    return view! { <p class="texte-attenue">"Tous les élèves de cette classe sont déjà dans le groupe."</p> }.into_any();
                }
                let ids: Vec<Uuid> = proposes.iter().map(|e| e.id).collect();
                view! {
                    <div class="ra-actions">
                        <Bouton variante=Variante::Discret
                            on_click=Callback::new(move |_| choisis.set(ids.clone()))>"Tout cocher"</Bouton>
                        <Bouton variante=Variante::Discret
                            on_click=Callback::new(move |_| choisis.set(Vec::new()))>"Tout décocher"</Bouton>
                    </div>
                    <ul class="ui-liste">
                        {proposes.into_iter().map(|e| {
                            let id = e.id;
                            view! {
                                <li class="ui-liste__element">
                                    <label>
                                        <input type="checkbox"
                                            prop:checked=move || choisis.with(|c| c.contains(&id))
                                            on:change=move |_| choisis.update(|c| {
                                                if let Some(i) = c.iter().position(|x| *x == id) { c.remove(i); } else { c.push(id); }
                                            })/>
                                        " " {format!("{} {}", e.prenom, e.nom)}
                                    </label>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <Bouton variante=Variante::Secondaire
                        desactive=Signal::derive(move || ecriture.en_cours.get() || choisis.with(Vec::is_empty))
                        on_click=ajouter>
                        {move || format!("Ajouter {} élève(s)", choisis.with(Vec::len))}
                    </Bouton>
                }.into_any()
            }
        })}
    }
}

/// Fermeture en deux temps : aperçu (rien n'est écrit), puis confirmation ; toute modification de la date invalide l'aperçu.
#[component]
fn DialogueFermerGroupe(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<GroupeDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let date = RwSignal::new(String::new());
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let apercu = RwSignal::new(None::<GroupeFermeDto>);
    let verification = RwSignal::new(false);
    let echec = RwSignal::new(None::<String>);
    let envoye = RwSignal::new(false);
    Effect::new(move |_| {
        let _ = date.get();
        apercu.set(None);
        echec.set(None);
    });
    // La boîte reste ouverte tant que la fermeture n'a pas réussi (l'erreur s'affiche dans la boîte).
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
    Effect::new(move |_| {
        if !ouvert.get() {
            envoye.set(false);
            date.set(String::new());
            erreurs.set(Vec::new());
            echec.set(None);
            apercu.set(None);
        }
    });
    let voir = move |_| {
        let Some(g) = cible.get_untracked() else {
            return;
        };
        let envoyee = date.get_untracked();
        match composer_fermeture(&envoyee, g.ouvert_le) {
            Err(e) => erreurs.set(e),
            Ok(d) => {
                erreurs.set(Vec::new());
                echec.set(None);
                verification.set(true);
                let visee = g.id;
                spawn_local(async move {
                    match session::client().fermer_groupe(g.id, d, true).await {
                        // Ignorée si la date a changé ou la boîte a été fermée pendant l'appel.
                        Ok(a)
                            if ouvert.get_untracked()
                                && date.get_untracked() == envoyee
                                && cible.get_untracked().map(|c| c.id) == Some(visee) =>
                        {
                            apercu.set(Some(a))
                        }
                        Ok(_) => {}
                        Err(e) => echec.set(Some(message_echec(e))),
                    }
                    verification.set(false);
                });
            }
        }
    };
    let fermer = move |_| {
        let Some(g) = cible.get_untracked() else {
            return;
        };
        if apercu.get_untracked().is_none() {
            return;
        }
        match composer_fermeture(&date.get_untracked(), g.ouvert_le) {
            Err(e) => erreurs.set(e),
            Ok(d) => {
                envoye.set(true);
                ecriture.lancer(async move {
                    let r = session::client().fermer_groupe(g.id, d, false).await?;
                    Ok(message_fermeture(&r))
                });
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Fermer un groupe" id="dlg-groupe-fermer">
            <p>{move || cible.get().map(|g| format!("{} — {}", g.code, g.libelle)).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="gf-date" libelle="Dernier jour du groupe (facultatif)" valeur=date genre="date" erreur=erreur_de(erreurs, "gf-date")
                    aide="Sans date, le groupe est fermé aujourd'hui."/>
                {move || echec.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                {move || apercu.get().map(|a| view! {
                    <Alerte niveau=Niveau::Avertissement titre="Ce que la fermeture touche".to_string()>
                        <ul>{phrase_apercu(&a).into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                    </Alerte>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Secondaire en_cours=verification on_click=Callback::new(voir)>"Voir ce que cela change"</Bouton>
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(fermer)
                        desactive=Signal::derive(move || apercu.get().is_none())>"Fermer le groupe"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}
