//! Écran des compléments de comptabilité. Une section par sujet, avec sa propre lecture et ses propres écritures.

use ent_types::comptabilite::SaisirUniteBody;
use ent_types::comptabilite_achats::LigneDemandeBody;
use ent_types::comptabilite_complements::*;
use ent_web_ui::{
    AccesRefuse, Bouton, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::*;
use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageComplementsCompta() -> impl IntoView {
    let moteur = use_droits_moteur();
    let a = move |codes: &[&str]| {
        let m = moteur.get();
        codes.iter().any(|c| m.a(c))
    };
    view! {
        <Title text="Contrôles et compléments comptables"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Contrôles et compléments".to_string()
            sous_titre="Demandes partagées, contrôles des fournisseurs et des paiements, devises, analytique et dossier des procédures.".to_string()
        />
        {move || a(&["achats.demander"]).then(|| view! { <DemandesPartagees/> })}
        {move || a(&["fournisseurs.gerer"]).then(|| view! { <CategoriesEtDoublons/> })}
        {move || a(&["budget.voter", "comptabilite.parametrer", "fournisseurs.iban.valider"]).then(|| view! { <ControlesFournisseurs/> })}
        {move || a(&["budget.voter"]).then(|| view! { <AttestationIban/> })}
        {move || a(&["comptabilite.parametrer", "budget.voter", "paiements_fournisseurs.preparer"]).then(|| view! { <Suppleance/> })}
        {move || a(&["comptabilite.lire", "comptabilite.parametrer", "paiements_fournisseurs.preparer", "paiements_fournisseurs.valider"]).then(|| view! { <ReglagePaiements/> })}
        {move || a(&["comptabilite.lire", "budget.voter"]).then(|| view! { <RevueDuMois/> })}
        {move || a(&["achats.demander", "comptabilite.saisir"]).then(|| view! { <Devises/> })}
        {move || a(&["comptabilite.lire"]).then(|| view! { <Analytique/> })}
        {move || a(&["comptabilite.lire"]).then(|| view! { <DossierProcedures/> })}
        {move || (moteur.get().charge() && !a(&["achats.demander", "fournisseurs.gerer", "budget.voter", "comptabilite.parametrer", "fournisseurs.iban.valider",
                      "paiements_fournisseurs.preparer", "paiements_fournisseurs.valider", "comptabilite.lire", "comptabilite.saisir"]))
            .then(|| view! { <AccesRefuse message="Cette page est réservée à la comptabilité et à qui demande des achats."/> })}
    }
}

// ───────────────────────── CG3a ─────────────────────────

#[component]
fn DemandesPartagees() -> impl IntoView {
    let choisie = RwSignal::new(String::new());
    let demandes =
        LocalResource::new(|| async { session::client().cg_demandes(Some("mes"), None).await });
    let personnes =
        LocalResource::new(|| async { session::client().cg_contributeurs_possibles().await });
    let partage = LocalResource::new(move || {
        let id = choisie.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => session::client().cg_partage_demande(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| partage.refetch()));
    let qui = RwSignal::new(String::new());
    let designation = RwSignal::new(String::new());
    let quantite = RwSignal::new("1".to_string());
    let prix = RwSignal::new(String::new());
    let compte = RwSignal::new(String::new());
    let devis = RwSignal::new(String::new());
    let ttc = RwSignal::new(false);
    let rejets = RwSignal::new(Vec::<String>::new());
    let erreur = RwSignal::new(None::<String>);
    let id_choisi = move || choisie.get_untracked().parse::<Uuid>().ok();
    let importer = move |apercu: bool| {
        let Some(id) = id_choisi() else {
            ecriture.manque("Choisissez d'abord une demande en préparation.");
            return;
        };
        let b = ImporterLignesBody {
            texte: devis.get_untracked(),
            compte_numero: texte_ou_rien(compte.get_untracked()),
            categorie_code: None,
            tva_bp: None,
            prix_ttc: ttc.get_untracked(),
            apercu,
        };
        ecriture.lancer(async move {
            let r = session::client().cg_importer_lignes(id, &b).await?;
            rejets.set(r.rejets.clone());
            Ok(if r.importe {
                devis.set(String::new());
                format!("{} ligne(s) ajoutée(s).", r.lignes.len())
            } else {
                format!(
                    "{} ligne(s) lue(s), {} non comprise(s). Rien n'est ajouté.",
                    r.lignes.len(),
                    r.rejets.len()
                )
            })
        });
    };
    view! {
        <section aria-labelledby="cpl-partage">
            <h2 id="cpl-partage" class="vs-section-titre">"Demande partagée et import d'un devis"</h2>
            <p class="texte-attenue">"Le demandeur ouvre sa demande à des collègues : chacun ajoute ses articles, lui seul la soumet."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match demandes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| demandes.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir une demande".to_string())];
                    options.extend(l.iter().filter(|d| d.etat == "brouillon" || d.etat == "a_completer")
                        .map(|d| (d.id.to_string(), format!("{} : {}", d.numero, d.objet))));
                    view! { <Selection id="cpl-demande" libelle="Demande en préparation" valeur=choisie options=options/> }.into_any()
                }
            }}
            {move || match partage.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du partage…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| partage.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(p))) => {
                    let (demande, coordonne) = (p.demande_id, p.je_coordonne);
                    let mut options = vec![(String::new(), "Choisir une personne".to_string())];
                    if let Some(Ok(l)) = personnes.get() {
                        options.extend(l.into_iter().map(|x| (x.user_id.to_string(), x.nom)));
                    }
                    view! {
                        <h3>"Contributeurs"</h3>
                        <ul class="voy-liste voy-liste--simple">
                            {p.contributeurs.into_iter().map(|c| {
                                let user = c.user_id;
                                view! {
                                    <li class="voy-ligne">
                                        <span>{c.nom}</span>
                                        {coordonne.then(|| view! {
                                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                                ecriture.lancer(async move {
                                                    session::client().cg_retirer_contributeur(demande, user).await?;
                                                    Ok("Contributeur retiré.".to_string())
                                                })
                                            })>"Retirer"</Bouton>
                                        })}
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                        {coordonne.then(|| view! {
                            <Selection id="cpl-qui" libelle="Ouvrir la demande à" valeur=qui options=options/>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let Ok(user_id) = qui.get_untracked().parse::<Uuid>() else { ecriture.manque("Choisissez la personne à qui ouvrir la demande."); return };
                                ecriture.lancer(async move {
                                    session::client().cg_ajouter_contributeur(demande, &AjouterContributeurBody { user_id }).await?;
                                    qui.set(String::new());
                                    Ok("Demande ouverte à cette personne.".to_string())
                                })
                            })>"Ajouter"</Bouton>
                        })}
                        <h3>"Lignes et auteurs"</h3>
                        <ul class="voy-liste voy-liste--simple">
                            {p.lignes.into_iter().map(|l| {
                                let ligne = l.ligne_id;
                                view! {
                                    <li class="voy-ligne">
                                        <span>{format!("{}. {} ({})", l.ordre, l.designation, l.nom)}</span>
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().cg_retirer_ligne_partagee(demande, ligne).await?;
                                                Ok("Ligne retirée.".to_string())
                                            })
                                        })>"Retirer"</Bouton>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {move || (!choisie.get().is_empty()).then(|| view! {
                <h3>"Ajouter un article"</h3>
                <ChampTexte id="cpl-des" libelle="Désignation" valeur=designation/>
                <ChampTexte id="cpl-qte" libelle="Quantité" valeur=quantite inputmode="numeric"/>
                <ChampTexte id="cpl-pu" libelle="Prix unitaire HT (€)" valeur=prix inputmode="decimal"/>
                <ChampTexte id="cpl-cpt" libelle="Compte d'imputation (vaut aussi pour l'import)" valeur=compte/>
                {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Some(id) = id_choisi() else { ecriture.manque("Choisissez d'abord une demande en préparation."); return };
                    let q = quantite.get_untracked().trim().parse::<i32>();
                    let pu = centimes_depuis_saisie(&prix.get_untracked());
                    let (Ok(q), Ok(pu)) = (q, pu) else {
                        erreur.set(Some("Quantité et prix attendus.".to_string()));
                        return;
                    };
                    erreur.set(None);
                    let b = AjouterLigneDemandeBody { ligne: LigneDemandeBody {
                        designation: texte_ou_rien(designation.get_untracked()),
                        quantite: q,
                        pu_ht_centimes: Some(pu),
                        compte_numero: texte_ou_rien(compte.get_untracked()),
                        ..Default::default()
                    } };
                    ecriture.lancer(async move {
                        session::client().cg_ajouter_ligne_partagee(id, &b).await?;
                        designation.set(String::new());
                        Ok("Article ajouté.".to_string())
                    })
                })>"Ajouter l'article"</Bouton>
                <h3>"Coller un panier ou un devis"</h3>
                <ZoneTexte id="cpl-devis" libelle="Une ligne par article : désignation ; quantité ; prix unitaire ; taux de TVA (facultatif)" valeur=devis/>
                <label class="ui-case"><input type="checkbox" prop:checked=move || ttc.get() on:change=move |e| ttc.set(event_target_checked(&e))/>" Les prix collés sont TTC"</label>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| importer(true))>"Vérifier"</Bouton>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| importer(false))>"Ajouter ces lignes"</Bouton>
                <ul>{move || rejets.get().into_iter().map(|r| view! { <li class="champ-erreur">{r}</li> }).collect_view()}</ul>
            })}
        </section>
    }
}

