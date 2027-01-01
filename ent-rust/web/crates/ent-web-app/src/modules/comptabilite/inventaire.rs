//! Fin d'exercice (socle 48, lot CG13a) : écritures d'inventaire, arrêté des comptes, écritures post-arrêté, livre d'inventaire et
//! réglages. L'écran n'ajoute aucune règle : montants proposés, droits, refus et sceau sont ceux du serveur.

use ent_types::comptabilite::{
    ArreterComptesBody, InventaireDto, LivreInventaireDto, PasserInventaireBody, PostArreteBody,
    PropositionFnpDto, ReglagesCloture,
};
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::modele::{composer_motif, composer_od, LigneSaisie};
use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn jour(s: &str, nom: &str) -> Result<chrono::NaiveDate, String> {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d")
        .map_err(|_| format!("{nom} : date obligatoire."))
}

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "fnp" => "Facture non parvenue",
        "avoir_a_recevoir" => "Avoir à recevoir",
        "cca" => "Charge constatée d'avance",
        "pca" => "Produit constaté d'avance",
        "charge_a_payer" => "Charge à payer",
        "produit_a_recevoir" => "Produit à recevoir",
        "provision" => "Provision",
        _ => "Écriture d'inventaire",
    }
}

/// Saisie manuelle d'une écriture d'inventaire ; la proposition « livraison sans facture » passe par `reprendre_proposition`.
pub struct SaisieInventaire<'a> {
    pub nature: &'a str,
    pub libelle: &'a str,
    pub compte: &'a str,
    pub contrepartie: &'a str,
    pub montant: &'a str,
    pub service_du: &'a str,
    pub service_au: &'a str,
    pub piece: &'a str,
}

pub fn composer_inventaire(s: &SaisieInventaire<'_>) -> Result<PasserInventaireBody, String> {
    let obligatoire = |v: &str, nom: &str| {
        let v = v.trim();
        if v.is_empty() {
            Err(format!("{nom} obligatoire."))
        } else {
            Ok(v.to_string())
        }
    };
    let avance = matches!(s.nature, "cca" | "pca");
    let (du, au) = (s.service_du.trim(), s.service_au.trim());
    let periode = if avance && !(du.is_empty() && au.is_empty()) {
        (
            Some(jour(du, "Début de la période couverte")?),
            Some(jour(au, "Fin de la période couverte")?),
        )
    } else {
        (None, None)
    };
    let contrepartie = s.contrepartie.trim();
    if contrepartie.is_empty()
        && matches!(
            s.nature,
            "charge_a_payer" | "provision" | "produit_a_recevoir"
        )
    {
        return Err("Compte de rattachement obligatoire pour cette nature.".into());
    }
    Ok(PasserInventaireBody {
        nature: s.nature.to_string(),
        commande_id: None,
        libelle: Some(obligatoire(s.libelle, "Libellé")?),
        compte_numero: Some(obligatoire(s.compte, "Compte de charge ou de produit")?),
        contrepartie_numero: (!contrepartie.is_empty()).then(|| contrepartie.to_string()),
        montant_centimes: Some(centimes_depuis_saisie(s.montant)?),
        service_du: periode.0,
        service_au: periode.1,
        piece_ref: Some(obligatoire(s.piece, "Pièce justificative")?),
    })
}

pub fn reprendre_proposition(p: &PropositionFnpDto) -> PasserInventaireBody {
    PasserInventaireBody {
        nature: "fnp".into(),
        commande_id: Some(p.commande_id),
        libelle: None,
        compte_numero: None,
        contrepartie_numero: None,
        montant_centimes: None,
        service_du: None,
        service_au: None,
        piece_ref: None,
    }
}

pub fn phrase_livre(l: &LivreInventaireDto) -> String {
    let etat = match l.conforme_au_sceau {
        Some(true) => "identique au livre scellé à la clôture",
        Some(false) => "différent du livre scellé à la clôture, prévenez l'administrateur",
        None => "provisoire, il sera scellé à la clôture",
    };
    format!(
        "Au {} : {} compte(s) de bilan, {etat}.",
        l.au.format("%d/%m/%Y"),
        l.soldes.len()
    )
}

