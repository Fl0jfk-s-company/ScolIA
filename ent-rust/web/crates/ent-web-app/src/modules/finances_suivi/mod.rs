//! Suivi de facturation (`/web/comptabilite/suivi`) : ce qui attend la comptable, au même endroit. Brouillons triés (émettre
//! d'un coup ceux sans remarque), relances proposées, anomalies de l'année, gestes accordés, crédits à déduire.
//! Le serveur décide de tout ; rien n'est émis ni envoyé sans validation.

use ent_web_api::types_finances_auto::{
    AccordCreditBody, DeductionChoisie, DeductionsBody, ExceptionBody, PauseRelanceBody,
    ReglagesFacturationAutoDto, RelancesLotBody, ReserverCreditBody,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, Confirmation, EnTetePage, EtatVide, Niveau, OptionSegment,
    Segmente, Selection, Squelette, Taille, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

mod repas;
mod tarifs;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn date(s: &str) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").ok()
}

fn basculer(liste: RwSignal<Vec<Uuid>>, id: Uuid) {
    liste.update(|l| match l.iter().position(|x| *x == id) {
        Some(i) => {
            l.remove(i);
        }
        None => l.push(id),
    });
}

#[component]
pub fn PageSuiviFacturation() -> impl IntoView {
    let onglet = RwSignal::new("brouillons".to_string());
    view! {
        <Title text="Suivi de facturation"/>
        <EnTetePage titre="Suivi de facturation" sous_titre="Ce qui attend votre validation".to_string()/>
        <Segmente nom="suivi-onglet" legende="Rubrique" valeur=onglet options=vec![
            OptionSegment::new("brouillons", "Factures à émettre"),
            OptionSegment::new("relances", "Relances"),
            OptionSegment::new("controles", "Contrôles"),
            OptionSegment::new("gestes", "Gestes accordés"),
            OptionSegment::new("credits", "Crédits à déduire"),
            OptionSegment::new("eleve", "Tarifs d'un élève"),
            OptionSegment::new("ecarts", "Tarifs changés"),
            OptionSegment::new("repas", "Repas au réel"),
            OptionSegment::new("reglages", "Réglages"),
        ]/>
        {move || match onglet.get().as_str() {
            "relances" => view! { <Relances/> }.into_any(),
            "controles" => view! { <Controles/> }.into_any(),
            "gestes" => view! { <Gestes/> }.into_any(),
            "credits" => view! { <Credits/> }.into_any(),
            "reglages" => view! { <Reglages/> }.into_any(),
            "eleve" => view! { <tarifs::TarifsEleve/> }.into_any(),
            "ecarts" => view! { <tarifs::Ecarts/> }.into_any(),
            "repas" => view! { <repas::RepasAuReel/> }.into_any(),
            _ => view! { <Brouillons/> }.into_any(),
        }}
    }
}

