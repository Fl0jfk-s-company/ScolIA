//! Payeurs d'un élève : `/web/payeurs` (`facturation.lire` ou `facturation.engagements`). Qui paie quoi, en quelle
//! part, depuis quand ; proposition d'une nouvelle répartition (effective avec une pièce de répartition, sinon en
//! attente de l'acceptation des payeurs désignés) ; décision sur les conséquences pour les pièces déjà émises
//! (avoir proposé au payeur sortant, reste dû au payeur entrant : brouillons à émettre ensuite, jamais émis ici).
//! La somme des parts, la pièce exigée, les comptes liés à l'élève et les droits sont décidés par le serveur.

use ent_web_api::finances_comptes_types::{CompteDto, DesignationEnAttenteDto, PayeursDto};
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection,
    Squelette, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    euros, grouper, libelle_categorie, libelle_origine, libelle_sens, libelle_statut_consequence,
    phrase_designation, phrase_mois, pourcentage, valider_designation, valider_piece,
    valider_refus, valider_transfert, Brouillon, GroupeConsequences, LigneBrouillon, CATEGORIES,
    NATURES_PIECE,
};
use super::qui_paie::{ComptesIncomplets, QuiPaie, RegleFratrie};
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_PAYEURS: &str = "/web/payeurs";

/// Emplacements de payeurs du formulaire : deux principaux et deux suivants suffisent à une famille recomposée.
const EMPLACEMENTS: usize = 4;

#[component]
pub fn PagePayeurs() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Payeurs d'un élève"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Payeurs d'un élève".to_string()
            sous_titre="Qui paie quoi, en quelle part, et les conséquences d'un changement de payeur.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => {
                view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any()
            }
            Some(Ok(_)) => view! { <Contenu/> }.into_any(),
        }}
    }
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let categorie = RwSignal::new("toutes".to_string());
    let date = RwSignal::new(String::new());
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let options: Vec<(String, String)> = CATEGORIES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ComptesIncomplets/>
        <RegleFratrie ecriture=ecriture version=version/>
        <section class="fgc-section" aria-labelledby="fgp-eleve">
            <h2 id="fgp-eleve" class="vs-section-titre">"Élève"</h2>
            <RechercheEleve id="fgp-recherche" libelle="Élève (nom ou prénom)" action="Voir les payeurs de"
                on_choisir=Callback::new(move |(id, nom): (Uuid, String)| eleve.set(Some((id, nom))))/>
            {move || eleve.get().map(|(_, nom)| view! { <h3 class="fgc-titre">{nom}</h3> })}
        </section>
        {move || eleve.get().map(|(id, _)| {
            let options = options.clone();
            view! {
                <QuiPaie eleve=id ecriture=ecriture version=version/>
                <section class="fgc-section" aria-labelledby="fgp-repartition">
                    <h2 id="fgp-repartition" class="vs-section-titre">"Répartition en vigueur"</h2>
                    <div class="fgc-filtres">
                        <Selection id="fgp-categorie" libelle="Catégorie" valeur=categorie options=options/>
                        <ChampTexte id="fgp-date" libelle="À la date du (facultatif)" valeur=date genre="date"
                            aide="Aujourd'hui par défaut."/>
                    </div>
                    <Repartition eleve=id categorie=categorie date=date version=version/>
                </section>
                {move || {
                    let m = moteur.get();
                    (m.a_etablissement("facturation.engagements") || m.peut_gerer_facturation())
                        .then(|| view! {
                            <Designation eleve=id ecriture=ecriture/>
                            <EnAttente eleve=id ecriture=ecriture version=version/>
                            <TransfertMajeur eleve=id ecriture=ecriture/>
                        })
                }}
                <Consequences eleve=id ecriture=ecriture version=version/>
            }
        })}
    }
}

#[component]
fn Repartition(
    eleve: Uuid,
    categorie: RwSignal<String>,
    date: RwSignal<String>,
    version: RwSignal<u32>,
) -> impl IntoView {
    let ressource = LocalResource::new(move || {
        let _ = version.get();
        let c = categorie.get();
        let d = chrono::NaiveDate::parse_from_str(date.get().trim(), "%Y-%m-%d").ok();
        async move { session::client().finances_payeurs(eleve, &c, d).await }
    });
    view! {
        {move || match ressource.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux payeurs de cet élève."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <TableauPayeurs p=p/> }.into_any(),
        }}
    }
}