#[component]
pub fn FinExercice(
    exercice: RwSignal<String>,
    rev: RwSignal<u32>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let inventaire = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_inventaire(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let livre = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_livre_inventaire(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    view! {
        {move || moteur.get().a("comptabilite.lire").then(|| view! {
            <section aria-labelledby="cg-inventaire">
                <h2 id="cg-inventaire" class="vs-section-titre">"Fin d'exercice : inventaire et arrêté des comptes"</h2>
                <p class="texte-attenue">"Rattachez à l'exercice ce qui lui appartient avant de le clore. Les écritures naissent en brouillard et se valident dans la liste des écritures."</p>
                {move || match inventaire.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement de l'inventaire…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| inventaire.refetch())/> }.into_any(),
                    Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez un exercice."</p> }.into_any(),
                    Some(Ok(Some(i))) => view! { <Inventaire i=i ecriture=ecriture/> }.into_any(),
                }}
                <h3>"Livre d'inventaire"</h3>
                {move || match livre.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement du livre d'inventaire…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| livre.refetch())/> }.into_any(),
                    Some(Ok(None)) => ().into_any(),
                    Some(Ok(Some(l))) => view! {
                        <p>{phrase_livre(&l)}</p>
                        <details>
                            <summary>"Voir les soldes"</summary>
                            <ul class="voy-liste voy-liste--simple">
                                {l.soldes.iter().map(|s| {
                                    let tiers = s.tiers_numero.as_deref().map(|t| format!(" ({t})")).unwrap_or_default();
                                    let sens = if s.solde_centimes >= 0 { "débiteur" } else { "créditeur" };
                                    view! { <li class="voy-ligne">{format!("{} {}{tiers} : {} {sens}", s.compte_numero, s.compte_libelle, euros(s.solde_centimes.abs()))}</li> }
                                }).collect_view()}
                            </ul>
                            <p class="texte-attenue">{format!("Empreinte : {}", l.empreinte)}</p>
                        </details>
                    }.into_any(),
                }}
            </section>
        })}
    }
}