#[component]
fn Brouillons() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().fauto_brouillons().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    let actualiser = Callback::new(move |_| {
        ecriture.lancer(async move {
            let r = session::client().fauto_actualiser().await?;
            Ok(format!(
                "{} dossier(s) recalculé(s), {} geste(s) ou aide(s) reportés.",
                r.eleves_recalcules, r.ajustements
            ))
        });
    });
    let confirmer = RwSignal::new(false);
    let a_emettre = RwSignal::new(Vec::<Uuid>::new());
    let resume = RwSignal::new(String::new());
    let emettre = Callback::new(move |_| {
        let ids = a_emettre.get_untracked();
        ecriture.lancer(async move {
            let mut emises = 0;
            let mut refus = 0;
            // Le serveur accepte 500 pièces par envoi.
            for lot in ids.chunks(500) {
                let r = session::client().emettre_factures(lot.to_vec()).await?;
                emises += r.emises.len();
                refus += r.refus.len();
            }
            Ok(format!("{emises} pièce(s) émise(s), {refus} refusée(s)."))
        });
    });
    view! {
        <div class="fin-rangee">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=actualiser>"Mettre à jour les brouillons"</Bouton>
        </div>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des brouillons…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à émettre" message="Aucun brouillon en attente."/> }.into_any(),
            Some(Ok(l)) => {
                let sans: Vec<Uuid> = l.iter().filter(|b| b.remarques.is_empty() && !b.mise_de_cote).map(|b| b.id).collect();
                let total: i64 = l.iter().filter(|b| b.remarques.is_empty() && !b.mise_de_cote).map(|b| b.total_centimes).sum();
                let n = sans.len();
                let sans = StoredValue::new(sans);
                view! {
                    <div class="fin-rangee">
                        <Bouton variante=Variante::Primaire desactive=Signal::derive(move || n == 0) en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| {
                                a_emettre.set(sans.get_value());
                                resume.set(format!("{n} facture(s) sans remarque, {} au total.", euros(total)));
                                confirmer.set(true);
                            })>{format!("Émettre les {n} sans remarque ({})", euros(total))}</Bouton>
                    </div>
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Brouillons triés"</caption>
                        <thead><tr><th scope="col">"Foyer"</th><th scope="col">"Libellé"</th><th scope="col">"Total"</th>
                            <th scope="col">"An dernier"</th><th scope="col">"À vérifier"</th><th scope="col">"Action"</th></tr></thead>
                        <tbody>
                            {l.into_iter().map(|b| {
                                let id = b.id;
                                let cote = b.mise_de_cote;
                                let remarques = if cote { "Mis de côté".to_string() } else if b.remarques.is_empty() { "Sans remarque".to_string() } else { b.remarques.join(" ; ") };
                                let ton = if cote { TonEtat::Neutre } else if b.remarques.is_empty() { TonEtat::Ok } else { TonEtat::Avertissement };
                                view! {
                                    <tr>
                                        <th scope="row">{b.foyer.clone()}</th>
                                        <td>{b.libelle.clone()}</td>
                                        <td class="fin-nombre">{euros(b.total_centimes)}</td>
                                        <td class="fin-nombre">{b.an_dernier_centimes.map(euros).unwrap_or_else(|| "—".to_string())}</td>
                                        <td><Badge libelle=remarques ton=ton/></td>
                                        <td><Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().fauto_de_cote(id, !cote).await?;
                                                Ok(if cote { "Brouillon remis." } else { "Brouillon mis de côté." }.to_string())
                                            });
                                        })>{if cote { "Remettre" } else { "Mettre de côté" }}</Bouton></td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any()
            }
        }}
        {move || view! {
            <Confirmation ouvert=confirmer id="suivi-emettre" titre="Émettre ces factures ?"
                message=format!("{} Une pièce émise ne se modifie plus (correction par avoir) et les payeurs sont prévenus.", resume.get())
                libelle_confirmer="Émettre" on_confirmer=emettre/>
        }}
    }
}

