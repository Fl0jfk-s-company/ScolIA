//! Avoirs préparés en lot (socle 24, F12) : `/web/comptabilite/avoirs-en-lot`. On choisit, on vérifie la liste, puis on
//! crée des avoirs en brouillon.

use ent_web_api::types_finances::{
    ApercuAvoirsLotDto, AppliquerAvoirsLotBody, AvoirBrouillonDto, CriteresAvoirsLot,
    SupprimerAvoirsBrouillonsBody,
};
use ent_web_ui::{AccesRefuse, Bouton, ChampTexte, EnTetePage, Variante};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;

use crate::modules::finances::modele::euros;
use crate::modules::finances::reductions::CATEGORIES;
use crate::modules::finances_comptes::modele::annee_scolaire_de;
use crate::modules::finances_grilles::modele::lire_date;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::session;

pub const ADRESSE_AVOIRS_LOT: &str = "/web/comptabilite/avoirs-en-lot";

/// Critères saisis, ou ce qui manque.
pub(crate) fn lire_criteres(
    annee: &str,
    categorie: &str,
    debut: &str,
    fin: &str,
    pourcent: &str,
) -> Result<CriteresAvoirsLot, String> {
    let annee = annee.trim();
    if annee.is_empty() {
        return Err("Indiquez l'année scolaire.".into());
    }
    if categorie.is_empty() {
        return Err("Choisissez une catégorie de frais.".into());
    }
    let date = |s: &str| {
        if s.trim().is_empty() {
            Ok(None)
        } else {
            lire_date(s).map(Some).map_err(str::to_string)
        }
    };
    let p = if pourcent.trim().is_empty() {
        100.0
    } else {
        pourcent
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| "Part à créditer : un pourcentage.".to_string())?
    };
    if !(0.01..=100.0).contains(&p) {
        return Err("Part à créditer : entre 0,01 et 100 %.".into());
    }
    Ok(CriteresAvoirsLot {
        annee_scolaire: annee.to_string(),
        categorie: categorie.to_string(),
        debut: date(debut)?,
        fin: date(fin)?,
        taux_bps: (p * 100.0).round() as i64,
    })
}

#[component]
pub fn PageAvoirsLot() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Avoirs en lot"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Avoirs en lot".to_string()
            sous_titre="Créditer une même catégorie de frais à plusieurs familles. Rien n'est émis : les avoirs sont créés en brouillon.".to_string()
        />
        {move || if moteur.get().a_etablissement("facturation.avoirs") {
            view! { <Lot/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée aux personnes qui établissent les avoirs."/> }.into_any()
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Lot() -> impl IntoView {
    let annee = RwSignal::new(annee_scolaire_de(chrono::Utc::now().date_naive()));
    let categorie = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let pourcent = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let vu = RwSignal::new(None::<(CriteresAvoirsLot, ApercuAvoirsLotDto)>);
    let a_confirmer = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        vu.set(None);
        version.update(|v| *v += 1);
    }));
    let verifier = move |_| {
        vu.set(None);
        a_confirmer.set(false);
        ecriture.erreur.set(None);
        let c = match lire_criteres(
            &annee.get_untracked(),
            &categorie.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
            &pourcent.get_untracked(),
        ) {
            Ok(c) => c,
            Err(m) => return ecriture.erreur.set(Some(m)),
        };
        spawn_local(async move {
            match session::client().apercu_avoirs_lot(&c).await {
                Ok(a) => vu.set(Some((c, a))),
                Err(e) => ecriture.erreur.set(Some(message_echec(e))),
            }
        });
    };
    let creer = move |_| {
        let Some((criteres, a)) = vu.get_untracked() else {
            return;
        };
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            return ecriture.erreur.set(Some("Indiquez le motif.".into()));
        }
        let b = AppliquerAvoirsLotBody {
            criteres,
            motif: m,
            empreinte: a.empreinte,
        };
        ecriture.lancer(async move {
            let r = session::client().appliquer_avoirs_lot(&b).await?;
            Ok(format!(
                "{} avoir(s) en brouillon, total {}. Ils restent à émettre.",
                r.nb_avoirs,
                euros(r.total_centimes)
            ))
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <form class="pile carte" on:submit=move |ev| { ev.prevent_default(); verifier(()); }>
            <ChampTexte id="lot-annee" libelle="Année scolaire" valeur=annee placeholder="2027-2028"/>
            <label for="lot-categorie">"Catégorie de frais"</label>
            <select id="lot-categorie" class="ui-champ__saisie"
                on:change=move |ev| categorie.set(event_target_value(&ev))>
                <option value="">"Choisir…"</option>
                {CATEGORIES.iter().filter(|c| c.0 != "toutes").map(|c| view! { <option value=c.0>{c.1}</option> }).collect_view()}
            </select>
            <ChampTexte id="lot-debut" libelle="Période : du (facultatif)" valeur=debut genre="date"/>
            <ChampTexte id="lot-fin" libelle="au (facultatif)" valeur=fin genre="date"/>
            <ChampTexte id="lot-part" libelle="Part à créditer en % (vide : tout)" valeur=pourcent/>
            <Bouton soumettre=true variante=Variante::Secondaire>"Vérifier la liste"</Bouton>
        </form>
        {move || vu.get().map(|(_, a)| view! {
            <section class="pile" aria-labelledby="lot-liste">
                <h2 id="lot-liste">{format!("{} avoir(s), total {}", a.nb_pieces, euros(a.total_centimes))}</h2>
                {(!a.ecartees.is_empty()).then(|| view! {
                    <p>"Factures laissées de côté :"</p>
                    <ul>{a.ecartees.iter().map(|e| view! { <li>{e.clone()}</li> }).collect_view()}</ul>
                })}
                <ul class="pile">
                    {a.lignes.iter().map(|l| view! {
                        <li class="carte">
                            <p><strong>{l.compte.clone()}</strong>{l.eleve.clone().map(|e| format!(" · {e}"))}{format!(" · facture {}", l.facture)}</p>
                            <p>{format!("{} : {} à créditer sur {}", l.libelle, euros(l.credit_centimes), euros(l.reste_centimes))}</p>
                        </li>
                    }).collect_view()}
                </ul>
                {(a.nb_pieces > 0).then(|| view! {
                    <ChampTexte id="lot-motif" libelle="Motif des avoirs" valeur=motif/>
                    {move || if a_confirmer.get() {
                        view! {
                            <p role="alert">{format!("Préparer {} avoir(s), {} ?", a.nb_pieces, euros(a.total_centimes))}</p>
                            <Bouton desactive=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |e| { a_confirmer.set(false); creer(e) })>"Confirmer"</Bouton>
                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| a_confirmer.set(false))>"Annuler"</Bouton>
                        }.into_any()
                    } else {
                        view! {
                            <Bouton desactive=Signal::derive(move || ecriture.en_cours.get())
                                on_click=Callback::new(move |_| a_confirmer.set(true))>"Créer les avoirs en brouillon"</Bouton>
                        }.into_any()
                    }}
                })}
            </section>
        })}
        <Brouillons ecriture=ecriture version=version/>
    }
}