#[component]
fn Inventaire(i: InventaireDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let exercice = i.exercice_id;
    let arrete = i.arrete.clone();
    let ouvert = arrete.is_none();
    let propositions = i.propositions_fnp;
    let lignes = i.lignes;
    let reglages = i.reglages;
    view! {
        {arrete.as_ref().map(|a| view! {
            <p><strong>{format!("Comptes arrêtés le {} par {}.", a.date_arrete.format("%d/%m/%Y"), a.organe)}</strong>
               {format!(" {} écriture(s) passée(s) depuis.", a.ecritures_apres)}</p>
        })}
        <h3>"Livraisons reçues sans facture"</h3>
        {if propositions.is_empty() {
            view! { <p class="texte-attenue">"Aucune livraison à rattacher."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {propositions.into_iter().map(|p| {
                        let texte = format!("Commande {} — {} : {} au compte {}", p.commande_numero, p.fournisseur, euros(p.montant_centimes), p.compte_numero);
                        let corps = reprendre_proposition(&p);
                        view! {
                            <li class="voy-ligne">
                                <span>{texte}</span>
                                {(ouvert && moteur.get_untracked().a("comptabilite.saisir")).then(|| view! {
                                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                        let corps = corps.clone();
                                        ecriture.lancer(async move {
                                            session::client().cg_passer_inventaire(exercice, &corps).await?;
                                            Ok("Facture non parvenue passée en brouillard.".to_string())
                                        })
                                    })>"Rattacher"</Bouton>
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        <h3>"Écritures d'inventaire passées"</h3>
        {if lignes.is_empty() {
            view! { <p class="texte-attenue">"Aucune."</p> }.into_any()
        } else {
            view! {
                <ul class="voy-liste voy-liste--simple">
                    {lignes.iter().map(|l| {
                        let etat = if l.etat == "validee" { "validée" } else { "en brouillard" };
                        let extourne = if l.extournee { ", extournée" } else { "" };
                        view! { <li class="voy-ligne">{format!("{} : {} — {} ({etat}{extourne})", libelle_nature(&l.nature), l.libelle, euros(l.montant_centimes))}</li> }
                    }).collect_view()}
                </ul>
            }.into_any()
        }}
        {(ouvert && moteur.get_untracked().a("comptabilite.saisir")).then(|| view! { <AjouterInventaire exercice=exercice ecriture=ecriture/> })}
        {(!ouvert && moteur.get_untracked().a("comptabilite.saisir")).then(|| view! { <PostArrete ecriture=ecriture/> })}
        {moteur.get_untracked().a("comptabilite.parametrer").then(|| view! {
            <Arrete exercice=exercice arrete=!ouvert ecriture=ecriture/>
            <Reglages reglages=reglages ecriture=ecriture/>
        })}
    }
}

#[component]
fn AjouterInventaire(exercice: Uuid, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("cca".to_string());
    let libelle = RwSignal::new(String::new());
    let compte = RwSignal::new(String::new());
    let contrepartie = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let piece = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let natures = [
        "cca",
        "pca",
        "fnp",
        "avoir_a_recevoir",
        "charge_a_payer",
        "produit_a_recevoir",
        "provision",
    ]
    .iter()
    .map(|n| (n.to_string(), libelle_nature(n).to_string()))
    .collect::<Vec<_>>();
    view! {
        <h3>"Ajouter une écriture d'inventaire"</h3>
        <Selection id="cg-inv-nature" libelle="Nature" valeur=nature options=natures/>
        <ChampTexte id="cg-inv-libelle" libelle="Libellé" valeur=libelle/>
        <ChampTexte id="cg-inv-compte" libelle="Compte de charge ou de produit" valeur=compte/>
        <ChampTexte id="cg-inv-contrepartie" libelle="Compte de rattachement (rempli d'office quand la nature le fixe)" valeur=contrepartie/>
        <ChampTexte id="cg-inv-montant" libelle="Montant (euros)" valeur=montant/>
        {move || matches!(nature.get().as_str(), "cca" | "pca").then(|| view! {
            <p class="texte-attenue">"Si vous indiquez la période couverte, seule la part après la clôture est rattachée. Sinon le montant saisi l'est en entier."</p>
            <ChampTexte id="cg-inv-du" libelle="Période couverte du" valeur=du genre="date"/>
            <ChampTexte id="cg-inv-au" libelle="au" valeur=au genre="date"/>
        })}
        <ChampTexte id="cg-inv-piece" libelle="Pièce justificative" valeur=piece/>
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let (n, l, c, cp, m, d, a, p) = (nature.get_untracked(), libelle.get_untracked(), compte.get_untracked(), contrepartie.get_untracked(), montant.get_untracked(), du.get_untracked(), au.get_untracked(), piece.get_untracked());
            match composer_inventaire(&SaisieInventaire { nature: &n, libelle: &l, compte: &c, contrepartie: &cp, montant: &m, service_du: &d, service_au: &a, piece: &p }) {
                Err(m) => erreur.set(Some(m)),
                Ok(b) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().cg_passer_inventaire(exercice, &b).await?;
                        Ok("Écriture d'inventaire passée en brouillard.".to_string())
                    })
                }
            }
        })>"Passer l'écriture"</Bouton>
    }
}

#[component]
fn PostArrete(ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let debit = RwSignal::new(String::new());
    let credit = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let piece = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <h3>"Écriture après l'arrêté"</h3>
        <ChampTexte id="cg-pa-motif" libelle="Motif" valeur=motif/>
        <ChampTexte id="cg-pa-date" libelle="Date de l'écriture" valeur=date genre="date"/>
        <ChampTexte id="cg-pa-libelle" libelle="Libellé" valeur=libelle/>
        <ChampTexte id="cg-pa-debit" libelle="Compte débité" valeur=debit/>
        <ChampTexte id="cg-pa-credit" libelle="Compte crédité" valeur=credit/>
        <ChampTexte id="cg-pa-montant" libelle="Montant (euros)" valeur=montant/>
        <ChampTexte id="cg-pa-piece" libelle="Pièce justificative" valeur=piece/>
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            let m = montant.get_untracked();
            let lignes = [
                LigneSaisie { compte: debit.get_untracked(), section: String::new(), debit: m.clone(), credit: String::new() },
                LigneSaisie { compte: credit.get_untracked(), section: String::new(), debit: String::new(), credit: m },
            ];
            let compose = composer_motif(&motif.get_untracked()).and_then(|motif| {
                composer_od("OD", &date.get_untracked(), &piece.get_untracked(), &libelle.get_untracked(), &lignes)
                    .map(|ecriture| PostArreteBody { motif, ecriture })
            });
            match compose {
                Err(m) => erreur.set(Some(m)),
                Ok(b) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().cg_saisir_post_arrete(&b).await?;
                        Ok("Écriture post-arrêté saisie en brouillard.".to_string())
                    })
                }
            }
        })>"Saisir après l'arrêté"</Bouton>
    }
}