#[component]
fn Relances() -> impl IntoView {
    let relances =
        LocalResource::new(|| async { session::client().relances(Some("proposee")).await });
    let pauses = LocalResource::new(|| async { session::client().fauto_pauses().await });
    let recharger = Callback::new(move |_| {
        relances.refetch();
        pauses.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    // Les cochées sont laissées de côté : « tout valider sauf les cochées ».
    let ecartees = RwSignal::new(Vec::<Uuid>::new());
    let confirmer = RwSignal::new(false);
    let a_envoyer = RwSignal::new(Vec::<Uuid>::new());
    let envoyer = Callback::new(move |_| {
        let ids = a_envoyer.get_untracked();
        ecriture.lancer(async move {
            let r = session::client()
                .fauto_confirmer_relances(&RelancesLotBody { relances: ids })
                .await?;
            ecartees.set(Vec::new());
            Ok(format!(
                "{} envoyée(s), {} devenue(s) sans objet.",
                r.envoyees, r.annulees
            ))
        });
    });
    let jusqu_au = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    view! {
        <p>"Les retards sont recherchés chaque nuit. Rien n'est envoyé sans votre validation."</p>
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="pause-fin" libelle="Mettre un foyer en pause jusqu'au" genre="date" valeur=jusqu_au/>
        <ChampTexte id="pause-motif" libelle="Motif de la pause" valeur=motif/>
        <p>
            "Courriers papier à imprimer (30 derniers jours, triés par code postal) : "
            <a href="/web/api/finances/relances/courriers.pdf?palier=2">"relances et mises en demeure"</a>
            " · "
            <a href="/web/api/finances/relances/courriers.pdf?palier=3">"mises en demeure seules"</a>
        </p>
        {move || match relances.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des relances…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune relance à valider" message="Aucune échéance en retard."/> }.into_any(),
            Some(Ok(l)) => {
                let ids = StoredValue::new(l.iter().map(|r| r.id).collect::<Vec<_>>());
                view! {
                    <div class="fin-rangee">
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            a_envoyer.set(ids.get_value().into_iter().filter(|i| !ecartees.with(|e| e.contains(i))).collect());
                            confirmer.set(true);
                        })>{move || format!("Envoyer les relances ({})", ids.with_value(|i| i.len()).saturating_sub(ecartees.with(Vec::len)))}</Bouton>
                    </div>
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Relances proposées"</caption>
                        <thead><tr><th scope="col">"Ne pas envoyer"</th><th scope="col">"Foyer"</th><th scope="col">"Facture"</th>
                            <th scope="col">"Palier"</th><th scope="col">"Dû"</th><th scope="col">"Retard"</th><th scope="col">"Pause"</th><th scope="col">"Aide"</th></tr></thead>
                        <tbody>
                            {l.into_iter().map(|r| {
                                let id = r.id;
                                let foyer = r.foyer_id;
                                view! {
                                    <tr>
                                        <td><input type="checkbox" aria-label=format!("Ne pas envoyer à {}", r.foyer)
                                            prop:checked=move || ecartees.with(|c| c.contains(&id))
                                            on:change=move |_| basculer(ecartees, id)/></td>
                                        <th scope="row">{r.foyer.clone()}</th>
                                        <td>{r.facture_numero.clone()}</td>
                                        <td>{format!("{} — {}", r.palier, r.libelle)}</td>
                                        <td class="fin-nombre">{euros(r.montant_du_centimes)}</td>
                                        <td>{format!("{} j", r.jours_retard)}</td>
                                        <td><Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                            let fin = date(&jusqu_au.get_untracked());
                                            let m = motif.get_untracked();
                                            let Some(fin) = fin else { ecriture.erreur.set(Some("Indiquez la date de fin de pause.".into())); return; };
                                            ecriture.lancer(async move {
                                                session::client().fauto_pauser(&PauseRelanceBody { foyer_id: foyer, jusqu_au: fin, motif: m }).await?;
                                                Ok("Foyer mis en pause.".to_string())
                                            });
                                        })>"Mettre en pause"</Bouton></td>
                                        <td><Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().orienter_vers_aide(foyer).await?;
                                                Ok("La famille a reçu une proposition d'aide, sans montant.".to_string())
                                            });
                                        })>"Proposer une aide"</Bouton></td>
                                    </tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any()
            }
        }}
        {move || match pauses.get() {
            Some(Ok(l)) if !l.is_empty() => view! {
                <h2>"Foyers en pause"</h2>
                <ul>{l.into_iter().map(|p| {
                    let id = p.id;
                    view! { <li>{format!("{} jusqu'au {} — {}", p.foyer, p.jusqu_au.format("%d/%m/%Y"), p.motif)}
                        <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                            ecriture.lancer(async move { session::client().fauto_lever_pause(id).await?; Ok("Pause levée.".to_string()) });
                        })>"Lever"</Bouton></li> }
                }).collect_view()}</ul>
            }.into_any(),
            _ => ().into_any(),
        }}
        <Confirmation ouvert=confirmer id="suivi-relances" titre="Envoyer ces relances ?"
            message="Chaque relance est revérifiée à l'envoi : une somme réglée entre-temps n'est pas réclamée."
            libelle_confirmer="Envoyer" on_confirmer=envoyer/>
    }
}