#[component]
fn TableauPayeurs(p: PayeursDto) -> impl IntoView {
    let vide = p.parts.is_empty();
    view! {
        <p class="texte-attenue">
            {format!("{} au {} · {}", libelle_categorie(&p.categorie), p.date.format("%d/%m/%Y"), libelle_origine(&p.origine))}
        </p>
        {(!p.complet).then(|| view! {
            <Alerte niveau=Niveau::Avertissement titre="Cette catégorie n'est pas facturée : aucun payeur n'est désigné."/>
        })}
        {if vide {
            view! { <EtatVide titre="Aucun payeur" message="Aucun payeur n'est enregistré pour cette catégorie à cette date."/> }.into_any()
        } else {
            view! {
                <table class="fgc-tableau">
                    <caption class="sr-only">"Payeurs de l'élève"</caption>
                    <thead><tr>
                        <th scope="col">"Payeur"</th><th scope="col">"Rang"</th><th scope="col">"Part"</th>
                    </tr></thead>
                    <tbody>
                        {p.parts.into_iter().map(|x| view! {
                            <tr>
                                <td>{x.libelle}</td>
                                <td>{if x.rang == 1 { "Principal" } else { "Suivant" }}</td>
                                <td>{pourcentage(x.part_bps)}</td>
                            </tr>
                        }).collect_view()}
                    </tbody>
                </table>
            }.into_any()
        }}
    }
}

// ── Proposer une répartition ───────────────────────────────────────────────────────────────────

#[component]
fn Designation(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let comptes = LocalResource::new(|| async { session::client().finances_comptes().await });
    view! {
        <section class="fgc-section" aria-labelledby="fgp-designer">
            <h2 id="fgp-designer" class="vs-section-titre">"Proposer une nouvelle répartition"</h2>
            <p class="texte-attenue">
                "Avec une pièce de répartition, elle s'applique tout de suite. Sans pièce, elle attend l'acceptation de chaque payeur désigné : rien ne change d'ici là. Les pièces déjà émises ne sont jamais modifiées sans votre décision ci-dessous."
            </p>
            {move || match comptes.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <Alerte niveau=Niveau::Info titre="Vous ne pouvez pas proposer de répartition."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| comptes.refetch())/> }.into_any(),
                Some(Ok(c)) => view! { <FormulaireDesignation eleve=eleve comptes=c ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

fn options_comptes(comptes: &[CompteDto]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = comptes
        .iter()
        .filter(|c| c.etat == "actif")
        .map(|c| {
            let suite = if c.a_verifier { " (à vérifier)" } else { "" };
            (
                c.id.to_string(),
                format!("{}{suite}", c.libelle_facturation),
            )
        })
        .collect();
    v.sort_by(|a, b| a.1.cmp(&b.1));
    std::iter::once((String::new(), "—".to_string()))
        .chain(v)
        .collect()
}

#[component]
fn FormulaireDesignation(
    eleve: Uuid,
    comptes: Vec<CompteDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let categorie = RwSignal::new("toutes".to_string());
    let date_effet = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let emplacements: Vec<(RwSignal<String>, RwSignal<String>, RwSignal<String>)> = (0
        ..EMPLACEMENTS)
        .map(|i| {
            (
                RwSignal::new(String::new()),
                RwSignal::new(String::new()),
                RwSignal::new(if i < 2 { "1" } else { "2" }.to_string()),
            )
        })
        .collect();
    let emplacements = StoredValue::new(emplacements);
    let options_c = options_comptes(&comptes);
    let options_cat: Vec<(String, String)> = CATEGORIES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let options_nature: Vec<(String, String)> =
        std::iter::once((String::new(), "Aucune pièce".to_string()))
            .chain(
                NATURES_PIECE
                    .iter()
                    .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
            )
            .collect();
    let options_rang = vec![
        ("1".to_string(), "Principal".to_string()),
        ("2".to_string(), "Suivant".to_string()),
    ];
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let b = Brouillon {
            categorie: categorie.get_untracked(),
            lignes: emplacements
                .get_value()
                .iter()
                .map(|(c, p, r)| LigneBrouillon {
                    compte: c.get_untracked(),
                    part: p.get_untracked(),
                    rang: r.get_untracked(),
                })
                .collect(),
            date_effet: date_effet.get_untracked(),
            nature_piece: nature.get_untracked(),
            reference_piece: reference.get_untracked(),
            motif: motif.get_untracked(),
        };
        match valider_designation(&b) {
            Err(m) => erreur.set(Some(m)),
            Ok(saisie) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let r = session::client()
                        .finances_designer_payeurs(eleve, &saisie)
                        .await?;
                    Ok(phrase_designation(&r.statut, r.consequences_proposees))
                });
            }
        }
    };
    view! {
        <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
            <Selection id="fgd-categorie" libelle="Catégorie concernée" valeur=categorie options=options_cat requis=true/>
            {emplacements.get_value().into_iter().enumerate().map(|(i, (c, p, r))| {
                let n = i + 1;
                view! {
                    <fieldset class="fgc-emplacement">
                        <legend class="ui-champ__libelle">{format!("Payeur {n}")}</legend>
                        <Selection id=format!("fgd-compte-{n}") libelle="Compte payeur" valeur=c options=options_c.clone()/>
                        <ChampTexte id=format!("fgd-part-{n}") libelle="Part (%)" valeur=p inputmode="decimal"
                            aide="Par exemple 50 ou 33,33."/>
                        <Selection id=format!("fgd-rang-{n}") libelle="Rang" valeur=r options=options_rang.clone()
                            aide="Le principal paie en premier ; le suivant prend le relais s'il y en a un."/>
                    </fieldset>
                }
            }).collect_view()}
            <ChampTexte id="fgd-date" libelle="Date d'effet" valeur=date_effet genre="date" requis=true/>
            <Selection id="fgd-nature" libelle="Pièce de répartition" valeur=nature options=options_nature
                aide="Jugement, convention homologuée ou accord des deux. Le document d'un jugement se joint depuis le dossier."/>
            <ChampTexte id="fgd-reference" libelle="Référence de la pièce" valeur=reference/>
            <ChampTexte id="fgd-motif" libelle="Motif (facultatif)" valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
            <div class="fgc-actions">
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Proposer la répartition"</Bouton>
            </div>
        </form>
    }
}