// ───────────────────────── CG5 ─────────────────────────

#[component]
fn CategoriesEtDoublons() -> impl IntoView {
    let categories = LocalResource::new(|| async { session::client().cg_categories_achat().await });
    let doublons =
        LocalResource::new(|| async { session::client().cg_fournisseurs_doublons().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| categories.refetch()));
    view! {
        <section aria-labelledby="cpl-categories">
            <h2 id="cpl-categories" class="vs-section-titre">"Catégories d'achat"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                ecriture.lancer(async move {
                    let l = session::client().cg_initialiser_categories_achat().await?;
                    Ok(format!("{} catégorie(s) disponible(s).", l.len()))
                })
            })>"Poser les catégories habituelles"</Bouton>
            {move || match categories.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des catégories…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| categories.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| {
                            let (id, actif) = (c.id, c.actif);
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} ({}){}", c.libelle, c.compte_numero, if actif { "" } else { ", désactivée" })}</span>
                                    {actif.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().cg_desactiver_categorie_achat(id).await?;
                                                Ok("Catégorie désactivée.".to_string())
                                            })
                                        })>"Désactiver"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Fournisseurs peut-être en double"</h3>
            {move || match doublons.get() {
                None => view! { <Squelette lignes=2 libelle="Recherche des doublons…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| doublons.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun doublon" message="Aucune fiche ne ressemble à une autre."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|(x, y)| view! {
                            <li class="voy-ligne">{format!("{} {} et {} {} : {}", x.numero, x.raison_sociale, y.numero, y.raison_sociale, libelle_critere(&x.critere))}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn ControlesFournisseurs() -> impl IntoView {
    let collisions = LocalResource::new(|| async { session::client().cg_collisions_iban().await });
    let interets = LocalResource::new(|| async { session::client().cg_interets().await });
    let commandes =
        LocalResource::new(|| async { session::client().cg_commandes_signalees().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        collisions.refetch();
        interets.refetch();
        commandes.refetch();
    }));
    let motif = RwSignal::new(String::new());
    let nom = RwSignal::new(String::new());
    let qualite = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cpl-controles">
            <h2 id="cpl-controles" class="vs-section-titre">"Comptes bancaires et intérêts déclarés"</h2>
            <RetourEcriture ecriture=ecriture/>
            <h3>"Compte d'un fournisseur identique à celui d'un salarié ou d'une famille"</h3>
            <ChampTexte id="cpl-motif" libelle="Motif de la levée" valeur=motif/>
            {move || match collisions.get() {
                None => view! { <Squelette lignes=2 libelle="Contrôle des comptes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| collisions.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à signaler" message="Aucun compte commun."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| {
                            let (id, levee) = (c.fournisseur_id, c.etat == "levee");
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} {} ({}) : {}", c.numero, c.raison_sociale, c.categories.join(", "), libelle_collision(&c.etat))}</span>
                                    {(!levee).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            let b = LeverCollisionBody { motif: motif.get_untracked() };
                                            ecriture.lancer(async move {
                                                session::client().cg_lever_collision(id, &b).await?;
                                                Ok("Levée enregistrée.".to_string())
                                            })
                                        })>"Proposer ou confirmer la levée"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <h3>"Déclarations d'intérêts"</h3>
            <ChampTexte id="cpl-fin" libelle="Date de fin (pour clore une déclaration)" valeur=fin genre="date"/>
            {move || match interets.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des déclarations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| interets.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|i| {
                            let (id, ouverte) = (i.id, i.fin.is_none());
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} ({}) : {} ; {} ; depuis le {}{}", i.declarant_nom, i.qualite, i.nature,
                                        i.fournisseur.unwrap_or_else(|| "sans fournisseur".to_string()), date_fr(i.debut),
                                        i.fin.map(|f| format!(" jusqu'au {}", date_fr(f))).unwrap_or_default())}</span>
                                    {ouverte.then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            match lire_date(&fin.get_untracked()) {
                                                Err(m) => erreur.set(Some(m)),
                                                Ok(d) => ecriture.lancer(async move {
                                                    session::client().cg_clore_interet(id, &ClorerInteretBody { fin: d }).await?;
                                                    Ok("Déclaration close.".to_string())
                                                }),
                                            }
                                        })>"Clore"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cpl-nom" libelle="Déclarant" valeur=nom/>
            <ChampTexte id="cpl-qualite" libelle="Qualité (administrateur, direction…)" valeur=qualite/>
            <ChampTexte id="cpl-nature" libelle="Nature du lien" valeur=nature/>
            <ChampTexte id="cpl-debut" libelle="Depuis le" valeur=debut genre="date"/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match lire_date(&debut.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(d) => {
                        erreur.set(None);
                        let b = DeclarerInteretBody {
                            declarant_nom: nom.get_untracked(),
                            qualite: qualite.get_untracked(),
                            fournisseur_id: None,
                            nature: nature.get_untracked(),
                            debut: d,
                        };
                        ecriture.lancer(async move {
                            session::client().cg_declarer_interet(&b).await?;
                            nom.set(String::new());
                            nature.set(String::new());
                            Ok("Déclaration enregistrée.".to_string())
                        })
                    }
                }
            })>"Enregistrer la déclaration"</Bouton>
            <h3>"Commandes passées à un fournisseur déclaré"</h3>
            {move || match commandes.get() {
                Some(Ok(l)) if !l.is_empty() => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|c| view! {
                            <li class="voy-ligne">{format!("{} du {} : {} ({}, {})", c.commande_numero, date_fr(c.cree_le.date_naive()), c.fournisseur, c.declarant_nom, c.nature)}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
                _ => view! { <p class="texte-attenue">"Aucune commande à signaler."</p> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn AttestationIban() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().cg_ibans_a_attester().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let paye_le = RwSignal::new(String::new());
    let outil = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cpl-attest">
            <h2 id="cpl-attest" class="vs-section-titre">"Reprise attestée des comptes déjà payés"</h2>
            <p class="texte-attenue">"Pour un compte déjà payé avec l'ancien outil : vous l'attestez à la place du contre-appel."</p>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="cpl-paye" libelle="Dernier paiement le" valeur=paye_le genre="date"/>
            <ChampTexte id="cpl-outil" libelle="Outil d'origine" valeur=outil/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des comptes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à reprendre" message="Aucun compte en attente ne peut être attesté."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|i| {
                            let banque = i.banque_id;
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{} {} : {}", i.fournisseur_numero, i.raison_sociale, i.iban_masque)}</span>
                                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        match lire_date(&paye_le.get_untracked()) {
                                            Err(m) => erreur.set(Some(m)),
                                            Ok(d) => {
                                                erreur.set(None);
                                                let b = AttesterIbanBody { dernier_paiement_le: d, outil_origine: outil.get_untracked() };
                                                ecriture.lancer(async move {
                                                    session::client().cg_attester_iban(banque, &b).await?;
                                                    Ok("Compte repris.".to_string())
                                                })
                                            }
                                        }
                                    })>"Attester"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Suppleance() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().cg_suppleance().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    let choix = RwSignal::new(String::new());
    view! {
        <section aria-labelledby="cpl-suppleance">
            <h2 id="cpl-suppleance" class="vs-section-titre">"Suppléance des valideurs de paiement"</h2>
            <p class="texte-attenue">"Sans décision dans le délai réglé, la personne suivante de la chaîne est sollicitée."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la chaîne…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(s)) => {
                    let ids: Vec<Uuid> = s.chaine.iter().map(|p| p.user_id).collect();
                    let mut options = vec![(String::new(), "Choisir une personne".to_string())];
                    options.extend(s.possibles.iter().filter(|p| !ids.contains(&p.user_id)).map(|p| (p.user_id.to_string(), p.nom.clone())));
                    let pour_ajout = ids.clone();
                    view! {
                        {s.moins_de_deux.then(|| view! { <p class="champ-erreur" role="alert">"Moins de deux personnes peuvent valider : la double validation est impossible."</p> })}
                        <ol>{s.chaine.into_iter().map(|p| view! { <li>{p.nom}</li> }).collect_view()}</ol>
                        <Selection id="cpl-suppleant" libelle="Ajouter à la suite" valeur=choix options=options/>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            let Ok(nouveau) = choix.get_untracked().parse::<Uuid>() else { ecriture.manque("Choisissez le suppléant à ajouter."); return };
                            let mut user_ids = pour_ajout.clone();
                            user_ids.push(nouveau);
                            ecriture.lancer(async move {
                                session::client().cg_definir_suppleance(&DefinirSuppleanceBody { user_ids }).await?;
                                choix.set(String::new());
                                Ok("Chaîne enregistrée.".to_string())
                            })
                        })>"Ajouter"</Bouton>
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cg_definir_suppleance(&DefinirSuppleanceBody { user_ids: Vec::new() }).await?;
                                Ok("Chaîne vidée.".to_string())
                            })
                        })>"Vider la chaîne"</Bouton>
                    }.into_any()
                }
            }}
        </section>
    }
}