#[component]
fn Controles() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().fauto_controles().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    let annee = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    view! {
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="ctl-annee" libelle="Année concernée (ex. 2026-2027)" valeur=annee/>
        <ChampTexte id="ctl-motif" libelle="Motif pour marquer « normal »" valeur=motif/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Contrôle en cours…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <Alerte niveau=Niveau::Succes titre="Aucune anomalie sur l'année en cours.".to_string()/> }.into_any(),
            Some(Ok(l)) => view! {
                <Alerte niveau=Niveau::Avertissement titre=format!("{} cas à traiter", l.len())/>
                <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Anomalies"</caption>
                    <thead><tr><th scope="col">"Élève"</th><th scope="col">"Constat"</th><th scope="col">"Décision"</th></tr></thead>
                    <tbody>
                        {l.into_iter().map(|c| {
                            let (eleve, code) = (c.eleve_id, c.code.clone());
                            view! {
                                <tr><th scope="row">{c.eleve.clone()}</th><td>{c.libelle.clone()}</td>
                                    <td><Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                        let (a, m, code) = (annee.get_untracked(), motif.get_untracked(), code.clone());
                                        ecriture.lancer(async move {
                                            session::client().fauto_controle_normal(&a, eleve, &code, &m).await?;
                                            Ok("Marqué normal pour l'année.".to_string())
                                        });
                                    })>"C'est normal"</Bouton></td></tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table></div>
            }.into_any(),
        }}
    }
}

const POSTES: [(&str, &str); 6] = [
    ("toutes", "Toute la facture"),
    ("scolarite", "Scolarité"),
    ("restauration", "Cantine"),
    ("internat", "Internat"),
    ("activite", "Activités"),
    ("frais", "Frais"),
];

fn libelle_poste(code: &str) -> String {
    POSTES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| l.to_string())
}

