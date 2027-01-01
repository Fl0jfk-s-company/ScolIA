//! `/web/edt/atelier` : construire une version d'emploi du temps (socle 10, lot T1) : brouillons,
//! reprise de l'emploi du temps importé, cours placés, déplacés ou retirés, conflits signalés.
//! Le serveur (`edt.gerer`) décide des droits et de ce qui est modifiable ; la publication se fait
//! sur l'écran des publications.

mod decoupage;
mod generation;
pub mod modele;

use ent_types::edt_t1::{NouveauPlacementBody, NouvelleVersionBody, PlacementEdtDto, VerrousBody};
use ent_types::referentiel_admin::{AnneeStatutDto, CreneauGrilleDto};
use ent_types::structure_cours::CoursDto;
use ent_web_api::SalleApi;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau,
    Selection, Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::edt_contraintes::modele::libelle_probleme;
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use decoupage::Decoupage;
use generation::GenerationAutomatique;
use modele::{
    bilan_reprise, libelle_conflit, libelle_etat, libelle_placement, modifiable, position,
    position_de, reprise_partielle, Geste, Historique, JOURS,
};

#[component]
pub fn PageAtelierEdt() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Construire l'emploi du temps"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Construire une version".to_string()
            sous_titre="Préparez un brouillon sans toucher à l'emploi du temps en cours : placez les cours, corrigez les conflits, puis publiez.".to_string()
        />
        <p>
            <LienBouton href="/web/edt/publications".to_string() variante=Variante::Secondaire>"Contrôler et publier"</LienBouton>
            <LienBouton href="/web/edt/contraintes".to_string() variante=Variante::Secondaire>"Contraintes"</LienBouton>
        </p>
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Annees/> }.into_any(),
        }}
    }
}

