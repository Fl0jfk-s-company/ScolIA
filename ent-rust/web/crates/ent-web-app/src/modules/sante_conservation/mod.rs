//! **Conservation des données de santé** (socle 34, lot S9) : `/web/sante/conservation`. Durées par catégorie, revue et
//! destruction confirmée des données échues, gels de dossier, journal des destructions et dossier de liaison. Le serveur
//! décide de qui voit et fait quoi.

pub mod modele;

use ent_web_api::{DemandeLiaison, DossierLiaison, LigneADetruire};
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_longue;
use modele::*;

#[component]
pub fn PageConservationSante() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Conservation des données de santé"/>
        <EnTetePage
            surtitre="Santé".to_string()
            titre="Conservation et dossier de liaison".to_string()
            sous_titre="Rien n'est détruit sans revue ni confirmation. Chaque destruction est inscrite au journal.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <Durees ecriture=ecriture version=version/>
        {move || moteur.get().peut_lire_sante().then(|| view! {
            <Echus ecriture=ecriture version=version/>
            <Liaison ecriture=ecriture/>
            <Journal version=version/>
        })}
        <Gels ecriture=ecriture version=version/>
    }
}

// ── Durées ────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Durees(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let moteur = use_droits_moteur();
    let durees = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_durees().await }
    });
    view! {
        <section aria-labelledby="durees">
            <h3 id="durees" class="vs-section-titre">"Durées de conservation"</h3>
            <p>"Rien n'est proposé à la destruction tant que la durée n'est pas enregistrée. Les valeurs préremplies sont à confirmer avec le délégué à la protection des données."</p>
            {move || match durees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des durées…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| durees.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let regle = moteur.get().a("sante.module.gerer") || moteur.get().a("sante.module.attester");
                    view! {
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().map(|d| {
                                let saisie = RwSignal::new(d.mois.or(d.defaut.filter(|_| d.fixee_le.is_none())).map(|m| m.to_string()).unwrap_or_default());
                                let code = d.categorie.clone();
                                let champ = format!("duree-{}", d.categorie);
                                view! {
                                    <li class="voy-ligne">
                                        <span>{format!("{} : {} (à compter de : {})", d.libelle, texte_duree(d.mois), d.depart)}</span>
                                        {regle.then(move || view! {
                                            <ChampTexte id=champ libelle="Durée en mois (vide : aucune)" valeur=saisie inputmode="numeric"/>
                                            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                                let Some(mois) = lire_duree(&saisie.get_untracked()) else {
                                                    return ecriture.erreur.set(Some("La durée est un nombre de mois.".into()));
                                                };
                                                let code = code.clone();
                                                ecriture.lancer(async move { session::client().sante_duree_fixer(&code, mois).await.map(|()| "Durée enregistrée.".to_string()) });
                                            })>"Enregistrer"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
        </section>
    }
}

// ── Données échues ────────────────────────────────────────────────────────────────────────────

#[component]
fn Echus(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let echus = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_echus().await }
    });
    let mot = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let choisies = StoredValue::new(Vec::<(RwSignal<bool>, LigneADetruire)>::new());
    let selection = move || -> Vec<LigneADetruire> {
        choisies.with_value(|v| {
            v.iter()
                .filter(|(c, _)| c.get_untracked())
                .map(|(_, l)| l.clone())
                .collect()
        })
    };
    let detruire = move |_| {
        let lignes = selection();
        let m = mot.get_untracked();
        ecriture.lancer_unique(
            "La destruction a peut-être eu lieu : vérifiez le journal.",
            async move {
                let r = session::client().sante_detruire(&m, &lignes).await?;
                mot.try_set(String::new());
                Ok(format!(
                    "{} enregistrement(s) détruit(s).",
                    r.enregistrements
                ))
            },
        );
    };
    view! {
        <section aria-labelledby="echus">
            <h3 id="echus" class="vs-section-titre">"Données arrivées à échéance"</h3>
            {move || match echus.get() {
                None => view! { <Squelette lignes=3 libelle="Recherche des données échues…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| echus.refetch())/> }.into_any(),
                Some(Ok(e)) => {
                    let lignes: Vec<_> = e.lignes.iter().map(|l| (RwSignal::new(false), LigneADetruire {
                        categorie: l.categorie.clone(),
                        eleve_id: l.eleve_id,
                        nb: l.nb,
                    })).collect();
                    choisies.set_value(lignes.clone());
                    let vide = e.lignes.is_empty();
                    view! {
                        {vide.then(|| view! { <EtatVide titre="Rien à détruire" message="Aucune donnée n'a dépassé sa durée de conservation."/> })}
                        <ul class="voy-liste voy-liste--simple">
                            {e.lignes.into_iter().zip(lignes).enumerate().map(|(i, (l, (coche, _)))| view! {
                                <li class="voy-ligne">
                                    <Case id=format!("echu-{i}") libelle=format!("{} · dernier terme au {}", texte_ligne(&l), date_longue(l.reference_max)) coche=coche/>
                                </li>
                            }).collect_view()}
                        </ul>
                        {(e.autres > 0).then(|| view! { <p>{format!("{} autre(s) ligne(s) après celles-ci.", e.autres)}</p> })}
                        {(e.objets_en_attente > 0).then(|| view! {
                            <p>{format!("{} pièce(s) restent à effacer du stockage.", e.objets_en_attente)}</p>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                ecriture.lancer(async move { session::client().sante_effacer_pieces().await.map(|n| format!("{n} pièce(s) encore en attente.")) });
                            })>"Reprendre l'effacement"</Bouton>
                        })}
                        {(!vide).then(|| view! {
                            <ChampTexte id="echu-mot" libelle="Pour détruire, saisissez DETRUIRE" valeur=mot/>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                                if selection().is_empty() {
                                    return ecriture.erreur.set(Some("Choisissez au moins une ligne.".into()));
                                }
                                if mot.get_untracked() != "DETRUIRE" {
                                    return ecriture.erreur.set(Some("Saisissez DETRUIRE pour confirmer.".into()));
                                }
                                confirmer.set(true);
                            })>"Détruire la sélection"</Bouton>
                        })}
                    }.into_any()
                }
            }}
            <Confirmation ouvert=confirmer id="echu-confirmer" titre="Détruire définitivement ?" message="Les données cochées sont supprimées sans retour possible. Le journal garde la date, la catégorie et le nombre." libelle_confirmer="Détruire" danger=true
                on_confirmer=Callback::new(detruire)/>
        </section>
    }
}