/// Avoirs en brouillon, réunis par clic de création : on les retire un par un ou tout un lot, tant qu'ils ne sont pas émis.
#[component]
fn Brouillons(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let liste = LocalResource::new(move || {
        version.track();
        async move { session::client().avoirs_brouillons().await }
    });
    // Le lot et les pièces dont la suppression attend confirmation.
    let a_supprimer = RwSignal::new(None::<(uuid::Uuid, Vec<uuid::Uuid>)>);
    let supprimer = move || {
        let Some((lot, pieces)) = a_supprimer.get_untracked() else {
            return;
        };
        let b = SupprimerAvoirsBrouillonsBody { lot, pieces };
        a_supprimer.set(None);
        ecriture.lancer(async move {
            let r = session::client().supprimer_avoirs_brouillons(&b).await?;
            Ok(format!(
                "{} avoir(s) en brouillon supprimé(s), {}.",
                r.nb_avoirs,
                euros(r.total_centimes)
            ))
        });
    };
    view! {
        <section class="pile" aria-labelledby="avoirs-brouillons">
            <h2 id="avoirs-brouillons">"Avoirs en brouillon"</h2>
            {move || {
                a_supprimer.get().map(|(_, choisis)| view! {
                    <div class="carte pile" role="alert">
                        <p>{format!("Supprimer {} avoir(s) en brouillon ? Rien n'a été émis.", choisis.len())}</p>
                        <Bouton desactive=Signal::derive(move || ecriture.en_cours.get())
                            on_click=Callback::new(move |_| supprimer())>"Confirmer la suppression"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| a_supprimer.set(None))>"Annuler"</Bouton>
                    </div>
                })
            }}
            {move || liste.get().map(|r| match r {
                Err(e) => view! { <p role="alert">{message_echec(e)}</p> }.into_any(),
                Ok(l) if l.is_empty() => view! { <p>"Aucun avoir en brouillon."</p> }.into_any(),
                Ok(l) => par_lot(l).into_iter().map(|lot| {
                    let ids: Vec<_> = lot.iter().map(|a| a.piece_id).collect();
                    let total: i64 = lot.iter().map(|a| a.montant_centimes).sum();
                    let nb = lot.len();
                    let id_lot = lot[0].lot;
                    let titre = format!("{} · {nb} avoir(s), {}", lot[0].cree_le, euros(total));
                    view! {
                        <section class="carte pile">
                            <h3>{titre}</h3>
                            {(nb > 1).then(|| view! {
                                <Bouton variante=Variante::Secondaire
                                    on_click=Callback::new(move |_| a_supprimer.set(Some((id_lot, ids.clone()))))>{format!("Supprimer les {nb}")}</Bouton>
                            })}
                            <ul class="pile">
                                {lot.into_iter().map(|a| {
                                    let id = a.piece_id;
                                    view! {
                                        <li>
                                            <span>{format!("{} · facture {} · {}", a.compte, a.facture, euros(a.montant_centimes))}</span>" "
                                            <Bouton variante=Variante::Secondaire
                                                on_click=Callback::new(move |_| a_supprimer.set(Some((id_lot, vec![id]))))>"Supprimer"</Bouton>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        </section>
                    }
                }).collect_view().into_any(),
            })}
        </section>
    }
}

/// La liste, déjà triée par date puis par lot, coupée à chaque changement de lot.
pub(crate) fn par_lot(liste: Vec<AvoirBrouillonDto>) -> Vec<Vec<AvoirBrouillonDto>> {
    let mut lots: Vec<Vec<AvoirBrouillonDto>> = Vec::new();
    for a in liste {
        match lots.last_mut() {
            Some(l) if l[0].lot == a.lot => l.push(a),
            _ => lots.push(vec![a]),
        }
    }
    lots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn criteres_lus() {
        let c = lire_criteres("2030-2031", "restauration", "", "", "12,5").expect("valide");
        assert_eq!((c.taux_bps, c.debut), (1_250, None));
        assert_eq!(
            lire_criteres("2030-2031", "frais", "", "", "").map(|c| c.taux_bps),
            Ok(10_000)
        );
        assert!(lire_criteres("", "frais", "", "", "").is_err());
        assert!(lire_criteres("2030-2031", "frais", "", "", "150").is_err());
    }
}