#[component]
fn Gestes() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().fauto_exceptions().await });
    let comptes = LocalResource::new(|| async { session::client().finances_comptes().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    let annee = RwSignal::new(String::new());
    let foyer = RwSignal::new(String::new());
    let poste = RwSignal::new("toutes".to_string());
    let genre = RwSignal::new("montant".to_string());
    let valeur = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let creer = Callback::new(move |_| {
        let Ok(f) = Uuid::parse_str(&foyer.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez le foyer.".into()));
            return;
        };
        let v = valeur.get_untracked();
        let (montant, taux) = if genre.get_untracked() == "taux" {
            match v.trim().replace(',', ".").parse::<f64>() {
                Ok(p) if p > 0.0 && p <= 100.0 => (None, Some((p * 100.0).round() as i32)),
                _ => {
                    ecriture
                        .erreur
                        .set(Some("Taux entre 0,01 et 100 %.".into()));
                    return;
                }
            }
        } else {
            match centimes_depuis_saisie(&v) {
                Ok(m) if m > 0 => (Some(m), None),
                _ => {
                    ecriture.erreur.set(Some("Montant invalide.".into()));
                    return;
                }
            }
        };
        let body = ExceptionBody {
            annee_scolaire: annee.get_untracked(),
            eleve_id: None,
            foyer_id: Some(f),
            categorie: poste.get_untracked(),
            montant_centimes: montant,
            taux_bps: taux,
            du: None,
            au: None,
            motif: motif.get_untracked(),
        };
        ecriture.lancer(async move {
            let r = session::client().fauto_creer_exception(&body).await?;
            Ok(if r.statut == "active" {
                "Geste appliqué aux brouillons."
            } else {
                "Geste en attente de validation par la direction."
            }
            .to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="pile carte" aria-labelledby="geste-nouveau">
            <h2 id="geste-nouveau">"Accorder un geste"</h2>
            {move || match comptes.get() {
                Some(Ok(l)) => view! { <Selection id="geste-foyer" libelle="Foyer" valeur=foyer requis=true
                    options={std::iter::once((String::new(), "Choisir…".to_string()))
                        .chain(l.into_iter().map(|c| {
                            // Deux foyers peuvent porter le même nom : les enfants les distinguent.
                            let libelle = if c.eleves.is_empty() {
                                c.libelle_facturation
                            } else {
                                format!("{} (pour {})", c.libelle_facturation, c.eleves.join(", "))
                            };
                            (c.foyer_id.to_string(), libelle)
                        })).collect::<Vec<_>>()}/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                None => view! { <Squelette lignes=1 libelle="Chargement des foyers…"/> }.into_any(),
            }}
            <ChampTexte id="geste-annee" libelle="Année (ex. 2026-2027)" valeur=annee requis=true/>
            <Selection id="geste-poste" libelle="Poste" valeur=poste options=POSTES.map(|(c, l)| (c.to_string(), l.to_string())).to_vec()
                .iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()/>
            <Selection id="geste-genre" libelle="Forme" valeur=genre options=vec![("montant".to_string(), "Montant en euros".to_string()), ("taux".to_string(), "Pourcentage".to_string())]/>
            <ChampTexte id="geste-valeur" libelle="Valeur" valeur=valeur inputmode="decimal" requis=true/>
            <ChampTexte id="geste-motif" libelle="Motif (interne, jamais montré à la famille)" valeur=motif requis=true/>
            <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=creer>"Accorder"</Bouton>
        </section>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des gestes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun geste" message="Les réductions générales s'appliquent seules."/> }.into_any(),
            Some(Ok(l)) => view! {
                <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Gestes accordés"</caption>
                    <thead><tr><th scope="col">"Pour"</th><th scope="col">"Poste"</th><th scope="col">"Valeur"</th>
                        <th scope="col">"Motif"</th><th scope="col">"État"</th><th scope="col">"Décision"</th></tr></thead>
                    <tbody>
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let statut = x.statut.clone();
                            let valeur = x.montant_centimes.map(euros)
                                .or_else(|| x.taux_bps.map(|t| format!("{} %", f64::from(t) / 100.0)))
                                .unwrap_or_default();
                            let decider = move |d: &'static str| Callback::new(move |_| {
                                ecriture.lancer(async move {
                                    session::client().fauto_decider_exception(id, d).await?;
                                    Ok("Décision enregistrée.".to_string())
                                });
                            });
                            let (libelle, ton) = match statut.as_str() {
                                "active" => ("Appliqué", TonEtat::Ok),
                                "a_valider" => ("À valider", TonEtat::Avertissement),
                                "refusee" => ("Refusé", TonEtat::Neutre),
                                _ => ("Arrêté", TonEtat::Neutre),
                            };
                            view! {
                                <tr><th scope="row">{x.cible.clone()}</th><td>{libelle_poste(&x.categorie)}</td><td class="fin-nombre">{valeur}</td>
                                    <td>{x.motif.clone()}</td><td><Badge libelle=libelle.to_string() ton=ton/></td>
                                    <td>
                                        {(statut == "a_valider" && !x.decidable).then(|| view! { <span class="texte-attenue">"Décision de la direction"</span> })}
                                        {x.decidable.then(|| view! {
                                            <Bouton taille=Taille::Compacte variante=Variante::Primaire on_click=decider("valider")>"Valider"</Bouton>
                                            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=decider("refuser")>"Refuser"</Bouton>
                                        })}
                                        {(statut == "active").then(|| view! {
                                            <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=decider("arreter")>"Arrêter"</Bouton>
                                        })}
                                    </td></tr>
                            }
                        }).collect_view()}
                    </tbody>
                </table></div>
            }.into_any(),
        }}
    }
}