#[component]
fn Arrete(exercice: Uuid, arrete: bool, ecriture: Ecriture) -> impl IntoView {
    let organe = RwSignal::new("Conseil d'administration".to_string());
    let date = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        {if arrete {
            view! {
                <h3>"Lever l'arrêté"</h3>
                <ChampTexte id="cg-arrete-motif" libelle="Motif" valeur=motif/>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_motif(&motif.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(m) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().cg_lever_arrete(exercice, &m).await?;
                                Ok("Arrêté levé.".to_string())
                            })
                        }
                    }
                })>"Lever l'arrêté"</Bouton>
            }.into_any()
        } else {
            view! {
                <h3>"Arrêter les comptes"</h3>
                <p class="texte-attenue">"Après l'arrêté, la saisie ordinaire est fermée sur l'exercice. Il faut d'abord valider toutes les écritures en brouillard."</p>
                <ChampTexte id="cg-arrete-organe" libelle="Organe qui arrête les comptes" valeur=organe/>
                <ChampTexte id="cg-arrete-date" libelle="Date de l'arrêté" valeur=date genre="date"/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let o = organe.get_untracked().trim().to_string();
                    match jour(&date.get_untracked(), "Date de l'arrêté") {
                        Err(m) => erreur.set(Some(m)),
                        Ok(_) if o.is_empty() => erreur.set(Some("Indiquez l'organe qui arrête les comptes.".into())),
                        Ok(d) => {
                            erreur.set(None);
                            ecriture.lancer(async move {
                                session::client().cg_arreter_comptes(exercice, &ArreterComptesBody { organe: o, date_arrete: d }).await?;
                                Ok("Comptes arrêtés.".to_string())
                            })
                        }
                    }
                })>"Arrêter les comptes"</Bouton>
            }.into_any()
        }}
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
    }
}

#[component]
fn Reglages(reglages: ReglagesCloture, ecriture: Ecriture) -> impl IntoView {
    let double = RwSignal::new(reglages.inventaire_double_validation);
    let extourne = RwSignal::new(reglages.extourne_automatique);
    let exige = RwSignal::new(reglages.cloture_exige_inventaire);
    let auto = RwSignal::new(reglages.comptabilisation_auto);
    view! {
        <details>
            <summary>"Réglages de la comptabilité"</summary>
            <Case id="cg-reg-double" libelle="Une écriture d'inventaire ne se valide pas par son auteur" coche=double/>
            <Case id="cg-reg-extourne" libelle="Extourner d'office les rattachements au début de l'exercice suivant" coche=extourne/>
            <Case id="cg-reg-exige" libelle="Refuser la clôture tant que des livraisons sans facture ne sont pas rattachées" coche=exige/>
            <Case id="cg-reg-auto" libelle="Comptabiliser chaque jour les factures et règlements (en brouillard, à relire) et signaler les oublis" coche=auto/>
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let b = ReglagesCloture {
                    inventaire_double_validation: double.get_untracked(),
                    extourne_automatique: extourne.get_untracked(),
                    cloture_exige_inventaire: exige.get_untracked(),
                    comptabilisation_auto: auto.get_untracked(),
                };
                ecriture.lancer(async move {
                    session::client().cg_regler_cloture(&b).await?;
                    Ok("Réglages enregistrés.".to_string())
                })
            })>"Enregistrer les réglages"</Bouton>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie<'a>(nature: &'a str, contrepartie: &'a str) -> SaisieInventaire<'a> {
        SaisieInventaire {
            nature,
            libelle: "Assurance",
            compte: "616000",
            contrepartie,
            montant: "1 200,00",
            service_du: "2027-01-01",
            service_au: "2027-12-31",
            piece: "Contrat 12",
        }
    }

    #[test]
    fn l_inventaire_se_compose_selon_la_nature() {
        let b = composer_inventaire(&saisie("cca", "")).unwrap();
        assert_eq!(b.montant_centimes, Some(120_000));
        assert!(b.service_du.is_some() && b.contrepartie_numero.is_none());
        let b = composer_inventaire(&saisie("charge_a_payer", "428600")).unwrap();
        assert!(
            b.service_du.is_none(),
            "la période ne vaut que pour les constatés d'avance"
        );
        assert!(composer_inventaire(&saisie("provision", "")).is_err());
    }
}