// ── Dossier de liaison ────────────────────────────────────────────────────────────────────────

#[component]
fn Liaison(ecriture: Ecriture) -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    view! {
        <section aria-labelledby="liaison">
            <h3 id="liaison" class="vs-section-titre">"Dossier de liaison"</h3>
            <p>"À la sortie d'un élève, avec accord : PAI, consignes, vaccination et inaptitude en cours. Rien n'est conservé ; imprimez la page."</p>
            <RechercheEleve id="liaison-eleve" libelle="Élève" on_choisir=Callback::new(move |x| eleve.set(Some(x)))/>
            {move || eleve.get().map(|(id, nom)| view! { <LiaisonEleve eleve=id nom=nom ecriture=ecriture/> })}
        </section>
    }
}

#[component]
fn LiaisonEleve(eleve: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    let accords =
        LocalResource::new(
            move || async move { session::client().sante_liaison_accords(eleve).await },
        );
    let titulaire = RwSignal::new(String::new());
    let destinataire = RwSignal::new("famille".to_string());
    let dossier = RwSignal::new(None::<DossierLiaison>);
    view! {
        <p>{nom}</p>
        {move || match accords.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des accords…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| accords.refetch())/> }.into_any(),
            Some(Ok(a)) => {
                let majeur = a.majeur;
                let choix: Vec<(String, String)> = a.titulaires.iter()
                    .map(|t| (t.personne_id.to_string(), format!("{} {}", t.prenom, t.nom)))
                    .collect();
                if let Some((premier, _)) = choix.first() {
                    titulaire.set(premier.clone());
                }
                view! {
                    {a.historique.first().map(|h| view! { <p>{format!("Dernier dossier : accord du {}, {}.", date_longue(h.accord_le), libelle(&DESTINATAIRES, &h.destinataire))}</p> })}
                    {if majeur {
                        view! { <p>"Élève majeur : son accord est requis."</p> }.into_any()
                    } else {
                        view! { <Selection id="liaison-titulaire" libelle="Accord donné par" valeur=titulaire options=choix/> }.into_any()
                    }}
                    <Selection id="liaison-destinataire" libelle="Destinataire" valeur=destinataire options={options(&DESTINATAIRES)}/>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| {
                        let d = DemandeLiaison {
                            accord_de: if majeur { "eleve_majeur" } else { "titulaire" }.to_string(),
                            personne_id: if majeur { None } else { titulaire.get_untracked().parse().ok() },
                            accord_le: None,
                            destinataire: destinataire.get_untracked(),
                        };
                        ecriture.lancer(async move {
                            let r = session::client().sante_liaison_preparer(eleve, &d).await?;
                            dossier.try_set(Some(r));
                            Ok("Dossier de liaison préparé.".to_string())
                        });
                    })>"J'ai recueilli l'accord : préparer le dossier"</Bouton>
                }.into_any()
            }
        }}
        {move || dossier.get().map(|d| view! { <Dossier d=d/> })}
    }
}