// ───────────────────────── CG7 ─────────────────────────

#[component]
fn ReglagePaiements() -> impl IntoView {
    let moteur = use_droits_moteur();
    let reglage = LocalResource::new(|| async { session::client().cg_paiement_reglage().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| reglage.refetch()));
    let envoyer = move |b: ModifierPaiementReglageBody| {
        ecriture.lancer(async move {
            session::client().cg_modifier_paiement_reglage(&b).await?;
            Ok("Réglage enregistré.".to_string())
        });
    };
    let delai = RwSignal::new(String::new());
    view! {
        <section aria-labelledby="cpl-reglage">
            <h2 id="cpl-reglage" class="vs-section-titre">"Réglages des paiements"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match reglage.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| reglage.refetch())/> }.into_any(),
                Some(Ok(r)) => {
                    let modifiable = moteur.get().a("comptabilite.parametrer");
                    delai.set(r.delai_suppleance_heures.to_string());
                    view! {
                        <label class="ui-case"><input type="checkbox" prop:checked=r.structure_reduite disabled=!modifiable on:change=move |e| {
                            envoyer(ModifierPaiementReglageBody { structure_reduite: Some(event_target_checked(&e)), ..Default::default() })
                        }/>" Structure réduite : un seul valideur, revue du mois signée après coup"</label>
                        <label class="ui-case"><input type="checkbox" prop:checked=r.avis_paiement disabled=!modifiable on:change=move |e| {
                            envoyer(ModifierPaiementReglageBody { avis_paiement: Some(event_target_checked(&e)), ..Default::default() })
                        }/>" Prévenir le fournisseur par courriel à la remise du lot"</label>
                        {modifiable.then(|| view! {
                            <ChampTexte id="cpl-delai" libelle="Délai avant de solliciter un suppléant (heures)" valeur=delai inputmode="numeric"/>
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                let Ok(h) = delai.get_untracked().trim().parse::<i32>() else { ecriture.manque("Indiquez le délai en heures (un nombre entier)."); return };
                                envoyer(ModifierPaiementReglageBody { delai_suppleance_heures: Some(h), ..Default::default() })
                            })>"Enregistrer le délai"</Bouton>
                        })}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn RevueDuMois() -> impl IntoView {
    let moteur = use_droits_moteur();
    let mois = RwSignal::new(String::new());
    let mot_de_passe = RwSignal::new(String::new());
    let observations = RwSignal::new(String::new());
    let revue = LocalResource::new(move || {
        let m = premier_du_mois(&mois.get()).ok();
        async move {
            match m {
                Some(m) => session::client()
                    .cg_revue_mensuelle(&m.to_string())
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| revue.refetch()));
    view! {
        <section aria-labelledby="cpl-revue">
            <h2 id="cpl-revue" class="vs-section-titre">"Revue mensuelle des paiements"</h2>
            <RetourEcriture ecriture=ecriture/>
            <ChampTexte id="cpl-mois" libelle="Mois à revoir" valeur=mois genre="month"/>
            {move || match revue.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement de la revue…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| revue.refetch())/> }.into_any(),
                Some(Ok(None)) => ().into_any(),
                Some(Ok(Some(r))) => {
                    let jour = r.mois;
                    let signee = r.signee_le;
                    view! {
                        <p>{format!("{} lot(s), {}.", r.lots.len(), euros(r.total_centimes))}</p>
                        <ul class="voy-liste voy-liste--simple">
                            {r.lots.into_iter().map(|l| view! {
                                <li class="voy-ligne">{format!("{} du {} : {}, {}", l.numero, date_fr(l.remis_le.date_naive()), euros(l.total_centimes),
                                    if l.double_validation { "double validation" } else { "un seul valideur" })}</li>
                            }).collect_view()}
                        </ul>
                        {match signee {
                            Some(le) => view! { <p>{format!("Revue signée le {}. {}", date_fr(le.date_naive()), r.observations.unwrap_or_default())}</p> }.into_any(),
                            None => moteur.get().a("budget.voter").then(|| view! {
                                <ZoneTexte id="cpl-obs" libelle="Observations (facultatif)" valeur=observations/>
                                <ChampTexte id="cpl-mdp" libelle="Mot de passe actuel" valeur=mot_de_passe genre="password" autocomplete="current-password"/>
                                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                    let b = SignerRevueBody { mois: jour, mot_de_passe: mot_de_passe.get_untracked(), observations: texte_ou_rien(observations.get_untracked()) };
                                    mot_de_passe.set(String::new());
                                    ecriture.lancer(async move {
                                        session::client().cg_signer_revue(&b).await?;
                                        Ok("Revue signée.".to_string())
                                    })
                                })>"Signer la revue"</Bouton>
                            }).into_any(),
                        }}
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Devises() -> impl IntoView {
    let objets = LocalResource::new(|| async { session::client().cg_objets_devise().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| objets.refetch()));
    let choisi = RwSignal::new(String::new());
    let devise = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let source = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <section aria-labelledby="cpl-devises">
            <h2 id="cpl-devises" class="vs-section-titre">"Dépenses réglées en devise"</h2>
            <p class="texte-attenue">"La somme en euros est celle du relevé ; notez à côté le montant d'origine, le taux se calcule."</p>
            <RetourEcriture ecriture=ecriture/>
            {move || match objets.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des dépenses…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| objets.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir une dépense".to_string())];
                    options.extend(l.iter().map(|o| (format!("{}|{}", o.objet_type, o.objet_id),
                        format!("{} {} ({})", date_fr(o.jour), o.libelle, euros(o.montant_eur_centimes)))));
                    view! {
                        <Selection id="cpl-objet" libelle="Dépense" valeur=choisi options=options/>
                        <ul class="voy-liste voy-liste--simple">
                            {l.into_iter().filter_map(|o| Some((o.devise?, o.montant_origine_centimes?, o.libelle, o.montant_eur_centimes))).map(|(d, m, libelle, eur)| view! {
                                <li class="voy-ligne">{format!("{libelle} : {}.{:02} {d} pour {}", m / 100, m % 100, euros(eur))}</li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            <ChampTexte id="cpl-devise" libelle="Devise (code à trois lettres, par exemple CHF)" valeur=devise/>
            <ChampTexte id="cpl-montant" libelle="Montant dans cette devise" valeur=montant inputmode="decimal"/>
            <ChampTexte id="cpl-source" libelle="Justificatif du montant en euros (relevé de carte…)" valeur=source/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let choix = choisi.get_untracked();
                let objet = choix.split_once('|').and_then(|(t, i)| Some((t.to_string(), i.parse::<Uuid>().ok()?)));
                let Some((objet_type, objet_id)) = objet else { erreur.set(Some("Choisissez une dépense.".to_string())); return };
                match centimes_depuis_saisie(&montant.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(m) => {
                        erreur.set(None);
                        let b = SaisirDeviseBody { objet_type, objet_id, devise: devise.get_untracked(), montant_origine_centimes: m, source_taux: source.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().cg_saisir_devise(&b).await?;
                            Ok("Montant d'origine enregistré.".to_string())
                        })
                    }
                }
            })>"Enregistrer"</Bouton>
        </section>
    }
}

// ───────────────────────── CG11 ─────────────────────────

#[component]
fn Analytique() -> impl IntoView {
    let moteur = use_droits_moteur();
    let axes = LocalResource::new(|| async { session::client().cg_axes().await });
    let exercices = LocalResource::new(|| async { session::client().cg_exercices().await });
    let regles = LocalResource::new(|| async { session::client().cg_regles_analytiques().await });
    let exercice = RwSignal::new(String::new());
    let emploi = LocalResource::new(move || {
        let id = exercice.get().parse::<Uuid>().ok();
        async move {
            match id {
                Some(id) => session::client()
                    .cg_emploi_contributions(id)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| regles.refetch()));
    let section = RwSignal::new(String::new());
    let prefixe = RwSignal::new(String::new());
    let categorie = RwSignal::new(String::new());
    let unite = RwSignal::new("repas".to_string());
    let quantite = RwSignal::new(String::new());
    view! {
        <section aria-labelledby="cpl-analytique">
            <h2 id="cpl-analytique" class="vs-section-titre">"Analytique : répartition, unités d'œuvre, emploi des contributions"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match exercices.get() {
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir un exercice".to_string())];
                    options.extend(l.iter().map(|x| (x.id.to_string(), format!("Du {} au {}", date_fr(x.du), date_fr(x.au)))));
                    view! { <Selection id="cpl-exercice" libelle="Exercice" valeur=exercice options=options/> }.into_any()
                }
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| exercices.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement des exercices…"/> }.into_any(),
            }}
            {move || match axes.get() {
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir une section".to_string())];
                    for axe in &l {
                        options.extend(axe.sections.iter().filter(|s| s.actif).map(|s| (s.id.to_string(), format!("{} : {}", axe.libelle, s.libelle))));
                    }
                    view! { <Selection id="cpl-section" libelle="Section" valeur=section options=options/> }.into_any()
                }
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| axes.refetch())/> }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement des sections…"/> }.into_any(),
            }}
            <h3>"Répartition automatique à la validation"</h3>
            {move || match regles.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des règles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regles.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().filter(|r| r.actif).map(|r| {
                            let id = r.id;
                            let quoi = r.compte_prefixe.map(|c| format!("Comptes {c}")).or(r.categorie_article.map(|c| format!("Articles « {c} »"))).unwrap_or_default();
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("{quoi} vers {}", r.section_libelle)}</span>
                                    {moteur.get().a("comptabilite.parametrer").then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().cg_desactiver_regle_analytique(id).await?;
                                                Ok("Règle retirée.".to_string())
                                            })
                                        })>"Retirer"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || moteur.get().a("comptabilite.parametrer").then(|| view! {
                <ChampTexte id="cpl-prefixe" libelle="Début de compte (ou)" valeur=prefixe inputmode="numeric"/>
                <ChampTexte id="cpl-categorie" libelle="Nature d'article (code)" valeur=categorie/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(section_id) = section.get_untracked().parse::<Uuid>() else { ecriture.manque("Choisissez d'abord une section."); return };
                    let b = CreerRegleAnalytiqueBody {
                        compte_prefixe: texte_ou_rien(prefixe.get_untracked()),
                        categorie_article: texte_ou_rien(categorie.get_untracked()),
                        section_id,
                    };
                    ecriture.lancer(async move {
                        session::client().cg_creer_regle_analytique(&b).await?;
                        prefixe.set(String::new());
                        categorie.set(String::new());
                        Ok("Règle enregistrée.".to_string())
                    })
                })>"Ajouter la règle vers cette section"</Bouton>
                <h3>"Unités d'œuvre de la section pour l'exercice"</h3>
                <Selection id="cpl-unite" libelle="Unité" valeur=unite options={UNITES.iter().map(|(c, l)| (c.to_string(), l.to_string())).collect::<Vec<_>>()}/>
                <ChampTexte id="cpl-quantite" libelle="Quantité" valeur=quantite inputmode="numeric"/>
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let (Ok(ex), Ok(section_id), Ok(q)) = (
                        exercice.get_untracked().parse::<Uuid>(),
                        section.get_untracked().parse::<Uuid>(),
                        quantite.get_untracked().trim().parse::<i64>(),
                    ) else { ecriture.manque("Choisissez l'exercice et la section, puis indiquez une quantité entière."); return };
                    let b = SaisirUniteBody { section_id, code: unite.get_untracked(), quantite: q };
                    ecriture.lancer(async move {
                        session::client().cg_saisir_unite(ex, &b).await?;
                        Ok("Quantité enregistrée : le coût de revient se calcule avec.".to_string())
                    })
                })>"Enregistrer la quantité"</Bouton>
            })}
            <h3>"Emploi des contributions des familles"</h3>
            {move || match emploi.get() {
                None => view! { <Squelette lignes=2 libelle="Calcul…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| emploi.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez un exercice."</p> }.into_any(),
                Some(Ok(Some(e))) => view! {
                    <h4>{format!("Produits : {}", euros(e.total_produits_centimes))}</h4>
                    <ul>{e.produits.into_iter().map(|m| view! { <li>{format!("{} : {}", m.categorie, euros(m.montant_centimes))}</li> }).collect_view()}</ul>
                    <h4>{format!("Charges par activité : {}", euros(e.total_charges_centimes))}</h4>
                    <ul>{e.charges.into_iter().map(|m| view! { <li>{format!("{} : {}", m.categorie, euros(m.montant_centimes))}</li> }).collect_view()}</ul>
                }.into_any(),
            }}
        </section>
    }
}