#[component]
fn Credits() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().fauto_credits().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let choix = RwSignal::new(Vec::<DeductionChoisie>::new());
    let resume = RwSignal::new(String::new());
    let valider = Callback::new(move |_| {
        let deductions = choix.get_untracked();
        ecriture.lancer(async move {
            let t = session::client()
                .fauto_deduire(&DeductionsBody { deductions })
                .await?;
            Ok(format!("{} déduits.", euros(t)))
        });
    });
    view! {
        <p>"L'argent d'avance d'un foyer est proposé sur sa facture ouverte, du plus ancien au plus récent."</p>
        <RetourEcriture ecriture=ecriture/>
        <ChampTexte id="credit-motif" libelle="Motif pour garder un crédit « à rembourser »" valeur=motif/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des crédits…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Rien à déduire" message="Aucun crédit ne peut être imputé."/> }.into_any(),
            Some(Ok(l)) => {
                let tout: Vec<DeductionChoisie> = l.iter().filter(|c| c.accord).map(|c| DeductionChoisie { piece: c.piece.clone(), piece_id: c.piece_id, facture_id: c.facture_id }).collect();
                let total: i64 = l.iter().filter(|c| c.accord).map(|c| c.deduction_centimes).sum();
                let tout = StoredValue::new(tout);
                view! {
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        choix.set(tout.get_value());
                        resume.set(format!("{} seront déduits des factures.", euros(total)));
                        confirmer.set(true);
                    })>{format!("Valider toutes les déductions ({})", euros(total))}</Bouton>
                    <div class="fin-defilement"><table class="fin-tableau"><caption class="ui-sr">"Déductions proposées"</caption>
                        <thead><tr><th scope="col">"Foyer"</th><th scope="col">"Crédit"</th><th scope="col">"Facture"</th>
                            <th scope="col">"Déduction"</th><th scope="col">"Action"</th></tr></thead>
                        <tbody>
                            {l.into_iter().map(|c| {
                                let (piece, piece_id) = (c.piece.clone(), c.piece_id);
                                let foyer_accord = c.foyer_id;
                                view! {
                                    <tr><th scope="row">{c.foyer.clone()}</th><td>{format!("{} ({})", c.libelle, euros(c.disponible_centimes))}</td>
                                        <td>{c.facture_numero.clone()}</td><td class="fin-nombre">{euros(c.deduction_centimes)}
                                            {(!c.accord).then(|| view! {
                                                <Badge libelle="Accord du foyer attendu".to_string() ton=TonEtat::Avertissement/>
                                                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                                    ecriture.lancer(async move {
                                                        session::client().fauto_noter_accord(&AccordCreditBody { foyer_id: foyer_accord, donne: true }).await?;
                                                        Ok("Accord du foyer noté.".to_string())
                                                    });
                                                })>"Accord reçu"</Bouton>
                                            })}
                                        </td>
                                        <td><Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| {
                                            let b = ReserverCreditBody { piece: piece.clone(), piece_id, motif: motif.get_untracked() };
                                            ecriture.lancer(async move {
                                                session::client().fauto_reserver(&b).await?;
                                                Ok("Crédit gardé à rembourser.".to_string())
                                            });
                                        })>"À rembourser"</Bouton></td></tr>
                                }
                            }).collect_view()}
                        </tbody>
                    </table></div>
                }.into_any()
            }
        }}
        {move || view! {
            <Confirmation ouvert=confirmer id="suivi-credits" titre="Déduire ces crédits ?" message=resume.get()
                libelle_confirmer="Déduire" on_confirmer=valider/>
        }}
    }
}