#[component]
fn Dossier(d: DossierLiaison) -> impl IntoView {
    let periode = |du: Option<chrono::NaiveDate>, au: Option<chrono::NaiveDate>| {
        format!(
            "{}{}",
            du.map(|x| format!(" depuis le {}", date_longue(x)))
                .unwrap_or_default(),
            au.map(|x| format!(" jusqu'au {}", date_longue(x)))
                .unwrap_or_default()
        )
    };
    let mut lignes = Vec::new();
    for p in &d.pai {
        let sorties = match p.sorties.as_deref() {
            Some("avec_nuitee") => " · sorties avec nuitée possibles",
            Some("sans_nuitee") => " · sorties sans nuitée",
            Some("avec_conditions") => " · sorties sous conditions",
            _ => "",
        };
        lignes.push(format!("PAI en vigueur{}{sorties}", periode(p.du, p.au)));
    }
    for c in &d.consignes {
        lignes.push(format!(
            "Consigne : {}{}",
            c.libelle,
            periode(Some(c.du), c.au)
        ));
    }
    if let Some(v) = &d.vaccination {
        lignes.push(format!(
            "Vaccination d'admission : {}{}",
            v.statut.replace('_', " "),
            periode(None, v.echeance)
        ));
    }
    for i in &d.inaptitudes {
        lignes.push(format!(
            "Inaptitude {} à l'EPS{}{}",
            i.nature,
            periode(Some(i.du), Some(i.au)),
            if i.incapacites.is_empty() {
                String::new()
            } else {
                format!(" ({})", i.incapacites.join(", ").replace('_', " "))
            }
        ));
    }
    view! {
        <article>
            <h4>{format!("Dossier de liaison : {} {}", d.prenom, d.nom)}</h4>
            <p>{format!("Préparé le {}{}. Document de santé, à ne pas diffuser.", date_longue(d.prepare_le), d.date_naissance.map(|n| format!(" · né(e) le {}", date_longue(n))).unwrap_or_default())}</p>
            {lignes.is_empty().then(|| view! { <p>"Aucun PAI, consigne, vaccination ni inaptitude en cours."</p> })}
            <ul>{lignes.into_iter().map(|t| view! { <li>{t}</li> }).collect_view()}</ul>
        </article>
    }
}

// ── Gels ──────────────────────────────────────────────────────────────────────────────────────

#[component]
fn Gels(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let gels = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_gels().await }
    });
    let motif = RwSignal::new("contentieux".to_string());
    view! {
        <section aria-labelledby="gels">
            <h3 id="gels" class="vs-section-titre">"Dossiers gelés"</h3>
            <p>"Tant qu'un dossier est gelé, rien de cet élève n'est détruit."</p>
            {move || match gels.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des gels…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| gels.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    {l.is_empty().then(|| view! { <EtatVide titre="Aucun gel" message="Aucun dossier gelé."/> })}
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|g| {
                            let id = g.id;
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} {} · {}", g.prenom, g.nom, libelle(&MOTIFS_GEL, &g.motif))}</span>
                                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                                        ecriture.lancer(async move { session::client().sante_degeler(id).await.map(|()| "Gel levé.".to_string()) });
                                    })>"Lever le gel"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <Selection id="gel-motif" libelle="Motif" valeur=motif options={options(&MOTIFS_GEL)}/>
                    <RechercheEleve id="gel-eleve" libelle="Geler le dossier d'un élève" action="Geler le dossier de" on_choisir=Callback::new(move |(eleve, _): (Uuid, String)| {
                        let m = motif.get_untracked();
                        ecriture.lancer(async move { session::client().sante_geler(eleve, &m).await.map(|()| "Dossier gelé.".to_string()) });
                    })/>
                }.into_any(),
            }}
        </section>
    }
}

// ── Journal ───────────────────────────────────────────────────────────────────────────────────

#[component]
fn Journal(version: RwSignal<u32>) -> impl IntoView {
    let journal = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().sante_destructions().await }
    });
    view! {
        <section aria-labelledby="journal-destructions">
            <h3 id="journal-destructions" class="vs-section-titre">"Journal des destructions"</h3>
            {move || match journal.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du journal…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Journal vide" message="Aucune destruction."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|d| view! {
                            <li class="voy-ligne">
                                <span>{format!("{} · {} · {} enregistrement(s) · durée appliquée {} mois", date_longue(d.cree_le.date_naive()), d.categorie, d.nb_lignes, d.duree_mois)}</span>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}