#[component]
fn Annees() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        {move || match annees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune année" message="Créez une année scolaire avant de construire un emploi du temps."/> }.into_any(),
            Some(Ok(l)) => view! { <ChoixAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn ChoixAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let defaut = modele::annee_par_defaut(&annees);
    let annee = RwSignal::new(defaut);
    let options = annees
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect::<Vec<_>>();
    view! {
        <Selection id="atl-annee" libelle="Année" valeur=annee options=options/>
        {move || Uuid::parse_str(&annee.get()).ok().map(|id| view! { <Versions annee=id/> })}
    }
}

#[component]
fn Versions(annee: Uuid) -> impl IntoView {
    let versions =
        LocalResource::new(move || async move { session::client().versions_edt(annee).await });
    let choisie = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let ecr = Ecriture::nouveau(Callback::new(move |_| versions.refetch()));
    let bilan = RwSignal::new(Vec::<String>::new());
    let creer = move |_| {
        let b = NouvelleVersionBody {
            libelle: nom.get_untracked(),
            base_version_id: None,
            periode_libelle: None,
        };
        ecr.lancer(async move {
            let v = session::client().creer_version_edt(annee, &b).await?;
            choisie.set(v.id.to_string());
            nom.set(String::new());
            Ok("Brouillon créé.".to_string())
        });
    };
    let reprendre = move |_| {
        ecr.lancer(async move {
            let r = session::client().reprendre_creneaux_edt(annee).await?;
            bilan.set(bilan_reprise(&r));
            choisie.set(r.version_id.to_string());
            Ok("Emploi du temps importé repris.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="classe-section">
            <h2>"Versions"</h2>
            {move || match versions.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des versions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| versions.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune version" message="Créez un brouillon, ou reprenez l'emploi du temps importé."/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir une version".to_string())];
                    options.extend(l.iter().map(|v| (v.id.to_string(), format!("{} ({})", v.libelle, libelle_etat(&v.etat)))));
                    let liste = StoredValue::new(l);
                    view! {
                        <Selection id="atl-version" libelle="Version affichée" valeur=choisie options=options/>
                        {move || {
                            let id = Uuid::parse_str(&choisie.get()).ok()?;
                            let v = liste.with_value(|l| l.iter().find(|v| v.id == id).cloned())?;
                            let brouillon = modifiable(&v.etat);
                            Some(view! {
                                <Plan annee=annee version=id brouillon=brouillon/>
                                <Diagnostic annee=annee version=id/>
                                <GenerationAutomatique annee=annee version=id voir=Callback::new(move |v: Uuid| {
                                    choisie.set(v.to_string());
                                    versions.refetch();
                                })/>
                                {brouillon.then(|| view! {
                                    <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| ecr.lancer(async move {
                                        session::client().abandonner_version_edt(id).await?;
                                        choisie.set(String::new());
                                        Ok("Brouillon abandonné (il reste dans l'historique).".to_string())
                                    }))>"Abandonner ce brouillon"</Bouton>
                                })}
                            })
                        }}
                    }.into_any()
                }
            }}
            <ChampTexte id="atl-nom" libelle="Nom du nouveau brouillon" valeur=nom/>
            <Bouton en_cours=ecr.en_cours desactive=Signal::derive(move || nom.get().trim().is_empty()) on_click=Callback::new(creer)>"Créer le brouillon"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(reprendre)>"Reprendre l'emploi du temps importé"</Bouton>
            {move || bilan.get().into_iter().map(|l| view! { <p class="texte-attenue">{l}</p> }).collect_view()}
        </section>
    }
}

/// Faisabilité de la version, à la demande (lot T7).
#[component]
fn Diagnostic(annee: Uuid, version: Uuid) -> impl IntoView {
    let resultat = RwSignal::new(None::<(Vec<String>, Vec<String>)>);
    let ecr = Ecriture::nouveau(Callback::new(|_| {}));
    let verifier = move |_| {
        ecr.lancer(async move {
            let c = session::client();
            let noms: Vec<(Uuid, String)> = c
                .cours_structure(Some(annee), false, false)
                .await?
                .into_iter()
                .map(|x| (x.id, format!("{} {}", x.cible_code, x.libelle)))
                .chain(c.salles().await?.into_iter().map(|s| (s.id, s.libelle)))
                .collect();
            let d = c.diagnostic_version_edt(version).await?;
            let dire = |l: &[ent_types::edt_t6::ProblemeDiagnosticDto]| {
                l.iter()
                    .map(|p| libelle_probleme(p, &noms))
                    .collect::<Vec<_>>()
            };
            resultat.set(Some((dire(&d.bloquants), dire(&d.avertissements))));
            Ok(if d.faisable {
                "Aucun problème bloquant.".to_string()
            } else {
                format!("{} problème(s) bloquant(s).", d.bloquants.len())
            })
        });
    };
    let liste = |titre: &'static str, l: Vec<String>| {
        (!l.is_empty()).then(|| {
            view! {
                <h3>{titre}</h3>
                <ul class="ui-liste">
                    {l.into_iter().map(|t| view! { <li class="ui-liste__element">{t}</li> }).collect_view()}
                </ul>
            }
        })
    };
    view! {
        <RetourEcriture ecriture=ecr/>
        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(verifier)>"Vérifier la faisabilité"</Bouton>
        {move || resultat.get().map(|(b, a)| view! { {liste("Bloquant", b)} {liste("À surveiller", a)} })}
    }
}

#[derive(Clone)]
struct Referentiel {
    cours: Vec<CoursDto>,
    grille: Vec<CreneauGrilleDto>,
    salles: Vec<SalleApi>,
}

#[component]
fn Plan(annee: Uuid, version: Uuid, brouillon: bool) -> impl IntoView {
    let referentiel = LocalResource::new(move || async move {
        let c = session::client();
        Ok::<_, ent_web_api::ApiError>(Referentiel {
            cours: c.cours_structure(Some(annee), false, false).await?,
            grille: c.grille(None).await?,
            salles: c.salles().await?,
        })
    });
    let plan = LocalResource::new(move || async move {
        let c = session::client();
        Ok::<_, ent_web_api::ApiError>((
            c.placements_edt(version).await?,
            c.conflits_version_edt(version).await?,
        ))
    });
    // Tenu ici : la grille est reconstruite à chaque relecture du plan.
    let historique = RwSignal::new(Historique::default());
    view! {
        {move || match (referentiel.get(), plan.get()) {
            (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| { referentiel.refetch(); plan.refetch(); })/> }.into_any(),
            (Some(Ok(r)), Some(Ok((placements, conflits)))) => {
                let noms: Vec<(Uuid, String)> = placements.iter().map(|p| (p.id, libelle_placement(p, &r.cours, &r.salles))).collect();
                let cours = r.cours.clone();
                view! {
                    {(!conflits.is_empty()).then(|| view! {
                        <Alerte niveau=Niveau::Info titre=format!("{} conflit(s) à vérifier avant de publier", conflits.len())/>
                        <ul class="ui-liste">
                            {conflits.iter().map(|c| view! { <li class="ui-liste__element">{libelle_conflit(c, &noms)}</li> }).collect_view()}
                        </ul>
                    })}
                    <Grille placements=placements referentiel=r version=version brouillon=brouillon historique=historique maj=Callback::new(move |_| plan.refetch()) recharger=Callback::new(move |_| referentiel.refetch())/>
                    {brouillon.then(|| view! { <Decoupage version=version cours=cours maj=Callback::new(move |_| plan.refetch())/> })}
                }.into_any()
            }
            _ => view! { <Squelette lignes=4 libelle="Chargement de la version…"/> }.into_any(),
        }}
    }
}