#[component]
fn Reglages() -> impl IntoView {
    let reglages = LocalResource::new(|| async { session::client().fauto_reglages().await });
    let recharger = Callback::new(move |_| reglages.refetch());
    let ecriture = Ecriture::nouveau(recharger);
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match reglages.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des réglages…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(r)) => {
                let nocturnes = RwSignal::new(r.relances_nocturnes);
                let aides = RwSignal::new(r.aides_deduites);
                let accord = RwSignal::new(r.accord_payeur_credit);
                let ecart = RwSignal::new((r.ecart_a_verifier_bps / 100).to_string());
                let seuil = RwSignal::new((r.exception_seuil_direction_centimes / 100).to_string());
                let arret_auto = RwSignal::new(r.arret_prelevements_depart_auto);
                let prevenir = RwSignal::new(r.info_avant_echeance);
                let jour_lot = RwSignal::new(r.lot_prelevement_jour.map(|j| j.to_string()).unwrap_or_default());
                let enregistrer = Callback::new(move |_| {
                    let (Ok(e), Ok(s)) = (ecart.get_untracked().trim().parse::<i32>(), seuil.get_untracked().trim().parse::<i64>()) else {
                        ecriture.erreur.set(Some("Saisissez des nombres entiers.".into()));
                        return;
                    };
                    let saisie = jour_lot.get_untracked();
                    let lot_prelevement_jour = match saisie.trim() {
                        "" => None,
                        j => match j.parse::<i16>() {
                            Ok(j) => Some(j),
                            Err(_) => return ecriture.erreur.set(Some("Jour du lot : un nombre de 1 à 28.".into())),
                        },
                    };
                    let body = ReglagesFacturationAutoDto {
                        lot_prelevement_jour,
                        arret_prelevements_depart_auto: arret_auto.get_untracked(),
                        info_avant_echeance: prevenir.get_untracked(),
                        relances_nocturnes: nocturnes.get_untracked(),
                        aides_deduites: aides.get_untracked(),
                        accord_payeur_credit: accord.get_untracked(),
                        ecart_a_verifier_bps: e.saturating_mul(100),
                        exception_seuil_direction_centimes: s.saturating_mul(100),
                    };
                    ecriture.lancer(async move {
                        session::client().fauto_modifier_reglages(&body).await?;
                        Ok("Réglages enregistrés.".to_string())
                    });
                });
                view! {
                    <section class="pile carte">
                        <label><input type="checkbox" prop:checked=move || nocturnes.get() on:change=move |_| nocturnes.update(|v| *v = !*v)/>
                            " Chercher les retards chaque nuit"</label>
                        <label><input type="checkbox" prop:checked=move || aides.get() on:change=move |_| aides.update(|v| *v = !*v)/>
                            " Déduire les aides accordées par le fonds social"</label>
                        <label><input type="checkbox" prop:checked=move || accord.get() on:change=move |_| accord.update(|v| *v = !*v)/>
                            " Demander l'accord du foyer avant de déduire son avance d'une facture"</label>
                        <label><input type="checkbox" prop:checked=move || arret_auto.get() on:change=move |_| arret_auto.update(|v| *v = !*v)/>
                            " Au départ d'un élève, arrêter seul ses prélèvements à venir (sinon : proposé, à confirmer)"</label>
                        <label><input type="checkbox" prop:checked=move || prevenir.get() on:change=move |_| prevenir.update(|v| *v = !*v)/>
                            " Prévenir la famille qui règle elle-même quelques jours avant une échéance"</label>
                        <ChampTexte id="reg-ecart" libelle="Signaler une facture qui diffère de l'an dernier de plus de (%)" valeur=ecart inputmode="numeric"/>
                        <ChampTexte id="reg-seuil" libelle="Au-delà de ce montant (€), un geste ou une réduction demande la direction" valeur=seuil inputmode="numeric"/>
                        <ChampTexte id="reg-lot" libelle="Annoncer le lot de prélèvements à partir du (jour du mois, vide : jamais)" valeur=jour_lot inputmode="numeric"/>
                        <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
                    </section>
                }.into_any()
            }
        }}
    }
}