// ───────────────────────── CG16b ─────────────────────────

#[component]
fn DossierProcedures() -> impl IntoView {
    let moteur = use_droits_moteur();
    let exercices = LocalResource::new(|| async { session::client().cg_exercices().await });
    let dossiers =
        LocalResource::new(|| async { session::client().cg_dossiers_procedures().await });
    let choisi = RwSignal::new(None::<Uuid>);
    let exercice = RwSignal::new(String::new());
    let contenu = LocalResource::new(move || {
        let id = choisi.get();
        async move {
            match id {
                Some(id) => session::client().cg_dossier_procedures(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| dossiers.refetch()));
    view! {
        <section aria-labelledby="cpl-dossier">
            <h2 id="cpl-dossier" class="vs-section-titre">"Dossier des procédures et de l'organisation comptable"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || moteur.get().a("comptabilite.valider").then(|| view! {
                {move || match exercices.get() {
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "Choisir un exercice".to_string())];
                        options.extend(l.iter().map(|x| (x.id.to_string(), format!("Du {} au {}", date_fr(x.du), date_fr(x.au)))));
                        view! { <Selection id="cpl-dos-ex" libelle="Exercice à décrire" valeur=exercice options=options/> }.into_any()
                    }
                    _ => ().into_any(),
                }}
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(id) = exercice.get_untracked().parse::<Uuid>() else { ecriture.manque("Choisissez l'exercice à décrire."); return };
                    ecriture.lancer(async move {
                        let d = session::client().cg_generer_dossier_procedures(id).await?;
                        Ok(format!("Version {} générée.", d.version))
                    })
                })>"Générer une version"</Bouton>
            })}
            {move || match dossiers.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des versions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossiers.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune version" message="Le dossier n'a pas encore été généré."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|d| {
                            let id = d.id;
                            view! {
                                <li class="voy-ligne">
                                    <span>{format!("Version {} du {}", d.version, date_fr(d.cree_le.date_naive()))}</span>
                                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| choisi.set(Some(id)))>"Lire"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || match contenu.get() {
                Some(Ok(Some(c))) => view! {
                    <p class="texte-attenue">{format!("Empreinte : {}", c.dossier.empreinte)}</p>
                    <pre>{c.contenu}</pre>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| contenu.refetch())/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
    }
}