#[component]
fn Grille(
    placements: Vec<PlacementEdtDto>,
    referentiel: Referentiel,
    version: Uuid,
    brouillon: bool,
    historique: RwSignal<Historique>,
    maj: Callback<()>,
    recharger: Callback<()>,
) -> impl IntoView {
    let cours = RwSignal::new(String::new());
    let jour = RwSignal::new("1".to_string());
    let debut = RwSignal::new(String::new());
    let duree = RwSignal::new("1".to_string());
    let semaine = RwSignal::new("toutes".to_string());
    let salle = RwSignal::new(String::new());
    // Placement en cours de déplacement ; `None` : on place un nouveau cours.
    let deplace = RwSignal::new(None::<Uuid>);
    // STR-58 : par défaut, les cours alignés suivent ; décocher pour n'en déplacer qu'un.
    let toute_barrette = RwSignal::new(true);
    let ecr = Ecriture::nouveau(Callback::new(move |_| maj.run(())));
    // Premier cours d'un échange en attente du second.
    let echange = RwSignal::new(None::<Uuid>);
    let avant = StoredValue::new(placements.clone());
    let appliquer = move |g: Geste| async move {
        let c = session::client();
        match g {
            Geste::Deplacement {
                id,
                apres,
                barrette,
                ..
            } => {
                if barrette {
                    c.deplacer_barrette_edt(id, &apres).await?;
                } else {
                    c.deplacer_placement_edt(id, &apres).await?;
                }
            }
            Geste::Verrou { ids, verrouille } => {
                let b = VerrousBody {
                    placement_ids: ids,
                    verrouiller: verrouille,
                };
                c.verrouiller_placements_edt(version, &b).await?;
            }
            Geste::Echange { premier, second } => {
                c.echanger_placements_edt(premier, second).await?;
            }
        }
        Ok::<_, ent_web_api::ApiError>(())
    };
    let faire = move |g: Geste, message: &'static str| {
        ecr.lancer(async move {
            appliquer(g.clone()).await?;
            historique.update(|h| h.noter(g));
            Ok(message.to_string())
        });
    };
    let annuler = move |_| {
        let Some(g) = historique.with_untracked(|h| h.faits.last().cloned()) else {
            return;
        };
        ecr.lancer(async move {
            appliquer(g.inverse()).await?;
            historique.update(Historique::annule);
            Ok("Retouche annulée.".to_string())
        });
    };
    let retablir = move |_| {
        let Some(g) = historique.with_untracked(|h| h.annules.last().cloned()) else {
            return;
        };
        ecr.lancer(async move {
            appliquer(g.clone()).await?;
            historique.update(Historique::retablit);
            Ok("Retouche rétablie.".to_string())
        });
    };
    let verrouiller_tout = move |verrouille: bool| {
        let ids: Vec<Uuid> = avant.with_value(|l| {
            l.iter()
                .filter(|p| p.verrouille != verrouille)
                .map(|p| p.id)
                .collect()
        });
        if !ids.is_empty() {
            faire(Geste::Verrou { ids, verrouille }, "Verrous mis à jour.");
        }
    };
    // EDT-128 : ne laisser libres que les cours d'une classe ou d'un groupe, avant de relancer le calcul.
    let cible = RwSignal::new(String::new());
    let mut cibles: Vec<String> = referentiel
        .cours
        .iter()
        .map(|c| c.cible_code.clone())
        .collect();
    cibles.sort();
    cibles.dedup();
    let mut options_cible = vec![(String::new(), "Choisir".to_string())];
    options_cible.extend(cibles.into_iter().map(|c| (c.clone(), c)));
    let cours_des_cibles = StoredValue::new(
        referentiel
            .cours
            .iter()
            .map(|c| (c.cible_code.clone(), c.id))
            .collect::<Vec<_>>(),
    );
    let preparer = move |_| {
        let choisie = cible.get_untracked();
        let libres: Vec<Uuid> = cours_des_cibles.with_value(|l| {
            l.iter()
                .filter(|(c, _)| *c == choisie)
                .map(|(_, id)| *id)
                .collect()
        });
        if libres.is_empty() {
            return;
        }
        let (a_verrouiller, a_liberer) = avant.with_value(|l| reprise_partielle(l, &libres));
        let gestes: Vec<Geste> = [(a_verrouiller, true), (a_liberer, false)]
            .into_iter()
            .filter(|(ids, _)| !ids.is_empty())
            .map(|(ids, verrouille)| Geste::Verrou { ids, verrouille })
            .collect();
        ecr.lancer(async move {
            for g in gestes {
                appliquer(g.clone()).await?;
                historique.update(|h| h.noter(g));
            }
            Ok("Seuls ces cours sont libres : lancez le calcul pour les replacer.".to_string())
        });
    };
    let enregistrer = move |_| {
        let pos = position(
            &jour.get_untracked(),
            &debut.get_untracked(),
            &duree.get_untracked(),
            &semaine.get_untracked(),
            &salle.get_untracked(),
        );
        let choisi = Uuid::parse_str(&cours.get_untracked()).ok();
        let cible = deplace.get_untracked();
        let depart = cible.and_then(|id| {
            avant.with_value(|l| l.iter().find(|p| p.id == id).and_then(position_de))
        });
        ecr.lancer(async move {
            let c = session::client();
            match (cible, choisi) {
                (Some(p), _) => {
                    let barrette = toute_barrette.get_untracked();
                    if barrette {
                        c.deplacer_barrette_edt(p, &pos).await?;
                    } else {
                        c.deplacer_placement_edt(p, &pos).await?;
                    }
                    if let Some(depart) = depart {
                        historique.update(|h| {
                            h.noter(Geste::Deplacement {
                                id: p,
                                avant: depart,
                                apres: pos,
                                barrette,
                            })
                        });
                    }
                    deplace.set(None);
                    Ok("Cours déplacé.".to_string())
                }
                (None, Some(cours_id)) => {
                    let b = NouveauPlacementBody {
                        cours_id,
                        position: pos,
                    };
                    c.placer_cours_edt(version, &b).await?;
                    Ok("Cours placé.".to_string())
                }
                (None, None) => Ok("Choisissez d'abord un cours.".to_string()),
            }
        });
    };
    let mut options_cours = vec![(String::new(), "Choisir un cours".to_string())];
    options_cours.extend(referentiel.cours.iter().map(|c| {
        (
            c.id.to_string(),
            format!("{} · {}", c.cible_code, c.libelle),
        )
    }));
    let options_debut = modele::options_grille(&referentiel.grille);
    let sans_grille = options_debut.is_empty();
    if let Some((code, _)) = options_debut.first() {
        debut.set(code.clone());
    }
    let options_jour = JOURS
        .iter()
        .enumerate()
        .map(|(i, j)| ((i + 1).to_string(), (*j).to_string()))
        .collect::<Vec<_>>();
    let options_semaine = ["toutes", "A", "B"]
        .map(|s| (s.to_string(), format!("Semaine {s}")))
        .to_vec();
    let mut options_salle = vec![(String::new(), "Sans salle".to_string())];
    options_salle.extend(
        referentiel
            .salles
            .iter()
            .map(|s| (s.id.to_string(), s.libelle.clone())),
    );
    let lignes = placements
        .into_iter()
        .map(|p| {
            let libelle = libelle_placement(&p, &referentiel.cours, &referentiel.salles);
            let id = p.id;
            let verrouille = p.verrouille;
            view! {
                <li class="ui-liste__element">
                    <div class="ui-liste__principal">
                        <span class="ui-liste__titre">{libelle}</span>
                        {verrouille.then(|| view! { <Badge libelle="Verrouillé".to_string() ton=TonEtat::Neutre/> })}
                    </div>
                    {brouillon.then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| faire(
                            Geste::Verrou { ids: vec![id], verrouille: !verrouille },
                            if verrouille { "Cours déverrouillé." } else { "Cours verrouillé." },
                        ))>{if verrouille { "Déverrouiller" } else { "Verrouiller" }}</Bouton>
                    })}
                    {(brouillon && !verrouille && p.creneau_debut_code.is_some()).then(|| view! {
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| match echange.get_untracked() {
                            None => echange.set(Some(id)),
                            Some(premier) if premier == id => echange.set(None),
                            Some(premier) => {
                                echange.set(None);
                                faire(Geste::Echange { premier, second: id }, "Cours échangés.");
                            }
                        })>{move || match echange.get() {
                            None => "Échanger",
                            Some(premier) if premier == id => "Abandonner l'échange",
                            Some(_) => "Avec celui-ci",
                        }}</Bouton>
                    })}
                    {(brouillon && !verrouille).then(|| view! {
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                            jour.set(p.jour_semaine.to_string());
                            if let Some(c) = &p.creneau_debut_code {
                                debut.set(c.clone());
                            }
                            duree.set(p.duree_creneaux.unwrap_or(1).to_string());
                            semaine.set(p.semaine_type.clone());
                            salle.set(p.lieux.first().map(ToString::to_string).unwrap_or_default());
                            deplace.set(Some(id));
                        })>"Déplacer"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| ecr.lancer(async move {
                            session::client().retirer_placement_edt(id).await?;
                            Ok("Cours retiré.".to_string())
                        }))>"Retirer"</Bouton>
                    })}
                </li>
            }
        })
        .collect_view();
    view! {
        <RetourEcriture ecriture=ecr/>
        {brouillon.then(|| view! {
            <p>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours desactive=Signal::derive(move || historique.with(|h| h.faits.is_empty())) on_click=Callback::new(annuler)>"Annuler la retouche"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours desactive=Signal::derive(move || historique.with(|h| h.annules.is_empty())) on_click=Callback::new(retablir)>"Rétablir"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| verrouiller_tout(true))>"Tout verrouiller"</Bouton>
                <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| verrouiller_tout(false))>"Tout déverrouiller"</Bouton>
            </p>
            <Selection id="atl-reprise" libelle="Recalculer seulement une classe ou un groupe" valeur=cible options=options_cible.clone()/>
            <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours desactive=Signal::derive(move || cible.get().is_empty()) on_click=Callback::new(preparer)>"Verrouiller tout le reste"</Bouton>
        })}
        <ul class="ui-liste">{lignes}</ul>
        {(brouillon && sans_grille).then(|| view! {
            <Alerte niveau=Niveau::Info titre="Aucune grille horaire : il en faut une pour placer des cours. La grille type se modifie ensuite."/>
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(move |_| ecr.lancer(async move {
                session::client().amorcer_grille().await?;
                recharger.run(());
                Ok("Grille type créée (M1 à M4, S1 à S4).".to_string())
            }))>"Créer la grille type"</Bouton>
        })}
        {(brouillon && !sans_grille).then(|| view! {
            <section class="classe-section">
                <h3>{move || if deplace.get().is_some() { "Déplacer le cours" } else { "Placer un cours" }}</h3>
                {move || deplace.get().is_none().then(|| view! { <Selection id="atl-cours" libelle="Cours" valeur=cours options=options_cours.clone()/> })}
                <Selection id="atl-jour" libelle="Jour" valeur=jour options=options_jour/>
                <Selection id="atl-debut" libelle="Début" valeur=debut options=options_debut/>
                <ChampTexte id="atl-duree" libelle="Durée en créneaux" genre="number" valeur=duree/>
                <Selection id="atl-semaine" libelle="Semaines" valeur=semaine options=options_semaine/>
                <Selection id="atl-salle" libelle="Salle" valeur=salle options=options_salle/>
                <Bouton en_cours=ecr.en_cours on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
                {move || deplace.get().is_some().then(|| view! {
                    <Case id="atl-barrette" libelle="Déplacer aussi les autres cours de sa barrette" coche=toute_barrette/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| deplace.set(None))>"Annuler le déplacement"</Bouton>
                })}
            </section>
        })}
    }
}