// ── Répartitions en attente et élève majeur ────────────────────────────────────────────────────

#[component]
fn EnAttente(eleve: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let ressource = LocalResource::new(move || {
        let _ = version.get();
        async move {
            session::client()
                .finances_designations_en_attente(eleve)
                .await
        }
    });
    view! {
        {move || match ressource.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <section class="fgc-section" aria-labelledby="fgp-attente">
                    <h2 id="fgp-attente" class="vs-section-titre">"Répartitions en attente"</h2>
                    {l.into_iter().map(|d| view! { <JoindrePiece d=d ecriture=ecriture/> }).collect_view()}
                </section>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/> }.into_any(),
            _ => ().into_any(),
        }}
    }
}

#[component]
fn JoindrePiece(d: DesignationEnAttenteDto, ecriture: Ecriture) -> impl IntoView {
    let groupe = d.groupe_id;
    let nature = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = std::iter::once((String::new(), "—".to_string()))
        .chain(
            NATURES_PIECE
                .iter()
                .map(|(c, l)| ((*c).to_string(), (*l).to_string())),
        )
        .collect();
    let titre = format!(
        "{} à partir du {}",
        libelle_categorie(&d.categorie),
        d.date_effet.format("%d/%m/%Y")
    );
    let parts = d
        .parts
        .iter()
        .map(|p| format!("{} : {}", p.libelle, pourcentage(p.part_bps)))
        .collect::<Vec<_>>()
        .join(", ");
    let attente = format!("Acceptations attendues : {}", d.acceptations_attendues);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_piece(&nature.get_untracked(), &reference.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(piece) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let r = session::client()
                        .finances_joindre_piece_designation(groupe, &piece)
                        .await?;
                    Ok(phrase_designation(&r.statut, r.consequences_proposees))
                });
            }
        }
    };
    view! {
        <article class="fgc-groupe" aria-label=titre.clone()>
            <h3 class="fgc-titre">{titre.clone()}</h3>
            <p>{parts}</p>
            <p class="texte-attenue">{attente}</p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id=format!("fgc-nature-{groupe}") libelle="Pièce de répartition" valeur=nature options=options/>
                <ChampTexte id=format!("fgc-ref-{groupe}") libelle="Référence de la pièce" valeur=reference/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Joindre la pièce"</Bouton>
                </div>
            </form>
        </article>
    }
}

