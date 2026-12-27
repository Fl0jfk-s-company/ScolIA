//! Écran « Mois de restauration » (lot R6) : quantités (jamais de montant), validation, comparaison avec l'outil
//! officiel, exports, remises demandées et fin d'inscription pour impayé. Les factures « au repas » se préparent
//! sur l'écran de suivi de la facturation.

use chrono::{Datelike, NaiveDate};
use ent_web_api::repas_gestion::{LigneMoisDto, MoisRestaurationDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, TonEtat,
    Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::{libelle, lire_date};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::{aujourdhui, date_longue};

/// Lit un champ `month` (`2026-10`).
fn lire_mois(v: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{}-01", v.trim()), "%Y-%m-%d").ok()
}

fn mois_precedent(jour: NaiveDate) -> String {
    let d = jour.with_day(1).and_then(|d| d.pred_opt()).unwrap_or(jour);
    format!("{}-{:02}", d.year(), d.month())
}

/// « 3 voyage, 2 stage ».
fn detail_causes(l: &LigneMoisDto) -> String {
    l.causes
        .iter()
        .map(|(c, n)| {
            format!(
                "{n} {}",
                crate::modules::restauration_reglages::modele::libelle_cause_non_repas(c)
                    .to_lowercase()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Ce qui mérite un regard avant de facturer : écart avec la version validée, forte variation, écart officiel.
fn alertes(l: &LigneMoisDto) -> Vec<String> {
    let mut v = Vec::new();
    if let Some(valide) = l.dus_valides.filter(|n| *n != l.dus) {
        v.push(format!("validé à {valide}, calculé à {}", l.dus));
    }
    if let Some(avant) = l.dus_mois_precedent.filter(|n| (n - l.dus).abs() >= 8) {
        v.push(format!("mois précédent : {avant}"));
    }
    if let Some(officiel) = l.repas_officiel.filter(|n| *n != l.dus - l.remises) {
        v.push(format!(
            "outil officiel : {officiel}, ScolIA : {}",
            l.dus - l.remises
        ));
    }
    v
}

#[component]
pub fn PageMoisRepas() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Mois de restauration"/>
        <EnTetePage surtitre="Restauration".to_string() titre="Mois de restauration".to_string()
            sous_titre="Les repas comptés, à contrôler avant la facturation. Aucun montant ici.".to_string()/>
        {move || {
            let m = moteur.get();
            if !(m.peut_gerer_repas() || m.peut_lire_facturation()) {
                return view! { <EtatVide titre="Écran réservé" message="Réservé à la comptabilité et à la restauration."/> }.into_any();
            }
            let compta = m.peut_gerer_facturation();
            view! {
                <p><a href="/web/comptabilite/suivi">"Préparer les factures des repas au réel"</a></p>
                <SectionMois compta=compta/>
                <SectionPassagesJour/>
                <SectionRemises compta=compta/>
                <SectionFinInscription/>
            }.into_any()
        }}
    }
}

#[component]
fn SectionMois(compta: bool) -> impl IntoView {
    let mois = RwSignal::new(String::new());
    Effect::new(move |_| mois.set(mois_precedent(aujourdhui())));
    let version = RwSignal::new(0u32);
    let donnees = LocalResource::new(move || {
        let _ = version.get();
        let m = lire_mois(&mois.get());
        async move {
            match m {
                Some(m) => session::client().repas_mois(m).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let fichier = RwSignal::new(String::new());
    let exporter = Callback::new(move |_| {
        let Some(m) = lire_mois(&mois.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            let octets = session::client().repas_mois_csv(m).await?;
            Ok(
                match enregistrer_telechargement(
                    &format!("restauration-{}.csv", m.format("%Y-%m")),
                    "text/csv",
                    &octets,
                ) {
                    Ok(()) => "Fichier enregistré.".to_string(),
                    Err(e) => e,
                },
            )
        });
    });
    let valider = Callback::new(move |_| {
        let Some(m) = lire_mois(&mois.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            session::client().repas_mois_valider(m).await?;
            Ok("Mois validé : les quantités sont figées dans une nouvelle version.".to_string())
        });
    });
    let comparer = Callback::new(move |_| {
        let Some(m) = lire_mois(&mois.get_untracked()) else {
            return;
        };
        let csv = fichier.get_untracked();
        ecriture.lancer(async move {
            let n = session::client().repas_mois_officiel(m, &csv).await?;
            fichier.set(String::new());
            Ok(format!("{n} ligne(s) comparée(s) avec l'outil officiel."))
        });
    });
    view! {
        <section class="classe-section">
            <h2>"Quantités du mois"</h2>
            <ChampTexte id="mois-choix" libelle="Mois" genre="month" valeur=mois/>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None | Some(Ok(None)) => view! { <Squelette lignes=4 libelle="Calcul des repas…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(Some(d))) => view! { <Tableau d=d compta=compta valider=valider exporter=exporter/> }.into_any(),
            }}
            {compta.then(|| view! {
                <h3>"Comparer avec l'outil officiel"</h3>
                <p class="texte-attenue">"Ouvrez l'export, remplissez la colonne « repas_officiel », puis collez le contenu ici."</p>
                <textarea class="ui-champ__controle" rows="5" aria-label="Contenu du fichier rempli"
                    prop:value=move || fichier.get()
                    on:input=move |ev| fichier.set(event_target_value(&ev))></textarea>
                <Bouton variante=Variante::Secondaire on_click=comparer>"Comparer"</Bouton>
            })}
        </section>
    }
}

#[component]
fn Tableau(
    d: MoisRestaurationDto,
    compta: bool,
    valider: Callback<()>,
    exporter: Callback<()>,
) -> impl IntoView {
    let total: i32 = d.lignes.iter().map(|l| l.dus).sum();
    let non: i32 = d.lignes.iter().map(|l| l.non_comptes).sum();
    let etat = match d.version {
        Some(v) => format!("Version {v} validée."),
        None => "Pas encore validé.".to_string(),
    };
    view! {
        <p>{format!("{etat} {total} repas dus, {non} non comptés, {} lignes.", d.lignes.len())}</p>
        {(!d.terminee).then(|| view! { <Alerte niveau=Niveau::Info titre="Le mois n'est pas terminé : il ne se valide pas encore."/> })}
        <Bouton variante=Variante::Secondaire on_click=exporter>"Exporter (tableur)"</Bouton>
        {(compta && d.terminee).then(|| view! { <Bouton on_click=valider>"Valider le mois"</Bouton> })}
        <ul class="ui-liste">
            {d.lignes.into_iter().map(|l| {
                let notes = alertes(&l);
                let causes = detail_causes(&l);
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{format!("{} {} ({}) · {}", l.prenom, l.nom, l.classe.clone().unwrap_or_default(), l.service)}</span>
                            <span class="ui-liste__detail">{format!(
                                "{} dus, {} pris, {} non comptés, {} hors droit, {} en remise",
                                l.dus, l.servis, l.non_comptes, l.hors_droit, l.remises)}</span>
                            {(!causes.is_empty()).then(|| view! { <span class="ui-liste__detail">{causes.clone()}</span> })}
                            {notes.into_iter().map(|n| view! { <Badge libelle=n ton=TonEtat::Avertissement/> }).collect_view()}
                        </div>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn SectionPassagesJour() -> impl IntoView {
    let jour = RwSignal::new(String::new());
    Effect::new(move |_| jour.set(aujourdhui().to_string()));
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let exporter = Callback::new(move |_| {
        let Ok(j) = lire_date(&jour.get_untracked()) else {
            return;
        };
        ecriture.lancer(async move {
            let octets = session::client().repas_passages_csv(j).await?;
            Ok(
                match enregistrer_telechargement(&format!("passages-{j}.csv"), "text/csv", &octets)
                {
                    Ok(()) => "Fichier enregistré.".to_string(),
                    Err(e) => e,
                },
            )
        });
    });
    view! {
        <section class="classe-section">
            <h2>"Passages d'un jour"</h2>
            <p class="texte-attenue">"Pour l'outil qui facture, tant qu'il n'est pas remplacé."</p>
            <ChampTexte id="passages-jour" libelle="Jour" genre="date" valeur=jour/>
            <Bouton variante=Variante::Secondaire on_click=exporter>"Exporter les passages"</Bouton>
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

#[component]
fn SectionRemises(compta: bool) -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().repas_remises_a_decider().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let decider = move |id: Uuid, accordee: bool| {
        ecriture.lancer(async move {
            session::client().repas_remise_decider(id, accordee).await?;
            Ok(if accordee {
                "Remise accordée."
            } else {
                "Remise refusée."
            }
            .to_string())
        });
    };
    view! {
        <section class="classe-section">
            <h2>"Remises demandées"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune demande à décider."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|r| {
                            let id = r.id;
                            view! {
                                <li class="ui-liste__element">
                                    <div class="ui-liste__principal">
                                        <span class="ui-liste__titre">{format!("{} {}", r.prenom, r.nom)}</span>
                                        <span class="ui-liste__detail">{format!("Du {} au {} · {}", date_longue(r.du), date_longue(r.au), libelle(&r.motif))}</span>
                                        {compta.then(|| view! {
                                            <Bouton on_click=Callback::new(move |_| decider(id, true))>"Accorder"</Bouton>
                                            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| decider(id, false))>"Refuser"</Bouton>
                                        })}
                                    </div>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

/// Direction seulement : la règle (contact, aide, sept jours) est jugée par le serveur.
#[component]
fn SectionFinInscription() -> impl IntoView {
    let ctx = session::use_session();
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let fin = RwSignal::new(String::new());
    let contact = RwSignal::new(String::new());
    let aide = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let envoyer = Callback::new(move |_| {
        let Some((id, _)) = eleve.get_untracked() else {
            erreur.set(Some("Choisissez l'élève.".to_string()));
            return;
        };
        let (Ok(f), Ok(c)) = (
            lire_date(&fin.get_untracked()),
            lire_date(&contact.get_untracked()),
        ) else {
            erreur.set(Some("Indiquez les deux dates.".to_string()));
            return;
        };
        let a = aide.get_untracked();
        erreur.set(None);
        ecriture.lancer(async move {
            session::client().repas_fin_inscription(id, f, c, a).await?;
            Ok("Inscription close. La famille doit être informée par écrit.".to_string())
        });
    });
    view! {
        {move || ctx.securite.get().is_some_and(|m| m.role == "direction" || m.role == "admin").then(|| view! {
            <section class="classe-section">
                <h2>"Fin d'inscription pour impayé"</h2>
                <p class="texte-attenue">"Aucun repas n'est jamais refusé automatiquement. Décision écrite, après contact et proposition d'aide, sept jours au moins à l'avance."</p>
                <RechercheEleve id="fin-eleve" libelle="Nom de l'élève" on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
                {move || eleve.get().map(|(_, n)| view! { <p>{format!("Élève : {n}")}</p> })}
                <ChampTexte id="fin-date" libelle="Dernier jour d'inscription" genre="date" valeur=fin/>
                <ChampTexte id="fin-contact" libelle="Famille contactée le" genre="date" valeur=contact
                    erreur=Signal::derive(move || erreur.get())/>
                <Case id="fin-aide" libelle="Une aide (fonds social) a été proposée" coche=aide/>
                <Bouton variante=Variante::Secondaire on_click=envoyer>"Clore l'inscription"</Bouton>
                <RetourEcriture ecriture=ecriture/>
            </section>
        })}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mois_precedent_et_lecture() {
        let j = NaiveDate::from_ymd_opt(2027, 1, 15).expect("date");
        assert_eq!(mois_precedent(j), "2026-12");
        assert_eq!(lire_mois("2026-12"), NaiveDate::from_ymd_opt(2026, 12, 1));
        assert!(lire_mois("").is_none());
    }
}