#[component]
fn TransfertMajeur(eleve: Uuid, ecriture: Ecriture) -> impl IntoView {
    let categorie = RwSignal::new("toutes".to_string());
    let date_effet = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = CATEGORIES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_transfert(
            &categorie.get_untracked(),
            &date_effet.get_untracked(),
            &motif.get_untracked(),
        ) {
            Err(m) => erreur.set(Some(m)),
            Ok(saisie) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let r = session::client()
                        .finances_transferer_payeur_majeur(eleve, &saisie)
                        .await?;
                    Ok(phrase_designation(&r.statut, r.consequences_proposees))
                });
            }
        }
    };
    view! {
        <section class="fgc-section" aria-labelledby="fgp-majeur">
            <h2 id="fgp-majeur" class="vs-section-titre">"Transférer le paiement à l'élève majeur"</h2>
            <p class="texte-attenue">
                "À sa demande. L'élève doit accepter depuis son espace ; ce qui est antérieur à la date d'effet reste aux parents."
            </p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="fgm-categorie" libelle="Ce qui passe à l'élève" valeur=categorie options=options/>
                <ChampTexte id="fgm-date" libelle="Date d'effet" valeur=date_effet genre="date" requis=true/>
                <ChampTexte id="fgm-motif" libelle="Motif (facultatif)" valeur=motif/>
                {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Proposer le transfert"</Bouton>
                </div>
            </form>
        </section>
    }
}

// ── Conséquences ───────────────────────────────────────────────────────────────────────────────

#[component]
fn Consequences(eleve: Uuid, ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let ressource = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().finances_consequences(Some(eleve)).await }
    });
    view! {
        <section class="fgc-section" aria-labelledby="fgp-conseq">
            <h2 id="fgp-conseq" class="vs-section-titre">"Conséquences sur les pièces déjà émises"</h2>
            {move || match ressource.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => view! {
                    <Alerte niveau=Niveau::Info titre="Vous n'avez pas accès aux conséquences des changements de payeur."/>
                }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucune conséquence" message="Aucun changement de payeur n'a touché de pièce déjà émise pour cet élève."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <div class="fgc-groupes">
                        {grouper(l).into_iter().map(|g| view! { <Groupe g=g ecriture=ecriture/> }).collect_view()}
                    </div>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Groupe(g: GroupeConsequences, ecriture: Ecriture) -> impl IntoView {
    let groupe = g.groupe;
    let ouvert = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let appliquer = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session::client()
                .finances_decider_consequences(groupe, true, None)
                .await?;
            Ok(format!(
                "Conséquences appliquées : {} avoir(s) et {} pièce(s) en brouillon à émettre.",
                r.avoirs_brouillons.len(),
                r.factures_brouillons.len()
            ))
        });
    });
    let refuser = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match valider_refus(&motif.get_untracked()) {
            Err(m) => erreur.set(Some(m)),
            Ok(m) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client()
                        .finances_decider_consequences(groupe, false, Some(&m))
                        .await?;
                    Ok("Conséquences refusées : aucune pièce n'est modifiée.".to_string())
                });
            }
        }
    };
    let titre = format!(
        "{} à partir du {}",
        libelle_categorie(&g.categorie),
        g.date_effet.format("%d/%m/%Y")
    );
    let resume = format!(
        "Avoirs proposés : {} · À refacturer : {}",
        euros(g.credit_centimes),
        euros(g.debit_centimes)
    );
    let a_decider = g.a_decider;
    view! {
        <article class="fgc-groupe" aria-label=titre.clone()>
            <h3 class="fgc-titre">{titre.clone()}</h3>
            <p class="texte-attenue">{resume}</p>
            <ul class="fgc-liste">
                {g.lignes.into_iter().map(|l| {
                    let mois = phrase_mois(&l);
                    view! {
                        <li class="fgc-ligne">
                            <span>{libelle_sens(&l.sens)}</span>
                            <span>{euros(l.montant_centimes)}</span>
                            <span class="texte-attenue">{mois}</span>
                            <Badge libelle=libelle_statut_consequence(&l.statut)
                                ton=if l.statut == "proposee" { TonEtat::Avertissement } else { TonEtat::Neutre }/>
                        </li>
                    }
                }).collect_view()}
            </ul>
            {a_decider.then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire libelle_accessible=format!("Appliquer les conséquences : {titre}")
                        on_click=Callback::new(move |_| ouvert.set(true))>"Appliquer"</Bouton>
                </div>
                <form class="fgc-formulaire" on:submit=refuser novalidate=true>
                    <ChampTexte id=format!("fgc-motif-{groupe}") libelle="Motif du refus" valeur=motif/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Refuser"</Bouton>
                    </div>
                </form>
                <ConfirmationDetaillee
                    ouvert=ouvert
                    id=format!("fgc-appliquer-{groupe}")
                    titre="Appliquer les conséquences"
                    message="Des brouillons d'avoir et de pièces seront créés. Rien n'est émis : l'émission reste un geste séparé de la comptabilité."
                    libelle_confirmer="Appliquer"
                    on_confirmer=appliquer
                />
            })}
        </article>
    }
}
